// What every part of the screen stands on: the app's messages, texts and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
const byId = (id) => document.getElementById(id)

// ---------- the app ----------
const post = (msg) => parent.postMessage(msg, '*')
function request(kind, body) {
  return new Promise((resolve, reject) => {
    waiting.set(++seq, { resolve, reject })
    post({ kind, seq, ...body })
  })
}
/** One after the other: the plugin answers each call on its own thread, and archiving must not overtake the note typed just before. */
let lastCall = Promise.resolve()
const call = (method, args = {}) => {
  const answer = lastCall.then(() => request('call', { method, args }))
  lastCall = answer.catch(() => {})
  return answer
}
const confirmAsk = (title, body, confirm, danger = false) => request('confirm', { title, body, confirm, danger }).catch(() => false)
function settle(m) {
  const w = waiting.get(m.seq)
  if (!w) return
  waiting.delete(m.seq)
  if (m.kind === 'confirm_result') w.resolve(!!m.ok)
  else m.ok ? w.resolve(m.value) : w.reject(new Error(m.error?.message ?? m.error))
}

// ---------- texts ----------
const raw = (key) => messages[key] ?? key.split('.').reduce((o, k) => o?.[k], messages)
const comma = (n) => new Intl.NumberFormat(lang).format(n)
/** ICU messages with `{name}` and `{n, plural, …}`. */
function format(msg, vars) {
  let out = ''
  for (let i = 0; i < msg.length; i++) {
    if (msg[i] !== '{') { out += msg[i]; continue }
    let depth = 1, j = i + 1
    while (j < msg.length && depth) { if (msg[j] === '{') depth++; if (msg[j] === '}') depth--; j++ }
    const body = msg.slice(i + 1, j - 1)
    const [name, type] = body.split(',', 2).map((s) => s.trim())
    const value = vars[name]
    if (type === 'plural') {
      const options = {}
      const rest = body.slice(body.indexOf(',', body.indexOf(',') + 1) + 1)
      const re = /\s*(=?\w+)\s*\{/g
      let m
      while ((m = re.exec(rest))) {
        let d = 1, k = re.lastIndex
        while (k < rest.length && d) { if (rest[k] === '{') d++; if (rest[k] === '}') d--; k++ }
        options[m[1]] = rest.slice(re.lastIndex, k - 1)
        re.lastIndex = k
      }
      const n = Number(value) || 0
      out += format((options['=' + n] ?? options[new Intl.PluralRules(lang).select(n)] ?? options.other ?? '').replace(/#/g, comma(n)), vars)
    } else out += typeof value === 'number' ? comma(value) : value ?? ''
    i = j - 1
  }
  return out
}
function t(key, vars = {}) { const m = raw(key); return typeof m === 'string' ? format(m, vars) : key }
function errorText(e) {
  // The process sends `error.loop` or `error.loop|{"title":"…"}`.
  const [, key, vars] = /(error\.[a-z_]+)(?:\|(\{.*\}))?/s.exec(String(e?.message ?? e)) ?? []
  if (key && typeof raw(key) === 'string') return t(key, vars ? JSON.parse(vars) : {})
  console.error(e)
  return t('error.failed')
}

// ---------- copying ----------
async function toClipboard(text) {
  try { await navigator.clipboard.writeText(text); return true } catch { /* the app may not allow it: the older way */ }
  const at = document.activeElement
  const box = h('textarea', { class: 'unseen', 'aria-hidden': 'true', value: text })
  document.body.append(box)
  box.select()
  const ok = document.execCommand('copy')
  box.remove()
  at?.focus?.({ preventScroll: true })
  return ok
}

// ---------- drawing ----------
/** One painter for each place in index.html, by its id. */
const painters = {}, dirty = new Set(), later = []
let drawing = false, pressed = false, holding = false, composing = null
/**
 * Draws places again. Waits while a button is held down or something is dragged (`holding`): a replaced element loses the
 * click. The place where a Korean, Japanese or Chinese letter is being made waits too.
 */
function paint(...names) {
  for (const n of names) dirty.add(n)
  flush()
}
/** Runs `work` once everything asked for is on the screen. */
function whenDrawn(work) { later.push(work); flush() }
function flush() {
  if (drawing || pressed || holding) return
  const names = [...dirty].filter((n) => !composing || !byId(n)?.contains(composing))
  if (names.length) {
    const at = remember()
    for (const n of names) dirty.delete(n)
    drawing = true
    try { for (const n of names) painters[n]() } finally { drawing = false }
    for (const el of document.querySelectorAll('textarea')) el.grow?.()
    makeRoom()
    recall(at)
  }
  if (!dirty.size) for (const work of later.splice(0)) work()
}
/** How to find an element again after it was made anew. */
function spot(el) {
  if (!el || el === document.body) return null
  if (el.id) return '#' + CSS.escape(el.id)
  const data = [...el.attributes].find((a) => a.name.startsWith('data-'))
  return data ? `[${data.name}="${CSS.escape(data.value)}"]` : null
}
function remember() {
  const el = document.activeElement
  const typing = el?.matches?.('input:not([type=checkbox], [type=radio]), textarea')
  let range = null
  try { if (typing) range = [el.selectionStart, el.selectionEnd] } catch { /* a date box has none */ }
  return { el, key: spot(el), value: typing && el.kept !== undefined && el.value !== el.kept ? el.value : null, range,
    scrolls: [...document.querySelectorAll('[data-scroll]')].map((e) => [e.dataset.scroll, e.scrollLeft, e.scrollTop]) }
}
function recall({ el, key, value, range, scrolls }) {
  for (const [name, x, y] of scrolls) { const e = document.querySelector(`[data-scroll="${CSS.escape(name)}"]`); if (e) { e.scrollLeft = x; e.scrollTop = y } }
  if (!key || document.activeElement === el) return
  const now = el.isConnected ? el : document.querySelector(key)
  if (!now) return
  if (value != null) { now.value = value; now.grow?.() }
  now.focus({ preventScroll: true })
  try { if (range?.[0] != null) now.setSelectionRange(...range) } catch { /* a date box has none */ }
}
/** WebKit does not focus a button that is clicked, so the way back is kept here. */
let clicked = null
let dropped = -1000
addEventListener('pointerdown', () => { pressed = true }, true)
addEventListener('click', (e) => {
  pressed = false
  // The click that ends a drag opens nothing.
  if (performance.now() - dropped < 80) { e.preventDefault(); return e.stopPropagation() }
  clicked = spot(e.target.closest?.('button'))
}, true)
addEventListener('change', () => { pressed = false }, true)
addEventListener('pointermove', (e) => { if (pressed && !e.buttons) { pressed = false; flush() } }, true)
for (const k of ['pointerup', 'pointercancel']) addEventListener(k, () => setTimeout(() => { pressed = false; flush() }), true)
addEventListener('compositionstart', (e) => { composing = e.target }, true)
addEventListener('compositionend', () => { composing = null; setTimeout(flush) }, true)

// ---------- elements ----------
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k === 'value') node.value = v
    else if (k === 'checked' || k === 'disabled' || k === 'readOnly') node[k] = !!v
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c instanceof Node ? c : String(c))
  return node
}
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  up: '<path d="m18 15-6-6-6 6"/>',
  back: '<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  more: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
  alert: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  clock: '<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>',
  ban: '<circle cx="12" cy="12" r="10"/><path d="m4.9 4.9 14.2 14.2"/>',
  link: '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
  user: '<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>',
  users: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>',
  nobody: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="m17 8 5 5"/><path d="m22 8-5 5"/>',
  calendar: '<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/>',
  list: '<path d="m3 17 2 2 4-4"/><path d="m3 7 2 2 4-4"/><path d="M13 6h8"/><path d="M13 12h8"/><path d="M13 18h8"/>',
  flag: '<path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z"/><path d="M4 22v-7"/>',
  archive: '<rect width="20" height="5" x="2" y="3" rx="1"/><path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8"/><path d="M10 12h4"/>',
  trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><path d="M10 11v6"/><path d="M14 11v6"/>',
  pen: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>',
  settings: '<path d="M20 7h-9"/><path d="M14 17H5"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/>',
  fold: '<path d="m11 17-5-5 5-5"/><path d="m18 17-5-5 5-5"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>',
  ai: '<path d="M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** A second press does nothing until the first is done. */
const once = (work) => {
  let busy = false
  return async (e) => {
    if (busy) return
    busy = true
    try { await work(e) } finally { busy = false }
  }
}
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick: once(onclick), ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick: once(onclick), ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick: once(onclick), ...extra }, svg(icon))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: String(v ?? '') }, label)))
  el.value = String(value ?? '')
  return el
}
const put = (id, ...children) => byId(id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

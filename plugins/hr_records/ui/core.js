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
const call = (method, args = {}) => request('call', { method, args })
/** The app puts a file of the plugin's data folder in Downloads and says so. */
const saveFile = (file) => request('save_file', { file })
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
  const [, key, n] = /((?:error|bad)\.[a-z_]+)(?::([\d.]+))?/.exec(String(e?.message ?? e)) ?? []
  if (key && typeof raw(key) === 'string') return t(key, { n: n && new Intl.NumberFormat(lang).format(n) })
  console.error(e)
  return t('error.failed')
}

// ---------- days ----------
/** `2026-02-31` is not one: a Date would turn it into March 3. */
const isDay = (v) => typeof v === 'string' && /^\d{4}-\d\d-\d\d$/.test(v) && localDay(dateOf(v)) === v
/** A date box gives half typed years such as 0202. */
const sane = (v) => isDay(v) && v >= '1900' && v < '2200'
const dateOf = (day) => { const [y, m, d = 1] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const thisYear = (day) => day.slice(0, 4) === S?.today.slice(0, 4)
/** `near`: within a month, so the year says nothing. */
const dayText = (day, near) => new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', ...(!near && !thisYear(day) && { year: 'numeric' }) }).format(dateOf(day))
const monthText = (month) => new Intl.DateTimeFormat(lang, { month: 'short', ...(!thisYear(month) && { year: 'numeric' }) }).format(dateOf(month))
const stampText = (ms) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium' }).format(ms)
const percent = (n) => new Intl.NumberFormat(lang, { style: 'percent' }).format(n / 100)
const plusDays = (day, n) => { const d = dateOf(day); d.setDate(d.getDate() + n); return localDay(d) }
const localDay = (d = new Date()) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
function tenureText(months) {
  if (!months) return ''
  const y = Math.floor(months / 12), m = months % 12
  return [y && t('tenure.years', { n: y }), m && t('tenure.months', { n: m })].filter(Boolean).join(' ')
}

// ---------- files and copying ----------
const toBase64 = (file) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve(String(r.result).split(',')[1] ?? '')
  r.onerror = () => reject(new Error('error.bad_file'))
  r.readAsDataURL(file)
})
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
const painters = {}, dirty = new Set(), after = []
let drawing = false, pressed = false, composing = false
/** Draws parts of the screen again. Waits while a button is held down or a Korean, Japanese or Chinese letter is being made: replacing the element then loses the click or the letter. */
function paint(...names) {
  for (const n of names) dirty.add(n)
  flush()
}
/** Runs `work` once everything asked for is on the screen. */
function whenDrawn(work) { after.push(work); flush() }
function flush() {
  if (drawing || pressed || composing) return
  if (dirty.size) {
    const at = remember()
    const names = [...dirty]
    dirty.clear()
    drawing = true
    try { for (const n of names) painters[n]() } finally { drawing = false }
    recall(at)
    makeRoom(document)
    mark()
  }
  for (const work of after.splice(0)) work()
}
/** How to find an element again after it was made anew. */
/** WebKit does not focus a button that is clicked, so the way back is kept here. */
let clicked = null
addEventListener('click', (e) => { clicked = spot(e.target.closest?.('button')) }, true)
function spot(el) {
  if (!el || el === document.body) return null
  if (el.id) return '#' + CSS.escape(el.id)
  const data = [...el.attributes].find((a) => a.name.startsWith('data-'))
  return data ? `[${data.name}="${CSS.escape(data.value)}"]` : null
}
function remember() {
  const el = document.activeElement
  const typing = el?.matches?.('input:not([type=checkbox], [type=radio], [type=file]), textarea')
  let range = null
  try { if (typing) range = [el.selectionStart, el.selectionEnd] } catch { /* a date box has none */ }
  return { el, key: spot(el), value: typing && el.kept !== undefined && el.value !== el.kept ? el.value : null, range,
    scrolls: [...document.querySelectorAll('[data-scroll]')].map((e) => [e.dataset.scroll, e.scrollLeft, e.scrollTop]) }
}
function recall({ el, key, value, range, scrolls }) {
  for (const [name, x, y] of scrolls) { const e = document.querySelector(`[data-scroll="${name}"]`); if (e) { e.scrollLeft = x; e.scrollTop = y } }
  if (!key || document.activeElement === el) return
  const now = el.isConnected ? el : document.querySelector(key)
  if (!now) return
  if (value != null) now.value = value
  now.focus({ preventScroll: true })
  try { if (range?.[0] != null) now.setSelectionRange(...range) } catch { /* a date box has none */ }
}
addEventListener('pointerdown', () => { pressed = true }, true)
addEventListener('click', () => { pressed = false }, true)
addEventListener('change', () => { pressed = false }, true)
addEventListener('pointermove', (e) => { if (pressed && !e.buttons) { pressed = false; flush() } }, true)
for (const k of ['pointerup', 'pointercancel']) addEventListener(k, () => setTimeout(() => { pressed = false; flush() }), true)
addEventListener('compositionstart', () => { composing = true }, true)
addEventListener('compositionend', () => { composing = false; setTimeout(flush) }, true)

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
  back: '<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>',
  minus: '<path d="M5 12h14"/>',
  alert: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  pen: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>',
  wide: '<path d="M15 3h6v6"/><path d="m21 3-7 7"/><path d="m3 21 7-7"/><path d="M9 21H3v-6"/>',
  narrow: '<path d="m14 10 7-7"/><path d="M20 10h-6V4"/><path d="m3 21 7-7"/><path d="M4 14h6v6"/>',
  save: '<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>',
  up: '<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>',
  sink: '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  ai: '<path d="M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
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
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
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

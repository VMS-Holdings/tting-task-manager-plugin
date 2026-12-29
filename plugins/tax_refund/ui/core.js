// What every part of the screen stands on: the app's messages, texts, money, elements and short lines.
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
  const key = /(error|bad)\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
  if (key && typeof raw(key) === 'string') return t(key)
  console.error(e)
  return t('error.failed')
}

// ---------- money ----------
const HIDDEN = '•••'
const won = (n) => (n < 0 ? '-' : '') + t('won', { n: comma(Math.abs(n)) })
/** Money outside the boxes and panels: the person may want to keep it from the eyes of others. */
const shown = (n) => S?.hide ? HIDDEN : won(n)
/** Amounts inside a text the person wrote. */
const AMOUNTS = /\d{1,3}(?:[,.\u00a0\u202f]\d{3})+|\d{5,}|\d+(?:\.\d+)?(?=\s*(?:억|만|천|원|万|億|千|mil\b))/g
const veil = (text) => S?.hide ? text.replace(AMOUNTS, HIDDEN) : text
/** What goes in a sentence: `{won}` and `{t}` become texts. `open`: also while the amounts are hidden. */
const fill = (vars, open) => Object.fromEntries(Object.entries(vars ?? {}).map(([k, v]) => [k,
  v?.won != null ? (open ? won : shown)(v.won) : v?.t ? t(v.t, fill(v.vars, open)) : k === 'year' ? String(v) : v]))
/** A name the person wrote, or `{t}` for one of the texts. */
const nameText = (name) => name?.t ? t(name.t, fill(name.vars)) : veil(name ?? '')
const noteText = (note, open = false) => t(note.key, fill(note.vars, open))

const STEPS = { 천: 1e3, 千: 1e3, 만: 1e4, 万: 1e4, 萬: 1e4, 억: 1e8, 億: 1e8, 亿: 1e8 }
/** A dot parts the thousands in some languages, and is the point of `1.2억` in the others. */
const dotted = () => comma(10000).includes('.')
/** `3,800,000`, `38만 2천`, `1.2억`. Null when it is empty or not a number. */
function readWon(text) {
  const s = text.normalize('NFKC').replace(/[\s,원₩]/g, '')
  if (/^-?\d+$/.test(s)) return Number(s)
  if (/^\d[\d.]*$/.test(s) && (dotted() || /^\d{1,3}(\.\d{3})+$/.test(s))) return Number(s.replace(/\./g, ''))
  if (!/^(?:\d+(?:\.\d+)?|[천千만万萬억億亿])+$/.test(s)) return null
  let all = 0, part = 0, n = null
  for (const [bit] of s.matchAll(/\d+(?:\.\d+)?|./g)) {
    const step = STEPS[bit]
    if (!step) n = Number(bit)
    else if (step === 1e3) { part += (n ?? 1) * step; n = null } else { all += (part + (n ?? 0) || 1) * step; part = 0; n = null }
  }
  return Math.round(all + part + (n ?? 0))
}
/** A box for an amount: commas while it is written, and the unit of the money beside it. */
function moneyBox(value, onwrite, extra = {}) {
  const written = (n) => n == null ? '' : comma(n)
  const el = h('input', { type: 'text', inputmode: 'numeric', autocomplete: 'off', class: 'num', ...extra, value: written(value), oninput: (e) => {
    if (!e.isComposing && (dotted() ? /^[\d.\s]+$/ : /^[\d,\s]+$/).test(el.value)) {
      const after = el.value.slice(el.selectionStart).replace(/\D/g, '').length
      el.value = written(readWon(el.value))
      let at = el.value.length
      for (let left = after; left > 0 && at > 0;) if (/\d/.test(el.value[--at])) left--
      el.setSelectionRange(at, at)
    }
    onwrite(readWon(el.value))
  }, onblur: () => { el.value = written(readWon(el.value)) } })
  el.refill = (n) => { el.value = written(n) }
  const [before, after] = String(raw('won')).split('{n}')
  el.frame = h('span', { class: 'money' }, before.trim() && h('span', {}, before.trim()), el, after?.trim() && h('span', {}, after.trim()))
  return el
}

const monthFormat = () => new Intl.DateTimeFormat(lang, { month: 'short' })
const monthDay = (n) => new Date(2026, n - 1, 1)
const monthText = (n) => monthFormat().format(monthDay(n))
const monthsText = (from, to) => from === to ? monthText(from) : monthFormat().formatRange(monthDay(from), monthDay(to))
const dateText = (day) => { const [y, m, d] = day.split('-').map(Number); return new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'short', day: 'numeric' }).format(new Date(y, m - 1, d)) }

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
  open: '<path d="m9 18 6-6-6-6"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  eye: '<path d="M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0"/><circle cx="12" cy="12" r="3"/>',
  shut: '<path d="M10.73 5.08a10.74 10.74 0 0 1 11.2 6.57 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-1.44 2.49"/><path d="M14.08 14.16a3 3 0 0 1-4.24-4.24"/><path d="M17.48 17.5a10.75 10.75 0 0 1-15.42-5.15 1 1 0 0 1 0-.7 10.75 10.75 0 0 1 4.45-5.14"/><path d="m2 2 20 20"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
const kids = (...children) => children.flat(Infinity).filter((c) => c != null && c !== false)
const put = (id, ...children) => byId(id).replaceChildren(...kids(children))
const unfold = (id, on, text, onclick) => h('button', { class: 'unfold', type: 'button', id, 'aria-expanded': String(!!on), onclick }, svg('open', 14), text)

/** Safari does not focus a button that is clicked, so what was clicked is kept to go back to. */
let clicked = null
addEventListener('click', (e) => { clicked = e.target.closest?.('button') ?? null }, true)
const keyOf = (el) => el?.id ? '#' + CSS.escape(el.id) : el?.dataset?.key ? `[data-key="${CSS.escape(el.dataset.key)}"]` : null
/** Draws again without moving the focus or the page. */
function still(draw) {
  const at = document.activeElement, key = keyOf(at), y = scrollY
  draw()
  if (key && !at.isConnected) document.querySelector(key)?.focus({ preventScroll: true })
  if (scrollY !== y) scrollTo(0, y)
  if (tipOf && !tipOf.isConnected) hideTip()
}
const smooth = () => matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth'
/** Scrolls only when the place is not in sight. */
function reveal(el, block = 'start') {
  if (!el) return
  const { top, bottom } = el.getBoundingClientRect()
  if (top < 0 || (block === 'start' ? top > innerHeight * 0.4 : bottom > innerHeight)) el.scrollIntoView({ block, behavior: smooth() })
}

// ---------- what a word means ----------
let tipOf = null
const q = (text, name, key) => h('button', { type: 'button', class: 'q', 'aria-label': t('terms.what', { name }), 'aria-describedby': 'tip', 'data-tip': text, 'data-key': 'q-' + key }, '?')
function showTip(el) {
  tipOf = el
  const tip = byId('tip'), at = el.getBoundingClientRect()
  tip.textContent = el.dataset.tip
  tip.hidden = false
  const { width, height } = tip.getBoundingClientRect()
  tip.style.left = `${Math.max(8, Math.min(at.left + at.width / 2 - width / 2, innerWidth - width - 8))}px`
  tip.style.top = `${at.top - height - 6 > 8 ? at.top - height - 6 : at.bottom + 6}px`
}
function hideTip() { tipOf = null; byId('tip').hidden = true }
const tipAt = (e) => e.target.closest?.('.q')
addEventListener('focusin', (e) => tipAt(e) ? showTip(tipAt(e)) : tipOf && hideTip())
addEventListener('focusout', () => { if (tipOf) hideTip() })
addEventListener('click', (e) => { const el = tipAt(e); if (el) { e.preventDefault(); showTip(el) } else if (tipOf) hideTip() })
addEventListener('pointerover', (e) => { if (e.pointerType === 'mouse' && tipAt(e)) showTip(tipAt(e)) })
addEventListener('pointerout', (e) => { if (e.pointerType === 'mouse' && tipAt(e) && document.activeElement !== tipAt(e)) hideTip() })
addEventListener('scroll', () => { if (tipOf) hideTip() }, true)

// ---------- short lines ----------
let sayTimer
/** A line at the bottom of the screen, with what can be done about it: `[text, run, id]`. */
function say(text, { error = false, acts = [], ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), acts.some(Boolean) && h('div', { class: 'acts' }, acts.filter(Boolean).map(([label, act, id]) => btn(label, () => { close(); act() }, 'plain', { id })))))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** The line after a change that can be taken back. */
const saySaved = (text, undo, ...more) => say(text, { ms: 10000, acts: [...more, undo != null && [t('common.undo'), () => takeBack(undo), 'undo']] })
/** The work, but not a second time while the first is still going: a double press asks once. */
function once(work) {
  let busy = false
  return async (...args) => {
    if (busy) return
    busy = true
    try { await work(...args) } catch (e) { sayError(e) } finally { busy = false }
  }
}

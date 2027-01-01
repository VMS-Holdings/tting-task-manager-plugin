// What the screens of this plugin stand on besides core.js: elements drawn over what is there, fields, days and times.

// ---------- elements ----------
/** Not `h` of core.js: a handler is a property here, so that `morph` can move it to the element that stays. */
function el(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k === 'value') node.value = v
    else if (k === 'checked' || k === 'disabled' || k === 'readOnly') node[k] = !!v
    else if (k.startsWith('on') || k === 'was' || k === 'near') node[k] = v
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
  trash: '<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  edit: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>',
  warn: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  task: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M16 13H8"/><path d="M16 17H8"/><path d="M10 9H8"/>',
  exam: '<path d="M21.42 10.922a1 1 0 0 0-.019-1.838L12.83 5.18a2 2 0 0 0-1.66 0L2.6 9.08a1 1 0 0 0 0 1.832l8.57 3.908a2 2 0 0 0 1.66 0z"/><path d="M22 10v6"/><path d="M6 12.5V16a6 3 0 0 0 12 0v-3.5"/>',
  prep: '<path d="M12 7v14"/><path d="M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z"/>',
  calendar: '<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
}
function svg(name, size = 16) {
  const span = el('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => el('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => el('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => el('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => el('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const select = (value, options, onchange, extra = {}) => {
  // A choice is not a text half typed: core.js must not put it back over what comes from outside.
  const box = el('select', { onchange: (e) => { TYPED.field = null; onchange(e.target.value) }, ...extra }, options.map(([v, label]) => el('option', { value: v }, label)))
  box.value = value ?? ''
  return box
}
let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => paint('say')
  paint('say', el('div', { class: 'said' + (error ? ' error' : '') }, el('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- drawing again ----------
const EVENTS = ['onclick', 'oninput', 'onchange', 'onkeydown', 'onsubmit', 'onmousemove', 'onmouseleave', 'onwhen', 'ondone']
/** Makes `old` equal to `made` in place, so focus, typing and scrolling outlive a new state. `data-k` tells which is which. */
function morph(old, made) {
  if (old.nodeName !== made.nodeName || old.dataset?.k !== made.dataset?.k || old.id !== made.id || old.type !== made.type) return old.replaceWith(made)
  if (old.nodeType === Node.TEXT_NODE) { if (old.data !== made.data) old.data = made.data; return }
  // What the person is typing stays, and with it what stood there when they began.
  const kept = old === document.activeElement && (TYPED.field === old || old.touched)
  if (kept && old.dataset.when) for (const k of ['iso', 'empty']) k in old.dataset ? (made.dataset[k] = old.dataset[k]) : delete made.dataset[k]
  // `open` is what the person did to a <details>.
  for (const { name } of [...old.attributes]) if (name !== 'open' && !made.hasAttribute(name)) old.removeAttribute(name)
  for (const { name, value } of made.attributes) if (old.getAttribute(name) !== value) old.setAttribute(name, value)
  for (const on of EVENTS) old[on] = made[on]
  morphChildren(old, [...made.childNodes])
  if (!old.matches('input, select, textarea')) return
  if (old.checked !== made.checked) old.checked = made.checked
  if (kept) return
  Object.assign(old, { was: made.was, near: made.near })
  if (old.value === made.value) return
  old.value = made.value
  if (old === document.activeElement && old.dataset.when) pick(old, typing.at)
}
function morphChildren(old, made) {
  const keys = new Set(made.map((m) => m.dataset?.k).filter(Boolean))
  const known = new Map()
  for (const c of [...old.childNodes]) if (c.dataset?.k) keys.has(c.dataset.k) ? known.set(c.dataset.k, c) : c.remove()
  let at = old.firstChild
  for (const m of made) {
    const o = m.dataset?.k ? known.get(m.dataset.k) : at && !at.dataset?.k ? at : null
    if (!o) { old.insertBefore(m, at); continue }
    if (o === at) at = at.nextSibling
    else old.insertBefore(o, at)
    morph(o, m)
  }
  while (at) { const next = at.nextSibling; at.remove(); at = next }
}
function paint(id, ...children) {
  const root = byId(id), was = document.activeElement, inside = was !== root && root.contains(was), k = was?.dataset?.k
  morphChildren(root, [...el('div', {}, children).childNodes])
  if (!inside) return
  if (was.isConnected && was.tagName === 'TEXTAREA') was.parentNode.dataset.value = was.value
  for (const next of [was, k && root.querySelector(`[data-k="${CSS.escape(k)}"]`), root]) {
    if (next?.isConnected && document.activeElement !== next) next.focus({ preventScroll: true })
    if (next && document.activeElement === next) return
  }
}

const busy = new Set()
/** A second press while the first still works does nothing. */
async function solo(name, work) {
  if (busy.has(name)) return
  busy.add(name)
  try { await work() } catch (e) { sayError(e) } finally { busy.delete(name) }
}

// ---------- fields ----------
const composing = (e) => e.isComposing || e.keyCode === 229
/** A box that grows with its text. One line unless `lines`: Enter then sends the form. */
function area(value, oninput, { lines = false, ...extra } = {}) {
  const box = el('textarea', { rows: 1, autocomplete: 'off', ...extra, value, oninput: (e) => {
    if (!lines && /[\r\n]/.test(e.target.value)) e.target.value = e.target.value.replace(/[\r\n]+/g, ' ')
    e.target.parentNode.dataset.value = e.target.value
    oninput?.(e.target.value)
  }, onkeydown: (e) => { if (!lines && e.key === 'Enter' && !composing(e)) { e.preventDefault(); e.target.form ? e.target.form.requestSubmit() : e.target.blur() } } })
  return el('span', { class: 'grow' + (lines ? ' lines' : ''), 'data-value': value }, box)
}
const input = (type, value, oninput, extra = {}) => el('input', { type, value: value ?? '', autocomplete: 'off', oninput: (e) => oninput?.(e.target.value), ...extra })
const tick = (checked, onchange, extra = {}) => el('input', { type: 'checkbox', checked, onchange: (e) => onchange(e.target.checked), ...extra })
/** `bad`: a Wrong from the server. */
function field(label, control, { bad, hint, cls = '' } = {}) {
  if (bad) (control.matches('.grow, .dated') ? control.firstChild : control).setAttribute('aria-invalid', 'true')
  return el('label', { class: 'field ' + cls }, el('span', { class: 'name' }, label), control, hint && el('span', { class: 'hint' }, hint), bad && el('span', { class: 'bad', role: 'alert' }, words(bad)))
}
/** '' is null, and what is not a number is undefined. */
const number = (text) => { const s = String(text).trim().replace(',', '.'); return s === '' ? null : Number.isFinite(Number(s)) ? Number(s) : undefined }
/** A name short enough for a closed <select>, which cannot wrap. */
function brief(name, room = 40) {
  let n = 0, out = ''
  for (const c of name) { n += c.codePointAt(0) > 0x1100 ? 2 : 1; if (n > room) return out.trimEnd() + '…'; out += c }
  return out
}

// ---------- days and times ----------
const fmt = (options) => new Intl.DateTimeFormat(lang, options)
const pad = (n) => String(n).padStart(2, '0')
// Not new Date('YYYY-MM-DD'): that is midnight in UTC, a day off west of it.
const dateOf = (s) => { const [y, m, d] = s.split('-').map(Number); return new Date(y, m - 1, d) }
const dayOf = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
const addDays = (s, n) => { const d = dateOf(s); d.setDate(d.getDate() + n); return dayOf(d) }
const dayName = (day, weekday = 'short') => fmt({ weekday }).format(new Date(2024, 0, day))
const yearOf = (s) => s.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }
const dayText = (s) => fmt({ month: 'short', day: 'numeric', weekday: 'short', ...yearOf(s) }).format(dateOf(s))
const mins = (s) => { const [a, b] = s.split(':').map(Number); return a * 60 + b }
const clock = (n) => `${pad(Math.floor(n / 60))}:${pad(n % 60)}`
const span = (from, to) => to ? `${from}–${to}` : from
const leftText = (n) => n === 0 ? t('days.today') : n === 1 ? t('days.tomorrow') : n < 0 ? t('days.ago', { n: -n }) : t('days.left', { n })
/** What the server says about a value, with the day as a word: "on Thursday" in a sentence, "Thu" in brackets. */
const words = ({ key, vars }) => t(key, { ...vars, ...(vars?.day && { day: dayName(vars.day, key.startsWith('check.') ? 'long' : 'short') }) })

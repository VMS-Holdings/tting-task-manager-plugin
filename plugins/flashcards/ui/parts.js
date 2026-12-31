// The look of this screen's buttons, icons, fields and messages, and where the focus stays when it is drawn again.
const percent = (n) => n == null ? t('common.no_percent') : t('common.percent', { n })
/** Midnight here, not in UTC: `new Date('2026-01-01')` is the day before in the Americas. */
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const dayText = (day, how = { month: 'long', day: 'numeric' }) => new Intl.DateTimeFormat(lang, how).format(dateOf(day))

// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  ask: '<circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>',
  edit: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>',
  search: '<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>',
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
  // A pick is not half-typed text: core.js must not put it back over what the assistant sets later.
  const el = h('select', { onchange: (e) => { TYPED.field = null; onchange(e.target.value) }, ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}

/** Like `put`, but what stays is never taken out: taking an input out breaks the letter being composed in it. */
function fill(node, ...children) {
  const next = children.flat(Infinity).filter((c) => c != null && c !== false).map((c) => c instanceof Node ? c : document.createTextNode(String(c)))
  const stay = new Set(next)
  for (const old of [...node.childNodes]) if (!stay.has(old)) old.remove()
  let at = node.firstChild
  for (const c of next) c === at ? at = at.nextSibling : node.insertBefore(c, at)
}
const show = (...nodes) => fill(byId('view'), nodes)
const field = (name, control, ...more) => h('label', { class: 'field' }, h('span', { class: 'name' }, name), control, more)
const heading = (text) => h('h1', { tabindex: '-1' }, text)
/** An Enter that only ends the composing of a letter. */
const composing = (e) => e.isComposing || e.keyCode === 229

/** Where the focus is, in words that still find it after a redraw. */
const focusKey = (el = document.activeElement) => el?.id ? '#' + CSS.escape(el.id) : el?.dataset?.key ? `[data-key="${CSS.escape(el.dataset.key)}"]` : null
const focusLost = () => !document.activeElement || document.activeElement === document.body
function refocus(key) { if (key && focusLost()) document.querySelector(key)?.focus({ preventScroll: true }) }

/** Read aloud only. */
const tell = (text) => put('spoken', text)
let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

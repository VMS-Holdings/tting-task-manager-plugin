// What only this plugin draws with: numbers, days, buttons and the line at the bottom.
/** `96만`, `1.2M`: short once it is long. */
const count = (n) => n == null ? t('num.none') : n < 10000 ? comma(n) : new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: n < 1e5 ? 1 : 0 }).format(n)
const one = (n) => new Intl.NumberFormat(lang, { maximumFractionDigits: n < 10 ? 1 : 0 }).format(n)
const timesText = (n) => t('num.times', { n: one(n) })
/** For an input. */
const typed = (n) => n == null ? '' : comma(n)
/** The year is written only when it is another one. */
const dayText = (at) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(new Date(at).getFullYear() !== new Date(S.now).getFullYear() && { year: 'numeric' }) }).format(at)
const timeText = (at) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }).format(at)
/** For a `datetime-local` box, on this computer's clock. */
const boxTime = (at) => { const d = new Date(at); return new Date(at - d.getTimezoneOffset() * 60000).toISOString().slice(0, 16) }

// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  pen: '<path d="M21.17 6.83a2.83 2.83 0 0 0-4-4L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z"/>',
  out: '<path d="M7 7h10v10"/><path d="M7 17 17 7"/>',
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
  const el = h('select', { onchange: (e) => onchange(e.target.value, e.target), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
const tag = (text, cls = '') => h('span', { class: 'tag ' + cls }, text)
/** A line that opens and closes what is under it. */
const folder = (id, text, open, onclick) => h('button', { class: 'folder', type: 'button', id, 'aria-expanded': String(open), onclick }, svg(open ? 'down' : 'right', 15), text)

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

/** How to find an element again once the screen is drawn anew. */
function spot(el) {
  if (!el || el === document.body) return null
  if (el.id) return '#' + CSS.escape(el.id)
  const data = [...el.attributes].filter((a) => a.name.startsWith('data-'))
  return data.length ? `.${el.classList[0]}${data.map((a) => `[${a.name}="${CSS.escape(a.value)}"]`).join('')}` : null
}

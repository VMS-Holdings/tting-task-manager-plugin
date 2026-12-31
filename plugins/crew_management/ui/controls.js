// Buttons, boxes, days and the line at the bottom: what the screens and the widget both stand on.
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  save: '<path d="M12 15V3"/><path d="m7 10 5 5 5-5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  more: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
  spark: '<path d="M12 3l1.9 5.6a2 2 0 0 0 1.3 1.3L21 12l-5.8 2.1a2 2 0 0 0-1.3 1.3L12 21l-1.9-5.6a2 2 0 0 0-1.3-1.3L3 12l5.8-2.1a2 2 0 0 0 1.3-1.3z"/>',
  sheet: '<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18M3 15h18M9 9v12"/>',
  doc: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z"/><path d="M14 2v5h6M8 13h8M8 17h6"/>',
  ship: '<path d="M4 13h16l-2.2 6H6.2z"/><path d="M8 13V7h8v6M12 7V3"/>',
  swap: '<path d="M7 4 3 8l4 4"/><path d="M3 8h14"/><path d="m17 12 4 4-4 4"/><path d="M21 16H7"/>',
  bell: '<path d="M6 9a6 6 0 0 1 12 0c0 6 2.5 7.5 2.5 7.5h-17S6 15 6 9"/><path d="M10 20a2.2 2.2 0 0 0 4 0"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  alert: '<path d="M12 3 2.5 20h19z"/><path d="M12 10v4M12 17h.01"/>',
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
/** What was chosen is kept at once, so a redraw must not write it back over what a tool changed since. */
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => { TYPED.field = null; onchange(e.target.value) }, ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
/** The dates of the data have no time: `YYYY-MM-DD`, shown in the order of the screen's language. */
const d = (date) => {
  if (!date) return ''
  const [y, m, day] = date.split('-')
  return lang === 'en' ? `${m}/${day}/${y}` : ['es', 'fr', 'pt-BR'].includes(lang) ? `${day}/${m}/${y}` : date
}
const daysLeft = (n) => (n == null ? t('left.never') : n === 0 ? t('left.today') : n > 0 ? t('left.days', { n }) : t('left.past', { n: -n }))
const urgency = (n) => (n == null ? '' : n < 0 ? 'red' : n <= 31 ? 'amber' : '')
const ms = (date) => Date.parse(date + 'T00:00:00Z')
/** A day to choose. Without a day the box stays blank: some browsers show today in grey, which reads like a value. */
const dateBox = (value, onchange, extra = {}) => {
  const el = h('input', { type: 'date', value: value ?? '', ...extra, class: [extra.class, value ? '' : 'blank'].filter(Boolean).join(' ') })
  el.addEventListener('change', () => { el.classList.toggle('blank', !el.value); onchange(el.value || null) })
  return el
}
const CONTROLS = 'button, input, select, textarea, [tabindex="0"]'
/** Draws again and gives the focus back to the same control: by its id, or by its place in the nearest marked row. */
function keepFocus(root, redraw) {
  const el = document.activeElement
  if (!el || el === root || !root.contains(el)) return redraw()
  const mark = (x) => { const a = [...x.attributes].find(({ name }) => name.startsWith('data-')); return a && `[${a.name}="${CSS.escape(a.value)}"]` }
  let row = el
  while (row !== root && !mark(row)) row = row.parentElement
  const within = row === root ? null : mark(row)
  const controls = (x) => [x, ...x.querySelectorAll(CONTROLS)]
  const n = controls(row).indexOf(el)
  const at = el.type === 'text' || el.type === 'search' ? el.selectionStart : null
  redraw()
  if (el.isConnected) return
  const place = within ? root.querySelector(within) : root
  const again = el.id ? byId(el.id) : place && controls(place)[n]
  if (!again || again.disabled) return root.focus({ preventScroll: true })
  again.focus({ preventScroll: true })
  if (at != null) again.setSelectionRange(at, at)
}

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

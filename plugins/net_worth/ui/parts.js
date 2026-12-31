// The elements the parts of the screen share, the line at the bottom, and where the focus goes.

// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  open: '<path d="m9 18 6-6-6-6"/>',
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
const tabset = (label, value, options, onpick, id) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.map(([v, text]) =>
  h('button', { type: 'button', id: id(v), 'aria-pressed': String(v === value), onclick: () => onpick(v) }, text)))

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
}
/** Scrolls only when the place is not in sight. */
function reveal(el, block = 'start') {
  if (!el) return
  const { top, bottom } = el.getBoundingClientRect()
  if (top < 0 || (block === 'start' ? top > innerHeight * 0.4 : bottom > innerHeight)) el.scrollIntoView({ block, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })
}

let sayTimer
/** A line at the bottom of the screen, with what can be done about it: `[text, run, id]`. */
function say(text, { error = false, acts = [], ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), h('div', { class: 'acts' }, acts.filter(Boolean).map(([label, act, id]) => btn(label, () => { close(); act() }, 'plain', { id })))))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** The line after a change that can be taken back. */
function saySaved(text, { undo, compare, trade }) {
  say(trade ? `${text} · ${t('check.other_account')}` : text, { ms: 10000, acts: [
    compare && [t('look.go'), lookNow, 'say-look'],
    undo != null && [t('check.undo'), () => takeBack(undo), 'say-undo'],
  ] })
}
/** The work, but not a second time while the first is still going: a double press asks once. */
function once(work) {
  let busy = false
  return async (...args) => {
    if (busy) return
    busy = true
    try { await work(...args) } catch (e) { sayError(e) } finally { busy = false }
  }
}

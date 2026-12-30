// Buttons, pictures and messages of this screen.
// flag, timer, undo-2, settings-2, x: lucide (ISC). pause: drawn for this plugin.
const LINES = {
  flag: '<path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z"/><path d="M4 22v-7"/>',
  timer: '<path d="M10 2h4"/><path d="m12 14 3-3"/><circle cx="12" cy="14" r="8"/>',
  pause: '<path d="M9 7v10M15 7v10"/>',
  setup: '<path d="M14 17H5"/><path d="M19 7h-9"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/>',
  close: '<path d="M18 6 6 18M6 6l12 12"/>',
  back: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>',
}
const picture = (inside, size) => {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg ${size ? `width="${size}" height="${size}"` : ''} viewBox="0 0 24 24" fill="none">${inside}</svg>`
  return span
}
const line = (name, size = 16) => picture(`<g stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${LINES[name]}</g>`, size)
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)

let sayTimer
function sayError(e) {
  clearTimeout(sayTimer)
  // An open dialog lies over everything outside of it.
  if (byId('setup').open) byId('setup').append(byId('say'))
  put('say', h('div', { class: 'said' }, errorText(e)))
  sayTimer = setTimeout(() => put('say'), 6000)
}

/** 72,400 ms is 1:12, or 1:12.4 with `tenths`. */
function clockText(ms, tenths = false) {
  const s = Math.floor(ms / 1000)
  const two = (n) => String(n).padStart(2, '0')
  const [hours, minutes] = [Math.floor(s / 3600), Math.floor(s / 60) % 60]
  const text = hours ? `${hours}:${two(minutes)}:${two(s % 60)}` : `${minutes}:${two(s % 60)}`
  return tenths ? `${text}.${Math.floor(ms / 100) % 10}` : text
}

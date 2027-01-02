// The look of this plugin's buttons, icons and messages, and what it needs beside core.js.

/** The app saves the file and says so. A preview has nobody to answer, so waiting ends by itself. */
const saveFile = (file) => Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 6000))])
/** An error of this plugin can carry values: `error.key {"date":"2026-08-01"}`. */
function failText(e) {
  const found = /((?:error|bad)\.[a-z_0-9]+) (\{.*\})/.exec(String(e?.message ?? e))
  return found && typeof raw(found[1]) === 'string' ? t(found[1], JSON.parse(found[2])) : errorText(e)
}
const errorKey = (e) => /(error|bad)\.[a-z_0-9]+/.exec(String(e?.message ?? e))?.[0]

// Drawn for this plugin on a 24 grid.
const ICONS = {
  home: '<rect x="3" y="3" width="7" height="9" rx="1.5"/><rect x="14" y="3" width="7" height="5" rx="1.5"/><rect x="14" y="12" width="7" height="9" rx="1.5"/><rect x="3" y="16" width="7" height="5" rx="1.5"/>',
  deposits: '<path d="M4 13v5a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5"/><path d="M12 3v11"/><path d="m8 10 4 4 4-4"/>',
  refunds: '<path d="M4 13v5a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5"/><path d="M12 15V4"/><path d="m8 8 4-4 4 4"/>',
  members: '<circle cx="9" cy="8" r="3.5"/><path d="M3 20c0-3.6 2.6-6 6-6s6 2.4 6 6"/><path d="M16 5a3.2 3.2 0 0 1 0 6"/><path d="M18 14.5c1.9.8 3 2.7 3 5.5"/>',
  gaps: '<path d="M12 4v16"/><path d="M8 20h8"/><path d="M5 7h14"/><path d="m5 7-2.5 6a2.7 2.7 0 0 0 5 0Z"/><path d="m19 7-2.5 6a2.7 2.7 0 0 0 5 0Z"/>',
  moves: '<path d="M7 20V6"/><path d="m3.5 9.5 3.5-3.5 3.5 3.5"/><path d="M17 4v14"/><path d="m13.5 14.5 3.5 3.5 3.5-3.5"/>',
  log: '<path d="M3.5 12a8.5 8.5 0 1 0 2.7-6.2"/><path d="M3 4v4.5h4.5"/><path d="M12 7.5V12l3 2"/>',
  setup: '<path d="M4 7h9"/><path d="M19 7h1"/><circle cx="16" cy="7" r="2.5"/><path d="M4 17h1"/><path d="M11 17h9"/><circle cx="8" cy="17" r="2.5"/>',
  down: '<path d="m6 9 6 6 6-6"/>', find: '<circle cx="11" cy="11" r="6.5"/><path d="m20 20-4.2-4.2"/>', save: '<path d="M12 4v11"/><path d="m7.5 11 4.5 4.5 4.5-4.5"/><path d="M5 20h14"/>', x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>', back: '<path d="m14 6-6 6 6 6"/>', ai: '<path d="M12 3.5 13.8 9l5.7 2-5.7 2L12 18.5 10.2 13 4.5 11l5.7-2Z"/><path d="M19 16v4"/><path d="M17 18h4"/>',
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  check: '<path d="m5 12.5 4.5 4.5 9.5-10"/>',
}
function svg(name, size = 18) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon, 16))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
/** `put` for an element that has no id. */
const fill = (el, ...children) => el.replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(failText(e), { error: true, ms: 6000 })

// The look of this screen's buttons, icons and messages.
// lucide (ISC)
const ICONS = {
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))

let sayTimer
const unsay = () => { clearTimeout(sayTimer); put('say') }
/** A line at the bottom of the screen. `act` is one thing to do about it, a text and what it does, and takes the line away itself.
 * An error stays until the person closes it or goes on, and closing it leads back to where they were. */
function say(text, { error = false, act = null } = {}) {
  unsay()
  const from = document.activeElement
  put('say', h('div', { class: 'said' }, h('span', {}, text),
    act && btn(...act), error && icoBtn('x', t('error.close'), () => { unsay(); from.focus() })))
  if (!error) sayTimer = setTimeout(unsay, act ? 8000 : 4000)
}
const sayError = (e) => say(errorText(e), { error: true })

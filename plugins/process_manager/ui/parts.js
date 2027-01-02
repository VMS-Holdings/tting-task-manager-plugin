// What the screens and the widget of this plugin share: numbers, elements and the window over the screen.
const toast = (text, level = 'ok') => post({ kind: 'toast', text, level })
/** What the app itself refuses has no key of this plugin. */
const failText = (e) => /turned off/.test(String(e?.message)) ? t('error.no_permission') : errorText(e)

// ---------- numbers and days ----------
const num = (n, d = 1) => new Intl.NumberFormat(lang, { maximumFractionDigits: d }).format(n)
const percent = (v) => v == null ? '-' : `${num(v, v >= 99.95 ? 0 : 1)}%`
const UNITS = ['B', 'KB', 'MB', 'GB', 'TB']
/** Disks are sold, and shown by macOS and Linux, in units of 1,000; memory and what programs use in 1,024. */
function size(v, step = 1024) {
  if (v == null) return '-'
  let i = 0
  while (v >= 1000 && i < UNITS.length - 1) { v /= step; i++ }
  return `${num(v, i > 1 && v < 100 ? 1 : 0)} ${UNITS[i]}`
}
/** Bytes a second. Next to nothing is a dash, so the busy ones stand out. */
const speed = (v) => v == null || v < 1024 ? '-' : `${size(v)}/s`
const clock = (at) => new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(at)
const moment = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)

// ---------- elements ----------
function svg(name, size = 16) {
  const box = h('span', { class: 'ico', 'aria-hidden': 'true' })
  box.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return box
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const input = (k, value, oninput, extra = {}) => h('input', { value: value ?? '', 'data-k': k, autocomplete: 'off', oninput: (e) => oninput(e.target.value), ...extra })
const segments = (label, value, options, onpick) => h('div', { class: 'segments', role: 'group', 'aria-label': label },
  options.map(([v, text]) => h('button', { type: 'button', 'aria-pressed': String(v === value), onclick: () => onpick(v) }, text)))

// ---------- a window over the screen ----------
/** The open windows: `again` draws one anew, `settle` closes it when what it is about has ended. */
const WINDOWS = new Set()
/** Shows `view()` in a window under `title()`. `again()` draws it anew, `shut()` closes it. */
function popup(title, view, foot, settle, w = 460) {
  const from = document.activeElement
  const head = h('header'), body = h('div', { class: 'popbody' }), feet = h('footer')
  const shut = () => { scrim.remove(); WINDOWS.delete(me); removeEventListener('keydown', key, true); from?.isConnected && from.focus({ preventScroll: true }) }
  const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); shut() } }
  const again = () => {
    box.setAttribute('aria-label', title())
    head.replaceChildren(h('h2', {}, title()), icoBtn('x', t('common.close'), shut))
    body.replaceChildren(...[view()].flat().filter(Boolean))
    feet.replaceChildren(...foot())
  }
  const box = h('div', { class: 'pop', role: 'dialog', 'aria-modal': 'true', style: `max-width:${w}px` }, head, body, feet)
  const scrim = h('div', { class: 'scrim', onpointerdown: (e) => { if (e.target === e.currentTarget) shut() } }, box)
  const me = { again, settle }
  addEventListener('keydown', key, true)
  again()
  WINDOWS.add(me)
  byId('app').append(scrim)
  feet.querySelector('button')?.focus()
  return { again, shut }
}

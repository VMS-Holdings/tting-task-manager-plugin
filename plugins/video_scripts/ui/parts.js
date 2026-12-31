// The look and the behavior all screens of this plugin share: icons, buttons, messages, dialogs and fields that save themselves.
// lucide (ISC)
const ICONS = {
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  search: '<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>',
  sparkles: '<path d="M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z"/><path d="M20 2v4"/><path d="M22 4h-4"/><circle cx="4" cy="20" r="2"/>',
  lightbulb: '<path d="M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5"/><path d="M9 18h6"/><path d="M10 22h4"/>',
  'thumbs-up': '<path d="M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88"/><path d="M7 10v12"/>',
  'thumbs-down': '<path d="M9 18.12 10 14H4.17a2 2 0 0 1-1.92-2.56l2.33-8A2 2 0 0 1 6.5 2H20a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2.76a2 2 0 0 0-1.79 1.11L12 22a3.13 3.13 0 0 1-3-3.88"/><path d="M17 14V2"/>',
  'layout-grid': '<rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="14" y="3" rx="1"/><rect width="7" height="7" x="14" y="14" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/>',
  'table-2': '<path d="M3 9h18"/><path d="M9 3v18"/><rect x="3" y="3" width="18" height="18" rx="2"/>',
  'columns-3': '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="M15 3v18"/>',
  'scroll-text': '<path d="M15 12h-5"/><path d="M15 8h-5"/><path d="M19 17V5a2 2 0 0 0-2-2H4"/><path d="M8 21h12a2 2 0 0 0 2-2v-1a1 1 0 0 0-1-1H11a1 1 0 0 0-1 1v1a2 2 0 1 1-4 0V5a2 2 0 1 0-4 0v2a1 1 0 0 0 1 1h3"/>',
  mic: '<path d="M12 19v3"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><rect x="9" y="2" width="6" height="13" rx="3"/>',
  'users-round': '<path d="M14 21a6 6 0 0 0-12 0"/><path d="M22 17a6 6 0 0 0-6-6 4 4 0 1 0-3.2-6.4"/><circle cx="8" cy="11" r="4"/>',
  'panels-top-left': '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/><path d="M9 21V9"/>',
  'settings-2': '<path d="M14 17H5"/><path d="M19 7h-9"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/>',
  'chevron-down': '<path d="m6 9 6 6 6-6"/>',
  'chevron-left': '<path d="m15 18-6-6 6-6"/>',
  'chevron-right': '<path d="m9 18 6-6-6-6"/>',
  'chevron-up': '<path d="m18 15-6-6-6 6"/>',
  'panel-left': '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>',
  menu: '<path d="M4 5h16"/><path d="M4 12h16"/><path d="M4 19h16"/>',
  'arrow-left': '<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>',
  'arrow-right': '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
  'undo-2': '<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11"/>',
  star: '<path d="M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.12 2.12 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.12 2.12 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.12 2.12 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.12 2.12 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.12 2.12 0 0 0 1.597-1.16z"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  download: '<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>',
  ellipsis: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
  'send-horizontal': '<path d="M22 12H6"/><path d="M3.1 5.43a1 1 0 0 1 1.28-1.35l17 7a1 1 0 0 1 0 1.84l-17 7a1 1 0 0 1-1.28-1.35l2.5-5.28a3 3 0 0 0 0-2.58z"/>',
  paperclip: '<path d="m16 6-8.414 8.586a2 2 0 0 0 2.829 2.829l8.414-8.586a4 4 0 1 0-5.657-5.657l-8.379 8.551a6 6 0 1 0 8.485 8.485l8.379-8.551"/>',
  link: '<path d="m11 6 1.5-1.5a5 5 0 0 1 8.415 3.51A5 5 0 0 1 19.5 11.5L18 13"/><path d="m13 18-1.5 1.5a5 5 0 0 1-8.415-3.51A5 5 0 0 1 4.5 12.5L6 11"/><path d="m9 15 6-6"/>',
  'file-up': '<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/><path d="M12 12v6"/><path d="m15 15-3-3-3 3"/>',
  'file-text': '<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/>',
  'book-open': '<path d="M12 5v16"/><path d="M20.001 19A2 2 0 0 0 22 17V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2 5 5 0 0 1 4-2z"/>',
  play: '<path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/>',
  pause: '<rect x="14" y="3" width="5" height="18" rx="1"/><rect x="5" y="3" width="5" height="18" rx="1"/>',
  'rotate-ccw': '<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>',
  minus: '<path d="M5 12h14"/>',
  bold: '<path d="M6 12h9a4 4 0 0 1 0 8H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h7a4 4 0 0 1 0 8"/>',
  italic: '<line x1="19" x2="10" y1="4" y2="4"/><line x1="14" x2="5" y1="20" y2="20"/><line x1="15" x2="9" y1="4" y2="20"/>',
  'heading-2': '<path d="M4 12h8"/><path d="M4 18V6"/><path d="M12 18V6"/><path d="M21 18h-4c0-4 4-3 4-6 0-1.5-2-2.5-4-1"/>',
  quote: '<path d="M16 3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2 1 1 0 0 1 1 1v1a2 2 0 0 1-2 2 1 1 0 0 0-1 1v2a1 1 0 0 0 1 1 6 6 0 0 0 6-6V5a2 2 0 0 0-2-2z"/><path d="M5 3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2 1 1 0 0 1 1 1v1a2 2 0 0 1-2 2 1 1 0 0 0-1 1v2a1 1 0 0 0 1 1 6 6 0 0 0 6-6V5a2 2 0 0 0-2-2z"/>',
  list: '<path d="M3 5h.01"/><path d="M3 12h.01"/><path d="M3 19h.01"/><path d="M8 5h13"/><path d="M8 12h13"/><path d="M8 19h13"/>',
  'list-ordered': '<path d="M11 5h10"/><path d="M11 12h10"/><path d="M11 19h10"/><path d="M4 4h1v5"/><path d="M4 9h2"/><path d="M6.5 20H3.4c0-1 2.6-1.925 2.6-3.5a1.5 1.5 0 0 0-2.6-1.02"/>',
  'wand-sparkles': '<path d="m21.64 3.64-1.28-1.28a1.21 1.21 0 0 0-1.72 0L2.36 18.64a1.21 1.21 0 0 0 0 1.72l1.28 1.28a1.2 1.2 0 0 0 1.72 0L21.64 5.36a1.2 1.2 0 0 0 0-1.72"/><path d="m14 7 3 3"/><path d="M5 6v4"/><path d="M19 14v4"/><path d="M10 2v2"/><path d="M7 8H3"/><path d="M21 16h-4"/><path d="M11 3H9"/>',
  'trash-2': '<path d="M10 11v6"/><path d="M14 11v6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  pencil: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>',
  'calendar-days': '<path d="M8 2v3"/><path d="M16 2v3"/><rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18"/><path d="M8 13h.01"/><path d="M12 13h.01"/><path d="M16 13h.01"/><path d="M8 17h.01"/><path d="M12 17h.01"/><path d="M16 17h.01"/>',
  clapperboard: '<path d="m12.296 3.464 3.02 3.956"/><path d="M20.2 6 3 11l-.9-2.4c-.3-1.1.3-2.2 1.3-2.5l13.5-4c1.1-.3 2.2.3 2.5 1.3z"/><path d="M3 11h18v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="m6.18 5.276 3.1 3.899"/>',
  'external-link': '<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>',
  'message-square': '<path d="M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z"/>',
  'triangle-alert': '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  'circle-check': '<circle cx="12" cy="12" r="10"/><path d="m16 9-5.5 5.5L8 12"/>',
  globe: '<circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/>',
  layers: '<path d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z"/><path d="M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12"/><path d="M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17"/>',
  timer: '<line x1="10" x2="14" y1="2" y2="2"/><line x1="12" x2="15" y1="14" y2="11"/><circle cx="12" cy="14" r="8"/>',
  square: '<rect width="18" height="18" x="3" y="3" rx="2"/>',
  clock: '<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>',
  video: '<path d="m16 13 5.223 3.482a.5.5 0 0 0 .777-.416V7.87a.5.5 0 0 0-.752-.432L16 10.5"/><rect x="2" y="6" width="14" height="12" rx="2"/>',
  'refresh-cw': '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
  circle: '<circle cx="12" cy="12" r="10"/>',
  'grip-vertical': '<circle cx="9" cy="12" r="1"/><circle cx="9" cy="5" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="19" r="1"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
/** A drawing of our own, given as SVG text without anything a person wrote. */
function art(markup, cls = 'art') {
  const span = h('span', { class: cls, 'aria-hidden': 'true' })
  span.innerHTML = markup
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `btn('text', press, 'main small', { icon: 'plus', busy, id })` */
const btn = (text, onclick, cls = '', { icon, busy = false, ...extra } = {}) =>
  h('button', { class: `btn ${cls}`, type: 'button', onclick, ...extra, disabled: extra.disabled || busy }, busy ? spin() : icon && svg(icon), h('span', {}, text))
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const field = (label, input, hint) => h('label', { class: 'field' }, h('span', {}, label), input, hint && h('small', { class: 'hint' }, hint))
/** `options`: [[value, text]] or [{ label, options: [[value, text]] }] */
const pick = (label, value, options, onchange, extra = {}) => {
  const one = ([v, text]) => h('option', { value: v, selected: String(v) === String(value) }, text)
  return h('select', { 'aria-label': label, onchange: (e) => onchange(e.target.value, e.target), ...extra }, options.map((o) => (Array.isArray(o) ? one(o) : h('optgroup', { label: o.label }, o.options.map(one)))))
}
const onOff = (text, on, onclick, extra = {}) => h('button', { class: 'switch', type: 'button', role: 'switch', 'aria-checked': on, onclick, ...extra }, h('i'), text)
const STATUS = ['new', 'considering', 'scripted', 'archived']
const tag = (status) => h('span', { class: `tag ${status}` }, t(`status.${status}`))

/** A key that belongs to a character being composed. WebKit ends the composing before it tells of the Enter that ended it. */
const inLetter = (e) => e.isComposing || e.keyCode === 229

// ---------- how things are written ----------
const day = (ms) => new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'short', day: 'numeric' }).format(ms)
/** `{ count, unit }` as the server measures it: "489자", "1,280 words". */
const amount = (m) => t(`count.${m.unit}`, { n: m.count })
/** The heading a list puts a day under: today, yesterday, this month, or the month. By the midnight of this computer. */
function dayGroup(ms, now = Date.now()) {
  const d = new Date(ms), n = new Date(now), start = (x, back = 0) => new Date(x.getFullYear(), x.getMonth(), x.getDate() - back).getTime()
  if (start(d) >= start(n)) return t('day.today')
  if (start(d) === start(n, 1)) return t('day.yesterday')
  if (d.getFullYear() === n.getFullYear() && d.getMonth() === n.getMonth()) return t('day.month')
  return new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(ms)
}
/** [[heading, rows]] of rows that are the newest first. */
function byDay(rows, at = (r) => r.updated) {
  const out = []
  for (const r of rows) {
    const g = dayGroup(at(r))
    if (out.at(-1)?.[0] !== g) out.push([g, []])
    out.at(-1)[1].push(r)
  }
  return out
}

// ---------- a line at the bottom right ----------
let sayTimer
/** `act`: [text, work], such as an undo. It stays 8 seconds then. */
function say(text, { error = false, act = null, ms = act ? 8000 : 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'told' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'small', { id: 'undo' })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { style: 'position:fixed;left:-9999px', 'aria-hidden': 'true' })
    box.value = text
    document.body.append(box)
    box.select()
    document.execCommand('copy')
    box.remove()
  }
  say(t('common.copied'))
}

// ---------- what lies over the screen ----------
/** The open ones, the topmost last: { node, close, key } */
const LAYERS = []
/**
 * Opens a dialog, a side panel or a small menu. `make(layer)` gives its content and is called again by `layer.draw()`.
 * Escape, the ground behind it and `layer.close()` close it, unless `leave()` answers false. The focus goes in, and back afterwards.
 */
function open(make, { cls = 'dialog', label, leave = null, closed = null, shade = true, focus = true } = {}) {
  const from = document.activeElement
  const box = h(cls.startsWith('panel') ? 'aside' : 'section', { class: cls, role: 'dialog', 'aria-modal': shade, 'aria-label': label, tabindex: -1 })
  const node = h('div', { class: 'layer' }, shade && h('div', { class: 'shade', onclick: () => layer.close() }), box)
  const layer = {
    node, box, key: null,
    draw() { drawAround(() => box.replaceChildren(...[make(layer)].flat(Infinity).filter((c) => c != null && c !== false))) },
    async close(sure = false) {
      if (!LAYERS.includes(layer) || (!sure && leave && !(await leave()))) return false
      LAYERS.splice(LAYERS.indexOf(layer), 1)
      node.remove()
      closed?.()
      if (from?.isConnected) from.focus({ preventScroll: true })
      return true
    },
  }
  LAYERS.push(layer)
  byId('over').append(node)
  layer.draw()
  if (focus) (box.querySelector('[autofocus]') ?? box).focus({ preventScroll: true })
  return layer
}
/** The top of a dialog: its title and the button that closes it. */
const dialogTop = (layer, title) => h('header', { class: 'line' }, h('h2', { class: 'gap' }, title), icoBtn('x', t('common.close'), () => layer.close()))
/** A menu under `button`. `items`: [[text, work, { icon, danger, disabled }]] */
function menuAt(button, items) {
  const r = button.getBoundingClientRect()
  const layer = open((l) => items.filter(Boolean).map(([text, work, o = {}]) => h('button', { class: 'item' + (o.danger ? ' danger' : ''), type: 'button', role: 'menuitem', disabled: o.disabled, 'aria-current': o.on ? 'true' : null, onclick: () => { l.close(true); work() } }, o.icon && svg(o.icon), h('span', {}, text))), { cls: 'pop', label: button.getAttribute('aria-label') ?? button.textContent })
  layer.node.querySelector('.shade').classList.add('clear')
  const w = layer.box.offsetWidth, tall = layer.box.offsetHeight
  layer.box.style.left = `${Math.max(8, Math.min(r.left, innerWidth - w - 8))}px`
  layer.box.style.top = `${r.bottom + 4 + tall > innerHeight - 8 ? Math.max(8, r.top - tall - 4) : r.bottom + 4}px`
  layer.box.querySelector('button:not(:disabled)')?.focus()
  layer.key = (e) => {
    const all = [...layer.box.querySelectorAll('button:not(:disabled)')], n = all.indexOf(document.activeElement)
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all.at((n + (e.key === 'ArrowDown' ? 1 : -1)) % all.length)?.focus() }
  }
  return layer
}
/** Keeps Tab inside the topmost layer. */
function holdTab(e, box) {
  const all = [...box.querySelectorAll('button, input, select, textarea, a[href], [tabindex="0"], [contenteditable="true"]')].filter((x) => !x.disabled && x.offsetParent)
  if (!all.length) return
  const edge = e.shiftKey ? all[0] : all.at(-1)
  if (document.activeElement === edge || !box.contains(document.activeElement)) { e.preventDefault(); (e.shiftKey ? all.at(-1) : all[0]).focus() }
}

// ---------- fields that save themselves ----------
/**
 * Saves the fields of one row 0.6 seconds after the last key, and with `flush()` when a field is left. The server keeps what
 * was changed elsewhere in other fields. For the same field it says what is there now, and the person chooses: `clashes`.
 * `method` takes { id, rev, was, set } and answers { row, clashes }.
 * `told(state)`: 'saving' | 'saved' | 'unsaved' | 'gone' | 'clash'. `extra` goes with every call.
 */
function keeper(method, row, { told = () => {}, saved = () => {}, extra = {} } = {}) {
  const typed = new Map()
  let timer = null, running = null
  const k = {
    row, clashes: {},
    value: (name) => (typed.has(name) ? typed.get(name) : k.row[name]),
    dirty: () => typed.size > 0,
    set(name, value, { now = false } = {}) {
      if (JSON.stringify(value) === JSON.stringify(k.row[name])) typed.delete(name)
      else typed.set(name, value)
      clearTimeout(timer)
      if (typed.size) timer = setTimeout(k.flush, now ? 0 : 600)
    },
    /** What was read again. What the person typed stays, and a field both changed becomes a question. */
    take(next) {
      if (next.rev < k.row.rev) return
      const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)
      for (const n of typed.keys()) {
        if (same(next[n], k.row[n]) || same(next[n], typed.get(n))) continue
        k.clashes[n] = next[n]
        next = { ...next, [n]: k.row[n] }
      }
      k.row = next
    },
    /** 'mine' puts the person's text over the other one, 'theirs' gives it up. */
    settle(name, whose) {
      const theirs = k.clashes[name]
      delete k.clashes[name]
      k.row = { ...k.row, [name]: theirs }
      if (whose === 'theirs') typed.delete(name)
      return k.flush()
    },
    async flush() {
      clearTimeout(timer)
      if (running) { await running; return k.flush() }
      const names = [...typed.keys()].filter((n) => !(n in k.clashes))
      if (!names.length) return true
      const sent = Object.fromEntries(names.map((n) => [n, typed.get(n)]))
      const was = Object.fromEntries(names.map((n) => [n, k.row[n]]))
      told('saving')
      running = Promise.race([call(method, { ...extra, id: k.row.id, rev: k.row.rev, was, set: sent }), new Promise((_, no) => setTimeout(() => no(new Error('error.storage')), 15000))])
      try {
        const got = await running
        running = null
        k.row = got.row
        k.clashes = { ...k.clashes, ...got.clashes }
        for (const n of names) if (!(n in k.clashes) && JSON.stringify(typed.get(n)) === JSON.stringify(sent[n])) typed.delete(n)
        for (const n of Object.keys(got.clashes ?? {})) k.row = { ...k.row, [n]: was[n] }
        const field = document.activeElement
        if (isTypedIn(field) && names.some((n) => !(n in k.clashes) && String(sent[n] ?? '') === field.value)) TYPED.saved(field)
        saved(got)
        told(Object.keys(k.clashes).length ? 'clash' : 'saved')
        return true
      } catch (e) {
        running = null
        const gone = /error\.gone/.test(String(e?.message))
        told(gone ? 'gone' : 'unsaved')
        if (!gone && !/error\.storage/.test(String(e?.message))) sayError(e)
        return false
      }
    },
  }
  return k
}
/** Under a field: what it became elsewhere, and whose text stays. */
const clashOf = (k, name, redraw, shown = (v) => v) => name in k.clashes && h('div', { class: 'note', role: 'alert' },
  h('span', {}, t('clash.changed', { value: shown(k.clashes[name]) || t('clash.empty') })),
  btn(t('clash.mine'), async () => { await k.settle(name, 'mine'); redraw() }, 'small'),
  btn(t('clash.theirs'), async () => { await k.settle(name, 'theirs'); redraw() }, 'small'))
/** The small word beside a title. 'saved' goes away after 2.5 seconds. */
function saveWord(again) {
  const box = h('span', { class: 'hint saveword', role: 'status' })
  let timer
  return {
    box,
    show(state) {
      clearTimeout(timer)
      box.replaceChildren(...(state === 'saving' ? [t('common.saving')] : state === 'saved' ? [t('common.saved')] : state === 'unsaved' ? [t('common.unsaved'), btn(t('common.resend'), again, 'small')] : []))
      if (state === 'saved') timer = setTimeout(() => box.replaceChildren(), 2500)
    },
  }
}

// ---------- files ----------
const inTime = (work, ms, otherwise) => Promise.race([work, new Promise((r) => setTimeout(() => r(otherwise), ms))])
/** Puts a file the server made into the person's downloads. The preview does not answer, so it is not waited for. */
const saveFile = (file) => inTime(request('save_file', { file }), 4000, { name: file.split('/').pop() })
/** What the server reads a chosen file from: a path the app gave it, or its content where there is no app. */
async function fileFor(file) {
  if (file.path) return { name: file.name, path: file.path }
  const got = await inTime(request('import_files', { files: [file], x: 0, y: 0 }).catch(() => null), 1500, null)
  if (got?.items?.[0]?.path) return { name: file.name, path: got.items[0].path }
  const data = await new Promise((yes, no) => { const r = new FileReader(); r.onload = () => yes(r.result.split(',')[1]); r.onerror = no; r.readAsDataURL(file) })
  return { name: file.name, data }
}

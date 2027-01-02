// Buttons, pictures, windows and menus that every screen here uses.
// Drawn for this plugin on a 24 grid.
const ICONS = {
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m21 21-4.3-4.3"/>',
  plus: '<path d="M5 12h14M12 5v14"/>',
  spark: '<path d="M12 3l1.9 5.6a2 2 0 0 0 1.3 1.3L21 12l-5.8 2.1a2 2 0 0 0-1.3 1.3L12 21l-1.9-5.6a2 2 0 0 0-1.3-1.3L3 12l5.800-2.1a2 2 0 0 0 1.3-1.3z"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M19 12a7 7 0 0 0-.1-1.2l2-1.5-2-3.400-2.300 1a7 7 0 0 0-2-1.200L14.200 3H9.800l-.4 2.700a7 7 0 0 0-2 1.200l-2.300-1-2 3.400 2 1.500a7 7 0 0 0 0 2.400l-2 1.500 2 3.400 2.300-1a7 7 0 0 0 2 1.200l.4 2.700h4.400l.4-2.700a7 7 0 0 0 2-1.200l2.300 1 2-3.400-2-1.500q.1-.6.1-1.200z"/>',
  filter: '<path d="M4 6h16M7 12h10M10 18h4"/>',
  sort: '<path d="M7 4v16M3.500 16.500 7 20l3.500-3.500M14 6h7M14 12h5M14 18h3"/>',
  board: '<rect x="3" y="4" width="5" height="16" rx="1.500"/><rect x="10" y="4" width="5" height="11" rx="1.500"/><rect x="17" y="4" width="4" height="7" rx="1.500"/>',
  table: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M3 15h18M9 10v10"/>',
  sum: '<path d="M4 20V10M10 20V4M16 20v-8M21 20H3"/>',
  steps: '<path d="M4 7h9l3 5-3 5H4l3-5z"/><path d="M17 7l3 5-3 5"/>',
  left: '<path d="m15 6-6 6 6 6"/>',
  right: '<path d="m9 6 6 6-6 6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  up: '<path d="m18 15-6-6-6 6"/>',
  cal: '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/>',
  build: '<path d="M4 21V5a1 1 0 0 1 1-1h8a1 1 0 0 1 1 1v16M14 10h5a1 1 0 0 1 1 1v10M2 21h20M8 8h2M8 12h2M8 16h2"/>',
  person: '<circle cx="12" cy="8" r="4"/><path d="M4.500 21c.6-4.500 3.400-7 7.500-7s6.900 2.500 7.500 7"/>',
  note: '<path d="M5 3h14v11l-6 7H5z"/><path d="M13 21v-7h6M8 8h8M8 12h4"/>',
  call: '<path d="M5 3h4l2 5-2.500 1.800a12 12 0 0 0 5.700 5.700L16 13l5 2v4a2 2 0 0 1-2 2A16 16 0 0 1 3 5a2 2 0 0 1 2-2z"/>',
  meeting: '<circle cx="9" cy="8" r="3.500"/><path d="M2.500 20c.5-4 3-6 6.500-6s6 2 6.500 6M16 5a3.500 3.500 0 0 1 0 6.500M18 14.500c2 .8 3.200 2.600 3.500 5.500"/>',
  message: '<path d="M4 5h16v11H10l-5 4v-4H4z"/>',
  task: '<path d="m4 7 2 2 3-4M4 16l2 2 3-4M13 7h8M13 16h8"/>',
  auto: '<circle cx="12" cy="12" r="2.500"/><path d="M12 3v6.500M12 14.500V21"/>',
  mail: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m4 7 8 6 8-6"/>',
  peek: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M14 4v16"/>',
  glass: '<path d="M6 3h12M6 21h12M7 3c0 5 10 6 10 11v7M17 3c0 5-10 6-10 11v7"/>',
  dots: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
  grip: '<path d="M9 5v.01M15 5v.01M9 12v.01M15 12v.01M9 19v.01M15 19v.01"/>',
  copy: '<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>',
  redo: '<path d="M20 5v5h-5M19.500 10A8 8 0 1 0 20 14"/>',
  check: '<path d="m5 12.500 4.500 4.500L19 7"/>',
  clip: '<path d="m20 11-8.500 8.500a5 5 0 0 1-7-7L13 4a3.500 3.500 0 0 1 5 5l-8.500 8.500a2 2 0 0 1-3-3L14 7"/>',
  pin: '<path d="M9 3h6l-1 7 3 3H7l3-3zM12 13v8"/>',
  wide: '<path d="M9 3H3v6M15 21h6v-6M3 3l7 7M21 21l-7-7"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.500 2"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6"/>',
  pen: '<path d="m4 20 1-5L16 4l4 4L9 19z"/><path d="m13.500 6.500 4 4"/>',
  save: '<path d="M12 3v12M7 10l5 5 5-5M4 21h16"/>',
  file: '<path d="M6 3h8l5 5v13H6zM14 3v5h5"/>',
  link: '<path d="M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1"/>',
  bang: '<path d="M12 4 2.500 20h19zM12 10v4M12 17v.01"/>',
  repeat: '<path d="M4 11V9a3 3 0 0 1 3-3h13l-3-3M20 13v2a3 3 0 0 1-3 3H4l3 3"/>',
  bell: '<path d="M6 16V10a6 6 0 0 1 12 0v6l2 2H4zM10 21h4"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `text` may be a list of pictures and words. `cls`: accent · ai · quiet · small · danger. */
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { type: 'button', 'aria-label': label, title: label, onclick, ...extra, class: 'icon ' + (extra.class ?? '') }, svg(icon, extra.class?.includes('small') ? 15 : 17))
const pill = (text, cls = '') => h('span', { class: 'pill ' + cls }, text)
const field = (label, control, { must = false, bad = null } = {}) => h('label', { class: 'field' }, h('span', { class: must ? 'must' : '' }, label), control, bad && h('span', { class: 'bad' }, bad))
/** The round or square mark in front of a contact, a company or a deal. */
function face(kind, name, big = false) {
  const cls = `face ${kind === 'contact' ? '' : kind} ${big ? 'big' : ''}`
  if (kind === 'contact') return h('span', { class: cls, 'aria-hidden': 'true' }, name ? initials(name) : svg('person', big ? 22 : 14))
  return h('span', { class: cls, 'aria-hidden': 'true' }, svg(kind === 'company' ? 'build' : 'steps', big ? 22 : 14))
}
function initials(name) {
  const words = name.trim().split(/\s+/)
  const pick = words.length > 1 && /^[\p{Script=Latin}]/u.test(name) ? words[0][0] + words.at(-1)[0] : [...name].slice(0, 2).join('')
  return pick.toUpperCase()
}
const kindMark = (type) => h('span', { class: 'kind ' + type, 'aria-hidden': 'true' }, svg(type, 13))
const nothing = (title, body, ...actions) => h('div', { class: 'nothing' }, h('h2', {}, title), body && h('p', {}, body), actions.length > 0 && h('div', { class: 'row' }, actions))

// ---------- messages ----------
let sayTimer
/** A line at the bottom of the screen, with things to do about it: `acts: [[text, work], …]`. */
function say(text, { error = false, acts = [], ms = error ? 6000 : 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), acts.map(([words, work]) => btn(words, () => { close(); work() }, 'small')), icoBtn('x', t('do.close'), close, { class: 'small' })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true })
const undoable = (text, batch, acts = []) => say(text, { acts: [...acts, ...(batch ? [[t('do.undo'), () => undo(batch)]] : [])], ms: 10_000 })

// ---------- layers: windows, panels over the page and menus ----------
/** The open ones, the topmost last: `{ node, close, back }`. Escape and a press outside ask the topmost to close. */
const LAYERS = []
/** Screens put themselves in here: `PAGES[name]` and `PANELS[name]` are `{ load(g), draw(g, data) }`. */
const PAGES = {}
const PANELS = {}
function layer(node, { close, focus } = {}) {
  const mine = { node, back: document.activeElement, close: close ?? (() => mine.remove()) }
  mine.remove = () => {
    const at = LAYERS.indexOf(mine)
    if (at < 0) return
    LAYERS.splice(at, 1)
    node.remove()
    if (mine.back?.isConnected && !document.activeElement?.closest('#layers')) mine.back.focus({ preventScroll: true })
  }
  LAYERS.push(mine)
  byId('layers').append(node)
  const first = focus === undefined ? node.querySelector('input:not([type=checkbox]), textarea, select, button') : focus
  first?.focus({ preventScroll: true })
  return mine
}
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing || !LAYERS.length) return
  e.preventDefault()
  e.stopPropagation()
  LAYERS.at(-1).close('escape')
}, true)
/** True when nothing was written or the person lets it go. */
const mayDiscard = async (dirty) => !dirty || confirmAsk(t('discard.title'), t('discard.body'), t('discard.yes'), true)
/**
 * A window in the middle. `draw(win)` gives `{ title, body, foot }`; `win.redraw()` draws it again and leaves the cursor where it was.
 * `dirty()` says whether closing loses something. `size`: '' (560) · mid (720) · wide (860).
 */
function openWindow(draw, { size = '', dirty = () => false, onclose } = {}) {
  const box = h('section', { class: 'window ' + size, role: 'dialog', 'aria-modal': 'true' })
  const scrim = h('div', { class: 'scrim', onpointerdown: (e) => { if (e.target === scrim) win.close() } }, box)
  const win = {
    box,
    redraw: () => drawAround(fill),
    async close() { if (await mayDiscard(dirty())) win.done() },
    done() { own.remove(); onclose?.() },
  }
  const fill = () => {
    const { title, body, foot } = draw(win)
    box.setAttribute('aria-label', typeof title === 'string' ? title : '')
    box.replaceChildren(h('header', {}, h('h2', { class: 'gap' }, title), icoBtn('x', t('do.close'), () => win.close())), h('div', { class: 'in', id: 'window-in' }, body), ...(foot ? [h('footer', {}, foot)] : []))
  }
  fill()
  const own = layer(scrim, { close: () => win.close(), focus: box.querySelector('.in input:not([type=checkbox], [type=radio]), .in textarea, .in select') ?? box.querySelector('footer button') ?? box.querySelector('button') })
  return win
}
/** Puts a floating box next to `anchor` (an element, or a point `{ x, y }`) and keeps it on the screen. */
function place(node, anchor) {
  const r = anchor.getBoundingClientRect?.() ?? { left: anchor.x, right: anchor.x, top: anchor.y, bottom: anchor.y }
  const { width, height } = node.getBoundingClientRect()
  node.style.left = `${Math.max(8, Math.min(r.left, innerWidth - width - 8))}px`
  node.style.top = `${r.bottom + 4 + height > innerHeight - 8 ? Math.max(8, r.top - height - 4) : r.bottom + 4}px`
}
/** A small box at `anchor` that a press outside closes. Gives the layer: `.remove()` closes it. */
function popover(anchor, content, { cls = '', label = t('do.choose'), role = 'dialog', onclose } = {}) {
  const node = h('div', { class: 'menu ' + cls, role, 'aria-label': label }, content)
  const away = (e) => { if (!node.contains(e.target) && LAYERS.at(-1) === own) own.close() }
  const own = layer(node, { close: () => { own.remove(); onclose?.() } })
  const remove = own.remove
  own.remove = () => { removeEventListener('pointerdown', away, true); remove() }
  place(node, anchor)
  setTimeout(() => addEventListener('pointerdown', away, true))
  return own
}
/** `items`: `{ text, icon, danger, disabled, on, work }`, `null` for a line, `{ label }` for a heading. `on` marks what is chosen. */
function menu(anchor, items) {
  const own = popover(anchor, items.filter((x) => x !== false && x !== undefined).map((x) => {
    if (!x) return h('hr')
    if (x.label) return h('div', { class: 'label' }, x.label)
    const chosen = x.on === undefined ? {} : { role: 'menuitemradio', 'aria-checked': !!x.on }
    return h('button', { class: 'item' + (x.danger ? ' danger' : ''), type: 'button', role: 'menuitem', disabled: x.disabled, onclick: () => { own.remove(); x.work() }, ...chosen }, x.icon && svg(x.icon, 15), h('span', { class: 'gap' }, x.text), x.on && svg('check', 14))
  }), { role: 'menu' })
  own.node.addEventListener('keydown', (e) => {
    const way = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!way) return
    e.preventDefault()
    const all = [...own.node.querySelectorAll('.item:not(:disabled)')]
    all.at((all.indexOf(document.activeElement) + way + all.length) % all.length)?.focus()
  })
  return own
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { style: 'position:fixed;left:-9999px', 'aria-hidden': 'true' }, text)
    document.body.append(box)
    box.select()
    document.execCommand('copy')
    box.remove()
  }
  say(t('say.copied'))
}
/** Waits until the person has stopped typing. */
function later(work, ms = 220) {
  let timer
  return (...args) => { clearTimeout(timer); timer = setTimeout(() => work(...args), ms) }
}

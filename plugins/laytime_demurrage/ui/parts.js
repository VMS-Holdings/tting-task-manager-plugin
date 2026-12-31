// The elements every screen uses: icons, buttons, menus, dialogs, messages, and drawing that leaves the person where they are.
const ICONS = {
  back: '<path d="m15 18-6-6 6-6"/>', undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>', redo: '<path d="m15 14 5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>',
  dots: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>', x: '<path d="M18 6 6 18M6 6l12 12"/>', plus: '<path d="M12 5v14M5 12h14"/>',
  find: '<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>', cut: '<path d="M3 12h6M15 6h6M15 18h6M9 12c3 0 3-6 6-6M9 12c3 0 3 6 6 6"/>', minus: '<circle cx="12" cy="12" r="9"/><path d="M8 12h8"/>',
  ok: '<path d="m5 12 5 5 9-10"/>', paper: '<path d="M6 3h8l4 4v14H6z"/><path d="M9 12h6M9 16h6"/>', up: '<path d="m6 15 6-6 6 6"/>', down: '<path d="m6 9 6 6 6-6"/>', lock: '<rect x="6" y="11" width="12" height="9" rx="2"/><path d="M9 11V8a3 3 0 0 1 6 0v3"/>',
  load: '<path d="M12 22s7-7 7-12a7 7 0 1 0-14 0c0 5 7 12 7 12z" fill="currentColor" stroke="none"/><path d="M12 6v7M9 10.5l3 3 3-3" stroke="var(--panel)" stroke-width="2"/>',
  dis: '<path d="M12 21.500s6.700-6.800 6.700-11.600a6.700 6.700 0 1 0-13.400 0c0 4.800 6.700 11.600 6.700 11.600z"/><path d="M12 13V6.500M9 9l3-3 3 3"/>',
  group: '<path d="M4 6h5v5H4zM15 13h5v5h-5z"/><path d="M9 8.500h4a2 2 0 0 1 2 2v2.500"/>', spark: '<path d="M12 4l1.800 5.200L19 11l-5.200 1.800L12 18l-1.800-5.200L5 11l5.200-1.800z"/>', file: '<path d="M12 16V5M8 9l4-4 4 4M5 15v4h14v-4"/>',
}
function ic(name, size = 16) {
  const box = h('span', { class: 'ico', 'aria-hidden': true })
  box.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.800" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return box
}
const btn = (label, onclick, cls = '', props = {}) => h('button', { type: 'button', class: `btn ${cls}`, onclick, ...props }, label)
const icon = (name, label, onclick, { size = 16, ...props } = {}) => h('button', { type: 'button', class: 'icon', 'aria-label': label, title: label, onclick, ...props }, ic(name, size))
const link = (label, onclick, props = {}) => h('button', { type: 'button', class: 'link', onclick, ...props }, label)
/** When the focus is where it goes and no button is held: a redraw before that would take away what is being clicked or tabbed to. */
const settled = () => new Promise((r) => setTimeout(r)).then(() => quiet())
// WebKit gives a clicked button no focus, and the arrow keys and the way back from a dialog start from there.
for (const e of ['pointerdown', 'keydown']) addEventListener(e, () => { document.documentElement.dataset.by = e }, true)
addEventListener('click', (e) => { const b = e.target.closest?.('button'); if (b && document.activeElement !== b) b.focus({ preventScroll: true }) }, true)
/** `items` is [[value, label, props]]. A set of tabs says which is selected, any other set which is pressed. */
const seg = (label, items, value, on, tabs = false) => h('span', { class: 'seg', role: tabs ? 'tablist' : 'group', 'aria-label': label },
  items.map(([v, text, props = {}]) => h('button', { type: 'button', ...(tabs ? { role: 'tab', 'aria-selected': v === value } : { 'aria-pressed': v === value }), onclick: () => v !== value && on(v), ...props }, text)))
const options = (list, value) => list.map(([v, text]) => h('option', { value: v, selected: v === value }, text))
const spin = () => h('span', { class: 'spin', 'aria-hidden': true })
const badge = (text) => h('span', { class: 'badge' }, text)

// ---------- drawing around the person ----------
/** A press begins on one element and ends on it: nothing is drawn anew in between, or the click would be lost. */
let held = null
addEventListener('pointerdown', () => { let free; held = new Promise((r) => { free = r }); const end = () => setTimeout(() => { held = null; free() }); for (const e of ['pointerup', 'pointercancel', 'blur']) addEventListener(e, end, { once: true, capture: true }); setTimeout(end, 1500) }, true)
const quiet = async () => { while (held || TYPED.composing) { await held; await TYPED.composing } }

/** Names an element so that it is found again after the part around it was drawn anew. */
function nameOf(el) {
  if (!el || el === document.body) return null
  if (el.id) return `#${CSS.escape(el.id)}`
  const own = el.dataset.at ? `[data-at="${CSS.escape(el.dataset.at)}"]${el.dataset.part ? `[data-part="${el.dataset.part}"]` : ''}` : el.classList[0] ? `${el.tagName.toLowerCase()}.${CSS.escape(el.classList[0])}` : null
  const row = el.closest('[data-from], [data-port], [data-pool], [data-calc], [data-key]')
  if (!row || el.dataset.at) return own
  const at = Object.entries(row.dataset).filter(([k]) => ['from', 'port', 'pool', 'calc', 'key', 'of'].includes(k)).map(([k, v]) => `[data-${k}="${CSS.escape(v)}"]`).join('')
  return row === el ? at : own && `${at} ${own}`
}
let drawing = false
function keepPlace(draw) {
  const was = document.activeElement
  const name = nameOf(was)
  let range = null
  try { range = was.selectionStart == null ? null : [was.selectionStart, was.selectionEnd] } catch { /* a field without a cursor */ }
  drawing = true
  try { draw() } finally { drawing = false }
  if (!name || was.isConnected) return
  const now = document.querySelector(name)
  now?.focus({ preventScroll: true })
  if (now && range) try { now.setSelectionRange(...range) } catch { /* the same */ }
}

/** What stands on the screen by region. A region is built again when its `sig` changes; otherwise only what it bound with `live` is set anew. */
const REGIONS = {}
let LIVE = []
const live = (node, set) => { LIVE.push(() => set(node)); set(node); return node }
/** A small piece that is made again when what `key` gives has changed. */
const part = (key, make, cls = 'part') => { let was; return live(h('span', { class: cls }), (n) => { const k = JSON.stringify(key() ?? null); if (k !== was) { was = k; n.replaceChildren(...[make()].flat(Infinity).filter((c) => c != null && c !== false)) } }) }
function region(id, sig, build) {
  const box = byId(id)
  const r = REGIONS[id]
  if (r && r.box === box && r.sig === sig) return r.live.forEach((set) => set())
  const outer = LIVE
  LIVE = []
  const nodes = [build()]
  REGIONS[id] = { box, sig, live: LIVE }
  LIVE = outer
  keepPlace(() => put(id, nodes))
}

// ---------- messages ----------
let sayTimer = 0
function say(text, { act, error = false } = {}) {
  clearTimeout(sayTimer)
  put('say', h('div', { class: error ? 'toast wrong' : 'toast' }, h('span', {}, text), act && link(act[0], () => { put('say'); act[1]() })))
  sayTimer = setTimeout(() => put('say'), act || error ? 7000 : 3500)
}
const keyOf = (e) => /(error|bad)\.[a-z_]+/.exec(String(e?.message ?? e))?.[0] ?? 'error.failed'
const sayError = (e) => say(errorText(e), { error: true })

// ---------- a menu under a button ----------
let closeMenu = () => {}
/** `items` is [[label, act, danger]]; null draws a line. */
function menu(anchor, items) {
  closeMenu()
  const box = h('div', { class: 'menu', role: 'menu' }, items.filter((x) => x !== false).map((x) => (x ? h('button', { type: 'button', role: 'menuitem', class: x[2] ? 'danger' : '', onclick: () => { closeMenu(); x[1]() } }, x[0]) : h('hr'))))
  const back = nameOf(anchor)
  const away = (e) => { if (!box.contains(e.target)) closeMenu() }
  const keys = (e) => {
    const all = [...box.querySelectorAll('button')], n = all.indexOf(document.activeElement)
    if (e.key === 'ArrowDown') all[(n + 1) % all.length].focus()
    else if (e.key === 'ArrowUp') all[(n - 1 + all.length) % all.length].focus()
    else if (e.key === 'Escape' || e.key === 'Tab') closeMenu()
    else return
    e.preventDefault()
    e.stopPropagation()
  }
  closeMenu = () => {
    box.remove()
    removeEventListener('pointerdown', away, true)
    anchor.setAttribute('aria-expanded', 'false')
    const to = anchor.isConnected ? anchor : back && document.querySelector(back)
    if (!document.activeElement || document.activeElement === document.body) to?.focus({ preventScroll: true })
    closeMenu = () => {}
  }
  box.addEventListener('keydown', keys)
  document.body.append(box)
  const a = anchor.getBoundingClientRect(), b = box.getBoundingClientRect()
  box.style.left = `${Math.max(8, Math.min(a.right - b.width, innerWidth - b.width - 8))}px`
  box.style.top = `${a.bottom + b.height + 12 > innerHeight ? Math.max(8, a.top - b.height - 4) : a.bottom + 4}px`
  anchor.setAttribute('aria-expanded', 'true')
  addEventListener('pointerdown', away, true)
  box.querySelector('button')?.focus()
}

// ---------- a dialog ----------
let WIN = null
/**
 * One at a time. `body` and `foot` give what stands in it, and `drawWin` draws both again. `dirty` says whether something typed
 * would be lost; `gone` runs when it closes, such as to drop an answer that is still on its way.
 */
function openWin({ id, title, wide = false, body, foot = () => null, dirty = () => false, gone = () => {} }) {
  if (WIN) shutWin()
  WIN = { id, body, foot, dirty, gone, back: nameOf(document.activeElement) }
  put('win', h('div', { class: 'veil', onpointerdown: (e) => { if (e.target === e.currentTarget) { e.preventDefault(); leaveWin() } } },
    h('section', { class: `win ${wide ? 'wide' : ''}`, id, role: 'dialog', 'aria-modal': true, 'aria-labelledby': 'win-title', tabindex: '-1' },
      h('header', {}, h('h2', { id: 'win-title' }, title), h('span', { class: 'gap' }), icon('x', t('do.close'), leaveWin, { class: 'icon close' })),
      h('div', { class: 'in2', id: 'win-body' }), h('footer', { id: 'win-foot' }))))
  byId('app').inert = true
  drawWin()
  const box = byId(id)
  ;(box.querySelector('[data-first]') ?? box).focus()
}
function drawWin() {
  if (!WIN) return
  const at = byId('win-body').querySelector('.found, .src')?.scrollTop
  keepPlace(() => {
    put('win-body', WIN.body())
    const foot = [WIN.foot()].flat(Infinity).filter(Boolean)
    put('win-foot', foot)
    byId('win-foot').hidden = !foot.length
  })
  if (at) byId('win-body').querySelector('.found, .src')?.scrollTo({ top: at, behavior: 'instant' })
}
function shutWin() {
  const { gone, back } = WIN
  WIN = null
  gone()
  put('win')
  byId('app').inert = false
  back && document.querySelector(back)?.focus({ preventScroll: true })
}
let leaving = false
async function leaveWin() {
  if (!WIN || leaving) return
  leaving = true
  const w = WIN
  const go = !w.dirty() || await confirmAsk(t('win.leave'), t('win.leave_body'), t('win.leave_yes'), true)
  leaving = false
  if (go && WIN === w) shutWin()
}
addEventListener('keydown', (e) => {
  if (!WIN || e.isComposing) return
  if (e.key === 'Escape') { e.preventDefault(); leaveWin() }
  if (e.key !== 'Tab') return
  const all = [...byId(WIN.id).querySelectorAll('button, input, select, textarea')].filter((x) => !x.disabled && x.offsetParent)
  const [first, last] = [all[0], all.at(-1)]
  if (e.shiftKey ? document.activeElement === first || document.activeElement === byId(WIN.id) : document.activeElement === last) { e.preventDefault(); (e.shiftKey ? last : first)?.focus() }
})

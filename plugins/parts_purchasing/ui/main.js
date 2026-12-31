// The frame around the screens: the menu, going from place to place, reading and drawing again.
const TABS = ['home', 'stock', 'requests', 'quotes', 'orders', 'deliveries', 'suppliers', 'settings']
let D = null // what the open screen has read
let turn = 0

const placeNow = () => [U.tab, U.id, U.sub].filter((x) => x != null).join('/')
function take(at) {
  const [tab, id, sub] = at.split('/')
  const known = TABS.includes(tab)
  Object.assign(U, { tab: known ? tab : 'home', id: known && id ? (/^\d+$/.test(id) ? Number(id) : id) : null, sub: known && sub ? sub : null })
}
/** Opens a place such as `orders/3` or `quotes/2/compare`. A window with something not saved asks first. */
async function go(at) {
  closePop()
  if (!(await closeWins())) return
  if (at.split('/')[0] !== U.tab) D = null
  take(at)
  await show()
}

function drawNav() {
  const item = (tab) => {
    const n = F.counts[tab] ?? 0, hot = (F.hot[tab] ?? 0) > 0
    return h('button', { type: 'button', id: `nav-${tab}`, title: t('nav.' + tab), 'aria-label': n ? t('nav.with_count', { name: t('nav.' + tab), n }) : t('nav.' + tab), 'aria-current': U.tab === tab ? 'page' : null, onclick: () => go(tab) }, svg(tab), h('span', {}, t('nav.' + tab)), n > 0 && h('span', { class: 'n' + (hot ? ' hot' : '') }, comma(n)))
  }
  const ships = F.ships.filter((s) => !s.hidden || s.id === U.ship)
  put('nav', h('div', { class: 'fleet' }, svg('ship'), pick(U.ship ?? '', [['', t('nav.all_ships')], ...ships.map((s) => [s.id, s.name])], (v) => { U.ship = v ? Number(v) : null; show() }, { id: 'ship', 'aria-label': t('nav.ship') })),
    TABS.slice(0, -1).map(item), h('span', { class: 'gap' }), item('settings'))
}
function draw() {
  if (!F) return
  drawNav()
  const nodes = D === null ? h('div', { class: 'load' }, spin(), t('common.loading')) : D.failed ? h('div', { class: 'empty' }, h('p', {}, D.failed), btn(t('error.retry'), show)) : SCREENS[U.tab].draw(D, U.id, U.sub)
  put('main', nodes)
  byId('app').hidden = false
  markPlace(U.tab === 'home' ? '' : placeNow())
}
const redraw = () => drawAround(draw, false)

/** Reads the frame and the open screen. A screen may move to another place while it reads, when what was open is gone. */
async function read() {
  const mine = ++turn
  const frame = await call('frame', { ship: U.ship })
  F = frame
  if (U.ship && !F.ships.some((s) => s.id === U.ship)) U.ship = null
  const data = await SCREENS[U.tab].load(U.id, U.sub).catch((e) => { console.error(e); return { failed: errText(e) } })
  return mine === turn ? data : undefined
}
async function show() {
  if (F) redraw()
  try {
    const data = await read()
    if (data !== undefined) { D = data; redraw() }
  } catch (e) {
    if (F) return sayError(e)
    byId('app').hidden = false
    put('main', h('div', { class: 'empty' }, h('p', {}, errText(e)), btn(t('error.retry'), show)))
  }
}
/** The same place again, after a filter changed. */
const reread = () => show()

/** An assistant outside the app has nobody to say what it changed, so the screen looks by itself. */
let peeking = false
async function peek() {
  if (!F || !U.active || document.hidden || peeking || U.running) return
  peeking = true
  try { if ((await call('rev')).rev !== F.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

onPlace(async (at) => {
  if (!(await closeWins())) return markPlace(U.tab === 'home' ? '' : placeNow())
  if (at.split('/')[0] !== U.tab) D = null
  take(at || 'home')
  if (F) show()
})
start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    show()
  },
  async reload() {
    const data = await read()
    return () => { if (data !== undefined) { D = data; draw() } }
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
})

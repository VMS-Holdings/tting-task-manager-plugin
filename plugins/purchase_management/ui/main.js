// The frame: tabs, the place the person is at, reading and drawing it. A screen is an entry of `SCREENS`:
// { read(...parts of the place) → data, draw(data, ...parts) → nodes }. `draw` must not read; `reload` runs both again.
const TABS = ['orders', 'need', 'receipts', 'bills', 'owed', 'vendors', 'items', 'report']
let turn = 0

function screenAt(at) {
  const [tab, id, sub] = at.split('/')
  const name = [tab, id && 'one', sub].filter(Boolean).join('.')
  return SCREENS[name] ? [SCREENS[name], id && (id === 'new' ? 'new' : Number(id))] : [SCREENS.orders]
}
/** Goes to a place such as `orders/42/catalog`. */
function go(at) {
  if (at !== U.at) { U.notes.clear(); closeOver?.(); byId('page').scrollTop = 0 }
  U.at = at
  return reload(true)
}
function tabName(tab) {
  const n = tab === 'need' ? S.counts.need : tab === 'receipts' ? S.counts.late : 0
  return [t(`tabs.${tab}`), n > 0 && h('span', { class: 'count' + (tab === 'receipts' ? ' late' : ''), title: t(`tabs.${tab}_n`, { n }) }, comma(n))]
}
function drawTabs() {
  const now = U.at.split('/')[0]
  put('tabs', TABS.map((tab) => h('button', { class: 'tab', type: 'button', id: `tab-${tab}`, 'aria-current': tab === now ? 'page' : null, onclick: () => go(tab) }, tabName(tab))),
    btn([TABS.includes(now) ? tabName(now) : t('tabs.read'), svg('down')], (e) => menu(e.currentTarget, TABS.map((tab) => ({ id: `tab-${tab}`, text: tabName(tab), on: tab === now, run: () => go(tab) }))), '', { id: 'tab-pick', 'aria-haspopup': 'menu' }),
    h('span', { class: 'gap' }), btn([svg('read'), t('tabs.open_read')], () => go('read/new'), 'small', { id: 'open-read' }), icoBtn('gear', t('settings.title'), openSettings, { id: 'open-settings' }))
}
function show() {
  if (!S) return
  const [screen, id] = screenAt(U.at)
  drawTabs()
  put('page', S.mixed && h('div', { class: 'banner' }, h('span', {}, t('sample.mixed')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })), U.data?.at === U.at ? screen.draw(U.data.value, id) : h('div', { class: 'empty' }, spin(), h('p', {}, t('loading'))))
  for (const list of document.querySelectorAll('.menu[role=listbox]')) if (!list.owner?.isConnected) list.remove()
  byId('app').hidden = false
  markPlace(U.at === 'orders' ? '' : U.at)
}
async function clearSample(e) {
  if (await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true)) run(async () => { await call('sample.clear'); go('orders') }, e?.currentTarget)
}
async function readAll() {
  const at = U.at, [screen, id] = screenAt(at)
  const [state, value] = await Promise.all([call('state'), screen.read(id)])
  return { at, state, value }
}
// A press on a button right after typing saves the field first. The button must still be there when the pointer comes up.
let pressing = null
addEventListener('pointerdown', () => {
  const press = new Promise((r) => {
    for (const kind of ['pointerup', 'pointercancel']) addEventListener(kind, () => setTimeout(r), { capture: true, once: true })
    setTimeout(r, 2000)
  })
  pressing = press
  press.then(() => { if (pressing === press) pressing = null })
}, true)
/** Reads what is on the screen again and draws it where the person is. */
async function reload(moved = false) {
  const mine = ++turn
  const slow = moved && S && setTimeout(() => { if (mine === turn) show() }, 200)
  try {
    const got = await readAll()
    while (pressing) await pressing
    if (mine !== turn) return
    S = got.state
    U.data = got
    moved ? show() : drawAround(show)
  } catch (e) {
    if (mine !== turn) return
    if (S && !moved) return sayError(e)
    const gone = /error\.gone/.test(String(e?.message))
    byId('app').hidden = false
    put('page', emptyState(gone ? t('gone.title') : t('error.read_title'), gone ? t('gone.body') : errorText(e), [gone ? btn(t('gone.back'), () => go(U.at.split('/')[0]), 'fill') : btn(t('error.retry'), () => reload(true), 'fill')]))
  } finally { clearTimeout(slow) }
}
/** The app says when its assistant has changed something. An assistant outside the app has nobody to say it, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || running) return
  peeking = true
  try { const now = await call('rev'); if (now.rev !== S.rev || now.today !== S.today) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
let wasNarrow = narrow()
addEventListener('resize', () => { if (narrow() !== wasNarrow) { wasNarrow = narrow(); if (S) drawAround(show) } })

onPlace((at) => { U.at = at || 'orders'; U.notes.clear(); closeOver?.(); if (S) reload(true) })
start({
  init(m) { placeFrom(m); U.active = m.active !== false; reload(true) },
  route: placeFrom,
  async reload() {
    const mine = ++turn
    const got = await readAll()
    return () => { if (mine === turn) { S = got.state; U.data = got; show() } }
  },
  active(m) { U.active = m.active !== false; peek() },
  files(m) { takeFiles(m.items) },
})

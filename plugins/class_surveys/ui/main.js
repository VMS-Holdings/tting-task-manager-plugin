// The frame: five tabs, the fleet they all follow, and reading again what changed. `S` is what every screen needs (`shell`),
// `V` what the open one reads, and `U` what only the screen knows.
let S = null
let V = null
const U = { tab: 'home', vessel: null, active: true, failed: null, from: null, tops: {}, flagged: null }
const TABS = ['home', 'schedule', 'vessels', 'certs', 'bookings']
let turn = 0
const today = () => S?.today ?? isoDay(Date.now() - new Date().getTimezoneOffset() * 60000)

/** What each tab reads and draws. `vessel` is the vessels tab with one vessel open. */
const VIEWS = {
  home: { read: () => call('home'), draw: drawHome },
  schedule: { read: readSchedule, draw: drawSchedule },
  vessels: { read: () => call('vessels'), draw: drawVessels },
  vessel: { read: () => call('vessel', { id: U.vessel }), draw: drawVessel },
  certs: { read: () => call('certs', { old: certFilter.old }), draw: drawCerts },
  bookings: { read: () => call('bookings'), draw: drawBookings },
}
const view = () => (U.tab === 'vessels' && U.vessel != null ? 'vessel' : U.tab)

async function go(tab, { vessel = null, back = false } = {}) {
  const same = U.tab === tab && U.vessel === vessel
  if (!same) {
    U.tops[view()] = byId('view').scrollTop
    if (vessel != null && U.vessel == null) U.from = U.tab
    V = null
    byId('view').scrollTop = 0
  }
  U.tab = tab
  U.vessel = vessel
  drawTop()
  await load()
  if (back && !same) byId('view').scrollTop = U.tops[view()] ?? 0
}
/** Goes to a vessel from inside a panel: whatever is open is closed first, and asks when something is not saved. */
async function leaveTo(vessel) {
  for (const p of [...panels].reverse()) if (!(await p.close())) return
  go('vessels', { vessel })
}

// ---------- the top ----------
const MARK = '<svg width="30" height="26" viewBox="0 0 30 26" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3 14h24l-3.2 7.2H7.4Z"/><path d="M8 14V8.5h9V14M11 8.5V4M20 14v-3h4"/><path d="M2 24.5c2.2 0 2.2-1 4.4-1s2.2 1 4.3 1 2.2-1 4.3-1 2.2 1 4.4 1 2.1-1 4.3-1 2.2 1 4.3 1"/></svg>'
function drawTop() {
  const mark = h('span', { class: 'mark', 'aria-hidden': 'true' })
  mark.innerHTML = MARK
  const move = (e) => {
    if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return
    const i = (TABS.indexOf(U.tab) + (e.key === 'ArrowRight' ? 1 : 4)) % 5
    e.preventDefault()
    go(TABS[i])
    byId(`tab-${TABS[i]}`).focus()
  }
  paint('top', mark,
    h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('head.tabs'), onkeydown: move }, TABS.map((x) => h('button', { type: 'button', role: 'tab', id: `tab-${x}`, 'aria-selected': String(U.tab === x), 'aria-controls': 'view', tabindex: U.tab === x ? '0' : '-1', onclick: () => go(x) }, t(`tab.${x}`)))),
    h('div', { class: 'tools' },
      btn([svg('scan'), h('span', {}, t('head.read'))], () => openRead(), 'small', { id: 'read', 'aria-label': t('head.read') }),
      h('button', { type: 'button', class: 'icon', id: 'bell', 'aria-label': S?.unread ? t('head.bell_n', { n: S.unread }) : t('head.bell'), title: t('head.bell'), onclick: openBell }, svg('bell', 19), S?.unread > 0 && h('span', { class: 'badge', 'aria-hidden': 'true' }, S.unread > 99 ? '99+' : S.unread)),
      icoBtn('gear', t('head.settings'), openSettings, { id: 'settings' })))
}
function drawBar() {
  if (!S?.total && !S?.company_set) return paint('bar')
  const fleets = [['', t('fleet.all', { n: S.total })], ...S.fleets.map((f) => [String(f.id), t('fleet.option', { name: f.name, n: f.n })]), ['manage', `${t('fleet.manage')}…`]]
  const pick = select(S.fleet == null ? '' : String(S.fleet), fleets, async (v) => {
    // It is saved at once, so a change from outside may show over it.
    TYPED.field = null
    if (v === 'manage') { pick.value = S.fleet == null ? '' : String(S.fleet); return openFleets() }
    await change(() => call('fleet.pick', { id: v ? Number(v) : null }))
  }, { id: 'fleet', 'aria-label': t('fleet.label') })
  paint('bar', h('div', {}, h('span', { class: 'pic ico', 'aria-hidden': 'true' }, svg('anchor', 20)), pick,
    S.sample && h('div', { class: 'sample' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' }))))
}
async function clearSample() {
  const { mine } = S.sample
  const body = [goesWith(S.sample, ['vessels', 'certs', 'bookings']), t('sample.clear_body'), mine > 0 && t('sample.clear_mine', { n: mine })].filter(Boolean).join('\n')
  if (await confirmAsk(t('sample.clear_title'), body, t('sample.clear'), true)) await change(async () => {
    const out = await call('sample.clear')
    // The vessel on the screen may have been one of them.
    if (U.vessel != null) { Object.assign(U, { tab: 'vessels', vessel: null }); V = null }
    return out
  }, t('common.deleted'))
}

// ---------- reading and changing ----------
/** While nothing is read yet the shapes of the cards show, not an empty page. */
const waitingView = () => h('div', { class: view() === 'home' ? 'home' : 'waiting', 'aria-busy': 'true', 'aria-label': t('common.loading') }, [0, 1].map(() => h('div', { class: 'card' }, h('div', { class: 'ghost', style: 'width:40%;height:20px' }), h('div', { class: 'ghost', style: 'margin-top:20px;height:116px' }), h('div', { class: 'ghost', style: 'margin-top:20px;height:80px' }))))
const failedView = (e) => h('div', { class: 'start' }, statePic('soon', { size: 34 }), h('h1', {}, t('error.load')), h('p', {}, errorText(e)), h('div', { class: 'acts' }, btn(t('error.retry'), () => load(), 'fill', { id: 'retry' })))

/**
 * Reads what the open screen shows. What comes back draws it, or says why it could not be read: `refresh` of core.js would tell
 * only the console. It does nothing when something else was asked for meanwhile.
 */
async function readView(quiet = false) {
  const mine = ++turn
  byId('app').hidden = false
  const slow = V ? 0 : setTimeout(() => { if (mine === turn) paint('view', waitingView()) }, 150)
  let show
  try {
    const [s, v] = await Promise.all([call('shell'), VIEWS[view()].read()])
    show = () => {
      S = s
      V = v
      U.failed = null
      draw()
    }
  } catch (e) {
    show = () => {
      if (U.tab === 'vessels' && U.vessel != null && isGone(e)) { if (!quiet) sayError(e); return go('vessels') }
      if (V) sayError(e); else { U.failed = e; paint('view', failedView(e)) }
    }
  } finally { clearTimeout(slow) }
  return () => (mine === turn ? show() : undefined)
}
async function load(quiet = false) { await (await readView(quiet))() }
function draw() {
  drawTop()
  drawBar()
  const empty = !S.total && !S.company_set && !['certs', 'bookings'].includes(U.tab)
  paint('view', empty ? startView() : VIEWS[view()].draw())
  tellPlace()
}

// ---------- the place in the app's history ----------
const tabPlace = (tab) => (tab === 'schedule' && plan0.look === 'list' ? 'schedule/list' : tab)
/** `schedule/list`, and `certs/42` for a vessel opened from the certificates: its back button goes there too. */
const placeNow = () => (view() === 'vessel' ? `${tabPlace(U.from ?? 'vessels')}/${U.vessel}` : tabPlace(U.tab))
/** Ways of the app still being gone, one after the other. A screen on the way is no place. */
let leads = 0, way = Promise.resolve()
const tellPlace = () => { if (!leads) markPlace(placeNow()) }
/** What `at` names. A vessel that is gone gives way to the list when it is read. */
function readPlace(at) {
  const [name, ...rest] = at.split('/'), from = TABS.includes(name) ? name : 'home'
  if (from === 'schedule') plan0.look = rest[0] === 'list' ? rest.shift() : 'bars'
  const vessel = rest[0] === 'company' ? 'company' : Number(rest[0]) || null
  return { tab: vessel ? 'vessels' : from, vessel, from }
}
/** A menu and a calendar close as with a press beside them. */
const closeSmall = () => document.body.dispatchEvent(new PointerEvent('pointerdown'))
onPlace((at) => {
  if (!S) return Object.assign(U, readPlace(at))
  leads++
  way = way.then(async () => {
    closeSmall()
    // Then the panels, as with Esc: one with something not saved asks, and may stay.
    for (const p of [...panels].reverse()) if (!(await p.close())) return
    if (placeNow() === at) return
    const { tab, vessel, from } = readPlace(at), going = go(tab, { vessel, back: true })
    U.from = from
    await going
  }).catch(sayError).then(() => { leads--; tellPlace() })
})
/** The language changed: the tab and the panels say everything again, where the person is. What was typed stays. */
async function sayAgain() {
  closeSmall()
  await load()
  for (const p of panels) p.redraw()
}
/** How many changes of the person are being saved and read again. */
let changing = 0
/** One change, then what is saved is read again. An `undo` in the answer becomes a button. */
async function change(work, words = '', quiet = false) {
  let out
  changing++
  try {
    try { out = await work() } catch (e) { sayError(e) }
    if (out && words) say(words, out.undo ? { act: [t('common.undo'), () => change(() => call('undo', { id: out.undo }), t('common.undone'), true)], ms: 8000 } : {})
    await load(quiet)
  } finally { changing-- }
  for (const p of panels) p.reread?.(true)
  return out
}
/** What the assistant changes shows up by itself, and a new day too. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    // The person's own change reads everything again itself, and knows what it took away.
    if (changing) return
    if (now.rev !== S.rev || now.today !== S.today) { await load(); for (const p of panels) p.reread?.() }
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

/** The arrows walk over the rows of a table and of a list, as the tab key does over everything. */
byId('view').addEventListener('keydown', (e) => {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
  const rows = [...byId('view').querySelectorAll('tr[data-go] .link, .first-list button')], i = rows.indexOf(document.activeElement)
  if (i < 0) return
  e.preventDefault()
  rows[i + (e.key === 'ArrowDown' ? 1 : -1)]?.focus()
})

let resized
addEventListener('resize', () => { clearTimeout(resized); resized = setTimeout(() => { if (U.tab === 'schedule' && V) draw() }, 120) })

// ---------- the app ----------
start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    drawTop()
    // It comes again when the language changes.
    if (S) way = way.then(sayAgain).catch(sayError)
    else load()
  },
  async reload() {
    const show = await readView()
    return () => { show(); for (const p of panels) p.reread?.() }
  },
  active(m) { U.active = m.active !== false; peek() },
  route: placeFrom,
  files: (m) => droppedByApp(m.items ?? []),
})

// The frame around the screens: the top row, the sample line, which screen is on, and reading it again when something changed.
let S = null
const U = { view: 'home', ship: null, year: null, voyage: null, dataTab: 'reports', statement: null, scheme: 'dcs', active: true }
const VIEWS = ['home', 'voyages', 'data', 'statements', 'annual']
let turn = 0
/** The place whose data stands on the screen. */
let shown = null

const theShip = () => S.ships.find((s) => s.id === U.ship) ?? null
function draw() {
  if (U.ship != null && !theShip()) { U.ship = null; lost = true }
  U.year ??= S.year
  const empty = !S.ships.length
  keeping(() => {
    drawTop(empty)
    putRow('banner', S.sample, () => S.sample && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), h('button', { type: 'button', id: 'clear-sample', onclick: clearSample }, t('sample.clear'))))
  })
  byId('view').dataset.view = empty ? 'empty' : U.view
  if (empty) return drawEmpty()
  return Promise.resolve({ home: drawHome, voyages: drawVoyages, data: drawData, statements: drawStatements, annual: drawAnnual }[U.view]()).then(() => markPlace(placeOf()))
}
/** `ship-2/voyages/2:91`: the ship that is picked, the screen, and what is open in it. */
const placeOf = () => [U.ship != null ? `ship-${U.ship}` : null, U.view, U.view === 'voyages' ? U.voyage : U.view === 'statements' ? U.statement : U.view === 'data' && U.dataTab !== 'reports' ? U.dataTab : null].filter((x) => x != null).join('/')
onPlace((at) => {
  const ship = /^ship-(\d+)\//.exec(at)
  const [view, what] = at.slice(ship?.[0].length ?? 0).split('/')
  Object.assign(U, { ship: ship && Number(ship[1]), view: VIEWS.includes(view) ? view : 'home', voyage: null, statement: null, dataTab: 'reports' })
  if (what && view === 'voyages') U.voyage = what
  if (what && view === 'statements') U.statement = what === 'new' ? what : Number(what)
  if (what && view === 'data') U.dataTab = what
  if (S) draw()
})
const whatShows = () => [placeOf(), U.year, U.scheme].join()
/** Reads what a screen shows and paints it, unless the person has gone elsewhere meanwhile. */
async function show(read, paint) {
  const mine = ++turn, what = whatShows(), key = U.view + (U.ship ?? '')
  const view = byId('view')
  // While `peek` tries on, the error stands still: its button keeps the focus.
  const err = view.querySelector(':scope > .err'), again = err?.dataset.of === what + lang
  const slow = !again && setTimeout(() => { if (mine === turn && view.dataset.key !== key) { view.dataset.key = ''; put('view', h('div', { class: 'waits', 'aria-hidden': 'true' }, [1, 2, 3, 4].map(() => h('div', { class: 'wait' })))) } }, 250)
  let data
  try { data = await read() } catch (e) {
    clearTimeout(slow)
    if (mine !== turn) return
    // What stands there is older, not wrong: it stays until a reading works.
    if (view.dataset.key === key && shown === what) return failed(e)
    view.dataset.key = ''
    notRead()
    if (again && err.isConnected && err.dataset.of && err.firstChild.textContent === errorText(e)) return
    const retry = () => { delete box.dataset.of; return reload() }
    const box = h('div', { class: 'err', role: 'alert', 'data-of': what + lang }, h('span', {}, errorText(e)), h('span', { class: 'gap' }), btn(t('error.retry'), retry, '', { id: 'retry' }))
    return keeping(() => put('view', box))
  }
  clearTimeout(slow)
  if (mine !== turn) return
  const same = view.dataset.key === key
  view.dataset.key = key
  shown = whatShows()
  keeping(() => put('view', paint(data)))
  if (!same) view.scrollTop = 0
}
function go(view, patch = {}) {
  Object.assign(U, patch, { view })
  return draw()
}

// ---------- the top row ----------
const rowShows = {}
/** Draws a row anew only when it shows something else, so that the focus and an open menu stay. */
function putRow(id, shows, make) {
  const now = JSON.stringify([lang, shows])
  if (rowShows[id] === now) return
  rowShows[id] = now
  put(id, make())
}
function drawTop(empty) {
  putRow('top', empty || [U.view, U.ship, U.year, S.years, S.checks, S.ships.map((s) => [s.id, s.name])], () => empty ? h('strong', {}, t('name')) : topRow())
  if (!empty) byId('pick-ship').value = U.ship ?? ''
}
function topRow() {
  const at = S.years.indexOf(U.year)
  const turnYear = (step) => () => go(U.view, { year: S.years[at + step], voyage: null })
  const ship = select(U.ship ?? '', [['', t('top.all_ships')], ...S.ships.map((s) => [s.id, s.name]), ['new', t('top.add_ship')]], (v) => {
    if (v === 'new') { draw(); return editShip(null) }
    go(U.view, { ship: v ? Number(v) : null, voyage: null, statement: null })
  }, { id: 'pick-ship', class: 'pick', 'aria-label': t('top.ship') })
  return [ship,
    h('div', { class: 'year num' }, icoBtn('left', t('top.year_before'), turnYear(-1), { id: 'year-back', disabled: at <= 0 }), h('span', {}, U.year), icoBtn('right', t('top.year_after'), turnYear(1), { id: 'year-next', disabled: at < 0 || at >= S.years.length - 1 })),
    h('nav', { 'aria-label': t('nav.main') }, VIEWS.map((v) => h('button', { type: 'button', 'data-view': v, 'aria-current': U.view === v ? 'page' : null, onclick: () => go(v) }, t('nav.' + v), v === 'data' && S.checks > 0 && h('span', { class: 'count num' }, comma(S.checks))))),
    putMenu()]
}
/** The button that puts reports in, with the four ways to do it. */
function putMenu() {
  const ways = [['put-one', 'put_one', () => editReport(null, { ship: U.ship })], ['put-voyage', 'put_voyage', () => openVoyageForm()], ['put-text', 'put_text', () => openPaste()], ['put-file', 'put_file', () => openCsv()]]
  const box = h('div', { class: 'menu-of' })
  const list = h('div', { class: 'menu', role: 'menu', hidden: true }, ways.map(([id, key, work]) => h('button', { type: 'button', role: 'menuitem', id, onclick: () => { open(false); work() } }, t('top.' + key))))
  const button = btn([t('top.put'), svg('down', 14)], () => open(list.hidden), 'accent', { id: 'put', 'aria-haspopup': 'menu', 'aria-expanded': 'false' })
  function open(on) {
    list.hidden = !on
    button.setAttribute('aria-expanded', String(on))
    if (on) list.firstChild.focus()
  }
  box.addEventListener('focusout', (e) => { if (e.relatedTarget && !box.contains(e.relatedTarget)) open(false) })
  box.addEventListener('keydown', (e) => {
    if (list.hidden) return
    const all = [...list.children], n = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.preventDefault(); open(false); button.focus() }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all[(n + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length].focus() }
  })
  box.close = () => open(false)
  box.append(button, list)
  return box
}
addEventListener('pointerdown', (e) => { const box = document.querySelector('.menu-of'); if (box && !box.contains(e.target)) box.close() })
async function clearSample() {
  if (!(await confirmAsk(t('sample.ask'), t('sample.ask_body'), t('sample.clear'), true))) return
  Object.assign(U, { ship: null, voyage: null, statement: null })
  await mutate('sample.clear', {}, { said: t('sample.cleared') })
}

// ---------- the state ----------
/** Something the screen shows was not read since it changed. */
let behind = false
let toldFailure = false
/** `ownUnread`: what the person did themself was not read yet either. */
let ownUnread = false
const notRead = () => { behind = true; ownUnread ||= ownWork > 0 }
/** Says once that the data could not be read again. `peek` tries on. */
function failed(e) {
  notRead()
  if (!toldFailure) sayError(e)
  toldFailure = true
}
async function reload() {
  behind = false
  try { S = await call('boot') } catch (e) {
    if (S) return failed(e)
    byId('app').hidden = false
    return put('view', h('div', { class: 'err', role: 'alert' }, h('span', {}, errorText(e)), h('span', { class: 'gap' }), btn(t('error.retry'), reload)))
  }
  if (U.year != null && !S.years.includes(U.year)) U.year = S.year
  byId('app').hidden = false
  await draw()
  if (!behind) toldFailure = false
}
/** Changes the person began here. Until they are over nothing is looked at, so what they delete is not told as gone. */
let ownWork = 0, works = 0
async function doing(work) {
  if (!ownWork++) lostBefore = lost
  works++
  try { return await work() } finally { if (!--ownWork) lost = lostBefore }
}
/** What was open is not there any more. `peek` tells it once. What the person's own work took away does not count. */
let lost = false, lostBefore = false
/** What the assistant changes shows up by itself. `told`: the app says that something changed. */
let peeking = false
async function peek(told = false) {
  behind ||= told
  if (!S || !U.active || document.hidden || peeking || ownWork || TYPED.composing) return
  peeking = true
  const before = works, had = lost
  try {
    if (!behind && (await call('rev')).rev === S.rev) {
      // Nobody changed anything: the person went back to what was deleted long ago.
      if (!behind && works === before) lost = false
      return
    }
    if (ownWork) return
    await reload()
    if (ownUnread || works !== before) lost = had
    if (behind || works !== before) return
    ownUnread = false
    const paneGone = await catchUp()
    if (works !== before || !(lost || paneGone)) return
    lost = false
    say(t('common.gone'), { error: true, ms: 6000 })
  } catch (e) {
    console.error(e)
    behind ||= lost
  } finally { peeking = false }
}
/** The pane whose record is gone closes. One that holds something typed says so and can add it as new. */
async function catchUp() {
  const pane = SIDE, before = works
  if (!pane?.gone || pane.told || !await pane.gone() || SIDE !== pane || works !== before) return false
  if (!pane.dirty() || !pane.stay) { pane.close(); return true }
  pane.told = true
  pane.stay()
  return false
}
setInterval(() => peek(), 2000)
document.addEventListener('visibilitychange', () => peek())

// ---------- the app ----------
start({
  init(m) {
    U.active = m.active !== false
    reload()
    placeFrom(m)
  },
  // It draws by itself and keeps what is typed, so nothing is given to core.js to draw.
  reload: () => peek(true),
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
})

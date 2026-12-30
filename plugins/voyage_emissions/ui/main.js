// The frame around the screens: the top row, the sample line, which screen is on, and reading it again when something changed.
let S = null
const U = { view: 'home', ship: null, year: null, voyage: null, dataTab: 'reports', statement: null, scheme: 'dcs', active: true }
const VIEWS = ['home', 'voyages', 'data', 'statements', 'annual']
let turn = 0

const theShip = () => S.ships.find((s) => s.id === U.ship) ?? null
function draw() {
  if (U.ship != null && !theShip()) U.ship = null
  U.year ??= S.year
  const empty = !S.ships.length
  keeping(() => {
    drawTop(empty)
    put('banner', S.sample && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), h('button', { type: 'button', id: 'clear-sample', onclick: clearSample }, t('sample.clear'))))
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
/** Reads what a screen shows and paints it, unless the person has gone elsewhere meanwhile. */
async function show(read, paint) {
  const mine = ++turn, key = U.view + (U.ship ?? '')
  const view = byId('view')
  const slow = setTimeout(() => { if (mine === turn && view.dataset.key !== key) { view.dataset.key = ''; put('view', h('div', { class: 'waits', 'aria-hidden': 'true' }, [1, 2, 3, 4].map(() => h('div', { class: 'wait' })))) } }, 250)
  let data
  try { data = await read() } catch (e) {
    clearTimeout(slow)
    if (mine !== turn) return
    view.dataset.key = ''
    return put('view', h('div', { class: 'err', role: 'alert' }, h('span', {}, errorText(e)), h('span', { class: 'gap' }), btn(t('error.retry'), reload)))
  }
  clearTimeout(slow)
  if (mine !== turn) return
  const same = view.dataset.key === key
  view.dataset.key = key
  keeping(() => put('view', paint(data)))
  if (!same) view.scrollTop = 0
}
function go(view, patch = {}) {
  Object.assign(U, patch, { view })
  return draw()
}

// ---------- the top row ----------
function drawTop(empty) {
  if (empty) return put('top', h('strong', {}, t('name')))
  const at = S.years.indexOf(U.year)
  const turnYear = (step) => () => go(U.view, { year: S.years[at + step], voyage: null })
  const ship = select(U.ship ?? '', [['', t('top.all_ships')], ...S.ships.map((s) => [s.id, s.name]), ['new', t('top.add_ship')]], (v) => {
    if (v === 'new') { draw(); return editShip(null) }
    go(U.view, { ship: v ? Number(v) : null, voyage: null, statement: null })
  }, { id: 'pick-ship', class: 'pick', 'aria-label': t('top.ship') })
  put('top', ship,
    h('div', { class: 'year num' }, icoBtn('left', t('top.year_before'), turnYear(-1), { id: 'year-back', disabled: at <= 0 }), h('span', {}, U.year), icoBtn('right', t('top.year_after'), turnYear(1), { id: 'year-next', disabled: at < 0 || at >= S.years.length - 1 })),
    h('nav', { 'aria-label': t('nav.main') }, VIEWS.map((v) => h('button', { type: 'button', 'data-view': v, 'aria-current': U.view === v ? 'page' : null, onclick: () => go(v) }, t('nav.' + v), v === 'data' && S.checks > 0 && h('span', { class: 'count num' }, comma(S.checks))))),
    putMenu())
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
async function reload() {
  try { S = await call('boot') } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    return put('view', h('div', { class: 'err', role: 'alert' }, h('span', {}, errorText(e)), h('span', { class: 'gap' }), btn(t('error.retry'), reload)))
  }
  if (U.year != null && !S.years.includes(U.year)) U.year = S.year
  byId('app').hidden = false
  return draw()
}
/** What the assistant changes shows up by itself. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await reload() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
function setTheme(m) {
  document.documentElement.dataset.theme = m.theme || 'light'
  if (!m.tokens_css) return
  const style = byId('tokens') || Object.assign(document.createElement('style'), { id: 'tokens' })
  style.textContent = m.tokens_css
  document.head.prepend(style)
}
addEventListener('message', (e) => {
  if (e.source !== parent) return
  const m = e.data || {}
  if (m.kind === 'init') {
    lang = m.lang || 'en'
    messages = m.locale_messages || {}
    document.documentElement.lang = lang
    document.documentElement.dir = m.dir || 'ltr'
    document.title = t('name')
    setTheme(m)
    U.active = m.active !== false
    reload()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
post({ kind: 'ready' })

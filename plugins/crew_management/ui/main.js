// The frame: tabs, what is loaded, and the talk with the app.
let turn = 0
let shown = null
const later = (work, wait = 250) => { let timer; return (e) => { clearTimeout(timer); timer = setTimeout(() => work(e), wait) } }

function drawTop() {
  const tab = (key) => h('button', { type: 'button', class: 'tab', role: 'tab', id: 'go-' + key, 'aria-selected': String(U.tab === key), onclick: () => go(key) }, t('tab.' + key))
  put('top', h('span', { class: 'mark' }, markPicture()), ['today', 'rotation', 'certs', 'people'].map(tab), h('span', { class: 'gap' }),
    btn([svg('file', 15), h('span', {}, t('read.title'))], () => openRead(), '', { id: 'read-open', title: t('read.title'), 'aria-label': t('read.title') }),
    icoBtn('more', t('common.more'), (e) => popMenu(e.currentTarget, [
      [t('vessels.title'), () => openVessels(), { icon: 'ship', id: 'menu-vessels' }],
      !S?.sample && [t('sample.load'), loadSample, { icon: 'plus', id: 'menu-sample' }],
      S?.sample > 0 && [t('sample.clear'), clearSample, { icon: 'x', danger: true, id: 'menu-clear' }],
    ]), { id: 'more', 'aria-haspopup': 'menu' }))
}
function draw() {
  keepFocus(byId('app'), drawAll)
}
function drawAll() {
  drawTop()
  const scrolled = () => [...document.querySelectorAll('#view .sheet, #view .names, #view .form, #view .day, #view .rows')]
  const scroll = scrolled().map((x) => [x.scrollLeft, x.scrollTop])
  const same = U.drawn === U.tab
  const body = S.empty && U.tab !== 'people' ? firstScreen() : VIEWS[U.tab].draw(shown)
  put('view', S.sample > 0 && U.tab === 'today' && !S.empty && h('div', { class: 'banner' }, h('span', { class: 'cut' }, t('sample.on')), h('span', { class: 'gap' }), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })), body)
  U.drawn = U.tab
  if (same) scrolled().forEach((x, i) => scroll[i] && x.scrollTo(...scroll[i]))
  tellPlace()
}
/** The state the page was drawn from: `S` can be newer while a reading is on its way. */
let seen = null
/** Reads what the tab shows and gives what draws it: nothing when another reading has begun meanwhile. */
async function readPage() {
  const mine = ++turn
  const s = await call('state')
  if (mine !== turn) return
  S = s
  // What is gone filters nothing.
  for (const f of [R, C.filter]) if (f.vessel && !s.vessels.some((v) => v.id === f.vessel)) f.vessel = null
  if (C.filter.type && !s.types.some((x) => x.id === C.filter.type)) C.filter.type = null
  const view = await VIEWS[U.tab].load()
  return () => {
    if (mine !== turn) return
    shown = view
    seen = s
    draw()
    byId('app').hidden = false
    if (U.side?.reload && !U.side.dirty()) U.side.reload()
    // After the drawing, which gives the focus back to where it was.
    if (s.alert && !U.alerted) { U.alerted = true; setTimeout(() => alertWindow(s.alert)) }
  }
}
/** What cannot be read is said over the page that is there. Without one the page says it. */
function notRead(e) {
  byId('app').hidden = false
  if (shown && U.drawn === U.tab) return sayError(e)
  put('view', h('div', { class: 'first' }, h('p', {}, errorText(e)), btn(t('error.retry'), reread)))
}
/** After something the person did. False when nothing could be read: whoever changed what to show puts it back. */
async function reread() {
  let page
  try { page = await readPage() } catch (e) {
    if (shown) return sayError(e), false
    return notRead(e)
  }
  page?.()
}
/** False when the person stays, or nothing could be read. */
async function go(tab, to = {}) {
  if (!await leaveSide()) return false
  if (VIEWS[U.tab].leave && !await VIEWS[U.tab].leave()) return tellPlace(), false
  const was = U.tab
  U.tab = tab
  VIEWS[tab].set?.(to)
  if (await reread() === false) { U.tab = was; draw(); return false }
  return true
}

/** `people/3/certs/cert-7`: the page as its view says it, and the box beside it. */
const pagePlace = () => [U.tab, ...(VIEWS[U.tab].at?.() ?? [])].join('/')
const placeOf = () => [pagePlace(), U.side?.key.replace(/(?=\d)/, '-')].filter(Boolean).join('/')
const pageOf = (path) => { const [name, ...rest] = path.split('/'); const tab = Object.hasOwn(VIEWS, name) ? name : 'today'; return [tab, VIEWS[tab].to?.(rest) ?? {}] }
/** Ways of the app that are still being gone: the screens on the way are no places to tell. */
let leads = 0, way = Promise.resolve()
const tellPlace = () => { if (!leads) markPlace(placeOf()) }
async function lead(at, first) {
  const [, path, kind, id] = /^(.*?)(?:\/(cert|stint)-(\d+))?$/.exec(at)
  if (!first) {
    // An open window is left first, as with Esc.
    closePop()
    await U.wins.at(-1)?.close()
    if (U.wins.length) return
    if (!await (pagePlace() === path ? leaveSide() : go(...pageOf(path)))) return
  }
  if (kind) await (kind === 'cert' ? openCert : openStint)(Number(id))
}
onPlace((at) => {
  const first = !S
  // The first drawing is on its way and takes what is set here.
  if (first) { const [tab, to] = pageOf(at); U.tab = tab; VIEWS[tab].set?.(to) }
  leads++
  way = way.then(() => lead(at, first)).catch(sayError).then(() => { leads--; tellPlace() })
})
/** The language changed: the page, the box at the right and the windows say everything again, where the person is. What was typed stays. */
async function retell() {
  closePop()
  if (await reread() === false) draw()
  drawSide()
  for (const win of U.open) win.again()
}
/** One change, then what is saved is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  ownDoing()
  await reread()
}
const undo = (token) => run(async () => { await call('undo', { token }); say(t('common.undone')) })
const loadSample = () => run(async () => { await call('sample.load'); U.alerted = false })
async function clearSample() {
  if (!await confirmAsk(t('sample.clear'), t('sample.clear_body'), t('sample.clear'), true) || !await closeSide()) return
  run(async () => { const r = await call('sample.clear'); savedLine(t('sample.cleared'), r.undo) })
}
/** What the assistant changes shows up by itself. */
let peeking = false
async function peek() {
  if (!S || !U.active || U.editing || document.hidden || peeking) return
  peeking = true
  try { const r = await call('rev'); if (r.rev !== seen?.rev || r.today !== seen.today) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', later(() => { if (S && U.tab === 'rotation' && R.mode === 'chart') reread() }, 120))

start({
  init(m) {
    U.active = m.active !== false
    // It comes again when the language changes.
    way = way.then(() => S ? retell() : reread()).catch(sayError)
    placeFrom(m)
  },
  route: placeFrom,
  async reload() {
    try {
      const page = await readPage()
      // A day being chosen in a cell would be lost. The look every three seconds brings the change after it.
      return () => { if (!U.editing) page?.() }
    } catch (e) { return () => notRead(e) }
  },
  active(m) { U.active = m.active !== false; peek() },
  files(m) { if (S && m.items?.length) takeFiles(m.items.map(fromApp)) },
})

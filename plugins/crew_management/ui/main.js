// The frame: tabs, what is loaded, and the talk with the app.
let turn = 0
let shown = null
const later = (work, wait = 250) => { let timer; return (e) => { clearTimeout(timer); timer = setTimeout(() => work(e), wait) } }

function drawTop() {
  const tab = (key) => h('button', { type: 'button', class: 'tab', role: 'tab', id: 'go-' + key, 'aria-selected': String(U.tab === key), onclick: () => go(key) }, t('tab.' + key))
  put('top', h('span', { class: 'mark' }, markPicture()), ['today', 'rotation', 'certs', 'people'].map(tab), h('span', { class: 'gap' }),
    btn([svg('file', 15), t('read.title')], () => openRead(), '', { id: 'read-open' }),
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
/** False when nothing could be read: whoever changed what to show puts it back. */
async function refresh() {
  const mine = ++turn
  let s, view
  try {
    s = await call('state')
    const before = S
    S = s
    // What is gone filters nothing.
    for (const f of [R, C.filter]) if (f.vessel && !s.vessels.some((v) => v.id === f.vessel)) f.vessel = null
    if (C.filter.type && !s.types.some((x) => x.id === C.filter.type)) C.filter.type = null
    view = await VIEWS[U.tab].load()
    if (mine !== turn) { S = before ?? s; return }
  } catch (e) {
    byId('app').hidden = false
    if (shown) return sayError(e), false
    return put('view', h('div', { class: 'first' }, h('p', {}, errorText(e)), btn(t('error.retry'), refresh)))
  }
  shown = view
  draw()
  byId('app').hidden = false
  if (U.side?.reload && !U.side.dirty()) U.side.reload()
  if (S.alert && !U.alerted) { U.alerted = true; alertWindow(S.alert) }
}
/** False when the person stays, or nothing could be read. */
async function go(tab, to = {}) {
  if (!await leaveSide()) return false
  if (VIEWS[U.tab].leave && !await VIEWS[U.tab].leave()) return tellPlace(), false
  const was = U.tab
  U.tab = tab
  VIEWS[tab].set?.(to)
  if (await refresh() === false) { U.tab = was; draw(); return false }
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
async function again() {
  closePop()
  await refresh()
  drawSide()
  for (const win of U.open) win.again()
}
/** One change, then what is saved is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await refresh()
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
  try { const r = await call('rev'); if (r.rev !== S.rev || r.today !== S.today) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', later(() => { if (S && U.tab === 'rotation' && R.mode === 'chart') refresh() }, 120))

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
    // It comes again when the language changes.
    way = way.then(() => S ? again() : refresh()).catch(sayError)
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
post({ kind: 'ready' })

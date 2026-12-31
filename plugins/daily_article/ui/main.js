// The frame: tabs, what runs now, and reading the state from the plugin again when it changes.
let S = null
const U = { tab: 'articles', active: true, filters: false, adding: false, doing: '' }
const TABS = { articles: 'news', shorts: 'short', sources: 'rss', monitor: 'chart' }
const PAGES = { articles: drawArticles, shorts: drawShorts, sources: drawSources, monitor: drawMonitor }

// ---------- how the list looks, kept on this computer ----------
const V = { view: 'card', side: true }
try { Object.assign(V, JSON.parse(localStorage.getItem('daily_article.view') ?? '{}')) } catch { /* the frame may have no storage */ }
function keepView(change) {
  Object.assign(V, change)
  try { localStorage.setItem('daily_article.view', JSON.stringify(V)) } catch { /* it still holds until the screen closes */ }
  drawArticles()
}

// ---------- the frame ----------
/** The tab, and what is opened from it. The start stands in the place of the articles. */
const placeOf = (start) => { const id = wanted || D?.d.id; return id ? `${U.tab}/${id}` : start ? 'articles' : U.tab }
onPlace((at) => {
  const [tab, id = ''] = at.split('/')
  const from = U.tab
  U.tab = Object.hasOwn(TABS, tab) ? tab : 'articles'
  if (from !== U.tab) useFresh = false
  wanted = ''
  if (!S) wanted = id
  else if (id && D?.d.id !== id) openArticle(id)
  else if (!id && D) closeArticle()
  else draw()
})
/** Before the first list there is one question to answer, and then the list is on its way. */
const starting = () => !S.items.length && !S.earlier && (!S.sources.length || !!S.job)
function go(tab) {
  U.tab = tab
  useFresh = false
  wanted = ''
  if (D) closeArticle()
  draw()
}
async function refill() {
  try { if ((await call('fetch_now')).started === false) throw new Error('error.busy') } catch (e) { sayError(e) }
  await renew(true)
}
function drawHead() {
  fill('head', h('div', {}, h('h1', {}, t('name')), h('p', { class: 'sub' }, t('head.when', { time: clockTime(S.daily_time) }))),
    S.sources.length > 0 && btn([S.job ? spin() : svg('refresh'), t('head.refresh')], refill, '', { id: 'refresh', disabled: !!S.job, title: t('head.refresh_note') }))
  const count = { articles: S.items.length, shorts: S.items.filter(hasShort).length, sources: S.sources.length }
  fill('tabs', Object.entries(TABS).map(([tab, icon]) => h('button', { type: 'button', id: `tab-${tab}`, 'aria-current': U.tab === tab ? 'page' : null, onclick: () => go(tab) },
    h('span', { class: 'mark' }, svg(icon, 18)), h('span', { class: 'words' }, h('span', { class: 'name' }, t(`tab.${tab}`), count[tab] > 0 && h('span', { class: 'num' }, comma(count[tab]))), h('span', { class: 'sub' }, t(`tab.${tab}_note`))))))
}
const clockTime = (hm) => { const [H, m] = String(hm).split(':').map(Number); return new Intl.DateTimeFormat(lang, { hour: 'numeric', minute: '2-digit' }).format(new Date(2026, 0, 1, H || 0, m || 0)) }
function drawJob() {
  const { job } = S
  fill('job', job && h('div', { class: 'running' }, spin(), h('span', {}, jobText(job)), h('span', { class: 'sub num' }, jobCount(job)), meter(job), stopFinding(job)))
  fill('notes', !job && S.trouble && h('div', { class: 'note bad-note' }, svg('warn'), h('span', {}, errorText(S.trouble)), btn(t('head.retry'), refill, 'small', { id: 'retry' })))
}
function draw() {
  const start = starting()
  const page = D ? 'detail' : start ? 'start' : U.tab
  for (const id of ['start', 'articles', 'shorts', 'sources', 'monitor', 'detail']) byId(id).hidden = page !== id
  byId('head').hidden = byId('tabs').hidden = byId('job').hidden = byId('notes').hidden = !!D || start
  noTip()
  if (page !== 'monitor') M.rows = []
  markPlace(placeOf(start))
  if (D) return drawArticle()
  if (start) return drawStart()
  drawHead()
  drawJob()
  PAGES[U.tab]()
}

// ---------- the state ----------
let last = '', reading = null
function take(s) {
  last = JSON.stringify(s)
  S = s
  seeWhatCame(s.items)
  byId('app').hidden = false
}
/** Reads the state again. `force`: what the screen itself knows changed too. */
async function renew(force = false) {
  // One that is on its way may be from before the change.
  if (force && reading) await reading.catch(() => {})
  reading ??= call('overview').finally(() => { reading = null })
  let s
  try { s = await reading } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    byId('start').hidden = false
    return fill('start', h('div', { class: 'panel' }, h('p', {}, errorText(e)), btn(t('head.retry'), () => renew())))
  }
  await released()
  if (JSON.stringify(s) === last && !force) return
  const only = S && !force && U.tab === 'monitor' && !D
  const first = !S && wanted
  take(s)
  if (first) { draw(); return openArticle(first) }
  if (D) return followArticle()
  // The numbers are read when the monitor opens; what runs next to it changes only the line above.
  if (only && !starting()) { drawHead(); return drawJob() }
  // The person may be typing in a field that is drawn again.
  drawAround(draw)
}
/** The open article is read again when the plugin did something with it. */
function followArticle() {
  const c = cardOf(D.d.id)
  const of = JSON.stringify([S.side?.item === D.d.id && S.side, c && [c.making, c.status, c.saved, c.short_ms]])
  if (D.of !== undefined && D.of !== of) renewArticle()
  D.of = of
}
/** Something is on its way that the next reading may bring. */
const busy = () => S && (S.job || S.side || (S.tools.ffmpeg === null && (D || U.tab === 'shorts')) || S.items.some((i) => i.making || i.status === 'queued' || i.status === 'working'))
setInterval(() => { if (busy() && present()) renew() }, 2500)

// ---------- the app ----------
/** A tool changed something: everything that is on the screen is read again. */
async function reload() {
  const id = D?.d.id
  const [s, d, use] = await Promise.all([call('overview'), id && call('item', { id }).catch((e) => e), !id && U.tab === 'sources' ? readUse() : null])
  await released()
  return () => {
    take(s)
    if (use) sourceUse = use
    useFresh = !!use
    if (A) A.of = ''
    if (shorts) shorts.of = ''
    if (!D) return draw()
    if (D.d.id !== id) return followArticle()
    if (d instanceof Error) cannotRead(d)
    else showAnew(d)
  }
}
start({
  init: (m) => { U.active = m.active !== false; placeFrom(m); renew(true) },
  route: placeFrom,
  tick: () => renew(),
  active: (m) => { U.active = m.active !== false; lookAgain(); if (U.active) renew(); else { flush(); D?.player?.pause() } },
  reload,
})

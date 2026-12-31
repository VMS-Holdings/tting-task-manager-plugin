// The frame: which tab is open, what the server last said, and the messages of the app.
/** What the server says: `state`. */
let S = null
/** What only the screen knows. Each view keeps its own under its name. */
const U = { tab: 'sales' }
let turn = 0

/** `draw()` shows a tab from `S` and `U`; `enter(args)` is told how the tab was come to. */
const VIEWS = { sales: salesView, receive: receiveView, report: reportView, book: bookView }

function drawTabs() {
  put('tabs', h('div', { class: 'seg', role: 'tablist', 'aria-label': t('tab.label') }, Object.keys(VIEWS).map((v) =>
    h('button', { type: 'button', role: 'tab', id: 'tab-' + v, 'aria-selected': String(U.tab === v), 'aria-controls': 'view-' + v, onclick: () => goTab(v) }, t('tab.' + v)))),
  h('span', { class: 'gap' }), btn([svg('gear'), t('tab.settings')], openSettings, 'quiet', { id: 'open-settings' }))
}
function drawBanner() {
  put('banner', S.sample.on && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'sample-clear' })))
}
function draw() {
  drawBanner()
  drawTabs()
  for (const v of Object.keys(VIEWS)) byId('view-' + v).hidden = v !== U.tab
  VIEWS[U.tab].draw()
  mark()
}
/** Opens a tab. `args` go to its `enter`, such as a filter. */
function goTab(tab, args = {}) {
  U.tab = tab
  VIEWS[tab].enter?.(args)
  still(draw)
  scrollTo(0, 0)
}

// ---------- where the person is, for the app's back and forward ----------
/** The tab and what is open in it: `receive/ledger-5`, `book-items`. */
const underSheets = () => U.tab === 'receive' && receiveView.customer() ? `receive/ledger-${receiveView.customer()}` : U.tab === 'book' && bookView.list() === 'items' ? 'book-items' : U.tab
/** The sheets over it come after, from the first opened to the last: `receive/ledger-5/sale-42/form-edit-42`. */
const placeOf = () => [underSheets(), ...SHEETS.map((p) => p.place).filter(Boolean)].join('/')
const SHOWS = {
  sale: (id) => openSale(Number(id)), bundle: (ids) => openBundle(ids.split('.').map(Number)), payment: (id) => openPayment({ id: Number(id) }),
  form: (as, id) => openSaleForm(as === 'for' ? { customer_id: Number(id) } : as ? { as, id: Number(id) } : {}),
  customer: (id) => openCustomer({ id: Number(id) }), item: (id) => openItem({ id: Number(id) }), settings: () => openSettings(),
}
/** So many places the app led to are still being opened. Only where that ends is told, not what is passed on the way. */
let ahead = 0
const mark = () => { if (!ahead) markPlace(placeOf()) }
let known, way = new Promise((done) => { known = done })
onPlace((at) => {
  ahead++
  way = way.then(() => follow(at)).catch(sayError).then(() => { ahead--; mark() })
})
async function follow(at) {
  const parts = at.split('/'), page = parts.splice(0, parts[1]?.startsWith('ledger-') ? 2 : 1).join('/')
  const same = page === underSheets()
  const kept = same ? [...SHEETS, null].findIndex((p, n) => !p || p.place !== parts[n]) : 0
  while (SHEETS.length > kept) {
    const p = topSheet()
    await closeSheet()
    if (topSheet() === p) return
  }
  const [tab, , id] = page.split(/[-/]/)
  if (!same) goTab(VIEWS[tab] ? tab : 'sales', { customer_id: Number(id) || null, list: page === 'book-items' ? 'items' : 'customers' })
  for (const [name, ...of] of parts.slice(kept).map((p) => p.split('-'))) {
    const open = SHEETS.length
    await SHOWS[name]?.(...of)
    if (SHEETS.length === open) return
  }
}

async function load() {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) {
    if (mine !== turn) return
    if (S) return sayError(e)
    byId('app').hidden = false
    return put('banner', h('div', { class: 'banner' }, h('span', {}, errorText(e)), btn(t('act.retry'), () => { put('banner'); load() }, 'small', { id: 'retry' })))
  }
  if (mine !== turn) return
  const begin = !S, moved = S && S.rev !== s.rev
  S = s
  if (begin) VIEWS[U.tab].enter?.({})
  still(draw)
  byId('app').hidden = false
  if (begin) known()
  if (moved) topSheet()?.renew?.()
}
/** One change, then what is kept is read again. Gives what the work gave, or undefined when it failed. */
async function run(work) {
  let out
  try { out = await work() } catch (e) { sayError(e) }
  await load()
  return out
}

const loadSample = once(async () => {
  await run(() => call('sample.load'))
  goTab('sales')
})
const clearSample = once(async () => {
  const { own } = await call('sample.check')
  if (!await confirmAsk(t('sample.clear_title'), inRow(t('sample.clear_body'), own > 0 && t('sample.clear_own', { n: own })), t('sample.clear'), true)) return
  await run(async () => { await call('sample.clear'); say(t('sample.cleared')) })
})

/** What the assistant changes, a finished reading and a new day show up by themselves. */
let peeking = false
/** Also behind another window of the app. Not while a sheet is typed in: closing it catches up. */
async function peek() {
  if (!S || document.hidden || peeking || (topSheet() && !topSheet().renew)) return
  peeking = true
  try { const now = await call('rev'); if (now.rev !== S.rev || now.today !== S.today) await load() } catch (e) { console.error(e) } finally { peeking = false }
}
const waitingAi = () => S?.draft?.state === 'reading' || S?.chase?.writing
setInterval(() => { if (waitingAi()) peek() }, 700)
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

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
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'tick' || m.kind === 'active') peek()
  placeFrom(m)
})
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closeSheet() })
post({ kind: 'ready' })

// The frame: which tab is open, what the server last said (`S`), and reading it again when something changed.
let S = null
/**
 * What only the screen knows. `behind`: why what is saved could not be read again. `own`: so many deletions of the person are on
 * their way. `changing`: so many changes are.
 */
const U = { tab: 'sales', behind: null, own: 0, changing: 0 }
let turn = 0

/**
 * `draw()` shows a tab from `S` and `U`; `enter(args)` is told how the tab was come to. `read(s)` reads what a tab shows beside the
 * state and gives the function that keeps it, `fill()` draws only that. `known(s)` lets go of a filter whose subject is deleted.
 */
const VIEWS = { sales: salesView, receive: receiveView, report: reportView, book: bookView }

function drawTabs() {
  put('tabs', h('div', { class: 'seg', role: 'tablist', 'aria-label': t('tab.label') }, Object.keys(VIEWS).map((v) =>
    h('button', { type: 'button', role: 'tab', id: 'tab-' + v, 'aria-selected': String(U.tab === v), 'aria-controls': 'view-' + v, onclick: () => goTab(v) }, t('tab.' + v)))),
  h('span', { class: 'gap' }), btn([svg('gear'), t('tab.settings')], openSettings, 'quiet', { id: 'open-settings' }))
}
function drawBanner() {
  put('banner', S.sample.on && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'sample-clear' })))
}
let toldBehind = ''
/** Made again only when it says something else: its button may have the focus. */
function drawBehind() {
  const sign = JSON.stringify([lang, !!S, U.behind])
  if (sign === toldBehind) return
  toldBehind = sign
  put('failed', U.behind && h('div', { class: 'banner', role: 'status' }, h('span', {}, S ? t('error.behind') : U.behind), btn(t('act.retry'), load, 'small', { id: 'retry' })))
}
function draw() {
  byId('app').hidden = false
  drawBehind()
  if (!S) return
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
  look()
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

/** Reads what is saved and gives back the function that draws it. Only the newest reading is drawn. */
async function read() {
  const mine = ++turn
  let show
  try {
    const s = await call('state'), keep = await VIEWS[U.tab].read?.(s)
    show = () => { keep?.(); take(s) }
  } catch (e) { show = () => missed(e) }
  return () => { if (mine === turn) show() }
}
function take(s) {
  const first = !S, moved = !!S && (S.rev !== s.rev || S.today !== s.today)
  S = s
  U.behind = null
  // Said now or not at all: a filter in another tab is not told of when that tab is opened.
  if (U.own) for (const v of Object.values(VIEWS)) v.known?.(s)
  draw()
  if (first) known()
  const p = topSheet()
  if (!p || !(moved || p.late)) return
  // What was just saved from a sheet closes it. When it does not, `peek` brings the sheet up to date.
  if (U.changing) p.late = true
  else renewSheet()
}
/** What was on the screen stays, with a line that says so. */
function missed(e) {
  if (S && !U.behind && topSheet()) say(t('error.behind'), { error: true, ms: 6000 })
  U.behind = errorText(e)
  byId('app').hidden = false
  drawBehind()
}
async function load() {
  const show = await read()
  while (TYPED.composing) await TYPED.composing
  drawAround(show, false)
}
/** Reads only what the open tab shows beside the state: its filter or its period is another one. */
async function look() {
  const { tab } = U
  if (!S || !VIEWS[tab].read) return
  try {
    const keep = await VIEWS[tab].read(S)
    if (tab === U.tab) still(() => { keep(); VIEWS[tab].fill() })
  } catch (e) { missed(e) }
}
/** Nothing is read by itself while a change of the person is on its way. */
async function changing(work) {
  U.changing++
  try { return await work() } finally { U.changing-- }
}
/** One change, then what is kept is read again. Gives what the work gave, or undefined when it failed. */
async function run(work) {
  let out
  await changing(async () => {
    try { out = await work() } catch (e) { sayError(e) }
    await load()
  })
  return out
}
/** What the person deletes here is gone without a word about it. */
async function owned(work) {
  U.own++
  try { return await work() } finally { U.own-- }
}

const loadSample = once(async () => {
  await run(() => call('sample.load'))
  goTab('sales')
})
const clearSample = once(async () => {
  const { own } = await call('sample.check')
  if (!await confirmAsk(t('sample.clear_title'), inRow(t('sample.clear_body'), own > 0 && t('sample.clear_own', { n: own })), t('sample.clear'), true)) return
  await owned(() => run(async () => { await call('sample.clear'); say(t('sample.cleared')) }))
})

/** What the assistant changes, a finished reading and a new day show up by themselves, also behind another window of the app. */
let peeking = false
async function peek() {
  if (document.hidden || peeking || U.changing || (!S && !U.behind)) return
  peeking = true
  try {
    const now = U.behind ? null : await call('rev')
    if (!now || now.rev !== S.rev || now.today !== S.today) await refresh()
    else if (topSheet()?.late) await renewSheet()
  } catch (e) { missed(e) } finally { peeking = false }
}
const waitingAi = () => S?.draft?.state === 'reading' || S?.chase?.writing
setInterval(() => { if (waitingAi()) peek() }, 700)
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closeSheet() })

start({
  init(m) {
    placeFrom(m)
    if (!S) return load()
    // Another language: what is here at once, and the server's own texts after it.
    still(() => { draw(); if (topSheet()) drawSheets() })
    refresh()
    renewSheet()
  },
  reload: read,
  active: peek,
  tick: peek,
  route: placeFrom,
})

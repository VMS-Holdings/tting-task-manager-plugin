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
}
/** Opens a tab. `args` go to its `enter`, such as a filter. */
function goTab(tab, args = {}) {
  U.tab = tab
  VIEWS[tab].enter?.(args)
  still(draw)
  scrollTo(0, 0)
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
})
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closeSheet() })
post({ kind: 'ready' })

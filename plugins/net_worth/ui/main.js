// The state of the screen, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. */
const U = {
  tab: 'items', by: 'kind', only: null, metric: 'net', table: false, a: null, b: null, parts: new Set(), closedOpen: null,
  open: false, preview: null, reading: null, saving: false, sameOpen: false, bulk: null, budget: null, looking: null, boxError: null, fresh: new Set(), active: true,
}
let turn = 0

function draw() {
  drawBanner()
  drawTop()
  drawFirst()
  drawComposer()
  drawTabs()
  drawBody()
}
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state', { ...(U.a && { a: U.a }), ...(U.b && { b: U.b }) }) } catch (e) {
    if (mine !== turn) return
    return S ? sayError(e) : failed(e)
  }
  if (mine !== turn) return
  const begin = !S, moved = S && S.rev !== s.rev
  S = s
  if (S.empty || (begin && !S.items.length)) U.bulk = U.only = null
  if (begin || U.reading === 'away') resume(begin)
  else if (moved && U.preview) calcSoon(0)
  still(draw)
  readBudget()
  byId('app').hidden = false
  if (!begin) return P?.follow?.()
  drawChart()
  grow()
  if (S.empty) box.focus({ preventScroll: true })
}
/** Goes on with what was being written. A reading begun before this screen opened is waited for. */
function resume(begin) {
  const d = S.draft ?? {}
  if (begin && d.text && !box.value) box.value = d.text
  U.open ||= !!d.text
  U.reading = d.reading ? 'away' : null
  if (!U.reading) usePreview(d.preview)
  drawCheck()
}
function failed(e) {
  byId('app').hidden = false
  byId('composer').hidden = true
  put('body', h('div', { class: 'card' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => { byId('composer').hidden = false; put('body'); load() }, '', { id: 'retry' })))
}
/** One change, then what the screen shows is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

/** Changes made by the assistant, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.saving) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today || U.reading === 'away' || (S.looking && !U.looking)) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
async function readBudget() {
  if (!S?.changes || U.tab !== 'trend' || !U.active || document.hidden) return
  const { a, b } = S.changes
  let seen = null
  try { seen = await call('budget.read', { a, b }) } catch (e) { console.error(e) }
  if (S.changes?.a !== a || S.changes.b !== b || JSON.stringify(seen) === JSON.stringify(U.budget)) return
  U.budget = seen
  if (U.tab === 'trend') still(drawBody)
}
setInterval(readBudget, 60000)
document.addEventListener('visibilitychange', () => { peek(); readBudget() })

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
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'files' && m.items?.[0]) takeFile(m.items[0].name ?? m.items[0].path, async () => new Uint8Array((await call('file.read', { path: m.items[0].path })).bytes))
  if (m.kind === 'tick') peek()
  if (m.kind === 'active') { U.active = m.active !== false; peek(); readBudget() }
  placeFrom(m)
})
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closePanel() })
/** WebKit can stay scrolled past the end, on an empty screen, when the page gets shorter during a smooth scroll. */
function keepInPage() {
  const end = Math.max(0, document.documentElement.scrollHeight - innerHeight)
  if (scrollY > end) scrollTo(0, end)
}
let inPageTimer
new ResizeObserver(() => { keepInPage(); clearTimeout(inPageTimer); inPageTimer = setTimeout(keepInPage, 700) }).observe(byId('app'))
makeComposer()
post({ kind: 'ready' })

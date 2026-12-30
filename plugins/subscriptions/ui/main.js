// The state of the screen, and the messages of the app.
/** What the server says is kept. */
let S = null
/** What only the screen knows. */
const U = {
  tab: 'list', month: null, q: '', cat: '', sort: 'date', ended: false, fresh: new Set(), active: true, ask: false,
  open: false, preview: null, sum: null, rest: false, finding: null, saving: false, reviewing: null, boxError: null,
}
let turn = 0

/** Draws again and puts the focus back where it was. */
function redraw(work) {
  const el = document.activeElement, at = spot(el)
  work()
  if (at && !el.isConnected) document.querySelector(at)?.focus({ preventScroll: true })
}
const draw = () => redraw(() => {
  if (S.empty) U.tab = 'list'
  drawFirst()
  drawBanner()
  drawTop()
  drawComposer()
  drawAsk()
  drawTabs()
  drawTab()
})
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state', U.month ? { month: U.month } : {}) } catch (e) { return S ? sayError(e) : failed(e) }
  if (mine !== turn) return
  // The month that was picked may have gone by.
  if (U.month && !s.due.months.some((m) => m.month === U.month)) { U.month = null; return load() }
  const begin = !S, moved = !begin && S.currency !== s.currency
  S = s
  if (begin || U.finding === 'away') resume(begin)
  draw()
  if (moved && U.preview) sumRows()
  byId('app').hidden = false
  if (begin) { grow(); if (S.empty) box.focus() }
}
/** Goes on with what was being written. A search begun before this screen opened is waited for. */
function resume(begin) {
  const d = S.draft ?? {}
  if (begin && d.text && !box.value) { box.value = d.text; U.open = true }
  U.finding = d.finding ? 'away' : null
  if (!U.finding && d.preview) usePreview(d.preview)
  drawPreview()
}
function failed(e) {
  byId('app').hidden = false
  for (const id of ['composer', 'preview']) byId(id).hidden = true
  put('failed', h('p', {}, errorText(e)), btn(t('error.retry'), () => { put('failed'); byId('composer').hidden = false; load() }))
}
/** One change, then what is kept is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

/** Changes made by the assistant, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || P) return
  peeking = true
  try {
    const now = await call('rev')
    if (!P && (now.rev !== S.rev || now.today !== S.today || U.finding === 'away' || (S.review.running && !U.reviewing))) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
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
    U.active = m.active !== false
    drawPanel()
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'files' && m.items?.[0]) takeFile(m.items[0].name ?? m.items[0].path, async () => new Uint8Array((await call('file.read', { path: m.items[0].path })).bytes))
  if (m.kind === 'tick') peek()
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closePanel() })
makeComposer()
makeTools()
post({ kind: 'ready' })

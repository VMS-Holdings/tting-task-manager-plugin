// The state of the screen, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. */
const U = {
  tab: 'mine', open: false, preview: null, reading: null, saving: false, boxError: null, how: false, steps: new Set(), none: false, dismissed: false,
  finding: null, unfolded: new Set(), sim: {}, fresh: new Set(), active: true,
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
const idsOf = (s) => ['jobs', 'sides', 'family', 'spends'].flatMap((k) => s[k])
/** What the rows of an open preview are read against. */
const versions = (s) => [s.me.v, ...idsOf(s).map((r) => `${r.id}:${r.v}`)].join()
async function load(fresh = false) {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) {
    if (mine !== turn) return
    return S ? sayError(e) : failed(e)
  }
  if (mine !== turn) return
  const old = S
  S = s
  if (fresh && old) { const had = new Set(idsOf(old).map((r) => r.id)); U.fresh = new Set(idsOf(s).map((r) => r.id).filter((id) => !had.has(id))) }
  byId('app').hidden = false
  if (!old) resume()
  else if (U.preview && !U.saving && versions(old) !== versions(s)) lookSoon(0)
  still(draw)
  U.fresh = new Set()
  if (!old && S.empty) box.focus({ preventScroll: true })
  if (P) followPanel()
}
/** Reads again and marks what is new for a moment. */
const loadFresh = () => load(true)
/** Goes on with what was being written. */
function resume() {
  const d = S.draft ?? {}
  if (d.text && !box.value) box.value = d.text
  U.open = !!d.text
  usePreview(d.preview)
  drawCheck()
  if (d.preview) lookSoon(0)
}
function failed(e) {
  byId('app').hidden = false
  byId('composer').hidden = true
  put('top', h('div', { class: 'failed' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => { put('top'); byId('composer').hidden = false; load() }, '', { id: 'retry' })))
}

/** Changes made by the assistant, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.saving) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
/** Leaving the screen saves what waits to be saved. */
function leave() {
  if (keepTimer) sendDraft()
  saveNote()
}
document.addEventListener('visibilitychange', () => document.hidden ? leave() : peek())
addEventListener('pagehide', leave)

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
    framed = null
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'files' && m.items?.[0]) m.items.length > 1 ? takeFile('') : takeFile(m.items[0].name ?? m.items[0].path, async () => new Uint8Array((await call('file.read', { path: m.items[0].path })).bytes))
  if (m.kind === 'active') { U.active = m.active !== false; U.active ? peek() : leave() }
  placeFrom(m)
})
/** WebKit can stay scrolled past the end, on an empty screen, when the page gets shorter during a smooth scroll. */
function keepInPage() {
  const end = Math.max(0, document.documentElement.scrollHeight - innerHeight)
  if (scrollY > end) scrollTo(0, end)
}
let inPageTimer
new ResizeObserver(() => { keepInPage(); clearTimeout(inPageTimer); inPageTimer = setTimeout(keepInPage, 700) }).observe(byId('app'))
makeComposer()
post({ kind: 'ready' })

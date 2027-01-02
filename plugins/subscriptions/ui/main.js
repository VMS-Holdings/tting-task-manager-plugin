// The state of the screen, and the messages of the app.
/** What the server says is kept. */
let S = null
/** What only the screen knows. */
const U = {
  tab: 'list', month: null, q: '', cat: '', sort: 'date', ended: false, fresh: new Set(), active: true, ask: false,
  open: false, preview: null, sum: null, rest: false, finding: null, saving: false, reviewing: null, boxError: null,
}
let asked = 0, shown = 0

const paint = () => {
  if (S.empty) U.tab = 'list'
  drawFirst()
  drawBanner()
  drawTop()
  drawComposer()
  drawAsk()
  drawTabs()
  drawTab()
}
const draw = () => drawAround(paint)
const readState = () => call('state', U.month ? { month: U.month } : {})
/** An answer to an older question never replaces a newer one. */
function takeState(mine, s) {
  if (mine < shown) return
  shown = mine
  show(s)
}
async function load() {
  const mine = ++asked
  let s
  try { s = await readState() } catch (e) { return S ? sayError(e) : failed(e) }
  // A redraw would cut off a character that is still being put together.
  await TYPED.composing
  takeState(mine, s)
  followPanel()
}
async function reread() {
  const mine = ++asked
  const s = await readState()
  return () => {
    takeState(mine, s)
    // The panel follows once its boxes are as the person left them.
    queueMicrotask(followPanel)
  }
}
function show(s) {
  // The month that was picked may have gone by.
  if (U.month && !s.due.months.some((m) => m.month === U.month)) { U.month = null; load() }
  const begin = !S, moved = !begin && S.currency !== s.currency
  // The box folds once there is a subscription, but not while the person is writing in it.
  if (S?.empty && (box.value.trim() || document.activeElement === box)) U.open = true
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

/** What another window or a new day changed shows up by itself. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today || U.finding === 'away' || (S.review.running && !U.reviewing)) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closePanel() })
makeComposer()
makeTools()
start({
  init(m) { placeFrom(m); U.active = m.active !== false; drawPreview(); drawPanel(); load() },
  reload: reread,
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
  tick: peek,
  files(m) {
    const [f] = m.items ?? []
    if (f) takeFile(f.name ?? f.path, async () => new Uint8Array((await call('file.read', { path: f.path })).bytes))
  },
})

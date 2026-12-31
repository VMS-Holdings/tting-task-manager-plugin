// The state of the screen, and the messages of the app.
/** What the server says about the month on the screen. */
let S = null
/** What only the screen knows. */
const U = { month: null, filter: null, preview: null, reading: null, looking: false, saving: false, boxError: null, fresh: new Set(), active: true, asked: new Set(), allOffers: false }
let turn = 0

const paint = () => { drawBanner(); drawFirst(); drawMonth(); drawComposer() }
const draw = () => drawAround(paint)
const readState = () => call('state', { month: U.month })
async function load() {
  const mine = ++turn
  let s
  try { s = await readState() } catch (e) { return S ? sayError(e) : failed(e) }
  // A redraw would cut off a character that is still being put together.
  await TYPED.composing
  if (mine !== turn) return
  show(s)
  followPanel()
}
/** For `start`: the app says that a tool changed something. */
async function reread() {
  const mine = ++turn
  const s = await readState()
  return () => {
    if (mine !== turn) return
    show(s)
    // The panel follows once the boxes are as the person left them.
    queueMicrotask(followPanel)
  }
}
function show(s) {
  const begin = !S, moved = S && S.currency !== s.currency
  S = s
  // The amounts of the rows to check were read in the currency before.
  if (moved && U.preview) { U.preview = null; drawPreview() }
  if (begin || U.reading === 'away') resume(begin)
  draw()
  byId('app').hidden = false
  if (begin) { grow(); if (S.empty) box.focus() }
  if (!U.asked.has(S.month.month)) readOffers()
}
/** Goes on with what was being written. A reading begun before this screen opened is waited for. */
function resume(begin) {
  const d = S.draft ?? {}
  if (begin && d.text && !box.value) box.value = d.text
  U.reading = d.reading ? 'away' : null
  if (!U.reading && d.preview) usePreview(d.preview)
  drawPreview()
}
function failed(e) {
  byId('app').hidden = false
  put('month', h('div', { class: 'card' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => { put('month'); load() })))
}
/** One change, then what the screen shows is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

/** Changes made by the assistant, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today || U.reading === 'away') await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', () => { peek(); readOffers() })

addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closePanel() })
makeComposer()
start({
  init(m) { U.active = m.active !== false; drawPreview(); drawPanel(); load() },
  reload: reread,
  active(m) { U.active = m.active !== false; peek(); readOffers() },
  tick: peek,
  files(m) {
    const [f] = m.items ?? []
    if (f) takeFile(f.name ?? f.path, async () => new Uint8Array((await call('file.read', { path: f.path })).bytes))
  },
})

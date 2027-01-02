// The state of the screen, and the messages of the app.
/** What the server says is kept. */
let S = null
/** What only the screen knows. */
const U = { active: true, open: false, ended: false, next: false, budget: null, reading: null, preview: null, rows: [], saving: false, touched: false, boxError: null, fresh: new Set(), goal: null, finding: false }
let turn = 0

/** Draws again and puts the focus and the cursor back where they were. */
function redraw(work) {
  const el = document.activeElement, at = spot(el)
  const [from, to] = el?.matches?.('input[type=text], textarea') ? [el.selectionStart, el.selectionEnd] : []
  work()
  if (!at || document.activeElement === el) return
  const now = el.isConnected ? el : document.querySelector(at)
  now?.focus({ preventScroll: true })
  if (from != null) now?.setSelectionRange?.(from, to)
}
const draw = () => redraw(() => {
  drawBanner()
  drawFirst()
  drawSum()
  drawNext()
  drawComposer()
  drawList()
  drawRecords()
  if (!U.finding) markPlace(placeOf())
})
/** `goals`, and `goals/12` with that goal open at the side. */
const placeOf = () => U.goal == null ? 'goals' : `goals/${U.goal}`
let going = 0
onPlace(async (at) => {
  const id = Number(at.split('/')[1]), mine = ++going
  if (!S) { U.goal = id || null; return }
  if (id && !goalOf(id)) await findGoal(id)
  if (mine !== going) return
  if (goalOf(id)) await openGoal(id)
  else await closePanel()
  markPlace(placeOf())
})
/** A widget or an assistant outside the app can be ahead of the list this window has. */
async function findGoal(id) {
  U.finding = true
  try {
    const s = await call('state')
    if (!goalOf(id)) show(s)
  } catch (e) { sayError(e) } finally { U.finding = false }
  P?.refresh()
}
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) { return S ? sayError(e) : failed(e) }
  if (mine !== turn) return
  show(s)
  P?.refresh()
}
/** For `start`: the app says that a tool changed something. */
async function reread() {
  const mine = ++turn
  const s = await call('state')
  return () => {
    if (mine !== turn) return
    show(s)
    // The panel takes the new values once the boxes are as the person left them.
    queueMicrotask(() => P?.refresh())
  }
}
function show(s) {
  const begin = !S, moved = !begin && S.currency !== s.currency
  // A goal that was not there before fills up from nothing.
  if (!begin) for (const g of s.goals) if (!S.goals.some((x) => x.id === g.id)) shown.set('list' + g.id, 0)
  S = s
  if (begin) {
    if (s.draft?.text) { box.value = s.draft.text; U.open = true }
    U.preview = s.draft?.preview ?? null
    if (!goalOf(U.goal)) U.goal = null
  }
  draw()
  if (begin || moved) drawPreview()
  else if (U.preview) sumRows()
  byId('app').hidden = false
  loadRecords()
  if (!begin) return
  grow()
  if (S.empty) box.focus()
  readBudget()
  if (U.goal != null) openGoal(U.goal)
}
function failed(e) {
  byId('app').hidden = false
  byId('composer').hidden = true
  put('failed', h('p', {}, S ? faultText(e) : t('error.failed')), btn(t('error.retry'), () => { put('failed'); byId('composer').hidden = false; load() }))
}
/** One change without a way back, then what is kept is read again. */
const run = (work, key) => once(key, async () => {
  try { await work() } catch (e) { sayError(e) }
  await load()
})

/** Changes made by the assistant or in another window, and a new month, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.saving || P?.saving || busy.size) return
  peeking = true
  try {
    const now = await call('rev')
    if (!P?.saving && !busy.size && (now.rev !== S.rev || now.month !== S.month)) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
async function readBudget() {
  if (!S || !U.active || document.hidden) return
  let b = null
  try { b = await call('budget.read') } catch (e) { console.error(e) }
  if (JSON.stringify(b) === JSON.stringify(U.budget)) return
  U.budget = b
  redraw(drawSum)
}
setInterval(readBudget, 60000)
document.addEventListener('visibilitychange', () => { peek(); readBudget() })

addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing) return
  if (P) closePanel()
  else if (!byId('cap-form').hidden) closeCapacity()
})
makeComposer()
start({
  init(m) { U.active = m.active !== false; placeFrom(m); load() },
  reload: reread,
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek(); readBudget() },
})

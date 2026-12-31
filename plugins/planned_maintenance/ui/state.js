// What the person looks at (`U`), what is saved (`S` and the answers in `kept`), and the app around them.
let S = null
const U = { at: { tab: 'status', sub: 'now' }, panel: null, windows: [], picked: new Set(), filters: {}, active: true, busy: new Set() }

// ---------- answers ----------
const kept = new Map()
/** The questions of this drawing that got no answer. */
const failed = new Set()
/** This drawing still waits for an answer. */
let unread = false
/** Counts the drawings: an answer the last one asked for is kept until a newer one is there. */
let drawn = 0
/** The answer to a question about what was deleted meanwhile. */
const isGone = (error) => String(error?.message).includes('error.gone')
/** The last answer to a question. Asks again when something was saved since, and shows the old one meanwhile. `told`: the one who asks says by itself that it is gone. */
function ask(method, args = {}, told = false) {
  const key = method + JSON.stringify(args)
  const slot = kept.get(key) ?? {}
  kept.set(key, slot)
  slot.drawn = drawn
  if (slot.rev === S.rev) {
    if (slot.error && slot.value === undefined) failed.add(slot)
    return slot.value
  }
  if (!slot.asking) {
    slot.asking = true
    const rev = S.rev
    if (slot.value === undefined) unread = true
    call(method, args).then((value) => { Object.assign(slot, { value, rev, error: null }); if (method === 'jobs.list') U.leaving = null }, (error) => {
      // Gone stays gone: it is said once, and not after everything that is saved.
      const known = isGone(error) && (told || isGone(slot.error))
      Object.assign(slot, { rev, error })
      if (slot.value !== undefined && !known) sayError(error)
    }).finally(() => { slot.asking = false; draw() })
  } else if (slot.value === undefined) unread = true
  return slot.value
}
/** `ask` for the one record at the side: `null` when it is gone, also when it was read before. */
function askSide(method, args) {
  const value = ask(method, args, true), slot = kept.get(method + JSON.stringify(args))
  if (!isGone(slot.error)) return value
  failed.delete(slot)
  return null
}
const shown = new Map()
/** `ask`, but while a changed question waits, the answer shown before under this name stays on the screen. */
function askSoft(name, method, args) {
  const now = ask(method, args)
  if (now !== undefined) shown.set(name, now)
  return now ?? shown.get(name)
}
const PAGE = 200
const pages = new Map()
/** A long list, 200 rows at a time. `more` brings the next ones and is null at the end. */
function askPages(name, method, args) {
  const key = name + JSON.stringify(args), n = pages.get(key) ?? 1
  const first = askSoft(name, method, { ...args, limit: PAGE, offset: 0 })
  if (!first) return
  const rows = new Map(first.rows.map((r) => [r.id, r]))
  let full = true
  for (let i = 1; i < n; i++) {
    const next = ask(method, { ...args, limit: PAGE, offset: i * PAGE })
    if (next) next.rows.forEach((r) => rows.set(r.id, r))
    else full = false
  }
  return { ...first, rows: [...rows.values()], waiting: !full, more: first.total > n * PAGE ? () => { if (full) { pages.set(key, n + 1); draw() } } : null }
}
/** How many changes of the person are being saved and read again. What comes from outside waits for them. */
let changing = 0
/** One change, then what is saved is read again. Answers undefined when it failed. */
async function run(work, busy = 'work') {
  if (U.busy.has(busy)) return
  U.busy.add(busy)
  changing++
  draw()
  let out
  try {
    try { out = await work() } catch (e) { sayError(e) }
    U.busy.delete(busy)
    await load()
  } finally { changing-- }
  return out
}
/** `call` for what may delete: the person knows what is gone, so what shows it closes without a word, before the next drawing. */
async function send(method, args) {
  const out = await call(method, args)
  if (!/\.(delete|undo|clear)$/.test(method)) return out
  for (const w of await goneWindows()) { w.dirty = false; closeWindow(w) }
  const side = { job: 'job.get', part: 'part.get' }[U.panel?.kind]
  if (side && (await isLost(side, U.panel.id))) closePanel()
  return out
}
const change = (method, args, busy = `${method}${args?.id ?? ''}`) => run(() => send(method, args), busy)
/** `change` for what has no window of its own: a blocked value, or something changed or deleted meanwhile, is said at the bottom and answers undefined. */
async function commit(method, args, busy) {
  const out = await change(method, args, busy)
  const why = out?.bad ? badText(out.bad[0]) : out?.conflict ? t('error.changed') : out?.gone ? t('error.gone') : null
  if (why) return say(why, { error: true, ms: 6000 })
  return out
}

// ---------- what is deleted while a window shows it ----------
const isLost = (method, id) => call(method, { id }).then(() => false, isGone)
const ONE = { part: 'part.get', def: 'def.get', completion: 'completion.get', jobset: 'job.get', vessel: 'vessel.get' }
/** The open windows whose record is gone. Of several jobs in a window only those that are left stay in it. */
async function goneWindows() {
  const gone = []
  for (const w of U.windows) {
    if (ONE[w.kind]) { if (w.id && (await isLost(ONE[w.kind], w.id))) gone.push(w) }
    else if (w.kind === 'stay') { if (w.id && !(await call('stay.list', { vessel: w.vessel }).then((r) => r.rows.some((s) => s.id === w.id), (e) => !isGone(e)))) gone.push(w) }
    else if (['complete', 'move'].includes(w.kind)) {
      const left = []
      for (const j of w.jobs) if (!(await isLost('job.get', j.id))) left.push(j)
      if (!left.length) gone.push(w)
      else w.jobs = left
    } else for (const id of [w.kind === 'copy' && w.ship, w.kind === 'sheet' ? w.to !== 'fleet' && w.to : w.kind === 'copy' ? w.to : w.vessel]) if (id && !gone.includes(w) && (await isLost('vessel.get', id))) gone.push(w)
  }
  return gone
}
/** Somebody else deleted it: a window closes and that is said. One with something typed in it stays, so that it can be copied. */
function tellGone(list) {
  for (const w of list) {
    if (!w.dirty || ['copy', 'hours'].includes(w.kind)) { w.dirty = false; closeWindow(w); say(t('window.gone'), { error: true, ms: 6000 }) }
    // The text stays, for a ship that the person picks: `null` is not filled in by the window.
    else if (['log', 'sheet'].includes(w.kind)) { Object.assign(w, { vessel: null, to: null, rows: null, reading: null }); say(t('window.gone'), { error: true, ms: 6000 }) }
    else if (w.jobs) { w.bad = [{ error: 'error.gone', id: w.jobs[0].id }]; showBad(w) }
    else { w.gone = true; showBad(w) }
  }
}

// ---------- moving around ----------
const SUBS = { status: ['now', 'year'], jobs: ['active', 'planned'], vessel: ['jobs', 'year', 'history', 'hours', 'parts'], fleet: ['parts', 'defs'], reports: ['overdue', 'hours', 'critical', 'conditions', 'history', 'changes'] }
/** Opens a screen. Each screen comes back at the small tab it was left at; a ship starts at its jobs. */
function go(tab, more = {}) {
  const left = (U.filters.subs ??= {})
  const sub = more.sub ?? (tab !== 'vessel' && SUBS[tab]?.includes(left[tab]) ? left[tab] : SUBS[tab]?.[0])
  if (tab !== 'vessel' && sub) left[tab] = sub
  const moved = tab !== U.at.tab || sub !== U.at.sub || more.id !== U.at.id
  U.at = { tab, ...more, sub }
  if (moved) Object.assign(U, { panel: null, chosen: null, reply: null, stay: null })
  U.picked.clear()
  draw()
  requestAnimationFrame(() => document.querySelectorAll('#top [aria-current], #sub [aria-selected="true"]').forEach((x) => x.scrollIntoView({ block: 'nearest', inline: 'nearest' })))
  keepView()
}
let keeping
/** Filters and the chosen tab are still there the next time. */
function keepView() {
  clearTimeout(keeping)
  keeping = setTimeout(() => call('view.save', { view: { at: U.at, filters: U.filters } }).catch(console.error), 500)
}
/** What was pressed last. WebKit gives a pressed button no focus, so `activeElement` does not tell. */
let pressed = null
addEventListener('pointerdown', (e) => { pressed = e.target.closest?.('button, summary, input, select, textarea') }, true)
addEventListener('keydown', () => { pressed = null }, true)
/** The focus goes to the first field of a window and comes back to where it was when the window closes. */
const openWindow = (w) => { w.from = pressed ?? document.activeElement; U.windows.push(w); draw() }
function closeWindow(w) {
  const i = U.windows.indexOf(w)
  if (i < 0) return
  U.windows.splice(i, 1)
  draw()
  requestAnimationFrame(() => giveFocus(w.from))
}
async function closeTop() {
  const w = U.windows.at(-1)
  if (!w) return closePanel()
  if (w.asking) return
  w.asking = true
  const go = !w.dirty || (await confirmAsk(t('window.discard'), t('window.discard_body'), t('window.discard_ok'), true))
  w.asking = false
  if (go) closeWindow(w)
}
const giveFocus = (to) => (to?.isConnected && to !== document.body ? to : byId('view'))?.focus({ preventScroll: true })
const openPanel = (p) => { p.from = U.panel?.from ?? pressed ?? document.activeElement; U.panel = p; draw() }
const closePanel = () => { const p = U.panel; U.panel = null; draw(); if (p) requestAnimationFrame(() => giveFocus(p.from)) }
const openJob = (id) => openPanel({ kind: 'job', id })

/** What each file of the screen draws: whole screens, the right end of the lower bar, panels at the side, windows. */
const SIDE = {}
const SCREENS = {}
const PANELS = {}
const WINDOWS = {}

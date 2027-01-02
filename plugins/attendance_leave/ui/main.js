// The state of the screen, its tabs, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. `month` and `as_of` are null while the server chooses. `input` is null while its content decides. */
const U = { tab: 'month', month: null, as_of: null, input: null, applied: null, noUndo: false, allIssues: false, stuck: {}, picked: new Map(), filter: { staff: null, state: null }, requests: 50, gone: false, menu: false, saving: false, active: true }
let turn = 0, loadedAt = 0

const TABS = ['month', 'leave', 'staff', 'settings']
const DRAW = { month: () => drawMonth(), leave: () => drawLeave(), staff: () => drawStaff(), settings: () => drawSettings() }
function drawTop() {
  paint('top', [U.tab, S.sample], () => [
    h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('tab.label'), onkeydown: (e) => {
      const by = { ArrowRight: 1, ArrowLeft: -1 }[e.key], to = by ? (TABS.indexOf(U.tab) + by + TABS.length) % TABS.length : e.key === 'Home' ? 0 : e.key === 'End' ? TABS.length - 1 : null
      if (to === null) return
      e.preventDefault()
      openTab(TABS[to])
      byId('tab-' + TABS[to]).focus()
    } }, TABS.map((k) => h('button', { type: 'button', role: 'tab', id: 'tab-' + k, 'aria-selected': String(U.tab === k), 'aria-controls': 'view-' + k, tabindex: U.tab === k ? 0 : -1, onclick: () => openTab(k) }, t('tab.' + k)))),
    S.sample && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' }))])
}
function openTab(k) {
  if (U.tab !== k) scrollTo(0, 0)
  U.tab = k
  draw()
}
function draw() {
  owed = false
  drawTop()
  for (const k of TABS) show('view-' + k, U.tab === k)
  DRAW[U.tab]()
  mark()
}

// ---------- where the person is, for the app's back and forward ----------
const placeOf = () => [U.tab, P?.place].filter(Boolean).join('/')
/** So many places the app led to are still being opened. Only where that ends is told, not what is passed on the way. */
let ahead = 0
const mark = () => { if (S && !ahead) markPlace(placeOf()) }
let known, way = new Promise((done) => { known = done })
onPlace((at) => {
  ahead++
  way = way.then(() => lead(at)).catch(sayError).then(() => { ahead--; mark() })
})
/** What each part of a place opens. A part that is no longer there opens nothing. */
const OPEN = {
  person: (id) => openPerson(Number(id)),
  day: (key) => {
    const [id, day] = key.split('.'), staff = Number(id)
    if (cellOf(staff, day)) openDay(staff, day, { back: P && (() => openPerson(staff)) })
  },
  holiday: (day) => { if (isDay(day)) openHoliday(day) },
  balance: (id) => openBalance(Number(id)),
  add: () => { const id = P?.place?.match(/^balance-(\d+)$/)?.[1]; if (id) openBalance(Number(id), true) },
  leave: (id) => { const l = S.leaves.find((x) => x.id === Number(id) && x.state === 'pending'); if (l || id === 'new') openLeave(l) },
  staff: (id) => { const s = staffOf(Number(id)); if (s || id === 'new') openStaff(s) },
  hr: async () => { HR ??= await call('hr.read'); if (HR?.rows.length) openHr() },
}
async function lead(at) {
  if (U.menu) { U.menu = false; drawBar() }
  answer?.(false)
  // What is open and not on the way closes as with Esc, one after the other. The person may choose to stay in it.
  while (P && !(P.place && `${at}/`.startsWith(`${placeOf()}/`))) {
    const mine = P
    await closePanel()
    if (P === mine) return
  }
  const [tab, ...parts] = at.split('/'), there = TABS.includes(tab)
  if (U.tab !== (there ? tab : TABS[0])) openTab(there ? tab : TABS[0])
  // What is written on a day is only there with its month.
  const month = parts.at(-1)?.match(/(\d{4}-\d\d)-\d\d$/)?.[1]
  if (there && month && month !== S.month) await goMonth(month)
  for (const part of there ? parts.slice(P ? P.place.split('/').length : 0) : []) {
    const mine = P, cut = part.indexOf('-')
    await OPEN[cut < 0 ? part : part.slice(0, cut)]?.(cut < 0 ? '' : part.slice(cut + 1))
    if (P === mine) return
  }
}
const clearSample = () => once('sample', async () => {
  if (!await confirmAsk(t('sample.clear_ask'), t('sample.clear_body'), t('sample.clear'), true)) return
  await doing(async () => {
    await call('sample.clear')
    Object.assign(U, { month: null, as_of: null, input: null, applied: null })
    U.filter.staff = null
    await load()
  })
  say(t('sample.cleared'))
})

/** An answer to an older question never replaces a newer one. */
async function load() {
  const mine = ++turn
  let s
  behind = false
  try { s = await call('state', { ...(U.month && { month: U.month }), ...(U.as_of && { as_of: U.as_of }) }) } catch (e) {
    if (mine === turn) failed(e)
    return
  }
  while (TYPED.composing) await TYPED.composing
  if (mine !== turn) return
  toldFailure = false
  clear('failed')
  if (S && !S.undo && s.undo) U.noUndo = false
  S = s
  loadedAt = Date.now()
  if (busy() && !wasBusy) later()
  takeText(mine)
  followPicked()
  drawAround(draw, !ownWork)
  byId('app').hidden = false
  followPanel()
  known()
}
/** Something changed and was not read since. */
let behind = false, toldFailure = false
/** What is on the screen stays, and it is said once that it could not be read again. `peek` tries on. */
function failed(e) {
  if (S) {
    behind = true
    if (!toldFailure) sayError(e)
    // The word that a change was saved takes the place of this one.
    toldFailure = !ownWork
    return
  }
  byId('app').hidden = false
  paint('failed', [errorText(e)], () => [h('p', {}, errorText(e)), btn(t('error.retry'), load, '', { id: 'retry' })])
}
/** Changes the person began here. Until they are over nothing is looked at, so what they delete is not told as gone. */
let ownWork = 0
/** Those that are not over yet. Each tells whether it went well. */
const works = new Set()
function doing(work) {
  ownWork++
  const mine = (async () => { try { return await work() } finally { if (!--ownWork) followPanel() } })()
  const over = mine.then((well) => well !== false, () => false)
  works.add(over)
  over.then(() => works.delete(over))
  return mine
}
/** One change, then what is saved is read again. What was ticked or chosen goes back when it was not saved. */
const run = (work) => doing(async () => {
  let well = true
  try { await work() } catch (e) { well = false; sayError(e); delete painted['draft-links']; draw() }
  await load()
  return well
})

/** What the assistant changes, a new day and the end of a shift show up by themselves. `told`: the app says that something changed. */
let peeking = false
async function peek(told = false) {
  behind ||= told
  if (!S || !U.active || document.hidden || peeking || ownWork || TYPED.composing) return
  peeking = true
  try {
    const now = behind ? null : await call('rev')
    if (ownWork) return
    if (!now || now.rev !== S.rev || now.today !== S.today || now.reading !== reading() || now.reviewing !== (S.reviewing === 'running') || Date.now() - loadedAt > 300000) await load()
    else {
      if (owed) drawAround(draw, true)
      followPanel()
    }
  } catch (e) { console.error(e) } finally { peeking = false }
}
/** Work in the background is looked at more often. */
const busy = () => !!S && (reading() || S.reviewing === 'running')
let timer = setTimeout(tick, 2000), wasBusy = false
function tick() { peek().finally(() => later()) }
function later() { clearTimeout(timer); wasBusy = busy(); timer = setTimeout(tick, wasBusy ? 1000 : 2000) }
document.addEventListener('visibilitychange', () => { if (document.hidden && I.timer) keepText(0); peek() })

addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing || e.keyCode === 229) return
  if (answer) { e.preventDefault(); return answer(false) }
  if (P) { e.preventDefault(); closePanel() }
})
/** While something is open on top, the Tab key stays in it. */
addEventListener('keydown', (e) => {
  const top = answer ? byId('ask') : P ? byId('panel') : null
  if (e.key !== 'Tab' || !top) return
  const all = [...top.querySelectorAll('button, input, select, textarea')].filter((x) => !x.disabled && x.offsetParent), at = document.activeElement
  const edge = e.shiftKey ? all[0] : all.at(-1)
  if (all.length && (at === edge || !top.contains(at))) { e.preventDefault(); (e.shiftKey ? all.at(-1) : all[0]).focus() }
})

start({
  init(m) {
    U.active = m.active !== false
    for (const k of Object.keys(painted)) delete painted[k]
    makeInput()
    // The language may be another one. What was read stays on the screen in it, also when it cannot be read again.
    if (S) {
      D.rows.clear()
      draw()
      if (P && !P.over) redrawPanel()
    }
    load()
    placeFrom(m)
  },
  // It draws by itself, so nothing is given to core.js to draw.
  reload: () => peek(true),
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
})

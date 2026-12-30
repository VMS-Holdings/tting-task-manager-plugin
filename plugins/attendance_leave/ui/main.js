// The state of the screen, its tabs, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. `month` and `as_of` are null while the server chooses. `input` is null while its content decides. */
const U = { tab: 'month', month: null, as_of: null, input: null, applied: null, noUndo: false, allIssues: false, stuck: {}, picked: new Set(), filter: { staff: null, state: null }, requests: 50, gone: false, menu: false, saving: false, active: true }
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
  hr: async () => { HR ??= await call('hr.read'); if (HR) openHr() },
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
  await call('sample.clear')
  Object.assign(U, { month: null, as_of: null, input: null, applied: null })
  await load()
  say(t('sample.cleared'))
})

/** An answer to an older question never replaces a newer one. */
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state', { ...(U.month && { month: U.month }), ...(U.as_of && { as_of: U.as_of }) }) } catch (e) {
    if (mine !== turn) return
    if (S) return sayError(e)
    byId('app').hidden = false
    return put('failed', h('p', {}, errorText(e)), btn(t('error.retry'), load))
  }
  if (mine !== turn) return
  if (!S) put('failed')
  if (S && !S.undo && s.undo) U.noUndo = false
  S = s
  loadedAt = Date.now()
  if (busy() && !wasBusy) later()
  takeText(mine)
  draw()
  byId('app').hidden = false
  known()
}
/** One change, then what is saved is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

/** What the assistant changes, a new day and the end of a shift show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today || now.reading !== reading() || now.reviewing !== (S.reviewing === 'running') || Date.now() - loadedAt > 300000) await load()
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
    for (const k of Object.keys(painted)) delete painted[k]
    makeInput()
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
post({ kind: 'ready' })

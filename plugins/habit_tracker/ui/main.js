// What is on the screen now, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. `day` is null while today is shown, and `habit` is the one to open when it is read for the first time. */
const U = { tab: 'today', day: null, pop: null, why: null, open: new Set(), flash: new Set(), cheer: null, habit: null, active: true, seen: false }
let turn = 0

const TABS = { today: drawToday, week: drawWeek, look: drawLook }
const allRows = () => [...S.groups.flatMap((g) => g.rows), ...S.full, ...S.resting]
const habitsNow = () => allRows().map((r) => r.habit).sort((a, b) => a.id - b.id)
const rowOf = (id) => allRows().find((r) => r.habit.id === id)
const habitOf = (id) => rowOf(id)?.habit

function draw() {
  if (!S) return
  const first = !S.active
  put('banner', S.sample.habits > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), single(clearSample), 'small', { id: 'clear-sample' })))
  put('top', first ? firstScreen() : [summary(), composer(false)])
  byId('top').className = first ? 'first' : ''
  grow(box)
  drawFound()
  put('tabs', !first && h('div', { role: 'tablist', class: 'tabs', 'aria-label': t('name'), onkeydown: tabKeys }, Object.keys(TABS).map((name) =>
    h('button', { class: 'tab', type: 'button', role: 'tab', id: `tab-${name}`, 'aria-controls': 'view', 'aria-selected': String(U.tab === name), tabindex: U.tab === name ? 0 : -1, onclick: () => showTab(name) }, t('tab.' + name)))))
  put('view', first ? S.archived.length > 0 && archiveBox() : TABS[U.tab]())
  first ? byId('view').removeAttribute('role') : byId('view').setAttribute('role', 'tabpanel')
  first ? byId('view').removeAttribute('aria-labelledby') : byId('view').setAttribute('aria-labelledby', `tab-${U.tab}`)
  byId('app').hidden = false
  tellPlace()
}
function redraw() { draw(); drawPanel() }
function showTab(name) {
  keepWhy()
  U.tab = name
  U.pop = null
  if (name === 'today') settleRows()
  draw()
  loadTab().catch(sayError)
}
/** A tab, and the habit that is open over it. The forms and the window of one day are dialogs. */
function placeOf() {
  const tab = S.active ? U.tab : 'today', open = LAYERS.find((layer) => layer.habit)
  return open ? `${tab}/habit-${open.habit}` : tab
}
let leading = 0
/** Told wherever something is drawn, but not of what is passed on the way to where the app leads. */
function tellPlace() { if (!leading) markPlace(placeOf()) }
onPlace(async (at) => {
  const [tab, over] = at.split('/'), to = Object.hasOwn(TABS, tab) ? tab : 'today', habit = Number(/^habit-(\d+)$/.exec(over)?.[1]) || null
  if (!S) return void Object.assign(U, { tab: to, habit })
  leading++
  shutPop()
  // One after another, as Escape does it, down to the habit that is asked for.
  while (LAYERS.length && topLayer().habit !== habit) {
    const top = topLayer()
    await closeLayer()
    if (topLayer() === top) break
  }
  if (!LAYERS.length || topLayer().habit === habit) {
    if (U.tab !== to) showTab(to)
    if (!LAYERS.length) openKnown(habit)
  }
  leading--
  tellPlace()
})
const openKnown = (id) => { if (habitOf(id) || S.archived.some((x) => x.id === id)) openHabit(id) }
function tabKeys(e) {
  const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
  if (!by) return
  const names = Object.keys(TABS)
  showTab(names[(names.indexOf(U.tab) + by + names.length) % names.length])
  byId(`tab-${U.tab}`).focus()
}
function firstScreen() {
  const none = !S.archived_n
  return [h('h1', {}, t(none ? 'first.title' : 'first.none_active')), composer(true), h('div', { class: 'bar' }, none && btn(t('first.sample'), once('load-sample', loadSample), '', { id: 'load-sample' }), btn(t('first.by_hand'), () => openEdit(), none ? 'quiet' : '', { id: 'make' }))]
}
function summary() {
  const { d, l, left, rate } = S.total, counts = t('sum.counts', { done: d, lost: l, left })
  return h('section', { id: 'summary' },
    h('div', { class: 'big' }, h('span', { class: 'label' }, t('sum.week')), h('strong', { class: 'num' }, percent(rate)), rate == null && h('span', { class: 'hint' }, t('sum.starting'))),
    h('dl', {}, h('div', {}, h('dt', {}, t('sum.last_week')), h('dd', { class: 'num' }, percent(S.last_rate))), S.longest && h('div', {}, h('dt', {}, t('sum.longest')), h('dd', {}, S.longest.name, ' ', h('b', { class: 'num' }, lasted(S.longest.now, S.longest.per))))),
    h('div', { class: 'counts' }, h('div', { class: 'parts', 'aria-hidden': 'true' }, [['met', d], ['lost', l], ['left', left]].map(([name, n]) => n > 0 && h('i', { class: name, 'data-k': name, style: `flex-grow: ${n}` }))), h('p', { class: 'hint num' }, counts)))
}
async function loadSample() {
  const { text } = await call('sample.load')
  if (!box.value.trim()) setText(text)
  U.tab = 'today'
  await load()
  settleRows()
  draw()
  byId('read').focus({ preventScroll: true })
}
async function clearSample() {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true)) return
  await run('sample', async () => {
    await call('sample.clear')
    F = null
    if (box.value === t('sample.text')) setText('')
    say(t('sample.cleared'))
  })
}

/** Reads what is saved. An answer that a newer question has overtaken is dropped. */
async function load() {
  const mine = ++turn, first = !S
  let s
  try { s = await call('state', U.day ? { day: U.day } : {}) } catch (e) { return S ? sayError(e) : failed(e) }
  if (mine !== turn) return
  S = s
  if (U.day === S.today) U.day = null
  if (U.why && S.day !== U.why.day) U.why = null
  syncText(s.text, mine)
  if (first) openKnown(U.habit)
  redraw()
  await loadTab().catch(sayError)
}
/** What the tab and the open panels read for themselves. */
const loadTab = () => Promise.all([U.tab === 'week' && S.active > 0 && loadWeek(), U.tab === 'look' && S.active > 0 && loadLook(), ...LAYERS.map((layer) => layer.load?.())])
function failed(e) {
  byId('app').hidden = false
  put('view', h('div', { class: 'card' }, h('p', { role: 'alert' }, errorText(e)), h('div', { class: 'bar end' }, btn(t('error.retry'), once('load', load), '', { id: 'retry' }))))
}
const doing = new Set()
/** The button does nothing until its work is over. Its handler is made anew with every drawing, so the name is what counts. */
const once = (key, work) => async () => {
  if (doing.has(key)) return
  doing.add(key)
  try { await work() } catch (e) { sayError(e) } finally { doing.delete(key) }
}
/** One change, then what is saved is read again. */
async function run(key, work) {
  if (doing.has(key)) return
  doing.add(key)
  try {
    try { await work() } catch (e) { sayError(e) }
    await load()
  } finally { doing.delete(key) }
}
const undo = (batch) => run('undo-' + batch, async () => { const { kept: left } = await call('undo', { batch }); say(left ? t('common.undone_some', { n: left }) : t('common.undone')) })
const undoable = (batch) => batch == null ? {} : { ms: 10000, act: [t('common.undo'), () => undo(batch)] }

/** What the assistant changes, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !(U.active || U.seen) || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today || now.early !== S.early) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
// The app calls a window behind another one inactive, though part of it may still be in sight.
new IntersectionObserver((seen) => { U.seen = seen.at(-1).isIntersecting }).observe(document.documentElement)
document.addEventListener('visibilitychange', () => document.hidden ? keepText() : peek())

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
    byId('app').setAttribute('aria-label', t('name'))
    setTheme(m)
    U.active = m.active !== false
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
// WebKit does not focus a pressed button, and a panel has to know where to go back to.
addEventListener('click', (e) => { const b = e.target.closest?.('button'); if (b && b !== document.activeElement) b.focus({ preventScroll: true }) }, true)
for (const kind of ['pointerdown', 'focusin']) addEventListener(kind, (e) => { if (U.pop && !document.querySelector(`[data-k="at-${CSS.escape(U.pop)}"]`)?.contains(e.target)) shutPop() }, true)
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || composing(e)) return
  if (U.pop) shutPop(true)
  else if (LAYERS.length) closeLayer()
  else if (U.why && e.target.id === 'why') { U.why = null; draw() }
})
addEventListener('resize', () => { if (S) grow(box) })
post({ kind: 'ready' })

// What is on the screen now, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. */
const U = { tab: 'timer', days: 14, open: new Set(), pick: null, allSubjects: false, wrote: null, subjects: false, active: true }
let turn = 0

function build() {
  const tab = (name) => h('button', { class: 'tab', type: 'button', role: 'tab', id: `tab-${name}`, 'aria-controls': name, onclick: () => showTab(name) }, t('tab.' + name))
  const tabs = h('div', { role: 'tablist', class: 'tabs', 'aria-label': t('name'), onkeydown: (e) => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
    showTab(U.tab === 'timer' ? 'stats' : 'timer')
    byId(`tab-${U.tab}`).focus()
  } }, tab('timer'), tab('stats'))
  put('nav', tabs, btn(t('tab.subjects'), () => openSubjects(), '', { id: 'subjects' }))
  buildTimer()
  buildStats()
}
function showTab(name) {
  U.tab = name
  shutPop()
  draw()
  if (name === 'stats') { drawStats(); turnTo({}) }
}
function draw() {
  for (const name of ['timer', 'stats']) {
    byId(name).hidden = U.tab !== name
    byId(`tab-${name}`).setAttribute('aria-selected', String(U.tab === name))
    byId(`tab-${name}`).tabIndex = U.tab === name ? 0 : -1
  }
  keepFocus(() => {
    put('banner', S.sample.subjects + S.sample.entries > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), single(clearSample), 'small quiet', { id: 'clear-sample' })))
    drawHero()
    drawSums()
    U.tab === 'timer' ? drawList() : put('list')
    if (U.tab === 'timer') put('stats-body')
  })
  syncWrite()
  drawSubjects()
  tellPlace()
}
/** The two tabs are places, and the subjects over them. The rest that opens at the side is a dialog. */
const placeOf = () => G ? `${U.tab}/subjects` : U.tab
let leading = 0
/** Told where a tab is drawn and where the side opens and closes, but not of what is passed on the way to where the app leads. */
function tellPlace() { if (!leading) markPlace(placeOf()) }
onPlace(async (at) => {
  const [tab, over] = at.split('/'), to = tab === 'stats' ? tab : 'timer', subjects = over === 'subjects'
  if (!S) return void Object.assign(U, { tab: to, subjects })
  leading++
  shutPop()
  await closePanel()
  if (!P) {
    showTab(to)
    if (subjects) openSubjects()
  }
  leading--
  markPlace(placeOf())
})
async function clearSample() {
  const { subjects, entries, mine } = S.sample
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body', { subjects, entries }) + (mine ? ' ' + t('sample.clear_keeps', { mine }) : ''), t('sample.clear'), true)) return
  await run('sample', async () => { await call('sample.remove'); say(t('sample.cleared')) })
}

/** Reads what is saved. An answer that a newer question has overtaken is dropped. */
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state', { days: U.days }) } catch (e) { return S ? sayError(e) : failed(e) }
  if (mine !== turn) return
  if (U.wrote && mine <= U.wrote.turn) s.draft.text = U.wrote.text
  const begin = !S
  S = s
  setClock(s.now)
  if (begin) { build(); put('failed'); tick(); if (U.subjects) openSubjects() }
  // What was thrown away cannot come back once something else is being timed.
  if (S.running && sayTag === 'discard') unsay()
  draw()
  byId('app').hidden = false
  if (U.tab === 'stats') await loadStats().catch(sayError)
}
function failed(e) {
  byId('app').hidden = false
  put('failed', h('div', { class: 'first' }, h('p', { role: 'alert' }, errorText(e)), h('div', { class: 'bar' }, btn(t('error.retry'), once(load), '', { id: 'retry' }))))
}
/** One change, then what is saved is read again. The same button does nothing until that is over. */
const doing = new Set()
async function run(key, work) {
  if (doing.has(key)) return
  doing.add(key)
  try {
    try { await work() } catch (e) { sayError(e) }
    await load()
  } finally { doing.delete(key) }
}

/** What the assistant changes, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
async function watch() {
  await peek()
  setTimeout(watch, S && (S.draft.state === 'reading' || S.reviewing) ? 700 : 2000)
}
document.addEventListener('visibilitychange', () => { peek(); paintClock() })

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
    if (S) build()
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'tick') peek()
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
// WebKit does not focus a pressed button, and the panel has to know where to go back to.
addEventListener('click', (e) => { const b = e.target.closest?.('button'); if (b && b !== document.activeElement) b.focus({ preventScroll: true }) }, true)
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || composing(e)) return
  POP ? shutPop(true) : closePanel()
})
watch()
post({ kind: 'ready' })

// The head, the tabs and the state. Everything is drawn from `S` (what is saved) and `U` (what only the screen knows).
let S = null
const U = { tab: 'week', week: null, day: null, course: '', kind: '', open: new Set(), applied: null, active: true, to: null }
const TABS = ['week', 'items', 'read']
const SECTION = { week: 'week', items: 'items', read: 'reading' }
let turn = 0
let latest = null

function goTab(tab, focus = false) {
  U.tab = tab
  draw()
  scrollTo(0, 0)
  if (focus) byId('tab-' + tab).focus()
}
const tabKey = (e) => {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
  if (step) { e.preventDefault(); goTab(TABS.at((TABS.indexOf(U.tab) + step) % TABS.length), true) }
}
function drawTop() {
  paint('top',
    h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('tabs.label'), onkeydown: tabKey }, TABS.map((v) => h('button', { type: 'button', role: 'tab', id: 'tab-' + v, 'data-k': v, 'aria-selected': String(U.tab === v), 'aria-controls': SECTION[v], tabindex: U.tab === v ? 0 : -1, onclick: () => goTab(v) },
      t('tabs.' + v), v === 'read' && S.ready > 0 && h('span', { class: 'count num', title: t('tabs.ready', { n: S.ready }) }, h('span', { 'aria-hidden': 'true' }, S.ready), h('span', { class: 'sr' }, t('tabs.ready', { n: S.ready })))))),
    S.semester && h('div', { class: 'pick' },
      select(S.semester.id, S.semesters.map((s) => [s.id, brief(s.name)]), (v) => selectSemester(Number(v)), { id: 'semester', 'aria-label': t('semester.label'), title: S.semester.name }),
      icoBtn('edit', t('semester.edit'), () => openSemester(S.semester.id), { id: 'semester-edit' }), icoBtn('plus', t('semester.new'), () => openSemester(), { id: 'semester-add' })))
  paint('banner', S.semester?.sample && h('div', { class: 'banner' }, h('span', {}, t('sample.on')),
    S.sample_hint && U.tab === 'week' && btn([t('sample.hint'), svg('right', 14)], () => { goTab('read'); byId('text').focus() }, 'small accent', { id: 'sample-hint' }),
    h('span', { class: 'gap' }), btn(t('sample.clear'), clearSample, 'small quiet', { id: 'sample-clear' })))
}
function draw() {
  drawTop()
  const first = !S.semester && U.tab !== 'read'
  paint('first', first && firstScreen())
  for (const tab of TABS) byId(SECTION[tab]).hidden = U.tab !== tab || first
  drawWeek()
  drawItems()
  drawRead()
  if (P?.course && !courseOf(P.course)) shutPanel()
  drawPanel()
}

// ---------- the place ----------
const PLACE_AT = /^(?:semester-(\d+)\/)?(\w+)(?:\/course-(\d+))?$/
/** `semester-2/week/course-14`: the semester, the tab, and the course that is open. */
const placeOf = () => [S.semester && `semester-${S.semester.id}`, U.tab, P?.course && `course-${P.course}`].filter(Boolean).join('/')
/** Over 0 while the app leads somewhere: what is passed on the way there is no place. */
let leading = 0
const marked = () => { if (S && !leading) markPlace(placeOf()) }
async function goTo(at) {
  const [, semester, tab, course] = PLACE_AT.exec(at) ?? []
  leading++
  try {
    // An open window is left first, as with Esc.
    await closePanel()
    if (P) return
    U.tab = TABS.includes(tab) ? tab : TABS[0]
    const other = S.semesters.find((s) => s.id === Number(semester) && s.id !== S.semester?.id)
    if (other) await selectSemester(other.id)
    draw()
    scrollTo(0, 0)
    if (course) openCourse(Number(course))
  } finally {
    leading--
    marked()
  }
}
onPlace((at) => (S ? goTo(at) : (U.to = at)))

// ---------- the state ----------
function load(quiet = false) {
  const mine = ++turn
  return latest = (async () => {
    let s
    try { s = await call('state', U.week ? { week: U.week } : {}) } catch (e) {
      if (mine !== turn) return latest
      if (S) return quiet ? console.error(e) : sayError(e)
      byId('app').hidden = false
      return paint('first', h('div', { class: 'welcome' }, h('p', {}, errorText(e)), h('div', { class: 'bar' }, btn(t('common.retry'), () => load()))))
    }
    if (mine !== turn) return latest
    const was = S
    S = s
    forget()
    const to = U.to
    U.to = null
    if (to) await goTo(to)
    else draw()
    byId('app').hidden = false
    if (was && U.tab !== 'read') tellRead(was.drafts)
  })()
}
/** What the screen still holds of a course, an example or a draft that is no longer there, whoever took it away. */
function forget() {
  if (U.course && !S.courses.some((c) => String(c.id) === U.course)) U.course = ''
  if (U.sample && !S.semester?.sample) dropSample()
  if (U.applied && !S.past.some((p) => p.id === U.applied.id && p.state === 'applied')) U.applied = null
}
/** A text that finished while another tab was open. */
function tellRead(before) {
  for (const { id } of before.filter((d) => d.state === 'reading')) {
    const now = S.drafts.find((d) => d.id === id)?.state
    if (now === 'ready' || now === 'failed') say(t('read.' + now), { error: now === 'failed', ms: 10000, act: [t('tabs.read'), () => goTab('read')] })
  }
}
/** What the assistant changes, and a text that was read, show up by themselves. */
let peeking = false
const watching = () => S && U.active && !document.hidden
async function peek() {
  if (!watching() || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await load(true) } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
setInterval(() => { if (watching()) load(true) }, 30000)
const back = () => { if (watching()) load(true) }
document.addEventListener('visibilitychange', back)

// ---------- the app ----------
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
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; back() }
  placeFrom(m)
})
post({ kind: 'ready' })

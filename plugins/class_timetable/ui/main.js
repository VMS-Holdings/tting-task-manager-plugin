// The head, the tabs and the state. Everything is drawn from `S` (what is saved) and `U` (what only the screen knows).
let S = null
/** `viewed`: the semester the person looks at. `lost`: it was taken away elsewhere, and they have not said which one is next. */
const U = { tab: 'week', week: null, day: null, course: '', kind: '', open: new Set(), applied: null, active: true, to: null, viewed: null, lost: false }
const TABS = ['week', 'items', 'read']
const SECTION = { week: 'week', items: 'items', read: 'reading' }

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
  const s = !U.lost && S.semester
  paint('top',
    el('div', { class: 'tabs', role: 'tablist', 'aria-label': t('tabs.label'), onkeydown: tabKey }, TABS.map((v) => el('button', { type: 'button', role: 'tab', id: 'tab-' + v, 'data-k': v, 'aria-selected': String(U.tab === v), 'aria-controls': SECTION[v], tabindex: U.tab === v ? 0 : -1, onclick: () => goTab(v) },
      t('tabs.' + v), v === 'read' && S.ready > 0 && el('span', { class: 'count num', title: t('tabs.ready', { n: S.ready }) }, el('span', { 'aria-hidden': 'true' }, S.ready), el('span', { class: 'sr' }, t('tabs.ready', { n: S.ready })))))),
    s && el('div', { class: 'pick' },
      select(s.id, S.semesters.map((x) => [x.id, brief(x.name)]), (v) => selectSemester(Number(v)), { id: 'semester', 'aria-label': t('semester.label'), title: s.name }),
      icoBtn('edit', t('semester.edit'), () => openSemester(S.semester.id), { id: 'semester-edit' }), icoBtn('plus', t('semester.new'), () => openSemester(), { id: 'semester-add' })))
  paint('banner', s?.sample && el('div', { class: 'banner' }, el('span', {}, t('sample.on')),
    S.sample_hint && U.tab === 'week' && btn([t('sample.hint'), svg('right', 14)], () => { goTab('read'); byId('text').focus() }, 'small accent', { id: 'sample-hint' }),
    el('span', { class: 'gap' }), btn(t('sample.clear'), clearSample, 'small quiet', { id: 'sample-clear' })))
}
function draw() {
  drawTop()
  const first = U.lost || (!S.semester && U.tab !== 'read')
  paint('first', first && (U.lost ? chooseScreen() : firstScreen()))
  for (const tab of TABS) byId(SECTION[tab]).hidden = U.tab !== tab || first
  drawWeek()
  drawItems()
  drawRead()
  drawPanel()
}

// ---------- the place ----------
const PLACE_AT = /^(?:semester-(\d+)\/)?(\w+)(?:\/course-(\d+))?$/
/** `semester-2/week/course-14`: the semester, the tab, and the course that is open. */
const placeOf = () => [!U.lost && S.semester && `semester-${S.semester.id}`, U.tab, P?.course && `course-${P.course}`].filter(Boolean).join('/')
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
    const other = S.semesters.find((s) => s.id === Number(semester) && (U.lost || s.id !== S.semester?.id))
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

// ---------- the person's own changes ----------
/** `corrected` counts the drafts that came back with a correction in them: what was being read meanwhile is older. */
let turn = 0, corrected = 0, latest = null
let changing = 0, owed = false
/** What is read while the person changes something is not drawn: what they delete themselves must not be told as gone. */
async function own(work) {
  changing++
  try { return await work() } finally { if (!--changing && owed) { owed = false; refresh() } }
}
const mine = (name, work) => solo(name, () => own(work))
/** The person goes to this semester themselves. Null: whichever is open then. */
const goSemester = (id = null) => Object.assign(U, { viewed: id, lost: false, week: null, day: null, needTyped: false })

// ---------- the state ----------
/** `behind`: the last reading failed, and the screen shows what was there before. */
let behind = false, saidBehind = false
async function readState() {
  const s = await call('state', U.week ? { week: U.week } : {})
  if (!U.week || U.viewed == null || s.semester?.id === U.viewed) return s
  // The week that was looked at says nothing in the semester an assistant opened.
  U.week = null
  return call('state', {})
}
/** Reads after a change of the person's own and draws at once. */
function load() {
  const now = ++turn
  return latest = own(async () => {
    try {
      const s = await readState()
      if (now !== turn) return latest
      const to = U.to
      U.to = null
      if (to) leading++
      take(s)
      if (to) try { await goTo(to) } finally { leading--; marked() }
      byId('app').hidden = false
    } catch (e) {
      if (now !== turn) return latest
      failed(e)
    }
  })
}
/** Reads what changed elsewhere, or because the time went on. */
async function reload() {
  const now = turn + corrected
  const late = () => { if (changing) owed = true; return changing || now !== turn + corrected }
  if (late()) return null
  let s, error
  try { s = await readState() } catch (e) { error = e }
  if (late()) return null
  return () => { if (late()) return; if (error) failed(error, true); else { take(s); byId('app').hidden = false } }
}
/** What was on the screen stays. A reading that fails again and again is told once. */
function failed(e, again = false) {
  behind = true
  if (S) {
    if (!saidBehind) say(t('error.behind'), { error: true, ms: 8000 })
    saidBehind ||= again
    return console.error(e)
  }
  byId('app').hidden = false
  paint('first', el('div', { class: 'welcome' }, el('p', {}, errorText(e)), el('div', { class: 'bar' }, btn(t('common.retry'), () => load(), '', { id: 'retry' }))))
}
function take(s) {
  const was = S, news = []
  S = s
  behind = saidBehind = false
  if (was) keepSemester(was, news)
  U.viewed = S.semester?.id ?? null
  forget()
  if (was) keepDrafts(was, news)
  keepPanel(news)
  draw()
  if (news.length) say(news.join(' '), { ms: 8000 })
  else if (was && U.tab !== 'read') tellRead(was.drafts)
}
/** The person did not leave the semester they looked at: an assistant opened another one, or deleted this one. */
function keepSemester(was, news) {
  const opened = () => news.push(t('semester.switched', { name: brief(S.semester.name) }))
  if (U.viewed == null) { if (U.needTyped && S.semester) opened(); return }
  if (S.semester?.id === U.viewed) return
  U.day = null
  if (S.semesters.some((s) => s.id === U.viewed)) { U.lost = false; return opened() }
  news.push(t('gone.semester', { name: brief(was.semester.name) }))
  U.lost = S.semesters.length > 0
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
/** What the assistant changes, a text that was read, and a class that ends show up by themselves. */
let peeking = false
async function peek() {
  if (!U.active || document.hidden || peeking || changing) return
  peeking = true
  try {
    const now = S && !behind && await call('rev')
    if (!now || ['rev', 'today', 'time'].some((k) => now[k] !== S[k])) await refresh()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    if (!S) return load()
    draw()
    refresh()
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
  reload,
})

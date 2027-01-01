// The frame: what is on, the tabs, and what changes by itself. `S` is Sellbird on this computer, `T` is its work.
let S = null
let T = null
let tab = 'today'
let turn = 0
let active = true
/** The tab the app opens the plugin at, until Sellbird is on. */
let asked = null
const TABS = { today: readToday, emails: readEmails, replies: readReplies, find: readFind, setup: readSetup }
const isOn = () => S?.phase === 'on' && !!T

function drawHead() {
  const on = isOn()
  const counts = { emails: T?.waiting, replies: T?.handed_over }
  put('head', h('div', { class: 'top' }, h('h1', {}, t('name')), h('span', { class: 'gap' }), on && [link(t('head.dashboard'), dashboard, { title: t('head.dashboard_hint') }), btn(t('head.turn_off'), turnOff, 'quiet small', { id: 'turn-off' })]),
    on ? h('div', { class: 'tabs', role: 'tablist' }, Object.keys(TABS).map((k) => h('button', { class: 'tab', role: 'tab', type: 'button', 'aria-selected': String(k === tab), onclick: () => open(k) }, t('tab.' + k), counts[k] > 0 && h('span', { class: 'count' }, comma(counts[k])))))
      : h('p', { class: 'lead' }, t('description')))
  const banner = (text, act) => h('div', { class: 'banner', role: 'alert' }, svg('alert', 18), h('div', {}, text), act)
  put('banners', on && [
    S.ai === false && banner(t('banner.ai')),
    T.autopilot && banner(t('banner.autopilot')),
    T.paused && banner(t('banner.paused'), btn(t('work.resume'), () => change(() => call('sending.resume')), 'small')),
    T.running && T.held.map((x) => banner([h('b', {}, x.title), h('br'), x.detail]))])
}
/** Reads a tab and returns what draws it. What could not be read says so, with a way to try again. */
const view = (name) => TABS[name]().catch((e) => () => put('view', unread(e, name)))
const unread = (e, name) => h('div', { class: 'card' }, h('p', {}, failText(e)), h('div', { class: 'bar' }, btn(t('error.retry'), () => (name ? open(name) : load()))))
async function open(name, at) {
  const mine = ++turn
  tab = name
  drawHead()
  put('view', h('p', { class: 'card empty' }, spin()))
  markPlace(tab)
  const draw = await view(name)
  if (mine !== turn || !isOn()) return
  draw()
  if (at) byId(at)?.scrollIntoView()
  else scrollTo(0, 0)
}
/** The app went back or forward, or opens the plugin at a place. A place is a tab. */
onPlace((at) => {
  const to = Object.hasOwn(TABS, at) ? at : null
  if (isOn() && !asked) open(to ?? firstTab())
  else asked = to
})
async function dashboard() {
  try { openUrl((await call('open')).url) } catch (e) { sayError(e) }
}
async function turnOff() {
  if (await confirmAsk(t('head.turn_off'), t('head.turn_off_ask'), t('head.turn_off'))) await change(() => call('turn_off'))
}

const firstTab = (or = 'today') => missing().some((k) => k === 'company' || k === 'mail') ? 'setup' : or

/** Reads again where things stand. The open tab is drawn anew only when nobody is typing in it. */
let loading = null
const load = () => (loading ??= read().finally(() => { loading = null }))
async function read() {
  const was = S?.phase
  const job = S?.job
  let now, work
  try {
    now = await call('state')
    work = now.phase === 'on' ? await call('today') : null
  } catch (e) {
    if (!S) { byId('app').hidden = false; put('view', unread(e)) }
    else if (S.phase === 'on') console.error(e)
    return false
  }
  S = now
  T = work
  byId('app').hidden = false
  if (!isOn()) { turn++; drawAround(() => { drawHead(); drawOff() }) }
  else if (was !== 'on') { drawHead(); const to = asked; asked = null; await open(to ?? firstTab(tab)) }
  else drawAround(() => { drawHead(); if (tab === 'today') drawToday() })
  if (S.job && !S.job.running) await finished(S.job)
  else if (S.job?.running && job?.step !== S.job.step && tab === 'setup') byId('training')?.replaceWith(drawTrain())
}
/** What a tool changed, and the language: everything that is shown is read again, and nothing that is typed is lost. */
async function reload() {
  const mine = turn
  // One that is under way may have read before the change.
  await loading
  const read = await load()
  if (!isOn() || mine !== turn) return
  const draw = read === false ? () => put('view', unread('error.failed', tab)) : await view(tab)
  return () => { if (mine === turn && isOn()) { drawHead(); draw() } }
}
async function finished(job) {
  await call('job.seen').catch(() => {})
  if (job.error) say(failText(job.error), { error: true, ms: 12000 })
  else if (job.kind === 'train') say(t('train.done'), { ms: 8000 })
  else say([t('people.done', { n: job.result.added }), ...['already', 'guess', 'never', 'invalid', 'unread'].filter((k) => job.result[k] > 0).map((k) => t('people.' + k, { n: job.result[k] }))].join(' '), { ms: 12000 })
  S.job = null
  if (tab === (job.kind === 'train' ? 'setup' : 'find')) refresh()
}
/** One change, then where things stand is read again. */
async function change(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}
const typing = () => /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName) || Object.keys(editing).length > 0
let looked = 0
/** What the server said last while Sellbird is not on: a start takes minutes, and its steps are followed by this. */
let rev = null
async function look() {
  if (!S || !active || document.hidden) return
  const quick = S.phase !== 'on' || S.job?.running
  if (Date.now() - looked < (quick ? 1500 : 15000)) return
  looked = Date.now()
  if (S.phase !== 'on') {
    const now = await call('rev').catch(() => null)
    if (!now || now.rev === rev) return
    // One that is under way may have read before the change.
    await loading
    if (await load() !== false) rev = now.rev
    return
  }
  await load()
  if (!isOn() || typing() || !['emails', 'replies', 'find'].includes(tab)) return
  const mine = turn
  const draw = await TABS[tab]().catch((e) => { console.error(e) })
  if (draw && mine === turn && isOn() && !typing()) drawAround(draw, true)
}
setInterval(look, 500)
document.addEventListener('visibilitychange', () => { looked = 0; look() })

start({
  init(m) {
    active = m.active !== false
    placeFrom(m)
    // The app says `init` again when the language changes: the open tab stays.
    if (S) { if (!isOn()) { drawHead(); drawOff() } refresh() } else load()
  },
  reload,
  route: placeFrom,
  active(m) { active = m.active !== false; looked = 0; look() },
})

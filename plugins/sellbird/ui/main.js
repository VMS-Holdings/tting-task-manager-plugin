// The frame: what is on, the tabs, and what changes by itself. `S` is Sellbird on this computer, `T` is its work.
let S = null
let T = null
let tab = 'today'
let turn = 0
let active = true
/** The tab the app opens the plugin at, until Sellbird is on. */
let asked = null
const TABS = { today: drawToday, emails: drawEmails, replies: drawReplies, find: drawFind, setup: drawSetup }

function drawHead() {
  const on = S.phase === 'on' && T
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
async function open(name, at) {
  tab = name
  drawHead()
  put('view', h('p', { class: 'card empty' }, spin()))
  try { await TABS[name]() } catch (e) { put('view', h('div', { class: 'card' }, h('p', {}, errorText(e)), h('div', { class: 'bar' }, btn(t('error.retry'), () => open(name))))) }
  if (at) byId(at)?.scrollIntoView()
  else scrollTo(0, 0)
  markPlace(tab)
}
/** The app went back or forward, or opens the plugin at a place. A place is a tab. */
onPlace((at) => {
  const to = Object.hasOwn(TABS, at) ? at : null
  if (S?.phase === 'on' && T && !asked) open(to ?? firstTab())
  else asked = to
})
async function dashboard() {
  try { post({ kind: 'open', url: (await call('open')).url }) } catch (e) { sayError(e) }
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
  try {
    S = await call('state')
    T = S.phase === 'on' ? await call('today') : null
  } catch (e) {
    if (!S) { byId('app').hidden = false; put('view', h('div', { class: 'card' }, h('p', {}, errorText(e)), h('div', { class: 'bar' }, btn(t('error.retry'), load)))) }
    else if (S.phase === 'on') console.error(e)
    return
  }
  byId('app').hidden = false
  drawHead()
  if (S.phase !== 'on') drawOff()
  else if (was !== 'on') { const to = asked; asked = null; await open(to ?? firstTab(tab)) }
  else if (tab === 'today') drawToday()
  if (S.job && !S.job.running) await finished(S.job)
  else if (S.job?.running && job?.step !== S.job.step && tab === 'setup') byId('training')?.replaceWith(drawTrain())
}
async function finished(job) {
  await call('job.clear').catch(() => {})
  if (job.error) say(errorText(job.error), { error: true, ms: 12000 })
  else if (job.kind === 'train') say(t('train.done'), { ms: 8000 })
  else say([t('people.done', { n: job.result.added }), ...['already', 'guess', 'never', 'invalid', 'unread'].filter((k) => job.result[k] > 0).map((k) => t('people.' + k, { n: job.result[k] }))].join(' '), { ms: 12000 })
  S.job = null
  if (job.kind === 'train' && tab === 'setup') { T = await call('today').catch(() => T); await open('setup') }
  if (job.kind === 'people' && tab === 'find') await open('find')
}
/** One change, then where things stand is read again. */
async function change(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}
const typing = () => /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName) || Object.keys(editing).length > 0
let looked = 0
async function look() {
  if (!S || !active || document.hidden) return
  const quick = S.phase !== 'on' || S.job?.running
  if (Date.now() - looked < (quick ? 1500 : 15000)) return
  looked = Date.now()
  await load()
  if (S.phase === 'on' && !typing() && ['emails', 'replies', 'find'].includes(tab)) await TABS[tab]().catch(console.error)
}
setInterval(look, 500)
document.addEventListener('visibilitychange', () => { looked = 0; look() })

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
    active = m.active !== false
    // The app says `init` again when the language changes: the open tab stays.
    if (S?.phase === 'on') asked = tab
    S = null
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { active = m.active !== false; looked = 0; look() }
  placeFrom(m)
})
post({ kind: 'ready' })

// The frame of the screens: what is read, where the person is, and the head of a meeting. Each screen draws itself:
// `HOME` and `RULES` in home.js and rules.js, the steps of a meeting in `STEPS`.
// `S` is the answer of `state`, `M` of `meeting.open`, `D` what the open step or screen read. `U` is what only the screen knows.
let S = null
let M = null
let D = null
const U = { at: '', id: null, step: null, active: true, failed: null }
const STEP_NAMES = ['info', 'members', 'records', 'check', 'agenda', 'accounts', 'minutes', 'sign']
const WITH_TALLY = ['members', 'records', 'check', 'agenda', 'accounts']

const pathOf = () => (U.at === 'meeting' ? `m/${U.id}/${U.step}` : U.at)
function follow(path) {
  const [first, id, step] = path.split('/')
  if (first === 'm' && Number(id)) Object.assign(U, { at: 'meeting', id: Number(id), step: STEP_NAMES.includes(step) ? step : 'info' })
  else Object.assign(U, { at: first === 'rules' ? 'rules' : '', id: null, step: null })
}
/** Whether the open screen lets the person go: it may hold something that is not saved. */
const mayLeave = async () => !screen().dirty?.() || confirmAsk(t('leave.title'), t('leave.body'), t('leave.yes'), true)
/** To a screen by its path: '', 'rules' or 'm/<id>/<step>'. */
async function go(path) {
  if (path === pathOf()) return
  if (!(await mayLeave())) return
  screen().left?.()
  follow(path)
  await load(true)
}
const openStep = (step) => go(`m/${U.id}/${step}`)
const screen = () => (U.at === 'meeting' ? STEPS[U.step] : U.at === 'rules' ? RULES : HOME)

let turn = 0
/** Reads everything the open screen shows. Gives the function that puts it on the screen, or null when a later one has begun. */
async function read() {
  const mine = ++turn
  const id = U.id
  const [s, m, d] = await Promise.all([call('state'), id ? call('meeting.open', { id }) : null, screen().load?.(id) ?? null])
  return mine === turn ? () => { S = s; M = m; D = d; U.failed = null } : null
}
async function load(fresh = false) {
  try {
    const take = await read()
    if (!take) return
    take()
    draw(fresh)
  } catch (e) {
    // A meeting that is not there any more: back to the list.
    if (U.at === 'meeting' && String(e.message).includes('error.gone')) { say(t('meet.gone')); follow(''); return load(true) }
    if (S && !fresh) return sayError(e)
    byId('app').hidden = false
    put('app', h('section', { class: 'card first' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => load(true), 'main')))
  }
}
function draw(fresh = false) {
  byId('app').hidden = false
  const inside = screen().draw(D)
  put('app', U.at === 'meeting' ? [meetHead(), steps(), WITH_TALLY.includes(U.step) || M.meeting.final ? strip() : null, h('div', { id: 'step', class: fresh ? 'come' : '' }, inside)] : inside)
  if (fresh) scrollTo(0, 0)
  markPlace(pathOf())
}

// ---------- the head of a meeting ----------
function meetHead() {
  const m = M.meeting
  return h('div', { class: 'meethead' },
    icoBtn('back', t('act.back'), () => go(''), { id: 'back' }),
    h('div', { class: 't' }, h('div', { class: 'line' }, h('h1', {}, m.name), m.failed ? chip(t('status.failed'), 'stop') : statusChip(m.status), !m.date && chip(t('status.no_date')), m.sample && chip(t('status.sample'))),
      h('p', { class: 'dim' }, [t(`kind.${m.kind}`), fmtWhen(m, true), m.place].filter(Boolean).join(' · '))),
    S.meetings.length > 1 && h('label', { class: 'switch' }, h('span', { class: 'away' }, t('meet.switch')), select(m.id, S.meetings.map((x) => [x.id, x.name]), { id: 'switch', 'aria-label': t('meet.switch'), onchange: (e) => go(`m/${e.target.value}/${U.step}`) })),
    btn(t('meet.delete'), () => removeMeeting(m), 's quiet stop', { id: 'delete-meeting' }))
}
const steps = () => h('nav', { class: 'steps', 'aria-label': t('step.nav') }, STEP_NAMES.map((name, i) => {
  const left = M.left[name] ?? 0
  return h('button', { type: 'button', class: 'step', id: `step-${name}`, 'aria-current': name === U.step ? 'step' : 'false', 'aria-label': left ? t('step.left', { name: t(`step.${name}`), n: left }) : null, onclick: () => openStep(name) },
    h('i', { class: 'num' }, i + 1), t(`step.${name}`), left > 0 && h('span', { class: 'left num' }, comma(left)))
}))
function strip() {
  const x = M.tally
  if (M.meeting.final) return h('div', { class: 'strip done', id: 'strip' }, svg('check'), h('span', { class: 'say' }, t(M.meeting.failed ? 'meet.final_failed' : 'meet.final')), h('span', { class: 'gap' }), btn(t('meet.reopen'), reopen, 's', { id: 'reopen' }))
  if (!x.ready) return h('button', { type: 'button', class: 'strip', id: 'strip', onclick: () => openStep({ base: 'info', roster: 'members', attend: 'records' }[x.why]) }, h('span', { class: 'dim' }, t(`tally.why_${x.why}`)))
  return h('button', { type: 'button', class: 'strip', id: 'strip', onclick: () => openStep('check') },
    h('span', { class: 'count' }, h('b', { class: 'num' }, t('tally.people', { n: x.sure })), t('tally.sure')), tallyBar(x),
    x.need != null && h('span', { class: 'dim num' }, t('tally.line', { most: x.most, need: x.need })), tallyChip(x))
}
async function reopen() {
  if (!(await confirmAsk(t('meet.reopen_ask'), t('meet.reopen_body'), t('meet.reopen_yes'), true))) return
  await change(() => call('reopen', { meeting: U.id }), { said: t('said.saved') })
}
async function removeMeeting(m) {
  if (!(await confirmAsk(t('meet.delete_ask', { name: m.name }), t('meet.delete_body'), t('meet.delete'), true))) return
  await change(async () => { await call('meeting.delete', { id: m.id }); if (U.at === 'meeting') follow('') }, { said: t('said.deleted') })
}

// ---------- the app ----------
/** The app says when its assistant has changed something. An assistant outside the app has nobody to say it, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { const r = await call('rev'); if (r.rev !== S.rev || r.today !== S.today) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
// A file dropped beside the place for it would open in place of the plugin.
for (const kind of ['dragover', 'drop']) document.addEventListener(kind, (e) => { if (e.dataTransfer?.types.includes('Files')) e.preventDefault() })

onPlace(async (path) => {
  if (DIALOGS.length && !(await DIALOGS.at(-1).close())) return markPlace(pathOf())
  if (path === pathOf()) return
  if (S && !(await mayLeave())) return markPlace(pathOf())
  if (S) screen().left?.()
  follow(path)
  if (S) load(true)
})
start({
  init(m) { U.active = m.active !== false; placeFrom(m); load(true) },
  async reload() {
    const take = await read().catch((e) => { if (U.at === 'meeting' && String(e.message).includes('error.gone')) { follow(''); return read() } throw e })
    return take && (() => { take(); draw() })
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
})

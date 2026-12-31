// The cards on the desktop of tting-os: `now`, how much of what needs a look, `permits`, until when each live permit holds, and
// `jobs`, where today's jobs stand. Whoever stands beside the screen reads along, so there are no names and no words about a problem.
const ROW = 28
/** One cell wide: the name and its value stand under each other, in as many lines as they need. */
const NARROW = 200
/** Permits end and readings fall due without anything being saved. */
const AGAIN = 60_000
let S = null
let W = { widget: 'now', compact: false }
let seen = 0
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'quality_safety', at } })

// ---------- what each card says ----------
/** The tone of the numbers and which screen shows them, by why something needs a look. */
const LOOK = {
  job_stopped: ['jobs', 'widget.job_stopped'], permit_expired: ['permits', 'widget.permit_expired'], reading_late: ['permits', 'widget.reading_late'],
  late: ['actions', 'today.late'], approval: ['inspections', 'widget.approval'], review: ['risks', 'widget.review'],
}
const WHY = { action_late: 'late', action_late_who: 'late', review_late: 'review' }

/** One line for each reason, the most urgent first, as the server sorts them. */
function now() {
  const found = new Map()
  for (const { why, hot, go } of S.todo) {
    const name = why.slice('todo.'.length), key = WHY[name] ?? name
    const line = found.get(key) ?? { key, n: 0, tone: hot ? 'risk' : 'warn', go }
    line.n++
    found.set(key, line)
  }
  return [...found.values()].map(({ key, n, tone, go }) => {
    const [page, words] = LOOK[key]
    const one = go.kind === 'action' ? `actions/action/${go.id}` : `${page}/${go.kind}/${go.id}`
    return { id: key, n, name: t(words), value: comma(n), tone: `count ${tone}`, at: n === 1 ? one : page }
  })
}

function permitState(p) {
  if (p.status !== 'working') return [t(`status.${p.status}`), p.status === 'returned' ? 'warn' : 'risk']
  if (p.reading_late) return [t('permit.reading_late'), 'risk']
  const left = p.end - Date.now()
  if (p.soon) return [t('common.left', { time: span(left) }), 'warn']
  return [t('stage.left', { at: dayOf(p.end) === S.today ? clock(p.end) : when(p.end) }), 'sub']
}
const permits = () => S.permits.map((p) => {
  const [value, tone] = permitState(p)
  return { id: p.id, n: 1, name: [t(`hazard.${p.type}`), p.zone || p.place].filter(Boolean).join(' · '), value, tone, at: `permits/permit/${p.id}` }
})

/** The stage a job stands at. `rank`: what cannot go on comes first, what is over last. */
function jobState({ status, stages }) {
  const stop = stages.find((s) => s.state === 'stop'), next = stages.find((s) => s.state === 'next')
  if (status === 'done') return [3, t('status.finished'), 'sub']
  if (stop) return [0, wsStage(stop.note, stop.vars), 'risk']
  if (status === 'working') return [2, t('status.working'), 'run']
  if (next?.key === 'finish') return [1, t('stage.start'), 'run']
  return [1, next ? `${t(`job.stage_${next.key}`)} · ${t('stage.next')}` : t('status.ready'), 'sub']
}
const jobs = () => S.jobs.map((j) => {
  const [rank, value, tone] = jobState(j)
  return { id: j.id, n: 1, name: j.title, value, tone, rank, at: `jobs/job/${j.id}` }
}).sort((a, b) => a.rank - b.rank)

const CARDS = {
  now: { lines: now, page: 'today', none: (narrow) => t(S.empty && !narrow ? 'widget.first' : 'today.calm') },
  permits: { lines: permits, page: 'permits', none: (narrow) => t(narrow ? 'permit.none_open' : 'widget.permits_none') },
  jobs: { lines: jobs, page: 'jobs', none: () => t('today.jobs_none') },
}

// ---------- drawing ----------
const row = ({ id, name, value, tone, at }) => h('button', { class: 'row', type: 'button', 'data-id': id, title: `${name}: ${value}`, onclick: () => open(at) },
  h('span', { class: 'name' }, name), h('span', { class: `value ${tone}` }, value))
const whole = (cls, page, ...children) => h('button', { class: `whole ${cls}`, type: 'button', onclick: () => open(page) }, children)
const total = (lines) => lines.reduce((sum, l) => sum + l.n, 0)

/** The size of one cell: the number of everything, with the most urgent reason. */
const sum = (all) => [h('strong', { class: all[0].tone.split(' ')[1] }, comma(total(all))), h('span', { class: 'state sub' }, `${all[0].name} ${all[0].value}`)]
/** The size of one cell: the line that comes first, and how many more there are. */
const nearest = (all) => [h('b', {}, all[0].name), h('span', { class: `state ${all[0].tone}` }, all[0].value), all.length > 1 && h('span', { class: 'sub' }, t('card.more', { n: all.length - 1 }))]

/** Draws less and less until nothing hangs over the edge. `made(n)` gives the elements for `n` lines. */
function fill(made, n) {
  const box = byId('widget')
  do put('widget', made(n)); while (box.scrollHeight > innerHeight && --n > 0)
}

function draw() {
  if (!S) return
  const { lines, page, none } = CARDS[W.widget] ?? CARDS.now
  const all = lines()
  if (!all.length) return put('widget', whole('none', page, h('span', {}, none(innerWidth < NARROW))))
  if (W.compact) return fill((n) => whole('one', all.length > 1 ? page : all[0].at, (W.widget === 'now' ? sum : nearest)(all).slice(0, n)), 3)
  fill((n) => {
    const shown = all.slice(0, n === all.length ? n : Math.max(1, n - 1)), rest = total(all.slice(shown.length))
    return [shown.map(row), rest > 0 && shown.length < n && h('button', { class: 'row', type: 'button', onclick: () => open(page) }, h('span', { class: 'sub' }, t('card.more', { n: rest })))]
  }, Math.min(all.length, Math.max(1, Math.floor(innerHeight / ROW))))
}

// ---------- reading ----------
const read = async () => { const s = await call('glance'); return () => { S = s; seen = Date.now(); draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window: the app tells a widget nothing of it. A first reading that failed is tried again. */
async function peek() {
  if (document.hidden) return
  if (!S || Date.now() - seen > AGAIN) return refresh()
  try { if ((await call('rev')).rev !== S.rev) refresh() } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => S || put('widget', whole('none', 'today', h('span', {}, errorText(e))))) },
  reload: read,
  route: look,
})

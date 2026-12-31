// The cards on the desktop of tting-os: `today`, how far the attendance of today is, and `drafts`, what the unfinished reports wait for.
// No student is named: other people see a desktop too.
let S = null
let W = { widget: 'today', compact: false }
const open = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'student_report', at } })
const sum = (rows, key) => rows.reduce((n, r) => n + r[key], 0)

const whole = (at, cls, ...children) => h('button', { class: `whole ${cls}`, type: 'button', onclick: open(at) }, children)
const figure = (at, value, words) => whole(at, 'figure', h('strong', { class: value.length > 5 ? 'long' : '' }, value), h('span', {}, words))
const row = (at, id, title, name, more, state, waits, bar) => h('button', { class: 'row', type: 'button', 'data-id': id, title, onclick: open(at) },
  h('span', { class: 'name' }, h('b', {}, name), more && h('span', { class: 'sub' }, more)), h('span', { class: waits ? 'state' : 'state sub' }, state), bar)
/** The least height of a row. */
const ROW = 42
const fitting = (rows) => rows.slice(0, Math.ceil(innerHeight / ROW))

function today() {
  const at = 'attendance', classes = S.rows.filter((c) => c.all > 0)
  if (!classes.length) return whole(at, 'empty', h('span', {}, t('widget.no_students')))
  if (W.compact) return figure(at, `${comma(sum(classes, 'all') - sum(classes, 'blank'))}/${comma(sum(classes, 'all'))}`, t('widget.marked'))
  // A class in the middle of it first, then the ones still to do.
  const turn = (c) => (!c.blank ? 2 : c.blank < c.all ? 0 : 1)
  const state = (c) => c.blank === c.all ? t('widget.not_marked') : c.blank ? t('attendance.blank_line', { n: c.blank })
    : ['absent', 'early'].filter((k) => c[k]).map((k) => t(`widget.${k}`, { n: c[k] })).join(t('common.comma')) || t('widget.all_present')
  const bar = (c) => h('span', { class: 'bar', 'aria-hidden': 'true' }, ['present', 'early', 'absent'].map((k) => c[k] > 0 && h('i', { class: k, style: `width:${(c[k] / c.all) * 100}%` })))
  return fitting(classes.sort((a, b) => turn(a) - turn(b))).map((c) => row(at, c.class_id, `${c.name}: ${state(c)}`, c.name, null, state(c), c.blank > 0, bar(c)))
}
function drafts() {
  if (!S.rows.length) return whole('reports', 'empty', h('span', {}, t('widget.no_drafts')))
  const kinds = [['blank', 'to_write'], ['unread', 'to_read']]
  if (W.compact) {
    const [key, words] = kinds.find(([k]) => sum(S.rows, k)) ?? []
    return key ? figure('reports', comma(sum(S.rows, key)), t(`widget.${words}`)) : figure('reports', comma(S.rows.length), t('widget.to_finish'))
  }
  const state = (r) => { const [key] = kinds.find(([k]) => r[k]) ?? []; return key ? t(`widget.${key}`, { n: r[key] }) : t('widget.ready') }
  return fitting(S.rows).map((r) => row(`reports/${r.id}`, r.id, `${r.class}, ${r.name}: ${state(r)}`, r.class, r.name, state(r), r.blank + r.unread > 0))
}

function draw() {
  if (S?.widget !== W.widget) return
  put('widget', W.widget === 'drafts' ? drafts() : today())
  const card = byId('widget')
  while (card.scrollHeight > innerHeight && card.children.length > 1) card.lastChild.remove()
}
async function read() {
  const { widget } = W
  const { rev, today: day } = await call('rev')
  const { rows } = widget === 'drafts' ? await call('reports', { status: 'draft' }) : await call('today')
  return () => { S = { widget, rev, day, rows }; draw() }
}
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. Also when the first reading failed. */
async function peek() {
  if (document.hidden) return
  if (S?.widget !== W.widget) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.day) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  // It comes again with another language: what is drawn already stays when the reading fails.
  init(m) { look(m); read().then((show) => show(), (e) => { if (!S) put('widget', whole('', 'empty', h('span', {}, errorText(e)))) }) },
  reload: read,
  route(m) { look(m); peek() },
})

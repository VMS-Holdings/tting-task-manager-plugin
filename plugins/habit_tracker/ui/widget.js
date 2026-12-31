// The cards on the desktop of tting-os: `today`, what is still to do, and `week`, how much of this week was kept.
const HEAD = 26
const ROW = 30
/** From this height on there is room for the longest streak. */
const HIGH = 150
/** One cell wide. */
const narrow = () => innerWidth <= 200
let S = null
let W = { widget: 'today', compact: false }
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'habit_tracker' } })
const all = (cls, title, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick: open }, children)
const note = (text) => all('note', null, h('span', {}, text))

const WAITS = ['empty', 'partial']
/** What is still to do first, then what was missed, then what is done. */
const order = ({ record }) => WAITS.includes(record.state) ? 0 : record.state === 'done' ? 2 : 1
function today() {
  if (!S.active) return note(t('widget.today_empty'))
  if (!S.todo) return note(t('today.none'))
  const rows = S.groups.flatMap((g) => g.rows).sort((a, b) => order(a) - order(b))
  const left = rows.filter((r) => !order(r)).length, part = `${comma(S.done)}/${comma(S.todo)}`
  const said = S.done >= S.todo ? t('today.all_done') : t('today.title', { total: S.todo, done: S.done })
  if (W.compact) return all('compact', said, h('strong', {}, part), left > 0 && h('span', {}, t('widget.left', { n: left })))
  return [
    h('p', { class: 'head', title: said }, narrow() ? part : said),
    rows.slice(0, Math.max(1, Math.floor((innerHeight - HEAD) / ROW))).map(({ habit, record }) => {
      const amount = habit.kind === 'amount' && !record.mark && progress(record, habit)
      const how = record.mark ? t('status.' + record.mark) : amount
      return h('button', { class: 'row', type: 'button', 'data-id': habit.id, 'aria-label': [habit.name, stateText(record), amount].filter(Boolean).join(', '), title: habit.name, onclick: open },
        mark(record), h('span', { class: 'name' }, habit.name), how && h('span', { class: 'how' }, how))
    }),
  ]
}

function week() {
  if (!S.active) return note(t('widget.week_empty'))
  const { total, last_rate: last, longest } = S, rate = percent(total.rate), counts = countsText(total)
  const so = t(total.rate == null ? 'sum.starting' : 'week.so_far')
  if (W.compact) return all('compact', counts, h('strong', {}, rate), h('span', {}, so))
  const line = (name, value) => h('span', { class: 'line' }, h('span', { class: 'sub' }, name), h('span', {}, value))
  return all('week', counts, h('span', { class: 'line big' }, h('strong', {}, rate), h('span', { class: 'sub' }, so)), weekBar(total), h('span', { class: 'sub counts' }, counts),
    innerHeight >= HIGH && [line(t('sum.last_week'), percent(last)), longest && !narrow() && [h('span', { class: 'sub longest' }, t('sum.longest')), h('span', { class: 'line' }, h('span', {}, longest.name), h('span', {}, lasted(longest.now, longest.per)))]])
}

function draw() { if (S) put('widget', W.widget === 'week' ? week() : today()) }
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** Right after the app has started, the plugin's server may not answer yet. */
const load = () => read().then((show) => show(), (e) => { put('widget', note(errorText(e))); setTimeout(load, 3000) })
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. */
async function peek() {
  if (!S || document.hidden) return
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); load() },
  reload: read,
  route: look,
})

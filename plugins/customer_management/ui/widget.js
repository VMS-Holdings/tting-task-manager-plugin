// The cards on the desktop of tting-os: `tasks`, what is to be done next, and `deals`, how much is open and whether something stands
// still. Neither shows how to reach a customer or what was said.
const MOST = 20
const MORE = 20
/** One cell wide, also when it is higher: amounts are written short, and what stands beside a name goes below it. */
const narrow = () => innerWidth < 200
const rowHeight = () => (narrow() ? 46 : 32)
const ALL = { q: '', filter: { quick: [], any: [] } }
const STUCK = { quick: [{ key: 'stuck', op: 'eq', value: true }], any: [] }
let S = null
let W = { widget: 'tasks', compact: false }
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'customer_management', at } })
const all = (cls, title, at, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick: () => open(at) }, children)
const words = (text, at) => all('words', text, at, h('span', { class: 'sub two' }, text))

// ---------- to-dos ----------
function tasks() {
  const { counts, rows } = S.list
  if (!counts.all) return words(t('tasks.none.all'), 'tasks/all')
  const urgent = counts.late + counts.today
  if (W.compact) return all('', t('nav.urgent', { n: urgent }), 'tasks/all', h('strong', {}, comma(urgent)), h('span', { class: 'sub two' }, t('widget.urgent')))
  const fits = Math.max(1, Math.floor(innerHeight / rowHeight()))
  const n = counts.all <= fits ? fits : Math.max(1, Math.floor((innerHeight - MORE) / rowHeight()))
  const line = (a) => {
    const due = !a.due ? t('stream.no_due') : a.late ? `${dayText(a.due)} · ${t('when.late')}` : dueText(a)
    const brief = !a.due ? due : a.late ? t('when.late') : dayText(a.due)
    return h('button', { class: 'row', type: 'button', 'data-id': a.id, title: `${a.title} · ${due}`, onclick: () => open('tasks/all') }, h('span', {}, a.title), h('span', { class: a.late ? 'late' : 'sub' }, narrow() ? brief : due))
  }
  return [rows.slice(0, n).map(line), counts.all > n && h('p', { class: 'more' }, t('card.more', { n: counts.all - Math.min(n, rows.length) }))]
}

// ---------- deals ----------
function deals() {
  const { board, numbers, stuck } = S.list
  const lanes = board.lanes.map((l) => ({ ...l, stage: S.stages.find((s) => s.id === l.stage) })).filter((l) => l.stage?.kind === 'open')
  const count = lanes.reduce((n, l) => n + l.count, 0)
  if (!count) return words(t(board.total ? 'widget.no_open' : 'list.empty.deal'), 'deal')
  const sum = numbers.open.sum, title = `${money(sum)} · ${t('list.count.deal', { n: count })}`
  if (W.compact) return all('', title, 'deal', h('strong', {}, numbers.open.n ? shortMoney(sum) : comma(count)), h('span', { class: 'sub two' }, numbers.open.n ? t('list.count.deal', { n: count }) : t('widget.deals')))
  const short = narrow(), full = money(sum)
  let room = innerHeight - (short ? 74 : 56)
  const take = (height) => room >= height && (room -= height, true)
  const view = S.views.deal.find((v) => v.builtin === 'stuck')
  return [
    h('button', { class: 'sum', type: 'button', title, onclick: () => open('deal') }, h('strong', {}, short || full.length > 18 ? shortMoney(sum) : full), h('span', { class: 'sub two' }, t('list.count.deal', { n: count }))),
    stuck > 0 && take(short ? 42 : 28) && h('button', { class: 'stuck', type: 'button', onclick: () => open(view ? `deal/v${view.id}` : 'deal') }, h('span', { class: 'warn two' }, t('widget.stuck', { n: stuck }))),
    lanes.filter((l) => l.count).map((l) => take(rowHeight()) && h('button', { class: 'row', type: 'button', 'data-id': l.stage.id, title: `${l.stage.name} · ${money(l.total)}`, onclick: () => open('deal') },
      h('span', {}, l.stage.name), h('span', { class: 'sub' }, `${comma(l.count)} · ${shortMoney(l.total)}`))),
  ]
}

function draw() {
  if (!S || S.widget !== W.widget) return
  byId('widget').classList.toggle('narrow', narrow())
  put('widget', W.widget === 'deals' ? deals() : tasks())
  const number = document.querySelector('strong')
  number?.classList.toggle('long', number.scrollWidth > number.clientWidth)
}
async function look() {
  if (W.widget !== 'deals') return call('tasks', { tab: 'all', q: '', limit: MOST })
  const [board, numbers, stuck] = await Promise.all([call('board', { ...ALL, sort: [], show: {} }), call('numbers', ALL), call('list', { kind: 'deal', q: '', filter: STUCK, sort: [], page: 0, size: 1 })])
  return { board, numbers, stuck: stuck.total }
}
async function read() {
  const { widget } = W
  const [boot, list] = await Promise.all([call('boot'), look()])
  return () => { S = { ...boot, list, widget }; draw() }
}
function route(m) {
  W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }
  draw()
}

/** When one of the to-dos on the card becomes late. */
const lateAt = () => (S.widget === 'tasks' ? Math.min(...S.list.rows.filter((a) => a.due && a.due_time && !a.late).map((a) => msOf(a.due, a.due_time))) : Infinity)
/** The app tells a widget neither what the person changes in the plugin's window nor that time has passed. After a failure it reads again. */
async function peek() {
  if (!LINK.heard || document.hidden) return
  try {
    if (!S || S.widget !== W.widget || isoDay(Date.now()) !== S.today || lateAt() < Date.now() || (await call('rev')).rev !== S.rev) await refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

start({
  init(m) {
    route(m)
    read().then((show) => show(), (e) => { if (!S) put('widget', words(errorText(e), '')) })
  },
  reload: read,
  route,
})

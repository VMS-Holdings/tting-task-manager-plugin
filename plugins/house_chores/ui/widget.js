// The cards on the desktop of tting-os: `today`, who still has what to do, and `rooms`, how clean each room is.
/** One cell wide: a name takes two lines. */
const narrow = () => innerWidth <= 200
const HEAD = 30
const rowHeight = () => narrow() ? 40 : 30
const MORE = 24
/** From this height on there is room for how much of the day is done. */
const HIGH = 150
let S = null
let W = { widget: 'today', compact: false }
/** `at` is a place of the plugin's window: a tab, or a room in it. */
const open = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'house_chores', at } })
const all = (at, cls, title, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick: open(at) }, children)
const note = (at, text) => all(at, 'note' + (innerHeight < HIGH ? ' short' : ''), text, h('span', {}, text))

/** As many rows as fit in `height`, and how many more there are. */
function rows(list, height, draw, at) {
  const fit = Math.max(1, Math.floor(height / rowHeight()))
  if (list.length <= fit) return list.map(draw)
  const shown = Math.max(1, Math.floor((height - MORE) / rowHeight()))
  return [list.slice(0, shown).map(draw), h('button', { class: 'more sub', type: 'button', onclick: open(at) }, t('widget.others', { n: list.length - shown }))]
}

function today() {
  if (!S.tasks.length) return note('rooms', t('widget.today_empty'))
  const { points, did } = S.day, mine = (x) => x.member === S.me
  const left = [...S.day.rows].sort((a, b) => mine(b) - mine(a))
  if (!left.length) return note('day', t(did.length ? 'day.finished' : 'widget.today_none'))
  if (W.compact) return all('day', '', null, h('strong', {}, comma(left.length)), h('span', { class: 'sub' }, t('widget.left', { n: left.length })))
  const head = innerHeight >= HIGH && points.total > 0
  const row = (x) => {
    const task = S.tasks.find((y) => y.id === x.task), who = S.members.length > 1 && S.members.find((m) => m.id === x.member)
    const said = [task?.name, who?.name].filter(Boolean).join(' · ')
    return h('button', { class: 'row', type: 'button', 'data-id': x.id, title: said, 'aria-label': said, onclick: open('day') },
      who && faceOf(who), h('span', { class: 'name' }, task?.name), who && h('span', { class: 'who sub' }, who.name))
  }
  return [
    head && h('button', { class: 'head', type: 'button', title: t('day.of', points), onclick: open('day') }, h('span', { class: 'bar' }, h('i', { style: `width:${points.pct}%` })), h('span', { class: 'sub' }, percentText(points.pct))),
    rows(left, innerHeight - (head ? HEAD : 0), row, 'day'),
  ]
}

function rooms() {
  const list = dirtyFirst(S.rooms.filter((r) => r.clean != null))
  if (!list.length) return note('rooms', t('widget.rooms_empty'))
  const said = (r) => `${r.name}: ${percentText(r.clean)}, ${toneText(r.clean)}`
  const bar = (r) => h('span', { class: 'bar', 'aria-hidden': 'true' }, h('i', { style: `width:${r.clean}%` }))
  if (W.compact) {
    const [r] = list
    return all(`rooms/${r.id}`, 't-' + toneOf(r.clean), said(r), h('span', { class: 'name' }, r.name), h('strong', {}, percentText(r.clean)), bar(r))
  }
  const row = (r) => h('button', { class: 'row t-' + toneOf(r.clean), type: 'button', 'data-id': r.id, title: said(r), 'aria-label': said(r), onclick: open(`rooms/${r.id}`) },
    h('span', { class: 'name' }, r.name), bar(r), h('span', { class: 'pct' }, percentText(r.clean)))
  return rows(list, innerHeight, row, 'rooms')
}

function draw() { if (S) put('widget', W.widget === 'rooms' ? rooms() : today()) }
async function read() {
  const [s, day] = await Promise.all([call('state'), call('day', { all: true })])
  return () => { S = { ...s, day }; draw() }
}
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. */
async function peek() {
  if (document.hidden) return
  // The first reading failed: right after the app has started the server may not answer yet.
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', note('', errorText(e))) }) },
  reload: read,
  route: look,
})

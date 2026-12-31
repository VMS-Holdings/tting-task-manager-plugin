// The card on the desktop of tting-os: what is still to do, the nearest due date first. What the notes say never stands here,
// since anyone beside the screen can read it.
const narrow = () => innerWidth <= 200
const rowHeight = () => narrow() ? 38 : 28
const HEAD = 26
const MORE = 24
const HIGH = 150
const WIDE = 400
let S = null
let compact = false
/** `at` is a place of the plugin's window: the list of tasks, or one task in it. */
const open = (at = 'tasks') => () => post({ kind: 'go', route: { screen: 'plugin', key: 'work_notes', at } })
const all = (cls, at, title, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick: open(at) }, children)
const note = (text) => all('note', 'tasks', text, h('span', {}, text))
const due = (r) => r.due && dueText(r.due, S.today)
const mark = (r) => r.late ? 'late' : r.due === S.today ? 'today' : 'sub'

function small() {
  const now = S.late + S.due_today, [first] = S.rows
  if (now) return all('', 'tasks', null, h('strong', { class: S.late ? 'late' : null }, comma(now)), h('span', { class: 'sub' }, t('widget.by_today')))
  if (first.due) return all('', `tasks/task-${first.id}`, first.text, h('b', {}, first.text), h('span', { class: 'sub' }, due(first)))
  return all('', 'tasks', null, h('strong', {}, comma(S.open)), h('span', { class: 'sub' }, t('widget.left', { n: S.open })))
}
const row = (r) => h('button', { class: 'row', type: 'button', 'data-id': r.id, title: [r.text, r.owner, due(r)].filter(Boolean).join(' · '), onclick: open(`tasks/task-${r.id}`) },
  h('span', { class: 'what' }, r.text), innerWidth >= WIDE && r.owner && h('span', { class: 'who sub' }, r.owner), r.due && h('span', { class: `when ${mark(r)}` }, due(r)))
function tasks() {
  if (!S.open) return note(t(S.tasks ? 'widget.done' : 'widget.empty'))
  if (compact) return small()
  const head = innerHeight >= HIGH, room = innerHeight - (head ? HEAD : 0)
  const count = (key, n, cls) => n > 0 && h('span', { class: cls }, t('widget.' + key, { n }))
  let fit = Math.max(1, Math.floor(room / rowHeight()))
  if (S.open > fit) fit = Math.max(1, Math.floor((room - MORE) / rowHeight()))
  const shown = S.rows.slice(0, fit), left = S.open - shown.length
  return [
    head && h('p', { class: 'head' }, count('late', S.late, 'late'), count('today', S.due_today, 'today'), !narrow() && count('open', S.open, 'sub')),
    shown.map(row),
    left > 0 && h('button', { class: 'more sub', type: 'button', onclick: open() }, t('widget.more', { n: left })),
  ]
}

function draw() {
  if (!S) return
  put('widget', tasks())
  // A count that finds no room goes, the last one first.
  const head = document.querySelector('.head')
  while (head?.children.length > 1 && head.lastChild.scrollWidth > head.lastChild.clientWidth) head.lastChild.remove()
}
const read = async () => { const s = await call('glance'); return () => { S = s; draw() } }
const look = (m) => { compact = m.route?.compact === true; draw() }
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. */
async function peek() {
  if (document.hidden) return
  // The first reading failed.
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (!S) put('widget', note(errorText(e))) }) },
  reload: read,
  route: look,
})

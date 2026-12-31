// The cards on the desktop of tting-os: `learning`, where to go on in each course, and `due`, which task ends when.
let S = null
let W = { widget: 'learning', compact: false }
const DAY = 86400000
const MORE = 24
const open = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'ai_practice', at } })
const whole = (at, cls, title, ...children) => put('widget', h('button', { class: `whole ${cls}`, type: 'button', title, onclick: open(at) }, children))
const note = (at, text) => whole(at, 'empty', text, h('span', {}, text))
const bar = (n) => h('span', { class: 'bar wide', 'aria-hidden': 'true' }, h('i', { style: `width:${n}%` }))

/** What was begun comes first, then what was not passed, then what waits: the newest of each first, as in the plugin's own list. */
const TURN = ['doing', 'failed', 'none']
function learning() {
  const mine = S.courses.filter((c) => c.enrolled)
  const left = mine.filter((c) => c.status !== 'done').sort((a, b) => TURN.indexOf(a.status) - TURN.indexOf(b.status) || b.enrolled_at - a.enrolled_at)
  if (!left.length) return note(mine.length ? 'mine' : 'courses', t(mine.length ? 'widget.finished' : 'widget.no_course'))
  const what = (c) => {
    const u = nextUnit(c)
    return { at: `mine/${c.key}/${(u ?? c.units[0]).key}`, next: u ? t('widget.next', { title: u.title }) : t(c.busy ? 'made.making' : 'made.failed') }
  }
  if (W.compact) {
    const [c] = left, { at, next } = what(c)
    return whole(at, '', `${c.title}: ${pct(c.progress)}, ${next}`, h('strong', {}, pct(c.progress)), bar(c.progress), h('span', {}, c.title))
  }
  fill(left, 'mine', (c) => {
    const { at, next } = what(c)
    return h('button', { class: 'row', type: 'button', 'data-id': c.key, title: `${c.title}: ${pct(c.progress)}, ${next}`, onclick: open(at) },
      h('span', { class: 'name' }, c.title), h('span', { class: 'state sub' }, pct(c.progress)), h('span', { class: 'what wide' }, next), bar(c.progress))
  })
}

/** A time that has run out stays until the task is passed: it can be started again or put off. */
const over = (row) => row.time.over || Date.now() > row.time.end_at
/** A running clock counts down, a date is written as in the task itself. */
const byClock = ({ time }) => time.started_at && time.limit && !(time.due && dueAt(time) <= time.end_at)
function ending(row) {
  if (over(row)) return t('time.over')
  return byClock(row) ? clock(Math.ceil((row.time.end_at - Date.now()) / 1000)) : dueText(row.time)
}
function due() {
  const rows = S.rows.filter((r) => r.time.end_at && r.status !== 'done').sort((a, b) => !!over(a) - !!over(b) || a.time.end_at - b.time.end_at)
  if (!rows.length) return note('mine', t('widget.no_due'))
  const at = (r) => `mine/${r.course}/${r.unit}`
  const soon = (r) => (over(r) || r.time.end_at - Date.now() < DAY ? ' soon' : '')
  if (W.compact) {
    const [r] = rows
    return whole(at(r), '', `${r.title}: ${ending(r)}`, h('strong', { class: 'words' + soon(r) }, ending(r)), h('span', {}, r.title))
  }
  fill(rows, 'mine', (r) => h('button', { class: 'row', type: 'button', 'data-id': `${r.course}/${r.unit}`, title: `${r.title}: ${ending(r)}`, onclick: open(at(r)) },
    h('span', { class: 'name wide' }, r.title), h('span', { class: 'what' }, r.course_title), h('span', { class: 'state' + soon(r) }, ending(r))))
}

/** Puts in as many rows as fit, and how many more there are when that does not cost the second row. */
function fill(list, at, row) {
  const card = byId('widget')
  const shut = (room) => { while (card.children.length > 1 && [...card.children].reduce((n, e) => n + e.offsetHeight, 0) > room) card.lastChild.remove() }
  put('widget', list.slice(0, Math.ceil(innerHeight / 40)).map(row))
  shut(innerHeight)
  if (card.children.length === list.length || card.children.length === 2 && innerHeight < 100) return
  shut(innerHeight - MORE)
  if (innerHeight - card.lastChild.offsetTop - card.lastChild.offsetHeight >= MORE) card.append(h('button', { class: 'more sub', type: 'button', onclick: open(at) }, t('card.more', { n: list.length - card.children.length })))
}
function draw() { if (S?.widget === W.widget) W.widget === 'due' ? due() : learning() }

async function read() {
  const { widget } = W
  const s = widget === 'due' ? await call('tasks') : await call('state', { widget: true })
  return () => { S = { ...s, widget }; draw() }
}
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window: the app does not tell a widget. Also when the first reading failed. */
async function peek() {
  if (document.hidden) return
  if (S?.widget !== W.widget) return refresh()
  try {
    if ((await call('rev', { widget: true })).rev !== S.rev) refresh()
    else if (W.widget === 'due') drawAround(draw)
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
setInterval(() => { if (!document.hidden && S?.rows?.some((r) => r.time.end_at && byClock(r) && !over(r))) drawAround(draw) }, 1000)
addEventListener('resize', draw)

start({
  // It comes again with another language: what is drawn already stays when the reading fails.
  init(m) { look(m); read().then((show) => show(), (e) => { if (!S) note('', errorText(e)) }) },
  reload: read,
  route(m) { look(m); peek() },
})

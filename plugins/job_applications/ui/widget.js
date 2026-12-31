// The cards on the desktop of tting-os: `todo`, what is due and coming up, and `stages`, how far the applications are.
// Someone else may see the desktop: a company is named only when the person turned that on.
const ROW = 26
/** With the time under the name, where they do not fit side by side. */
const TALL = 40
const MORE = 24
const narrow = () => innerWidth < 200
let S = null
let W = { widget: 'todo', compact: false }
const open = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'job_applications', ...(at && { at }) } })
const all = (cls, at, ...children) => h('button', { class: `all ${cls}`, type: 'button', onclick: open(at) }, children)
const note = (text) => all('note', null, h('span', {}, text))

/** An event can have the name of the company in its title. */
const what = (x) => x.type === 'late' ? t('todo.late') : x.type === 'deadline' ? t('field.deadline') : S.names ? x.title : t(x.kind === 'other' ? 'widget.date' : 'kind.' + x.kind)
const whole = (x) => S.names ? `${x.company} · ${what(x)}` : what(x)
const when = (x) => dueText(x.due, x.type === 'event')
const placeOf = (x) => x.type !== 'event' && x.question_id ? `board/write-${x.card_id}/${x.question_id}` : `board/card-${x.card_id}`
const left = (x) => x.type === 'deadline' && x.left > 0 && t('todo.left', { n: x.left })

function row(x) {
  const said = [whole(x), when(x), left(x)].filter(Boolean).join(' · ')
  return h('button', { class: 'row', type: 'button', 'data-id': `${x.type}-${x.event_id ?? x.card_id}`, title: said, 'aria-label': said, style: `height:${narrow() ? TALL : ROW}px`, onclick: open(placeOf(x)) },
    S.names
      ? h('span', { class: 'names' }, h('span', { class: 'name' }, x.company), h('span', { class: 'name' }, `· ${what(x)}`))
      : h('span', { class: 'name' }, what(x), !narrow() && left(x) && h('span', { class: 'sub' }, ` · ${left(x)}`)), h('span', { class: x.due.hot ? 'due hot' : 'due' }, when(x)))
}
function todo() {
  const [first] = S.todo
  if (!first) return note(t(S.total ? 'todo.none' : 'widget.empty'))
  if (W.compact) return all(`compact${first.due.hot ? ' hot' : ''}`, placeOf(first), h('strong', {}, when(first)), h('span', {}, whole(first)))
  const high = narrow() ? TALL : ROW, fits = (room) => Math.max(1, Math.floor(room / high))
  const n = S.todo.length <= fits(innerHeight) ? S.todo.length : fits(innerHeight - MORE), rest = S.todo.length - n
  return [S.todo.slice(0, n).map(row), rest > 0 && h('button', { class: 'more', type: 'button', onclick: open() }, t('todo.more', { n: rest }))]
}

function stages() {
  if (!S.total) return note(t('widget.empty'))
  if (W.compact) return all('compact', null, h('strong', {}, comma(S.going)), h('span', {}, t('widget.going')))
  return all('stages', null, S.columns.map((c) => h('span', { class: c.cards.length ? 'stage' : 'stage zero' }, h('span', { class: 'name' }, t('stage.' + c.key)), h('b', {}, comma(c.cards.length)))))
}

/** The large text of the smallest size gets smaller until it fits on its line. How many questions are left goes where it would be cut. */
function fit() {
  const big = byId('widget').querySelector('strong')
  for (const sub of byId('widget').querySelectorAll('.sub')) if (sub.parentElement.scrollWidth > sub.parentElement.clientWidth) sub.remove()
  for (let size = 26; big && big.scrollWidth > big.clientWidth && size > 13;) big.style.fontSize = `${--size}px`
}
function draw() {
  if (!S) return
  put('widget', W.widget === 'stages' ? stages() : todo())
  fit()
}
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window: the app tells a widget of none. A first read that failed is tried again. */
async function peek() {
  if (document.hidden) return
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (['rev', 'today', 'names'].some((k) => now[k] !== S[k])) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
// The time that is left is counted by the server.
setInterval(() => { if (S && !document.hidden) refresh() }, 60000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => S || put('widget', note(errorText(e)))) },
  reload: read,
  route: look,
})

// Two cards on the desktop of tting-os: what waits to be done, and which parts are short. The smallest size shows one number.
let S = null
let which = 'todo', compact = false
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'parts_purchasing', at } })
const ROW = 30

const COUNTED = [['delivery_late', 'deliveries', (h) => h.delivery.late], ['reply_late', 'quotes', (h) => h.quote.reply_late], ['waiting', 'requests', (h) => h.request.waiting], ['to_pick', 'quotes', (h) => h.quote.to_pick]]
const isLate = (kind) => kind === 'delivery_late' || kind === 'reply_late'
const amount = (n) => new Intl.NumberFormat(lang, { maximumFractionDigits: 3 }).format(n)

const only = (n, says, bad, at) => h('button', { class: 'one', type: 'button', onclick: () => open(at) }, h('b', { class: bad ? 'late' : null }, amount(n)), h('span', {}, says))
const nothing = (text, at = '') => h('button', { class: 'nothing', type: 'button', onclick: () => open(at) }, text)
function todoCard({ home: d }) {
  const late = d.delivery.late + d.quote.reply_late
  if (compact) return only(late, t('widget_text.late'), late > 0, d.delivery.late > 0 || !late ? 'deliveries' : 'quotes')
  if (!d.todo.length) return nothing(t('widget_text.none_late'))
  const counts = h('div', { class: 'counts' }, COUNTED.map(([kind, at, of]) => h('button', { type: 'button', 'data-id': kind, onclick: () => open(at) }, h('span', {}, t('home.todo.' + kind)), h('b', { class: of(d) > 0 && isLate(kind) ? 'late' : of(d) > 0 ? null : 'zero' }, amount(of(d))))))
  const room = Math.max(1, Math.floor((innerHeight - 68) / ROW))
  return [counts, d.todo.slice(0, room).map((x) => h('button', { class: 'row', type: 'button', 'data-id': x.place, title: `${t('home.todo.' + x.kind)}, ${x.number} ${x.ship.name}, ${x.title}`, onclick: () => open(x.place) },
    h('span', { class: 'mark' + (isLate(x.kind) ? ' late' : '') }), h('b', {}, x.number), h('span', { class: 'clip' }, x.title || x.ship.name), h('span', { class: 'end' + (isLate(x.kind) ? ' late' : '') }, isLate(x.kind) ? t('home.days_late', { n: x.days }) : t('home.todo.' + x.kind))))]
}
function lowCard({ home: d }) {
  if (compact) return only(d.low_n, t('widget_text.low'), d.low_n > 0, 'stock')
  if (!d.low.length) return nothing(t('home.low_none'), 'stock')
  return d.low.slice(0, Math.max(1, Math.floor(innerHeight / 28))).map((x) => h('button', { class: 'row low', type: 'button', 'data-id': `${x.part_id}-${x.ship.id}`, title: `${x.name}, ${x.ship.name}`, onclick: () => open(`stock/${x.part_id}`) },
    h('span', { class: 'mark late' }), h('b', { class: 'clip' }, x.name), h('span', { class: 'clip ship' }, x.ship.name), h('span', { class: 'end' }, h('b', { class: 'late' }, amount(x.qty)), ` / ${amount(x.min)} ${x.unit}`)))
}
function draw() {
  if (!S) return
  document.body.className = compact ? 'compact' : which
  put('widget', S.empty ? nothing(t('widget_text.empty')) : which === 'low' ? lowCard(S) : todoCard(S))
}
const read = async () => {
  const frame = await call('frame', { ship: null })
  const s = { rev: frame.rev, today: frame.today, empty: frame.empty, home: frame.empty ? null : await call('home', { ship: null }) }
  return () => { S = s; draw() }
}
const look = (m) => { which = m.route?.widget === 'low' ? 'low' : 'todo'; compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)

// The app tells a card nothing of what the person does in the window of the plugin.
const day = () => { const d = new Date(); return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n) => String(n).padStart(2, '0')).join('-') }
let asking = false
setInterval(async () => {
  if (!LINK.heard || document.hidden || asking) return
  asking = true
  try { if (!S || S.shown !== day() || (await call('rev')).rev !== S.rev) { await refresh(); if (S) S.shown = day() } } catch (e) { console.error(e) } finally { asking = false }
}, 5000)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'nothing' }, errorText(e))) }) },
  reload: read,
  route: look,
})

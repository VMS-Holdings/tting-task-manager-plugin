// The cards on the desktop of tting-os: what to read next, and how much was read in a week. The app draws the title and the card
// behind it; pressing anything opens the plugin.
const ROW = 46
const FOOT = 26
const EACH_MS = 10_000
let S = null
const W = { id: 'today', compact: false }
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'daily_article' } })
/** One press for the whole card. */
const whole = (cls, ...children) => h('button', { class: `whole ${cls}`, type: 'button', onclick: open }, children)
const figure = (n, label) => whole('figure', h('b', { class: 'num' }, comma(n)), h('span', {}, label))

function today() {
  const { listed, unread, making } = S
  if (W.compact) return figure(unread.length, t('widget.unread'))
  if (!unread.length) return whole('note', t(making ? 'widget.making' : listed ? 'widget.all_read' : 'widget.empty'))
  const all = Math.floor(innerHeight / ROW)
  const rows = Math.max(1, unread.length > all ? Math.floor((innerHeight - FOOT) / ROW) : all)
  const minutes = (n) => new Intl.NumberFormat(lang, { style: 'unit', unit: 'minute', unitDisplay: 'short' }).format(n)
  return [unread.slice(0, rows).map((i) => h('button', { class: 'row', type: 'button', 'data-id': i.id, title: i.title, onclick: open },
    h('span', {}, i.title), h('span', { class: 'sub num' }, [i.site, i.minutes > 0 && minutes(i.minutes)].filter(Boolean).join(' · ')))),
  unread.length > rows && innerHeight >= rows * ROW + FOOT && h('p', { class: 'sub foot num' }, t('widget.left', { n: unread.length }))]
}

function week() {
  const days = S.per_day.map((d) => ({ day: new Date(`${d.day}T00:00`), n: d.fresh + d.usual + d.deep }))
  const read = days.reduce((a, d) => a + d.n, 0)
  if (W.compact) return figure(read, t('widget.read'))
  if (!read) return whole('note', t('widget.none_read'))
  const most = Math.max(...days.map((d) => d.n))
  const name = new Intl.DateTimeFormat(lang, { weekday: 'narrow' })
  return whole('week', h('span', { class: 'figure' }, h('b', { class: 'num' }, comma(read)), h('span', {}, t('widget.read'))),
    h('span', { class: 'bars', 'aria-hidden': 'true' }, days.map((d) => h('span', { class: 'day' }, h('span', { class: 'track' }, h('i', { style: `height:${(d.n / most) * 100}%` })), h('span', { class: 'sub' }, name.format(d.day))))))
}
const draw = () => S && put('widget', W.id === 'week' ? week() : today())

const read = async () => { const s = await call('glance'); return () => { S = s; draw() } }
function look({ route }) {
  Object.assign(W, { id: route?.widget ?? W.id, compact: route?.compact === true })
  draw()
}
addEventListener('resize', draw)
/** What is read in the plugin's own window is told to nobody, so the card looks for it. */
setInterval(() => { if (S && !document.hidden) refresh() }, EACH_MS)

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', h('p', { class: 'whole note' }, errorText(e)))) },
  reload: read,
  route: look,
})

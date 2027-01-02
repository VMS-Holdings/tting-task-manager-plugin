// The card on the desktop of tting-os: how many cards are due today, and in which decks. In its smallest size only the number.
const ROW = 24
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'flashcards' } })
/** Midnight here, not in UTC. */
const dayText = (day) => { const [y, m, d] = day.split('-').map(Number); return new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric' }).format(new Date(y, m - 1, d)) }

function draw() {
  if (!S) return
  const tall = innerHeight >= 150
  put('widget', h('button', { class: 'all' + (compact ? ' compact' : tall ? ' tall' : ''), type: 'button', onclick: open }, S.due ? due(tall) : nothing()))
}
function due(tall) {
  const rows = Math.max(1, Math.floor((innerHeight - (tall ? 84 : 6)) / ROW))
  const decks = S.decks.filter((d) => d.due).sort((a, b) => b.due - a.due).slice(0, rows)
  return [h('span', { class: 'sum' }, h('b', {}, comma(S.due)), h('span', { class: 'sub' }, t('widget.left', { n: S.due }))),
    !compact && h('span', { class: 'decks' }, decks.map((d) => h('span', { class: 'deck' }, h('span', { class: 'name', title: d.name }, d.name), h('span', { class: 'n' }, comma(d.due)))))]
}
function nothing() {
  const next = S.cards > 0 && S.next && !compact
  return h('span', {}, h('span', { class: 'said' }, t(S.cards ? 'widget.done' : 'widget.empty')), next && h('span', { class: 'sub' }, t('today.next', { n: S.next.n, date: dayText(S.next.date) })))
}
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)

/** The app does not say what the person changes in the plugin's own window, nor that a new day has begun. */
async function peek() {
  if (!S || document.hidden) return
  try { const r = await call('rev'); if (r.rev !== S.rev || r.today !== S.today) await refresh() } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', h('p', { class: 'said' }, errorText(e)))) },
  reload: read,
  route: look,
})

// The card on the desktop of tting-os: what customers want most, and whether proposals wait. In its smallest size only the first request.
const NARROW = 180
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'feature_requests' } })

function draw() {
  if (!S) return
  const { rows, waiting, any } = S
  const [top] = rows
  const card = (cls, ...inner) => put('widget', h('button', { class: cls, type: 'button', onclick: open }, inner))
  if (!top && !waiting) return card('said', t(any ? 'widget.none' : 'widget.empty'))
  if (compact) return top
    ? card('one', h('b', {}, t('votes', { n: top.votes })), h('span', { class: 'what', title: top.title }, top.title))
    : card('one', h('b', {}, comma(waiting)), h('span', { class: 'what' }, t('widget.waiting')))
  const fit = Math.floor(innerHeight / (innerWidth < NARROW ? 40 : 28)) - (waiting ? 1 : 0)
  const line = (cls, title, n) => h('span', { class: 'row ' + cls }, h('span', { class: 'name', title }, title), ' ', h('span', { class: 'n' }, n))
  card('all', rows.slice(0, Math.max(1, fit)).map((r) => line('', r.title, t('votes', { n: r.votes }))), waiting ? line('wait', t('widget.waiting'), comma(waiting)) : null)
}
async function read() {
  const rev = await call('base.rev')
  const [list, meta] = await Promise.all([call('requests.list', { limit: 8 }), call('base.meta')])
  return () => { S = { rev, rows: list.rows, waiting: meta.waiting, any: meta.requests > 0 }; draw() }
}
const look = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)

/** The app does not tell a widget what the person changes in the plugin's own window. */
async function peek() {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try { if (await call('base.rev') !== S.rev) await refresh() } catch (e) { console.error(e) }
}
setInterval(peek, 4000)
document.addEventListener('visibilitychange', peek)

start({
  // It comes again when the language changes: what was shown stays when that reading fails.
  init(m) { look(m); read().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'said' }, errorText(e))) }) },
  reload: read,
  route: look,
})

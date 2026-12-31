// The two cards on the desktop of tting-os. `now`: does anything want care today? `next`: when is the next crew change?
// In the smallest size each shows one number.
const W = { id: 'now', compact: false, state: null, today: null }
const open = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'crew_management', at } })
const one = (value, cls, text, at) => h('button', { class: 'one', type: 'button', onclick: open(at) }, h('b', { class: cls || null }, value), h('span', {}, text))
const empty = (text) => h('button', { class: 'empty', type: 'button', title: text, onclick: open('') }, text)

function nowCard({ numbers: n }) {
  if (W.compact) return one(comma(n.expiring), n.expiring && 'red', t('widget.expiring'), 'certs/list')
  const row = (key, at, cls) => h('button', { class: 'row', type: 'button', onclick: open(at) }, h('span', {}, t('widget.' + key)), h('b', { class: n[key] ? cls : null }, comma(n[key])))
  return [row('expiring', 'certs/list', 'red'), row('vacant', 'rotation/list', 'amber'), row('rotate', 'rotation/list', null)]
}
/** The planned changes, and between them who leaves with nobody to follow. */
function nextCard({ upcoming, alone }) {
  const rows = [...upcoming, ...alone.map((g) => ({ ...g, alone: true }))].sort((a, b) => ms(a.on) - ms(b.on))
  if (!rows.length) return W.compact ? one('–', null, t('widget.no_change'), 'rotation/list') : empty(t('upcoming.nothing'))
  if (W.compact) return one(daysLeft(rows[0].left), `days ${urgency(rows[0].left)}`, rows[0].vessel, 'rotation/list')
  // The heights of `.row.two` in widget.css.
  return rows.slice(0, Math.max(1, Math.floor(innerHeight / (innerWidth < 200 ? 78 : 46)))).map((g) => h('button', { class: 'row two', type: 'button', onclick: open('rotation/list') },
    h('span', {}, h('strong', {}, g.vessel), h('small', { class: g.alone ? 'amber' : null }, `${d(g.on)} · ${g.alone ? t('today.alone', { n: g.n }) : t('common.people', { n: g.n })}`)), h('b', { class: urgency(g.left) || null }, daysLeft(g.left))))
}
function draw() {
  if (!W.state) return
  put('widget', W.state.empty ? empty(t('widget.empty')) : W.id === 'next' ? nextCard(W.today) : nowCard(W.today))
}
async function look() {
  try {
    const [state, today] = [await call('state'), await call('today')]
    return () => { Object.assign(W, { state, today }); draw() }
  } catch (e) {
    // What was read before stays in sight.
    return () => { if (!W.state) put('widget', h('p', { class: 'empty' }, errorText(e))) }
  }
}
const sized = (m) => { Object.assign(W, { id: m.route?.widget ?? W.id, compact: m.route?.compact === true }); draw() }

start({
  init(m) { sized(m); look().then((show) => show()) },
  reload: look,
  route: sized,
})
addEventListener('resize', draw)
// What the person changes in the plugin's own window is told to nobody else.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: without this its message would stay until the app starts again.
  if (!W.state) return refresh()
  try { const r = await call('rev'); if (r.rev !== W.state.rev || r.today !== W.state.today) await refresh() } catch (e) { console.error(e) }
}, 5000)

// The card on the desktop of tting-os: how many jobs of the fleet are overdue, how many of them are critical, and what waits for an
// approval. In its smallest size, only the most urgent of the three.
const KINDS = ['overdue', 'critical', 'waiting']
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'planned_maintenance' } })

function draw() {
  if (!S) return
  if (S.empty) return put('widget', h('button', { class: 'empty', type: 'button', title: t('widget.first'), onclick: open }, t(compact ? 'widget.first_short' : 'widget.first')))
  const number = (k) => h('b', { class: S.n[k] > 0 && k }, comma(S.n[k]))
  if (compact) {
    const k = ['critical', 'overdue', 'waiting'].find((x) => S.n[x] > 0) ?? 'overdue'
    return put('widget', h('button', { class: 'one', type: 'button', onclick: open }, number(k), h('span', {}, t(`widget.${k}`))))
  }
  put('widget', KINDS.map((k) => h('button', { class: 'row', type: 'button', id: `w-${k}`, onclick: open }, h('span', {}, t(`widget.${k}`)), number(k))))
}
async function look() {
  const s = await call('state'), sum = (k) => s.vessels.reduce((n, v) => n + v[k], 0)
  const now = { rev: s.rev, today: s.today, empty: !s.vessels.length, n: { overdue: sum('overdue'), critical: sum('critical'), waiting: s.waiting.approvals + s.waiting.moves } }
  return () => { S = now; draw() }
}
// `init` comes again with another language: what the card shows stays when that reading fails.
const fail = (e) => (S ? console.error(e) : put('widget', h('p', { class: 'empty' }, errorText(e))))
const sized = (m) => { compact = m.route?.compact === true; draw() }

start({
  init(m) { sized(m); look().then((show) => show(), fail) },
  reload: look,
  route: sized,
})
// What the person changes in the plugin's own window is told to nobody else.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try { const r = await call('rev'); if (r.rev !== S.rev || r.today !== S.today) await refresh() } catch (e) { console.error(e) }
}, 5000)

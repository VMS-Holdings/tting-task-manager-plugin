// The card on the desktop of tting-os: how many surveys of the fleet are overdue, due soon and open now. In its smallest size,
// only the most urgent of the three.
const KINDS = ['overdue', 'soon', 'due']
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'class_surveys' } })

function draw() {
  if (!S) return
  if (S.empty) return put('widget', h('button', { class: 'empty', type: 'button', title: t('widget.first'), onclick: open }, t('widget.first')))
  const number = (k) => h('b', { class: S.n[k] > 0 && k }, comma(S.n[k]))
  if (compact) {
    const k = KINDS.find((x) => S.n[x] > 0) ?? 'overdue'
    return put('widget', h('button', { class: 'one', type: 'button', onclick: open }, number(k), h('span', {}, t(`widget.${k}`))))
  }
  put('widget', KINDS.map((k) => h('button', { class: 'row', type: 'button', id: `w-${k}`, onclick: open }, h('span', {}, t(`widget.${k}`)), number(k))))
}
async function look() {
  const [shell, plan] = await Promise.all([call('shell'), call('schedule')])
  const all = plan.rows.flatMap((r) => r.items)
  const now = { rev: shell.rev, today: shell.today, empty: !shell.total && !shell.company_set, n: Object.fromEntries(KINDS.map((k) => [k, all.filter((i) => i.state === k).length])) }
  return () => { S = now; draw() }
}
/** `init` comes again when the language changes: what was shown stays when that reading fails. */
const fail = (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'empty' }, errorText(e))) }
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

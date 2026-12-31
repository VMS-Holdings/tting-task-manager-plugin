// The card on the desktop of tting-os: how many things there are to look at, how many requests wait, and how many times are
// missing. Only counts: it is always in sight, so nobody's name, leave or reason is on it.
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'attendance_leave' } })

function draw() {
  if (!S) return
  if (!S.staff.length) return put('widget', h('button', { class: 'empty', type: 'button', title: t('month.first_title'), onclick: open }, t(compact ? 'input.title' : 'month.first_title')))
  const month = monthText(S.month), old = S.month !== S.today.slice(0, 7), issues = comma(S.issues.length)
  if (compact) return put('widget', h('button', { class: 'one', type: 'button', title: `${month} · ${t('issue.title')}`, onclick: open }, h('b', {}, issues), h('span', {}, old ? `${dates({ month: 'short' }).format(dateOf(S.month + '-01'))} · ${t('issue.title')}` : t('issue.title'))))
  const row = (id, label, n, cls = '') => h('button', { class: `row ${cls}`, type: 'button', id: `w-${id}`, title: label, onclick: open }, h('span', {}, label), h('b', {}, n))
  put('widget', row('issues', old ? `${month} · ${t('issue.title')}` : t('issue.title'), issues, 'head'),
    row('pending', t('widget.pending'), comma(S.leaves.filter((l) => l.state === 'pending').length)),
    row('missing', t('month.legend_missing'), comma(S.rows.reduce((n, r) => n + r.sum.missing, 0))))
}
async function look() {
  const next = await call('state')
  return () => { S = next; draw() }
}
/** `init` comes again when the language changes: what was shown stays when that reading fails. */
const fail = (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'empty' }, errorText(e))) }
const sized = (m) => { compact = m.route?.compact === true; draw() }

start({
  init(m) { sized(m); look().then((show) => show(), fail) },
  reload: look,
  route: sized,
})
// What the person changes in the plugin's own window is told to nobody else, and a shift is over with the hours.
let looked = 0
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev === S.rev && now.today === S.today && Date.now() - looked < 300000) return
    looked = Date.now()
    await refresh()
  } catch (e) { console.error(e) }
}, 5000)

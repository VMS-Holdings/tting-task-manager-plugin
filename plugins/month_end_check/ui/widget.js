// The card on the desktop of tting-os: how many items are left for this closing, where they are, and the first of them as far as they
// fit. In one cell only the number. The app draws the title and the card. Pressing it opens the list.
const LINE = 20
/** The number and the groups under it. */
const TOP = 52
let S = null
let compact = false
let active = true
const openList = () => post({ kind: 'go', route: { screen: 'plugin', key: 'month_end_check', at: 'check' } })

/** An item without the name of a person. */
function shortWords({ kind, group, amount, vars = {} }) {
  if (kind === 'spend') return `${vars.code} ${t(`issue.spend.${vars.case}`, { amount: money(Math.abs(amount ?? 0)) })}`
  if (kind === 'sign' && vars.user_no && vars.date) return t('issue.sign.title', { user_no: vars.user_no, date: day(vars.date) })
  return `${t(`group.${group}`)} ${amount == null ? '' : money(Math.abs(amount))}`.trim()
}
function draw() {
  if (!S) return
  const card = (...inside) => put('widget', h('button', { class: `card ${compact ? 'compact' : ''}`, type: 'button', onclick: openList }, inside))
  if (!S.orgs || S.has_data === false) return card(h('span', { class: 'empty' }, t('widget.empty')))
  if (!S.open) return card(h('span', { class: 'done' }, svg('ok', compact ? 22 : 18), h('b', {}, t('widget.done'))), !compact && h('span', { class: 'sub' }, monthName(S.month)))
  if (compact) return card(h('b', { class: 'big' }, comma(S.open)), h('span', { class: 'sub' }, t('tab.check')))
  const room = Math.max(0, Math.floor((innerHeight - TOP) / LINE))
  const lines = [S.orgs > 1 && S.top_org && t('widget.most', { org: S.top_org }), ...S.first.map(shortWords)].filter(Boolean).slice(0, room)
  card(
    h('span', { class: 'line' }, h('b', { class: 'left' }, t('widget.count', { n: S.open })), h('span', { class: 'sub' }, monthName(S.month))),
    h('span', { class: 'groups' }, S.groups.filter((g) => g.open).map((g) => h('span', {}, t(`group.${g.group}`), ' ', h('b', {}, comma(g.open))))),
    lines.map((text) => h('span', { class: 'sub cut' }, text)))
}
const read = async () => { const s = await call('widget'); return () => { S = s; draw() } }
const look = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)

/** The app does not tell a widget what the person changes in the plugin's own window. */
async function peek() {
  if (!active || document.hidden) return
  try { if (!S || (await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) }
}
setInterval(peek, 5000)
document.addEventListener('visibilitychange', peek)

start({
  init(m) { active = m.active !== false; look(m); read().then((show) => show(), (e) => put('widget', h('p', { class: 'empty' }, errorText(e)))) },
  reload: read,
  route: look,
  active(m) { active = m.active !== false; peek() },
})

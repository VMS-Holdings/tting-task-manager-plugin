// The card on the desktop of tting-os: what the open project can still spend, what is to check, and when the report is due.
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'subsidy_settlement' } })
/** Long amounts are cut to what a glance needs; the whole amount is in the tooltip. */
const won = (v, digits = 4) => new Intl.NumberFormat(lang, { style: 'currency', currency: 'KRW', currencyDisplay: 'narrowSymbol', ...(digits ? { notation: 'compact', maximumSignificantDigits: digits } : { maximumFractionDigits: 0 }) }).format(v)
const dueText = ({ due_days: d }) => (d > 0 ? t('band.left', { n: d }) : d === 0 ? t('band.day') : t('band.past', { n: -d }))
/** Nothing found says something only when every rule is confirmed. */
const foundText = (p) => (p.need ? t('widget.need', { n: p.need }) : p.unconfirmed ? '' : t('check.none'))

function draw() {
  if (!S) return
  const p = S.project
  if (!p) return put('widget', h('button', { class: 'empty', type: 'button', title: t('widget.first'), onclick: open }, t(compact ? 'widget.none' : 'widget.first')))
  const found = foundText(p), low = p.left < 0 ? 'low' : null
  const said = [p.name, `${t('budget.left')} ${won(p.left, 0)}`, `${t('budget.budget')} ${won(p.budget, 0)}`, found, `${t('band.due')} ${p.due_date} (${dueText(p)})`].filter(Boolean).join(', ')
  const card = (cls, ...inside) => put('widget', h('button', { class: cls, type: 'button', title: said, 'aria-label': said, onclick: open }, inside))
  if (compact) return card('one', h('b', { class: low }, won(p.left, 3)), h('span', { class: p.need ? 'low' : null }, p.need ? found : t('budget.left')))
  const used = p.budget > 0 ? Math.min(100, Math.max(0, (p.budget - p.left) / p.budget * 100)) : p.left < 0 ? 100 : 0
  card('card', h('span', { class: 'name' }, p.name), h('b', { class: low }, won(p.left)),
    h('span', { class: 'bar' }, h('i', { class: low, style: `width:${used.toFixed(1)}%` })),
    h('span', { class: 'fact' + (p.need ? ' low' : '') }, found || t('widget.of', { amount: won(p.budget) })), h('span', { class: 'fact' + (p.due_days < 0 ? ' low' : '') }, dueText(p)))
}
async function look() {
  const s = await call('brief')
  return () => { S = s; draw() }
}
const sized = (m) => { compact = m.route?.compact === true; draw() }

start({
  // It comes again when the language changes: what was shown stays when that reading fails.
  init(m) { sized(m); look().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'empty' }, errorText(e))) }) },
  reload: look,
  route: sized,
})
addEventListener('resize', draw)
// What the person changes in the plugin's own window is told to nobody else.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try { const r = await call('rev'); if (r.rev !== S.rev || r.today !== S.today) await refresh() } catch (e) { console.error(e) }
}, 5000)

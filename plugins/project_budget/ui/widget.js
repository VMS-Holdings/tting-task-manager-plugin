// The card on the desktop of tting-os: what each project can still spend this year, the ones that run short first.
const ROW = 58
/** One cell wide: the name has a line of its own. */
const NARROW = 80
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'project_budget' } })
/** Amounts come in hundredths. Long ones are cut to what a glance needs; the whole amount is in the tooltip. */
const cash = (v, notation = 'compact', parts = 2) => new Intl.NumberFormat(lang, { style: 'currency', currency: S.currency, currencyDisplay: 'narrowSymbol', notation, minimumFractionDigits: 0, maximumFractionDigits: notation === 'compact' ? parts : v % 100 ? 2 : 0 }).format(v / 100)
const low = (r) => r.short > 0 || r.left < 0

function row(p) {
  const used = p.budget > 0 ? Math.min(100, Math.max(0, (p.budget - p.left) / p.budget * 100)) : 100
  const fact = p.short ? t('report.short', { n: p.short }) : t('widget.of', { amount: cash(p.budget) })
  const said = [p.name, `${t('money.left')} ${cash(p.left, 'standard')}`, `${t('money.budget')} ${cash(p.budget, 'standard')}`, p.short > 0 && t('report.short', { n: p.short })].filter(Boolean).join(', ')
  return h('button', { class: 'row', type: 'button', 'data-id': p.id, title: said, 'aria-label': said, onclick: open },
    h('span', { class: 'name' }, p.name), h('b', { class: p.left < 0 ? 'low' : null }, cash(p.left)),
    h('span', { class: 'bar' }, h('i', { class: low(p) ? 'low' : null, style: `width:${used.toFixed(1)}%` })),
    h('span', { class: 'fact' + (p.short ? ' low' : '') }, fact))
}
function total() {
  const left = S.rows.reduce((n, p) => n + p.left, 0), short = S.rows.reduce((n, p) => n + p.short, 0)
  const said = [`${t('money.left')} ${cash(left, 'standard')}`, short > 0 && t('report.short', { n: short })].filter(Boolean).join(', ')
  return h('button', { class: 'one', type: 'button', title: said, 'aria-label': said, onclick: open }, h('b', { class: left < 0 ? 'low' : null }, cash(left, 'compact', 1)), h('span', { class: short ? 'low' : null }, short ? t('report.short', { n: short }) : t('money.left')))
}
function draw() {
  if (!S) return
  if (!S.rows.length) return put('widget', h('button', { class: 'empty', type: 'button', title: t('widget.first'), onclick: open }, t(compact ? 'widget.none' : 'widget.first')))
  if (compact) return put('widget', total())
  const room = Math.max(1, Math.floor(innerHeight / (innerWidth <= 200 ? NARROW : ROW)))
  put('widget', [...S.rows].sort((a, b) => low(b) - low(a)).slice(0, room).map(row))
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

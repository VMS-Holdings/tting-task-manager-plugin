// The voyages on the way, the one that falls furthest behind its estimate first.
const OPEN = { rows: null, one: false, rev: null, failed: false }
const plainNum = (x) => x == null ? '—' : new Intl.NumberFormat(lang, { maximumFractionDigits: 0 }).format(Math.round(x) || 0).replace('-', '−')
const withSign = (x) => `${Math.round(x ?? 0) > 0 ? '+' : ''}${plainNum(x)}`
const hue = (x) => Math.round(x ?? 0) === 0 ? '' : x > 0 ? 'good' : 'poor'
const toVoyage = (r) => post({ kind: 'go', route: { screen: 'plugin', key: 'voyage_estimate', ...(r ? { voyage: r.id } : {}) } })
function paint() {
  const { rows, one, failed } = OPEN, names = (r) => `${r.vessel} ${r.no}`
  const told = (r) => `${names(r)}${r.sample ? `, ${t('widget.sample')}` : ''}, ${t('pnl.final')} ${plainNum(r.final)} ${r.currency}, ${t('pnl.gap')} ${withSign(r.gap)}`
  document.body.className = one ? 'one' : ''
  if (!rows) return put('widget', failed && h('p', {}, t('error.failed')))
  if (!rows.length) return put('widget', h('button', { type: 'button', class: 'none', onclick: () => toVoyage(null) }, t('widget.empty')))
  if (one) { const r = rows[0]; return put('widget', h('button', { type: 'button', class: 'worst', 'aria-label': told(r), onclick: () => toVoyage(r) }, h('span', { class: 'name' }, names(r)), h('b', { class: hue(r.gap) }, withSign(r.gap)), h('small', {}, r.sample ? `${t('widget.sample')} · ${r.currency}` : `${t('pnl.gap')} ${r.currency}`))) }
  const fits = Math.max(1, Math.floor((innerHeight - 6) / 26))
  put('widget', h('ul', {}, rows.slice(0, fits).map((r) => h('li', {}, h('button', { type: 'button', 'aria-label': told(r), onclick: () => toVoyage(r) }, h('span', { class: 'who' }, h('span', { class: 'name' }, names(r)), r.sample ? h('small', {}, t('widget.sample')) : null), h('span', { class: 'final' }, plainNum(r.final)), h('b', { class: hue(r.gap) }, withSign(r.gap)))))))
}
async function read() {
  try { OPEN.rows = (await call('widget')).rows; OPEN.failed = false } catch (e) { OPEN.failed = true; console.error(e) }
  return paint
}
/** A change made outside the app sends no message, so the widget looks by itself. */
async function peek() {
  if (document.hidden || !OPEN.rows && !OPEN.failed) return
  try { const { rev } = await call('rev'); if (rev !== OPEN.rev) { OPEN.rev = rev; await refresh() } } catch (e) { console.error(e) }
}
const sized = (m) => { OPEN.one = m.route?.compact ?? OPEN.one }
start({ async init(m) { sized(m); (await read())() }, route(m) { sized(m); paint() }, reload: read })
addEventListener('resize', paint)
setInterval(peek, 5000)

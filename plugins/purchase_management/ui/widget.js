// The three cards on the desktop of tting-os: what to pay this week, what comes in, what to order. As many lines as fit, and in the
// size of one cell the one number that answers. The app draws the card and its title.
const HEAD = 30, ROW = 28
const AT = { due: 'bills', arrivals: 'receipts', short: 'need' }
let kind = 'due'
let compact = false
let W = null
let failed = null
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'purchase_management', at: AT[kind] } })
const money = (n) => new Intl.NumberFormat(lang, { style: 'currency', currency: W.currency, currencyDisplay: 'narrowSymbol', minimumFractionDigits: W.digits, maximumFractionDigits: W.digits }).format(n / 10 ** W.digits)
const qty = (n, unit) => `${new Intl.NumberFormat(lang, { maximumFractionDigits: 3 }).format(n / 1000)}${unit ? ` ${unit}` : ''}`
const dayAt = (d) => new Date(`${d}T00:00:00Z`)
function when(d) {
  const n = Math.round((dayAt(d) - dayAt(W.today)) / 86400000)
  if (n < 0) return t('day.late', { n: -n })
  return n === 0 ? t('day.today') : n === 1 ? t('day.tomorrow') : new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', timeZone: 'UTC' }).format(dayAt(d))
}
/** What stands at the top: the answer, and what is over already. */
function heads() {
  if (kind === 'due') return [money(W.sum), W.late > 0 && t('widget.over', { n: W.late })]
  if (kind === 'short') return [t('widget.short_n', { n: W.n }), null]
  return [t('widget.today_n', { n: W.today_n }), W.late > 0 && t('widget.late_n', { n: W.late })]
}
/** One line: its name, a hint, and the value at the end. */
function line(r) {
  if (kind === 'due') return { id: r.id, name: r.vendor, hint: when(r.due), late: r.due < W.today, end: money(r.left) }
  if (kind === 'short') return { id: r.item_id, name: r.name, hint: t('widget.forecast', { n: qty(r.forecast, '') }), late: r.forecast < 0, end: qty(r.qty, r.unit) }
  return { id: r.id, name: r.vendor, hint: [r.first, r.others > 0 && t('more_n', { n: r.others })].filter(Boolean).join(' '), end: when(r.due), late: r.due < W.today }
}
function draw() {
  if (!W) return put('widget', failed && h('button', { class: 'one empty', type: 'button', onclick: refresh }, failed))
  const [answer, over] = heads(), sample = W.sample && h('span', { class: 'hint' }, t('sample.mark'))
  if (!W.rows.length) return put('widget', h('button', { class: 'one empty', type: 'button', onclick: open }, t(`widget.none_${kind}`)))
  if (compact) return put('widget', h('button', { class: 'one', type: 'button', onclick: open }, h('b', {}, kind === 'short' ? new Intl.NumberFormat(lang).format(W.n) : answer), over ? h('span', { class: 'late' }, over) : sample))
  const all = W.rows.length + W.more, fit = Math.max(1, Math.floor((innerHeight - HEAD) / ROW)), shown = W.rows.slice(0, fit), rest = all - shown.length
  put('widget', h('button', { class: 'head', type: 'button', onclick: open }, h('b', {}, answer), over && h('span', { class: 'late' }, over), h('span', { class: 'gap' }), sample),
    shown.map((r, i) => { const x = line(r); return h('button', { class: 'row', type: 'button', 'data-id': x.id, title: `${x.name} · ${x.hint} · ${x.end}`, onclick: open }, h('span', { class: 'name' }, x.name), h('span', { class: `hint${x.late && kind !== 'arrivals' ? ' late' : ''}` }, x.hint), h('span', { class: 'gap' }), h('span', { class: x.late && kind === 'arrivals' ? 'late' : '' }, x.end), rest > 0 && i === shown.length - 1 && h('span', { class: 'hint' }, t('more_n', { n: rest }))) }))
}
const read = async () => {
  try { const now = await call('widget', { kind, limit: 20 }); return () => { W = now; draw() } } catch (e) { failed = errorText(e); draw(); throw e }
}
function look(m) {
  const next = AT[m.route?.widget] ? m.route.widget : kind
  if (next !== kind) W = null
  kind = next
  compact = m.route?.compact === true
}
addEventListener('resize', draw)
const often = () => { if (LINK.heard && !document.hidden) refresh() }
setInterval(often, 30000)
document.addEventListener('visibilitychange', often)

start({
  init(m) { look(m); refresh() },
  reload: read,
  route(m) { look(m); W ? draw() : refresh() },
})

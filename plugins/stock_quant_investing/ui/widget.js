// Two cards on the desktop of tting-os. `signals`: how the stocks of the watchlist stand in the latest reports, or the strongest ones
// when none is watched. `account`: what the paper account is worth. Pressing one opens the plugin there.
const LINE = 22, SIGNAL = 26, DAY = 864e5
/** What is older than this is shown with its day. A long weekend has no report. */
const OLD_REPORT = 4 * DAY, OLD_PRICES = DAY
const PRICES_MS = 600000
let S = null, readAt = 0
let id = 'signals', compact = false, active = true

/** One cell wide. */
const narrow = () => innerWidth < 160
/** A Korean code says nothing to anybody, a US ticker does. */
const stockName = (s) => (narrow() && /^[A-Z]/.test(s.ticker) ? s.ticker : s.name)
const sum = (v, cur) => (narrow() || money(v, cur).length > 15 ? cap(v, cur) : money(v, cur))
const line = (what, value, cls = '') => h('span', { class: 'row' }, h('span', { class: 'what' + (cls === 'hint' ? ' hint' : '') }, what), h('b', { class: cls === 'hint' ? '' : cls }, value))
const text = (key) => h('span', { class: 'text hint' }, t(compact ? key + '_short' : key))
const asOf = (date) => h('span', { class: 'row' }, h('span', { class: 'what hint' }, narrow() ? date : t('widget.as_of', { date })))

function signals() {
  if (!S.top.length) return [text('widget.no_report')]
  if (S.watching && !S.watch.length) return [text('widget.no_watched')]
  const list = S.watching ? S.watch : S.top
  const fit = (room) => list.slice(0, compact ? 1 : Math.max(1, Math.floor(room / SIGNAL)))
  let rows = fit(innerHeight - 4)
  const from = rows.map((s) => s.date).sort()[0]
  const old = Date.now() - new Date(from) > OLD_REPORT ? asOf(day(from)) : null
  if (compact) return [h('span', { class: 'big' }, stockName(rows[0])), sigEl(rows[0].composite), old]
  if (old) rows = fit(innerHeight - 4 - LINE)
  return [...rows.map((s) => h('span', { class: 'row sigs' }, h('span', { class: 'what' }, stockName(s)), sigEl(s.composite))), old]
}

function account() {
  const a = S.account
  if (a?.error) return [h('span', { class: 'text hint' }, t('widget.unreadable'))]
  if (!a?.budget) return [text('widget.no_account')]
  const ret = Math.abs(a.ret) < 0.005 ? 0 : a.ret
  const total = h('span', { class: 'big' }, sum(a.total, a.currency))
  const gain = h('b', { class: dir(ret) }, pct(ret))
  const old = a.positions.length && a.priced_at && Date.now() - new Date(a.priced_at) > OLD_PRICES ? asOf(when(a.priced_at, false)) : null
  if (compact) return [total, gain, old]
  const room = Math.floor((innerHeight - 36) / LINE) - (narrow() ? 1 : 0)
  const rows = [narrow() ? gain : line(t('plan.ret'), pct(ret), dir(ret)), ...(old ? [old] : []), line(t('widget.waiting'), comma(a.waiting), 'hint')]
  return [total, ...[...rows, ...a.positions.map((p) => line(stockName(p), pct(p.ret), dir(p.ret)))].slice(0, Math.max(0, room))]
}

function draw() {
  if (!S) return
  setEast()
  const at = id === 'account' ? 'plan' : 'report'
  drawAround(() => put('widget', h('button', { class: 'all' + (compact ? ' compact' : ''), type: 'button', id: 'open', title: t('widget.' + id), onclick: () => post({ kind: 'go', route: { screen: 'plugin', key: 'stock_quant_investing', at } }) },
    id === 'account' ? account() : signals())))
}

const read = async () => { const s = await call('widget', { of: id }); return () => { S = s; readAt = Date.now(); draw() } }
const load = () => read().then((show) => show(), (e) => { const why = errorText(e); if (!S) put('widget', h('p', { class: 'hint' }, why)) })
const look = (m) => { id = m.route?.widget === 'account' ? 'account' : 'signals'; compact = m.route?.compact === true; draw() }

/** The app does not tell a widget what the person changes in the plugin's own window. Reading the account also looks for new prices. */
const due = () => !S || (id === 'account' && Date.now() - readAt > PRICES_MS)
let peeking = false
async function peek() {
  if (!active || document.hidden || peeking) return
  peeking = true
  try { if (due() || (await call('rev')).rev !== S.rev) await load() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

start({
  init(m) { active = m.active !== false; look(m); load() },
  reload: read,
  route: look,
  active(m) { active = m.active !== false; peek() },
})

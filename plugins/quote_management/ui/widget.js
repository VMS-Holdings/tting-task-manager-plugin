// The two cards on the desktop of tting-os: what is still to come in, and the quotes that wait for an answer. The app draws the title.
const ROW = 26
const HEAD = { unpaid: 56, quotes: 32 }
const W = { id: 'unpaid', compact: false, got: null, rev: null, active: true }
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'quote_management', at } })

function money(n, short) {
  const { code, digits } = W.got.currency
  const value = n / 10 ** digits
  const o = short ? { notation: 'compact', maximumSignificantDigits: 4, useGrouping: 'always' } : { minimumFractionDigits: digits, maximumFractionDigits: digits }
  return code === 'KRW' && lang === 'ko' ? `${new Intl.NumberFormat(lang, o).format(value)}원` : new Intl.NumberFormat(lang, { style: 'currency', currency: code, ...o }).format(value)
}
const day = (s) => new Intl.DateTimeFormat(lang, { month: 'numeric', day: 'numeric', timeZone: 'UTC' }).format(new Date(`${s}T00:00:00Z`))
/** The full amount, or the short one where the full one is wider than the card. */
function fitted(n) {
  const el = h('b', { class: 'big' }, money(n, W.compact))
  requestAnimationFrame(() => { if (el.scrollWidth > el.clientWidth) el.textContent = money(n, true) })
  return el
}
const line = (at, id, name, note, value, late) => h('button', { class: 'row', type: 'button', 'data-id': id, onclick: () => open(`${at}/${id}`) }, h('span', { class: 'name' }, name), h('span', { class: late ? 'note late' : 'note' }, note), h('span', { class: 'value' }, value))
const CARDS = {
  unpaid(g) {
    const [note, late] = g.overdue_n ? [t('widget.overdue', { n: g.overdue_n, amount: money(g.overdue, innerWidth < 260) }), true] : g.today_n ? [t('widget.today', { n: g.today_n }), true] : [t('widget.none_late'), false]
    return {
      at: 'invoices/unpaid', none: !g.receivable && t('widget.no_unpaid'), big: fitted(g.receivable), says: note,
      under: h('span', { class: late ? 'under late' : 'under' }, note),
      rows: g.rows.map((r) => line('invoices', r.id, r.name, r.late > 0 ? t('widget.late', { n: r.late }) : day(r.due), money(r.left, innerWidth < 340), r.late > 0)),
    }
  },
  quotes(g) {
    return {
      at: 'quotes/sent', none: !g.n && t('widget.no_quotes'), big: h('b', { class: 'big' }, t('widget.count', { n: g.n })), says: money(g.amount), beside: money(g.amount, innerWidth < 260),
      rows: g.rows.map((r) => line('quotes', r.id, r.name, r.days == null ? t('widget.no_end') : r.days === 0 ? t('widget.ends_today') : t('widget.days', { n: r.days }), money(r.total, innerWidth < 340), r.days != null && r.days <= 3)),
    }
  },
}
function draw() {
  if (!W.got) return
  const card = CARDS[W.id](W.got)
  if (W.got.empty || card.none) return put('widget', h('button', { class: 'none', type: 'button', onclick: () => open(W.got.empty ? '' : card.at) }, W.got.empty ? t('widget.empty') : card.none))
  const room = W.compact ? 0 : Math.max(0, Math.floor((innerHeight - HEAD[W.id]) / ROW))
  put('widget', h('button', { class: W.compact ? 'head one' : 'head', type: 'button', title: card.says, onclick: () => open(card.at) }, h('span', { class: 'first' }, card.big, !W.compact && card.beside && h('span', { class: 'under' }, card.beside)), !W.compact && card.under), card.rows.slice(0, room))
}
const read = async () => { const got = await call('widget', { id: W.id }); return () => { W.got = got; W.rev = got.rev; draw() } }
/** What the person changes in the plugin's own window is not told to a widget, and a day ends by itself. */
async function peek() {
  if (document.hidden || !W.active || !W.got) return
  try {
    const { rev, today } = await call('rev')
    if (rev !== W.rev || today !== W.got.today) (await read())()
  } catch (e) { console.error(e) }
}
setInterval(peek, 5000)
document.addEventListener('visibilitychange', peek)
const look = (m) => { W.id = m.route?.widget ?? W.id; W.compact = m.route?.compact === true }
addEventListener('resize', draw)

start({
  init(m) { W.active = m.active !== false; look(m); read().then((show) => show(), (e) => put('widget', h('button', { class: 'none', type: 'button', onclick: () => open('') }, errorText(e)))) },
  reload: read,
  route(m) { const was = W.id; look(m); if (was === W.id) draw(); else read().then((show) => show(), (e) => console.error(e)) },
  active(m) { W.active = m.active !== false; peek() },
})

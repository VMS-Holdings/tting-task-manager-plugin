// The cards on the desktop of tting-os: `open`, what still has to be handed in, `review`, what waits for approval, and `limits`,
// how much of each limit is left. Every number comes from the server, as on the screens.
const narrow = () => innerWidth <= 200
const rowHeight = () => (narrow() ? 40 : 28)
const headHeight = () => (narrow() ? 52 : 40)
const MORE = 24
let S = null
let W = { widget: 'open', compact: false }
/** `at` is a place of the plugin's window. */
const open = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'expense_report', at } })
const all = (at, cls, said, ...children) => h('button', { class: `all ${cls}`, type: 'button', title: said, onclick: open(at) }, children)
const note = (at, text) => all(at, 'note' + (innerHeight < 150 ? ' short' : ''), text, h('span', {}, text))
/** With its currency; shortened where one cell has no room for all of it, which is `room` letters. */
function sum(n, room = 10) {
  const full = moneyFull(n)
  if (!narrow() || full.length <= room) return full
  const currency = baseCurrency()
  return new Intl.NumberFormat(lang, { style: 'currency', currency, currencyDisplay: 'narrowSymbol', notation: 'compact', maximumFractionDigits: 1 }).format(n / 10 ** digitsOf(currency))
}

/** As many rows as fit in `height`, and how many more there are. */
function rows(list, height, at) {
  const fit = Math.max(1, Math.floor(height / rowHeight()))
  if (list.length <= fit) return list
  const shown = Math.max(1, Math.floor((height - MORE) / rowHeight()))
  const more = height - shown * rowHeight() >= MORE
  return [list.slice(0, shown), more && h('button', { class: 'more sub', type: 'button', onclick: open(at) }, t('widget.others', { n: list.length - shown }))]
}
const row = (id, at, name, said, ...value) => h('button', { class: 'row', type: 'button', 'data-id': id, title: said, 'aria-label': said, onclick: open(at) }, h('span', { class: 'cut' }, name), value)

function toSubmit() {
  const { loose, draft } = S.expenses, total = loose.sum + draft.sum, n = loose.count + draft.count
  const count = (n_) => t('widget.count', { n: n_ })
  /** One kind of thing that waits: its amount, or how many when it has none. */
  const line = (id, at, n_, amount) => {
    const name = t(`widget.${id}`), value = amount == null ? comma(n_) : sum(amount)
    return n_ > 0 && row(id, at, name, `${name}: ${amount == null ? value : `${moneyFull(amount)}, ${count(n_)}`}`, h('span', {}, value))
  }
  const list = [
    ...S.returned.map((r) => row(`report-${r.id}`, `reports/${r.id}`, r.title, `${t('report.returned')}: ${r.title}`, h('span', { class: 'bad' }, t('report.returned')))),
    line('receipts', 'expenses', S.receipts_to_answer), line('lines', 'lines', S.open_lines), line('loose', 'expenses', loose.count, loose.sum), line('draft', 'reports', draft.count, draft.sum),
  ].filter(Boolean)
  if (!list.length) return note(S.empty ? 'expenses' : 'reports', t(S.empty ? 'widget.empty' : 'widget.open_none'))
  const said = `${moneyFull(total)}, ${count(n)}`
  if (W.compact) return all('expenses', '', said, h('strong', {}, sum(total)), h('span', { class: 'sub' }, count(n)))
  return [h('button', { class: 'head', type: 'button', title: said, onclick: open('expenses') }, h('strong', {}, sum(total)), h('span', { class: 'sub cut' }, count(n))), rows(list, innerHeight - headHeight(), 'expenses')]
}

function review() {
  const list = S.in_review
  if (!list.length) return note('reports', t('widget.review_none'))
  const total = list.reduce((n, r) => n + r.total, 0)
  if (W.compact) return all('reports', '', `${t('widget.reports', { n: list.length })}, ${moneyFull(total)}`, h('strong', {}, comma(list.length)), h('span', { class: 'sub' }, sum(total)))
  return rows(list.map((r) => row(r.id, `reports/${r.id}`, r.title, `${r.title}, ${r.submitter}: ${moneyFull(r.total)}`, h('span', {}, sum(r.total)))), innerHeight, 'reports')
}

function limits() {
  // What is nearly used up comes first.
  const list = [...S.limits].sort((a, b) => b.used / (b.limit || 1) - a.used / (a.limit || 1))
  if (!list.length) return note('policy/categories', t('widget.limits_none'))
  const name = (l) => `${l.name} · ${t(`limit.${l.kind}`)}`
  const text = (l) => (l.over > 0 ? t('usage.is_over') : t('widget.left', { amount: sum(l.left) }))
  const said = (l) => `${l.full}, ${t(`limit.${l.kind}`)}: ${moneyFull(l.used)} / ${moneyFull(l.limit)}`
  const bar = (l) => h('span', { class: 'bar' + (l.over > 0 ? ' full' : ''), 'aria-hidden': 'true' }, h('i', { style: `width:${l.limit > 0 ? Math.min(100, (l.used / l.limit) * 100) : l.used > 0 ? 100 : 0}%` }))
  if (W.compact) {
    const [l] = list
    return all('policy/categories', '', said(l), h('span', {}, name(l)), h('strong', { class: l.over > 0 ? 'bad' : '' }, l.over > 0 ? `−${sum(l.over, 9)}` : sum(l.left)), bar(l))
  }
  return rows(list.map((l) => row(l.category, 'policy/categories', name(l), said(l), bar(l), h('span', { class: l.over > 0 ? 'bad' : '' }, text(l)))), innerHeight, 'policy/categories')
}

const DRAW = { open: toSubmit, review, limits }
function draw() { if (S) put('widget', (DRAW[W.widget] ?? toSubmit)()) }
async function read() {
  const s = await call('overview')
  return () => { S = s; draw() }
}
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. */
async function peek() {
  if (document.hidden) return
  // The first reading failed: right after the app has started the server may not answer yet.
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', note('', errorText(e))) }) },
  reload: read,
  route: look,
})

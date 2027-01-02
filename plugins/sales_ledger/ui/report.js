// The sales report: how much was sold in a period, to whom and of what, beside the months before.
const reportView = (() => {
const GROUPS = ['customer', 'item', 'day', 'month']
const q = { period: 'three_months', from: '', to: '', group: 'customer', split: '', customer_id: '', item_id: '' }
let sort = null, got = null, turn = 0, frame = null, barSign = '', days = null

function askOf() {
  let { from, to } = q
  if (from && to && from > to) [from, to] = [to, from]
  return { period: q.period, ...(q.period === 'custom' && { from, to }), group: q.group, split: q.split || null, ...(q.customer_id && { customer_id: q.customer_id }), ...(q.item_id && { item_id: q.item_id }) }
}
/** Whom or what the report is about can be deleted elsewhere: then it is about all of them again. */
function known(s) {
  const lost = [['customer_id', s.customers], ['item_id', s.items]].filter(([k, list]) => q[k] && !list.some((x) => x.id === q[k]))
  for (const [k] of lost) q[k] = ''
  if (lost.length) sayGone('gone.filter')
}
/** An answer to another question than the last one asked is dropped. */
async function read(s) {
  known(s)
  if (q.period === 'custom' && !(q.from && q.to)) return () => {}
  const mine = ++turn, { group, split } = q
  try {
    const now = await call('report', askOf())
    return () => { if (mine === turn) got = { ...now, group, split } }
  } catch (e) {
    if (mine !== turn) return () => {}
    throw e
  }
}
function set(more) {
  Object.assign(q, more)
  if (q.split === q.group) q.split = ''
  if ('group' in more) sort = null
  still(() => drawBar(true))
  look()
}

function draw() {
  const place = byId('view-report')
  frame ??= { bar: h('div', { class: 'bar filters' }), body: h('div') }
  if (!place.contains(frame.bar)) place.replaceChildren(frame.bar, frame.body)
  drawBar()
  fill()
}
/** The boxes are made again only when what can be chosen is different: a day may be half typed. */
function drawBar(now = false) {
  const sign = JSON.stringify([lang, q.customer_id, q.item_id, S.customers.map((c) => [c.id, c.name]), S.items.map((i) => [i.id, i.name, i.spec])])
  if (!now && sign === barSign) return
  barSign = sign
  const typed = (key) => (day) => { q[key] = day; look() }
  // The days stay the same boxes while the lists change: one of them may be half typed.
  const daysSign = q.period === 'custom' && lang
  if (days?.sign !== daysSign) days = { sign: daysSign, el: daysSign && h('span', { class: 'days' }, dateBox(q.from, { id: 'report-from', 'aria-label': t('period.from'), typed: typed('from') }), h('span', { 'aria-hidden': 'true' }, '~'), dateBox(q.to, { id: 'report-to', 'aria-label': t('period.to'), typed: typed('to') })) }
  const pick = (name, control) => h('label', { class: 'pick' }, h('span', { class: 'sub', 'aria-hidden': 'true' }, name), control)
  const itemName = (i) => [i.name, i.spec].filter(Boolean).join(' ')
  frame.bar.replaceChildren(
    pick(t('sales.period'), select(q.period, PERIODS.map((p) => [p, t('period.' + p)]), (p) => set({ period: p, ...(p === 'custom' && spanOf(q.period, q.from, q.to)) }), { id: 'report-period', class: 'fit', 'aria-label': `${t('tab.report')}: ${t('sales.period')}` })),
    ...(days.el ? [days.el] : []),
    pick(t('report.group'), select(q.group, GROUPS.map((g) => [g, t('report.by_' + g)]), (g) => set({ group: g }), { id: 'report-group', class: 'fit', 'aria-label': t('report.group') })),
    pick(t('report.split'), select(q.split, [['', t('report.none')], ...GROUPS.filter((g) => g !== q.group).map((g) => [g, t('report.by_' + g)])], (g) => { sort = null; set({ split: g }) }, { id: 'report-split', class: 'fit', 'aria-label': t('report.split') })),
    pick(t('report.by_customer'), select(q.customer_id, [['', t('report.all_customers')], ...S.customers.map((c) => [c.id, c.name])], (id) => set({ customer_id: Number(id) || '' }), { id: 'report-customer', class: 'fit', 'aria-label': t('report.by_customer') })),
    pick(t('report.by_item'), select(q.item_id, [['', t('report.all_items')], ...S.items.map((i) => [i.id, itemName(i)])], (id) => set({ item_id: Number(id) || '' }), { id: 'report-item', class: 'fit', 'aria-label': t('report.by_item') })),
    h('span', { class: 'gap' }),
    btn([svg('download'), t('act.export')], once(async () => saveMade(await call('export', { what: 'report', ...askOf() }))), '', { id: 'report-export' }))
}

function fill() {
  if (!got) return frame.body.replaceChildren(h('p', { class: 'empty' }, spin()))
  frame.body.replaceChildren(h('div', { class: 'overview' }, summary(), months()), got.count ? rowsCard() : h('section', { class: 'card' }, h('div', { class: 'empty', id: 'report-empty' }, h('p', {}, t('report.empty')),
    q.period !== 'year' && h('div', { class: 'acts' }, btn(t('report.wider'), () => set({ period: 'year' }), '', { id: 'report-wider' })))))
}
function summary() {
  const { change, before } = got
  const fact = (name, value) => h('div', {}, h('dt', { class: 'sub' }, name), h('dd', {}, value))
  return h('section', { class: 'card net', id: 'report-sum' },
    h('span', { class: 'name' }, t('report.net')), h('strong', {}, money(got.supply)),
    h('p', { class: change > 0 ? 'up' : change < 0 ? 'down' : 'sub' }, change == null ? t('top.nothing_before') : t('report.versus', { from: dayText(before.from), to: dayText(before.to), change: percent(change, true) })),
    h('dl', {}, fact(t('report.tax'), money(got.tax)), fact(t('report.total'), money(got.total)), fact(t('report.count'), t('sales.count', { n: got.count }))),
    got.returns < 0 && h('p', { class: 'back' }, t('report.returns', { amount: money(got.returns) })),
    h('p', { class: 'hint' }, t('report.note')))
}
/** Six bars, each with its amount in words above it. */
function months() {
  const top = Math.max(1, ...got.months.map((m) => m.supply))
  return h('section', { class: 'card', id: 'report-months' }, h('h2', {}, t('report.months')),
    h('ol', { class: 'months' }, got.months.map((m) => h('li', { class: m.on ? 'on' : '' },
      h('span', { class: 'amount' + (m.supply < 0 ? ' down' : '') }, money(m.supply)),
      h('span', { class: 'track', 'aria-hidden': 'true' }, h('i', { style: `--n:${Math.max(0, m.supply) / top}` })),
      h('span', { class: 'month' }, monthText(m.month))))))
}

// ---------- the table ----------
const COLS = ['name', 'count', 'supply', 'tax', 'total', 'share']
const dated = (group) => group === 'day' || group === 'month'
const nameOf = (r, group) => group === 'day' ? dayText(r.name) : group === 'month' ? monthText(r.name) : r.name
const colName = (col) => col === 'count' ? t(got.group === 'item' ? 'report.qty' : 'report.count') : t('report.' + col)
/** By what the person chose, else the largest first and the latest day first. */
function ordered(rows, group) {
  const by = sort ?? { col: dated(group) ? 'name' : 'supply', down: true }
  const of = (r) => by.col === 'name' ? r.name : by.col === 'count' && group === 'item' ? r.qty ?? 0 : r[by.col === 'share' ? 'supply' : by.col]
  const way = by.down ? -1 : 1
  return [...rows].sort((a, b) => { const [x, y] = [of(a), of(b)]; return way * (typeof x === 'string' ? x.localeCompare(y, lang) : x - y) })
}
function rowsCard() {
  const by = sort ?? { col: dated(got.group) ? 'name' : 'supply', down: true }
  const pick = (col) => { sort = { col, down: by.col === col ? !by.down : col !== 'name' || dated(got.group) }; still(fill) }
  const top = Math.max(1, ...got.rows.map((r) => Math.abs(r.supply)))
  return h('section', { class: 'card', id: 'report-rows' },
    h('div', { class: 'bar narrow' }, select(by.col, COLS.slice(0, -1).map((c) => [c, t('report.sort', { name: colName(c) })]), (c) => { sort = { col: c, down: c !== 'name' || dated(got.group) }; still(fill) }, { id: 'report-sort', class: 'fit', 'aria-label': t('report.sort', { name: colName(by.col) }) })),
    h('table', { class: 'list cards paired report' },
      h('thead', {}, h('tr', {}, COLS.map((c) => h('th', { scope: 'col', class: c === 'name' ? '' : 'num', 'aria-sort': by.col === c ? (by.down ? 'descending' : 'ascending') : null },
        h('button', { type: 'button', class: 'sorter', 'data-key': 'sort-' + c, 'aria-label': t('report.sort', { name: colName(c) }), onclick: () => pick(c) }, colName(c), by.col === c && h('span', { 'aria-hidden': 'true' }, by.down ? ' ↓' : ' ↑')))))),
      h('tbody', {}, ordered(got.rows, got.group).map((r) => [row(r, got.group, top), got.split && ordered(r.parts ?? [], got.split).map((p) => row(p, got.split, top, r))])),
      h('tfoot', {}, h('tr', {}, h('td', { class: 'head' }, t('report.all_sum')), cell('count', got.group === 'item' ? '' : t('sales.count', { n: got.count })), cell('supply', money(got.supply)), cell('tax', money(got.tax)), cell('total', money(got.total)), h('td', { class: 'none' })))))
}
const cell = (col, inside, label = colName(col)) => h('td', { class: 'num', 'data-label': label }, inside)
function row(r, group, top, of = null) {
  const name = nameOf(r, group)
  const many = r.qty != null ? `${qtyText(r.qty)}${r.unit ? (/^(ko|ja|zh)/.test(lang) ? '' : ' ') + r.unit : ''}` : t('sales.count', { n: r.count })
  return h('tr', { 'data-id': `${of ? of.key + '/' : ''}${r.key}`, 'data-open': true, class: of ? 'inner' : '', onclick: () => goTab('sales', { filter: r.filter }) },
    h('td', { class: 'head' }, h('button', { class: 'link', type: 'button', 'data-key': `report-${of ? of.key + '/' : ''}${r.key}`, 'aria-label': t('report.in', { name: of ? `${nameOf(of, got.group)}, ${name}` : name }) }, name)),
    cell('count', many, t(r.qty != null ? 'report.qty' : 'report.count')), cell('supply', money(r.supply)), cell('tax', money(r.tax)), cell('total', money(r.total)),
    cell('share', r.share == null ? '-' : h('span', { class: 'part' }, h('span', { class: 'line', 'aria-hidden': 'true' }, h('i', { style: `--n:${Math.max(0, r.supply) / top}` })), h('span', { class: 'pct' }, percent(r.share)))))
}
return { draw, read, fill: () => { drawBar(); fill() }, known }
})()

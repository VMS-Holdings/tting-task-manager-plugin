// One customer's ledger, inside the receivables tab: what is owed now, which sales it is for, and how it came to be.
const ledgerView = (() => {
const SPANS = ['all', 'this_month', 'last_month', 'three_months', 'custom']
let at = null, turn = 0, frame = null

const askOf = (today) => { const { from, to } = spanOf(at.period, at.from, at.to, today); return { customer_id: at.id, ...(from && { from }), ...(to && { to }) } }
/** Whose ledger is shown from now on. */
function open(id) { if (at?.id !== id || !frame?.el.isConnected) at = { id, period: 'all', from: '', to: '', got: null } }
/** Reads the ledger. An answer to another customer or period than the last one asked for is dropped. */
async function read(s) {
  const mine = ++turn, whose = at
  try {
    const got = await call('ledger', askOf(s.today))
    return () => { if (mine === turn) whose.got = got }
  } catch (e) {
    if (mine !== turn) return () => {}
    throw e
  }
}

function draw(place) {
  if (frame?.at !== at || frame.lang !== lang || !place.contains(frame.el)) {
    frame = { at, lang, head: h('div'), open: h('div'), bar: h('div', { class: 'bar' }), rows: h('div') }
    frame.el = h('div', { id: 'ledger' }, frame.head, frame.open, h('section', { class: 'card' }, frame.bar, frame.rows))
    place.replaceChildren(frame.el)
    drawBar()
  }
  fill()
}
function fill() {
  frame.head.replaceChildren(...head())
  frame.open.replaceChildren(...[at.got && unpaid(at.got.open)].filter(Boolean))
  frame.rows.replaceChildren(...(at.got ? story(at.got) : [h('p', { class: 'empty' }, spin())]))
}

function head() {
  const c = customerOf(at.id), room = at.got?.room
  const facts = [c.contact, c.phone, c.email].filter(Boolean)
  return [
    h('button', { class: 'btn quiet back', type: 'button', id: 'ledger-back', onclick: () => { goTab('receive'); byId('owed-' + c.id)?.focus({ preventScroll: true }) } }, svg('back'), t('ledger.back')),
    h('header', { class: 'whose' }, h('div', { class: 'who' }, h('h1', {}, c.name), facts.length > 0 && h('p', { class: 'sub' }, facts.join(' · '))),
      h('div', { class: 'acts' }, btn(t('act.edit'), () => openCustomer({ id: c.id }), 'quiet', { id: 'ledger-edit' }), btn(t('sales.new'), () => openSaleForm({ customer_id: c.id }), '', { id: 'ledger-sale' }), btn(t('pay.new'), () => openPayment({ customer_id: c.id }), 'accent', { id: 'pay-new' }))),
    h('div', { class: 'sums' },
      box(c.balance < 0 ? t('top.prepaid') : t('receive.balance'), money(Math.abs(c.balance))),
      box(t('receive.overdue'), money(c.overdue), c.overdue > 0 && h('span', { class: 'warn' }, t('paid.late', { n: c.overdue_days })), c.overdue > 0 && 'warn'),
      c.limit != null && box(room < 0 || c.balance > c.limit ? t('receive.limit') : t('ledger.room'), money(room == null || room < 0 || c.balance > c.limit ? c.limit : room),
        c.balance > c.limit ? h('span', { class: 'warn' }, t('receive.over', { amount: money(c.balance - c.limit) })) : `${t('receive.limit')} ${money(c.limit)}`)),
  ]
}
const box = (name, value, note, cls) => h('div', { class: 'sum' }, h('span', { class: 'name' }, name), h('strong', { class: cls }, value), note && h('span', { class: 'sub' }, note))

function unpaid(open) {
  if (!open.length) return h('section', { class: 'card quietly' }, h('p', {}, svg('check'), t('receive.none')))
  const name = (o) => o.kind === 'sale' ? o.number : t(o.kind === 'opening' ? 'ledger.opening' : 'ledger.lone_refund')
  return h('section', { class: 'card', id: 'ledger-open' }, h('header', {}, h('h2', {}, t('ledger.open'))),
    h('table', { class: 'list cards stay' },
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('ledger.date')), h('th', { scope: 'col' }, t('ledger.due')), h('th', { scope: 'col' }, t('ledger.late')), h('th', { scope: 'col', class: 'num' }, t('ledger.left')), h('td'))),
      h('tbody', {}, open.map((o) => h('tr', { 'data-id': `unpaid-${o.sale_id ?? o.kind}-${o.date}`, 'data-open': o.sale_id != null, onclick: o.sale_id != null && ((e) => { if (!e.target.closest('[data-apart]')) openSale(o.sale_id) }) },
        h('td', { class: 'head' }, o.sale_id != null ? h('button', { class: 'link', type: 'button', 'data-key': 'unpaid-' + o.sale_id, 'aria-label': `${dayText(o.date)} ${name(o)}` }, dayText(o.date)) : dayText(o.date), ' ', h('span', { class: 'sub' }, name(o))),
        h('td', { 'data-label': t('ledger.due') }, dayText(o.due)),
        h('td', { 'data-label': t('ledger.late') }, o.overdue_days > 0 ? h('b', { class: 'warn' }, t('paid.late', { n: o.overdue_days })) : '-'),
        h('td', { class: 'num', 'data-label': t('ledger.left') }, h('span', {}, h('b', {}, money(o.left)), o.left !== o.total && h('span', { class: 'sub of' }, `/ ${money(o.total)}`))),
        h('td', { class: 'num' }, o.sale_id != null && btn(t('sale.pay'), () => openPayment({ customer_id: at.id, sale_id: o.sale_id, amount: o.left }), 'small', { 'data-apart': true, 'data-key': 'unpaid-pay-' + o.sale_id, 'aria-label': `${t('sale.pay')}: ${name(o)}` })))))))
}

function drawBar() {
  const set = (more) => { Object.assign(at, more); still(drawBar); look() }
  // A period that is being typed is asked for when both days are there.
  const typed = (key) => (v) => { at[key] = v; if (at.from && at.to) look() }
  frame.bar.replaceChildren(h('h2', {}, t('ledger.title')),
    select(at.period, SPANS.map((p) => [p, t('period.' + p)]), (v) => set({ period: v, ...(v === 'custom' && !at.from && spanOf('three_months')) }), { id: 'ledger-period', class: 'fit', 'aria-label': `${t('ledger.title')}: ${t('sales.period')}` }),
    ...(at.period === 'custom' ? [h('span', { class: 'days' }, dateBox(at.from, { id: 'ledger-from', 'aria-label': t('period.from'), typed: typed('from') }), h('span', { 'aria-hidden': 'true' }, '~'), dateBox(at.to, { id: 'ledger-to', 'aria-label': t('period.to'), typed: typed('to') }))] : []),
    h('span', { class: 'gap' }),
    btn([svg('download'), t('ledger.file')], once(async () => saveMade(await call('ledger.file', askOf()), t('sale.print_hint'))), 'small', { id: 'ledger-file' }),
    btn(t('act.export'), once(async () => saveMade(await call('export', { what: 'ledger', ...askOf() }))), 'small', { id: 'ledger-export' }))
}

/** The sum in words of money: what there was, what was sold, what came in, what is left. */
function story(g) {
  // The opening balance is a row of its own and not a sale.
  const opening = g.rows.filter((r) => r.kind === 'opening').reduce((n, r) => n + r.balance, 0)
  const sold = g.end - g.carry - opening + g.paid
  const part = (sign, name, n) => [sign && h('span', { class: 'op', 'aria-hidden': 'true' }, sign), h('span', { class: 'term' }, h('span', { class: 'sub' }, name), h('b', {}, money(n)))]
  if (!g.rows.length && !g.carry) return [h('p', { class: 'empty' }, t('ledger.empty'))]
  return [
    h('p', { class: 'flow', id: 'ledger-flow' }, askOf().from ? part('', t('ledger.carry'), g.carry) : opening ? part('', openingName(opening), opening) : null,
      askOf().from && opening ? part('+', openingName(opening), opening) : null,
      part(askOf().from || opening ? '+' : '', t('ledger.sale'), sold), part('−', t('ledger.payment'), g.paid), part('=', t('ledger.balance'), g.end)),
    h('table', { class: 'list cards stay', id: 'ledger-rows' },
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('ledger.date')), h('th', { scope: 'col' }, t('ledger.what')), ['sale', 'payment', 'balance'].map((k) => h('th', { scope: 'col', class: 'num' }, t('ledger.' + k))))),
      h('tbody', {}, askOf().from && h('tr', {}, h('td', { class: 'none' }), h('td', { class: 'head' }, t('ledger.carry')), h('td', { class: 'none' }), h('td', { class: 'none' }), money$('balance', g.carry)), g.rows.map(line)),
      h('tfoot', {}, h('tr', {}, h('td', { class: 'none' }), h('td', { class: 'head' }, t('ledger.sum')), money$('sale', g.sale), money$('payment', g.paid), money$('balance', g.end)))),
  ]
}
const openingName = (n) => t(n < 0 ? 'ledger.opening_prepaid' : 'ledger.opening')
const money$ = (key, n) => h('td', { class: 'num', 'data-label': t('ledger.' + key) }, money(n))
function line(r) {
  const sold = r.kind === 'sale' || r.kind === 'return', paid = ['payment', 'refund', 'adjust'].includes(r.kind)
  const go = sold ? () => openSale(r.id) : paid ? () => openPayment({ id: r.id }) : null
  const kind = r.kind === 'opening' ? openingName(r.balance) : t('ledger.' + r.kind)
  const what = [r.title && (r.more > 0 ? t('sales.and_more', { name: r.title, n: r.more }) : r.title), r.kind === 'payment' && r.method && t('method.' + r.method)].filter(Boolean).join(' · ')
  return h('tr', { 'data-id': `${r.kind}-${r.id}`, 'data-open': !!go, onclick: go && (() => go()), class: paid ? 'came' : '' },
    h('td', { 'data-label': t('ledger.date'), class: 'day' }, dayText(r.date)),
    h('td', { class: 'head' }, go ? h('button', { class: 'link', type: 'button', 'data-key': `line-${r.kind}-${r.id}` }, kind) : kind, what && h('span', { class: 'plain' }, ' ' + what), r.memo && h('span', { class: 'sub memo' }, r.memo)),
    r.sale || sold ? money$('sale', r.sale) : h('td', { class: 'none' }),
    r.paid || paid ? money$('payment', r.paid) : h('td', { class: 'none' }),
    money$('balance', r.balance))
}
return { draw, open, read, fill }
})()

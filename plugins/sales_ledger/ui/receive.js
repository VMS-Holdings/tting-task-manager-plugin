// The receivables tab: who owes how much and how late, and the texts that ask for it.
const receiveView = (() => {
/** So many rows before "more": the ones that are late come first anyway. */
const PAGE = 30
const v = { customer: null, words: '', zero: false, page: PAGE, tone: null, folded: false }
let frame = null

function enter({ customer_id = null } = {}) {
  v.customer = customer_id
  if (customer_id) ledgerView.open(customer_id)
}
/** Only one customer's ledger is read beside the state. */
const read = async (s) => v.customer && s.customers.some((c) => c.id === v.customer) ? ledgerView.read(s) : () => {}
const fill = () => { if (v.customer) ledgerView.fill() }

function draw() {
  const place = byId('view-receive')
  if (v.customer && !customerOf(v.customer)) { v.customer = null; sayGone('gone.customer') }
  if (v.customer) return ledgerView.draw(place)
  // What is typed in stays the same element, or a letter being composed is lost.
  if (frame?.lang !== lang) frame = build()
  if (!place.contains(frame.el)) place.replaceChildren(frame.el)
  drawSums()
  drawChase()
  drawTable()
}
function build() {
  const f = { lang, sums: h('div', { class: 'sums four' }), table: h('div'), chase: h('section', { class: 'card', id: 'chase-card' }), chaseHead: h('div'), chaseRows: h('ol', { class: 'texts', id: 'chase' }) }
  f.search = h('input', { type: 'search', id: 'receive-search', class: 'search', autocomplete: 'off', placeholder: t('receive.search'), 'aria-label': t('receive.search'), value: v.words, oninput: (e) => { v.words = e.target.value; v.page = PAGE; drawTable() } })
  f.chase.append(f.chaseHead, f.chaseRows)
  f.bar = h('header', {}, h('h2', {}, t('receive.title')), h('div', { class: 'bar' }, f.search,
    btn(t('act.export'), once(async () => saveMade(await call('export', { what: 'receivables', text: v.words }))), '', { id: 'receive-export' }), btn(t('pay.new'), () => openPayment(), 'accent', { id: 'pay-new' })))
  f.list = h('section', { class: 'card', id: 'owed' }, f.bar, f.table)
  f.el = h('div', {}, f.sums, f.chase, f.list)
  return f
}

function drawSums() {
  const p = S.top, box = (name, value, note, cls) => h('div', { class: 'sum' }, h('span', { class: 'name' }, name), h('strong', { class: cls }, value), note && h('span', { class: 'sub' }, note))
  frame.sums.replaceChildren(
    box(t('top.receivable'), money(p.receivable)),
    box(t('top.overdue'), money(p.overdue), p.overdue > 0 ? t('top.places', { n: p.overdue_customers }) : t('top.none_overdue'), p.overdue > 0 && 'warn'),
    box(t('top.prepaid'), money(p.prepaid)),
    box(t('top.paid'), money(p.paid), p.adjusted !== 0 && t('receive.adjusted', { amount: money(p.adjusted) })))
}

// ---------- the table ----------
function drawTable() {
  const used = S.customers.filter((c) => c.deals > 0 || c.balance !== 0)
  frame.bar.querySelector('.search').hidden = !used.length
  if (!used.length) return frame.table.replaceChildren(h('div', { class: 'empty' }, h('p', {}, t('receive.empty')),
    h('div', { class: 'acts' }, btn(t('sales.new'), () => openSaleForm({}), 'accent', { id: 'receive-sale' }), S.empty && btn(t('sample.load'), loadSample, '', { id: 'receive-sample' }))))
  const found = used.filter((c) => fits(c.name, v.words)).sort((a, b) => b.overdue - a.overdue || b.balance - a.balance)
  const some = found.filter((c) => c.balance !== 0 || c.overdue > 0), zero = found.filter((c) => c.balance === 0 && !(c.overdue > 0) && !c.hidden)
  const looking = v.words.trim() !== '', open = v.zero || looking
  frame.table.replaceChildren(...[
    looking && !found.length && h('p', { class: 'empty' }, t('receive.no_match')),
    !looking && !some.length && h('p', { class: 'empty' }, t('receive.none')),
    some.length > 0 && table(some.slice(0, v.page)),
    some.length > v.page && h('p', { class: 'morerow' }, btn(t('act.more'), () => { v.page += PAGE; still(drawTable) }, 'small', { id: 'receive-more' })),
    zero.length > 0 && (looking ? table(zero, some.length > 0) : h('button', { class: 'unfold', type: 'button', id: 'receive-zero', 'aria-expanded': String(open), onclick: () => { v.zero = !v.zero; still(drawTable) } }, svg('open', 14), t('receive.zero', { n: zero.length }))),
    zero.length > 0 && !looking && open && table(zero, true),
  ].filter(Boolean))
}
const COLS = [['customer'], ['overdue', 'num'], ['days', 'num'], ['balance', 'num'], ['last_paid', 'num'], ['limit', 'num']]
function table(rows, bare = false) {
  return h('table', { class: 'list cards paired owed' },
    h('thead', { class: bare && 'unseen' }, h('tr', {}, COLS.map(([k, cls]) => h('th', { scope: 'col', class: cls }, t('receive.' + k))))),
    h('tbody', {}, rows.map((c) => h('tr', { 'data-id': c.id, 'data-open': true, onclick: () => goTab('receive', { customer_id: c.id }) },
      h('td', { class: 'head' }, h('button', { class: 'link', type: 'button', id: 'owed-' + c.id }, c.name)),
      cell('overdue', c.overdue > 0 ? h('b', { class: 'warn' }, money(c.overdue)) : null),
      cell('days', c.overdue > 0 ? h('span', { class: 'warn' }, t('receive.late', { n: c.overdue_days })) : null),
      cell('balance', c.balance < 0 ? h('span', {}, h('span', { class: 'sub' }, t('receive.prepaid') + ' '), money(-c.balance)) : money(c.balance)),
      cell('last_paid', c.last_paid ? h('span', {}, money(c.last_paid.amount), h('span', { class: 'sub of' }, dayText(c.last_paid.date))) : null),
      cell('limit', c.limit == null ? null : h('span', {}, money(c.limit), c.balance > c.limit && h('span', { class: 'sub of warn' }, t('receive.over', { amount: money(c.balance - c.limit) }))))))))
}
const cell = (key, inside) => h('td', { class: 'num' + (inside ? '' : ' none'), 'data-label': t('receive.' + key) }, inside || '-')

// ---------- what to write to them ----------
/** Texts typed here that the server may not have yet, by customer. */
const typed = new Map()
let shown = ''
const rowsOf = () => S.chase?.rows ?? []

function drawChase() {
  const c = S.chase, none = !S.top.overdue_customers, busy = !!c?.writing, has = !none && !busy && rowsOf().length > 0
  frame.chase.hidden = !S.customers.some((x) => x.deals > 0)
  const tone = v.tone ?? c?.tone ?? 'soft'
  const again = c && !c.writing && rowsOf().length > 0
  frame.chaseHead.replaceChildren(...[
    h('header', {}, has ? h('h2', {}, h('button', { class: 'unfold', type: 'button', id: 'chase-fold', 'aria-expanded': String(!v.folded), 'aria-controls': 'chase', onclick: () => { v.folded = !v.folded; still(drawChase) } }, svg('open', 14), t('chase.title'))) : h('h2', {}, t('chase.title')),
      !none && h('div', { class: 'bar' },
        h('span', { id: 'chase-tone' }, tabset(t('chase.tone'), tone, [['soft', t('chase.soft')], ['firm', t('chase.firm')]], (x) => { v.tone = x; still(drawChase) }, (x) => 'chase-tone-' + x)),
        btn([busy && spin(), t(again ? 'chase.again' : 'chase.write')], write, has ? '' : 'accent', { id: 'chase-write', disabled: busy }))),
    h('p', { class: 'hint' }, none ? t('chase.none') : inRow(t('chase.hint'), t('read.to_ai'))),
    busy && h('p', { class: 'wait', role: 'status' }, spin(), t('chase.writing')),
    has && c.stale && h('p', { class: 'note' }, h('span', {}, svg('alert', 14), ' ', t('chase.stale'))),
    has && c.by === 'rules' && h('p', { class: 'note' }, h('span', {}, svg('alert', 14), ' ', t('chase.rules'))),
  ].filter(Boolean))
  const list = frame.chaseRows, sign = JSON.stringify([c?.at, c?.tone, rowsOf().map((r) => r.customer_id)])
  // What is typed while new texts are written is kept by the server too. Only who is not asked any more takes it along.
  if (!busy) for (const id of typed.keys()) if (!rowsOf().some((r) => r.customer_id === id)) typed.delete(id)
  // The same texts stay the same boxes: one of them may be typed in right now.
  if (has && sign !== shown) { shown = sign; list.replaceChildren(...rowsOf().map(rowOf)) }
  if (!has) { shown = ''; list.replaceChildren() }
  if (has) for (const r of rowsOf()) {
    const box = byId('chase-text-' + r.customer_id)
    if (box && box !== TYPED.field && !typed.has(r.customer_id) && box.value !== r.text) box.value = r.text
  }
  list.hidden = !has || v.folded
  requestAnimationFrame(() => list.querySelectorAll('textarea').forEach(grow))
}
const grow = (el) => { if (!el.offsetParent) return; el.style.height = 'auto'; el.style.height = `${el.scrollHeight + 2}px` }
addEventListener('resize', () => frame?.chaseRows.querySelectorAll('textarea').forEach(grow))

function rowOf(r) {
  let timer
  const keep = async () => {
    clearTimeout(timer)
    if (!typed.has(r.customer_id)) return
    const text = typed.get(r.customer_id)
    try {
      await call('chase.edit', { customer_id: r.customer_id, text })
      const mine = rowsOf().find((x) => x.customer_id === r.customer_id)
      // Until the state is read again it still has the text of before.
      if (mine) { mine.text = text; mine.edited = true }
      if (typed.get(r.customer_id) === text) { typed.delete(r.customer_id); TYPED.saved(box, text) }
    } catch (e) { sayError(e) }
  }
  const box = h('textarea', { id: 'chase-text-' + r.customer_id, rows: 2, 'aria-label': t('chase.text', { name: r.name }), value: typed.get(r.customer_id) ?? r.text, onblur: keep,
    oninput: () => { grow(box); typed.set(r.customer_id, box.value); clearTimeout(timer); timer = setTimeout(keep, 600) } })
  return h('li', { 'data-id': r.customer_id },
    h('div', { class: 'about' }, h('button', { class: 'link', type: 'button', 'data-key': 'chase-who-' + r.customer_id, onclick: () => goTab('receive', { customer_id: r.customer_id }) }, r.name),
      h('span', { class: 'warn' }, t('chase.late', { amount: money(r.overdue), n: r.days })), r.fixed && h('span', { class: 'tag' }, t('chase.fixed'))),
    r.reason && h('p', { class: 'why' }, r.reason),
    h('div', { class: 'letter' }, box, btn([svg('copy', 14), t('act.copy')], () => copyText(box.value), 'small', { 'data-key': 'chase-copy-' + r.customer_id, 'aria-label': `${t('act.copy')}: ${r.name}` })))
}
const write = once(async () => {
  if ((typed.size || S.chase?.edited || rowsOf().some((r) => r.edited)) && !await confirmAsk(t('chase.again_title'), t('chase.again_body'), t('chase.again'), true)) return
  v.folded = false
  typed.clear()
  await run(() => call('chase.write', { tone: v.tone ?? S.chase?.tone ?? 'soft' }))
})
return { draw, enter, read, fill, customer: () => v.customer }
})()

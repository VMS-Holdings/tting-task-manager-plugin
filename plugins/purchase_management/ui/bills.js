// Bills of vendors: the list, one bill, what was paid for it, and putting its lines beside the lines of the orders.
const BILLS = { q: '', tile: null, states: [], unpaid: false, pages: 1, side: 'log' }
const billFilter = () => ({ q: BILLS.q, tile: BILLS.tile, states: BILLS.states, unpaid: BILLS.unpaid })
const billName = (b) => b.number || t(b.kind === 'refund' ? 'bills.refund_draft' : 'bills.draft')
const setBills = (more) => { Object.assign(BILLS, more, { pages: 1 }); reload() }

function billDue(b) {
  if (!b.due) return h('span', { class: 'dim' }, '-')
  if (b.state !== 'posted' || b.pay === 'paid') return fmt.day(b.due)
  return h('span', { class: b.days_late > 0 ? 'bad' : b.days_late === 0 ? 'warn' : '' }, dueWords(b.due, b.days_late > 0))
}
const moneyCell = (n) => h('td', { class: 'num' + (n < 0 ? ' neg' : '') }, fmt.money(n))
const refundMark = (b) => (b.kind === 'refund' ? pill('none', t('bills.refund')) : null)

function billsList({ list: d }) {
  if (!d.n) {
    if (BILLS.q || BILLS.tile || BILLS.states.length || BILLS.unpaid) return emptyState(t('nothing_found'), '', [btn(t('bills.clear_filter'), () => setBills({ q: '', tile: null, states: [], unpaid: false }))])
    return emptyState(t('bills.empty'), t('bills.empty_body'), [btn(t('bills.empty_read'), () => openRead({ kind: 'bill' }), 'fill'), btn(t('bills.new'), () => go('bills/new')), S.empty && btn(t('sample.load'), (e) => loadSample(e.currentTarget), '', { id: 'load-sample' })], truck())
  }
  const open = (b) => () => go(`bills/${b.id}`)
  if (narrow()) return [h('div', { class: 'board' }, d.rows.map((b) => h('button', { class: 'item', type: 'button', 'data-id': b.id, onclick: open(b) },
    h('span', {}, h('b', { class: 'clip' }, b.vendor), h('b', { class: b.total < 0 ? 'neg' : '' }, fmt.money(b.state === 'posted' ? b.left : b.total))),
    h('span', {}, h('span', { class: 'hint clip' }, billName(b), ' · ', billDue(b)), billPill(b))))),
  h('div', { class: 'item still total-row' }, h('span', {}, h('b', {}, t('bills.n', { n: d.n })), h('b', {}, `${t('bills.left')} ${fmt.money(d.left)}`))), readOn(BILLS, d.rows.length, d.n)]
  return [h('div', { class: 'box' }, h('table', { class: 'tbl' },
    h('thead', {}, h('tr', {}, h('th', {}, t('fields.number')), h('th', {}, t('fields.vendor')), h('th', {}, t('fields.day')), h('th', {}, t('fields.due')), h('th', { class: 'roomy' }, t('fields.bill_ref')), h('th', { class: 'num roomy' }, t('fields.net')), h('th', { class: 'num' }, t('fields.total')), h('th', { class: 'num' }, t('bills.left')), h('th', {}, t('fields.state')))),
    h('tbody', {}, d.rows.map((b) => h('tr', { class: 'opens', 'data-id': b.id, onclick: open(b) },
      h('td', {}, h('button', { class: 'open' + (b.number ? '' : ' soft'), type: 'button', onclick: (e) => { e.stopPropagation(); open(b)() } }, billName(b)), b.number && b.kind === 'refund' && h('span', { class: 'sub' }, t('bills.refund'))),
      h('td', { class: 'name' }, h('span', { class: 'two' }, b.vendor)), h('td', { class: 'when' }, b.day ? fmt.day(b.day) : h('span', { class: 'dim' }, '-')), h('td', { class: 'when' }, billDue(b)), h('td', { class: 'name roomy' }, h('span', { class: 'two' }, b.vendor_ref)),
      h('td', { class: 'num roomy' + (b.net < 0 ? ' neg' : '') }, fmt.money(b.net)), moneyCell(b.total), moneyCell(b.left), h('td', {}, billPill(b), ' ', sampleMark(b))))),
    h('tfoot', {}, h('tr', {}, h('td', { colspan: 4 }, t('bills.n', { n: d.n })), h('td', { class: 'roomy' }), h('td', { class: 'num roomy' }, fmt.money(d.net)), h('td', { class: 'num' }, fmt.money(d.sum)), h('td', { class: 'num' }, fmt.money(d.left)), h('td', {}))))), readOn(BILLS, d.rows.length, d.n)]
}
function billTile(key, look, icon, x) {
  return h('button', { class: `tile ${look}${x.n ? '' : ' zero'}`, type: 'button', id: `bill-tile-${key}`, 'aria-pressed': BILLS.tile === key, onclick: () => setBills({ tile: BILLS.tile === key ? null : key }) },
    h('b', {}, svg(icon), comma(x.n)), h('span', { class: 'name clip' }, t(`bills.tile_${key}`)), h('span', { class: 'mine clip' }, fmt.money(x.sum)))
}
SCREENS.bills = {
  async read() {
    const [sums, list] = await Promise.all([call('bills.summary'), readPages('bills.list', billFilter(), BILLS.pages)])
    return { sums, list }
  },
  draw(d) {
    const flip = (state) => () => setBills({ states: BILLS.states.includes(state) ? BILLS.states.filter((s) => s !== state) : [...BILLS.states, state] })
    const chips = [...BILLS.states.map((s) => [t(`bill_state.${s}`), flip(s)]), BILLS.unpaid && [t('bills.unpaid'), () => setBills({ unpaid: false })]].filter(Boolean)
    const filter = (e) => menu(e.currentTarget, [...['draft', 'posted', 'cancelled'].map((s) => ({ text: t(`bill_state.${s}`), on: BILLS.states.includes(s), run: flip(s) })), { text: t('bills.unpaid'), on: BILLS.unpaid, run: () => setBills({ unpaid: !BILLS.unpaid }) }])
    return [
      h('div', { class: 'bar' }, btn(t('bills.new'), () => go('bills/new'), 'fill', { id: 'new-bill' }), searchField('bills-search', t('bills.search'), BILLS, 'bills-list', billsList),
        btn([t('bills.filter'), svg('down')], filter, '', { id: 'bills-filter', 'aria-haspopup': 'menu' }), chips.map(([text, off]) => h('span', { class: 'chip' }, text, icoBtn('x', t('bills.drop_filter', { name: text }), off))),
        h('span', { class: 'gap' }), btn(t('bills.read'), () => openRead({ kind: 'bill' })), (d.list.n > 0 || BILLS.q) && btn(t('bills.xlsx'), (e) => saveFiles({ what: 'bills_xlsx', ...billFilter() }, e.currentTarget), '', { id: 'bills-xlsx' })),
      h('div', { class: 'tiles' }, billTile('late', 'late', 'alert', d.sums.late), billTile('today', 'wait', 'clock', d.sums.today), billTile('week', 'go', 'calendar', d.sums.week), billTile('draft', '', 'file', d.sums.draft)),
      h('div', { id: 'bills-list' }, billsList(d)),
    ]
  },
}

// ---------- one bill ----------
const METHODS = ['transfer', 'card', 'cash', 'offset', 'other']
/** `x`: a payment to correct, else a new one with all that is left. */
function payDialog(b, x = null) {
  const sign = b.total < 0 ? -1 : 1
  const most = (b.left + (x ? x.amount * sign : 0)) * sign
  const why = h('p', { class: 'why', role: 'alert' }), rest = h('p', { class: 'total', 'aria-live': 'polite' })
  const amount = h('input', { class: 'num', type: 'text', inputmode: 'decimal', id: 'pay-amount', autocomplete: 'off', value: fmt.amount(x ? x.amount : most), oninput: () => tell(), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); byId('dialog-ok').click() } } })
  const day = h('input', { type: 'date', id: 'pay-day', value: x?.day ?? S.today })
  const method = h('select', { id: 'pay-method', 'aria-label': t('bills.pay_method') }, METHODS.map((m) => h('option', { value: m, selected: m === (x?.method ?? 'transfer') }, t(`method.${m}`))))
  const note = h('input', { type: 'text', id: 'pay-note', maxlength: 300, value: x?.note ?? '' })
  const read = () => KINDS.amount.read(amount.value)
  const wrong = () => { const n = read(); return Number.isNaN(n) ? t('error.number') : !n || n < 0 ? t('bills.pay_some') : n > most ? t('bills.pay_most', { most: fmt.money(most) }) : '' }
  const tell = () => { const n = read(); why.textContent = ''; amount.removeAttribute('aria-invalid'); rest.replaceChildren(t('bills.pay_rest'), h('b', {}, n > most ? '-' : fmt.money(most - (n || 0)))) }
  tell()
  const send = (e) => {
    const no = wrong() || (!day.value && t('bills.pay_day'))
    if (no) { why.textContent = no; if (wrong()) amount.setAttribute('aria-invalid', 'true'); return (wrong() ? amount : day).focus() }
    run(async () => {
      const args = { amount: read(), day: day.value, method: method.value, note: note.value.trim() }
      const { bill, undo } = x ? await call('payments.set', { id: x.id, ...args }) : await call('payments.add', { bill_id: b.id, rev: b.rev, ...args })
      closeOver?.()
      say(bill.left ? t('bills.paid_part', { left: fmt.money(bill.left) }) : t('bills.paid_all'), { undo })
    }, e.currentTarget)
  }
  const drop = (e) => run(async () => { const { undo } = await call('payments.delete', { id: x.id }); closeOver?.(); say(t('bills.pay_deleted'), { undo }) }, e.currentTarget)
  const start = [amount.value, note.value, day.value, method.value].join('\n')
  dialog({
    title: t(sign < 0 ? 'bills.pay_refund' : 'bills.pay'), asks: () => [amount.value, note.value, day.value, method.value].join('\n') !== start,
    body: [h('div', { class: 'cols' }, labelled(t('bills.pay_amount'), amount), labelled(t('bills.pay_when'), day), labelled(t('bills.pay_method'), method), labelled(t('bills.memo'), note)), rest, why, h('p', { class: 'hint' }, t('bills.pay_only_record'))],
    foot: [btn(t(x ? 'save' : 'bills.pay'), send, 'fill', { id: 'dialog-ok' }), x && btn(t('delete'), drop, 'danger', { id: 'pay-delete' }), h('span', { class: 'gap' }), btn(t('cancel'), () => byId('dialog-close').click(), 'quiet')],
    onclose: () => byId('bill-pay')?.focus(),
  })
  amount.select()
}
async function postBill(b, button) {
  const at = docSaver('bill', b, 'bills.set', b.id, 'day', b.day)
  await run(async () => {
    const rev = await seenRev('bill', b)
    if (rev == null) return
    const ask = (force) => call('bills.post', { id: b.id, rev, force })
    let answer
    try {
      answer = await ask(false)
      if (answer.twin) {
        if (!await confirmAsk(t('bills.twin_title'), t('bills.twin_body', { number: answer.twin.number || t('bills.draft') }), t('bills.twin_ok'))) return
        answer = await ask(true)
      }
    } catch (e) {
      if (!/error\.no_day/.test(String(e.message))) throw e
      noteAt(at, { why: t('bills.day_needed') })
      return byId('bill-day')?.focus()
    }
    say(t('bills.posted', { number: answer.bill.number, due: fmt.day(answer.bill.due) }), { undo: answer.undo })
  }, button)
}
/** What differs from the order, line by line. */
function lineWarnings(l) {
  return [l.note.includes('price') && t('bills.price_differs', { order: fmt.moneyPrice(l.order_price), bill: fmt.moneyPrice(l.price) }), l.note.includes('over') && t('bills.over', { most: fmt.many(l.to_bill, l.unit) })]
    .filter(Boolean).map((text) => h('span', { class: 'caution' }, svg('alert', 14), text))
}
const wait = (text) => h('span', { class: 'caution' }, svg('alert', 14), text)

function billSums(b, draft) {
  const taxes = b.taxes.filter((x) => x.tax || x.rate).map((x) => {
    const plain = docSaver('bill', b, 'bills.set', b.id, 'tax_own', x.tax)
    const setTax = (tax, force, was = x.tax) => call('bills.set', { id: b.id, field: 'tax_own', value: { rate: x.rate, tax }, was, force })
    const at = { ...plain, key: `${plain.key}:${x.rate}`, save: setTax }
    return [h('dt', {}, t('bills.tax_of', { rate: fmt.rate(x.rate) })), h('dd', {}, draft ? cell(at, 'amount', t('bills.tax_of', { rate: fmt.rate(x.rate) }), { class: 'num cell' }) : fmt.money(x.tax), noteOf(at, 'amount')),
      x.tax !== x.counted && h('dd', { class: 'wide' }, h('span', { class: 'hint' }, t('bills.tax_counted', { tax: fmt.money(x.counted) }), ' ', draft && link(t('bills.tax_back'), () => run(async () => { await setTax(null) }))))]
  })
  return h('dl', { class: 'sum' }, h('dt', {}, t('fields.net')), h('dd', {}, fmt.money(b.net)), taxes, h('dt', { class: 'all' }, t('fields.total')), h('dd', { class: 'all' }, fmt.money(b.total)),
    b.read_total != null && b.read_total !== b.total && h('dd', { class: 'wide' }, wait(t('bills.read_total_differs', { total: fmt.money(b.read_total) }))),
    b.payments.map((p) => [h('dt', {}, h('button', { class: 'link', type: 'button', 'data-id': `p${p.id}`, title: p.note, 'aria-label': t('bills.pay_edit', { day: fmt.day(p.day) }), onclick: () => payDialog(b, p) }, `${fmt.day(p.day)} · ${t(`method.${p.method}`)}`)), h('dd', {}, fmt.money(b.total < 0 ? p.amount : -p.amount))]),
    b.state === 'posted' && [h('dt', { class: 'all' }, t('bills.left')), h('dd', { class: 'all' }, fmt.money(b.left))])
}
function billLines(b, draft) {
  const off = S.view.discount || b.lines.some((l) => l.discount)
  const rows = b.lines.map((l) => {
    const at = (field) => docSaver('bill', b, 'bills.line_set', l.id, field, l[field])
    const f = (field, kind, label, more = {}) => { const a = at(field); return draft ? [cell(a, kind, `${l.name} ${label}`, { class: `cell${kind === 'text' ? '' : ' num'}`, ...more }), noteOf(a, kind)] : null }
    const qty = draft ? h('span', { class: 'pair end' }, downOnEnter(cell(at('qty'), 'qty', `${l.name} ${t('fields.qty')}`, { class: 'cell num' }), 'qty'), h('span', { class: 'unit' }, l.unit)) : fmt.many(l.qty, l.unit)
    return {
      l, name: [f('name', 'text', t('fields.name')) ?? h('span', { class: 'two' }, l.name), h('span', { class: 'under-name' }, l.code && h('span', { class: 'hint' }, l.code), l.order && link(l.order.number, () => go(`orders/${l.order.id}`), { class: 'link hint' })), lineWarnings(l)],
      qty: [qty, noteOf(at('qty'), 'qty')], price: f('price', 'price', t('fields.price')) ?? fmt.price(l.price), discount: f('discount', 'rate', t('fields.discount')) ?? fmt.rate(l.discount), tax: f('tax', 'rate', t('fields.tax')) ?? fmt.rate(l.tax), amount: fmt.amount(l.amount),
      drop: draft && icoBtn('trash', t('bills.line_delete', { name: l.name }), () => run(async () => { const { undo } = await call('bills.line_delete', { id: l.id }); say(t('bills.line_deleted', { name: l.name }), { undo }) })),
    }
  })
  if (narrow()) return h('div', { class: 'board' }, rows.map((r) => h('div', { class: 'item still', 'data-id': r.l.id }, h('div', { class: 'line-head' }, h('div', {}, r.name), r.drop),
    h('div', { class: 'cols three' }, [['qty', r.qty], ['price', r.price], ['tax', r.tax], off && ['discount', r.discount]].filter(Boolean).map(([k, x]) => h('div', { class: 'field' }, h('span', {}, t(`fields.${k}`)), h('div', {}, x)))), h('span', {}, h('span', { class: 'hint' }, t('bills.amount')), h('b', {}, r.amount)))))
  return h('table', { class: 'lines bill-lines' }, h('thead', {}, h('tr', {}, h('th', {}, t('fields.item_id')), h('th', { class: 'num', style: 'width:104px' }, t('fields.qty')), h('th', { class: 'num', style: 'width:88px' }, t('fields.price')), off && h('th', { class: 'num', style: 'width:58px' }, t('fields.discount')), h('th', { class: 'num', style: 'width:72px' }, t('fields.tax')), h('th', { class: 'num', style: 'width:92px' }, t('bills.amount')), draft && h('th', { style: 'width:36px' }))),
    h('tbody', {}, rows.map((r) => h('tr', { 'data-id': r.l.id }, h('td', {}, r.name), h('td', { class: 'num' }, r.qty), h('td', { class: 'num' }, r.price), off && h('td', { class: 'num' }, r.discount), h('td', { class: 'num' }, r.tax), h('td', { class: 'num' }, r.amount), draft && h('td', {}, r.drop)))))
}
function newBill() {
  const make = (vendor_id) => run(async () => { const { bill } = await call('bills.create', { vendor_id, day: S.today, lines: [] }); go(`bills/${bill.id}`) })
  setTimeout(() => { if (!byId('page').contains(document.activeElement)) byId('bill-new-vendor')?.focus() })
  return [h('div', { class: 'bar' }, btn([svg('left'), t('tabs.bills')], () => go('bills'), 'quiet small', { id: 'back' })),
    h('section', { class: 'paper narrow-paper' }, h('div', { class: 'title' }, h('h1', {}, t('bills.new'))),
      kv(t('fields.vendor'), finder({ id: 'bill-new-vendor', label: t('fields.vendor'), placeholder: t('bills.vendor_find'), find: findVendors, text: (v) => [v.name, v.tax_id], choose: (v) => make(v.id), make: (name) => vendorDialog(name, (v) => make(v.id)), makeKey: 'bills.vendor_make' })),
      h('p', { class: 'hint', style: 'margin-top:12px' }, t('bills.new_hint')), h('p', {}, link(t('bills.empty_read'), () => openRead({ kind: 'bill' })))) ]
}
SCREENS['bills.one'] = {
  read: async (id) => (id === 'new' ? null : (await call('bills.get', { id })).bill),
  draw(b) {
    if (!b) return newBill()
    const draft = b.state === 'draft', posted = b.state === 'posted', paid = posted && b.pay === 'paid'
    const at = (field) => docSaver('bill', b, 'bills.set', b.id, field, b[field])
    const [ref, day, due, terms, memo] = ['vendor_ref', 'day', 'due', 'terms', 'note'].map(at)
    const act = (method, text) => async (e) => run(async () => { const answer = await call(method, { id: b.id }); say(text, { undo: answer.undo }) }, e?.currentTarget)
    const drop = async () => { if (await confirmAsk(t('bills.delete_title', { number: billName(b) }), t('bills.delete_body'), t('delete'), true)) run(async () => { await call('bills.delete', { id: b.id }); go('bills'); say(t('bills.deleted')) }) }
    const why = (key) => (key ? t(key) : null)
    const more = [!draft && b.state !== 'cancelled' && { text: t('bills.reopen'), icon: 'undo', id: 'bill-reopen', why: why(b.can.reopen), run: act('bills.reopen', t('bills.reopened')) },
      b.state !== 'cancelled' && { text: t('bills.cancel'), icon: 'x', id: 'bill-cancel', why: why(b.can.cancel), run: act('bills.cancel', t('bills.cancelled')) }, { text: t('delete'), icon: 'trash', id: 'bill-delete', danger: true, why: why(b.can.delete), run: drop }]
    const farDay = b.day && draft && (b.day > S.today ? t('bills.day_ahead') : daysTo(b.day) < -365 ? t('bills.day_old') : null)
    const note = h('textarea', { id: 'bill-note', rows: 2, maxlength: 2000, placeholder: t('bills.memo'), 'aria-label': t('bills.memo'), onchange: (e) => saveAt(memo, e.target.value, false, e.target) })
    note.value = U.notes.get(memo.key)?.typed ?? b.note
    const addLine = (args) => run(async () => { await call('bills.line_add', { bill_id: b.id, ...args }) }).then(() => { const f = [...document.querySelectorAll('[data-qty]')].at(-1); f?.focus(); f?.select() })
    const vendorField = () => finder({ id: 'bill-vendor', label: t('fields.vendor'), value: b.vendor, find: findVendors, text: (v) => [v.name, v.tax_id], choose: (v) => saveAt(at('vendor_id'), v.id), make: (name) => vendorDialog(name, (v) => saveAt(at('vendor_id'), v.id)), makeKey: 'bills.vendor_make' })
    return [
      h('div', { class: 'bar' }, btn([svg('left'), t('tabs.bills')], () => go('bills'), 'quiet small', { id: 'back' }),
        draft && btn(t('bills.post'), (e) => postBill(b, e.currentTarget), 'fill', { id: 'bill-post' }), posted && !paid && btn(t(b.total < 0 ? 'bills.pay_refund' : 'bills.pay'), () => payDialog(b), 'fill', { id: 'bill-pay' }),
        b.state === 'cancelled' && btn(t('bills.reopen'), act('bills.reopen', t('bills.reopened')), 'fill', { id: 'bill-reopen' }),
        b.state !== 'cancelled' && btn(t('bills.match'), () => go(`bills/${b.id}/match`), '', { id: 'bill-match' }), btn([t('more'), svg('down')], (e) => menu(e.currentTarget, more), 'quiet', { id: 'bill-more', 'aria-haspopup': 'menu' }),
        b.state !== 'cancelled' && stepsBar([[t('bill_state.draft'), draft ? 'now' : 'past'], [t('bill_state.posted'), draft ? '' : b.pay === 'open' ? 'now' : 'past'], [t('fields.payment'), paid ? 'past' : b.pay === 'part' ? 'now' : '']])),
      draft && b.twin && h('div', { class: 'banner warn', style: 'margin:0 0 8px' }, svg('alert'), h('span', {}, t('bills.twin')), link(b.twin.number || t('bills.draft'), () => go(`bills/${b.twin.id}`))),
      h('div', { class: 'doc' }, h('section', { class: 'paper' },
        h('div', { class: 'title' }, h('h1', {}, billName(b)), h('span', { class: 'gap' }), sampleMark(b), refundMark(b), billPill(b)),
        h('div', { class: 'kvs' }, kv(t('fields.vendor'), draft ? vendorField() : link(b.vendor, () => openVendor(b.vendor_id)), noteOf(at('vendor_id'))),
          draft ? kv(t('fields.day'), cell(day, 'day', t('fields.day'), { id: 'bill-day' }), noteOf(day, 'day', fmt.day), farDay && h('p', { class: 'hint warn' }, farDay)) : kv(t('fields.day'), fmt.day(b.day)),
          draft ? kv(t('fields.bill_ref'), cell(ref, 'text', t('fields.bill_ref'), { id: 'bill-ref', maxlength: 60 }), noteOf(ref)) : kv(t('fields.bill_ref'), b.vendor_ref || '-'),
          draft ? kv(t('fields.due'), cell(due, 'day', t('fields.due'), { id: 'bill-due' }), noteOf(due, 'day', fmt.day), b.own_due && h('p', { class: 'hint' }, t('fields.own_due'), ' · ', link(t('bills.due_back'), () => saveAt(due, null), { class: 'link hint' }))) : kv(t('fields.due'), billDue(b)),
          draft ? kv(t('fields.terms'), pick(terms, termOptions(b.terms), t('fields.terms')), noteOf(terms, 'text', fmt.terms)) : kv(t('fields.terms'), fmt.terms(b.terms)),
          b.orders.length > 0 && kv(t('order_state.order'), h('span', {}, b.orders.map((o, i) => [i > 0 && ', ', link(o.number, () => go(`orders/${o.id}`))]), b.match != null && h('span', { class: 'hint' }, ` · ${t('bills.matched', { share: fmt.rate(b.match) })}`)))),
        b.lines.length > 0 ? billLines(b, draft) : !draft && h('p', { class: 'hint' }, t('bills.no_lines')),
        draft && h('div', { class: 'add-line' }, finder({ id: 'bill-line-add', label: t('bills.line_add'), placeholder: t('bills.line_add'), find: findItems(b.vendor_id), text: (i) => [i.name, i.code], choose: (i) => addLine({ item_id: i.id }), make: (name) => addLine({ name }), makeKey: 'bills.line_free' })),
        h('div', { class: 'under' }, h('div', { style: 'flex:1 1 200px' }, draft ? [note, noteOf(memo)] : b.note && h('p', { class: 'memo' }, b.note)), billSums(b, draft))),
      h('div', { class: 'aside' }, b.source && seg([['log', t('bills.side_log')], ['source', t('bills.side_source')]], BILLS.side, (v) => { BILLS.side = v; show() }, t('bills.side')),
        b.source && BILLS.side === 'source' ? h('div', { class: 'src', id: 'bill-source', tabindex: 0, role: 'region', 'aria-label': t('bills.side_source') }, b.source.split('\n').map((x) => h('p', {}, x || ' '))) : logSide('bill', b))),
    ]
  },
}

// ---------- the lines of a bill beside the lines of the orders ----------
const MATCH = { bill: null, order: null }
SCREENS['bills.one.match'] = {
  read: (id) => call('bills.match', { id }),
  draw(d) {
    const { bill: b } = d
    const pairs = d.bill_lines.filter((l) => l.order_line_id), alone = d.bill_lines.filter((l) => !l.order_line_id)
    if (!alone.some((l) => l.id === MATCH.bill)) MATCH.bill = null
    if (!d.order_lines.some((l) => l.id === MATCH.order)) MATCH.order = null
    const mine = alone.find((l) => l.id === MATCH.bill), theirs = d.order_lines.find((l) => l.id === MATCH.order)
    const change = (method, args) => (e) => run(async () => { await call(method, args); Object.assign(MATCH, { bill: null, order: null }) }, e.currentTarget)
    const choose = (side, l, name, right, hint) => h('button', { class: 'item', type: 'button', 'data-id': `${side}${l.id}`, 'aria-pressed': MATCH[side] === l.id, onclick: () => { MATCH[side] = MATCH[side] === l.id ? null : l.id; show() } }, h('span', {}, h('span', { class: 'two' }, name), h('b', { class: 'num' }, right)), h('span', { class: 'hint' }, hint))
    const differs = mine && theirs && [mine.price !== theirs.price && t('bills.price_differs', { order: fmt.moneyPrice(theirs.price), bill: fmt.moneyPrice(mine.price) }), mine.qty !== theirs.to_bill && t('bills.qty_differs', { order: fmt.many(theirs.to_bill, theirs.unit), bill: fmt.qty(mine.qty) })].filter(Boolean)
    return [
      h('div', { class: 'bar' }, btn([svg('left'), billName(b)], () => go(`bills/${b.id}`), 'quiet small', { id: 'back' }), h('h1', {}, t('bills.match')), h('span', { class: 'hint' }, b.vendor), h('span', { class: 'gap' }), h('span', {}, t('bills.matched', { share: fmt.rate(d.share) }))),
      pairs.length > 0 && [h('h2', { class: 'part' }, t('bills.pairs')), h('div', { class: 'matches' }, pairs.map((l) => h('div', { class: 'item still pairing', 'data-id': `p${l.id}` },
        h('div', {}, h('span', { class: 'two' }, l.name), h('span', { class: 'hint' }, `${fmt.many(l.qty, l.unit)} × ${fmt.moneyPrice(l.price)}`)), svg('link'),
        h('div', {}, link(l.order.number, () => go(`orders/${l.order.id}`)), h('span', { class: 'hint' }, t('bills.order_side', { qty: fmt.many(l.to_bill, l.unit), price: fmt.moneyPrice(l.order_price) })), lineWarnings(l)),
        btn(t('bills.part'), change('bills.part', { bill_line_id: l.id }), 'small', { 'aria-label': t('bills.part_of', { name: l.name }) }))))],
      h('h2', { class: 'part' }, t('bills.alone')),
      !alone.length ? h('p', { class: 'hint' }, t('bills.all_matched')) : [
        h('div', { class: 'two-sides' }, h('section', { 'aria-label': t('bills.bill_lines') }, h('h3', {}, t('bills.bill_lines')), h('div', { class: 'stack' }, alone.map((l) => choose('bill', l, l.name, fmt.money(l.amount), `${fmt.many(l.qty, l.unit)} × ${fmt.moneyPrice(l.price)}`)))),
          h('section', { 'aria-label': t('bills.order_lines') }, h('h3', {}, t('bills.order_lines')), d.order_lines.length ? h('div', { class: 'stack' }, d.order_lines.map((l) => choose('order', l, l.name, fmt.money(l.net), `${l.order} · ${fmt.many(l.to_bill, l.unit)} × ${fmt.moneyPrice(l.price)}`))) : h('p', { class: 'hint' }, t('bills.no_order_lines')))),
        d.order_lines.length > 0 && h('div', { class: 'join' }, h('span', { class: 'join-text' }, mine && theirs ? (differs.length ? differs.map(wait) : t('bills.same')) : h('span', { class: 'hint' }, t('bills.join_hint'))),
          btn(t('bills.join'), mine && theirs ? change('bills.join', { bill_line_id: mine.id, order_line_id: theirs.id }) : null, 'fill', { id: 'match-join', disabled: !(mine && theirs), title: mine && theirs ? null : t('bills.join_hint') }))],
    ]
  },
}

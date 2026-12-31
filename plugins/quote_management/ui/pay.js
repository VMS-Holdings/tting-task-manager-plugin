// What came in: the list of payments, one payment, the form that spreads it over invoices, and matching a bank statement.

// ---------- a list that reads a hundred rows at a time ----------
// `L` keeps what it shows while the person is elsewhere: { method, place, kind, args(), columns, mini(row), head(), ... }.
const newList = (o) => ({ q: '', filter: {}, rows: null, picked: new Set(), top: 0, turn: 0, ...o })
/** Gives false when another reading has begun meanwhile. */
async function fetchRows(L, upto = 100) {
  const turn = ++L.turn, rows = []
  let out
  do {
    out = await call(L.method, { q: L.q, filter: L.filter, sort: L.sort, desc: L.desc, ...L.args?.(), offset: rows.length, limit: 100 })
    if (turn !== L.turn) return false
    rows.push(...out.rows)
  } while (out.more && rows.length < upto)
  Object.assign(L, { rows, total: out.total, sum: out.sum, more: out.more })
  for (const id of L.picked) if (!rows.some((r) => r.id === id)) L.picked.delete(id)
  return true
}
async function nextRows(L, draw) {
  if (!L.more || L.reading) return
  L.reading = true
  const turn = L.turn
  try {
    const out = await call(L.method, { q: L.q, filter: L.filter, sort: L.sort, desc: L.desc, ...L.args?.(), offset: L.rows.length, limit: 100 })
    if (turn !== L.turn) return
    L.rows.push(...out.rows)
    L.more = out.more
    draw(out.rows)
  } catch (e) { L.more = false; sayError(e) } finally { L.reading = false }
}
/** Something about what is shown was changed: from the top again. */
async function readAgain(L) {
  L.top = 0
  try { if (await fetchRows(L) && U.at === L.place) paintListPage(L, byId('page')) } catch (e) { sayError(e) }
}
const isFiltered = (L) => !!L.q || (L.view ?? 'all') !== 'all' || Object.values(L.filter).some((v) => v != null && v !== '')
function chipsOf(L) {
  const drop = (keys) => () => { for (const k of keys) delete L.filter[k]; readAgain(L) }
  const chip = (text, off) => h('span', { class: 'chip' }, h('span', { class: 'clip' }, text), icoBtn('x', t('pay.chip_off', { name: text }), off, { class: 'small' }))
  const all = [L.q && chip(`'${L.q}'`, () => { L.q = ''; readAgain(L) }), ...(L.chips?.(drop, chip) ?? [])].filter(Boolean)
  return all.length > 0 && h('div', { class: 'chips' }, all)
}
/** The page of a list. */
function paintListPage(L, box) {
  const scroller = h('div', { class: 'scroll', onscroll: (e) => { L.top = e.target.scrollTop; if (e.target.scrollTop + e.target.clientHeight > e.target.scrollHeight - 300) nextRows(L, (rows) => body.append(...rows.map(rowOf))) } })
  const all = h('input', { type: 'checkbox', 'aria-label': t('pay.pick_all'), 'data-key': 'all', onclick: () => { const on = L.picked.size < L.rows.length; L.picked = new Set(on ? L.rows.map((r) => r.id) : []); paintListPage(L, box); byId('page').querySelector('[data-key="all"]')?.focus() } })
  const paintPicks = () => {
    all.checked = L.picked.size > 0 && L.picked.size === L.rows.length
    all.indeterminate = L.picked.size > 0 && !all.checked
    top.replaceChildren(L.picked.size ? L.pickedBar([...L.picked], () => { L.picked.clear(); paintListPage(L, box) }) : L.head())
  }
  const pick = (id, on, row) => { if (on) L.picked.add(id); else L.picked.delete(id); row.setAttribute('aria-selected', String(on)); paintPicks() }
  const open = (r) => go(`${L.place}/${r.id}`)
  const rowOf = (r) => {
    const row = h('tr', { 'data-id': r.id, 'aria-selected': L.picked.has(r.id), onclick: (e) => { if (!e.target.closest('button, input')) open(r) } },
      h('td', {}, h('input', { type: 'checkbox', checked: L.picked.has(r.id), 'aria-label': t('pay.pick', { name: L.nameOf(r) }), onchange: (e) => pick(r.id, e.target.checked, row) })),
      L.columns.map((c) => h('td', { class: [c.num && 'num', c.strong && 'strong', c.extra && 'extra-col', c.roomy && 'roomy-col'].filter(Boolean).join(' ') }, c.link ? h('button', { class: 'link clip', type: 'button', onclick: () => open(r) }, c.cell(r)) : c.cell(r), c.under?.(r))))
    return row
  }
  const body = h('tbody', {}, L.rows.map(rowOf))
  const sortBy = (c) => { L.desc = L.sort === c.key ? !L.desc : !!c.num || c.key === 'date'; L.sort = c.key; readAgain(L) }
  const top = h('div')
  if (L.rows.length) {
    scroller.append(h('table', { class: 'sheet own-list', style: `--least:${L.least}px` },
      h('thead', {}, h('tr', {}, h('th', { style: 'width:50px' }, all), L.columns.map((c) => h('th', { class: [c.num && 'num', c.extra && 'extra-col', c.roomy && 'roomy-col'].filter(Boolean).join(' '), style: c.width && `width:${c.width}px`, 'aria-sort': L.sort === c.key ? (L.desc ? 'descending' : 'ascending') : 'none' }, c.sort === false ? c.title() : h('button', { type: 'button', onclick: () => sortBy(c) }, c.title(), L.sort === c.key ? (L.desc ? ' ↓' : ' ↑') : ''))))), body))
  } else {
    scroller.append(isFiltered(L)
      ? h('div', { class: 'empty' }, h('p', {}, t('pay.none_match')), btn(t('pay.clear_filter'), () => { L.q = ''; L.filter = {}; if (L.view) L.view = 'all'; readAgain(L) }))
      : L.empty())
  }
  box.replaceChildren(top, ...[chipsOf(L)].filter(Boolean), scroller)
  paintPicks()
  scroller.scrollTop = L.top
}
/** The list on the left of one that is open. */
function sideRows(L, id) {
  const mini = (r) => h('div', { class: 'mini no-check', 'data-id': r.id, 'aria-current': r.id === id, onclick: () => go(`${L.place}/${r.id}`) }, h('button', { class: 'mini-open', type: 'button' }, L.mini(r)))
  const pane = h('div', { class: 'scroll', onscroll: (e) => { L.sideTop = e.target.scrollTop; if (e.target.scrollTop + e.target.clientHeight > e.target.scrollHeight - 300) nextRows(L, (rows) => pane.append(...rows.map(mini))) } }, L.rows.map(mini))
  setTimeout(() => { pane.scrollTop = L.sideTop ?? 0; pane.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' }) })
  return [h('div', { class: 'page-head under' }, h('button', { class: 'view-name', type: 'button', onclick: () => go(L.place) }, t(`nav.${L.place}`)), h('span', { class: 'gap' }), icoBtn('plus', t(`new.${L.place}`), () => go(`${L.place}/new`), { class: 'line' })), pane]
}
/** A screen of a list with what is opened from it: `detail(id, box)` reads and gives the function that draws. */
function listScreenOf(L, detail, special) {
  const both = async (id) => (await Promise.all([detail(id), fetchRows(L, L.rows?.length)]))[0]
  const paintBoth = (id, draw, box) => { const right = h('div'); box.replaceChildren(h('div', { class: 'beside open' }, h('div', {}, sideRows(L, id)), right)); draw(right) }
  return {
    async draw(parts, box) {
      const other = special(parts)
      if (other) return other.draw(parts, box)
      const mine = here(), stop = waitingIn(box), id = Number(parts[1])
      try {
        if (id) { const draw = await both(id); if (mine()) paintBoth(id, draw, box) } else { await fetchRows(L); if (mine()) paintListPage(L, box) }
      } finally { stop() }
    },
    async reload(parts) {
      const other = special(parts)
      if (other) return other.reload?.(parts)
      const id = Number(parts[1]), box = byId('page')
      if (!id) { await fetchRows(L, L.rows?.length); return () => paintListPage(L, box) }
      const draw = await both(id)
      return () => paintBoth(id, draw, box)
    },
    exports: L.exports,
    holds: () => !!special(U.at.split('/'))?.holds?.(),
    find: (q) => { L.q = q.trim(); L.top = 0; go(L.place) },
  }
}
const factRows = (rows) => h('dl', { class: 'facts wide-facts' }, rows.filter(([, v]) => v != null && v !== '' && v !== false).map(([k, v]) => [h('dt', { class: 'sub' }, k), h('dd', {}, v)]))
const pickedHead = (n, tools, done) => h('div', { class: 'picked' }, tools, h('span', { class: 'gap' }), h('b', {}, t('pay.picked', { n })), icoBtn('x', t('pay.pick_end'), done))

// ---------- payments ----------
const kindName = (kind) => t(kind === 'credit' ? 'pay.kind_credit' : 'pay.kind_invoice')
const PAYS = newList({
  exports: () => ({ what: 'payment', list: { q: PAYS.q, filter: PAYS.filter, sort: PAYS.sort, desc: PAYS.desc } }),
  method: 'pays.list', place: 'payments', sort: 'date', desc: true, least: 700, nameOf: (r) => r.number,
  columns: [
    { key: 'date', width: 112, title: () => t('pay.date'), cell: (r) => day(r.date) },
    { key: 'number', width: 100, title: () => t('pay.number'), link: true, cell: (r) => r.number },
    { key: 'kind', width: 108, extra: true, title: () => t('pay.kind'), cell: (r) => kindName(r.kind) },
    { key: 'ref', width: 100, extra: true, title: () => t('form.ref'), cell: (r) => h('span', { class: 'sub two' }, r.ref) },
    { key: 'customer', title: () => t('form.customer'), cell: (r) => h('span', { class: 'two' }, r.customer_name) },
    { key: 'invoices', width: 130, roomy: true, sort: false, title: () => t('pay.invoices'), cell: (r) => (r.invoices.length ? h('span', { class: 'two', title: r.invoices.join(', ') }, r.invoices.join(', ')) : h('span', { class: 'sub' }, kindName(r.kind))) },
    { key: 'method', width: 96, roomy: true, title: () => t('pay.method'), cell: (r) => h('span', { class: 'clip' }, r.method) },
    { key: 'amount', width: 124, num: true, strong: true, title: () => t('pay.amount'), cell: (r) => amount(r.amount) },
  ],
  mini: (r) => [h('span', { class: 'row strong' }, h('span', { class: 'clip' }, r.customer_name), h('span', { class: 'num' }, amount(r.amount))), h('span', { class: 'sub clip' }, `${r.number} · ${day(r.date)}`), h('span', { class: 'sub clip' }, r.invoices.join(', ') || kindName(r.kind))],
  head: () => {
    const kind = PAYS.filter.kind
    const show = (v) => () => { if (v) PAYS.filter.kind = v; else delete PAYS.filter.kind; readAgain(PAYS) }
    return h('div', { class: 'page-head' }, h('button', { class: 'view-name', type: 'button', 'aria-haspopup': 'menu', onclick: (e) => openMenu(e.currentTarget, [['', t('pay.all')], ['invoice', kindName('invoice')], ['credit', kindName('credit')]].map(([v, text]) => ({ text, on: (kind ?? '') === v, do: show(v) }))) }, h('span', { class: 'clip' }, kind ? kindName(kind) : t('pay.all')), svg('down')),
      h('span', { class: 'gap' }), icoBtn('filter', t('pay.filter'), openPayFilter, { 'data-key': 'search', class: 'line' }),
      btn([svg('text'), h('span', { class: 'phone-off' }, t('pay.match'))], () => go('payments/match'), '', { id: 'match', 'aria-label': t('pay.match') }), btn([svg('plus'), t('new.payments')], () => go('payments/new'), 'fill', { id: 'new-payment' }),
      icoBtn('more', t('more'), (e) => openMenu(e.currentTarget, [{ text: t('pay.import'), icon: 'up', do: () => openImport('payment') }, { text: t('pay.export'), icon: 'payment', do: () => openExport(PAYS.exports()) }]), { class: 'line', 'aria-haspopup': 'menu' }))
  },
  pickedBar: (ids, done) => pickedHead(ids.length, [btn([svg('pdf'), t('pay.receipt')], (e) => savePdf({ what: 'receipt', ids }, e.currentTarget), 'small', { 'data-key': 'pdf' }), btn([svg('trash'), t('delete')], () => dropPayments(ids), 'small danger')], done),
  chips: (drop, chip) => {
    const f = PAYS.filter
    return [(f.from || f.to) && chip(`${day(f.from)} ~ ${day(f.to)}`, drop(['from', 'to'])), f.customer && chip(PAYS.customer ?? '', drop(['customer'])), f.method && chip(S.methods.find((m) => m.id === f.method)?.name ?? '', drop(['method']))]
  },
  empty: () => h('div', { class: 'empty' }, svg('payment', 32), h('p', {}, t('pay.empty')), h('div', { class: 'row' }, btn(t('new.payments'), () => go('payments/new')), btn(t('pay.match'), () => go('payments/match'), 'quiet'))),
})
function openPayFilter() {
  const f = { ...PAYS.filter }
  let name = PAYS.customer
  const date = (key) => h('input', { type: 'date', value: f[key] ?? '', 'aria-label': t(`pay.${key}`), onchange: (e) => { f[key] = e.target.value } })
  const who = customerCombo({ value: f.customer ? name : '', onpick: (id, text) => { f.customer = id; name = text }, onclear: () => { delete f.customer } })
  const me = openDialog(t('pay.filter'), h('div', { class: 'stack' }, field(t('pay.period'), h('div', { class: 'row' }, date('from'), '~', date('to'))), field(t('form.customer'), who), field(t('pay.method'), select([['', t('pay.any')], ...S.methods.map((m) => [m.id, m.name])], f.method, (v) => { f.method = v ? Number(v) : undefined }))), [
    btn(t('pay.filter_go'), () => { me.close(); PAYS.filter = Object.fromEntries(Object.entries(f).filter(([, v]) => v)); PAYS.customer = name; readAgain(PAYS) }, 'fill', { id: 'dialog-save' }), btn(t('cancel'), () => me.close(), 'quiet')], { width: 520 })
}
/** Deleting cannot be taken back, so it says which invoices are owed again. */
const dropPayments = (ids) => work(async () => {
  const { rows } = await call('pays.effect', { ids })
  const back = rows.slice(0, 6).map((r) => t('pay.back_row', { number: r.number, amount: money(r.amount) })).join('\n')
  if (!(await confirmAsk(t('pay.delete_title', { n: ids.length }), rows.length ? `${t('pay.delete_body')}\n${back}${rows.length > 6 ? '\n…' : ''}` : t('pay.delete_plain'), t('delete'), true))) return
  const { deleted } = await call('pays.delete', { ids })
  PAYS.picked.clear()
  await load()
  await go('payments', { force: true })
  say(t('pay.deleted', { n: deleted }))
})
async function paymentDetail(id) {
  const p = await call('pays.get', { id })
  return (box) => {
    const used = p.allocs.reduce((n, a) => n + a.amount, 0)
    box.replaceChildren(
      h('div', { class: 'doc-head' }, h('h1', { id: 'doc-title', class: 'clip' }, p.number), h('span', { class: 'gap' }), btn([svg('chat'), t('pay.comments')], () => openComments('payment', id), 'quiet small'), icoBtn('x', t('close'), () => go('payments'))),
      h('div', { class: 'tools' }, btn([svg('pen'), t('edit')], () => go(`payments/${id}/edit`)), btn([svg('pdf'), t('pay.receipt')], (e) => savePdf({ what: 'receipt', ids: [id] }, e.currentTarget), '', { 'data-key': 'pdf' }), btn([svg('trash'), t('delete')], () => dropPayments([id]))),
      h('div', { class: 'scroll pad' }, h('div', { class: 'pay-detail' },
        h('div', { class: 'pay-sum' }, h('p', { class: 'sub' }, `${day(p.date)} · ${p.method_name || '–'}`), h('b', { class: 'num' }, money(moneyOf(p.amount))), link(p.customer_name, () => go(`customers/${p.customer}`))),
        p.left > 0 && h('p', { class: 'notice' }, t('pay.left_note', { amount: money(p.left) })),
        h('section', {}, h('h2', {}, t('pay.invoices')), p.allocs.length
          ? h('table', { class: 'sheet plain' }, h('thead', {}, h('tr', {}, h('th', {}, t('pay.number')), h('th', {}, t('form.date_invoice')), h('th', { class: 'num' }, t('pay.billed')), h('th', { class: 'num' }, t('pay.applied')))),
            h('tbody', {}, p.allocs.map((a) => h('tr', { 'data-id': a.invoice, onclick: () => go(`invoices/${a.invoice}`) }, h('td', {}, h('button', { class: 'link', type: 'button' }, a.number), a.credit && h('p', { class: 'sub' }, t('pay.from_credit'))), h('td', {}, day(a.date)), h('td', { class: 'num' }, amount(a.total)), h('td', { class: 'num strong' }, amount(a.amount))))),
            h('tfoot', {}, h('tr', {}, h('td', { colspan: 3 }, t('pay.used')), h('td', { class: 'num' }, amount(used)))))
          : h('p', { class: 'sub' }, t('pay.no_invoices'))),
        factRows([[t('pay.fee'), hasMoney(p.fee) && money(moneyOf(p.fee))], [t('pay.withheld'), hasMoney(p.withheld) && money(moneyOf(p.withheld))], [t('form.ref'), p.ref], [t('pay.payer'), p.payer], [t('pay.memo'), p.memo]]),
        p.files.length > 0 && h('section', {}, h('h2', {}, t('form.files')), p.files.map((f) => h('div', { class: 'file-row' }, svg('clip'), link(f.name, () => work(async () => saveFiles((await call('file.save', { id: f.id })).files))), h('span', { class: 'sub' }, size(f.size))))))))
  }
}
const hasMoney = (text) => !!Number(text)
/** What the server wrote as text, such as '1200.50', in the smallest unit, to show it. */
const moneyOf = (text) => Math.round(Number(text || 0) * 10 ** CUR.digits)

// ---------- the form ----------
/** The payment that is open in the form. `one`: the invoice it is for, when it was opened from there. */
const PAY = { p: null }
const payWritten = () => JSON.stringify([valuesOf(['customer', 'amount', 'fee', 'withheld', 'date', 'method', 'ref', 'memo', 'files'], PAY.p), PAY.p.number_auto || PAY.p.number, Object.entries(PAY.p.allocs).filter(([, v]) => hasMoney(v))])
const payInUse = (p) => PAY.p === p && !!PAY.root?.isConnected
const payHolds = () => !!PAY.p && payWritten() !== PAY.was
/** Records money for one invoice. A draft is marked as sent with it: asks first, until the person says not to ask again. */
async function openPay(invoice) {
  try {
    if (!S.settings.ui.skip_draft_ask && (await call('pays.blank', { invoice })).draft && !(await askDraft())) return
  } catch (e) { return sayError(e) }
  PAY.asked = invoice
  go(`invoices/${invoice}/pay`)
}
function askDraft() {
  return new Promise((answer) => {
    let yes = false
    const never = h('input', { type: 'checkbox' })
    const me = openDialog(t('pay.draft_title'), h('div', { class: 'stack' }, h('p', {}, t('pay.draft_body')), h('label', { class: 'check' }, never, t('pay.draft_never'))), [
      btn(t('pay.draft_go'), () => { yes = true; if (never.checked) { S.settings.ui.skip_draft_ask = true; saveUi({ skip_draft_ask: true }) } me.close() }, 'fill', { id: 'dialog-save' }), btn(t('cancel'), () => me.close(), 'quiet')], { width: 440, onclose: () => answer(yes) })
  })
}
async function drawPay(parts, box) {
  const mine = here()
  const one = parts[0] === 'invoices' ? Number(parts[1]) : null
  const id = !one && parts[1] !== 'new' ? Number(parts[1]) : null
  const back = one ? `invoices/${one}` : id ? `payments/${id}` : 'payments'
  PAY.p = null
  const stop = waitingIn(box)
  let got
  try {
    got = await call('pays.blank', { invoice: one ?? undefined, id: id ?? undefined })
    got.name = got.payment.customer_name ?? (got.payment.customer ? (await call('customers.get', { id: got.payment.customer })).display : '')
  } finally { stop() }
  if (!mine()) return
  if (got.draft && PAY.asked !== one && !S.settings.ui.skip_draft_ask && !(await askDraft())) { if (mine()) go(back, { force: true, instead: true }); return }
  if (!mine()) return
  Object.assign(PAY, { asked: null, p: got.payment, open: got.open, name: got.name, one, back, ask: 0, touched: !!id, out: null, from: '', to: '', strict: false, sent: null, spread: false, wait: null })
  PAY.p.files ??= []
  PAY.was = payWritten()
  paintPay(box)
}
function paintPay(box) {
  const { p, one, back } = PAY
  const typedIn = (key) => (e) => { p[key] = e.target.value; payTouched(e.target) }
  const amountField = (key, extra = {}) => number(p[key] === '0' && key !== 'amount' ? '' : p[key], (v) => { p[key] = v || (key === 'amount' ? '' : '0') }, { 'data-field': key, ...extra, oninput: (e) => { payTouched(e.target); payLater('auto') }, onchange: () => payLater('auto', 0) })
  const full = h('input', { type: 'checkbox', id: 'pay-full', onchange: (e) => { if (e.target.checked) { PAY.touched = false; payCalc('full') } else { p.amount = ''; PAY.el.amount.value = ''; PAY.touched = false; payCalc('auto') } } })
  PAY.el = { amount: amountField('amount', { id: 'pay-amount' }), full, fullText: h('span'), bank: h('p', { class: 'sub' }), future: h('p', { class: 'sub late' }), sums: h('div', { class: 'totals' }), body: h('tbody'), rows: new Map(), told: h('span', { class: 'sub' }), links: h('span', { class: 'row' }), foot: h('p', { class: 'sub', style: 'padding:8px 10px' }), save: btn(t('save'), (e) => savePay(e.currentTarget), 'fill', { id: 'pay-save', 'data-key': 'save' }), why: h('p', { class: 'bad', role: 'status' }) }
  const e = PAY.el
  const files = filesField('payment', p.files, 3, 5e6)
  const input = h('input', { value: p.number, 'data-field': 'number', autocomplete: 'off', oninput: (ev) => { p.number_auto = false; typedIn('number')(ev) } })
  const numberBox = h('div', { class: 'with-button' }, input, icoBtn('settings', t('form.number_set'), () => openNumbers('payment', async () => { if (!p.number_auto) return; p.number = (await call('pays.blank', {})).payment.number; input.value = p.number }), { class: 'small' }))
  const methods = select([...S.methods.filter((m) => !m.hidden || m.id === p.method).map((m) => [m.id, m.name]), ['add', t('pay.method_add')]], p.method, (v) => (v === 'add' ? addMethod(methods) : (p.method = Number(v))), { 'data-field': 'method' })
  PAY.set = h('fieldset', { class: 'plain-set', disabled: !p.customer },
    h('div', { class: 'form-block' }, h('div', { class: 'fields' },
      field(t('pay.received'), h('div', {}, e.amount, h('label', { class: 'check', style: 'margin-top:6px' }, full, e.fullText)), { need: true }),
      field(t('pay.paid_on'), h('div', {}, h('input', { type: 'date', value: p.date, 'data-field': 'date', oninput: (ev) => { typedIn('date')(ev); payLater('sums') } }), e.future), { need: true }),
      field(t('pay.method'), methods), field(t('pay.number'), numberBox, { need: true }),
      field(t('pay.fee'), h('div', {}, amountField('fee', { placeholder: '0' }), e.bank)), field(t('pay.withheld'), amountField('withheld', { placeholder: '0' })))),
    !one && h('div', { class: 'pay-open' }, h('div', { class: 'row', style: 'min-height:36px' }, h('h2', {}, t('pay.open')), btn(t('pay.by_period'), openPeriod, 'quiet small', { id: 'pay-period' }), h('span', { class: 'gap' }), e.told, e.links),
      h('table', { class: 'sheet plain pay-table' }, h('thead', {}, h('tr', {}, h('th', {}, t('pay.day')), h('th', {}, t('pay.number')), h('th', { class: 'num billed' }, t('pay.billed')), h('th', { class: 'num' }, t('pay.left')), h('th', { class: 'num', style: 'width:170px' }, t('pay.applied')))), e.body), e.foot),
    e.sums,
    h('div', { class: 'form-end' }, h('div', { class: 'tall' }, h('label', { for: 'pay-ref' }, t('form.ref')), h('input', { id: 'pay-ref', value: p.ref, 'data-field': 'ref', maxlength: 60, oninput: typedIn('ref') })),
      h('div', { class: 'tall' }, h('label', { for: 'pay-memo' }, t('pay.memo')), h('textarea', { id: 'pay-memo', rows: 2, value: p.memo, 'data-field': 'memo', oninput: typedIn('memo') })), h('div', { class: 'tall' }, h('span', {}, t('form.files')), files)))
  const who = !one && customerCombo({ value: PAY.name, disabled: !!p.id, onpick: (id, text) => payFor(id, text), onclear: () => { p.customer = null; PAY.set.disabled = true } })
  const info = btn(t('form.customer_info'), () => openCustomerPanel(p.customer), 'small', { id: 'customer-info', hidden: !p.customer })
  PAY.info = info
  PAY.root = h('div', { class: 'form' }, h('div', { id: 'pay-notice' }), who && h('div', { class: 'form-block who' }, field(t('form.customer'), who, { need: true, long: true, after: info })), PAY.set)
  const title = one ? t('pay.one', { number: PAY.open.find((o) => o.id === one)?.number ?? '' }) : t(p.id ? 'form.edit' : 'new.payments', { number: p.number })
  box.replaceChildren(
    h('div', { class: 'page-head under' }, h('h1', { class: 'clip' }, title), one && h('span', { class: 'sub clip' }, PAY.name), h('span', { class: 'gap' }), one && info, icoBtn('x', t('close'), () => go(back))),
    h('div', { class: 'scroll' }, PAY.root),
    h('div', { class: 'form-foot' }, e.save, btn(t('cancel'), () => go(back), 'quiet', { id: 'cancel' }), e.why))
  U.ondrop = async (list) => { if (!PAY.root?.isConnected) { U.ondrop = null; return say(t('error.no_drop'), { error: true }) } await files.attach(list) }
  paintOpen()
  if (p.customer) payCalc('sums')
  else who.box.focus({ preventScroll: true })
  if (one) e.amount.focus({ preventScroll: true })
}
function payTouched(el) {
  el.removeAttribute('aria-invalid')
  el.closest('.field, td')?.querySelectorAll('[data-problem]').forEach((x) => x.remove())
}
async function payFor(id, name) {
  const { p } = PAY
  try {
    const got = await call('pays.blank', { customer: id })
    if (!payInUse(p)) return
    Object.assign(p, { customer: id, allocs: {} })
    Object.assign(PAY, { name, open: got.open, touched: false })
    PAY.set.disabled = false
    PAY.info.hidden = false
    paintOpen()
    payCalc('auto')
    PAY.el.amount.focus()
  } catch (e) { sayError(e) }
}
function addMethod(el) {
  el.value = PAY.p.method ?? ''
  const name = h('input', { maxlength: 40, 'aria-label': t('pay.method_name') }), bad = h('p', { class: 'bad', role: 'alert' })
  const me = openDialog(t('pay.method_add'), [name, bad], [btn(t('save'), (e) => work(async () => {
    const out = await call('lists.save', { what: 'method', name: name.value.trim() })
    if (!out.ok) { bad.textContent = out.problems.map((x) => t(x.key, x.vars)).join(' '); return }
    await load()
    el.lastElementChild.before(h('option', { value: out.id }, name.value.trim()))
    PAY.p.method = out.id
    el.value = out.id
    me.close()
  }, e.currentTarget), 'fill', { id: 'dialog-save' }), btn(t('cancel'), () => me.close(), 'quiet')], { width: 360, holds: () => !!name.value })
}
/** The rows of the unpaid invoices. A row that stays keeps its field, so that nobody loses the cursor. */
function paintOpen() {
  if (PAY.one) return
  const { p, open, el } = PAY
  const old = el.rows
  el.rows = new Map(open.map((o) => {
    const was = old.get(o.id)
    const input = was?.input ?? number(hasMoney(p.allocs[o.id]) ? p.allocs[o.id] : '', (v) => { p.allocs[o.id] = v || '0'; PAY.touched = true }, { placeholder: '0', 'data-field': 'alloc', 'aria-label': t('pay.applied_to', { number: o.number }), oninput: (e) => { payTouched(e.target); payLater('sums') }, onchange: () => payLater('sums', 0) })
    const tr = h('tr', { 'data-id': `open-${o.id}` }, h('td', { class: 'pay-day' }, day(o.date), h('p', { class: 'sub' + (o.late > 0 ? ' late' : '') }, t('pay.due', { day: day(o.due) }))), h('td', { class: 'no' }, o.number), h('td', { class: 'num billed' }, amount(o.total)), h('td', { class: 'num' }, amount(o.left)), h('td', { class: 'num' }, input, link(t('pay.all_of_it'), () => { PAY.touched = true; payCalc('line', o.id) }, { 'aria-label': t('pay.all_of', { number: o.number }) })))
    return [o.id, { input, tr }]
  }))
  el.body.replaceChildren(...[...el.rows.values()].map((r) => r.tr))
  el.foot.textContent = open.length ? t('pay.no_drafts') : p.customer ? t(PAY.from || PAY.to ? 'pay.none_in_period' : 'pay.nothing_open') : ''
  el.body.closest('table').hidden = !open.length
}
function openPeriod(e) {
  const from = h('input', { type: 'date', value: PAY.from, 'aria-label': t('pay.from') }), to = h('input', { type: 'date', value: PAY.to, 'aria-label': t('pay.to') })
  const set = (a, b) => { Object.assign(PAY, { from: a, to: b }); me.close(); at.textContent = a || b ? `${day(a)} ~ ${day(b)}` : t('pay.by_period'); payCalc(PAY.touched ? 'sums' : 'again') }
  const at = e.currentTarget
  const me = openDialog(t('pay.by_period'), h('div', { class: 'row' }, from, '~', to), [btn(t('pay.period_go'), () => set(from.value, to.value), 'fill', { id: 'dialog-save' }), (PAY.from || PAY.to) && btn(t('pay.any_period'), () => set('', '')), btn(t('cancel'), () => me.close(), 'quiet')], { width: 440 })
}
/** `how` as in the contract; 'sums' leaves what is spread as it is. `PAY.wait` is what has no answer yet: one that only adds up does not take its place. */
function payLater(how, ms = 180) {
  PAY.ask++
  clearTimeout(PAY.timer)
  if (how !== 'sums' || !PAY.wait) PAY.wait = { how }
  PAY.timer = setTimeout(() => payCalc(PAY.wait.how, PAY.wait.line), ms)
}
async function payCalc(how, line) {
  const { p } = PAY, mine = ++PAY.ask
  clearTimeout(PAY.timer)
  if (!payInUse(p) || !p.customer) return
  if (how === 'sums' && PAY.wait) ({ how, line } = PAY.wait)
  PAY.wait = { how, line }
  try {
    const out = await call('pays.calc', { payment: p, how: how === 'sums' ? 'auto' : how, touched: how === 'sums' || PAY.touched, line, from: PAY.from || undefined, to: PAY.to || undefined, only: PAY.one ?? undefined })
    if (mine !== PAY.ask || !payInUse(p)) return
    PAY.wait = null
    if (how === 'clear') PAY.touched = true
    PAY.spread = how === 'sums' ? PAY.spread && !PAY.touched : out.spread || how === 'full'
    takePay(out)
  } catch (e) { if (mine === PAY.ask && payInUse(p)) sayError(e) }
}
function takePay(out) {
  const { p, el } = PAY
  const show = (input, value) => { if (document.activeElement !== input) input.value = shown(value) }
  PAY.out = out
  if (moneyOf(p.amount) !== out.amount || /[-+*/()]/.test(p.amount)) { p.amount = out.payment.amount; if (p.amount !== '' && hasMoney(p.amount)) show(el.amount, p.amount) }
  for (const key of ['fee', 'withheld']) if (/[-+*/()]/.test(p[key])) { p[key] = out.payment[key]; show(PAY.root.querySelector(`[data-field="${key}"]`), p[key]) }
  p.allocs = out.payment.allocs
  if (out.open.map((o) => `${o.id}:${o.left}`).join() !== PAY.open.map((o) => `${o.id}:${o.left}`).join() || !el.rows.size) { PAY.open = out.open; paintOpen() }
  for (const [id, r] of el.rows) show(r.input, hasMoney(p.allocs[id]) ? p.allocs[id] : '')
  el.fullText.textContent = t('pay.full', { amount: amount(out.full) })
  el.full.disabled = out.full <= 0
  el.full.checked = out.full > 0 && out.amount === out.full && !out.left && !out.over
  el.bank.textContent = hasMoney(p.fee) ? t('pay.bank', { amount: money(out.bank) }) : ''
  el.future.textContent = out.future ? t('pay.future') : ''
  const row = (name, value, cls = '') => h('div', { class: `row ${cls}` }, h('span', {}, name), h('span', { class: 'num' }, value))
  el.sums.className = 'totals' + (out.left > 0 && out.amount > 0 ? ' over' : '')
  el.sums.replaceChildren(...[row(t('pay.received'), amount(out.amount)), hasMoney(p.withheld) && row(t('pay.withheld'), amount(moneyOf(p.withheld))), row(t('pay.used'), amount(out.used)),
    out.over > 0 ? row(t('pay.over'), amount(out.over), 'strong bad-row') : row(t('pay.rest'), amount(out.left), 'strong'),
    out.over > 0 ? h('p', { class: 'bad', role: 'alert' }, t('pay.over_note', { amount: money(out.over) })) : out.left > 0 && out.amount > 0 && h('p', {}, t('pay.left_note', { amount: money(out.left) }))].filter(Boolean))
  const some = Object.values(p.allocs).some(hasMoney)
  el.told.textContent = PAY.spread && some ? t('pay.spread') : ''
  el.links.replaceChildren(...(PAY.one || !PAY.open.length ? [] : [!PAY.spread && out.amount > 0 && link(t('pay.again'), () => { PAY.touched = false; payCalc('again') }), some && link(t('pay.clear'), () => payCalc('clear'))].filter(Boolean)))
  el.save.textContent = out.left > 0 && out.amount > 0 ? t('pay.save_credit') : t('save')
  el.save.disabled = out.over > 0
  el.why.textContent = out.over > 0 ? t('pay.over_note', { amount: money(out.over) }) : ''
  payProblems(PAY.strict ? out.problems : out.problems.filter((x) => (x.field === 'alloc' ? true : ['amount', 'fee', 'withheld'].includes(x.field) && hasText(p[x.field]))))
}
const hasText = (v) => v != null && v !== '' && v !== '0'
function payProblems(problems) {
  const { root, open, el } = PAY
  root.querySelectorAll('[data-problem]').forEach((x) => x.remove())
  root.querySelectorAll('[aria-invalid]').forEach((x) => x.removeAttribute('aria-invalid'))
  let first = null
  for (const x of problems) {
    const input = x.field === 'alloc' ? el.rows.get(open[x.line]?.id)?.input : root.querySelector(`[data-field="${x.field}"]`)
    if (!input) { if (!root.querySelector('.totals .bad')) el.sums.append(h('p', { class: 'bad', 'data-problem': x.field }, t(x.key, x.vars))); continue }
    input.setAttribute('aria-invalid', 'true')
    ;(input.closest('td') ?? input.closest('.field > div')).append(h('p', { class: 'bad', 'data-problem': x.field }, t(x.key, x.vars)))
    first ??= input
  }
  return first
}
async function savePay(button, o = {}) {
  const { p, back } = PAY
  const text = JSON.stringify([payWritten(), o])
  if (PAY.sent !== text) Object.assign(PAY, { sent: text, once: once() })
  clearTimeout(PAY.timer)
  const done = await work(async () => {
    if (PAY.wait) await payCalc(PAY.wait.how, PAY.wait.line)
    if (PAY.wait) return null
    const out = await call('pays.save', { payment: p, rev: p.rev, once: PAY.once, send_draft: !!PAY.one, lefts: Object.fromEntries(PAY.open.map((x) => [x.id, x.left])), ...o })
    if (!payInUse(p)) return null
    if (out.ok) { PAY.p = null; await load(); return out }
    PAY.sent = null
    PAY.strict = true
    if (out.conflict) openConflict(out.conflict, { theirs: () => { PAY.p = null; drawPage() }, mine: () => savePay(button, { force: true }), fresh: () => { Object.assign(p, { id: null, rev: 0, number_auto: true }); savePay(button) } })
    else if (out.changed?.length) {
      await payCalc('sums')
      byId('pay-notice').replaceChildren(h('p', { class: 'notice', role: 'alert' }, svg('info'), t('pay.changed')))
      for (const id of out.changed) PAY.el.rows.get(id)?.input.setAttribute('aria-invalid', 'true')
      PAY.root.closest('.scroll').scrollTop = 0
    } else { const first = payProblems(out.problems); first?.scrollIntoView({ block: 'center' }); first?.focus({ preventScroll: true }) }
    return null
  }, button)
  if (!done) return
  await go(PAY.one ? back : `payments/${done.id}`, { force: true })
  say(done.renumbered ? t('form.renumbered', { number: done.number }) : p.id ? t('saved') : done.left > 0 ? t('pay.saved_credit', { amount: money(done.left) }) : t('pay.saved'))
}
SCREENS.pay_one = {
  draw: drawPay,
  holds: payHolds,
  /** A payment or an invoice changed elsewhere: what is left is read again, what was typed stays. */
  async reload() { if (PAY.p && PAY.root?.isConnected) payLater('sums', 0) },
}

// ---------- matching a bank statement ----------
/** `rows` is null until something was read. `open`: the lines that are unfolded. */
const BANK = { text: '', rows: null }
const markName = { sure: 'paid', check: 'overdue', none: 'overdue', done: '' }
const matchHolds = () => !!BANK.rows
function drawMatch(parts, box) {
  // Only the same page drawn once more goes on with the table. Whoever left it gave it up, and its amounts are old by now.
  if (BANK.rows && (U.dropped || BANK.turn !== U.turn - 1)) Object.assign(BANK, { rows: null, text: '' })
  BANK.turn = U.turn
  const close = () => go('payments')
  const head = h('div', { class: 'page-head under' }, h('h1', { class: 'clip' }, t('match.title')), h('span', { class: 'gap' }), BANK.rows && btn(t('match.other'), async () => { if (await confirmAsk(t('leave.title'), t('match.again_body'), t('leave.go'), true)) { BANK.rows = null; drawPage() } }, 'small'), icoBtn('x', t('close'), close))
  if (!BANK.rows) {
    box.replaceChildren(head, h('div', { class: 'scroll pad' }, readingBox({
      id: 'bank', rows: 11, value: BANK.text || (S.sample_texts?.bank ?? ''), placeholder: t('match.paste'), label: t('match.label'), accept: '.txt,.csv,.xlsx,.xls', go: t('match.go'), onchange: (v) => { BANK.text = v },
      ask: ({ text }) => call('read.bank', { text }), onanswer: (out) => { Object.assign(BANK, { rows: out.rows, by: out.by, skipped: out.skipped, keep: new Set(), open: new Set(), wrong: null, choices: new Map(), ask: 0, sent: null }); drawPage() },
    })))
    byId('bank-text').focus({ preventScroll: true })
    return
  }
  BANK.el = { head: h('div', { class: 'match-head' }), body: h('tbody'), foot: h('div', { class: 'form-foot' }) }
  const w = (n, key, cls = '') => h('th', { style: n && `width:${n}px`, class: cls }, key && t(`match.${key}`))
  const { out, zero, unread } = { out: 0, zero: 0, unread: [], ...BANK.skipped }
  box.replaceChildren(head, BANK.el.head,
    h('div', { class: 'scroll' },
      BANK.by === 'rules' && h('p', { class: 'notice match-note' }, svg('info'), t('read_ui.rules')),
      BANK.rows.length > 0 ? h('table', { class: 'sheet match', style: '--least:860px' }, h('thead', {}, h('tr', {}, w(50), w(96, 'day'), w(132, 'payer'), w(118, 'amount', 'num'), w(180, 'customer'), w(0, 'invoices'), w(112, 'state'))), BANK.el.body) : h('div', { class: 'empty' }, h('p', {}, t('match.none'))),
      (out + zero > 0) && h('p', { class: 'sub match-note' }, t('match.skipped', { n: out + zero })),
      unread.length > 0 && h('section', { class: 'match-note' }, h('h2', {}, t('match.unread')), unread.map((text) => h('div', { class: 'panel-row' }, h('span', { class: 'gap two' }, text), btn(t('match.by_hand'), (e) => { addBankRow(); e.currentTarget.closest('.panel-row').remove(); unread.splice(unread.indexOf(text), 1) }, 'small'))))),
    BANK.el.foot)
  paintBank()
}
function addBankRow() {
  const n = Math.max(-1, ...BANK.rows.map((r) => r.n)) + 1
  BANK.rows.push({ n, date: S.today, payer: '', amount: '', customer: null, customer_name: '', by_name: false, near: [], allocs: [], left: 0, mark: 'none', twin: false, learn: true, on: false })
  BANK.open.add(n)
  if (BANK.rows.length === 1) drawPage()
  else paintBank()
  document.querySelector(`[data-row="${n}"] [data-field="payer"]`)?.focus()
}
const invoicesText = (r) => (r.allocs.length ? r.allocs.map((a) => { const paid = moneyOf(a.amount); return paid >= a.left ? t(a.left === a.total ? 'match.whole' : 'match.whole_left', { number: a.number }) : t('match.part', { number: a.number, left: amount(a.left - paid) }) }) : [])
function paintBank() {
  const { rows, el, open } = BANK
  const count = (m) => rows.filter((r) => m.includes(r.mark)).length
  const tag = (key, n, st) => n > 0 && h('b', { class: 'st', 'data-st': st }, t(`match.${key}`, { n }))
  el.head.replaceChildren(...[tag('n_sure', count(['sure']), 'paid'), tag('n_check', count(['check', 'none']), 'overdue'), tag('n_done', count(['done']), '')].filter(Boolean))
  el.body.replaceChildren(...rows.flatMap((r) => [bankRow(r), open.has(r.n) && bankMore(r)].filter(Boolean)))
  const on = rows.filter((r) => r.on)
  el.foot.replaceChildren(btn(t('match.save', { n: on.length }), (e) => saveBank(e.currentTarget), 'fill', { id: 'bank-save', 'data-key': 'save', disabled: !on.length }), btn(t('cancel'), () => go('payments'), 'quiet', { id: 'cancel' }),
    h('p', { class: 'sub' }, on.length ? '' : t('match.pick_first')), h('div', { class: 'count' }, h('b', {}, money(on.reduce((n, r) => n + moneyOf(r.amount), 0)))))
}
function bankRow(r) {
  const wrong = BANK.wrong?.line === r.n
  const isOpen = BANK.open.has(r.n)
  const check = h('input', { type: 'checkbox', checked: r.on, disabled: !r.customer || !hasMoney(r.amount), 'aria-label': t('match.pick', { name: r.payer }), title: r.customer ? null : t('match.need_customer'), onchange: (e) => { r.on = e.target.checked; paintBank(); document.querySelector(`[data-row="${r.n}"] input`)?.focus() } })
  const names = invoicesText(r)
  return h('tr', { 'data-row': r.n, class: wrong ? 'wrong-row' : '' }, h('td', {}, check), h('td', {}, shortDay(r.date)), h('td', {}, h('span', { class: 'two' }, r.payer)), h('td', { class: 'num strong' }, shown(r.amount)),
    h('td', {}, r.customer ? h('span', { class: 'two' }, r.customer_name) : r.near.length ? select([['', t('match.which')], ...r.near.map((c) => [c.id, c.name]), ['other', t('match.other_customer')]], '', (v) => (v === 'other' ? unfold(r) : bankCustomer(r, Number(v), r.near.find((c) => String(c.id) === v)?.name)), { 'aria-label': t('match.customer'), style: 'height:32px' }) : btn(t('match.pick_customer'), () => unfold(r), 'small')),
    h('td', {}, h('button', { class: 'bank-open', type: 'button', 'aria-expanded': isOpen, 'aria-label': t('match.edit', { name: r.payer }), onclick: () => (isOpen ? (BANK.open.delete(r.n), paintBank()) : unfold(r)) }, h('span', { class: 'two' }, [...names, r.left > 0 && r.customer && t('match.credit', { amount: amount(r.left) })].filter(Boolean).join(', ') || (r.mark === 'done' ? '' : t('match.no_invoice'))), svg('down', 14)), wrong && h('p', { class: 'bad', role: 'alert' }, t(BANK.wrong.key, BANK.wrong.vars))),
    h('td', {}, h('span', { class: 'st', 'data-st': markName[r.mark] }, t(`match.mark_${r.mark}`)), r.twin && h('p', { class: 'sub' }, t('match.twin'))))
}
async function unfold(r) {
  BANK.open.add(r.n)
  paintBank()
  if (r.customer) await readChoices(r)
  document.querySelector(`[data-more="${r.n}"] input`)?.focus()
}
/** Every open invoice of the customer, so that the money can go to another one. */
async function readChoices(r) {
  if (BANK.choices.has(r.customer)) return
  try { const { open } = await call('pays.blank', { customer: r.customer }); BANK.choices.set(r.customer, open); paintBank() } catch (e) { sayError(e) }
}
function bankMore(r) {
  const who = customerCombo({ value: r.customer_name, onpick: (id, name) => bankCustomer(r, id, name), onclear: () => bankCustomer(r, null, '') })
  const change = (key) => (e) => { r[key] = e.target.value }
  const open = [...new Map([...(BANK.choices.get(r.customer) ?? []), ...r.allocs.map((a) => ({ id: a.invoice, number: a.number, left: a.left, total: a.total }))].map((o) => [o.id, o])).values()]
  const allocated = (o) => r.allocs.find((a) => a.invoice === o.id)?.amount ?? ''
  const setAlloc = (o) => (e) => {
    const v = typed(e.target.value)
    r.allocs = r.allocs.filter((a) => a.invoice !== o.id)
    if (hasMoney(v)) r.allocs.push({ invoice: o.id, number: o.number, amount: v, left: o.left, total: o.total })
    BANK.keep.add(r.n)
    bankMatch()
  }
  return h('tr', { class: 'bank-more', 'data-more': r.n }, h('td', { colspan: 7 }, h('div', { class: 'bank-edit' },
    h('div', { class: 'stack' }, field(t('match.customer'), who), field(t('match.payer'), h('input', { value: r.payer, 'data-field': 'payer', oninput: change('payer'), onchange: bankMatch })), field(t('match.day'), h('input', { type: 'date', value: r.date, oninput: change('date'), onchange: bankMatch })), field(t('match.amount'), number(r.amount, (v) => { r.amount = v }, { onchange: bankMatch })),
      r.customer && !r.by_name && r.payer.trim() && h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: r.learn, onchange: (e) => { r.learn = e.target.checked } }), t('match.learn', { payer: r.payer }))),
    h('div', {}, h('p', { class: 'sub' }, t('match.invoices')), open.length ? open.map((o) => h('div', { class: 'panel-row' }, h('span', { class: 'gap' }, o.number, h('span', { class: 'sub' }, ` ${t('match.left', { amount: amount(o.left) })}`)), number(allocated(o), () => {}, { placeholder: '0', 'aria-label': t('pay.applied_to', { number: o.number }), style: 'width:130px;height:32px', onchange: setAlloc(o) }))) : h('p', { class: 'sub', style: 'padding:8px 0' }, t(r.customer ? 'pay.nothing_open' : 'match.need_customer'))))))
}
async function bankCustomer(r, id, name) {
  Object.assign(r, { customer: id, customer_name: name ?? '', allocs: [], on: !!id && hasMoney(r.amount) })
  if (id) r.near = []
  BANK.keep.delete(r.n)
  if (id && BANK.open.has(r.n)) await readChoices(r)
  await bankMatch()
}
/** What each line leaves for the next one of the same customer is worked out again. The person's own choices of lines stay. */
async function bankMatch() {
  const mine = ++BANK.ask
  BANK.wrong = null
  try {
    const { rows } = await call('pays.match', { rows: BANK.rows, keep: [...BANK.keep] })
    if (mine !== BANK.ask || !BANK.rows) return
    const on = new Map(BANK.rows.map((r) => [r.n, r.on]))
    BANK.rows = rows.map((r) => ({ ...r, on: !!r.customer && hasMoney(r.amount) && on.get(r.n) }))
    if (BANK.el.body.isConnected) drawAround(paintBank)
  } catch (e) { sayError(e) }
}
async function saveBank(button) {
  const rows = BANK.rows.filter((r) => r.on), text = JSON.stringify(rows)
  if (BANK.sent !== text) Object.assign(BANK, { sent: text, once: once() })
  const out = await work(async () => {
    const got = await call('pays.batch', { rows, once: BANK.once })
    if (got.ok) { Object.assign(BANK, { rows: null, text: '' }); await load() }
    return got
  }, button)
  if (!out) return
  if (out.ok) { await go('payments', { force: true }); return sayDone(t('match.saved', { n: out.n }), out.undo) }
  Object.assign(BANK, { wrong: out, sent: null })
  paintBank()
  document.querySelector(`[data-row="${out.line}"]`)?.scrollIntoView({ block: 'center' })
}
const MATCH = { draw: drawMatch, holds: matchHolds }

SCREENS.payments = listScreenOf(PAYS, paymentDetail, ([, second, third]) => (second === 'match' ? MATCH : second === 'new' || third === 'edit' ? SCREENS.pay_one : null))

recurringScreen()

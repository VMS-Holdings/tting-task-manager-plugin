// Customers and items: two lists, and a sheet for each of them.
const { bookView, openCustomer, openItem } = (() => {
const v = { list: 'customers', words: '', hidden: false }
let frame = null

// ---------- the lists ----------
function draw() {
  const place = byId('view-book')
  if (frame?.lang !== lang) frame = build()
  if (!place.contains(frame.el)) place.replaceChildren(frame.el)
  frame.which.replaceChildren(tabset(t('book.which'), v.list, [['customers', t('book.customers')], ['items', t('book.items')]], (x) => { v.list = x; v.hidden = false; still(draw) }, (x) => 'book-' + x))
  const customers = v.list === 'customers', all = S[v.list]
  frame.add.replaceChildren(btn([svg('plus'), t(customers ? 'book.customer_new' : 'book.item_new')], () => customers ? openCustomer() : openItem(), 'accent', { id: customers ? 'customer-new' : 'item-new' }))
  frame.search.hidden = !all.length
  drawList()
  mark()
}
function build() {
  const f = { lang, which: h('div'), add: h('div'), list: h('section', { class: 'card', id: 'book-list' }) }
  // Kept as it is while the lists change under it: a letter may be half composed.
  f.search = h('input', { type: 'search', class: 'search', id: 'book-search', autocomplete: 'off', placeholder: t('book.search'), 'aria-label': t('book.search'), value: v.words, oninput: (e) => { v.words = e.target.value; drawList() } })
  f.el = h('div', {}, h('div', { class: 'bar' }, f.which, h('span', { class: 'gap' }), f.search, f.add), f.list)
  return f
}
function drawList() {
  const customers = v.list === 'customers', all = S[v.list], table = customers ? customerTable : itemTable
  if (!all.length) return frame.list.replaceChildren(h('div', { class: 'empty' }, h('p', {}, t(customers ? 'book.customers_empty' : 'book.items_empty')), S.empty && h('div', { class: 'acts' }, btn(t('sample.load'), loadSample, '', { id: 'book-sample' }))))
  const looking = v.words.trim() !== '', found = all.filter((x) => fits([x.name, x.spec, x.contact].filter(Boolean).join(' '), v.words))
  const some = found.filter((x) => !x.hidden), hidden = found.filter((x) => x.hidden), open = v.hidden || looking
  frame.list.replaceChildren(...[
    some.length > 0 && table(some),
    looking && !found.length && h('p', { class: 'empty' }, t(customers ? 'receive.no_match' : 'book.no_item')),
    hidden.length > 0 && h('button', { class: 'unfold', type: 'button', id: 'book-hidden', 'aria-expanded': String(open), disabled: looking, onclick: () => { v.hidden = !v.hidden; still(drawList) } }, svg('open', 14), t('book.hidden', { n: hidden.length })),
    hidden.length > 0 && open && table(hidden, true),
  ].filter(Boolean))
}
const termText = (x) => x.kind === 'days' ? t('customer.after_days', { n: x.days }) : t('customer.term_month')
const cell = (label, inside, cls = '') => h('td', { class: cls + (inside == null ? ' none' : ''), 'data-label': label }, inside ?? '-')
const heads = (list) => h('thead', {}, h('tr', {}, list.map(([label, cls]) => h('th', { scope: 'col', class: cls }, label))))
function customerTable(rows, dim) {
  return h('table', { class: 'list cards paired' + (dim ? ' dim' : '') },
    heads([[t('customer.name')], [t('customer.contact')], [t('customer.phone')], [t('customer.term')], [t('customer.discount'), 'num'], [t('customer.limit'), 'num'], [t('customer.balance'), 'num']]),
    h('tbody', {}, rows.map((c) => h('tr', { 'data-id': `customer-${c.id}`, 'data-open': true, onclick: () => openCustomer({ id: c.id }) },
      h('td', { class: 'head' }, h('button', { class: 'link', type: 'button', id: 'customer-' + c.id }, c.name)),
      cell(t('customer.contact'), c.contact || null), cell(t('customer.phone'), c.phone || null, 'whole'), cell(t('customer.term'), termText(c.term), 'whole'),
      cell(t('customer.discount'), c.discount ? rateText(c.discount) : null, 'num'), cell(t('customer.limit'), c.limit == null ? null : money(c.limit), 'num'),
      cell(t('customer.balance'), c.balance < 0 ? h('span', {}, h('span', { class: 'sub' }, t('receive.prepaid') + ' '), money(-c.balance)) : money(c.balance), 'num')))))
}
function itemTable(rows, dim) {
  return h('table', { class: 'list cards paired' + (dim ? ' dim' : '') },
    heads([[t('item.name')], [t('item.spec')], [t('item.unit')], [t('item.price'), 'num'], [t('book.last_sold'), 'num']]),
    h('tbody', {}, rows.map((i) => h('tr', { 'data-id': `item-${i.id}`, 'data-open': true, onclick: () => openItem({ id: i.id }) },
      h('td', { class: 'head' }, h('button', { class: 'link', type: 'button', id: 'item-' + i.id }, i.name), i.no_tax && h('span', { class: 'tag' }, t('item.no_tax'))),
      cell(t('item.spec'), i.spec || null), cell(t('item.unit'), i.unit || null), cell(t('item.price'), i.price == null ? null : priceText(i.price), 'num'), cell(t('book.last_sold'), i.last_sold && dayText(i.last_sold), 'num')))))
}

// ---------- what both sheets do ----------
const NUMBERS = { limit: 'bad.number', opening: 'bad.number', price: 'bad.number', discount: 'bad.percent' }
const notNumbers = (s) => Object.fromEntries(Object.entries(NUMBERS).filter(([k]) => Number.isNaN(s[k])).map(([k, key]) => [k, { key }]))
function endButtons(kind, one, sheet) {
  if (!one) return null
  const hide = async (on) => {
    if (!await run(() => call(kind + '.hide', { ids: [one.id], on }))) return
    if (topSheet() === sheet()) shutSheet()
    say(t(on ? 'book.hid' : 'book.saved'))
  }
  const drop = async () => {
    const { deals } = await call(kind + '.deals', { id: one.id })
    if (deals > 0) {
      if (one.hidden) return say(t('book.has_deals', { n: deals }), { ms: 6000 })
      if (await confirmAsk(t('book.delete_' + kind), t('book.has_deals', { n: deals }), t('act.hide'))) await hide(true)
      return
    }
    if (!await confirmAsk(t('book.delete_' + kind), t('book.delete_body', { name: one.name }), t('act.delete'), true)) return
    await owned(async () => {
      if (!await run(() => call(kind + '.delete', { ids: [one.id] }))) return
      if (topSheet() === sheet()) shutSheet()
      say(t('book.deleted'))
    })
  }
  return [h('span', { class: 'gap' }), btn(t(one.hidden ? 'act.unhide' : 'act.hide'), once(() => hide(!one.hidden)), 'quiet', { id: kind + '-hide' }), btn(t('act.delete'), once(drop), 'danger quiet', { id: kind + '-delete' })]
}

// ---------- a customer ----------
const MORE = ['reg_no', 'owner', 'email', 'address', 'payers', 'limit', 'discount', 'opening', 'opening_date', 'memo']
const payersOf = (text) => [...new Set(text.split(/[,，、;\n]/).map((x) => x.trim()).filter(Boolean))]

function openCustomer({ id = null, name = '' } = {}) {
  let c = id ? customerOf(id) : null
  if (id && !c) return sayError(new Error('error.gone'))
  const from = (x) => {
    const { kind, days } = x?.term ?? S.prefs.term
    return { name: x?.name ?? name, contact: x?.contact ?? '', phone: x?.phone ?? '', kind, days: kind === 'days' ? days : 30,
      reg_no: x?.reg_no ?? '', owner: x?.owner ?? '', email: x?.email ?? '', address: x?.address ?? '', payers: (x?.payers ?? []).join(', '), limit: x?.limit ?? null, discount: x?.discount ?? null, opening: x?.opening ?? null, opening_date: x?.opening_date ?? '', memo: x?.memo ?? '' }
  }
  const s = from(c)
  const valuesOf = (x) => ({ name: x.name, contact: x.contact, phone: x.phone, term: { kind: x.kind, days: x.kind === 'days' ? x.days : 0 }, reg_no: x.reg_no, owner: x.owner, email: x.email, address: x.address, payers: payersOf(x.payers), limit: x.limit, discount: x.discount, opening: x.opening, opening_date: x.opening_date || null, memo: x.memo })
  let more = false, sheet, rest, unfold, after
  const recent = h('div', { class: 'recent' })
  let read = null

  const showMore = (on) => { more = on; rest.hidden = !on; unfold.setAttribute('aria-expanded', String(on)) }
  function drawAfter() {
    const same = !c || Number.isNaN(s.opening) || (s.opening ?? 0) === (c.opening ?? 0)
    after.hidden = same
    after.textContent = same ? '' : t('customer.opening_change', { before: money(c.balance), after: money(c.balance - (c.opening ?? 0) + (s.opening ?? 0)) })
  }
  async function readRecent() {
    if (!c || read === S.rev) return
    const mine = read = S.rev
    try {
      const { rows } = await call('sales.list', { customer_id: c.id, limit: 5 })
      if (mine !== read) return
      recent.replaceChildren(h('h3', {}, t('book.recent')), rows.length
        ? h('ul', {}, rows.map((r) => h('li', { 'data-id': `recent-${r.id}` }, h('button', { type: 'button', class: 'pickrow', 'data-key': 'recent-' + r.id, onclick: () => openSale(r.id) }, h('span', { class: 'who' }, dayText(r.date), ' ', h('span', { class: 'sub' }, r.more > 0 ? t('sales.and_more', { name: r.title, n: r.more }) : r.title)), ' ', h('span', { class: 'num' }, money(r.total))))))
        : h('p', { class: 'hint' }, t('book.recent_none')))
    } catch (e) { read = null; sayError(e) }
  }
  async function toLedger() {
    await closeSheet()
    if (!SHEETS.includes(sheet)) goTab('receive', { customer_id: c.id })
  }
  function make() {
    const days = h('span', { class: 'after', hidden: s.kind !== 'days' }, numBox(s.days, 0, (n) => { s.days = n }, { 'aria-label': t('customer.days'), id: 'customer-days' }))
    const term = h('span', { class: 'term2' }, select(s.kind, [['days', t('customer.term_days')], ['next_month_end', t('customer.term_month')]], (k) => { s.kind = k; days.hidden = k !== 'days' }, { id: 'customer-term' }), days)
    const text = (key, extra) => field(key, t('customer.' + key), textBox(s, key, extra))
    after = h('p', { class: 'outcome', 'aria-live': 'polite', hidden: true })
    const memo = h('textarea', { rows: 3, value: s.memo, oninput: (e) => { s.memo = e.target.value } })
    rest = h('div', { id: 'customer-rest', hidden: !more },
      h('div', { class: 'pair' }, text('reg_no'), text('owner')), text('email', { inputmode: 'email' }), text('address'),
      field('payers', t('customer.payers'), textBox(s, 'payers'), h('span', { class: 'hint' }, t('customer.payers_hint'))),
      h('div', { class: 'pair' },
        field('limit', t('customer.limit'), moneyBox(s.limit, (n) => { s.limit = n }), h('span', { class: 'hint' }, t('customer.limit_hint'))),
        field('discount', t('customer.discount'), numBox(s.discount, 2, (n) => { s.discount = n }))),
      h('div', { class: 'pair' },
        // A phone's number keys have no minus.
        field('opening', t('customer.opening'), moneyBox(s.opening, (n) => { s.opening = n; drawAfter() }, { inputmode: 'text' })),
        field('opening_date', t('customer.opening_date'), dateBox(s.opening_date, { typed: (d) => { s.opening_date = d } }))),
      after, h('p', { class: 'hint' }, t('customer.opening_hint')),
      field('memo', t('customer.memo'), memo))
    unfold = h('button', { class: 'unfold', type: 'button', id: 'customer-more', 'aria-expanded': String(more), 'aria-controls': 'customer-rest', onclick: () => showMore(!more) }, svg('open', 14), t('customer.more'))
    drawAfter()
    readRecent()
    return [
      c && h('div', { class: 'owes' }, h('span', { class: 'sub' }, c.balance < 0 ? t('top.prepaid') : t('customer.balance')), h('b', {}, money(Math.abs(c.balance))), h('span', { class: 'gap' }), SHEETS.length < 2 && btn(t('book.see_ledger'), toLedger, 'small', { id: 'customer-ledger' })),
      text('name', { id: 'customer-name', 'data-first': !c }),
      h('div', { class: 'pair' }, text('contact'), text('phone', { inputmode: 'tel' })),
      field('term', t('customer.term'), term, c && h('span', { class: 'hint' }, t('customer.term_hint'))),
      h('div', { class: 'field' }, unfold), rest,
      c && recent,
    ]
  }
  async function save() {
    const wrong = { ...notNumbers(s), ...(s.kind === 'days' && (s.days == null || Number.isNaN(s.days)) && { term: { key: 'bad.term_days' } }) }
    if (Object.keys(wrong).length) return refuse(wrong)
    const now = valuesOf(s)
    const out = await run(() => call('customer.save', c ? { id: c.id, ...newIn(now, valuesOf(sheet.base)) } : now))
    if (!out || topSheet() !== sheet) return
    if (out.wrong) return refuse(out.wrong)
    shutSheet()
    say(t('book.saved'))
  }
  /** What is wrong must be in sight, also when it is under "more". */
  function refuse(wrong) {
    if (Object.keys(wrong).some((k) => MORE.includes(k))) showMore(true)
    showBad(wrong)
  }
  async function renew() {
    const now = customerOf(id)
    if (!now) throw new Error('error.gone')
    return () => {
      c = now
      const both = merge(s, sheet.base, from(c))
      drawSheets()
      if (both) sayBoth()
      return both
    }
  }
  sheet = openSheet({ id: 'customer', place: c && `customer-${c.id}`, title: () => t(id ? 'book.customer_edit' : 'book.customer_new'), state: s, make, submit: save, renew: id && renew, gone: 'gone.customer',
    foot: () => [btn(t('act.save'), null, 'accent', { type: 'submit', id: 'customer-save' }), endButtons('customer', c, () => sheet)] })
}

// ---------- an item ----------
function openItem({ id = null } = {}) {
  let i = id ? itemOf(id) : null
  if (id && !i) return sayError(new Error('error.gone'))
  const from = (x) => ({ name: x?.name ?? '', spec: x?.spec ?? '', unit: x?.unit ?? '', price: x?.price ?? null, no_tax: !!x?.no_tax })
  const s = from(i)
  const text = (key, extra) => field(key, t('item.' + key), textBox(s, key, extra))
  const sheet = openSheet({ id: 'item', place: i && `item-${i.id}`, title: () => t(id ? 'book.item_edit' : 'book.item_new'), state: s, gone: 'gone.item',
    renew: id && (async () => {
      const now = itemOf(id)
      if (!now) throw new Error('error.gone')
      return () => {
        i = now
        const both = merge(s, sheet.base, from(i))
        drawSheets()
        if (both) sayBoth()
        return both
      }
    }),
    make: () => [
      text('name', { id: 'item-name', 'data-first': !i }),
      h('div', { class: 'pair' }, text('spec'), text('unit')),
      field('price', t('item.price'), priceBox(s.price, (n) => { s.price = n }), h('span', { class: 'hint' }, t('item.price_hint'))),
      h('div', { class: 'field' }, tick(s.no_tax, [t('item.no_tax'), h('span', { class: 'hint' }, t('item.no_tax_hint'))], (on) => { s.no_tax = on })),
      i && h('p', { class: 'hint field' }, `${t('book.last_sold')}: ${i.last_sold ? dayText(i.last_sold) : '-'}`),
    ],
    foot: () => [btn(t('act.save'), null, 'accent', { type: 'submit', id: 'item-save' }), endButtons('item', i, () => sheet)],
    submit: async () => {
      const wrong = notNumbers(s)
      if (Object.keys(wrong).length) return showBad(wrong)
      const out = await run(() => call('item.save', i ? { id: i.id, ...newIn(s, sheet.base) } : { ...s }))
      if (!out || topSheet() !== sheet) return
      if (out.wrong) return showBad(out.wrong)
      shutSheet()
      say(t('book.saved'))
    } })
}
return { bookView: { draw, list: () => v.list, enter: ({ list = v.list } = {}) => { Object.assign(v, { list, words: '' }); if (frame) frame.search.value = '' } }, openCustomer, openItem }
})()

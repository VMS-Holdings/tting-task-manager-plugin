// What stays: vendors, items, their prices and the stock of each item. The dialogs here are used by the other screens too.
const BOOKS = { vendors: { q: '', hidden: false, pages: 1 }, items: { q: '', hidden: false, category: '', pages: 1 } }
const openVendor = (id) => go(`vendors/${id}`)
const openItem = (id) => go(`items/${id}`)

// ---------- a dialog that is a form ----------
/**
 * `fields`: { key, label, kind, value, required, options, rows, list, hint }, two side by side as { pair: [a, b] }, or anything as { node }.
 * `kind` is one of KINDS, or select · check · area. `save(values)` may throw: the reason shows in the dialog and what was typed stays.
 */
function formDialog({ title, fields, save, ok = t('save'), note, foot = [], big = false }) {
  const inputs = [], problem = h('p', { class: 'why', role: 'alert' })
  let typed = false, busy = false
  const build = (f) => {
    if (f.pair) return h('div', { class: 'pairs' }, f.pair.map(build))
    if (f.node) return f.node
    const k = KINDS[f.kind], id = `form-${f.key}`
    const node = f.kind === 'select' ? h('select', { id }, f.options.map(([v, text]) => h('option', { value: v, selected: v === (f.value ?? '') }, text)))
      : f.kind === 'check' ? h('input', { id, type: 'checkbox', checked: f.value })
        : f.kind === 'area' ? h('textarea', { id, rows: f.rows ?? 3, maxlength: f.most ?? 2000, value: f.value ?? '' })
          : h('input', { id, type: f.kind === 'day' ? 'date' : 'text', class: k.number ? 'num' : '', inputmode: k.number ? 'decimal' : null, maxlength: f.most ?? 120, autocomplete: 'off', value: k.write(f.value), list: f.list ? `${id}-list` : null })
    inputs.push({ ...f, node })
    if (f.kind === 'check') return h('label', { class: 'pair' }, node, f.label)
    return labelled(f.label, node, f.list && h('datalist', { id: `${id}-list` }, f.list.map((x) => h('option', { value: x }))), f.hint && h('span', { class: 'hint' }, f.hint))
  }
  const fail = (text, node) => { problem.textContent = text; node?.setAttribute('aria-invalid', 'true'); node?.focus() }
  const submit = async () => {
    if (busy) return
    const values = {}
    problem.textContent = ''
    for (const { key, kind, node, required } of inputs) {
      node.removeAttribute('aria-invalid')
      values[key] = kind === 'check' ? node.checked : KINDS[kind] ? KINDS[kind].read(node.value) : node.value.trim()
      if (Number.isNaN(values[key])) return fail(t('error.number'), node)
      if (required && (values[key] == null || values[key] === '')) return fail(t('form.required'), node)
    }
    busy = true
    button.disabled = true
    try {
      const after = await save(values)
      typed = false
      close()
      await reload()
      if (typeof after === 'function') await after()
    } catch (e) { fail(errorText(e)) } finally { busy = false; button.disabled = false }
  }
  const button = btn(ok, submit, 'fill', { id: 'dialog-ok' })
  const body = [note && h('p', { class: 'hint' }, note), fields.filter(Boolean).map(build), problem]
  const { close, box } = dialog({ title, big, body, foot: [button, btn(t('cancel'), () => close(), 'quiet'), foot.length > 0 && h('span', { class: 'gap' }), foot].flat().filter(Boolean), asks: () => typed })
  box.addEventListener('input', () => { typed = true })
  box.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing && !e.defaultPrevented && e.target.matches('input:not([type=checkbox])')) { e.preventDefault(); submit() } })
  return { close, fail, box }
}
/** A field of a form that finds a vendor or an item. `get()` gives the chosen { id, name }, or null. */
function pickField(label, value, find, { make, makeKey = 'order.make_vendor', id, placeholder } = {}) {
  let now = value
  const node = h('span', { class: 'picked' })
  const take = (r) => { now = { id: r.id, name: r.name, unit: r.unit }; draw(); node.dispatchEvent(new Event('input', { bubbles: true })); const all = [...(node.closest('.dialog')?.querySelectorAll('input, select, textarea, footer button') ?? [])]; all[all.indexOf(node.querySelector('input')) + 1]?.focus() }
  const draw = () => node.replaceChildren(finder({ id, label, placeholder, value: now?.name ?? '', find, text: (r) => [r.name, r.code || r.tax_id], choose: take, make, makeKey }))
  draw()
  return { node, get: () => now }
}

// ---------- fields of a book that save by themselves ----------
const bookAt = (method, x, field) => ({ key: `${method}:${x.id}:${field}`, value: x[field], save: (now, force, was = x[field]) => call(method, { id: x.id, [field]: now, ...(force ? {} : { was: { [field]: was } }) }) })
function bookField(method, x, field, kind, { label = t(`fields.${field}`), ...props } = {}) {
  const at = bookAt(method, x, field)
  return kv(label, cell(at, kind, label, props), noteOf(at, kind))
}
const bookPick = (method, x, field, options, label) => kv(label, pick(bookAt(method, x, field), options, label), noteOf(bookAt(method, x, field)))
function bookCheck(method, x, field, label) {
  const at = bookAt(method, x, field)
  return h('label', { class: 'pair' }, h('input', { type: 'checkbox', checked: x[field], onchange: (e) => saveAt(at, e.target.checked, false, null) }), label)
}
function bookArea(method, x, field, label) {
  const at = bookAt(method, x, field)
  return h('div', { class: 'field' }, h('label', { for: `area-${field}` }, label), areaCell(at, label, { id: `area-${field}`, rows: 2 }), noteOf(at))
}
/** Not used any more, or gone. What is in a document can only be hidden. */
const bookMenu = (kind, x) => (e) => menu(e.currentTarget, [
  { text: t(x.hidden ? 'books.use_again' : 'books.hide'), icon: x.hidden ? 'undo' : 'minus', run: () => run(async () => { await call(`${kind}.hide`, { id: x.id, on: !x.hidden }); say(t(x.hidden ? 'books.used_again' : 'books.hidden_now', { name: x.name }), { act: [t('undo'), () => run(() => call(`${kind}.hide`, { id: x.id, on: x.hidden }))] }) }) },
  { text: t('delete'), icon: 'trash', danger: true, why: x.used && t('books.why_used'), run: async () => { if (await confirmAsk(t('books.delete_title', { name: x.name }), t(`${kind}.delete_body`), t('delete'), true)) run(async () => { await call(`${kind}.delete`, { id: x.id }); say(t('books.deleted', { name: x.name })); go(kind) }) } },
])
function booksBar(kind, make, more = []) {
  const at = BOOKS[kind]
  return h('div', { class: 'bar' }, make, searchBox(`${kind}-search`, at.q, t(`${kind}.search`), (q) => Object.assign(at, { q, pages: 1 })), more, h('span', { class: 'gap' }),
    btn(t('books.show_hidden'), () => { Object.assign(at, { hidden: !at.hidden, pages: 1 }); reload() }, 'small', { 'aria-pressed': at.hidden }))
}
const clearBooks = (kind) => { Object.assign(BOOKS[kind], { q: '', category: '', pages: 1 }); const box = byId(`${kind}-search`); if (box) box.value = ''; TYPED.field = null; return reload() }
const hiddenMark = (x) => x.hidden && pill('none', t('books.hidden'))

// ---------- vendors ----------
SCREENS.vendors = {
  read: () => { const { q, hidden, pages } = BOOKS.vendors; return pagesOf('vendors.list', { q, hidden }, pages) },
  draw(d) {
    const { q, hidden } = BOOKS.vendors
    const make = (cls) => btn(t('vendors.new'), () => vendorDialog(), cls, { id: 'new-vendor' }), table = btn(t('books.from_table'), () => openRead({ kind: 'vendors' }))
    if (!d.n && !q && !hidden) return emptyState(t('vendors.empty'), t('vendors.empty_body'), [make('fill'), btn(t('catalog.read_prices'), () => openRead({ kind: 'prices' })), table])
    const says = (v) => [v.contact, v.phone || v.email].filter(Boolean).join(' · ')
    const list = narrow() ? h('div', { class: 'board' }, d.rows.map((v) => h('article', { class: 'item opens', 'data-id': v.id, onclick: pressRow(() => openVendor(v.id)) }, h('span', {}, h('button', { class: 'open clip', type: 'button', onclick: () => openVendor(v.id) }, h('b', {}, v.name)), h('b', { class: 'num' }, fmt.money(v.owed))), h('span', { class: 'hint' }, h('span', { class: 'clip' }, says(v) || '-'), h('span', {}, t('vendors.open_n', { n: v.open_orders }))))))
      : h('div', { class: 'box' }, h('table', { class: 'tbl' }, h('thead', {}, h('tr', {}, h('th', {}, t('fields.name')), h('th', {}, t('vendors.contact')), h('th', { class: 'num' }, t('vendors.open')), h('th', { class: 'num' }, t('vendors.owed')), h('th', { class: 'num' }, t('orders.fact_on_time')))),
        h('tbody', {}, d.rows.map((v) => h('tr', { class: 'opens', 'data-id': v.id, onclick: pressRow(() => openVendor(v.id)) }, h('td', { class: 'name' }, h('span', { class: 'pills' }, h('button', { class: 'open two', type: 'button', onclick: () => openVendor(v.id) }, v.name), hiddenMark(v), sampleMark(v))), h('td', {}, h('span', { class: 'two' }, says(v) || '-')), h('td', { class: `num${v.open_orders ? '' : ' zero'}` }, comma(v.open_orders)), h('td', { class: `num${v.owed ? v.owed < 0 ? ' neg' : '' : ' zero'}` }, fmt.money(v.owed)), h('td', { class: 'num' }, fmt.rate(v.on_time)))))))
    return [booksBar('vendors', make('fill'), table), d.n ? [list, tailOf(d.rows.length, d.n, () => { BOOKS.vendors.pages++; reload() })] : emptyState(t('nothing_found'), null, [btn(t('orders.clear'), () => clearBooks('vendors'))])]
  },
}
SCREENS['vendors.one'] = {
  read: (id) => call('vendors.get', { id }),
  draw({ vendor: v, prices, orders, bills }) {
    const field = (name, kind = 'text', more) => bookField('vendors.save', v, name, kind, more)
    return [h('div', { class: 'bar' }, backTo('vendors', t('tabs.vendors')), whyBtn(t('vendors.order'), v.hidden && t('vendors.why_hidden'), (e) => run(async () => { const { order } = await call('orders.create', { vendor_id: v.id }); ORDER.focus = 'line-add'; go(`orders/${order.id}`) }, e.currentTarget), 'fill', { id: 'vendor-order' }),
      btn(t('catalog.read_prices'), () => openRead({ kind: 'prices', vendor_id: v.id })), btn([t('more'), svg('down')], bookMenu('vendors', v), 'quiet', { 'aria-haspopup': 'menu' })),
    h('div', { class: 'doc' }, h('section', { class: 'paper', 'data-id': `v${v.id}` }, h('div', { class: 'title' }, h('h1', { class: 'two' }, v.name), hiddenMark(v), sampleMark(v)),
      h('div', { class: 'kvs' }, field('name', 'text', { maxlength: 120 }), field('contact', 'text', { label: t('vendors.contact_name') }), field('email', 'text', { label: t('vendors.email') }), field('phone', 'text', { label: t('vendors.phone') }), field('tax_id', 'text', { label: t('vendors.tax_id') }), bookPick('vendors.save', v, 'terms', termOptions(v.terms), t('fields.terms')), kv(t('vendors.address'), areaCell(bookAt('vendors.save', v, 'address'), t('vendors.address'), { maxlength: 500, id: 'vendor-address' }), noteOf(bookAt('vendors.save', v, 'address'))),
        kv(t('vendors.remind'), h('span', { class: 'pair' }, bookCheck('vendors.save', v, 'remind', t('on')), v.remind && [cell(bookAt('vendors.save', v, 'remind_days'), 'int', t('vendors.remind_days'), { maxlength: 2 }), t('vendors.days_before')]), noteOf(bookAt('vendors.save', v, 'remind_days'), 'int'))),
      bookArea('vendors.save', v, 'note', t('books.note')), priceTable(prices, { vendor: v })),
    h('aside', { class: 'beside' }, h('dl', { class: 'figures' }, [['vendors.owed', fmt.money(v.owed)], ['vendors.open', comma(v.open_orders)], ['orders.fact_on_time', fmt.rate(v.on_time)]].map(([k, text]) => h('div', {}, h('dt', {}, t(k)), h('dd', {}, text)))),
      besideList(t('vendors.orders'), orders, (o) => [o.number, whenOf(o), fmt.money(o.total), orderPills(o), () => openOrder(o.id)], t('vendors.no_orders')), besideList(t('tabs.bills'), bills, (b) => [b.number || t('bill_state.draft'), fmt.day(b.due), fmt.money(b.left), billPill(b), () => go(`bills/${b.id}`)], t('vendors.no_bills'))))]
  },
}
const besideList = (title, rows, of, none) => h('section', {}, h('h2', {}, title), rows.length ? h('ul', { class: 'rows' }, rows.map((x) => { const [name, when, sum, pills, run] = of(x); return h('li', { 'data-id': `${name}-${x.id}` }, h('button', { type: 'button', onclick: run }, h('span', {}, h('b', { class: 'clip' }, name), h('b', { class: 'num' }, sum)), h('span', {}, h('span', { class: 'hint' }, when), h('span', { class: 'pills' }, pills)))) })) : h('p', { class: 'hint' }, none))
/** Makes a vendor. `done(vendor)` runs with the new one; without it its page opens. */
function vendorDialog(name = '', done = null) {
  formDialog({
    title: t('vendors.new'),
    fields: [{ key: 'name', label: t('fields.name'), kind: 'text', value: name, required: true }, { pair: [{ key: 'contact', label: t('vendors.contact_name'), kind: 'text' }, { key: 'phone', label: t('vendors.phone'), kind: 'text' }] }, { pair: [{ key: 'email', label: t('vendors.email'), kind: 'text' }, { key: 'tax_id', label: t('vendors.tax_id'), kind: 'text' }] },
      { key: 'address', label: t('vendors.address'), kind: 'area', rows: 2, most: 500 }, { key: 'terms', label: t('fields.terms'), kind: 'select', options: termOptions('') }],
    save: async (v) => { const { vendor, twin } = await call('vendors.save', v); if (twin) say(t('books.twin', { name: vendor.name })); return () => (done ? done(vendor) : openVendor(vendor.id)) },
  })
}

// ---------- prices of a vendor ----------
/** The same prices, seen from the vendor or from the item. */
function priceTable(prices, { vendor, item }) {
  const other = (p) => (vendor ? p.name : p.vendor), days = (p) => (p.from_day || p.to_day ? `${p.from_day ? fmt.day(p.from_day) : ''} ~ ${p.to_day ? fmt.day(p.to_day) : ''}` : '-')
  const open = (p) => priceDialog({ price: p, vendor, item })
  const add = btn(t('prices.add'), () => priceDialog({ vendor, item }), 'small', { id: 'price-add' })
  const head = h('div', { class: 'bar' }, h('h2', {}, t('prices.title')), h('span', { class: 'gap' }), add)
  if (!prices.length) return [head, h('p', { class: 'hint' }, t('prices.none'))]
  if (narrow()) return [head, h('div', { class: 'linecards' }, prices.map((p) => h('article', { class: 'item opens', 'data-id': `r${p.id}`, onclick: pressRow(() => open(p)) }, h('span', {}, h('button', { class: 'open two', type: 'button', onclick: () => open(p) }, other(p)), h('b', { class: 'num' }, fmt.moneyPrice(p.price))), h('span', { class: 'hint' }, t('prices.from_n', { qty: fmt.many(p.min_qty, p.unit) }), h('span', {}, t('need.n_days', { n: p.lead_days }))))))]
  return [head, h('div', { class: 'lines-box' }, h('table', { class: 'lines' }, h('thead', {}, h('tr', {}, h('th', {}, t(vendor ? 'fields.item_id' : 'fields.vendor')), h('th', { class: 'num' }, t('prices.min_qty')), h('th', { class: 'num' }, t('fields.price')), h('th', { class: 'num' }, t('fields.discount')), h('th', { class: 'num' }, t('need.lead')), h('th', {}, t('prices.when')))),
    h('tbody', {}, prices.map((p) => h('tr', { class: 'opens', 'data-id': `r${p.id}`, onclick: pressRow(() => open(p)) }, h('td', {}, h('button', { class: 'open two', type: 'button', onclick: () => open(p) }, other(p)), h('span', { class: 'hint' }, [p.vendor_code, vendor && p.code].filter(Boolean)[0])), h('td', { class: 'num' }, fmt.many(p.min_qty, p.unit)), h('td', { class: 'num' }, fmt.moneyPrice(p.price)), h('td', { class: `num${p.discount ? '' : ' zero'}` }, fmt.rate(p.discount)), h('td', { class: 'num' }, t('need.n_days', { n: p.lead_days })), h('td', {}, days(p)))))))]
}
function priceDialog({ price: p = null, vendor, item }) {
  const who = p || vendor ? null : pickField(t('fields.vendor'), null, findVendors, { make: vendorDialog }), what = p || item ? null : pickField(t('fields.item_id'), null, findItems(vendor?.id), { make: itemDialog, makeKey: 'order.make_item' })
  const form = formDialog({
    title: p ? (vendor ? p.name : p.vendor) : t('prices.add'),
    fields: [who && { node: labelled(t('fields.vendor'), who.node) }, what && { node: labelled(t('fields.item_id'), what.node) },
      { pair: [{ key: 'min_qty', label: t('prices.min_qty'), kind: 'qty', value: p?.min_qty ?? 1000 }, { key: 'price', label: t('fields.price'), kind: 'price', value: p?.price, required: true }] },
      { pair: [{ key: 'discount', label: t('prices.discount'), kind: 'rate', value: p?.discount ?? 0 }, { key: 'lead_days', label: t('prices.lead'), kind: 'int', value: p?.lead_days ?? 0 }] },
      { pair: [{ key: 'from_day', label: t('prices.from_day'), kind: 'day', value: p?.from_day }, { key: 'to_day', label: t('prices.to_day'), kind: 'day', value: p?.to_day }] }, { key: 'vendor_code', label: t('prices.vendor_code'), kind: 'text', value: p?.vendor_code }],
    save: async (v) => {
      const ids = { vendor_id: p?.vendor_id ?? vendor?.id ?? who.get()?.id, item_id: p?.item_id ?? item?.id ?? what.get()?.id }
      if (!ids.vendor_id || !ids.item_id) throw new Error('error.nothing_chosen')
      await call('prices.save', { ...(p && { id: p.id }), ...ids, ...v, min_qty: v.min_qty ?? 0, discount: v.discount ?? 0, lead_days: v.lead_days ?? 0 })
    },
    foot: p ? [btn(t('delete'), async () => { if (await confirmAsk(t('prices.delete_title'), t('prices.delete_body'), t('delete'), true)) { form.close(); run(async () => { await call('prices.delete', { id: p.id }); say(t('prices.deleted')) }) } }, 'danger')] : [],
  })
}

// ---------- items ----------
SCREENS.items = {
  read: () => { const { q, hidden, category, pages } = BOOKS.items; return pagesOf('items.list', { q, hidden, category }, pages) },
  draw(d) {
    const { q, hidden, category } = BOOKS.items
    const make = (cls) => btn(t('items.new'), () => itemDialog(), cls, { id: 'new-item' }), table = btn(t('books.from_table'), () => openRead({ kind: 'items' })), other = S.inventory && btn(t('items.from_inventory'), takeInventory, '', { id: 'from-inventory' })
    if (!d.n && !q && !hidden && !category) return emptyState(t('items.empty'), t('items.empty_body'), [make('fill'), table, other])
    const list = narrow() ? h('div', { class: 'board' }, d.rows.map((i) => h('article', { class: 'item opens', 'data-id': i.id, onclick: pressRow(() => openItem(i.id)) }, h('span', {}, h('button', { class: 'open clip', type: 'button', onclick: () => openItem(i.id) }, h('b', {}, i.name)), h('b', { class: 'num' }, fmt.moneyPrice(i.price ?? i.cost))), h('span', { class: 'hint' }, h('span', { class: 'clip' }, `${t('stock.on_hand')} ${fmt.many(i.stock, i.unit)}`), h('span', { class: i.forecast < 0 ? 'neg' : '' }, `${t('stock.forecast')} ${fmt.qty(i.forecast)}`)), otherStock(i))))
      : h('div', { class: 'box' }, h('table', { class: 'tbl' }, h('thead', {}, h('tr', {}, h('th', {}, t('fields.name')), h('th', { class: 'who' }, t('fields.category')), h('th', { class: 'num' }, t('stock.on_hand')), h('th', { class: 'num' }, t('stock.forecast')), h('th', { class: 'num' }, t('need.min')), h('th', {}, t('items.main_vendor')), h('th', { class: 'num' }, t('fields.price')))),
        h('tbody', {}, d.rows.map((i) => h('tr', { class: 'opens', 'data-id': i.id, onclick: pressRow(() => openItem(i.id)) }, h('td', { class: 'name' }, h('span', { class: 'pills' }, h('button', { class: 'open two', type: 'button', onclick: () => openItem(i.id) }, i.name), hiddenMark(i), sampleMark(i)), i.code && h('span', { class: 'sub' }, i.code), otherStock(i)), h('td', { class: 'who' }, i.category || '-'), h('td', { class: 'num' }, fmt.many(i.stock, i.unit)), h('td', { class: `num${i.forecast < 0 ? ' neg' : i.min != null && i.forecast < i.min ? ' low' : ''}` }, fmt.qty(i.forecast)), h('td', { class: `num${i.min == null ? ' zero' : ''}` }, fmt.qty(i.min)), h('td', {}, h('span', { class: 'two' }, i.vendor || '-')), h('td', { class: 'num' }, fmt.moneyPrice(i.price ?? i.cost)))))))
    return [booksBar('items', make('fill'), [d.categories.length > 1 && h('select', { class: 'fit', 'aria-label': t('fields.category'), onchange: (e) => { Object.assign(BOOKS.items, { category: e.target.value, pages: 1 }); reload() } }, ['', ...d.categories].map((c) => h('option', { value: c, selected: c === category }, c || t('catalog.every_category')))), btn(t('stock.use'), () => addUse(), '', { id: 'add-use' }), btn([t('more'), svg('down')], (e) => menu(e.currentTarget, [{ text: t('books.from_table'), icon: 'read', run: () => openRead({ kind: 'items' }) }, S.inventory && { text: t('items.from_inventory'), icon: 'link', run: takeInventory }]), 'quiet', { 'aria-haspopup': 'menu' })]),
      d.n ? [list, tailOf(d.rows.length, d.n, () => { BOOKS.items.pages++; reload() })] : emptyState(t('nothing_found'), null, [btn(t('orders.clear'), () => clearBooks('items'))])]
  },
}
SCREENS['items.one'] = {
  read: async (id) => { const [got, old] = await Promise.all([call('items.get', { id }), call('orders.prices', { item_id: id })]); return { ...got, old: old.items.filter((x) => x.n) } },
  draw({ item: i, prices, moves, months, old }) {
    const field = (name, kind = 'text', more) => bookField('items.save', i, name, kind, more), vendor = bookAt('items.save', i, 'vendor_id')
    const take = (v) => { byId('item-tax')?.focus(); saveAt(vendor, v.id, false, null) }
    return [h('div', { class: 'bar' }, backTo('items', t('tabs.items')), btn(t('stock.use'), () => addUse(i.id, i), 'fill', { id: 'add-use' }), btn(t('stock.count'), () => countStock(i), '', { id: 'count-stock' }), btn([t('more'), svg('down')], bookMenu('items', i), 'quiet', { 'aria-haspopup': 'menu' })),
      h('div', { class: 'doc' }, h('section', { class: 'paper', 'data-id': `i${i.id}` }, h('div', { class: 'title' }, h('h1', { class: 'two' }, i.name), hiddenMark(i), sampleMark(i)),
        h('div', { class: 'kvs' }, field('name', 'text', { maxlength: 120 }), field('code', 'text', { maxlength: 60 }), field('category', 'text', { maxlength: 60, list: 'item-categories' }), field('unit', 'text', { maxlength: 20 }), field('cost', 'price', { label: t('items.cost'), empties: true }), field('tax', 'rate', { id: 'item-tax' }),
          bookPick('items.save', i, 'billing', ['received', 'ordered'].map((b) => [b, t(`items.by_${b}`)]), t('items.billing')), kv(t('items.main_vendor'), finder({ id: 'item-vendor', label: t('items.main_vendor'), value: i.vendor ?? '', find: findVendors, text: (v) => [v.name, v.tax_id], choose: take, make: (q) => vendorDialog(q, take), makeKey: 'order.make_vendor' }), noteOf(vendor))),
        h('datalist', { id: 'item-categories' }, S.categories.map((c) => h('option', { value: c }))), bookArea('items.save', i, 'order_text', t('items.order_text')),
        itemRule(i), priceTable(prices, { item: i }), old.length > 0 && [h('div', { class: 'bar' }, h('h2', {}, t('order.prices'))), priceHistory(old, true)]),
      h('aside', { class: 'beside' }, h('dl', { class: 'figures' }, h('div', {}, h('dt', {}, t('stock.on_hand')), h('dd', {}, fmt.many(i.stock, i.unit))), h('div', {}, h('dt', {}, t('stock.coming')), h('dd', {}, fmt.qty(i.coming))), h('div', {}, h('dt', {}, t('stock.forecast')), h('dd', {}, forecastOf({ ...i, item_id: i.id, min: i.rule?.min })))), otherStock({ ...i, item_id: i.id }),
        usedBars(months, i.unit), stockMoves(i, moves)))]
  },
}
function itemRule(i) {
  const rule = i.rule
  if (!rule) return h('div', { class: 'bar' }, h('h2', {}, t('need.min_max')), h('span', { class: 'gap' }), btn(t('items.set_rule'), () => formDialog({ title: t('need.min_max'), note: t('items.rule_says'), fields: [{ pair: [{ key: 'min', label: t('need.min'), kind: 'qty', required: true }, { key: 'max', label: t('need.max'), kind: 'qty' }] }], save: ({ min, max }) => call('rules.set', { item_id: i.id, min, max: max ?? 0 }) }), 'small', { id: 'set-rule' }))
  const r = { ...rule, item_id: i.id, name: i.name, unit: i.unit }
  const one = (field) => h('div', { class: 'field' }, h('span', {}, t(`need.${field}`)), cell(ruleAt(r, field), 'qty', t(`need.${field}`)), noteOf(ruleAt(r, field), 'qty'))
  return [h('div', { class: 'bar' }, h('h2', {}, t('need.min_max')), h('span', { class: 'gap' }), btn(t('need.why'), () => needInfo(r), 'small')), h('div', { class: 'pairs three' }, one('min'), one('max'), one('multiple')),
    h('label', { class: 'pair auto' }, h('input', { type: 'checkbox', checked: rule.auto, onchange: (e) => run(() => call('rules.set', { item_id: i.id, auto: e.target.checked })) }), t('need.auto_says'))]
}
function usedBars(months, unit) {
  const most = Math.max(...months.map((m) => m.qty), 1), name = (m) => new Intl.DateTimeFormat(lang, { month: 'long', timeZone: 'UTC' }).format(dayOf(`${m}-01`))
  return h('section', {}, h('h2', {}, t('stock.used')), h('ul', { class: 'bars' }, months.map((m) => h('li', {}, h('span', {}, name(m.month)), h('span', { class: 'bar1' }, h('i', { style: `width:${(m.qty / most) * 100}%` })), h('b', { class: 'num' }, fmt.many(m.qty, unit))))))
}
function stockMoves(i, moves) {
  const text = (m) => [h('span', {}, h('b', {}, t(`stock.kind_${m.kind}`)), h('b', { class: `num${m.qty < 0 ? ' neg' : ''}` }, `${m.qty > 0 ? '+' : ''}${fmt.many(m.qty, i.unit)}`)), h('span', { class: 'hint' }, fmt.day(m.day), h('span', { class: 'clip' }, [m.ref, m.note].filter(Boolean).join(' · ')))]
  return h('section', {}, h('h2', {}, t('stock.moves')), moves.length ? h('ul', { class: 'rows' }, moves.map((m) => h('li', { 'data-id': `m${m.id}` }, m.own ? h('button', { type: 'button', onclick: () => moveDialog(m) }, text(m)) : h('div', {}, text(m))))) : h('p', { class: 'hint' }, t('stock.no_moves')))
}
/** What is written by hand can be corrected: the day, the note, and how much was used. */
function moveDialog(m) {
  const form = formDialog({
    title: t(`stock.kind_${m.kind}`), fields: [{ pair: [{ key: 'day', label: t('stock.day'), kind: 'day', value: m.day, required: true }, m.kind === 'use' ? { key: 'qty', label: t('fields.qty'), kind: 'qty', value: Math.abs(m.qty), required: true } : { node: h('span') }] }, { key: 'note', label: t('books.note'), kind: 'text', value: m.note, most: 200 }],
    save: (v) => call('stock.set', { id: m.id, ...v }),
    foot: [btn(t('delete'), () => { form.close(); run(async () => { const a = await call('stock.delete', { id: m.id }); say(t('stock.deleted'), { undo: a.undo }) }) }, 'danger')],
  })
}
/** Makes an item. `done(item)` runs with the new one; without it its page opens. */
function itemDialog(name = '', done = null) {
  const vendor = pickField(t('items.main_vendor'), null, findVendors)
  formDialog({
    title: t('items.new'),
    fields: [{ key: 'name', label: t('fields.name'), kind: 'text', value: name, required: true }, { pair: [{ key: 'code', label: t('fields.code'), kind: 'text', most: 60 }, { key: 'category', label: t('fields.category'), kind: 'text', most: 60, list: S.categories }] },
      { pair: [{ key: 'unit', label: t('fields.unit'), kind: 'text', value: t('items.unit'), most: 20 }, { key: 'cost', label: t('items.cost'), kind: 'price' }] }, { pair: [{ key: 'tax', label: t('fields.tax'), kind: 'rate', value: S.tax }, { key: 'stock', label: t('items.stock_now'), kind: 'qty' }] },
      { key: 'billing', label: t('items.billing'), kind: 'select', value: 'received', options: ['received', 'ordered'].map((b) => [b, t(`items.by_${b}`)]) }, { node: labelled(t('items.main_vendor'), vendor.node) }],
    save: async ({ stock, ...v }) => {
      const { item, twin } = await call('items.save', { ...v, tax: v.tax ?? 0, vendor_id: vendor.get()?.id ?? null })
      if (stock) await call('stock.count', { item_id: item.id, qty: stock })
      if (twin) say(t('books.twin', { name: item.name }))
      return () => (done ? done(item) : openItem(item.id))
    },
  })
}

// ---------- stock ----------
/** What was used, for one item or several at once. A day to come counts as planned. */
function addUse(item_id = null, item = null) {
  const rows = []
  const box = h('div', { class: 'uses' })
  const add = (one = null) => {
    const what = pickField(t('fields.item_id'), one, findItems(), { placeholder: t('order.find_item') })
    const row = { what, day: h('input', { type: 'date', value: rows.at(-1)?.day.value || S.today, 'aria-label': t('stock.day') }), qty: h('input', { class: 'num', type: 'text', inputmode: 'decimal', autocomplete: 'off', placeholder: t('fields.qty'), 'aria-label': t('fields.qty') }), note: h('input', { type: 'text', maxlength: 200, placeholder: t('books.note'), 'aria-label': t('books.note') }) }
    row.node = h('div', { class: 'use' }, what.node, row.day, row.qty, row.note, icoBtn('x', t('stock.drop_row'), () => { if (rows.length < 2) return; rows.splice(rows.indexOf(row), 1); row.node.remove() }))
    rows.push(row)
    box.append(row.node)
    return row
  }
  const open = (one) => {
    const first = add(one)
    formDialog({
      title: t('stock.use'), big: true, note: t('stock.use_says'), fields: [{ node: box }, { node: h('div', { class: 'acts' }, btn([svg('plus'), t('stock.add_row')], () => add().what.node.querySelector('input').focus(), 'small'), btn([svg('read'), t('stock.from_text')], () => openRead({ kind: 'uses' }), 'small quiet')) }],
      save: async () => {
        const uses = []
        for (const r of rows) {
          const it = r.what.get(), qty = KINDS.qty.read(r.qty.value)
          if (!it && qty == null) continue
          if (!it || !r.day.value || Number.isNaN(qty) || !(qty > 0)) { (!it ? r.what.node.querySelector('input') : r.day.value ? r.qty : r.day).focus(); throw new Error('error.use_row') }
          uses.push({ item_id: it.id, day: r.day.value, qty, note: r.note.value.trim() })
        }
        if (!uses.length) throw new Error('error.use_row')
        const a = await call('stock.use', { rows: uses })
        say(t('stock.used_n', { n: a.n }), { undo: a.undo })
      },
    })
    if (one) first.qty.focus()
  }
  if (!item_id || item) return open(item)
  call('items.get', { id: item_id }).then((a) => open(a.item), sayError)
}
function countStock(i) {
  formDialog({ title: t('stock.count'), note: t('stock.count_says', { name: i.name, qty: fmt.many(i.stock, i.unit) }), fields: [{ pair: [{ key: 'qty', label: t('stock.counted_qty'), kind: 'qty', required: true }, { key: 'day', label: t('stock.day'), kind: 'day', value: S.today }] }, { key: 'note', label: t('books.note'), kind: 'text', most: 200 }],
    save: async (v) => { await call('stock.count', { item_id: i.id, ...v }); say(t('stock.counted', { name: i.name, qty: fmt.many(v.qty, i.unit) })) } })
}
/** Items the inventory plugin has and this one does not. */
async function takeInventory() {
  let d
  try { d = await call('inventory.items') } catch (e) { return sayError(e) }
  const rows = d.items.filter((x) => !x.item_id)
  if (!rows.length) return say(t(d.there ? 'items.inventory_none' : 'items.inventory_gone'))
  const chosen = new Set(), withPrice = new Set()
  const boxes = rows.map((x) => {
    const price = x.price != null && h('input', { type: 'checkbox', disabled: true, onchange: (e) => (e.target.checked ? withPrice.add(x.other_id) : withPrice.delete(x.other_id)) })
    const box = h('input', { type: 'checkbox', 'aria-label': x.name, onchange: (e) => { e.target.checked ? chosen.add(x.other_id) : chosen.delete(x.other_id); if (price) { price.disabled = !e.target.checked; if (!e.target.checked) { price.checked = false; withPrice.delete(x.other_id) } } } })
    return { box, node: h('tr', { 'data-id': `n${x.other_id}` }, h('td', { class: 'pick' }, box), h('td', {}, h('span', { class: 'two' }, x.name), h('span', { class: 'hint' }, [x.detail, x.sku].filter(Boolean).join(' · '))), h('td', { class: 'num' }, fmt.qty(x.stock)), h('td', { class: 'num' }, price ? h('label', { class: 'pair end' }, price, fmt.price(x.price)) : '-')) }
  })
  formDialog({
    title: t('items.from_inventory'), big: true, note: t('items.inventory_says', { day: fmt.day(d.day) }), ok: t('items.take'),
    fields: [{ node: h('label', { class: 'pair' }, h('input', { type: 'checkbox', onchange: (e) => boxes.forEach(({ box }) => { if (box.checked !== e.target.checked) box.click() }) }), t('items.take_all')) }, { node: h('div', { class: 'box wide' }, h('table', { class: 'tbl' }, h('thead', {}, h('tr', {}, h('th', { class: 'pick' }, h('span', { class: 'away' }, t('items.take'))), h('th', {}, t('fields.name')), h('th', { class: 'num' }, t('stock.on_hand')), h('th', { class: 'num' }, t('items.inventory_price')))), h('tbody', {}, boxes.map((x) => x.node)))) }],
    save: async () => { if (!chosen.size) throw new Error('error.nothing_chosen'); const { n } = await call('inventory.take', { rows: [...chosen].map((other_id) => ({ other_id, with_price: withPrice.has(other_id) })) }); say(t('items.taken', { n })) },
  })
}

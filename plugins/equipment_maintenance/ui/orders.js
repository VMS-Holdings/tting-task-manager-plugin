// Orders to the vendors: the list, the open order with its next step, the form, and what came in.
const buying = { status: [], vendors: [], shown: 100 }
const OPEN_ORDERS = ['waiting', 'approved', 'partial', 'received']
const orderFilters = () => [buying.status, buying.vendors]
/** Money of one line: rounded to the smallest unit of the currency, half up. */
const lineMoney = (n, price) => { const k = 10 ** S.prefs.digits; return Math.round(Number(((n ?? 0) * (price ?? 0) * k).toPrecision(13))) / k }
const orderName = (o) => [o.number, nameOf('vendors', o.vendor)].filter(Boolean).join(' · ')
const orderDue = (o) => o.due && h('span', { class: o.late ? 'late' : 'sub' }, o.late && svg('late', 13), OPEN_ORDERS.includes(o.status) ? t('orders.due_by', { day: goodDay(o.due) }) : goodDay(o.due))
const letter = (name) => h('span', { class: 'art letter', 'aria-hidden': 'true' }, [...(name || '?').trim()].slice(0, 2).join(''))
function foundOrders() {
  const m = buying, words = (U.words.orders ?? '').replace(/^#/, '')
  return S.orders.filter((o) => (!m.status.length || m.status.includes(o.status)) && (!m.vendors.length || m.vendors.includes(o.vendor)) && has(words, o.number, nameOf('vendors', o.vendor), o.part_ids.map((id) => partOf(id)?.name)))
    .sort((a, b) => OPEN_ORDERS.includes(b.status) - OPEN_ORDERS.includes(a.status) || b.created - a.created)
}
VIEWS.orders = {
  head() {
    const again = () => { buying.shown = 100; redraw() }
    return [headBar('orders', { make: [t('orders.new'), () => FORMS.order({})] }), S.orders.length > 0 && filterBar('orders', orderFilters(), filterChip(t('common.status'), 'pending', enumOptions('order_status', [...OPEN_ORDERS, 'done', 'rejected', 'cancelled']), buying.status, again), filterChip(t('common.vendor'), 'orders', optionsOf('vendors'), buying.vendors, again))]
  },
  body() {
    if (!S.orders.length) return h('div', { class: 'box alone' }, nothing('other', t('orders.empty'), t('orders.empty_text'), btn(t('orders.new'), () => FORMS.order({}), 'main tall'), S.counts.to_order > 0 && btn(t('parts.to_order', { n: S.counts.to_order }), () => FORMS.drafts(), 'tall'), !S.sample && sampleBtn()))
    const found = foundOrders()
    return split('order', h('div', { class: 'scroll' }, found.length ? upTo(buying, found, (o) => listRow('order', o, { cls: 'order-row', picture: letter(nameOf('vendors', o.vendor)), mid: [rowTitle(o, orderName(o)), h('div', { class: 'who sub' }, t('orders.items_n', { n: o.items }), sampled(o))], end: [h('b', { class: 'num' }, money(o.total)), orderPill(o.status), orderDue(o)] })) : nothingFound(() => clearAll('orders', orderFilters()))), orderDetail)
  },
}

const orderStep = (o, method, args, text) => async () => { if (await act(() => call(method, { id: o.id, ...args }))) say(text) }
async function askOrder(o, method, what, danger = false) {
  if (await confirmAsk(t(`orders.${what}_title`, { name: o.number }), t(`orders.${what}_body`), t('orders.' + what), danger)) await orderStep(o, method, {}, t(`orders.${what}_said`, { name: o.number }))()
}
/** The one thing to do next in each state. */
function nextStep(o) {
  if (o.status === 'waiting') return btn([svg('done', 14), t('orders.approve')], () => askOrder(o, 'order.approve', 'approve'), 'main tall', { id: 'approve' })
  if (o.status === 'approved' || o.status === 'partial') return btn([svg('in', 14), t('orders.receive')], () => receiveForm(o), 'main tall', { id: 'receive' })
  if (o.status === 'received') return btn([svg('done', 14), t('orders.complete')], (e) => busy(e.currentTarget, orderStep(o, 'order.complete', {}, t('orders.completed', { name: o.number }))), 'main tall', { id: 'complete' })
  if (o.status === 'rejected') return btn([svg('edit', 14), t('orders.send_again')], () => FORMS.order(orderValues(o)), 'main tall', { id: 'send-again' })
  if (o.status === 'done') return btn([svg('undo', 14), t('orders.reopen')], (e) => busy(e.currentTarget, orderStep(o, 'order.reopen', {}, t('orders.reopened', { name: o.number }))), 'tall', { id: 'reopen' })
  return null
}
function orderDetail(o) {
  const waits = o.status === 'waiting' || o.status === 'rejected'
  return [
    h('div', { class: 'dhead' }, backBtn(), h('h2', {}, o.number, ' ', sampled(o)), waits && btn([svg('edit', 14), t('common.edit')], () => FORMS.order(orderValues(o)), '', { id: 'edit' }),
      moreBtn([o.status === 'partial' && { text: t('orders.finish_short'), icon: 'done', act: () => askOrder(o, 'order.complete', 'finish_short') }, o.status === 'received' && { text: t('orders.receive_fix'), icon: 'edit', act: () => receiveForm(o) }, { text: t('common.copy'), icon: 'copy', act: () => FORMS.order({ ...orderValues(o), id: undefined, version: undefined, number: '', due: null, items: o.items.map(({ part, name, vendor_code, qty, price }) => ({ part, name, vendor_code, qty, price })) }) }, o.status === 'waiting' && { text: t('orders.reject'), icon: 'x', act: () => rejectForm(o) }, ['waiting', 'approved', 'rejected'].includes(o.status) && { text: t('orders.cancel'), icon: 'trash', danger: true, act: () => askOrder(o, 'order.cancel', 'cancel', true) }])),
    h('div', { class: 'scroll' },
      h('div', { class: 'sec' }, h('div', { class: 'order-band ' + (ORDER_LOOK[o.status][0] || 'grey') }, h('div', { class: 'gap' }, orderPill(o.status), h('div', { class: 'sub' }, t('orders.about_' + o.status), o.status === 'rejected' && o.reason && h('div', { class: 'pre' }, o.reason))), nextStep(o))),
      h('div', { class: 'sec' }, h('dl', { class: 'kv' }, kv(t('common.vendor'), nameOf('vendors', o.vendor)), kv(t('common.due'), orderDue(o)), kv(t('orders.approved_at'), o.approved && when(o.approved)), o.note && h('div', { class: 'whole' }, h('dt', {}, t('common.note')), h('dd', { class: 'pre' }, o.note)))),
      h('div', { class: 'sec' }, h('h3', {}, t('orders.items')), h('div', { class: 'wide-table' }, h('table', { class: 'order-items' }, h('thead', {}, h('tr', {}, [['common.name'], ['orders.qty', 1], ['orders.got', 1], ['parts.unit_price', 1], ['orders.got_amount', 1], ['orders.amount', 1]].map(([k, r]) => h('th', { class: r ? 'right' : '' }, t(k))))),
        h('tbody', {}, o.items.map((x) => h('tr', { 'data-id': 'line' + x.id }, h('td', { class: 'wraps item-name' }, x.part != null && partOf(x.part) ? linkBtn(x.name, () => go('parts', x.part)) : x.name, x.vendor_code && h('div', { class: 'tiny' }, x.vendor_code), x.over && waits && h('div', { class: 'ambertext tiny' }, t('orders.over_short'))), h('td', { class: 'right' }, num(x.qty, 2)), h('td', { class: 'right' + (x.got >= x.qty ? ' greentext' : '') }, num(x.got, 2)), h('td', { class: 'right' }, money(x.price)), h('td', { class: 'right' }, money(x.got_amount)), h('td', { class: 'right strong' }, money(x.amount))))))),
        h('dl', { class: 'sums' }, h('div', {}, h('dt', {}, t('orders.subtotal')), h('dd', {}, money(o.sums.subtotal))), o.extras.map((x) => h('div', {}, h('dt', {}, x.name || t('orders.extra'), x.kind === 'percent' && ` (${num(x.value)}%)`), h('dd', {}, money(x.amount)))), h('div', { class: 'total' }, h('dt', {}, t('common.total')), h('dd', {}, money(o.sums.total))), o.sums.got !== 0 && h('div', { class: 'sub' }, h('dt', {}, t('orders.got_amount')), h('dd', {}, money(o.sums.got))))),
      h('div', { class: 'sec' }, h('h3', {}, t('orders.receipts')), o.receipts.length ? h('div', { class: 'receipts' }, o.receipts.map((r) => h('div', { class: 'receipt', 'data-id': 'receipt' + r.id }, h('div', { class: 'who' }, svg('in', 14), h('b', { class: 'num gap' }, when(r.at))), r.lines.map((l) => h('div', { class: 'who sub' }, h('span', { class: 'cut gap' }, byIdIn(o.items, l.item)?.name ?? '–'), h('span', { class: 'num' + (l.qty < 0 ? ' redtext' : '') }, (l.qty > 0 ? '+' : '') + num(l.qty, 2)), h('span', { class: 'num' }, money(l.price)))), r.note && h('p', { class: 'sub pre' }, r.note)))) : h('p', { class: 'sub' }, t('orders.no_receipts'))),
      h('div', { class: 'sec' }, storyBox('order', o))),
  ]
}
function rejectForm(o) {
  openForm({ title: t('orders.reject_title', { name: o.number }), v: { reason: '' }, kind: 'dialog', word: t('orders.reject'), fields: (f) => f.area('reason', t('orders.reject_why'), { first: true, hint: t('orders.reject_text') }), save: (x) => call('order.reject', { id: o.id, reason: x.reason }), done: () => say(t('orders.reject_said', { name: o.number })) })
}
/** How many came this time. It starts with what is still missing; a number below 0 corrects an earlier one. */
function receiveForm(o) {
  const v = { lines: o.items.map((x) => ({ item: x.id, qty: Math.max(0, Number((x.qty - x.got).toFixed(2))), price: x.price })), note: '' }
  const win = openForm({ title: t('orders.receive_title', { name: o.number }), v, kind: 'dialog', size: 'middle', word: t('orders.receive'),
    fields: (f) => {
      const total = h('b', { class: 'num' }), count = () => { total.textContent = money(v.lines.reduce((sum, l) => sum + lineMoney(l.qty, l.price), 0)) }, put2 = (l, key) => (e) => { l[key] = e.target.value === '' ? null : Number(e.target.value); f.touched.add('lines'); delete f.wrong.lines; count() }
      count()
      return [h('div', { class: 'come' }, h('div', { class: 'come-head tiny' }, h('span', {}, t('common.name')), h('span', { class: 'right' }, t('orders.qty')), h('span', { class: 'right' }, t('orders.got')), h('span', {}, t('orders.now_got')), h('span', {}, t('parts.unit_price'))),
        o.items.map((x, i) => h('div', { class: 'come-line', 'data-id': x.id }, h('span', { class: 'cut' }, x.name), h('span', { class: 'num right' }, num(x.qty, 2)), h('span', { class: 'num right' }, num(x.got, 2)), h('input', { class: 'input', type: 'number', step: 'any', inputmode: 'decimal', 'aria-label': t('orders.now_got_of', { name: x.name }), 'data-first': i === 0, value: v.lines[i].qty ?? '', oninput: put2(v.lines[i], 'qty') }), h('input', { class: 'input', type: 'number', step: 'any', min: 0, inputmode: 'decimal', 'aria-label': t('orders.price_of', { name: x.name }), value: v.lines[i].price ?? '', oninput: put2(v.lines[i], 'price') })))),
        f.wrong.lines && h('p', { class: 'redtext', role: 'alert' }, f.wrong.lines), h('div', { class: 'who' }, h('span', { class: 'sub gap' }, t('orders.receive_text')), t('orders.got_amount'), total), f.area('note', t('common.note'), { rows: 2 })]
    },
    save: (x) => {
      const lines = x.lines.filter((l) => l.qty), wrong = lines.length ? lines.find((l) => byIdIn(o.items, l.item).got + l.qty < 0) && t('orders.below_zero') : t('orders.nothing_got')
      if (wrong) { win.f.wrong.lines = wrong; return false }
      return call('order.receive', { id: o.id, lines, note: x.note })
    }, done: () => say(t('orders.received', { name: o.number })) })
}

const orderValues = (o) => structuredClone({ id: o.id, version: o.version, number: o.number, vendor: o.vendor, due: o.due, note: o.note, items: o.items.map(({ id, part, name, vendor_code, qty, price }) => ({ id, part, name, vendor_code, qty, price })), extras: o.extras.map(({ name, kind, value }) => ({ name, kind, value })) })
/** Asks with more than two answers. Gives the id of the pressed one, or null. */
const askOne = (title, text, choices) => new Promise((ok) => {
  let picked = null
  const win = openWindow({ title, kind: 'dialog', body: () => h('p', {}, text), closed: () => ok(picked), foot: () => [gap(), choices.map(([id, word, cls]) => btn(word, () => { picked = id; win.close(true) }, 'tall ' + (cls ?? '')))] })
})
const vendorGroups = (items, usual) => { const by = new Map(); for (const x of items) { const v = (x.part != null ? partOf(x.part)?.vendor : null) ?? usual ?? null; by.set(v, [...(by.get(v) ?? []), x]) } return by }
const askSplit = (n) => askOne(t('orders.split_title'), t('orders.split_body', { n }), [['one', t('orders.split_one')], ['split', t('orders.split_yes', { n }), 'main']])
/** A part as a line of an order: how many are proposed, and what is needed to see when it is too much. */
async function orderLine(part, facts, wish = null) {
  const p = partOf(part), d = await call('detail', { kind: 'part', id: part }).catch((e) => { console.error(e); return null })
  if (d) facts.set(part, { stock: d.counts.stock, ordered: d.counts.ordered, high: d.high })
  return { part, name: p?.name ?? d?.name ?? '', vendor_code: p?.vendor_code ?? '', qty: wish?.qty ?? (d?.suggest > 0 ? d.suggest : 1), price: wish?.price ?? p?.price ?? null }
}
FORMS.order = async (given = {}, done = null) => {
  const facts = new Map(), raw2 = given.items ?? [], fresh = given.id == null
  const items = await Promise.all(raw2.map(async (x) => x.part == null ? x : x.name ? (await orderLine(x.part, facts), x) : orderLine(x.part, facts, x)))
  let together = false
  if (fresh && given.vendor == null && raw2.length > 1) {
    const by = vendorGroups(items)
    if (by.size > 1) {
      const how = await askSplit(by.size)
      if (!how) return
      if (how === 'split') return FORMS.drafts(items.map((x) => ({ part: x.part, vendor: partOf(x.part)?.vendor ?? null, qty: x.qty, price: x.price, risk: null, order_by: null, on: true })))
      together = true
    }
  }
  const v = { number: '', vendor: null, due: null, note: '', extras: [], ...given, items }
  if (fresh) { delete v.id; delete v.version }
  v.number ??= ''
  if (fresh) v.vendor ??= items.map((x) => partOf(x.part)?.vendor).find((x) => x != null) ?? null
  const first = structuredClone(v), own = new Map(fresh ? [] : items.map((x) => [x.part, x.qty]))
  const counted = !fresh && byIdIn(S.orders, v.id)?.status === 'waiting'
  let sums = () => {}
  const touch = (f, key) => { f.touched.add(key); if (f.wrong[key]) { delete f.wrong[key]; f.win.box.querySelector(`[data-wrong="${key}"]`)?.remove() } sums() }
  const over = (x) => { const k = facts.get(x.part); if (!k || k.high == null) return null; const then = k.stock + k.ordered - (counted ? own.get(x.part) ?? 0 : 0) + (x.qty ?? 0); return then > k.high ? t('orders.over', { n: num(then, 2), high: num(k.high, 2) }) : null }
  const win = openForm({ title: t(fresh ? 'orders.form_new' : 'orders.form_edit'), v, size: 'wide', word: fresh ? t('orders.make') : null, done: done ?? ((out) => leaveTo('orders', out.id)),
    fields: (f) => {
      const marks = v.items.map(() => ({ amount: h('b', { class: 'num right' }), over: h('div', { class: 'ambertext tiny', role: 'status' }) })), extra = v.extras.map(() => h('b', { class: 'num right' })), subtotal = h('dd'), total = h('dd')
      sums = () => {
        const sub = v.items.reduce((n, x) => n + lineMoney(x.qty, x.price), 0), added = v.extras.map((x) => x.kind === 'percent' ? lineMoney(sub, (x.value ?? 0) / 100) : lineMoney(1, x.value))
        v.items.forEach((x, i) => { marks[i].amount.textContent = money(lineMoney(x.qty, x.price)); marks[i].over.textContent = over(x) ?? '' })
        added.forEach((n, i) => { extra[i].textContent = money(n) })
        subtotal.textContent = money(sub)
        const all = sub + added.reduce((n, x) => n + x, 0)
        total.textContent = money(all)
        total.className = all < 0 ? 'redtext' : ''
        return all
      }
      const type = (x, key, list, o = {}) => h('input', { class: 'input' + (o.right ? ' right' : ''), type: o.number ? 'number' : 'text', step: 'any', min: o.min, inputmode: o.number ? 'decimal' : null, maxlength: 255, 'aria-label': o.label, placeholder: o.placeholder, value: x[key] ?? '', oninput: (e) => { x[key] = !o.number ? e.target.value : e.target.value === '' ? null : Number(e.target.value); touch(f, list) } })
      const addPart = (e) => openMenu(e.currentTarget, byName(S.parts).sort((a, b) => (b.vendor === v.vendor && v.vendor != null) - (a.vendor === v.vendor && v.vendor != null)).map((p) => ({ id: p.id, text: p.name, more: [nameOf('vendors', p.vendor), qty(p.stock, p.unit)].filter(Boolean).join(' · '), act: async () => {
        if (v.items.some((x) => x.part === p.id)) return say(t('orders.there_already', { name: p.name }))
        const line = await orderLine(p.id, facts)
        v.vendor ??= p.vendor
        f.set('items', [...v.items, line])
      } })), { search: true })
      const box = [
        h('div', { class: 'thirds' }, f.pick('vendor', t('common.vendor'), () => optionsOf('vendors'), { ...namePick('vendors'), id: 'vendor' }), f.text('number', t('common.number'), { placeholder: t('orders.number_auto'), max: 60 }), f.day('due', t('common.due'))),
        h('section', { class: 'order-form', 'data-key': 'items' }, h('div', { class: 'cap' }, t('orders.items')),
          v.items.length > 0 && h('div', { class: 'item-line tiny item-head' }, h('span', {}, t('common.name')), h('span', {}, t('parts.vendor_code')), h('span', {}, t('orders.qty')), h('span', {}, t('parts.unit_price')), h('span', { class: 'right' }, t('orders.amount')), h('span')),
          v.items.map((x, i) => h('div', { class: 'item', 'data-id': 'item' + i }, h('div', { class: 'item-line' }, x.part == null ? type(x, 'name', 'items', { label: t('orders.item_name'), placeholder: t('orders.item_name') }) : h('span', { class: 'cut strong' }, x.name), type(x, 'vendor_code', 'items', { label: t('orders.code_of', { name: x.name }) }), type(x, 'qty', 'items', { number: true, min: 0, label: t('parts.qty_of', { name: x.name }) }), type(x, 'price', 'items', { number: true, min: 0, label: t('orders.price_of', { name: x.name }) }), marks[i].amount, icoBtn('x', t('common.remove_named', { name: x.name || t('orders.item_name') }), () => f.set('items', v.items.filter((y) => y !== x)), { class: 'icon small' })), marks[i].over)),
          h('div', { class: 'who wrap' }, btn([svg('plus', 14), t('orders.add_part')], addPart, 'small', { id: 'add-item', 'aria-haspopup': 'listbox' }), btn([svg('plus', 14), t('orders.add_once')], () => { f.set('items', [...v.items, { part: null, name: '', vendor_code: '', qty: 1, price: null }]); f.win.box.querySelector(`[data-id="item${v.items.length - 1}"] input`)?.focus() }, 'small')),
          f.wrong.items && h('p', { class: 'redtext', role: 'alert', 'data-wrong': 'items' }, f.wrong.items)),
        h('section', { class: 'order-form', 'data-key': 'extras' }, h('div', { class: 'cap' }, t('orders.extras')),
          v.extras.map((x, i) => h('div', { class: 'extra-line', 'data-id': 'extra' + i }, type(x, 'name', 'extras', { label: t('orders.extra_name'), placeholder: t('orders.extra_example') }), h('div', { class: 'seg', role: 'group', 'aria-label': t('orders.extra_kind') }, ['amount', 'percent'].map((k) => h('button', { type: 'button', 'aria-pressed': x.kind === k, onclick: () => { x.kind = k; f.set('extras', [...v.extras]) } }, t('orders.extra_' + k)))), type(x, 'value', 'extras', { number: true, label: t('orders.extra_value') }), extra[i], icoBtn('x', t('common.remove_named', { name: x.name || t('orders.extra') }), () => f.set('extras', v.extras.filter((y) => y !== x)), { class: 'icon small' }))),
          h('div', { class: 'who' }, btn([svg('plus', 14), t('orders.add_extra')], () => f.set('extras', [...v.extras, { name: '', kind: 'amount', value: null }]), 'small', { id: 'add-extra' }), v.extras.length > 0 && h('span', { class: 'tiny' }, t('orders.discount_text'))),
          f.wrong.extras && h('p', { class: 'redtext', role: 'alert', 'data-wrong': 'extras' }, f.wrong.extras)),
        h('dl', { class: 'sums' }, h('div', {}, h('dt', {}, t('orders.subtotal')), subtotal), h('div', { class: 'total' }, h('dt', {}, t('common.total')), total)),
        f.area('note', t('common.note'), { rows: 2 })]
      sums()
      return box
    },
    save: async (x, force) => {
      const f = win.f
      if (!x.items.length) f.wrong.items = t('orders.need_item')
      else if (x.items.some((y) => !y.name.trim())) f.wrong.items = t('orders.need_name')
      else if (x.items.some((y) => !(y.qty > 0))) f.wrong.items = t('orders.need_qty')
      if (x.extras.some((y) => y.value == null)) f.wrong.extras = t('orders.need_value')
      else if (sums() < 0) f.wrong.extras = t('orders.total_below')
      if (f.wrong.items || f.wrong.extras) return false
      const by = fresh && !together ? vendorGroups(x.items, x.vendor) : new Map()
      if (by.size > 1) {
        const how = await askSplit(by.size)
        if (!how) return false
        if (how === 'split') return splitOrders(x, by)
        together = true
      }
      return call('order.save', { ...changedOnly(x, first), force })
    } })
  return win
}
/** One order for each vendor. The extra costs stay with the vendor chosen in the form. What was saved leaves the form, so a second try does not make it twice. */
async function splitOrders(x, by) {
  let out = null
  const home = by.has(x.vendor) ? x.vendor : [...by.keys()][0]
  for (const [vendor, items] of [...by].sort(([a], [b]) => (a === home) - (b === home))) {
    out = await call('order.save', { ...x, vendor, items, number: vendor === home ? x.number : '', extras: vendor === home ? x.extras : [] })
    x.items = x.items.filter((y) => !items.includes(y))
  }
  say(t('parts.drafts_made', { n: by.size }))
  return out
}

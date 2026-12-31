// One order: its head, its lines as a table one writes in, what is done with it next, the mail to the vendor and older prices.
const ORDER = { id: null, edit: null, add: null, focus: '', open: new Set() }
const orderFields = ['qty', 'price', 'discount', 'tax']

// ---------- names of people ----------
let peopleNames = null
/** A field for a name: the ones used before and the staff are offered, any other can be written. */
function nameList(input) {
  const id = `names-${input.id || Math.random().toString(36).slice(2, 8)}`
  const list = h('datalist', { id }, (peopleNames ?? S.buyers).map((n) => h('option', { value: n })))
  input.setAttribute('list', id)
  input.addEventListener('focus', async () => {
    if (peopleNames) return
    try { peopleNames = [...new Set([...S.buyers, ...(await call('people')).names])]; list.replaceChildren(...peopleNames.map((n) => h('option', { value: n }))) } catch (e) { console.error(e) }
  })
  return [input, list]
}
/** Asks who approved. Null when the person closes it. */
function askApprover(body) {
  return new Promise((done) => {
    let name = null
    const [field, list] = nameList(h('input', { id: 'approver', type: 'text', maxlength: 120, value: S.me }))
    const ok = () => { name = field.value.trim(); if (!name) return field.focus(); close() }
    const { close } = dialog({ title: t('order.approve'), body: [h('p', {}, body), labelled(t('fields.approved_by'), field), list], foot: [btn(t('order.approve'), ok, 'fill', { id: 'dialog-ok' }), btn(t('cancel'), () => close(), 'quiet')], onclose: () => done(name) })
    field.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); ok() } })
  })
}
/** Saves a change of an order. Going over the approved amount for the first time, it asks who approved before it saves. */
async function orderCall(method, args) {
  const a = await call(method, args)
  if (!a.needs_approval) return a
  const approver = await askApprover(t('order.approve_change', { total: fmt.money(a.total) }))
  if (!approver) throw new Error('error.approval_first')
  return call(method, { ...args, approver })
}
const orderAt = (method, id, field, value) => ({ key: `${method}:${id}:${field}`, value, save: (now, force, was = value) => orderCall(method, { id, field, value: now, was, force }) })

/** A text of several lines that saves by itself. */
const areaCell = (at, label, props = {}) => h('textarea', { rows: 1, maxlength: 2000, 'aria-label': label, value: U.notes.get(at.key)?.typed ?? at.value, onchange: (e) => { const now = e.target.value.trim(); if (now !== at.value) saveAt(at, now, false, e.target) }, ...began(at), ...props })

// ---------- the screen ----------
SCREENS['orders.one'] = {
  async read(id) {
    if (ORDER.id !== id) Object.assign(ORDER, { id, edit: null, add: null, open: new Set() })
    return id === 'new' ? {} : call('orders.get', { id })
  },
  draw({ order: o }, id) {
    if (id === 'new') return newOrder()
    setTimeout(focusOrder)
    const fixed = o.locked || o.state === 'cancelled'
    return [orderActs(o), h('div', { class: 'doc' }, h('section', { class: 'paper', 'data-id': `o${o.id}` }, orderTitle(o), orderHead(o, fixed), orderLines(o, fixed), orderFoot(o, fixed)), logSide('order', o))]
  },
}
function newOrder() {
  setTimeout(() => { if (U.at === 'orders/new' && !closeOver && !byId('page').contains(document.activeElement)) byId('order-vendor')?.focus() })
  const make = (v) => run(async () => { const { order } = await call('orders.create', { vendor_id: v.id }); ORDER.focus = 'line-add'; go(`orders/${order.id}`) })
  return [h('div', { class: 'bar' }, backTo('orders', t('tabs.orders'))),
    h('div', { class: 'doc' }, h('section', { class: 'paper' }, h('div', { class: 'title' }, h('h1', {}, t('orders.new'))),
      kv(t('fields.vendor'), finder({ id: 'order-vendor', label: t('fields.vendor'), placeholder: t('order.vendor_find'), find: findVendors, text: (v) => [v.name, v.tax_id], choose: make, make: (q) => vendorDialog(q, make), makeKey: 'order.make_vendor' }), h('p', { class: 'hint' }, t('order.new_says'))),
      h('div', { class: 'bar' }, btn([svg('read'), t('order.from_text')], () => openRead({ kind: 'request' }), 'small'))))]
}
const backTo = (at, text) => btn([svg('left'), text], () => go(at), 'quiet small', { id: 'back' })
/** After a line was put in or opened, the person goes on writing there. */
function focusOrder() {
  if (!ORDER.focus || closeOver) return
  const [id, field] = ORDER.focus.split(':')
  const el = field ? document.querySelector(`.lines [data-id="${id}"] [data-field="${field}"], .linecards [data-id="${id}"] [data-field="${field}"]`) : byId(id)
  if (!el) return
  ORDER.focus = ''
  el.focus()
}

// ---------- what can be done with it ----------
const orderDo = (method, id, text, more) => run(async () => { const a = await call(method, { ids: [id] }); say(t(text), { undo: a.undo }); more?.(a) })
const openReceipt = (o) => { const at = o.receipts.find((r) => r.state === 'open') ?? o.receipts.at(-1); if (at) go(`receipts/${at.id}`) }
function orderActs(o) {
  const next = {
    confirm: [t('orders.confirm'), (e) => run(async () => {
      const a = await call('orders.confirm', { ids: [o.id] })
      ORDER.edit = ORDER.add = null
      say(t(a.order?.state === 'approval' ? 'order.waits' : 'order.confirmed'), { undo: a.undo })
    }, e.currentTarget)],
    approve: [t('order.approve'), async () => { const by = await askApprover(t('order.approve_body', { total: fmt.money(o.total) })); if (by) run(async () => { await call('orders.approve', { id: o.id, by }); say(t('order.confirmed')) }) }],
    receive: [t('tabs.receipts'), () => openReceipt(o)],
    bill: [t('orders.make_bills'), (e) => makeBills([o.id], e.currentTarget)],
  }[o.next]
  const past = { draft: 0, sent: 1, approval: 1, order: 2, cancelled: 0 }[o.state]
  const at = o.state !== 'order' ? past : o.received === 'all' || o.received === 'closed' ? (o.billed === 'all' ? 5 : 4) : 3
  const steps = ['draft', 'sent', 'order', 'receive', 'bill'].map((k, i) => [t(`order.step_${k}`), i < at ? 'past' : i === at ? 'now' : ''])
  return h('div', { class: 'bar' }, backTo('orders', t('tabs.orders')), next && btn(next[0], next[1], 'fill', { id: 'order-next' }), o.state === 'approval' && btn(t('order.reject'), () => rejectOrder(o)),
    o.state === 'order' && !o.ack_day && btn(t('order.ack'), () => ackOrder(o, true)),
    o.state !== 'cancelled' && btn(t('order.mail'), () => mailOrder(o, 'send'), '', { id: 'order-mail' }), btn(t('orders.pdf'), (e) => savePdf([o.id], e.currentTarget), 'pdf', { id: 'order-pdf' }),
    btn([t('more'), svg('down')], (e) => orderMenu(e.currentTarget, o), 'quiet', { id: 'order-more', 'aria-haspopup': 'menu' }), o.state !== 'cancelled' && stepsBar(steps))
}
const ackOrder = (o, on) => run(async () => { await call('orders.ack', { id: o.id, on }); say(t(on ? 'order.acked' : 'order.unacked')) })
function rejectOrder(o) {
  formDialog({ title: t('order.reject'), ok: t('order.reject'), fields: [{ key: 'why', label: t('order.why'), kind: 'area', required: true }], save: async ({ why }) => { await call('orders.reject', { id: o.id, why }); say(t('order.rejected')) } })
}
function orderMenu(button, o) {
  const open = ['draft', 'sent'].includes(o.state), reason = (key) => key && t(key)
  const see = (key) => ({ on: !!S.view[key], run: () => run(async () => { await call('view.set', { key, value: !S.view[key] }) }) })
  menu(button, [
    o.state === 'draft' && { text: t('order.mark_sent'), icon: 'check', run: () => orderDo('orders.sent', o.id, 'order.sent') },
    o.state === 'order' && o.ack_day && { text: t('order.unack'), icon: 'undo', run: () => ackOrder(o, false) },
    o.late && { text: t('order.chase'), icon: 'clock', run: () => mailOrder(o, 'chase') },
    o.state !== 'cancelled' && { text: t('order.read_reply'), icon: 'read', run: () => openRead({ kind: 'reply', target: o.id }) },
    { text: t('order.copy'), icon: 'copy', run: () => orderDo('orders.copy', o.id, 'order.copied', (a) => a.order && go(`orders/${a.order.id}`)) },
    open && { text: t('orders.merge'), icon: 'link', why: reason(o.can.merge), run: () => mergeWith(o) },
    { text: t('order.see_vendor'), icon: 'right', run: () => openVendor(o.vendor_id) },
    menuHead(t('order.table')),
    { text: t('order.show_discount'), ...see('discount') }, { text: t('order.with_tax'), ...see('with_tax') },
    h('hr'),
    o.state === 'order' && { text: t(o.locked ? 'order.unlock' : 'order.lock'), icon: 'lock', run: () => run(async () => { await call('orders.lock', { id: o.id, on: !o.locked }); say(t(o.locked ? 'order.unlocked' : 'order.is_locked')) }) },
    o.state === 'cancelled' && { text: t('order.reopen'), icon: 'undo', why: reason(o.can.reopen), run: () => orderDo('orders.reopen', o.id, 'order.reopened') },
    o.state !== 'cancelled' && { text: t('orders.cancel'), icon: 'x', why: reason(o.can.cancel), run: () => orderDo('orders.cancel', o.id, 'order.cancelled') },
    { text: t('delete'), icon: 'trash', danger: true, why: reason(o.can.delete), run: async () => { if (await confirmAsk(t('orders.delete_title', { n: 1 }), t('orders.delete_body'), t('delete'), true)) run(async () => { await call('orders.delete', { ids: [o.id] }); say(t('orders.deleted_n', { n: 1 })); go('orders') }) } },
  ])
}
async function mergeWith(o) {
  try {
    const { rows } = await call('orders.list', { vendor_id: o.vendor_id, states: ['draft', 'sent'], limit: 100 })
    if (rows.length < 2) return say(t('order.nothing_to_merge'))
    mergeOrders(rows.map((r) => r.id))
  } catch (e) { sayError(e) }
}

// ---------- the head ----------
function orderTitle(o) {
  const bills = o.bills.filter((b) => b.state !== 'cancelled')
  const many = (list, text, tab) => list.length > 0 && link(text, (e) => (list.length === 1 ? go(`${tab}/${list[0].id}`) : menu(e.currentTarget, list.map((x) => ({ text: `${x.number || t('bill_state.draft')} · ${t(tab === 'receipts' ? `receipt_state.${x.state}` : `bill_state.${x.state}`)}`, run: () => go(`${tab}/${x.id}`) })))))
  return h('div', { class: 'title' }, h('h1', {}, o.number), starOf(o), h('span', { class: 'pills' }, o.state === 'order' || o.state === 'cancelled' ? orderPills(o) : null, o.locked && pill('none', t('order.locked')), o.auto && pill('none', t('log.auto')), sampleMark(o)),
    h('span', { class: 'gap' }), h('span', { class: 'related' }, many(o.receipts, t('order.receipts_n', { n: o.receipts.length }), 'receipts'), many(bills, t('order.bills_n', { n: bills.length }), 'bills'),
      o.match != null && bills.length > 0 && link(t('order.match_n', { rate: fmt.rate(o.match) }), () => go(`bills/${bills[0].id}/match`)), link(t('order.prices'), () => go(`orders/${o.id}/prices`), { id: 'open-prices' })))
}
function orderHead(o, fixed) {
  const at = (field, value = o[field]) => orderAt('orders.set', o.id, field, value)
  const words = (field, write = (v) => v) => kv(t(`fields.${field}`), h('span', {}, write(o[field]) || '-'))
  const field = (name, kind, extra) => { const a = at(name); return kv(t(`fields.${name}`), cell(a, kind, t(`fields.${name}`), extra), noteOf(a, kind, kind === 'day' ? fmt.day : undefined)) }
  const vendor = at('vendor_id'), terms = at('terms'), buyer = at('buyer')
  const take = (v) => { byId('order-deadline')?.focus(); saveAt(vendor, v.id, false, null, (a) => { if (o.lines.length) say(t('order.vendor_changed'), { undo: a.undo }) }) }
  const changes = !fixed && o.state !== 'order'
  const [buyerField, names] = fixed ? [] : nameList(cell(buyer, 'text', t('fields.buyer'), { maxlength: 120, id: 'order-buyer' }))
  return h('div', { class: 'kvs' },
    changes ? kv(t('fields.vendor'), finder({ id: 'order-vendor', label: t('fields.vendor'), value: o.vendor, find: findVendors, text: (v) => [v.name, v.tax_id], choose: take, make: (q) => vendorDialog(q, take), makeKey: 'order.make_vendor' }), noteOf(vendor)) : kv(t('fields.vendor'), link(o.vendor, () => openVendor(o.vendor_id), { id: 'order-vendor' })),
    fixed ? words('deadline', fmt.day) : field('deadline', 'day', { id: 'order-deadline' }), fixed ? words('vendor_ref') : field('vendor_ref', 'text', { maxlength: 120 }), fixed ? words('arrival', fmt.day) : field('arrival', 'day'),
    fixed ? words('terms', fmt.terms) : kv(t('fields.terms'), pick(terms, termOptions(o.terms), t('fields.terms')), noteOf(terms, 'text', fmt.terms)), fixed ? words('buyer') : kv(t('fields.buyer'), buyerField, names, noteOf(buyer)),
    fixed ? words('ship_to') : kv(t('fields.ship_to'), areaCell(at('ship_to'), t('fields.ship_to'), { maxlength: 500, id: 'order-ship' }), noteOf(at('ship_to'))), fixed ? words('origin') : field('origin', 'text', { maxlength: 200 }),
    o.confirmed_day && kv(t('orders.confirmed'), h('span', {}, fmt.day(o.confirmed_day))), o.ack_day && kv(t('fields.ack_day'), h('span', {}, fmt.day(o.ack_day))), o.approved_by && kv(t('fields.approved_by'), h('span', {}, o.approved_by)))
}

// ---------- the lines ----------
const lineAt = (l, field) => orderAt('lines.set', l.id, field, l[field])
function editLine(id, field = 'qty') {
  Object.assign(ORDER, { edit: id, add: null, focus: id == null ? '' : `${id}:${field}` })
  drawAround(show)
}
function addLine(kind, after = null) {
  Object.assign(ORDER, { add: { kind, after }, edit: null, focus: 'line-new' })
  drawAround(show)
}
/** The id of the line that comes after this one. Null: the end. */
const lineAfter = (o, id) => (id == null ? null : o.lines[o.lines.findIndex((l) => l.id === id) + 1]?.id ?? null)
function putLine(o, args) {
  const before = lineAfter(o, ORDER.add?.after)
  document.activeElement?.blur()
  return run(async () => {
    const a = await orderCall('lines.add', { order_id: o.id, before, ...args })
    Object.assign(ORDER, args.kind === 'item' ? { add: null, edit: a.line_id ?? null, focus: a.line_id ? `${a.line_id}:qty` : '' } : { add: null, focus: 'line-add' })
  })
}
const moveLine = (id, before) => run(() => call('lines.move', { id, before }).then((a) => say(t('order.moved'), { undo: a.undo })))
/** One line up or down. */
function stepLine(o, l, by) {
  const at = o.lines.indexOf(l), to = at + by
  if (to < 0 || to >= o.lines.length) return
  return moveLine(l.id, by < 0 ? o.lines[to].id : o.lines[to + 1]?.id ?? null)
}
const dropLine = (o, l) => (o.state === 'order' ? say(t('order.why_keep_line')) : run(async () => { const a = await call('lines.delete', { id: l.id }); ORDER.edit = null; say(t('order.line_gone', { name: l.name || t(`order.${l.kind}`) }), { undo: a.undo }) }))
/** Enter goes to a new line under this one, Escape leaves the line. A field takes Escape first when something was typed in it. */
const lineKeys = (l) => ({
  onkeydown: (e) => {
    if (e.isComposing || !e.target.matches('input')) return
    if (e.key === 'Enter') { e.preventDefault(); e.target.blur(); addLine('item', l.id) }
    if (e.key === 'Escape') { e.preventDefault(); editLine(null); document.querySelector(`[data-id="${l.id}"] .open`)?.focus() }
  },
})
const lineField = (l, field, kind, label = t(`fields.${field}`), extra = {}) => cell(lineAt(l, field), kind, label, { 'data-field': field, ...extra, onfocus: (e) => e.target.select?.() })
const lineNote = (l, field, kind, write) => noteOf(lineAt(l, field), kind, write)
function lineGrip(o, l, fixed) {
  if (fixed) return null
  return icoBtn('grip', t('order.drag', { name: l.name }), null, { class: 'icon grip', onpointerdown: (e) => dragLine(e, o, l), onkeydown: (e) => { if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); stepLine(o, l, e.key === 'ArrowUp' ? -1 : 1) } } })
}
function dragLine(e, o, l) {
  if (e.button) return
  e.preventDefault()
  const grip = e.currentTarget, all = [...grip.closest('.lines, .linecards').querySelectorAll('[data-line]')], own = grip.closest('[data-line]')
  let before = l.id
  const clear = () => all.forEach((x) => x.classList.remove('over', 'over-end'))
  const move = (ev) => {
    clear()
    const next = all.find((x) => { const r = x.getBoundingClientRect(); return ev.clientY < r.top + r.height / 2 })
    before = next ? Number(next.dataset.id) : null
    next ? next.classList.add('over') : all.at(-1).classList.add('over-end')
  }
  const stop = (ev) => {
    grip.removeEventListener('pointermove', move)
    for (const k of ['pointerup', 'pointercancel']) grip.removeEventListener(k, stop)
    clear()
    own.classList.remove('dragging')
    if (ev.type === 'pointerup' && before !== l.id && before !== lineAfter(o, l.id)) moveLine(l.id, before)
  }
  own.classList.add('dragging')
  grip.setPointerCapture(e.pointerId)
  grip.addEventListener('pointermove', move)
  for (const k of ['pointerup', 'pointercancel']) grip.addEventListener(k, stop)
}
const lineTrash = (o, l) => icoBtn('trash', t('order.drop', { name: l.name || t(`order.${l.kind}`) }), () => dropLine(o, l), { 'aria-disabled': o.state === 'order' || null })
const amountOf = (l) => fmt.money(S.view.with_tax ? l.amount_tax : l.amount)
/** What there is to say about a line under its name. */
function lineSays(o, l, fixed) {
  const soon = !fixed && l.hint && link(t('order.from_qty', { qty: fmt.many(l.hint.min_qty, l.unit), price: fmt.moneyPrice(l.hint.price) }), () => saveAt(lineAt(l, 'qty'), l.hint.min_qty, false, null), { class: 'link hint', title: t('order.take_qty') })
  return [h('span', { class: 'hint says' }, l.code && h('span', {}, l.code), l.own_arrival && h('span', {}, `${t('fields.arrival')} ${fmt.day(l.arrival)}`), soon), l.body && h('span', { class: 'hint two' }, l.body),
    !l.price && h('span', { class: 'warn' }, t('order.no_price')), o.state === 'order' && l.received > l.qty && h('span', { class: 'warn' }, t('order.came_more', { qty: fmt.many(l.received, l.unit) }))]
}
const ownPrice = (l) => l.own_price && icoBtn('undo', t('order.list_price'), () => saveAt(lineAt(l, 'price'), null, true, null), { class: 'icon own' })
const cameBar = (l) => h('span', { class: 'level' }, h('i', { style: `width:${l.qty > 0 ? Math.max(0, Math.min(100, (l.received / l.qty) * 100)) : 0}%` }))
/** Under the fields of the line being written: the rest of what it holds. */
const lineRest = (o, l) => h('div', { class: 'line-rest' }, labelled(t('fields.body'), lineField(l, 'body', 'text', undefined, { maxlength: 2000 }), lineNote(l, 'body')), labelled(t('fields.arrival'), lineField(l, 'arrival', 'day'), lineNote(l, 'arrival', 'day', fmt.day)),
  h('span', { class: 'line-move' }, icoBtn('up', t('move_up'), () => stepLine(o, l, -1)), icoBtn('down', t('move_down'), () => stepLine(o, l, 1)), btn(t('order.done'), () => editLine(null), 'small')))

function orderLines(o, fixed) {
  const discount = S.view.discount || o.lines.some((l) => l.discount), came = o.state === 'order'
  const wide = 6 + (came ? 2 : 0) + (discount ? 1 : 0) + (fixed ? -1 : 0)
  const rows = o.lines.flatMap((l) => [narrow() ? lineCard(o, l, fixed, discount, came) : lineRow(o, l, fixed, discount, came, wide), ORDER.add?.after === l.id && newLine(o, wide)])
  if (ORDER.add && ORDER.add.after == null) rows.push(newLine(o, wide))
  const acts = !fixed && h('div', { class: 'bar' }, btn(t('order.add_item'), () => addLine('item'), 'small', { id: 'line-add' }), btn(t('order.section'), () => addLine('section'), 'small quiet', { id: 'line-section' }), btn(t('order.note'), () => addLine('note'), 'small quiet', { id: 'line-note' }), btn(t('order.catalog'), () => go(`orders/${o.id}/catalog`), 'small', { id: 'open-catalog' }))
  const none = !o.lines.length && !ORDER.add && h('p', { class: 'hint nolines' }, t('order.no_lines'))
  if (narrow()) return [h('div', { class: 'linecards' }, rows), none, acts]
  const head = (key, cls = 'num') => h('th', { class: cls, scope: 'col' }, key)
  return [h('div', { class: 'lines-box' }, h('table', { class: 'lines' }, h('thead', {}, h('tr', {}, !fixed && h('th', {}, h('span', { class: 'away' }, t('order.order'))), head(t('fields.item_id'), ''), head(t('fields.qty')), came && [head(t('order.came')), head(t('order.billed'))], head(t('fields.price')), discount && head(t('fields.discount')), head(t('fields.tax')), head(t(S.view.with_tax ? 'order.amount_tax' : 'order.amount')), !fixed && h('th', {}, h('span', { class: 'away' }, t('delete'))))), rows)), none, acts]
}
function lineRow(o, l, fixed, discount, came, wide) {
  const edit = !fixed && ORDER.edit === l.id
  const start = (e) => { if (fixed || edit || e.target.closest('button:not(.open), input, a')) return; const field = e.target.closest('[data-col]')?.dataset.col; editLine(l.id, l.kind === 'item' ? field ?? 'qty' : 'name') }
  const grip = !fixed && h('td', { class: 'gripcell' }, lineGrip(o, l, fixed)), trash = !fixed && h('td', { class: 'trash' }, lineTrash(o, l))
  const name = (text) => (fixed ? h('span', { class: 'two' }, text) : h('button', { class: 'open', type: 'button', 'aria-label': t('order.edit', { name: text }) }, h('span', { class: 'two' }, text)))
  const body = (rows) => h('tbody', { 'data-id': l.id, 'data-line': l.kind }, rows)
  if (l.kind !== 'item') return body(h('tr', { class: `${l.kind}${edit ? ' editing' : fixed ? '' : ' opens'}`, onclick: start, ...lineKeys(l) }, grip, h('td', { colspan: fixed ? wide : wide - 1 }, edit ? [lineField(l, 'name', 'text', t(`order.${l.kind}`), { maxlength: 2000 }), lineNote(l, 'name')] : name(l.name)), trash))
  const num = (field, kind, text) => h('td', { class: 'num', 'data-col': field }, edit ? [lineField(l, field, kind), lineNote(l, field, kind)] : text)
  return body([h('tr', { class: edit ? 'editing' : fixed ? '' : 'opens', onclick: start, ...lineKeys(l) }, grip, h('td', { class: 'what' }, edit ? h('span', { class: 'two' }, l.name) : name(l.name), lineSays(o, l, fixed)),
    h('td', { class: 'num', 'data-col': 'qty' }, edit ? [h('span', { class: 'withunit' }, lineField(l, 'qty', 'qty'), l.unit), lineNote(l, 'qty', 'qty')] : fmt.many(l.qty, l.unit)),
    came && [h('td', { class: 'num' }, fmt.qty(l.received), cameBar(l)), h('td', { class: 'num' }, fmt.qty(l.billed))],
    h('td', { class: 'num', 'data-col': 'price' }, edit ? [h('span', { class: 'withunit' }, ownPrice(l), lineField(l, 'price', 'price')), lineNote(l, 'price', 'price')] : fmt.price(l.price) || '-'),
    discount && num('discount', 'rate', fmt.rate(l.discount)), num('tax', 'rate', fmt.rate(l.tax)), h('td', { class: 'num amount' }, amountOf(l)), trash),
  edit && h('tr', { class: 'editing rest', ...lineKeys(l) }, h('td', {}), h('td', { colspan: wide }, lineRest(o, l)))])
}
/** In a narrow window a line is a card. */
function lineCard(o, l, fixed, discount, came) {
  const edit = !fixed && ORDER.edit === l.id
  const title = (text) => (fixed || edit ? h('span', { class: 'two' }, text) : h('button', { class: 'open', type: 'button', 'aria-label': t('order.edit', { name: text }), onclick: () => editLine(l.id, l.kind === 'item' ? 'qty' : 'name') }, h('span', { class: 'two' }, text)))
  const one = (field, kind, more) => labelled(t(`fields.${field}`), h('span', { class: 'withunit' }, lineField(l, field, kind), more), lineNote(l, field, kind))
  return h('div', { class: `item line ${l.kind}${edit ? ' editing' : ''}`, 'data-id': l.id, 'data-line': l.kind, ...lineKeys(l) },
    h('span', {}, lineGrip(o, l, fixed), edit && l.kind !== 'item' ? h('span', { class: 'gap' }, lineField(l, 'name', 'text', t(`order.${l.kind}`), { maxlength: 2000 }), lineNote(l, 'name')) : title(l.name), l.kind === 'item' && h('b', { class: 'num' }, amountOf(l)), !fixed && lineTrash(o, l)),
    l.kind === 'item' && !edit && h('span', { class: 'hint' }, `${fmt.many(l.qty, l.unit)} × ${fmt.moneyPrice(l.price)}${l.discount ? ` -${fmt.rate(l.discount)}` : ''}`, h('span', {}, `${t('fields.tax')} ${fmt.rate(l.tax)}`)),
    l.kind === 'item' && came && h('span', { class: 'hint' }, `${t('order.came')} ${fmt.qty(l.received)}`, h('span', {}, `${t('order.billed')} ${fmt.qty(l.billed)}`)),
    l.kind === 'item' && h('div', {}, lineSays(o, l, fixed)),
    l.kind === 'item' && edit && [h('div', { class: 'pairs' }, one('qty', 'qty', l.unit), one('price', 'price', ownPrice(l)), discount && one('discount', 'rate'), one('tax', 'rate')), lineRest(o, l)])
}
/** The line that is not there yet: an item is looked for, a heading or a note is written. */
function newLine(o, wide) {
  const { kind } = ORDER.add
  const leave = (e) => { if (e.key === 'Escape') { ORDER.add = null; ORDER.focus = 'line-add'; show() } }
  const take = (item) => putLine(o, { kind: 'item', item_id: item.id })
  const field = kind === 'item'
    ? finder({ id: 'line-new', label: t('order.find_item'), placeholder: t('order.find_item'), find: findItems(o.vendor_id), text: (r) => [r.name, r.price ? fmt.moneyPrice(r.price) : r.code], choose: take, make: (q) => itemDialog(q, take), makeKey: 'order.make_item' })
    : h('input', { id: 'line-new', type: 'text', maxlength: 2000, 'aria-label': t(`order.${kind}`), placeholder: t(`order.${kind}_write`), onchange: (e) => { const name = e.target.value.trim(); if (name) putLine(o, { kind, name }) } })
  const box = h('div', { class: 'newline', onkeydown: leave }, field, icoBtn('x', t('close'), () => { ORDER.add = null; ORDER.focus = 'line-add'; show() }))
  return narrow() ? h('div', { class: 'item' }, box) : h('tbody', {}, h('tr', { class: 'editing' }, h('td', {}), h('td', { colspan: wide }, box)))
}
function orderFoot(o, fixed) {
  const at = orderAt('orders.set', o.id, 'note', o.note)
  const note = fixed ? h('p', { class: 'terms-text' }, o.note) : h('div', { class: 'terms-text' }, areaCell(at, t('fields.note'), { id: 'order-terms', placeholder: t('order.write_terms') }), noteOf(at))
  return h('div', { class: 'under' }, note, h('dl', { class: 'sum' }, h('dt', {}, t('fields.net')), h('dd', {}, fmt.money(o.net)), o.taxes.filter((x) => x.rate).map((x) => [h('dt', {}, t('order.tax_at', { rate: fmt.rate(x.rate) })), h('dd', {}, fmt.money(x.tax))]), h('dt', { class: 'all' }, t('fields.total')), h('dd', { class: 'all' }, fmt.money(o.total))))
}

// ---------- the mail ----------
async function copyText(field) {
  try { await navigator.clipboard.writeText(field.value) } catch {
    field.focus()
    field.select()
    if (!document.execCommand('copy')) return say(t('order.copy_self'), { error: true })
  }
  say(t('order.copied_text'))
}
const LANGUAGE_NAMES = { ko: '한국어', en: 'English', ja: '日本語', 'zh-Hans': '简体中文', es: 'Español', fr: 'Français', 'pt-BR': 'Português' }
/** `kind`: send, or chase for goods that are late. The app sends no mail for a plugin, and the dialog says so. */
async function mailOrder(o, kind) {
  let mail
  try { mail = await call('orders.mail', { id: o.id, kind }) } catch (e) { return sayError(e) }
  const to = h('input', { type: 'email', value: mail.to, 'aria-label': t('order.mail_to') }), subject = h('input', { type: 'text', value: mail.subject, 'aria-label': t('order.mail_subject') }), body = h('textarea', { rows: 11, 'aria-label': t('order.mail_body') }, mail.body)
  const why = h('p', { class: 'hint', role: 'status' })
  let typed = false
  for (const f of [subject, body]) f.addEventListener('input', () => { typed = true })
  const fill = (m) => { subject.value = m.subject; body.value = m.body; typed = false }
  const language = h('select', { 'aria-label': t('order.mail_lang'), onchange: async () => { if (typed && !await confirmAsk(t('order.mail_over'), t('order.mail_over_body'), t('order.mail_over_ok'))) return; try { fill(await call('orders.mail', { id: o.id, kind, lang: language.value })) } catch (e) { sayError(e) } } }, mail.langs.map((l) => h('option', { value: l, selected: l === (mail.lang ?? lang) }, LANGUAGE_NAMES[l] ?? l)))
  const ai = btn([svg('read'), t('order.mail_ai')], async () => {
    if (ai.disabled || (typed && !await confirmAsk(t('order.mail_over'), t('order.mail_over_body'), t('order.mail_over_ok')))) return
    ai.disabled = true
    ai.replaceChildren(spin(), t('order.mail_writing'))
    try { const m = await call('orders.mail_ai', { id: o.id, kind, lang: language.value }); if (ai.isConnected) { fill(m); why.textContent = m.by === 'model' ? t('order.mail_by_ai') : errorText(m.why || 'error.failed') } } catch (e) { why.textContent = errorText(e) }
    ai.disabled = false
    ai.replaceChildren(svg('read'), t('order.mail_ai'))
  }, 'small')
  const copied = (label, field) => h('div', { class: 'copied' }, labelled(label, field), icoBtn('copy', t('order.copy_what', { name: label }), () => copyText(field)))
  const sends = kind === 'send' && ['draft', 'sent'].includes(o.state)
  const { close } = dialog({
    title: t(kind === 'chase' ? 'order.chase' : 'order.mail'), big: true, asks: () => typed,
    body: [h('p', { class: 'hint' }, t('order.mail_says')), copied(t('order.mail_to'), to), copied(t('order.mail_subject'), subject), copied(t('order.mail_body'), body),
      h('div', { class: 'bar mail-ai' }, h('span', { class: 'pair' }, t('order.mail_lang'), language), S.model_there && [ai, h('span', { class: 'hint' }, t('order.mail_ai_sends'))]), why],
    foot: [sends && o.state === 'draft' ? btn(t('order.mark_sent'), () => { close(); orderDo('orders.sent', o.id, 'order.sent') }, 'fill', { id: 'dialog-ok' }) : btn(t('close'), () => close(), 'fill', { id: 'dialog-ok' }), btn(t('orders.pdf'), (e) => saveFiles({ what: 'order_pdf', ids: [o.id] }, e.currentTarget))],
  })
}

// ---------- older prices ----------
SCREENS['orders.one.prices'] = {
  read: async (id) => { const [{ order }, { items }] = await Promise.all([call('orders.get', { id }), call('orders.prices', { order_id: id })]); return { order, items: items.filter((x) => x.n) } },
  draw: ({ order, items }) => [h('div', { class: 'bar' }, backTo(`orders/${order.id}`, order.number), h('h1', {}, t('order.prices')), h('span', { class: 'hint' }, t('order.prices_says'))),
    items.length ? priceHistory(items, items.length === 1) : emptyState(t('order.prices_none'), t('order.prices_none_body'))],
}
/** What each item was bought for in the last year. Pressing an item opens the orders under it. */
function priceHistory(items, opened = false) {
  const isOpen = (i) => opened !== ORDER.open.has(i.item_id)
  const flip = (i) => { ORDER.open.has(i.item_id) ? ORDER.open.delete(i.item_id) : ORDER.open.add(i.item_id); drawAround(show) }
  const fold = (i) => h('button', { class: 'open fold', type: 'button', 'aria-expanded': isOpen(i), onclick: () => flip(i) }, svg(isOpen(i) ? 'down' : 'right', 14), h('span', { class: 'two' }, i.name), h('span', { class: 'hint' }, i.code), h('span', { class: 'count' }, comma(i.n)))
  const best = (r) => r.best && pill('done', t('order.cheapest'))
  if (narrow()) return h('div', { class: 'linecards' }, items.map((i) => h('div', { class: 'item', 'data-id': `p${i.item_id}` }, fold(i), h('span', { class: 'hint' }, fmt.many(i.qty, i.unit), h('span', {}, `${t('order.mean')} ${fmt.moneyPrice(i.mean)}`)),
    isOpen(i) && i.rows.map((r) => h('span', { 'data-id': `p${i.item_id}-${r.order_id}` }, h('span', {}, link(r.number, () => openOrder(r.order_id)), h('span', { class: 'hint clip' }, ` ${fmt.day(r.day)} · ${r.vendor}`)), h('span', { class: 'pills' }, best(r), fmt.moneyPrice(r.price)))))))
  return h('div', { class: 'box wide' }, h('table', { class: 'tbl' }, h('thead', {}, h('tr', {}, h('th', {}, t('fields.item_id')), h('th', {}, t('orders.confirmed')), h('th', {}, t('fields.vendor')), h('th', { class: 'num' }, t('fields.qty')), h('th', { class: 'num' }, t('order.price_after')), h('th', { class: 'num' }, t('order.amount')))),
    items.map((i) => h('tbody', {}, h('tr', { class: 'group', 'data-id': `p${i.item_id}` }, h('td', { colspan: 3 }, fold(i)), h('td', { class: 'num' }, fmt.many(i.qty, i.unit)), h('td', { class: 'num' }, `${t('order.mean')} ${fmt.moneyPrice(i.mean)}`), h('td', { class: 'num' }, fmt.money(i.amount))),
      isOpen(i) && i.rows.map((r) => h('tr', { 'data-id': `p${i.item_id}-${r.order_id}` }, h('td', { class: 'inner' }, link(r.number, () => openOrder(r.order_id))), h('td', {}, fmt.day(r.day)), h('td', {}, h('span', { class: 'two' }, r.vendor)), h('td', { class: 'num' }, fmt.many(r.qty, i.unit)), h('td', { class: 'num' }, h('span', { class: 'pills end' }, best(r), fmt.moneyPrice(r.price))), h('td', { class: 'num' }, fmt.money(r.amount))))))))
}

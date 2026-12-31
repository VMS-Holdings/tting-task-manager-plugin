// Orders kept to compare with: the list, one of them, the window that brings a new one in, and the delivery note.
const ORDERS = { q: '', limit: 100, data: null }
/** One order. `from` is what the draft began with, `view` the newest the server said: they differ while something is typed. */
const ORDER = { id: null, from: null, view: null, draft: null }
const ORDER_FIELDS = ['number', 'supplier', 'ship', 'currency', 'subtotal', 'tax', 'total', 'note']
const ORDER_COLUMNS = ['text', 'part_no', 'qty', 'unit', 'price', 'amount', 'received']
const ORDER_NUMBERS = ['qty', 'price', 'amount', 'received']
const MOST_LINES = 300
const orderField = (k) => t(k === 'number' ? 'field.order_no' : `field.${k}`)
const orderColumn = (k) => t(k === 'received' ? 'field.received_qty' : `field.${k}`)

const newId = (() => { let n = 0; return () => `new-${++n}` })()
const emptyLine = () => ({ id: newId(), ...Object.fromEntries(ORDER_COLUMNS.map((k) => [k, ''])) })
/** What the fields hold: text everywhere, and lines the server does not know yet have an id of their own. */
function orderDraft({ set = {}, lines = [], unsure = [] }, fresh = false) {
  return {
    set: Object.fromEntries(ORDER_FIELDS.map((k) => [k, set[k] ?? ''])), unsure,
    lines: lines.map((l) => ({ ...l, ...Object.fromEntries(ORDER_COLUMNS.map((k) => [k, l[k] ?? ''])), id: fresh || l.id == null ? newId() : l.id })),
  }
}
const lineSent = (l) => ({ id: String(l.id).startsWith('new-') ? null : l.id, ...Object.fromEntries(ORDER_COLUMNS.map((k) => [k, l[k]])) })
const isFilled = (l) => ORDER_COLUMNS.some((k) => String(l[k]).trim())
/** Only what the person changed: { set, lines? }. */
function orderChanges() {
  const { from, draft } = ORDER, was = orderDraft(from)
  const set = Object.fromEntries(ORDER_FIELDS.filter((k) => draft.set[k] !== was.set[k]).map((k) => [k, draft.set[k]]))
  const lines = draft.lines.filter(isFilled).map(lineSent)
  return { set, ...(JSON.stringify(lines) !== JSON.stringify(was.lines.map(lineSent)) && { lines }) }
}
const isOrderChanged = () => { if (!ORDER.draft) return false; const c = orderChanges(); return !!c.lines || Object.keys(c.set).length > 0 }

// ---------- the form, on the page and in the window ----------
/** `changed()` runs after every letter, `redraw()` when a line came or went. */
function orderForm(draft, { changed, redraw, currency = draft.set.currency, known = false }) {
  const { set } = draft
  const howMany = () => t('count.lines', { n: draft.lines.filter(isFilled).length })
  const field = (k, options, props = {}) => {
    const label = [orderField(k), draft.unsure.includes(k) && h('em', { class: 'unsure' }, t('inv.unsure_mark'))]
    const all = { value: set[k], 'data-field': k, 'aria-label': orderField(k), oninput: (e) => { set[k] = e.target.value; changed() }, ...props }
    return options ? inputOf(label, options, all) : h('div', {}, labeled(label, h('input', { class: 'field', autocomplete: 'off', ...all })))
  }
  const amount = { inputmode: 'decimal', class: 'field num' }
  const cell = (line, n) => (k) => h('td', { class: k === 'received' ? 'got' : '' }, h('input', {
    class: `field${ORDER_NUMBERS.includes(k) ? ' num' : ''}`, value: line[k], style: ORDER_NUMBERS.includes(k) && line[k].length > 7 ? `min-width:${Math.min(line[k].length, 24) + 4}ch` : null, 'data-field': k, 'aria-label': `${orderColumn(k)} ${n}`, title: k === 'text' ? line[k] : null, autocomplete: 'off', inputmode: ORDER_NUMBERS.includes(k) ? 'decimal' : null,
    oninput: (e) => { line[k] = e.target.value; byId('order-line-count').textContent = howMany(); changed() },
  }))
  const drop = (line) => {
    const at = draft.lines.indexOf(line)
    draft.lines.splice(at, 1)
    redraw()
    say(t('inv.line_gone'), { act: [t('act.undo'), () => { draft.lines.splice(at, 0, line); redraw() }] })
  }
  const add = (lines) => {
    if (draft.lines.length + lines.length > MOST_LINES) throw new Error('error.too_many_lines')
    draft.lines = [...draft.lines.filter(isFilled), ...lines]
    redraw()
  }
  return [
    h('div', { class: 'form' }, field('number', null, { maxlength: 60 }), field('supplier', SHARED.suppliers.map((s) => s.name)), field('ship', SHARED.ships), field('currency', SHARED.currencies, { maxlength: 3 }),
      field('subtotal', null, amount), field('tax', null, amount), field('total', null, amount), h('div', { class: 'full' }, labeled(t('field.note'), h('input', { class: 'field', value: set.note, maxlength: 2000, 'data-field': 'note', oninput: (e) => { set.note = e.target.value; changed() } })))),
    h('div', { class: 'bar wrap lines-head' }, h('h2', {}, t('field.lines')), h('span', { class: 'sub', id: 'order-line-count' }, howMany()), h('span', { class: 'gap' }),
      btn([svg('plus', 14), t('inv.add_line')], () => { const line = emptyLine(); try { draft.lines.push(line); if (draft.lines.length > MOST_LINES) { draft.lines.pop(); throw new Error('error.too_many_lines') } redraw() } catch (e) { return sayError(e) } document.querySelector(`#order-lines [data-id="${line.id}"] input`)?.focus() }, 'small', { id: 'order-line-add' }),
      btn(t('inv.paste_table'), () => openPasteTable({ kind: 'order', currency, done: (lines) => add(orderDraft({ lines }, true).lines) }), 'small', { id: 'order-line-paste' })),
    h('div', { class: 'scroll framed', id: 'order-scroll' }, h('table', { class: 'edit-lines', id: 'order-lines' },
      h('thead', {}, h('tr', {}, ORDER_COLUMNS.map((k) => h('th', { scope: 'col', class: `${ORDER_NUMBERS.includes(k) ? 'num' : ''}${k === 'received' ? ' got' : ''}` }, orderColumn(k))),
        known && ['order.billed_qty', 'order.left_qty'].map((k) => h('th', { scope: 'col', class: 'num' }, t(k))), h('th', {}))),
      h('tbody', {}, draft.lines.map((line, i) => h('tr', { class: String(line.id).startsWith('new-') ? 'fresh' : '', 'data-id': line.id }, ORDER_COLUMNS.map(cell(line, i + 1)),
        known && [h('td', { class: 'num' }, num(line.billed)), h('td', { class: `num${isNeg(line.left) ? ' over' : ''}` }, num(line.left))],
        h('td', {}, icoBtn('bin', `${t('act.delete')} ${i + 1}`, () => drop(line))))))),
    !draft.lines.length && h('p', { class: 'sub none-lines' }, t('inv.empty_lines'))),
  ]
}

// ---------- the list ----------
/** How much of the order has been billed. The bar ends at 100 %, the number goes on. */
function billedBar(percent) {
  if (percent == null) return '—'
  const n = Number(percent)
  return h('span', { class: 'billed' }, h('i', { 'aria-hidden': 'true' }, h('b', { class: n > 100 ? 'over' : '', style: `width:${Math.min(Math.max(n, 0), 100)}%` })), h('span', { class: `num${n > 100 ? ' over' : ''}` }, n > 100 && svg('look', 13), `${num(percent)}%`))
}
const manyOf = (x) => (Array.isArray(x) ? x.length : x)
function orderList() {
  const { rows, count, more } = ORDERS.data
  const add = () => btn([svg('plus'), t('order.add')], () => openOrderAdd(), 'main', { id: 'order-add' })
  if (!count && !ORDERS.q) return nothingYet('orders', t('order.empty_title'), t('order.empty_body'), add())
  return h('div', { class: 'page' }, h('section', { class: 'box', 'aria-label': t('order.title') },
    h('header', { class: 'wrap' }, searchField(t('order.search'), ORDERS.q, (q) => Object.assign(ORDERS, { q, limit: 100 })), h('span', { class: 'gap' }), add()),
    rows.length ? h('div', { class: 'scroll', id: 'orders-scroll' }, h('table', {},
      h('thead', {}, h('tr', {}, ['order_no', 'supplier', 'ship'].map((k) => h('th', { scope: 'col' }, t(`field.${k}`))), h('th', { scope: 'col', class: 'num' }, t('field.amount')), h('th', { scope: 'col' }, t('order.billed')), h('th', { scope: 'col', class: 'num' }, t('order.invoices')))),
      h('tbody', { id: 'order-rows' }, rows.map((o) => h('tr', { class: 'go', 'data-id': o.id, 'data-number': o.number, onclick: (e) => { if (!e.target.closest('button')) goTo(`orders/${o.id}`) } },
        h('td', {}, h('span', { class: 'number' }, h('button', { class: 'link', type: 'button', onclick: () => goTo(`orders/${o.id}`) }, o.number), o.sample && SHARED.has.mine && sampleTag())),
        h('td', {}, h('span', { class: 'two', title: o.supplier?.name }, o.supplier?.name ?? '—')), h('td', { class: 'ship' }, h('span', { class: 'two' }, o.ship || '—')), h('td', { class: 'num' }, money(o.total, o.currency)),
        h('td', {}, billedBar(o.percent)), h('td', { class: 'num' }, t('count.invoices', { n: manyOf(o.invoices) })))))))
      : h('div', { class: 'none-here' }, h('p', {}, t('order.none_found')), btn(t('list.clear'), () => { ORDERS.q = ''; byId('search').value = ''; reread() })),
    more && h('div', { class: 'more-line' }, workBtn(t('act.more'), () => { ORDERS.limit += 100; return reread() }, '', { id: 'more' }), h('span', { class: 'sub' }, `${comma(rows.length)} / ${comma(count)}`))))
}

// ---------- one order ----------
const lockedBy = (list) => (list ?? []).map((x) => x.number ?? x).join(', ')
function markOrderChanged() { const b = byId('order-save'); if (b) b.disabled = !isOrderChanged() }
// Taking a line back is still offered after the order was left.
const drawOrder = () => { if (ORDER.draft && tabOf(HERE.at) === 'orders' && restOf(HERE.at)) drawAround(() => put('screen', orderPage())) }
function orderPage() {
  const { view, draft } = ORDER
  const locked = lockedBy(view.locked_by)
  const file = (f) => h('li', { 'data-id': f.id }, svg('sheet'), h('span', { class: 'cut', title: f.name }, f.name), h('span', { class: 'tag' }, t(`source.${f.what}`)), h('span', { class: 'gap' }),
    icoBtn('down', `${t('source.get')}: ${f.name}`, () => call('file.place', { id: f.id }).then(handOver).catch(sayError)), f.what === 'note' && icoBtn('bin', `${t('act.delete')}: ${f.name}`, () => deleteNote(f)))
  return h('div', { class: 'page one' },
    h('div', { class: 'bar wrap one-head' }, icoBtn('left', t('act.back'), () => goTo('orders'), { id: 'back' }), h('h1', { class: 'cut', title: view.set.number }, view.set.number), view.sample && sampleTag(), h('span', { class: 'cut sub who' }, view.set.supplier), h('span', { class: 'gap' }),
      btn([svg('bin'), t('act.delete')], deleteOrder, 'danger', { id: 'order-delete', disabled: !!locked, title: locked ? t('order.locked_by', { numbers: locked }) : null }),
      workBtn(t('act.save'), () => saveOrder(), 'main', { id: 'order-save', disabled: !isOrderChanged() })),
    h('p', { class: 'note sea' }, t('order.copy_note')), locked && h('p', { class: 'sub' }, t('order.locked_by', { numbers: locked })),
    h('section', { class: 'box pad' }, orderForm(draft, { changed: markOrderChanged, redraw: drawOrder, known: true })),
    h('div', { class: 'halves' },
      h('section', { class: 'box' }, h('header', {}, h('h2', {}, t('order.invoices')), h('span', { class: 'gap' }), billedBar(view.percent)),
        view.invoices.length ? h('ul', { class: 'plain-list', id: 'order-invoices' }, view.invoices.map((i) => h('li', { 'data-id': i.id }, result(i.result), h('button', { class: 'link cut', type: 'button', onclick: () => goTo(`invoices/${i.id}`) }, i.number || t('list.no_number')), h('span', { class: 'gap' }), h('span', { class: 'num' }, money(i.total, i.currency)), pill(i.state))))
          : h('p', { class: 'none-here sub' }, t('order.no_invoices'))),
      h('section', { class: 'box' }, h('header', { class: 'wrap' }, h('h2', {}, t('order.file')), h('span', { class: 'gap' }),
        btn([svg('up', 14), t('order.pick_file')], () => pickFiles({ what: 'order', order: view.id, done: () => say(t('act.saved')) }), 'small', { id: 'order-file' }),
        btn([svg('up', 14), t('order.add_note')], addNote, 'small', { id: 'note-add' })),
      view.files.length ? h('ul', { class: 'plain-list' }, view.files.map(file)) : h('p', { class: 'none-here sub' }, t('source.none')))))
}

/** Saves, and lets the person choose where the same field was changed elsewhere meanwhile. What was typed stays until it is saved. */
async function saveOrder() {
  let more = { rev: ORDER.from.rev }
  for (;;) {
    const r = await call('order.save', { id: ORDER.from.id, ...orderChanges(), ...more })
    if (r.gone) return say(t('inv.gone'), { error: true, ms: 20_000, act: [t('act.save_new'), saveOrderAsNew] })
    if (r.exists) return tellOrderExists(r.exists.id)
    if (!r.conflict) return orderSaved(r)
    const picks = await pickConflict(r.conflict, orderField, (f, v) => (f === 'lines' ? t('inv.lines_n', { n: v?.length ?? 0 }) : ORDER_FIELDS.slice(4, 7).includes(f) ? num(v) : v))
    if (!picks) return
    for (const c of r.conflict) if (picks[c.field] === 'now') {
      const now = orderDraft(c.field === 'lines' ? { lines: c.now } : { set: { [c.field]: c.now } })
      if (c.field === 'lines') { ORDER.from = { ...ORDER.from, lines: c.now }; ORDER.draft.lines = now.lines } else { ORDER.from = { ...ORDER.from, set: { ...ORDER.from.set, [c.field]: c.now } }; ORDER.draft.set[c.field] = now.set[c.field] }
    }
    more = { rev: r.rev, force: true }
  }
}
function takeOrder(order) { Object.assign(ORDER, { id: order.id, from: order, view: order, draft: orderDraft(order) }) }
function orderSaved({ order, linked }) {
  takeOrder(order)
  drawOrder()
  say(linked ? t('order.linked', { n: linked }) : t('act.saved'))
  return reread()
}
async function saveOrderAsNew() {
  try {
    const { set, lines } = ORDER.draft
    const r = await call('order.save', { id: null, set, lines: lines.filter(isFilled).map((l) => ({ ...lineSent(l), id: null })) })
    if (r.exists) return tellOrderExists(r.exists.id)
    ORDER.draft = null
    await goTo(`orders/${r.order.id}`)
    say(t('act.saved'))
  } catch (e) { sayError(e) }
}
const tellOrderExists = (id) => say(t('order.exists_here'), { error: true, ms: 20_000, act: [t('act.open'), () => goTo(`orders/${id}`)] })
async function deleteOrder() {
  const { id, set } = ORDER.view
  if (!(await confirmAsk(t('order.delete_title', { number: set.number }), t('order.delete_body'), t('act.delete'), true))) return
  try { await call('order.delete', { id }) } catch (e) { return sayError(e) }
  ORDER.draft = null
  await goTo('orders')
  say(t('act.deleted'))
}
async function deleteNote(f) {
  if (!(await confirmAsk(t('source.delete_title', { name: f.name }), t('source.delete_body'), t('act.delete'), true))) return
  try { await call('file.delete', { id: f.id }); await reread(); say(t('act.deleted')) } catch (e) { sayError(e) }
}

// ---------- the delivery note ----------
function addNote() {
  // What it fills in are the same lines: a change of the person that is not saved would stand against it.
  if (isOrderChanged()) return say(t('decide.no_unsaved'), { act: [t('act.save'), () => saveOrder().catch(sayError)] })
  const order = ORDER.view.id
  pickFiles({ what: 'note', order, done: ([{ file }]) => openNote(order, file.id) })
}
async function openNote(order, file) {
  const ai = await aiAllowed(AI_HELP).catch((e) => { sayError(e); return null })
  if (ai === null) return
  let rows = null, error = '', over = false, job = null
  const on = () => rows.filter((r) => r.on)
  const put = async () => {
    try { await call('order.received', { id: order, rows: on().map((r) => ({ line: r.line, received: r.new })) }) } catch (e) { error = errorText(e); return w.redraw() }
    rows = []
    w.close(true)
    say(t('act.saved'))
    await reread()
  }
  const count = () => { const b = byId('note-put'); b.disabled = !on().length; b.textContent = t('order.note_put', { n: on().length }) }
  const row = (r) => h('tr', { 'data-id': r.line }, h('td', {}, h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('inv.choose_line', { text: r.text }), onchange: (e) => { r.on = e.target.checked; count() } })),
    h('td', {}, h('span', { class: 'two', title: r.text }, r.text)), h('td', { class: 'num sub' }, num(r.now)), h('td', { class: 'arrow' }, svg('right', 14)),
    h('td', { class: 'num' }, h('input', { class: 'field num', value: r.new ?? '', inputmode: 'decimal', 'aria-label': `${t('order.note_new')}: ${r.text}`, oninput: (e) => { r.new = e.target.value } })))
  const w = openWindow({ id: 'note-window', width: 620, closed: () => { over = true; if (job && !rows && !error) call('job.stop', { job }).catch(console.error) }, draw: () => ({
    title: t('order.note_title'),
    body: [!rows && !error && h('p', { class: 'wait', role: 'status' }, spin(), t('order.note_reading')),
      rows && (rows.length ? h('div', { class: 'scroll framed' }, h('table', { class: 'note-rows' }, h('thead', {}, h('tr', {}, h('th', {}), h('th', { scope: 'col' }, t('field.text')), h('th', { scope: 'col', class: 'num' }, t('order.note_now')), h('th', {}), h('th', { scope: 'col', class: 'num' }, t('order.note_new')))), h('tbody', {}, rows.map(row))))
        : h('p', { class: 'note look' }, t('order.note_none'))), badLine(error)],
    foot: [btn(t(rows || error ? 'act.close' : 'act.stop'), () => w.close()), rows?.length > 0 && workBtn(t('order.note_put', { n: on().length }), put, 'main', { id: 'note-put', disabled: !on().length })],
  }) })
  try {
    ({ job } = await call('note.read', { order, file, ai }))
    const r = await follow(job, () => over)
    if (r) rows = r.rows.map((x) => ({ ...x, on: x.new != null && x.new !== x.now }))
  } catch (e) { error = errorText(e) }
  if (!over) w.redraw()
}

// ---------- a new one ----------
/** Brings in an order: from a file, from a text, or by hand. What was read is shown and saved only by the person. */
function openOrderAdd({ number = '', supplier = '', ship = '', currency = '' } = {}) {
  const seed = { number, supplier, ship, currency }
  let how = 'file', text = '', draft = null, by = null, file = null, error = '', job = null, reading = false, over = false, exists = null, touched = false, byHand = null
  const begin = (d) => {
    draft = orderDraft(d, true)
    for (const [k, v] of Object.entries(seed)) if (v && !draft.set[k]) draft.set[k] = v
    if (!draft.lines.length) draft.lines.push(emptyLine())
  }
  const show = () => { if (!over) w.redraw() }
  const read = async (args) => {
    const ai = await aiAllowed(AI_HELP)
    if (ai === null) return
    reading = true; error = ''; show()
    try {
      ({ job } = await call('order.read', { ...args, ai }))
      const r = await follow(job, () => over || !reading)
      if (r) { begin(r.draft); by = r.by; file = r.file ?? args.file ?? null; touched = true }
    } catch (e) { error = errorText(e) }
    reading = false; show()
  }
  const take = async (items) => {
    if (reading || draft) return
    const answers = await sendFiles(items.slice(0, 1), { what: 'order' })
    if (answers.length && !over) await read({ file: answers[0].file.id }).catch(sayError)
  }
  const stop = () => { reading = false; call('job.stop', { job }).catch(console.error); show() }
  const save = async () => {
    try {
      const r = await call('order.save', { id: null, set: draft.set, lines: draft.lines.filter(isFilled).map(lineSent), file })
      if (r.exists) { exists = r.exists.id; error = ''; return show() }
      w.close(true)
      if (tabOf(HERE.at) === 'orders') await goTo(`orders/${r.order.id}`)
      else await reread()
      say(r.linked ? t('order.linked', { n: r.linked }) : t('act.saved'))
    } catch (e) { error = errorText(e); show() }
  }
  const change = (to) => {
    if (how === 'hand') byHand = draft
    how = to; error = ''; draft = to === 'hand' ? byHand : null
    if (to === 'hand' && !draft) begin({})
    show()
  }
  const again = async () => {
    if (!(await confirmAsk(t('inv.leave_title'), t('inv.leave_body'), t('act.back'), true))) return
    draft = by = file = null; touched = false; show()
  }
  const body = () => {
    if (reading) return h('p', { class: 'wait', role: 'status' }, spin(), t('order.reading'))
    if (draft) return [by && h('p', { class: `note ${by === 'model' ? 'sea' : 'look'}` }, t(by === 'model' ? 'order.check' : 'order.read_by_rules')), orderForm(draft, { changed: () => { touched = true; exists = null }, redraw: () => { touched = true; show() } })]
    if (how === 'paste') return labeled(t('order.paste_label'), h('textarea', { class: 'field', id: 'order-text', rows: 11, value: text, oninput: (e) => { text = e.target.value } }))
    return h('button', { class: 'pick-file', type: 'button', id: 'order-pick', onclick: () => pickFiles({ what: 'order', done: ([{ file: f }]) => read({ file: f.id }) }) }, svg('up', 28), h('b', {}, t('order.pick_file')), h('span', { class: 'sub' }, t('order.file_hint')))
  }
  const foot = () => {
    if (reading) return btn(t('act.stop'), stop, '', { id: 'order-stop' })
    return [draft && by && btn(t('act.back'), again), h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.close()),
      draft && workBtn(t('act.save'), save, 'main', { id: 'order-save' }),
      !draft && how === 'paste' && workBtn(t('order.read'), async () => { if (text.trim()) return read({ text }); error = t('error.nothing'); show() }, 'main', { id: 'order-read' })]
  }
  const w = openWindow({ id: 'order-window', width: 900, keep: () => touched || !!text.trim(), closed: () => { over = true; dropWindow = null; if (reading) call('job.stop', { job }).catch(console.error) }, draw: () => ({
    title: t('order.add'),
    body: [!reading && !by && h('div', { class: 'seg', role: 'group', 'aria-label': t('order.add') }, ['file', 'paste', 'hand'].map((k) => h('button', { type: 'button', id: `by-${k}`, 'aria-pressed': how === k, onclick: () => { if (how !== k) change(k) } }, t(`order.by_${k}`)))),
      body(), exists != null && inView(h('p', { class: 'note look bar wrap', role: 'alert' }, h('span', {}, t('order.exists_here')), btn(t('act.open'), async () => { if (await goTo(`orders/${exists}`)) say(t('order.exists')) }, 'small', { id: 'order-exists' }))), badLine(error)],
    foot: foot(),
  }) })
  dropWindow = { text: 'upload.drop_order', take }
  return { take }
}

SCREENS.orders = {
  dropText: 'upload.drop_order',
  async read(rest) {
    if (!rest) {
      const data = await call('orders', { q: ORDERS.q, limit: ORDERS.limit, offset: 0 })
      return () => { ORDERS.data = data; this.draw() }
    }
    const order = await call('order.get', { id: Number(rest) })
    return () => {
      // While something is typed only what stands around it is new: saving finds out whether it was changed in both places.
      if (ORDER.id === order.id && isOrderChanged()) ORDER.view = order
      else takeOrder(order)
      this.draw()
    }
  },
  draw() { put('screen', restOf(HERE.at) ? orderPage() : orderList()) },
  dirty: () => !!restOf(HERE.at) && isOrderChanged(),
  left() { ORDER.draft = null },
  files: (items) => openOrderAdd().take(items),
}

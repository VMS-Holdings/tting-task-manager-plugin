// Text in, rows out: a pasted text or a file is read by the model or by the rules for tables, and nothing is kept before the person
// has looked at it beside its source.
const READ_KINDS = ['bill', 'delivery', 'reply', 'prices', 'request', 'uses', 'items', 'vendors']
const TABLE_ONLY = ['items', 'vendors']
const MOST_TEXT = 20000, MOST_FILE = 10 * 1024 * 1024
const READ = { kind: 'bill', target: null, vendor: null, text: '', upload: null, busy: null }
/** What the person has corrected and not saved yet, by the id of the reading: it stays while they look at another screen. */
const KEPT = new Map()
const NAMES = new Map()
/** `need`: must not be empty when the row is saved. */
const FIELDS = {
  bill: [['qty', 'qty', 78, true], ['unit', 'text', 56], ['price', 'price', 92, true], ['tax', 'rate', 60]],
  delivery: [['qty', 'qty', 84, true]],
  prices: [['min_qty', 'qty', 78], ['price', 'price', 96, true], ['lead_days', 'int', 64]],
  request: [['qty', 'qty', 84, true], ['unit', 'text', 64]],
  uses: [['day', 'day', 134, true], ['qty', 'qty', 84, true]],
  items: [['code', 'text', 96], ['category', 'text', 96], ['unit', 'text', 60], ['cost', 'price', 92], ['tax', 'rate', 60], ['stock', 'qty', 78]],
  vendors: [['contact', 'text', 100], ['email', 'text', 170], ['phone', 'text', 120], ['address', 'text', 180], ['tax_id', 'text', 120]],
}
/** The columns a table may have, by what is read from it. */
const COLUMNS = {
  bill: ['name', 'code', 'qty', 'unit', 'price', 'amount', 'tax'], delivery: ['name', 'code', 'qty'], reply: ['name', 'code', 'qty', 'price', 'arrival'], prices: ['name', 'code', 'min_qty', 'price', 'lead_days'],
  request: ['name', 'code', 'qty', 'unit'], uses: ['name', 'code', 'day', 'qty'], items: ['name', 'code', 'category', 'unit', 'cost', 'tax', 'stock'], vendors: ['name', 'contact', 'email', 'phone', 'address', 'tax_id'],
}
const fieldName = (key) => t(typeof raw(`read.field_${key}`) === 'string' ? `read.field_${key}` : `fields.${key}`)

/** From anywhere: `openRead({ kind: 'delivery', target: 6 })`. */
function openRead({ kind = 'bill', target = null, vendor_id = null } = {}) {
  Object.assign(READ, { kind, target, vendor: vendor_id ? { id: vendor_id } : null })
  return go('read/new')
}
/** `work` puts one file into the plugin and answers what it is called there. */
async function readFile(name, work) {
  READ.busy = name
  U.at === 'read/new' ? show() : go('read/new')
  try { READ.upload = await work() ?? READ.upload } catch (e) { sayError(e) } finally {
    READ.busy = null
    if (U.at === 'read/new') reload()
  }
}
const base64 = (blob) => new Promise((done, fail) => {
  const reader = new FileReader()
  reader.onload = () => done(String(reader.result).split(',')[1] ?? '')
  reader.onerror = () => fail(reader.error)
  reader.readAsDataURL(blob)
})
/** The app copies a chosen file into the folder of the plugin. Where it does not answer, the file goes over in parts. */
async function sendFile(file) {
  if (file.size > MOST_FILE) { say(t('read.file_large'), { error: true }); return null }
  const got = await Promise.race([request('import_files', { files: [file] }).catch(() => null), new Promise((r) => setTimeout(() => r(null), 1500))])
  if (got?.items?.[0]) return call('file.take', { path: got.items[0].path, name: file.name })
  let sent = null
  for (let from = 0; from === 0 || from < file.size; from += 512 * 1024) sent = await call('file.put', { name: file.name, data: await base64(file.slice(from, from + 512 * 1024)), ...(sent ? { upload: sent.upload } : {}) })
  return sent
}

// ---------- what to read ----------
async function startReading(method, d, button) {
  if (!READ.upload && !READ.text.trim()) { say(t('read.nothing'), { error: true }); return byId('read-text')?.focus() }
  if (!READ.upload && READ.text.length > MOST_TEXT) return byId('read-text')?.focus()
  if (READ.kind === 'reply' && !READ.target) { say(t('read.which_order'), { error: true }); return byId('read-target')?.focus() }
  await run(async () => {
    const target = ['reply', 'delivery'].includes(READ.kind) ? READ.target : ['prices', 'bill'].includes(READ.kind) ? READ.vendor?.id : null
    const { id } = await call(method, { kind: READ.kind, ...(READ.upload ? { upload: READ.upload.upload } : { text: READ.text }), ...(target ? { target } : {}) })
    KEPT.delete(id)
    Object.assign(READ, { text: '', upload: null })
    go(`read/${id}`)
  }, button)
}
function newReading(d) {
  const only = TABLE_ONLY.includes(READ.kind)
  const count = h('p', { class: 'hint', id: 'read-count' })
  const tell = () => { const over = READ.text.length > MOST_TEXT; count.textContent = over ? t('read.too_long', { n: READ.text.length, most: MOST_TEXT }) : ''; count.className = over ? 'why' : 'hint'; box.setAttribute('aria-invalid', String(over)) }
  const box = h('textarea', { id: 'read-text', class: 'drop', 'aria-label': t('read.text'), placeholder: t(`read.place_${READ.kind}`), oninput: (e) => { READ.text = e.target.value; tell() } })
  box.value = READ.text
  tell()
  const input = h('input', { type: 'file', hidden: true, id: 'read-file-input', accept: '.pdf,.txt,.csv,.tsv,.xlsx,.xml', 'aria-label': t('read.file'), onchange: (e) => { const [file] = e.target.files; if (file) readFile(file.name, () => sendFile(file)) } })
  const over = (on) => (e) => { e.preventDefault(); left.classList.toggle('over', on) }
  const target = d.targets && h('select', { id: 'read-target', 'aria-label': t(READ.kind === 'reply' ? 'read.order' : 'read.receipt'), onchange: (e) => { READ.target = Number(e.target.value) || null } }, h('option', { value: '' }, t(READ.kind === 'reply' ? 'read.which_order' : 'read.find_receipt')), d.targets.map((x) => h('option', { value: x.id, selected: x.id === READ.target }, `${x.number} · ${x.vendor}`)))
  const left = h('section', { class: 'reading', ondragover: over(true), ondragleave: over(false), ondrop: (e) => { over(false)(e); const [file] = e.dataTransfer.files; if (file) readFile(file.name, () => sendFile(file)) } },
    h('div', { class: 'cols' }, labelled(t('read.kind'), h('select', { id: 'read-kind', 'aria-label': t('read.kind'), onchange: (e) => { Object.assign(READ, { kind: e.target.value, target: null }); reload() } }, READ_KINDS.map((k) => h('option', { value: k, selected: k === READ.kind }, t(`read.kind_${k}`))))), target && labelled(t(READ.kind === 'reply' ? 'read.order' : 'read.receipt'), target)),
    READ.busy ? h('div', { class: 'item still file-in', role: 'status' }, h('span', { class: 'pair clip' }, spin(), h('span', { class: 'clip' }, t('read.file_moving', { name: READ.busy })))) : READ.upload ? h('div', { class: 'item still file-in' }, h('span', {}, h('span', { class: 'pair clip' }, svg('file'), h('b', { class: 'clip' }, READ.upload.name)), icoBtn('x', t('read.file_drop'), () => { READ.upload = null; show() }))) : [box, count],
    h('div', { class: 'pair' }, btn([svg('file'), t(READ.upload ? 'read.file_other' : 'read.file')], () => input.click(), '', { id: 'read-file' }), h('span', { class: 'hint' }, t('read.file_hint'))), input,
    h('div', { class: 'read-acts' }, !only && btn(t('read.ai'), (e) => startReading('read.start', d, e.currentTarget), 'fill', { id: 'read-ai', disabled: !S.model_there || !!READ.busy }), btn(t(only ? 'read.table_only' : 'read.table'), (e) => startReading('read.table', d, e.currentTarget), only ? 'fill' : '', { id: 'read-table', disabled: !!READ.busy })),
    h('p', { class: 'hint' }, only ? t('read.table_hint') : S.model_there ? t(`read.sends_${READ.kind}`) : t('read.no_model')))
  const drop = (r) => async () => { if (await confirmAsk(t('read.drop_title'), t('read.drop_body'), t('read.drop'), true)) run(async () => { await call('read.drop', { id: r.id }); KEPT.delete(r.id) }) }
  return [h('div', { class: 'bar' }, h('h1', {}, t('tabs.open_read'))),
    h('div', { class: 'reader' }, left, h('section', {}, h('h2', { class: 'part first-part' }, t('read.before')), !d.list.length ? h('p', { class: 'hint' }, t('read.before_none')) : h('ul', { class: 'stack' }, d.list.map((r) => h('li', { class: 'before', 'data-id': r.id },
      h('button', { class: 'item', type: 'button', onclick: () => go(`read/${r.id}`) }, h('span', {}, h('b', {}, t(`read.kind_${r.kind}`)), pill({ reading: 'go', done: 'done', failed: 'late', stopped: 'none' }[r.state], t(`read.state_${r.state}`))), h('span', { class: 'hint' }, h('span', { class: 'clip' }, r.first), h('span', { class: 'at-time' }, fmt.time(r.at)))),
      icoBtn('trash', t('read.drop'), drop(r)))))))]
}

// ---------- what was read ----------
const blankRow = (kind) => ({ name: '', src: null, check: [], ...Object.fromEntries((FIELDS[kind] ?? []).map(([key, k]) => [key, KINDS[k].number ? null : ''])), ...(kind === 'bill' ? { tax: S.tax, unit: '' } : {}), item_id: null })
function blankResult(d) {
  const { kind } = d
  if (kind === 'bill') return { vendor_id: null, vendor: '', vendor_ref: '', day: '', due: '', total: null, tax: null, srcs: {}, check: [], lines: [blankRow(kind)] }
  if (kind === 'request') return { orders: [{ vendor_id: null, vendor: '', arrival: '', lines: [blankRow(kind)] }] }
  if (kind === 'delivery') return { receipt_id: d.target, order: '', lines: [] }
  if (kind === 'reply') return { order_id: d.target, ack: true, changes: [] }
  return { vendor_id: null, rows: [blankRow(kind)] }
}
function keptOf(d) {
  if (!KEPT.has(d.id)) {
    const had = d.result, some = had && [had.lines, had.rows, had.orders, had.changes].some((x) => x?.length)
    const r = structuredClone(some || (had && d.state === 'done') ? had : { ...blankResult(d), ...(had?.vendor_id ? { vendor_id: had.vendor_id } : {}) })
    for (const x of r.rows ?? r.changes ?? []) x.on = x.state !== 'same' && !x.check?.includes('there')
    if (d.kind === 'uses') r.rows.sort((a, b) => !!a.item_id - !!b.item_id)
    KEPT.set(d.id, r)
  }
  return KEPT.get(d.id)
}
const itemsIn = (r) => [...(r.rows ?? []), ...(r.lines ?? []), ...(r.orders ?? []).flatMap((o) => o.lines)].map((x) => x.item_id).filter(Boolean)
/** The names of the items and vendors that were paired: an id says nothing to the person who checks the pair. */
async function learnNames(r) {
  const missing = () => itemsIn(r).some((id) => !NAMES.has(`i${id}`))
  for (let offset = 0, n = 1; missing() && offset < n; offset += 100) {
    const page = await call('items.list', { hidden: true, offset, limit: 100 })
    if (!page.rows.length) break
    n = page.n
    for (const i of page.rows) NAMES.set(`i${i.id}`, i.name)
  }
  const vendors = [r.vendor_id, ...(r.orders ?? []).map((o) => o.vendor_id)].filter((id) => id && !NAMES.has(`v${id}`))
  await Promise.all([...new Set(vendors)].map(async (id) => NAMES.set(`v${id}`, (await call('vendors.get', { id })).vendor.name)))
}
function hit(lines, scroll = false) {
  const all = [...document.querySelectorAll('#read-source p')]
  all.forEach((p, i) => p.classList.toggle('hit', lines.includes(i)))
  const box = byId('read-source'), first = all[lines.find((n) => n != null)]
  if (first && box && (scroll || first.offsetTop < box.scrollTop || first.offsetTop > box.scrollTop + box.clientHeight - 24)) box.scrollTop = first.offsetTop - box.clientHeight / 3
}
/** Marks what was read, and shows the line it came from. */
function readMark(d, src) {
  if (src == null) return null
  return h('button', { class: `pill ${d.by === 'model' ? 'read' : 'none'} from`, type: 'button', title: t('read.show_line'), onclick: (e) => { e.stopPropagation(); hit([src], true); if (narrow()) byId('read-source')?.scrollIntoView({ block: 'nearest' }) } }, svg(d.by === 'model' ? 'read' : 'list', 12), t(d.by === 'model' ? 'read.from' : 'read.from_table', { n: src + 1 }))
}
/** A field of what was read: it changes only what the screen holds until the person saves. */
function edit(o, key, kind, label, { need = false, ...props } = {}) {
  const k = KINDS[kind]
  const node = h('input', { type: kind === 'day' ? 'date' : 'text', class: k.number ? 'num' : '', inputmode: k.number ? 'decimal' : null, autocomplete: 'off', 'aria-label': label, value: k.write(o[key]), 'data-need': need || null, onchange: () => {
    const now = k.read(node.value)
    if (Number.isNaN(now)) { node.setAttribute('aria-invalid', 'true'); return say(t('error.number'), { error: true }) }
    o[key] = now
    if (o.check) o.check = o.check.filter((c) => c !== 'not_found' && c !== 'day_unclear' && !(c === 'there' && ['name', 'code'].includes(key)))
    drawAround(show)
  }, ...props })
  return node
}
const itemPick = (row, vendor_id, make, after) => finder({
  label: t('read.item_for', { name: row.name }), value: row.item_id ? NAMES.get(`i${row.item_id}`) ?? '' : '', placeholder: t(make), find: findItems(vendor_id), text: (i) => [i.name, i.code], makeKey: 'read.item_make', cls: 'item-pick',
  choose: (i) => { NAMES.set(`i${i.id}`, i.name); row.item_id = i.id; after?.(i); show() }, make: (name) => itemDialog(name, (i) => { NAMES.set(`i${i.id}`, i.name); row.item_id = i.id; reload() }),
})
const vendorPick = (o, label) => finder({
  id: 'read-vendor', label, value: o.vendor_id ? NAMES.get(`v${o.vendor_id}`) ?? '' : '', placeholder: o.vendor ? t('read.vendor_read', { name: o.vendor }) : t('bills.vendor_find'), find: findVendors, text: (v) => [v.name, v.tax_id], makeKey: 'bills.vendor_make',
  choose: (v) => { NAMES.set(`v${v.id}`, v.name); o.vendor_id = v.id; show() }, make: (name) => vendorDialog(name, (v) => { NAMES.set(`v${v.id}`, v.name); o.vendor_id = v.id; reload() }),
})
const readAmount = (l) => Math.round((l.qty ?? 0) * (l.price ?? 0) * 10 ** S.digits / 1e7)
function rowWarnings(l, fields) {
  const out = []
  if (l.order_price != null && l.price != null && l.price !== l.order_price) out.push(t('bills.price_differs', { order: fmt.moneyPrice(l.order_price), bill: fmt.moneyPrice(l.price) }))
  if (l.to_bill != null && l.qty > l.to_bill) out.push(t('bills.over', { most: fmt.many(l.to_bill, l.unit) }))
  for (const c of l.check ?? []) {
    if (['price', 'over'].includes(c) || (c === 'sum' && l.price == null)) continue
    if (c === 'not_found' && !fields.some(([key, k]) => k !== 'text' && (l[key] == null || l[key] === ''))) continue
    out.push(t(c === 'day_unclear' && l.day ? 'read.check_day_today' : `read.check_${c}`))
  }
  return out.map(wait)
}
/**
 * The rows of a result: a table, in a narrow window cards. `under(row)` stands below the name, `last(row)` at the end.
 * With `picks` only the marked rows are saved.
 */
function rowsOf(d, kind, rows, { under, last, lastName, picks = false, nameField = true, warn = rowWarnings }) {
  const fields = FIELDS[kind]
  const cells = rows.map((r, i) => {
    const label = (key) => `${r.name || t('read.row', { n: i + 1 })} ${fieldName(key)}`, need = !picks || r.on
    return {
      r, i, pick: picks && h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('read.take_row', { name: r.name }), onchange: (e) => { r.on = e.target.checked; show() } }),
      name: [nameField ? edit(r, 'name', 'text', label('name'), { need }) : h('span', { class: 'two' }, r.name), h('div', { class: 'under-name' }, readMark(d, r.src), under?.(r)), warn(r, fields)],
      fields: fields.map(([key, k, , must]) => [key, edit(r, key, k, label(key), { need: must && need })]), last: last?.(r),
      drop: icoBtn('trash', t('bills.line_delete', { name: r.name }), () => { rows.splice(rows.indexOf(r), 1); show() }),
    }
  })
  const on = (c) => ({ 'data-id': `r${c.i}`, onfocusin: () => hit([c.r.src]), onmouseenter: () => hit([c.r.src]), class: picks && !c.r.on ? 'left-out' : '' })
  if (narrow()) return h('div', { class: 'stack' }, cells.map((c) => { const x = on(c); return h('div', { ...x, class: `item still ${x.class}` }, h('div', { class: 'line-head' }, c.pick, h('div', {}, c.name), c.drop), h('div', { class: 'cols three' }, c.fields.map(([key, f]) => h('div', { class: 'field' }, h('span', { 'aria-hidden': 'true' }, fieldName(key)), f))), c.last != null && h('span', {}, h('span', { class: 'hint' }, lastName), c.last)) }))
  return h('div', { class: 'box wide' }, h('table', { class: 'lines read-rows', style: `min-width:${fields.reduce((n, f) => n + f[2], 190 + (picks ? 28 : 0) + (last ? 92 : 0))}px` }, h('thead', {}, h('tr', {}, picks && h('th', { style: 'width:28px' }), h('th', {}, fieldName('name')), fields.map(([key, k, w]) => h('th', { class: KINDS[k].number ? 'num' : '', style: `width:${w}px` }, fieldName(key))), last && h('th', { class: 'num', style: 'width:92px' }, lastName), h('th', { style: 'width:36px' }))),
    h('tbody', {}, cells.map((c) => h('tr', on(c), picks && h('td', {}, c.pick), h('td', { class: 'name-in' }, c.name), c.fields.map(([, f]) => h('td', {}, f)), last && h('td', { class: 'num' }, c.last), h('td', {}, c.drop))))))
}
const addRow = (rows, kind) => btn([svg('plus'), t('read.row_add')], () => { rows.push({ ...blankRow(kind), on: true }); show(); [...document.querySelectorAll('#read-result [data-need]')].filter((x) => x.getAttribute('aria-label').endsWith(fieldName('name'))).at(-1)?.focus() }, 'small', { id: 'read-row-add' })

/** A line without a vendor goes to the order for the vendor of the item that was chosen for it. */
function toVendor(r, from, line, item) {
  if (from.vendor_id || !item.vendor_id) return
  NAMES.set(`v${item.vendor_id}`, item.vendor)
  let to = r.orders.find((o) => o.vendor_id === item.vendor_id)
  if (!to) r.orders.push(to = { vendor_id: item.vendor_id, vendor: item.vendor, arrival: from.arrival, lines: [] })
  to.lines.push(line)
  from.lines.splice(from.lines.indexOf(line), 1)
  if (!from.lines.length) r.orders.splice(r.orders.indexOf(from), 1)
}

/** What waits in the receipt and is not in the note. The person says whether it did not come. */
const notInNote = (receipt, r) => (receipt?.lines ?? []).filter((x) => r.lines.every((l) => l.receipt_line_id !== x.id))
function missingLines(receipt, r) {
  const lost = notInNote(receipt, r)
  if (!lost.length) return null
  const choice = (v, text) => h('label', { class: 'pair' }, h('input', { type: 'radio', name: 'missing', id: `missing-${v}`, checked: (r.missing ?? 'zero') === v, onchange: () => { r.missing = v; show() } }), text)
  return h('div', { class: 'choices', id: 'read-missing', role: 'radiogroup', 'aria-label': t('read.missing', { n: lost.length }) }, wait(t('read.missing', { n: lost.length })),
    h('ul', {}, lost.map((x) => h('li', {}, `${x.name} · ${fmt.many(x.due_qty, x.unit)}`))), choice('zero', t('read.missing_zero')), choice('keep', t('read.missing_keep')))
}

const RESULT = {
  bill(d, r) {
    const byRate = new Map()
    for (const l of r.lines) byRate.set(l.tax ?? 0, (byRate.get(l.tax ?? 0) ?? 0) + readAmount(l))
    const net = [...byRate.values()].reduce((a, n) => a + n, 0), taxes = [...byRate].map(([rate, n]) => [rate, Math.round(n * rate / 10000)]), total = net + taxes.reduce((a, [, n]) => a + n, 0)
    const from = (key) => readMark(d, r.srcs?.[key])
    const head = (key, kind) => { const field = edit(r, key, kind, t(`fields.${key === 'vendor_ref' ? 'bill_ref' : key}`)); field.addEventListener('focus', () => hit([r.srcs?.[key]])); return field }
    return [h('div', { class: 'cols read-head' }, h('div', { class: 'field' }, h('span', {}, t('fields.vendor'), ' ', from('vendor')), vendorPick(r, t('fields.vendor'))), h('div', { class: 'field' }, h('span', {}, t('fields.bill_ref'), ' ', from('vendor_ref')), head('vendor_ref', 'text')),
      h('div', { class: 'field' }, h('span', {}, t('fields.day'), ' ', from('day')), head('day', 'day'), r.check.includes('day_unclear') && !r.day && wait(t('read.check_day_unclear'))), h('div', { class: 'field' }, h('span', {}, t('fields.due'), ' ', from('due')), head('due', 'day'), !r.due && h('span', { class: 'hint' }, t('read.due_by_terms')))),
    rowsOf(d, 'bill', r.lines, {
      last: (l) => fmt.amount(readAmount(l)), lastName: t('bills.amount'),
      under: (l) => (l.order_line_id ? h('span', { class: 'chip small-chip' }, l.order, icoBtn('x', t('read.unpair', { order: l.order }), () => { Object.assign(l, { order_line_id: null, order: null, order_price: null, to_bill: null }); show() })) : h('span', { class: 'hint' }, t('read.no_order'))),
    }), h('div', { class: 'under' }, addRow(r.lines, 'bill'), h('dl', { class: 'sum' }, h('dt', {}, t('fields.net')), h('dd', {}, fmt.money(net)), taxes.filter(([rate]) => rate).map(([rate, n]) => [h('dt', {}, t('bills.tax_of', { rate: fmt.rate(rate) })), h('dd', {}, fmt.money(n))]), h('dt', { class: 'all' }, t('fields.total')), h('dd', { class: 'all' }, fmt.money(total)), r.total != null && h('dd', { class: 'wide' }, r.total === total ? h('span', { class: 'fine' }, svg('check', 14), t('read.sum_same')) : wait(t('bills.read_total_differs', { total: fmt.money(r.total) }))))),
    r.check.includes('not_found') && wait(t('read.check_not_found'))]
  },
  delivery(d, r) {
    const { receipt } = d
    const choose = (l) => h('select', { 'aria-label': t('read.line_for', { name: l.name }), class: 'item-pick', onchange: (e) => { l.receipt_line_id = Number(e.target.value) || null; show() } }, h('option', { value: '' }, t('read.line_none')), receipt?.lines.map((x) => h('option', { value: x.id, selected: x.id === l.receipt_line_id }, `${x.name} · ${fmt.many(x.due_qty, x.unit)}`)))
    const change = (e) => {
      r.receipt_id = Number(e.target.value) || null
      for (const l of r.lines) l.receipt_line_id = null
      reload()
    }
    return [labelled(t('read.receipt'), h('select', { id: 'read-receipt', 'aria-label': t('read.receipt'), onchange: change }, h('option', { value: '' }, t('read.which_receipt')), d.targets.map((x) => h('option', { value: x.id, selected: x.id === r.receipt_id }, `${x.number} · ${x.vendor} · ${x.order}`)))),
      !r.lines.length ? h('p', { class: 'hint' }, t('read.nothing_read')) : rowsOf(d, 'delivery', r.lines, { nameField: false, under: (l) => receipt && choose(l), warn: (l) => (!l.receipt_line_id ? [wait(t('read.line_lost'))] : l.qty > (receipt?.lines.find((x) => x.id === l.receipt_line_id)?.due_qty ?? l.qty) ? [wait(t('read.line_over'))] : []), last: (l) => fmt.qty(receipt?.lines.find((x) => x.id === l.receipt_line_id)?.due_qty), lastName: t('receipts.ordered') }),
      r.lines.some((l) => l.receipt_line_id) && missingLines(receipt, r)]
  },
  reply(d, r) {
    const kind = { price: 'price', qty: 'qty', arrival: 'day' }, words = (field, v) => (v == null || v === '' ? '-' : field === 'price' ? fmt.moneyPrice(v) : field === 'qty' ? fmt.qty(v) : fmt.day(v))
    return [d.order && h('p', {}, link(d.order.number, () => go(`orders/${d.order.id}`)), ` · ${d.order.vendor}`), h('label', { class: 'pair' }, h('input', { type: 'checkbox', checked: r.ack, onchange: (e) => { r.ack = e.target.checked } }), t('read.ack')),
      !r.changes.length ? h('p', { class: 'hint' }, t('read.no_changes')) : h('div', { class: 'stack' }, r.changes.map((c, i) => h('div', { class: `item still change${c.on ? '' : ' left-out'}`, 'data-id': `r${i}`, onfocusin: () => hit([c.src]), onmouseenter: () => hit([c.src]) },
        h('label', { class: 'pair' }, h('input', { type: 'checkbox', checked: c.on, onchange: (e) => { c.on = e.target.checked; show() } }), h('span', { class: 'two' }, c.name || t('read.whole_order'))), h('div', { class: 'pair change-to' }, h('span', { class: 'hint' }, fieldName(c.field)), h('span', {}, words(c.field, c.was)), svg('right', 14), edit(c, 'now', kind[c.field], `${c.name} ${fieldName(c.field)}`, { need: c.on })), readMark(d, c.src))))]
  },
  prices(d, r) {
    const n = (state) => r.rows.filter((x) => x.on && x.state === state).length
    return [h('div', { class: 'cols' }, labelled(t('fields.vendor'), vendorPick(r, t('fields.vendor')))), h('p', { class: 'hint' }, t('read.prices_sum', { item: n('new_item'), price: n('new'), changed: n('changed') })),
      rowsOf(d, 'prices', r.rows, { picks: true, under: (x) => [itemPick(x, r.vendor_id, 'read.item_new'), x.state === 'changed' && x.was != null ? h('span', { class: 'hint' }, `${fmt.moneyPrice(x.was)} → ${fmt.moneyPrice(x.price)}`) : x.state && h('span', { class: 'hint' }, t(`read.price_${x.state}`))] }), addRow(r.rows, 'prices')]
  },
  request: (d, r) => [r.orders.map((o, i) => h('section', { class: 'group-of', 'data-id': `o${i}` }, h('div', { class: 'cols' }, labelled(t('fields.vendor'), vendorPick(o, t('fields.vendor'))), labelled(t('fields.arrival'), edit(o, 'arrival', 'day', t('fields.arrival')))),
    rowsOf(d, 'request', o.lines, { under: (l) => itemPick(l, o.vendor_id, 'read.item_choose', (i) => toVendor(r, o, l, i)) }), addRow(o.lines, 'request')))],
  uses(d, r) {
    const lost = r.rows.filter((x) => x.on && !x.item_id).length
    return [lost > 0 && wait(t('read.uses_lost', { n: lost })), rowsOf(d, 'uses', r.rows, { picks: true, under: (x) => itemPick(x, null, 'read.item_choose') }), addRow(r.rows, 'uses')]
  },
  items: (d, r) => [rowsOf(d, 'items', r.rows, { picks: true }), addRow(r.rows, 'items')],
  vendors: (d, r) => [rowsOf(d, 'vendors', r.rows, { picks: true }), addRow(r.rows, 'vendors')],
}
/** What `read.save` gets, or the reason why it cannot be saved yet. */
function toSave(d, r) {
  const clean = (rows) => rows.map(({ on, ...x }) => x), chosen = clean((r.rows ?? []).filter((x) => x.on))
  switch (d.kind) {
    case 'bill': return r.vendor_id ? { bill: r } : { no: 'read.need_vendor', at: 'read-vendor' }
    case 'delivery': {
      if (!r.receipt_id) return { no: 'read.which_receipt', at: 'read-receipt' }
      const sums = new Map()
      for (const l of r.lines) if (l.receipt_line_id) sums.set(l.receipt_line_id, (sums.get(l.receipt_line_id) ?? 0) + l.qty)
      return sums.size ? { receipt_id: r.receipt_id, missing: r.missing ?? 'zero', lines: [...sums].map(([receipt_line_id, qty]) => ({ receipt_line_id, qty })) } : { no: 'read.need_line' }
    }
    case 'reply': return { ack: r.ack, changes: clean(r.changes.filter((c) => c.on)) }
    case 'prices': return !r.vendor_id ? { no: 'read.need_vendor', at: 'read-vendor' } : chosen.length ? { vendor_id: r.vendor_id, rows: chosen } : { no: 'error.nothing_chosen' }
    case 'request': return r.orders.some((o) => !o.vendor_id && o.lines.length) ? { no: 'read.need_vendor', at: 'read-vendor' } : r.orders.some((o) => o.lines.some((l) => !l.item_id)) ? { no: 'read.need_item' } : { orders: r.orders.filter((o) => o.lines.length) }
    case 'uses': { const rows = chosen.filter((x) => x.item_id); return rows.length ? { rows } : { no: 'read.need_item' } }
    default: return chosen.length ? { rows: chosen } : { no: 'error.nothing_chosen' }
  }
}
async function saveReading(d, r, button) {
  const wrong = document.querySelector('#read-result [aria-invalid="true"]') ?? [...document.querySelectorAll('#read-result [data-need]')].find((x) => !x.value.trim())
  if (wrong) { wrong.setAttribute('aria-invalid', 'true'); say(t('read.fill_in'), { error: true }); return wrong.focus() }
  const { no, at, ...what } = toSave(d, r)
  if (no) { say(t(no), { error: true }); return at && byId(at)?.focus() }
  await run(async () => {
    const answer = await orderCall('read.save', { id: d.id, ...what }), { made = {}, refused = [] } = answer
    KEPT.delete(d.id)
    const orders = made.orders ?? []
    go({ bill: `bills/${made.bill}`, delivery: `receipts/${r.receipt_id}`, reply: `orders/${r.order_id ?? d.target}`, prices: `vendors/${r.vendor_id}`, request: orders.length === 1 ? `orders/${orders[0].id ?? orders[0]}` : 'orders', uses: 'items', items: 'items', vendors: 'vendors' }[d.kind])
    say(t(`read.saved_${d.kind}`, { n: made.n ?? what.lines?.length ?? what.changes?.length ?? 0 }) + refused.slice(0, 3).map((x) => ` · ${t('read.refused', { name: x.name, why: t(x.error) })}`).join(''), { ms: refused.length ? 12000 : 6000 })
  }, button)
}
/** The same text once more, in another way. The one before is over. */
const readAgain = (d, method, more = {}) => (e) => run(async () => {
  const { id } = await call(method, { kind: d.kind, text: d.text, ...(d.target ? { target: d.target } : {}), ...more })
  // The rules read the same text into the same place.
  if (id !== d.id) await call('read.drop', { id: d.id })
  KEPT.delete(d.id)
  KEPT.delete(id)
  go(`read/${id}`)
}, e.currentTarget)
function tableHead(d) {
  const { table } = d.result ?? {}
  if (!table) return null
  const change = (i) => (e) => {
    const columns = table.columns.map((c, n) => (n === i ? e.target.value || null : c === e.target.value ? null : c))
    readAgain(d, 'read.table', { columns })(e)
  }
  return h('details', { class: 'columns', open: !table.columns.includes('name') }, h('summary', {}, t('read.columns')), h('div', { class: 'cols three' }, table.head.map((name, i) => labelled(name || t('read.column', { n: i + 1 }), h('select', { 'aria-label': t('read.column_is', { name: name || i + 1 }), onchange: change(i) }, h('option', { value: '' }, t('read.column_skip')), COLUMNS[d.kind].map((c) => h('option', { value: c, selected: c === table.columns[i] }, fieldName(c))))))))
}
let readTimer
SCREENS['read.one'] = {
  async read(id) {
    const targetsOf = async (kind) => (kind === 'delivery' ? (await call('receipts.list', { show: 'open', limit: 100 })).rows : kind === 'reply' ? (await call('orders.list', { states: ['draft', 'sent', 'approval', 'order'], limit: 100 })).rows : null)
    if (id === 'new') {
      const [{ rows }, targets] = await Promise.all([call('read.list'), targetsOf(READ.kind)])
      return { list: rows, targets }
    }
    const d = await call('read.get', { id })
    if (d.state === 'reading') return d
    const r = keptOf(d)
    const [targets, receipt, order] = await Promise.all([d.kind === 'delivery' ? targetsOf('delivery') : null, d.kind === 'delivery' && r.receipt_id ? call('receipts.get', { id: r.receipt_id }) : null, d.kind === 'reply' && (r.order_id ?? d.target) ? call('orders.get', { id: r.order_id ?? d.target }) : null, learnNames(r)])
    for (const l of (receipt && r.lines) || []) l.receipt_line_id ??= receipt.receipt.lines.find((x) => x.name === l.name)?.id ?? null
    return { ...d, targets, receipt: receipt?.receipt, order: order?.order }
  },
  draw(d, id) {
    clearTimeout(readTimer)
    if (id === 'new') return newReading(d)
    const at = U.at, reading = d.state === 'reading', why = d.why && (typeof raw(d.why) === 'string' ? t(d.why) : errorText(d.why))
    if (reading) readTimer = setTimeout(() => { if (U.at === at) reload() }, 700)
    const again = [S.model_there && !TABLE_ONLY.includes(d.kind) && btn(t('read.again'), readAgain(d, 'read.start'), 'small', { id: 'read-again' }), d.by !== 'rules' && btn(t('read.table'), readAgain(d, 'read.table'), 'small', { id: 'read-table' })]
    const failed = d.state === 'failed' || d.state === 'stopped'
    return [h('div', { class: 'bar' }, btn([svg('left'), t('tabs.read')], () => go('read/new'), 'quiet small', { id: 'back' }), h('h1', {}, t(`read.kind_${d.kind}`)), !reading && [btn(t(`read.save_${d.kind}`), (e) => saveReading(d, keptOf(d), e.currentTarget), 'fill', { id: 'read-save' }), h('span', { class: 'hint' }, t('read.not_saved'))]),
      failed && h('div', { class: 'banner warn', role: 'alert', style: 'margin:0 0 8px' }, svg('alert'), h('span', {}, d.state === 'stopped' ? t('read.stopped') : why || t('read.failed'), ' ', t('read.or_write')), h('span', { class: 'gap' }), again),
      !failed && !reading && why && h('div', { class: 'banner', style: 'margin:0 0 8px' }, h('span', {}, why), h('span', { class: 'gap' }), again),
      h('div', { class: 'reader' }, h('section', {}, h('h2', { class: 'part first-part' }, t('bills.side_source')), h('div', { class: 'src', id: 'read-source', tabindex: 0, role: 'region', 'aria-label': t('bills.side_source') }, (d.text || t('read.opening')).split('\n').map((x) => h('p', {}, x || ' ')))),
        reading ? h('section', { class: 'empty', 'aria-live': 'polite' }, h('div', { class: 'pair' }, spin(), h('h2', {}, t('read.reading'))), h('p', {}, t('read.reading_body')), btn(t('read.stop'), () => run(() => call('read.stop', { id: d.id })), '', { id: 'read-stop' }))
          : h('section', { id: 'read-result', class: 'result' }, h('h2', { class: 'part first-part' }, t(failed ? 'read.by_hand' : 'read.result')), tableHead(d), RESULT[d.kind](d, keptOf(d))))]
  },
}

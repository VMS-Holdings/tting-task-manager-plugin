// Money that came in: recording it beside the invoice, the list of payments, and matching a bank statement.
const METHODS = ['transfer', 'cash', 'check', 'card']
const methodName = (m) => (METHODS.includes(m) ? t(`method.${m}`) : m)
const fromCents = (n, cur) => money((n / 100).toFixed(2), cur)

/** The fields of a payment. `room`: what the invoice can still take. `read()` gives the payment, or null while a number is wrong. */
function paymentFields(p, room, { enter }) {
  const now = { ...p }
  const left = h('small', { class: 'num', role: 'status' }), net = h('small', { class: 'num' })
  const wrong = h('div', { class: 'wide' })
  const inputs = {}
  const amountIn = (k, label, note, req) => {
    const value = now[k] === '' || (k === 'fee' && !cents(now[k])) ? '' : num(now[k], p.currency)
    inputs[k] = h('input', { id: `pay-${k}`, type: 'text', inputmode: 'decimal', class: 'num r', value, maxlength: 24,
      oninput: () => { now[k] = parseNum(inputs[k].value); inputs[k].classList.toggle('bad-in', now[k] === null); show() },
      onblur: () => { if (now[k] !== null && now[k] !== '') inputs[k].value = num(now[k], p.currency) },
      onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) enter() } })
    return h('div', { class: 'field' }, h('label', { for: `pay-${k}`, class: req ? 'req' : '' }, label), inputs[k], note)
  }
  const show = () => {
    const rest = room - cents(now.amount)
    left.textContent = now.amount === null ? t('bad.number') : rest < 0 ? t('bad.over_balance', { n: fromCents(room, p.currency) }) : t('pay.left', { n: fromCents(rest, p.currency) })
    left.classList.toggle('bad-text', now.amount === null || rest < 0)
    net.textContent = now.fee === null ? t('bad.number') : cents(now.fee) ? t('pay.net', { n: fromCents(cents(now.amount) - cents(now.fee), p.currency) }) : ''
    net.classList.toggle('bad-text', now.fee === null)
  }
  const later = h('small', {}, '')
  const dated = () => { later.textContent = now.date > S.today ? t('pay.scheduled') : '' }
  const text = (k, label, node) => { inputs[k] = node; return h('div', { class: 'field' }, h('label', { for: node.id, class: k === 'date' ? 'req' : '' }, label), node, k === 'date' && later) }
  const methods = () => [...new Set([...METHODS, ...S.settings.methods, now.method].filter(Boolean))].map((m) => h('option', { value: m }, methodName(m))).concat(h('option', { value: '+' }, t('pay.new_method')))
  const method = h('select', { id: 'pay-method', onchange: async () => {
    if (method.value !== '+') { now.method = method.value; return }
    method.value = now.method
    const name = await askMethod()
    if (!name) return
    now.method = name
    method.replaceChildren(...methods())
    method.value = name
  } }, methods())
  method.value = now.method
  const el = h('div', { class: 'fields' }, wrong,
    amountIn('amount', `${t('pay.amount', { currency: p.currency })}*`, left, true), amountIn('fee', t('pay.fee'), net),
    text('date', `${t('col.date')}*`, h('input', { id: 'pay-date', type: 'date', value: now.date, onchange: (e) => { now.date = e.target.value; dated() } })),
    text('method', t('col.method'), method),
    text('note', t('col.note'), h('textarea', { id: 'pay-note', rows: 3, maxlength: 1000, value: now.note, oninput: (e) => { now.note = e.target.value } })),
    text('ref', t('pay.ref'), h('input', { id: 'pay-ref', type: 'text', maxlength: 60, value: now.ref, oninput: (e) => { now.ref = e.target.value } })))
  show()
  dated()
  return { el, inputs, room(n) { room = n; show() }, dirty: () => ['amount', 'fee', 'date', 'method', 'note', 'ref'].some((k) => now[k] !== p[k]),
    wrong(problems) {
      wrong.replaceChildren(problemBox(problems))
      if (problems.some((x) => x.key === 'bad.over_balance')) left.textContent = ''
      for (const x of problems) inputs[x.field]?.classList.add('bad-in')
      ;(inputs[problems[0].field] ?? inputs.amount).focus()
    },
    read() {
      wrong.replaceChildren()
      const problems = ['amount', 'fee'].filter((k) => now[k] === null).map((k) => ({ field: k, key: 'bad.number' }))
      if (!now.date) problems.push({ field: 'date', key: 'bad.date' })
      if (problems.length) { this.wrong(problems); return null }
      return { ...now, fee: now.fee || '0' }
    } }
}
async function askMethod() {
  let name = ''
  const ok = await fieldsDialog({ title: t('pay.new_method'), width: 380, ok: t('act.add'), fields: [{ k: 'name', type: 'input', label: t('col.name'), req: true }], save: async (v) => {
    name = v.name.trim().slice(0, 40)
    if (!name) return { ok: false, problems: [{ field: 'name', key: 'pay.method_empty' }] }
    if (METHODS.includes(name) || S.settings.methods.includes(name)) return true
    const got = await call('settings.save', { settings: { methods: [...S.settings.methods, name] } })
    if (got.ok) S.settings = got.settings
    return got
  } })
  return ok ? name : ''
}
/** Saves a payment, asking first when the invoice is still a draft or was changed elsewhere. True when it is saved. */
async function savePayment(fields, payment, draft) {
  const send = async (more) => {
    const got = await attempt(() => call('payment.save', { payment, ...more }))
    if (!got) return false
    if (got.ok) return true
    if (got.draft) return (await askDraft()) ? send({ ...more, mark_sent: true }) : false
    if (got.problems) { fields.wrong(got.problems); return false }
    const c = got.conflict
    const pick = await dialog({ title: t(c.gone ? 'conflict.gone' : 'conflict.title'), width: 460,
      body: h('div', { class: 'stack' }, h('p', {}, c.gone ? t('conflict.gone_body') : t('conflict.body', { fields: c.fields.map((f) => (typeof raw(`col.${f}`) === 'string' ? t(`col.${f}`) : f)).join(', ') })), !c.gone && h('p', { class: 'dim' }, t('conflict.load_note'))),
      buttons: c.gone ? [{ label: t('conflict.as_new'), run: () => 'mine' }, { label: t('act.leave'), run: () => 'load' }] : [{ label: t('conflict.load'), run: () => 'load' }, { label: t('conflict.mine'), run: () => 'mine' }, { label: t('act.stay') }] })
    if (pick === 'load') return 'load'
    if (pick !== 'mine') return false
    if (c.gone) { payment.id = null; payment.rev = 0 }
    return send({ ...more, force: true })
  }
  return send(draft && !S.settings.ask_draft_payment ? { mark_sent: true } : {})
}
async function askDraft() {
  const never = h('input', { type: 'checkbox', id: 'never-ask' })
  const yes = await dialog({ title: t('pay.draft_title'), width: 440, body: h('div', { class: 'stack' }, h('p', {}, t('pay.draft_body')), h('label', { class: 'check' }, never, t('pay.never_ask'))),
    buttons: [{ label: t('pay.draft_ok'), run: () => ({ never: never.checked }) }, { label: t('act.cancel') }] })
  if (yes?.never) { const got = await attempt(() => call('settings.save', { settings: { ask_draft_payment: false } })); if (got?.ok) S.settings = got.settings }
  return !!yes
}

/** Recording a payment in the place of the document, beside the list. Gives `update`, for when the invoice has changed meanwhile. */
async function payPane(det, doc, back) {
  det.replaceChildren(grayLines(6))
  let got
  try { got = await call('payment.new', { doc_id: doc.id }) } catch (e) { return det.replaceChildren(failed(e, () => payPane(det, doc, back))) }
  let saving = false, fields, ok, facts
  const save = async () => {
    const read = fields.read()
    if (!read || saving) return
    saving = ok.disabled = true
    const saved = await savePayment(fields, read, got.draft)
    saving = ok.disabled = false
    if (!saved) return
    leaveGuard = null
    await back()
    await changed()
    if (saved === true) say(t(read.date > S.today ? 'pay.saved_later' : 'pay.saved', { n: money(read.amount, read.currency) }))
  }
  const lines = ({ payment, balance, room }) => [[t('col.contact'), payment.contact], [t('pay.no'), comma(payment.no)], [t('col.balance'), money(balance, payment.currency)], room !== balance && [t('pay.room'), money(room, payment.currency)]].filter(Boolean).map(([a, b]) => h('div', {}, h('small', {}, a), h('b', {}, b)))
  const paint = () => {
    fields = paymentFields(got.payment, cents(got.room), { enter: save })
    ok = btn(t('new.payment'), save, 'pri', { id: 'pay-save' })
    leaveGuard = async () => !fields.dirty() || confirmAsk(t('ask.leave'), t('ask.leave_body'), t('act.leave'), true)
    det.replaceChildren(h('div', { class: 'form' },
      h('div', { class: 'hd' }, icoBtn('left', t('nav.back'), back, { class: 'icon only-narrow' }), h('h1', {}, t('pay.title', { number: doc.number })), h('span', { class: 'gap' }), icoBtn('x', t('act.close'), back, { id: 'close' })),
      h('div', { class: 'sheet' }, facts = h('div', { class: 'facts num' }, lines(got)), h('div', { class: 'zone' }, fields.el)),
      h('div', { class: 'foot' }, ok, btn(t('act.cancel'), back, '', { id: 'pay-cancel' }))))
  }
  paint()
  fields.inputs.amount.focus()
  fields.inputs.amount.select()
  return {
    /** What is written stays, and is held against what is still open now. */
    update(now) {
      if (saving) return
      got = now
      if (!fields.dirty()) { TYPED.field = null; return paint() }
      fields.room(cents(now.room))
      facts.replaceChildren(...lines(now))
    },
  }
}
/** Changing one payment, in a window. */
async function editPayment(p) {
  const got = await attempt(() => call('doc.get', { id: p.doc_id }))
  if (!got) return changed()
  const others = got.payments.filter((x) => x.id !== p.id).reduce((n, x) => n + cents(x.amount), 0)
  const fields = paymentFields(p, cents(got.totals.total) - cents(got.writeoff) - others, { enter: () => byId('pay-save')?.click() })
  const result = await dialog({ title: t('pay.edit', { number: p.number }), body: h('div', { class: 'stack' }, h('p', { class: 'dim' }, `${p.contact} `, h('span', { class: 'num' }, t('pay.no_line', { n: p.no }))), fields.el), width: 600,
    guard: async () => !fields.dirty() || confirmAsk(t('ask.leave'), t('ask.leave_body'), t('act.leave'), true),
    buttons: [{ label: t('act.save'), id: 'pay-save', run: async () => { const read = fields.read(); return read ? savePayment(fields, read, false) : false } },
      { label: t('do.delete'), cls: 'red', run: async () => ((await deletePayment(p)) ? 'deleted' : false) }, { label: t('act.cancel'), run: () => 'cancel' }] })
  if (!result || result === 'cancel') return
  await changed()
  if (result === true) say(t('say.saved'))
}
async function deletePayment(p) {
  if (!(await confirmAsk(t('pay.delete', { n: money(p.amount, p.currency) }), t('pay.delete_body', { number: p.number }), t('do.delete'), true))) return false
  const got = await attempt(() => call('payment.delete', { ids: [p.id] }))
  if (got) say(t('say.deleted', { n: got.done }))
  return !!got
}
const openFolds = new Set()
/** The payments of an invoice as one line over its paper. */
function paymentFold(d) {
  const open = openFolds.has(d.id)
  const came = d.payments.filter((p) => !p.scheduled)
  const sum = came.reduce((n, p) => n + cents(p.amount), 0)
  const box = h('div', { class: 'foldline num' }, h('button', { type: 'button', id: 'payments', 'aria-expanded': String(open), onclick: () => { openFolds[open ? 'delete' : 'add'](d.id); box.replaceWith(paymentFold(d)); byId('payments')?.focus() } },
    svg('pay', 15), h('span', { class: 't' }, came.length ? t('pay.line', { n: came.length, amount: fromCents(sum, d.currency) }) : t('pay.line_later')), came.length < d.payments.length && came.length > 0 && h('span', { class: 'tag plain' }, t('pay.later_n', { n: d.payments.length - came.length })), h('span', { class: 'gap' }), svg(open ? 'up' : 'down', 14)),
  open && d.payments.map((p) => h('div', { 'data-id': `pay-${p.id}` }, h('span', {}, dayShort(p.date)), h('span', { class: 't dim' }, methodName(p.method), p.ref && ` ${p.ref}`), p.scheduled && h('span', { class: 'tag plain' }, t('state.scheduled')), h('span', { class: 'sum' }, money(p.amount, p.currency)),
    icoBtn('pen', t('do.edit'), () => editPayment(p), { class: 'icon sm' }), icoBtn('trash', t('do.delete'), async () => { if (await deletePayment(p)) await changed() }, { class: 'icon sm' }))))
  return box
}
/** Picks one of the invoices still to be paid; `then` gets its row. */
function pickInvoice(then = (r) => go({ at: 'list', kind: 'invoice', id: r.id, pay: true }), currency) {
  const list = h('div', { class: 'picklist' }, grayLines(4))
  let turn = 0, timer
  const read = async (q) => {
    const mine = ++turn
    try {
      const got = await call('docs.list', { kind: 'invoice', filter: 'unpaid', q, sort: 'due', dir: 'asc', offset: 0, currency })
      if (mine !== turn) return
      const rows = got.rows.filter((r) => cents(r.balance) > 0)
      list.replaceChildren(...(rows.length ? rows.map((r) => h('button', { class: 'pick num', type: 'button', 'data-pick': r.id, 'data-id': r.id, onclick: () => { shut(); then(r) } }, h('b', { class: 'cut' }, r.contact), h('b', {}, money(r.balance, r.currency)), h('small', { class: 'pair' }, h('span', { class: 'cut' }, r.number), h('span', {}, t('pay.due', { date: dayShort(r.due) }))), stateTag(r)))
        : [h('p', { class: 'dim', style: 'padding:18px 10px' }, t(q ? 'list.none' : 'pay.nothing_due'))]))
    } catch (e) { list.replaceChildren(failed(e, () => read(q))) }
  }
  let shut = () => {}
  read('')
  return dialog({ title: t('pay.pick'), width: 520, body: (close) => { shut = close; return h('div', { class: 'stack' }, h('input', { type: 'text', id: 'pick-find', maxlength: 100, placeholder: t('pay.pick_find'), 'aria-label': t('pay.pick_find'), oninput: (e) => { clearTimeout(timer); const q = e.target.value.trim(); timer = setTimeout(() => read(q), 200) } }), list) } })
}

// ---------- the list of payments ----------
const PAYSORT = { sort: 'date', dir: 'desc' }
screens.payments = async (first, root) => {
  let route = first, rows = null, total = 0, turn = 0, reading = false
  const body = h('div', { class: 'body', onscroll: () => more() })
  root.append(body)
  const query = () => ({ q: route.q ?? '', ...PAYSORT, doc_id: route.doc_id, contact_id: route.contact_id })
  const filtered = () => route.q || route.doc_id || route.contact_id
  const line = (p) => h('tr', { class: 'press', 'data-pay': p.id, 'data-id': p.id, onclick: () => editPayment(p) }, h('td', { class: 'day' }, link(dayShort(p.date), () => {}), ' ', p.scheduled && h('span', { class: 'tag plain' }, t('state.scheduled')), p.sample && sampleTag(p)), h('td', { class: 'hide7' }, comma(p.no)), h('td', { class: 'wide', title: p.contact }, h('span', { class: 'cut' }, p.contact)),
    h('td', {}, link(p.number, (e) => { e.stopPropagation(); go({ at: 'list', kind: 'invoice', id: p.doc_id }) })), h('td', { class: 'hide7' }, methodName(p.method)), h('td', { class: 'hide10' }, h('span', { class: 'cut' }, p.ref)), h('td', { class: 'r' }, h('b', {}, cell(p.amount, p.currency))))
  const tbody = h('tbody')
  async function more() {
    if (reading || !rows || rows.length >= total || body.scrollTop + body.clientHeight < body.scrollHeight - 900) return
    reading = true
    const mine = turn, got = await attempt(() => call('payments.list', { ...query(), offset: rows.length }))
    reading = false
    if (!got || mine !== turn || !got.rows.length) return
    rows.push(...got.rows)
    tbody.append(...got.rows.map(line))
  }
  const draw = (inside) => {
    const head = (c, label, cls = '') => h('th', { class: cls, 'aria-sort': PAYSORT.sort === c ? (PAYSORT.dir === 'asc' ? 'ascending' : 'descending') : null }, h('button', { type: 'button', 'data-sort': c, onclick: () => { Object.assign(PAYSORT, { sort: c, dir: PAYSORT.sort === c && PAYSORT.dir === 'desc' ? 'asc' : 'desc' }); load(true) } }, label, PAYSORT.sort === c && svg(PAYSORT.dir === 'asc' ? 'up' : 'down', 12)))
    const chip = (text, without) => h('span', { class: 'chip' }, h('span', { class: 'cut' }, text), icoBtn('x', t('list.clear_filter'), () => go({ ...route, ...without }, { replace: true })))
    const kept = body.scrollTop
    tbody.replaceChildren(...(rows ?? []).map(line))
    body.replaceChildren(
      h('div', { class: 'head' }, h('h1', {}, t('nav.payments')), h('span', { class: 'gap' }), btn([svg('plus', 15), t('new.payment')], () => NEW.payment(), 'pri', { id: 'new' }),
        icoBtn('more', t('act.more'), (e) => menu(e.currentTarget, [{ label: t('bank.title'), icon: 'bank', act: 'bank', run: () => go({ at: 'bank' }) }, null, ...exportItems('payment', query)], { right: true }), { id: 'more', class: 'icon box', 'aria-haspopup': 'menu' })),
      h('div', { class: 'chips' }, route.q && chip(t('list.found', { q: route.q, n: total }), { q: undefined }), route.doc_id && chip(t('pay.of', { number: rows?.[0]?.number ?? '' }), { doc_id: undefined }), route.contact_id && chip(contactName(route.contact_id), { contact_id: undefined })),
      inside ?? (rows.length ? h('table', { class: 'grid num' }, h('thead', {}, h('tr', {}, head('date', t('col.date')), h('th', { class: 'hide7' }, t('col.number')), head('contact', t('col.contact'), 'wide'), head('number', t('pay.invoice')), h('th', { class: 'hide7' }, t('col.method')), h('th', { class: 'hide10' }, t('pay.ref')), head('amount', t('col.amount'), 'r'))), tbody)
        : filtered() ? h('div', { class: 'empty' }, h('p', {}, t('list.none')), btn(t('act.all'), () => go({ at: 'payments' }, { replace: true })))
          : h('div', { class: 'empty' }, h('p', {}, t('pay.empty')), h('div', {}, btn([svg('plus', 14), t('new.payment')], () => NEW.payment()), btn([svg('bank', 14), t('bank.title')], () => go({ at: 'bank' }))))))
    body.scrollTop = kept
  }
  async function readRows() {
    const mine = ++turn, pages = rows ? Math.max(1, Math.ceil(rows.length / PAGE)) : 1
    const got = await Promise.all(Array.from({ length: pages }, (_, i) => call('payments.list', { ...query(), offset: i * PAGE })))
    return () => {
      if (mine !== turn) return
      rows = got.flatMap((g) => g.rows)
      total = got[0].total
      draw()
    }
  }
  async function load(again = false) {
    if (!again) { rows = null; draw(grayLines(7)) }
    try { (await readRows())() } catch (e) { rows ? sayError(e) : draw(failed(e, () => load())) }
  }
  root.move = (next) => { if (next.at !== 'payments') return false; route = next; load(); return true }
  root.refresh = readRows
  await load()
}

// ---------- matching a bank statement ----------
// Kept outside the screen, so reading goes on while the person looks at something else.
const BANK = { text: '', file: null, busy: false, rows: null, by: '', columns: null, turn: 0, draw: () => {} }
async function readBank(columns) {
  if (BANK.busy) return
  if (!BANK.file && !BANK.text.trim()) { byId('bank-text')?.focus(); return say(t('error.nothing'), { error: true }) }
  const mine = ++BANK.turn
  BANK.busy = true
  BANK.draw()
  const got = await attempt(() => call('bank.read', BANK.file ? { b64: BANK.file.b64, name: BANK.file.name, ...(columns && { columns }) } : { text: BANK.text, ...(columns && { columns }) }))
  if (mine !== BANK.turn) return
  BANK.busy = false
  if (got) {
    BANK.columns = got.need_columns ?? null
    if (!BANK.columns) Object.assign(BANK, { rows: got.rows.map((r) => ({ ...r })), by: got.by })
    if (U.route.at !== 'bank') say(t('bank.done'), { act: [t('act.open'), () => go({ at: 'bank' })], ms: 15000 })
    else if (got.by === 'rules' && !BANK.columns) say(t('bank.by_rules'), { ms: 6000 })
  }
  BANK.draw()
}
async function takeBankFile(file) {
  if (!file) return
  if (file.size > 1e6) return say(t('error.bank_big'), { error: true })
  const got = await attempt(() => readFile(file))
  if (!got) return
  BANK.file = got
  readBank()
}
const resetBank = () => { BANK.turn++; Object.assign(BANK, { text: '', file: null, busy: false, rows: null, columns: null }); BANK.draw() }

function bankInput() {
  const pick = h('input', { type: 'file', id: 'bank-file', accept: '.csv,.txt,.tsv,text/csv,text/plain', hidden: true, onchange: (e) => { takeBankFile(e.target.files[0]); e.target.value = '' } })
  const area = h('textarea', { id: 'bank-text', value: BANK.text, placeholder: t('bank.placeholder'), 'aria-label': t('bank.placeholder'), readOnly: BANK.busy, oninput: () => { BANK.text = area.value; BANK.file = null } })
  const drop = h('div', { class: 'drop', ondragover: (e) => { e.preventDefault(); drop.classList.add('over') }, ondragleave: () => drop.classList.remove('over'), ondrop: (e) => { e.preventDefault(); drop.classList.remove('over'); takeBankFile(e.dataTransfer.files[0]) } }, area)
  return [h('p', { class: 'dim' }, t('bank.lead')), drop, h('div', { class: 'bar' },
    BANK.busy ? [h('button', { class: 'btn pri', type: 'button', disabled: true }, spin(), t('bank.reading')), btn(t('act.stop'), () => { BANK.turn++; BANK.busy = false; BANK.draw() }, '', { id: 'bank-stop' }), h('span', { class: 'dim small' }, t('home.reading_note'))]
      : [btn([svg('spark', 15), t('bank.read')], () => readBank(), 'pri', { id: 'bank-read' }), btn([svg('file', 14), t('bank.file')], () => pick.click()), BANK.file && h('span', { class: 'dim' }, BANK.file.name)], pick)]
}
/** The process could not tell which column is which. */
function bankColumns() {
  const { headers, sample } = BANK.columns
  const picked = {}
  const field = (k) => h('div', { class: 'field' }, h('label', { for: `bank-${k}` }, t(`bank.col_${k}`)), select('', [['', t('act.pick')], ...headers.map((x, i) => [x, x || String(i + 1)])], (v) => { picked[k] = v; ok.disabled = !(picked.date && picked.amount) }, { id: `bank-${k}` }))
  const ok = btn(t('bank.read'), () => readBank(picked), 'pri', { id: 'bank-columns', disabled: true })
  return [h('p', {}, t('bank.columns')), h('div', { class: 'cols' }, ['date', 'amount', 'name'].map(field)),
    h('div', { class: 'box', style: 'overflow:auto' }, h('table', { class: 'grid num' }, h('thead', {}, h('tr', {}, headers.map((x) => h('th', {}, x)))), h('tbody', {}, sample.map((r) => h('tr', {}, r.map((x) => h('td', {}, x))))))),
    h('div', { class: 'bar' }, ok, btn(t('bank.again'), resetBank))]
}
function bankTable() {
  const rows = BANK.rows
  const ready = (r) => r.on && r.doc_id && cents(r.apply) > 0
  const save = btn('', saveBank, 'pri', { id: 'bank-save' })
  const count = () => { const n = rows.filter(ready).length; save.textContent = t('bank.save', { n }); save.disabled = !n }
  const line = (r) => {
    const box = h('input', { type: 'checkbox', checked: ready(r), disabled: !r.doc_id, 'aria-label': t('bank.include', { name: r.payer }), onchange: (e) => { r.on = e.target.checked; count() } })
    const pick = () => pickInvoice((d) => {
      Object.assign(r, { doc_id: d.id, number: d.number, contact: d.contact, apply: cents(r.amount) > cents(d.balance) ? d.balance : r.amount, rest: cents(r.amount) > cents(d.balance) ? ((cents(r.amount) - cents(d.balance)) / 100).toFixed(2) : '', on: true, why: null, why_text: '', left: null, split: null })
      row.replaceWith(row = line(r))
      count()
    }, r.currency)
    let row = h('tr', { 'data-id': rows.indexOf(r) }, h('td', { class: 'tick' }, box), h('td', { class: 'day' }, dayShort(r.date), r.doubt && h('i', { class: 'doubt', title: t('bank.doubt'), role: 'img', 'aria-label': t('bank.doubt') })), h('td', {}, h('span', { class: 'cut', title: r.payer }, r.payer)),
      h('td', { class: 'r' }, h('b', {}, cell(r.amount, r.currency)), r.apply !== r.amount && r.doc_id && h('div', { class: 'dim small' }, t('bank.apply', { n: money(r.apply, r.currency) }))),
      h('td', {}, r.doc_id ? link(r.number, pick, { title: t('bank.change') }) : btn(t('bank.pick'), pick, 'sm')),
      h('td', { class: 'wide' }, r.left ? h('span', { class: 'bad-text' }, r.left) : h('span', { class: 'dim' }, r.why ? say_(r.why.key, { currency: r.currency, ...r.why.vars }) : r.why_text), cents(r.rest) > 0 && h('div', { class: 'small', style: 'color:var(--amber)' }, t('bank.rest', { n: money(r.rest, r.currency) }))))
    return row
  }
  count()
  return [h('p', { class: 'dim' }, t('bank.check')), h('div', { class: 'box' }, h('table', { class: 'grid num' }, h('thead', {}, h('tr', {}, h('th', { class: 'tick' }), h('th', {}, t('col.date')), h('th', {}, t('bank.payer')), h('th', { class: 'r' }, t('col.amount')), h('th', {}, t('pay.invoice')), h('th', { class: 'wide' }, t('bank.why')))), h('tbody', {}, rows.map(line)))),
    h('div', { class: 'bar' }, save, btn(t('bank.again'), resetBank))]
}
async function saveBank() {
  const chosen = BANK.rows.filter((r) => r.on && r.doc_id && cents(r.apply) > 0)
  const save = byId('bank-save')
  save.disabled = true
  const got = await attempt(() => call('bank.save', { rows: chosen.map((r) => ({ date: r.date, doc_id: r.doc_id, amount: r.apply, payer: r.payer })) }))
  if (!got) { save.disabled = false; return }
  const left = new Map(got.left.map((x) => [chosen[x.index], problemText(x)]))
  BANK.rows = BANK.rows.filter((r) => !chosen.includes(r) || left.has(r)).map((r) => Object.assign(r, { left: left.get(r) ?? null, on: left.has(r) ? false : r.on }))
  await reboot()
  const text = t('bank.saved', { n: got.done })
  if (!left.size) { resetBank(); await go({ at: 'payments' }, { replace: true }); return say(text) }
  BANK.draw()
  say(`${got.done ? text : ''} ${t('bank.left', { n: left.size })}`.trim(), { error: !got.done, ms: 6000 })
}
screens.bank = (route, root) => {
  const inside = h('div', { class: 'bank' })
  root.append(h('div', { class: 'body' }, h('div', { class: 'head' }, h('h1', {}, t('bank.title')), h('span', { class: 'gap' }), icoBtn('x', t('act.close'), () => goBack({ at: 'payments' }), { id: 'close' })), inside))
  BANK.draw = () => { if (inside.isConnected) inside.replaceChildren(...(BANK.columns ? bankColumns() : BANK.rows ? bankTable() : bankInput()).flat()) }
  root.esc = () => { goBack({ at: 'payments' }); return true }
  BANK.draw()
}

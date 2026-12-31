// Writing a quote, a delivery note, an invoice or a recurring invoice, and reading one from a text.
ICONS.minus = '<path d="M5 12h14"/>'
const BLANK_LINE = { part: false, item: null, name: '', detail: '', qty: '1', unit: '', price: '', price_own: false, discount_kind: 'percent', discount: '0', tax: null, amount: 0 }
const DOC_KEYS = ['customer', 'who', 'date', 'terms', 'ref', 'order_no', 'staff', 'price_list', 'tax_mode', 'discount_place', 'discount_when', 'discount_kind', 'discount', 'shipping', 'adjust_name', 'adjust', 'round_to', 'tax_own', 'notes', 'terms_text', 'fields', 'files', 'from']
const LINE_KEYS = ['part', 'item', 'name', 'detail', 'qty', 'unit', 'price', 'discount_kind', 'discount', 'tax']
const REC_KEYS = ['name', 'every', 'unit', 'start', 'until', 'then_do']
const valuesOf = (keys, o) => keys.map((k) => o[k] ?? null)
/** The document that is open in the form. `doc` is null when there is none. `rec`: what repeats it, for a recurring invoice. */
const FORM = { doc: null }

const paperKind = (kind) => (kind === 'recurring' ? 'invoice' : kind)
/** The due day of an invoice follows from its terms, unless the person chose the day. */
const ownDue = (doc) => (doc.kind !== 'invoice' || doc.terms === 'own') && (doc.due || '')
const written = () => JSON.stringify([valuesOf(DOC_KEYS, FORM.doc), FORM.doc.number_auto || FORM.doc.number, ownDue(FORM.doc), FORM.doc.lines.map((l) => valuesOf(LINE_KEYS, l)), FORM.rec && valuesOf(REC_KEYS, FORM.rec)])
const formHolds = () => !!FORM.doc && !FORM.locked && (FORM.was === null || written() !== FORM.was)
/** False once the person has left the form: an answer that comes later is thrown away. */
const inUse = (doc) => FORM.doc === doc && !!FORM.root?.isConnected
const inForm = (field) => FORM.root.querySelector(`[data-field="${CSS.escape(field)}"]:not([data-line] *)`)
const inLine = (line, field) => FORM.rows.get(line)?.querySelector(`[data-field="${field}"]`)
const isBlankLine = (l) => !l.part && !l.item && !l.name.trim() && !l.detail.trim() && !Number(typed(l.price))
const blankLine = (o = {}) => ({ ...BLANK_LINE, tax: FORM.tax, ...o })

/** Opens an empty form, or one that is filled: `args` as for `docs.blank`, or `read` with what was read from a text. */
async function openDocForm(kind, args = {}) {
  const at = `${PLACES[kind]}/new`
  if (U.at === at && screenOf(at).holds?.() && !(await confirmAsk(t('leave.title'), t('leave.body'), t('leave.go'), true))) return
  U.blank = args
  await go(at, { force: U.at === at || !!args.read })
  if (U.at !== at) U.blank = null
}

async function formData(kind, id, args) {
  if (kind === 'recurring') {
    if (id) { const rec = await call('recurring.get', { id }); return { rec, doc: rec.doc } }
    const doc = await call('docs.blank', { kind: 'invoice', ...args })
    return { doc, rec: { id: null, rev: 0, name: '', every: '1', unit: 'month', start: S.today, until: '', then_do: 'draft' } }
  }
  if (id) return { doc: await call('docs.get', { id }) }
  return { doc: args.read ? args.read.doc : await call('docs.blank', { kind, ...args }) }
}

/** Takes the marks of a text that was read to where they belong, so that a line keeps its own when it moves. */
function takeMarks(doc, marks) {
  for (const [key, mark] of Object.entries(marks ?? {})) {
    const [, n, field] = /^lines\.(\d+)\.(\w+)$/.exec(key) ?? []
    if (field) { if (doc.lines[n]) (doc.lines[n].marks ??= {})[field] = mark } else FORM.marks[key] = mark
  }
}

async function drawForm(parts, box) {
  const mine = here(), kind = KINDS[parts[0]], id = parts[1] === 'new' ? null : Number(parts[1])
  const args = U.blank ?? {}
  // The same page drawn once more, after a change of the language: what was typed stays.
  const same = !U.blank && !U.dropped && FORM.doc && FORM.at === U.at && FORM.turn === U.turn - 1 && formHolds()
  U.blank = null
  if (!same) {
    FORM.doc = null
    const stop = waitingIn(box)
    let got
    try { got = await formData(kind, id, args) } finally { stop() }
    if (!mine()) return
    openInForm(kind, id, got, args)
  }
  Object.assign(FORM, { at: U.at, turn: U.turn })
  box.replaceChildren()
  if (FORM.doc.can && !FORM.doc.can.includes('edit')) {
    FORM.locked = true
    return box.append(h('div', { class: 'empty' }, svg('info', 28), h('p', {}, t(FORM.doc.why?.edit ?? 'form.locked')), btn(t('form.back'), () => go(`${PLACES[kind]}/${id}`))))
  }
  paintForm(box)
}
function openInForm(kind, id, { doc, rec = null }, { read = null, text = '' } = {}) {
  Object.assign(FORM, {
    kind, id, doc, rec, rows: new Map(), marks: {}, ask: 0, strict: false, missing: [], sent: null, locked: false, person: null, terms: !!id || (!!read && doc.terms === 'own' && !!doc.due),
    tax: doc.default_tax ?? null,
    source: read && { text, quotes: read.quotes, requests: read.requests, by: read.by, open: true }, near: read?.customers ?? [], fresh: read?.new_customer ?? null, deliveries: 0, placed: new Set(),
  })
  doc.fields ??= {}
  doc.files ??= []
  doc.from ??= []
  if (!doc.lines.length) doc.lines.push(blankLine())
  takeMarks(doc, read?.marks)
  FORM.was = read ? null : written()
}

// ---------- the whole form ----------
function paintForm(box) {
  const { kind, doc, id } = FORM
  FORM.root = h('div', { class: 'form' + (S.settings.ui.simple ? ' simple' : '') })
  FORM.root.append(h('div', { id: 'form-notice' }), whoBlock(), FORM.rec ? repeatBlock() : headBlock(), linesBlock(), endBlock())
  const place = `${PLACES[kind]}${id ? `/${id}` : ''}`
  box.append(
    h('div', { class: 'page-head under' }, h('h1', { class: 'clip' }, id ? t('form.edit', { number: FORM.rec?.name || doc.number }) : t(`new.${PLACES[kind]}`)),
      FORM.source && h('span', { class: `clip wide-only ${FORM.source.by === 'rules' ? 'guess-note' : 'sub'}` }, readNote()), h('span', { class: 'gap' }),
      FORM.source && btn(t('read_ui.source'), () => showSource(true), 'small', { id: 'show-source', hidden: true }),
      toggle(t('form.simple'), S.settings.ui.simple, setSimple, { id: 'simple' }),
      !id && !FORM.source && btn([svg('text'), t('form.fill')], fillFromText, 'small', { id: 'fill' }),
      icoBtn('x', t('close'), () => go(place))),
    h('div', { class: 'form-body' }, FORM.source && sourcePane(), h('div', { class: 'scroll' }, FORM.root)),
    h('div', { class: 'form-foot' }, ...saveButtons(), btn(t('cancel'), () => go(place), 'quiet', { id: 'cancel' }), h('p', { class: 'bad', id: 'form-wrong', role: 'alert' }),
      h('div', { class: 'count' }, h('b', { id: 'form-total' }), h('p', { class: 'sub', id: 'form-qty' }))))
  showSource(!!FORM.source?.open)
  paintNotice()
  paintTotals()
  growAll()
  U.ondrop = dropOnForm
  if (doc.customer) showPerson(doc.customer).catch(sayError)
  calcNow()
  if (!doc.customer) FORM.root.querySelector('[data-field="customer"]').focus({ preventScroll: true })
}
async function dropOnForm(files) {
  if (!FORM.root?.isConnected) { U.ondrop = null; return say(t('error.no_drop'), { error: true }) }
  await FORM.attach(files)
}
function repaintForm() {
  FORM.rows = new Map()
  byId('page').replaceChildren()
  paintForm(byId('page'))
}
function saveButtons() {
  if (FORM.kind === 'recurring') return [btn(t('save'), (e) => saveForm(e.currentTarget), 'fill', { id: 'save-draft', 'data-key': 'save' })]
  const after = (then) => () => saveForm(byId('save-send'), then)
  return [
    btn(t(FORM.id ? 'save' : 'form.save_draft'), (e) => saveForm(e.currentTarget), '', { id: 'save-draft', 'data-key': 'save' }),
    split(t('form.save_send'), after('send'), t('form.save_more'), () => [{ text: t('form.save_pdf'), icon: 'pdf', do: after('pdf') }, { text: t('form.save_later'), icon: 'clock', do: after('later'), disabled: !S.settings.mail.connected, why: S.settings.mail.connected ? null : t('recur.mail_off') }], 'fill', { id: 'save-send' }),
  ]
}
/** Fields that are left out of the short form and hold something. */
function leftOut() {
  const { doc } = FORM
  const has = (v) => v != null && v !== '' && v !== '0'
  const lines = doc.lines.filter((l) => !l.part)
  return ['ref', 'order_no', 'staff', 'price_list', 'notes', 'terms_text', 'shipping', 'adjust'].filter((k) => has(doc[k])).length
    + [doc.round_to > 0, doc.files.length, doc.discount_place === 'doc' && has(doc.discount), lines.some((l) => l.detail.trim()), lines.some((l) => l.unit), doc.discount_place === 'line' && lines.some((l) => has(l.discount))].filter(Boolean).length
    + Object.values(doc.fields).filter(has).length
}
function setSimple() {
  const on = !S.settings.ui.simple
  S.settings.ui.simple = on
  byId('simple').setAttribute('aria-checked', String(on))
  FORM.root.classList.toggle('simple', on)
  paintNotice()
  growAll()
  saveUi({ simple: on })
}
const readNote = () => t(FORM.source.by === 'rules' ? 'read_ui.rules' : 'read_ui.check')
function paintNotice() {
  const { doc } = FORM, n = S.settings.ui.simple ? leftOut() : 0
  put('form-notice',
    doc.billed && h('p', { class: 'notice' }, svg('info'), t('form.billed', { number: doc.billed })),
    FORM.source && h('p', { class: 'notice narrow-only' }, svg('info'), readNote()),
    doc.status === 'invoiced' && doc.kind === 'delivery' && h('p', { class: 'notice' }, svg('info'), t('form.delivery_billed')),
    n > 0 && h('p', { class: 'notice calm' }, h('span', {}, t('form.left_out', { n })), link(t('form.show_all'), setSimple)))
}

// ---------- small pieces ----------
const markClass = (mark) => ({ ai: 'from-ai', missing: 'guess', guess: 'guess' })[mark] ?? ''
const markNote = (mark, field) => (['missing', 'guess', 'list', 'item'].includes(mark) ? h('span', { class: mark === 'missing' || mark === 'guess' ? 'guess-note' : 'sub', 'data-mark': field }, t(`read_ui.mark.${mark}`)) : null)
/** What was typed is the person's own: no mark and no reason why it is wrong any more. */
function touched(el, { sums = true } = {}) {
  const field = el.dataset.field, near = el.closest('td, .field, .totals .row')
  el.classList.remove('from-ai', 'guess')
  el.removeAttribute('aria-invalid')
  near?.querySelectorAll(`[data-mark="${CSS.escape(field)}"], [data-problem="${CSS.escape(field)}"]`).forEach((x) => x.remove())
  delete FORM.marks[field]
  const line = FORM.doc.lines[el.closest('[data-line]')?.dataset.line]
  FORM.missing = FORM.missing.filter((p) => p.field !== field || p.of !== line)
  if (sums) calcLater()
}
const docInput = (name, extra = {}) => h('input', { value: FORM.doc[name] ?? '', 'data-field': name, autocomplete: 'off', class: markClass(FORM.marks[name]), ...extra, oninput: (e) => { FORM.doc[name] = e.target.value; extra.onkeep?.(e); touched(e.target, { sums: extra.type === 'date' }) } })
const docNumber = (name, extra = {}) => number(FORM.doc[name], (v) => { FORM.doc[name] = v }, { 'data-field': name, ...extra, class: markClass(FORM.marks[name]), oninput: (e) => touched(e.target), onchange: () => calcLater() })
const docArea = (name, extra = {}) => h('textarea', { rows: 2, 'data-field': name, class: 'grows ' + markClass(FORM.marks[name]), ...extra, value: FORM.doc[name] ?? '', oninput: (e) => { FORM.doc[name] = e.target.value; touched(e.target, { sums: false }); grow([e.target]) } })
const GROWS = CSS.supports('field-sizing', 'content')
/** Makes each textarea as high as its text, where the browser does not. Measured together: one layout for 200 lines. */
function grow(areas) {
  if (GROWS) return
  for (const a of areas) a.style.height = 'auto'
  const high = areas.map((a) => a.scrollHeight + 2)
  areas.forEach((a, n) => { a.style.height = `${high[n]}px` })
}
const growAll = () => grow([...FORM.root.querySelectorAll('textarea.grows')])
const currencySign = () => new Intl.NumberFormat(lang, { style: 'currency', currency: CUR.code, currencyDisplay: 'narrowSymbol' }).formatToParts(0).find((p) => p.type === 'currency').value
const discountKinds = () => [['percent', '%'], ['amount', currencySign()]]
/** Keeps an open list of choices in sight. */
const seeList = (el) => { el.box.addEventListener('focus', () => setTimeout(() => el.querySelector('.drop:not([hidden])')?.scrollIntoView({ block: 'nearest' }), 250)); return el }

// ---------- the customer ----------
function customerCombo({ value, onpick, onclear, disabled, extra = {} }) {
  let name = value
  const box = combo({
    value, label: t('form.customer'), placeholder: t('form.customer_pick'), extra: { 'data-field': 'customer', disabled, ...extra },
    load: (q) => [
      call('customers.list', { q: q === name ? '' : q, sort: 'display', limit: 30 }).then(({ rows }) => rows.map((c) => ({ id: c.id, name: c.display, sub: c.company !== c.display ? c.company : '', onpick: () => pick(c.id, c.display) }))),
      call('others.companies', { q: q === name ? '' : q }).then(({ rows }) => rows.map((c) => ({ ...c, group: t('form.from_customers'), onpick: () => work(async () => { const { id } = await call('others.take', { what: 'company', id: c.id, name: c.name }); pick(id, c.name) }) }))),
    ],
    foot: [{ name: t('new.customers'), icon: 'plus', onpick: (text) => openCustomerForm({ name: text === name ? '' : text, onsaved: added }) }],
  })
  const pick = (id, text) => { name = text; box.box.value = text; onpick(id, text) }
  const added = async (c) => { const id = c?.id ?? c; pick(id, c?.display ?? (await call('customers.get', { id })).display) }
  box.box.addEventListener('change', () => { if (!box.box.value.trim() && name) { name = ''; onclear() } })
  box.box.addEventListener('blur', () => { if (name && box.box.value.trim()) box.box.value = name })
  box.pick = pick
  box.added = added
  return seeList(box)
}
function whoBlock() {
  const { doc } = FORM
  const paid = !!doc.payments?.length
  FORM.customer = customerCombo({
    value: doc.who?.name ?? '', disabled: paid, extra: { class: markClass(FORM.marks.customer) },
    onpick: (id) => { touched(FORM.customer.box); pickCustomer(id).catch(sayError) },
    onclear: () => { Object.assign(doc, { customer: null, who: {} }); FORM.person = null; paintWho(); calcLater() },
  })
  return h('div', { class: 'form-block who' },
    field(t('form.customer'), FORM.customer, { need: true, long: true, hint: paid ? t('form.customer_paid') : null, after: btn(t('form.customer_info'), () => openCustomerPanel(doc.customer), 'small', { id: 'customer-info', hidden: true }) }),
    h('div', { class: 'who-more', id: 'who-more' }))
}
function paintWho() {
  const { doc, person } = FORM
  byId('customer-info').hidden = !doc.customer
  const place = (key) => h('div', {}, h('p', { class: 'sub' }, t(`form.${key}`), ' ', link(t('edit'), () => editPlace(key), { 'aria-label': t(`form.edit_${key}`) })), h('p', { class: `place ${markClass(FORM.marks[`who.${key}`])}` }, doc.who?.[key] || t('form.no_place')))
  const choices = !doc.customer && (FORM.near.length || FORM.fresh)
  put('who-more',
    doc.customer && h('div', { class: 'places' }, doc.kind !== 'delivery' && place('bill_to'), place('ship_to'), person?.memo && h('div', {}, h('p', { class: 'sub' }, t('form.memo')), h('p', { class: 'place two', title: person.memo }, person.memo))),
    choices && h('div', { class: 'row wrap' }, h('span', { class: 'guess-note' }, t(FORM.near.length ? 'read_ui.customer_near' : 'read_ui.customer_new')),
      FORM.near.map((c) => btn(c.name, () => FORM.customer.pick(c.id, c.name), 'small')),
      FORM.fresh && btn([svg('plus', 14), t('read_ui.customer_add', { name: FORM.fresh.display || FORM.fresh.company || FORM.fresh.name })], () => openCustomerForm({ name: FORM.fresh.display || FORM.fresh.company || FORM.fresh.name, customer: FORM.fresh, onsaved: FORM.customer.added }), 'small')))
}
async function showPerson(id) {
  const { doc } = FORM
  paintWho()
  const person = await call('customers.get', { id })
  if (!inUse(doc) || doc.customer !== id) return
  FORM.person = person
  paintWho()
}
/** The addresses, the terms, the price list and the tax of the customer come with them, unless the person chose their own. */
async function pickCustomer(id) {
  const { doc, kind } = FORM
  doc.customer = id
  const [blank] = await Promise.all([call('docs.blank', { kind: paperKind(kind), customer: id }), showPerson(id)])
  if (!inUse(doc) || doc.customer !== id) return
  doc.who = blank.who
  if (!FORM.terms && doc.terms !== blank.terms) { doc.terms = blank.terms; if (FORM.due) FORM.due.terms.value = blank.terms }
  const tax = blank.default_tax ?? null
  if (tax !== FORM.tax) {
    FORM.tax = tax
    for (const l of doc.lines.filter(isBlankLine)) { l.tax = tax; inLine(l, 'tax').value = tax ?? '' }
  }
  paintWho()
  if ((blank.price_list ?? null) !== (doc.price_list ?? null)) await changePrices(blank.price_list ?? null)
  calcLater()
}
function editPlace(key) {
  const { doc } = FORM
  const area = h('textarea', { rows: 4, value: doc.who[key] ?? '', 'aria-label': t(`form.${key}`) })
  const me = openDialog(t(`form.${key}`), [area, h('p', { class: 'sub', style: 'margin-top:8px' }, t('form.place_here'))], [
    btn(t('form.apply'), () => { doc.who = { ...doc.who, [key]: area.value.trim() }; FORM.placed.add(key); delete FORM.marks[`who.${key}`]; me.close(); paintWho() }, 'fill', { id: 'dialog-save' }), btn(t('cancel'), () => me.close(), 'quiet')], { width: 440, holds: () => area.value !== (doc.who[key] ?? '') })
}
/** The customer beside what is being written. */
async function openCustomerPanel(id) {
  const body = h('div', {}, h('p', { class: 'row sub' }, spin(), t('loading')))
  let tab = 'info', c = null
  const me = openPanel(t('form.customer_info'), body, null, { id: 'customer-panel' })
  const line = (key, value) => value && [h('dt', { class: 'sub' }, t(`form.${key}`)), h('dd', {}, value)]
  const draw = () => body.replaceChildren(
    h('div', { class: 'row', style: 'justify-content:space-between' }, h('h3', { class: 'panel-name two' }, c.display), link(t('form.open_customer'), () => go(`customers/${id}`))),
    tabs([['info', t('form.panel_info')], ['log', t('form.panel_log')]], tab, (v) => { tab = v; draw() }),
    ...(tab === 'info' ? info() : log()))
  const info = () => {
    const open = (c.docs?.invoice ?? []).filter((d) => d.left > 0 && !['draft', 'void'].includes(d.status))
    return [
      h('div', { class: 'two-sums' }, h('div', {}, h('p', { class: 'sub' }, t('form.receivable')), h('b', { class: 'num' }, money(c.receivable))), h('div', {}, h('p', { class: 'sub' }, t('form.credit')), h('b', { class: 'num' }, money(c.credit)))),
      open.length > 0 && h('div', {}, h('h3', {}, t('form.unpaid')), open.slice(0, 5).map((d) => h('div', { class: 'panel-row' }, h('span', { class: 'gap clip' }, d.number, h('span', { class: 'sub' }, ` ${day(d.due)}`)), d.late_days > 0 && h('span', { class: 'sub late' }, t('form.late', { n: d.late_days })), h('span', { class: 'num' }, amount(d.left))))),
      h('div', {}, h('h3', {}, t('form.contact')), h('dl', { class: 'facts' }, line('company', c.company), line('person', c.name), line('email', c.email), line('phone', [c.phone, c.mobile].filter(Boolean).join(' · ')), line('terms', c.terms && t(`form.term.${c.terms}`)), line('price_list', S.price_lists.find((p) => p.id === c.price_list)?.name), line('tax_no', c.tax_no), line('memo', c.memo))),
      c.contacts?.length > 0 && h('div', {}, h('h3', {}, t('form.contacts')), c.contacts.map((p) => h('p', {}, p.name, h('span', { class: 'sub' }, ` ${[p.email, p.phone].filter(Boolean).join(' · ')}`)))),
    ].filter(Boolean)
  }
  const log = () => (c.history?.length ? c.history.map((e) => h('div', { class: 'panel-row' }, h('span', { class: 'gap' }, e.kind === 'event' ? eventText(e.data) : e.text, e.number && h('span', { class: 'sub' }, ` ${e.number}`)), h('span', { class: 'sub' }, moment(e.at)))) : [h('p', { class: 'sub', style: 'padding:20px 0' }, t('form.no_log'))])
  try { c = await call('customers.get', { id }); draw() } catch (e) { me.close(); sayError(e) }
}

// ---------- the fields above the lines ----------
function numberField() {
  const { doc, kind } = FORM
  const input = docInput('number', { onkeep: () => { doc.number_auto = false } })
  return h('div', { class: 'with-button' }, input, icoBtn('settings', t('form.number_set'), () => openNumbers(kind, async () => {
    if (!doc.number_auto) return
    doc.number = (await call('docs.blank', { kind })).number
    input.value = doc.number
  }), { class: 'small' }))
}
/** How documents of this kind are numbered from now on. */
function openNumbers(kind, ondone) {
  const now = S.settings.numbers[kind]
  const prefix = h('input', { value: now.prefix, maxlength: 12 }), next = h('input', { value: now.next, inputmode: 'numeric', class: 'num' })
  const bad = h('p', { class: 'bad', role: 'alert' })
  const me = openDialog(t('form.number_set'), h('div', { class: 'stack' }, field(t('form.prefix'), prefix), field(t('form.next'), next), bad), [
    btn(t('save'), (e) => work(async () => {
      const out = await call('settings.save', { patch: { numbers: { [kind]: { prefix: prefix.value.trim(), next: Number(next.value) } } } })
      if (out.ok === false) { bad.textContent = out.problems.map((p) => t(p.key, p.vars)).join(' '); return next.focus() }
      S.settings = out.settings
      me.close()
      await ondone()
    }, e.currentTarget), 'fill', { id: 'dialog-save' }), btn(t('cancel'), () => me.close(), 'quiet')], { width: 440, holds: () => prefix.value !== now.prefix || next.value !== String(now.next) })
}
function staffField() {
  const { doc } = FORM
  const nameOf = (id) => S.staff.find((s) => s.id === id)?.name ?? (id && id === doc.staff ? doc.staff_name : '') ?? ''
  const take = (id, name) => { doc.staff = id; doc.staff_name = name; box.box.value = name }
  const make = (method, args, name) => work(async () => { const out = await call(method, args); if (out.ok === false) return say(out.problems.map((p) => t(p.key, p.vars)).join(' '), { error: true }); await load(); take(out.id, name) })
  const box = combo({
    value: nameOf(doc.staff), label: t('form.staff'), placeholder: t('form.staff_pick'), extra: { 'data-field': 'staff' },
    load: (q) => {
      const find = q === nameOf(doc.staff) ? '' : q.trim()
      const mine = S.staff.filter((s) => !s.hidden && s.name.includes(find)).map((s) => ({ id: s.id, name: s.name, onpick: () => take(s.id, s.name) }))
      const add = find && !S.staff.some((s) => s.name === find) ? [{ name: t('form.staff_add', { name: find }), icon: 'plus', onpick: () => make('lists.save', { what: 'staff', name: find }, find) }] : []
      return [mine, call('others.staff', { q: find }).then(({ rows }) => rows.map((s) => ({ ...s, group: t('form.from_staff'), onpick: () => make('others.take', { what: 'staff', id: s.id, name: s.name }, s.name) }))), add]
    },
  })
  box.box.addEventListener('blur', () => { if (!box.box.value.trim()) { doc.staff = null; doc.staff_name = '' } else box.box.value = nameOf(doc.staff) })
  return seeList(box)
}
const DUE_TERMS = ['now', '15', '30', '45', '60', 'month_end', 'next_month_end', 'own']
function dueFields() {
  const { doc } = FORM
  const terms = select(DUE_TERMS.filter((v) => v !== 'own' || !FORM.rec).map((v) => [v, t(`form.term.${v}`)]), doc.terms, (v) => { doc.terms = v; FORM.terms = true; touched(terms) }, { 'data-field': 'terms' })
  const due = docInput('due', { type: 'date', onkeep: () => { doc.terms = 'own'; FORM.terms = true; terms.value = 'own' } })
  FORM.due = { terms, due }
  return { terms, due }
}
function customFields(kind) {
  const { doc } = FORM
  return S.settings.fields[kind].filter((f) => f.name).map((f) => field(f.name, h('input', { value: doc.fields[f.name] ?? '', 'data-field': `fields.${f.name}`, oninput: (e) => { doc.fields[f.name] = e.target.value; touched(e.target, { sums: false }) } }), { need: f.need, class: 'extra' }))
}
const orderRow = () => field(t('form.order_no'), docInput('order_no', { maxlength: 60 }), { class: 'extra' })
const staffRow = () => field(t('form.staff'), staffField(), { class: 'extra' })
function headBlock() {
  const { kind, doc } = FORM
  const noted = (name) => ({ after: markNote(FORM.marks[name], name) })
  const base = paperKind(kind)
  const dateField = () => field(t(`form.date_${base}`), docInput('date', { type: 'date' }), { need: true, ...noted('date') })
  const staff = staffRow()
  const ref = field(t('form.ref'), docInput('ref', { maxlength: 60 }), { class: 'extra' })
  const no = () => field(t(`form.number_${kind}`), numberField(), { need: true })
  FORM.due = null
  if (kind === 'invoice') {
    const { terms, due } = dueFields()
    return h('div', { class: 'form-block' },
      h('div', { class: 'fields' }, no(), orderRow()),
      h('div', { class: 'fields three' }, dateField(), field(t('form.terms'), terms), field(t('form.due_invoice'), due, noted('due'))),
      h('div', { class: 'fields' }, staff, ref, customFields(base)))
  }
  return h('div', { class: 'form-block' }, h('div', { class: 'fields' }, no(), ref, dateField(),
    kind === 'quote' && field(t('form.due_quote'), docInput('due', { type: 'date' }), noted('due')), staff, customFields(base)))
}

// ---------- the lines ----------
function linesBlock() {
  const { doc, kind } = FORM
  const taxMode = select([['exclusive', t('form.tax_exclusive')], ['inclusive', t('form.tax_inclusive')]], doc.tax_mode, (v) => { doc.tax_mode = v; calcLater() }, { 'aria-label': t('form.tax_mode'), 'data-field': 'tax_mode' })
  const chosen = S.price_lists.length > 0 && select([['', t('form.price_none')], ...S.price_lists.map((p) => [p.id, p.name])], doc.price_list, (v) => changePrices(v ? Number(v) : null).catch(sayError), { 'aria-label': t('form.price_list'), 'data-field': 'price_list', class: 'extra' })
  const head = (key, cls = '') => h('th', { class: `w-${key || 'edge'} ${cls}` }, key && t(`form.col.${key}`))
  FORM.body = h('tbody', {}, doc.lines.map(lineRow))
  numberLines()
  const add = split([svg('plus'), t('form.add_line')], () => addLines([blankLine()]), t('form.add_more'), () => [{ text: t('form.add_part'), do: () => addLines([blankLine({ part: true, qty: '0' })]) }], 'small', { id: 'add-line' })
  return h('div', { class: 'form-lines', 'data-field': 'lines', tabindex: -1 },
    h('div', { class: 'row lines-head' }, h('h2', {}, t('form.lines')), h('span', { class: 'gap' }), taxMode, chosen),
    h('table', { class: 'lines' + (doc.discount_place === 'line' ? '' : ' no-discount') },
      h('thead', {}, h('tr', {}, head('', 'edge'), head('item'), head('qty', 'num'), head('price', 'num'), head('discount', 'num extra discount'), head('tax'), head('amount', 'num'), h('th', { class: 'w-ends edge' }))),
      FORM.body),
    h('div', { class: 'under-lines' },
      h('div', { class: 'stack' }, h('div', { class: 'row wrap' }, add, btn(t('form.add_items'), () => openItems(), 'small quiet', { id: 'add-items' })), paperKind(kind) === 'invoice' && kind !== 'recurring' && h('div', { id: 'deliveries' })),
      totalsBlock()))
}
const taxChoices = (line) => [['', t('form.tax_none')], ...S.taxes.filter((x) => !x.hidden || x.id === line.tax).map((x) => [x.id, `${x.name} ${shown(x.rate)}%`]), ...(line.tax && !S.taxes.some((x) => x.id === line.tax) ? [[line.tax, `${line.tax_name} ${shown(line.tax_rate)}%`]] : [])]
function lineRow(line) {
  const { doc } = FORM, mark = line.marks ?? {}
  const own = (e) => { const f = e.target.dataset.field; delete line.marks?.[f]; touched(e.target) }
  const text = (key, o = {}) => h('input', { value: line[key], autocomplete: 'off', 'data-field': key, 'aria-label': t(`form.col.${key}`), ...o, class: `${o.class ?? ''} ${markClass(mark[key])}`, oninput: (e) => { line[key] = e.target.value; own(e) } })
  const num = (key, o = {}) => number(line[key], (v) => { line[key] = v; if (key === 'price') line.price_own = true }, { 'data-field': key, 'aria-label': t(`form.col.${key}`), ...o, class: markClass(mark[key]), oninput: own, onchange: () => calcLater() })
  const grip = icoBtn('grip', t('form.move'), null, { class: 'small grab', onpointerdown: (e) => dragLine(e, line), onkeydown: (e) => { if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) { e.preventDefault(); moveLine(line, doc.lines.indexOf(line) + (e.key === 'ArrowUp' ? -1 : 1)); grip.focus() } } })
  const ends = h('td', { class: 'edge ends' }, h('div', { class: 'row' }, icoBtn('more', t('form.line_menu'), (e) => openMenu(e.currentTarget, lineMenu(line)), { class: 'small', 'aria-haspopup': 'menu' }), icoBtn('x', t('form.line_delete'), () => dropLine(line), { class: 'small' })))
  let tr
  if (line.part) {
    tr = h('tr', { class: 'part' }, h('td', { class: 'edge' }, grip), h('td', { colspan: doc.discount_place === 'line' ? 6 : 5 }, text('name', { class: 'strong', placeholder: t('form.part_name'), 'aria-label': t('form.part_name') })), ends)
  } else {
    const detail = h('textarea', { rows: 1, class: `grows extra ${markClass(mark.detail)}`, placeholder: t('form.col.detail'), 'aria-label': t('form.col.detail'), 'data-field': 'detail', value: line.detail, oninput: (e) => { line.detail = e.target.value; own(e); grow([e.target]) } })
    const missed = mark.price && mark.price !== 'ai'
    tr = h('tr', {}, h('td', { class: 'edge' }, grip),
      h('td', { class: 'c-item' }, itemCombo(line, detail), detail),
      h('td', { class: 'c-qty' }, num('qty'), text('unit', { class: 'num sub extra', placeholder: t('form.col.unit'), maxlength: 20 })),
      h('td', { class: 'c-price' }, num('price'), h('div', { class: 'under num' }, missed ? markNote(mark.price, 'price') : link(t('form.recent'), () => openRecent(line), { tabindex: -1, class: 'link extra' }))),
      h('td', { class: 'extra discount c-discount' }, h('div', { class: 'row' }, num('discount'), select(discountKinds(), line.discount_kind, (v) => { line.discount_kind = v; calcLater() }, { 'aria-label': t('form.discount_kind') }))),
      h('td', { class: 'c-tax' }, select(taxChoices(line), line.tax, (v) => { line.tax = v ? Number(v) : null; calcLater() }, { 'aria-label': t('form.col.tax'), 'data-field': 'tax' })),
      h('td', { class: 'num sum-of' }, amount(line.amount)), ends)
  }
  FORM.rows.set(line, tr)
  return tr
}
const numberLines = () => FORM.doc.lines.forEach((l, n) => { FORM.rows.get(l).dataset.line = n })
function redrawLine(line) {
  const old = FORM.rows.get(line)
  old.replaceWith(lineRow(line))
  numberLines()
  grow([...FORM.rows.get(line).querySelectorAll('textarea')])
}
function itemCombo(line, detail) {
  const el = combo({
    multiline: true, value: line.name, label: t('form.col.item'), placeholder: t('form.item_pick'), extra: { 'data-field': 'name', class: `strong grows ${markClass(line.marks?.name)}` },
    load: (q) => {
      const find = line.item ? '' : q.trim()
      return [
        call('items.list', { q: find, price_list: FORM.doc.price_list, sort: 'name', limit: 30 }).then(({ rows }) => rows.map((i) => ({ name: i.name, sub: i.sku, right: shown(i.listed ?? i.price), onpick: () => fillLine(line, i.id).catch(sayError) }))),
        call('others.items', { q: find }).then(({ rows }) => rows.map((i) => ({ name: i.name, sub: i.sku, group: t('form.from_items'), onpick: () => { Object.assign(line, { item: null, name: i.name, other: i }); redrawLine(line); calcLater(); inLine(line, 'qty').focus() } }))),
      ]
    },
    ontype: (text) => { Object.assign(line, { name: text.replace(/\n/g, ' '), item: null, other: null }); delete line.marks?.name; touched(el.box); grow([el.box]) },
  })
  el.box.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) e.preventDefault() })
  return seeList(el)
}
/** The description, unit, price and tax of a saved item. */
async function fillLine(line, item) {
  const { doc } = FORM
  const { lines: [got] } = await call('docs.pick', { customer: doc.customer, price_list: doc.price_list, items: [{ id: item, qty: line.qty || '1' }] })
  if (!inUse(doc) || !doc.lines.includes(line)) return
  Object.assign(line, { item, name: got.name, detail: got.detail, unit: got.unit, price: got.price, price_own: false, tax: got.tax, other: null, marks: null })
  redrawLine(line)
  inLine(line, 'qty').focus()
  calcLater()
}
function addLines(lines, after = null) {
  const { doc } = FORM
  const at = after ? doc.lines.indexOf(after) + 1 : doc.lines.length
  const rows = lines.map(lineRow)
  if (after) FORM.rows.get(after).after(...rows)
  else FORM.body.append(...rows)
  doc.lines.splice(at, 0, ...lines)
  numberLines()
  grow(rows.flatMap((r) => [...r.querySelectorAll('textarea')]))
  calcLater()
  if (lines.length === 1) inLine(lines[0], lines[0].part || isBlankLine(lines[0]) ? 'name' : 'qty').focus()
  rows.at(-1).scrollIntoView({ block: 'nearest' })
}
/** Takes the empty lines away when real ones come in their place. */
function dropBlanks() {
  const { doc } = FORM
  for (const l of doc.lines.filter(isBlankLine)) { FORM.rows.get(l).remove(); FORM.rows.delete(l) }
  doc.lines = doc.lines.filter((l) => FORM.rows.has(l))
}
function dropLine(line) {
  const { doc } = FORM, at = doc.lines.indexOf(line), row = FORM.rows.get(line)
  const next = row.nextElementSibling ?? row.previousElementSibling
  doc.lines.splice(at, 1)
  row.remove()
  if (!doc.lines.length) addLines([blankLine()])
  else next.querySelector('.ends button:last-child').focus()
  numberLines()
  calcLater()
  if (isBlankLine(line) && !line.part) return
  say(t('form.line_deleted'), { act: [t('undo'), () => {
    if (!inUse(doc)) return
    dropBlanks()
    const before = doc.lines[at]
    doc.lines.splice(at, 0, line)
    FORM.rows.set(line, row)
    FORM.body.insertBefore(row, before ? FORM.rows.get(before) : null)
    numberLines()
    calcLater()
  }] })
}
function moveLine(line, to) {
  const { doc } = FORM, from = doc.lines.indexOf(line)
  if (to < 0 || to >= doc.lines.length || to === from) return
  doc.lines.splice(from, 1)
  doc.lines.splice(to, 0, line)
  const next = doc.lines[to + 1]
  FORM.body.insertBefore(FORM.rows.get(line), next ? FORM.rows.get(next) : null)
  numberLines()
  calcLater()
}
function dragLine(e, line) {
  if (e.button) return
  const grip = e.currentTarget, row = FORM.rows.get(line), pane = FORM.body.closest('.scroll')
  let to = null
  grip.setPointerCapture(e.pointerId)
  const clear = () => FORM.body.querySelectorAll('.drop-before, .drop-after').forEach((r) => r.classList.remove('drop-before', 'drop-after'))
  const move = (ev) => {
    if (to === null && Math.abs(ev.clientY - e.clientY) < 5) return
    row.classList.add('dragged')
    clear()
    const rows = [...FORM.body.children]
    const n = rows.findIndex((r) => { const b = r.getBoundingClientRect(); return ev.clientY < b.top + b.height / 2 })
    to = n < 0 ? rows.length : n
    if (n < 0) rows.at(-1).classList.add('drop-after')
    else rows[n].classList.add('drop-before')
    const b = pane.getBoundingClientRect()
    if (ev.clientY < b.top + 40) pane.scrollTop -= 14
    else if (ev.clientY > b.bottom - 40) pane.scrollTop += 14
  }
  const end = (ev) => {
    for (const [name, f] of [['pointermove', move], ['pointerup', end], ['pointercancel', end]]) grip.removeEventListener(name, f)
    row.classList.remove('dragged')
    clear()
    if (to === null || ev.type === 'pointercancel') return
    const from = FORM.doc.lines.indexOf(line)
    moveLine(line, to > from ? to - 1 : to)
    grip.focus()
  }
  for (const [name, f] of [['pointermove', move], ['pointerup', end], ['pointercancel', end]]) grip.addEventListener(name, f)
}
const lineMenu = (line) => [
  !line.part && { text: t('form.recent'), icon: 'clock', do: () => openRecent(line) },
  { text: t('form.line_copy'), icon: 'copy', do: () => addLines([{ ...line, marks: null }], line) },
  { text: t('form.line_below'), do: () => addLines([blankLine()], line) },
  { text: t('form.items_below'), do: () => openItems(line) },
  { text: t('form.part_below'), do: () => addLines([blankLine({ part: true, qty: '0' })], line) },
  !line.part && !line.item && line.name.trim() && 'line',
  !line.part && !line.item && line.name.trim() && { text: t('form.save_item'), icon: 'item', do: () => saveAsItem(line) },
]
const saveAsItem = (line) => work(async () => {
  const { other } = line
  const item = { id: null, rev: 0, kind: 'goods', name: line.name.trim(), sku: other?.sku ?? '', unit: line.unit, price: line.price || '0', detail: line.detail, tax: line.tax, fields: {} }
  const out = other ? await call('others.take', { what: 'item', id: other.id, name: item.name, sku: item.sku, price: item.price }) : await call('items.save', { item, rev: 0, once: once() })
  if (out.ok === false) return say(out.problems.map((p) => t(p.key, p.vars)).join(' '), { error: true })
  line.item = out.id
  say(t('form.item_saved', { name: line.name }))
})
async function changePrices(list) {
  const { doc } = FORM
  const before = doc.lines.map((l) => ({ line: l, item: l.item, price: l.price })), was = doc.price_list
  const { doc: got, changed } = await call('docs.prices', { doc: sendDoc(), price_list: list })
  if (!inUse(doc)) return
  const setList = (id) => { doc.price_list = id; const el = inForm('price_list'); if (el) el.value = id ?? '' }
  const setPrice = (l, price) => { l.price = price; const p = inLine(l, 'price'); p.value = shown(price); p.classList.remove('from-ai', 'guess') }
  // Only a price that is still the one from before the answer, or the one set here, is replaced: any other is the person's.
  const still = ({ line, item }, price) => doc.lines.includes(line) && !line.part && line.item === item && line.price === price
  const set = before.map((b, n) => ({ ...b, now: got.lines[n]?.price ?? b.price })).filter((b) => b.now !== b.price && still(b, b.price))
  setList(list)
  for (const b of set) setPrice(b.line, b.now)
  calcLater()
  if (changed) say(t('form.prices_changed', { n: changed }), { act: [t('undo'), () => {
    if (!inUse(doc)) return
    if (doc.price_list === list) setList(was)
    for (const b of set) if (still(b, b.now)) setPrice(b.line, b.price)
    calcLater()
  }] })
}

// ---------- several items at once ----------
function openItems(after = null) {
  const { doc } = FORM
  const chosen = new Map()
  let rows = [], turn = 0, more = false
  const left = h('div', { class: 'pick-list', onscroll: (e) => { if (more && e.target.scrollTop + e.target.clientHeight > e.target.scrollHeight - 80) read(true) } }), right = h('div', { class: 'chosen' })
  const find = h('input', { placeholder: t('find.items'), 'aria-label': t('find.items'), oninput: () => { clearTimeout(find.timer); find.timer = setTimeout(() => read(), 150) } })
  const read = async (next = false) => {
    const mine = ++turn
    more = false
    try {
      const out = await call('items.list', { q: find.value.trim(), price_list: doc.price_list, sort: 'name', offset: next ? rows.length : 0, limit: 100 })
      if (mine !== turn) return
      rows = next ? [...rows, ...out.rows] : out.rows
      more = out.more
      drawLeft()
    } catch (e) { sayError(e) }
  }
  const set = (i, qty) => { chosen.set(i.id, { i, qty }); drawLeft(); drawRight() }
  const drawLeft = () => left.replaceChildren(...(rows.length ? rows.map((i) => h('button', { type: 'button', class: 'item-pick', 'aria-pressed': chosen.has(i.id), onclick: () => (chosen.delete(i.id) ? (drawLeft(), drawRight()) : set(i, '1')) },
    h('span', { class: 'gap' }, h('b', { class: 'two' }, i.name), h('span', { class: 'sub' }, [i.sku, shown(i.listed ?? i.price)].filter(Boolean).join(' · '))), chosen.has(i.id) && svg('check'))) : [h('p', { class: 'sub', style: 'padding:16px 10px' }, t('form.no_items'))]))
  const step = (c, d) => { c.qty = String(Math.max(1, (Number(c.qty) || 0) + d)); drawRight() }
  const count = () => {
    head.textContent = chosen.size ? t('form.items_chosen', { n: chosen.size }) : ''
    qty.textContent = !chosen.size ? '' : t('form.qty_total', { n: shown(String(Number([...chosen.values()].reduce((n, c) => n + (Number(c.qty) || 0), 0).toFixed(4)))) })
    add.disabled = !chosen.size
  }
  const drawRight = () => {
    right.replaceChildren(...(chosen.size ? [...chosen.values()].map((c) => h('div', { class: 'panel-row' }, h('span', { class: 'gap two' }, c.i.name), icoBtn('minus', t('form.less'), () => step(c, -1), { class: 'line small' }), number(c.qty, (v) => { c.qty = v; count() }, { 'aria-label': t('form.col.qty'), style: 'width:64px;height:32px' }), icoBtn('plus', t('form.moreof'), () => step(c, 1), { class: 'line small' }), icoBtn('x', t('form.line_delete'), () => { chosen.delete(c.i.id); drawLeft(); drawRight() }, { class: 'small' }))) : [h('p', { class: 'sub', style: 'padding:16px 0' }, t('form.items_pick'))]))
    count()
  }
  const head = h('b'), qty = h('span', { class: 'sub' })
  const add = btn(t('form.add_chosen'), (e) => work(async () => {
    const { lines } = await call('docs.pick', { customer: doc.customer, price_list: doc.price_list, items: [...chosen.values()].map((c) => ({ id: c.i.id, qty: c.qty || '1' })) })
    me.close()
    if (!inUse(doc)) return
    const place = after && !isBlankLine(after) ? after : null
    dropBlanks()
    addLines(lines, place)
  }, e.currentTarget), 'fill', { id: 'dialog-save' })
  const me = openDialog(t('form.add_items'), h('div', { class: 'items-dialog' }, h('div', {}, find, left), h('div', {}, h('div', { class: 'row', style: 'justify-content:space-between;min-height:36px' }, head, qty), right)), [add, btn(t('cancel'), () => me.close(), 'quiet')], { width: 760, holds: () => chosen.size > 0 })
  drawRight()
  read()
}

// ---------- what this customer paid before ----------
function openRecent(line) {
  const { doc } = FORM
  if (!doc.customer) { say(t('form.customer_first')); return FORM.customer.box.focus() }
  if (!line.item && !line.name.trim()) { say(t('form.item_first')); return inLine(line, 'name').focus() }
  let kind = 'quote', status = '', turn = 0
  const body = h('div')
  const me = openPanel(t('form.recent'), body, null, { id: 'recent-panel' })
  const all = { quote: ['draft', 'sent', 'accepted', 'declined', 'expired', 'invoiced'], invoice: ['draft', 'sent', 'partial', 'paid', 'overdue'] }
  const list = h('div', { class: 'recent-list' })
  const read = async () => {
    const mine = ++turn
    body.replaceChildren(h('p', { class: 'panel-name two' }, line.name), tabs([['quote', t('kind.quote')], ['invoice', t('kind.invoice')]], kind, (v) => { kind = v; status = ''; read() }),
      select([['', t('form.any_status')], ...all[kind].map((s) => [s, t(`st.${s}`)])], status, (v) => { status = v; read() }, { 'aria-label': t('form.status'), style: 'width:150px;margin:12px 0' }), list)
    list.replaceChildren()
    try {
      const { rows } = await call('docs.last', { customer: doc.customer, item: line.item, name: line.name, kind, status: status || undefined })
      if (mine !== turn) return
      list.replaceChildren(...(rows.length ? rows.map((r) => h('div', { class: 'recent-row' }, h('div', {}, h('p', {}, day(r.date), ' ', state(r.status)), h('p', { class: 'sub' }, `${r.number} · ${shown(r.qty)} ${r.unit}`)), h('b', { class: 'num' }, shown(r.price)), btn(t('form.use_price'), () => { me.close(); usePrice(line, r.price) }, 'small'))) : [h('p', { class: 'sub', style: 'padding:20px 0' }, t('form.no_recent'))]))
    } catch (e) { sayError(e) }
  }
  read()
}
function usePrice(line, price) {
  Object.assign(line, { price, price_own: true })
  delete line.marks?.price
  redrawLine(line)
  calcLater()
  inLine(line, 'price').focus()
}

// ---------- delivery notes that are not on an invoice yet ----------
function paintDeliveries(n) {
  if (!byId('deliveries')) return
  put('deliveries', n > 0 && h('p', { class: 'notice' }, h('span', {}, t('form.deliveries', { n })), link(t('form.deliveries_pick'), pickDeliveries)))
}
async function pickDeliveries() {
  const { doc } = FORM
  try {
    const rows = (await call('docs.deliveries', { customer: doc.customer })).rows.filter((r) => !doc.from.includes(r.id))
    const on = new Set(rows.map((r) => r.id))
    const add = btn(t('form.deliveries_add'), (e) => work(async () => {
      const got = await call('docs.blank', { kind: 'invoice', customer: doc.customer, deliveries: rows.filter((r) => on.has(r.id)).map((r) => r.id), ...fromKeys(doc, ['discount_place', 'discount']), ...(doc.lines.some((l) => !isBlankLine(l)) && fromKeys(doc, ['tax_mode'])) })
      me.close()
      if (!inUse(doc)) return
      doc.from.push(...got.from.filter((id) => !doc.from.includes(id)))
      dropBlanks()
      addLines(got.lines.filter((l) => !isBlankLine(l)))
      for (const key of ['shipping', 'adjust']) if (Number(got[key])) { doc[key] = Number(doc[key]) ? `${doc[key]}+${got[key]}` : got[key]; inForm(key).value = shown(doc[key]) }
      // The lines hold their own prices and discounts: the form counts them the way they were written.
      const ways = fromKeys(got, ['tax_mode', 'discount_place'])
      if (Object.entries(ways).some(([key, way]) => doc[key] !== way)) { Object.assign(doc, ways); repaintForm(); FORM.body.lastElementChild.scrollIntoView({ block: 'nearest' }) }
      calcLater()
    }, e.currentTarget), 'fill', { id: 'dialog-save' })
    const me = openDialog(t('form.deliveries_title'), rows.map((r) => h('label', { class: 'check panel-row' }, h('input', { type: 'checkbox', checked: true, onchange: (e) => { if (e.target.checked) on.add(r.id); else on.delete(r.id); add.disabled = !on.size } }), h('span', { class: 'gap' }, r.number, h('span', { class: 'sub' }, ` ${day(r.date)}`)), h('span', { class: 'num' }, amount(r.total)))), [add, btn(t('cancel'), () => me.close(), 'quiet')], { width: 440 })
  } catch (e) { sayError(e) }
}

// ---------- the sums ----------
function totalsBlock() {
  const { doc } = FORM
  const row = (label, control, cls = '') => h('div', { class: `row ${cls}` }, typeof label === 'string' ? h('span', {}, label) : label, control)
  const steps = [0, ...(CUR.digits ? [10 ** CUR.digits] : []), ...[10, 100, 1000].map((n) => n * 10 ** CUR.digits)]
  if (!steps.includes(doc.round_to)) steps.push(doc.round_to)
  const rounds = select([...steps.map((n) => [n, n ? t(n === 10 ** CUR.digits ? 'form.round_whole' : 'form.round_by', { n: amountShort(n) }) : t('form.round_none')]), ['own', t('form.round_own')]], doc.round_to, (v) => (v === 'own' ? askRound() : setRound(Number(v))), { 'aria-label': t('form.round'), 'data-field': 'round_to' })
  FORM.sums = { rounds, subtotal: h('b', { class: 'num' }), discount: h('span', { class: 'num' }), taxes: h('div'), rounding: h('span', { class: 'num' }), total: h('span', { class: 'num' }) }
  const s = FORM.sums
  return h('div', { class: 'totals' },
    row(t('form.subtotal'), s.subtotal),
    doc.discount_place === 'doc' && row(t(doc.discount_when === 'after' ? 'form.discount_after' : 'form.discount_doc'), h('div', { class: 'row' }, docNumber('discount', { 'aria-label': t('form.discount_doc') }), select(discountKinds(), doc.discount_kind, (v) => { doc.discount_kind = v; calcLater() }, { 'aria-label': t('form.discount_kind'), class: 'narrow' }), s.discount), 'extra'),
    row(t('form.shipping'), docNumber('shipping', { 'aria-label': t('form.shipping') }), 'extra'),
    row(h('input', { value: doc.adjust_name, placeholder: t('form.adjust'), 'aria-label': t('form.adjust_name'), maxlength: 40, class: 'adjust', oninput: (e) => { doc.adjust_name = e.target.value } }), docNumber('adjust', { 'aria-label': t('form.adjust') }), 'extra'),
    s.taxes,
    row(h('span', { class: 'row' }, t('form.round'), rounds), s.rounding, 'extra'),
    h('div', { class: 'row all' }, h('span', { 'data-field': 'total' }, t('form.total')), s.total))
}
const amountShort = (n) => new Intl.NumberFormat(lang, { maximumFractionDigits: CUR.digits }).format(n / 10 ** CUR.digits)
function setRound(n) { FORM.doc.round_to = n; FORM.sums.rounds.value = n; calcLater() }
function askRound() {
  const { doc } = FORM
  FORM.sums.rounds.value = doc.round_to
  const input = h('input', { inputmode: 'decimal', class: 'num', 'aria-label': t('form.round_unit') }), bad = h('p', { class: 'bad', role: 'alert' })
  const me = openDialog(t('form.round_unit'), [input, bad], [btn(t('form.apply'), () => {
    const n = Math.round(Number(typed(input.value)) * 10 ** CUR.digits)
    if (!(n > 0) || n > 1e12) { bad.textContent = t('form.round_bad'); return input.focus() }
    if (![...FORM.sums.rounds.options].some((o) => o.value === String(n))) FORM.sums.rounds.prepend(h('option', { value: n }, t('form.round_by', { n: amountShort(n) })))
    me.close()
    setRound(n)
  }, 'fill', { id: 'dialog-save' }), btn(t('cancel'), () => me.close(), 'quiet')], { width: 360 })
}
function paintTotals() {
  const { doc, sums: s } = FORM, sum = doc.totals
  if (!sum) return
  s.subtotal.textContent = amount(sum.subtotal)
  s.discount.textContent = sum.discount ? `− ${amount(sum.discount)}` : ''
  s.rounding.textContent = sum.rounding ? amount(sum.rounding) : ''
  s.total.textContent = money(sum.total)
  byId('form-total').textContent = money(sum.total)
  byId('form-qty').textContent = t('form.qty_total', { n: shown(sum.qty) })
  if (s.taxes.contains(document.activeElement)) return
  const pen = icoBtn('pen', t('form.tax_edit'), () => editTax(), { class: 'small' })
  const inclusive = doc.tax_mode === 'inclusive'
  const rows = sum.taxes.map((x) => [t(inclusive ? 'form.tax_in' : 'form.tax_name', { name: x.name, rate: shown(x.rate) }), x.tax])
  if (rows.length > 1) rows.push([t('form.tax_sum'), sum.tax])
  s.taxes.replaceChildren(...rows.map(([name, value], n) => h('div', { class: 'row' }, h('span', { class: n < sum.taxes.length ? 'sub' : '' }, name), h('span', { class: 'row num' }, n === rows.length - 1 && doc.tax_own && link(t('form.tax_auto'), () => { doc.tax_own = ''; calcLater() }), n === rows.length - 1 && pen, amount(value)))))
}
function editTax() {
  const { doc, sums: s } = FORM
  const row = s.taxes.lastElementChild
  const input = docNumber('tax_own', { value: null, 'aria-label': t('form.tax_edit') })
  input.value = shown(plain(doc.totals.tax))
  input.addEventListener('blur', () => { calcLater(); setTimeout(() => { if (inUse(doc)) paintTotals() }) })
  row.lastElementChild.replaceWith(input)
  input.focus()
}

// ---------- the sums come from the server ----------
const sendDoc = () => ({ ...FORM.doc, lines: FORM.doc.lines.map(({ marks, other, ...l }) => l) })
/** Whatever is on its way is out of date from the moment something changed. */
function calcLater() {
  FORM.ask++
  clearTimeout(FORM.timer)
  FORM.timer = setTimeout(calcNow, 180)
}
async function calcNow() {
  const { doc } = FORM, mine = ++FORM.ask
  if (!inUse(doc)) return
  try {
    const out = await call('docs.calc', { doc: sendDoc() })
    if (mine === FORM.ask && inUse(doc)) takeCalc(out)
  } catch (e) { if (mine === FORM.ask && inUse(doc)) sayError(e) }
}
/** Puts what was worked out into the form and leaves the field the person is in. */
function takeCalc({ doc: got, problems, tax_reset: reset, deliveries }) {
  const { doc } = FORM
  const settle = (o, key, value, el) => { if (el && document.activeElement !== el && value != null && o[key] !== value && /[-+*/()]/.test(String(o[key]).slice(1)) && !/[*/()]/.test(value)) { o[key] = value; el.value = shown(value) } }
  doc.totals = got.totals
  FORM.tax = got.default_tax ?? null
  got.lines.forEach((g, n) => {
    const l = doc.lines[n]
    if (!l || l.part || got.lines.length !== doc.lines.length) return
    l.amount = g.amount
    const cell = FORM.rows.get(l).querySelector('.sum-of'), text = amount(g.amount)
    if (cell.textContent !== text) cell.textContent = text
    for (const key of ['qty', 'price', 'discount']) settle(l, key, g[key], inLine(l, key))
  })
  for (const key of ['shipping', 'adjust', 'discount']) settle(doc, key, got[key], inForm(key))
  if (FORM.due && doc.terms !== 'own' && !FORM.rec) { doc.due = got.due; if (document.activeElement !== FORM.due.due) FORM.due.due.value = got.due ?? '' }
  if (reset && doc.tax_own) { doc.tax_own = ''; say(t('form.tax_again')) }
  paintTotals()
  FORM.deliveries = deliveries ?? 0
  paintDeliveries(FORM.deliveries)
  const { missing } = FORM
  if (doc.lines.some((l) => !l.part && !isBlankLine(l))) FORM.missing = missing.filter((p) => p.field !== 'lines')
  const all = [...FORM.missing.map((p) => (p.of ? { ...p, line: doc.lines.indexOf(p.of) } : p)).filter((p) => !p.of || p.line >= 0), ...problems]
  showProblems(all)
  if (FORM.strict) countWrong(all)
}
// ---------- what stands in the way ----------
/** Writes each reason under its field. Gives the first field that is wrong. */
function showProblems(problems) {
  const { root, doc } = FORM
  root.querySelectorAll('[data-problem]').forEach((x) => x.remove())
  root.querySelectorAll('[aria-invalid]').forEach((x) => x.removeAttribute('aria-invalid'))
  let first = null
  for (const p of problems) {
    const el = p.line != null ? inLine(doc.lines[p.line], p.field) ?? inLine(doc.lines[p.line], 'name') : inForm(p.field) ?? inForm('lines')
    if (!el) continue
    const near = el.matches('.form-lines') ? el.querySelector('.under-lines > .stack') : p.line != null ? el.closest('td') : el.closest('.field > div') ?? el.closest('.totals')
    el.setAttribute('aria-invalid', 'true')
    near.append(h('p', { class: 'bad', 'data-problem': p.field }, t(p.key, p.vars)))
    if (!first || el.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING) first = el
  }
  return first
}
const countWrong = (problems) => put('form-wrong', problems.length > 0 && t('form.wrong', { n: problems.length }))
function refused(problems, payments) {
  FORM.strict = true
  // The sums do not ask again for what is empty, so it is remembered here until it is filled.
  FORM.missing = problems.filter((p) => p.key.startsWith('bad.need')).map((p) => (p.line == null ? p : { ...p, of: FORM.doc.lines[p.line] }))
  if (S.settings.ui.simple && problems.some((p) => ['ref', 'order_no', 'detail', 'discount', 'shipping', 'adjust', 'notes'].includes(p.field) || p.field.startsWith('fields.'))) setSimple()
  let first = showProblems(problems)
  if (payments?.length) put('form-wrong', t('form.pay_first'), payments.map((p) => [' ', link(p.number, () => go(`payments/${p.id}`))]))
  else countWrong(problems)
  if (first?.matches('.form-lines')) first = inLine(FORM.doc.lines.find((l) => !l.part), 'name') ?? byId('add-line')
  first?.scrollIntoView({ block: 'center' })
  first?.focus({ preventScroll: true })
}
/** Somebody else, or an assistant, saved it meanwhile. `o`: { gone, theirs(), mine(), text }. */
function openConflict(conflict, { theirs, mine, fresh }) {
  const does = (f) => () => { me.close(); f() }
  const me = conflict.gone
    ? openDialog(t('form.gone'), h('p', {}, t('form.gone_body')), [btn(t('form.save_new'), does(fresh), 'fill', { id: 'dialog-save' }), btn(t('cancel'), () => me.close(), 'quiet')], { width: 440 })
    : openDialog(t('form.conflict'), [h('p', {}, t('form.conflict_body')), conflict.changed.length > 0 && h('ul', { class: 'changed' }, conflict.changed.map((k) => h('li', {}, t(k))))], [btn(t('form.save_mine'), does(mine), 'fill', { id: 'dialog-save' }), btn(t('form.see_theirs'), does(theirs)), btn(t('cancel'), () => me.close(), 'quiet')], { width: 480 })
}
async function saveForm(button, then = null, o = {}) {
  const { kind, doc, rec } = FORM
  const text = JSON.stringify([written(), o])
  // The same content sent again after a broken answer is one save. What the server refused is a new one.
  if (FORM.sent !== text) Object.assign(FORM, { sent: text, once: once() })
  const done = await work(async () => {
    const base = { rev: (rec ?? doc).rev, once: FORM.once, ...o }
    const out = rec
      ? await call('recurring.save', { recurring: { ...fromKeys(rec, ['id', 'rev', ...REC_KEYS]), customer: doc.customer, doc: sendDoc() }, ...base })
      : await call('docs.save', { doc: sendDoc(), send: then === 'send', ...base })
    if (!inUse(doc)) return null
    if (out.ok) { FORM.doc = null; await load(); return out }
    FORM.sent = null
    if (out.conflict) openConflict(out.conflict, { theirs: () => { FORM.doc = null; drawPage() }, mine: () => saveForm(button, then, { ...o, force: true }), fresh: () => { Object.assign(rec ?? doc, { id: null, rev: 0 }); if (!rec) doc.number_auto = true; saveForm(button, then) } })
    else if (rec && !out.problems?.length && out.past > 0) askPast(out.past, (past) => saveForm(button, then, { ...o, past }))
    else refused(out.problems, out.payments)
    return null
  }, button)
  if (!done) return
  await go(`${PLACES[kind]}/${done.id}`, { force: true })
  say(done.renumbered ? t('form.renumbered', { number: done.number }) : t('saved'))
  if (then === 'pdf') savePdf({ what: 'docs', ids: [done.id] })
  else if (then) openMail({ what: 'doc', id: done.id, later: then === 'later' })
}
const fromKeys = (o, keys) => Object.fromEntries(keys.map((k) => [k, o[k]]))
function askPast(n, answer) {
  const me = openDialog(t('recur.past_title', { n }), h('p', {}, t('recur.past_body')), [btn(t('recur.past_no'), () => { me.close(); answer(false) }, 'fill', { id: 'dialog-save' }), btn(t('recur.past_yes', { n }), () => { me.close(); answer(true) })], { width: 440 })
}

// ---------- under the lines ----------
/** Files of a document or a payment. `list` is changed in place; they belong to it once it is saved. */
function filesField(owner, list, max, limit, onchange = () => {}) {
  const box = h('div', { class: 'files' })
  const attach = async (files) => {
    for (const f of files) {
      if (f.size > limit) { say(t('error.file_big', { name: f.name, size: size(limit) }), { error: true }); continue }
      if (list.length >= max) { say(t('form.files_max', { n: max }), { error: true }); break }
      list.push((await call('file.attach', { owner, id: 0, upload: f.upload })).file)
    }
    onchange()
    draw()
  }
  const input = filePicker('', attach, { many: true, max: limit, label: t('form.files') })
  const draw = () => box.replaceChildren(
    ...list.map((f) => h('div', { class: 'file-row' }, svg('clip'), h('span', { class: 'clip' }, f.name), h('span', { class: 'sub' }, size(f.size)), icoBtn('payment', t('form.file_get', { name: f.name }), () => work(async () => saveFiles((await call('file.save', { id: f.id })).files)), { class: 'small' }), icoBtn('x', t('form.file_remove', { name: f.name }), () => { list.splice(list.indexOf(f), 1); onchange(); draw() }, { class: 'small' }))),
    input, list.length < max ? h('div', { class: 'row' }, btn([svg('clip'), t('form.file_add')], () => input.click(), 'small'), h('span', { class: 'sub' }, t('form.files_hint', { n: max, size: size(limit) }))) : '')
  draw()
  box.attach = attach
  return box
}
function endBlock() {
  const { doc, kind } = FORM
  const files = filesField('doc', doc.files, 3, 10e6)
  FORM.attach = files.attach
  const tall = (label, control) => h('div', { class: 'tall' }, h('label', { for: control.id }, label), control)
  const area = (name) => docArea(name, { id: `form-${name}` })
  return h('div', { class: 'form-end extra' }, tall(t('form.notes'), area('notes')), kind !== 'delivery' && tall(t('form.terms_text'), area('terms_text')), kind !== 'recurring' && tall(t('form.files'), files))
}
function repeatBlock() {
  const { rec } = FORM
  const change = (key) => (e) => { rec[key] = e.target.value; touched(e.target, { sums: false }) }
  const until = h('input', { type: 'date', value: rec.until ?? '', 'data-field': 'until', disabled: !rec.until, 'aria-label': t('recur.until'), oninput: change('until') })
  const endless = h('input', { type: 'checkbox', checked: !rec.until, onchange: (e) => { until.disabled = e.target.checked; if (e.target.checked) { rec.until = ''; until.value = '' } else until.focus() } })
  const hint = h('p', { class: 'sub' })
  const paintHint = () => { hint.textContent = rec.then_do === 'mail' && !S.settings.mail.connected ? t('recur.mail_off') : '' }
  paintHint()
  return h('div', { class: 'form-block' }, h('div', { class: 'fields' },
    field(t('recur.name'), h('input', { value: rec.name, 'data-field': 'name', maxlength: 80, oninput: change('name') }), { need: true }),
    field(t('recur.every'), h('div', { class: 'row' }, h('input', { class: 'num', inputmode: 'numeric', value: rec.every, 'data-field': 'every', style: 'width:64px', oninput: change('every') }), select(['day', 'week', 'month', 'year'].map((u) => [u, t(`recur.unit.${u}`)]), rec.unit, (v) => { rec.unit = v }, { 'aria-label': t('recur.unit_name'), 'data-field': 'unit' })), { need: true }),
    field(t('recur.start'), h('input', { type: 'date', value: rec.start, 'data-field': 'start', oninput: change('start') }), { need: true }),
    field(t('recur.until'), h('div', { class: 'row' }, until, h('label', { class: 'check', style: 'white-space:nowrap' }, endless, t('recur.endless')))),
    field(t('recur.then'), h('div', {}, select(['draft', 'sent', 'mail'].map((v) => [v, t(`recur.do.${v}`)]), rec.then_do, (v) => { rec.then_do = v; paintHint() }, { 'data-field': 'then_do' }), hint)),
    field(t('form.terms'), dueFields().terms), orderRow(), staffRow(), customFields('invoice')))
}

SCREENS.form = {
  draw: drawForm,
  holds: formHolds,
  /** What an assistant changed in the saved document shows here as long as nothing was typed. */
  async reload() {
    const { doc, id, kind, rec } = FORM
    if (!doc || !id || formHolds()) return
    const got = await formData(kind, id, {})
    if (!inUse(doc) || formHolds() || (got.rec ?? got.doc).rev === (rec ?? doc).rev) return
    return drawPage
  },
}

// ---------- from a text ----------
/** The original with the words that were used marked. */
function sourcePane() {
  const { text, quotes, requests } = FORM.source
  const spans = []
  for (const q of quotes ?? []) {
    for (let from = 0, at; q && (at = text.indexOf(q, from)) >= 0; from = at + q.length) {
      if (spans.some(([a, b]) => at < b && at + q.length > a)) continue
      spans.push([at, at + q.length])
      break
    }
  }
  spans.sort((a, b) => a[0] - b[0])
  let last = 0
  const parts = spans.flatMap(([a, b]) => { const out = [text.slice(last, a), h('mark', {}, text.slice(a, b))]; last = b; return out })
  return h('div', { class: 'source', id: 'source' }, h('div', { class: 'row', style: 'margin-bottom:10px' }, h('h3', { class: 'gap' }, t('read_ui.source')), icoBtn('left', t('read_ui.fold'), () => showSource(false), { class: 'small' })), h('p', {}, parts, text.slice(last)),
    requests && h('div', { class: 'requests' }, h('h3', {}, t('read_ui.requests')), h('p', {}, requests)))
}
function showSource(open) {
  const body = document.querySelector('.form-body')
  if (FORM.source) {
    FORM.source.open = open
    byId('source').hidden = !open
    byId('show-source').hidden = open
  }
  body.classList.toggle('with-source', open)
  drawSide()
  growAll()
}
/** The text on the screen for reading. It stays here, not on the disk, while the person looks elsewhere. */
const READ = { text: '', kind: 'auto' }
/** Reads what is in `area` with `ask(text)`. Leaving, stopping and starting again throw the answer away. */
function readingBox({ id, rows, value, placeholder, label, accept, go: goText, ask, onanswer, onchange = () => {}, extra = null, max = 20000 }) {
  let turn = 0, busy = false
  const area = h('textarea', { id: `${id}-text`, rows, placeholder, 'aria-label': label, value, oninput: () => { onchange(area.value); fresh() } })
  const bad = h('p', { class: 'bad', role: 'alert' })
  const fresh = () => { bad.textContent = area.value.length > max ? t('read_ui.long', { n: max }) : ''; run.disabled = busy || !area.value.trim() || area.value.length > max }
  const waits = (on) => { busy = on; stop.hidden = !on; area.readOnly = on; run.replaceChildren(...(on ? [spin(), t('read_ui.reading')] : [goText])); run.setAttribute('aria-busy', String(on)); pick.disabled = on; if (on) run.disabled = true; else fresh() }
  const start = async (what = { text: area.value }) => {
    const mine = ++turn
    waits(true)
    if (!S.settings.ui.ai_told) { S.settings.ui.ai_told = true; saveUi({ ai_told: true }) }
    try {
      const out = await ask(what)
      if (mine !== turn || !box.isConnected) return
      waits(false)
      onanswer(out, area.value)
    } catch (e) { if (mine === turn && box.isConnected) { waits(false); sayError(e) } }
  }
  const take = async ([f]) => {
    const { text } = await call('file.text', { upload: f.upload })
    if (!box.isConnected) return
    area.value = text
    onchange(text)
    fresh()
  }
  const input = filePicker(accept, take, { max: 10e6, label: t('read_ui.file') })
  const run = btn(goText, () => start(), 'fill', { id: `${id}-${id === 'bank' ? 'read' : 'go'}` })
  const stop = btn(t('read_ui.stop'), () => { turn++; waits(false); area.focus() }, 'quiet', { id: `${id}-stop`, hidden: true })
  const pick = btn([svg('file'), t('read_ui.file')], () => input.click(), 'small quiet')
  const box = h('div', { class: 'reading' }, area, bad, h('div', { class: 'row wrap' }, extra, pick, input, h('span', { class: 'gap' }), stop, run), !S.settings.ui.ai_told && h('p', { class: 'sub' }, t('read_ui.told')))
  U.ondrop = async (files) => { if (!box.isConnected) { U.ondrop = null; return say(t('error.no_drop'), { error: true }) } await take(files) }
  fresh()
  return box
}
function readerBox(kinds, onanswer) {
  const seat = h('span')
  const choose = () => seat.replaceChildren(kinds ? seg([['auto', t('read_ui.auto')], ...['quote', 'delivery', 'invoice'].map((k) => [k, t(`kind.${k}`)])], READ.kind, (v) => { READ.kind = v; choose() }, t('read_ui.kind')) : '')
  choose()
  READ.text ||= S.sample_texts?.request ?? ''
  return readingBox({ id: 'read', rows: 11, value: READ.text, placeholder: t('read_ui.paste'), label: t('read_ui.label'), accept: '.txt,.csv,.xlsx,.eml', go: t('read_ui.go'), extra: kinds && seat, onchange: (text) => { READ.text = text },
    ask: ({ text }) => call('read.doc', { text, kind: kinds ? READ.kind : paperKind(FORM.kind) }), onanswer })
}
SCREENS.read = {
  draw(parts, box) {
    box.append(h('div', { class: 'page-head under' }, h('h1', {}, t('read')), h('span', { class: 'gap' }), icoBtn('x', t('close'), () => go('home'))),
      h('div', { class: 'scroll pad' }, readerBox(true, (read, text) => openDocForm(read.kind, { read, text }))))
    byId('read-text').focus({ preventScroll: true })
  },
}
/** Fills the open form: what the person has typed stays, lines are added. */
function fillFromText() {
  const me = openDialog(t('form.fill'), readerBox(false, (read, text) => {
    me.close()
    const { doc } = FORM, got = read.doc, marks = {}
    const dueChosen = doc.kind === 'invoice' ? FORM.terms : !!doc.due
    const kept = doc.lines.filter((l) => !isBlankLine(l))
    if (!doc.customer && got.customer) { Object.assign(doc, fromKeys(got, ['customer', 'who']), { price_list: doc.price_list ?? got.price_list }, !dueChosen && fromKeys(got, ['terms', 'due'])); marks.customer = read.marks?.customer }
    for (const [key, mark] of Object.entries(read.marks ?? {})) {
      const n = /^lines\.(\d+)(\..+)$/.exec(key)
      if (n) marks[`lines.${Number(n[1]) + kept.length}${n[2]}`] = mark
      else if (key === 'who.ship_to') { if (FORM.placed.has('ship_to')) continue; doc.who = { ...doc.who, ship_to: got.who.ship_to }; marks[key] = mark }
      else if (key === 'due') { if (dueChosen) continue; Object.assign(doc, fromKeys(got, ['due', 'terms'])); FORM.terms = doc.terms === 'own' && !!doc.due; marks[key] = mark }
      else if (key in got && key !== 'customer' && ['', '0', null].includes(doc[key] ?? null)) { doc[key] = got[key]; marks[key] = mark }
    }
    Object.assign(FORM, { near: read.customers ?? [], fresh: read.new_customer ?? null, source: { text, quotes: read.quotes, requests: read.requests, by: read.by, open: true }, was: null })
    doc.lines = [...kept, ...got.lines]
    if (!doc.lines.length) doc.lines.push(blankLine())
    takeMarks(doc, marks)
    repaintForm()
  }), null, { width: 680, onclose: () => { U.ondrop = dropOnForm } })
}

// ---------- recurring invoices ----------
const everyText = (r) => (Number(r.every) === 1 ? t(`recur.each.${r.unit}`) : t(`recur.every_n.${r.unit}`, { n: Number(r.every) }))
const setRecurring = (id, to) => change('recurring.status', { id, to }, t(to === 'paused' ? 'recur.paused' : 'recur.resumed'))
const runRecurring = (id, button) => work(async () => {
  const out = await call('recurring.run', { id })
  await refresh()
  say(t('recur.made_one', { number: out?.number ?? '' }), out?.id ? { act: [t('recur.open_made'), () => go(`invoices/${out.id}`)] } : {})
}, button)
const dropRecurring = (ids) => work(async () => {
  if (!(await confirmAsk(t('recur.delete_title', { n: ids.length }), t('recur.delete_body'), t('delete'), true))) return
  await call('recurring.delete', { ids })
  REPEATS.picked.clear()
  await load()
  await go('recurring', { force: true })
  say(t('recur.deleted'))
})
/** Why the plugin stopped it by itself. */
const whyStopped = (r, cls = 'two') => (r.why ? h('span', { class: `sub late ${cls}`, title: t(r.why, r.why_vars) }, t(r.why, r.why_vars)) : '')
let REPEATS
function recurringDetail(id) {
  return call('recurring.get', { id }).then((r) => (box) => {
    const { doc, made } = r
    box.replaceChildren(
      h('div', { class: 'doc-head' }, h('h1', { id: 'doc-title', class: 'clip' }, r.name), state(r.status), h('span', { class: 'gap' }), icoBtn('x', t('close'), () => go('recurring'))),
      h('div', { class: 'tools' }, btn([svg('pen'), t('edit')], () => go(`recurring/${id}/edit`)), btn([svg('invoice'), t('recur.run')], (e) => runRecurring(id, e.currentTarget), '', { id: 'run-now' }),
        r.status !== 'ended' && btn(t(r.status === 'active' ? 'recur.pause' : 'recur.resume'), () => setRecurring(id, r.status === 'active' ? 'paused' : 'active'), '', { id: 'pause' }), btn([svg('trash'), t('delete')], () => dropRecurring([id]))),
      h('div', { class: 'scroll pad' }, h('div', { class: 'pay-detail' },
        r.why && h('p', { class: 'notice' }, svg('info'), t(r.why, r.why_vars)),
        h('div', { class: 'pay-sum' }, h('p', { class: 'sub' }, everyText(r)), h('b', { class: 'num' }, money(doc.totals.total)), link(doc.who.name, () => go(`customers/${doc.customer}`))),
        factRows([[t('recur.next'), r.status === 'active' ? day(r.next) : '–'], [t('recur.start'), day(r.start)], [t('recur.until'), r.until ? day(r.until) : t('recur.endless')], [t('recur.then'), t(`recur.do.${r.then_do}`)], [t('form.terms'), t(`form.term.${doc.terms}`)]]),
        h('section', {}, h('h2', {}, t('form.lines')), h('table', { class: 'sheet plain' }, h('tbody', {}, doc.lines.map((l) => (l.part ? h('tr', {}, h('td', { colspan: 3, class: 'strong' }, l.name)) : h('tr', {}, h('td', {}, h('span', { class: 'two' }, l.name), h('p', { class: 'sub two' }, l.detail)), h('td', { class: 'num', style: 'width:110px' }, `${shown(l.qty)} ${l.unit}`), h('td', { class: 'num strong', style: 'width:130px' }, amount(l.amount)))))))),
        h('section', {}, h('h2', {}, t('recur.made')), made.length ? h('table', { class: 'sheet plain' }, h('tbody', {}, made.map((d) => h('tr', { 'data-id': d.id, onclick: () => go(`invoices/${d.id}`) }, h('td', {}, h('button', { class: 'link', type: 'button' }, d.number)), h('td', {}, day(d.date)), h('td', {}, state(d.status)), h('td', { class: 'num strong' }, amount(d.total)))))) : h('p', { class: 'sub' }, t('recur.none_made'))))))
  })
}
/** Runs after `pay.js`, which has what the two lists share. */
function recurringScreen() {
  REPEATS = newList({
    exports: () => ({ what: 'recurring', list: { q: REPEATS.q, view: REPEATS.view } }),
    method: 'recurring.list', place: 'recurring', sort: 'next', desc: false, least: 700, nameOf: (r) => r.name, view: 'all', args: () => ({ view: REPEATS.view, kind: 'recurring' }),
    columns: [
      { key: 'name', title: () => t('recur.name'), link: true, cell: (r) => r.name, under: whyStopped },
      { key: 'customer', roomy: true, title: () => t('form.customer'), cell: (r) => h('span', { class: 'two' }, r.customer_name) },
      { key: 'every', width: 100, roomy: true, sort: false, title: () => t('recur.every'), cell: everyText },
      { key: 'next', width: 120, title: () => t('recur.next'), cell: (r) => (r.status === 'active' ? day(r.next) : '–') },
      { key: 'status', width: 84, title: () => t('form.status'), cell: (r) => state(r.status) },
      { key: 'total', width: 124, num: true, strong: true, title: () => t('pay.amount'), cell: (r) => amount(r.total) },
    ],
    mini: (r) => [h('span', { class: 'row strong' }, h('span', { class: 'clip' }, r.name), h('span', { class: 'num' }, amount(r.total))), h('span', { class: 'sub clip' }, `${r.customer_name} · ${everyText(r)}`), h('span', { class: 'row', style: 'justify-content:flex-start' }, state(r.status), whyStopped(r, 'clip'))],
    head: () => h('div', { class: 'page-head' }, h('button', { class: 'view-name', type: 'button', 'aria-haspopup': 'menu', onclick: (e) => openMenu(e.currentTarget, ['all', 'active', 'paused', 'ended'].map((v) => ({ text: t(v === 'all' ? 'recur.all' : `st.${v}`), on: REPEATS.view === v, do: () => { REPEATS.view = v; readAgain(REPEATS) } }))) }, REPEATS.view === 'all' ? t('recur.all') : t(`st.${REPEATS.view}`), svg('down')),
      h('span', { class: 'gap' }), btn([svg('plus'), t('new.any')], () => go('recurring/new'), 'fill', { id: 'new-recurring' }), icoBtn('more', t('more'), (e) => openMenu(e.currentTarget, [{ text: t('pay.export'), icon: 'payment', do: () => openExport(REPEATS.exports()) }]), { class: 'line', 'aria-haspopup': 'menu' })),
    pickedBar: (ids, done) => pickedHead(ids.length, [btn([svg('trash'), t('delete')], () => dropRecurring(ids), 'small danger')], done),
    empty: () => h('div', { class: 'empty' }, svg('repeat', 32), h('p', {}, t('recur.empty')), btn(t('new.recurring'), () => go('recurring/new'))),
  })
  SCREENS.recurring = listScreenOf(REPEATS, recurringDetail, ([, second, third]) => (second === 'new' || third === 'edit' ? SCREENS.form : null))
}

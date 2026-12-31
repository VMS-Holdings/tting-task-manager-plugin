// Customers, items and price lists. The first two are the same kind of screen: a list, and what was opened beside it.
const bookList = (method, sort) => ({
  method, sort, desc: false, q: '', hidden: false, rows: [], total: 0, more: false, picked: new Set(),
  async ask(offset, limit) { return call(this.method, { q: this.q, hidden: this.hidden, sort: this.sort, desc: this.desc, offset, limit }) },
  /** Reads again as many rows as are on the screen. */
  async read() {
    const until = Math.max(this.rows.length, 1)
    const rows = []
    let out
    do { out = await this.ask(rows.length, 100); rows.push(...out.rows) } while (out.more && rows.length < until)
    Object.assign(this, { rows, total: out.total, more: out.more })
    this.picked = new Set([...this.picked].filter((id) => rows.some((r) => r.id === id)))
  },
  async next() {
    if (this.reading || !this.more) return []
    this.reading = true
    try {
      const out = await this.ask(this.rows.length, 100)
      this.rows.push(...out.rows)
      this.more = out.more
      return out.rows
    } finally { this.reading = false }
  },
})
const taxName = (id) => { const x = S.taxes.find((x) => x.id === id); return x ? `${x.name} ${shown(x.rate)}%` : '' }
const owed = (n) => h('span', { class: n ? 'strong' : 'sub' }, amount(n))
const BOOKS = {
  customers: {
    what: 'customer', words: 'people', list: bookList('customers.list', 'display'), hide: 'customers.hide', drop: 'customers.delete', name: (r) => r.display,
    cols: () => [
      { key: 'display', wide: 0, cell: (r) => [h('span', { class: 'two' }, r.display), r.hidden && h('span', { class: 'sub' }, t('people.hidden'))] },
      { key: 'company', wide: 760, cell: (r) => h('div', { class: 'clip sub' }, r.company) },
      { key: 'email', wide: 620, cell: (r) => h('div', { class: 'clip' }, r.email) },
      { key: 'phone', wide: 900, width: 140, sort: false, cell: (r) => h('div', { class: 'clip' }, r.phone) },
      { key: 'receivable', wide: 0, width: 124, num: true, cell: (r) => owed(r.receivable) },
      { key: 'credit', wide: 520, width: 110, num: true, cell: (r) => owed(r.credit) },
    ],
    side: (r) => [h('span', { class: 'row strong' }, h('span', { class: 'clip gap' }, r.display), h('span', { class: 'num' }, amount(r.receivable))), h('span', { class: 'sub clip' }, r.hidden ? t('people.hidden') : r.company !== r.display && r.company || r.email || r.phone || ' ')],
  },
  items: {
    what: 'item', words: 'items_ui', list: bookList('items.list', 'name'), hide: 'items.hide', drop: 'items.delete', name: (r) => r.name,
    cols: () => [
      { key: 'name', wide: 0, cell: (r) => [h('span', { class: 'two' }, r.name), r.hidden && h('span', { class: 'sub' }, t('people.hidden'))] },
      { key: 'sku', wide: 560, width: 130, cell: (r) => h('div', { class: 'clip sub' }, r.sku) },
      { key: 'detail', wide: 820, sort: false, cell: (r) => h('div', { class: 'two sub', title: r.detail }, r.detail) },
      { key: 'unit', wide: 420, width: 72, sort: false, cell: (r) => h('div', { class: 'clip' }, r.unit) },
      { key: 'tax', wide: 700, width: 120, sort: false, cell: (r) => h('div', { class: 'clip' }, taxName(r.tax)) },
      { key: 'price', wide: 0, width: 124, num: true, cell: (r) => shown(r.price) },
    ],
    side: (r) => [h('span', { class: 'row strong' }, h('span', { class: 'clip gap' }, r.name), h('span', { class: 'num' }, shown(r.price))), h('span', { class: 'sub clip' }, [r.sku, r.unit, r.hidden && t('people.hidden')].filter(Boolean).join(' · ') || ' ')],
  },
}
/** What of these screens is open. `form` and `talk`, the comments of a customer, are where a person may have typed. */
const BOOK = { form: null, talk: null, paint: null, customer: null, tab: 'over', reread: null }

/** A table that asks for 100 more rows when its end comes near. */
function moreRows(box, list, add) {
  box.addEventListener('scroll', async () => {
    if (box.scrollTop + box.clientHeight < box.scrollHeight - 400) return
    try { add(await list.next()) } catch (e) { sayError(e) }
  })
  return box
}
const sortTitle = (list, key, text, sorted, props = {}) => h('th', { ...props, scope: 'col', 'aria-sort': list.sort === key ? (list.desc ? 'descending' : 'ascending') : 'none' },
  h('button', { type: 'button', onclick: () => { list.desc = list.sort === key && !list.desc; list.sort = key; sorted() } }, text, list.sort === key && h('span', { 'aria-hidden': 'true' }, list.desc ? ' ↓' : ' ↑')))
/** Reads the list again and draws, in place of the whole page. */
const bookAgain = async (b) => { const mine = here(); try { await b.list.read(); if (mine()) BOOK.paint?.() } catch (e) { sayError(e) } }

function bookTable(at, b) {
  const { list } = b
  const width = byId('page').clientWidth
  const cols = b.cols().filter((c) => width >= c.wide)
  const row = (r) => h('tr', { 'data-id': r.id, 'aria-selected': list.picked.has(r.id), onclick: (e) => { if (!e.target.closest('input, button, label')) go(`${at}/${r.id}`) } },
    h('td', {}, h('input', { type: 'checkbox', checked: list.picked.has(r.id), 'aria-label': t('people.pick', { name: b.name(r) }), onchange: (e) => { e.target.checked ? list.picked.add(r.id) : list.picked.delete(r.id); BOOK.paint() } })),
    cols.map((c, n) => h('td', { class: c.num ? 'num' : '' }, n ? c.cell(r) : h('button', { class: 'link name-link', type: 'button', onclick: () => go(`${at}/${r.id}`) }, c.cell(r)))))
  const body = h('tbody', {}, list.rows.map(row))
  const all = list.rows.length > 0 && list.rows.every((r) => list.picked.has(r.id))
  return moreRows(h('div', { class: 'scroll', id: 'book-rows' }, h('table', { class: 'sheet' },
    h('colgroup', {}, h('col', { style: 'width:48px' }), cols.map((c) => h('col', { style: c.width ? `width:${c.width}px` : '' }))),
    h('thead', {}, h('tr', {}, h('th', {}, h('input', { type: 'checkbox', checked: all, 'data-key': 'all', 'aria-label': t('people.pick_all'), onclick: () => { list.picked = new Set(all ? [] : list.rows.map((r) => r.id)); BOOK.paint() } })),
      cols.map((c) => (c.sort === false ? h('th', { class: c.num ? 'num' : '', scope: 'col' }, t(`${b.words}.${c.key}`)) : sortTitle(list, c.key, t(`${b.words}.${c.key}`), () => bookAgain(b), { class: c.num ? 'num' : '' }))))),
    body)), list, (rows) => body.append(...rows.map(row)))
}
const bookView = (b) => h('button', { class: 'view-name', type: 'button', 'aria-haspopup': 'menu', onclick: (e) => openMenu(e.currentTarget, [false, true].map((on) => ({ text: t(`${b.words}.${on ? 'with_hidden' : 'all'}`), on: b.list.hidden === on, do: () => { b.list.hidden = on; bookAgain(b) } }))) },
  h('span', { class: 'clip' }, t(`${b.words}.${b.list.hidden ? 'with_hidden' : 'all'}`)), svg('down'))
const bookExport = (b) => ({ what: b.what, list: { q: b.list.q, hidden: b.list.hidden, sort: b.list.sort, desc: b.list.desc } })
const bookMenu = (b) => icoBtn('more', t('more'), (e) => openMenu(e.currentTarget, [
  { text: t('imports.open'), icon: 'up', do: () => openImport(b.what) },
  { text: t('exports.open'), icon: 'pdf', do: () => openExport(bookExport(b)) },
]), { class: 'line', 'aria-haspopup': 'menu' })
const foundChip = (b) => b.list.q && h('div', { class: 'chips' }, h('span', { class: 'chip' }, h('span', { class: 'clip' }, t('people.found', { q: b.list.q, n: b.list.total })), icoBtn('x', t('people.found_clear'), () => { b.list.q = ''; bookAgain(b) })))
const itemTabs = (on) => tabs([['items', t('nav.items')], ['prices', t('prices.title')]], on, (at) => go(at))

function bookPicked(b) {
  const ids = [...b.list.picked]
  const shownAgain = b.list.rows.filter((r) => b.list.picked.has(r.id)).every((r) => r.hidden)
  return h('div', { class: 'picked' },
    btn(t(shownAgain ? 'people.show' : 'people.hide'), (e) => hideMany(b, ids, !shownAgain, e.currentTarget), 'small'),
    btn(t('delete'), (e) => dropMany(b, ids, e.currentTarget), 'small danger'),
    h('span', { class: 'gap' }), h('b', {}, t('people.picked', { n: ids.length })), icoBtn('x', t('people.unpick'), () => { b.list.picked.clear(); BOOK.paint() }))
}
const hideMany = (b, ids, on, button) => { b.list.picked.clear(); return change(b.hide, { ids, on }, t(on ? 'people.hid' : 'people.shown', { n: ids.length }), button) }
/** What a document uses stays. It says so and offers to hide it. */
async function dropMany(b, ids, button) {
  if (!(await confirmAsk(t(`${b.words}.delete_title`, { n: ids.length }), t('people.delete_body'), t('delete'), true))) return
  return work(async () => {
    const { deleted, used } = await call(b.drop, { ids })
    b.list.picked.clear()
    if (deleted && ids.length === 1) await go(b === BOOKS.items ? 'items' : 'customers', { force: true, instead: true })
    await refresh()
    if (used.length) say(t(`${b.words}.used`, { n: used.length }), { act: [t('people.hide'), () => hideMany(b, used, true)] })
    else say(t('people.deleted', { n: ids.length }))
  }, button)
}
addEventListener('keydown', (e) => {
  const b = BOOKS[U.at]
  if (e.key === 'Escape' && !e.defaultPrevented && !e.isComposing && !OVER.length && b?.list.picked.size) { b.list.picked.clear(); BOOK.paint() }
})

/** The list on a page of its own. */
async function drawBook(at, box) {
  const b = BOOKS[at], mine = here(), wait = waitingIn(box)
  try { await b.list.read() } finally { wait() }
  if (!mine()) return
  BOOK.paint = () => {
    const { list } = b
    const none = !list.rows.length
    const allHidden = !list.q && !list.hidden && S.counts[b.what] > 0
    drawAround(() => box.replaceChildren(...[
      list.picked.size ? bookPicked(b) : h('div', { class: 'page-head' + (none ? ' under' : '') }, bookView(b), h('span', { class: 'gap' }), btn([svg('plus'), t('new.any')], () => go(`${at}/new`), 'fill', { 'aria-label': t(`new.${at}`) }), bookMenu(b)),
      at === 'items' && itemTabs('items'),
      foundChip(b),
      !none ? bookTable(at, b) : h('div', { class: 'empty' }, svg(b.what, 32), h('p', {}, t(list.q ? 'people.none_found' : allHidden ? 'people.all_hidden' : `${b.words}.none`)),
        allHidden ? btn(t(`${b.words}.with_hidden`), () => { list.hidden = true; bookAgain(b) }) : list.q ? btn(t('people.found_clear'), () => { list.q = ''; bookAgain(b) }) : h('div', { class: 'row' }, btn(t(`new.${at}`), () => go(`${at}/new`)), btn(t('imports.open'), () => openImport(b.what), 'quiet'))),
    ].filter(Boolean)))
  }
  BOOK.paint()
}
function bookSide(at, b, id) {
  const row = (r) => h('div', { class: 'mini one', 'data-id': r.id, 'aria-current': String(r.id) === id }, h('button', { class: 'mini-open', type: 'button', onclick: () => go(`${at}/${r.id}`) }, b.side(r)))
  const rows = h('div', { class: 'scroll', id: 'book-side' }, b.list.rows.map(row))
  moreRows(rows, b.list, (more) => rows.append(...more.map(row)))
  return h('div', { id: 'book-left' }, h('div', { class: 'page-head under' }, bookView(b), h('span', { class: 'gap' }), icoBtn('plus', t(`new.${at}`), () => go(`${at}/new`), { class: 'line' }), bookMenu(b)), foundChip(b), rows)
}
/** Below 640 px the list is on a page of its own, and this leads to it. */
const toList = (at) => innerWidth <= 640 && btn([svg('left'), t('people.to_list')], () => go(at), 'quiet small')
const seen = () => document.querySelector('.mini[aria-current="true"]')?.scrollIntoView({ block: 'nearest' })
const findIn = (at) => async (q) => {
  BOOKS[at].list.q = q.trim()
  BOOKS[at].list.rows = []
  if (U.at === at) return bookAgain(BOOKS[at])
  go(at)
}

// ---------- a form ----------
/**
 * What is typed in one form. `draw(f)` gives its content and runs again when something about it changes: a tab, a mistake, a line.
 * `f.v` is the value the server takes, `f.bad` what it said was wrong, `f.marks` which fields a model filled in.
 */
function bookForm(v, draw) {
  const f = { v, rev: v.rev ?? 0, bad: [], marks: {}, box: h('div', { class: 'form', id: 'book-form' }) }
  f.kept = () => { f.was = JSON.stringify(f.v) }
  f.kept()
  f.changed = () => JSON.stringify(f.v) !== f.was || !!f.payer?.trim()
  f.paint = () => drawAround(() => f.box.replaceChildren(...[draw(f)].flat(Infinity).filter(Boolean)))
  f.error = (name, line) => { const p = f.bad.find((p) => p.field === name && (line == null || p.line === line)); return p && t(p.key, p.vars) }
  f.text = (name, extra = {}) => h(extra.rows ? 'textarea' : 'input', { autocomplete: 'off', ...extra, class: f.marks[name] ? 'from-ai' : '', value: f.v[name] ?? '', oninput: (e) => { f.v[name] = e.target.value; delete f.marks[name]; e.target.classList.remove('from-ai'); extra.oninput?.(e) } })
  f.pick = (name, options, extra = {}) => select(options, f.v[name] ?? '', (x) => { f.v[name] = x === '' ? null : /^\d+$/.test(x) && extra.id ? Number(x) : x }, { class: f.marks[name] ? 'from-ai' : '' })
  f.line = (label, name, control, o = {}) => field(label, control, { name, error: f.error(name), ...o })
  f.box.addEventListener('input', (e) => {
    if (!e.target.matches('[aria-invalid="true"]')) return
    e.target.removeAttribute('aria-invalid')
    e.target.closest('.field, .contact, td')?.querySelector('.bad')?.remove()
  })
  f.paint()
  return f
}
/** Puts what is open now away before a page is drawn, except what was typed at the same place: see `U.dropped` in main.js. */
function clearBook() {
  if (U.dropped || BOOK.form?.at !== U.at) BOOK.form = null
  if (U.dropped || BOOK.talk?.at !== U.at || !BOOK.talk.holds()) BOOK.talk = null
  BOOK.reread = BOOK.paint = null
}
/** Makes the form of the page. What was typed in it before the page was drawn again goes on. */
function pageForm(make, v) {
  const was = BOOK.form?.at === U.at && BOOK.form.changed() ? BOOK.form : null
  const f = make(was?.v ?? v)
  if (was) {
    Object.assign(f, { rev: was.rev, was: was.was, bad: was.bad, marks: was.marks, note: was.note, payer: was.payer })
    f.paint()
  }
  return Object.assign(f, { at: U.at })
}
const showBad = (f) => {
  f.paint()
  f.box.querySelector('[aria-invalid="true"]')?.focus()
}
/** Someone else changed it since it was opened. Gives 'see' (what is there now), 'mine' (save over it), or null. */
const askClash = (conflict) => new Promise((resolve) => {
  let picked = null
  const take = (x) => { picked = x; me.close() }
  const me = openDialog(t(conflict.gone ? 'people.gone' : 'people.clash'), conflict.gone ? h('p', {}, t('people.gone_body')) : [h('p', {}, t('people.clash_body')), h('ul', { class: 'clash' }, conflict.changed.map((k) => h('li', {}, t(k))))],
    conflict.gone ? [btn(t('people.gone_new'), () => take('mine'), 'fill')] : [btn(t('people.clash_mine'), () => take('mine'), 'fill'), btn(t('people.clash_see'), () => take('see'))], { width: 440, onclose: () => resolve(picked) })
})
/** Saves `f`. Gives the answer when it is saved, and shows what stands in the way when it is not. */
async function saveBook(f, method, as, { see } = {}) {
  let force = false
  f.finish?.()
  for (;;) {
    const out = await call(method, { [as]: f.v, rev: f.rev, force, once: once() })
    if (out.ok) { f.kept(); return out }
    if (!out.conflict) { f.bad = out.problems; f.found?.(); showBad(f); return null }
    const how = await askClash(out.conflict)
    if (how === 'see') { await see?.(); return null }
    if (how !== 'mine') return null
    if (out.conflict.gone) { delete f.v.id; f.rev = 0 } else force = true
  }
}
const ownFields = (f, kind) => S.settings.fields[kind].map((x) => field(x.name, h('input', { value: f.v.fields[x.name] ?? '', autocomplete: 'off', oninput: (e) => { f.v.fields[x.name] = e.target.value } }), { need: x.need, name: `fields.${x.name}`, error: f.error(`fields.${x.name}`) }))
const badCount = (f) => f.bad.length > 0 && h('div', { class: 'notice', role: 'alert' }, t('people.bad', { n: f.bad.length }))
const taxOptions = (now) => [['', t('people.no_tax')], ...S.taxes.filter((x) => !x.hidden || x.id === now).map((x) => [x.id, taxName(x.id)])]
/** Waits only for what the person stops waiting for: asks the other plugin when the field is entered, and shows what is stored first. */
const suggestions = (method, q, group, onpick) => call(method, { q }).then(({ rows }) => rows.map((r) => ({ name: r.name, sub: r.sku, group: t(group), onpick: () => onpick(r) })))

// ---------- customers ----------
const TERMS = ['now', '15', '30', '45', '60', 'month_end', 'next_month_end']
const newCustomer = (name = '') => ({ kind: 'company', name: '', company: name, display: name, tax_no: '', email: '', phone: '', mobile: '', bill_to: '', ship_to: '', ship_same: true, terms: '', tax: null, price_list: null, memo: '', fields: {}, contacts: [], payers: [] })
const asSaved = ({ id, rev, kind, name, company, display, tax_no, email, phone, mobile, bill_to, ship_to, ship_same, terms, tax, price_list, memo, fields, contacts, payers }) => ({ id, rev, kind, name, company, display, tax_no, email, phone, mobile, bill_to, ship_to, ship_same, terms: terms ?? '', tax, price_list, memo, fields: fields ?? {}, contacts, payers })
const PART_OF = { terms: 'more', tax: 'more', price_list: 'more', payers: 'more', bill_to: 'places', ship_to: 'places', memo: 'memo' }
const partOf = (name) => PART_OF[name] ?? (name.startsWith('contact') ? 'contacts' : name.startsWith('fields.') ? 'fields' : null)

function customerForm(v) {
  let part = 'more'
  const f = bookForm(v, (f) => {
    const { v } = f
    // The shown name follows the company or the person until someone writes one.
    const follow = (was) => { if (!v.display || v.display === was) { v.display = v.company || v.name; const el = f.box.querySelector('[data-field="display"]'); if (el) el.value = v.display } }
    const naming = (name) => { let was = v.company || v.name; return { oninput: () => { follow(was); was = v.company || v.name } } }
    const company = combo({
      value: v.company, label: t('people.company'), extra: { class: f.marks.company ? 'from-ai' : '' },
      load: (q) => [q.trim() && !v.id ? call('customers.list', { q, limit: 4, offset: 0 }).then(({ rows }) => rows.map((r) => ({ name: r.display, group: t('people.already'), onpick: () => go(`customers/${r.id}`) }))) : [],
        v.id ? [] : suggestions('others.companies', q, 'people.from_crm', (r) => takeCompany(f, r))],
      ontype: (text) => { const was = v.company || v.name; v.company = text; follow(was) },
    })
    const parts = [['more', t('people.part_more')], ['places', t('people.part_places')], ['contacts', t('people.part_contacts')], S.settings.fields.customer.length && ['fields', t('people.part_fields')], ['memo', t('people.memo')]].filter(Boolean)
    const marked = (id) => f.bad.some((p) => partOf(p.field) === id)
    return [
      h('div', { class: 'form-block who' },
        badCount(f),
        f.note && h('p', { class: 'notice calm' }, f.note),
        h('div', { class: 'field' }, h('span', { class: 'label' }, t('people.kind')), seg([['company', t('people.kind_company')], ['person', t('people.kind_person')]], v.kind, (k) => { v.kind = k; f.paint() }, t('people.kind'))),
        v.kind === 'company' && f.line(t('people.company'), 'company', company),
        f.line(t(v.kind === 'company' ? 'people.name' : 'people.person_name'), 'name', f.text('name', naming('name'))),
        f.line(t('people.shown_name'), 'display', f.text('display'), { need: true }),
      ),
      h('div', { class: 'form-block' },
        v.kind === 'company' && f.line(t('people.tax_no'), 'tax_no', f.text('tax_no')),
        f.line(t('people.email'), 'email', f.text('email', { type: 'email' })),
        f.line(t('people.phone'), 'phone', f.text('phone', { inputmode: 'tel' })),
        f.line(t('people.mobile'), 'mobile', f.text('mobile', { inputmode: 'tel' }))),
      h('div', { class: 'part-tabs' }, tabs(parts.map(([id, text]) => [id, marked(id) ? h('span', { class: 'bad' }, text) : text]), part, (id) => { part = id; f.paint() })),
      h('div', { class: 'form-block last' }, {
        more: () => [
          f.line(t('people.terms'), 'terms', f.pick('terms', [['', t('people.no_terms')], ...TERMS.map((x) => [x, t(`people.term.${x}`)])])),
          f.line(t('people.tax'), 'tax', f.pick('tax', taxOptions(v.tax), { id: true })),
          f.line(t('people.price_list'), 'price_list', f.pick('price_list', [['', t('people.no_price_list')], ...S.price_lists.map((x) => [x.id, x.name])], { id: true })),
          f.line(t('people.payers'), 'payers', payerNames(f), { hint: t('people.payers_hint') }),
        ],
        places: () => [
          f.line(t('people.bill_to'), 'bill_to', f.text('bill_to', { rows: 2 })),
          h('div', { class: 'field' }, h('span', { class: 'label' }, t('people.ship_to')), h('div', { class: 'stack' },
            h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: v.ship_same, onchange: (e) => { v.ship_same = e.target.checked; f.paint() } }), t('people.ship_same')),
            !v.ship_same && f.text('ship_to', { rows: 2, 'aria-label': t('people.ship_to'), 'data-field': 'ship_to' }))),
        ],
        contacts: () => contactLines(f),
        fields: () => ownFields(f, 'customer'),
        memo: () => f.line(t('people.memo'), 'memo', f.text('memo', { rows: 5 })),
      }[part]()),
    ]
  })
  f.finish = () => takePayer(f)
  f.found = () => { part = f.bad.every((p) => partOf(p.field)) ? partOf(f.bad[0].field) : part }
  return f
}
/** Takes in a name that is typed and not added yet: saving with the keys leaves no field. */
function takePayer(f) {
  const name = f.payer?.trim()
  f.payer = ''
  if (name && !f.v.payers.includes(name)) f.v.payers.push(name)
}
function payerNames(f) {
  const add = () => { if (f.payer?.trim()) { f.finish(); f.paint() } }
  const box = h('input', { value: f.payer ?? '', placeholder: t('people.payer_add'), autocomplete: 'off', oninput: (e) => { f.payer = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); e.target.value = ''; add(); f.box.querySelector('[data-field="payers"]').focus() } }, onchange: add })
  return h('div', { class: 'stack' }, f.v.payers.length > 0 && h('div', { class: 'row wrap' }, f.v.payers.map((p, n) => h('span', { class: 'chip' }, h('span', { class: 'clip' }, p), icoBtn('x', t('people.payer_remove', { name: p }), () => { f.v.payers.splice(n, 1); f.paint() })))), box)
}
const contactText = (name) => t(name === 'name' ? 'people.person_name' : `people.${name}`)
function contactLines(f) {
  const { contacts } = f.v
  const cell = (n, name) => h('input', { value: contacts[n][name] ?? '', autocomplete: 'off', placeholder: contactText(name), 'aria-label': contactText(name), 'data-field': `contacts.${name}`, 'aria-invalid': f.error(`contacts.${name}`, n) ? 'true' : null, oninput: (e) => { contacts[n][name] = e.target.value } })
  return [
    contacts.map((_, n) => h('div', { class: 'contact', 'data-line': n }, cell(n, 'name'), cell(n, 'email'), cell(n, 'phone'), icoBtn('x', t('people.contact_remove'), () => { contacts.splice(n, 1); f.paint() }),
      ['name', 'email', 'phone'].map((name) => f.error(`contacts.${name}`, n) && h('p', { class: 'bad', role: 'alert' }, f.error(`contacts.${name}`, n))))),
    btn([svg('plus'), t('people.contact_add')], () => { contacts.push({ name: '', email: '', phone: '' }); f.paint(); f.box.querySelector('.contact:last-of-type input')?.focus() }, 'small'),
  ]
}
/** A company of the other plugin becomes a customer at once, so that it is not offered again. What was typed stays. */
const takeCompany = (f, r) => work(async () => {
  const { id } = await call('others.take', { what: 'company', id: r.id, name: r.name })
  const saved = asSaved(await call('customers.get', { id }))
  const typed = Object.fromEntries(Object.entries(f.v).filter(([k, x]) => !['company', 'display', 'id', 'rev'].includes(k) && x !== '' && x != null && !(Array.isArray(x) && !x.length)))
  const now = { ...saved, ...typed }
  f.rev = saved.rev
  f.was = JSON.stringify(saved)
  Object.keys(f.v).forEach((k) => delete f.v[k])
  Object.assign(f.v, now)
  f.paint()
  say(t('people.taken', { name: r.name }))
})
const AI_TEXT_MAX = 20000
/** Reads a business card or a signature into the form. What was typed there stays where the text has nothing. */
function readCustomer(f, text = '') {
  let turn = 0
  const box = h('textarea', { rows: 9, maxlength: AI_TEXT_MAX, value: text, 'aria-label': t('people.read_label'), placeholder: t('people.read_label'), autofocus: true })
  const go_ = btn(t('people.read_go'), () => read(), 'fill', { id: 'dialog-save' })
  const stop = btn(t('people.read_stop'), () => { turn++; busy(false) }, 'quiet', { hidden: true })
  const why = h('p', { class: 'bad', role: 'alert' })
  const busy = (on) => { go_.disabled = on; go_.replaceChildren(...(on ? [spin(), t('people.reading')] : [t('people.read_go')])); stop.hidden = !on; box.readOnly = on }
  const me = openDialog(t('people.read_title'), h('div', { class: 'stack' }, box, h('p', { class: 'sub' }, t('people.ai_note')), why), [go_, stop], { width: 560, holds: () => !!box.value.trim() && box.value !== text, onclose: () => { turn++ } })
  const read = async () => {
    if (!box.value.trim()) { why.textContent = t('people.read_empty'); return box.focus() }
    const mine = ++turn
    why.textContent = ''
    busy(true)
    try {
      const { by, customer, marks } = await call('read.customer', { text: box.value })
      if (mine !== turn) return
      for (const [k, x] of Object.entries(customer)) if (k in f.v && k !== 'id' && x !== '' && x != null && !(Array.isArray(x) && !x.length)) f.v[k] = x
      f.v.display ||= f.v.company || f.v.name
      f.marks = Object.fromEntries(Object.entries(marks).filter(([, m]) => m === 'ai'))
      f.note = t(by === 'model' ? 'people.read_done' : 'people.read_rules')
      me.close()
      f.paint()
    } catch (e) { if (mine === turn) { busy(false); why.textContent = errorText(e) } }
  }
  if (text) read()
}
const readButton = (f) => btn([svg('text'), t('people.read_title')], () => readCustomer(f), 'small')

/** A page with one form: its head, the form and what is done with it. */
function formPage(box, title, f, { head, save, back }) {
  BOOK.form = f
  box.replaceChildren(
    h('div', { class: 'page-head under' }, h('h1', { class: 'clip' }, title), h('span', { class: 'gap' }), head, icoBtn('x', t('close'), () => go(back))),
    h('div', { class: 'scroll' }, f.box),
    h('div', { class: 'form-foot' }, btn(t('save'), (e) => save(e.currentTarget), 'fill', { 'data-key': 'save' }), btn(t('cancel'), () => go(back), 'quiet', { id: 'cancel' })))
  f.box.querySelector('input:not([type=checkbox])')?.focus({ preventScroll: true })
}
async function customerPage(box, id) {
  const mine = here()
  const v = id ? asSaved(await call('customers.get', { id })) : newCustomer()
  if (!mine()) return
  const f = pageForm(customerForm, v)
  formPage(box, t(id ? 'people.edit_title' : 'new.customers'), f, {
    head: readButton(f), back: id ? `customers/${id}` : 'customers',
    save: (button) => work(async () => {
      const out = await saveBook(f, 'customers.save', 'customer', { see: () => go(U.at, { force: true }) })
      if (!out) return
      await Promise.all([load(), BOOKS.customers.list.read()])
      await go(`customers/${out.id}`, { force: true, instead: true })
      say(t(out.twin ? 'people.saved_twin' : 'saved'))
    }, button),
  })
}
/** The same form in a dialog, from inside a document. `onsaved(customer)` gets the customer as it was saved. */
function openCustomerForm({ text, name, customer, onsaved } = {}) {
  const known = Object.fromEntries(Object.entries(customer ?? {}).filter(([k, x]) => k !== 'id' && k !== 'rev' && x != null))
  const v = { ...newCustomer(name), ...known }
  v.display ||= v.company || v.name
  const f = customerForm(v)
  const save = (button) => work(async () => {
    const out = await saveBook(f, 'customers.save', 'customer', { see: () => me.close() })
    if (!out) return
    const saved = await call('customers.get', { id: out.id })
    await load()
    me.close()
    say(t(out.twin ? 'people.saved_twin' : 'saved'))
    await onsaved?.(saved)
  }, button)
  const me = openDialog(t('new.customers'), f.box, [btn(t('save'), (e) => save(e.currentTarget), 'fill', { id: 'dialog-save' }), btn(t('cancel'), async () => { if (await mayLose(me)) me.close() }, 'quiet'), h('span', { class: 'gap' }), readButton(f)], { width: 640, holds: f.changed })
  f.box.classList.add('in-dialog')
  if (text) readCustomer(f, text)
  return me
}

const factList = (rows) => h('dl', { class: 'facts' }, rows.filter(([, v]) => v && (!Array.isArray(v) || v.length)).map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)]))
/** Two bars a month: invoiced and received. The numbers stand in the name of each month and under the chart. */
function sixMonths(months) {
  const most = Math.max(1, ...months.flatMap((m) => [m.billed, m.received]))
  const name = (m) => new Intl.DateTimeFormat(lang, { month: 'short', timeZone: 'UTC' }).format(new Date(`${m}-01T00:00:00Z`))
  const sum = (key) => money(months.reduce((n, m) => n + m[key], 0))
  return h('section', {}, h('div', { class: 'section-head' }, h('h2', {}, t('people.months')),
    h('div', { class: 'row' }, [['billed', 'sent'], ['received', 'good']].map(([k, c]) => h('span', { class: 'key' }, h('i', { style: `background:var(--st-${c})` }), t(`people.${k}`), h('b', { class: 'num' }, sum(k)))))),
  h('ol', { class: 'months' }, months.map((m) => { const says = t('people.month_says', { month: name(m.month), billed: money(m.billed), received: money(m.received) })
    return h('li', { title: says, 'aria-label': says }, h('div', { class: 'pair' }, h('i', { style: `height:${(m.billed / most) * 100}%;background:var(--st-sent)` }), h('i', { style: `height:${(m.received / most) * 100}%;background:var(--st-good)` })), h('span', { class: 'sub' }, name(m.month))) })))
}
const customerTabs = {
  over(c) {
    return h('div', { class: 'scroll pad cust' }, h('div', { class: 'cust-two' },
      h('div', { class: 'stack', style: 'gap:20px' },
        h('div', { class: 'sum' }, h('div', { class: 'sum-line' }, h('div', { class: 'sum-cell first' }, h('span', {}, t('people.receivable')), h('b', {}, money(c.receivable))), c.overdue > 0 && h('div', { class: 'sum-cell late' }, h('span', {}, t('st.overdue')), h('b', {}, money(c.overdue))), h('div', { class: 'sum-cell' }, h('span', {}, t('people.credit')), h('b', {}, money(c.credit))))),
        sixMonths(c.months)),
      h('div', { class: 'stack', style: 'gap:20px;align-content:start' },
        factList([[t('people.company'), c.company !== c.display && c.company], [t('people.name'), c.name !== c.display && c.name], [t('people.tax_no'), c.tax_no], [t('people.email'), c.email], [t('people.phone'), c.phone], [t('people.mobile'), c.mobile],
          [t('people.bill_to'), c.bill_to], [t('people.ship_to'), c.ship_same ? c.bill_to && t('people.ship_same') : c.ship_to],
          [t('people.terms'), c.terms && t(`people.term.${c.terms}`)], [t('people.tax'), taxName(c.tax)], [t('people.price_list'), S.price_lists.find((x) => x.id === c.price_list)?.name],
          [t('people.payers'), c.payers.join(', ')], ...Object.entries(c.fields ?? {}), [t('people.memo'), c.memo]]),
        c.contacts.length > 0 && h('section', {}, h('h3', { style: 'margin-bottom:4px' }, t('people.part_contacts')), h('ul', { class: 'plain-rows' }, c.contacts.map((p) => h('li', {}, h('b', {}, p.name), h('span', { class: 'sub' }, [p.email, p.phone].filter(Boolean).join(' · ')))))))))
  },
  deals(c) {
    const docRow = (kind) => (d) => h('button', { class: 'todo-row deal', type: 'button', onclick: () => go(`${kind}/${d.id}`) }, h('span', { class: 'clip' }, h('b', { class: 'strong' }, d.number ?? d.name), h('span', { class: 'sub' }, ' ' + day(d.date ?? d.next))), state(d.status), h('span', { class: 'num' }, amount(d.total)), svg('right', 14))
    const payRow = (p) => h('button', { class: 'todo-row deal', type: 'button', onclick: () => go(`payments/${p.id}`) }, h('span', { class: 'clip' }, h('b', { class: 'strong' }, p.number), h('span', { class: 'sub' }, ' ' + day(p.date))), h('span', { class: 'sub clip' }, p.method ?? ''), h('span', { class: 'num' }, amount(p.amount)), svg('right', 14))
    const part = (at, kind, rows, row) => fold(t(`nav.${at}`), c.counts[kind], () => [
      ...rows.map(row),
      !rows.length && h('p', { class: 'sub', style: 'padding:6px 0' }, t('people.no_deals')),
      c.counts[kind] > rows.length && link(t('people.deals_all', { n: c.counts[kind] }), async () => { if (['quote', 'delivery', 'invoice'].includes(kind)) return openList(kind, { filter: { customer: c.id } }); await go(at); SCREENS[at].find?.(c.display) }),
    ].filter(Boolean), rows.length > 0)
    return h('div', { class: 'scroll pad' }, h('div', { class: 'stack', style: 'gap:12px;max-width:760px' },
      Object.entries(KINDS).map(([at, kind]) => part(at, kind, c.docs[kind], docRow(at))), part('payments', 'payment', c.payments, payRow)))
  },
  comments(c) {
    BOOK.talk ??= Object.assign(commentsOf('customer', c.id), { at: U.at })
    return h('div', { class: 'scroll pad' }, BOOK.talk)
  },
  mails(c) {
    const box = h('div', { class: 'scroll pad' })
    const rows = []
    const again = (method, id) => work(async () => { try { await call(method, { id }) } finally { rows.length = 0; await read() } })
    const row = (m) => h('li', { class: 'sent-mail' }, h('div', { class: 'gap' }, h('b', { class: 'two' }, m.subject), h('p', { class: 'sub' }, [m.number, [].concat(m.to).join(', '), moment(m.status === 'scheduled' ? m.send_at : m.at)].filter(Boolean).join(' · ')), m.error && h('p', { class: 'bad' }, t(m.error))),
      h('span', { class: 'st', 'data-st': { sent: 'paid', failed: 'overdue', missed: 'overdue', unsure: 'overdue', scheduled: 'sent' }[m.status] }, t(`people.mail.${m.status}`)),
      m.status === 'scheduled' && btn(t('cancel'), () => again('mail.cancel', m.id), 'small'), ['failed', 'missed', 'unsure'].includes(m.status) && btn(t('people.mail.retry'), () => again('mail.retry', m.id), 'small'))
    const read = async () => {
      try {
        const out = await call('mail.list', { customer: c.id, offset: rows.length })
        rows.push(...out.rows)
        box.replaceChildren(...[rows.length ? h('ul', { class: 'plain-rows wide-rows' }, rows.map(row)) : h('div', { class: 'empty' }, svg('mail', 32), h('p', {}, t('people.mail.none'))), out.more && btn(t('more'), read, 'small')].filter(Boolean))
      } catch (e) { box.replaceChildren(h('p', { class: 'bad', role: 'alert' }, errorText(e)), btn(t('error.retry'), read, 'small')) }
    }
    read()
    return box
  },
  statement(c) {
    const box = h('div', { class: 'scroll pad', id: 'statement' })
    drawStatement(c.id, box)
    return box
  },
}
async function customerDetail(box, id) {
  const b = BOOKS.customers, mine = here(), wait = waitingIn(box)
  let c
  try { [c] = await Promise.all([call('customers.get', { id: Number(id) }), b.list.rows.length || b.list.read()]) } finally { wait() }
  if (!mine()) return
  if (BOOK.customer !== c.id) Object.assign(BOOK, { customer: c.id, tab: 'over' })
  const head = () => h('div', { class: 'doc-head even' }, toList('customers'), h('h1', { class: 'clip gap' }, c.display), c.hidden && h('span', { class: 'sub' }, t('people.hidden')),
    icoBtn('pen', t('edit'), () => go(`customers/${c.id}/edit`)),
    btn([svg('plus'), t('new.any'), svg('down', 14)], (e) => openMenu(e.currentTarget, ['quotes', 'deliveries', 'invoices', 'recurring'].map((at) => ({ text: t(`new.${at}`), icon: KINDS[at] === 'recurring' ? 'repeat' : KINDS[at], do: () => openDocForm(KINDS[at], { customer: c.id }) }))), 'small', { 'aria-haspopup': 'menu' }),
    icoBtn('more', t('more'), (e) => openMenu(e.currentTarget, [
      { text: t(c.hidden ? 'people.show' : 'people.hide'), do: async () => { await hideMany(b, [c.id], !c.hidden) } },
      { text: t('delete'), icon: 'trash', danger: true, disabled: Object.values(c.counts).some(Boolean), why: Object.values(c.counts).some(Boolean) ? t('people.why_kept') : null, do: () => dropMany(b, [c.id]) },
    ]), { 'aria-haspopup': 'menu' }),
    icoBtn('x', t('close'), () => go('customers')))
  const pickTab = async (x) => {
    if (x === BOOK.tab || !(await mayLose({ holds: () => !!BOOK.talk?.holds() }))) return
    Object.assign(BOOK, { tab: x, talk: null })
    box.querySelector('.beside').lastChild.replaceWith(right())
  }
  const tabRow = () => tabs(Object.keys(customerTabs).map((x) => [x, t(`people.tab_${x}`)]), BOOK.tab, pickTab)
  const right = () => h('div', {}, head(), tabRow(), customerTabs[BOOK.tab](c))
  const paint = () => {
    const left = bookSide('customers', b, String(c.id)), talking = BOOK.talk?.isConnected && box.querySelector('.beside')
    if (!talking) return box.replaceChildren(h('div', { class: 'beside open' }, left, right()))
    // The comments stay the same elements: a cursor in them would be lost.
    talking.firstChild.replaceWith(left)
    const [oldHead, oldTabs] = talking.lastChild.children
    oldHead.replaceWith(head())
    oldTabs.replaceWith(tabRow())
    if (!BOOK.talk.querySelector('.talk').contains(document.activeElement)) BOOK.talk.reload().catch(sayError)
  }
  BOOK.paint = () => drawAround(paint)
  BOOK.reread = async () => { [c] = await Promise.all([call('customers.get', { id: Number(id) }), b.list.read()]); return paint }
  paint()
  seen()
}
SCREENS.customers = {
  find: findIn('customers'),
  exports: () => bookExport(BOOKS.customers),
  holds: () => !!(BOOK.form?.changed() || BOOK.talk?.holds()),
  resize: () => { if (!BOOK.form) BOOK.paint?.() },
  draw: ([, id, edit], box) => { clearBook(); return id === 'new' ? customerPage(box) : edit ? customerPage(box, Number(id)) : id ? customerDetail(box, id) : drawBook('customers', box) },
  async reload([, id, edit]) {
    if (id === 'new' || edit) return
    if (id) return BOOK.reread?.()
    await BOOKS.customers.list.read()
    return () => BOOK.paint?.()
  },
}

// ---------- items ----------
const newItem = (name = '') => ({ kind: 'goods', name, sku: '', unit: '', price: '', detail: '', tax: S.taxes.find((x) => !x.hidden)?.id ?? null, fields: {} })
const itemSaved = ({ id, rev, kind, name, sku, unit, price, detail, tax, fields }) => ({ id, rev, kind, name, sku, unit, price, detail, tax, fields: fields ?? {} })
const itemForm = (v) => bookForm(v, (f) => {
  const name = combo({ value: f.v.name, label: t('items_ui.name'), load: (q) => (f.v.id ? [] : suggestions('others.items', q, 'items_ui.from_stock', (r) => { Object.assign(f.v, { name: r.name, sku: r.sku || f.v.sku, source: { from: r.from, id: r.id } }); f.paint(); f.box.querySelector('[data-field="price"]').focus() })), ontype: (text) => { f.v.name = text; delete f.v.source } })
  return h('div', { class: 'form-block last' },
    badCount(f),
    h('div', { class: 'field' }, h('span', { class: 'label' }, t('items_ui.kind')), seg([['goods', t('items_ui.goods')], ['service', t('items_ui.service')]], f.v.kind, (k) => { f.v.kind = k; f.paint() }, t('items_ui.kind'))),
    f.line(t('items_ui.name'), 'name', name, { need: true }),
    f.line(t('items_ui.price'), 'price', h('div', { class: 'with-unit' }, number(f.v.price, (x) => { f.v.price = x }), h('span', { class: 'sub' }, S.settings.currency.code)), { need: true }),
    f.line(t('items_ui.unit'), 'unit', f.text('unit', { placeholder: t('items_ui.unit_example') })),
    f.line(t('items_ui.sku'), 'sku', f.text('sku')),
    f.line(t('items_ui.tax'), 'tax', f.pick('tax', taxOptions(f.v.tax), { id: true })),
    f.line(t('items_ui.detail'), 'detail', f.text('detail', { rows: 3 })),
    ownFields(f, 'item'))
})
const saveItem = (f, see) => saveBook(f, 'items.save', 'item', { see })
function openItemForm({ name, onsaved } = {}) {
  const f = itemForm(newItem(name))
  const save = (button) => work(async () => {
    const out = await saveItem(f, () => me.close())
    if (!out) return
    const saved = await call('items.get', { id: out.id })
    await load()
    me.close()
    say(t('saved'))
    await onsaved?.(saved)
  }, button)
  const me = openDialog(t('new.items'), f.box, [btn(t('save'), (e) => save(e.currentTarget), 'fill', { id: 'dialog-save' }), btn(t('cancel'), async () => { if (await mayLose(me)) me.close() }, 'quiet')], { width: 560, holds: f.changed })
  f.box.classList.add('in-dialog')
  return me
}
/** The list on the left and the short form of one on the right. */
function besideForm(box, left, title, f, { back, save, tools, notes }) {
  BOOK.form = f
  box.replaceChildren(h('div', { class: 'beside open' }, left, h('div', {},
    h('div', { class: 'doc-head even line-under' }, toList(back), h('h1', { class: 'clip gap' }, title), tools, icoBtn('x', t('close'), () => go(back))),
    h('div', { class: 'scroll' }, f.box, notes),
    h('div', { class: 'form-foot' }, btn(t('save'), (e) => save(e.currentTarget), 'fill', { 'data-key': 'save' }), btn(t('cancel'), () => go(back), 'quiet', { id: 'cancel' })))))
}
async function itemDetail(box, id) {
  const b = BOOKS.items, mine = here(), wait = waitingIn(box)
  let item
  try { [item] = await Promise.all([id === 'new' ? null : call('items.get', { id: Number(id) }), b.list.rows.length || b.list.read()]) } finally { wait() }
  if (!mine()) return
  const paint = () => {
    const f = pageForm(itemForm, item ? itemSaved(item) : newItem())
    besideForm(box, bookSide('items', b, id), item?.name ?? t('new.items'), f, {
      back: 'items',
      tools: item && icoBtn('more', t('more'), (e) => openMenu(e.currentTarget, [{ text: t(item.hidden ? 'people.show' : 'people.hide'), do: () => hideMany(b, [item.id], !item.hidden) }, { text: t('delete'), icon: 'trash', danger: true, do: () => dropMany(b, [item.id]) }]), { 'aria-haspopup': 'menu' }),
      save: (button) => work(async () => {
        const out = await saveItem(f, () => go(U.at, { force: true }))
        if (!out) return
        await Promise.all([load(), b.list.read()])
        await go(`items/${out.id}`, { force: true, instead: true })
        say(t('saved'))
      }, button),
    })
  }
  BOOK.paint = () => byId('book-left')?.replaceWith(bookSide('items', b, id))
  BOOK.reread = async () => {
    await b.list.read()
    if (BOOK.form.changed() || !item) return BOOK.paint
    const now = await call('items.get', { id: item.id })
    return () => { if (BOOK.form.changed()) return BOOK.paint(); item = now; paint() }
  }
  paint()
  seen()
  if (!item) box.querySelector('.beside > :last-child input')?.focus({ preventScroll: true })
}
SCREENS.items = {
  find: findIn('items'),
  exports: () => bookExport(BOOKS.items),
  holds: () => !!BOOK.form?.changed(),
  resize: () => { if (!BOOK.form) BOOK.paint?.() },
  draw: ([, id], box) => { clearBook(); return id ? itemDetail(box, id) : drawBook('items', box) },
  async reload([, id]) {
    if (id) return BOOK.reread?.()
    await BOOKS.items.list.read()
    return () => BOOK.paint?.()
  },
}

// ---------- price lists ----------
const listHow = (p) => (p.mode === 'percent' ? t('prices.by_percent', { n: `${p.percent.startsWith('-') ? '' : '+'}${shown(p.percent)}` }) : t('prices.by_items'))
function drawPrices(box) {
  BOOK.paint = () => box.replaceChildren(
    h('div', { class: 'page-head' }, h('h1', {}, t('prices.title')), h('span', { class: 'gap' }), btn([svg('plus'), t('new.any')], () => go('prices/new'), 'fill', { 'aria-label': t('prices.new') })),
    itemTabs('prices'),
    S.price_lists.length
      ? h('div', { class: 'scroll' }, h('table', { class: 'sheet' }, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('prices.name')), h('th', { scope: 'col' }, t('prices.mode')))),
        h('tbody', {}, S.price_lists.map((p) => h('tr', { 'data-id': p.id, onclick: (e) => { if (!e.target.closest('button')) go(`prices/${p.id}`) } }, h('td', {}, h('button', { class: 'link name-link', type: 'button', onclick: () => go(`prices/${p.id}`) }, p.name)), h('td', {}, listHow(p)))))))
      : h('div', { class: 'empty' }, svg('calc', 32), h('p', {}, t('prices.none')), btn(t('prices.new'), () => go('prices/new'))))
  BOOK.paint()
}
async function priceDetail(box, id) {
  const mine = here(), wait = waitingIn(box)
  const list = bookList('items.list', 'name')
  const saved = id !== 'new'
  list.ask = function (offset, limit) { return call('items.list', { q: this.q, hidden: false, sort: 'name', desc: false, offset, limit, ...(saved && { price_list: Number(id) }) }) }
  let v
  try { [v] = await Promise.all([saved ? call('prices.get', { id: Number(id) }) : { name: '', mode: 'percent', percent: '', items: [] }, list.read()]) } finally { wait() }
  if (!mine()) return
  const table = (f) => {
    const own = new Map(f.v.items.map((x) => [x.item, x.price]))
    const wrongPrice = (r) => { const at = f.v.items.findIndex((x) => x.item === r.id); return at >= 0 && f.error('price', at) }
    const row = (r) => h('tr', {}, h('td', {}, h('span', { class: 'two' }, r.name), h('span', { class: 'sub' }, [r.sku, r.unit].filter(Boolean).join(' · '))), h('td', { class: 'num' }, shown(r.price)),
      h('td', { class: 'num' }, f.v.mode === 'percent' ? shown(r.listed) : number(own.get(r.id) ?? '', (x) => {
        f.v.items = f.v.items.filter((y) => y.item !== r.id)
        if (x) f.v.items.push({ item: r.id, price: x })
      }, { 'aria-label': t('prices.new_price_of', { name: r.name }), placeholder: shown(r.price), 'data-item': r.id }), wrongPrice(r) && h('p', { class: 'bad', role: 'alert' }, wrongPrice(r))))
    const body = h('tbody', {}, list.rows.map(row))
    const search = h('input', { value: list.q, placeholder: t('find.items'), 'aria-label': t('find.items'), type: 'search', id: 'price-find', oninput: (e) => { clearTimeout(f.timer); f.timer = setTimeout(async () => { list.q = e.target.value; list.rows = []; try { await list.read(); body.replaceChildren(...list.rows.map(row)) } catch (x) { sayError(x) } }, 250) } })
    return [h('div', { class: 'row', style: 'margin:16px 0 8px' }, h('h2', { class: 'gap' }, t('nav.items')), h('div', { style: 'width:220px' }, search)),
      h('table', { class: 'sheet plain' }, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('items_ui.name')), h('th', { class: 'num', scope: 'col', style: 'width:120px' }, t('items_ui.price')), h('th', { class: 'num', scope: 'col', style: 'width:150px' }, t('prices.new_price')))), body),
      list.more && btn(t('more'), async (e) => { const b = e.currentTarget; try { body.append(...(await list.next()).map(row)); if (!list.more) b.remove() } catch (x) { sayError(x) } }, 'small')]
  }
  const paint = () => {
    const f = pageForm((v) => bookForm(v, (f) => {
      const preview = f.v.mode === 'items' || (saved && f.v.percent === v.percent && v.mode === 'percent')
      return h('div', { class: 'form-block last' }, badCount(f),
        f.line(t('prices.name'), 'name', f.text('name', { placeholder: t('prices.name_example') }), { need: true }),
        h('div', { class: 'field' }, h('span', { class: 'label' }, t('prices.mode')), seg([['percent', t('prices.mode_percent')], ['items', t('prices.by_items')]], f.v.mode, (m) => { f.v.mode = m; f.paint() }, t('prices.mode'))),
        f.v.mode === 'percent' && f.line(t('prices.percent'), 'percent', h('div', { class: 'with-unit' }, number(f.v.percent, (x) => { f.v.percent = x }, { inputmode: 'text', onchange: () => f.paint() }), h('span', { class: 'sub' }, '%')), { need: true, hint: t('prices.percent_hint') }),
        preview ? table(f) : null)
    }), { id: v.id, rev: v.rev, name: v.name, mode: v.mode, percent: v.percent ?? '', items: v.items ?? [] })
    besideForm(box, h('div', { id: 'book-left' }, h('div', { class: 'page-head under' }, h('h2', { class: 'gap' }, t('prices.title')), icoBtn('plus', t('prices.new'), () => go('prices/new'), { class: 'line' })),
      h('div', { class: 'scroll' }, S.price_lists.map((p) => h('div', { class: 'mini one', 'data-id': p.id, 'aria-current': String(p.id) === id }, h('button', { class: 'mini-open', type: 'button', onclick: () => go(`prices/${p.id}`) }, h('span', { class: 'strong clip' }, p.name), h('span', { class: 'sub' }, listHow(p))))))),
    saved ? v.name : t('prices.new'), f, {
      back: 'prices',
      tools: saved && icoBtn('trash', t('delete'), async () => {
        if (!(await confirmAsk(t('prices.delete_title', { name: v.name }), t('prices.delete_body'), t('delete'), true))) return
        await work(async () => { const { customers } = await call('prices.delete', { id: v.id }); await load(); await go('prices', { force: true, instead: true }); say(customers ? t('prices.deleted_from', { n: customers }) : t('prices.deleted')) })
      }),
      save: (button) => work(async () => {
        const out = await saveBook(f, 'prices.save', 'list', { see: () => go(U.at, { force: true }) })
        if (!out) return
        await load()
        await go(`prices/${out.id}`, { force: true, instead: true })
        say(t('saved'))
      }, button),
    })
  }
  BOOK.reread = async () => {
    if (BOOK.form.changed() || !saved) return
    const [now] = await Promise.all([call('prices.get', { id: v.id }), list.read()])
    return () => { if (BOOK.form.changed()) return; v = now; paint() }
  }
  paint()
  if (!saved) box.querySelector('.beside > :last-child input')?.focus({ preventScroll: true })
}
SCREENS.prices = {
  holds: () => !!BOOK.form?.changed(),
  draw: ([, id], box) => { clearBook(); return id ? priceDetail(box, id) : drawPrices(box) },
  reload: ([, id]) => (id ? BOOK.reread?.() : () => BOOK.paint?.()),
}

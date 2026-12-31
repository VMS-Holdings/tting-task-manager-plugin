// Suppliers: who bills more than the order again and again, and what is remembered of each.
const SUPPLIERS = { q: '', data: null }
const SUPPLIER = { from: null, view: null, draft: null, open: new Set() }
const SUPPLIER_FIELDS = ['name', 'aliases', 'currency', 'terms', 'date_order']
const DATE_ORDERS = ['ymd', 'dmy', 'mdy']
const aliasText = (list) => (Array.isArray(list) ? list.join(', ') : list ?? '')
const supplierDraft = (s) => ({ ...Object.fromEntries(SUPPLIER_FIELDS.map((k) => [k, s[k] ?? ''])), aliases: aliasText(s.aliases) })
function supplierChanges() {
  const { from, draft } = SUPPLIER, was = supplierDraft(from)
  return Object.fromEntries(SUPPLIER_FIELDS.filter((k) => draft[k] !== was[k]).map((k) => [k, k === 'aliases' ? draft.aliases.split(/[,，、\n]/).map((x) => x.trim()).filter(Boolean) : draft[k]]))
}
const isSupplierChanged = () => !!SUPPLIER.draft && Object.keys(supplierChanges()).length > 0
const flagged = () => h('span', { class: 'res look small-res' }, svg('look', 13), h('span', { class: 'two' }, t('supplier.flag')))
const driftText = (d) => [num(d.amount, { sign: true }), ' ', d.currency, h('small', { class: 'was' }, d.percent == null ? '—' : `${num(d.percent, { sign: true })}%`)]

function supplierList() {
  const { rows } = SUPPLIERS.data
  if (!rows.length && !SUPPLIERS.q) return nothingYet('suppliers', t('supplier.empty_title'), null, btn([svg('up'), t('tab.upload')], () => pickFiles({ what: 'invoice' }), 'main', { id: 'first-upload' }))
  const drift = (s) => s.drift.filter((d) => !isZero(d.amount))
  return h('div', { class: 'page' }, h('section', { class: 'box', 'aria-label': t('tab.suppliers') },
    h('header', { class: 'wrap' }, searchField(t('supplier.search'), SUPPLIERS.q, (q) => { SUPPLIERS.q = q })),
    rows.length ? h('div', { class: 'scroll', id: 'suppliers-scroll' }, h('table', {},
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('field.name')), h('th', { scope: 'col', class: 'num' }, t('supplier.invoices')), h('th', { scope: 'col', class: 'num' }, t('supplier.open')), h('th', { scope: 'col', class: 'num', title: t('supplier.drift_hint') }, t('supplier.drift')), h('th', { 'aria-label': t('list.state') }))),
      h('tbody', { id: 'supplier-rows' }, rows.map((s) => h('tr', { class: 'go', 'data-id': s.id, onclick: (e) => { if (!e.target.closest('button')) goTo(`suppliers/${s.id}`) } },
        h('td', {}, h('span', { class: 'number' }, h('button', { class: 'link two', type: 'button', onclick: () => goTo(`suppliers/${s.id}`) }, s.name), s.sample && SHARED.has.mine && sampleTag())),
        h('td', { class: 'num' }, t('count.invoices', { n: s.invoices })), h('td', { class: `num${s.open ? ' strong' : ' sub'}` }, s.open ? t('count.invoices', { n: s.open }) : '—'),
        h('td', { class: 'num' }, drift(s).length ? drift(s).map((d) => h('div', {}, driftText(d))) : h('span', { class: 'sub' }, '—')), h('td', {}, s.flag && flagged()))))))
      : h('div', { class: 'none-here' }, h('p', {}, t('supplier.none_found')), btn(t('list.clear'), () => { SUPPLIERS.q = ''; byId('search').value = ''; reread() }))))
}

// ---------- one supplier ----------
const drawSupplier = () => { if (SUPPLIER.draft && tabOf(HERE.at) === 'suppliers' && restOf(HERE.at)) drawAround(() => put('screen', supplierPage())) }
function supplierPage() {
  const { view, draft } = SUPPLIER
  const mark = () => { byId('supplier-save').disabled = !isSupplierChanged() }
  const write = (k, more) => ({ value: draft[k], 'data-field': k, 'aria-label': t(`field.${k}`), autocomplete: 'off', oninput: (e) => { draft[k] = e.target.value; mark() }, ...more })
  const forgets = (what, title, text) => {
    const all = view.memories.filter((m) => m.what === what)
    return all.length > 0 && [h('h3', {}, title), h('ul', { class: 'plain-list' }, all.map((m) => h('li', { 'data-id': `memory-${m.id}` }, h('span', { class: 'two' }, m.from), svg('right', 14), h('b', { class: 'two' }, text(m)), h('span', { class: 'gap' }), icoBtn('bin', `${t('supplier.forget')}: ${m.from}`, () => forget(m)))))]
  }
  const pairs = forgets('pair', t('supplier.pairs'), (m) => m.to), kinds = forgets('kind', t('supplier.kinds'), (m) => kindName(m.to))
  return h('div', { class: 'page one' },
    h('div', { class: 'bar wrap one-head' }, icoBtn('left', t('act.back'), () => goTo('suppliers'), { id: 'back' }), h('h1', { class: 'cut', title: view.name }, view.name), view.sample && sampleTag(), h('span', { class: 'gap' }),
      icoBtn('more', t('act.menu'), (e) => openMenu(e.currentTarget, [[t('supplier.merge'), openMerge, { id: 'supplier-merge' }], [t('act.delete'), deleteSupplier, { danger: true, id: 'supplier-delete' }]]), { id: 'supplier-menu', 'aria-haspopup': 'menu', 'aria-expanded': 'false' }),
      workBtn(t('act.save'), saveSupplier, 'main', { id: 'supplier-save', disabled: !isSupplierChanged() })),
    h('section', { class: 'box pad' }, h('div', { class: 'form' }, h('div', { class: 'half' }, labeled(t('field.name'), h('input', { class: 'field', ...write('name') }))), h('div', { class: 'half' }, labeled(t('field.aliases'), h('input', { class: 'field', ...write('aliases') }), t('supplier.alias_hint'))),
      inputOf(t('field.currency'), SHARED.currencies, write('currency', { maxlength: 3 })), h('div', {}, labeled(t('field.terms'), h('input', { class: 'field', ...write('terms') }), t('supplier.terms_hint'))),
      h('div', {}, labeled(t('field.date_order'), h('select', { class: 'field', id: 'date-order', onchange: (e) => { draft.date_order = e.target.value; mark() } }, h('option', { value: '' }, t('supplier.no_choice')), DATE_ORDERS.map((k) => h('option', { value: k, selected: draft.date_order === k }, t(`supplier.${k}`)))))))),
    view.drift.length > 0 && h('section', { class: 'box', id: 'supplier-drift' }, h('header', { class: 'wrap' }, h('h2', {}, t('supplier.drift')), h('span', { class: 'sub' }, t('supplier.drift_hint'))), view.drift.map(driftPart)),
    h('div', { class: 'halves' },
      h('section', { class: 'box' }, h('header', {}, h('h2', {}, t('supplier.accounts'))), view.accounts.length
        ? h('ul', { class: 'plain-list' }, view.accounts.map((a) => h('li', { 'data-id': `account-${a.id}` }, h('span', { class: 'known-account' }, h('b', { 'data-tting-private': true }, a.account), h('small', { class: 'sub' }, [t('supplier.account_at', { date: when(a.at) }), a.how && ` · ${a.how}`])), h('span', { class: 'gap' }), icoBtn('bin', `${t('act.delete')}: ${a.account}`, () => dropAccount(a)))))
        : h('p', { class: 'none-here sub' }, t('supplier.no_accounts'))),
      h('section', { class: 'box' }, h('header', {}, h('h2', {}, t('supplier.memories'))), pairs || kinds ? [pairs, kinds] : h('p', { class: 'none-here sub' }, t('supplier.no_memories')))))
}
function driftPart(d) {
  const open = SUPPLIER.open.has(d.currency)
  const turn = () => { if (!SUPPLIER.open.delete(d.currency)) SUPPLIER.open.add(d.currency); drawSupplier() }
  return h('div', { class: 'drift', 'data-id': `drift-${d.currency}` }, h('div', { class: 'bar wrap' }, h('button', { class: 'open-row', type: 'button', 'aria-expanded': open, onclick: turn }, svg(open ? 'caret' : 'right', 14), h('b', { class: 'num' }, `${num(d.amount, { sign: true })} ${d.currency}`), h('span', { class: 'sub num' }, d.percent == null ? '—' : `${num(d.percent, { sign: true })}%`)), d.flag && flagged()),
    open && h('ul', {}, d.rows.map((r) => h('li', { 'data-id': r.invoice.id }, h('button', { class: 'link', type: 'button', onclick: () => goTo(`invoices/${r.invoice.id}`) }, r.invoice.number || t('list.no_number')), h('span', {}, t('supplier.drift_line', { order: num(r.order), billed: num(r.billed), diff: num(r.diff, { sign: true }) }))))))
}

function takeSupplier(s) { Object.assign(SUPPLIER, { from: s, view: s, draft: supplierDraft(s) }) }
async function saveSupplier() {
  let more = { rev: SUPPLIER.from.rev }
  for (;;) {
    const r = await call('supplier.save', { id: SUPPLIER.from.id, set: supplierChanges(), ...more })
    if (r.gone) return say(t('inv.gone'), { error: true })
    if (!r.conflict) {
      takeSupplier(r.supplier)
      drawSupplier()
      say(t('act.saved'))
      return reread()
    }
    const picks = await pickConflict(r.conflict, (f) => t(`field.${f}`), (f, v) => (f === 'aliases' ? aliasText(v) : f === 'date_order' && v ? t(`supplier.${v}`) : v))
    if (!picks) return
    for (const c of r.conflict) if (picks[c.field] === 'now') {
      SUPPLIER.from = { ...SUPPLIER.from, [c.field]: c.now }
      SUPPLIER.draft[c.field] = supplierDraft(SUPPLIER.from)[c.field]
    }
    more = { rev: r.rev, force: true }
  }
}
/** Asks, does it, and shows what is left. What is typed in the fields above stays. */
async function takeAway(title, body, method, id) {
  if (!(await confirmAsk(title, body, t('act.delete'), true))) return
  try { await call(method, { id }); await reread(); say(t('act.deleted')) } catch (e) { sayError(e) }
}
const forget = (m) => takeAway(t('supplier.forget_title'), t('supplier.forget_body'), 'memory.delete', m.id)
const dropAccount = (a) => takeAway(t('supplier.account_title'), t('supplier.account_body'), 'account.delete', a.id)
async function deleteSupplier() {
  const { id, name } = SUPPLIER.view
  if (!(await confirmAsk(t('supplier.delete_title', { name }), t('supplier.delete_body'), t('act.delete'), true))) return
  try { await call('supplier.delete', { id }) } catch (e) { return sayError(e) }
  SUPPLIER.draft = null
  await goTo('suppliers')
  say(t('act.deleted'))
}
function openMerge() {
  const { id } = SUPPLIER.view
  const others = SHARED.suppliers.filter((s) => s.id !== id)
  let into = '', error = ''
  const go = async () => {
    const to = others.find((s) => String(s.id) === into)
    if (!(await confirmAsk(t('supplier.merge_title', { into: to.name }), t('supplier.merge_body'), t('supplier.merge_go'), true))) return
    try { await call('supplier.merge', { from: id, into: to.id }) } catch (e) { error = errorText(e); return w.redraw() }
    SUPPLIER.draft = null
    w.close(true)
    await goTo(`suppliers/${to.id}`)
    say(t('supplier.merged'))
  }
  const w = openWindow({ id: 'merge-window', width: 460, draw: () => ({
    title: t('supplier.merge'),
    body: [labeled(t('supplier.merge_into'), h('select', { class: 'field', id: 'merge-into', onchange: (e) => { into = e.target.value; w.redraw() } }, h('option', { value: '' }, t('act.choose')), others.map((s) => h('option', { value: s.id, selected: String(s.id) === into }, s.name)))), h('p', { class: 'sub' }, t('supplier.merge_body')), badLine(error)],
    foot: [btn(t('act.cancel'), () => w.close()), workBtn(t('supplier.merge_go'), go, 'main', { id: 'merge-go', disabled: !into })],
  }) })
}

SCREENS.suppliers = {
  async read(rest) {
    if (!rest) {
      const data = await call('suppliers', { q: SUPPLIERS.q })
      return () => { SUPPLIERS.data = data; this.draw() }
    }
    const s = await call('supplier.get', { id: Number(rest) })
    return () => {
      if (SUPPLIER.from?.id === s.id && isSupplierChanged()) SUPPLIER.view = s
      else takeSupplier(s)
      this.draw()
    }
  },
  draw() { put('screen', restOf(HERE.at) ? supplierPage() : supplierList()) },
  dirty: () => !!restOf(HERE.at) && isSupplierChanged(),
  left() { SUPPLIER.draft = null; SUPPLIER.open.clear() },
}

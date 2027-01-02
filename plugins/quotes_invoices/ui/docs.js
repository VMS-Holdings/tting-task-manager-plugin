// The lists of quotes and invoices, one document beside its list, and everything that changes its state.
const FILTERS = { quote: ['all', 'draft', 'sent', 'accepted', 'declined', 'invoiced', 'expired'], invoice: ['all', 'draft', 'unpaid', 'overdue', 'partial', 'paid', 'written_off', 'void'] }
const SORTS = { quote: ['date', 'number', 'ref', 'contact', 'state', 'total', 'created', 'updated'], invoice: ['date', 'number', 'ref', 'contact', 'state', 'due', 'total', 'balance', 'created', 'updated'] }
const SORT = { quote: { sort: 'date', dir: 'desc' }, invoice: { sort: 'date', dir: 'desc' } }
const PAGE = 200
const MOST = 200
const colName = (kind, c) => t(c === 'ref' ? `col.ref_${kind}` : `col.${c}`)
/** Money in a column: the sign only when it is not the usual currency. */
const cell = (v, cur) => (cur === S.settings.currency ? num(v, cur) : money(v, cur))
const sampleTag = (r) => r.sample && h('span', { class: 'tag' }, t('state.sample'))
const cents = (v) => Math.round(Number(v || 0) * 100)
const problemText = (p) => say_(p.key, p.vars)
const problemBox = (problems) => h('div', { class: 'probs', role: 'alert' }, problems.map((p) => h('p', {}, problemText(p))))

Object.assign(ICONS, {
  print: '<path d="M7 9V3h10v6M7 17H4v-7a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v7h-3M7 14h10v7H7z"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6"/>',
  ban: '<circle cx="12" cy="12" r="9"/><path d="m6 6 12 12"/>',
  save: '<path d="M12 4v11M7.5 11l4.5 4.5 4.5-4.5M4 20h16"/>',
})

// ---------- files, paper out ----------
/** Files the process made go to Downloads; the person reads their names. */
async function keepFiles(got) {
  for (const f of got.files) await saveFile(f)
  say(got.names.length === 1 ? t('say.file', { name: got.names[0] }) : t('list.files', { n: got.names.length }), { ms: 6000 })
  return got.names
}
/** Says that work goes on when it takes longer than a moment. */
async function slowly(work) {
  const timer = setTimeout(() => say(t('detail.making'), { ms: 60000 }), 500)
  try { return await attempt(work) } finally { clearTimeout(timer) }
}
const savePdf = (what) => slowly(async () => keepFiles(await call('pdf', what)))
const printPaper = (what) => slowly(async () => { openUrl((await call('print', what)).url); say(t('say.print')) })
const exportAs = (what, format, query) => slowly(async () => keepFiles(await call('export', { ...query, what, format })))
const exportItems = (what, query) => ['csv', 'xlsx'].map((f) => ({ label: t(`do.export_${f}`), icon: 'save', act: `export-${f}`, run: () => exportAs(what, f, query()) }))

// ---------- small windows with fields ----------
/** `save(values)` gives what the process answered; the window stays while there are problems. */
function fieldsDialog({ title, body, fields, ok, danger = false, width = 440, extra = [], save }) {
  const inputs = {}, wrong = h('div')
  const field = (f) => {
    const mark = () => inputs[f.k].classList.remove('bad-in')
    inputs[f.k] = f.type === 'text' ? h('textarea', { id: `ask-${f.k}`, rows: 3, maxlength: f.max ?? 200, value: f.value ?? '', oninput: mark })
      : h('input', { id: `ask-${f.k}`, type: f.type === 'input' ? 'text' : f.type, value: f.type === 'checkbox' ? null : f.value ?? '', checked: f.type === 'checkbox' && f.value, min: f.min, max: f.type === 'date' ? f.max : null, onchange: mark })
    return f.type === 'checkbox' ? h('label', { class: 'check' }, inputs[f.k], f.label) : h('div', { class: 'field' }, h('label', { class: f.req ? 'req' : '', for: `ask-${f.k}` }, f.label + (f.req ? '*' : '')), inputs[f.k])
  }
  return dialog({ title, width, body: h('div', { class: 'stack' }, body && h('p', {}, body), fields.map(field), wrong),
    buttons: [{ label: ok, cls: danger ? 'red' : 'pri', id: 'dialog-ok', run: async () => {
      const values = Object.fromEntries(fields.map((f) => [f.k, f.type === 'checkbox' ? inputs[f.k].checked : inputs[f.k].value]))
      try {
        const got = await save(values)
        if (got?.ok !== false) return true
        const problems = got.problems ?? [{ key: 'conflict.title' }]
        wrong.replaceChildren(problemBox(problems))
        for (const p of problems) inputs[p.field]?.classList.add('bad-in')
        inputs[problems[0].field]?.focus()
      } catch (e) { wrong.replaceChildren(h('div', { class: 'probs' }, errorText(e))) }
      return false
    } }, ...extra, { label: t('act.cancel') }] })
}

// ---------- what can be done with a document ----------
const undoing = (undo) => [t('act.undo'), async () => { if ((await attempt(() => call('undo', { undo }))) !== undefined) say(t('say.undone')); await changed() }]
/** "3 were changed. The other 1: …", or only why when nothing was done. */
function outcome(text, skipped) {
  const why = [...new Set(skipped.map((s) => problemText({ key: s.key.includes('.') ? s.key : `skip.${s.key}`, vars: s })))]
  return !text ? why.join(' ') : skipped.length ? `${text} ${t('list.left', { n: skipped.length })} ${why.join(' ')}` : text
}
async function markDocs(ids, to) {
  const got = await attempt(() => call('doc.mark', { ids, to }))
  if (got) {
    const text = !got.done ? '' : ids.length > 1 ? t('list.marked', { n: got.done }) : t(`detail.said.${to}`)
    say(outcome(text, got.skipped), { error: !got.done, act: got.done && got.undo ? undoing(got.undo) : null, ms: 6000 })
  }
  await changed()
  return got
}
/** An invoice with payments stays, and the payments are one press away. */
const heldByPayments = (doc, n) => dialog({ title: t('detail.has_payments'), width: 440, body: h('p', {}, t('detail.has_payments_body', { n })),
  buttons: [{ label: t('detail.see_payments'), run: () => { setTimeout(() => go({ at: 'payments', doc_id: doc.id })) } }, { label: t('act.close') }] })
async function deleteDocs(docs, then) {
  if (docs.length === 1 && docs[0].payments?.length) return heldByPayments(docs[0], docs[0].payments.length)
  const title = docs.length === 1 && docs[0].number ? t('ask.delete_doc', { number: docs[0].number }) : t('ask.delete', { n: docs.length })
  if (!(await confirmAsk(title, t('ask.delete_body'), t('do.delete'), true))) return
  const got = await attempt(() => call('doc.delete', { ids: docs.map((d) => d.id) }))
  if (!got) return changed()
  const paid = got.skipped.find((s) => s.payments > 0)
  if (docs.length === 1 && paid) return heldByPayments(docs[0], paid.payments)
  if (got.done) await then?.()
  await changed()
  say(got.done ? outcome(t('say.deleted', { n: got.done }), got.skipped) : outcome('', got.skipped), { error: !got.done, ms: 6000 })
}
const done = (text) => async (got) => { if (!got) return; await changed(); say(text) }
const ACTS = {
  edit: (d) => go({ at: 'form', kind: d.kind, id: d.id }),
  extend: (d) => go({ at: 'form', kind: d.kind, id: d.id, focus: 'due' }),
  copy: (d) => go({ at: 'form', kind: d.kind, copy_of: d.id }),
  convert: (d) => go({ at: 'form', kind: 'invoice', from_quote: d.id }),
  mail: (d) => go({ at: 'mail', use: d.kind, doc_id: d.id }),
  remind: (d) => go({ at: 'mail', use: 'remind', doc_id: d.id }),
  pay: (d) => go({ at: 'list', kind: 'invoice', id: d.id, pay: true }),
  pdf_save: (d) => savePdf({ ids: [d.id], each: false }),
  print: (d) => printPaper({ ids: [d.id], each: false }),
  mark_sent: (d) => markDocs([d.id], 'sent'), accept: (d) => markDocs([d.id], 'accepted'), decline: (d) => markDocs([d.id], 'declined'), back: (d) => markDocs([d.id], 'back'), unvoid: (d) => markDocs([d.id], 'unvoid'),
  delete: (d) => deleteDocs([d], () => go({ ...U.route, id: undefined, pay: undefined }, { replace: true })),
  open_invoice: (d) => go({ at: 'list', kind: 'invoice', id: d.invoice.id }),
  open_quote: (d) => go({ at: 'list', kind: 'quote', id: d.quote.id }),
  expect: (d) => fieldsDialog({ title: t('do.expect'), width: 380, ok: t('act.save'),
    fields: [{ k: 'date', type: 'date', label: t('detail.expect_date'), req: true, min: addDays(S.today, 1), value: d.expect?.date ?? addDays(S.today, 1) }, { k: 'note', type: 'text', label: t('col.note'), value: d.expect?.note }, { k: 'quiet', type: 'checkbox', label: t('detail.expect_quiet'), value: d.expect?.quiet }],
    save: (v) => (v.date ? call('doc.expect', { id: d.id, ...v }) : { ok: false, problems: [{ field: 'date', key: 'bad.date' }] }) }).then(done(t('say.saved'))),
  void: (d) => fieldsDialog({ title: t('detail.void_title', { number: d.number }), body: t('detail.void_body'), ok: t('do.void'), danger: true,
    fields: [{ k: 'reason', type: 'text', label: t('detail.reason'), req: true }],
    save: (v) => (v.reason.trim() ? call('doc.void', { id: d.id, reason: v.reason }) : { ok: false, problems: [{ field: 'reason', key: 'bad.reason' }] }) }).then(done(t('detail.said.void'))),
  writeoff: (d) => fieldsDialog({ title: t('do.writeoff'), body: t('detail.writeoff_body', { n: money(d.balance, d.currency) }), ok: t('detail.writeoff_ok'),
    fields: [{ k: 'date', type: 'date', label: t('col.date'), req: true, min: d.date, max: S.today, value: S.today }, { k: 'reason', type: 'text', label: t('detail.reason') }],
    save: (v) => (v.date ? call('doc.writeoff', { id: d.id, ...v }) : { ok: false, problems: [{ field: 'date', key: 'bad.date' }] }) }).then(done(t('detail.said.writeoff'))),
  unwriteoff: async (d) => {
    const got = await attempt(() => call('doc.unwriteoff', { id: d.id }))
    if (got) { await changed(); got.ok === false ? say(got.problems.map(problemText).join(' '), { error: true }) : say(t('detail.said.unwriteoff')) }
  },
}
const ACT_ICON = { edit: 'pen', mail: 'mail', remind: 'bell', expect: 'day', pdf: 'pdf', pdf_save: 'pdf', print: 'print', convert: 'invoice', pay: 'pay', writeoff: 'ban', unwriteoff: 'undo', mark_sent: 'check', accept: 'check', decline: 'x', back: 'undo', extend: 'day', copy: 'copy', void: 'ban', unvoid: 'undo', delete: 'trash', open_invoice: 'invoice', open_quote: 'quote' }
const actItem = (name, d) => ({ label: t(name === 'remind' ? 'do.remind_write' : `do.${name}`), icon: ACT_ICON[name], act: name, danger: name === 'delete', run: () => ACTS[name](d) })

// ---------- one document ----------
/** The buttons over the paper. What does not fit goes into the last one. */
function toolRow(d) {
  const has = (n) => d.actions.includes(n)
  const plain = (name) => ({ el: h('div', {}, h('button', { type: 'button', 'data-act': name, onclick: () => ACTS[name](d) }, svg(ACT_ICON[name], 15), t(`do.${name}`))), items: [actItem(name, d)] })
  const opens = (name, items) => ({ el: h('div', {}, h('button', { type: 'button', 'data-act': name, 'aria-haspopup': 'menu', onclick: (e) => menu(e.currentTarget, items) }, svg(ACT_ICON[name], 15), t(`do.${name}`), svg('down', 12))), items })
  const row = [has('edit') && plain('edit'), has('mail') && plain('mail'), has('remind') && opens('remind', [actItem('remind', d), actItem('expect', d)]),
    has('pdf') && opens('pdf', [actItem('pdf_save', d), actItem('print', d)]), has('convert') && plain('convert'), has('pay') && plain('pay'), has('unwriteoff') && plain('unwriteoff'), has('unvoid') && plain('unvoid')].filter(Boolean)
  if (has('pay') && has('writeoff')) {
    const pay = row.find((x) => x.items[0].act === 'pay')
    pay.items.push(actItem('writeoff', d))
    pay.el.append(h('button', { type: 'button', 'aria-label': `${t('do.pay')} ${t('act.more')}`, 'aria-haspopup': 'menu', onclick: (e) => menu(e.currentTarget, pay.items) }, svg('down', 12)))
  }
  const rest = ['open_quote', 'open_invoice', 'mark_sent', 'accept', 'decline', 'back', 'copy', 'void'].filter(has).map((n) => actItem(n, d))
  let over = []
  const more = h('div', {}, h('button', { type: 'button', id: 'doc-more', 'aria-label': t('act.more'), 'aria-haspopup': 'menu', onclick: (e) => menu(e.currentTarget, [...over, over.length > 0 && rest.length > 0 && null, ...rest, ...(has('delete') ? [null, actItem('delete', d)] : [])].filter((x) => x !== false)) }, svg('more', 15)))
  const bar = h('div', { class: 'tools', role: 'toolbar', 'aria-label': t('act.more') })
  let last = 0
  new ResizeObserver(() => {
    if (bar.clientWidth === last || !bar.clientWidth) return
    last = bar.clientWidth
    bar.replaceChildren(...row.map((x) => x.el), more)
    let shown = row.length
    while (bar.scrollWidth > bar.clientWidth && shown) row[--shown].el.remove()
    over = row.slice(shown).flatMap((x) => x.items)
  }).observe(bar)
  return bar
}
function nextBox(d) {
  if (!d.next.length) return null
  const label = { mail: `detail.send_${d.kind}`, remind: 'do.remind_write', edit: 'detail.resend' }
  return h('div', { class: `next ${TONE[d.state]}` }, svg('spark', 17),
    h('p', {}, h('b', {}, t('detail.next')), t(`detail.next_${d.kind}.${d.state}`, { n: d.days, number: d.invoice?.number ?? '', reason: d.void_reason ?? '' })),
    d.next.map((name, i) => btn(t(label[name] ?? `do.${name}`), () => ACTS[name](d), i ? 'sm' : 'sm pri', { 'data-next': name })))
}
/** Lines between what to do next and the paper: only those that have something to say. */
function docLines(d) {
  const line = (...children) => h('div', { class: 'foldline' }, h('div', {}, ...children))
  return [
    d.expect && line(svg('day', 15), h('span', { class: 't' }, t('detail.expect_line', { date: dayShort(d.expect.date) }), d.expect.note && h('span', { class: 'dim' }, ` ${d.expect.note}`)), d.expect.quiet && h('span', { class: 'tag plain' }, t('detail.quiet')), h('span', { class: 'gap' }),
      icoBtn('pen', t('do.edit'), () => ACTS.expect(d), { class: 'icon sm' }), icoBtn('x', t('detail.expect_clear'), async () => { await attempt(() => call('doc.expect', { id: d.id, date: '', note: '', quiet: false })); await changed() }, { class: 'icon sm' })),
    d.reminders > 0 && line(svg('bell', 15), h('span', { class: 't' }, t('detail.reminded', { n: d.reminders, date: dayShort(d.reminded_on) }))),
    d.payments.length > 0 && paymentFold(d),
    cents(d.writeoff) > 0 && line(svg('ban', 15), h('span', { class: 't' }, t('detail.writeoff_line', { n: money(d.writeoff, d.currency), date: dayShort(d.writeoff_date) }), d.writeoff_reason && h('span', { class: 'dim' }, ` ${d.writeoff_reason}`)), h('span', { class: 'gap' })),
    d.files.length > 0 && h('div', { class: 'foldline' }, d.files.map((f) => h('button', { type: 'button', 'data-id': `file-${f.id}`, title: t('detail.file_save'), onclick: () => slowly(async () => keepFiles(await call('file.save', { id: f.id }))) }, svg('clip', 15), h('span', { class: 't cut' }, f.name), h('span', { class: 'dim small' }, sizeText(f.size)), h('span', { class: 'gap' }), svg('save', 14)))),
  ]
}
const sizeText = (n) => (n < 1e6 ? `${comma(Math.max(1, Math.round(n / 1000)))} KB` : `${comma(Math.round(n / 1e5) / 10)} MB`)

/** Notes the person wrote and what happened by itself, newest first. */
function historyPanel(d, close) {
  const rows = h('div', { class: 'rows' }, grayLines(4))
  const area = h('textarea', { id: 'note-text', rows: 3, maxlength: 1000, placeholder: t('note.placeholder'), 'aria-label': t('note.placeholder'), autofocus: true })
  const read = async () => {
    try {
      const got = await call('history', { doc_id: d.id })
      rows.replaceChildren(...(got.rows.length ? got.rows.map(one) : [h('p', { class: 'dim' }, t('note.none'))]))
    } catch (e) { rows.replaceChildren(failed(e, read)) }
  }
  const one = (n) => h('div', { class: 'note' + (n.key ? '' : ' mine'), 'data-id': `note-${n.id}` }, h('small', {}, when(n.at), n.ai && h('span', { class: 'tag ai' }, 'AI'), h('span', { class: 'gap' }),
    !n.key && icoBtn('x', t('note.delete'), async () => {
      if (!(await confirmAsk(t('note.delete_ask'), t('ask.delete_body'), t('do.delete'), true))) return
      await attempt(() => call('note.delete', { id: n.id }))
      read()
      reboot()
    }, { class: 'icon sm' })), h('p', {}, n.key ? say_(n.key, n.vars) : n.text))
  const add = async () => {
    if (!area.value.trim()) return area.focus()
    if ((await attempt(() => call('note.add', { doc_id: d.id, text: area.value }))) === undefined) return
    area.value = ''
    TYPED.field = null
    read()
    reboot()
  }
  read()
  return Object.assign(h('aside', { class: 'panel', 'aria-label': t('do.history') }, h('header', {}, h('h2', {}, t('do.history')), icoBtn('x', t('act.close'), close)),
    h('div', { class: 'write' }, area, btn(t('note.add'), add, '', { id: 'note-add' })), rows), { read })
}

// ---------- the list, and the list with one document ----------
screens.list = (first, root) => {
  const kind = first.kind
  let route = first
  let rows = null, total = 0, strip = null, wrong = null, turn = 0, reading = false
  let doc = null, docTurn = 0, panel = null, paying = null
  const picked = new Set()
  const care = h('section', { hidden: true })
  const det = h('section', { class: 'det' })
  const headSlot = h('div', { style: 'display:contents' })
  let scroller = null, holder = null, mode = ''

  const query = () => ({ kind, filter: route.filter ?? 'all', q: route.q ?? '', ...SORT[kind], when: route.when, contact_id: route.contact_id, currency: route.currency })
  const filtered = () => route.q || route.when || route.contact_id || (route.filter ?? 'all') !== 'all'
  const only = (more) => go({ at: 'list', kind, currency: route.currency, ...more }, { replace: !!route.id })
  const show = (id) => go({ ...route, id, pay: undefined }, { replace: !!route.id })
  const close = () => go({ ...route, id: undefined, pay: undefined }, { replace: true })

  /** Reads as many rows as are shown and gives what draws them, unless they were asked for again meanwhile. */
  async function readRows() {
    const mine = ++turn, pages = rows ? Math.max(1, Math.ceil(rows.length / PAGE)) : 1
    const got = await Promise.all(Array.from({ length: pages }, (_, i) => call('docs.list', { ...query(), offset: i * PAGE })))
    return () => {
      if (mine !== turn) return
      rows = got.flatMap((g) => g.rows)
      ;({ total, strip } = got[0])
      wrong = null
      const ids = new Set(rows.map((r) => r.id))
      for (const id of picked) if (!ids.has(id)) picked.delete(id)
      draw()
      lookAfter()
    }
  }
  async function load(again = false) {
    if (!again) { rows = null; wrong = null; picked.clear(); draw() }
    try { (await readRows())() } catch (e) {
      if (rows) return sayError(e)
      wrong = e
      draw()
    }
  }
  async function more() {
    if (reading || !rows || rows.length >= total || scroller.scrollTop + scroller.clientHeight < scroller.scrollHeight - 900) return
    reading = true
    const mine = turn
    const got = await attempt(() => call('docs.list', { ...query(), offset: rows.length }))
    reading = false
    if (!got || mine !== turn || !got.rows.length) return
    rows.push(...got.rows)
    holder.append(...got.rows.map(mode === 'wide' ? wideRow : laneRow))
    drawHead()
  }

  const title = () => t(route.when ? `list.when.${route.when}` : `filter.${kind}.${route.filter ?? 'all'}`)
  const titleButton = (size) => h('button', { type: 'button', id: 'title', 'aria-haspopup': 'menu', onclick: (e) => menu(e.currentTarget, FILTERS[kind].map((f) => ({ label: t(`filter.${kind}.${f}`), on: !route.when && f === (route.filter ?? 'all'), act: `filter-${f}`, run: () => only({ filter: f, q: route.q, contact_id: route.contact_id, id: route.id }) }))) }, title(), svg('down', size))
  const moreButton = (cls) => icoBtn('more', t('act.more'), (e) => {
    const at = e.currentTarget
    menu(at, [
      { label: t('do.sort'), icon: 'down', act: 'sort', run: () => menu(at, SORTS[kind].map((c) => ({ label: colName(kind, c), on: SORT[kind].sort === c, act: `sort-${c}`, run: () => sortBy(c) })), { right: true }) },
      null, ...exportItems(kind, query), null,
      kind === 'invoice' && { label: t('bank.title'), icon: 'bank', act: 'bank', run: () => go({ at: 'bank' }) },
      { label: t('list.numbers'), icon: 'gear', act: 'numbers', run: () => go({ at: 'setup', tab: 'number' }) }].filter((x) => x !== false), { right: true })
  }, { id: 'more', class: cls, 'aria-haspopup': 'menu' })
  function sortBy(c) {
    SORT[kind] = { sort: c, dir: SORT[kind].sort === c ? (SORT[kind].dir === 'asc' ? 'desc' : 'asc') : ['contact', 'number', 'ref', 'state', 'due'].includes(c) ? 'asc' : 'desc' }
    load(true).then(() => { scroller.scrollTop = 0 })
  }
  const chips = () => {
    const chip = (text, without) => h('span', { class: 'chip' }, h('span', { class: 'cut' }, text), icoBtn('x', t('list.clear_filter'), () => go({ ...route, ...without }, { replace: true }), { class: 'icon' }))
    return h('div', { class: 'chips' }, route.q && chip(t('list.found', { q: route.q, n: total }), { q: undefined }),
      route.contact_id && chip(contactName(route.contact_id), { contact_id: undefined }), route.when && chip(title(), { when: undefined }))
  }

  // Several at once.
  const chosen = () => rows.filter((r) => picked.has(r.id))
  const clearPicks = () => { picked.clear(); draw() }
  function pickAll(on = picked.size < Math.min(rows.length, MOST)) {
    picked.clear()
    if (on) for (const r of rows.slice(0, MOST)) picked.add(r.id)
    if (on && rows.length > MOST) say(t('list.most', { n: MOST }))
    draw()
  }
  const many = {
    sent: async () => { const ids = [...picked]; if (await confirmAsk(t('list.ask_sent', { n: ids.length }), t('list.ask_sent_body'), t('do.mark_sent'))) { picked.clear(); await markDocs(ids, 'sent') } },
    pdf: () => savePdf({ ids: [...picked], each: false }), each: () => savePdf({ ids: [...picked], each: true }), print: () => printPaper({ ids: [...picked], each: false }),
    delete: () => deleteDocs(chosen(), () => { if (picked.has(route.id)) return close() }),
  }
  const manyItems = () => [['sent', 'do.mark_sent', 'check'], ['pdf', 'list.pdf_one', 'pdf'], ['each', 'list.pdf_each', 'copy'], ['print', 'do.print', 'print'], null, ['delete', 'do.delete', 'trash']].map((x) => x && { label: t(x[1]), icon: x[2], act: `picked-${x[0]}`, danger: x[0] === 'delete', run: many[x[0]] })

  function drawHead() {
    const n = picked.size
    if (mode === 'lane') {
      return headSlot.replaceChildren(n ? h('div', { class: 'hd' }, h('h2', {}, t('list.picked', { n })), h('span', { class: 'gap' }), icoBtn('more', t('act.more'), (e) => menu(e.currentTarget, manyItems(), { right: true }), { id: 'picked-more' }), icoBtn('x', t('list.unpick'), clearPicks))
        : h('div', { class: 'hd' }, h('h2', {}, titleButton(14)), h('span', { class: 'gap' }), icoBtn('plus', t(`new.${kind}`), NEW[kind], { id: 'new', class: 'icon fill' }), moreButton('icon')), chips())
    }
    scroller.classList.toggle('picking', n > 0)
    headSlot.replaceChildren(...(n ? [h('div', { class: 'picks' }, manyItems().filter(Boolean).map((x) => btn([svg(x.icon, 14), x.label], x.run, x.danger ? 'red' : '', { 'data-act': x.act })), h('b', { role: 'status' }, t('list.picked', { n })), h('span', { class: 'gap' }), icoBtn('x', t('list.unpick'), clearPicks))]
      : [h('div', { class: 'head' }, h('h1', {}, titleButton(17)), h('span', { class: 'gap' }), btn([svg('plus', 15), t(`new.${kind}`)], NEW[kind], 'pri', { id: 'new' }), moreButton('icon box')), chips()]))
  }
  function stripBox() {
    if (!strip) return null
    const part = (label, value, on, run, cls = '') => h('button', { type: 'button', class: on ? 'on' : '', 'aria-pressed': String(!!on), onclick: () => only(on ? {} : run) }, h('small', {}, label), h('b', { class: cls }, value))
    const dot = () => h('i', { class: 'dot' })
    return h('div', { class: 'strip num' }, h('span', { class: 'orb' }, svg('arrow', 20)),
      part(t('home.total'), money(strip.total, strip.currency), route.filter === 'unpaid', { filter: 'unpaid' }), strip.currencies.length > 1 && select(strip.currency, strip.currencies.map((c) => [c, c]), (c) => go({ ...route, currency: c }, { replace: true }), { 'aria-label': t('home.currency') }), dot(),
      part(t('state.due_today'), num(strip.today, strip.currency), route.when === 'today', { when: 'today' }, cents(strip.today) ? 'amber' : ''), dot(),
      part(t('list.soon30'), num(strip.soon30, strip.currency), route.when === 'soon30', { when: 'soon30' }), dot(),
      part(t('list.overdue'), num(strip.overdue, strip.currency), route.filter === 'overdue', { filter: 'overdue' }, cents(strip.overdue) ? 'late' : ''), dot(),
      h('div', {}, h('small', {}, t('list.average')), h('b', {}, strip.average_days == null ? '-' : t('list.average_days', { n: strip.average_days }))))
  }

  const tick = (r) => h('input', { type: 'checkbox', checked: picked.has(r.id), 'aria-label': t('list.pick', { number: r.number }) })
  const signs = (r) => [r.expect && h('span', { class: 'ico', title: `${t('detail.expect_line', { date: dayShort(r.expect.date) })} ${r.expect.note}` }, svg('day', 14)), r.files > 0 && h('span', { class: 'ico', title: t('list.has_files', { n: r.files }) }, svg('clip', 14))]
  const state = (r) => [stateTag(r), r.state === 'paid' && cents(r.writeoff) > 0 && h('span', { class: 'tag plain' }, t('state.part_off'))]
  const invoice = kind === 'invoice'
  const wideRow = (r) => h('tr', { 'data-doc': r.id, 'data-id': r.id, class: picked.has(r.id) ? 'on' : '' }, h('td', { class: 'tick' }, tick(r)),
    h('td', { class: 'hide7 day' }, dayShort(r.date)), h('td', { title: r.number }, h('div', { class: 'no' }, link(h('span', { class: 'cut' }, r.number), () => {}), sampleTag(r))), h('td', { class: 'hide10' }, r.ref && h('span', { class: 'cut', title: r.ref }, r.ref)),
    h('td', { class: 'wide', title: r.contact }, h('span', { class: 'cut' }, r.contact)), h('td', {}, state(r)),
    invoice && h('td', { class: 'day' }, dayShort(r.due), signs(r)), h('td', { class: 'r' }, cell(r.total, r.currency), !invoice && signs(r)),
    invoice && h('td', { class: 'r' }, r.balance === '' ? h('span', { class: 'dim' }, '-') : cents(r.balance) ? h('b', {}, cell(r.balance, r.currency)) : h('span', { class: 'dim' }, cell(r.balance, r.currency))))
  const laneRow = (r) => h('div', { role: 'listitem', class: 'it num' + (r.id === route.id ? ' on' : ''), 'data-doc': r.id, 'data-id': r.id }, tick(r),
    h('button', { class: 'who', type: 'button', title: r.contact, 'aria-current': r.id === route.id ? 'true' : null }, h('span', { class: 'cut' }, r.contact)), h('b', {}, cell(r.total, r.currency)),
    h('p', { class: 'pair' }, h('span', { class: 'cut' }, r.number), h('span', {}, dayShort(r.date))), h('div', { class: 'last' }, state(r), signs(r)))
  const onRow = (e) => {
    const row = e.target.closest('[data-doc]')
    if (!row) return
    const id = Number(row.dataset.doc)
    if (!e.target.matches('input')) return e.target.closest('.tick') ? null : show(id)
    const before = picked.size
    if (e.target.checked && before >= MOST) { e.target.checked = false; return say(t('list.most', { n: MOST })) }
    picked[e.target.checked ? 'add' : 'delete'](id)
    if (mode === 'wide') row.classList.toggle('on', e.target.checked)
    const all = root.querySelector('#pick-all')
    if (all) all.checked = picked.size > 0 && picked.size >= Math.min(rows.length, MOST)
    if (!before !== !picked.size || picked.size) drawHead()
  }
  const nothing = () => (filtered()
    ? h('div', { class: 'empty' }, h('p', {}, t('list.none')), h('div', {}, btn(t('act.all'), () => only({}))))
    : h('div', { class: 'empty' }, h('p', {}, t(`list.empty_${kind}`)), h('div', {}, btn([svg('plus', 14), t(`new.${kind}`)], NEW[kind]), btn([svg('spark', 14), t('new.read')], NEW.read))))

  function draw() {
    const was = mode, kept = scroller?.scrollTop ?? 0
    mode = route.id ? 'lane' : 'wide'
    const inside = wrong ? failed(wrong, () => load()) : !rows ? grayLines(9) : !rows.length ? nothing() : null
    if (mode === 'wide') {
      holder = h('tbody', { onclick: onRow }, !inside && rows.map(wideRow))
      const head = (c, cls = '') => h('th', { class: cls + (['total', 'balance'].includes(c) ? ' r' : ''), 'aria-sort': SORT[kind].sort === c ? (SORT[kind].dir === 'asc' ? 'ascending' : 'descending') : null }, h('button', { type: 'button', 'data-sort': c, onclick: () => sortBy(c) }, colName(kind, c), SORT[kind].sort === c && svg(SORT[kind].dir === 'asc' ? 'up' : 'down', 12)))
      scroller = h('div', { class: 'body', onscroll: more }, headSlot, invoice && !filtered() && care, stripBox(),
        inside ?? h('table', { class: 'grid num' }, h('thead', {}, h('tr', {}, h('th', { class: 'tick' }, h('input', { type: 'checkbox', id: 'pick-all', 'aria-label': t('list.pick_all'), checked: picked.size > 0 && picked.size >= Math.min(rows.length, MOST), onchange: (e) => pickAll(e.target.checked) })),
          head('date', 'hide7'), head('number'), head('ref', 'hide10'), head('contact', 'wide'), head('state'), invoice && head('due'), head('total'), invoice && head('balance'))), holder))
      root.replaceChildren(scroller)
    } else {
      holder = h('div', { role: 'list', onclick: onRow }, inside ?? rows.map(laneRow))
      scroller = h('div', { class: 'rows', onscroll: more }, holder)
      root.replaceChildren(h('div', { class: 'split' }, h('div', { class: 'lane' }, headSlot, scroller), det))
    }
    drawHead()
    if (was !== mode && rows) lookAfter()
    if (was === mode) scroller.scrollTop = kept
    else if (mode === 'lane') reveal()
  }
  const lookAfter = () => { if (invoice && mode === 'wide' && !filtered()) drawCare(care, true) }
  const reveal = () => holder.querySelector('.on')?.scrollIntoView({ block: 'nearest' })

  /** Reads the document and gives what draws it, unless another one was asked for meanwhile. */
  async function readDoc(again = false) {
    const mine = ++docTurn, id = route.id
    const slow = setTimeout(() => { if (!again) det.replaceChildren(grayLines(8)) }, 250)
    try {
      const [got, paper] = await Promise.all([call('doc.get', { id }), call('doc.paper', { id })])
      const money = route.pay && paying?.id === id ? await call('payment.new', { doc_id: id }) : null
      return () => { if (mine === docTurn) paintDoc(got, paper, money, again) }
    } catch (e) { return () => { if (mine === docTurn) failDoc(e) } } finally { clearTimeout(slow) }
  }
  const drawDoc = async () => (await readDoc())()
  function failDoc(e) {
    const gone = String(e?.message).includes('error.gone')
    if (doc?.id === route.id && !gone) return sayError(e)
    // A payment that was being written has nowhere to go any more.
    if (gone) leaveGuard = null
    doc = panel = paying = null
    det.replaceChildren(h('div', { class: 'fail' }, h('p', {}, errorText(e)), btn(t(gone ? 'nav.back' : 'act.retry'), gone ? close : drawDoc, 'pri')))
  }
  function paintDoc(got, paper, money, again) {
    if (got.kind !== kind) return go({ at: 'list', kind: got.kind, id: got.id }, { replace: true })
    const kept = again ? det.querySelector('.scroll')?.scrollTop ?? 0 : 0
    doc = got
    if (route.pay) {
      if (money && paying?.id === got.id) return paying.pane?.update(money)
      const mine = paying = { id: got.id, pane: null }
      return payPane(det, doc, () => go({ ...route, pay: undefined }, { replace: true })).then((pane) => { mine.pane = pane })
    }
    const had = panel, at = document.activeElement
    panel = null
    const scroll = h('div', { class: 'scroll' }, nextBox(doc), docLines(doc), paperView(paper.pages, paper.logo, { state: paper.state, days: paper.days, kind: doc.kind }))
    det.replaceChildren(h('div', { class: 'hd' }, icoBtn('left', t('nav.back'), close, { class: 'icon only-narrow', id: 'back' }), h('h1', {}, doc.number, ' ', sampleTag(doc)), h('span', { class: 'gap' }),
      btn([svg('note', 15), t('do.history')], togglePanel, 'bare', { id: 'history' }), icoBtn('x', t('act.close'), close, { id: 'close' })), toolRow(doc), scroll)
    scroll.scrollTop = kept
    if (had && again) { panel = had; det.append(panel); panel.style.animation = 'none'; panel.read(); if (panel.contains(at)) at.focus() } else if (had) togglePanel()
  }
  function togglePanel() {
    if (panel) { panel.remove(); panel = null; return byId('history')?.focus() }
    panel = historyPanel(doc, togglePanel)
    det.append(panel)
    panel.querySelector('textarea').focus()
  }

  root.move = (next) => {
    if (next.at !== 'list' || next.kind !== kind) return false
    const before = route
    route = next
    const same = ['filter', 'q', 'when', 'contact_id', 'currency'].every((k) => (before[k] ?? '') === (next[k] ?? ''))
    if (!next.pay || next.id !== before.id) paying = null
    if (!next.id) { doc = panel = null; docTurn++; det.replaceChildren() }
    if (!same) load()
    else if (!before.id !== !next.id) draw()
    else if (before.id !== next.id) {
      for (const el of holder.querySelectorAll('.on')) el.classList.remove('on')
      holder.querySelector(`[data-doc="${next.id}"]`)?.classList.add('on')
      reveal()
    }
    if (next.id && (before.id !== next.id || before.pay !== next.pay)) drawDoc()
    return true
  }
  root.refresh = async () => {
    const draws = await Promise.all([readRows(), route.id && readDoc(true)])
    return () => { for (const show of draws) if (show) show() }
  }
  root.all = () => rows?.length && pickAll()
  root.esc = () => {
    if (panel) togglePanel()
    else if (route.pay) go({ ...route, pay: undefined }, { replace: true })
    else if (picked.size) clearPicks()
    else if (route.id) close()
    else return false
    return true
  }
  root.act = (name) => { if (doc && !route.pay && (doc.actions.includes(name) || (['print', 'pdf_save'].includes(name) && doc.actions.includes('pdf')))) ACTS[name](doc) }
  root.key = (e) => {
    if (!route.id || route.pay || !rows?.length || !['ArrowDown', 'ArrowUp'].includes(e.key)) return false
    const at = rows.findIndex((r) => r.id === route.id)
    const next = rows[at < 0 ? 0 : at + (e.key === 'ArrowDown' ? 1 : -1)]
    if (next) show(next.id)
    return true
  }
  load()
  if (route.id) return drawDoc()
}
const contactName = (id) => { const c = S.contacts.find((x) => x.id === id); return c ? c.company || c.name : '' }

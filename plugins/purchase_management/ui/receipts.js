// What is to come, what came and what went back. The first lines are shared with the bills: lists that read on, and changes that
// must not overtake a field that is still being saved.
const LIST_PART = 50
/** The first pages of a list, as one answer. */
async function readPages(method, args, pages) {
  const got = await Promise.all(Array.from({ length: pages }, (_, i) => call(method, { ...args, offset: i * LIST_PART, limit: LIST_PART })))
  return { ...got[0], rows: got.flatMap((g) => g.rows) }
}
/** Reads on when the end of the list comes into view. */
function readOn(filter, shown, n) {
  if (shown >= n || shown < filter.pages * LIST_PART) return null
  const more = btn(t('more'), () => { filter.pages++; reload() }, 'small quiet')
  new IntersectionObserver(([e], me) => { if (e.isIntersecting) { me.disconnect(); more.click() } }).observe(more)
  return h('p', { class: 'read-on' }, more)
}
/** Looks while the person types and draws only the box of the list: a field drawn anew would break a Korean character in the making. */
function searchField(id, label, filter, box, list) {
  const at = U.at
  let timer, mine = 0
  const look = async () => {
    if (U.at !== at) return
    const now = ++mine
    try {
      const value = await screenAt(at)[0].read()
      if (now !== mine || U.at !== at || U.data?.at !== at) return
      U.data = { ...U.data, value }
      put(box, list(value))
    } catch (e) { if (U.at === at) sayError(e) }
  }
  return h('label', { class: 'search' }, svg('search'), h('input', {
    id, type: 'text', autocomplete: 'off', placeholder: label, 'aria-label': label, value: filter.q,
    oninput: (e) => { if (filter.q === e.target.value) return; Object.assign(filter, { q: e.target.value, pages: 1 }); clearTimeout(timer); timer = setTimeout(look, 200) },
  }))
}

const SAVING = new Set()
const REVS = new Map()
const revKey = (doc, id) => `${doc}:${id}`
/** `saver` for a field of a receipt or a bill, which the big buttons wait for. */
function docSaver(doc, x, method, id, field, value, more) {
  REVS.set(revKey(doc, x.id), x.rev)
  const at = saver(method, id, field, value, more)
  return { ...at, async save(now, force, was) {
    const work = at.save(now, force, was)
    SAVING.add(work)
    try {
      const answer = await work
      if (answer?.[doc]) REVS.set(revKey(doc, x.id), answer[doc].rev)
      return answer
    } finally { SAVING.delete(work) }
  } }
}
/** The version the person has seen, with their own last field in it. Null when that field could not be saved: its reason is under it. */
async function seenRev(doc, x) {
  await Promise.allSettled([...SAVING])
  await new Promise((r) => setTimeout(r))
  return U.notes.size ? null : REVS.get(revKey(doc, x.id)) ?? x.rev
}
/** Enter goes to the same field of the next line. */
function downOnEnter(field, mark) {
  field.dataset[mark] = ''
  field.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || e.isComposing) return
    const all = [...document.querySelectorAll(`[data-${mark}]`)], next = all[all.indexOf(field) + 1]
    if (next) { e.preventDefault(); next.focus(); next.select() }
  })
  return field
}
/** `12월 20일 · 11일 지남` */
const dueWords = (d, late) => (late ? `${fmt.day(d)} · ${t('day.late', { n: -daysTo(d) })}` : fmt.near(d))
const goods = (r) => [r.first, r.items > 1 && t('more_n', { n: r.items - 1 })].filter(Boolean).join(' ')

// ---------- the list ----------
const RECEIPTS = { show: 'open', q: '', pages: 1 }
const receiptPill = (r) => r.late ? pill('late', t('received.late')) : pill({ open: 'go', done: 'done', cancelled: 'none' }[r.state], t(r.kind === 'return' && r.state === 'done' ? 'receipts.returned' : `receipt_state.${r.state}`))

function receiptsList(d) {
  if (!d.n) {
    if (RECEIPTS.q) return emptyState(t('nothing_found'), '', [btn(t('receipts.clear_search'), () => { RECEIPTS.q = ''; reload() })])
    if (RECEIPTS.show === 'open') return emptyState(t('receipts.empty_open'), t('receipts.empty_open_body'), [btn(t('receipts.to_orders'), () => go('orders'), 'fill'), S.empty && btn(t('sample.load'), (e) => loadSample(e.currentTarget), '', { id: 'load-sample' })], truck())
    return emptyState(t(`receipts.empty_${RECEIPTS.show}`), t(`receipts.empty_${RECEIPTS.show}_body`))
  }
  const done = RECEIPTS.show !== 'open'
  const day = (r) => (done ? fmt.near(r.done_day) : dueWords(r.due, r.late))
  const open = (r) => () => go(`receipts/${r.id}`)
  const parts = done ? [[null, d.rows]] : d.groups.map((g) => [g, d.rows.filter((r) => r.group === g.key)]).filter(([, rows]) => rows.length)
  const title = (g) => [t(`receipts.group_${g.key}`), ' ', h('span', { class: 'hint' }, comma(g.n))]
  if (narrow()) return [parts.map(([g, rows]) => [g && h('h3', { class: 'part' }, title(g)), h('div', { class: 'board' }, rows.map((r) => h('button', { class: 'item', type: 'button', 'data-id': r.id, onclick: open(r) },
    h('span', {}, h('b', { class: 'clip' }, r.vendor), h('span', { class: r.late ? 'bad' : '' }, day(r))),
    h('span', {}, h('span', { class: 'hint clip' }, `${r.number} · ${goods(r)}`), receiptPill(r)))))]), readOn(RECEIPTS, d.rows.length, d.n)]
  return [h('div', { class: 'box' }, h('table', { class: 'tbl' },
    h('thead', {}, h('tr', {}, ['fields.number', 'fields.vendor', 'order_state.order', done ? 'fields.done_day' : 'fields.arrival', 'fields.item_id', 'fields.state'].map((k) => h('th', {}, t(k))))),
    h('tbody', {}, parts.map(([g, rows]) => [g && h('tr', { class: 'group' }, h('td', { colspan: 6 }, title(g))), rows.map((r) => h('tr', { class: 'opens', 'data-id': r.id, onclick: open(r) },
      h('td', {}, h('button', { class: 'open', type: 'button', onclick: (e) => { e.stopPropagation(); open(r)() } }, r.number)), h('td', { class: 'name' }, h('span', { class: 'two' }, r.vendor)), h('td', {}, r.order),
      h('td', { class: r.late ? 'bad' : '' }, day(r)), h('td', { class: 'name' }, h('span', { class: 'two' }, goods(r))), h('td', {}, receiptPill(r), ' ', sampleMark(r))))])))), readOn(RECEIPTS, d.rows.length, d.n)]
}
SCREENS.receipts = {
  read: () => readPages('receipts.list', { show: RECEIPTS.show, q: RECEIPTS.q }, RECEIPTS.pages),
  draw: (d) => [
    h('div', { class: 'bar' }, seg([['open', t('receipts.show_open')], ['done', t('receipts.show_done')], ['returns', t('receipts.show_returns')]], RECEIPTS.show, (v) => { Object.assign(RECEIPTS, { show: v, pages: 1 }); reload() }, t('tabs.receipts')),
      searchField('receipts-search', t('receipts.search'), RECEIPTS, 'receipts-list', receiptsList), h('span', { class: 'gap' }), btn(t('receipts.read'), () => openRead({ kind: 'delivery' }))),
    h('div', { id: 'receipts-list' }, receiptsList(d)),
  ],
}

// ---------- one receipt ----------
async function completeReceipt(r, rest, button) {
  await run(async () => {
    const rev = await seenRev('receipt', r)
    if (rev == null) return
    const answer = await call(rest === 'close' ? 'receipts.close' : 'receipts.complete', { id: r.id, rev, day: r.done_day || S.today, ...(rest ? { rest } : {}) })
    if (answer.short) return shortDialog(r, answer.short)
    closeOver?.()
    say(answer.next ? t('receipts.done_next', { number: r.number, next: answer.next.number }) : t(rest === 'close' ? 'receipts.done_closed' : 'receipts.done', { number: r.number }), { undo: answer.undo, ms: 10000 })
  }, button)
}
function shortDialog(r, lines) {
  const only = lines.length === 1 && lines[0]
  dialog({
    title: only ? t('receipts.short_one', { left: fmt.many(only.left, only.unit) }) : t('receipts.short_n', { n: lines.length }),
    body: h('table', { class: 'lines' }, h('tbody', {}, lines.map((l) => h('tr', {}, h('td', {}, h('span', { class: 'two' }, l.name)), h('td', { class: 'num' }, t('receipts.short_got', { due: fmt.qty(l.due_qty), qty: fmt.many(l.qty, l.unit) })), h('td', { class: 'num' }, h('b', {}, t('receipts.short_left', { left: fmt.many(l.left, l.unit) }))))))),
    foot: [btn(t('receipts.later'), (e) => completeReceipt(r, 'later', e.currentTarget), 'fill', { id: 'rest-later' }), btn(t('receipts.close_rest'), (e) => completeReceipt(r, 'close', e.currentTarget), 'danger', { id: 'rest-close' }), h('span', { class: 'gap' }),
      btn(t('receipts.keep_editing'), () => closeOver?.(), 'quiet', { id: 'rest-back' })],
    onclose: () => byId('receipt-done')?.focus(),
  })
}
function returnDialog(r) {
  const lines = r.lines.filter((l) => l.returnable > 0)
  const why = h('p', { class: 'why', role: 'alert' })
  const fields = lines.map((l) => h('input', { class: 'num', type: 'text', inputmode: 'decimal', value: '0', autocomplete: 'off', 'aria-label': t('receipts.return_qty_of', { name: l.name }), 'data-return': l.id, onfocus: (e) => e.target.select() }))
  const reason = h('input', { type: 'text', maxlength: 300, id: 'return-reason', placeholder: t('receipts.reason_hint') })
  const day = h('input', { type: 'date', value: S.today, id: 'return-day' })
  const again = h('input', { type: 'radio', name: 'again', value: '1' })
  const send = (e) => {
    const got = fields.map((f) => KINDS.qty.read(f.value) ?? 0)
    const wrong = got.findIndex((q, i) => Number.isNaN(q) || q < 0 || q > lines[i].returnable)
    fields.forEach((f, i) => (i === wrong ? f.setAttribute('aria-invalid', 'true') : f.removeAttribute('aria-invalid')))
    if (wrong >= 0) { why.textContent = t('receipts.return_most', { name: lines[wrong].name, most: fmt.many(lines[wrong].returnable, lines[wrong].unit) }); return fields[wrong].focus() }
    if (!got.some(Boolean)) { why.textContent = t('receipts.return_none'); return fields[0].focus() }
    run(async () => {
      const { receipt, next } = await call('receipts.return', { id: r.id, rev: r.rev, lines: lines.map((l, i) => ({ order_line_id: l.order_line_id, qty: got[i] })).filter((l) => l.qty), reason: reason.value.trim(), again: again.checked, day: day.value || S.today })
      closeOver?.()
      say(next ? t('receipts.return_again_done', { number: receipt.number, next: next.number }) : t('receipts.return_done', { number: receipt.number }))
      go(`receipts/${receipt.id}`)
    }, e.currentTarget)
  }
  dialog({
    title: t('receipts.return_title', { number: r.number }), asks: () => reason.value.trim() !== '' || fields.some((f) => KINDS.qty.read(f.value)),
    body: [h('table', { class: 'lines' }, h('thead', {}, h('tr', {}, h('th', {}, t('fields.item_id')), h('th', { class: 'num' }, t('receipts.returnable')), h('th', { class: 'num' }, t('receipts.return_qty')))),
      h('tbody', {}, lines.map((l, i) => h('tr', { 'data-id': l.id }, h('td', {}, h('span', { class: 'two' }, l.name)), h('td', { class: 'num' }, fmt.many(l.returnable, l.unit)), h('td', { class: 'num', style: 'width:110px' }, fields[i]))))),
    h('div', { class: 'cols' }, labelled(t('receipts.reason'), reason), labelled(t('receipts.return_day'), day)),
    h('div', { role: 'radiogroup', 'aria-label': t('receipts.after_return'), class: 'choices' }, h('label', { class: 'pair' }, h('input', { type: 'radio', name: 'again', value: '', checked: true }), t('receipts.return_less')), h('label', { class: 'pair' }, again, t('receipts.return_again'))), why],
    foot: [btn(t('receipts.return_do'), send, 'fill', { id: 'dialog-ok' }), h('span', { class: 'gap' }), btn(t('cancel'), () => byId('dialog-close').click(), 'quiet')],
    onclose: () => byId('receipt-return')?.focus(),
  })
}

SCREENS['receipts.one'] = {
  read: async (id) => (await call('receipts.get', { id })).receipt,
  draw(r) {
    const open = r.state === 'open', back = r.kind === 'return'
    const allZero = open && r.lines.every((l) => !l.qty)
    const day = docSaver('receipt', r, 'receipts.set', r.id, 'done_day', r.done_day), due = docSaver('receipt', r, 'receipts.set', r.id, 'due', r.due)
    const toBill = r.state === 'done' && !back && r.billed_state === 'waiting'
    const docs = (list) => list.map((x, i) => [i > 0 && ', ', link(x.number, () => go(`receipts/${x.id}`))])
    const fillAll = (value) => (e) => run(async () => { if (await seenRev('receipt', r) != null) await call('receipts.set', { id: r.id, field: 'all', value }) }, e.currentTarget)
    const makeBill = (e) => run(async () => {
      const { bills } = await call('bills.from_orders', { ids: [r.order_id] })
      go(`bills/${bills[0].id}`)
      say(t('bills.made'))
    }, e.currentTarget)
    const cells = r.lines.map((l) => {
      const at = docSaver('receipt', r, 'receipts.line', l.id, 'qty', l.qty), off = l.qty - l.due_qty
      return {
        l, field: open && downOnEnter(cell(at, 'qty', t('receipts.qty_of', { name: l.name }), { class: 'num big', onfocus: (e) => e.target.select() }), 'qty'), note: open && noteOf(at, 'qty'),
        marks: [open && off < 0 && h('span', { class: 'hint warn' }, t('receipts.less', { n: fmt.qty(-off) })), open && off > 0 && h('span', { class: 'hint warn' }, t('receipts.more', { n: fmt.qty(off) })), open && l.read && pill('read', t('read.mark'))],
        name: [h('span', { class: 'two' }, l.name), l.code && h('span', { class: 'hint' }, l.code)],
      }
    })
    const got = back ? 'receipts.sent_back' : open ? 'receipts.now' : 'fields.received'
    const amount = (c) => c.field ? h('span', { class: 'pair end' }, c.marks, c.field, h('span', { class: 'unit' }, c.l.unit)) : h('b', {}, fmt.many(c.l.qty, c.l.unit))
    return [
      h('div', { class: 'bar' }, btn([svg('left'), t('tabs.receipts')], () => go('receipts'), 'quiet small', { id: 'back' }),
        open && [btn(t('receipts.complete'), (e) => completeReceipt(r, null, e.currentTarget), 'fill', { id: 'receipt-done' }), btn(t('receipts.read'), () => openRead({ kind: 'delivery', target: r.id }), '', { id: 'receipt-read' }),
          allZero ? btn(t('receipts.fill_due'), fillAll('due'), 'quiet', { id: 'receipt-due' }) : btn(t('receipts.zero'), fillAll('zero'), 'quiet', { id: 'receipt-zero' })],
        toBill && btn(t('receipts.make_bill'), makeBill, 'fill', { id: 'make-bill' }), r.can_return && btn(t('receipts.return'), () => returnDialog(r), '', { id: 'receipt-return' }),
        !back && r.state !== 'cancelled' && stepsBar([[t('order_state.order'), 'past'], [t('tabs.receipts'), open ? 'now' : 'past'], [t('tabs.bills'), open ? '' : r.billed_state === 'all' ? 'past' : 'now']])),
      h('div', { class: 'doc' }, h('section', { class: 'paper' },
        h('div', { class: 'title' }, back && h('span', { class: 'kind' }, t('receipts.return')), h('h1', {}, r.number), h('span', { class: 'gap' }), sampleMark(r), receiptPill({ ...r, late: open && r.due < S.today })),
        h('div', { class: 'kvs' }, kv(t('fields.vendor'), link(r.vendor, () => openVendor(r.vendor_id))), kv(t('order_state.order'), link(r.order, () => go(`orders/${r.order_id}`))),
          open ? kv(t('fields.done_day'), cell(day, 'day', t('fields.done_day'), { value: r.done_day || S.today }), noteOf(day, 'day', fmt.day)) : r.done_day && kv(t(back ? 'receipts.return_day' : 'fields.done_day'), fmt.day(r.done_day)),
          open ? kv(t('fields.arrival'), cell(due, 'day', t('fields.arrival')), noteOf(due, 'day', fmt.day)) : !back && r.due && kv(t('fields.arrival'), fmt.day(r.due)),
          r.from && kv(t(back ? 'receipts.returned_from' : 'receipts.before'), link(r.from.number, () => go(`receipts/${r.from.id}`))), r.next.length > 0 && kv(t('receipts.after'), h('span', {}, docs(r.next))),
          r.reason && kv(t('receipts.reason'), r.reason), r.closed && kv(t('receipts.rest'), t('receipts.rest_closed')), back && kv(t('receipts.after_return'), t(r.again ? 'receipts.return_again' : 'receipts.return_less'))),
        narrow() ? h('div', { class: 'board' }, cells.map((c) => h('div', { class: 'item still', 'data-id': c.l.id }, h('span', {}, h('span', {}, c.name)), h('span', { class: 'hint' }, `${t('receipts.ordered')} ${fmt.many(c.l.ordered, c.l.unit)} · ${t('receipts.already')} ${fmt.qty(c.l.before)}`), h('span', {}, h('span', { class: 'hint' }, t(got)), amount(c)), c.note)))
          : h('table', { class: 'lines' }, h('thead', {}, h('tr', {}, h('th', {}, t('fields.item_id')), h('th', { class: 'num' }, t('receipts.ordered')), !back && h('th', { class: 'num' }, t('receipts.already')), h('th', { class: 'num' }, t(got)))),
            h('tbody', {}, cells.map((c) => h('tr', { 'data-id': c.l.id }, h('td', {}, c.name), h('td', { class: 'num' }, fmt.many(c.l.ordered, c.l.unit)), !back && h('td', { class: 'num' }, fmt.qty(c.l.before)), h('td', { class: 'num' }, amount(c), c.note))))),
        allZero && h('p', { class: 'hint', style: 'margin-top:12px' }, t('receipts.all_zero'))), logSide('receipt', r)),
    ]
  },
}

// Orders: what a supplier was asked to deliver, what it answered and how it goes on.
const ORDER_TEXTS = ['number', 'title', 'payment', 'contact', 'address', 'port', 'terms', 'terms_place', 'memo']
const ORDER_DAYS = ['date', 'due', 'eta', 'etd']

/** The window of an order. `d` is a saved one, `request` an approved request, `record` one that is over already. */
function orderWin(d = null, { request = null, record = false } = {}) {
  const from = d ?? { date: F.today, title: request?.title, address: F.prefs.address }
  const o = { ...Object.fromEntries(ORDER_TEXTS.map((k) => [k, from[k] ?? ''])), ...Object.fromEntries(ORDER_DAYS.map((k) => [k, from[k] ?? null])), lead_days: d?.lead_days ?? null, supplier_id: d?.supplier?.id ?? '', ship_id: d?.ship.id ?? request?.ship.id ?? U.ship ?? '', currency: d?.sum.currency ?? F.prefs.base, rate: d?.sum.rate ?? null,
    discount: d?.sum.discount ?? null, discount_pct: d?.sum.discount_pct ?? null, packing: d?.sum.packing ?? null, freight: d?.sum.freight ?? null, extras: (d?.sum.extras ?? []).map((x) => ({ ...x })), record_only: d?.record_only ?? record }
  const base = d?.sum.base ?? F.prefs.base
  let touched = false
  const total = h('span', { class: 'totals' }), wrong = h('p', { class: 'late', role: 'alert' })
  const sum = feed(() => call('totals', { fields: { currency: o.currency, discount: o.discount, discount_pct: o.discount_pct, packing: o.packing, freight: o.freight, extras: cleanExtras(o.extras) }, lines: lines.value().map((l) => ({ qty: l.qty, price: l.price, discount: l.discount, discount_pct: l.discount_pct, declined: '' })), base, rate: o.rate }), (x, e) => {
    total.classList.remove('old')
    wrong.textContent = e ? errText(e) : x.error ? errText(x.error) : ''
    if (e) return
    total.replaceChildren(...sumParts(x.sum).flat().filter(Boolean))
    lines.show(x.lines, o.currency)
  })
  const touch = () => { touched = true }
  const change = () => { touched = true; total.classList.add('old'); sum() }
  const text = (k, max = 120) => input(o[k], (v) => { o[k] = v; touch() }, { maxlength: max })
  const day = (k) => dateInput(o[k], (v) => { o[k] = v; if (k === 'due' && o.lead_days != null) { o.lead_days = null; lead.value = '' } touch() })
  const number = (k) => numInput(o[k], (v) => { o[k] = v; change() })
  const left = (l) => Math.max(0, Number(l.qty) - Number(l.ordered ?? 0))
  let ready = false
  const lines = lineEditor({ extra: 'order', lines: d?.lines ?? request?.lines.filter((l) => left(l) > 0).map((l) => ({ ...l, id: undefined, request_line_id: l.id, qty: left(l) })), ship: () => o.ship_id, onchange: () => { if (ready) change() } })
  ready = true
  const rate = h('div', { class: 'rateline' })
  const drawRate = () => rate.replaceChildren(...(o.currency === base ? [] : [field(t('orders.rate', { currency: o.currency, base }), numInput(o.rate, (v) => { o.rate = v; change() }))]))
  const money1 = currencyPick(o.currency, (v) => { o.currency = v; o.rate = null; drawRate(); change() })
  const lead = numInput(o.lead_days, (v) => { o.lead_days = asNumber(v); o.due = null; due.value = ''; touch() })
  const due = day('due')
  drawRate()
  const suppliers = F.suppliers.filter((s) => !s.hidden || s.id === o.supplier_id)
  const nodes = [o.record_only && h('p', { class: 'hint' }, t('orders.record_note')), h('div', { class: 'form' },
    field(t('item.ship'), pick(o.ship_id, [['', t('item.choose_ship')], ...F.ships.filter((s) => !s.hidden || s.id === o.ship_id).map((s) => [s.id, s.name])], (v) => { o.ship_id = v; touch() }, { disabled: !!request })),
    field(t('orders.supplier'), pick(o.supplier_id, [['', t('orders.choose_supplier')], ...suppliers.map((s) => [s.id, s.name])], (v) => { o.supplier_id = v; const s = F.suppliers.find((x) => x.id === Number(v)); if (s?.currency && !lines.value().some((l) => l.price != null)) { o.currency = money1.value = s.currency; o.rate = null; drawRate() } change() }, { 'data-first': true })),
    field(t('requests.title'), text('title', 200)), field(t('orders.date'), day('date')), field(t('orders.lead_days'), lead), field(t('orders.due'), due), field(t('item.payment'), text('payment', 200)), field(t('orders.contact'), text('contact', 60)), field(t('orders.address'), text('address', 300)),
    portFields(o, touch), d && field(t('item.doc_number'), text('number', 40))),
  lines.node, h('div', { class: 'bar' }, h('h2', {}, t('orders.money'))),
  h('div', { class: 'form' }, field(t('item.currency'), money1), rate, field(t('quotes.discount_all'), discountInput(o, change, { label: t('quotes.discount_all') })), field(t('item.freight'), number('freight')), field(t('item.packing'), number('packing'))),
  h('div', { class: 'bar' }, h('h3', {}, t('item.extras'))), extrasEditor(o, change), h('div', { class: 'form', style: 'margin-top:12px' }, field(t('item.memo'), h('textarea', { rows: 2, maxlength: 2000, oninput: (e) => { o.memo = e.target.value; touch() } }, o.memo), { wide: true })), wrong]
  const id = (v) => (v ? Number(v) : null)
  const args = () => ({ id: d?.id ?? null, ver: d?.ver ?? null, fields: { ...o, extras: cleanExtras(o.extras), ship_id: id(o.ship_id), supplier_id: id(o.supplier_id), request_id: d ? d.request?.id ?? null : request?.id ?? null, ...(!d && { number: undefined }) }, lines: lines.value() })
  const win = openWin({
    title: () => (d ? t('orders.edit') : o.record_only ? t('orders.record') : t('orders.new')), w: 960, dirty: () => touched, body: () => nodes,
    foot: () => [total, h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), doBtn(o.record_only ? t('orders.save_record') : t('orders.save'), () => store('orders.save', args, {
      look: () => win.close(true), done: async (x) => { await win.close(true); await go(`orders/${x.id}`); say(t('common.saved')) } }), 'main', { id: 'order-save' })],
  })
  sum()
}

/** The last look before an order is marked as sent. */
async function sendWin(d) {
  const x = await call('orders.send_check', { id: d.id }).catch(sayError)
  if (!x) return
  let on = F.today, others = true
  const win = openWin({
    title: () => t('orders.send_title', { number: d.number }), w: 480,
    body: () => [facts([[t('orders.supplier'), x.supplier.name], [t('orders.lines'), comma(Array.isArray(x.lines) ? x.lines.length : x.lines)], [t('item.total'), h('b', { class: 'num' }, money(x.sum.total, x.sum.currency))]]),
      x.odd.length > 0 && h('div', { class: 'waitnote' }, h('b', {}, t('orders.odd')), h('ul', {}, x.odd.map((k) => h('li', {}, says(k))))), papersNote(x.papers),
      h('div', { class: 'form', style: 'margin-top:12px' }, field(t('orders.sent_on'), dateInput(on, (v) => { on = v }))),
      x.others.length > 0 && h('label', { class: 'check', style: 'margin-top:10px' }, h('input', { type: 'checkbox', checked: others, onchange: (e) => { others = e.target.checked } }), h('span', {}, t('orders.decline_others'), h('span', { class: 'sub', style: 'display:block' }, x.others.map((k) => k.name).join(', '))))],
    foot: () => [h('span', { class: 'sub' }, t('orders.send_note')), h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), doBtn(t('orders.send'), async () => { if (await act(() => call('orders.send', { id: d.id, on, decline_others: others && x.others.length > 0 }))) win.close(true) }, 'main', { id: 'send-go', disabled: x.papers.block })],
  })
}

/** What the supplier answered. `r` is what was read from its text. */
function answerWin(d, r = null) {
  const g = r?.found ?? {}
  const o = { kind: g.kind ?? 'accept', on: g.on ?? F.today, reason: g.reason ?? '', note: g.note ?? '', due: g.due ?? (g.unsure?.includes('due') ? null : d.due), freight: null }
  let touched = !!r, dueTyped = g.due != null
  const touch = () => { touched = true }
  const lines = d.lines.map((l) => ({ id: l.id, no: l.no, name: l.name, number: l.number, qty: l.qty, price: l.price, unit: l.unit, ...Object.fromEntries(Object.entries(g.lines?.find((x) => x.id === l.id) ?? {}).filter(([k, v]) => v != null && k !== 'id')) }))
  // A quantity or a price the text does not have is written by the person, or the old one would stay without a word.
  for (const l of lines) for (const k of ['qty', 'price']) if (l.unsure?.includes(k)) l[k] = null
  const source = r?.text ? sourceBox(r.text, Object.values(g.evidence ?? {})[0]) : null
  const own = (k, label, control, opt) => { const f = unsureField(field(label, control, opt), g.unsure?.includes(k)); f.addEventListener('focusin', () => g.evidence?.[k] && source?.show(g.evidence[k])); return f }
  const table = h('div', { class: 'table edit' }, h('table', {}, h('thead', {}, h('tr', {}, [t('item.number'), t('item.name'), t('item.qty'), t('item.unit'), t('item.price')].map((x) => h('th', {}, x)))), h('tbody', {}, lines.map((l) => {
    const cell = (k, label, control) => h('td', { class: `w-${k}` }, unsureField(h('span', { class: 'cellfield' }, control(label)), ['qty', 'price'].includes(k) && l.unsure?.includes(k)), k === 'name' && l.match === 'check' && state(t('item.check'), 'wait'), String(d.lines.find((x) => x.id === l.id)[k] ?? '') !== String(l[k] ?? '') && h('span', { class: 'sub late' }, t('orders.was', { value: plain(d.lines.find((x) => x.id === l.id)[k]) })))
    return h('tr', { 'data-id': l.id, onfocusin: () => l.quote && source?.show(l.quote) }, cell('number', t('item.number'), (n) => input(l.number, (v) => { l.number = v; touch() }, { 'aria-label': n, maxlength: 80 })), cell('name', t('item.name'), (n) => input(l.name, (v) => { l.name = v; touch() }, { 'aria-label': n, maxlength: 512 })),
      cell('qty', t('item.qty'), (n) => numInput(l.qty, (v) => { l.qty = asNumber(v); touch() }, { 'aria-label': n })), cell('unit', t('item.unit'), () => unitInput(l.unit, (v) => { l.unit = v; touch() })), cell('price', t('item.price'), (n) => numInput(l.price, (v) => { l.price = v; touch() }, { 'aria-label': n })))
  }))))
  const day = (k, label) => own(k, label, dateInput(o[k], (v) => { o[k] = v; if (k === 'due') dueTyped = true; touch() }))
  const note = own('note', t('item.note'), h('textarea', { rows: 2, maxlength: 1000, oninput: (e) => { o.note = e.target.value; touch() } }, o.note), { wide: true })
  const on = day('on', t('orders.answered_on')), due = day('due', t('orders.new_due')), freight = field(t('orders.new_freight'), numInput(null, (v) => { o.freight = v; touch() }, { placeholder: written(d.sum.freight) }))
  const reason = own('reason', t('quotes.decline_reason'), pick(o.reason || 'no_stock', codes('decline', CODES.decline), (v) => { o.reason = v; touch() }))
  const win = openWin({
    title: () => t('orders.answer_title', { name: d.supplier.name }), tags: () => r && readTag(r.by), w: source ? 1080 : 720, flat: !!source, dirty: () => touched,
    body: () => {
      const nodes = [rulesNote(r?.by), segments(t('orders.answer_kind'), o.kind, ['accept', 'change', 'decline'].map((k) => [k, t(`orders.answer_${k}`)]), (k) => { o.kind = k; touch(); win.draw() }), unitList(),
        h('div', { class: 'form', style: 'margin:12px 0' }, on, o.kind === 'decline' ? reason : due, o.kind === 'change' && freight), o.kind === 'change' && table, h('div', { class: 'form', style: 'margin-top:12px' }, note)]
      return source ? h('div', { class: 'beside tall' }, source, h('div', { class: 'read' }, nodes)) : nodes
    },
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), doBtn(t('orders.save_answer'), async () => {
      const empty = o.kind === 'change' && lines.flatMap((l) => ['qty', 'price'].filter((k) => l[k] == null && d.lines.find((x) => x.id === l.id)[k] != null).map((k) => [l, k]))[0]
      if (empty) {
        say(t('bad.line', { no: empty[0].no, why: t('bad.empty', { field: t('item.' + empty[1]) }) }), { error: true, ms: 7000 })
        return table.querySelector(`[data-id="${empty[0].id}"] .w-${empty[1]} input`).focus()
      }
      // The due day may have been moved while this window was open: one that was not typed here stays as it is now.
      const ok = await act(async () => call('orders.answer', { id: d.id, kind: o.kind, on: o.on, reason: o.kind === 'decline' ? o.reason || 'no_stock' : '', note: o.note, due: dueTyped ? o.due : (await call('orders.get', { id: d.id })).due, lines: o.kind === 'change' ? lines.map(({ id, qty: n, price: p, unit, number, name }) => ({ id, qty: n, price: p, unit, number, name })) : [], freight: o.kind === 'change' ? o.freight : null }))
      if (ok) { await win.close(true); say(t('common.saved')) }
    }, 'main', { id: r ? 'read-save' : 'answer-save' })],
  })
}
/** One step of the way: asked, reminded, or what the supplier said about it. */
function progressWin(d, r = null, kind = 'ask') {
  const g = r?.found ?? {}
  const o = { date: g.on ?? F.today, kind: g.progress || (r ? 'other' : kind), note: g.note ?? '', shipped_on: g.shipped_on ?? null, tracking: g.tracking ?? '', tracking_url: g.tracking_url ?? '', due: g.due ?? null }
  let touched = !!r
  const source = r?.text ? sourceBox(r.text, Object.values(g.evidence ?? {})[0]) : null
  const own = (k, label, control, opt) => { const f = unsureField(field(label, control, opt), g.unsure?.includes(k)); f.addEventListener('focusin', () => g.evidence?.[k] && source?.show(g.evidence[k])); return f }
  const set = (k) => (v) => { o[k] = v; touched = true }
  const answered = [own('due', t('orders.new_due'), dateInput(o.due, set('due'))), own('shipped_on', t('orders.shipped_on'), dateInput(o.shipped_on, set('shipped_on'))), own('tracking', t('orders.tracking'), input(o.tracking, set('tracking'), { maxlength: 120 })), own('tracking_url', t('orders.tracking_url'), input(o.tracking_url, set('tracking_url'), { maxlength: 500, inputmode: 'url' }))]
  const first = [own('progress', t('orders.progress_kind'), pick(o.kind, codes('progress', ['ask', 'remind', 'cancel', ...CODES.answers]), (v) => { o.kind = v; touched = true; win.draw() }, { 'data-first': true })), own('on', t('orders.progress_date'), dateInput(o.date, set('date')))]
  const note = own('note', t('item.note'), h('textarea', { rows: 3, maxlength: 1000, oninput: (e) => set('note')(e.target.value) }, o.note), { wide: true })
  const win = openWin({
    title: () => t('orders.progress_title'), tags: () => r && readTag(r.by), w: source ? 920 : 520, flat: !!source, dirty: () => touched,
    body: () => { const nodes = [rulesNote(r?.by), h('div', { class: 'form' }, first, CODES.answers.includes(o.kind) && answered, note)]; return source ? h('div', { class: 'beside' }, source, h('div', { class: 'read' }, nodes)) : nodes },
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), doBtn(t('common.save'), async () => {
      const said = CODES.answers.includes(o.kind)
      if (await act(() => call('progress.add', { order_id: d.id, ...o, ...(!said && { shipped_on: null, tracking: '', tracking_url: '', due: null }) }))) { await win.close(true); say(t('common.saved')) }
    }, 'main', { id: r ? 'read-save' : 'progress-save' })],
  })
}
const pasteAnswer = (d) => readWin({ kind: 'answer', id: d.id, done: (r) => (r.found.kind === 'progress' || !d.can.answer ? progressWin(d, r) : answerWin(d, r)) })
function progressNote(p) {
  let note = p.note
  const win = openWin({ title: () => t('orders.progress_note'), w: 440, dirty: () => note !== p.note, body: () => field(t('item.note'), h('textarea', { rows: 3, maxlength: 1000, 'data-first': true, oninput: (e) => { note = e.target.value } }, p.note)),
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), doBtn(t('common.save'), async () => { if (await act(() => call('progress.edit', { id: p.id, note }))) win.close(true) }, 'main')] })
}

const ORD = {
  /** The buttons of a page: the next step filled, one more beside it. */
  main(d) {
    const c = d.can, main = (text, work, id = 'main-act') => doBtn(text, work, 'main', { id })
    const paper = icoBtn('download', t('orders.paper'), (e) => paperMenu(e.currentTarget, { what: 'order', id: d.id }), { id: 'order-export', 'aria-expanded': false })
    const next = c.approve ? main(t('item.approve'), () => approveWin('orders.approve', [d.id])) : c.send ? main(t('orders.send'), () => sendWin(d)) : c.take ? main(t('orders.take'), () => act(() => call('orders.take', { id: d.id })))
      : c.answer ? main(t('orders.answer'), () => answerWin(d)) : c.deliver ? main(t('orders.deliver'), () => ORD.deliver(d)) : c.elsewhere ? main(t('orders.elsewhere'), () => ORD.elsewhere(d)) : null
    const beside = c.edit ? btn(t('common.edit'), () => orderWin(d)) : c.take && c.revise ? btn(t('orders.revise'), () => ORD.revise(d)) : c.answer && c.deliver ? btn(t('orders.deliver'), () => ORD.deliver(d)) : null
    return [paper, beside, next]
  },
  deliver: (d) => go(`deliveries/new/${d.id}`),
  async elsewhere(d) { const r = await act(() => call('orders.elsewhere', { id: d.id })); if (r) go(`quotes/${r.quote_request_id}/compare`) },
  async revise(d) { const r = await act(() => call('orders.revise', { id: d.id })); if (r) { await go(`orders/${r.id}`); say(t('orders.revised', { number: r.number })) } },
  async finish(d) { if (await confirmAsk(t('orders.finish_title'), t('orders.finish_body'), t('orders.finish'))) act(() => call('orders.finish', { id: d.id })) },
  menu(d) {
    const c = d.can
    return [c.answer && [t('orders.paste'), () => pasteAnswer(d)], c.progress && [t('orders.add_progress'), () => progressWin(d)], [t('orders.letter'), () => letterWin({ kind: 'order', id: d.id }), { id: ORD.goes(d) ? null : 'letter' }],
      c.revise && !c.take && [t('orders.revise'), () => ORD.revise(d)], c.elsewhere && [t('orders.elsewhere'), () => ORD.elsewhere(d)], c.finish && [t('orders.finish'), () => ORD.finish(d)],
      c.copy && [t('requests.copy'), () => copyAsRequest('order', d.id)], [t('item.export_lines'), () => exportFile({ what: 'lines', format: 'csv', kind: 'order', id: d.id, lang: lang === 'ko' ? 'ko' : 'en' })], ...caseItems(d),
      c.cancel && [t('orders.cancel'), () => noteWin({ title: t('orders.cancel_title', { number: d.number }), label: t('orders.cancel_note'), confirm: t('orders.cancel'), danger: true, work: (note) => call('orders.cancel', { id: d.id, note }) }), { danger: true }],
      c.delete && [t('common.delete'), () => drop('orders.delete', d.id, 'orders'), { danger: true }]]
  },
  dueCard(d) {
    const fit = d.fit && h('span', { class: d.fit === 'fits' ? 'sub' : 'wait' }, code('fit', d.fit)), done = d.delivery_state === 'all'
    return card('deliveries', t('orders.due'), [h('b', { class: !done && d.late_days > 0 ? 'late' : null }, !d.due ? t('item.no_date') : !done && d.late_days > 0 ? t('orders.due_late', { date: date(d.due), n: d.late_days }) : date(d.due)), fit || (d.lead_days != null && h('span', { class: 'sub' }, t('item.in_days', { n: d.lead_days })))],
      d.can.progress && link(t('orders.add_progress'), () => progressWin(d)))
  },
  goes: (d) => d.progress.length > 0 || d.can.progress || d.deliveries.length > 0,
  /** What happened after the order went out, oldest first. */
  way(d) {
    if (!ORD.goes(d)) return null
    return [h('div', { class: 'bar' }, h('h2', {}, t('orders.progress')), h('span', { class: 'gap' }), d.can.progress && [btn([svg('spark', 15), t('orders.paste')], () => pasteAnswer(d), 'quiet', { id: 'paste-answer' }), btn([svg('mail', 15), t('orders.ask_letter')], () => letterWin({ kind: 'progress', id: d.id }), 'quiet', { id: 'letter' })]),
      d.progress.length + d.deliveries.length > 0 && h('ol', { class: 'going', id: 'going' }, d.progress.map((p) => h('li', { 'data-id': p.id }, h('span', { class: 'sub num' }, shortDate(p.date)), h('div', {}, h('b', {}, code('progress', p.kind)), p.due && h('span', { class: 'num' }, ' ', p.old_due && p.old_due !== p.due ? t('orders.due_moved', { from: date(p.old_due), to: date(p.due) }) : t('orders.due_is', { date: date(p.due) })), p.shipped_on && h('span', { class: 'sub' }, ' ', t('orders.shipped', { date: date(p.shipped_on) })),
        (p.note || p.tracking) && h('div', { class: 'sub' }, p.note, p.note && p.tracking && ', ', p.tracking && (/^https?:\/\//.test(p.tracking_url) ? link(p.tracking, () => openUrl(p.tracking_url)) : h('span', { class: 'num' }, p.tracking)))), icoBtn('pen', t('orders.progress_note'), () => progressNote(p)))),
      d.deliveries.map((x) => h('li', { 'data-id': `delivery-${x.id}` }, h('span', { class: 'sub num' }, shortDate(x.date)), h('div', {}, link(t('orders.delivery', { n: x.no }), () => go(`deliveries/${x.id}`)), ' ', stateOf('delivery_state', x.state)), h('span')))) ]
  },
  notes(d) {
    const line = (tone, ...rest) => h('div', { class: tone, style: 'margin-top:12px;padding:10px 12px' }, rest)
    return [d.answer && d.state === 'declined' && line('trouble', h('span', {}, h('b', {}, t('orders.declined_because')), ' ', [code('decline', d.answer.reason), d.answer.note].filter(Boolean).join(', '))),
      d.answer && d.state === 'changed' && line('waitnote', h('span', {}, h('b', {}, t('orders.changed_note')), d.answer.note && ` ${d.answer.note}`)),
      d.replaces && line('plainnote', t('orders.replaces'), ' ', link(d.replaces.number, () => go(`orders/${d.replaces.id}`))), d.replaced_by && line('plainnote', t('orders.replaced_by'), ' ', link(d.replaced_by.number, () => go(`orders/${d.replaced_by.id}`))),
      d.state === 'draft' && d.odd.length > 0 && line('waitnote', h('ul', {}, d.odd.map((x) => h('li', {}, says(x))))), papersNote(d.papers)]
  },
  page(d) {
    const cur = d.sum.currency
    const cols = itemCols([{ key: 'received', head: t('orders.received'), num: true, early: true, cell: (r) => qty(r.received), text: (r) => r.received }, { key: 'returned', head: t('orders.returned'), num: true, early: true, on: false },
      { key: 'price', head: t('item.price'), num: true, cell: (r) => [price(r.price, cur), (r.discount != null || r.discount_pct != null) && h('span', { class: 'sub' }, ` -${r.discount_pct != null ? `${plain(r.discount_pct)}%` : plain(r.discount)}`), wasMark(r.was, 'price')], text: (r) => r.price },
      { key: 'amount', head: t('item.amount'), num: true, cell: (r) => money(r.amount, cur), text: (r) => r.amount }, { key: 'days', head: t('item.days'), num: true, on: false }, { key: 'quality', head: t('item.quality'), on: false, cell: (r) => code('quality', r.quality), text: (r) => code('quality', r.quality) }])
    return docPage({
      back: 'orders', tags: [stateOf('order_state', d.state), d.needs_approval ? state(code('flag', 'needs_approval'), 'wait') : d.state === 'draft' && d.approved_by && state(code('flag', 'approved'), 'go'), d.answer_late > 0 && d.can.answer && state(code('flag', 'answer_late'), 'late'), ['arrived', 'partly', 'all'].includes(d.delivery_state) && state(code('order_delivery', d.delivery_state), TONE[d.delivery_state]), d.record_only && state(code('flag', 'record')), d.sample && sampleTag()],
      meta: `${d.number}, ${date(d.date)}`, title: d.supplier?.name ?? t('orders.no_supplier'), sub: [d.title, d.supplier?.contact && t('orders.contact_is', { name: d.supplier.contact })].filter(Boolean).join(', '), act: ORD.main(d), more: () => ORD.menu(d), kase: d.case,
      cards: [shipCard(d), ORD.dueCard(d), historyCard(d.case)],
      body: [ORD.notes(d), facts([[t('item.payment'), d.payment], [t('orders.contact'), d.contact], [t('orders.address'), d.address], [t('item.terms'), [d.terms, d.terms_place].filter(Boolean).join(', ')], [t('orders.sent_on'), date(d.sent_on)], [t('item.approver'), d.approved_by && `${d.approved_by}, ${date(d.approved_on)}`], [t('item.memo'), d.memo]]),
        filesBox('order', d.id, d.files, { lines: d.lines, onchange: refresh }), itemTable('order', d.lines, cols, { title: t('item.title', { n: d.lines.length }), more: [linesOut('order', d.id)] }), ORD.way(d)],
      sum: sumParts(d.sum),
    })
  },
}
/** The menu of a document to print: which language, or a table. */
const paperMenu = (anchor, args) => menu(anchor, [...['ko', 'en'].map((l) => [t(`orders.paper_${l}`), () => exportFile({ ...args, format: 'html', lang: l })]), [t('orders.paper_csv'), () => exportFile({ ...args, format: 'csv', lang: lang === 'ko' ? 'ko' : 'en' })]])

SCREENS.orders = {
  async load(id) {
    const [list, doc] = await Promise.all([listOf('orders.list', 'orders'), docOf('orders.get', id)])
    // With nothing ordered yet, a quote that waits for a choice is the way to the first order.
    const pickable = !list.total && !isFiltered('orders') ? (await call('quotes.list', { ship: U.ship, text: '', state: null, flag: 'to_pick', from: null, to: null, sort: 'date', dir: 'desc', closed: false, offset: 0 })).rows[0] : null
    return { list, doc, at: id, pickable }
  },
  draw(data, id) {
    const { list, pickable } = data, open = id != null, none = !list.total && !isFiltered('orders')
    const kinds = [[t('orders.blank'), () => orderWin()], [t('orders.record'), () => orderWin(null, { record: true })]]
    const fresh = btn([svg('plus'), t('orders.new')], (e) => menu(e.currentTarget, kinds), '', { id: 'new-order', 'aria-expanded': false })
    const picked = [...chosenOf('orders')], can = list.rows.filter((r) => picked.includes(r.id) && r.flags.includes('needs_approval')).map((r) => r.id)
    const out = (ids) => exportFile({ what: 'orders', format: 'csv', lang: lang === 'ko' ? 'ko' : 'en', ship: U.ship, from: filterOf('orders').from, to: filterOf('orders').to, ids })
    return [topBar(t('nav.orders'), h('span', { class: 'sub' }, t('item.count', { n: list.total })), h('span', { class: 'gap' }), !none && [btn([svg('download'), t('item.export')], () => out(null)), fresh]),
      none && !open ? h('div', { class: 'scroll' }, emptyBox(t('orders.empty'), pickable ? [btn(t('orders.pick_quote', { number: pickable.number }), () => go(`quotes/${pickable.id}/compare`), 'main'), btn(t('orders.new'), () => orderWin(), '', { style: 'height:36px' })] : [btn(t('orders.new'), () => orderWin(), 'main', { id: 'new-order' })])) : split('orders', {
        tools: [chosenBar('orders', [can.length > 0 && btn(t('item.approve'), () => approveWin('orders.approve', can)), btn(t('item.export'), () => out(picked))]), listTools('orders', list, { set: 'order_state', sorts: ['date', 'number', 'ship', 'title', 'state', 'due'], flags: ['needs_approval', 'to_send', 'answer_late', 'delivery_late'] })],
        rows: list.rows.length ? list.rows.map((r) => docRow('orders', r, { on: r.id === id, place: `orders/${r.id}`, tags: r.flags.includes('delivery_late') ? state(t('orders.late', { n: r.late_days }), 'late') : r.flags.includes('needs_approval') ? stateOf('flag', 'needs_approval') : stateOf('order_state', r.state), under: [r.supplier, r.ship.name, r.title].filter(Boolean).join(', ') })) : noRows('orders'), more: list.more,
        page: pageOf(data, id, ORD.page, t('orders.blank_page')), open })]
  },
}

// Quote requests: what is asked of which suppliers, and what each of them answered.
const QUOTE_FIELDS = ['title', 'number', 'date', 'reply_by', 'needed', 'port', 'eta', 'etd', 'terms', 'terms_place', 'memo', 'base']
const ASK_TOP = 10
/** Fields about the place and the days a ship is in port, the same for quote requests and orders. */
const portFields = (o, touch, d) => [
  field(t('item.port'), input(o.port, (v) => { o.port = v; touch() }, { maxlength: 80 })), field(t('item.eta'), dateInput(o.eta, (v) => { o.eta = v; touch() })), field(t('item.etd'), dateInput(o.etd, (v) => { o.etd = v; touch() })),
  field(t('item.terms'), pick(o.terms, [['', t('common.none')], ...CODES.terms.map((c) => [c, c])], (v) => { o.terms = v; touch() })), field(t('item.terms_place'), input(o.terms_place, (v) => { o.terms_place = v; touch() }, { maxlength: 120 })),
]
const currencyPick = (value, onpick, extra) => pick(value, F.currencies.map((c) => [c.code, c.code]), onpick, extra)

/** Suppliers to ask, with a field to write down a new one. `chosen` is a Set of ids, `kept` those that stay. */
function supplierPicker(chosen, onchange, kept = new Set()) {
  let find = '', name = '', currency = F.prefs.base
  const box = h('div', { class: 'askwhom' })
  const draw1 = () => {
    const rows = F.suppliers.filter((s) => (!s.hidden || chosen.has(s.id)) && (!find || s.name.toLowerCase().includes(find.toLowerCase()) || chosen.has(s.id)))
    const full = chosen.size >= ASK_TOP
    list.replaceChildren(...rows.map((s) => h('label', { class: 'check', 'data-id': s.id }, h('input', { type: 'checkbox', checked: chosen.has(s.id), disabled: kept.has(s.id) || (full && !chosen.has(s.id)), onchange: (e) => { if (e.target.checked) chosen.add(s.id); else chosen.delete(s.id); draw1(); onchange() } }), h('span', { class: 'clip' }, s.name), h('span', { class: 'sub' }, s.currency))))
    count.textContent = full ? t('quotes.ask_full', { n: ASK_TOP }) : t('quotes.ask_count', { n: chosen.size })
  }
  const list = h('div', { class: 'whom' }), count = h('span', { class: 'sub' })
  const newName = input('', (v) => { name = v }, { placeholder: t('quotes.new_supplier'), 'aria-label': t('quotes.new_supplier'), maxlength: 120 })
  const add = doBtn(t('common.add'), async () => {
    if (!name.trim()) return newName.focus()
    const s = await act(() => call('suppliers.save', { id: null, ver: null, fields: { name: name.trim(), currency } }))
    if (!s) return
    if (!F.suppliers.some((x) => x.id === s.id)) F.suppliers.push({ id: s.id, name: s.name, currency: s.currency, hidden: false })
    if (chosen.size < ASK_TOP) chosen.add(s.id)
    name = ''; newName.value = ''
    draw1(); onchange()
  })
  box.append(h('div', { class: 'bar' }, h('h2', {}, t('quotes.whom')), count, h('span', { class: 'gap' }), F.suppliers.length > 8 && finder('', t('quotes.find_supplier'), (v) => { find = v; draw1() })), list,
    h('div', { class: 'newone' }, newName, currencyPick(currency, (v) => { currency = v }, { 'aria-label': t('item.currency') }), add))
  draw1()
  return box
}

/** The window of a quote request. `d` is a saved one, `request` an approved request it is made from. */
function quoteWin(d = null, request = null) {
  const from = d ?? { date: F.today, base: F.prefs.base, title: request?.title, needed: request?.needed }
  const o = Object.fromEntries(QUOTE_FIELDS.map((k) => [k, from[k] ?? (['reply_by', 'needed', 'eta', 'etd'].includes(k) ? null : '')]))
  o.ship_id = d?.ship.id ?? request?.ship.id ?? U.ship ?? ''
  const chosen = new Set(d?.asked.map((a) => a.supplier.id))
  let touched = false
  const touch = () => { touched = true }
  const text = (k, max, extra) => input(o[k], (v) => { o[k] = v; touch() }, { maxlength: max, ...extra })
  const day = (k) => dateInput(o[k], (v) => { o[k] = v; touch() })
  // The server knows from `request_line_id` which line of the request each of these answers.
  const lines = lineEditor({ lines: d?.lines ?? request?.lines.map((l) => ({ ...l, id: undefined, request_line_id: l.id })), ship: () => o.ship_id, onchange: touch })
  touched = false
  const nodes = [h('div', { class: 'form' },
    field(t('item.ship'), pick(o.ship_id, [['', t('item.choose_ship')], ...F.ships.filter((s) => !s.hidden || s.id === o.ship_id).map((s) => [s.id, s.name])], (v) => { o.ship_id = v; touch() }, { disabled: !!request })),
    field(t('requests.title'), text('title', 200, { 'data-first': true })), field(t('quotes.reply_by'), day('reply_by')), field(t('requests.needed'), day('needed')), portFields(o, touch),
    field(t('item.base'), currencyPick(o.base, (v) => { o.base = v; touch() })), field(t('quotes.date'), day('date')), d && field(t('item.doc_number'), text('number', 40))),
  supplierPicker(chosen, touch), lines.node,
  h('div', { class: 'form', style: 'margin-top:12px' }, field(t('quotes.memo'), h('textarea', { rows: 2, maxlength: 4000, oninput: (e) => { o.memo = e.target.value; touch() } }, o.memo), { wide: true }))]
  const args = () => ({ id: d?.id ?? null, ver: d?.ver ?? null, fields: { ...o, ship_id: o.ship_id ? Number(o.ship_id) : null, request_id: d ? d.request?.id ?? null : request?.id ?? null, ...(!d && { number: undefined }) }, lines: lines.value(), suppliers: [...chosen] })
  const win = openWin({
    title: () => (d ? t('quotes.edit') : t('quotes.new')), w: 920, dirty: () => touched, body: () => nodes,
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), doBtn(t('quotes.save'), () => store('quotes.save', args, {
      look: () => win.close(true), done: async (x) => { await win.close(true); await go(`quotes/${x.id}`); say(t('common.saved')) } }), 'main', { id: 'quote-request-save' })],
  })
}
/** More suppliers for a request that is already out. */
function moreSuppliers(d) {
  const kept = new Set(d.asked.map((a) => a.supplier.id)), chosen = new Set(kept)
  const box = supplierPicker(chosen, () => { yes.disabled = chosen.size === kept.size }, kept)
  const yes = doBtn(t('quotes.ask_these'), () => store('quotes.save', () => ({ id: d.id, ver: d.ver, fields: {}, suppliers: [...chosen] }), { remake: false, look: () => win.close(true), done: () => win.close(true) }), 'main', { disabled: true })
  const win = openWin({ title: () => t('quotes.more_suppliers'), w: 520, dirty: () => chosen.size > kept.size, body: () => box, foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), yes] })
}
function markDeclined(a) {
  let reason = 'no_stock', note = ''
  const win = openWin({
    title: () => t('quotes.declined_title', { name: a.supplier.name }), w: 440, dirty: () => !!note,
    body: () => h('div', { class: 'form' }, field(t('quotes.decline_reason'), pick(reason, codes('decline', CODES.decline), (v) => { reason = v }, { 'data-first': true }), { wide: true }), field(t('item.note'), h('textarea', { rows: 2, maxlength: 500, oninput: (e) => { note = e.target.value } }), { wide: true })),
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), doBtn(t('quotes.mark_declined'), async () => { if (await act(() => call('asked.mark', { id: a.id, state: 'declined', reason, note }))) win.close(true) }, 'main')],
  })
}

// ---------- the quote of one supplier ----------
const LINE_OUT = ['line_id', 'no', 'name', 'number', 'asked_qty', 'asked_unit', 'asked_number', 'price', 'discount', 'discount_pct', 'qty', 'unit', 'days', 'quality', 'memo', 'declined', 'decline_note', 'amount', 'was']
/** `r` is what was read from a text; without it the saved quote is changed or an empty one filled in. */
async function entryWin(a, base, r = null) {
  const q = await call('quote.get', { id: a.id, old: 0 }).catch((e) => { sayError(e) })
  if (!q) return
  const had = a.sum != null
  const got = r?.found, was = got?.fields ?? {}
  const o = { number: q.number, currency: q.sum?.currency ?? a.supplier.currency ?? base, valid_until: q.valid_until, payment: q.payment, terms: q.terms, memo: q.memo, source: q.source, discount: q.sum?.discount, discount_pct: q.sum?.discount_pct, packing: q.sum?.packing, freight: q.sum?.freight }
  const doubt = got?.unsure ?? []
  // What the text does not say is empty, also when the quote before had it.
  Object.assign(o, was)
  for (const k of ['freight', 'packing']) if (doubt.includes(k)) o[k] = null
  o.extras = (was.extras ?? q.sum?.extras ?? []).map((x) => ({ ...x }))
  if (r) o.source = r.text
  const lines = q.lines.map((l) => ({ ...l, ...got?.lines.find((x) => x.line_id === l.line_id) }))
  let extra = (got?.extra_lines ?? q.extra_lines ?? []).map((l) => ({ ...l }))
  let touched = !!r, again = had && !!r
  const source = o.source ? sourceBox(o.source, got && (Object.values(got.evidence ?? {})[0] ?? lines[0]?.quote)) : null
  const point = (quote) => { if (quote) source?.show(quote) }
  const total = h('span', { class: 'totals' }), wrong = h('p', { class: 'late', role: 'alert' })
  const sum = feed(() => call('totals', { fields: { currency: o.currency, discount: o.discount, discount_pct: o.discount_pct, packing: o.packing, freight: o.freight, extras: cleanExtras(o.extras) }, lines: [...lines, ...extra].map(({ qty: n, price: p, discount, discount_pct, declined }) => ({ qty: n, price: p, discount, discount_pct, declined })), base, rate: o.currency === q.sum?.currency ? q.sum.rate : null }), (x, e) => {
    total.classList.remove('old')
    if (e) { wrong.textContent = errText(e); return }
    wrong.textContent = x.error ? errText(x.error) : ''
    total.replaceChildren(...sumParts(x.sum).flat().filter(Boolean))
    ;[...lines, ...extra].forEach((l, i) => l.show?.(x.lines[i], o.currency))
  })
  const change = () => { touched = true; total.classList.add('old'); sum() }
  const own = (k, label, control, also) => { const f = unsureField(field(label, control), doubt.includes(k) || doubt.includes(also)); f.addEventListener('focusin', () => point(got?.evidence?.[k])); f.addEventListener('click', () => point(got?.evidence?.[k])); return f }
  const text = (k, max) => input(o[k], (v) => { o[k] = v; change() }, { maxlength: max })
  const number = (k) => numInput(o[k], (v) => { o[k] = v; change() })

  const row = (l) => {
    const amount = h('span', { class: 'num' }), bad = h('span', { class: 'late sub' })
    l.show = (x, currency) => { amount.textContent = x?.amount == null ? '' : money(x.amount, currency); bad.textContent = x?.error ? errText(x.error) : '' }
    const known = (...ks) => { l.unsure = l.unsure?.filter((k) => !ks.includes(k)) }
    const cell = (k, control, cls) => h('td', { class: cls }, unsureField(h('span', { class: 'cellfield' }, control, wasMark(l.was, k)), l.unsure?.includes(k)))
    const num = (k, label, extra = {}) => numInput(l[k], (v) => { l[k] = k === 'price' ? v : asNumber(v); known(k); if (k === 'qty') off(); change() }, { 'aria-label': label, ...extra })
    const asked = h('span', { class: 'sub late' })
    const off = () => { asked.textContent = l.line_id != null && (Number(l.qty) !== Number(l.asked_qty) || l.unit !== l.asked_unit) ? t('quotes.was_asked', { qty: qty(l.asked_qty, l.asked_unit) }) : '' }
    off()
    const offUnsure = () => !!l.unsure?.some((k) => ['discount', 'discount_pct'].includes(k))
    const under = h('tr', { class: 'inside', hidden: !offUnsure() }, h('td', { colspan: 7 }))
    const inside = () => h('div', { class: 'form' },
      unsureField(more1(t('item.discount_each'), discountInput(l, () => { known('discount', 'discount_pct'); change() }, { label: t('item.discount_each') })), offUnsure()), more1(t('item.quality'), pick(l.quality || 'unknown', codes('quality', CODES.quality), (v) => { l.quality = v; change() })),
      more1(t('item.number'), input(l.number, (v) => { l.number = v; change() }, { maxlength: 80 })), more1(t('item.memo'), input(l.memo, (v) => { l.memo = v; change() }, { maxlength: 500 })))
    const node = h('tr', { 'data-id': l.line_id ?? `extra-${extra.indexOf(l)}` })
    const refuse = (reason) => { l.declined = reason; if (reason) under.hidden = true; fill(); change() }
    const fill = () => {
      const open = icoBtn('down', t('item.details'), () => { if (!under.firstChild.firstChild) under.firstChild.append(inside()); under.hidden = !under.hidden; open.setAttribute('aria-expanded', String(!under.hidden)) }, { 'aria-expanded': !under.hidden })
      const name = h('td', { class: 'w-name' }, h('span', { class: 'name', title: l.name }, l.name), l.match === 'check' && state(t('item.check'), 'wait'), h('span', { class: 'sub num' }, [l.number, l.quality && l.quality !== 'unknown' && !l.declined && code('quality', l.quality)].filter(Boolean).join(', ')), wasMark(l.was, 'number') ?? wasMark(l.was, 'name'))
      node.replaceChildren(...(l.declined ? [name, h('td', { colspan: 5 }, h('span', { class: 'refused' }, state(code('decline', l.declined), 'late'), l.declined === 'other' && input(l.decline_note, (v) => { l.decline_note = v; change() }, { 'aria-label': t('item.note'), placeholder: t('item.note'), maxlength: 300 }), btn(t('quotes.can_supply'), () => refuse(''), 'quiet'))), h('td')] : [name,
        cell('qty', h('span', {}, num('qty', t('item.qty')), asked), 'w-qty'), h('td', { class: 'w-unit' }, h('span', { class: 'cellfield' }, unitInput(l.unit, (v) => { l.unit = v; off(); change() }), wasMark(l.was, 'unit'))),
        h('td', { class: 'w-price' }, unsureField(h('span', { class: 'cellfield' }, num('price', t('item.price'))), l.unsure?.includes('price')), bad), cell('days', num('days', t('item.days')), 'w-days'), h('td', { class: 'num w-amount' }, amount),
        h('td', { class: 'w-tools' }, open, moreBtn(() => (l.line_id != null
          ? CODES.decline.map((c) => [t('quotes.refuses', { reason: code('decline', c) }), () => refuse(c)])
          : [...lines.filter((x) => x.price == null).map((x) => [t('quotes.is_line', { name: x.name }), () => { Object.assign(x, { price: l.price, qty: l.qty ?? x.qty, unit: l.unit || x.unit, days: l.days, declined: '', discount: l.discount, discount_pct: l.discount_pct, quote: l.quote, unsure: l.unsure, match: null }); extra = extra.filter((e) => e !== l); table(); change() }]), [t('item.remove'), () => { extra = extra.filter((e) => e !== l); table(); change() }, { danger: true }]]), { 'aria-label': t('quotes.line_more', { name: l.name }) }))]))
    }
    fill()
    if (!under.hidden) under.firstChild.append(inside())
    for (const kind of ['focusin', 'click']) node.addEventListener(kind, () => point(l.quote))
    return [node, under]
  }
  const body = h('tbody')
  const table = () => body.replaceChildren(...lines.flatMap(row), ...(extra.length ? [h('tr', { class: 'gear' }, h('td', { colspan: 7 }, h('b', {}, t('quotes.not_asked')))), ...extra.flatMap(row)] : []))
  table()
  const nodes = [r && rulesNote(r.by), h('div', { class: 'form' },
    own('currency', t('item.currency'), currencyPick(o.currency, (v) => { o.currency = v; change() })), own(o.discount != null ? 'discount' : 'discount_pct', t('quotes.discount_all'), discountInput(o, change, { label: t('quotes.discount_all') }), o.discount != null ? 'discount_pct' : 'discount'),
    own('freight', t('item.freight'), number('freight')), own('packing', t('item.packing'), number('packing')), own('valid_until', t('quotes.valid_until'), dateInput(o.valid_until, (v) => { o.valid_until = v; change() })),
    own('payment', t('item.payment'), text('payment', 200)), own('number', t('quotes.quote_number'), text('number', 60))),
  h('div', { class: 'bar' }, h('h2', {}, t('item.title', { n: lines.length })), h('span', { class: 'gap' })), unitList(),
  h('div', { class: 'table edit' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('item.name')), h('th', { class: 'num' }, t('item.qty')), h('th', {}, t('item.unit')), h('th', { class: 'num' }, t('item.price')), h('th', { class: 'num' }, t('item.days')), h('th', { class: 'num w-amount' }, t('item.amount')), h('th', { 'aria-label': t('item.details') }))), body)),
  h('div', { class: 'bar' }, h('h2', {}, t('item.extras')), doubt.includes('extras') && h('span', { class: 'late sub' }, t('reading.unsure'))), extrasEditor(o, change),
  h('div', { class: 'form', style: 'margin-top:12px' }, own('terms', t('item.terms'), pick(o.terms, [['', t('common.none')], ...CODES.terms.map((c) => [c, c])], (v) => { o.terms = v; change() })), own('memo', t('item.memo'), text('memo', 2000))), wrong]
  const args = () => ({ id: a.id, ver: a.ver ?? null, fields: { ...o, extras: cleanExtras(o.extras) }, lines: [...lines, ...extra].map((l) => Object.fromEntries(LINE_OUT.map((k) => [k, l[k] ?? null]))), again })
  const win = openWin({
    title: () => t('quotes.entry_title', { name: a.supplier.name }), tags: () => r && readTag(r.by), w: source ? 1080 : 860, flat: !!source, dirty: () => touched,
    body: () => (source ? h('div', { class: 'beside tall' }, source, h('div', { class: 'read' }, nodes)) : nodes),
    foot: () => [total, h('span', { class: 'gap' }), had && h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: again, onchange: (e) => { again = e.target.checked } }), t('quotes.keep_old')), btn(t('common.cancel'), () => win.close(), 'quiet'),
      doBtn(t('quotes.save_quote'), () => store('quote.save', args, { remake: false, look: () => win.close(true), done: async () => { await win.close(true); say(t('common.saved')) } }), 'main', { id: r ? 'read-save' : 'quote-save' })],
  })
  sum()
}
const pasteQuote = (a, base) => readWin({ kind: 'quote', id: a.id, title: t('quotes.paste_title', { name: a.supplier.name }), done: (r) => entryWin(a, base, r) })
/** Quotes this supplier gave before the present one, newest first. */
function oldQuotes(a) {
  let n = 1, q = null
  const read = async () => { try { q = await call('quote.get', { id: a.id, old: n }); win.draw() } catch (e) { sayError(e) } }
  const win = openWin({
    title: () => t('quotes.old_title', { name: a.supplier.name }), w: 620,
    body: () => (q ? [facts([[t('quotes.quote_number'), q.number], [t('quotes.date'), date(q.date)], [t('quotes.valid_until'), date(q.valid_until)], [t('item.payment'), q.payment]]), h('div', { class: 'table' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('item.name')), h('th', { class: 'num' }, t('item.qty')), h('th', { class: 'num' }, t('item.price')), h('th', { class: 'num' }, t('item.amount')))), h('tbody', {}, q.lines.map((l) => h('tr', {}, h('td', {}, h('span', { class: 'name' }, l.name)), h('td', { class: 'num' }, l.declined ? '' : qty(l.qty, l.unit)), h('td', { class: 'num' }, l.declined ? code('decline', l.declined) : price(l.price, q.sum.currency)), h('td', { class: 'num' }, money(l.amount, q.sum.currency)))))))] : h('div', { class: 'load' }, spin(), t('common.loading'))),
    foot: () => [q && h('span', { class: 'totals' }, sumParts(q.sum)), h('span', { class: 'gap' }), a.old > 1 && segments(t('quotes.old'), n, Array.from({ length: a.old }, (_, i) => [i + 1, comma(i + 1)]), (v) => { n = v; read() })],
  })
  read()
}

// ---------- the page ----------
const QUO = {
  asked(d, a, first) {
    const s = a.sum, can = d.state === 'sent' && !['lost'].includes(a.state), mark = (st) => act(() => call('asked.mark', { id: a.id, state: st, reason: '', note: '' }))
    const waits = ['none', 'seen'].includes(a.state)
    return h('li', { class: 'asked' + (a.late_days > 0 && waits ? ' hot' : ''), 'data-id': a.id },
      h('div', { class: 'l1' }, h('b', { class: 'clip', title: a.supplier.name }, a.supplier.name), d.state !== 'draft' && stateOf('asked_state', a.state), h('span', { class: 'gap' }), moreBtn(() => [
        [t('quotes.letter_ask'), () => letterWin({ kind: 'ask', id: a.id }), { id: first && d.state === 'sent' ? 'letter' : null }], waits && [t('quotes.letter_remind'), () => letterWin({ kind: 'remind', id: a.id })], [t('quotes.letter_decline'), () => letterWin({ kind: 'decline', id: a.id })],
        ...['ko', 'en'].map((l) => [t(`quotes.paper_${l}`), () => exportFile({ what: 'quote_request', format: 'html', lang: l, id: d.id, asked_id: a.id })]),
        can && null, can && a.state === 'none' && [t('quotes.mark_seen'), () => mark('seen')], can && a.state !== 'none' && a.state !== 'quoted' && [t('quotes.mark_none'), () => mark('none')], can && a.state !== 'declined' && [t('quotes.mark_declined'), () => markDeclined(a)],
        a.old > 0 && [t('quotes.see_old', { n: a.old }), () => oldQuotes(a)], !!a.order && [t('quotes.see_order', { number: a.order.number }), () => go(`orders/${a.order.id}`)],
      ], { 'aria-label': t('quotes.more_of', { name: a.supplier.name }) })),
      s ? h('div', {}, h('b', { class: 'big num' }, money(s.total_base ?? s.total, s.total_base == null ? s.currency : s.base)), s.currency !== s.base && h('span', { class: 'sub num' }, s.total_base == null ? ` ${t('quotes.needs_rate')}` : ` ${money(s.total, s.currency)}`)) : null,
      h('div', { class: 'sub' }, s ? [a.days != null && t('item.in_days', { n: a.days }), a.missing > 0 ? t('quotes.missing', { n: a.missing }) : t('quotes.whole')].filter(Boolean).join(', ') : a.state === 'declined' ? [code('decline', a.decline_reason), a.decline_note].filter(Boolean).join(', ') : waits && a.late_days > 0 ? h('span', { class: 'late strong' }, t('quotes.reply_late', { n: a.late_days })) : a.state_on && a.state === 'seen' ? date(a.state_on) : d.reply_by ? t('quotes.until', { date: date(d.reply_by) }) : '', a.expired && h('span', { class: 'late strong' }, ' ', t('quotes.expired'))),
      h('div', { class: 'acts' }, d.state === 'sent' && a.state !== 'lost' ? [btn(s ? t('quotes.change_quote') : t('quotes.write_quote'), () => entryWin(a, d.base), '', { 'data-write': a.id }), btn([svg('spark', 14), t('quotes.paste')], () => pasteQuote(a, d.base), '', { 'data-paste': a.id })] : btn([svg('mail', 14), t('quotes.letter_ask')], () => letterWin({ kind: 'ask', id: a.id }), '', { id: first ? 'letter' : null })))
  },
  page(d) {
    const c = d.can, quoted = d.asked.filter((a) => a.sum).length
    const main = [c.edit && btn(t('common.edit'), () => quoteWin(d)), c.send ? doBtn(t('quotes.send'), () => act(() => call('quotes.send', { id: d.id })), 'main', { id: 'main-act', disabled: d.papers.block || !d.asked.length })
      : (c.compare || d.state === 'sent') && btn(t('quotes.compare'), () => go(`quotes/${d.id}/compare`), 'main', { id: 'to-compare', disabled: !c.compare })]
    const late = d.asked.filter((a) => a.late_days > 0 && ['none', 'seen'].includes(a.state)).length
    return docPage({
      back: 'quotes', tags: [stateOf('quote_request_state', d.state), late > 0 && state(code('flag', 'reply_late'), 'late'), d.sample && sampleTag()], meta: `${d.number}, ${date(d.date)}`, title: d.title || t('item.untitled'),
      sub: c.send && !d.asked.length ? t('quotes.ask_one') : d.state === 'sent' && !c.compare ? t('quotes.need_one') : null, act: main, kase: d.case,
      more: () => [c.copy && [t('quotes.copy'), async () => { const x = await act(() => call('quotes.copy', { id: d.id })); if (x) go(`quotes/${x.id}`) }], ...['ko', 'en'].map((l) => [t(`quotes.paper_${l}`), () => exportFile({ what: 'quote_request', format: 'html', lang: l, id: d.id })]),
        [t('item.export_lines'), () => exportFile({ what: 'lines', format: 'csv', kind: 'quote_request', id: d.id, lang: lang === 'ko' ? 'ko' : 'en' })], c.finish && [t('quotes.finish'), () => act(() => call('quotes.finish', { id: d.id }))], ...caseItems(d), c.delete && [t('common.delete'), () => drop('quotes.delete', d.id, 'quotes'), { danger: true }]],
      cards: [shipCard(d), card('quotes', t('quotes.reply_by'), [h('b', { class: late ? 'late' : null }, date(d.reply_by) || t('item.no_date')), h('span', { class: 'sub' }, t('quotes.answered', { n: quoted, all: d.asked.length }))]), historyCard(d.case)],
      body: [papersNote(d.papers), h('div', { class: 'bar' }, h('h2', {}, t('quotes.suppliers', { n: d.asked.length })), h('span', { class: 'gap' }), d.state !== 'done' && !c.edit && d.asked.length < ASK_TOP && btn([svg('plus', 15), t('quotes.more_suppliers')], () => moreSuppliers(d), 'quiet')),
        d.asked.length ? h('ul', { class: 'askeds', id: 'askeds' }, d.asked.map((a, i) => QUO.asked(d, a, i === 0))) : h('p', { class: 'sub' }, t('quotes.no_suppliers')),
        facts([[t('requests.needed'), date(d.needed)], [t('item.terms'), [d.terms, d.terms_place].filter(Boolean).join(', ')], [t('item.base'), d.base], [t('quotes.sent_on'), date(d.sent_on)], [t('quotes.memo'), d.memo]]),
        filesBox('quote_request', d.id, d.files, { lines: d.lines, onchange: refresh }),
        itemTable('quote_request', d.lines, itemCols(), { title: t('item.title', { n: d.lines.length }), more: [linesOut('quote_request', d.id)] })],
    })
  },
}
/** What the papers of hazardous parts lack. `block`: the document cannot be sent so. */
const papersNote = (p) => p?.says.length > 0 && h('div', { class: p.block ? 'trouble' : 'waitnote', style: 'margin-top:12px;padding:10px 12px' }, h('ul', {}, p.says.map((x) => h('li', {}, says(x)))))

SCREENS.quotes = {
  async load(id, sub) {
    if (sub === 'compare') { const doc = await loadCompare(id); if (doc) return { compare: doc, at: id } }
    const [list, doc] = await Promise.all([listOf('quotes.list', 'quotes'), docOf('quotes.get', id)])
    return { list, doc, at: id }
  },
  draw(data, id, sub) {
    if (sub === 'compare' ? data.compare && data.at === id : data.list) { if (sub === 'compare') return drawCompare(data.compare) } else return h('div', { class: 'load' }, spin(), t('common.loading'))
    const { list } = data, none = !list.total && !isFiltered('quotes'), open = id != null
    const fresh = (cls = '') => btn([!cls && svg('plus'), t('quotes.new')], () => quoteWin(), cls, { id: 'new-quote' })
    return [topBar(t('nav.quotes'), h('span', { class: 'sub' }, t('item.count', { n: list.total })), h('span', { class: 'gap' }), !none && fresh()),
      none && !open ? h('div', { class: 'scroll' }, emptyBox(t('quotes.empty'), [fresh('main')])) : split('quotes', {
        tools: listTools('quotes', list, { set: 'quote_request_state', flags: ['to_pick', 'reply_late'] }),
        rows: list.rows.length ? list.rows.map((r) => docRow('quotes', r, { on: r.id === id, place: `quotes/${r.id}`, choose: false, tags: r.flags.includes('reply_late') ? state(t('quotes.reply_late', { n: r.late_days }), 'late') : r.flags.includes('to_pick') ? stateOf('flag', 'to_pick') : stateOf('quote_request_state', r.state), under: [t('quotes.answered', { n: r.asked.answered, all: r.asked.all }), r.ship.name, r.title].filter(Boolean).join(', ') })) : noRows('quotes'), more: list.more,
        page: pageOf(data, id, QUO.page, t('quotes.blank')), open })]
  },
}

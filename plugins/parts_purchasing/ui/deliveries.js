// What is on its way and what has come: counting it, and putting it into the stock of the ship.

/** What is being written on a delivery, by its place, until it is saved: going away and coming back keeps it. */
const COUNTS = new Map()
const placeOf = (d) => (d.id == null ? `new/${d.order.id}` : String(d.id))
function countOf(d) {
  const key = placeOf(d), had = COUNTS.get(key)
  if (had?.dirty) return had
  const c = { key, ver: d.ver, date: d.date, memo: d.memo ?? '', total: d.total, lines: d.lines.map((l) => ({ ...l, by: 'received' })), extras: [], dirty: false, turn: 0 }
  COUNTS.set(key, c)
  return c
}
const stillHere = (c) => U.tab === 'deliveries' && [U.id, U.sub].filter((x) => x != null).join('/') === c.key
/** The server works out the rest of each line. An answer that comes after the next change is dropped. */
async function recount(d, c) {
  clearTimeout(c.timer)
  c.timer = null
  const mine = ++c.turn
  try {
    const r = await call('deliveries.count', { order_id: d.order.id, id: d.id, lines: c.lines.map((l) => ({ order_line_id: l.order_line_id, returned: asNumber(l.returned) ?? 0, missing: asNumber(l.missing) ?? 0, received: asNumber(l.received) ?? 0, by: l.by })) })
    if (mine !== c.turn) return
    r.lines.forEach((x, i) => Object.assign(c.lines[i], x, c.lines[i].unsure?.includes('received') && { received: null }))
    c.total = r.total
  } catch (e) { if (mine === c.turn) sayError(e); return }
  if (stillHere(c)) redraw()
}
function edit(d, c, l, key, v) {
  l[key] = v
  if (['received', 'returned', 'missing', 'damaged'].includes(key)) l.unsure = l.unsure?.filter((k) => k !== (key === 'damaged' ? key : 'received'))
  if (key === 'received') l.by = 'received'
  if (key === 'returned' || key === 'missing') l.by = 'other'
  const first = !c.dirty
  c.dirty = true
  if (['received', 'returned', 'missing'].includes(key)) { c.turn++; clearTimeout(c.timer); c.timer = setTimeout(() => recount(d, c), 180) }
  if (first) redraw()
}
/** Gives the saved delivery, or null. */
async function saveCount(d, c, over = {}) {
  if (c.timer) await recount(d, c)
  if (c.unsure || c.lines.some((l) => l.error || l.unsure?.length)) { say(t('deliveries.look_lines'), { error: true }); return null }
  const lines = c.lines.map(({ by, error, quote, unlisted, match, unsure, ...l }) => ({ ...l, returned: asNumber(l.returned) ?? 0, missing: asNumber(l.missing) ?? 0, received: asNumber(l.received) ?? 0, damaged: asNumber(l.damaged) ?? 0, stock_qty: asNumber(l.stock_qty) }))
  const r = await act(() => call('deliveries.save', { id: d.id, order_id: d.order.id, ver: c.ver, fields: { date: c.date, memo: c.memo }, lines, ...over }))
  if (!r) return null
  const drop = () => { COUNTS.delete(c.key); reread() }
  const ok = saved(r, async (ver) => { if (await saveCount(d, c, { ver, ...(ver === null && { id: null }) })) say(t('common.saved')) }, { look: drop })
  if (!ok) return null
  COUNTS.delete(c.key)
  if (stillHere(c)) { if (ok.id !== d.id) await go(`deliveries/${ok.id}`); else await reread() }
  return ok
}
async function confirmCount(d, c) {
  const blank = c.lines.find((l) => l.to_stock && l.part_id && l.unit !== l.part_unit && asNumber(l.stock_qty) == null && Number(l.received) > 0)
  if (blank) { say(t('deliveries.need_unit', { name: blank.name, unit: blank.part_unit }), { error: true, ms: 7000 }); return document.querySelector(`#count-${blank.order_line_id}`)?.focus() }
  if (c.dirty && !(await saveCount(d, c))) return
  if (await act(() => call('deliveries.confirm', { id: d.id }))) say(t('deliveries.confirmed'))
}
/** Fills in what a delivery note says. Lines that differ from the order come first. */
function takeNote(from, result) {
  // While the note was read the page may have been read again, with a table of its own.
  const now = U.tab === 'deliveries' && D?.one, d = now && placeOf(now) === placeOf(from) ? now : from, c = countOf(d)
  const found = result.found ?? result
  c.unsure = !!found.unsure?.includes('date')
  if (found.date || c.unsure) c.date = found.date ?? null
  for (const l of c.lines) {
    const x = found.lines.find((y) => y.order_line_id === l.order_line_id)
    if (x) Object.assign(l, { received: x.received, damaged: x.unsure?.includes('damaged') ? null : x.damaged, quote: x.quote, match: x.match, unlisted: false, by: 'received', unsure: [x.received == null && 'received', x.unsure?.includes('damaged') && 'damaged'].filter(Boolean) })
    else if (found.lines.length) Object.assign(l, { received: 0, damaged: 0, quote: null, match: null, unlisted: true, by: 'received', unsure: [] })
  }
  const other = (l) => (Number(l.received) === Number(l.asked) && !Number(l.damaged) ? 1 : 0)
  c.lines.sort((a, b) => other(a) - other(b))
  c.extras = found.extra_lines ?? []
  c.dirty = true
  recount(d, c)
}

function countTable(d, c) {
  const can = d.can.edit
  const cell = (l, key, tone, extra = {}) => h('td', { class: 'num' }, can ? numInput(l[key], (v) => edit(d, c, l, key, v), { class: 'num ' + tone, 'aria-label': `${l.name}, ${t('deliveries.' + key)}`, 'aria-invalid': (l.error && key !== 'damaged') || l.unsure?.includes(key) ? 'true' : null, ...extra }) : h('span', { class: Number(l[key]) ? tone + ' strong' : 'sub' }, qty(l[key])))
  const row = (l) => {
    const units = l.part_id && l.part_unit && l.unit !== l.part_unit
    const flags = [...(l.unsure ?? []).map((k) => state(`${t('deliveries.' + k)}, ${t('reading.unsure')}`, 'late')), l.match === 'check' && state(t('item.check'), 'wait'), l.unlisted && state(t('deliveries.unlisted'), 'wait'), !l.unsure?.length && Number(l.short) > 0 && state(t('deliveries.short_n', { n: qty(l.short) }), 'wait'), Number(l.extra) > 0 && state(t('deliveries.extra_n', { n: qty(l.extra) }), 'sea'), Number(l.damaged) > 0 && state(t('deliveries.damaged_n', { n: qty(asNumber(l.damaged)) }), 'late')].filter(Boolean)
    const stock = l.part_id ? l.to_stock : l.make_part
    const where = d.places.find((p) => p.id === l.place_id)?.name
    return h('tbody', { 'data-id': l.order_line_id },
      h('tr', {}, h('td', { class: 'what' }, h('div', { class: 'duo' }, h('b', { class: 'clip', title: l.name }, l.name), h('span', { class: 'sub clip' }, [l.number, l.maker].filter(Boolean).join(', ')))), h('td', { class: 'num' }, qty(l.asked), h('div', { class: 'sub' }, l.unit)),
        cell(l, 'returned', 'late'), cell(l, 'missing', 'miss'), cell(l, 'received', 'got'), cell(l, 'damaged', 'late'), h('td', { class: 'num' }, h('b', {}, money(l.amount, d.currency)), h('div', { class: 'sub' }, price(l.price, d.currency)))),
      h('tr', { class: 'under' }, h('td', { colspan: 7 }, h('div', { class: 'to-stock' },
        can ? [h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: stock, onchange: (e) => { if (!l.part_id) l.make_part = e.target.checked; edit(d, c, l, 'to_stock', e.target.checked); redraw() } }), l.part_id ? t('deliveries.to_stock') : t('deliveries.make_part')),
          stock && units && h('span', { class: 'amount' }, numInput(l.stock_qty, (v) => edit(d, c, l, 'stock_qty', v), { id: `count-${l.order_line_id}`, 'aria-label': t('deliveries.in_unit', { name: l.name, unit: l.part_unit }) }), h('span', { class: 'sub' }, l.part_unit)),
          stock && pick(l.place_id ?? '', [['', t('deliveries.no_place')], ...d.places.map((p) => [p.id, p.name])], (v) => edit(d, c, l, 'place_id', v ? Number(v) : null), { class: 'auto', 'aria-label': `${l.name}, ${t('stock.place')}` }),
          input(l.memo, (v) => edit(d, c, l, 'memo', v), { class: 'memo', maxlength: 500, placeholder: t('deliveries.memo'), 'aria-label': `${l.name}, ${t('deliveries.memo')}` })]
          : h('span', { class: 'sub' }, [l.to_stock ? t('deliveries.went_to', { n: qty(l.stock_qty ?? l.received, l.part_unit || l.unit), place: where || ' ' }).trim() : t('deliveries.not_stock'), l.memo].filter(Boolean).join(', ')), flags),
      l.error && h('p', { class: 'late' }, errText({ message: l.error })), l.quote && h('p', { class: 'sub quote' }, l.quote))))
  }
  const head = (k, tip) => h('th', { class: 'num', title: tip }, t('deliveries.' + k))
  return h('div', { class: 'table tight counts', id: 'counts' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('stock.name')), head('asked'), head('returned', t('deliveries.returned_says')), head('missing', t('deliveries.missing_says')), head('received'), head('damaged'), head('amount'))), c.lines.map(row)))
}
function deliveryPage(d) {
  const c = countOf(d), o = d.order, fresh = d.id == null, open = c.lines.reduce((n, l) => n + (Number(l.missing) > 0 ? 1 : 0), 0)
  const main = fresh ? btn(t('deliveries.save'), async () => { if (await saveCount(d, c)) say(t('common.saved')) }, 'main', { id: 'main-act' }) : d.can.confirm && btn(t('deliveries.confirm'), () => confirmCount(d, c), 'main', { id: 'main-act' })
  const finish = async () => { if (await confirmAsk(t('deliveries.finish_title'), t('deliveries.finish_body', { n: open }), t('deliveries.finish'), true) && await act(() => call('orders.finish', { id: o.id }))) say(t('deliveries.finished')) }
  const drop = async () => { const r = await act(() => call('deliveries.delete', { id: d.id })); if (r) { COUNTS.delete(c.key); await go('deliveries'); sayUndo(t('common.deleted'), r) } }
  return docPage({
    back: 'deliveries', tags: [fresh ? state(t('deliveries.new')) : stateOf('delivery_state', d.state), d.sample && sampleTag()], meta: date(d.confirmed_on ?? c.date), title: fresh ? t('deliveries.new_title', { number: o.number }) : t('deliveries.nth_title', { number: o.number, n: d.no }), sub: [d.ship.name, d.supplier.name].join(', '),
    act: main, more: () => [[t('deliveries.open_order'), () => go(`orders/${o.id}`), { icon: 'orders' }], !fresh && d.can.unconfirm && [t('deliveries.unconfirm'), async () => { if (await act(() => call('deliveries.unconfirm', { id: d.id }))) say(t('deliveries.unconfirmed')) }], !fresh && d.can.confirm && open > 0 && [t('deliveries.finish'), finish], !fresh && d.can.delete && [t('common.delete'), drop, { danger: true, icon: 'trash' }]],
    kase: d.case, cards: [
      card('ship', t('stock.ship'), [h('b', { class: 'clip' }, d.ship.name), h('span', { class: 'sub' }, [o.port, [o.eta, o.etd].filter(Boolean).map(date).join(' ~ ')].filter(Boolean).join(', ') || t('deliveries.no_call'))]),
      card('deliveries', t('deliveries.due'), [h('b', { class: o.late_days > 0 ? 'late' : null }, o.due ? [date(o.due), o.late_days > 0 && t('deliveries.late_days', { n: o.late_days })].filter(Boolean).join(', ') : code('order_delivery', 'no_date')), o.fit && h('span', { class: 'sub' }, code('fit', o.fit))]),
      d.case && card('history', t('case.title'), [h('b', {}, t('case.n_papers', { n: d.case.history.length })), d.case.history[0] && h('span', { class: 'sub clip' }, t('case.from', { number: d.case.history[0].number }))], link(t('case.all'), () => historyDrawer(d.case)))].filter(Boolean),
    body: [
      d.can.edit ? h('div', { class: 'form when' }, unsureField(field(t('deliveries.date'), dateInput(c.date, (v) => { c.date = v; c.unsure = false; if (!c.dirty) { c.dirty = true; redraw() } }, { max: F.today })), c.unsure), field(t('deliveries.memo'), input(c.memo, (v) => { c.memo = v; if (!c.dirty) { c.dirty = true; redraw() } }, { maxlength: 2000 }))) : facts([[t('deliveries.date'), date(d.date)], [t('deliveries.memo'), d.memo]]),
      h('div', { class: 'bar' }, h('h2', {}, t('deliveries.lines', { n: c.lines.length })), h('span', { class: 'gap' }), d.can.edit && btn([svg('spark'), t('deliveries.paste')], () => readWin({ kind: 'delivery', id: o.id, title: t('deliveries.paste'), ship: d.ship.id, done: (r) => takeNote(d, r) }), 'quiet', { id: 'paste-delivery' })),
      countTable(d, c), d.can.edit && h('p', { class: 'sub after' }, t('deliveries.words')),
      c.extras.length > 0 && [h('div', { class: 'bar' }, h('h2', {}, t('deliveries.not_ordered'))), h('ul', { class: 'lines' }, c.extras.map((x) => h('li', { class: 'todo' }, state(t('deliveries.look'), 'wait'), h('span', { class: 'clip' }, x.name), h('span', { class: 'num' }, qty(x.qty, x.unit)))))],
      !fresh && [h('div', { class: 'bar' }, h('h2', {}, t('attach.title'))), filesBox('delivery', d.id, d.files, { lines: d.lines })],
    ],
    sum: [c.dirty && !fresh && [h('span', { class: 'sub' }, t('deliveries.unsaved')), btn(t('deliveries.put_back'), () => { COUNTS.delete(c.key); redraw() }, 'quiet'), btn(t('common.save'), async () => { if (await saveCount(d, c)) say(t('common.saved')) }), h('span', { class: 'gap' })], h('span', {}, t('deliveries.total'), ' ', h('b', {}, money(c.total, d.currency)))],
  })
}

/** A paper of what was received between two days. */
function receiptsWin() {
  const ids = [...chosenOf('deliveries')], f = { from: F.today.slice(0, 8) + '01', to: F.today, ship: U.ship, format: 'html', lang: lang === 'ko' ? 'ko' : 'en' }
  const send = async () => {
    if (await act(async () => { await saveFile(await call('export', { what: 'receipts', ...f, ...(ids.length && { ids, from: null, to: null }) })) })) win.close(true)
  }
  const win = openWin({
    title: () => t('deliveries.report'), w: 460,
    body: () => h('div', { class: 'form' }, ids.length ? h('p', { class: 'wide' }, t('deliveries.report_of', { n: ids.length })) : [field(t('list.from'), dateInput(f.from, (v) => { f.from = v }, { 'data-first': true })), field(t('list.to'), dateInput(f.to, (v) => { f.to = v })), field(t('stock.ship'), pick(f.ship ?? '', [['', t('nav.all_ships')], ...shownShips().map((s) => [s.id, s.name])], (v) => { f.ship = v ? Number(v) : null }), { wide: true })],
      field(t('deliveries.format'), pick(f.format, [['html', t('deliveries.format_html')], ['csv', t('deliveries.format_csv')]], (v) => { f.format = v })), field(t('deliveries.lang'), pick(f.lang, [['ko', '한국어'], ['en', 'English']], (v) => { f.lang = v }))),
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn([svg('download', 15), t('deliveries.download')], send, 'main')],
  })
}

SCREENS.deliveries = {
  async load(id, sub) {
    const [list, one] = await Promise.all([listOf('deliveries.list', 'deliveries'), docOf('deliveries.get', id, id === 'new' ? { order_id: Number(sub) } : { id })])
    return { ...list, one, at: [id, sub].filter((x) => x != null).join('/') }
  },
  draw(d, id, sub) {
    const f = filterOf('deliveries'), due = d.due ?? []
    const report = btn([svg('download'), t('deliveries.report')], receiptsWin, '', { id: 'receipts' })
    if (!d.total && !due.length && !id && !f.text && !f.state && !f.flag && !f.from && !f.to) return [topBar(t('nav.deliveries')), h('div', { class: 'scroll whole' }, emptyBox(t('deliveries.empty'), [btn(t('deliveries.to_orders'), () => go('orders'), 'main'), !f.closed && btn(t('list.closed'), () => { f.closed = true; reread() }, 'tall')]))]
    const under = (r) => [r.ship.name, r.supplier].filter(Boolean).join(', ')
    const rows = [
      due.length > 0 && h('li', { class: 'part' }, t('deliveries.to_come'), h('span', { class: 'num' }, due.length)),
      due.map((r) => docRow('due', { ...r, id: `due-${r.id}` }, { on: id === 'new' && sub === String(r.id), place: `deliveries/new/${r.id}`, choose: false, tags: r.late_days > 0 ? state(t('deliveries.late_days', { n: r.late_days }), 'late') : stateOf('order_delivery', r.delivery_state), under: under(r), end: h('span', { class: r.late_days > 0 ? 'late strong' : null }, shortDate(r.due)) })),
      h('li', { class: 'part' }, t('deliveries.have_come'), h('span', { class: 'num' }, d.total)),
      d.rows.map((r) => docRow('deliveries', r, { on: r.id === id, place: `deliveries/${r.id}`, tags: stateOf('delivery_state', r.state), under: [t('deliveries.nth', { n: r.no }), under(r)].join(', ') })),
      !d.rows.length && h('li', { class: 'none' }, t('deliveries.none_found')),
    ]
    const at = [id, sub].filter((x) => x != null).join('/')
    const page = !id ? blankPage(due.length ? t('deliveries.choose_due') : t('deliveries.choose')) : d.one && d.at === at ? deliveryPage(d.one) : h('div', { class: 'page' }, h('div', { class: 'load' }, spin(), t('common.loading')))
    return [topBar(t('nav.deliveries'), h('span', { class: 'gap' }), report), split('deliveries', { tools: listTools('deliveries', d, { set: 'delivery_state', sorts: ['date', 'number', 'ship', 'state', 'due'], flags: ['delivery_late'] }), rows, more: d.more, page, open: !!id })]
  },
}

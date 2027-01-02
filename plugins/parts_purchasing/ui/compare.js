// Quotes side by side: one line for each item, one column for each supplier, and which price is taken.
/** The model writes days and sums as it was given them. */
const readable = (text) => text.replace(/\d{4}-\d{2}-\d{2}/g, (d) => shortDate(d)).replace(/(?<![\w.,-])\d{5,}(?![\w-])/g, (n) => comma(Number(n)))
/** What is chosen on the comparison of a quote request, kept while the plugin is open. `picks`: line id to asked id. */
const COMPARING = {}
const comparing = (id) => (COMPARING[id] ??= { id, charges: true, picks: null, data: null, turn: 0, advice: null, asking: 0, changed: new Set(), rated: false, stale: false })
const picksOf = (c) => [...(c.picks ?? [])].map(([line_id, asked_id]) => ({ line_id, asked_id }))

/** Every reading has the choice of that moment, so only the last one counts. */
async function readCompare(c, cheapest = false) {
  const mine = ++c.turn
  const x = await call('compare', { id: c.id, charges: c.charges, picks: picksOf(c), cheapest })
  if (mine !== c.turn) return c.data ?? x
  const open = (line, asked) => x.suppliers.some((s) => s.asked_id === asked && !s.hidden) && x.lines.find((l) => l.id === line)?.cells.some((k) => k.asked_id === asked && k.state === 'price')
  const list = c.picks && !cheapest ? picksOf(c) : x.picks
  c.picks = new Map(list.filter((p) => open(p.line_id, p.asked_id)).map((p) => [p.line_id, p.asked_id]))
  c.data = x
  c.stale = false
  return x
}
async function loadCompare(id) {
  const c = comparing(id)
  try { await readCompare(c) } catch (e) {
    if (!/error\.gone/.test(String(e?.message))) throw e
    delete COMPARING[id]
    U.sub = null
    return null
  }
  if (!c.rated && c.data.rates.some((r) => r.rate == null)) { c.rated = true; fetchRates(c, false) }
  return c
}
/** Paints at once and asks for the sums after. */
async function rethink(c, cheapest = false) {
  c.stale = true
  redraw()
  try { await readCompare(c, cheapest) } catch (e) { sayError(e); c.stale = false }
  if (U.tab === 'quotes' && U.id === c.id && U.sub === 'compare') redraw()
}
function choose(c, pairs, on) {
  for (const [line, asked] of pairs) { if (on) c.picks.set(line, asked); else if (c.picks.get(line) === asked) c.picks.delete(line); c.changed.delete(line) }
  rethink(c)
}

// ---------- exchange rates ----------
async function fetchRates(c, again) {
  c.fetching = true
  try { await call('rates.fetch', { id: c.id, again }); c.fetching = false; await rethink(c) } catch (e) { c.fetching = false; redraw(); if (again) sayError(e) }
}
function rateWin(c) {
  const need = c.data.rates.map((r) => ({ ...r, was: r.rate }))
  const save = doBtn(t('common.save'), async () => {
    const ok = await act(async () => { for (const r of need) if (r.rate !== r.was) await call('rates.set', { id: c.id, currency: r.currency, rate: r.rate }) })
    if (ok) win.close(true)
  }, 'main')
  const win = openWin({
    title: () => t('compare.rates'), w: 380, dirty: () => need.some((r) => r.rate !== r.was),
    body: () => h('div', { class: 'ratebox' }, need.map((r, i) => field(`${r.currency} 1 =`, h('span', { class: 'joined' }, numInput(r.rate, (v) => { r.rate = v }, i === 0 ? { 'data-first': true } : {}), h('span', { class: 'sub' }, c.data.base))))),
    foot: () => [btn([svg('refresh', 15), t('compare.rates_again')], async () => { if (await win.close()) fetchRates(c, true) }, 'quiet'), h('span', { class: 'gap' }), save],
  })
}

// ---------- the recommendation ----------
async function recommend(c) {
  const mine = ++c.asking
  c.advice = { busy: true }
  redraw()
  try {
    const r = await call('recommend', { id: c.id, charges: c.charges })
    if (mine !== c.asking) return
    c.advice = r
  } catch (e) {
    if (mine !== c.asking) return
    c.advice = { failed: errText(e) }
  }
  if (U.tab === 'quotes' && U.id === c.id) redraw()
}
function adviceBox(c) {
  const x = c.data, a = c.advice
  const stop = () => { c.asking++; c.advice = null; redraw() }
  const ranked = x.suppliers.filter((s) => !s.hidden && s.rank != null).sort((p, q) => p.rank - q.rank).slice(0, 3)
  const ask = (text) => h('div', { class: 'askai' }, btn([svg('spark'), text], () => recommend(c), '', { id: 'recommend', disabled: !ranked.length }), h('span', { class: 'sub' }, t('compare.sends')))
  if (a?.busy) return h('div', { class: 'advice', role: 'status' }, h('div', { class: 'thinking' }, spin(), h('b', {}, t('compare.thinking', { n: ranked.length }))), btn(t('common.stop'), stop))
  if (a?.says?.length) {
    const old = a.stamp !== x.stamp
    return h('div', { class: 'advice said1' }, h('div', { class: 'why' }, h('h2', {}, svg('spark'), t('compare.advice')), h('p', {}, a.says.map(readable).join(' ')), a.cautions?.length > 0 && h('p', { class: 'wait' }, a.cautions.map(readable).join(' ')), old && h('p', { class: 'late' }, t('compare.advice_old'))),
      h('div', { class: 'acts' }, btn(t('compare.advice_close'), stop, 'quiet'), old ? btn([svg('refresh'), t('compare.advice_again')], () => recommend(c), '', { id: 'recommend' }) : btn(t('compare.advice_take'), () => { c.picks = new Map(a.picks.map((p) => [p.line_id, p.asked_id])); rethink(c) }, '', { id: 'take-advice' })))
  }
  return h('div', { class: 'advice' }, h('div', {}, ranked.length ? h('ol', {}, ranked.map((s) => h('li', {}, h('span', { class: 'rank' + (s.rank === 1 ? ' first' : '') }, s.rank), h('span', { class: 'why' }, h('b', { class: 'clip', title: s.name }, s.name), h('span', { class: 'sub' }, s.reasons.map(says).join(', ')))))) : h('p', { class: 'sub' }, t('compare.no_rank')),
    a && h('p', { class: a.failed ? 'late' : 'wait', style: 'margin-top:4px' }, a.failed ?? t('compare.by_rules'))), ask(a ? t('compare.advice_again') : t('compare.recommend')))
}

// ---------- the table ----------
function priceCell(c, line, s, k) {
  if (!k || k.state !== 'price') return h('div', { class: 'nope' }, k?.state === 'declined' ? t('compare.declined', { reason: code('decline', k.declined) }) : t('compare.no_price'))
  const on = c.picks.get(line.id) === k.asked_id, value = k.value == null ? null : plainMoney(k.value, c.data.base)
  const small = [k.days != null && t('item.in_days', { n: k.days }), k.quality && k.quality !== 'unknown' && code('quality', k.quality)].filter(Boolean).join(', ')
  return [h('button', { class: 'pick', type: 'button', 'aria-pressed': on, 'data-line': line.id, 'data-asked': k.asked_id, 'aria-label': [line.name, s.name, value ?? t('compare.needs_rate'), k.cheapest && t('compare.least'), small].filter(Boolean).join(', '), onclick: () => choose(c, [[line.id, k.asked_id]], !on) },
    h('span', { class: 'p' }, k.free ? t('compare.free') : value ?? h('span', { class: 'late' }, t('compare.needs_rate')), k.cheapest && h('span', { class: 'least' }, t('compare.least'))),
    h('span', { class: 'sub num' }, price(k.price, k.currency), k.unit_differs && h('b', { class: 'late' }, ` ${t('compare.unit', { qty: qty(k.qty, k.unit) })}`)), h('span', { class: 'sub' }, small || ' '), h('span', { class: 'tick' }, svg('check', 13))),
  k.was?.length > 0 && wasMark(k.was.map((w) => ({ ...w, field: '' })), '')]
}
/** An amount in the currency everything is compared in, which stands above the table already. */
const plainMoney = (v, currency) => new Intl.NumberFormat(lang, { minimumFractionDigits: digitsOf(currency), maximumFractionDigits: digitsOf(currency) }).format(Number(v))

function versus(c) {
  const x = c.data, shown = x.suppliers.map((s, i) => ({ s, i })).filter(({ s }) => !s.hidden)
  const open = (lines, s, i) => lines.filter((l) => l.cells[i]?.state === 'price').map((l) => [l.id, s.asked_id])
  const allBtn = (lines, s, i, text) => {
    const pairs = open(lines, s, i), on = pairs.length > 0 && pairs.every(([l, a]) => c.picks.get(l) === a)
    return link(text, () => choose(c, pairs, !on), { 'aria-pressed': on, 'aria-label': `${s.name}, ${text}`, disabled: !pairs.length })
  }
  const gears = new Set(x.lines.map((l) => l.gear))
  let gear = null
  const rows = x.lines.flatMap((l) => {
    const band = gears.size > 1 && l.gear !== gear && h('tr', { class: 'gear' }, h('td', { class: 'what' }, h('b', {}, l.gear || t('compare.no_gear'))), shown.map(({ s, i }) => h('td', {}, allBtn(x.lines.filter((o) => o.gear === l.gear), s, i, t('compare.all_gear')))))
    gear = l.gear
    return [band, h('tr', { 'data-id': l.id, class: c.changed.has(l.id) ? 'changed' : null }, h('td', { class: 'what' }, h('button', { class: 'link clip', type: 'button', title: l.name, 'aria-expanded': false, onclick: (e) => pricesNote(e.currentTarget, { part_id: l.part_id, number: l.number, maker: l.maker }) }, l.name),
      h('div', { class: 'sub num' }, [l.number, qty(l.qty, l.unit)].filter(Boolean).join(', ')), c.changed.has(l.id) && h('div', { class: 'late sub strong' }, t('compare.line_changed'))), shown.map(({ s, i }) => h('td', { class: 'cell' }, priceCell(c, l, s, l.cells[i]))))]
  }).filter(Boolean)
  return h('div', { class: 'table versus', id: 'versus', tabindex: 0, role: 'region', 'aria-label': t('compare.title') }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'what' }, t('compare.items', { n: x.lines.length })), shown.map(({ s, i }) => h('th', { 'data-id': `asked-${s.asked_id}` },
    h('span', { class: 'firm' }, h('span', { class: 'rank' + (s.rank === 1 ? ' first' : '') }, s.rank ?? '-'), h('span', { class: 'clip', title: s.name }, s.name), icoBtn('hide', t('compare.hide', { name: s.name }), () => hideSupplier(c, s, true))),
    h('span', { class: 'all' }, s.total_base == null ? money(s.total, s.currency) : money(s.total_base, x.base)),
    h('span', { class: 'sub meta' }, [s.currency !== x.base && s.total_base != null && money(s.total, s.currency), s.days != null && t('item.in_days', { n: s.days }), s.valid_until && !s.expired && t('compare.valid', { date: shortDate(s.valid_until) })].filter(Boolean).join(', '), s.expired && h('b', { class: 'late' }, ' ', t('quotes.expired'))),
    allBtn(x.lines, s, i, t('compare.all'))))) ), h('tbody', {}, rows)))
}
async function hideSupplier(c, s, hidden) {
  if (hidden) for (const [line, asked] of [...c.picks]) if (asked === s.asked_id) c.picks.delete(line)
  await act(() => call('compare.hide', { asked_id: s.asked_id, hidden }))
}

// ---------- from the choice to orders ----------
function ordersWin(c) {
  const picks = picksOf(c).map((p) => ({ ...p, qty: Number(c.data.lines.find((l) => l.id === p.line_id).qty) }))
  const stamp = c.data.stamp, start = JSON.stringify(picks)
  let plan = null, old = false, wrong = null
  const args = () => ({ id: c.id, charges: c.charges, picks, stamp })
  const fields = new Map()
  const ask = feed(() => call('orders.plan', args()), (r, e) => { if (blank()) return; old = false; wrong = e ? errText(e) : null; if (r) plan = r; win.draw() })
  // Without a quantity the server would take all of the quote.
  const blank = () => picks.some((p) => p.qty == null)
  const qtyField = (l) => {
    const p = picks.find((k) => k.line_id === l.line_id)
    if (!fields.has(l.line_id)) fields.set(l.line_id, numInput(p.qty, (v) => { p.qty = asNumber(v); old = true; yes.disabled = true; if (blank()) { wrong = t('bad.qty'); win.draw() } else ask() }, { 'aria-label': t('compare.qty_of', { name: l.name }) }))
    return fields.get(l.line_id)
  }
  const yes = doBtn(t('compare.make_orders'), async () => {
    const r = await act(() => call('orders.from_quotes', args()))
    if (!r) return
    if (r.changed) {
      c.changed = new Set(r.changed)
      await win.close(true)
      await rethink(c)
      return say(t('compare.changed'), { error: true, ms: 7000 })
    }
    await win.close(true)
    const set = chosenOf('orders')
    set.clear(); r.orders.forEach((id) => set.add(id))
    delete FILTERS.orders
    c.picks = new Map()
    await go(`orders/${r.orders[0]}`)
    say(t('compare.made', { n: r.orders.length }))
  }, 'main', { id: 'orders-go', disabled: true })
  const win = openWin({
    title: () => t('compare.make_orders'), w: 640, dirty: () => JSON.stringify(picks) !== start,
    body: () => [wrong && h('div', { class: 'trouble', role: 'alert' }, h('span', {}, wrong)), !plan ? !wrong && h('div', { class: 'load' }, spin(), t('common.loading')) : plan.orders.map((o) => h('section', { class: 'plan', 'data-id': `asked-${o.asked_id}` },
      h('header', {}, h('h2', { class: 'clip' }, o.supplier.name), o.needs_approval && state(code('flag', 'needs_approval'), 'wait'), h('span', { class: 'gap' }), h('b', { class: 'num' }, money(o.sum.total, o.sum.currency))),
      h('div', { class: 'table edit' }, h('table', {}, h('tbody', {}, o.lines.map((l) => h('tr', { 'data-id': l.line_id }, h('td', { class: 'w-name' }, h('span', { class: 'name', title: l.name }, l.name)), h('td', { class: 'w-qty' }, qtyField(l)), h('td', { class: 'w-unit' }, l.unit), h('td', { class: 'num' }, price(l.price, o.sum.currency)), h('td', { class: 'num w-amount' }, money(l.amount, o.sum.currency))))))),
      h('p', { class: 'sub num parts1' }, [Number(o.sum.discount_amount) !== 0 && t('item.sum_discount', { sum: money(o.sum.discount_amount, o.sum.currency) }), Number(o.sum.freight) !== 0 && t('item.sum_freight', { sum: money(o.sum.freight, o.sum.currency) }), Number(o.sum.packing) !== 0 && t('item.sum_packing', { sum: money(o.sum.packing, o.sum.currency) })].filter(Boolean).join(', ')))),
      plan?.left_out > 0 && h('p', { class: 'wait' }, t('compare.left_out', { n: plan.left_out }))],
    foot: () => { yes.disabled = old || !!wrong || !plan?.orders.length; return [plan && h('span', { class: 'sub' }, t('compare.plan_note', { n: plan.orders.length })), h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), yes] },
  })
  ask()
}

function drawCompare(c) {
  const x = c.data, s = x.sum, n = c.picks.size, hidden = x.suppliers.filter((k) => k.hidden), firms = new Set(c.picks.values()).size
  const missing = x.rates.some((r) => r.rate == null)
  const why = !x.can_order ? t('compare.cannot_order') : n === 0 ? t('compare.pick_first') : null
  return [h('div', { class: 'top' }, icoBtn('back', t('compare.back'), () => go(`quotes/${c.id}`)), h('h1', {}, t('compare.title')), h('span', { class: 'sub clip num' }, [`${x.number} ${x.ship.name}`, x.needed && t('compare.needed', { date: date(x.needed) })].filter(Boolean).join(', '))),
    h('div', { class: 'cmp' }, h('div', { class: 'how' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'charges', checked: c.charges, onchange: (e) => { c.charges = e.target.checked; rethink(c) } }), t('compare.charges')),
      h('span', { class: 'check' }, h('span', { class: 'sub' }, t('item.base')), h('b', {}, x.base)),
      x.rates.length > 0 && h('span', { class: 'check' }, h('span', { class: 'sub' }, t('compare.rates')), c.fetching ? [spin(), t('compare.fetching')] : x.rates.map((r) => (r.rate == null ? h('b', { class: 'late' }, t('compare.rate_missing', { currency: r.currency })) : h('span', { class: 'num' }, `${r.currency} 1 = ${plain(r.rate)}`, h('span', { class: 'sub' }, ` ${r.by_hand ? t('compare.by_hand') : date(r.date)}`)))),
        !c.fetching && link(missing ? t('compare.rate_write') : t('compare.rate_edit'), () => rateWin(c), { id: 'rates' })),
      hidden.length > 0 && link(t('compare.hidden', { n: hidden.length }), (e) => menu(e.currentTarget, hidden.map((k) => [t('compare.show', { name: k.name }), () => hideSupplier(c, k, false)])), { 'aria-expanded': false })),
    adviceBox(c), versus(c),
    h('div', { class: 'foot' }, h('div', { class: 'tally' + (c.stale ? ' old' : ''), role: 'status' }, h('span', {}, t('compare.lines'), ' ', h('b', {}, `${comma(n)}/${comma(x.lines.length)}`)), n > 0 && [h('span', {}, h('b', {}, t('compare.firms', { n: firms }))), h('span', {}, t('compare.sum'), ' ', h('b', {}, money(s.total_base, x.base))),
      s.saving != null && firms > 1 && (Number(s.saving) >= 0 ? h('span', { class: 'go strong' }, t('compare.saving', { sum: money(s.saving, x.base) })) : h('span', { class: 'late strong' }, t('compare.more', { sum: money(s.saving.replace('-', ''), x.base) }))),
      s.freight_note && h('span', { class: 'sub' }, t('compare.freight_note'))], why && h('span', { class: 'sub' }, why)),
    h('div', { class: 'acts' }, btn(t('compare.cheapest'), () => rethink(c, true), '', { id: 'cheapest' }), btn(t('compare.make_orders'), () => ordersWin(c), 'main', { id: 'make-orders', disabled: !!why || c.stale }))))]
}

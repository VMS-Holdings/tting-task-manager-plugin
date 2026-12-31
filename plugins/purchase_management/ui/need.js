// What is running short: how much to order, the lowest and highest stock, and why.
const NEED = { show: 'short', category: '', days: null, qty: new Map() }
const dayAfter = (n) => addDays(S.today, n)

SCREENS.need = {
  async read() {
    NEED.days ??= (await viewOf('need_days')) || 30
    return call('need.list', { show: NEED.show, category: NEED.category, days: NEED.days })
  },
  draw(d) {
    if (!d.n.all && !d.n.snoozed) return emptyState(t('need.no_rules'), t('need.no_rules_body'), S.empty ? [btn(t('sample.load'), (e) => loadSample(e.currentTarget), 'fill', { id: 'load-sample' }), btn(t('orders.add_items'), () => go('items'))] : [btn(t('need.set_in_items'), () => go('items'), 'fill')], truck())
    const wanted = d.rows.filter((r) => needQty(r) > 0 && r.vendor_id)
    return [needBar(d, wanted), d.no_vendor > 0 && h('div', { class: 'banner' }, t('need.no_vendor_n', { n: d.no_vendor })),
      !d.rows.length ? emptyState(t(NEED.show === 'short' && !NEED.category ? 'need.none' : 'nothing_found'), null, [btn(t('need.see_all'), () => needSet({ show: 'all', category: '' }))])
        : narrow() ? h('div', { class: 'linecards' }, d.rows.map(needCard)) : needTable(d)]
  },
}
const needSet = (change) => { Object.assign(NEED, change); return reload() }
/** What the person wrote over the counted quantity, until it is ordered. */
const needQty = (r) => NEED.qty.get(r.item_id) ?? r.qty

function needBar(d, wanted) {
  const days = h('input', { id: 'need-days', class: 'num', type: 'text', inputmode: 'numeric', maxlength: 3, value: NEED.days, 'aria-label': t('need.days_label'), onfocus: (e) => e.target.select(), onkeydown: (e) => { if (e.key === 'Enter') e.target.blur() }, onchange: (e) => {
    const n = KINDS.int.read(e.target.value)
    if (n == null || Number.isNaN(n) || n < 0 || n > 999) { e.target.value = NEED.days; return say(t('error.number'), { error: true }) }
    NEED.days = n
    TYPED.saved(e.target)
    run(() => call('view.set', { key: 'need_days', value: n }))
  } })
  const name = (k) => [t(`need.show_${k}`), h('span', { class: 'hint' }, comma(d.n[k]))]
  const shows = ['short', 'all', 'auto', 'manual', 'snoozed']
  const show = innerWidth < 760 ? h('select', { class: 'fit', 'aria-label': t('need.show'), onchange: (e) => needSet({ show: e.target.value }) }, shows.map((k) => h('option', { value: k, selected: NEED.show === k }, `${t(`need.show_${k}`)} ${comma(d.n[k])}`))) : seg(shows.map((k) => [k, name(k)]), NEED.show, (k) => needSet({ show: k }), t('need.show'))
  return h('div', { class: 'bar' }, whyBtn(t('need.order_all'), !wanted.length && t('need.none'), (e) => needOrder(NEED.category || NEED.show !== 'short' || NEED.qty.size ? wanted : null, e.currentTarget), 'fill', { id: 'order-all' }), show,
    d.categories.length > 1 && h('select', { class: 'fit', 'aria-label': t('fields.category'), onchange: (e) => needSet({ category: e.target.value }) }, ['', ...d.categories].map((c) => h('option', { value: c, selected: NEED.category === c }, c || t('catalog.every_category')))),
    h('span', { class: 'gap' }), h('label', { class: 'pair' }, t('catalog.for'), days, t('need.days')))
}
/** `rows` null: everything that is short. Orders go into the open draft of each vendor. */
async function needOrder(rows, button) {
  await run(async () => {
    const a = await call('need.order', { items: rows && rows.map((r) => ({ item_id: r.item_id, qty: needQty(r) })), days: NEED.days })
    rows ? rows.forEach((r) => NEED.qty.delete(r.item_id)) : NEED.qty.clear()
    if (!matchMedia('(prefers-reduced-motion: reduce)').matches && NEED.show === 'short') {
      for (const row of document.querySelectorAll('#page [data-need]')) if (!rows || rows.some((r) => String(r.item_id) === row.dataset.id)) row.classList.add('leaving')
      await new Promise((r) => setTimeout(r, 180))
    }
    const links = a.orders.flatMap((o, i) => [i ? ', ' : ' · ', link(o.number, () => { put('say'); openOrder(o.id) })])
    say(h('span', {}, t('need.ordered', { n: a.n }), links, a.no_vendor > 0 && ` · ${t('need.left', { n: a.no_vendor })}`), { undo: a.undo, ms: 10000 })
  }, button)
}

// ---------- the rows ----------
const ruleAt = (r, field) => ({ key: `rule:${r.item_id}:${field}`, value: r[field], save: async (now, force, was = r[field]) => { const a = await call('rules.set', { item_id: r.item_id, [field]: now ?? 0, ...(force ? {} : { was: { [field]: was } }) }); NEED.qty.delete(r.item_id); return a } })
const ruleField = (r, field) => [cell(ruleAt(r, field), 'qty', t('need.of', { what: t(`need.${field}`), name: r.name }), { class: 'num cell', onfocus: (e) => e.target.select() }), noteOf(ruleAt(r, field), 'qty')]
function qtyField(r) {
  return h('input', { class: 'num strong', type: 'text', inputmode: 'decimal', autocomplete: 'off', value: fmt.qty(needQty(r)), 'aria-label': t('need.of', { what: t('need.qty'), name: r.name }), onfocus: (e) => e.target.select(), onkeydown: (e) => { if (e.key === 'Enter') e.target.blur() }, onchange: (e) => {
    const n = KINDS.qty.read(e.target.value)
    if (Number.isNaN(n) || n < 0) { e.target.value = fmt.qty(needQty(r)); return say(t('error.number'), { error: true }) }
    n == null || n === r.qty ? NEED.qty.delete(r.item_id) : NEED.qty.set(r.item_id, n)
    TYPED.saved(e.target)
    drawAround(show)
  } })
}
function gaugeOf(r) {
  const most = Math.max(r.max ?? 0, r.min ?? 0, r.stock, 1), at = (n) => `${Math.max(0, Math.min(100, (n / most) * 100))}%`
  return h('span', { class: 'gauge' + (r.stock < r.min ? ' short' : ''), role: 'img', 'aria-label': t('need.gauge', { stock: fmt.qty(r.stock), min: fmt.qty(r.min) }) }, h('i', { style: `width:${at(r.stock)}` }), h('u', { style: `left:${at(r.min)}` }))
}
const needName = (r) => [h('button', { class: 'open two', type: 'button', onclick: () => openItem(r.item_id) }, r.name), h('span', { class: 'sub' }, [r.code, r.snoozed_to && r.snoozed_to > S.today && t('need.until', { day: fmt.day(r.snoozed_to) }), r.drafted > 0 && t('need.drafted', { qty: fmt.many(r.drafted, r.unit) })].filter(Boolean).join(' · ')), otherStock(r)]
/** What the inventory plugin says about the same item, when that is something else. */
function otherStock(r) {
  if (!r.other || r.other.stock === r.stock) return null
  return h('span', { class: 'sub' }, `${t('stock.elsewhere', { qty: fmt.qty(r.other.stock), day: fmt.day(r.other.day) })} `, link(t('stock.take_it'), () => run(async () => { await call('stock.count', { item_id: r.item_id ?? r.id, qty: r.other.stock }); say(t('stock.counted', { name: r.name, qty: fmt.many(r.other.stock, r.unit) })) }), { class: 'link hint' }))
}
const forecastOf = (r) => link(fmt.qty(r.forecast), () => forecastDialog(r, NEED.days ?? 30), { class: `link${r.forecast < 0 ? ' neg' : ''}`, 'aria-label': t('need.of', { what: `${t('stock.forecast')} ${fmt.qty(r.forecast)}`, name: r.name }) })
function needActs(r) {
  const qty = needQty(r)
  return h('span', { class: 'acts' }, r.vendor_id ? qty > 0 && btn(t('need.order'), (e) => needOrder([r], e.currentTarget), 'small', { 'aria-label': t('need.of', { what: t('need.order'), name: r.name }) }) : btn(t('need.pick_vendor'), () => mainVendor(r), 'small'),
    icoBtn('repeat', t(r.auto ? 'need.auto_on' : 'need.auto_off'), () => run(async () => { await call('rules.set', { item_id: r.item_id, auto: !r.auto }); say(t(r.auto ? 'need.auto_stopped' : 'need.auto_started')) }), { 'aria-pressed': !!r.auto }),
    icoBtn('clock', t('need.snooze'), (e) => snoozeMenu(e.currentTarget, r), { 'aria-haspopup': 'menu' }), icoBtn('info', t('need.why'), () => needInfo(r)))
}
const needTable = (d) => h('div', { class: 'box wide' }, h('table', { class: 'tbl need' }, h('thead', {}, h('tr', {}, h('th', {}, t('fields.item_id')), h('th', { class: 'gaugecell' }, h('span', { class: 'away' }, t('need.level'))), ['on_hand', 'forecast'].map((k) => h('th', { class: 'num' }, t(`stock.${k}`))), ['min', 'max', 'qty'].map((k) => h('th', { class: 'num' }, t(`need.${k}`))), h('th', {}, t('fields.vendor')), h('th', {}, h('span', { class: 'away' }, t('need.acts'))))),
  h('tbody', {}, d.rows.map((r) => h('tr', { 'data-id': r.item_id, 'data-need': true }, h('td', { class: 'name' }, needName(r)), h('td', { class: 'gaugecell' }, gaugeOf(r)), h('td', { class: 'num' }, fmt.many(r.stock, r.unit)), h('td', { class: 'num' }, forecastOf(r)), h('td', { class: 'num put' }, ruleField(r, 'min')), h('td', { class: 'num put' }, ruleField(r, 'max')), h('td', { class: 'num put' }, qtyField(r)), h('td', {}, h('span', { class: 'two' }, r.vendor || '-')), h('td', { class: 'num' }, needActs(r)))))))
const needCard = (r) => h('div', { class: 'item', 'data-id': r.item_id, 'data-need': true }, h('div', {}, needName(r)), gaugeOf(r), h('span', { class: 'hint' }, `${t('stock.on_hand')} ${fmt.many(r.stock, r.unit)}`, h('span', {}, `${t('stock.forecast')} `, forecastOf(r)), h('span', { class: 'clip' }, r.vendor)),
  h('div', { class: 'pairs three' }, ['min', 'max'].map((k) => h('div', { class: 'field' }, h('span', {}, t(`need.${k}`)), ruleField(r, k))), h('div', { class: 'field' }, h('span', {}, t('need.qty')), qtyField(r))), needActs(r))
function snoozeMenu(button, r) {
  const until = (day) => run(async () => { await call('rules.snooze', { item_id: r.item_id, until: day }); say(day ? t('need.snoozed', { name: r.name, day: fmt.day(day) }) : t('need.awake', { name: r.name }), day ? { act: [t('undo'), () => run(() => call('rules.snooze', { item_id: r.item_id, until: r.snoozed_to }))] } : {}) })
  menu(button, [{ text: t('need.day'), run: () => until(dayAfter(1)) }, { text: t('need.week'), run: () => until(dayAfter(7)) }, { text: t('need.month'), run: () => until(dayAfter(30)) },
    { text: t('need.pick_day'), icon: 'calendar', run: () => formDialog({ title: t('need.snooze'), ok: t('need.snooze'), fields: [{ key: 'day', label: t('need.until_label'), kind: 'day', value: dayAfter(14), required: true }], save: ({ day }) => until(day) }) },
    r.snoozed_to && { text: t('need.wake'), icon: 'undo', run: () => until('') }])
}
function mainVendor(r) {
  const vendor = pickField(t('fields.vendor'), null, findVendors, { make: vendorDialog })
  formDialog({ title: t('need.pick_vendor'), note: r.name, fields: [{ node: labelled(t('fields.vendor'), vendor.node) }], save: async () => { const v = vendor.get(); if (!v) throw new Error('error.nothing_chosen'); await call('items.save', { id: r.item_id ?? r.id, vendor_id: v.id }) } })
}

// ---------- why this much ----------
async function needInfo(r) {
  const days = NEED.days ?? 30
  let d
  try { d = await call('need.info', { item_id: r.item_id, days }) } catch (e) { return sayError(e) }
  const { path } = d, wants = { basis: d.suggest.basis, pct: d.suggest.pct, daily: d.suggest.daily, min_days: d.suggest.min_days, gap_days: d.suggest.gap_days }
  let got = d.suggest, turn = 0, timer
  const out = h('div', { class: 'suggested', role: 'status' }), vendors = h('div', {})
  const ok = btn(t('need.take'), () => run(async () => { await call('rules.set', { item_id: r.item_id, min: got.min, max: got.max, ...wants }); close(); say(t('need.taken', { name: r.name, min: fmt.qty(got.min), max: fmt.qty(got.max) })) }, ok), 'fill', { id: 'dialog-ok' })
  const paint = () => {
    ok.disabled = got.none
    own.hidden = wants.basis !== 'own'
    out.replaceChildren(...(got.none ? [h('p', { class: 'why' }, t('need.no_use'))] : [h('dl', { class: 'sum' }, h('dt', {}, t('need.min')), h('dd', {}, h('b', {}, fmt.many(got.min, r.unit))), h('dt', {}, t('need.max')), h('dd', {}, h('b', {}, fmt.many(got.max, r.unit)))), pill({ shorter: 'late', same: 'wait', longer: 'done' }[got.covers], t(`need.covers_${got.covers}`))]))
  }
  const count = () => { clearTimeout(timer); timer = setTimeout(async () => { const mine = ++turn; try { const a = await call('need.suggest', { item_id: r.item_id, ...wants }); if (mine === turn) { got = a; paint() } } catch (e) { sayError(e) } }, 300) }
  const num = (key, kind, label) => h('input', { class: 'num', type: 'text', inputmode: 'decimal', autocomplete: 'off', 'aria-label': label, value: KINDS[kind].write(wants[key]), oninput: (e) => { const n = KINDS[kind].read(e.target.value); e.target.toggleAttribute('aria-invalid', Number.isNaN(n)); if (!Number.isNaN(n)) { wants[key] = n ?? 0; count() } } })
  const own = h('label', { class: 'pair' }, t('need.daily'), num('daily', 'qty', t('need.daily')), r.unit)
  const step = (label, value, cls = '') => h('li', { class: cls }, h('span', {}, label), h('span', { class: 'num' }, value))
  const plus = (n) => `+ ${t('need.n_days', { n })}`
  const { close } = dialog({
    title: r.name, big: true, foot: [ok, btn(t('close'), () => close(), 'quiet')],
    body: [h('div', { class: 'halves' }, h('section', {}, h('h3', {}, t('need.path')), h('ul', { class: 'path' }, step(t('day.today'), fmt.day(path.today), 'day'), step(t('fields.deadline'), fmt.day(path.deadline), 'day'), step(t('need.lead'), plus(path.lead_days)), step(t('need.arrives'), fmt.day(path.arrival), 'day'), step(t('need.horizon'), plus(path.days)), step(t('need.counted_to'), fmt.day(path.until), 'day'))),
      h('section', {}, h('h3', {}, t('need.min_max')), h('div', { class: 'field' }, h('span', {}, t('catalog.basis')), h('div', { class: 'pair' }, h('select', { 'aria-label': t('catalog.basis'), onchange: (e) => { wants.basis = e.target.value; paint(); count() } }, [...BASES, 'own'].map((b) => h('option', { value: b, selected: b === wants.basis }, t(`basis.${b}`)))), num('pct', 'int', t('catalog.pct')), '%')), own,
        h('label', { class: 'pair' }, h('span', { class: 'gap' }, t('need.min_days')), num('min_days', 'int', t('need.min_days')), t('need.days')), h('label', { class: 'pair' }, h('span', { class: 'gap' }, t('need.gap_days')), num('gap_days', 'int', t('need.gap_days')), t('need.days')), out)), vendors],
  })
  const paintVendors = (list) => vendors.replaceChildren(h('h3', {}, t('need.vendors')), list.length ? h('div', { class: 'box wide' }, h('table', { class: 'tbl' }, h('thead', {}, h('tr', {}, h('th', {}, t('fields.vendor')), h('th', { class: 'num' }, t('fields.price')), h('th', { class: 'num' }, t('prices.min_qty')), h('th', { class: 'num' }, t('need.lead')), h('th', {}, t('need.last_day')), h('th', {}, h('span', { class: 'away' }, t('need.acts'))))),
    h('tbody', {}, list.map((v) => h('tr', { 'data-id': `v${v.vendor_id}` }, h('td', {}, v.vendor), h('td', { class: 'num' }, fmt.moneyPrice(v.price)), h('td', { class: 'num' }, fmt.qty(v.min_qty)), h('td', { class: 'num' }, t('need.n_days', { n: v.lead_days })), h('td', {}, fmt.day(v.last_day)), h('td', { class: 'num' }, v.main ? pill('done', t('need.main')) : btn(t('need.make_main'), () => run(async () => { await call('items.save', { id: r.item_id, vendor_id: v.vendor_id }); paintVendors((await call('need.info', { item_id: r.item_id, days })).vendors) }), 'small'))))))) : h('p', { class: 'hint' }, t('need.no_prices')))
  paint()
  paintVendors(d.vendors)
}
/** The stock of the days to come, as steps, and what changes it. */
async function forecastDialog(r, days) {
  const item_id = r.item_id ?? r.id
  let d
  try { d = await call('need.forecast', { item_id, days }) } catch (e) { return sayError(e) }
  const { close } = dialog({ title: t('need.forecast_of', { name: r.name }), big: true, body: [h('div', { id: 'forecast' }),
    h('table', { class: 'lines' }, h('thead', {}, h('tr', {}, h('th', {}, t('need.when')), h('th', {}, t('need.what')), h('th', { class: 'num' }, t('need.change')), h('th', { class: 'num' }, t('need.after')))), h('tbody', {}, d.points.map((p) => h('tr', {}, h('td', {}, fmt.near(p.day)), h('td', {}, t(`need.why_${p.why}`), p.ref && h('span', { class: 'hint' }, ` ${p.ref}`)), h('td', { class: 'num' }, p.why === 'stock' ? '' : `${p.change > 0 ? '+' : ''}${fmt.qty(p.change)}`), h('td', { class: `num${p.qty < 0 ? ' neg' : ''}` }, fmt.many(p.qty, d.unit))))))],
  foot: [btn(t('close'), () => close(), 'fill', { id: 'dialog-ok' })] })
  const box = byId('forecast')
  box.append(stepChart(d.points, r.min, addDays(S.today, days), box.clientWidth || 600))
}
function stepChart(points, min, until, width) {
  const height = 180, left = 44, bottom = 22, all = [...points.map((p) => p.qty), 0, min ?? 0]
  const [low, high] = [Math.min(...all), Math.max(...all, 1000)], span = Math.max(1, daysTo(until))
  const x = (day) => left + (Math.min(span, Math.max(0, daysTo(day))) / span) * (width - left - 12), y = (n) => 20 + ((high - n) / (high - low)) * (height - bottom - 30)
  const line = points.map((p, i) => (i ? `H${x(p.day)}V${y(p.qty)}` : `M${x(p.day)} ${y(p.qty)}`)).join('') + `H${width - 12}`
  const span1 = h('div')
  const mark = (n) => `<line class="grid" x1="${left}" x2="${width - 12}" y1="${y(n)}" y2="${y(n)}"/><text x="${left - 6}" y="${y(n) + 4}" text-anchor="end">${fmt.qty(n)}</text>`
  span1.innerHTML = `<svg class="chart steps" viewBox="0 0 ${width} ${height}" role="img">${[...new Set([low, 0, high])].map(mark).join('')}${min ? `<line class="least" x1="${left}" x2="${width - 12}" y1="${y(min)}" y2="${y(min)}"/><text x="${width - 12}" y="${y(min) - 5}" text-anchor="end">${t('need.min')}</text>` : ''}<path class="line1" d="${line}"/>${points.map((p) => `<circle class="dot" cx="${x(p.day)}" cy="${y(p.qty)}" r="3.5"/>`).join('')}<text x="${left}" y="${height - 4}">${fmt.day(S.today)}</text><text x="${width - 12}" y="${height - 4}" text-anchor="end">${fmt.day(until)}</text></svg>`
  span1.firstChild.setAttribute('aria-label', t('need.chart'))
  return span1
}

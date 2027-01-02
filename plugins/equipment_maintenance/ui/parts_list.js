// Spare parts: the list, the open part, its form, stock coming in and going out, and what should be ordered.
const spares = { mode: 'split', stock: [], places: [], types: [], assets: [], vendors: [], bins: [], picks: new Set(), sort: ['name', 1], shown: 100, tab: 'details', trash: false, open: true, all: false }
const HIGH = ['high', 'top']
const stockMark = (p) => h('span', { class: 'stock num' + (p.short || p.stock <= 0 ? ' red' : '') }, (p.short || p.stock <= 0) && svg('low', 13), qty(p.stock, p.unit), p.short && h('span', { class: 'unseen' }, t('parts.short')))
const partPlace = (p) => [nameOf('locations', p.location), p.bin].filter(Boolean).join(' · ')
const partFilters = () => [spares.stock, spares.types, spares.places, spares.assets, spares.vendors, spares.bins]
function foundParts() {
  const m = spares, words = U.words.parts ?? '', any = (kept, ids) => !kept.length || ids.some((x) => kept.includes(x))
  return byName(S.parts.filter((p) => (!m.stock.length || (m.stock.includes('short') && p.short) || (m.stock.includes('have') && p.stock > 0) || (m.stock.includes('none') && p.stock <= 0)) && any(m.types, p.types) && any(m.places, [p.location]) && any(m.assets, p.assets) && any(m.vendors, [p.vendor]) && any(m.bins, [p.bin]) &&
    has(words, p.name, p.code, p.vendor_code, partPlace(p), nameOf('vendors', p.vendor), p.types.map((x) => nameOf('part_types', x)), p.assets.map((x) => assetOf(x)?.name))))
}
const partMenu = () => moreBtn([{ text: t('assets.import'), icon: 'in', act: () => FORMS.import('parts') }, others.items.length > 0 && { text: t('parts.from_stock'), icon: 'parts', act: takeStock }])
VIEWS.parts = {
  head() {
    askStock()
    const m = spares, again = () => { m.shown = 100; redraw() }, bins = [...new Set(S.parts.map((p) => p.bin).filter(Boolean))].sort(sorter())
    const views = modes('parts', m)
    return [headBar('parts', { views, make: [t('parts.new'), () => FORMS.part({})], extra: S.parts.length > 0 && partMenu() }),
      S.parts.length > 0 && filterBar('parts', partFilters(), h('button', { class: 'chip', type: 'button', id: 'low', 'aria-pressed': m.stock.includes('short'), onclick: () => { m.stock.includes('short') ? m.stock.splice(m.stock.indexOf('short'), 1) : m.stock.push('short'); again() } }, svg('low', 14), t('parts.short')),
        filterChip(t('parts.stock'), 'parts', [['have', t('parts.have')], ['none', t('parts.out')]].map(([id, text]) => ({ id, text })), m.stock, again), filterChip(t('assets.types'), 'list', optionsOf('part_types'), m.types, again), filterChip(t('common.location'), 'pin', optionsOf('locations'), m.places, again), filterChip(t('common.asset'), 'assets', assetOptions(), m.assets, again), filterChip(t('common.vendor'), 'orders', optionsOf('vendors'), m.vendors, again), bins.length > 0 && filterChip(t('parts.bin'), 'table', bins.map((b) => ({ id: b, text: b })), m.bins, again))]
  },
  body() {
    const m = spares, gone = trashLines(m, S.trash.parts, t('parts.trash'), restorePart)
    if (!S.parts.length) return h('div', { class: 'box alone' }, h('div', { class: 'scroll' }, nothing('bearing', t('parts.empty'), t('parts.empty_text'), btn(t('parts.new'), () => FORMS.part({}), 'main tall'), btn(t('assets.import'), () => FORMS.import('parts'), 'tall'), others.items.length > 0 && btn(t('parts.from_stock'), takeStock, 'tall'), !S.sample && sampleBtn()), gone))
    keepPicks(m, S.parts)
    const found = foundParts(), none = nothingFound(() => clearAll('parts', partFilters()))
    const bar = pickBar(m.picks, btn([svg('orders', 14), t('parts.make_order')], () => FORMS.order({ items: [...m.picks].map((part) => ({ part })) }), 'small line'), icoBtn('trash', t('common.delete'), () => deleteParts([...m.picks])))
    const strip = S.counts.to_order > 0 && h('button', { class: 'to-order', type: 'button', id: 'suggest', onclick: () => FORMS.drafts() }, svg('orders'), h('b', { class: 'gap' }, t('parts.to_order', { n: S.counts.to_order })), svg('right'))
    if (m.mode === 'table') return [strip && h('div', { class: 'strip-out' }, strip), found.length ? gridBox('part', partColumns(), found, m) : h('div', { class: 'box alone' }, none), m.picks.size > 0 && h('div', { class: 'under-table' }, bar)]
    return split('part', [strip, h('div', { class: 'scroll' }, found.length ? upTo(m, found, partRow) : none, gone), bar], partDetail)
  },
}
function partRow(p) {
  const on = p.assets.map((id) => assetOf(id)?.name).filter(Boolean)
  return listRow('part', p, { picks: spares.picks, cls: 'part-row', picture: picture(p, 'soft'), mid: [rowTitle(p, p.name), h('div', { class: 'sub cut' }, partPlace(p)), h('div', { class: 'who' }, h('span', { class: 'tiny cut' }, on.length > 1 ? t('common.and_more', { name: on[0], n: on.length - 1 }) : on[0] ?? t('parts.no_asset')), sampled(p))],
    end: [stockMark(p), ['medium', ...HIGH].includes(p.risk) && riskPill(p.risk)] })
}
const partColumns = () => [
  { id: 'name', text: t('common.name'), sort: (p) => p.name },
  { id: 'stock', text: t('parts.stock'), cell: stockMark, sort: (p) => p.stock, right: true },
  { id: 'free', text: t('parts.available'), cell: (p) => h('span', { class: p.available < 0 ? 'redtext' : '' }, qty(p.available, p.unit)), sort: (p) => p.available, right: true },
  { id: 'low', text: t('parts.low'), cell: (p) => num(p.low, 2), sort: (p) => p.low, right: true },
  { id: 'high', text: t('parts.high'), cell: (p) => num(p.high, 2), sort: (p) => p.high, right: true },
  { id: 'risk', text: t('parts.risk'), cell: (p) => riskPill(p.risk), sort: (p) => ['top', 'high', 'medium', 'low', 'none'].indexOf(p.risk) },
  { id: 'price', text: t('parts.price'), cell: (p) => money(p.price), sort: (p) => p.price, right: true },
  { id: 'code', text: t('common.code'), cell: (p) => p.code || '–', sort: (p) => p.code },
  { id: 'place', text: t('common.location'), cell: (p) => partPlace(p) || '–', sort: partPlace },
  { id: 'types', text: t('assets.types'), cell: (p) => namesOf('part_types', p.types) || '–', sort: (p) => namesOf('part_types', p.types) },
  { id: 'vendor', text: t('common.vendor'), cell: (p) => nameOf('vendors', p.vendor) || '–', sort: (p) => nameOf('vendors', p.vendor) },
]

function partDetail(p) {
  const m = spares
  return [
    h('div', { class: 'dhead' }, backBtn(), h('h2', {}, p.name, ' ', sampled(p)), btn([svg('plus', 14), t('parts.restock')], () => FORMS.stock(p.id, 1), 'line', { id: 'restock' }), btn([svg('edit', 14), t('common.edit')], () => FORMS.part(partValues(p)), '', { id: 'edit' }),
      moreBtn([{ text: t('parts.take'), icon: 'minus', act: () => FORMS.stock(p.id, -1) }, { text: t('parts.order_this'), icon: 'orders', act: () => FORMS.order({ items: [{ part: p.id }] }) }, { text: t('parts.use_in_work'), icon: 'work', act: () => FORMS.work({ parts: [{ part: p.id, qty: 1 }] }) }, { text: t('common.copy'), icon: 'copy', act: () => FORMS.part({ ...partValues(p), id: undefined, version: undefined, code: '', vendor_code: '', stock: 0, files: [] }) }, { text: t('common.delete'), icon: 'trash', danger: true, act: () => deleteParts([p.id]) }])),
    h('div', { class: 'tabrow' }, tabs([['details', t('assets.tab_details')], ['glance', t('assets.tab_glance')], ['history', t('assets.tab_history')]], m.tab, (id) => { m.tab = id; U.auto = false; redraw() })),
    h('div', { class: 'scroll', role: 'tabpanel' }, m.tab === 'details' ? partFacts(p) : m.tab === 'glance' ? partGlance(p) : partPast(p)),
  ]
}
const riskColor = (r) => HIGH.includes(r) ? 'red' : r === 'medium' ? 'amber' : ''
/** What the forecast says in one line. */
function forecastText(fc) {
  const by = fc.order_out ?? fc.order_low, more = fc.stock <= 0 ? t('parts.none_left') : fc.out ? t('parts.runs_out', { day: goodDay(fc.out) }) : fc.below ? t('parts.gets_low', { day: goodDay(fc.below) }) : null
  if (fc.risk === 'none' || !by) return [t('parts.no_risk', { n: fc.days_ahead }), null]
  return [daysFrom(by) <= 0 ? t('parts.order_today') : t('parts.order_until', { day: goodDay(by) }), more]
}
const forecastNote = (p) => { const [first, more] = forecastText(p.forecast), c = riskColor(p.forecast.risk); return h('div', { class: 'note ' + c }, svg(c ? 'warn' : 'reports'), h('span', { class: 'gap' }, h('b', {}, first), more && [' · ', more]), linkBtn(t('parts.see_forecast'), () => FORMS.forecast(p.id), { id: 'forecast' })) }
function partFacts(p) {
  const c = p.counts, m = spares
  const line = (text, n, cls = '', open = null, bad = false) => h(open ? 'button' : 'div', { type: open && 'button', class: cls, onclick: open }, h('span', { class: 'gap' }, text), h('span', { class: 'num' + (bad ? ' redtext' : '') }, qty(n, p.unit)), h('span', { class: 'go' }, open && svg('right', 14)))
  const uses = (state) => c[state] > 0 ? () => usedBy(p, state) : null
  return [
    h('div', { class: 'sec' }, forecastNote(p)),
    h('div', { class: 'sec stock-side' }, h('div', {}, h('div', { class: 'cap' }, t('parts.stock')), h('div', { class: 'lines stock-lines' },
      line(t('parts.stock'), c.stock, 'strong', null, p.short || c.stock < 0), line(t('part_state.assigned'), c.assigned, '', uses('assigned')),
      h('button', { type: 'button', 'aria-expanded': m.open, onclick: () => { m.open = !m.open; redraw() } }, h('span', { class: 'gap who' }, t('parts.committed')), h('span', { class: 'num' }, qty(c.committed, p.unit)), h('span', { class: 'go turn' }, svg('down', 14))),
      m.open && ['reserved', 'kitted', 'staged'].map((k) => line(t('part_state.' + k), c[k], 'in', uses(k))),
      line(t('parts.available'), c.available, 'strong', null, c.available < 0), line(t('parts.ordered'), c.ordered, '', c.ordered > 0 ? () => orderedIn(p) : null))),
    h('dl', { class: 'kv two' }, kv(t('parts.low'), p.low != null && qty(p.low, p.unit)), kv(t('parts.high'), p.high != null && qty(p.high, p.unit)), kv(t('parts.price'), p.price != null && money(p.price)), kv(t('parts.lead'), unitText(p.lead_days, 'day'), h('div', { class: 'tiny' }, t('parts.lead_' + p.lead_from))), kv(t('parts.risk'), riskPill(p.risk)), kv(t('parts.suggest'), p.suggest > 0 && linkBtn(qty(p.suggest, p.unit), () => FORMS.order({ items: [{ part: p.id }] }))))),
    h('div', { class: 'sec' }, h('dl', { class: 'kv' }, kv(t('common.location'), nameOf('locations', p.location)), kv(t('parts.bin'), p.bin), kv(t('assets.types'), namesOf('part_types', p.types)), kv(t('common.vendor'), nameOf('vendors', p.vendor)), kv(t('parts.vendor_code'), p.vendor_code), kv(t('common.code'), p.code))),
    h('div', { class: 'sec' }, h('h3', {}, t('parts.used_on')), p.assets.length ? h('div', { class: 'lines' }, p.assets.map(assetOf).filter(Boolean).map((a) => h('button', { type: 'button', 'data-id': 'asset' + a.id, onclick: () => go('assets', a.id) }, picture(a, 'small'), h('span', { class: 'cut gap' }, a.name), statePill(a, false)))) : h('p', { class: 'sub' }, t('parts.no_asset'))),
    p.about && h('div', { class: 'sec' }, h('h3', {}, t('common.about')), h('p', { class: 'pre' }, p.about)),
    h('div', { class: 'sec' }, h('h3', {}, t('common.files')), p.files.length ? h('div', { class: 'who wrap' }, fileTiles(p.files)) : h('p', { class: 'sub' }, t('assets.no_files'))),
    p.qr && h('div', { class: 'sec' }, h('h3', {}, 'QR'), pictureOf(p.qr)),
  ]
}
/** Reads the records one by one and lists those that count here. */
function pickedList(title, kind, ids, line, none) {
  let rows = null
  const win = openWindow({ title, kind: 'dialog', body: () => !rows ? [h('div', { class: 'wait' }), h('div', { class: 'wait' })] : rows.length ? h('div', { class: 'lines' }, rows) : h('p', { class: 'sub' }, none) })
  Promise.all(ids.slice(0, 60).map((id) => call('detail', { kind, id }).catch((e) => { console.error(e); return null }))).then((list) => { rows = list.filter(Boolean).map(line).filter(Boolean); if (WINDOWS.includes(win)) win.draw() })
}
const usedBy = (p, state) => pickedList(t('parts.works_in', { name: p.name, state: t('part_state.' + state) }), 'work', p.works.filter((id) => ['open', 'hold', 'doing'].includes(workOf(id)?.status)), (w) => {
  const n = w.parts.filter((x) => x.part === p.id && x.state === state).reduce((sum, x) => sum + x.qty, 0)
  return n > 0 && h('button', { type: 'button', 'data-id': 'work' + w.id, onclick: () => leaveTo('work', w.id) }, h('span', { class: 'gap' }, h('span', { class: 'cut' }, w.title), h('span', { class: 'tiny' }, `#${w.number} · ${t('work_status.' + w.status)}`)), h('b', { class: 'num' }, qty(n, p.unit)))
}, t('parts.nothing_now'))
const orderedIn = (p) => pickedList(t('parts.orders_of', { name: p.name }), 'order', p.orders.filter((id) => ['waiting', 'approved', 'partial'].includes(byIdIn(S.orders, id)?.status)), (o) => {
  const n = o.items.filter((x) => x.part === p.id).reduce((sum, x) => sum + Math.max(0, x.qty - x.got), 0)
  return n > 0 && h('button', { type: 'button', 'data-id': 'order' + o.id, onclick: () => leaveTo('orders', o.id) }, h('span', { class: 'gap' }, h('span', { class: 'cut' }, [o.number, nameOf('vendors', o.vendor)].filter(Boolean).join(' · ')), h('span', { class: 'tiny' }, o.due ? t('orders.due_by', { day: goodDay(o.due) }) : t('orders.no_due'))), orderPill(o.status), h('b', { class: 'num' }, qty(n, p.unit)))
}, t('parts.nothing_now'))
function partGlance(p) {
  const f = p.forecast, card = (text, d) => h('div', { class: 'mini' }, h('div', { class: 'tiny' }, text), h('b', {}, d ? goodDay(d) : '–'))
  return [h('div', { class: 'sec' }, h('header', {}, h('h3', {}, t('parts.forecast')), riskPill(f.risk)), forecastNote(p), h('div', { class: 'minis' }, card(t('parts.day_out'), f.out), card(t('parts.day_low'), f.order_low), card(t('parts.day_keep'), f.order_out))),
    h('div', { class: 'sec' }, h('header', {}, h('h3', {}, t('parts.by_month'))), barPlot({ key: 'used-' + p.id, height: 150, values: true, label: `${t('parts.by_month')}: ${p.months.map((x) => `${shortMonth(x.month)} ${num(x.used, 2)}`).join(', ')}`, bars: p.months.map((x) => ({ text: shortMonth(x.month), parts: [[x.used, 'var(--violet-mark)']] })) }))]
}
function partPast(p) {
  const from = (x) => {
    const text = [t('why.' + x.why), x.ref_text].filter(Boolean).join(' ')
    return x.ref == null || !['work', 'order', 'back'].includes(x.why) ? text : linkBtn(text, () => go(x.why === 'order' ? 'orders' : 'work', x.ref))
  }
  const works = p.works.map(workOf).filter(Boolean).sort((a, b) => b.created - a.created)
  return [h('div', { class: 'sec' }, h('h3', {}, t('parts.log')), p.log.length ? h('div', { class: 'wide-table' }, h('table', {}, h('thead', {}, h('tr', {}, [['common.date'], ['parts.why'], ['parts.change', 1], ['parts.left', 1], ['parts.unit_price', 1], ['common.note']].map(([k, r]) => h('th', { class: r ? 'right' : '' }, t(k))))),
      h('tbody', {}, p.log.slice(0, 300).map((x) => h('tr', { 'data-id': 'log' + x.id }, h('td', { class: 'num' }, when(x.at)), h('td', {}, from(x)), h('td', { class: 'right ' + (x.delta < 0 ? 'redtext' : 'greentext') }, (x.delta > 0 ? '+' : '') + num(x.delta, 2)), h('td', { class: 'right' }, num(x.stock, 2)), h('td', { class: 'right' }, money(x.price)), h('td', { class: 'wraps' }, x.note || '–')))))) : h('p', { class: 'sub' }, t('parts.no_log'))),
    h('div', { class: 'sec' }, h('h3', {}, t('parts.works')), works.length ? workLines(works, spares) : h('p', { class: 'sub' }, t('parts.no_works'))), h('div', { class: 'sec' }, storyBox('part', p))]
}
async function deleteParts(ids) {
  const list = ids.map(partOf).filter(Boolean)
  if (!list.length || !(await confirmAsk(t('parts.delete_title', { name: list[0].name, n: list.length }), t('parts.delete_body'), t('common.delete'), true))) return
  if (await act(() => call('part.delete', { ids }))) { spares.picks.clear(); say(t('parts.deleted', { n: list.length }), { act: [t('common.undo'), () => sameAsk((force) => act(() => call('part.restore', { ids, force_same: force })), t('parts.restore_anyway'))] }) }
}
const restorePart = async (x) => { const out = await sameAsk((force) => act(() => call('part.restore', { ids: [x.id], force_same: force })), t('parts.restore_anyway')); if (out) { say(t('assets.restored', { name: x.name })); go('parts', x.id) } }
/** `work(force)` may answer that the same part is there already. Then the person decides; false when they do not go on. */
async function sameAsk(work, word) {
  const out = await work(false)
  if (!out?.same) return out
  return await confirmAsk(t('parts.same_title'), out.same.map((x) => `${x.name} (${t('parts.same_' + x.by)})`).join('\n'), word) ? work(true) : false
}

const PART_KEYS = ['id', 'version', 'name', 'code', 'about', 'price', 'types', 'location', 'bin', 'stock', 'low', 'high', 'assets', 'vendor', 'vendor_code', 'lead', 'unit', 'art', 'files']
const partValues = (p) => structuredClone(Object.fromEntries(PART_KEYS.map((k) => [k, ownArt(p)[k]])))
FORMS.part = (given = {}, done = null) => {
  const usual = S.names.locations.find((x) => x.name === t('parts.usual_place'))?.id ?? null
  const v = { name: '', code: '', about: '', price: null, types: [], location: usual, bin: '', stock: 0, low: null, high: null, assets: [], vendor: null, vendor_code: '', lead: null, unit: t('parts.usual_unit'), art: '', files: [], ...given }
  const fresh = v.id == null
  if (fresh) { delete v.id; delete v.version }
  const first = structuredClone(v)
  const win = openForm({ title: t(fresh ? 'parts.form_new' : 'parts.form_edit'), v, need: ['name'], done: done ?? ((out) => { if (fresh && U.view === 'parts') go('parts', out.id) }),
    fields: (f) => [f.text('name', t('common.name'), { first: true }),
      h('div', { class: 'pair' }, f.pick('location', t('common.location'), () => optionsOf('locations'), { ...namePick('locations'), placeholder: t('parts.usual_place'), need: true }), f.text('bin', t('parts.bin'), { placeholder: t('parts.bin_example') })),
      h('div', { class: 'thirds' }, f.number('stock', t('parts.stock')), f.number('low', t('parts.low'), { min: 0 }), f.number('high', t('parts.high'), { min: 0 })),
      h('div', { class: 'thirds' }, f.text('unit', t('parts.unit'), { max: 20 }), f.number('price', t('parts.price'), { min: 0 }), f.number('lead', t('parts.lead'), { min: 0, step: 1, placeholder: t('parts.lead_auto') })),
      h('div', { class: 'pair' }, f.pick('vendor', t('common.vendor'), () => optionsOf('vendors'), namePick('vendors')), f.text('vendor_code', t('parts.vendor_code')), f.text('code', t('common.code')), f.many('types', t('assets.types'), () => optionsOf('part_types'), namePick('part_types'))),
      f.many('assets', t('parts.used_on'), assetOptions), f.area('about', t('common.about')), f.files('files', t('common.files')), artField(f)],
    save: async (x, force) => {
      if (x.low != null && x.high != null && x.high < x.low) { win.f.wrong.high = t('parts.high_low'); return false }
      if (x.location == null) x.location = usual ?? await makeName('locations', t('parts.usual_place'))
      if (fresh && x.stock == null) x.stock = 0
      return ownClash(await sameAsk((same) => call('part.save', { ...idsOf(changedOnly(x, first)), force, force_same: same }), t('parts.save_anyway')))
    } })
  return win
}
FORMS.stock = (id, sign = 1) => {
  const p = partOf(id)
  if (!p) return
  const v = { qty: null, price: null, note: '', files: [] }, after = h('span', { class: 'num' })
  const count = () => { after.textContent = t('parts.after', { from: qty(p.stock, p.unit), to: qty(p.stock + sign * (v.qty ?? 0), p.unit) }) }
  count()
  const win = openForm({ title: t(sign > 0 ? 'parts.restock_named' : 'parts.take_named', { name: p.name }), v, kind: 'dialog', need: sign > 0 ? ['qty'] : ['qty', 'note'], word: t(sign > 0 ? 'parts.restock' : 'parts.take'),
    fields: (f) => [h('div', { class: sign > 0 ? 'pair' : '' }, f.number('qty', t('parts.qty'), { min: 0, first: true, change: count, hint: after }), sign > 0 && f.number('price', t('parts.unit_price'), { min: 0, hint: t('parts.price_text') })), f.area('note', t('common.note'), { rows: 2, placeholder: sign > 0 ? '' : t('parts.take_example') }), f.files('files', t('common.files'))],
    save: (x) => {
      if (!(x.qty > 0)) { win.f.wrong.qty = t('parts.above_zero'); return false }
      return call('part.stock', { id, delta: sign * x.qty, price: x.price, note: x.note, files: x.files.map((y) => y.id) })
    }, done: () => say(t(sign > 0 ? 'parts.restocked' : 'parts.taken', { name: p.name, n: qty(v.qty, p.unit) })) })
  return win
}

/**
 * One draft for each vendor. Without `given` it holds the parts whose time has come. rows: [{ part, vendor, qty, price, risk, order_by }].
 */
FORMS.drafts = (given = null) => {
  let rows = given, busyNow = false
  const lines = () => (rows ?? []).filter((r) => r.on)
  const groups = () => { const by = new Map(); for (const r of rows) by.set(r.vendor, [...(by.get(r.vendor) ?? []), r]); return [...by] }
  const papers = () => new Set(lines().map((r) => r.vendor)).size
  const foot = h('span', { class: 'sub gap', role: 'status' }), make = h('button', { class: 'btn main tall', type: 'button', id: 'save', onclick: () => send() })
  const count = () => { foot.textContent = lines().some((r) => !(r.qty > 0)) ? t('parts.need_qty') : ''; make.disabled = busyNow || !lines().length || lines().some((r) => !(r.qty > 0)); make.replaceChildren(busyNow ? spin() : t('parts.make_drafts', { n: papers() })); for (const [vendor, list] of rows ? groups() : []) { const at = win?.box.querySelector(`[data-sum="${vendor ?? ''}"]`); if (at) at.textContent = money(list.filter((r) => r.on).reduce((sum, r) => sum + lineMoney(r.qty, r.price), 0)) } }
  async function send() {
    if (make.disabled) return
    busyNow = true; count()
    let last = null, n = 0
    try {
      for (const [vendor, list] of groups()) {
        const items = list.filter((r) => r.on)
        if (!items.length) continue
        last = await call('order.save', { vendor, due: null, note: '', items: items.map((r) => { const p = partOf(r.part); return { part: r.part, name: p?.name ?? '', vendor_code: p?.vendor_code ?? '', qty: r.qty, price: r.price } }), extras: [] })
        rows = rows.filter((r) => !items.includes(r))
        n++
      }
      spares.picks.clear()
      await load()
      await win.close(true)
      say(t('parts.drafts_made', { n }))
      if (last) leaveTo('orders', last.id)
    } catch (e) { sayError(e); await load() } finally { busyNow = false; if (WINDOWS.includes(win)) { win.draw(); count() } }
  }
  const row = (r) => {
    const p = partOf(r.part)
    return p && h('div', { class: 'draft-line', 'data-id': r.part }, h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('common.pick_named', { name: p.name }), onchange: (e) => { r.on = e.target.checked; count() } }), picture(p, 'soft small'),
      h('div', { class: 'gap' }, h('div', { class: 'cut strong' }, p.name), h('div', { class: 'tiny' }, [t('parts.stock_now', { n: qty(p.stock, p.unit) }), r.ordered > 0 ? t('parts.ordered_already', { n: qty(r.ordered, p.unit) }) : r.order_by && (daysFrom(r.order_by) <= 0 ? t('parts.order_today') : t('parts.order_until', { day: goodDay(r.order_by) }))].filter(Boolean).join(' · '))), r.risk && riskPill(r.risk),
      h('input', { class: 'input short', type: 'number', min: 0, step: 'any', inputmode: 'decimal', 'aria-label': t('parts.qty_of', { name: p.name }), value: r.qty ?? '', oninput: (e) => { r.qty = e.target.value === '' ? null : Number(e.target.value); count() } }), h('span', { class: 'sub unit' }, p.unit))
  }
  const win = openWindow({ title: t(given ? 'parts.drafts_given' : 'parts.drafts'), size: 'wide', submit: send, dirty: () => false,
    body: () => !rows ? [h('div', { class: 'wait' }), h('div', { class: 'wait' }), h('div', { class: 'wait' })] : !rows.length ? h('div', { class: 'empty' }, svg('done', 28), h('p', {}, t('parts.no_drafts'))) : [h('p', { class: 'sub' }, t('parts.drafts_text')), groups().map(([vendor, list]) => h('section', { class: 'draft' }, h('header', {}, h('h3', { class: 'gap' }, nameOf('vendors', vendor) || t('orders.no_vendor')), h('b', { class: 'num', 'data-sum': vendor ?? '' })), list.map(row)))],
    foot: () => [foot, btn(t('common.cancel'), () => win.close(), 'tall'), make] })
  count()
  if (!rows) call('suggest').then((out) => { rows = out.rows.map((r) => ({ ...r, on: r.qty > 0 })); if (WINDOWS.includes(win)) { win.draw(); count() } }, async (e) => { sayError(e); await win.close(true) })
  return win
}

const others = { items: [], at: null, fresh: true, asked: 0 }
/** Asked at most every ten minutes and never waited for. */
function askStock() {
  if (Date.now() - others.asked < 6e5) return
  others.asked = Date.now()
  call('others.stock').then((out) => { if (out && !out.off && Array.isArray(out.items)) { Object.assign(others, out); if (U.view === 'parts') redraw() } }, (e) => console.error(e))
}
function takeStock() {
  const on = new Set()
  let words = ''
  const win = openWindow({ title: t('parts.from_stock'), size: 'wide', dirty: () => false,
    body: () => {
      const found = others.items.filter((x) => has(words, x.name, x.detail, x.sku))
      return [h('div', { class: 'note' }, svg('warn'), h('span', {}, t('parts.from_stock_text'))), !others.fresh && h('p', { class: 'sub' }, t('parts.stock_from', { when: when(others.at) })),
        h('input', { class: 'input', type: 'text', 'aria-label': t('common.search'), placeholder: t('common.search'), value: words, oninput: (e) => { words = e.target.value; win.draw() } }),
        found.length ? h('div', { class: 'lines' }, found.slice(0, 300).map((x) => h('label', { 'data-id': x.id }, h('input', { type: 'checkbox', checked: on.has(x.id), onchange: (e) => { e.target.checked ? on.add(x.id) : on.delete(x.id); win.draw() } }), h('span', { class: 'gap' }, h('span', { class: 'cut' }, [x.name, x.detail].filter(Boolean).join(' · ')), h('span', { class: 'tiny' }, x.sku)), h('span', { class: 'num' }, t('parts.stock_now', { n: num(x.stock, 2) })), h('span', { class: 'num sub' }, x.price == null ? '–' : t('parts.bare_price', { n: num(x.price) }))))) : h('p', { class: 'sub' }, t('common.nothing_found'))]
    },
    foot: () => [gap(), btn(t('common.cancel'), () => win.close(), 'tall'), h('button', { class: 'btn main tall', id: 'save', type: 'button', disabled: !on.size, onclick: (e) => busy(e.currentTarget, async () => { const ids = [...on]; const out = await call('others.take_stock', { ids }), failed = out.failed ?? []; others.items = others.items.filter((x) => !on.has(x.id) || failed.some((y) => y.id === x.id)); await win.close(true); await load(); if (failed.length) say(`${out.ids.length ? t('parts.took', { n: out.ids.length }) + ' ' : ''}${t('parts.not_taken', { names: failed.slice(0, 3).map((x) => x.name.slice(0, 40)).join(', ') + (failed.length > 3 ? ' …' : ''), why: t(failed[0].why) })}`, { error: true, ms: 10000 }); else say(t('parts.took', { n: out.ids.length })) }) }, t('parts.take_over', { n: on.size }))] })
}

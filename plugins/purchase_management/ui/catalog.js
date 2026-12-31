// Putting items into an order from cards: how much to order is counted from what was used, and every card can be put in or changed.
const CATALOG = { id: null, on: true, set: {}, q: '', category: '', all: false, wants: new Map(), timer: null, busy: false }
const BASES = ['d7', 'd30', 'm3', 'm12', 'ly', 'ly_next', 'ly_next2', 'ly_quarter']
const MONTH_DAYS = 30.4375

SCREENS['orders.one.catalog'] = {
  async read(id) {
    if (CATALOG.id !== id) Object.assign(CATALOG, { id, on: true, set: {}, q: '', category: '', all: false, busy: false })
    const { on, set, q, category, all } = CATALOG
    const [cat, { order }] = await Promise.all([call('catalog.get', { order_id: id, on, ...set, q, category, all }), call('orders.get', { id })])
    return { cat, order }
  },
  draw({ cat, order }) {
    const fixed = order.locked || order.state === 'cancelled'
    return [h('div', { class: 'bar' }, backTo(`orders/${order.id}`, order.number), h('h1', {}, t('order.catalog')), h('span', { class: 'hint clip' }, order.vendor), searchBox('catalog-search', CATALOG.q, t('catalog.search'), (q) => { CATALOG.q = q })),
      fixed && h('div', { class: 'banner warn' }, t('catalog.fixed')),
      h('div', { class: 'catalog' }, catalogSide(cat, order, fixed), catalogCards(cat, order, fixed))]
  },
}
function catalogSet(change) {
  Object.assign(CATALOG, change)
  return reload()
}

// ---------- how much to suggest ----------
function catalogSide(cat, order, fixed) {
  const later = (field) => (e) => {
    clearTimeout(CATALOG.timer)
    CATALOG.busy = true
    byId('suggest-busy').hidden = false
    CATALOG.timer = setTimeout(() => catalogKeep(order, cat, { [field]: Math.max(0, Math.min(999, KINDS.int.read(e.target.value) || 0)) }), 500)
  }
  const num = (field, id, label) => h('input', { id, class: 'num', type: 'text', inputmode: 'numeric', maxlength: 3, autocomplete: 'off', value: cat[field], 'aria-label': label, onfocus: (e) => e.target.select(), oninput: later(field), onblur: (e) => { if (!e.target.value.trim()) e.target.value = 0 } })
  const why = fixed ? t('catalog.fixed') : order.state === 'order' ? t('error.line_fixed') : CATALOG.all ? t('catalog.why_all') : cat.total <= 0 && !cat.cards.some((c) => c.suggest > 0) ? t('catalog.nothing') : null
  return h('aside', { class: 'side', 'aria-label': t('catalog.suggest') },
    h('label', { class: 'pair' }, h('input', { id: 'suggest-on', type: 'checkbox', checked: CATALOG.on, onchange: (e) => catalogSet({ on: e.target.checked }) }), h('b', {}, t('catalog.suggest'))),
    CATALOG.on && [h('label', { class: 'pair' }, t('catalog.for'), num('days', 'suggest-days', t('catalog.days_label')), t('catalog.days')),
      h('div', { class: 'field' }, h('span', {}, t('catalog.basis')), h('div', { class: 'pair' }, h('select', { id: 'suggest-basis', 'aria-label': t('catalog.basis'), onchange: (e) => catalogKeep(order, cat, { basis: e.target.value }) }, [...BASES, 'forecast'].map((b) => h('option', { value: b, selected: b === cat.basis }, t(`basis.${b}`)))), num('pct', 'suggest-pct', t('catalog.pct')), '%')),
      h('div', { class: 'total' }, h('span', { class: 'pair' }, t('catalog.total'), h('span', { id: 'suggest-busy', hidden: !CATALOG.busy }, spin())), h('b', {}, CATALOG.all ? '-' : fmt.money(cat.total))),
      whyBtn(t('catalog.add_all'), why, (e) => run(async () => {
        await catalogPut(order.id)
        const a = await call('catalog.add_all', { order_id: order.id, basis: cat.basis, days: cat.days, pct: cat.pct })
        say(t('catalog.added', { n: a.n }), { undo: a.undo })
      }, e.currentTarget), 'fill', { id: 'add-all' })],
    h('hr'), h('div', { class: 'total' }, t('catalog.this_order'), h('b', {}, fmt.money(cat.order.total))), h('span', { class: 'hint' }, t('catalog.this_n', { n: cat.order.n })),
    h('hr'), h('label', { class: 'pair' }, h('input', { id: 'catalog-all', type: 'checkbox', checked: CATALOG.all, onchange: (e) => catalogSet({ all: e.target.checked }) }), t('catalog.all_items')),
    cat.categories.length > 1 && h('div', { class: 'cats', role: 'group', 'aria-label': t('fields.category') }, ['', ...cat.categories].map((c) => h('button', { type: 'button', 'aria-pressed': CATALOG.category === c, onclick: () => catalogSet({ category: c }) }, h('span', { class: 'clip' }, c || t('catalog.every_category'))))))
}
/** Each vendor remembers how its suggestions were counted. */
async function catalogKeep(order, cat, change) {
  Object.assign(CATALOG.set, change)
  try { await call('catalog.keep', { vendor_id: order.vendor_id, basis: cat.basis, days: cat.days, pct: cat.pct, ...CATALOG.set }) } catch (e) { sayError(e) }
  CATALOG.busy = false
  await reload()
}

// ---------- the cards ----------
/** The wanted amount shows at once; what was pressed quickly one after another is saved as one change. */
function catalogWant(order_id, item_id, qty, soon = 350) {
  CATALOG.wants.set(item_id, Math.max(0, qty))
  clearTimeout(CATALOG.saving)
  if (soon) drawAround(show)
  CATALOG.saving = setTimeout(async () => { try { await catalogPut(order_id) } catch (e) { sayError(e) } await reload() }, soon)
}
async function catalogPut(order_id) {
  clearTimeout(CATALOG.saving)
  const wants = [...CATALOG.wants]
  try {
    for (const [item_id, qty] of wants) await orderCall('catalog.set', { order_id, item_id, qty })
  } finally { for (const [id, qty] of wants) if (CATALOG.wants.get(id) === qty) CATALOG.wants.delete(id) }
}
function catalogCards(cat, order, fixed) {
  if (!cat.cards.length) {
    if (CATALOG.q || CATALOG.category) return emptyState(t('nothing_found'), null, [btn(t('orders.clear'), () => { const box = byId('catalog-search'); if (box) box.value = ''; TYPED.field = null; catalogSet({ q: '', category: '' }) })])
    if (CATALOG.on) return emptyState(t('catalog.nothing'), cat.no_use ? t('catalog.no_use', { n: cat.no_use }) : null, [btn(t('stock.use'), () => addUse()), btn(t('catalog.see_all'), () => catalogSet({ on: false }))])
    return emptyState(t('catalog.none'), null, [btn(t('catalog.all_items'), () => catalogSet({ all: true, on: false })), btn(t('catalog.read_prices'), () => openRead({ kind: 'prices', vendor_id: order.vendor_id }))])
  }
  return h('div', {}, h('div', { class: 'cards' }, cat.cards.map((c) => catalogCard(c, cat, order, fixed))), cat.more && h('p', { class: 'hint tail' }, t('catalog.part')))
}
function catalogCard(c, cat, order, fixed) {
  const has = CATALOG.wants.get(c.item_id) ?? c.in_order, want = (qty, soon) => catalogWant(order.id, c.item_id, qty, soon)
  const stepper = () => h('span', { class: 'stepper' }, h('button', { type: 'button', 'aria-label': t('catalog.less', { name: c.name }), onclick: () => want(has - 1000) }, svg('minus', 14)),
    h('input', { type: 'text', inputmode: 'decimal', 'aria-label': t('catalog.qty_of', { name: c.name }), value: fmt.qty(has), onfocus: (e) => e.target.select(), onkeydown: (e) => { if (e.key === 'Enter') e.target.blur() }, onchange: (e) => { const n = KINDS.qty.read(e.target.value); if (Number.isNaN(n)) { e.target.value = fmt.qty(has); return say(t('error.number'), { error: true }) } want(n ?? 0, 1) } }),
    h('button', { type: 'button', 'aria-label': t('catalog.more_of', { name: c.name }), onclick: () => want(has + 1000) }, svg('plus', 14)))
  const suggested = CATALOG.on && (c.suggest > 0 ? link(t(has > 0 ? 'catalog.suggested' : 'catalog.why', { qty: fmt.qty(c.suggest) }), () => catalogWhy(c, cat, order), { class: 'link hint' }) : has > 0 && h('span', { class: 'hint' }, t('catalog.suggests_none')))
  return h('article', { class: 'card' + (has > 0 ? ' in' : ''), 'data-id': c.item_id }, h('span', { class: 'first', 'aria-hidden': 'true' }, [...c.name][0]), h('h3', { class: 'two' }, link(c.name, () => openItem(c.item_id), { class: 'open' })), h('span', { class: 'hint' }, [c.code, fmt.moneyPrice(c.price)].filter(Boolean).join(' · ')),
    h('span', { class: 'hint stock' }, `${t('stock.on_hand')} ${fmt.many(c.stock, c.unit)} · `, h('span', { class: c.forecast < 0 ? 'neg' : '' }, `${t('stock.forecast')} ${fmt.qty(c.forecast)}`)),
    h('div', { class: 'foot' }, fixed ? h('span', {}, has > 0 && t('catalog.is_in', { qty: fmt.many(has, c.unit) })) : has > 0 ? h('span', { class: 'pair' }, stepper(), h('span', { class: 'hint' }, t('catalog.in'))) : btn(t('catalog.put', { qty: fmt.many(c.put, c.unit) }), () => want(c.put, 1), 'small'), suggested))
}
/** The counting behind one suggestion, step by step. */
function catalogWhy(c, cat, order) {
  const need = (c.per_month * cat.days * cat.pct) / MONTH_DAYS / 100, part = (label, value, cls = '') => h('li', { class: cls }, h('span', {}, label), h('b', { class: 'num' }, value))
  const steps = cat.basis === 'forecast' ? [part(t('stock.forecast'), fmt.many(c.forecast, c.unit)), part(t('catalog.times'), `× ${number(cat.pct)}%`)]
    : [part(t(`basis.${cat.basis}`), fmt.many(c.used, c.unit)), part(t('catalog.needs', { n: cat.days, pct: number(cat.pct) }), fmt.many(Math.round(need / 10) * 10, c.unit)), part(t('stock.on_hand'), `- ${fmt.qty(Math.max(0, c.stock))}`), part(t('stock.coming'), `- ${fmt.qty(Math.max(0, c.coming))}`)]
  const { close } = dialog({ title: c.name, body: [h('ul', { class: 'path' }, steps, part(t('catalog.suggest_up'), fmt.many(c.suggest, c.unit), 'day')), c.put > c.suggest && h('p', { class: 'hint' }, t('catalog.least', { qty: fmt.many(c.put, c.unit) }))],
    foot: [btn(t('catalog.put', { qty: fmt.many(c.put, c.unit) }), () => { close(); catalogWant(order.id, c.item_id, c.put, 1) }, 'fill', { id: 'dialog-ok' }), btn(t('close'), () => close(), 'quiet')] })
}

// 판매 관리: orders of every store, order sheets for suppliers, tracking numbers, and what is left of the money.
const SELL = { data: null, part: 'new', off: new Set(), buy: [], bought: new Set(), picks: {}, goods: null, lost: [], text: null, carrier: 'CJGLS', typed: {}, month: null, money: null, adStore: null, only: new Set() }

async function loadOrders() {
  SELL.data = await call('sell.orders')
  SELL.goodsOf = new Map(SELL.data.goods.map((g) => [g.id, g]))
}
/** One thing at a time per name; a failure is told and the orders are read again. */
async function sellAct(name, run) {
  if (SELL.busy) return null
  SELL.busy = name; draw()
  let r = null
  try { r = await run() ?? {} } catch (e) { toast(errorText(e), 'error') }
  await loadOrders().catch(() => {})
  SELL.busy = null
  draw()
  return r
}
const goodsOf = (o) => SELL.goodsOf.get(o.goods)
/** Stores the seller picked to look at. None picked: all, also the ones that left. */
const isSeen = (store) => { const on = STATE.stores.filter((s) => SELL.only.has(s.id)); return !on.length || on.some((s) => s.id === store) }
function pickStore(id) {
  SELL.only.has(id) ? SELL.only.delete(id) : SELL.only.add(id)
  if (STATE.stores.every((s) => SELL.only.has(s.id))) SELL.only.clear()
  draw()
}
const storeChips = () => STATE.stores.length > 1 && h('div', { class: 'chips', role: 'group', 'aria-label': t('sell.look_at') },
  h('button', { type: 'button', 'aria-pressed': String(STATE.stores.every((s) => !SELL.only.has(s.id))), 'data-k': 'see-all', onclick: () => { SELL.only.clear(); draw() } }, t('sell.all_stores')),
  STATE.stores.map((s) => h('button', { type: 'button', 'aria-pressed': String(SELL.only.has(s.id)), 'data-k': 'see-' + s.id, onclick: () => pickStore(s.id) }, tile(s.market), h('span', {}, s.name))))
const allIn = (k) => SELL.data.orders.filter((o) => k === 'sent' ? ['sent', 'done'].includes(o.state) : o.state === k)
const inPart = (k) => allIn(k).filter((o) => isSeen(o.store))
const chosenOrders = () => inPart('new').filter((o) => !o.claim && !SELL.off.has(o.id))
/** Coupang takes a whole box at a time, so its lines are chosen together. */
const sameBox = (o) => inPart('new').filter((x) => !x.claim && (x === o || o.box && x.box === o.box && x.store === o.store))
const soldAt = (x) => { const s = storeOf(x.store); return s ? marketName(x.market, s.name) : h('span', {}, marketName(x.market), h('span', { class: 'sub block' }, t('sell.gone'))) }
/** Under a thing sold at several stores: where. Two marketplaces may have a store of the same name, so the mark goes along. */
const whereLine = (market, name) => h('span', { class: 'block sub' }, marketName(market, name || undefined))
const orderName = (o) => o.option && o.option !== o.name ? `${o.name}, ${o.option}` : o.name
const orderCell = (o, extra) => [thumbSrc(goodsOf(o)?.thumb), h('span', {}, orderName(o), o.claim && h('span', { class: 'sub block' }, t('sell.claim')), extra && h('span', { class: 'sub block' }, extra))]
const waitingBox = (title) => [head(title), h('div', { class: 'body' }, spin())]

function sellNone() { return [head(t('tab.sell')), h('div', { class: 'body' }, emptyBox(t('reg.no_store_title'), t('sell.no_store'), btn(t('stores.add'), () => go('stores', 'pick'), 'primary')))] }
function sellOrders() {
  if (!SELL.data) return waitingBox(t('sell.orders'))
  const d = SELL.data, part = SELL.part, list = inPart(part), isNew = part === 'new', open = list.filter((o) => !o.claim), n = chosenOrders().length, away = d.trouble && storeOf(d.trouble.store)
  const check = btn(t(SELL.busy === 'collect' ? 'sell.checking' : 'sell.check'), () => sellAct('collect', () => job('sell.collect')), '', { icon: 'refresh-cw', disabled: !!SELL.busy })
  return [head(t('sell.orders'), { side: h('span', { class: 'acts' }, d.read_at && h('span', { class: 'sub' }, t('sell.read_at', { time: clock(d.read_at) })), check) }), h('div', { class: 'body' },
    away && notice('bad', t('sell.trouble', { store: away.name }), whyText(d.trouble.trouble, away.name).join(' '), btn(t('sell.see_store'), () => go('stores'))),
    segments(part, ['new', 'wait', 'sent'].map((k) => [k, t('sell.part_' + k), inPart(k).length]), (k) => { SELL.part = k; draw() }), storeChips(),
    !list.length ? emptyBox(t('sell.none_' + part), isNew ? t('sell.none_note') : null)
      : listed(h('table', { class: 'list' }, h('thead', {}, h('tr', {}, isNew && h('th', { class: 'ck' }, checkAll(open.length > 0 && n === open.length, (on) => { open.forEach((o) => on ? SELL.off.delete(o.id) : SELL.off.add(o.id)); draw() }, t('sell.all'), { 'data-k': 'o-all' })), h('th', {}, t('reg.product')), h('th', { class: 'r' }, t('sell.qty')), h('th', { class: 'r' }, t('sell.amount')), h('th', {}, t('sell.receiver')), part === 'sent' && h('th', {}, t('sell.tracking')), h('th', {}, t('reg.which_store')))),
        h('tbody', {}, list.map((o) => h('tr', {}, isNew && h('td', { class: 'ck' }, checkBox(!o.claim && !SELL.off.has(o.id), (on) => { sameBox(o).forEach((x) => on ? SELL.off.delete(x.id) : SELL.off.add(x.id)); draw() }, orderName(o), { id: 'o-' + o.id, disabled: o.claim })),
          h('td', {}, h(isNew ? 'label' : 'span', { class: 'name', for: isNew ? 'o-' + o.id : null }, orderCell(o, isNew && !o.claim && sameBox(o).length > 1 && t('sell.one_box')))), h('td', { class: 'r num' }, comma(o.qty)), h('td', { class: 'r num' }, won(o.amount)), h('td', {}, o.receiver), part === 'sent' && h('td', { class: 'num' }, [courierName(o.carrier), o.tracking].filter(Boolean).join(' ')), h('td', {}, soldAt(o)))))))),
  isNew && list.length > 0 && foot('', bigBtn(n ? t('sell.make_slips', { n }) : t('sell.choose'), () => { Object.assign(SELL, { buy: chosenOrders().map((o) => o.id), bought: new Set() }); go('sell', 'buy') }, { disabled: !n }))]
}

// ---------- order sheets ----------
/** What one thing costs and who sends it. Asked once, kept for every later order. */
function goodsForm(g) {
  const f = SELL.goods, known = [...new Set(SELL.data.goods.map((x) => x.supplier).filter(Boolean))]
  const save = async (e) => {
    e.preventDefault()
    if (await sellAct('goods', () => call('sell.goods_save', { id: g.id, supplier: f.supplier.trim(), cost: f.cost, ship_cost: f.ship_cost }))) { SELL.goods = null; if (SELL.money) await loadMoney().catch(tell); draw() }
  }
  return h('form', { class: 'goods', onsubmit: save }, field(t('sell.supplier'), [textBox(f.supplier, (v) => { f.supplier = v }, { id: 'gd-s', list: 'suppliers' }), h('datalist', { id: 'suppliers' }, known.map((x) => h('option', { value: x })))], { id: 'gd-s' }),
    field(t('sell.cost'), numberBox(f.cost, (v) => { f.cost = v }, { id: 'gd-c' }), { id: 'gd-c' }), field(t('sell.ship_cost'), numberBox(f.ship_cost, (v) => { f.ship_cost = v }, { id: 'gd-h' }), { id: 'gd-h' }),
    h('div', { class: 'acts' }, h('button', { class: 'btn primary', type: 'submit', disabled: !!SELL.busy }, t('common.save')), btn(t('common.cancel'), () => { SELL.goods = null; draw() }, 'ghost')))
}
const openGoods = (g) => { SELL.goods = { id: g.id, supplier: g.supplier, cost: g.cost, ship_cost: g.ship_cost }; draw(); byId('gd-s')?.focus() }
function sellBuy() {
  if (!SELL.data) return waitingBox(t('sell.slips'))
  const chosen = inPart('new').filter((o) => !o.claim && SELL.buy.includes(o.id)), groups = new Map(), bought = (list) => list.every((o) => SELL.bought.has(o.id))
  for (const o of chosen) { const k = goodsOf(o)?.supplier ?? ''; groups.set(k, [...(groups.get(k) ?? []), o]) }
  const left = [...groups.values()].filter((list) => !bought(list)).length
  const slip = async (name, ids, text) => { try { const r = await call('sell.slip', { ids, name: name || t('sell.no_supplier'), text }); text ? copyText(r.text) : await saveFile(r.file) } catch (e) { if (e.message !== 'canceled') toast(errorText(e), 'error') } }
  const one = ([name, list]) => {
    const ids = list.map((o) => o.id), rows = new Map(), known = list.every((o) => goodsOf(o)?.cost != null)
    for (const o of list) rows.set(o.goods, [...(rows.get(o.goods) ?? []), o])
    const qty = (l) => l.reduce((a, o) => a + o.qty, 0), cost = (l) => l.reduce((a, o) => a + (goodsOf(o)?.cost ?? 0) * o.qty, 0)
    return h('section', { class: 'slip' }, h('div', { class: 'row' }, h('h3', { class: 'sec' }, name || t('sell.no_supplier')), h('div', { class: 'acts' }, btn(t('sell.copy'), () => slip(name, ids, true), '', { icon: 'copy' }), btn(t('sell.excel'), () => slip(name, ids, false), '', { icon: 'file-spreadsheet' }))),
      h('table', { class: 'money' }, h('tbody', {}, [...rows].map(([id, l]) => { const g = SELL.goodsOf.get(id); return [h('tr', {}, h('td', {}, orderName(l[0]), STATE.stores.length > 1 && whereLine(l[0].market, storeOf(l[0].store)?.name)), h('td', { class: 'r num' }, t('common.pieces', { n: qty(l) })), h('td', { class: 'r num' }, g?.cost != null ? won(cost(l)) : '-'), h('td', { class: 'do' }, g && icoBtn('pencil', t('sell.edit_goods', { name: orderName(l[0]) }), () => openGoods(g), { 'data-k': 'ge-' + id }))), SELL.goods?.id === id && h('tr', {}, h('td', { colspan: 4 }, goodsForm(g)))] }),
        h('tr', { class: 'sum' }, h('td', {}, t('common.total')), h('td', { class: 'r num' }, t('common.pieces', { n: qty(list) })), h('td', { class: 'r num' }, known ? won(cost(list)) : '-'), h('td', {})))),
      h('label', { class: 'check' }, checkBox(bought(list), (on) => { ids.forEach((id) => on ? SELL.bought.add(id) : SELL.bought.delete(id)); draw() }, null, { 'data-k': 'b-' + name }), t('sell.bought')))
  }
  const move = async () => {
    if (!await confirmAsk(t('sell.confirm_title', { n: chosen.length }), t('sell.confirm_body'), t('sell.confirm_go'))) return
    const r = await sellAct('confirm', () => job('sell.confirm', { ids: chosen.map((o) => o.id) }))
    if (!r) return
    if (!r.ok) return toast(whyText(r.trouble, t('sell.a_store'))[0], 'error')
    if (r.left) toast(t('sell.confirm_left', { n: r.left }), 'error')
    else { SELL.part = 'wait'; goOn('sell.buy', 'orders') }
  }
  return [head(t('sell.slips'), { back: () => go('sell', 'orders') }), h('div', { class: 'body' }, h('div', { class: 'edit' }, [...groups].sort((a, b) => !a[0] - !b[0]).map(one), !chosen.length && h('p', { class: 'sub' }, t('sell.no_chosen')))),
    foot(t('sell.buy_note'), bigBtn(left ? t('sell.left', { n: left }) : t('sell.to_wait'), move, { busy: SELL.busy === 'confirm', disabled: !!SELL.busy || !!left || !chosen.length }))]
}

// ---------- tracking numbers ----------
const numberText = (x) => `${courierName(x.carrier)} ${x.tracking}`
async function readNumbers(args) {
  const r = await sellAct('read', () => call('sell.numbers_read', { ...args, carrier: SELL.carrier }))
  if (!r) return
  SELL.lost = r.lost
  if (args.text != null && (r.found || r.before)) SELL.text = r.lost.map((x) => x.line).join('\n') || null
  const storeOfOrder = new Map(SELL.data.orders.map((o) => [o.id, o.store]))
  if (r.found && SELL.data.parcels.some((p) => ['ask', 'ready'].includes(p.state) && !isSeen(storeOfOrder.get(p.order)))) SELL.only.clear()
  if (r.found) toast(t('sell.found', { n: r.found }))
  else if (r.before) toast(t('sell.before', { n: r.before }), 'info')
  draw()
}
const pickNumber = (order, keep) => { delete SELL.picks[order]; return sellAct('pick', () => call('sell.number_pick', { order, keep })) }
function sellShip() {
  if (!SELL.data) return waitingBox(t('sell.ship'))
  const d = SELL.data, order = new Map(d.orders.map((o) => [o.id, o])), parcels = d.parcels.filter((p) => isSeen(order.get(p.order)?.store ?? null) && order.has(p.order)), has = new Set(parcels.map((p) => p.order))
  const asks = parcels.filter((p) => p.state === 'ask'), ready = parcels.filter((p) => p.state === 'ready'), held = parcels.filter((p) => p.state === 'wait'), bare = inPart('wait').filter((o) => !has.has(o.id))
  const go2 = ready.filter((p) => !order.get(p.order).claim), sending = SELL.busy === 'send'
  const send = async () => {
    const r = await sellAct('send', () => job('sell.send', { ids: go2.map((p) => p.order) }))
    if (!r) return
    if (r.sent) toast(t('sell.sent_n', { n: r.sent }))
    if (r.trouble) toast(whyText(r.trouble, t('sell.a_store'))[0], 'error')
    else if (r.failed) toast(t('sell.failed_n', { n: r.failed }), 'error')
  }
  const put = (o) => async (e) => { e.preventDefault(); const v = SELL.typed[o.id] ?? {}; if (await sellAct('put', () => call('sell.number_put', { order: o.id, carrier: v.carrier ?? SELL.carrier, tracking: v.tracking ?? '' }))) delete SELL.typed[o.id] }
  const note = (p) => [p.words && t('why.words', { market: t('market.' + order.get(p.order).market), words: p.words }), p.numbers.length > 1 && t('sell.first_only', { more: p.numbers.slice(1).map((x) => x.tracking).join(', ') }), p.together && t('sell.together')].filter(Boolean).join(' ')
  return [head(t('sell.ship')), h('div', { class: 'body' }, storeChips(),
    h('div', { class: 'feed' }, h('span', {}, t('sell.feed')), h('div', { class: 'acts' }, h('label', { class: 'sub', for: 'usual' }, t('sell.usual')), pickBox(SELL.carrier, courierOptions(), (v) => { SELL.carrier = v }, { id: 'usual' }),
      btn(t('sell.file'), async () => { try { const path = await sendFile(SHEETS); if (path) readNumbers({ path }) } catch (e) { toast(errorText(e), 'error') } }, '', { icon: 'file-spreadsheet', disabled: !!SELL.busy }), btn(t('sell.paste'), () => { SELL.text = SELL.text == null ? '' : null; draw(); byId('nums')?.focus() }, '', { 'aria-expanded': String(SELL.text != null) }))),
    SELL.text != null && h('div', { class: 'paste' }, h('textarea', { class: 't', id: 'nums', 'aria-label': t('sell.paste'), placeholder: t('sell.paste_eg'), value: SELL.text, oninput: (e) => { SELL.text = e.target.value } }), btn(t('sell.read'), () => readNumbers({ text: SELL.text }), 'primary', { disabled: !!SELL.busy })),
    SELL.lost.length > 0 && notice('w', t('sell.lost', { n: SELL.lost.length }), [SELL.lost.slice(0, 8).map((x) => x.tracking).join(', '), SELL.lost.some((x) => !x.carrier) && t('sell.lost_courier')].filter(Boolean).join(' '), icoBtn('x', t('common.close'), () => { SELL.lost = []; draw() })),
    asks.length > 0 && h('section', { class: 'need slim' }, h('h3', {}, t('sell.ask')), asks.map((p) => { const o = order.get(p.order); return h('div', { class: 'item' }, h('div', { class: 'q' }, h('b', {}, svg('triangle-alert'), t('sell.two')), h('span', { class: 'sub' }, `${orderName(o)}, ${o.receiver}`)), h('div', { class: 'ask' }, radios('pick-' + p.order, SELL.picks[p.order], [['both', t('sell.both')], ...p.numbers.map((x) => [x.id, t('sell.only', { number: numberText(x) })])], (v) => { SELL.picks[p.order] = v; draw() }),
      btn(t('sell.pick'), () => pickNumber(p.order, SELL.picks[p.order]), '', { disabled: SELL.picks[p.order] == null || !!SELL.busy, 'data-k': 'pick-go-' + p.order }))) })),
    ready.length > 0 && [h('h3', { class: 'sec' }, t('sell.ready')), listed(h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', {}, t('reg.product')), h('th', {}, t('sell.receiver')), h('th', {}, t('sell.tracking')), h('th', {}, t('reg.which_store')), h('th', { class: 'do' }))), h('tbody', {}, ready.map((p) => { const o = order.get(p.order); return h('tr', {}, h('td', {}, h('span', { class: 'name' }, orderCell(o, note(p)))), h('td', {}, o.receiver), h('td', { class: 'num' }, numberText(p.numbers[0])), h('td', {}, soldAt(o)), h('td', { class: 'do' }, icoBtn('x', t('sell.take_number', { name: orderName(o) }), () => pickNumber(o.id, 'none')))) }))))],
    (held.length > 0 || bare.length > 0) && [h('h3', { class: 'sec' }, t('sell.waiting')), h('ul', { class: 'rows flat' },
      held.map((p) => { const o = order.get(p.order); return h('li', {}, h('div', {}, thumbSrc(goodsOf(o)?.thumb), h('span', { class: 'who' }, h('strong', {}, orderName(o)), h('span', { class: 'sub' }, `${o.receiver}, ${numberText(p.numbers[0])}. ${t('sell.wait_rest')}`)), soldAt(o), p.can_alone && btn(t('sell.alone'), () => pickNumber(o.id, 'alone')), mark('wait', t('sell.part_wait')))) }),
      bare.map((o) => { const v = SELL.typed[o.id] ??= {}; return h('li', {}, h('form', { onsubmit: put(o) }, thumbSrc(goodsOf(o)?.thumb), h('span', { class: 'who' }, h('strong', {}, orderName(o)), h('span', { class: 'sub' }, o.receiver)), soldAt(o), pickBox(v.carrier ?? SELL.carrier, courierOptions(), (x) => { v.carrier = x }, { label: t('need.courier'), 'data-k': 'tc-' + o.id }), textBox(v.tracking, (x) => { v.tracking = x }, { label: `${orderName(o)} ${t('sell.tracking')}`, placeholder: t('sell.tracking'), inputmode: 'numeric', 'data-k': 'tn-' + o.id }), h('button', { class: 'btn', type: 'submit', disabled: !!SELL.busy }, t('common.put')))) }))],
    !parcels.length && !bare.length && emptyBox(t('sell.none_ship'), t('sell.none_ship_note'))),
  go2.length > 0 && foot(t('sell.send_note'), bigBtn(t(sending ? 'sell.sending' : 'sell.send', { n: go2.length }), send, { busy: sending, disabled: !!SELL.busy }))]
}

// ---------- money ----------
const thisMonth = () => today().slice(0, 7)
async function loadMoney() {
  const month = SELL.month ??= thisMonth(), r = await call('sell.profit', { month })
  if (SELL.month === month) SELL.money = r
}
function moveMonth(n) {
  const [y, m] = SELL.month.split('-').map(Number), d = new Date(y, m - 1 + n, 1)
  SELL.month = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`
  SELL.money = null
  draw()
  loadMoney().then(draw, (e) => toast(errorText(e), 'error'))
}
const monthDay = (day) => new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric' }).format(new Date(day + 'T00:00'))
const money = (n, loss = n < 0) => h('td', { class: 'r num' + (loss ? ' neg' : '') }, won(n))
function moneyScreen(view, body) {
  const label = new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(new Date((SELL.month ?? thisMonth()) + '-01T00:00'))
  return [head(t('sell.profit_of', { month: label }), { side: h('span', { class: 'acts' }, icoBtn('chevron-left', t('sell.month_before'), () => moveMonth(-1)), icoBtn('chevron-right', t('sell.month_after'), () => moveMonth(1), { disabled: SELL.month === thisMonth() })) }), h('div', { class: 'body' },
    segments(view, [['profit', t('sell.sum')], ['items', t('sell.by_item')], ['ads', t('sell.ads')]], (v) => go('sell', v)), view !== 'ads' && storeChips(), SELL.money ? body(SELL.money) : spin())]
}
const sellProfit = () => moneyScreen('profit', (m) => {
  const seen = m.stores.filter((s) => isSeen(s.id)), many = seen.length > 1, unknown = seen.reduce((a, s) => a + s.unknown, 0), guessed = ['naver', 'coupang'].filter((x) => seen.some((s) => s.market === x && s.guessed))
  const row = (label, k, sign) => { const v = seen.map((s) => sign * s[k]), sum = many ? [v.reduce((a, b) => a + b, 0)] : []; return h('tr', { class: k === 'left' ? 'sum' : null }, h('td', {}, label), [...sum, ...v].map((n) => money(n, k === 'left' && n < 0))) }
  return [m.ads_gaps.filter((gap) => storeOf(gap.store) && isSeen(gap.store)).map((gap) => notice('w', t('sell.gap', { n: gap.days, store: calledStore(storeOf(gap.store)) }), t('sell.gap_days', { from: monthDay(gap.from), to: monthDay(gap.to) }), btn(t('sell.ads_put'), () => { SELL.adStore = gap.store; go('sell', 'ads') }, '', { 'data-k': 'gap-' + gap.store }))),
    unknown > 0 && notice('w', t('sell.unknown', { n: unknown }), t('sell.unknown_note'), btn(t('sell.cost_put'), () => go('sell', 'items'))),
    h('div', { class: 'across' }, h('table', { class: 'money ladder' }, h('thead', {}, h('tr', {}, h('th', {}), many && h('th', { class: 'r' }, t('common.total')), seen.map((s) => h('th', { class: 'r' }, marketName(s.market, s.name || undefined), s.gone && h('span', { class: 'sub block' }, t('sell.gone')))))), h('tbody', {}, row(t('sell.sales'), 'sales', 1), row(t('sell.fee'), 'fee', -1), row(t('sell.goods'), 'goods', -1), row(t('sell.ship_money'), 'ship', -1), row(t('sell.ads'), 'ads', -1), row(t('sell.left_money'), 'left', 1)))),
    h('p', { class: 'sub after' }, t('sell.range', { from: monthDay(m.from), to: monthDay(m.to) }), guessed.length > 0 && ' ' + t('sell.guessed', { markets: guessed.map((x) => `${t(x === 'naver' ? 'market.naver_short' : 'market.coupang')} ${m.fees[x]}%`).join(', ') }))]
})
const seenItems = (m) => m.items.filter((x) => isSeen(x.store))
const storeIn = (m, id) => { const s = m.stores.find((x) => x.id === id); return s && whereLine(s.market, s.name) }
const sellItems = () => moneyScreen('items', (m) => !seenItems(m).length ? emptyBox(t('sell.no_sales')) : listed(h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', {}, t('reg.product')), h('th', { class: 'r' }, t('sell.sold')), h('th', { class: 'r' }, t('sell.each')), h('th', { class: 'r' }, t('sell.left_money')), h('th', { class: 'do' }))),
  h('tbody', {}, seenItems(m).map((x) => { const g = SELL.goodsOf?.get(x.goods), blank = g?.cost == null; return [h('tr', {}, h('td', {}, h('span', { class: 'name' }, thumbSrc(g?.thumb), h('span', {}, x.name, m.stores.length > 1 && storeIn(m, x.store)))), h('td', { class: 'r num' }, t('common.pieces', { n: x.qty })), blank ? [h('td', { class: 'r sub' }, '-'), h('td', { class: 'r sub' }, t('sell.no_cost'))] : [money(x.each), money(x.left)], h('td', { class: 'do' }, g && btn(t(blank ? 'sell.cost_put' : 'common.edit'), () => openGoods(g), '', { 'data-k': 'gi-' + x.goods }))), SELL.goods?.id === x.goods && h('tr', {}, h('td', { colspan: 5 }, goodsForm(g)))] })))))
const adStores = () => STATE.stores.filter((s) => s.market === 'coupang')
/** A report does not say whose it is, so with several stores the seller does. */
const adStore = () => { const list = adStores(); return list.length === 1 ? list[0] : list.find((s) => s.id === SELL.adStore) }
async function readAds(path) {
  const store = adStore()
  if (!store) return toast(t(adStores().length ? 'sell.ads_whose' : 'sell.ads_none'), 'error')
  const r = await sellAct('ads', () => call('sell.ads_read', { path, store: store.id }))
  if (!r) return
  SELL.adStore = null
  await loadMoney().catch(tell)
  toast(t('sell.ads_done', { store: calledStore(store), from: monthDay(r.from), to: monthDay(r.to), amount: won(r.amount) }))
  draw()
}
const sellAds = () => moneyScreen('ads', (m) => {
  const list = adStores(), store = adStore(), gap = m.ads_gaps.find((g) => g.store === store?.id)
  const pick = async () => { try { const path = await sendFile(SHEETS); if (path) readAds(path) } catch (e) { toast(errorText(e), 'error') } }
  return h('div', { class: 'edit left' }, h('div', { class: 'field' }, h('h3', { class: 'sec' }, t('sell.report')),
    !list.length ? h('p', { class: 'sub' }, t('sell.ads_none')) : [h('p', { class: 'sub' }, gap ? t('sell.report_gap', { from: monthDay(gap.from), to: monthDay(gap.to) }) : t('sell.report_note')),
      list.length > 1 && pickBox(store?.id ?? '', [['', t('sell.ads_whose')], ...list.map((s) => [s.id, s.name])], (v) => { SELL.adStore = Number(v) || null; draw() }, { label: t('reg.which_store'), 'data-k': 'ads-store', disabled: !!SELL.busy }),
      h('button', { class: 'drop', type: 'button', 'data-k': 'ads-file', disabled: !!SELL.busy || !store, onclick: pick }, SELL.busy === 'ads' ? spin() : svg('upload'), t('sell.report_pick'), h('span', { class: 'sub' }, t('sell.report_drop')))]),
  STATE.stores.filter((s) => s.market === 'naver').map((s) => dailyLine(s, m.daily[s.id])))
})
function dailyLine(s, amount) {
  const daily = SELL.daily?.store === s.id && SELL.daily, label = t('sell.naver_ads', { store: calledStore(s) }), id = 'ad-daily-' + s.id
  const save = async (e) => { e.preventDefault(); if (await sellAct('daily', () => call('sell.ads_daily', { store: s.id, amount: daily.amount ?? 0 }))) { SELL.daily = null; await loadMoney().catch(tell); draw() } }
  return h('div', { class: 'setline' }, h('span', { class: 'who' }, h('strong', {}, label), h('span', { class: 'sub' }, amount == null ? t('sell.naver_ads_none') : t('sell.naver_ads_now', { amount: won(amount) }))),
    daily ? h('form', { class: 'acts', onsubmit: save }, numberBox(daily.amount, (v) => { daily.amount = v }, { id, label }), h('button', { class: 'btn primary', type: 'submit' }, t('common.save')))
      : btn(t(amount == null ? 'common.put' : 'common.edit'), () => { SELL.daily = { store: s.id, amount }; draw(); byId(id)?.focus() }, '', { 'data-k': 'daily-' + s.id }))
}
const SELL_VIEWS = { orders: sellOrders, buy: sellBuy, ship: sellShip, profit: sellProfit, items: sellItems, ads: sellAds }
const sellTab = () => !STATE.stores.length ? sellNone() : (SELL_VIEWS[UI.view] ?? sellOrders)()
const SELL_MENU = [['orders', 'sell.orders', ['list', 'orders', 'buy']], ['ship', 'sell.ship_short', ['ship']], ['profit', 'sell.profit', ['profit', 'items', 'ads']]]
const sellCounts = () => !SELL.data ? {} : { orders: allIn('new').filter((o) => !o.claim).length, ship: SELL.data.parcels.filter((p) => p.state === 'ask').length }

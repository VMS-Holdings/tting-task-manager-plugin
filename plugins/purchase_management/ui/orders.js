// The list of orders: as a table, as cards and on a calendar, with filters, groups and what is done to several at once.
const ORDERS = { f: {}, group: '', opened: new Set(), chosen: new Map(), pages: 1, span: 'month', day: '', openDay: '' }
const PAGE = 50
const ORDER_TILES = [['new', 'ring', 'go'], ['sent', 'half', 'go'], ['overdue', 'clock', 'wait'], ['noack', 'ring', ''], ['late', 'alert', 'late']]
const ORDER_GROUPS = ['', 'vendor', 'buyer', 'deadline_month', 'confirmed_month']

// ---------- small things the four screens of buying share ----------
const viewOf = async (key) => (S ?? await call('state')).view[key]
/** A row that opens when it is pressed anywhere but on a button or a field of its own. */
const pressRow = (go) => (e) => { if (!e.target.closest('button, input, select, a, label')) go() }
/** With `why` it stays visible, says the reason when it is pressed, and does nothing. */
const whyBtn = (text, why, onclick, cls = '', extra = {}) => btn(text, why ? () => say(why) : onclick, cls, { 'aria-disabled': why ? 'true' : null, title: why || null, ...extra })
/** The end of a list that has more: coming near it reads the next part. */
function tailOf(shown, n, next) {
  if (shown >= n) return null
  const box = h('p', { class: 'tail' }, btn(t('orders.next_part', { n: n - shown }), next, 'small'))
  const seen = new IntersectionObserver((all) => { if (!box.isConnected) seen.disconnect(); else if (all.some((x) => x.isIntersecting)) { seen.disconnect(); next() } }, { root: byId('page'), rootMargin: '200px' })
  setTimeout(() => seen.observe(box))
  return box
}
/** All pages read so far, as one answer. */
async function pagesOf(method, args, pages) {
  const parts = await Promise.all(Array.from({ length: pages }, (_, i) => call(method, { ...args, offset: i * PAGE, limit: PAGE })))
  const seen = new Set()
  return { ...parts[0], rows: parts.flatMap((p) => p.rows).filter((r) => !seen.has(r.id) && seen.add(r.id)) }
}
let searchTimer
/** A search field: it looks for what is typed once the person pauses. `take(text)` keeps it, then the screen reads again. */
function searchBox(id, value, words, take) {
  const now = (e) => { clearTimeout(searchTimer); const q = e.target.value.trim(); searchTimer = setTimeout(() => { take(q); reload() }, 250) }
  return h('label', { class: 'search' }, svg('search'), h('input', { id, type: 'search', value: value ?? '', placeholder: words, 'aria-label': words, autocomplete: 'off', oninput: (e) => { if (!e.isComposing) now(e) }, oncompositionend: now }))
}
const chipOf = (text, away) => h('span', { class: 'chip' }, h('span', { class: 'clip' }, text), icoBtn('x', t('orders.drop_filter', { name: text }), away))
const menuHead = (text) => h('p', { class: 'menu-head' }, text)

// ---------- reading ----------
const orderFilter = () => Object.fromEntries(Object.entries(ORDERS.f).filter(([, v]) => (Array.isArray(v) ? v.some(Boolean) : v)))
const vendorOfFilter = () => { const { vendor, ...f } = orderFilter(); return f }
function filterOrders(change) {
  Object.assign(ORDERS.f, change)
  Object.assign(ORDERS, { pages: 1, chosen: new Map(), openDay: '' })
  return reload()
}
/** The first day of a week is Sunday in some languages and Monday in others. */
function weekStart(day) {
  const locale = new Intl.Locale(lang)
  const first = (locale.getWeekInfo?.() ?? locale.weekInfo)?.firstDay ?? 7
  return addDays(day, -((dayOf(day).getUTCDay() - first + 7) % 7))
}
function calendarSpan(today) {
  const at = ORDERS.day || today
  if (ORDERS.span === 'week') { const from = weekStart(at); return { from, to: addDays(from, 6) } }
  const month = `${at.slice(0, 8)}01`, from = weekStart(month)
  const last = addDays(`${addDays(month, 31).slice(0, 8)}01`, -1)
  return { from, to: addDays(weekStart(last), 6) }
}
SCREENS.orders = {
  async read() {
    const state = S ?? await call('state')
    const view = state.view.orders_view ?? 'list', f = vendorOfFilter()
    const summary = call('orders.summary')
    if (view === 'calendar') { const span = calendarSpan(state.today); return { view, span, calendar: await call('orders.calendar', { ...f, ...span }), summary: await summary } }
    if (!ORDERS.group) return { view, list: await pagesOf('orders.list', f, ORDERS.pages), summary: await summary }
    const list = await call('orders.list', { ...f, group: ORDERS.group })
    const open = list.groups.filter((g) => ORDERS.opened.has(g.key))
    const inner = await Promise.all(open.map((g) => call('orders.list', { ...f, group: ORDERS.group, key: g.key, limit: 100 })))
    return { view, list, inner: new Map(open.map((g, i) => [g.key, inner[i].rows])), summary: await summary }
  },
  draw(d) {
    if (S.empty) return emptyState(t('orders.empty_title'), t('orders.empty_body'), [
      btn(t('sample.load'), (e) => loadSample(e.currentTarget), 'fill', { id: 'load-sample' }), btn(t('orders.add_items'), () => go('items')), btn(t('orders.new'), () => go('orders/new'), '', { id: 'new-order' })], truck())
    const rows = d.view === 'calendar' ? d.calendar.rows : [...d.list.rows, ...(d.inner ? [...d.inner.values()].flat() : [])]
    for (const r of rows) if (ORDERS.chosen.has(r.id)) ORDERS.chosen.set(r.id, r)
    const filtered = Object.keys(orderFilter()).length > 0
    const n = d.view === 'calendar' ? rows.length : d.list.n
    return [ordersBar(d), ordersTiles(d.summary), ordersChips(filtered),
      d.view === 'calendar' ? ordersCalendar(d)
        : !n ? emptyState(t(filtered ? 'orders.none_title' : 'orders.empty_title'), filtered ? null : t('orders.none_body'), filtered ? [btn(t('orders.clear'), clearOrders)] : [btn(t('orders.see_short'), () => go('need'))])
          : ORDERS.group ? ordersGroups(d) : d.view === 'cards' || narrow() ? ordersCards(rows, d) : ordersTable(rows, d)]
  },
}
const clearOrders = () => { ORDERS.f = {}; const box = byId('orders-search'); if (box) { box.value = ''; TYPED.field = null } return filterOrders({}) }

// ---------- over the list ----------
function ordersBar(d) {
  const view = (v) => run(async () => { await call('view.set', { key: 'orders_view', value: v }); S.view.orders_view = v; ORDERS.chosen = new Map() })
  const views = seg([['list', svg('list'), 'list'], ['cards', svg('grid'), 'cards'], ['calendar', svg('calendar'), 'calendar']].map(([v, pic, name]) => [v, pic, { id: `view-${name}`, 'aria-label': t(`orders.view_${name}`), title: t(`orders.view_${name}`) }]), d.view, view, t('orders.view'))
  if (ORDERS.chosen.size) return h('div', { class: 'bar' }, h('span', { class: 'chip' }, t('orders.chosen', { n: ORDERS.chosen.size }), icoBtn('x', t('orders.choose_none'), () => { ORDERS.chosen.clear(); show() })), chosenActs())
  return h('div', { class: 'bar' }, btn(t('orders.new'), () => go('orders/new'), 'fill', { id: 'new-order' }),
    searchBox('orders-search', ORDERS.f.q, t('orders.search'), (q) => { Object.assign(ORDERS, { pages: 1, chosen: new Map() }); ORDERS.f.q = q }),
    btn([t('orders.filter'), svg('down')], (e) => ordersFilterMenu(e.currentTarget), '', { id: 'orders-filter', 'aria-haspopup': 'menu' }),
    d.view !== 'calendar' && btn([ORDERS.group ? t(`orders.by_${ORDERS.group}`) : t('orders.group'), svg('down')], (e) => menu(e.currentTarget, ORDER_GROUPS.map((g) => ({ text: t(g ? `orders.by_${g}` : 'orders.by_none'), on: ORDERS.group === g, run: () => { Object.assign(ORDERS, { group: g, opened: new Set(), pages: 1, chosen: new Map() }); reload() } }))), '', { id: 'orders-group', 'aria-haspopup': 'menu' }),
    h('span', { class: 'gap' }), views, icoBtn('more', t('more'), (e) => menu(e.currentTarget, [{ text: t('orders.xlsx_all'), icon: 'file', run: () => saveFiles({ what: 'orders_xlsx', ...vendorOfFilter() }) }]), { 'aria-haspopup': 'menu' }))
}
function ordersFilterMenu(button) {
  const { f } = ORDERS, states = f.states ?? []
  const flip = (key) => ({ on: !!f[key], run: () => filterOrders({ [key]: !f[key] }) })
  menu(button, [
    S.me && { text: t('orders.mine'), ...flip('mine') }, { text: t('orders.starred'), ...flip('star') }, { text: t('billed.waiting'), ...flip('tobill') },
    menuHead(t('fields.state')),
    ...['draft', 'sent', 'approval', 'order', 'cancelled'].map((s) => ({ text: t(`order_state.${s}`), on: states.includes(s), run: () => filterOrders({ states: states.includes(s) ? states.filter((x) => x !== s) : [...states, s] }) })),
    menuHead(t('orders.needs_hand')),
    ...ORDER_TILES.slice(2).map(([k]) => ({ text: t(`orders.tile_${k}`), on: f.tile === k, run: () => filterOrders({ tile: f.tile === k ? '' : k }) })),
    menuHead(t('orders.more_filters')),
    { text: t('orders.filter_by'), icon: 'calendar', run: ordersPeriod },
  ])
}
function ordersPeriod() {
  const { f } = ORDERS
  const vendor = pickField(t('fields.vendor'), f.vendor_id ? { id: f.vendor_id, name: f.vendor } : null, findVendors)
  formDialog({
    title: t('orders.filter_by'), ok: t('orders.apply'),
    fields: [{ node: labelled(t('fields.vendor'), vendor.node) },
      { pair: [{ key: 'd0', label: t('orders.deadline_from'), kind: 'day', value: f.deadline?.[0] }, { key: 'd1', label: t('orders.until'), kind: 'day', value: f.deadline?.[1] }] },
      { pair: [{ key: 'c0', label: t('orders.confirmed_from'), kind: 'day', value: f.confirmed?.[0] }, { key: 'c1', label: t('orders.until'), kind: 'day', value: f.confirmed?.[1] }] }],
    save: (v) => { const who = vendor.get(); filterOrders({ vendor_id: who?.id, vendor: who?.name, deadline: v.d0 || v.d1 ? [v.d0, v.d1] : null, confirmed: v.c0 || v.c1 ? [v.c0, v.c1] : null }) },
  })
}
function ordersChips(filtered) {
  if (!filtered) return null
  const { f } = ORDERS, states = f.states ?? []
  const span = ([a, b]) => `${a ? fmt.day(a) : ''} ~ ${b ? fmt.day(b) : ''}`
  return h('div', { class: 'chips' },
    f.tile && chipOf(t(`orders.tile_${f.tile}`), () => filterOrders({ tile: '' })), f.mine && chipOf(t('orders.mine'), () => filterOrders({ mine: false })), f.star && chipOf(t('orders.starred'), () => filterOrders({ star: false })),
    f.tobill && chipOf(t('billed.waiting'), () => filterOrders({ tobill: false })), states.map((s) => chipOf(t(`order_state.${s}`), () => filterOrders({ states: states.filter((x) => x !== s) }))),
    f.vendor_id && chipOf(f.vendor, () => filterOrders({ vendor_id: null, vendor: '' })), f.deadline && chipOf(`${t('fields.deadline')} ${span(f.deadline)}`, () => filterOrders({ deadline: null })), f.confirmed && chipOf(`${t('orders.confirmed')} ${span(f.confirmed)}`, () => filterOrders({ confirmed: null })),
    btn(t('orders.clear'), clearOrders, 'small quiet'))
}
function ordersTiles({ tiles, on_time, days }) {
  const day = (n) => (n == null ? '-' : t('orders.days_n', { n: number(n / 10, 1) }))
  const mine = (n) => S.me && h('span', { class: 'mine' }, t('orders.mine_n', { n }))
  return h('div', { class: 'tiles' }, ORDER_TILES.map(([k, pic, look]) => {
    const n = tiles[k]
    return h('button', { class: `tile ${look} ${n.all ? '' : 'zero'}`, type: 'button', id: `tile-${k}`, 'aria-pressed': ORDERS.f.tile === k, onclick: () => filterOrders({ tile: ORDERS.f.tile === k ? '' : k }) },
      h('b', {}, svg(pic), comma(n.all)), h('span', { class: 'name two' }, t(`orders.tile_${k}`)), mine(n.mine))
  }), h('dl', { class: 'facts' }, [['on_time', fmt.rate(on_time.all), fmt.rate(on_time.mine)], ['days', day(days.all), day(days.mine)]].map(([k, all, own]) => h('div', { title: S.me ? `${t('orders.mine')} ${own}` : null }, h('dt', {}, t(`orders.fact_${k}`)), h('dd', {}, h('b', {}, all))))))
}

// ---------- what is done to the chosen ----------
const forIds = (method, text, after) => (e) => run(async () => { const a = await call(method, { ids: [...ORDERS.chosen.keys()] }); ORDERS.chosen.clear(); after?.(a); sayDone(a, t(text, { n: a.done.length })) }, e.currentTarget)
function chosenActs() {
  const all = [...ORDERS.chosen.values()], ids = [...ORDERS.chosen.keys()]
  const over = all.length > 100 && t('orders.why_many')
  const open = all.filter((o) => ['draft', 'sent'].includes(o.state))
  const sameVendor = open.some((o, i) => open.findIndex((x) => x.vendor_id === o.vendor_id) !== i)
  const allCancelled = all.every((o) => o.state === 'cancelled')
  return [
    whyBtn(t('orders.make_bills'), over || (!all.some((o) => o.billed === 'waiting') && t('orders.why_bills')), (e) => makeBills(ids, e.currentTarget)),
    whyBtn(t('orders.confirm'), over || (!open.length && t('orders.why_confirm')), forIds('orders.confirm', 'orders.confirmed_n')),
    whyBtn(t('orders.merge'), over || (!sameVendor && t('orders.why_merge')), () => mergeOrders(ids)),
    allCancelled ? whyBtn(t('delete'), over, async (e) => { const b = e.currentTarget; if (await confirmAsk(t('orders.delete_title', { n: all.length }), t('orders.delete_body'), t('delete'), true)) forIds('orders.delete', 'orders.deleted_n')({ currentTarget: b }) }, 'danger')
      : whyBtn(t('orders.cancel'), over || (all.every((o) => o.state === 'cancelled') && t('orders.why_cancel')), forIds('orders.cancel', 'orders.cancelled_n')),
    whyBtn(t('orders.pdf'), over, (e) => savePdf(ids, e.currentTarget)), whyBtn(t('orders.xlsx'), over, (e) => saveFiles({ what: 'orders_xlsx', ids }, e.currentTarget)),
  ]
}
/** From one order or several: one draft for each vendor, and the screen goes there. */
function makeBills(ids, button) {
  return run(async () => {
    const { bills, skipped } = await call('bills.from_orders', { ids })
    ORDERS.chosen.clear()
    say([t('orders.billed_n', { n: bills.length }), skipped.length > 0 && t('orders.not_billed', { numbers: skipped.map((x) => x.number).join(', ') })].filter(Boolean).join(' · '))
    go(bills.length === 1 ? `bills/${bills[0].id}` : 'bills')
  }, button)
}
/** Merging cannot be taken back, so the person sees which one stays and which are cancelled. */
async function mergeOrders(ids) {
  let plan
  try { plan = await call('orders.merge_plan', { ids }) } catch (e) { return sayError(e) }
  if (!plan.groups.length) return say(t('orders.why_merge'))
  const { close } = dialog({
    title: t('orders.merge_title'),
    body: [h('p', {}, t('orders.merge_body')), h('div', { class: 'box' }, h('table', { class: 'tbl' }, h('thead', {}, h('tr', {}, ['vendor', 'merge_into', 'merge_gone'].map((k) => h('th', { scope: 'col' }, t(k === 'vendor' ? 'fields.vendor' : `orders.${k}`))))), h('tbody', {}, plan.groups.map((g) => h('tr', {}, h('td', {}, g.vendor), h('td', {}, h('b', {}, g.into.number)), h('td', {}, g.gone.map((x) => x.number).join(', '))))))),
      plan.left.length > 0 && h('p', { class: 'hint' }, t('orders.merge_left', { numbers: plan.left.map((x) => x.number).join(', ') }))],
    foot: [btn(t('orders.merge'), (e) => run(async () => {
      const a = await call('orders.merge', { ids })
      close()
      ORDERS.chosen.clear()
      say(t('orders.merged', { numbers: a.into.map((x) => x.number).join(', ') }))
      if (/^orders\/\d/.test(U.at)) go(`orders/${a.into[0].id}`)
    }, e.currentTarget), 'fill', { id: 'dialog-ok' }), btn(t('cancel'), () => close(), 'quiet')],
  })
}
/** An order without the name of the company on it is asked about first: the vendor would not know who it is from. */
async function savePdf(ids, button) {
  const save = () => saveFiles({ what: 'order_pdf', ids }, button)
  if (S.own.company) return save()
  const { close } = dialog({ title: t('orders.no_company'), body: h('p', {}, t('orders.no_company_body')), foot: [btn(t('orders.write_company'), () => { close(); openSettings() }, 'fill', { id: 'dialog-ok' }), btn(t('orders.save_anyway'), () => { close(); save() })] })
}

// ---------- the list ----------
function whenOf(o) {
  const open = ['draft', 'sent', 'approval'].includes(o.state), day = open ? o.deadline : o.due || o.arrival
  const late = o.overdue || o.late
  return h('span', { class: late ? 'bad' : o.state === 'cancelled' ? 'dim' : '', title: t(open ? 'fields.deadline' : 'fields.arrival') }, late ? `${fmt.day(day)} · ${t('day.late', { n: -daysTo(day) })}` : fmt.near(day))
}
const starOf = (o) => starBtn(o.star, () => run(async () => { await call('orders.set', { id: o.id, field: 'star', value: !o.star }) }))
const openOrder = (id) => go(`orders/${id}`)
function choose(rows, on) {
  for (const o of rows) on ? ORDERS.chosen.set(o.id, o) : ORDERS.chosen.delete(o.id)
  drawAround(show)
}
const chooseBox = (o) => h('input', { type: 'checkbox', checked: ORDERS.chosen.has(o.id), 'aria-label': t('orders.choose', { number: o.number }), onchange: (e) => choose([o], e.target.checked) })
const orderRow = (o) => h('tr', { class: 'opens' + (ORDERS.chosen.has(o.id) ? ' on' : ''), 'data-id': o.id, onclick: pressRow(() => openOrder(o.id)) },
  h('td', { class: 'pick' }, chooseBox(o)), h('td', { class: 'stars' }, starOf(o)), h('td', {}, h('button', { class: 'open', type: 'button', onclick: () => openOrder(o.id) }, o.number)),
  h('td', { class: 'name' }, h('span', { class: 'two' }, o.vendor)), h('td', { class: 'who' }, h('span', { class: o.buyer ? 'two' : 'dim' }, o.buyer || '-')), h('td', {}, whenOf(o)), h('td', { class: 'num' }, fmt.money(o.total)), h('td', {}, h('span', { class: 'pills' }, orderPills(o), sampleMark(o))))
function ordersHead(rows) {
  const on = rows.length > 0 && rows.every((o) => ORDERS.chosen.has(o.id))
  const all = h('input', { type: 'checkbox', checked: on, 'aria-label': t('orders.choose_all'), onchange: (e) => choose(rows, e.target.checked) })
  all.indeterminate = !on && rows.some((o) => ORDERS.chosen.has(o.id))
  return h('thead', {}, h('tr', {}, h('th', { class: 'pick' }, all), h('th', {}, h('span', { class: 'away' }, t('star'))), h('th', {}, t('fields.number')), h('th', {}, t('fields.vendor')), h('th', { class: 'who' }, t('fields.buyer')), h('th', {}, t('orders.when')), h('th', { class: 'num' }, t('fields.total')), h('th', {}, t('fields.state'))))
}
function sumOfList(list) {
  const own = [...ORDERS.chosen.values()]
  return own.length ? [t('orders.chosen', { n: own.length }), own.reduce((a, o) => a + o.total, 0)] : [t('orders.count', { n: list.n }), list.sum]
}
function ordersFoot(list) {
  const [text, sum] = sumOfList(list)
  return h('tfoot', {}, h('tr', {}, h('td', { colspan: 2 }), h('td', { colspan: 2 }, text), h('td', { class: 'who' }), h('td', {}), h('td', { class: 'num' }, fmt.money(sum)), h('td', {})))
}
const nextOrders = () => { ORDERS.pages++; reload() }
const ordersTable = (rows, d) => [h('div', { class: 'box orders' }, h('table', { class: 'tbl' }, ordersHead(rows), h('tbody', {}, rows.map(orderRow)), ordersFoot(d.list))), tailOf(rows.length, d.list.n, nextOrders)]
const orderCard = (o) => h('article', { class: 'item opens', 'data-id': o.id, onclick: pressRow(() => openOrder(o.id)) },
  h('span', {}, h('button', { class: 'open clip', type: 'button', 'aria-label': `${o.number} ${o.vendor}`, onclick: () => openOrder(o.id) }, h('b', {}, o.vendor)), h('b', { class: 'num' }, fmt.money(o.total))),
  h('span', {}, h('span', { class: 'hint clip' }, starOf(o), o.number, ' · ', whenOf(o)), h('span', { class: 'pills' }, orderPills(o))))
function ordersCards(rows, d) {
  const [text, sum] = sumOfList(d.list)
  return [h('p', { class: 'listsum' }, h('span', {}, text), h('b', {}, fmt.money(sum))), h('div', { class: 'board' }, rows.map(orderCard)), tailOf(rows.length, d.list.n, nextOrders)]
}
function groupName(g) {
  if (!g.label && !g.key) return t(ORDERS.group === 'buyer' ? 'orders.no_buyer' : ORDERS.group === 'vendor' ? 'orders.no_vendor' : 'orders.no_month')
  return /_month$/.test(ORDERS.group) ? new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long', timeZone: 'UTC' }).format(dayOf(`${g.key.slice(0, 7)}-01`)) : g.label
}
function ordersGroups(d) {
  const flip = (key) => { ORDERS.opened.has(key) ? ORDERS.opened.delete(key) : ORDERS.opened.add(key); reload() }
  const name = (g) => { const on = ORDERS.opened.has(g.key); return h('button', { class: 'open fold', type: 'button', 'aria-expanded': on, onclick: () => flip(g.key) }, svg(on ? 'down' : 'right', 14), h('span', { class: 'clip' }, groupName(g)), h('span', { class: 'count' }, comma(g.n))) }
  const more = (g) => { const has = d.inner.get(g.key); return has && has.length < g.n ? h('p', { class: 'hint tail' }, t('orders.group_part', { n: has.length })) : null }
  if (d.view === 'cards' || narrow()) return d.list.groups.map((g) => h('section', { class: 'cards-group', 'data-id': `g${g.key}` }, h('div', { class: 'listsum' }, name(g), h('b', { class: 'num' }, fmt.money(g.sum))), d.inner.has(g.key) && h('div', { class: 'board' }, d.inner.get(g.key).map(orderCard)), more(g)))
  const rows = [...d.inner.values()].flat()
  return h('div', { class: 'box orders' }, h('table', { class: 'tbl' }, ordersHead(rows), d.list.groups.map((g) => h('tbody', {}, h('tr', { class: 'group', 'data-id': `g${g.key}` }, h('td', { colspan: 4 }, name(g)), h('td', { class: 'who' }), h('td', {}), h('td', { class: 'num' }, fmt.money(g.sum)), h('td', {})), (d.inner.get(g.key) ?? []).map(orderRow), more(g) && h('tr', {}, h('td', { colspan: 7 }, more(g))))), ordersFoot(d.list)))
}

// ---------- the calendar ----------
function ordersCalendar({ span, calendar }) {
  const at = ORDERS.day || S.today, month = at.slice(0, 7), week = ORDERS.span === 'week'
  const move = (n) => { ORDERS.day = week ? addDays(at, n * 7) : `${addDays(`${month}-15`, n * 30).slice(0, 7)}-01`; ORDERS.openDay = ''; reload() }
  const days = Array.from({ length: daysTo(span.to) - daysTo(span.from) + 1 }, (_, i) => addDays(span.from, i))
  const by = Map.groupBy ? Map.groupBy(calendar.rows, (r) => r.day) : calendar.rows.reduce((m, r) => m.set(r.day, [...(m.get(r.day) ?? []), r]), new Map())
  const title = week ? `${fmt.day(span.from)} ~ ${fmt.day(span.to)}` : new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long', timeZone: 'UTC' }).format(dayOf(`${month}-01`))
  const look = (o) => (o.late || o.overdue ? 'late' : o.state === 'order' ? (['all', 'closed'].includes(o.received) ? 'done' : 'go') : 'none')
  const event = (o) => h('button', { class: `ev ${look(o)}`, type: 'button', 'data-id': o.id, title: `${o.number} · ${o.vendor} · ${fmt.money(o.total)}`, 'aria-label': `${o.number} ${o.vendor} ${t(`order_state.${o.state}`)}${o.late ? ` ${t('received.late')}` : ''}`, onclick: () => openOrder(o.id) }, o.vendor)
  const dayBox = (day) => {
    const rows = by.get(day) ?? [], all = week || ORDERS.openDay === day, most = all ? rows.length : rows.length > 3 ? 2 : 3
    return h('div', { class: `day${!week && day.slice(0, 7) !== month ? ' out' : ''}${day === S.today ? ' today' : ''}` }, h('span', { class: 'd', 'aria-current': day === S.today ? 'date' : null }, comma(Number(day.slice(8)))),
      rows.slice(0, most).map(event), rows.length > most && h('button', { class: 'ev', type: 'button', 'data-id': `d${day}`, onclick: () => { ORDERS.openDay = day; show() } }, t('more_n', { n: rows.length - most })))
  }
  return [h('div', { class: 'bar' }, icoBtn('left', t('orders.before'), () => move(-1)), icoBtn('right', t('orders.after'), () => move(1)), btn(t('day.today'), () => { ORDERS.day = ''; reload() }, 'small'), h('h2', {}, title), h('span', { class: 'gap' }),
    h('span', { class: 'hint' }, t('orders.calendar_says')), seg([['month', t('orders.month')], ['week', t('orders.week')]], ORDERS.span, (v) => { ORDERS.span = v; reload() }, t('orders.span'))),
  h('div', { class: 'month' + (week ? ' week' : '') }, days.slice(0, 7).map((d) => h('div', { class: 'wd' }, new Intl.DateTimeFormat(lang, { weekday: 'short', timeZone: 'UTC' }).format(dayOf(d)))), days.map(dayBox)),
  calendar.more && h('p', { class: 'hint tail' }, t('orders.calendar_part'))]
}

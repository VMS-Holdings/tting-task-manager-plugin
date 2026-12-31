// What each ship has of each part, the drawer of one part, and the windows that fill up what is short.
const STOCK = { text: '', low: false, weight: '', place: '', gear: '', hidden: false, sort: 'state', dir: 'asc', n: 50 }
/** The parts whose ships are shown, and the marked ones with their rows. */
const OPENED = new Set()
const TICKED = new Map()
/** The ship the next drawer starts with. */
let wantShip = null
let PART = null
function goPart(id, ship) { wantShip = ship; go(`stock/${id}`) }

/** A number for the server. What is none goes as it was typed, and the server says so. */
const asNumber = (v) => (v == null || v === '' || Number.isNaN(Number(v)) ? (v === '' ? null : v) : Number(v))
const shownShips = () => F.ships.filter((s) => !s.hidden)
const differs = (a, b) => JSON.stringify(a) !== JSON.stringify(b)
/** Saves over the version the window was opened with. `done` gets the saved document. */
async function keep(method, args, done, look) {
  const r = await act(() => call(method, args))
  if (!r) return
  const ok = saved(r, (ver) => keep(method, { ...args, ver, ...(ver === null && { id: null }) }, done, look), { look })
  if (ok) done(ok)
}
const weightTag = (w) => w !== 'normal' && w && state(code('weight', w), w === 'critical' ? 'wait' : '')
const hazardTag = () => h('span', { class: 'hazard', role: 'img', title: t('stock.hazard'), 'aria-label': t('stock.hazard') }, svg('hazard', 15))
const numberOf = (p) => (['impa', 'issa'].includes(p.number_kind) && p.number ? `${code('number_kind', p.number_kind)} ${p.number}` : p.number)

// ---------- the table ----------
function stockTable(d) {
  const all = !U.ship
  const sorts = (key, text, num) => {
    const on = STOCK.sort === key
    return h('th', { class: num ? 'num' : null, 'aria-sort': on ? (STOCK.dir === 'asc' ? 'ascending' : 'descending') : 'none' }, h('button', { class: 'sort', type: 'button', onclick: () => { Object.assign(STOCK, { sort: key, dir: on && STOCK.dir === 'asc' ? 'desc' : 'asc', n: 50 }); reread() } }, text, on && svg(STOCK.dir === 'asc' ? 'up' : 'down', 12)))
  }
  const level = (r) => h('td', { class: 'num' }, h('b', { class: r.low ? 'late' : null }, qty(r.qty)), r.max > 0 && h('span', { class: 'level' + (r.low ? ' low' : ''), 'aria-hidden': 'true' }, h('i', { style: `width:${Math.min(100, (r.qty / r.max) * 100)}%` })))
  const stand = (r) => [r.low ? state(all && r.low_ships ? t('stock.low_ships', { n: r.low_ships }) : t('stock.low'), 'late') : h('span', { class: 'sub' }, r.min == null ? t('stock.no_min') : t('stock.enough')), r.unit_check && state(t('stock.unit_check'), 'wait')]
  const places = (r) => { const names = [...new Set((r.ships ?? []).map((s) => s.place?.name).filter(Boolean))]; return r.place?.name ?? (names.length > 1 ? t('stock.n_places', { n: names.length }) : names[0]) ?? '' }
  const tick = (r, on) => { if (on) TICKED.set(r.part_id, r); else TICKED.delete(r.part_id); redraw() }
  const rowOf = (r) => {
    const open = all && OPENED.has(r.part_id)
    const press = (e, ship) => { if (!e.target.closest('button, input, label')) goPart(r.part_id, ship) }
    return [
      h('tr', { 'data-id': r.part_id, 'aria-selected': U.id === r.part_id, onclick: (e) => press(e, U.ship) },
        h('td', { class: 'tick' }, h('label', {}, h('input', { type: 'checkbox', checked: TICKED.has(r.part_id), 'aria-label': t('stock.choose', { name: r.name }), onchange: (e) => tick(r, e.target.checked) }))),
        h('td', {}, h('span', { class: 'tags' }, stand(r))),
        h('td', { class: 'what' }, h('div', { class: 'named' }, all && h('button', { class: 'icon small', type: 'button', 'aria-expanded': open, 'aria-label': t('stock.by_ship', { name: r.name }), title: t('stock.by_ship', { name: r.name }), onclick: () => { if (!OPENED.delete(r.part_id)) OPENED.add(r.part_id); redraw() } }, svg(open ? 'down' : 'open', 14)),
          h('div', { class: 'duo' }, h('span', { class: 'tags' }, h('button', { class: 'open clip', type: 'button', title: r.name, onclick: () => goPart(r.part_id, U.ship) }, r.name), weightTag(r.weight), r.hazard && hazardTag()), h('span', { class: 'sub clip' }, [numberOf(r), r.spec].filter(Boolean).join(', '))))),
        h('td', {}, r.gear), h('td', {}, places(r)), level(r), h('td', { class: 'num' }, qty(r.min)), h('td', { class: 'num' }, qty(r.max)),
        h('td', { class: 'num' + (r.coming ? '' : ' sub'), title: r.coming_unknown ? t('stock.coming_unknown', { n: r.coming_unknown }) : null }, qty(r.coming), r.coming_unknown > 0 && ' +?'), h('td', {}, r.unit)),
      open && r.ships.map((s) => h('tr', { class: 'of-ship', 'data-id': `${r.part_id}-${s.ship.id}`, onclick: (e) => press(e, s.ship.id) }, h('td'), h('td', {}, h('span', { class: 'tags' }, stand({ ...s, low_ships: 0 }))),
        h('td', { class: 'what' }, h('button', { class: 'open', type: 'button', onclick: () => goPart(r.part_id, s.ship.id) }, s.ship.name)), h('td'), h('td', {}, s.place?.name), level(s), h('td', { class: 'num' }, qty(s.min)), h('td', { class: 'num' }, qty(s.max)), h('td'), h('td'))),
    ]
  }
  const every = d.rows.length > 0 && d.rows.every((r) => TICKED.has(r.part_id))
  return h('div', { class: 'table stock', id: 'stock-table' }, h('table', {}, h('thead', {}, h('tr', {},
    h('th', { class: 'tick' }, h('label', {}, h('input', { type: 'checkbox', checked: every, 'aria-label': t('stock.choose_all'), onchange: () => { for (const r of d.rows) if (every) TICKED.delete(r.part_id); else TICKED.set(r.part_id, r); redraw() } }))),
    sorts('state', t('stock.state')), sorts('name', t('stock.name')), sorts('gear', t('stock.gear')), sorts('place', t('stock.place')), sorts('qty', t('stock.now'), true),
    h('th', { class: 'num' }, t('stock.min')), h('th', { class: 'num' }, t('stock.max')), h('th', { class: 'num' }, t('stock.coming')), h('th', {}, t('stock.unit')))),
  h('tbody', {}, d.rows.map(rowOf))), d.more && h('div', { class: 'more' }, btn(t('common.more'), () => { STOCK.n += 50; reread() })))
}

const stockFiltered = () => STOCK.text || STOCK.low || STOCK.weight || STOCK.place || STOCK.gear || STOCK.hidden
SCREENS.stock = {
  async load() {
    const places = F.ships.filter((s) => !U.ship || s.id === U.ship).flatMap((s) => s.places)
    if (STOCK.place && !places.some((p) => String(p.id) === STOCK.place)) STOCK.place = ''
    const args = { ship: U.ship, text: STOCK.text, low: STOCK.low, weight: STOCK.weight || null, place: STOCK.place ? Number(STOCK.place) : null, gear: STOCK.gear || null, hidden: STOCK.hidden, sort: STOCK.sort, dir: STOCK.dir }
    const d = await call('stock.list', { ...args, offset: 0 })
    while (d.more && d.rows.length < STOCK.n) { const next = await call('stock.list', { ...args, offset: d.rows.length }); d.rows.push(...next.rows); d.more = next.more }
    for (const r of d.rows) if (TICKED.has(r.part_id)) TICKED.set(r.part_id, r)
    return d
  },
  draw(d, id) {
    // The drawer belongs to the place `stock/<part>`, and a window cannot open while the screen is being drawn.
    setTimeout(followPart)
    if (!F.ships.length) return [topBar(t('nav.stock')), h('div', { class: 'scroll whole' }, emptyBox(t('stock.no_ship'), [btn(t('home.add_ship'), () => shipWin({}), 'main')]))]
    const change = (x) => { Object.assign(STOCK, x, { n: 50 }); reread() }
    const adds = [btn([svg('upload', 15), t('stock.import')], () => importWin({ kind: 'parts', ship: U.ship }), '', { id: 'import-parts' }), btn([svg('plus'), t('stock.name')], () => partForm({}), '', { title: t('stock.add'), id: 'add-part' })]
    if (!d.total && !stockFiltered()) return [topBar(t('nav.stock'), h('span', { class: 'gap' })), h('div', { class: 'scroll whole' }, emptyBox(t('stock.empty'), [btn([svg('plus'), t('stock.add')], () => partForm({}), 'main', { id: 'add-part' }), btn([svg('upload', 15), t('stock.import')], () => importWin({ kind: 'parts', ship: U.ship }), 'tall', { id: 'import-parts' })],
      h('div', { class: 'heads', 'aria-hidden': 'true' }, ['name', 'number', 'unit', 'now', 'min', 'max', 'place'].map((k) => h('span', {}, t('stock.' + k))))))]
    const picked = TICKED.size
    const ships = F.ships.filter((s) => (U.ship ? s.id === U.ship : !s.hidden))
    const extra = [STOCK.weight, STOCK.gear, STOCK.place, STOCK.hidden].filter(Boolean).length
    const filters = btn([t('list.filter'), extra > 0 && h('span', { class: 'num' }, extra)], () => pop(filters, h('div', { class: 'menu fields' },
      field(t('stock.weight'), pick(STOCK.weight, codes('weight', CODES.weight, t('stock.any_weight')), (v) => change({ weight: v }))),
      field(t('stock.gear'), pick(STOCK.gear, [['', t('stock.any_gear')], ...d.gears.map((g) => [g, g])], (v) => change({ gear: v }))),
      field(t('stock.place'), pick(STOCK.place, [['', t('stock.any_place')], ...ships.flatMap((s) => s.places.map((p) => [String(p.id), ships.length > 1 ? `${s.name}, ${p.name}` : p.name]))], (v) => change({ place: v }))),
      btn(t('stock.hidden_parts'), () => change({ hidden: !STOCK.hidden }), '', { 'aria-pressed': STOCK.hidden }))), '', { 'aria-expanded': false, 'aria-pressed': extra > 0 })
    return [
      h('div', { class: 'top wraps' }, h('h1', {}, t('nav.stock')), finder(STOCK.text, t('stock.find'), (text) => change({ text }), { id: 'find-stock' }),
        btn([t('stock.low_only'), d.low > 0 && h('span', { class: 'num' }, comma(d.low))], () => change({ low: !STOCK.low }), '', { id: 'low-only', 'aria-pressed': STOCK.low }),
        filters,
        h('span', { class: 'gap' }), adds, d.low > 0 && !picked && btn(t('stock.fill'), () => needsWin(U.ship), 'main', { id: 'needs' })),
      picked > 0 && h('div', { class: 'strip' }, h('b', {}, t('stock.picked', { n: picked })), h('span', { class: 'gap' }), btn(t('stock.fill_picked'), () => needsWin(U.ship, [...TICKED.values()])),
        btn(t('stock.export'), () => exportFile({ what: 'stock', format: 'csv', lang: lang === 'ko' ? 'ko' : 'en', ids: [...TICKED.keys()], ship: U.ship })), btn(t('stock.unpick'), () => { TICKED.clear(); redraw() }, 'quiet')),
      d.rows.length ? stockTable(d) : emptyBox(STOCK.low && !STOCK.text && !extra ? t('stock.none_low') : t('stock.none_found'), [btn(t('stock.clear'), () => change({ text: '', low: false, weight: '', place: '', gear: '', hidden: false }))]),
    ]
  },
}

// ---------- one part ----------
function followPart() {
  const id = U.tab === 'stock' ? U.id : null
  if (id && typeof id !== 'number') return go('stock')
  if (id && PART?.id !== id) partDrawer(id, wantShip ?? U.ship, true)
  else if (!id && PART?.here) PART.win?.close(true)
}
/** The drawer of a part over any screen. `here`: it stands for the place `stock/<part>`. */
async function partDrawer(id, ship, here = false) {
  wantShip = null
  PART?.win?.close(true)
  const me = PART = { id, ship: ship ?? null, here, turn: 0 }
  const read = async () => {
    const mine = ++me.turn
    me.rev = F.rev
    const part = await call('part.get', { id, ship: null })
    if (!F.ships.some((s) => s.id === me.ship)) me.ship = (part.stock.find((s) => s.low) ?? part.stock[0])?.ship.id ?? shownShips()[0]?.id ?? null
    const [history, prices] = await Promise.all([me.ship ? call('stock.history', { part_id: id, ship_id: me.ship, offset: 0 }) : { rows: [], more: false }, call('prices', { part_id: id })])
    if (mine !== me.turn || PART !== me) return
    Object.assign(me, { part, history, prices: prices.rows })
    me.win?.draw()
  }
  const reload = () => read().catch((e) => { sayError(e); me.win?.close(true) })
  const leave = () => { if (here && U.tab === 'stock' && U.id === id && !PART) go('stock') }
  try { await read() } catch (e) { sayError(e); if (PART === me) PART = null; return leave() }
  if (PART !== me) return
  // The drawer is no part of the screen, which alone hears of changes from outside.
  const watch = setInterval(() => { if (F.rev !== me.rev) reload() }, 400)
  me.win = openWin({
    side: true, id: 'part', title: () => me.part.name,
    tags: () => [weightTag(me.part.weight), me.part.hazard && hazardTag(), me.part.hidden && state(t('stock.hidden')), me.part.sample && sampleTag()],
    body: () => partBody(me, reload), foot: () => partFoot(me, reload),
    // Going to another place closes the drawer before the place has changed.
    onclose: () => { clearInterval(watch); if (PART === me) PART = null; setTimeout(leave) },
  })
}
function partBody(me, reload) {
  const { part: p, history, prices } = me
  const s = p.stock.find((x) => x.ship.id === me.ship), ship = F.ships.find((x) => x.id === me.ship)
  const now = { qty: s?.qty ?? 0, unit: p.unit }
  const note = s && [s.coming > 0 && t('stock.is_coming', { n: qty(s.coming) }), s.asked > 0 && t('stock.is_asked', { n: qty(s.asked) }), s.coming_unknown > 0 && t('stock.coming_unknown', { n: s.coming_unknown })].filter(Boolean).join(', ')
  const choose = (id) => { me.ship = id; reload() }
  const rows = [...p.stock, ...shownShips().filter((x) => !p.stock.some((y) => y.ship.id === x.id)).map((x) => ({ ship: x, qty: 0 }))]
  const own = (v, use, all) => (v == null ? h('span', { class: 'sub', title: t('stock.from_all') }, qty(use ?? all)) : qty(v))
  return [
    ship ? h('div', { class: 'now' }, h('div', {}, h('span', { class: 'sub' }, t('stock.now_on', { ship: ship.name })), h('div', { class: 'count num' + (s?.low ? ' late' : '') }, qty(now.qty), h('small', {}, p.unit)),
      (s?.low || note) && h('span', { class: 'sub' }, [s?.low && t('stock.below', { n: qty(s.use_min) }), note].filter(Boolean).join(', '))),
    h('span', { class: 'gap' }), btn(t('stock.use'), () => useWin(p, ship, now.qty, reload), '', { disabled: !now.qty, title: now.qty ? null : t('stock.nothing_to_use') }), btn(t('stock.count'), () => countWin(p, ship, now.qty, reload)))
      : h('div', { class: 'now' }, h('span', { class: 'sub' }, t('stock.no_ship')), h('span', { class: 'gap' }), btn(t('home.add_ship'), () => shipWin({ done: reload }))),
    s?.unit_check && h('div', { class: 'trouble calm' }, t('stock.unit_check_says')),
    facts([[t('stock.number'), p.number && `${p.number} (${code('number_kind', p.number_kind)})`], [t('stock.spec'), p.spec], [t('stock.maker'), p.maker], [t('stock.gear'), p.gear], [t('stock.model'), p.model], [t('stock.serial'), p.serial], [t('stock.class'), code('class', p.class)], [t('stock.lead'), p.lead_days != null && t('stock.days', { n: p.lead_days })], [t('stock.memo'), p.memo]].map(([k, v]) => [k, v || null])),
    rows.length > 0 && [h('div', { class: 'bar' }, h('h2', {}, t('stock.ships')), h('span', { class: 'gap' }), ship && btn([svg('pen', 14), t('stock.edit_ship', { ship: ship.name })], () => stockForm(p, s, ship, reload), 'quiet')),
      h('div', { class: 'table tight' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('stock.ship')), ['now', 'min', 'max'].map((k) => h('th', { class: 'num' }, t('stock.' + k))), h('th', {}, t('stock.place')))),
        h('tbody', {}, rows.map((x) => h('tr', { class: 'choice', 'data-id': x.ship.id, 'aria-selected': x.ship.id === me.ship, onclick: () => choose(x.ship.id) }, h('td', {}, h('button', { class: 'open', type: 'button', 'aria-pressed': x.ship.id === me.ship }, x.ship.name)), h('td', { class: 'num' }, h('b', { class: x.low ? 'late' : null }, qty(x.qty))), h('td', { class: 'num' }, own(x.min, x.use_min, p.min)), h('td', { class: 'num' }, own(x.max, x.use_max, p.max)),
          h('td', {}, F.ships.find((y) => y.id === x.ship.id)?.places.find((y) => y.id === x.place_id)?.name))))))],
    h('div', { class: 'bar' }, h('h2', {}, t('stock.history')), h('span', { class: 'sub' }, rows.length > 1 && ship?.name)),
    history.rows.length ? h('ul', { class: 'lines moves', id: 'part-history' }, history.rows.map(moveRow), history.more && h('li', { class: 'more' }, btn(t('common.more'), async () => {
      try { const next = await call('stock.history', { part_id: p.id, ship_id: me.ship, offset: history.rows.length }); if (me.history === history) { me.history = { rows: [...history.rows, ...next.rows], more: next.more }; me.win.draw() } } catch (e) { sayError(e) }
    }))) : h('p', { class: 'nothing' }, t('stock.no_history')),
    h('div', { class: 'bar' }, h('h2', {}, t('stock.prices'))),
    prices.length ? priceList(prices, true) : h('p', { class: 'nothing' }, t('stock.no_prices')),
    h('div', { class: 'bar' }, h('h2', {}, t('attach.title'))), filesBox('part', p.id, p.files, { onchange: reload }),
  ]
}
const moveRow = (m) => h('li', { 'data-id': m.id }, h('span', { class: 'sub num' }, shortDate(m.date)),
  h('span', { class: 'duo' }, h('span', { class: 'clip' }, code('move', m.kind), m.used_for && `, ${m.used_for}`, m.order && [' ', link(m.order.number, () => go(`orders/${m.order.id}`))]), m.reason && h('span', { class: 'sub clip' }, m.reason)),
  h('b', { class: 'num' }, `${m.delta > 0 ? '+' : ''}${qty(m.delta)}`), h('span', { class: 'sub num', title: t('stock.left') }, qty(m.left)))
const priceList = (rows, links) => h('ul', { class: 'lines prices' }, rows.map((r) => h('li', { 'data-id': r.order_id }, h('span', { class: 'sub num' }, shortDate(r.date)), h('span', { class: 'duo' }, h('span', { class: 'clip' }, r.supplier), links ? link(r.order_number, () => go(`orders/${r.order_id}`)) : h('span', { class: 'sub clip' }, r.order_number)), h('span', { class: 'num right' }, h('b', {}, money(r.price, r.currency)), h('span', { class: 'sub' }, qty(r.qty, r.unit))))))
/** What the part cost before, beside `anchor`. */
async function pricesNote(anchor, { part_id = null, number = '', maker = '' }) {
  try {
    const { rows } = await call('prices', part_id ? { part_id } : { number, maker })
    if (anchor.isConnected) pop(anchor, h('div', { class: 'note wide' }, h('h3', {}, t('stock.prices')), rows.length ? priceList(rows, false) : h('p', { class: 'sub' }, t('stock.no_prices'))))
  } catch (e) { sayError(e) }
}
function partFoot(me, reload) {
  const p = me.part
  return [btn([svg('pen', 15), t('common.edit')], () => partForm({ part: p, done: reload })), h('span', { class: 'gap' }), moreBtn(() => [
    [p.hidden ? t('stock.show_again') : t('stock.hide'), () => keep('part.save', { id: p.id, ver: p.ver, fields: { ...partFields(p), hidden: !p.hidden } }, reload, reload)],
    !p.used && [t('common.delete'), async () => { const r = await act(() => call('part.delete', { id: p.id })); if (r) { me.win.close(true); sayUndo(t('common.deleted'), r) } }, { danger: true, icon: 'trash' }],
  ])]
}

// ---------- windows of a part ----------
const partFields = (p) => Object.fromEntries([['name', ''], ['number', ''], ['number_kind', 'maker'], ['spec', ''], ['maker', ''], ['gear', ''], ['model', ''], ['serial', ''], ['unit', 'EA'], ['class', 'spare'], ['memo', ''], ['min', null], ['max', null], ['lead_days', null], ['weight', 'normal'], ['hazard', false], ['hidden', false]].map(([k, v]) => [k, p?.[k] ?? v]))
/** Adds a part, or changes `part`. `done` gets the saved part. */
function partForm({ part = null, done }) {
  const f = partFields(part), was = partFields(part)
  let same = null, offers = [], bad = null, timer, asked = 0
  const text = (k, extra = {}, wide = false) => field(t('stock.' + k), input(f[k], (v) => { f[k] = v }, { maxlength: 120, ...extra }), { wide })
  const number = (k) => field(t('stock.' + (k === 'lead_days' ? 'lead_field' : k)), numInput(f[k], (v) => { f[k] = asNumber(v) }))
  const suggest = (v) => {
    f.name = v
    clearTimeout(timer)
    const mine = ++asked
    if (part) return
    timer = setTimeout(async () => {
      const items = v.trim().length < 2 ? [] : (await call('inventory.suggest', { text: v }).catch(() => ({ items: [] }))).items
      if (mine === asked && (items.length || offers.length)) { offers = items; win.draw() }
    }, 300)
  }
  const send = async (same_ok = false) => {
    bad = f.name.trim() ? null : t('common.required')
    if (bad) { win.draw(); return win.box.querySelector('[data-first]').focus() }
    await keep('part.save', { id: part?.id ?? null, ver: part?.ver ?? null, fields: f, same_ok }, (r) => {
      if (r.same) { same = r.same; return win.draw() }
      win.close(true)
      done?.(r)
      if (part) say(t('common.saved')); else say(t('stock.added', { name: r.name }), { act: [t('stock.open_it'), () => goPart(r.id, U.ship)] })
    }, () => { win.close(true); done?.() })
  }
  const win = openWin({
    title: () => (part ? t('stock.edit_part') : t('stock.new_part')), w: 640, dirty: () => differs(f, was),
    body: () => [
      same && h('div', { class: 'trouble' }, h('span', {}, t('stock.same', { name: same.name })), h('span', { class: 'gap' }), btn(t('stock.open_it'), async () => { const { id } = same; if (await win.close()) goPart(id, U.ship) }), btn(t('stock.add_anyway'), () => send(true))),
      h('div', { class: 'form' }, field(t('stock.name'), input(f.name, suggest, { maxlength: 512, 'data-first': true, required: true }), { wide: true, bad }),
        offers.length > 0 && h('div', { class: 'wide offers' }, h('span', { class: 'sub' }, t('stock.offers')), offers.map((o) => btn([h('span', { class: 'clip' }, o.name), h('span', { class: 'sub clip' }, [o.detail, o.sku].filter(Boolean).join(', '))], () => { Object.assign(f, { name: o.name, number: o.sku || f.number, spec: o.detail || f.spec, from_item: o.id }); offers = []; win.draw() }, '', { 'data-id': o.id }))),
        text('number', { maxlength: 80 }), field(t('stock.number_kind'), pick(f.number_kind, codes('number_kind', CODES.number_kind), (v) => { f.number_kind = v })), text('spec'),
        field(t('stock.unit'), input(f.unit, (v) => { f.unit = v }, { list: 'units', maxlength: 10 })), field(t('stock.class'), pick(f.class, codes('class', CODES.class), (v) => { f.class = v })), field(t('stock.weight'), pick(f.weight, codes('weight', CODES.weight), (v) => { f.weight = v })),
        number('min'), number('max'), number('lead_days'), text('gear'), text('maker'), text('model'), text('serial'),
        h('div', { class: 'rest' }, field(t('stock.memo'), h('textarea', { rows: 1, maxlength: 2000, value: f.memo, oninput: (e) => { f.memo = e.target.value } }))),
        h('label', { class: 'check wide' }, h('input', { type: 'checkbox', checked: f.hazard, onchange: (e) => { f.hazard = e.target.checked } }), t('stock.hazard'))),
      h('datalist', { id: 'units' }, F.units.map((u) => h('option', { value: u }))),
    ],
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(part ? t('common.save') : t('stock.add_it'), () => send(), 'main', { id: 'part-save' })],
  })
  return win
}
/** The least, the most and the place on one ship. */
function stockForm(p, s, ship, done) {
  const f = { min: s?.min ?? null, max: s?.max ?? null, place_id: s?.place_id ?? null, memo: s?.memo ?? '', place: '' }, was = { ...f }
  const places = F.ships.find((x) => x.id === ship.id).places
  const send = async () => {
    if (f.place_id === 'new') {
      if (!f.place.trim()) return win.box.querySelector('#new-place').focus()
      const made = await act(() => call('places.save', { id: null, ship_id: ship.id, name: f.place }))
      if (!made) return
      places.push({ id: made.id, name: f.place.trim() })
      f.place_id = made.id
    }
    await keep('stock.set', { part_id: p.id, ship_id: ship.id, ver: s?.ver ?? null, min: f.min, max: f.max, place_id: f.place_id, memo: f.memo }, () => { win.close(true); done(); say(t('common.saved')) }, () => { win.close(true); done() })
  }
  const least = (k) => field(t('stock.' + k), numInput(f[k], (v) => { f[k] = asNumber(v) }, { placeholder: p[k] == null ? '' : t('stock.all_ships', { n: qty(p[k]) }), 'data-first': k === 'min' }))
  const win = openWin({
    title: () => t('stock.on_ship', { ship: ship.name }), w: 480, dirty: () => differs(f, was),
    body: () => h('div', { class: 'form' }, least('min'), least('max'),
      field(t('stock.place'), pick(f.place_id ?? '', [['', t('common.none')], ...places.map((x) => [x.id, x.name]), ['new', t('stock.new_place')]], (v) => { f.place_id = v === 'new' ? v : v ? Number(v) : null; win.draw(); if (v === 'new') win.box.querySelector('#new-place').focus() }), { wide: f.place_id !== 'new' }),
      f.place_id === 'new' && field(t('stock.new_place_name'), input(f.place, (v) => { f.place = v }, { id: 'new-place', maxlength: 60 })),
      field(t('stock.memo'), input(f.memo, (v) => { f.memo = v }, { maxlength: 500 }), { wide: true })),
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(t('common.save'), send, 'main')],
  })
}
function useWin(p, ship, now, done) {
  const f = { qty: null, date: F.today, used_for: '', reason: '' }, was = { ...f }
  const send = async () => {
    if (f.qty == null) return win.box.querySelector('[data-first]').focus()
    if (await act(() => call('stock.use', { part_id: p.id, ship_id: ship.id, ...f, qty: asNumber(f.qty) }))) { win.close(true); done(); say(t('stock.used', { n: qty(asNumber(f.qty), p.unit) })) }
  }
  const win = openWin({
    title: () => t('stock.use'), w: 480, dirty: () => differs(f, was),
    body: () => [h('p', { class: 'about' }, h('b', { class: 'clip' }, p.name), h('span', { class: 'sub' }, t('stock.has', { ship: ship.name, n: qty(now, p.unit) }))),
      h('div', { class: 'form' }, field(t('stock.use_qty', { unit: p.unit }), numInput(f.qty, (v) => { f.qty = v }, { 'data-first': true })), field(t('stock.date'), dateInput(f.date, (v) => { f.date = v }, { max: F.today })),
        field(t('stock.used_for'), input(f.used_for, (v) => { f.used_for = v }, { maxlength: 200 }), { wide: true }), field(t('stock.reason'), input(f.reason, (v) => { f.reason = v }, { maxlength: 500 }), { wide: true }))],
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(t('stock.use_save'), send, 'main')],
  })
}
function countWin(p, ship, now, done) {
  const f = { qty: null, date: F.today, reason: '' }, was = { ...f }
  let seen = now, moved = false
  const send = async () => {
    if (f.qty == null) return win.box.querySelector('[data-first]').focus()
    const r = await act(() => call('stock.count', { part_id: p.id, ship_id: ship.id, ...f, qty: asNumber(f.qty), seen }))
    if (!r) return
    if (r.moved) { seen = r.moved.qty; moved = true; return win.draw() }
    win.close(true); done(); say(t('stock.counted', { n: qty(asNumber(f.qty), p.unit) }))
  }
  const win = openWin({
    title: () => t('stock.count'), w: 480, dirty: () => differs(f, was),
    body: () => [h('p', { class: 'about' }, h('b', { class: 'clip' }, p.name), h('span', { class: 'sub' }, t('stock.has', { ship: ship.name, n: qty(seen, p.unit) }))),
      moved && h('div', { class: 'trouble' }, t('stock.moved', { n: qty(seen, p.unit) })),
      h('div', { class: 'form' }, field(t('stock.count_qty', { unit: p.unit }), numInput(f.qty, (v) => { f.qty = v }, { 'data-first': true })), field(t('stock.date'), dateInput(f.date, (v) => { f.date = v }, { max: F.today })), field(t('stock.reason'), input(f.reason, (v) => { f.reason = v }, { maxlength: 500 }), { wide: true }))],
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(moved ? t('stock.count_anyway') : t('stock.count_save'), send, 'main')],
  })
}

// ---------- filling up ----------
/** What is short on a ship becomes a request. `picked` are rows of the stock table that go in as well. */
function needsWin(ship, picked = []) {
  const ships = shownShips()
  let at = ship ?? (ships.length === 1 ? ships[0].id : null), rows = null, failed = null, turnOf = 0, first
  const shot = () => JSON.stringify(rows?.map((r) => [r.on, r.want]))
  const load = async () => {
    const mine = ++turnOf
    rows = failed = null
    win?.draw()
    try {
      const r = await call('stock.needs', { ship: at })
      if (mine !== turnOf) return
      const more = picked.filter((p) => !r.rows.some((x) => x.part_id === p.part_id)).map((p) => { const s = p.ships?.find((x) => x.ship.id === at) ?? (U.ship === at ? p : { qty: 0 }); return { part_id: p.part_id, name: p.name, number: p.number, unit: p.unit, weight: p.weight, qty: s.qty, min: s.min, max: s.max, coming: null, asked: 0, fill: null, on: true } })
      rows = [...more, ...r.rows].map((x) => ({ ...x, on: picked.length ? picked.some((p) => p.part_id === x.part_id) : x.on, want: x.fill || null }))
    } catch (e) { if (mine !== turnOf) return; failed = errText(e) }
    first = shot()
    win.draw()
  }
  const send = async () => {
    const chosen = rows.filter((r) => r.on), blank = chosen.find((r) => !(Number(r.want) > 0))
    if (blank) { for (const r of chosen) r.bad = !(Number(r.want) > 0); win.draw(); return win.box.querySelector(`[data-id="${blank.part_id}"] input.num`).focus() }
    const r = await act(() => call('requests.fill', { ship_id: at, rows: chosen.map((x) => ({ part_id: x.part_id, qty: asNumber(x.want) })) }))
    if (r) { TICKED.clear(); win.close(true); go(`requests/${r.id}`) }
  }
  const shipPick = () => {
    const box = pick(at ?? '', ships.map((s) => [s.id, s.name]), async (v) => {
      if (win.dirty() && !(await confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave'), true))) { box.value = at; return }
      at = Number(v); load()
    }, { class: 'auto', 'aria-label': t('stock.ship') })
    return box
  }
  const line = (r) => h('tr', { 'data-id': r.part_id }, h('td', { class: 'tick' }, h('label', {}, h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('stock.choose', { name: r.name }), onchange: (e) => { r.on = e.target.checked; win.draw() } }))),
    h('td', { class: 'what' }, h('div', { class: 'duo' }, h('span', { class: 'tags' }, h('b', { class: 'clip' }, r.name), weightTag(r.weight)), h('span', { class: 'sub clip' }, r.number))),
    h('td', { class: 'num' }, h('b', { class: r.min != null && r.qty < r.min ? 'late' : null }, qty(r.qty))), h('td', { class: 'num' }, qty(r.min)), h('td', { class: 'num' }, qty(r.max)),
    h('td', {}, [r.coming > 0 && t('stock.is_coming', { n: qty(r.coming) }), r.asked > 0 && t('stock.is_asked', { n: qty(r.asked) }), r.coming_unknown > 0 && t('stock.coming_unknown', { n: r.coming_unknown })].filter(Boolean).map((x) => h('div', { class: 'sub' }, x))),
    h('td', { class: 'num' }, h('span', { class: 'amount' }, numInput(r.want, (v) => { const on = v != null; r.want = v; r.bad = false; if (r.on !== on) { r.on = on; win.draw() } }, { 'aria-label': t('stock.fill_of', { name: r.name }), 'aria-invalid': r.bad ? 'true' : null }), h('span', { class: 'sub' }, r.unit))))
  const win = openWin({
    title: () => t('stock.needs_title'), w: 760, dirty: () => rows != null && shot() !== first,
    body: () => {
      if (!ships.length) return emptyBox(t('stock.no_ship'), [btn(t('home.add_ship'), () => shipWin({ done: () => { win.close(true); needsWin(null) } }), 'main')])
      if (at == null) return [h('p', { class: 'sub ask' }, t('stock.which_ship')), h('ul', { class: 'lines' }, ships.map((s) => h('li', { 'data-id': s.id }, h('button', { class: 'todo', type: 'button', onclick: () => { at = s.id; load() } }, svg('ship'), h('b', { class: 'clip' }, s.name), svg('open', 14)))))]
      return [ships.length > 1 && h('div', { class: 'ask' }, shipPick()), failed ? h('div', { class: 'trouble' }, h('span', {}, failed), h('span', { class: 'gap' }), btn(t('error.retry'), load)) : !rows ? h('div', { class: 'load' }, spin(), t('common.loading')) : !rows.length ? emptyBox(t('stock.none_low')) :
        h('div', { class: 'table needs' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'tick' }), h('th', {}, t('stock.name')), ['now', 'min', 'max'].map((k) => h('th', { class: 'num' }, t('stock.' + k))), h('th', {}, t('stock.on_way')), h('th', { class: 'num' }, t('stock.fill_qty')))), h('tbody', {}, rows.map(line))))]
    },
    foot: () => { const n = rows?.filter((r) => r.on).length ?? 0; return rows?.length > 0 && [h('span', { class: 'sub' }, n ? t('stock.n_lines', { n }) : t('stock.pick_lines')), h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(t('stock.needs_go'), send, 'main', { id: 'needs-go', disabled: !n })] },
  })
  if (at != null && ships.length) load()
}

/** Parts to put into a document. `done` gets them as its lines. */
function partPicker({ ship = null, done }) {
  const chosen = new Map()
  let text = '', rows = null, more = false, failed = null, mine = 0
  const read = async (offset = 0) => {
    const turnOf = ++mine
    failed = null
    try {
      const d = await call('stock.list', { ship, text, low: false, weight: null, place: null, gear: null, sort: 'name', dir: 'asc', offset })
      if (turnOf !== mine) return
      rows = offset ? [...rows, ...d.rows] : d.rows
      more = d.more
    } catch (e) { if (turnOf !== mine) return; failed = errText(e) }
    win.draw()
  }
  const send = async () => {
    const items = await act(() => Promise.all([...chosen].map(async ([id, n]) => { const p = await call('part.get', { id, ship: null }); return { part_id: id, number: p.number, number_kind: p.number_kind, name: p.name, spec: p.spec, maker: p.maker, gear: p.gear, model: p.model, serial: p.serial, unit: p.unit, qty: asNumber(n), memo: '', hazard: p.hazard } })))
    if (items) { win.close(true); done(items) }
  }
  const line = (r) => h('tr', { 'data-id': r.part_id }, h('td', { class: 'tick' }, h('label', {}, h('input', { type: 'checkbox', checked: chosen.has(r.part_id), 'aria-label': t('stock.choose', { name: r.name }), onchange: (e) => { if (e.target.checked) chosen.set(r.part_id, null); else chosen.delete(r.part_id); win.draw() } }))),
    h('td', { class: 'what' }, h('div', { class: 'duo' }, h('span', { class: 'tags' }, h('b', { class: 'clip' }, r.name), r.low && state(t('stock.low'), 'late')), h('span', { class: 'sub clip' }, [numberOf(r), r.spec, r.gear].filter(Boolean).join(', ')))),
    h('td', { class: 'num' }, qty(r.qty)), h('td', { class: 'num' }, h('span', { class: 'amount' }, numInput(chosen.get(r.part_id), (v) => { const had = chosen.has(r.part_id); chosen.set(r.part_id, v); if (!had) win.draw() }, { 'aria-label': t('stock.qty_of', { name: r.name }) }), h('span', { class: 'sub' }, r.unit))))
  const win = openWin({
    title: () => t('stock.from_parts'), w: 640, dirty: () => chosen.size > 0,
    body: () => [h('div', { class: 'ask' }, finder(text, t('stock.find'), (v) => { text = v; read() }, { 'data-first': true })), failed ? h('div', { class: 'trouble' }, h('span', {}, failed), h('span', { class: 'gap' }), btn(t('error.retry'), () => read())) : !rows ? h('div', { class: 'load' }, spin(), t('common.loading')) : !rows.length ? emptyBox(text ? t('stock.none_found') : t('stock.empty')) :
      h('div', { class: 'table needs' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'tick' }), h('th', {}, t('stock.name')), h('th', { class: 'num' }, t('stock.now')), h('th', { class: 'num' }, t('stock.qty')))), h('tbody', {}, rows.map(line))), more && h('div', { class: 'more' }, btn(t('common.more'), () => read(rows.length))))],
    foot: () => [h('span', { class: 'sub' }, chosen.size ? t('stock.n_lines', { n: chosen.size }) : t('stock.pick_lines')), h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(t('stock.put_in'), send, 'main', { disabled: !chosen.size })],
  })
  read()
}

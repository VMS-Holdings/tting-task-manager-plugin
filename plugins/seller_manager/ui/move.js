// Products at Naver: chosen, brought here with their pictures, priced for Coupang and sent.
const MOVE_MAX = 20, COUPANG_OPTIONS = 200
let MOVE = null

/** Names the seller has at Naver, a page at a time. */
async function moreNaver(m) {
  const run = m.busy = {}
  draw()
  try {
    const r = await job('reg.naver_products', { store: m.store, page: m.page + 1 })
    if (m.busy !== run) return
    if (r.ok) Object.assign(m, { page: m.page + 1, partly: r.whole === false, rows: [...m.rows, ...r.rows], more: r.more, bad: null })
    else m.bad = whyText(r.trouble, storeOf(m.store).name).join(' ')
  } catch (e) { if (m.busy === run) m.bad = errorText(e) }
  if (m.busy !== run) return
  m.busy = null
  draw()
}
/** One Naver product as a product here, with its pictures. One brought here before is opened as it is. */
async function bringNaver(store, row) {
  const r = await job('reg.naver_item', { store, no: row.no })
  if (!r.ok) throw new Error(whyText(r.trouble, storeOf(store).name).join(' '))
  const photos = await keepUrls(r.images.slice(0, PHOTO_MAX))
  const body = { ...blankBody(), photos, price: r.price, stock: r.stock, origin: r.origin, maker: r.maker, brand: r.brand, texts: r.texts, extras: r.extras, option_name: r.option_name, option_name2: r.option_name2, options: r.options, tax_free: r.tax_free, tags: r.tags, html: r.html, stores: [store], cats: { naver: { id: r.category.id, path: row.category } } }
  const { id } = await call('reg.save', { name: r.name, body, listed: { store, market_no: row.no, shop_no: row.shop_no, there: r.there } })
  return Object.assign(await readProduct(id), { leftOut: r.left_out })
}

function openMove() {
  const [from, to] = [working('naver')[0], working('coupang')[0]]
  MOVE = { store: from?.id, to: to?.id, rows: [], page: 0, more: false, on: new Set(), pct: 7, unit: 1000, items: [] }
  go('register', 'move')
  if (from && to) moreNaver(MOVE)
}
const storePick = (now, list, set, disabled) => list.length > 1 && pickBox(now, list.map((s) => [s.id, s.name]), (v) => set(Number(v)), { label: t('reg.which_store'), 'data-k': 'which-' + list[0].market, disabled })
function moveList() {
  const m = MOVE, back = () => go('register', 'start')
  if (!m.store || !m.to) return [head(t('move.title'), { back }), h('div', { class: 'body' }, emptyBox(t('move.need_both'), t('move.need_both_note'), btn(t('stores.add'), () => go('stores', 'pick'), 'primary')))]
  const free = m.rows.filter((r) => !r.dup), n = m.on.size
  const set = (no, on) => { on ? m.on.add(no) : m.on.delete(no); draw() }
  return [head(t('move.title'), { back, side: storePick(m.store, working('naver'), (id) => { Object.assign(m, { store: id, rows: [], page: 0, more: false, bad: null, on: new Set() }); moreNaver(m) }, !!m.going) }), h('div', { class: 'body' },
    m.bad && notice('bad', m.bad, null, btn(t('common.retry'), () => moreNaver(m))),
    m.partly && notice('w', t('move.partly'), t('move.partly_note')),
    m.rows.length > 0 && listed(h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', { class: 'ck' }, checkAll(free.length > 0 && free.slice(0, MOVE_MAX).every((r) => m.on.has(r.no)), (on) => { m.on = new Set(on ? free.slice(0, MOVE_MAX).map((r) => r.no) : []); draw() }, t('move.all'), { 'data-k': 'mv-all', disabled: !!m.going })), h('th', {}, t('reg.product')), h('th', { class: 'r' }, t('move.naver_price')), h('th', {}, t('market.coupang')))),
      h('tbody', {}, m.rows.map((r) => h('tr', { class: r.dup ? 'off' : null }, h('td', { class: 'ck' }, checkBox(m.on.has(r.no), (on) => set(r.no, on), r.name, { id: 'mv-' + r.no, disabled: r.dup || !!m.going })), h('td', {}, h('label', { class: 'name', for: 'mv-' + r.no }, thumbSrc(r.image), h('span', {}, r.name))),
        h('td', { class: 'r num' }, won(r.price), r.off > 0 && h('div', { class: 'sub' }, t('move.off', { price: won(r.off) }))), h('td', {}, r.dup ? mark('ok', t('move.there')) : h('span', { class: 'sub' }, t('reg.st_none')))))))),
    m.busy ? h('p', { class: 'sub going' }, spin(), t('move.reading')) : m.more ? btn(t('common.more'), () => moreNaver(m), 'more-btn') : !m.rows.length && !m.bad && emptyBox(t('move.none'))),
  foot(n > MOVE_MAX ? t('move.max', { n: MOVE_MAX }) : '', bigBtn(m.going ? t('move.bringing', { done: m.going.done, all: n }) : n ? t('move.go_price', { n }) : t('move.choose'), bringChosen, { busy: !!m.going, disabled: !n || n > MOVE_MAX }))]
}
async function bringChosen() {
  const m = MOVE
  if (m.going) return
  m.going = { done: 0 }
  m.items = []; m.lost = []
  draw()
  for (const row of m.rows.filter((r) => m.on.has(r.no))) {
    try {
      const p = await bringNaver(m.store, row)
      if (p.body.options.length > COUPANG_OPTIONS) m.lost.push([p.name, t('move.too_many')])
      else m.items.push(p)
    } catch (e) { m.lost.push([row.name, e.message.startsWith('error.') ? errorText(e) : e.message]) }
    m.going.done++
    draw()
  }
  m.going = null
  if (MOVE !== m) return
  if (!m.items.length) { toast(m.lost[0]?.[1] ?? t('error.failed'), 'error'); return draw() }
  await knowPhotos(m.items.map((p) => p.body.photos[0])).catch(() => {})
  reprice()
  closeHost()
  goOn('register.move', 'price')
  const coupang = storeOf(m.to), again = () => { if (MOVE === m && isAt('register.price')) draw() }
  await Promise.all(m.items.map((p) => Promise.all([loadGuesses(p, [coupang]), loadAsks(p, coupang)]).then(again)))
}
/** Percent on top, then to the nearest `unit` with halves going up. What costs anything never becomes free. */
const coupangPrice = (price) => price > 0 ? Math.max(MOVE.unit, Math.floor(price * (100 + MOVE.pct) / 100 / MOVE.unit + 0.5) * MOVE.unit) : 0
function reprice() {
  for (const p of MOVE.items) {
    const b = p.body, prices = () => JSON.stringify([b.cprice, b.options.map((o) => o.cextra)]), was = prices()
    b.cprice = coupangPrice(b.price)
    b.options.forEach((o) => { o.cextra = o.extra ? coupangPrice(b.price + o.extra) - b.cprice : 0 })
    if (prices() !== was) p.touch()
  }
}
const priceRows = () => MOVE.items.map(({ body: b, name }) => h('tr', {}, h('td', {}, h('span', { class: 'name' }, thumbOf(b.photos[0]), h('span', {}, name, b.tax_free && h('span', { class: 'sub' }, ` ${t('reg.tax_free')}`)))), h('td', { class: 'r num' }, won(b.price)), h('td', { class: 'r num' }, h('b', {}, won(b.cprice))), h('td', { class: 'r num sub' }, (b.cprice >= b.price ? '+' : '') + won(b.cprice - b.price))))
const moveNeeds = () => {
  const store = storeOf(MOVE.to)
  return [...MOVE.items.flatMap((p) => {
    const basics = basicsLeft(p), own = productNeeds(p, [store], p.touch)
    if (basics.length) own.unshift({ key: 'basics', title: t('need.basics'), done: () => false, body: () => [h('p', { class: 'sub' }, basics.join(', ')), btn(t('need.write'), () => p.saving().then(() => edit(p.id), tell))] })
    return own.map((n) => ({ ...n, key: `${p.id}-${n.key}`, note: p.name }))
  }), ...sellerNeeds([store]), ...(SELLER.photo_place === 'paste' ? MOVE.items.map((p) => addressNeed(p)) : [])]
}
function movePrice() {
  const m = MOVE, needs = moveNeeds(), left = leftIn(needs)
  const live = () => { reprice(); swap('mv-out', priceRows()); listed(byId('mv-out').parentNode) }
  const label = (n) => n ? t('reg.left', { n }) : t('move.send', { n: m.items.length })
  const touched = () => { const n = leftIn(needs), send = byId('send'); swap('need-n', n ? t('need.n', { n }) : t('need.all')); if (send) { send.disabled = n > 0; send.replaceChildren(label(n)) } swap('foot-note', n ? '' : t('reg.real')) }
  const unlike = ['extra', 'text', 'stock'].map((k) => [k, m.items.filter((p) => p.leftOut?.includes(k))]).filter((x) => x[1].length)
  return [head(t('move.price'), { back: () => go('register', 'move'), side: storePick(m.to, working('coupang'), (id) => { m.to = id; draw() }) }), h('div', { class: 'body' },
    m.lost.length > 0 && notice('w', t('move.lost', { n: m.lost.length }), m.lost.map(([name, why]) => `${name}: ${why}`).join(' ')),
    unlike.map(([k, of]) => notice('w', t('move.out_' + k), of.map((p) => p.name).join(', '))),
    h('div', { class: 'rule' }, h('span', {}, t('move.rule_1')), numberBox(m.pct, (v) => { m.pct = v ?? 0; live() }, { unit: 'common.percent', label: t('move.pct'), cls: 'pc', 'data-k': 'mv-pct' }), h('span', {}, t('move.rule_2')), pickBox(m.unit, [1000, 100].map((u) => [u, won(u)]), (v) => { m.unit = Number(v); live() }, { label: t('move.unit'), 'data-k': 'mv-unit' }), h('span', {}, t('move.rule_3'))),
    listed(h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', {}, t('reg.product')), h('th', { class: 'r' }, t('market.naver_short')), h('th', { class: 'r' }, t('market.coupang')), h('th', { class: 'r' }, t('move.diff')))), h('tbody', { id: 'mv-out', 'aria-live': 'polite' }, priceRows()))),
    h('section', { class: 'need slim' }, h('h3', { id: 'need-n', 'aria-live': 'polite' }, left ? t('need.n', { n: left }) : t('need.all')), needs.map((n) => needItem(n, touched)))),
  foot(left ? '' : t('reg.real'), bigBtn(label(left), sendMoved, { id: 'send', disabled: left > 0 }))]
}
async function sendMoved() {
  const m = MOVE
  if (m.sending) return
  m.sending = true
  for (const p of m.items) if (!p.body.stores.includes(m.to)) { p.body.stores.push(m.to); p.touch() }
  try { await flushSeller(); await flushAddresses(); await Promise.all(m.items.map((p) => p.saving())) } catch (e) { m.sending = false; return tell(e) }
  m.done = false
  m.items.forEach((p) => Object.assign(p, { res: { state: 'none' }, seen: { name: p.name.trim(), body: structuredClone(p.body) } }))
  go('register', 'moved')
  for (const p of m.items) await sendOne(m, p)
  m.done = true
  m.sending = false
  draw()
}
async function sendOne(m, p) {
  if (p.res.state === 'run') return
  p.res = { state: 'run' }; draw()
  try {
    const r = await job('reg.send', { id: p.id, store: m.to, ...p.seen })
    p.res = r.ok ? { state: r.state, why: r.left_tags?.length ? [tagsLeft(r.left_tags)] : null } : { state: 'bad', why: whyText(r.trouble, t('market.coupang')) }
  } catch (e) { p.res = { state: 'bad', why: [errorText(e)] } }
  const now = p.res.state === 'bad' && await call('reg.get', { id: p.id }).catch(() => null)
  if (now && now.listings.some((l) => l.store === m.to && ['unsure', 'sending'].includes(l.state))) Object.assign(p.res, { state: 'unsure', why: [...p.res.why, t('reg.unsure_note')] })
  draw()
}
function moveDone() {
  const m = MOVE, sent = m.items.filter((p) => ['ok', 'wait'].includes(p.res?.state)).length, list = () => go('register', 'list')
  return [head(m.done ? t('move.sent', { n: sent }) : t('move.sending'), { back: m.done ? list : null }), h('div', { class: 'body' }, h('ul', { class: 'rows flat', 'aria-live': 'polite' }, m.items.map((p) => h('li', {}, h('div', {}, thumbOf(p.body.photos[0]), h('span', { class: 'who' }, h('strong', {}, p.name), h('span', { class: 'sub num' }, won(p.body.cprice)), p.res.why?.map((w) => h('span', { class: 'sub' }, w))),
    mark(RESULT[p.res.state][0], t(RESULT[p.res.state][1])), m.done && p.res.state === 'bad' && btn(t('reg.repair'), () => edit(p.id)), m.done && p.res.state === 'unsure' && btn(t('reg.look_again'), () => sendOne(m, p)))))),
  m.done && h('p', { class: 'sub after' }, t('move.stays')), m.done && btn(t('reg.see_list'), list))]
}

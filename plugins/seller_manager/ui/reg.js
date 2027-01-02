// 상품 등록: the list, one product, and sending it to the stores.
let SELLER = null
const REG = { list: null, filter: 'all', p: null, scope: null, res: {}, grab: null, live: {} }
const blankBody = () => ({ photos: [], price: 0, cprice: 0, stock: 100, origin: '', maker: '', brand: '', option_name: '', option_name2: '', options: [], texts: [], extras: [], tags: [], desc: '', html: '', page: { id: 0, photos: [] }, stores: working().map((s) => s.id), cats: {}, attrs: {}, certs: {}, notice_kind: '', notices: {}, source: {}, cost: {} })

async function loadProducts() {
  const r = await call('reg.list')
  REG.list = r.products
  knowSeller(r.seller)
}
function clock(seconds) { return new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit' }).format(new Date(seconds * 1000)) }
const shortDay = (seconds) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric' }).format(new Date(seconds * 1000))

// ---------- one product ----------
/** One object for each product, however many screens show it, so none of them writes back an older copy. */
const PRODUCTS = new Map()
/** One kept product, or a new one with what is already known about it. A new one nobody wrote anything in is not kept. */
async function readProduct(id, begin = {}) {
  let p = PRODUCTS.get(id)
  if (id) {
    await p?.saving()
    const { name, body, changed_at, listings, seller } = await call('reg.get', { id })
    if (!p || p.gone) PRODUCTS.set(id, p = keeps({ id, name, body }, sendProduct))
    if (!p.dirty) Object.assign(p, { name, body, changed_at })
    p.listings = listings
    knowSeller(seller)
  } else {
    p = keeps({ id: 0, begun: true, name: begin.name ?? '', body: { ...blankBody(), ...begin.body }, listings: [] }, sendProduct)
    if (!SELLER) await loadProducts()
  }
  await knowPhotos([...p.body.photos, ...p.body.page.photos, ...SELLER.notice.photos])
  return p
}
async function sendProduct(p) {
  const r = await call('reg.save', { id: p.id, name: p.name.trim(), body: p.body })
  p.id = r.id
  PRODUCTS.set(p.id, p)
  p.changed_at = r.changed_at
  tellPlace()
  if (REG.p === p && isAt('register.edit')) swap('foot-note', savedNote())
}
/** The product being written is saved before another takes its place. */
async function openProduct(id, begin) {
  await leave(REG.p)
  REG.p = await readProduct(id, begin)
}
async function edit(id, begin) {
  try { await openProduct(id, begin) } catch (e) { tell(e); return REG.p?.dirty && go('register', 'edit') }
  go('register', 'edit')
  lookNow(REG.p)
  return true
}
const savedNote = () => REG.p.changed_at ? t('reg.saved', { time: clock(REG.p.changed_at) }) : ''

function regList() {
  if (!REG.list) return [head(t('reg.products')), h('div', { class: 'body' }, spin())]
  const make = () => go('register', 'start')
  if (!REG.list.length) return [head(t('reg.products')), h('div', { class: 'body' }, emptyBox(t('reg.none'), STATE.stores.length ? t('reg.none_note') : t('reg.no_store'),
    btn(t('reg.make'), make, 'primary', { icon: 'plus' }), !STATE.stores.length && btn(t('stores.add'), () => go('stores', 'pick'))))]
  const parts = { all: () => true, draft: (x) => !x.listings.length, bad: troubled }
  const unseen = REG.unseen && h('p', { class: 'sub' }, t('reg.unseen'))
  const rows = REG.list.filter(parts[REG.filter]), filters = Object.keys(parts).map((k) => [k, t('reg.filter_' + k), REG.list.filter(parts[k]).length]).filter((x) => x[2] || x[0] === REG.filter)
  return [head(t('reg.products'), { side: btn(t('reg.make'), make, 'primary', { icon: 'plus' }) }), h('div', { class: 'body' },
    filters.length > 1 && segments(REG.filter, filters, (k) => { REG.filter = k; draw() }),
    listed(h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', {}, t('reg.product')), h('th', { class: 'r' }, t('reg.price')), marketsIn(REG.list).map((m) => h('th', {}, t(m === 'naver' ? 'market.naver_short' : 'market.coupang'))), h('th', { class: 'late' }, t('reg.changed')))),
      h('tbody', {}, rows.map((x) => h('tr', {}, h('td', {}, h('button', { class: 'name', type: 'button', 'data-k': 'p-' + x.id, onclick: () => edit(x.id) }, thumbSrc(x.thumb), h('span', {}, x.name || t('reg.unnamed')))),
        h('td', { class: 'r num' }, x.price ? won(onlyCoupang() && x.cprice || x.price) : '-'), marketsIn(REG.list).map((m) => h('td', {}, marketCell(x, m))), h('td', { class: 'late sub' }, shortDay(x.changed_at))))))), unseen)]
}

const rowButton = (icon, title, note, onclick) => h('li', {}, h('button', { type: 'button', onclick }, h('span', { class: 'gi', 'aria-hidden': 'true' }, svg(icon)), h('span', { class: 'who' }, h('strong', {}, title), h('span', { class: 'sub' }, note)), svg('chevron-right')))
const regStart = () => [head(t('reg.how'), { back: () => go('register', 'list') }), h('div', { class: 'body' }, h('div', { class: 'pick near' }, h('ul', {},
  rowButton('link', t('reg.by_url'), t('reg.by_url_note'), () => { REG.grab = { url: '', text: '' }; go('register', 'url') }),
  rowButton('pencil', t('reg.by_hand'), t('reg.by_hand_note'), () => edit(0)),
  rowButton('arrow-right-left', t('reg.by_naver'), t('reg.by_naver_note'), openMove))))]

// ---------- a supplier's page ----------
async function grab(method, args) {
  const g = REG.grab
  if (g.busy) return
  Object.assign(g, { busy: true, bad: null }); draw()
  try {
    const r = await job(method, args)
    if (REG.grab !== g) return
    if (r.ok) startItem(r.item)
    else g.why = r.why
    goOn(method === 'reg.read_url' ? 'register.url' : 'register.wall', r.ok ? 'item' : 'wall')
  } catch (e) { g.bad = errorText(e) } finally { g.busy = false; if (REG.grab === g) draw() }
}
function regUrl() {
  const g = REG.grab
  const run = (e) => { e.preventDefault(); grab('reg.read_url', { url: g.url.trim() }) }
  return [head(t('reg.by_url'), { back: () => go('register', 'start') }), h('div', { class: 'body' }, h('form', { class: 'edit', onsubmit: run }, field(t('reg.url'), h('div', { class: 'find' },
    h('input', { class: 't', id: 'g-url', type: 'url', value: g.url, disabled: g.busy, placeholder: 'https://', 'aria-invalid': g.bad ? 'true' : null, oninput: (e) => { g.url = e.target.value } }),
    h('button', { class: 'btn primary lg', type: 'submit', disabled: g.busy }, g.busy && spin(), t(g.busy ? 'reg.reading' : 'reg.read'))), { id: 'g-url' }), g.bad && h('p', { class: 'bad', role: 'alert' }, g.bad), h('p', { class: 'sub' }, t('reg.url_note'))))]
}
function regWall() {
  const g = REG.grab
  return [head(t('reg.by_url'), { back: () => go('register', 'url') }), h('div', { class: 'body' }, h('div', { class: 'empty wide' }, h('h3', {}, t(`reg.wall_${g.why}`)), h('p', { class: 'sub' }, t('reg.wall_note')),
    btn(t('reg.open_page'), () => openUrl(g.url.trim()), '', { icon: 'external-link' }),
    h('div', { class: 'full' }, field(t('reg.pasted'), h('textarea', { class: 't', id: 'g-text', value: g.text, disabled: g.busy, oninput: (e) => { g.text = e.target.value } }), { id: 'g-text' })), g.bad && h('p', { class: 'bad', role: 'alert' }, g.bad),
    bigBtn(t(g.busy ? 'reg.reading' : 'reg.read_pasted'), () => grab('reg.read_text', { text: g.text, url: g.url.trim() }), { busy: g.busy })))]
}

const roundUp = (v, unit) => Math.ceil(v / unit) * unit
const feeOf = (market) => (market === 'naver' ? SELLER.fee_naver : SELLER.fee_coupang) ?? (market === 'naver' ? 6 : 11)
/** Where this seller sells. Both, before any store is connected. */
const sellsAt = () => { const at = ['naver', 'coupang'].filter((m) => STATE.stores.some((s) => s.market === m)); return at.length ? at : ['naver', 'coupang'] }
const onlyCoupang = () => sellsAt().join() === 'coupang'
const marketsIn = (list) => ['naver', 'coupang'].filter((m) => sellsAt().includes(m) || list.some((x) => x.listings.some((l) => l.market === m)))
const itemCost = (i) => i.goods + i.abroad + i.home
const itemKeeps = (i, market) => Math.round(i[market] * (1 - feeOf(market) / 100)) - itemCost(i)
/** The first price offered: a third of it stays after the fee and the costs. */
const START_KEEPS = 0.3
function startItem(item) {
  const goods = item.price && item.rate ? Math.round(item.price * item.rate) : 0
  const i = { ...item, goods, abroad: 0, home: SELLER.ship_fee ?? 3000, title: item.name_ko || item.name }
  i.naver = goods ? roundUp(itemCost(i) / (1 - feeOf(sellsAt()[0]) / 100 - START_KEEPS), 100) : 0
  i.coupang = i.naver
  REG.grab.item = i
  if (item.images?.length) call('photos.fetch', { url: item.images[0] }).then((r) => { i.face = r.data; draw() }, () => {})
}
const keepsRows = (i) => sellsAt().map((m) => h('tr', {}, h('td', {}, marketName(m)), h('td', { class: 'r num' }, won(i[m] * feeOf(m) / 100)), h('td', { class: 'r num' }, h('b', { class: itemKeeps(i, m) < 0 ? 'neg' : null }, won(itemKeeps(i, m))))))
const marketName = (m, name) => h('span', { class: 'mkn' }, tile(m), name ?? t(m === 'naver' ? 'market.naver_short' : 'market.coupang'))
async function useItem() {
  const i = REG.grab.item
  if (i.busy) return
  i.busy = true; draw()
  const each = (o) => Math.max(0, roundUp((o.extra || 0) * (i.rate || 0), 100))
  const photos = i.photos_allowed === false ? [] : await keepUrls(i.images.slice(0, 10))
  i.busy = false
  if (!isAt('register.item')) return
  const made = await edit(0, { name: i.title.slice(0, 100), body: {
    photos, price: i[sellsAt()[0]], cprice: sellsAt().length < 2 || i.coupang === i.naver ? 0 : i.coupang, option_name: i.option_name, option_name2: i.option_name2 ?? '', options: i.options.map((o) => ({ name: o.name, name2: o.name2 ?? '', extra: each(o), stock: 100 })),
    source: { url: i.url, name: i.name, supplier: i.url ? new URL(i.url).hostname.replace(/^(www|detail|item|m)\./, '') : '' }, cost: { goods: i.goods + i.abroad, ship: i.home },
  } })
  if (made) REG.p.touch()
}
function regItem() {
  const i = REG.grab.item
  const live = () => { swap('g-out', keepsRows(i)); swap('g-cost', won(itemCost(i))) }
  const cost = (k) => (v) => { i[k] = v ?? 0; live() }
  const line = (label, body, note) => h('div', {}, h('dt', {}, label, note && h('span', { class: 'sub' }, note)), h('dd', { class: 'num' }, body))
  const said = i.price ? t('reg.said', { price: comma(i.price), currency: i.currency ?? '', rate: comma(Math.round(i.rate ?? 0)) }) : t('reg.no_price')
  return [head(t('reg.item'), { back: () => go('register', 'url') }), h('div', { class: 'body' }, h('div', { class: 'edit wide' },
    h('div', { class: 'what' }, thumbSrc(i.face, 'big'), field(t('reg.name'), [textBox(i.title, (v) => { i.title = v }, { id: 'g-name', maxlength: 100 }), i.name !== i.title && h('p', { class: 'sub' }, i.name)], { id: 'g-name' })),
    i.photos_allowed !== true && (i.images.length > 0 || i.photos_allowed === false) && notice('w', t(i.photos_allowed === false ? 'reg.photos_no' : 'reg.photos_ask'), t(i.photos_allowed === false ? 'reg.photos_no_note' : 'reg.photos_ask_note')),
    h('div', { class: 'cols' },
      h('section', {}, h('h3', { class: 'sec' }, t('reg.costs')), h('dl', { class: 'calc' },
        line(t('reg.goods'), numberBox(i.goods, cost('goods'), { label: t('reg.goods'), 'data-k': 'g-goods' }), said),
        line(t('reg.abroad'), numberBox(i.abroad, cost('abroad'), { label: t('reg.abroad'), 'data-k': 'g-abroad' })),
        line(t('reg.home'), numberBox(i.home, cost('home'), { label: t('reg.home'), 'data-k': 'g-home' })),
        h('div', { class: 'sum' }, h('dt', {}, t('common.total')), h('dd', { class: 'num', id: 'g-cost' }, won(itemCost(i)))))),
      h('section', {}, h('h3', { class: 'sec' }, t('reg.price_at')), h('div', { class: 'two' },
        sellsAt().map((m) => field(t('reg.price_' + m), numberBox(i[m], cost(m), { label: t('reg.price_' + m), 'data-k': 'g-' + m })))),
      h('table', { class: 'money' }, h('thead', {}, h('tr', {}, h('th', {}, t('reg.market')), h('th', { class: 'r' }, t('reg.fee')), h('th', { class: 'r' }, t('reg.keeps')))), h('tbody', { id: 'g-out', 'aria-live': 'polite' }, keepsRows(i))),
      sellsAt().length > 1 && btn(t('reg.same_keeps'), () => { i.coupang = Math.max(0, roundUp((itemCost(i) + itemKeeps(i, 'naver')) / (1 - feeOf('coupang') / 100), 100)); draw() }))))),
  foot(h('span', { class: 'fees' }, t(sellsAt().length > 1 ? 'reg.fees' : 'reg.fee'), sellsAt().map((m) => numberBox(feeOf(m), (v) => { answer('fee_' + m, v); live() }, { unit: 'common.percent', label: t('reg.fee_' + m), cls: 'pc', 'data-k': 'fee-' + m, onblur: null, inputmode: 'decimal' }))),
    bigBtn(t(i.busy ? 'reg.taking' : 'reg.use'), useItem, { busy: i.busy }))]
}

// ---------- writing ----------
const PHOTO_MAX = 10, OPTION_MAX = 200
async function takePhotos(read) {
  const p = REG.p
  p.adding = true; draw()
  const ids = await read().catch((e) => (toast(errorText(e), 'error'), []))
  p.adding = false
  const room = PHOTO_MAX - p.body.photos.length
  if (ids.length > room) toast(t('reg.photo_max', { n: PHOTO_MAX }), 'info')
  if (ids.length) { p.body.photos.push(...ids.slice(0, room)); p.touch() }
  draw()
}
function movePhoto(p, from, to) { const list = p.body.photos; list.splice(to, 0, ...list.splice(from, 1)); p.touch(); draw() }
function photoRow(p) {
  const list = p.body.photos
  return h('div', { class: 'pics' }, list.map((id, n) => h('figure', { draggable: 'true', ondragstart: (e) => e.dataTransfer.setData('text/plain', 'photo:' + n), ondragover: (e) => e.preventDefault(),
    ondrop: (e) => { const from = /^photo:(\d+)$/.exec(e.dataTransfer.getData('text/plain')); if (from) { e.preventDefault(); movePhoto(p, +from[1], n) } } },
    thumbOf(id, 'pic', t('reg.photo_n', { n: n + 1 })), n === 0 ? h('figcaption', {}, t('reg.first')) : h('button', { type: 'button', class: 'front', onclick: () => movePhoto(p, n, 0) }, t('reg.to_first')),
    icoBtn('x', t('reg.photo_drop', { n: n + 1 }), () => { list.splice(n, 1); p.touch(); draw() }))),
  list.length < PHOTO_MAX && h('button', { class: 'add', type: 'button', disabled: p.adding, 'data-k': 'photo-add', onclick: async () => { const f = await chooseFiles(PICTURES, true); if (f.length) takePhotos(() => keepFiles(f)) } }, p.adding ? spin() : svg('upload'), t('reg.photo_add')))
}
/** A comma inside a number with its unit, as in 1,000ml, parts nothing. */
const splitWords = (s) => [...new Set(s.split(/(?<!\d),|,(?!\d{3}[^\d\s,])|[，、\n]/).map((w) => w.trim()).filter(Boolean))]
const valuesOf = (p) => ['name', 'name2'].map((k) => [...new Set(p.body.options.map((o) => (o[k] ?? '').trim()).filter(Boolean))].join(', '))
const combos = ([one, two]) => { const [a, b] = [one, two].map(splitWords); return a.flatMap((name) => b.length ? b.map((name2) => ({ name, name2 })) : [{ name, name2: '' }]) }
/** The written values make a list other than the one below. */
const canMake = (p) => { const made = combos(p.mix ?? valuesOf(p)), has = (o) => p.body.options.some((x) => x.name.trim() === o.name && (x.name2 ?? '').trim() === o.name2); return made.length > 0 && !(made.length === p.body.options.length && made.every(has)) }
const unmade = (p) => { const words = (mix) => JSON.stringify(mix.map(splitWords)); return !!p.mix && words(p.mix) !== words(valuesOf(p)) && (canMake(p) || splitWords(p.mix[1]).length > 0) }
async function makeCombos(p) {
  const b = p.body, made = combos(p.mix ?? valuesOf(p))
  if (made.length > OPTION_MAX) return toast(t('error.many_options'), 'info')
  const names = new Set(made.map(optionName)), lost = b.options.filter((o) => optionName(o) && !names.has(optionName(o)))
  if (lost.length && !await confirmAsk(t('reg.mix_title'), t('reg.mix_body', { n: lost.length }), t('reg.mix_go'))) return
  b.options = made.map((o) => ({ extra: 0, stock: 100, ...b.options.find((x) => optionName(x) === optionName(o)), ...o }))
  p.mix = null
  p.touch(); draw()
}
function optionRows(p) {
  const b = p.body, o = b.options, pair = isPair(p), changed = (n = o.length) => { p.mix = null; p.touch(); draw(); document.querySelector(`[data-k="o-${n}"]`)?.focus() }
  if (!o.length && !p.mix) return h('div', { class: 'field' }, h('div', { class: 'row' }, h('span', { class: 'lab' }, t('reg.options'), h('em', {}, t('common.optional'))), btn(t('reg.option_add'), () => { p.mix = ['', '']; draw(); byId('p-oname')?.focus() }, 'ghost', { icon: 'plus' })))
  const mix = () => p.mix ??= valuesOf(p), label = () => { const n = combos(mix()).length; return n ? t('reg.mix', { n }) : t('reg.mix_none') }
  const live = () => { const go = byId('p-mix'); if (go) { go.disabled = !canMake(p); go.replaceChildren(label()) } }
  const base = (n) => { const k = ['option_name', 'option_name2'][n], id = ['p-oname', 'p-oname2'][n], title = t(['reg.option_title', 'reg.option_title2'][n])
    return [textBox(b[k], (v) => { b[k] = v; p.touch() }, { id, label: title, placeholder: t(['reg.option_title_eg', 'reg.option_title2_eg'][n]), maxlength: 25 }),
      textBox((p.mix ?? valuesOf(p))[n], (v) => { mix()[n] = v; live() }, { label: `${title} ${t('reg.option_values')}`, placeholder: t(['reg.option_values_eg', 'reg.option_values2_eg'][n]), 'data-k': 'mix-' + n })] }
  const cell = (x, k, n) => textBox(x[k], (v) => { x[k] = v; p.mix = null; p.touch(); valuesOf(p).forEach((words, i) => { const box = document.querySelector(`[data-k="mix-${i}"]`); if (box) box.value = words }); live() }, { label: b[k === 'name' ? 'option_name' : 'option_name2'] || t('reg.option_name'), 'data-k': (k === 'name' ? 'o-' : 'oo-') + n, maxlength: 25 })
  return h('div', { class: 'field' }, h('div', { class: 'row' }, h('span', { class: 'lab' }, t('reg.options'), h('em', {}, t('common.optional'))), o.length < OPTION_MAX && btn(t('reg.option_one'), () => { o.push({ name: '', name2: '', extra: 0, stock: 100 }); changed(o.length - 1) }, 'ghost', { icon: 'plus' })),
    h('div', { class: 'mix' }, h('span', { class: 'sub' }, t('reg.option_title')), h('span', { class: 'sub' }, t('reg.option_values')), base(0), base(1), btn(label(), () => makeCombos(p), '', { id: 'p-mix', disabled: !canMake(p) })),
    o.length > 0 && h('ul', { class: 'opt' + (pair ? ' pair' : '') }, h('li', { class: 'h', 'aria-hidden': 'true' }, h('span', {}, b.option_name || t('reg.option_name')), pair && h('span', {}, b.option_name2 || t('reg.option_name')), h('span', { class: 'r' }, t('reg.extra')), h('span', { class: 'r' }, t('reg.stock')), h('span', {})),
      o.map((x, n) => h('li', {}, cell(x, 'name', n), pair && cell(x, 'name2', n),
        numberBox(x.extra, (v) => { x.extra = v ?? 0; delete x.cextra; p.touch() }, { label: `${optionName(x)} ${t('reg.extra')}`, 'data-k': 'oe-' + n }), numberBox(x.stock, (v) => { x.stock = v ?? 0; p.touch() }, { unit: 'common.piece_unit', 'data-k': 'os-' + n, label: `${optionName(x)} ${t('reg.stock')}` }),
        icoBtn('x', t('reg.option_drop', { name: optionName(x) || n + 1 }), () => { o.splice(n, 1); changed() })))))
}

// ---------- what only Naver has ----------
const TEXT_MAX = 5, EXTRA_MAX = 100
const textsOf = (b) => [...new Set((b.texts ?? []).map((x) => x.trim()).filter(Boolean))]
const extraName = (x) => `${x.group.trim() || '추가상품'} / ${x.name.trim()}`
const extrasOk = (b) => (b.extras ?? []).every((x) => x.name.trim()) && new Set((b.extras ?? []).map(extraName)).size === (b.extras ?? []).length
const toCoupang = (p) => p.body.stores.some((id) => storeOf(id)?.market === 'coupang')
function naverRows(p) {
  const b = p.body, texts = b.texts ??= [], extras = b.extras ??= []
  if (!sellsAt().includes('naver') && !texts.length && !extras.length) return null
  const changed = (focus) => { p.touch(); draw(); document.querySelector(`[data-k="${focus}"]`)?.focus() }
  const addText = () => { texts.push(''); changed('tx-' + (texts.length - 1)) }, addExtra = () => { extras.push({ group: extras.at(-1)?.group ?? '', name: '', price: 0, stock: 100 }); changed('xn-' + (extras.length - 1)) }
  const top = (key, add, max, list) => h('div', { class: 'row' }, h('span', { class: 'lab' }, t(key), h('em', {}, t('reg.naver_only'))), list.length < max && btn(t('reg.option_one'), add, 'ghost', { icon: 'plus' }))
  const left = [!texts.length && btn(t('reg.texts'), addText, 'ghost', { icon: 'plus', 'data-k': 'tx-add' }), !extras.length && btn(t('reg.extras'), addExtra, 'ghost', { icon: 'plus', 'data-k': 'xn-add' })].filter(Boolean)
  return [
    texts.length > 0 && h('div', { class: 'field' }, top('reg.texts', addText, TEXT_MAX, texts), h('ul', { class: 'opt one' }, texts.map((x, n) => h('li', {}, textBox(x, (v) => { texts[n] = v; p.touch() }, { label: `${t('reg.texts')} ${n + 1}`, placeholder: t('reg.texts_eg'), maxlength: 25, 'data-k': 'tx-' + n }), icoBtn('x', t('reg.line_drop', { name: x.trim() || n + 1 }), () => { texts.splice(n, 1); changed('tx-add') }))))),
    extras.length > 0 && h('div', { class: 'field' }, top('reg.extras', addExtra, EXTRA_MAX, extras), h('ul', { class: 'opt pair' }, h('li', { class: 'h', 'aria-hidden': 'true' }, h('span', {}, t('reg.extra_group')), h('span', {}, t('reg.name')), h('span', { class: 'r' }, t('reg.price')), h('span', { class: 'r' }, t('reg.stock')), h('span', {})),
      extras.map((x, n) => h('li', {}, textBox(x.group, (v) => { x.group = v; p.touch() }, { label: t('reg.extra_group'), placeholder: t('reg.extras'), maxlength: 20, 'data-k': 'xg-' + n }), textBox(x.name, (v) => { x.name = v; p.touch() }, { label: `${t('reg.extras')} ${t('reg.name')}`, placeholder: t('reg.extra_eg'), maxlength: 25, 'data-k': 'xn-' + n }),
        numberBox(x.price, (v) => { x.price = v ?? 0; p.touch() }, { label: `${x.name} ${t('reg.price')}`, 'data-k': 'xp-' + n }), numberBox(x.stock, (v) => { x.stock = v ?? 0; p.touch() }, { unit: 'common.piece_unit', label: `${x.name} ${t('reg.stock')}`, 'data-k': 'xs-' + n }),
        icoBtn('x', t('reg.line_drop', { name: x.name.trim() || n + 1 }), () => { extras.splice(n, 1); changed('xn-add') }))))),
    left.length > 0 && h('div', { class: 'field' }, h('div', { class: 'row' }, h('span', { class: 'lab' }, t('reg.only_naver'), h('em', {}, t('common.optional'))), h('div', { class: 'acts' }, left))),
    left.length < 2 && toCoupang(p) && h('p', { class: 'sub' }, t('reg.not_coupang')),
  ]
}

// ---------- pictures that end every detail page ----------
const GUIDE_MAX = 5
/** Whether the detail page is made here, and not the one it already had at a store. */
const ownPage = (p) => !p.body.html || p.body.page.photos.length > 0
const guideOf = (p) => (ownPage(p) ? SELLER.notice.photos : [])
const wholePage = (p) => [...new Set([...p.body.page.photos, ...guideOf(p)])]
function guideRow(p) {
  const list = SELLER.notice.photos, keep = (ids) => { answer('notice', { photos: ids }); draw() }
  const add = async () => {
    const files = await chooseFiles(PICTURES, true)
    if (!files.length) return
    REG.guiding = true; draw()
    const ids = await keepFiles(files), room = GUIDE_MAX - SELLER.notice.photos.length
    REG.guiding = false
    if (ids.length > room) toast(t('reg.guide_max', { n: GUIDE_MAX }), 'info')
    keep([...SELLER.notice.photos, ...ids.slice(0, room)])
  }
  return h('div', { class: 'field' }, h('div', { class: 'row' }, h('span', { class: 'lab' }, t('reg.guide'), h('em', {}, t('reg.guide_all'))), !list.length && btn(t(REG.guiding ? 'reg.taking' : 'reg.photo_add'), add, 'ghost', { icon: 'plus', disabled: REG.guiding, 'data-k': 'guide-add' })),
    list.length > 0 && h('div', { class: 'pics' }, list.map((id, n) => h('figure', {}, thumbOf(id, 'pic', t('reg.guide_n', { n: n + 1 })), icoBtn('x', t('reg.guide_drop', { n: n + 1 }), () => keep(list.filter((x) => x !== id))))), list.length < GUIDE_MAX && h('button', { class: 'add', type: 'button', disabled: REG.guiding, 'data-k': 'guide-add', onclick: add }, REG.guiding ? spin() : svg('upload'), t('reg.photo_add'))),
    h('p', { class: 'sub' }, t(list.length && !ownPage(p) ? 'reg.guide_off' : 'reg.guide_note')))
}

const TAG_MAX = 10, COUPANG_TAG = 20, COUPANG_LETTERS = 100
const bare = (s) => s.replace(/[^\p{L}\p{N}]/gu, '')
/** Words that do not go to Coupang, which takes 20 letters each and 100 together. */
function tagsOver(p) {
  let used = 0
  return !toCoupang(p) ? [] : [...new Set(p.body.tags.map(bare).filter(Boolean))].slice(0, TAG_MAX).filter((w) => { const n = [...w].length, over = n > COUPANG_TAG || used + n > COUPANG_LETTERS; if (!over) used += n; return over })
}
const tagsLeft = (words) => t('reg.tags_over', { words: words.join(', ') })
const tagsNote = (p) => { const over = tagsOver(p); return over.length > 0 && h('p', { class: 'warned' }, svg('triangle-alert', 14), h('span', {}, tagsLeft(over))) }
function tagRow(p) {
  const b = p.body
  const find = async () => {
    if (!p.name.trim()) return toast(t('error.need_name'), 'info')
    if (b.tags.length >= TAG_MAX) return toast(t('reg.tags_full', { n: TAG_MAX }), 'info')
    p.tagging = true; draw()
    try {
      const r = await job('reg.tags', { product: { name: p.name, options: b.options.map(optionName), description: b.desc.slice(0, 600), category: b.cats.naver?.path } })
      // It may have been opened again meanwhile.
      p.body.tags = [...new Set([...p.body.tags, ...r.tags])].slice(0, TAG_MAX)
      p.touch()
    } catch (e) { toast(errorText(e), 'error') }
    p.tagging = false; draw()
  }
  return h('div', { class: 'field' }, h('div', { class: 'row' }, h('label', { class: 'lab', for: 'p-tags' }, t('reg.tags'), h('em', {}, t('common.optional'))), btn(t(p.tagging ? 'reg.tags_finding' : 'reg.tags_ai'), find, 'ghost', { icon: 'sparkles', disabled: p.tagging })),
    textBox(b.tags.join(', '), (v) => { b.tags = splitWords(v); p.touch(); swap('tags-over', tagsNote(p)) }, { id: 'p-tags', placeholder: t('reg.tags_eg'), disabled: p.tagging }), h('p', { class: 'sub' }, t('reg.tags_note', { n: TAG_MAX })), h('div', { id: 'tags-over', role: 'status' }, tagsNote(p)))
}
async function draftWords() {
  const p = REG.p
  if (!p.name.trim()) return toast(t('error.need_name'), 'info')
  if (p.body.desc.trim() && !await confirmAsk(t('reg.draft_title'), t('reg.draft_body'), t('reg.draft_go'))) return
  p.drafting = true; draw()
  try {
    const r = await job('reg.draft', { product: { name: p.name, options: p.body.options.map(optionName), origin: p.body.origin, maker: p.body.maker, supplier_name: p.body.source?.name, notes: p.body.desc } })
    p.body.desc = r.text
    p.touch()
  } catch (e) { toast(errorText(e), 'error') }
  p.drafting = false; draw()
}
const featureOn = (id) => STATE.features.find((f) => f.id === id)?.state === 'on'
function makePage() {
  const p = REG.p
  p.saving().then(() => {
    if (REG.p !== p || !isAt('register.edit')) return
    if (p.id === 0) return toast(t('error.need_name'), 'info')
    if (!featureOn('page')) return openOffer('page', () => { startPage({ how: 'product', product: p.id }); go('page', 'new') }, () => go('register', 'edit'))
    p.body.page.id ? openPage(p.body.page.id, () => go('register', 'edit')) : (startPage({ how: 'product', product: p.id, back: () => go('register', 'edit') }), go('page', 'new'))
  }).catch(tell)
}
async function dropProduct() {
  const p = REG.p
  if (!await confirmAsk(t('reg.drop_title', { name: p.name || t('reg.unnamed') }), t(p.listings.length ? 'reg.drop_body_there' : 'reg.drop_body'), t('common.delete'), true)) return
  await p.discard()
  try { if (p.id) await call('reg.remove', { id: p.id }) } catch (e) { p.gone = false; return tell(e) }
  go('register', 'list')
}
function regEdit() {
  const p = REG.p, b = p.body, set = (k) => (v) => { b[k] = v; p.touch() }, there = p.listings.filter(isListed)
  const review = () => { if (unmade(p)) { (canMake(p) ? byId('p-mix') : document.querySelector('[data-k="mix-0"]'))?.focus(); return toast(t('reg.mix_first'), 'info') } const to = b.stores.filter((id) => (storeOf(id)?.state ?? 'wait') !== 'wait'); to.length ? openReview(to) : toast(t('reg.choose_store'), 'info') }
  return [head(t('reg.write'), { back: () => go('register', 'list'), side: (p.id || p.dirty) && btn(t('common.delete'), dropProduct, 'ghost') }), h('div', { class: 'body' }, h('div', { class: 'edit' },
    p.listings.filter((l) => l.words && l.there !== 'gone' && storeOf(l.store)).map((l) => notice('bad', t(l.state === 'ok' ? 'reg.kept_title' : 'reg.bad_title', { store: storeOf(l.store).name }), t('why.words', { market: t('market.' + l.market), words: l.words }))),
    h('div', { id: 'shelf' }, shelf(p)),
    h('div', { class: 'field' }, h('span', { class: 'lab' }, t('reg.photos'), h('em', {}, t('reg.photos_note', { n: PHOTO_MAX }))), photoRow(p)),
    field(t('reg.name'), textBox(p.name, (v) => { p.name = v; p.touch() }, { id: 'p-name', maxlength: 100 }), { id: 'p-name' }),
    h('div', { class: 'two' }, field(t('reg.price'), numberBox((onlyCoupang() ? priceAt(p, 'coupang') : b.price) || null, (v) => { b.price = v ?? 0; if (onlyCoupang()) b.cprice = 0; p.touch() }, { id: 'p-price' }), { id: 'p-price' }), !b.options.length && field(t('reg.stock'), numberBox(b.stock, (v) => { b.stock = v ?? 0; p.touch() }, { id: 'p-stock', unit: 'common.piece_unit' }), { id: 'p-stock' })),
    h('div', { class: 'two' }, field(t('reg.origin'), textBox(b.origin, set('origin'), { id: 'p-origin', placeholder: t('reg.origin_eg') }), { id: 'p-origin' }), field(t('reg.brand'), textBox(b.brand, set('brand'), { id: 'p-brand', maxlength: 50 }), { id: 'p-brand', note: t('common.optional') }), field(t('reg.maker'), textBox(b.maker, set('maker'), { id: 'p-maker' }), { id: 'p-maker', note: t('common.optional') })),
    optionRows(p),
    naverRows(p),
    tagRow(p),
    there.length > 0 && h('p', { class: 'sub' }, t('reg.stock_note')),
    h('div', { class: 'field' }, h('div', { class: 'row' }, h('label', { class: 'lab', for: 'p-desc' }, t('reg.desc')), h('div', { class: 'acts' }, btn(t(p.drafting ? 'reg.drafting' : 'reg.draft'), draftWords, 'ghost', { icon: 'sparkles', disabled: p.drafting }), !b.page.photos.length && btn(t('reg.make_page'), makePage, '', { icon: 'layout-template' }))),
      h('textarea', { class: 't', id: 'p-desc', value: b.desc, disabled: p.drafting, oninput: (e) => set('desc')(e.target.value) }),
      b.html && !b.page.photos.length && h('p', { class: 'sub' }, t('reg.html_kept')),
      b.page.photos.length > 0 && h('div', { class: 'picked' }, thumbOf(b.page.photos[0]), h('span', { class: 'who' }, h('strong', {}, t('reg.page')), h('span', { class: 'sub' }, t('reg.page_n', { n: b.page.photos.length }))), h('span', { class: 'acts push' },
        btn(t('common.edit'), makePage), there.length > 0 && btn(t('reg.swap'), openSwap), btn(t('common.take_out'), () => { b.page = { id: 0, photos: [] }; p.touch(); draw() }, 'ghost')))),
    guideRow(p),
    h('div', { class: 'field' }, h('span', { class: 'lab' }, t('reg.stores')), STATE.stores.length ? h('div', { class: 'dest' }, STATE.stores.map((s) => h('label', {}, checkBox(b.stores.includes(s.id) && s.state !== 'wait', (on) => { b.stores = on ? [...b.stores, s.id] : b.stores.filter((x) => x !== s.id); p.touch(); draw() }, null, { 'data-k': 'st-' + s.id, disabled: s.state === 'wait' }), tile(s.market), h('span', {}, s.name), s.state === 'wait' && h('span', { class: 'push' }, mark('wait', t('state.wait')))))) : notice('w', t('reg.no_store_title'), t('reg.no_store_note'), btn(t('stores.add'), () => go('stores', 'pick')))))),
  foot(savedNote(), STATE.stores.length > 0 && bigBtn(t('reg.check'), review))]
}

// ---------- before it is sent ----------
async function openReview(scope) {
  const p = REG.p, b = p.body
  try { await p.saving() } catch (e) { return tell(e) }
  if (REG.p !== p || UI.tab !== 'register') return
  REG.scope = scope
  p.hold ??= p.listings.some((l) => scope.includes(l.store) && isKept(l))
  Object.assign(p, { scope, emptied: false, agreed: { price: b.price, cprice: b.cprice } })
  p.asks = {}
  closeHost()
  go('register', 'review')
  const stores = scope.map(storeOf).filter(Boolean), again = () => { if (REG.p === p && isAt('register.review')) draw() }
  const naver = working('naver')[0], ask = ['naver', 'coupang'].map((m) => stores.find((s) => s.market === m)).filter(Boolean)
  const learn = !SELLER.tel && !SELLER.courier && naver ? job('reg.learn', { store: naver.id }).then((r) => { if (r.ok) for (const [k, v] of Object.entries(r.seller)) if (v != null && v !== '' && (SELLER[k] == null || SELLER[k] === '')) answer(k, v) }).catch(() => {}) : null
  await Promise.all([learn?.then(again), loadGuesses(p, stores).then(again), ...ask.map((s) => loadAsks(p, s).then(again))])
}
/** Options priced further from the product than Naver usually takes. https://support.cafe24.com/hc/ko/articles/7556285062809 */
const farOptions = (b) => {
  const [low, high] = b.price < 2000 ? [0, 1] : b.price < 10000 ? [-0.5, 1] : [-0.5, 0.5]
  return b.options.filter((o) => o.extra < b.price * low || o.extra > b.price * high)
}
const reviewNeeds = () => {
  const stores = REG.scope.map(storeOf).filter(Boolean), basics = basicsLeft(REG.p).filter((x) => x !== t('reg.price'))
  return [...(basics.length ? [{ key: 'basics', title: t('need.basics'), done: () => false, body: () => [h('p', { class: 'sub' }, basics.join(', ')), btn(t('need.write'), () => go('register', 'edit'))] }] : []), ...productNeeds(REG.p, stores, REG.p.touch), ...sellerNeeds(stores, REG.p)]
}
const sendLabel = (left) => left ? t('reg.left', { n: left }) : REG.scope.every((id) => isThere(REG.p, { id })) ? t('reg.send_change') : t('reg.send', { n: REG.scope.length })
function regReview() {
  const p = REG.p, b = p.body, stores = REG.scope.map(storeOf).filter(Boolean), needs = reviewNeeds()
  const priceless = () => [...new Set(stores.map((s) => s.market))].filter((m) => !(priceAt(p, m) > 0))
  const priceNeed = () => { const at = priceless(); return at.length > 0 && h('div', { class: 'item' }, h('div', { class: 'q' }, h('b', {}, svg('triangle-alert'), t('reg.price')), h('span', { class: 'sub' }, at.map((m) => t('market.' + m)).join(', ')))) }
  const badCodes = () => stores.some((s) => s.market === 'coupang') && codesOf(b).some((x) => x.barcode?.trim() && !isBarcode(x.barcode.trim()))
  const codeNeed = () => badCodes() && h('div', { class: 'item' }, h('div', { class: 'q' }, h('b', {}, svg('triangle-alert'), t('reg.barcode'))), h('p', { class: 'sub' }, t('error.barcode')))
  const count = () => leftIn(needs) + priceless().length + (badCodes() ? 1 : 0)
  const same = { fee: feeText, back: () => SELLER.back_fee == null ? '-' : won(SELLER.back_fee), tel: () => SELLER.tel.trim() ? [SELLER.tel, h('span', { class: 'sub' }, t('reg.tel_open'))] : '-' }
  const known = (k) => (s) => h('div', { class: 'cell', id: `${k}-of-${s.id}` }, same[k]())
  const touched = () => { const n = count(); for (const k of Object.keys(same)) stores.forEach((s) => swap(`${k}-of-${s.id}`, same[k]())); swap('need-price', priceNeed(), codeNeed()); swap('need-n', n ? t('need.n', { n }) : t('need.all')); const go = byId('send'); if (go) { go.disabled = n > 0; go.replaceChildren(sendLabel(n)) } swap('foot-note', n ? savedNote() : t('reg.real')) }
  const row = (label, cell) => h('tr', {}, h('td', {}, label), stores.map((s) => h('td', {}, cell(s))))
  const setPrice = (market, v) => {
    const coupang = stores.some((s) => s.market === 'coupang')
    if (onlyCoupang()) Object.assign(b, { price: v ?? 0, cprice: 0 })
    else if (market === 'coupang') {
      p.emptied = !v
      b.cprice = v || p.agreed.cprice
    } else {
      // Changing Naver's price leaves Coupang's as it was agreed on; without one, Coupang goes along.
      if (coupang && !b.cprice) b.cprice = p.agreed.price
      b.price = v ?? 0
      const other = coupang && document.querySelector('[data-k="price-coupang"]')
      if (other) other.value = priceAt(p, 'coupang') ? comma(priceAt(p, 'coupang')) : ''
    }
    p.touch()
    stores.forEach((s) => swap('price-of-' + s.id, won(priceAt(p, s.market))))
    touched()
  }
  const price = (s) => s === stores.find((x) => x.market === s.market) ? numberBox(priceAt(p, s.market) || null, (v) => setPrice(s.market, v), { label: `${s.name} ${t('reg.price')}`, 'data-k': 'price-' + s.market }) : h('span', { class: 'num', id: 'price-of-' + s.id }, won(priceAt(p, s.market)))
  const place = (what) => (s) => { const list = s.places[what] ?? [], key = `${s.id}.${what}`; return list.length > 1 ? pickBox(SELLER.places[key] ?? list[0].code, list.map((x) => [x.code, x.name || x.address]), (v) => answer('places', v, key), { label: `${s.name} ${t('stores.' + what)}` }) : list[0]?.name || list[0]?.address || '-' }
  const left = count(), waits = stores.filter((s) => canHold(p, s.id))
  const kinds = p.asks?.coupang?.notices ?? [], kind = kinds.find((k) => k.kind === b.notice_kind) ?? kinds[0]
  return [head(t(stores.length > 1 ? 'reg.review' : 'reg.review_one', { store: stores[0]?.name }), { back: () => go('register', 'edit') }), h('div', { class: 'body' },
    h('section', { class: 'need' }, h('h3', { id: 'need-n', 'aria-live': 'polite' }, left ? t('need.n', { n: left }) : t('need.all')), h('div', { id: 'need-price' }, priceNeed(), codeNeed()), needs.map((n) => needItem(n, touched))),
    h('section', { class: 'rest' }, h('div', { class: 'row' }, h('h3', { class: 'sec' }, t('reg.as_is')), btn(t('reg.preview'), () => go('register', 'preview'), '', { icon: 'eye', 'data-k': 'preview' })), h('table', { class: 'cmp' }, h('thead', {}, h('tr', {}, h('th', {}), stores.map((s) => h('th', {}, marketName(s.market, s.name))))), h('tbody', {},
      row(t('reg.name'), () => p.name), row(t('reg.price'), price),
      b.options.length > 0 && row(t('reg.options'), (s) => b.options.slice(0, 6).map((o) => { const x = s.market === 'coupang' ? o.cextra ?? o.extra : o.extra; return optionName(o) + (x ? ` ${x > 0 ? '+' : ''}${won(x)}` : '') }).join(', ') + (b.options.length > 6 ? ` ${t('reg.more', { n: b.options.length - 6 })}` : '')),
      textsOf(b).length > 0 && row(t('reg.texts'), (s) => (s.market === 'naver' ? textsOf(b).join(', ') : t('reg.left_out'))),
      b.extras?.length > 0 && row(t('reg.extras'), (s) => (s.market === 'naver' ? b.extras.map((x) => `${x.name} ${won(x.price)}`).join(', ') : t('reg.left_out'))),
      b.brand?.trim() && row(t('reg.brand'), (s) => (s.market === 'naver' ? b.brand.trim() : bare(b.brand) || '-')),
      row(t('need.ship_fee'), known('fee')), row(t('need.back_fee'), known('back')), row(t('stores.ship'), place('ship')), row(t('stores.back'), place('back')), row(t('reg.origin'), () => b.origin), row(t('need.tel'), known('tel'))))),
    stores.some((s) => s.market === 'coupang') && tagsNote(p),
    autoValues(p, stores, touched),
    stores.some((s) => s.market === 'naver') && farOptions(b).length > 0 && notice('w', t('reg.far_title'), t('reg.far_note', { names: farOptions(b).map(optionName).slice(0, 3).join(', ') })),
    kind && h('details', { class: 'laws', open: !!REG.laws, ontoggle: (e) => { REG.laws = e.target.open } }, h('summary', {}, t('reg.notices')), h('p', { class: 'sub' }, t('reg.notices_note')),
      kinds.length > 1 && field(t('reg.notice_kind'), pickBox(kind.kind, kinds.map((k) => [k.kind, k.kind]), (v) => { b.notice_kind = v; p.touch(); draw() }, { label: t('reg.notice_kind'), 'data-k': 'kind' })),
      kind.rows.map((r) => field(r.name, textBox(b.notices[r.name], (v) => { b.notices[r.name] = v; p.touch() }, { label: r.name, 'data-k': 'nt-' + r.name, placeholder: r.value })))),
    waits.length > 0 && h('section', { class: 'rest' }, h('h3', { class: 'sec' }, t('reg.when')), radios('hold', p.hold ? 'hold' : 'sell', [['sell', t('reg.when_sell')], ['hold', t('reg.when_hold')]], (v) => { p.hold = v === 'hold'; draw() }),
      p.hold && [...new Set(waits.map((s) => s.market))].map((m) => h('p', { class: 'sub' }, t('reg.hold_' + m))))),
  foot(left ? savedNote() : t('reg.real'), bigBtn(sendLabel(left), sendAll, { id: 'send', disabled: left > 0 }))]
}

const isBarcode = (s) => /^(\d{8}|\d{12,14})$/.test(s) && [...s].reverse().reduce((sum, d, n) => sum + d * (n % 2 ? 3 : 1), 0) % 10 === 0
const codesOf = (b) => b.options.length ? b.options : [b]
/** What goes along without having been asked, so the seller can see it and change it. */
function autoValues(p, stores, touched) {
  const b = p.body, coupang = stores.filter((s) => s.market === 'coupang'), codes = codesOf(b)
  const here = (list) => list.some((s) => isThere(p, s)), both = (list) => here(list) && list.some((s) => !isThere(p, s))
  const yesNo = (now, list, [no, yes], set, extra) => [pickBox(now == null ? here(list) ? '' : '0' : now ? '1' : '0', [...(here(list) && now == null ? [['', t('reg.auto_same')]] : []), ['0', no], ['1', yes]], (v) => { set(v === '' ? null : v === '1'); draw() }, extra),
    now == null && both(list) && h('p', { class: 'sub' }, t('reg.auto_mixed', { value: no }))]
  const filled = () => t('reg.barcode_n', { n: codes.filter((x) => x.barcode?.trim()).length, all: codes.length })
  const codeBox = (x, n) => textBox(x.barcode, (v) => { x.barcode = v; p.touch(); swap('codes-n', filled()); touched() }, { inputmode: 'numeric', maxlength: 14, placeholder: t('reg.barcode_none'), label: `${b.options.length ? optionName(x) : p.name} ${t('reg.barcode')}`, 'data-k': 'bar-' + n })
  const line = (label, body, note) => h('div', { class: 'item' }, h('div', { class: 'q' }, h('b', {}, label)), h('div', { class: 'ask' }, body, note && h('p', { class: 'sub' }, note)))
  return h('section', { class: 'rest auto' }, h('h3', { class: 'sec' }, t('reg.auto')), h('div', { class: 'need plain' },
    line(t('reg.tax'), yesNo(b.tax_free, stores, [t('reg.taxed'), t('reg.tax_free')], (v) => { b.tax_free = v; p.touch() }, { label: t('reg.tax'), 'data-k': 'auto-tax' })),
    coupang.length > 0 && [
      line(t('reg.remote'), yesNo(SELLER.remote, coupang, [t('reg.remote_no'), t('reg.remote_yes')], (v) => answer('remote', v), { label: t('reg.remote'), 'data-k': 'auto-remote' }), t('need.kept')),
      line(t('reg.import'), h('span', {}, t(here(coupang) ? 'reg.auto_same' : 'reg.import_no')), t('reg.import_note')),
      line(t('reg.barcode'), b.options.length ? h('details', { open: codes.length < 4 || !!REG.codes, ontoggle: (e) => { REG.codes = e.target.open } }, h('summary', { id: 'codes-n' }, filled()), codes.map((x, n) => field(optionName(x), codeBox(x, n)))) : codeBox(b, 0), t('reg.barcode_note')),
    ]))
}

// ---------- sending ----------
/** Runs one call for each store, one after another, and keeps how each ended. */
async function eachStore(method, scope, view) {
  const p = REG.p
  if (p.sending) return toast(t('error.sending'), 'info')
  p.sending = true
  try { await p.saving(); await flushSeller(); await flushAddresses() } catch (e) { p.sending = false; return tell(e) }
  const seen = { name: p.name.trim(), body: structuredClone(p.body) }, res = REG.res = { p, method, scope, where: placeSent(), atNaver: SELLER.photo_place === 'naver', hold: method === 'reg.send' && p.hold ? scope.filter((id) => canHold(p, id)) : [], done: false, of: Object.fromEntries(scope.map((id) => [id, { state: 'none' }])) }
  go('register', view)
  for (const id of scope) {
    res.of[id] = { state: 'run' }; draw()
    try {
      const r = await job(method, { id: p.id, store: id, ...seen, ...(res.hold.includes(id) ? { hold: true } : {}) })
      res.of[id] = r.ok ? { state: r.state, shop_no: r.shop_no, there: r.there, selling: r.selling, left: r.left_tags } : { state: 'bad', trouble: r.trouble }
    } catch (e) { res.of[id] = { state: 'bad', text: errorText(e) } }
  }
  res.done = true
  p.sending = false
  try { p.listings = (await call('reg.get', { id: p.id })).listings } catch { /* the list is read again when it opens */ }
  p.hold = null
  draw()
  const lost = p.listings.filter((l) => l.state === 'unsure' && res.of[l.store])
  // Looking tries to stop it again and locks it meanwhile: the seller's own button comes first.
  if (Object.values(res.of).some((r) => r.selling)) return
  await lookNow(p)
  for (const l of p.listings.filter((x) => isListed(x) && lost.some((y) => y.store === x.store))) res.of[l.store] = { state: l.state, shop_no: l.shop_no, there: l.there, selling: l.wish === 'hold' }
  if (REG.res === res && UI.tab === 'register' && UI.view === view) draw()
}
const sendAll = () => eachStore('reg.send', REG.scope, 'result')
function repair(res, id) {
  res.p.hold = res.hold.includes(id)
  return openReview([id])
}
function sendAgain(res, id) {
  res.p.hold = res.hold.includes(id)
  return eachStore(res.method, [id], 'result')
}
const RESULT = { none: ['none', 'reg.r_none'], run: ['run', 'reg.r_run'], ok: ['ok', 'reg.st_ok'], wait: ['wait', 'reg.r_wait'], bad: ['bad', 'reg.r_bad'], unsure: ['warn', 'reg.st_unsure'], held: ['ok', 'reg.st_held'], off: ['ok', 'reg.r_off'], selling: ['warn', 'reg.r_selling'] }
function regResult() {
  const res = REG.res, p = res.p, isSwap = res.method === 'reg.swap', all = Object.values(res.of)
  const unsure = (id) => p.listings.some((l) => l.store === id && ['unsure', 'sending'].includes(l.state))
  const bad = all.filter((r) => r.state === 'bad').length
  const title = !res.done ? t(isSwap ? 'reg.swapping' : 'reg.sending') : bad === all.length ? t('reg.none_sent') : bad ? t('reg.some_sent') : t(isSwap ? 'reg.swapped' : 'reg.sent')
  const row = (id) => {
    const s = storeOf(id), r = res.of[id], k = r.state === 'bad' ? unsure(id) ? 'unsure' : 'bad' : r.selling ? 'selling' : r.state === 'ok' && !isSwap && ['held', 'off'].includes(r.there) ? r.there : r.state, name = t('market.' + s.market)
    const why = r.state === 'bad' ? [r.text ? h('p', {}, r.text) : whyText(r.trouble, name).map((x) => h('p', {}, x)), k === 'unsure' && h('p', { class: 'sub' }, t(res.hold.includes(id) ? 'reg.maybe_note' : 'reg.unsure_note')), res.done && btn(t(k === 'unsure' ? 'reg.look_again' : 'reg.repair'), () => k === 'unsure' ? sendAgain(res, id) : isSwap ? go('register', 'swap') : repair(res, id), 'primary')]
      : r.state === 'wait' && k !== 'selling' ? r.there !== 'off' && h('p', { class: 'sub' }, t(isSwap || r.shop_no ? 'reg.wait_change' : 'reg.wait_note')) : !['ok', 'wait'].includes(r.state) ? null : [k === 'selling' && h('p', {}, t('reg.selling_note')), k === 'held' && h('p', { class: 'sub' }, t('reg.held_note')), h('div', { class: 'acts' }, r.shop_no && btn(t('reg.see'), () => openUrl(storePage(s.market, r.shop_no)), '', { icon: 'external-link' }),
        k === 'selling' && res.done && btn(t('reg.stop'), async () => { const l = p.listings.find((x) => x.store === id); if (l && await turnSale(p, l, false)) { Object.assign(r, { selling: false, there: 'off' }); draw() } }, 'primary'))]
    return h('li', {}, tile(s.market), h('div', { class: 'who' }, h('strong', {}, s.name), s.name !== name && h('span', { class: 'sub' }, name)), mark(RESULT[k][0], t(isSwap && k === 'ok' ? 'reg.r_swapped' : RESULT[k][1])), (why || r.left?.length > 0) && h('div', { class: 'why' }, why, r.left?.length > 0 && h('p', { class: 'sub' }, tagsLeft(r.left))))
  }
  const list = () => go('register', 'list')
  return [head(title, { back: res.done ? list : null }), h('div', { class: 'body' }, h('div', { class: 'req' }, h('div', { class: 'what' }, thumbOf(p.body.photos[0], 'big'), h('div', {}, h('h3', {}, p.name), h('p', { class: 'sub' }, isSwap ? t('reg.only_page') : t('reg.sum', { options: p.body.options.length, photos: p.body.photos.length })))),
    h('ul', { class: 'mk', 'aria-live': 'polite' }, res.scope.filter(storeOf).map(row)), res.done && res.scope.some((id) => storeOf(id)?.market === 'coupang' && res.of[id].state !== 'bad') && photosKept(isSwap ? wholePage(p) : photosOf(p), res.where, res.atNaver), res.done && h('div', { class: 'acts' }, btn(t('reg.see_list'), list))))]
}

// ---------- a new detail page for a product on sale ----------
const onSale = (p) => p.listings.filter((l) => isListed(l) && storeOf(l.store))
async function openSwap() {
  const p = REG.p
  try { await p.saving() } catch (e) { return tell(e) }
  if (REG.p !== p) return
  p.swap = onSale(p).map((l) => l.store)
  const live = REG.live = {}
  closeHost()
  go('register', 'swap')
  await Promise.all([knowPhotos(wholePage(p)), ...wholePage(p).map((id) => fullPhoto(id).catch(() => {}))])
  if (REG.p === p) draw()
  const first = p.swap[0]
  if (!first) return
  try { const r = await job('reg.live', { id: p.id, store: first }); Object.assign(live, r.ok ? { html: r.html } : { why: whyText(r.trouble, storeOf(first).name)[0] }) } catch (e) { live.why = errorText(e) }
  if (REG.live === live) draw()
}
/** A store's own HTML, shown where it can run nothing and reach nothing. */
const safeFrame = (html) => h('iframe', { class: 'old', sandbox: '', title: t('reg.now'), srcdoc: `<!doctype html><meta charset="utf-8"><style>body{margin:0;background:#fff;color:#222;font:15px/1.6 sans-serif;zoom:.6}img{max-width:100%;height:auto}</style>${html}` })
function pagePictures(ids) {
  return ids.map((id) => { const img = h('img', { alt: '' }); fullPhoto(id).then((x) => { img.src = x.src }, () => {}); return img })
}
function regSwap() {
  const p = REG.p, all = onSale(p), chosen = p.swap.filter((id) => all.some((l) => l.store === id)), need = chosen.some((id) => storeOf(id).market === 'coupang') && placeNeed(p, wholePage(p))
  const touched = () => { const go = byId('swap-go'); if (go) go.disabled = !chosen.length || !!need && !need.done() }
  return [head(t('reg.swap_title'), { back: () => go('register', 'edit') }), h('div', { class: 'body' }, h('div', { class: 'swap' },
    h('figure', {}, h('figcaption', { class: 'lab' }, t('reg.now')), h('div', { class: 'pv' }, REG.live.html != null ? safeFrame(REG.live.html) : REG.live.why ? h('p', { class: 'sub' }, REG.live.why) : spin())),
    h('figure', {}, h('figcaption', { class: 'lab' }, t('reg.after')), h('div', { class: 'pv', tabindex: '0' }, h('div', { class: 'sheet' }, pagePictures(wholePage(p)))))),
  h('h3', { class: 'sec' }, t('reg.swap_stores')), h('div', { class: 'dest' }, all.map((l) => { const s = storeOf(l.store); return h('label', {}, checkBox(chosen.includes(s.id), (on) => { p.swap = on ? [...chosen, s.id] : chosen.filter((x) => x !== s.id); draw() }, null, { 'data-k': 'sw-' + s.id }), tile(s.market), h('span', { class: 'who' }, h('strong', {}, s.name), h('span', { class: 'sub' }, t('reg.swap_' + s.market)))) })), need && h('section', { class: 'need slim' }, needItem(need, touched))),
  foot(t('reg.only_page'), bigBtn(t('reg.swap_go', { n: chosen.length }), () => eachStore('reg.swap', chosen, 'result'), { id: 'swap-go', disabled: !chosen.length || !!need && !need.done() }))]
}

const REG_VIEWS = { list: regList, start: regStart, url: regUrl, wall: regWall, item: regItem, edit: regEdit, review: regReview, preview: regPreview, result: regResult, swap: regSwap, move: moveList, price: movePrice, moved: moveDone }
const registerTab = () => (REG_VIEWS[UI.view] ?? regList)()

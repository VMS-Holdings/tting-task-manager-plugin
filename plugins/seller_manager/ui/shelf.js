// A product at its stores: what each store says of it, stopping and starting it there, and how a buyer will see it.
const STATES = {
  ok: ['ok', 'reg.st_ok'], wait: ['wait', 'reg.st_wait'], bad: ['bad', 'reg.st_bad'], sending: ['run', 'reg.st_sending'], unsure: ['warn', 'reg.st_unsure'], change: ['wait', 'reg.st_change'], kept: ['bad', 'reg.st_kept'],
  on: ['ok', 'reg.st_on'], off: ['off', 'reg.st_off'], out: ['warn', 'reg.st_out'], soon: ['wait', 'reg.st_soon'], ended: ['off', 'reg.st_ended'], banned: ['bad', 'reg.st_banned'], held: ['off', 'reg.st_held'], gone: ['off', 'reg.st_gone'],
}
/** What a store's column says about a product: how our last send ended, else what the store itself says of it. */
function listingState(l) {
  if (l.there === 'gone' && l.state !== 'sending') return 'gone'
  if (l.state === 'wait') return l.shop_no ? 'change' : 'wait'
  if (l.state !== 'ok') return l.state
  return l.words ? 'kept' : l.there || 'ok'
}
const WORST = ['bad', 'kept', 'banned', 'unsure', 'sending', 'gone', 'out', 'change', 'wait', 'held', 'off', 'ended', 'soon', 'ok', 'on']
const stateMark = (l) => { const [kind, key] = STATES[listingState(l)]; return mark(kind, t(key)) }
const alsoMark = (l) => ['bad', 'kept', 'change'].includes(listingState(l)) && STATES[l.there] && mark(STATES[l.there][0], t(STATES[l.there][1]))
const troubled = (x) => x.listings.some((l) => ['bad', 'kept', 'banned', 'unsure'].includes(listingState(l)))
const isListed = (l) => l.there !== 'gone' && (['ok', 'wait'].includes(l.state) || (l.state === 'bad' && !!l.there))
/** The seller does not want it sold yet, and it was not on sale before. */
const isKept = (l) => l.there === 'held' || l.wish === 'hold'
const canHold = (p, id) => !isThere(p, { id }) || p.listings.some((l) => l.store === id && isKept(l))
const storePage = (market, no) => market === 'naver' ? `https://smartstore.naver.com/main/products/${no}` : `https://www.coupang.com/vp/products/${no}`
const hasPage = (l) => !!l.shop_no && l.there !== 'gone' && !!storeOf(l.store)

function marketCell(x, market) {
  const there = x.listings.filter((l) => l.market === market).sort((a, b) => WORST.indexOf(listingState(a)) - WORST.indexOf(listingState(b)))
  if (!there.length) return mark('none', x.listings.length ? t('reg.st_none') : t('reg.st_draft'))
  return h('div', { class: 'cell' }, stateMark(there[0]), there.filter(hasPage).map((l) => icoBtn('external-link', t('reg.see_at', { store: storeOf(l.store).name, name: x.name }), () => openUrl(storePage(market, l.shop_no)), { 'data-k': `see-${x.id}-${l.store}` })))
}

async function readShelf(p) {
  const was = JSON.stringify(p.listings)
  p.listings = (await call('reg.get', { id: p.id })).listings
  return JSON.stringify(p.listings) !== was
}
function showShelf(p) {
  if (REG.p !== p || !isAt('register.edit')) return
  document.activeElement?.matches('input, textarea, select') ? swap('shelf', shelf(p)) : draw()
}
async function lookNow(p) {
  if (!p.id || !p.listings.length || p.looking) return
  p.looking = true
  p.looked = Date.now()
  try {
    const r = await job('reg.look', { id: p.id }), was = !!p.unseen
    p.unseen = r.failed > 0
    if (await readShelf(p) || p.unseen !== was) showShelf(p)
  } catch { /* the next look may do better */ } finally { p.looking = false }
}
/** What was written down here meanwhile. The stores themselves are asked only now and then. */
async function rereadShelf(p) {
  if (!p?.id || p.looking) return
  if (Date.now() - (p.looked ?? 0) > LOOK_EVERY) return lookNow(p)
  if (await readShelf(p).catch(() => false)) showShelf(p)
}
async function lookAll() {
  if (REG.looking || !REG.list?.some((x) => x.listings.length)) return
  REG.looking = true
  try {
    const r = await job('reg.look', {}), was = !!REG.unseen
    REG.unseen = r.failed > 0
    if (r.changed) await loadProducts()
    if ((r.changed || REG.unseen !== was) && isAt('register.list')) draw()
  } catch { /* the next look may do better */ } finally { REG.looking = false }
}

const SELLS = ['on', 'out', 'soon'], LOOK_EVERY = 5 * 60 * 1000
const canStop = (l) => isListed(l) && SELLS.includes(l.there)
const isPartly = (l) => canStop(l) && l.rest && l.market === 'coupang'
const canStart = (l) => isListed(l) && (['off', 'held'].includes(l.there) || isPartly(l))
async function turnSale(p, l, on) {
  const market = t('market.' + l.market), k = on ? l.there === 'held' ? 'ask' : 'start' : 'stop'
  if (!await confirmAsk(t(`reg.${k}_title`, { store: calledStore(storeOf(l.store)) }), t(`reg.${k}_body`), t(`reg.${k}`))) return false
  let done = false
  l.turning = true; draw()
  try {
    const args = { id: p.id, store: l.store, on }
    let r = await job('reg.sale', args)
    if (r.every) r = await confirmAsk(t('reg.every_title', { n: r.every }), t('reg.every_body'), t('reg.start')) ? await job('reg.sale', { ...args, every: true }) : null
    done = !!r?.ok && r.sure
    if (r && !r.ok) toast(whyText(r.trouble, market).join(' '), 'error')
    else if (r) toast(t(r.sure ? r.later ? 'reg.stop_later' : `reg.${k}_done` : 'reg.not_sure'), r.sure && !r.later ? undefined : 'info')
  } catch (e) { tell(e) }
  try { p.listings = (await call('reg.get', { id: p.id })).listings } catch { l.turning = false }
  draw()
  return done
}
function shelf(p) {
  const rows = p.listings.filter((l) => storeOf(l.store))
  if (!rows.length) return null
  const turn = (l, on) => btn(t(on ? l.there === 'held' ? 'reg.ask' : isPartly(l) ? 'reg.start_rest' : 'reg.start' : 'reg.stop'), () => turnSale(p, l, on), '', { disabled: l.turning, 'data-k': (on && isPartly(l) ? 'rest-' : 'turn-') + l.store })
  return h('section', { class: 'field' }, h('h3', { class: 'lab' }, t('reg.at_stores')), h('ul', { class: 'mk' }, rows.map((l) => h('li', {}, tile(l.market), h('div', { class: 'who' }, h('strong', {}, storeOf(l.store).name), h('div', { class: 'cell' }, stateMark(l), alsoMark(l)), l.wish === 'hold' && (l.state === 'unsure' || SELLS.includes(l.there)) && h('p', { class: 'sub' }, t(l.state === 'unsure' ? 'reg.maybe_note' : 'reg.selling_note'))),
    h('div', { class: 'acts' }, hasPage(l) && btn(t('reg.see'), () => openUrl(storePage(l.market, l.shop_no)), '', { icon: 'external-link', 'data-k': 'page-' + l.store }), canStop(l) && turn(l, false), canStart(l) && turn(l, true))))),
  rows.some((l) => l.there === 'gone') && h('p', { class: 'sub' }, t('reg.gone_note')), p.unseen && h('p', { class: 'sub' }, t('reg.unseen')))
}

const feeText = () => {
  const { ship_fee: fee, free_over: over } = SELLER
  return fee == null ? '-' : fee === 0 ? t('reg.free') : over > 0 ? t('reg.fee_over', { fee: won(fee), over: won(over) }) : won(fee)
}
const inKorean = (n) => `${comma(n)}원`
function regPreview() {
  const p = REG.p, b = p.body, stores = REG.scope.map(storeOf).filter(Boolean), s = stores.find((x) => x.id === REG.shown) ?? stores[0]
  if (!s) return [head(t('reg.preview'), { back: () => go('register', 'edit') }), h('div', { class: 'body' }, emptyBox(t('reg.no_store_title')))]
  const extra = (o) => (s.market === 'coupang' ? o.cextra ?? o.extra : o.extra), fee = SELLER.ship_fee
  const line = (label, text) => text && h('div', {}, h('dt', {}, label), h('dd', {}, text))
  return [head(t('reg.preview'), { back: () => go('register', 'review'), side: stores.length > 1 && segments(s.id, stores.map((x) => [x.id, x.name]), (id) => { REG.shown = id; draw() }) }), h('div', { class: 'body' },
    h('p', { class: 'sub shop-note' }, t('reg.preview_note')),
    h('article', { class: 'shop', lang: 'ko' },
      h('div', { class: 'shop-top' }, h('div', { class: 'shop-face' }, pagePictures(b.photos.slice(0, 1)), b.photos.length > 1 && h('div', { class: 'shop-thumbs' }, b.photos.slice(1).map((id) => thumbOf(id, 'pic')))),
        h('div', { class: 'shop-buy' }, h('h3', {}, p.name), h('strong', { class: 'shop-cost' }, inKorean(priceAt(p, s.market))), h('dl', {},
          line('배송비', fee == null ? '' : fee === 0 ? '무료' : inKorean(fee) + (SELLER.free_over > 0 ? ` (${inKorean(SELLER.free_over)} 이상 무료)` : '')), line('브랜드', s.market === 'naver' ? b.brand?.trim() : bare(b.brand ?? '')), line('원산지', b.origin), line('A/S', SELLER.tel)),
        b.options.length > 0 && h('ul', { class: 'pickings' }, b.options.map((o) => h('li', { class: o.stock > 0 ? null : 'sub' }, h('span', {}, optionName(o)), h('span', {}, [extra(o) ? `${extra(o) > 0 ? '+' : '−'}${inKorean(Math.abs(extra(o)))}` : '', o.stock > 0 ? '' : '품절'].filter(Boolean).join(' '))))),
        s.market === 'naver' && textsOf(b).map((x) => h('p', { class: 'shop-ask' }, x)),
        s.market === 'naver' && b.extras?.length > 0 && h('ul', { class: 'pickings' }, b.extras.map((x) => h('li', { class: x.stock > 0 ? null : 'sub' }, h('span', {}, extraName(x)), h('span', {}, [`+${inKorean(x.price)}`, x.stock > 0 ? '' : '품절'].filter(Boolean).join(' '))))))),
      h('div', { class: 'shop-long' }, b.html && !b.page.photos.length ? safeFrame(b.html) : [pagePictures(b.page.photos.length ? b.page.photos : b.photos), (s.market === 'naver' || !b.page.photos.length) && b.desc.trim() && h('p', {}, b.desc.trim()), pagePictures(guideOf(p))])))]
}

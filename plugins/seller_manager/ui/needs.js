// What a product still needs before a marketplace takes it. Used for one product, and for many moved at once.
const COURIERS = [['CJGLS', 'cj'], ['HANJIN', 'hanjin'], ['HYUNDAI', 'lotte'], ['EPOST', 'post'], ['KGB', 'logen'], ['KDEXP', 'kyungdong'], ['DAESIN', 'daesin'], ['ILYANG', 'ilyang'], ['CHUNIL', 'chunil'], ['HDEXP', 'hapdong']]
const courierOptions = (none) => [...(none ? [['', none]] : []), ...COURIERS.map(([code, key]) => [code, t('courier.' + key)])]
const courierName = (code) => { const c = COURIERS.find((x) => x[0] === code); return c ? t('courier.' + c[1]) : code }

const storeOf = (id) => STATE.stores.find((s) => s.id === id)
const isOnly = (s) => STATE.stores.filter((x) => x.market === s.market).length < 2
/** In a sentence: the marketplace, or the store when there are several there. */
const calledStore = (s) => isOnly(s) ? t(s.market === 'naver' ? 'market.naver_short' : 'market.coupang') : s.name
const working = (market) => STATE.stores.filter((s) => s.state === 'ok' && (!market || s.market === market))
const SHIP_DAYS = 2
const isPair = (p) => p.body.options.some((o) => o.name2?.trim())
const optionName = (o) => [o.name, o.name2 ?? ''].map((n) => n.trim()).filter(Boolean).join(' / ')
const isThere = (p, store) => p.listings.some((l) => l.store === store.id && isListed(l))
/** 0 when the seller emptied the box. A product without its own price at Coupang goes there at the usual one. */
const priceAt = (p, market) => market !== 'coupang' ? p.body.price : p.emptied ? 0 : p.body.cprice > 0 ? p.body.cprice : p.body.price
const basicsLeft = (p) => [
  [!p.name.trim(), 'reg.name'], [!(p.body.price > 0), 'reg.price'], [!p.body.origin?.trim(), 'reg.origin'], [!p.body.photos.length, 'reg.photos'],
  [!p.body.options.length && !(p.body.stock > 0), 'reg.stock'], [p.body.options.some((o) => !o.name.trim() || (isPair(p) && !o.name2?.trim())), 'reg.option_name'],
  [new Set(p.body.options.map(optionName)).size < p.body.options.length, 'need.option_same'],
].filter((x) => x[0]).map((x) => t(x[1]))

/** Answers written here and not kept yet. Only these are sent, so what another window wrote stays. */
const WRITTEN = {}
let sellerTimer = 0, sellerSent = Promise.resolve()
function answer(k, v, of) {
  if (of == null) SELLER[k] = WRITTEN[k] = v
  else SELLER[k][of] = (WRITTEN[k] ??= {})[of] = v
  clearTimeout(sellerTimer)
  sellerTimer = setTimeout(() => flushSeller().catch((e) => toast(errorText(e), 'error')), 500)
}
function flushSeller() {
  clearTimeout(sellerTimer)
  return sellerSent = sellerSent.catch(() => {}).then(async () => {
    const seller = structuredClone(WRITTEN)
    if (!Object.keys(seller).length) return
    await call('seller.save', { seller })
    for (const k in seller) if (JSON.stringify(seller[k]) === JSON.stringify(WRITTEN[k])) delete WRITTEN[k]
  })
}
function knowSeller(kept) {
  SELLER = kept
  for (const [k, v] of Object.entries(WRITTEN)) SELLER[k] = v && typeof v === 'object' ? { ...SELLER[k], ...v } : v
}

/** Coupang takes photos only as addresses, so they go up to the seller's tting account first. */
const TTING = { out: false }
async function knowTting() {
  const was = TTING.out
  if (STATE.stores.some((s) => s.market === 'coupang')) TTING.out = !(await call('photos.tting').catch(() => ({ signed_in: true }))).signed_in
  return was !== TTING.out
}

const ttingNeed = () => ({ key: 'tting', title: t('need.tting'), done: () => false, body: () => [h('p', { class: 'sub' }, t('need.tting_note')), btn(t('need.tting_do'), () => post({ kind: 'go', route: { screen: 'settings', tab: 'account' } }), '', { 'data-k': 'tting' })] })
const photosNote = (stores) => stores.some((s) => s.market === 'coupang') && !TTING.out && h('p', { class: 'sub' }, t('reg.photos_public'))

/** Answers one seller gives for every product. */
function sellerNeeds(stores) {
  const has = (market) => stores.some((s) => s.market === market), out = []
  const set = (k, touched) => (v) => { answer(k, v); touched() }
  out.push({ key: 'tel', title: t('need.tel'), done: () => !!SELLER.tel.trim(), body: (touched) => [textBox(SELLER.tel, set('tel', touched), { label: t('need.tel'), inputmode: 'tel', placeholder: '02-000-0000', 'data-k': 'need-tel' }), h('p', { class: 'sub' }, t('need.tel_note'))] })
  out.push({ key: 'ship', title: t('need.ship'), done: () => !!SELLER.courier && SELLER.ship_fee != null && SELLER.back_fee != null, body: (touched) => h('div', { class: 'grid' },
    field(t('need.courier'), pickBox(SELLER.courier, courierOptions(t('common.choose')), set('courier', touched), { 'data-k': 'need-courier', label: t('need.courier') })),
    field(t('need.ship_fee'), numberBox(SELLER.ship_fee, set('ship_fee', touched), { label: t('need.ship_fee'), 'data-k': 'need-fee' })),
    field(t('need.free_over'), numberBox(SELLER.free_over, set('free_over', touched), { label: t('need.free_over'), 'data-k': 'need-free' }), { note: t('common.optional') }),
    field(t('need.back_fee'), numberBox(SELLER.back_fee, set('back_fee', touched), { label: t('need.back_fee'), 'data-k': 'need-back' })),
    has('coupang') && field(t('need.ship_days'), numberBox(SELLER.ship_days ?? SHIP_DAYS, set('ship_days', touched), { unit: 'common.day_unit', label: t('need.ship_days'), 'data-k': 'need-days' }))) })
  for (const s of stores.filter((x) => x.market === 'coupang')) {
    const put = (touched) => (v) => { answer('wing_ids', v, s.id); touched() }, label = t('need.wing')
    out.push({ key: 'wing-' + s.id, title: label, note: isOnly(s) ? null : s.name, done: () => !!SELLER.wing_ids[s.id]?.trim(), body: (touched) => [textBox(SELLER.wing_ids[s.id] ?? '', put(touched), { label: isOnly(s) ? label : `${s.name} ${label}`, 'data-k': 'need-wing-' + s.id }), h('p', { class: 'sub' }, t('need.wing_note'))] })
  }
  if (has('coupang') && TTING.out) out.push(ttingNeed())
  for (const s of stores) for (const what of ['ship', 'back']) if (!s.places[what]?.length) {
    out.push({ key: `place-${s.id}-${what}`, title: t('need.place_' + what), note: s.name, done: () => false, body: () => [h('p', { class: 'sub' }, t('need.place_note', { market: t('market.' + s.market) })),
      btn(t('need.place_again'), async () => { await call('stores.check', { id: s.id }).catch(() => {}); await load(); draw() })] })
  }
  return out
}

/** Answers that belong to this product: its category and what the marketplace asks there. `save` keeps the product. */
function productNeeds(p, stores, save) {
  const out = []
  for (const market of [...new Set(stores.map((s) => s.market))]) {
    const store = stores.find((s) => s.market === market), look = (p.look ??= {})[market] ??= { found: null, q: '', hits: null }
    const now = () => p.body.cats[market], asks = p.asks?.[market]
    const again = () => { (p.asks ??= {})[market] = null; draw(); loadAsks(p, store).then(draw) }
    out.push({ key: 'cat-' + market, title: t('need.category'), note: t('market.' + market), done: () => !!now()?.id, body: (touched) => {
      const offered = [...(look.found ?? []), ...(look.hits ?? [])].filter((c, i, all) => all.findIndex((x) => x.id === c.id) === i)
      if (now()?.id && !offered.some((c) => c.id === now().id)) offered.unshift({ ...now(), path: now().path || t('need.category_same') })
      const choose = (id) => { for (const [k, c] of Object.entries(p.body.certs)) if (c.kind === 'none' && (k === 'coupang') === (market === 'coupang')) delete p.body.certs[k]; p.body.cats[market] = offered.find((c) => c.id === id); save(); touched(); again() }
      return [look.found === null ? h('p', { class: 'sub going' }, spin(), t('need.guessing')) : look.why && h('p', { class: 'sub' }, look.why),
        offered.length > 0 && radios(`cat-${market}-${p.id}`, now()?.id, offered.map((c) => [c.id, c.path, look.found?.[0]?.id === c.id && t('need.guessed')]), choose),
        h('form', { class: 'find', onsubmit: (e) => { e.preventDefault(); findCategory(p, store, look) } },
          textBox(look.q, (v) => { look.q = v }, { label: t('need.search'), placeholder: t('need.search'), 'data-k': `find-${market}-${p.id}` }), h('button', { class: 'btn', type: 'submit' }, look.busy ? spin() : svg('search'), t('common.search'))),
        look.hits?.length === 0 && h('p', { class: 'sub' }, t('need.no_hits'))]
    } })
    const fresh = stores.some((s) => s.market === market && !isThere(p, s))
    if (market === 'coupang' || fresh) for (const c of asks?.certs ?? []) if (c.must || c.known.some((k) => k.code)) out.push(certNeed(p, market, c, save))
    if (market !== 'coupang') {
      if (fresh && p.body.options.length && !p.body.options.some((o) => !o.extra && o.stock > 0)) out.push({ key: 'base', title: t('need.base_option'), note: t('market.' + market), done: () => false, body: () => [h('p', { class: 'sub' }, t('need.base_option_note')), btn(t('need.write'), () => p.saving().then(() => edit(p.id), tell))] })
      continue
    }
    if (now()?.id && !asks) out.push({ key: 'asks', title: t('need.asks_reading'), note: t('market.coupang'), done: () => false, body: () => spin() })
    if (asks?.trouble) out.push({ key: 'asks', title: t('need.asks_failed'), note: t('market.coupang'), done: () => false, body: () => [h('p', { class: 'sub' }, asks.trouble), btn(t('common.retry'), again)] })
    const attrs = asks?.attrs ?? []
    for (const a of attrs) {
      const same = (x) => a.group && a.group !== 'NONE' && x.group === a.group
      const set = (touched) => (v) => { p.body.attrs[a.name] = v; save(); touched() }
      out.push({ key: 'attr-' + a.name, title: a.name, note: t('market.coupang'), done: () => [a, ...attrs.filter(same)].some((x) => !!p.body.attrs[x.name]?.trim()), body: (touched) => a.values.length
        ? pickBox(p.body.attrs[a.name], [['', t('common.choose')], ...a.values.map((v) => [v, v])], set(touched), { label: a.name, 'data-k': `attr-${p.id}-${a.name}` })
        : textBox(p.body.attrs[a.name], set(touched), { label: a.name, maxlength: 30, placeholder: a.units.length ? t('need.unit', { units: a.units.slice(0, 4).join(', ') }) : '', 'data-k': `attr-${p.id}-${a.name}` }) })
    }
  }
  return out
}
function certNeed(p, market, { kind, must, known }, save) {
  const now = () => p.body.certs[kind] ?? { kind: '', code: '' }, of = (id) => known.find((k) => k.id === id), title = t('need.cert_' + kind)
  const put = (v) => { p.body.certs[kind] = { ...now(), ...v }; save() }
  return { key: 'cert-' + kind, title, note: t('market.' + market), done: () => { const c = now(); return c.kind === 'none' || (of(c.kind) ? !of(c.kind).code || !!c.code.trim() : !must) }, body: (touched) => [
    pickBox(of(now().kind) || now().kind === 'none' || must ? now().kind : 'none', [...(must ? [['', t('common.choose')]] : []), ['none', t('need.cert_none')], ...known.map((k) => [k.id, k.name])], (v) => { put({ kind: v }); draw() }, { label: title, 'data-k': `cert-${p.id}-${kind}` }),
    of(now().kind)?.code && [textBox(now().code, (v) => { put({ code: v }); touched() }, { label: t('need.cert_code'), placeholder: t('need.cert_code'), maxlength: 60, 'data-k': `code-${p.id}-${kind}` }), h('p', { class: 'sub' }, t('need.cert_note'))]] }
}
async function findCategory(p, store, look) {
  if (look.busy || !look.q.trim()) return
  look.busy = true; draw()
  try {
    const r = await job('reg.categories', { store: store.id, q: look.q })
    r.ok ? look.hits = r.found : toast(whyText(r.trouble, store.name)[0], 'error')
  } catch (e) { toast(errorText(e), 'error') }
  look.busy = false; draw()
}
/** Asks the AI and the marketplaces where this product belongs. The first guess is only offered, not chosen. */
async function loadGuesses(p, stores) {
  const one = [...new Set(stores.map((s) => s.market))].map((m) => stores.find((s) => s.market === m)).filter((s) => !(p.look?.[s.market]?.found && p.look[s.market].of === p.name))
  p.look ??= {}
  for (const s of one) Object.assign(p.look[s.market] ??= { q: '', hits: null }, { found: null, of: p.name })
  if (!one.length) return
  let r = {}
  const product = { name: p.name, options: p.body.options.map(optionName), description: p.body.desc.slice(0, 600), naver_category: p.body.cats.naver?.path }
  try { r = await job('reg.guess', { product, stores: one.map((s) => s.id) }) } catch (e) { r.why = errorText(e) }
  for (const s of one) {
    const got = r[s.id]
    Object.assign(p.look[s.market], { found: got?.found ?? [], why: got?.found?.length ? null : got?.trouble ? whyText(got.trouble, s.name)[0] : r.why ?? t('need.no_guess') })
  }
}
async function loadAsks(p, store) {
  const at = p.body.cats[store.market]?.id, failed = (trouble) => ({ attrs: [], notices: [], certs: [], trouble })
  if (!at) return
  let asks
  try {
    await p.saving()
    const r = await job('reg.asks', { id: p.id, store: store.id })
    asks = r.ok ? r : failed(whyText(r.trouble, store.name).join(' '))
  } catch (e) { asks = failed(errorText(e)) }
  if (p.body.cats[store.market]?.id === at) (p.asks ??= {})[store.market] = asks
}
const leftIn = (needs) => needs.filter((n) => !n.done()).length

function needItem(n, touched) {
  const ok = n.done(), id = 'need-' + n.key
  const redraw = () => {
    const item = byId(id), now = n.done()
    if (item) { item.classList.toggle('done', now); item.querySelector('.q .ico').replaceWith(svg(now ? 'circle-check' : 'triangle-alert')) }
    touched()
  }
  return h('div', { class: 'item' + (ok ? ' done' : ''), id }, h('div', { class: 'q' }, h('b', {}, svg(ok ? 'circle-check' : 'triangle-alert'), n.title), n.note && h('span', { class: 'sub' }, n.note)), h('div', { class: 'ask' }, n.body(redraw)))
}

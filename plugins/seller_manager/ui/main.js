// The window: tabs on the left, the open one beside them, and the app's messages.
let STATE = null
const UI = { tab: 'stores', view: 'list', form: null, open: null, ip: { state: 'wait' }, active: true, failed: null }
const TABS = { stores: ['store', storesTab], register: ['package', registerTab], page: ['layout-template', pageTab], sell: ['chart-column', sellTab], add: ['plus', addTab] }
/** What a screen reads when it opens. */
const READS = { 'register.list': () => afterSaving(REG.p, loadProducts).then(() => { lookAll() }), 'page.list': () => afterSaving(PG.p, loadPages), 'sell.orders': loadOrders, 'sell.ship': loadOrders, 'sell.profit': readMoney, 'sell.items': readMoney, 'sell.ads': readMoney }
/** Where files dropped on the window go. */
const DROPS = {
  'register.edit': (items) => takePhotos(() => keepDropped(items)),
  'page.new': (items) => ['photos', 'words'].includes(PG.begin.how) && addPagePhotos(() => PG.begin.how === 'words' ? keepSlices(items, openDropped) : keepDropped(items)),
  'sell.ship': (items) => readNumbers({ path: items[0].path }),
  'sell.ads': (items) => readAds(items[0].path),
}
/** Where each tab was left. */
const LEFT = {}
/** A list is read once what was being written is in it. */
async function afterSaving(p, read) { try { await p?.saving() } finally { await read() } }
async function readMoney() { await Promise.all([loadOrders(), loadMoney()]) }

const isAt = (at) => `${UI.tab}.${UI.view}` === at
/** Where each screen is for the app's back and forward. What opens from a screen has it as its beginning. One store's keys, one product, one page and one feature go by id: `stores/keys-3`, and what comes after the first step of connecting opens from it: `stores/naver/2/3`, `register/42/review`, `page/7`, `add/sell`. */
const PLACES = {
  stores: 'stores.list', 'stores/pick': 'stores.pick', 'stores/done': 'stores.done', 'stores/photos': 'stores.photos',
  register: 'register.list', 'register/start': 'register.start', 'register/start/url': 'register.url', 'register/start/url/wall': 'register.wall', 'register/start/url/item': 'register.item',
  'register/start/move': 'register.move', 'register/start/move/price': 'register.price', 'register/moved': 'register.moved',
  page: 'page.list', 'page/new': 'page.new',
  'sell/orders': 'sell.orders', 'sell/orders/buy': 'sell.buy', 'sell/ship': 'sell.ship', 'sell/profit': 'sell.profit', 'sell/items': 'sell.items', 'sell/ads': 'sell.ads',
  add: 'add.list',
}
/** Views of one product or page, which are left when it is deleted. */
const OF_ONE = { register: ['edit', 'review', 'preview', 'result', 'swap'], page: ['edit', 'words'] }

/** One line above a tab's body. `side` stands at its end. */
const head = (title, { back = null, side = null } = {}) => h('div', { class: 'head' },
  back && icoBtn('chevron-left', t('common.back'), back), title && h('h2', { tabindex: '-1' }, title), side && h('span', { class: 'push' }, side))

function go(tab, view = tab === 'sell' ? 'orders' : 'list') {
  const one = { register: REG.p, page: PG.p }[tab]
  if (OF_ONE[tab]?.includes(view) && (!one || one.gone)) view = 'list'
  Object.assign(UI, { tab, view })
  if (view !== 'form') UI.form = null
  LEFT[tab] = view
  draw()
  document.querySelector('.pane h2')?.focus()
  const at = `${tab}.${view}`
  if (tab !== 'sell' || STATE.stores.length) READS[at]?.().then(() => { if (isAt(at)) draw() }, tell)
}
/** Moves on when long work ends. Whoever went to another tab meanwhile finds it done on coming back. */
function goOn(from, to) {
  const [tab, view] = from.split('.')
  if (isAt(from)) go(tab, to)
  else if (UI.tab !== tab && LEFT[tab] === view) LEFT[tab] = to
}
/** A tab opens where it was left; pressed again, at its beginning. */
const openTab = (k) => UI.tab !== k && ['register', 'page', 'sell'].includes(k) ? go(k, LEFT[k]) : go(k)
const tabsNow = () => Object.keys(TABS).filter((k) => !FEATURES[k] || featureOn(k))
function sideTab(k) {
  const open = k === 'sell' && UI.tab === k && STATE.stores.length > 0, count = open ? sellCounts() : {}
  const tab = h('button', { type: 'button', class: k === 'add' ? 'last' : open ? 'open' : null, 'data-k': 'tab-' + k, 'aria-current': UI.tab === k && !open ? 'page' : null, 'aria-expanded': k === 'sell' ? String(open) : null, onclick: () => openTab(k) }, svg(k === 'add' && addName() === 'tab.manage' ? 'settings-2' : TABS[k][0]), k === 'add' ? t(addName()) : t('tab.' + k))
  return open ? [tab, SELL_MENU.map(([view, label, all]) => h('button', { type: 'button', class: 'deep', 'data-k': 'deep-' + view, 'aria-current': all.includes(UI.view) ? 'page' : null, onclick: () => go('sell', view) }, t(label), count[view] > 0 && h('span', { class: 'num' }, comma(count[view]))))] : tab
}

/** A redraw in the middle of a Korean or Japanese syllable would break it, so it waits for the end. */
let composing = false, late = false
addEventListener('compositionstart', () => { composing = true })
addEventListener('compositionend', () => { composing = false; if (late) { late = false; setTimeout(draw) } })
const digits = (s) => Number(s.replace(/\D/g, ''))
const nameOf = (el) => el.getAttribute('aria-label') ?? el.textContent
const twins = (name) => [...document.querySelectorAll('#app button')].filter((b) => nameOf(b) === name)
const SCROLLS = ['.body', '.guide', '.paper', '.insp', '.side']

// ---------- the place, for the way back and forward of the app ----------
function placeOf() {
  const { tab, view, form: f } = UI, none = !STATE.stores.length
  if (view === 'form' && f) return [f.fix ? `stores/keys-${f.fix.id}` : `stores/${none ? '' : 'pick/'}${f.market}`, ...Array.from({ length: f.n }, (_, i) => i + 2)].join('/')
  if (view === 'done' && joined()) return 'stores/done'
  if (tab === 'stores' && none) return 'stores'
  if (tab === 'add' && view === 'offer' && OFFER) return `add/${OFFER.id}`
  if (OF_ONE[tab]?.includes(view)) return [tab, (tab === 'page' ? PG.p : view === 'result' ? REG.res.p : REG.p).id || 'new', tab === 'register' && view !== 'edit' && (view === 'preview' ? 'review/preview' : view)].filter(Boolean).join('/')
  return Object.keys(PLACES).find((k) => isAt(PLACES[k])) ?? tab
}
/** Where the app has led and this window has not gone yet. */
let goal = null, leading = false
/** Going there may first save or read something. What is drawn meanwhile is still the screen before. */
const tellPlace = () => { if (STATE && !leading) markPlace(placeOf()) }
async function follow() {
  if (!STATE || leading) return
  leading = true
  try { while (goal != null) { const at = goal; goal = null; await goPlace(at) } } finally { leading = false }
}
onPlace((at) => { goal = at; follow().then(tellPlace) })
/** The screens that show what was read or chosen on the way fall back to where that begins. */
async function goPlace(at) {
  const [tab, one, step, deep] = at.split('/'), id = Number(one)
  if (!tabsNow().includes(tab)) return go('stores')
  if (tab === 'stores') {
    const store = STATE.stores.find((s) => one === 'keys-' + s.id), market = Object.keys(MARKETS).find((m) => at.split('/').includes(m)), n = Number(at.split('/').at(-1)) || 1
    // A store that is done left its steps behind; there is nothing to go on with.
    if (market && !DRAFTS[market] && n - 1 > (STATE.steps?.[market] ?? 0)) return go('stores', 'pick')
    if (store || market) return openForm(store?.market ?? market, store, n - 1)
  }
  if (tab === 'register' && (id || one === 'new')) {
    const p = REG.p, same = !!p && !p.gone && (id ? p.id === id : p.begun)
    if (same && { review: p.scope && p.scope === REG.scope, result: REG.res.p === p, swap: p.swap }[step]) return go(tab, deep ?? step)
    if (same && !id) return go(tab, 'edit')
    if (!await edit(id) && !REG.p?.dirty) go(tab)
    return
  }
  if (tab === 'page' && id) {
    if (PG.p?.id === id && !PG.p.gone) return go(tab, PG.p.kind === 'words' ? 'words' : 'edit')
    if (!await openPage(id)) go(tab)
    return
  }
  if (tab === 'add' && FEATURES[one]) return OFFER?.id === one ? go(tab, 'offer') : openOffer(one)
  const view = PLACES[at]?.split('.')[1], g = REG.grab, m = MOVE, sent = m?.items.some((p) => p.res)
  if (['url', 'wall', 'item'].includes(view)) { REG.grab ??= { url: '', text: '' }; return go(tab, view === 'wall' && !g?.why || view === 'item' && !g?.item ? 'url' : view) }
  if (view === 'moved' || view === 'price' && sent) return go(tab, sent ? 'moved' : 'list')
  if (view === 'move' || view === 'price') return !m || sent ? openMove() : go(tab, m.items.length && !m.going ? view : 'move')
  if (view === 'new' && !PG.begin) startPage({})
  go(tab, view === 'buy' && !SELL.buy.length ? 'orders' : view)
}

function draw() {
  if (composing) { late = true; return }
  const el = document.activeElement, at = el?.id || el?.dataset?.k, caret = el?.matches?.('input.t, textarea.t') ? [el.selectionStart, el.selectionEnd] : null
  const typed = el?.matches?.('.won input') ? el.value : null, name = !at && el?.matches?.('#app button') ? nameOf(el) : null, nth = name && twins(name).indexOf(el)
  const tops = SCROLLS.map((q) => document.querySelector(q)?.scrollTop ?? 0), was = byId('app').dataset.at, now = `${UI.tab}.${UI.view}`
  byId('app').dataset.at = now
  byId('app').replaceChildren(...(STATE ? [
    h('nav', { class: 'side', 'aria-label': t('tab.label') }, tabsNow().map(sideTab)),
    h('main', { class: 'pane' }, TABS[UI.tab][1]()),
  ] : [h('main', { class: 'pane wait' }, UI.failed ? [h('p', {}, UI.failed), btn(t('common.retry'), start)] : spin())]))
  tellPlace()
  if (was !== now) return
  SCROLLS.forEach((q, n) => { const box = document.querySelector(q); if (box) box.scrollTop = tops[n] })
  const again = at && (byId(at) ?? document.querySelector(`[data-k="${CSS.escape(at)}"]`)) || name && twins(name)[nth]
  if (!again) return
  again.focus({ preventScroll: true })
  if (typed != null && digits(typed) === digits(again.value)) again.value = typed
  if (caret?.[0] != null && again.setSelectionRange) again.setSelectionRange(...caret)
}

async function load() {
  try {
    STATE = await call('state')
    knowSeller(STATE.seller)
    UI.failed = null
  } catch (e) {
    UI.failed = errorText(e)
    if (STATE) toast(UI.failed, 'error')
  }
}
/** Asks the marketplaces about stores nobody checked lately, then shows what came of it. */
async function refresh() {
  await reread()
  if (!UI.active || !STATE?.stores.length) return
  await call('stores.refresh').catch(() => {})
  await reread()
}
/** What another window or the background check changed. A half-filled form is left alone. */
async function reread() {
  if (!UI.active || !STATE) return
  const now = () => JSON.stringify([STATE, SELL.data, REG.list]), was = now()
  await load()
  const typing = document.activeElement?.matches('input.t, textarea, select')
  if (UI.tab === 'sell' && ['orders', 'ship'].includes(UI.view) && STATE.stores.length && !SELL.busy) await loadOrders().catch(() => {})
  if (UI.tab === 'register' && UI.view === 'list' && REG.list) await loadProducts().catch(() => {})
  if (UI.tab === 'register' && UI.view === 'edit') rereadShelf(REG.p)
  if (now() === was) return
  if (UI.view !== 'form' && !typing) draw()
}
async function start() {
  await load()
  await follow()
  draw()
  refresh()
}

function setTheme(m) {
  document.documentElement.dataset.theme = m.theme || 'light'
  if (!m.tokens_css) return
  const style = byId('tokens') || Object.assign(document.createElement('style'), { id: 'tokens' })
  style.textContent = m.tokens_css
  document.head.prepend(style)
}
addEventListener('message', (e) => {
  if (e.source !== parent) return
  const m = e.data || {}
  if (m.kind === 'init') {
    lang = m.lang || 'en'
    messages = m.locale_messages || {}
    document.documentElement.lang = lang
    document.documentElement.dir = m.dir || 'ltr'
    document.title = t('name')
    setTheme(m)
    UI.active = m.active !== false
    byId('app').hidden = false
    // The app says `init` again when the language changes: the open screen stays.
    STATE ? draw() : start()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'files' && m.items?.length && STATE) (DROPS[`${UI.tab}.${UI.view}`] ?? (() => toast(t('common.no_drop'), 'info')))(m.items)
  if (m.kind === 'active') { UI.active = m.active !== false; refresh() }
  placeFrom(m)
})
setInterval(reread, 10000)
post({ kind: 'ready' })

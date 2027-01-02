// The frame: what is saved, which page is open, the menu, and the messages of the app.
const U = { route: { name: 'items', args: {} }, active: true, data: false, slim: false }
let turn = 0

// ---------- the menu ----------
const NAV = [
  ['items', 'box', 'nav.items'], ['in', 'in', 'kind.in'], ['out', 'out', 'kind.out'], ['adjust', 'adjust', 'kind.adjust'], ['history', 'history', 'nav.history'],
  ['low', 'bell', 'nav.low'], ['summary', 'chart', 'nav.summary'], ['data', 'data', 'nav.data'],
]
const DATA = [['table', 'nav.table'], ['attrs', 'nav.attrs'], ['partners', 'nav.partners']]
/** Which menu line is lit for the page that is open. */
function lit() {
  const { name, args } = U.route
  if (name === 'sheet' || name === 'drafts') return args.tx ? 'history' : args.kind
  return { item: 'items', 'item-form': 'items', options: 'items', import: args.target === 'safety' ? 'low' : 'items' }[name] ?? name
}
/** Opens a menu line. Saved drafts come first when there are some. */
function openNav(name) {
  if (KINDS.includes(name)) return go(S.counts.drafts[name] ? 'drafts' : 'sheet', { kind: name })
  if (name === 'data') {
    if (U.slim || innerWidth < 720) return go('table')
    U.data = !U.data
    return drawNav()
  }
  return go(name)
}
function drawNav() {
  const on = lit(), inData = DATA.some(([n]) => n === on), open = U.data || inData
  const low = S.counts.low > 0 && h('span', { class: 'count num', 'aria-label': t('low.count', { n: S.counts.low }) }, amount(S.counts.low))
  byId('app').classList.toggle('slim', U.slim)
  const line = ([name, icon, key]) => h('button', { class: `nav${on === name || (name === 'data' && inData && U.slim) ? ' on' : ''}`, type: 'button', 'data-nav': name, 'data-id': name, title: U.slim ? t(key) : null, 'aria-label': U.slim ? t(key) : null, 'aria-current': on === name || (name === 'data' && inData && U.slim) ? 'page' : null, 'aria-expanded': name === 'data' ? open : null, onclick: () => openNav(name) },
    svg(icon), h('span', { class: 'cut' }, t(key)), name === 'low' && low, name === 'data' && h('span', { class: 'turn ico' }, svg('down', 15)))
  refill('side', h('button', { id: 'fold', type: 'button', 'aria-label': t(U.slim ? 'nav.unfold' : 'nav.fold'), onclick: () => { U.slim = !U.slim; call('ui.save', { key: 'slim', value: U.slim }).catch(console.error); drawNav() } }, svg('left', 14)),
    NAV.map(line), open && DATA.map(([name, key]) => h('button', { class: `nav child${on === name ? ' on' : ''}`, type: 'button', 'data-nav': name, 'data-id': name, 'aria-current': on === name ? 'page' : null, onclick: () => go(name) }, h('span', { class: 'cut' }, t(key)))))
  const here = (name) => (name === 'more' ? !['items', 'in', 'out', 'history', 'low'].includes(on) : on === name)
  const tab = (name, icon, key, run) => h('button', { type: 'button', class: here(name) ? 'on' : '', 'aria-current': here(name) ? 'page' : null, 'data-tab': name, 'data-id': name, onclick: run ?? (() => openNav(name)) }, svg(icon, 21), t(key), name === 'low' && low && low.cloneNode(true))
  refill('tabs', tab('items', 'box', 'nav.tab_items'), tab('history', 'history', 'nav.history'), tab('low', 'bell', 'nav.tab_low'), tab('more', 'more', 'nav.more', (e) => menu(e.currentTarget, [
    { text: t('kind.adjust'), icon: 'adjust', run: () => openNav('adjust') }, { text: t('nav.summary'), icon: 'chart', run: () => go('summary') }, '-', ...DATA.map(([n, k]) => ({ text: t(k), icon: 'data', run: () => go(n) })),
  ], { right: true })))
  markPlace(placeOf(), U.route.over)
}
function drawBanner() {
  refill('banner', S.sample && h('div', { class: 'banner' }, h('span', { class: 'gap' }, t('sample.on')), btn(t('sample.clear'), clearSample, { cls: 'small', id: 'clear-sample' })))
}
async function loadSample() {
  try { await call('sample.load'); await load(); go('items') } catch (e) { sayError(e) }
}
async function clearSample() {
  try {
    const { items, txs, kept } = await call('sample.info')
    if (!await confirmAsk(t('sample.clear_title'), [t('sample.clear_body', { items, txs }), kept > 0 && t('sample.kept', { n: kept })].filter(Boolean).join('\n'), t('sample.clear'), true)) return
    if (!await leave()) return
    await call('sample.clear')
    await load()
    U.route = { name: 'items', args: {} }
    drawPage()
  } catch (e) { sayError(e) }
}

// ---------- pages ----------
/** False when the page that is open wants to stay: it asks about what was typed. */
const leave = async () => !PAGES[U.route.name]?.guard || (await PAGES[U.route.name].guard()) !== false
let going = false
/** Opens a page. `force` leaves without asking, after saving. */
async function go(name, args = {}, { force = false } = {}) {
  if (going) return
  going = true
  try {
    closePop()
    if (!force && !await leave()) return
    // Without asking is after saving: the form is over.
    U.route = { name, args, over: force }
    drawPage()
  } finally { going = false }
}
function drawPage() {
  U.lang = lang
  const page = PAGES[U.route.name] ?? PAGES.items
  const root = h('div', { class: 'view' })
  drawNav()
  const box = byId('page')
  box.className = page.fixed ? 'fixed' : ''
  refill(box, root)
  box.scrollTop = 0
  page.draw(root, U.route.args)
}
/** `items/item/id-42`, `history/tx-9`: the page under the one it opens from, and what it shows. */
const UNDER = { item: 'items', 'item-form': 'items', options: 'items', import: 'items' }
const SHOWS = ['kind', 'target', 'id', 'draft', 'tx', 'item', 'items']
function placeOf() {
  const { name, args } = U.route
  const shown = SHOWS.filter((k) => args[k] != null && args[k] !== '').map((k) => `${k}-${k === 'items' ? args[k].slice(0, 50).join('.') : args[k]}`)
  return [UNDER[name], name, ...shown].filter(Boolean).join('/')
}
onPlace(async (at) => {
  const parts = at.split('/')
  const page = parts.findLastIndex((p) => PAGES[p])
  const name = parts[page] ?? 'items'
  const read = (k, v) => (k === 'items' ? v.split('.').map(Number) : /^\d+$/.test(v) ? Number(v) : v)
  const args = Object.fromEntries(parts.slice(page + 1).map((p) => p.split('-')).filter(([k, v]) => v && SHOWS.includes(k)).map(([k, v]) => [k, read(k, v)]))
  if (!S) { U.route = { name, args }; return }
  // What a widget or the assistant leads to can be newer than what was read here.
  if ((args.id && name !== 'item' && !itemOf(args.id)) || (args.item && !itemOf(args.item))) await load({ quiet: true })
  // An open window is left first, as with Esc.
  await dialogs.at(-1)?.leave()
  if (!dialogs.length) await go(name, { ...args, keep: true })
  markPlace(placeOf())
})
/** What is saved changed while a page is open: the page takes it in without losing what is being typed. */
function refreshPage() {
  drawNav()
  const page = PAGES[U.route.name], root = byId('page').firstElementChild
  if (!page || !root) return drawPage()
  if (page.refresh) return page.refresh(root, U.route.args)
  const top = byId('page').scrollTop
  refill(root)
  page.draw(root, U.route.args)
  byId('page').scrollTop = top
}

// ---------- the state ----------
/** Reads what is saved. Gives the function that puts it on the screen, or null when a later reading has begun meanwhile. */
async function read({ quiet = false } = {}) {
  const mine = ++turn, s = await call('state')
  return mine === turn ? () => take(s, quiet) : null
}
/** The page takes it in unless `quiet`. In another language it is drawn anew, but not over something typed. */
function take(s, quiet) {
  const first = !S
  S = s
  S.byId = new Map(S.items.map((i) => [i.id, i]))
  if (first) U.slim = !!S.ui.slim
  byId('app').hidden = false
  drawBanner()
  if (first || U.lang !== lang && !PAGES[U.route.name]?.typed?.()) drawPage()
  else if (!quiet) refreshPage()
  else drawNav()
}
async function load(how) {
  try { (await read(how))?.() } catch (e) {
    byId('app').hidden = false
    if (S) return sayError(e)
    refill('page', h('div', { class: 'empty' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => load())))
  }
}
/** For a change from outside. What is in a field of a form without unsaved changes is what was saved, so the new value takes its place. */
async function reload() {
  const draw = await read(), page = PAGES[U.route.name]
  if (page?.typed && !page.typed() && !dialogs.length) TYPED.field = null
  return draw
}
/** One change, then what is saved is read again. Gives what the change answered, or null when it failed. */
async function run(work) {
  let out = null
  try { out = await work() } catch (e) { sayError(e) }
  await load()
  return out
}
/** What an assistant outside the app changes: the app tells nothing of it. Behind another window it is asked for every second time. */
let peeking = false, beat = 0
async function peek() {
  if (!S || document.hidden || !innerWidth || peeking || (!U.active && beat++ % 2)) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
start({
  init(m) { U.active = m.active !== false; placeFrom(m); load() },
  reload,
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
  files: (m) => document.dispatchEvent(new CustomEvent('appfiles', { detail: m.items })),
})

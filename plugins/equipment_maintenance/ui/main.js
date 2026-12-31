// The frame: the menu, reading what is saved, going from screen to screen. Each screen is in a file of its own.
/** What only the screen knows. `at`: the open record of each screen. */
const U = { view: 'requests', at: {}, words: {}, detail: null, active: true, started: false }
const MENU = [['requests', 'requests'], ['work', 'late', 'red'], ['assets'], ['parts'], ['orders', 'orders'], ['meters'], ['alerts', 'alerts'], ['reports']]
const KIND = { requests: 'request', work: 'work', assets: 'asset', parts: 'part', orders: 'order', meters: 'meter', alerts: 'alert' }
let turn = 0

function drawNav() {
  const item = (id, count, color = '') => h('button', { type: 'button', id: 'nav-' + id, 'aria-current': U.view === id ? 'page' : null, title: count ? t('nav.with_count', { name: t('nav.' + id), n: count }) : t('nav.' + id), 'aria-label': t('nav.' + id), onclick: () => go(id) }, svg(id, 18), h('span', { class: 'cut' }, t('nav.' + id)), count > 0 && h('span', { class: 'count ' + color }, count > 99 ? '99+' : count))
  byId('nav').setAttribute('aria-label', t('name'))
  put('nav', MENU.map(([id, key, color]) => item(id, key && S.counts[key], color)), gap(), item('manage'))
}
function draw() {
  drawNav()
  put('banner', S.sample > 0 && [svg('eye', 14), h('span', { class: 'gap' }, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })])
  const view = VIEWS[U.view]
  put('view', ...[view.head(), view.body()].flat(Infinity))
  tellPlace()
  setTimeout(openFirst)
}
/** Only the part of the screen that shows the record. */
const redraw = () => { TYPED.composing ? TYPED.composing.then(() => drawAround(draw)) : drawAround(draw) }
/** While a character is being put together its field must stay in the page, so only what is under the head is drawn. */
function redrawBelow() {
  const view = VIEWS[U.view], bar = byId('view').querySelector('.head')
  while (bar.nextSibling) bar.nextSibling.remove()
  bar.after(...[view.head(), view.body()].flat(Infinity).filter((n) => n != null && n !== false).slice(1))
}

// ---------- where the person is ----------
/** Screens that show their records in more than one way: the name of the way is a part of the place, except for the first. */
const WAYS = { work: ['todo', 'table', 'calendar'], assets: ['split', 'table'], parts: ['split', 'table'] }
const wayOf = () => U.view === 'work' ? WK.view : U.view === 'assets' ? machines.mode : U.view === 'parts' ? spares.mode : null
const TABBED = { assets: [machines, 'glance'], parts: [spares, 'details'] }
let leading = 0
/** `work`, `work/42`, `work-table/deleted`, `assets/7/history`, `manage/people`. A record nobody pressed is none. */
function placeNow() {
  const way = wayOf(), root = way && way !== WAYS[U.view][0] ? `${U.view}-${way}` : U.view
  if (U.view === 'manage') return MG.at === 'prefs' ? root : `${root}/${MG.at}`
  if (U.view === 'work' && way === 'table' && TABLE.trash) return `${root}/deleted`
  const id = U.at[U.view], [kept, first] = TABBED[U.view] ?? []
  if (id == null || U.auto || !KIND[U.view]) return root
  return `${root}/${id}${kept && kept.tab !== first ? `/${kept.tab}` : ''}`
}
const tellPlace = () => { if (!leading) markPlace(placeNow()) }
/** Sets what the screen is drawn from. */
function aim(at) {
  const [root, id, tab] = at.split('/'), [name, way] = root.split('-')
  const view = Object.hasOwn(VIEWS, name) ? name : 'requests', ways = WAYS[view], to = ways && (ways.includes(way) ? way : ways[0])
  U.view = view
  U.auto = false
  tried = null
  if (view === 'manage') { MG.at = ['prefs', ...LISTS, 'causes', 'sample'].includes(id) ? id : 'prefs'; MG.words = '' }
  if (view === 'work') { WK.view = to; TABLE.trash = id === 'deleted' }
  if (TABBED[view]) TABBED[view][0].mode = to
  if (!KIND[view]) return
  U.at[view] = Number(id) || null
  if (U.at[view] == null) U.detail = null
  else if (TABBED[view]) TABBED[view][0].tab = ['glance', 'details', 'history'].includes(tab) ? tab : TABBED[view][1]
}
onPlace(async (at) => {
  if (!S) { U.started = true; return aim(at) }
  leading++
  closeMenu()
  let left = true
  while (left && WINDOWS.length) left = await WINDOWS.at(-1).close()
  leading--
  if (!left) return tellPlace()
  aim(at)
  const id = U.at[U.view], kind = KIND[U.view]
  // What a widget opens may be newer than the list that was read last.
  if (kind && id != null && !byIdIn(S[kind + 's'], id)) return load()
  draw()
  openDetail()
})

/** Shows a screen, and the record `id` in it. */
function go(view, id = undefined) {
  closeMenu()
  const moved = view !== U.view
  U.view = view
  if (id !== undefined) { U.at[view] = id; U.auto = false; tried = null }
  if (moved) call('prefs.save', { view }).catch((e) => console.error(e))
  draw()
  openDetail()
}
/** Reads the open record of this screen when it is not the one shown. */
async function openDetail(again = false) {
  const kind = KIND[U.view], id = U.at[U.view]
  if (!kind || id == null) return
  if (!again && U.detail?.kind === kind && U.detail.id === id) {
    if (U.auto && U.detail.data) { U.auto = false; tellPlace(); VIEWS[U.view].opened?.(U.detail.data) }
    return
  }
  if (!again) { U.detail = { kind, id, data: null }; redraw() }
  try {
    const data = await call('detail', { kind, id })
    if (KIND[U.view] !== kind || U.at[U.view] !== id) return
    U.detail = { kind, id, data }
    tried = null
  } catch (e) {
    if (KIND[U.view] !== kind || U.at[U.view] !== id) return
    U.at[U.view] = null
    U.detail = null
    if (!/error\.gone/.test(String(e?.message ?? e))) sayError(e)
  }
  redraw()
  if (U.detail?.data) VIEWS[U.view].opened?.(U.detail.data)
}
/** Next to a list there is room for a record, so the first one is shown until the person chooses. `U.auto`: nobody has pressed it. */
let tried = null // A record that cannot be read is not asked for again and again.
function openFirst() {
  const first = U.at[U.view] == null && innerWidth > 760 && document.querySelector('#list .row')
  const key = first && `${U.view}/${first.dataset.id}`
  if (!first || key === tried) return
  tried = key
  U.auto = true
  U.at[U.view] = Number(first.dataset.id)
  openDetail()
}
/** The record that is open now, or null while it is read. */
const opened = (kind) => U.detail?.kind === kind && U.detail.id === U.at[U.view] ? U.detail.data : null

// ---------- heads and lists every screen has ----------
/** Title, the choice of views, the search field and the button that makes something. */
function headBar(id, { views = null, make = null, extra = null } = {}) {
  return h('div', { class: 'head' }, h('h1', {}, t('nav.' + id)), views, gap(), extra,
    h('label', { class: 'search' }, svg('search'), h('input', { id: 'search', type: 'text', 'aria-label': t('common.find'), placeholder: t(innerWidth < 900 || (innerWidth < 1200 && t('common.find').length > 18) ? 'common.search' : 'common.find'), value: U.words[id] ?? '', oninput: (e) => { U.words[id] = e.target.value; e.isComposing ? redrawBelow() : redraw() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) openCode(e.target.value) } })),
    make && h('button', { class: 'btn main tall', type: 'button', id: 'new', onclick: make[1] }, svg('plus'), make[0]))
}
/** A code from a scanner opens its machine or part. */
function openCode(words) {
  const code = words.trim().toLowerCase()
  if (!code) return
  const a = S.assets.find((x) => x.code.toLowerCase() === code), p = !a && S.parts.find((x) => x.code && x.code.toLowerCase() === code)
  if (!a && !p) return
  U.words[U.view] = ''
  a ? go('assets', a.id) : go('parts', p.id)
}
/**
 * The list on the left and the open record on the right. rows: nodes from `listRow`, `detail(data)` gives the nodes of the record.
 * `none` is shown on the right when nothing is open.
 */
function split(kind, list, detail) {
  const at = U.at[U.view], data = opened(kind), key = data && `${kind}/${at}`, fresh = key && key !== U.shown
  if (key) U.shown = key
  const right = at == null ? h('div', { class: 'box' }, h('div', { class: 'empty' }, svg(U.view, 28), h('p', {}, t('common.choose_one'))))
    : h('div', { class: 'box' + (fresh ? ' detail' : ''), id: 'detail', 'data-id': at }, data ? detail(data) : h('div', { style: 'padding:20px;display:grid;gap:14px' }, h('div', { class: 'wait', style: 'width:60%;height:24px' }), h('div', { class: 'wait', style: 'height:80px' }), h('div', { class: 'wait', style: 'height:120px' })))
  return h('div', { class: 'split' + (at == null ? '' : ' open') }, h('div', { class: 'box', id: 'list' }, list), right)
}
function choose(id) { if (U.at[U.view] !== id) U.auto = false; U.at[U.view] = id; openDetail() }
/** Goes back to the list on a narrow screen. */
const backBtn = () => icoBtn('left', t('common.back'), () => { U.at[U.view] = null; U.detail = null; redraw() }, { class: 'icon back' })
/**
 * One line of a list. `picture`, `mid` and `end` are nodes. `picks` is a Set: over the picture there is then a box to choose the line.
 */
function listRow(kind, x, { picture: pic, mid, end, picks = null, cls = '' }) {
  const on = picks?.has(x.id)
  const open = () => choose(x.id)
  return h('div', { class: `row ${cls}`, id: `row-${kind}-${x.id}`, 'data-id': x.id, 'aria-current': U.at[U.view] === x.id ? 'true' : null, onclick: (e) => { if (!e.target.closest('button, input, label')) open() } },
    picks ? h('label', { class: 'pickable' + (on ? ' on' : '') }, pic, h('input', { type: 'checkbox', checked: on, 'aria-label': t('common.pick_named', { name: x.title ?? x.name ?? x.number }), onchange: (e) => { e.target.checked ? picks.add(x.id) : picks.delete(x.id); redraw() } })) : pic,
    h('div', { class: 'mid' }, mid), end && h('div', { class: 'end' }, end))
}
/** The title of a line, as the button that opens it. */
const rowTitle = (x, text, ...marks) => h('div', { class: 'title' }, marks, h('button', { class: 'cut open', type: 'button', onclick: () => choose(x.id) }, text))
/** The bar under a list while lines are chosen. */
const pickBar = (picks, ...buttons) => picks.size > 0 && h('div', { class: 'foot-bar' }, h('b', { class: 'num' }, t('common.picked', { n: picks.size })), gap(), buttons, icoBtn('x', t('common.pick_none'), () => { picks.clear(); redraw() }))
/** A group of lines that folds. */
const FOLDED = new Set()
const group = (id, text, n, rows, more = null) => [h('button', { class: 'group', type: 'button', id: 'group-' + id, 'aria-expanded': !FOLDED.has(id), onclick: () => { FOLDED.has(id) ? FOLDED.delete(id) : FOLDED.add(id); redraw() } }, text, h('span', { class: 'count soft' }, n), gap(), more, svg('down')), FOLDED.has(id) ? [] : rows]
/** Nothing here: a picture, one line and what to do about it. */
const nothing = (drawing, title, text, ...buttons) => h('div', { class: 'empty' }, art(drawing, 'round big'), h('h2', {}, title), text && h('p', {}, text), h('div', { class: 'bar' }, buttons))
const nothingFound = (clear) => h('div', { class: 'empty' }, svg('search', 24), h('p', {}, t('common.nothing_found')), btn(t('common.clear_filters'), clear))
const sampleBtn = (cls = '') => btn(t('sample.load'), (e) => busy(e.currentTarget, async () => { await call('sample.load'); await load() }), 'tall ' + cls, { id: 'load-sample' })
async function clearSample() {
  const n = await call('sample.count').catch(sayError)
  if (n && await confirmAsk(t('sample.ask'), t('sample.ask_body', { n: n.delete, keep: n.keep }), t('sample.clear'), true)) await act(() => call('sample.clear'))
}

// ---------- the state ----------
async function load() {
  const mine = ++turn
  let next
  try { next = await call('state') } catch (e) {
    byId('app').hidden = false
    if (S) return sayError(e)
    return put('view', h('div', { class: 'empty' }, svg('warn', 28), h('h2', {}, errorText(e)), btn(t('common.retry'), load, 'main')))
  }
  if (mine !== turn) return
  S = next
  if (!U.started) { U.started = true; if (VIEWS[S.prefs.view]) U.view = S.prefs.view }
  byId('app').hidden = false
  drawAround(draw)
  await openDetail(true)
}
const PRESSED = new Set()
const LAST = { work: null, n: 0 }
/** One change after the other, each time what is saved is read again. A second press of the same button while it runs does nothing. Gives the answer, or undefined when it failed. */
async function act(work) {
  const from = window.event?.type === 'click' ? window.event.target.closest?.('button') : null
  if (from && PRESSED.has(from)) return
  if (from) PRESSED.add(from)
  const before = LAST.work, queued = LAST.n++ > 0
  let done
  LAST.work = new Promise((r) => { done = r })
  await before
  let out
  // Pressed twice before the first was through: what is gone then was deleted by the first.
  try { out = await work() } catch (e) { if (!queued || !/error\.gone/.test(String(e?.message ?? e))) sayError(e) }
  await load()
  PRESSED.delete(from)
  LAST.n--
  done()
  return out
}
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- keys ----------
addEventListener('keydown', (e) => {
  if (!S || WINDOWS.length || menuOpen || e.isComposing || e.metaKey || e.ctrlKey || e.altKey) return
  const typing = e.target.closest?.('input, textarea, select')
  if (e.key === '/' && !typing) { e.preventDefault(); byId('search')?.focus() }
  if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && (!typing || typing.id === 'search')) {
    const rows = [...document.querySelectorAll('#list .row')]
    if (!rows.length) return
    e.preventDefault()
    const at = rows.findIndex((r) => r.contains(document.activeElement))
    const from = at >= 0 ? at : rows.findIndex((r) => r.getAttribute('aria-current'))
    const row = rows[Math.max(0, Math.min(rows.length - 1, from + (e.key === 'ArrowDown' ? 1 : -1)))]
    row.querySelector('.open')?.focus({ preventScroll: true })
    row.scrollIntoView({ block: 'nearest' })
  }
})

// ---------- the app ----------
start({
  init(m) { U.active = m.active !== false; placeFrom(m); load() },
  route: placeFrom,
  async reload() {
    const mine = ++turn
    const next = await call('state')
    const shown = U.detail
    let gone = false
    const open = shown && await call('detail', { kind: shown.kind, id: shown.id }).catch((e) => { gone = /error\.gone/.test(String(e?.message ?? e)); if (!gone) console.error(e); return null })
    return () => {
      if (mine !== turn) return
      S = next
      // The person may have gone on to another record while this one was read.
      if (shown && U.detail === shown) { if (open) shown.data = open; else if (gone) { U.at[U.view] = null; U.detail = null } }
      draw()
      if (U.detail?.data) setTimeout(() => U.detail?.data && VIEWS[U.view].opened?.(U.detail.data))
    }
  },
  active(m) { U.active = m.active !== false; peek() },
})

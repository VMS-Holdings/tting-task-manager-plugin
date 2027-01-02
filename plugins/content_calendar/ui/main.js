// The frame: the column at the left, which screen is shown, reading again, and the keys.
const U = {
  area: 'schedule', plan_tab: 'ideas', sched: 'calendar', span: 'month', day: null, list_tab: 'queue', group: 'look', tray: false,
  filter: { channels: [], tags: [], looks: [] }, idea_look: 'board', idea_filter: { tags: [], stages: [] }, folded: false,
  active: true, ids: null, menu: false,
}
const LOOK = ['area', 'plan_tab', 'sched', 'span', 'list_tab', 'group', 'tray', 'filter', 'idea_look', 'idea_filter', 'folded']
const lookNow = () => JSON.stringify(Object.fromEntries(LOOK.map((k) => [k, U[k]])))
let lookSaved = null
let lookTimer = null
function keepLook() {
  clearTimeout(lookTimer)
  if (lookNow() === lookSaved) return
  lookTimer = setTimeout(() => { lookSaved = lookNow(); call('settings.set', { look: JSON.parse(lookSaved) }).catch(console.warn) }, 500)
}
const isNarrow = () => innerWidth <= 900
const oneChannel = () => U.area === 'schedule' && U.sched === 'list' && !U.ids && U.filter.channels.length === 1 ? channelOf(U.filter.channels[0]) : null

// ---------- reading what is saved ----------
let reading = null
let readAgain = false
let seenUndated = null
let nextTurn = Infinity

async function load() {
  if (reading) { readAgain = true; return reading }
  reading = (async () => {
    do {
      readAgain = false
      try { await read() } catch (e) { return cannotRead(e) }
      drawRead()
    } while (readAgain)
  })()
  try { await reading } finally { reading = null }
}
async function read() {
  F ??= await call('static')
  const first = !S, now = await call('state')
  // Two readings can be under way. The later answer may be the older one.
  if (first || now.rev >= S.rev) S = now
  if (first) {
    for (const k of LOOK) if (S.look?.[k] != null) U[k] = typeof U[k] === 'object' ? { ...U[k], ...S.look[k] } : S.look[k]
    lookSaved = lookNow()
    if (atFirst) goPlace(atFirst)
  }
  dropLostFilter()
  openTrayForNew()
  await Promise.all([readRange(), readOlder()])
  nextTurn = Math.min(Infinity, ...S.posts.filter((p) => p.at > Date.now() && p.status !== 'posted').map((p) => p.at), ...Range.slots.filter((s) => s.at > Date.now()).map((s) => s.at))
}
function cannotRead(e) {
  if (S) return sayError(e)
  console.error(e)
  byId('app').hidden = false
  byId('side').hidden = true
  put('main', h('div', { class: 'start' }, empty('warn', errorText(e), null, btn(t('common.retry'), load, 'accent'))))
}
function drawRead() {
  followNaming()
  draw()
  refreshOpenPost()
  // After the common code has put back what is typed, which would undo what a window takes over here.
  queueMicrotask(() => { for (const box of [...dialogs, ...pops]) box.follow?.() })
}
function dropLostFilter() {
  U.filter.channels = U.filter.channels.filter((id) => !id || channelOf(id))
  U.filter.tags = U.filter.tags.filter((id) => !id || tagOf(id))
  if (Fill.items) Fill.items = Fill.items.filter((x) => channelOf(x.channel))
}
/** A draft saved without a date would be nowhere on the calendar, so the panel that holds it opens. */
function openTrayForNew() {
  if (dialogs.length) return
  const now = S.posts.filter((p) => p.status === 'draft' && !p.date && !p.sample).map((p) => p.id)
  if (seenUndated && U.area === 'schedule' && U.sched === 'calendar' && !Fill.on && now.some((id) => !seenUndated.has(id))) U.tray = true
  seenUndated = new Set(now)
}

let peeking = false
let shownHour = null
async function peek() {
  if (!S || !U.active || reading || peeking) return
  peeking = true
  try {
    if (drawLater && !flying) draw()
    const r = await call('rev')
    if (r.rev !== S.rev || r.today !== S.today || Date.now() >= nextTurn) await refresh()
    else if (shownHour !== clock().slice(0, 2) && !flying) draw()
    else placeNow()
  } catch (e) { console.warn(e) } finally { peeking = false }
}
setInterval(peek, 2000)

/** False when the post was changed or removed elsewhere since the card was picked up. The screen is new by then. */
async function steady(p) {
  const { rev } = await call('rev').catch(() => ({ rev: S.rev }))
  if (rev !== S.rev) await load()
  const now = postOf(p.id)
  if (now?.rev === p.rev) return true
  draw()
  say(t(now ? 'error.changed' : 'error.gone'), { error: true })
  return false
}

// ---------- drawing ----------
let drawLater = false
let shownKey = null
const screenKey = () => [U.area, U.area === 'plan' ? U.plan_tab : [U.sched, U.sched === 'calendar' ? `${U.span}${U.day}${isNarrow()}` : U.list_tab, U.filter.channels, U.ids]].join('|')

function holdScroll(root) {
  const kept = []
  for (const el of root.querySelectorAll('*')) if (el.scrollTop || el.scrollLeft) { const name = el.classList[0]; if (name) kept.push([name, [...root.getElementsByClassName(name)].indexOf(el), el.scrollTop, el.scrollLeft]) }
  return () => { for (const [name, i, top, left] of kept) { const el = root.getElementsByClassName(name)[i]; if (el) { el.scrollTop = top; el.scrollLeft = left } } }
}
function draw() {
  if (!S) return
  if (flying) { drawLater = true; return }
  drawLater = false
  shownHour = clock().slice(0, 2)
  const app = byId('app'), same = shownKey === screenKey()
  const focus = holdFocus(app), sideScroll = holdScroll(byId('side')), mainScroll = holdScroll(byId('main'))
  app.hidden = false
  byId('side').hidden = !S.started
  app.classList.toggle('starting', !S.started)
  if (!S.started) { drawStart(); return focus() }
  const crowded = innerWidth < 1100 && U.area === 'schedule' && U.sched === 'calendar' && (U.tray || Fill.on)
  app.classList.toggle('folded', !isNarrow() && (U.folded || crowded))
  app.classList.toggle('menu-open', U.menu)
  drawColumn()
  const root = h('div', { class: 'area' })
  fill(byId('main'), S.sample && h('div', { class: 'banner' }, h('span', {}, t('banner.text')), btn(t('banner.clear'), clearSample, 'small', { id: 'clear-sample' })), root)
  if (U.area === 'plan') drawPlan(root)
  else drawSchedule(root)
  fitRows()
  sideScroll()
  if (same) mainScroll()
  else { shownKey = screenKey(); aimCalendar() }
  placeNow()
  focus()
  keepLook()
}
/** A row marked `data-fit` drops the words of its less needed buttons, `s1` first, until it fits in any language. */
function fitRows() {
  for (const row of document.querySelectorAll('#main [data-fit]')) {
    row.classList.remove('fit-1', 'fit-2', 'fit-3', 'fit-4', 'fit-wrap')
    const fits = () => row.lastElementChild.getBoundingClientRect().right <= row.getBoundingClientRect().right - parseFloat(getComputedStyle(row).paddingRight) + 1
    for (const step of ['fit-1', 'fit-2', 'fit-3', 'fit-4', 'fit-wrap']) { if (fits()) break; row.classList.add(step) }
  }
}
let wasNarrow = innerWidth
addEventListener('resize', () => {
  const crossed = [900, 1100].some((w) => (wasNarrow <= w) !== (innerWidth <= w))
  wasNarrow = innerWidth
  if (crossed && S) { U.menu = false; show({}) }
})

new ResizeObserver(() => { fitRows(); placeNow() }).observe(byId('main'))

/** Changes what is shown, then reads what the new days need. */
async function show(change) {
  Object.assign(U, change)
  draw()
  if (await readRange().catch(sayError)) draw()
}
function goTo(area, tab) {
  const change = { area, ids: null, menu: false }
  if (tab) change[area === 'plan' ? 'plan_tab' : 'sched'] = tab
  return show(change)
}
const menuButton = () => icoBtn('menu', t('common.menu'), () => { U.menu = !U.menu; byId('app').classList.toggle('menu-open', U.menu); if (U.menu) byId('side').querySelector('button').focus() }, { class: 'only-narrow', size: 18 })
byId('app').addEventListener('click', (e) => { if (U.menu && e.target.id === 'app') { U.menu = false; draw() } })
const newPost = () => { U.menu = false; byId('app').classList.remove('menu-open'); openCompose({ channels: oneChannel() ? [oneChannel().id] : undefined }) }
async function clearSample() {
  if (await confirmAsk(t('banner.clear_title'), t('banner.clear_body'), t('banner.clear'), true)) run(() => call('sample.clear'))
}

// ---------- the place, for the way back and forward of the app ----------
/** Where the app opens the plugin, until what is saved is read. */
let atFirst = ''
/** How the posts looked at each place when it was last on the screen. */
const Looked = new Map()
/** `schedule/list/drafts`, `channel-3/queue`, `view-2`, `plan/feeds/feed-5`: a channel and a saved view are pages of their own. */
function placeOf() {
  if (U.area === 'plan') return ['plan', U.plan_tab || 'ideas', U.plan_tab === 'feeds' && (P.at.feed ? `feed-${P.at.feed}` : P.at.group && `group-${P.at.group}`)].filter(Boolean).join('/')
  const view = S.views.find(sameView), one = oneChannel()
  return view ? `view-${view.id}` : one ? `channel-${one.id}/${U.list_tab}`
    : ['schedule', U.sched, U.sched === 'list' && U.list_tab, U.ids && `posts-${U.ids.slice(0, 50).join('.')}`].filter(Boolean).join('/')
}
function markHere() {
  const at = placeOf()
  if (U.area === 'schedule') Looked.set(at, structuredClone(viewData()))
  markPlace(at)
}
function goPlace(at) {
  const [area, tab, more, open] = at.split('/'), one = (list, x, or) => list.includes(x) ? x : or
  const view = S.views.find((v) => at === `view-${v.id}`), channel = S.channels.find((c) => area === `channel-${c.id}`)
  P.picking = null
  if (area === 'plan') {
    const [kind, id] = (more ?? '').split('-')
    if (tab === 'feeds') Object.assign(P, { at: ['feed', 'group'].includes(kind) ? { [kind]: Number(id) } : {}, items: [] })
    return Object.assign(U, { area, ids: null, menu: false, plan_tab: one(['ideas', 'templates', 'feeds'], tab, 'ideas') })
  }
  // What is no page of a channel or a view is not left narrowed down to the one that was open.
  Object.assign(U, { area: 'schedule', ids: null, menu: false })
  if (S.views.some(sameView) || oneChannel()) U.filter = noFilter()
  Object.assign(U, structuredClone(view?.data ?? Looked.get(at)))
  if (view) return
  U.sched = channel ? 'list' : one(['calendar', 'list', 'board'], tab, 'calendar')
  if (channel) U.filter.channels = [channel.id]
  if (U.sched === 'list') U.list_tab = one(Object.keys(entries), channel ? tab : more, 'queue')
  const ids = open?.startsWith('posts-') ? open.slice(6).split('.').map(Number) : []
  if (ids.some(postOf)) U.ids = ids
  dropLostFilter()
}
/** Whether what a place is about has been read: a widget can name what is newer than the screen. */
function isRead(at) {
  const [area, , , open] = at.split('/'), [kind, id] = area.split('-')
  if (kind === 'channel') return !!channelOf(+id)
  if (kind === 'view') return S.views.some((v) => v.id === +id)
  return !open?.startsWith('posts-') || open.slice(6).split('.').every((id) => postOf(+id))
}
onPlace(async (at) => {
  if (!S) { atFirst = at; return }
  // What is open over the screen is left first, as with Esc.
  while (pops.length) closePop()
  while (dialogs.length) if (!(await dialogs.at(-1).close())) return markPlace(placeOf())
  if (!isRead(at)) await read().catch(sayError)
  goPlace(at)
  show({})
  if (U.area === 'plan' && U.plan_tab === 'feeds' && P.feeds) readFeeds()
})

// ---------- the first look ----------
const picked = new Set()
let starting = false
function drawStart() {
  const begin = async (method, args) => { if (starting) return; starting = true; draw(); await run(() => call(method, args)); starting = false; draw() }
  const FAN = [['instagram', -8], ['youtube', 4], ['threads', -3], ['substack', 7]]
  put('main', h('div', { class: 'start' },
    h('div', { class: 'fan', 'aria-hidden': 'true' }, FAN.map(([id, turn]) => { const el = serviceIcon(id, 46); el.style.transform = `rotate(${turn}deg)`; return el })),
    h('div', {}, h('h1', {}, t('start.title')), h('p', { class: 'hint' }, t('start.body'))),
    h('div', { class: 'grid' }, F.services.map(({ id }) => h('button', { type: 'button', 'data-v': id, 'aria-pressed': String(picked.has(id)), onclick: () => { picked.has(id) ? picked.delete(id) : picked.add(id); draw() } }, serviceIcon(id, 28), h('span', {}, serviceName(id))))),
    h('div', { class: 'bar-acts' },
      btn(t('start.go'), () => begin('start', { services: F.services.map((s) => s.id).filter((id) => picked.has(id)) }), 'big accent', { id: 'begin', disabled: !picked.size || starting }),
      btn(t('start.sample'), () => begin('sample.load'), 'big', { id: 'try-sample', disabled: starting }),
      btn(t('start.skip'), () => begin('start', { services: [] }), 'big quiet', { id: 'skip', disabled: starting })),
    h('p', { class: 'hint honest' }, t('start.honest'))))
}

// ---------- the column at the left ----------
const inOrder = (v) => v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, inOrder(v[k])])) : Array.isArray(v) ? [...v].sort() : v
const sameView = (v) => U.area === 'schedule' && !U.ids && JSON.stringify(inOrder(viewData())) === JSON.stringify(inOrder({ ...viewData(), ...v.data }))
function drawColumn() {
  const nav = (area, icon, on) => h('button', { type: 'button', id: `go-${area}`, 'data-id': `go-${area}`, title: t(`side.${area}`), 'aria-current': on ? 'page' : null, onclick: () => {
    if (area === 'schedule' && U.filter.channels.length === 1) U.filter.channels = []
    goTo(area)
  } }, svg(icon, 17), h('span', { class: 'label' }, t(`side.${area}`)))
  const view = S.views.find(sameView), one = oneChannel()
  put('side',
    h('button', { class: 'new', type: 'button', id: 'new-post', 'data-id': 'new-post', title: t('side.new_post'), onclick: newPost }, svg('plus', 17), h('span', { class: 'label' }, t('side.new_post'))),
    h('nav', { class: 'nav' }, nav('plan', 'bulb', U.area === 'plan'), nav('schedule', 'calendar', U.area === 'schedule' && !view && !one)),
    h('div', { class: 'side-scroll' },
      S.views.length > 0 && [h('div', { class: 'nav-title' }, t('side.views')), h('nav', { class: 'nav near' }, S.views.map((v) => h('div', { class: 'nav-row', 'data-id': `view-${v.id}` },
        h('button', { type: 'button', title: v.name, 'data-view': v.id, 'aria-current': v === view ? 'page' : null, onclick: () => show({ area: 'schedule', ids: null, menu: false, ...structuredClone(v.data) }) }, svg('bookmark'), h('span', { class: 'who cut' }, v.name)),
        icoBtn('dots', t('common.actions', { name: v.name }), (e) => viewMenu(e.currentTarget, v), { class: 'small', size: 15 }))))],
      h('div', { class: 'nav-title' }, t('side.channels')),
      h('nav', { class: 'nav near' }, S.channels.map((c) => channelRow(c, c === one)),
        h('button', { type: 'button', class: 'faint', id: 'add-channel', 'data-id': 'add-channel', title: t('side.add_channel'), onclick: () => editChannel(null) }, svg('plus'), h('span', { class: 'label' }, t('side.add_channel'))))),
    h('div', { class: 'side-foot' },
      btn(h('span', { class: 'label' }, t('side.settings')), openScreenSettings, 'quiet', { icon: 'settings', id: 'settings', title: t('side.settings') }),
      h('span', { class: 'gap label' }),
      icoBtn(U.folded ? 'unfold' : 'fold', t(U.folded ? 'side.unfold' : 'side.fold'), () => { U.folded = !U.folded; draw() }, { class: 'hide-narrow', id: 'fold' })))
}
function channelRow(c, on) {
  const about = [serviceName(c.service), c.name, c.paused && t('channel.paused_mark'), c.goal > 0 && `${t('side.goal', { done: c.week.posted, goal: c.goal })} (${goalLine(c)})`, t('side.upcoming', { n: c.upcoming })].filter(Boolean).join(' · ')
  const row = h('div', { class: 'nav-row', 'data-row': c.id, 'data-id': `channel-${c.id}` },
    h('button', { type: 'button', 'data-channel': c.id, title: about, 'aria-label': about, 'aria-current': on ? 'page' : null, onclick: () => openChannel(c.id) },
      serviceIcon(c.service, 24, { off: c.paused, label: serviceName(c.service) }),
      h('span', { class: 'who' }, h('span', { class: 'cut own-line' }, c.name), c.goal > 0 && goalBar(c)),
      c.paused && svg('pause', 13), h('span', { class: 'count' }, comma(c.upcoming))),
    icoBtn('dots', t('common.actions', { name: c.name }), (e) => channelMenu(e.currentTarget, c), { class: 'small', size: 15 }))
  draggable(row, {
    over: (x, y) => { const at = under(x, y, '[data-row]'); return at && +at.dataset.row !== c.id ? at : null },
    drop: (at) => moveChannel(c.id, S.channels.findIndex((o) => o.id === +at.dataset.row)),
  })
  return row
}
const openChannel = (id) => show({ area: 'schedule', sched: 'list', ids: null, menu: false, list_tab: U.list_tab, filter: { ...U.filter, channels: [id] } })
function moveChannel(id, to) {
  const ids = S.channels.map((c) => c.id).filter((x) => x !== id)
  ids.splice(to, 0, id)
  return run(() => call('channel.order', { ids }))
}

// ---------- keys ----------
/** Keys are read by their place on the keyboard (`code`), so they work while another script is being typed. */
let firstKey = null
let firstTimer = null
addEventListener('keydown', (e) => {
  const inText = e.target.closest?.('input, textarea, select, [contenteditable="true"]')
  if (e.metaKey || e.ctrlKey) {
    if (e.code === 'KeyK' && e.shiftKey) {
      if (S?.started && !inText && !dialogs.length) { e.preventDefault(); openCommands() }
    } else if (['KeyK', 'Comma', 'Slash', 'BracketLeft', 'BracketRight', 'Equal', 'Minus', 'Digit0'].includes(e.code)) {
      e.preventDefault()
      post({ kind: 'key', key: e.key, code: e.code, metaKey: e.metaKey, ctrlKey: e.ctrlKey, shiftKey: e.shiftKey, altKey: e.altKey })
    }
    return
  }
  if (e.key === 'Escape' && U.menu) { U.menu = false; draw(); return }
  if (!S?.started || inText || e.altKey || e.repeat || flying || dialogs.length || pops.length) return
  const before = firstKey
  clearTimeout(firstTimer)
  firstKey = null
  const act = e.key === '?' ? openKeys : e.shiftKey
    ? { KeyV: () => goTo('schedule', U.area === 'schedule' ? { calendar: 'list', list: 'board', board: 'calendar' }[U.sched] : U.sched), KeyF: () => byId('filter')?.click(), KeyG: async () => { if (!byId('group')) await goTo('schedule', 'board'); byId('group')?.click() } }[e.code]
    : { 'KeyG KeyP': () => goTo('schedule'), 'KeyG KeyI': () => goTo('plan', 'ideas'), 'KeyN KeyP': newPost, 'KeyN KeyI': () => openIdea({}) }[`${before} ${e.code}`]
  if (act) { e.preventDefault(); act() } else if (!e.shiftKey && ['KeyG', 'KeyN'].includes(e.code)) { firstKey = e.code; firstTimer = setTimeout(() => { firstKey = null }, 1000) }
})

// ---------- the app ----------
function takeFiles(items) {
  if (Csv.box) return dropCsv(items)
  if (dialogs.length) dropFiles(items)
}
for (const kind of ['dragover', 'drop']) addEventListener(kind, (e) => e.preventDefault())
start({
  init(m) { U.active = m.active !== false; zoneNames.clear(); placeFrom(m); load() },
  async reload() {
    if (!S) return load()
    await read()
    // New items of a feed are no change `rev` counts.
    P.rev = 0
    return drawRead
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
  files(m) { if (S && m.items?.length) takeFiles(m.items) },
})

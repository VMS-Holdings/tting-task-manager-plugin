// The frame: menu, search, which screen is open, and the app's messages. Each screen is a file that calls `screen(name, …)` of screens.js.
const NAV = [['home', 'home'], ['items', 'item'], ['changes', 'change'], ['lots', 'lot'], ['suppliers', 'sup']]
let turn = 0
let active = true

// ---------- going around ----------
let leaving = false
/** Asks every open window and the screen itself. A second press while it asks does nothing. */
async function mayLeave() {
  if (leaving) return false
  leaving = true
  try {
    for (const l of [...LAYERS].reverse()) if (l.sure && !await l.sure()) return false
    const now = SCREENS[NOW.name]
    if (now?.dirty?.() && !await confirmAsk(t('common.throw_title'), t('common.throw_body'), t('common.throw'), true)) return false
    now?.leave?.()
    return true
  } finally { leaving = false }
}
const windowOpen = () => LAYERS.some((l) => l.sure)
/** Opens a screen. `keepPlace` does not remember the one before. */
async function go(name, args = {}, { keepPlace = false } = {}) {
  if (!await mayLeave()) return false
  while (LAYERS.length) LAYERS.at(-1).close()
  if (!keepPlace && (NOW.name !== name || JSON.stringify(NOW.args) !== JSON.stringify(args))) NOW.past.push([NOW.name, NOW.args])
  if (NOW.past.length > 50) NOW.past.shift()
  Object.assign(NOW, { name, args, data: null, ready: false, instead: keepPlace })
  await show(true)
  return true
}
async function back() {
  const [name, args] = NOW.past.pop() ?? ['home', {}]
  if (!await go(name, args, { keepPlace: true })) NOW.past.push([name, args])
}
async function show(fresh = false) {
  const mine = ++turn
  try {
    const [state, data] = await Promise.all([call('state'), SCREENS[NOW.name].load(NOW.args)])
    if (mine !== turn) return
    S = state
    Object.assign(NOW, { data, ready: true })
    frame()
    paint()
    if (fresh) byId('main').scrollTop = 0
  } catch (e) {
    if (mine !== turn) return
    byId('app').hidden = false
    if (NOW.name !== 'home' && String(e.message).includes('error.gone')) { say(problem(e), { error: true }); return go('home', {}, { keepPlace: true }) }
    if (S && !fresh) return sayError(e)
    put('main', h('div', { class: 'page' }, empty(problem(e), null, btn(t('common.retry'), () => show(true), { cls: 'main' }))))
  }
}
/** Draws the open screen again from what is known. A screen that is still being read has nothing to draw yet. */
function paint() {
  if (!NOW.ready) return
  byId('main').className = `at-${NOW.name}`
  drawAnew(() => SCREENS[NOW.name].draw(NOW.data, NOW.args))
  tellPlace()
}
const redraw = () => drawAround(paint)

// ---------- places for the app's back and forward ----------
const LISTS = { item: 'items', change: 'changes', lot: 'lots', delivery: 'deliveries' }
/** The open screen as a place: `items/42`, an old version of it `items/42/7`, a comparison `items/42/compare-42.7-42`. */
function placeOf() {
  const { name, args } = NOW
  if (name === 'compare') return `items/${args.refs[0].item}/compare-${args.refs.map((r) => r.hist ? `${r.item}.${r.hist}` : r.item).join('-')}`
  if (name === 'suppliers') return args.view === 'deliveries' ? 'deliveries' : ['suppliers', args.supplier, args.supplier && args.item].filter(Boolean).join('/')
  return LISTS[name] ? [LISTS[name], args.id ?? 'new', args.hist].filter(Boolean).join('/') : name
}
/** The other way round: what `go` takes. A place nobody knows is the first screen. */
function screenAt(at) {
  const [list, id, more] = at.split('/')
  const n = Number(id) || null
  if (list === 'deliveries') return n ? ['delivery', { id: n }] : ['suppliers', { view: 'deliveries' }]
  if (list === 'suppliers') return ['suppliers', n ? { view: 'board', supplier: n, ...(Number(more) && { item: Number(more) }) } : {}]
  if (more?.startsWith('compare-')) return ['compare', { refs: more.slice(8).split('-').map((r) => { const [item, hist] = r.split('.').map(Number); return hist ? { item, hist } : { item } }) }]
  if (list === 'changes' && id === 'new') return ['change', { id: null }]
  const one = Object.keys(LISTS).find((k) => LISTS[k] === list)
  if (n && one) return [one, { id: n, ...(Number(more) && { hist: Number(more) }) }]
  return [SCREENS[list] ? list : 'home', {}]
}
/** While the app leads somewhere, the screen may still be drawn at the place before. */
let led = false
function tellPlace() {
  if (led || !NOW.ready) return
  markPlace(placeOf(), NOW.instead)
  NOW.instead = false
}
onPlace(async (at) => {
  const [name, args] = screenAt(at)
  if (!S) return Object.assign(NOW, { name, args })
  led = true
  try { await go(name, args) } finally { led = false }
  // Also when the person stays because of something not saved: the app has to know.
  tellPlace()
})

// ---------- the frame ----------
function frame() {
  const at = SCREENS[NOW.name].nav ?? NOW.name
  const n = { home: S.counts.todo, changes: S.counts.open_changes }
  const entry = ([key, icon], i) => h('button', { type: 'button', id: `nav-${key}`, 'aria-current': at === key ? 'page' : null, title: `${t(`nav.${key}`)}${i == null ? '' : ` (Alt+${i + 1})`}`, 'aria-label': t(`nav.${key}`), onclick: () => go(key) },
    svg(icon, 20), h('span', {}, t(`nav.${key}`)), n[key] > 0 && h('span', { class: 'badge' }, n[key] > 99 ? '99+' : comma(n[key])))
  byId('rail').setAttribute('aria-label', t('nav.label'))
  put('rail', NAV.map(entry), h('span', { class: 'gap' }), entry(['settings', 'gear']))
  const find = byId('find')
  find.placeholder = t('nav.find')
  find.setAttribute('aria-label', t('nav.find'))
  put('sample', S.sample && [h('span', { class: 'dim small' }, t('sample.on')), btn(t('sample.clear'), clearSample, { cls: 'small', id: 'sample-clear' })])
  byId('app').hidden = false
}
async function loadSample() {
  if (await act(() => call('sample.load'), { leave: true })) go('home', {}, { keepPlace: true })
}
async function clearSample() {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true)) return
  const out = await act(() => call('sample.clear'), { leave: true })
  if (!out) return
  say(out.kept ? t('sample.kept', { n: out.kept }) : t('sample.cleared'))
  go('home', {}, { keepPlace: true })
}

// ---------- search ----------
const FIND = { hits: [], at: 0, n: 0 }
const search = later(async (q) => {
  const mine = ++FIND.n
  if (!q.trim()) return closeFind()
  try {
    const r = await call('search', { q })
    if (mine !== FIND.n) return
    FIND.hits = [
      ...r.items.map((x) => ({ group: 'items', number: x.number, name: x.name, go: () => go('item', { id: x.id }) })),
      ...r.changes.map((x) => ({ group: 'changes', number: x.number, name: x.name, go: () => go('change', { id: x.id }) })),
      ...r.lots.map((x) => ({ group: 'lots', number: x.number, name: `${x.name} ${revText(x.rev)}`, go: () => go('lot', { id: x.id }) })),
      ...r.suppliers.map((x) => ({ group: 'suppliers', number: '', name: x.name, go: () => go('suppliers', { supplier: x.id }) })),
    ]
    FIND.at = 0
    drawFind()
  } catch (e) { console.error(e) }
}, 180)
function drawFind() {
  const box = byId('hits')
  box.hidden = false
  byId('find').setAttribute('aria-expanded', 'true')
  box.replaceChildren(...(FIND.hits.length ? FIND.hits.flatMap((x, i) => [
    FIND.hits[i - 1]?.group !== x.group && h('p', { class: 'dim small' }, t(`nav.${x.group}`)),
    h('button', { type: 'button', role: 'option', id: `hit-${i}`, 'aria-selected': i === FIND.at, onmousedown: (e) => e.preventDefault(), onclick: () => choose(i) }, x.number && h('span', { class: 'num dim' }, x.number), h('span', { class: 'cut' }, x.name)),
  ]).filter(Boolean) : [h('p', { class: 'dim' }, t('common.search_none'))]))
  byId('find').setAttribute('aria-activedescendant', `hit-${FIND.at}`)
}
function closeFind() { FIND.n++; byId('hits').hidden = true; byId('find').setAttribute('aria-expanded', 'false') }
function choose(i) { const hit = FIND.hits[i]; if (!hit) return; closeFind(); byId('find').value = ''; byId('find').blur(); hit.go() }
byId('find').addEventListener('input', (e) => search(e.target.value))
byId('find').addEventListener('focus', (e) => { if (e.target.value.trim()) search(e.target.value) })
byId('find').addEventListener('blur', () => setTimeout(closeFind, 120))
byId('find').addEventListener('keydown', (e) => {
  if (e.isComposing) return
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); const n = FIND.hits.length; if (n) { FIND.at = (FIND.at + (e.key === 'ArrowDown' ? 1 : n - 1)) % n; drawFind() } }
  if (e.key === 'Enter' && !byId('hits').hidden) choose(FIND.at)
  if (e.key === 'Escape') { e.stopPropagation(); closeFind(); e.target.blur() }
})
addEventListener('keydown', (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); if (!windowOpen()) { byId('find').focus(); byId('find').select() } }
  if (e.altKey && /^Digit[1-5]$/.test(e.code)) { e.preventDefault(); go(NAV[Number(e.code.at(-1)) - 1][0]) }
  if (e.key === 'Escape' && LAYERS.length && !e.isComposing) { e.preventDefault(); LAYERS.at(-1).shut() }
})

// ---------- the app ----------
/** The app says when its assistant has changed something. An assistant outside the app has nobody to say it, and midnight says nothing at all. */
let peeking = false
async function peek() {
  if (!S || !active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev || dayOf(Date.now()) !== S.today) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2500)
document.addEventListener('visibilitychange', peek)

start({
  init(m) { placeFrom(m); active = m.active !== false; S ? (frame(), paint()) : show(true) },
  async reload() {
    const mine = ++turn
    const open = SCREENS[NOW.name]
    const state = await call('state')
    let data
    try { data = await open.load(NOW.args) } catch (e) {
      if (!String(e.message).includes('error.gone')) throw e
      // Deleted by someone else. What is being typed stays, so that it can be copied.
      return () => { if (mine !== turn) return; S = state; frame(); if (!open.dirty?.() && !windowOpen()) { say(problem(e), { error: true }); go('home', {}, { keepPlace: true }) } }
    }
    return () => { if (mine === turn) { S = state; Object.assign(NOW, { data, ready: true }); frame(); paint(); for (const l of LAYERS) if (l.follows) l.draw() } }
  },
  route: placeFrom,
  active(m) { active = m.active !== false; peek() },
  /** Files from the Finder: the app has put them into the plugin's folder. */
  files(m) {
    const zone = document.elementFromPoint(m.x, m.y)?.closest('.drop') ?? [...document.querySelectorAll('.drop')].at(-1)
    zone?.dropFiles(m.items)
  },
})

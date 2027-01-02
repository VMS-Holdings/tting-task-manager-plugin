// What is open, and the way from one screen to the next. `S` is what the plugin knows, `G` the open page, `SIDE` the panel beside it.
let S = null
let G = { page: 'deal' }
let SIDE = null
const TRAIL = []
let turn = 0
let active = true
let shown = { page: null, side: null }

// ---------- reading and drawing ----------
/** Reads everything on the screen anew and gives the function that draws it, or null when something newer has been asked for. */
async function read() {
  const mine = ++turn
  const [boot, page, side] = await Promise.all([call('boot'), S && PAGES[G.page].load(G), S && SIDE && PANELS[SIDE.name].load(SIDE)])
  const first = !S
  S = boot
  if (first) return read()
  if (mine !== turn) return null
  return () => { if (mine === turn) { shown = { page, side }; draw() } }
}
/** Reads and draws, and leaves what the person types, the cursor and the scroll position. */
async function reload() {
  try {
    const drawNow = await read()
    if (drawNow) drawAround(drawNow)
  } catch (e) { failed(e) }
}
function failed(e) {
  if (S) return sayError(e)
  byId('app').hidden = false
  put('page', nothing(t('load.failed'), errorText(e), btn(t('do.retry'), reload, 'accent')))
}
function draw() {
  drawTop()
  drawBanner()
  const page = PAGES[G.page]
  const empty = S.empty && ['deal', 'contact', 'company', 'tasks'].includes(G.page)
  byId('page').className = page.fixed && !empty ? 'fixed' : ''
  put('page', empty ? startPage() : page.draw(G, shown.page))
  put('side', SIDE && shown.side && !empty && PANELS[SIDE.name].draw(SIDE, shown.side))
  byId('app').hidden = false
  markPlace(placeOf(G, SIDE))
}
function drawTop() {
  const urgent = S.tasks.late + S.tasks.today
  const at = G.page === 'record' ? G.under : G.page
  const tab = (page, badge) => h('button', { type: 'button', id: `nav-${page}`, 'aria-current': at === page ? 'page' : null, onclick: () => go(page) }, t(`nav.${page}`), badge)
  put('top', h('nav', { 'aria-label': t('nav.label') }, tab('deal'), tab('contact'), tab('company'), tab('tasks', urgent > 0 && h('span', { class: 'badge', title: t('nav.urgent', { n: urgent }) }, comma(urgent)))),
    h('span', { class: 'gap' }),
    h('button', { type: 'button', id: 'find-all', 'aria-label': t('nav.find'), onclick: () => openFinder() }, svg('search', 15), h('span', { class: 'cut gap' }, t('nav.find')), h('kbd', {}, /Mac|iPhone/.test(navigator.platform) ? '⌘K' : 'Ctrl K')),
    h('button', { class: 'btn ai', type: 'button', id: 'paste', 'aria-label': t('nav.paste'), onclick: () => openPaste(G.page === 'record' ? shown.page?.rec : undefined) }, svg('spark'), h('span', { class: 'cut' }, t('nav.paste'))),
    icoBtn('gear', t('nav.settings'), () => go('settings'), { id: 'settings', 'aria-pressed': G.page === 'settings' }))
}
function drawBanner() {
  put('banner', S.sample && h('div', { class: 'banner' }, h('span', { class: 'gap' }, t('sample.on')), btn(t('sample.clear'), clearSample, '', { id: 'sample-clear' })))
}

// ---------- the way ----------
/** Opens a page. The same page again, such as the next record, does not lengthen the way back. */
async function go(page, more = {}, { keep = false } = {}) {
  if (!keep && G.page !== page) TRAIL.push(G)
  if (TRAIL.length > 30) TRAIL.shift()
  G = { page, ...more }
  if (page !== 'deal' && page !== 'contact' && page !== 'company') SIDE = null
  else if (SIDE && SIDE.under !== page) SIDE = null
  return show()
}
/** Draws what `G` and `SIDE` say, from its top. */
async function show() {
  const now = G
  try {
    const drawNow = await read()
    if (!drawNow || G !== now) return
    drawNow()
    byId('page').scrollTo(0, 0)
  } catch (e) { failed(e) }
}
function back() {
  const { page, ...more } = TRAIL.pop() ?? { page: 'deal' }
  return go(page, more, { keep: true })
}
/** Opens `PANELS[name]` beside the page, or closes the panel with null. */
function setSide(name, more = {}) {
  SIDE = name ? { name, under: G.page, ...more } : null
  return reload()
}

// ---------- places, for the app's back and forward ----------
const KINDS = ['deal', 'contact', 'company']
/** A list with its view, and from there an opened record or a preview: 'deal/v3/r12/activity'. A record nobody opened from a list is 'record/12'. */
function placeOf(g, side) {
  const list = (kind) => `${kind}/v${viewOf(kind).id}`
  if (KINDS.includes(g.page)) return side?.name === 'preview' ? `${list(g.page)}/p${side.id}` : list(g.page)
  if (g.page === 'record') return [g.ids || g.listed ? `${list(g.under)}/r${g.id}` : `record/${g.id}`, g.tab !== 'overview' && g.tab].filter(Boolean).join('/')
  if (g.page === 'tasks') return `tasks/${TODO.tab}`
  if (g.page === 'dups') return `dups/${g.kind ?? 'contact'}`
  return g.page === 'import' && g.what ? `import/${g.what}` : g.page
}
/** What a place shows, as `[G, SIDE]`. The view of a list and the tab of the tasks are set here. */
function readPlace(at) {
  const [page, one = '', id = '', tab] = at.split('/')
  const number = Number(id.slice(1))
  const tabIn = (name) => (['activity', 'files', 'info'].includes(name) ? name : undefined)
  if (KINDS.includes(page)) {
    listOf(page).view = Number(one.slice(1)) || null
    if (number && id[0] === 'r') return [{ page: 'record', id: number, under: page, listed: true, tab: tabIn(tab) }, null]
    return [{ page }, number ? { name: 'preview', under: page, id: number } : null]
  }
  if (page === 'record' && Number(one)) return [{ page, id: Number(one), tab: tabIn(id) }, null]
  if (page === 'tasks') TODO.tab = TASK_TABS.includes(one) ? one : 'all'
  if (page === 'dups') return [{ page, kind: one === 'company' ? one : 'contact' }, null]
  if (page === 'import') return [{ page, what: one || undefined }, null]
  return [{ page: page in PAGES && page !== 'record' ? page : 'deal' }, null]
}
/** The app went back or forward. What is being written in a window is asked about first; the window for a talk stays, as it does everywhere. */
async function openPlace(at) {
  for (let top; (top = LAYERS.findLast((l) => !l.node.classList.contains('float')));) {
    await top.close('escape')
    if (LAYERS.includes(top)) return markPlace(placeOf(G, SIDE))
  }
  const before = TRAIL.findLastIndex((g) => placeOf(g) === at)
  const [g, side] = readPlace(at)
  if (before >= 0) G = TRAIL.splice(before)[0]
  else {
    if (S && G.page !== g.page) TRAIL.push(G)
    G = g
  }
  SIDE = side
  if (S) show()
}

// ---------- changes ----------
let running = null
/** One change at a time, then the screen is read again. Gives the answer, or undefined when it failed. */
async function run(work) {
  while (running) await running
  let done
  running = new Promise((r) => { done = r })
  try { return await work() } catch (e) { sayError(e) } finally {
    running = null
    done()
    await reload()
  }
}
async function undo(batch) {
  const answer = await run(() => call('undo', { batch }))
  if (answer) say(answer.kept ? t('say.kept', { n: answer.kept }) : t('say.undone'))
}
/** A file the plugin made in its data folder goes to the person's downloads. The app shows where. */
const handOver = (file) => { request('save_file', { file }).catch(sayError) }

// ---------- the sample, and a first screen without anything ----------
async function clearSample() {
  const { n, mine } = await call('sample.about')
  if (!await confirmAsk(t('sample.clear_title'), t(mine ? 'sample.clear_mine' : 'sample.clear_body', { n, mine }), t('sample.clear'), true)) return
  if (G.page === 'record') G = { page: 'deal' }
  SIDE = null
  if (await run(() => call('sample.clear'))) say(t('sample.cleared'))
}
function startPage() {
  const art = h('div', { 'aria-hidden': 'true' })
  art.innerHTML = '<svg width="300" height="120" viewBox="0 0 300 120" fill="none"><g stroke="var(--lane-edge)"><path d="M6 20h78l12 40-12 40H6l12-40z" fill="var(--c1)"/><path d="M106 20h78l12 40-12 40h-78l12-40z" fill="var(--c3)"/><path d="M206 20h78l12 40-12 40h-78l12-40z" fill="var(--c7)"/></g><path d="M58 60h178" stroke="var(--brand)" stroke-width="2" stroke-dasharray="4 5"/><g transform="rotate(-4 150 60)"><rect x="116" y="36" width="68" height="48" rx="7" fill="var(--face)" stroke="var(--brand-line)"/><path d="M126 48h34M126 58h46" stroke="var(--brand)" stroke-width="4" stroke-linecap="round"/><path d="M126 71h22" stroke="var(--input)" stroke-width="4" stroke-linecap="round"/></g><circle cx="246" cy="60" r="13" fill="var(--good)"/><path d="m240 60 4 4 8-8" stroke="var(--panel)" stroke-width="2.500" stroke-linecap="round" stroke-linejoin="round"/></svg>'
  const kind = G.page === 'tasks' ? 'deal' : G.page
  return h('div', { class: 'nothing' }, art, h('h1', {}, t('start.title')), h('p', {}, t('start.body')), h('div', { class: 'row' },
    btn(t('start.sample'), () => run(() => call('sample.load')), 'accent', { id: 'sample-load' }), btn(t('start.add'), () => openCreate(kind), '', { id: 'start-add' }), btn(t('start.import'), () => go('import', { what: kind }), '', { id: 'import' })))
}

// ---------- keys, and changes from outside ----------
addEventListener('keydown', (e) => {
  if (!S || e.isComposing) return
  if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'k') { e.preventDefault(); if (!LAYERS.length) openFinder() }
  if (e.key === '/' && !LAYERS.length && !e.target.closest('input, textarea, select')) { const q = byId('q'); if (q) { e.preventDefault(); q.focus(); q.select() } }
}, true)
/** The app says when its assistant has changed something. An assistant outside the app has nobody to say it, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S || !active || document.hidden || peeking || running) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

onPlace(openPlace)
start({
  init(m) {
    placeFrom(m)
    active = m.active !== false
    reload()
  },
  route: placeFrom,
  reload: read,
  active(m) { active = m.active !== false; peek() },
  /** Files dropped onto the window: the app has put them into the data folder. */
  files(m) { dropped(m.items ?? []) },
})
async function dropped(items) {
  if (!items.length || !S) return
  if (G.page === 'import') return importFile(items[0])
  if (G.page !== 'record') return
  await run(() => call('file.take', { paths: items.map((f) => f.path), record: G.id }))
}

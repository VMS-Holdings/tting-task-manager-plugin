// The frame: menu, project band, which page is open, and reading again when something changed.
const U = { page: 'check', active: true, tab: {}, to: null }
const NAV = ['check', 'spend', 'bulk', 'budget', 'fix', 'report', 'rules']

/** Draws a part of the frame again and leaves the focus where it was. */
function keepFocus(id, ...nodes) {
  const at = byId(id).contains(document.activeElement) ? document.activeElement.id : null
  put(id, ...nodes)
  if (at) byId(at)?.focus({ preventScroll: true })
}
function drawSide() {
  const n = S.project ? { check: S.counts?.need, fix: S.counts?.fix } : {}
  keepFocus('side', h('div', { class: 'mark' }, drawn(MARK), h('span', {}, t('name'))),
    NAV.map((k) => h('button', { class: 'nav', id: `nav-${k}`, type: 'button', disabled: !S.project, 'aria-current': U.page === k ? 'page' : null, onclick: () => go(k) },
      svg(k), h('span', {}, t(`nav.${k}`)), n[k] > 0 && h('span', { class: 'n num' }, bump(`nav.${k}`, n[k])))))
  const side = byId('side')
  side.setAttribute('aria-label', t('nav.label'))
  // On a narrow screen the menu is a row that can be wider than the window.
  const on = side.querySelector('[aria-current]')
  if (on && side.scrollWidth > side.clientWidth) side.scrollLeft = on.offsetLeft - (side.clientWidth - on.offsetWidth) / 2
}
function drawBand() {
  const p = S.project
  if (!p) return put('band')
  const d = p.due_days
  keepFocus('band', h('div', { class: 'band' }, h('span', { class: 'year num' }, String(p.year)),
    h('button', { class: 'which', id: 'projects', type: 'button', 'aria-haspopup': 'dialog', title: t('band.projects'), onclick: openProjects }, h('span', { class: 'one' }, p.name), svg('down', 14)),
    p.sample && pill(t('sample.tag'), 'brand'), h('span', { class: 'meta num' }, `${p.start} ~ ${p.end}`), h('span', { class: 'meta' }, t(p.taxed ? 'band.taxed' : 'band.exempt')),
    h('span', { class: 'due' }, t('band.due'), h('b', { class: 'num' + (d < 0 ? ' over' : ''), title: p.due_date }, d > 0 ? t('band.left', { n: d }) : d === 0 ? t('band.day') : t('band.past', { n: -d })))))
}
/** Opens a page. `U.arg` is what the page was asked to show, for its first drawing only. */
function go(page, arg = null) {
  U.page = page
  U.arg = arg
  byId('work').scrollTop = 0
  drawSide()
  const drawn = drawPage(true)
  call('view.keep', { view: { page } }).catch(() => {})
  return drawn
}
let painted = 0, onScreen = ''
/** The error that stands in place of the page. The same one is not drawn again at every try. */
let lost = null
function showLost(e, read) {
  const text = errorText(e)
  if (lost === text) return
  lost = text
  onScreen = ''
  const again = async () => {
    lost = null
    await read()
    if (lost && document.activeElement === document.body) byId('retry').focus({ preventScroll: true })
  }
  keepFocus('page', note('stop', text, 'bad', btn(t('ui.retry'), again, 'small', { id: 'retry' })))
}
async function drawPage(fresh = false) {
  const mine = ++painted
  const el = byId('page')
  if (!S.project) return begin(el), marked()
  const wait = fresh && setTimeout(() => { if (mine === painted) lost = null, el.replaceChildren(ghosts(4)) }, 300)
  try {
    const nodes = await PAGES[U.page].draw()
    if (mine === painted) settled(() => { if (mine === painted) paint(el, nodes), marked() })
  } catch (e) {
    if (mine === painted) owed = true, showLost(e, () => drawPage(true)), marked()
  } finally { clearTimeout(wait) }
}
function begin(el) {
  onScreen = U.page
  lost = null
  drawStart(el)
}
/** Puts new nodes in and leaves the focus and what is being typed where they were. */
function paint(el, nodes) {
  const at = document.activeElement
  const key = el.contains(at) && (at.id ? `#${CSS.escape(at.id)}` : at.dataset.f ? `[data-f="${CSS.escape(at.dataset.f)}"]` : at.dataset.id ? `[data-id="${CSS.escape(at.dataset.id)}"]` : null)
  const range = key && 'selectionStart' in at ? [at.selectionStart, at.selectionEnd] : null
  el.replaceChildren(...[nodes].flat(Infinity).filter((c) => c != null && c !== false))
  onScreen = U.page
  lost = null
  // Behind another window the focus is not ours to take.
  if (!key || !U.active) return
  const next = el.querySelector(key)
  next?.focus({ preventScroll: true })
  if (range?.[0] != null) try { next?.setSelectionRange(...range) } catch { /* not a text field */ }
}

// ---------- the place ----------
const TABS = { check: ['found', 'list'], budget: ['use', 'changes'], report: REPORTS }
const PLACE_AT = /^(?:project-(\d+)\/)?(\w+)(?:\/(?!expense-)(\w+))?(?:\/expense-(\d+)(?:\/(\w+))?)?$/
const pageOf = (at) => at.replace(/\/expense-.*/, '')
const openedExpense = () => openPanels.find((p) => p.expense?.())
/** `project-2/report/daily/expense-14/history`: the project, the page with its tab or the request it shows, and the expense that is open. */
function placeOf() {
  if (!S.project) return 'start'
  const { page } = U
  const inside = TABS[page] ? (TABS[page].includes(U.tab[page]) ? U.tab[page] : TABS[page][0]) : page === 'fix' && Fix.open ? Fix.shown : null
  const x = openedExpense()?.expense()
  return [`project-${S.project.id}`, page, inside, x && `expense-${x.id}`, x && x.tab !== 'body' && x.tab].filter(Boolean).join('/')
}
/** Over 0 while the app leads somewhere: what is passed on the way there is no place. */
let leading = 0
const marked = () => { if (!leading) markPlace(placeOf()) }
async function goTo(at) {
  const [, project, page, inside, expense, tab] = PLACE_AT.exec(at) ?? []
  const stays = painted > 0 && pageOf(at) === pageOf(placeOf())
  const open = stays ? openedExpense() : null
  const same = open?.expense().id === Number(expense)
  leading++
  try {
    // Windows close as with Esc. The one an expense was opened from stays.
    if (!(await closePanels(same ? open : openPanels[openPanels.indexOf(open) - 1]))) return
    if (same) return open.turn(tab)
    if (!stays) {
      U.page = NAV.includes(page) ? page : NAV[0]
      if (TABS[U.page]) U.tab[U.page] = inside
      if (U.page === 'fix') Object.assign(Fix, { expense: null, round: null, open: false })
      const arg = U.page === 'fix' && inside ? { id: Number(inside) } : null
      const other = S.projects.find((p) => p.id === Number(project) && p.id !== S.project?.id)
      if (!other) await go(U.page, arg)
      else {
        U.arg = arg
        byId('work').scrollTop = 0
        await run(() => call('project.open', { id: other.id }))
      }
    }
    if (expense && S.project) await openExpense(Number(expense), { tab })
  } finally {
    leading--
    marked()
  }
}
onPlace((at) => (S ? goTo(at).catch(sayError) : (U.to = at)))

// ---------- the state ----------
let turn = 0
/** The last reading failed or was overtaken, so what is on the screen may be old. */
let owed = false, failed = false
/** What was being written in a project that is gone goes with it: the next new one can get its number. */
function forgetGone() {
  const gone = (id) => !S.projects.some((p) => p.id === id)
  for (const at of [Rules, CK]) if (gone(at.project)) at.project = null
  for (const kept of [rulesKept, checkKept]) for (const id of kept.keys()) if (gone(id)) kept.delete(id)
}
async function load(fresh = false) {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) {
    if (mine !== turn) return
    owed = true
    byId('app').hidden = false
    return S ? sayError(e) : showLost(e, () => load(true))
  }
  if (mine !== turn) return
  owed = failed = false
  if (!S && NAV.includes(s.view?.page)) U.page = s.view.page
  if (S?.project?.id !== s.project?.id) fresh = true
  S = s
  forgetGone()
  for (const p of openPanels) if (p.home?.id === S.project?.id) p.home = S.project
  drawSide()
  drawBand()
  const to = U.to
  U.to = null
  await (to ? goTo(to) : drawPage(fresh))
  byId('app').hidden = false
  for (const p of openPanels) p.onload?.()
}
/** One change, then what is saved is read again. True when it worked. */
async function run(work) {
  let ok = true
  try { await work() } catch (e) { ok = false; sayError(e) }
  await load()
  return ok
}

// ---------- what the assistant changes shows up by itself ----------
/** The person's own request is on its way: its change is not one from outside. What the model is asked takes long and changes nothing here. */
const busyNow = () => leading > 0 || waiting.size > asking
/** Another project comes on the screen: what saves itself when it is left is saved in the project it was typed in. True when something was. */
async function leavePage() {
  const before = saves, at = document.activeElement
  if (Bulk.edit) bulkOpen(null)
  else if (isTypedIn(at) && byId('page').contains(at)) at.blur()
  if (saves === before) return false
  await saves
  return true
}
/** Reads the state and the page, and gives what draws them. What could not be read leaves what was seen, and is read again by `peek`. */
async function readOutside() {
  owed = true
  // An open window would take the focus from the window in front.
  if (busyNow() || (!U.active && openPanels.length)) return
  if (!S) return void load(true)
  const mine = ++turn, at = ++painted, was = S
  const late = () => mine !== turn || at !== painted || busyNow()
  let nodes
  try {
    const s = await call('state')
    if (late()) return
    if (s.project?.id !== was.project?.id && (await leavePage())) return readOutside()
    if (late()) return
    S = s
    nodes = S.project ? await PAGES[U.page].draw(true) : null
    if (late()) return
  } catch (e) {
    if (mine !== turn || at !== painted) return
    S = was
    const told = failed
    failed = true
    return () => { if (onScreen !== U.page) showLost(e, () => drawPage(true)); else if (!told) sayError(e) }
  }
  const draw = () => {
    if (late()) return
    owed = failed = false
    const moved = was.project?.id !== S.project?.id
    forgetGone()
    drawSide()
    drawBand()
    if (S.project) paint(byId('page'), nodes)
    else begin(byId('page'))
    if (moved && was.project && !S.projects.some((p) => p.id === was.project.id)) say(t('error.gone'), { error: true })
    marked()
    // Not inside the drawing: a window puts its own focus and texts back.
    queueMicrotask(() => { for (const p of [...openPanels]) moved && !p.follows && !p.dirty() ? p.close(true) : (p.onoutside ?? p.onload)?.() })
  }
  return U.active ? draw : draw()
}
let peeking = false
async function peek() {
  if (document.hidden || peeking || busyNow()) return
  peeking = true
  try {
    const r = owed || !S ? null : await call('rev')
    if (!r || r.rev !== S.rev || r.today !== S.today) await refresh()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
/** Files dropped on the app's window: they go to the box under the pointer, else to the only one there is. */
async function dropped(m) {
  try {
    const at = document.elementFromPoint(m.x ?? 0, m.y ?? 0)
    const boxes = [...document.querySelectorAll('.takes')]
    const box = boxes.find((b) => b.contains(at)) ?? boxes.at(-1)
    if (box) box.takeItems((await call('file.take', { items: m.items, ...box.takesFor })).files)
  } catch (e) { sayError(e) }
}
/** The language changed: everything is said again where the person is, and what they typed stays. */
async function retell() {
  Budget.std = null
  await load()
  for (const p of openPanels) p.redraw()
}
start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    S ? retell() : load(true)
  },
  reload: readOutside,
  route: placeFrom,
  files: dropped,
  active(m) { U.active = m.active !== false; peek() },
})

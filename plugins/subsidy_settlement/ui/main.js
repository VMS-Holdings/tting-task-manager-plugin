// The frame: menu, project band, which page is open, and reading again when something changed.
const U = { page: 'check', active: true, tab: {}, to: null }
const NAV = ['check', 'spend', 'bulk', 'budget', 'fix', 'report', 'rules']
let turn = 0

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
let painted = 0
async function drawPage(fresh = false) {
  const mine = ++painted
  const el = byId('page')
  if (!S.project) return drawStart(el), marked()
  const wait = fresh && setTimeout(() => mine === painted && el.replaceChildren(ghosts(4)), 300)
  try {
    const nodes = await PAGES[U.page].draw()
    if (mine === painted) settled(() => { if (mine === painted) paint(el, nodes), marked() })
  } catch (e) {
    if (mine === painted) el.replaceChildren(note('stop', errorText(e), 'bad', btn(t('ui.retry'), () => drawPage(true), 'small'))), marked()
  } finally { clearTimeout(wait) }
}
/** Puts new nodes in and leaves the focus and what is being typed where they were. */
function paint(el, nodes) {
  const at = document.activeElement
  const key = el.contains(at) && (at.id ? `#${CSS.escape(at.id)}` : at.dataset.f ? `[data-f="${CSS.escape(at.dataset.f)}"]` : at.dataset.id ? `[data-id="${CSS.escape(at.dataset.id)}"]` : null)
  const range = key && 'selectionStart' in at ? [at.selectionStart, at.selectionEnd] : null
  el.replaceChildren(...[nodes].flat(Infinity).filter((c) => c != null && c !== false))
  if (!key) return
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
onPlace((at) => (S ? goTo(at) : (U.to = at)))

async function load(fresh = false) {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) {
    byId('app').hidden = false
    return S ? sayError(e) : put('page', note('stop', errorText(e), 'bad', btn(t('ui.retry'), () => load(true), 'small')))
  }
  if (mine !== turn) return
  if (!S && NAV.includes(s.view?.page)) U.page = s.view.page
  if (S?.project?.id !== s.project?.id) fresh = true
  S = s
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
/** What the assistant changes shows up by itself. An open window is not drawn over: it is told with `onoutside`. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    if ((await call('rev')).rev !== S.rev) {
      await load()
      for (const p of openPanels) p.onoutside?.()
    }
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
function setTheme(m) {
  document.documentElement.dataset.theme = m.theme || 'light'
  if (!m.tokens_css) return
  const style = byId('tokens') || Object.assign(document.createElement('style'), { id: 'tokens' })
  style.textContent = m.tokens_css
  document.head.prepend(style)
}
/** Files dropped on the app's window: they go to the box under the pointer, else to the only one there is. */
async function dropped(m) {
  try {
    const at = document.elementFromPoint(m.x ?? 0, m.y ?? 0)
    const boxes = [...document.querySelectorAll('.takes')]
    const box = boxes.find((b) => b.contains(at)) ?? boxes.at(-1)
    if (box) box.takeItems((await call('file.take', { items: m.items })).files)
  } catch (e) { sayError(e) }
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
    U.active = m.active !== false
    load(true)
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'files') dropped(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
post({ kind: 'ready' })

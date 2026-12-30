// The frame: the scope, the tabs, and what is read again after a change.
let turn = 0, settled = 0
const DRAWN = {}

// ---------- the scope and the tabs ----------
function drawTop() {
  const p = projectOf(U.project), start = p?.start ?? 1
  const at = S.years.indexOf(S.year)
  const project = h('button', { class: 'pick', id: 'pick-project', type: 'button', 'aria-label': `${t('top.project')}: ${p?.name ?? t('top.all')}`, 'aria-haspopup': 'listbox', onclick: () => openPop(project, [S.projects.length !== 1 && { label: t('top.all'), value: 0, on: !p }, ...projectItems(U.project), { label: t('top.new_project'), value: 'new' }].filter(Boolean), (v) => v === 'new' ? openManage() : scope({ project: v }), { search: S.projects.length > 8 ? t('do.find') : null }) }, one(p?.name ?? t('top.all')), svg('down', 14))
  const year = h('button', { class: 'pick year', type: 'button', 'aria-label': `${t('top.year')}: ${yearName(S.year, start)}`, 'aria-haspopup': 'listbox', onclick: () => openPop(year, S.years.map((y) => ({ label: yearName(y, start), value: y, on: y === S.year })), (v) => scope({ year: v })) }, yearName(S.year, start))
  put('top', project, h('span', { class: 'sep' }),
    icoBtn('left', t('top.year_prev'), () => scope({ year: S.years[at - 1] }), { id: 'year-prev', disabled: at <= 0 }), year,
    icoBtn('right', t('top.year_next'), () => scope({ year: S.years[at + 1] }), { id: 'year-next', disabled: at < 0 || at >= S.years.length - 1 }),
    h('span', { class: 'gap' }),
    btn([svg('find'), h('span', {}, t('do.find'))], () => openFind(), 'quiet find', { id: 'open-find', 'aria-label': t('do.find') }),
    btn([svg('plus', 15), t('do.add')], () => openAdd({ kind: { orders: 'order', spends: 'spend', changes: 'change' }[U.tab] ?? 'auto', way: ['orders', 'spends'].includes(U.tab) ? 'write' : 'paste' }), 'act', { id: 'open-add' }),
    icoBtn('tune', t('do.manage'), () => openManage(), { id: 'open-manage' }))
}
function drawTabs() {
  const { wait, open } = S.counts
  put('tabs', Object.keys(SCREENS).map((name) => h('button', { class: 'tab', type: 'button', role: 'tab', id: `tab-${name}`, 'aria-selected': String(U.tab === name), onclick: () => go(name) }, t(`tab.${name}`),
    name === 'changes' && wait > 0 && h('span', { class: 'count wait', title: t('tab.waiting', { n: wait }) }, comma(wait)),
    name === 'orders' && open > 0 && h('span', { class: 'count', title: t('tab.open', { n: open }) }, comma(open)))))
}

// ---------- moving ----------
async function go(tab, extra = null) {
  if (tab !== U.tab && U.guard && !await U.guard()) return false
  if (tab !== U.tab) closeSide()
  U.tab = tab
  keep({ tab })
  await through(async () => { await refresh(); if (extra) await extra() })
  return true
}
async function scope(next) {
  if (U.guard && !await U.guard()) return false
  Object.assign(U, next)
  closeSide()
  await refresh()
  return true
}
/** What the screen remembers between visits. */
let keeping
function keep(ui) {
  Object.assign(S.ui, ui)
  clearTimeout(keeping)
  keeping = setTimeout(() => call('keep', { ui: S.ui }).catch(console.error), 150)
}

// ---------- the state ----------
async function refresh() {
  const mine = ++turn
  let data
  try {
    const s = await call('state', { project: U.project, year: U.year })
    if (mine !== turn) return
    if (!S) U.tab = leads ? U.tab : SCREENS[s.ui.tab] ? s.ui.tab : 'report'
    // What was kept a moment ago may not be in this answer yet.
    else s.ui = S.ui
    S = s
    U.project = s.project
    U.year = s.year
    data = s.projects.length ? await SCREENS[U.tab].load(s) : null
  } catch (e) {
    if (mine !== turn) return
    settled = mine
    queueMicrotask(tellPlace)
    byId('app').hidden = false
    if (S) { drawTop(); drawTabs() }
    if (DRAWN.tab === U.tab) return sayError(e)
    DRAWN.tab = null
    console.error(e)
    return put('main', h('div', { class: 'empty' }, svg('warn', 26), h('h2', {}, t('error.load')), h('p', { class: 'hint' }, t('error.load_body')), h('div', { class: 'row' }, btn(t('do.retry'), refresh, 'act', { id: 'retry' }))))
  }
  if (mine !== turn) return
  byId('app').hidden = false
  drawTop()
  drawTabs()
  DRAWN.data = data
  redraw()
  await drawSide()
  if (mine !== turn) return
  settled = mine
  tellPlace()
}
/** Draws the tab again from what was read last. The scroll, the focus and the caret stay where they are. */
function redraw() {
  const main = byId('main'), sheet = main.querySelector('.sheet'), same = DRAWN.tab === U.tab
  const at = same && sheet ? [sheet.scrollTop, sheet.scrollLeft] : null
  const held = same && main.contains(document.activeElement) ? document.activeElement : null
  const caret = held?.selectionStart != null ? [held.selectionStart, held.selectionEnd] : null
  put('main', S.projects.length ? SCREENS[U.tab].draw(DRAWN.data) : firstTime())
  DRAWN.tab = U.tab
  const now = main.querySelector('.sheet')
  if (at && now) [now.scrollTop, now.scrollLeft] = at
  const back = held && (held.id ? byId(held.id) : held.dataset.cell && main.querySelector(`[data-cell="${held.dataset.cell}"]`))
  // Behind another window the focus stays there: the person may be writing in it.
  if (back && U.active) { back.focus({ preventScroll: true }); if (caret && back.matches('input')) back.setSelectionRange(...caret) }
  if (S.projects.length) SCREENS[U.tab].after?.(DRAWN.data)
}

// ---------- the place in the app's history ----------
/** `3/orders/order-42`: the project (0 is all of them), the tab, and what is open at the side. The money coming in is `3/budget/in`. */
const placeOf = () => [S.project, U.tab, U.tab === 'budget' && B.side === 'in' && 'in', sideNow?.place].filter((x) => x != null && x !== false).join('/')
/** Moves still being made, and ways of the app gone one after the other. What is drawn on the way is no place. */
let leads = 0, way = Promise.resolve()
const tellPlace = () => { if (S && !leads && settled === turn) markPlace(placeOf()) }
async function through(work) {
  leads++
  try { return await work() } finally { leads--; tellPlace() }
}
async function goPlace(at) {
  const [project, name, ...rest] = at.split('/'), here = project !== '' && (!S || project === '0' || !!projectOf(Number(project)))
  const tab = here && SCREENS[name] ? name : 'report', [kind, id] = here ? rest.at(-1)?.split('-') ?? [] : []
  const to = { tab, project: here ? Number(project) : U.project }
  if (S && (tab !== U.tab || to.project !== S.project) && U.guard && !await U.guard()) return
  closeSide()
  Object.assign(U, to)
  if (S) keep({ tab })
  if (tab === 'budget') Object.assign(B, { side: rest[0] === 'in' ? 'in' : 'out', naming: null })
  // An order opens over the list it is in.
  if (kind === 'order') { const o = await call('order', { id: Number(id) }).catch(() => null); if (o) LIST.done = o.shown !== 'open' }
  await refresh()
  if (kind === 'change' && tab === 'changes') await openChange(Number(id))
  if (kind === 'order' && tab === 'orders') await openOrder(Number(id))
  if (kind === 'manage') await openManage()
  if (kind === 'cell' && tab === 'report') {
    // The first letter of a row says what the report was grouped by.
    const group = { a: 'account', p: 'project', f: 'fund' }[id?.[0]]
    if (group && group !== by()) { keep({ by: group }); await refresh() }
    const row = DRAWN.data?.all.rows.find((r) => r.key === id)
    if (row) await openRow(row)
  }
}
onPlace((at) => {
  leads++
  way = way.then(async () => {
    closePop()
    // An open window is left first, as with Esc. One with something typed asks, and may stay.
    for (let n = windows.length; n; n = windows.length) { await windows.at(-1).close(); if (windows.length >= n) return }
    if (!S || placeOf() !== at) await goPlace(at)
  }).catch(sayError).then(() => { leads--; tellPlace() })
})

// ---------- nothing yet ----------
const BOOK = '<svg width="118" height="84" viewBox="0 0 118 84" fill="none"><rect x="9" y="10" width="100" height="66" rx="7" fill="var(--panel)" stroke="var(--ring)" stroke-width="1.6"/><path d="M9 25h100" stroke="var(--line)" stroke-width="1.6"/><rect x="76" y="11" width="24" height="64" fill="var(--lift)"/><path d="M18 36h30M24 47h26M24 58h20" stroke="var(--ring)" stroke-width="3" stroke-linecap="round"/><path d="M58 36h11M58 47h11M58 58h11" stroke="var(--spent)" stroke-width="3" stroke-linecap="round"/><path d="M82 36h12M82 58h12" stroke="var(--left)" stroke-width="3.4" stroke-linecap="round"/><path d="M82 47h12" stroke="var(--short)" stroke-width="3.4" stroke-linecap="round"/></svg>'
function emptyBook(title, body, ...buttons) {
  const picture = h('div', { 'aria-hidden': 'true' })
  picture.innerHTML = BOOK
  return h('div', { class: 'empty' }, picture, h('h2', {}, title), h('p', { class: 'hint' }, body), h('div', { class: 'row' }, buttons))
}
const firstTime = () => emptyBook(t('first.title'), t('first.body'),
  btn(t('first.sample'), async (e) => {
    e.target.disabled = true
    try {
      const r = await call('sample.load')
      Object.assign(U, { project: r.project, year: r.year })
      await refresh()
      say(t('manage.loaded'))
    } catch (err) { e.target.disabled = false; sayError(err) }
  }, 'act', { id: 'load-sample' }),
  btn(t('first.paste'), () => openAdd({ kind: 'budget', way: 'paste' }), '', { id: 'first-paste' }),
  btn(t('first.make'), () => openManage(), '', { id: 'first-make' }))

// ---------- what the assistant changes shows up by itself ----------
let composing = false
addEventListener('compositionstart', () => { composing = true })
addEventListener('compositionend', () => { composing = false })
let peeking = false
/** Also while another window is in front: this one can still be seen behind it. */
async function peek() {
  if (!S || document.hidden || peeking || composing || popNow) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
addEventListener('keydown', (e) => { if (e.key === '/' && !windows.length && !/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName) && S) { e.preventDefault(); openFind() } })

// ---------- the app ----------
/** The language changed: the tab, the side and the windows say everything again, where the person is. What was typed stays. */
async function again() {
  closePop()
  await refresh()
  drawLater()
  for (const w of windows) w.again()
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
    U.active = m.active !== false
    placeFrom(m)
    // It comes again when the language changes: everything is drawn again, after the ways still being gone.
    if (S || !leads) way = way.then(again).catch(sayError)
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; if (!U.active) closePop(); peek() }
  if (m.kind === 'route') placeFrom(m)
})
post({ kind: 'ready' })

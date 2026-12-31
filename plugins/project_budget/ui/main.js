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
  await through(async () => { await readAgain(); if (extra) await extra() })
  return true
}
async function scope(next) {
  if (U.guard && !await U.guard()) return false
  Object.assign(U, next)
  closeSide()
  await readAgain()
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
/** Draws, and leaves the person where they are. Behind another window only the scroll is kept: the person may be writing in it. */
function drawn(draw) {
  if (U.active) return drawAround(draw)
  const at = [...document.querySelectorAll('.sheet, #side .body')].map((e) => [e.closest('#side') ? '#side .body' : '#main .sheet', e.scrollTop, e.scrollLeft])
  draw()
  for (const [where, top, left] of at) document.querySelector(where)?.scrollTo({ top, left, behavior: 'instant' })
}
/** The last reading failed, so what is on the screen may be old. */
let owed = false, readings = 0
/** Reads the state, the tab and the side, and gives what draws them. Null when a later reading has taken over. */
async function read(outside = false) {
  const mine = ++turn, was = S
  const late = () => mine !== turn
  readings++
  try {
    const s = await call('state', { project: U.project, year: U.year })
    if (late()) return null
    if (!was) U.tab = leads ? U.tab : SCREENS[s.ui.tab] ? s.ui.tab : 'report'
    // What was kept a moment ago may not be in this answer yet.
    else s.ui = was.ui
    S = s
    const data = s.projects.length ? await SCREENS[U.tab].load(s) : null
    if (late()) return null
    const side = await readSide(outside), left = await goneWindows()
    if (late()) return null
    owed = false
    return () => {
      if (late()) return
      U.project = s.project
      U.year = s.year
      Object.assign(DRAWN, { data, choice: choiceNow() })
      byId('app').hidden = false
      drawTop()
      drawTabs()
      redraw()
      side?.()
      for (const w of left) if (!w.dirty()) { w.close(true); if (outside) say(t('error.gone'), { error: true }) }
      settled = mine
      tellPlace()
    }
  } catch (e) {
    if (late()) return null
    S = was
    owed = true
    return () => { if (!late()) { settled = mine; unread(e) } }
  } finally { readings-- }
}
/** What the person has chosen on the tab, to go back to when the next choice cannot be read. */
const choiceNow = () => [[U, ['project', 'year']], ...SCREENS[U.tab].choice?.() ?? []].map(([of, keys]) => [of, Object.fromEntries(keys.map((k) => [k, of[k]]))])
/** What was seen stays, with a line that says so. A tab that shows nothing yet says it in its place. */
function unread(e) {
  const seen = S && DRAWN.tab === U.tab
  if (seen) for (const [of, was] of DRAWN.choice) Object.assign(of, was)
  queueMicrotask(tellPlace)
  byId('app').hidden = false
  if (S) { drawTop(); drawTabs() }
  if (seen) { redraw(); return sayError(e) }
  DRAWN.tab = null
  console.error(e)
  put('main', h('div', { class: 'empty' }, svg('warn', 26), h('h2', {}, t('error.load')), h('p', { class: 'hint' }, t('error.load_body')), h('div', { class: 'row' }, btn(t('do.retry'), readAgain, 'act', { id: 'retry' }))))
}
/** The windows about something that is not there any more. */
async function goneWindows() {
  const all = await Promise.all(windows.filter((w) => w.still).map(async (w) => await w.still().catch((e) => !isGone(e)) ? null : w))
  return all.filter(Boolean)
}
/** After something the person did. It is over when the screen shows it. */
async function readAgain() { (await read())?.() }
/** Draws the tab again from what was read last. */
function redraw() {
  drawn(() => { put('main', S.projects.length ? SCREENS[U.tab].draw(DRAWN.data) : firstTime()); DRAWN.tab = U.tab })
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
  await readAgain()
  if (kind === 'change' && tab === 'changes') await openChange(Number(id))
  if (kind === 'order' && tab === 'orders') await openOrder(Number(id))
  if (kind === 'manage') await openManage()
  if (kind === 'cell' && tab === 'report') {
    // The first letter of a row says what the report was grouped by.
    const group = { a: 'account', p: 'project', f: 'fund' }[id?.[0]]
    if (group && group !== by()) { keep({ by: group }); await readAgain() }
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
  btn(t('first.sample'), (e) => mineFirst(async () => {
    const pressed = e.target
    pressed.disabled = true
    try {
      const r = await call('sample.load')
      Object.assign(U, { project: r.project, year: r.year })
      await readAgain()
      say(t('manage.loaded'))
    } catch (err) { pressed.disabled = false; sayError(err) }
  }), 'act', { id: 'load-sample' }),
  btn(t('first.paste'), () => openAdd({ kind: 'budget', way: 'paste' }), '', { id: 'first-paste' }),
  btn(t('first.make'), () => openManage(), '', { id: 'first-make' }))

// ---------- what the assistant changes shows up by itself ----------
/** Not while the person's own change or a list is open: `peek` finds it a moment later. */
const busyNow = () => own > 0 || leads > 0 || readings > 0 || !!popNow
let peeking = false
/** Also while another window is in front: this one can still be seen behind it. */
async function peek() {
  if (document.hidden || peeking || busyNow() || !(S || owed)) return
  peeking = true
  try {
    const r = owed ? null : await call('rev')
    if (owed || r.rev !== S.rev || r.today !== S.today) await refresh()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
addEventListener('keydown', (e) => { if (e.key === '/' && !windows.length && !/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName) && S) { e.preventDefault(); openFind() } })

// ---------- the app ----------
/** The language changed: the tab, the side and the windows say everything again, where the person is. What was typed stays. */
async function retell() {
  closePop()
  await readAgain()
  drawLater()
  for (const w of windows) w.retell()
}
start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    // It comes again when the language changes: everything is drawn again, after the ways still being gone.
    if (S || !leads) way = way.then(retell).catch(sayError)
  },
  async reload() {
    if (busyNow()) return
    const draw = await read(true)
    // The common code would give the focus back, and take it from the window in front.
    if (draw && !U.active) return draw()
    return draw
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; if (!U.active) closePop(); peek() },
})

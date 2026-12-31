// The frame around every screen, drawing, and the app outside.
// ---------- the frame ----------
const TABS = ['status', 'jobs', 'vessels', 'fleet', 'reports']
function topbar() {
  const { tab, id } = U.at
  const v = tab === 'vessel' && vesselOf(id)
  return el('header', { id: 'top' },
    v ? el('button', { class: 'back', type: 'button', 'aria-label': t('nav.back'), onclick: () => go('vessels') }, svg('back', 20), t('nav.back')) : el('div', { class: 'brand' }, svg('wrench', 18), el('h1', {}, t('name'))),
    v && el('div', { class: 'which' }, shipPic(v, 24), select(v.id, S.vessels.map((x) => [x.id, vesselName(x)]), (x) => go('vessel', { id: Number(x), sub: U.at.sub }), { id: 'which-vessel', 'aria-label': t('nav.which') })),
    el('nav', { 'aria-label': t('name') }, TABS.map((k) => el('button', { type: 'button', id: `tab-${k}`, 'aria-current': k === tab || (k === 'vessels' && v) ? 'page' : null, onclick: () => go(k) }, t(`nav.${k}`)))),
    el('div', { class: 'tools' }, el('button', { class: 'log', type: 'button', id: 'open-log', title: t('log.title'), 'aria-label': t('log.title'), onclick: () => openWindow({ kind: 'log' }) }, svg('spark', 16), el('span', {}, t('log.title'))), icoBtn('gear', t('settings.title'), () => openWindow({ kind: 'settings' }), { id: 'open-settings', size: 18 })))
}
function subbar() {
  const { tab, sub } = U.at
  const subs = tab === 'status' ? SUBS.status : tab === 'vessel' ? SUBS.vessel : tab === 'reports' ? SUBS.reports : null
  return subs && el('div', { id: 'sub' }, tabs('subs', subs.map((k) => [k, t(`sub.${tab}_${k}`)]), sub, (k) => go(tab, { ...U.at, sub: k })), el('span', { class: 'gap' }), SIDE[tab]?.())
}

let drawing = false
let windowSeq = 0
function draw() {
  if (!S || drawing) return
  drawing = true
  requestAnimationFrame(() => {
    drawing = false
    drawn++
    const had = document.activeElement
    failed.clear()
    unread = false
    onDrop(null)
    const none = !S.vessels.length && !['fleet', 'reports'].includes(U.at.tab)
    kids(byId('app'), [
      topbar(),
      !none && subbar(),
      S.sample && el('div', { id: 'banner' }, el('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample', disabled: U.busy.has('sample') })),
      el('main', { id: 'view', 'data-at': U.at.tab, key: `${U.at.tab}-${U.at.sub}`, tabindex: '-1' }, none ? SCREENS.welcome() : SCREENS[U.at.tab](), U.panel && PANELS[U.panel.kind]?.(U.panel)),
    ].filter(Boolean))
    byId('app').inert = U.windows.length > 0
    if (U.reply && !U.reply.seen) { U.reply.seen = true; byId('app').querySelector('[autofocus]')?.focus() }
    kids(byId('windows'), U.windows.map((w, i) => { onDrop(null); return Object.assign(WINDOWS[w.kind](w), { inert: i < U.windows.length - 1, _key: w.key ??= ++windowSeq }) }))
    focusTop()
    // What was pressed may be gone: the keyboard goes on from the same window or screen.
    if (had !== document.body && !had?.isConnected) (byId('windows').lastElementChild?.querySelector('.dialog') ?? byId('view'))?.focus({ preventScroll: true })
    tellPlace()
  })
}
/** A window that has just come up, or whose fields have just been read, gets the focus in its first field. */
function focusTop() {
  const w = U.windows.at(-1), box = byId('windows').lastElementChild
  if (w?.look) {
    w.look = false
    const wrong = box.querySelector('.trouble, [aria-invalid="true"]')
    wrong?.scrollIntoView({ block: 'center' })
    wrong?.focus()
    if (wrong?.matches('input')) wrong.select()
  }
  if (!w || !box || w.focused) return
  const to = box.querySelector('[autofocus]') ?? box.querySelector('.body :is(input, textarea, select):not(:disabled)')
  if (to) w.focused = true
  if (to || !box.contains(document.activeElement)) (to ?? box.querySelector('.dialog')).focus()
}
SCREENS.welcome = () => el('div', { class: 'welcome' }, el('div', { class: 'fleet-art' }, ['container', 'tanker', 'bulk'].map((kind) => shipPic({ kind }, 72))), el('h2', {}, t('welcome.title')), el('p', {}, t('welcome.body')),
  el('div', { class: 'acts' }, btn([U.busy.has('sample') && spin(), t('welcome.sample')], loadSample, 'accent', { id: 'load-sample', disabled: U.busy.has('sample') }), btn(t('welcome.add'), () => openWindow({ kind: 'vessel' }), '', { id: 'add-first' }), btn(t('welcome.sheet'), () => openWindow({ kind: 'vessel', then: 'sheet' }), '', { id: 'sheet-first' })))
const loadSample = async () => { if (await commit('sample.load', {}, 'sample')) say(t('sample.added')) }
async function clearSample() {
  const told = await run(() => call('sample.preview'), 'sample')
  if (!told || !(await confirmAsk(t('sample.clear'), t('sample.clear_body', { n: told.vessels, added: told.added }), t('sample.clear'), true))) return
  if (await commit('sample.clear', {}, 'sample')) go('status')
}

// ---------- the place in the app's history ----------
const asideName = (p) => (p.kind === 'job' ? `job-${p.id}` : p.kind === 'part' ? `part-${p.show ?? 'part'}` : p.kind === 'month' ? `month-${p.vessel}-${p.month}` : p.kind)
const asideNames = (p) => (p ? [...asideNames(p.back), asideName(p)] : [])
/** The screen, what is chosen on it, and what is open at the side with what it was opened from. What a screen chooses by itself has no name. */
function placeOf() {
  const { tab, sub, id, state, part, meter } = U.at, on = []
  if (tab === 'vessel' && ['jobs', 'parts'].includes(sub)) on.push(state ?? 'overdue')
  if (tab === 'vessel' && sub === 'parts' && ask('parts.tree', { vessel: id })?.rows.some((r) => r.id === part)) on.push(part)
  if (tab === 'vessel' && sub === 'hours' && ask('hours.list', { vessel: id })?.rows.slice(1).some((r) => r.component === meter)) on.push(meter)
  if (tab === 'fleet' && sub === 'parts' && U.tree?.key === 'fleet' && part === U.tree.on && part !== U.opens) on.push(part)
  return [...(tab === 'vessel' ? ['vessels', id] : [tab]), ...(sub ? [sub] : []), ...on, ...asideNames(U.panel)].join('/')
}
/** What the AI answered, by place: going back shows it again and does not ask again. */
const answers = new Map()
/** Ways of the app still being gone, one after the other, and the place it opened with before the state is read. */
let leads = 0, way = Promise.resolve(), opened = null
/** A screen on the way, or one still waiting for what it shows, is no place yet. */
function tellPlace() {
  if (leads || unread) return
  const at = placeOf()
  if (['order', 'summary'].includes(U.panel?.kind)) answers.set(at, U.panel)
  markPlace(at)
}
const isThere = (method, id) => call(method, { id }).then(() => true, () => false)
/** Opens what `at` names, as far as it is still there. */
async function goPlace(at) {
  const names = at.split('/'), n = names.findIndex((x) => /^((job|part|month)-|(order|summary)$)/.test(x)), side = n < 0 ? names.length : n
  const [tab, a, b, c, d] = names.slice(0, side), ship = tab === 'vessels' && vesselOf(Number(a)), same = (x) => x && U.at
  U.stay = null
  if (ship) {
    const part = b === 'parts' && d && (await isThere('part.get', Number(d))) ? Number(d) : null, meter = Number(c) || undefined
    if (b === 'hours' && meter !== U.at.meter) U.reading = null
    go('vessel', { ...same(U.at.tab === 'vessel' && U.at.id === ship.id), id: ship.id, sub: SUBS.vessel.includes(b) ? b : 'jobs', ...(VESSEL_STATES.includes(c) && { state: c }), ...(b === 'parts' && { part }), ...(b === 'hours' && { meter }) })
    if (d && !part) return openAside(null)
  } else if (tab === 'vessels') { go('vessels'); return openAside(null) }
  else if (SUBS[tab]?.includes(a) && tab !== 'vessel') go(tab, { ...same(U.at.tab === tab), sub: a, ...(tab === 'fleet' && { part: Number(b) || U.at.part }), ...(tab === 'fleet' && a === 'parts' && !b && { part: null }) })
  else go('status', { sub: 'now' })
  let p = null
  for (let i = side; i < names.length; i++) {
    const [kind, x, y] = names[i].split('-'), was = answers.get(names.slice(0, i + 1).join('/'))
    if (was) p = was
    else if (kind === 'job' && (await isThere('job.get', Number(x)))) p = { kind, id: Number(x), back: p }
    else if (kind === 'part' && U.at.part && PART_SIDES.includes(x)) p = { kind, id: U.at.part, show: x }
    else if (kind === 'month' && vesselOf(Number(x)) && Number(y) >= 1 && Number(y) <= 12) p = { kind, vessel: Number(x), month: Number(y) }
    else break
  }
  openAside(p)
}
const openAside = (p) => { U.panel = p; draw() }
function lead(at) {
  leads++
  way = way.then(async () => {
    if (U.menu) shutMenu()
    // Windows close first, as with Esc. One with something typed in it asks, and may stay.
    for (let n = U.windows.length; n; n = U.windows.length) { await closeTop(); if (U.windows.length >= n) return }
    if (placeOf() !== at) await goPlace(at)
  }).catch(sayError).then(() => { leads--; draw() })
}
onPlace((at) => { if (S) lead(at); else opened = at })

// ---------- the state ----------
let turn = 0
/** Reads the state and answers with what draws it, or says that it could not be read. `outside`: not after a change of the person. */
async function readState(outside = true) {
  const mine = ++turn, late = () => mine !== turn || (outside && changing > 0)
  try {
    const s = await call('state'), gone = outside && S && s.rev !== S.rev ? await goneWindows() : []
    return () => { if (!late()) { show(s, outside); tellGone(gone) } }
  } catch (e) {
    return () => {
      if (late()) return
      if (S) return sayError(e)
      byId('app').replaceChildren(el('div', { class: 'welcome', role: 'alert' }, el('p', {}, errorText(e)), btn(t('error.retry'), load, 'accent', { id: 'retry' })))
    }
  }
}
const load = async () => (await readState(!changing))()
function show(s, outside) {
  if (!S && s.view?.at) Object.assign(U, { at: opened == null ? s.view.at : U.at, filters: s.view.filters ?? {} })
  if (!['status', 'jobs', 'vessels', 'vessel', 'fleet', 'reports'].includes(U.at.tab)) U.at = { tab: 'status' }
  if (U.at.tab === 'vessel' && !s.vessels.some((v) => v.id === U.at.id)) {
    Object.assign(U, { at: { tab: 'vessels' }, panel: null })
    if (S && outside) say(t('window.gone'), { error: true, ms: 6000 })
  }
  if (SUBS[U.at.tab] && !SUBS[U.at.tab].includes(U.at.sub)) U.at.sub = SUBS[U.at.tab][0]
  // A filter on something that was deleted would leave an empty list with nothing to see why.
  for (const f of [U.filters.jobs, U.filters.year].filter(Boolean)) {
    for (const [k, list] of [['vessel', s.vessels], ['rank', s.ranks], ['dept', s.depts]]) if (f[k] && !list.some((x) => String(x.id) === String(f[k]))) delete f[k]
    if (f.team && !s.teams.includes(f.team)) delete f.team
  }
  for (const [k, v] of kept) if (!v.asking && v.rev < s.rev - 1 && v.drawn !== drawn) kept.delete(k)
  if (S) forgetFolds(S, s)
  if (S?.sample && !s.sample) answers.clear()
  S = s
  if (opened != null) { lead(opened); opened = null }
  draw()
}
/** What the assistant changes, and midnight, show up by themselves. A window keeps what is written in it: saving finds what changed. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || changing || U.leaving) return
  peeking = true
  try { const r = await call('rev'); if (!changing && (r.rev !== S.rev || r.today !== S.today)) await load() } catch (e) { console.warn(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the keyboard ----------
const typing = (e) => e.isComposing || e.keyCode === 229
const FIELDS = 'input:not([type="checkbox"]):not([type="radio"]), textarea, select'
addEventListener('keydown', (e) => {
  if (typing(e) || e.defaultPrevented) return
  const top = byId('windows').lastElementChild
  if (e.key === 'Escape') {
    if (U.stay && !top) { U.stay = null; return draw() }
    return closeTop()
  }
  if (!top) return (e.key === 'ArrowDown' || e.key === 'ArrowUp') && stepJob(e)
  if (e.key === 'Enter' && (e.metaKey || e.ctrlKey ? e.target.matches(FIELDS) : e.target.matches('input:not([type="checkbox"]):not([type="search"])'))) {
    e.preventDefault()
    return top.querySelector('.dialog > footer .accent:not(:disabled)')?.click()
  }
  if (e.key !== 'Tab') return
  const stops = [...top.querySelectorAll('button, input, select, textarea, summary, [tabindex="0"]')].filter((x) => !x.disabled && x.tabIndex >= 0 && x.offsetParent)
  const end = e.shiftKey ? stops[0] : stops.at(-1)
  if (!stops.length || (document.activeElement !== end && top.contains(document.activeElement))) return
  e.preventDefault()
  ;(e.shiftKey ? stops.at(-1) : stops[0]).focus()
})
/** Up and down go to the next job of the table, and the open panel follows. */
function stepJob(e, way = e.key === 'ArrowDown' ? 1 : -1) {
  const open = U.panel?.kind === 'job', at = e.target.closest?.('tr[data-job]')
  if (e.target.matches?.(FIELDS) || e.target.closest?.('[role="tree"], [role="tablist"], .panel') || (!open && !at)) return
  const rows = [...document.querySelectorAll('tr[data-job]')]
  const next = rows[(open ? rows.findIndex((r) => Number(r.dataset.job) === U.panel.id) : rows.indexOf(at)) + way]
  if (!next) return
  e.preventDefault()
  next.querySelector('.name').focus({ preventScroll: true })
  next.scrollIntoView({ block: 'nearest' })
  if (open) openJob(Number(next.dataset.job))
}
addEventListener('pointerdown', (e) => { if (U.stay && !e.target.closest('.stay, .bubble')) { U.stay = null; draw() } })

// ---------- the app ----------
start({
  init(m) {
    U.active = m.active !== false
    draw()
    load()
    placeFrom(m)
  },
  // After a change of the person everything is read again anyway.
  reload: async () => (changing ? null : readState()),
  active(m) { U.active = m.active !== false; peek() },
  route: placeFrom,
  files: (m) => takeFiles(m.items ?? []),
})

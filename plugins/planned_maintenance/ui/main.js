// The frame around every screen, drawing, and the app outside.
// ---------- the frame ----------
const TABS = ['status', 'jobs', 'vessels', 'fleet', 'reports']
function topbar() {
  const { tab, id } = U.at
  const v = tab === 'vessel' && vesselOf(id)
  return h('header', { id: 'top' },
    v ? h('button', { class: 'back', type: 'button', 'aria-label': t('nav.back'), onclick: () => go('vessels') }, svg('back', 20), t('nav.back')) : h('div', { class: 'brand' }, svg('wrench', 18), h('h1', {}, t('name'))),
    v && h('div', { class: 'which' }, shipPic(v, 24), select(v.id, S.vessels.map((x) => [x.id, vesselName(x)]), (x) => go('vessel', { id: Number(x), sub: U.at.sub }), { id: 'which-vessel', 'aria-label': t('nav.which') })),
    h('nav', { 'aria-label': t('name') }, TABS.map((k) => h('button', { type: 'button', id: `tab-${k}`, 'aria-current': k === tab || (k === 'vessels' && v) ? 'page' : null, onclick: () => go(k) }, t(`nav.${k}`)))),
    h('div', { class: 'tools' }, h('button', { class: 'log', type: 'button', id: 'open-log', title: t('log.title'), 'aria-label': t('log.title'), onclick: () => openWindow({ kind: 'log' }) }, svg('spark', 16), h('span', {}, t('log.title'))), icoBtn('gear', t('settings.title'), () => openWindow({ kind: 'settings' }), { id: 'open-settings', size: 18 })))
}
function subbar() {
  const { tab, sub } = U.at
  const subs = tab === 'status' ? SUBS.status : tab === 'vessel' ? SUBS.vessel : tab === 'reports' ? SUBS.reports : null
  return subs && h('div', { id: 'sub' }, tabs('subs', subs.map((k) => [k, t(`sub.${tab}_${k}`)]), sub, (k) => go(tab, { ...U.at, sub: k })), h('span', { class: 'gap' }), SIDE[tab]?.())
}

let drawing = false
let windowSeq = 0
function draw() {
  if (!S || drawing) return
  drawing = true
  requestAnimationFrame(() => {
    drawing = false
    const had = document.activeElement
    failed.clear()
    onDrop(null)
    const none = !S.vessels.length && !['fleet', 'reports'].includes(U.at.tab)
    kids(byId('app'), [
      topbar(),
      !none && subbar(),
      S.sample && h('div', { id: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample', disabled: U.busy.has('sample') })),
      h('main', { id: 'view', 'data-at': U.at.tab, key: `${U.at.tab}-${U.at.sub}`, tabindex: '-1' }, none ? SCREENS.welcome() : SCREENS[U.at.tab](), U.panel && PANELS[U.panel.kind]?.(U.panel)),
    ].filter(Boolean))
    byId('app').inert = U.windows.length > 0
    if (U.reply && !U.reply.seen) { U.reply.seen = true; byId('app').querySelector('[autofocus]')?.focus() }
    kids(byId('windows'), U.windows.map((w, i) => { onDrop(null); return Object.assign(WINDOWS[w.kind](w), { inert: i < U.windows.length - 1, _key: w.key ??= ++windowSeq }) }))
    focusTop()
    // What was pressed may be gone: the keyboard goes on from the same window or screen.
    if (had !== document.body && !had?.isConnected) (byId('windows').lastElementChild?.querySelector('.dialog') ?? byId('view'))?.focus({ preventScroll: true })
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
SCREENS.welcome = () => h('div', { class: 'welcome' }, h('div', { class: 'fleet-art' }, ['container', 'tanker', 'bulk'].map((kind) => shipPic({ kind }, 72))), h('h2', {}, t('welcome.title')), h('p', {}, t('welcome.body')),
  h('div', { class: 'acts' }, btn([U.busy.has('sample') && spin(), t('welcome.sample')], loadSample, 'accent', { id: 'load-sample', disabled: U.busy.has('sample') }), btn(t('welcome.add'), () => openWindow({ kind: 'vessel' }), '', { id: 'add-first' }), btn(t('welcome.sheet'), () => openWindow({ kind: 'vessel', then: 'sheet' }), '', { id: 'sheet-first' })))
const loadSample = async () => { if (await commit('sample.load', {}, 'sample')) say(t('sample.added')) }
async function clearSample() {
  const told = await run(() => call('sample.preview'), 'sample')
  if (!told || !(await confirmAsk(t('sample.clear'), t('sample.clear_body', { n: told.vessels, added: told.added }), t('sample.clear'), true))) return
  if (await commit('sample.clear', {}, 'sample')) go('status')
}

// ---------- the state ----------
let turn = 0
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) {
    if (S) return sayError(e)
    byId('app').replaceChildren(h('div', { class: 'welcome' }, h('p', {}, errorText(e)), btn(t('error.retry'), load, 'accent')))
    return
  }
  if (mine !== turn) return
  if (!S && s.view?.at) Object.assign(U, { at: s.view.at, filters: s.view.filters ?? {} })
  if (!['status', 'jobs', 'vessels', 'vessel', 'fleet', 'reports'].includes(U.at.tab)) U.at = { tab: 'status' }
  if (U.at.tab === 'vessel' && !s.vessels.some((v) => v.id === U.at.id)) U.at = { tab: 'vessels' }
  if (SUBS[U.at.tab] && !SUBS[U.at.tab].includes(U.at.sub)) U.at.sub = SUBS[U.at.tab][0]
  // A filter on something that was deleted would leave an empty list with nothing to see why.
  for (const f of [U.filters.jobs, U.filters.year].filter(Boolean)) {
    for (const [k, list] of [['vessel', s.vessels], ['rank', s.ranks], ['dept', s.depts]]) if (f[k] && !list.some((x) => String(x.id) === String(f[k]))) delete f[k]
    if (f.team && !s.teams.includes(f.team)) delete f.team
  }
  for (const [k, v] of kept) if (!v.asking && v.rev < s.rev - 1) kept.delete(k)
  if (S) forgetFolds(S, s)
  S = s
  draw()
}
/** What the assistant changes, and midnight, show up by themselves. A window keeps what is written in it: saving finds what changed. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.leaving) return
  peeking = true
  try { const r = await call('rev'); if (r.rev !== S.rev || r.today !== S.today) await load() } catch (e) { console.warn(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the keyboard ----------
const typing = (e) => e.isComposing || e.keyCode === 229
const TYPED = 'input:not([type="checkbox"]):not([type="radio"]), textarea, select'
addEventListener('keydown', (e) => {
  if (typing(e) || e.defaultPrevented) return
  const top = byId('windows').lastElementChild
  if (e.key === 'Escape') {
    if (U.stay && !top) { U.stay = null; return draw() }
    return closeTop()
  }
  if (!top) return (e.key === 'ArrowDown' || e.key === 'ArrowUp') && stepJob(e)
  if (e.key === 'Enter' && (e.metaKey || e.ctrlKey ? e.target.matches(TYPED) : e.target.matches('input:not([type="checkbox"]):not([type="search"])'))) {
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
  if (e.target.matches?.(TYPED) || e.target.closest?.('[role="tree"], [role="tablist"], .panel') || (!open && !at)) return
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
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  if (m.kind === 'files') takeFiles(m.items ?? [])
})
post({ kind: 'ready' })

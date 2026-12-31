// The frame: which project and which tab, the first screen, and the talk with the app. `S` is what is saved, `U` what only the screen knows.
let S = null
const TABS = ['bank', 'review', 'report', 'project']
const U = { project: null, tab: null, open: null, active: true, scrollTo: null }
let turn = 0
const P = () => S?.project

// ---------- reading ----------
async function read() {
  const mine = ++turn
  const s = await call('state', { project: U.project ?? undefined })
  if (mine !== turn) return null
  const was = S
  S = s
  U.project = s.project?.id ?? null
  if (s.project) {
    if (!TABS.includes(U.tab)) U.tab = TABS.includes(s.project.tab) ? s.project.tab : 'bank'
    try { await SCREENS[U.tab].load() } catch (e) { S = was; throw e }
    if (mine !== turn) return null
  }
  return draw
}
/** After a change made here. */
async function reloadAll() {
  try { const show = await read(); if (show) drawAround(show); for (const d of [...DIALOGS]) d.changed?.() } catch (e) { sayError(e) }
}
async function first() {
  try { (await read())?.() } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    put('app', h('div', { class: 'start' }, h('p', {}, errorText(e)), btn(t('act.retry'), first)))
  }
}

// ---------- moving ----------
async function moveTo(tab, more = {}) {
  U.tab = tab
  U.open = more.open ?? null
  if (more.to) SCREENS[tab].go?.(more.to)
  U.scrollTo = more.to?.section ?? null
  if (U.project) call('open', { project: U.project, tab }).catch(() => {})
  await reloadAll()
}
/** To where a check of `checks` can be put right. */
const goTo = (to) => moveTo(to.tab, { to })
async function pickProject(id) {
  U.project = id
  U.tab = null
  U.open = null
  SCREENS.bank.reset?.()
  await reloadAll()
  if (P()) call('open', { project: id, tab: U.tab }).catch(() => {})
}
const loadSample = async () => { const r = await change('sample.load', {}); if (r) { await pickProject(r.project); await moveTo('review') } }
const clearSample = async () => {
  if (!await confirmAsk(t('project.sample_ask'), t('project.sample_body'), t('top.sample_clear'), true)) return
  U.project = null
  U.tab = null
  await change('sample.clear', {})
}

// ---------- drawing ----------
const projectSub = (p) => [p.region, p.year && String(p.year), p.sample && t('top.sample')].filter(Boolean).join(' · ')
function pickMenu(e) {
  menu(e.currentTarget, [
    ...S.projects.map((p) => ({ text: p.name, sub: projectSub(p), current: p.id === U.project, on: () => pickProject(p.id) })),
    null,
    { text: t('top.new'), id: 'new-project', on: () => newProject() },
    !S.projects.some((p) => p.sample) && { text: t('start.sample'), id: 'load-sample', on: loadSample },
  ].filter((x) => x !== false))
}
function head() {
  const p = P(), n = S.checks.length
  return [
    h('div', { class: 'top' },
      h('button', { class: 'pick', id: 'pick', type: 'button', 'aria-haspopup': 'menu', title: t('top.pick'), onclick: pickMenu }, book(26), h('b', {}, p.name), h('span', { class: 'sub' }, projectSub(p)), svg('down', 14)),
      h('span', { class: 'gap' }),
      h('button', { class: 'checks' + (n ? '' : ' done'), id: 'checks', type: 'button', onclick: () => moveTo('review', { to: { section: 'checks' } }) }, n ? t('top.checks', { n }) : [svg('check', 14), t('top.all_good')])),
    h('div', { class: 'tabrow' }, h('nav', { class: 'tabs', role: 'tablist', 'aria-label': t('tab.label') }, TABS.map((x) => h('button', { class: 'tab', id: `tab-${x}`, type: 'button', role: 'tab', 'aria-selected': x === U.tab, onclick: () => moveTo(x) }, t(`tab.${x}`)))),
      p.sample && btn(t('top.sample_clear'), clearSample, 'small quiet', { id: 'clear-sample', title: t('top.sample_on') })),
    p.national === 'yes' && h('div', { class: 'band' }, svg('warn'), h('span', {}, t('band.national'))),
    p.contract === 'consign' && h('div', { class: 'band' }, svg('warn'), h('span', {}, t('band.consign'))),
  ]
}
const startScreen = () => h('div', { class: 'start' }, book(84), h('h1', {}, t('start.title')), h('p', {}, t('start.lead')),
  h('div', { class: 'go' }, btn(t('start.new'), () => newProject(), 'main big', { id: 'new-project' }), btn(t('start.sample'), loadSample, 'big', { id: 'load-sample' }), btn(t('start.grant'), () => openGrant(), 'quiet big', { id: 'start-grant' })),
  h('p', { class: 'sub' }, t('start.note')))
function draw() {
  put('app', P() ? [head(), SCREENS[U.tab].draw()] : startScreen())
  byId('app').hidden = false
  markPlace(P() ? U.tab === 'bank' && U.open ? `bank/${U.open}` : U.tab : 'start')
  // Later: drawAround puts the old scroll back right after this.
  if (U.scrollTo) { const id = `sec-${U.scrollTo}`; U.scrollTo = null; setTimeout(() => byId(id)?.scrollIntoView({ block: 'start' })) }
}

// ---------- the app ----------
onPlace((at) => {
  const [tab, key] = at.split('/')
  if (!TABS.includes(tab)) { U.tab = null; U.open = null } else { U.tab = tab; U.open = tab === 'bank' ? key ?? null : null }
  if (S) reloadAll()
})
/** An assistant outside the app has nobody to say that it changed something, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || changing) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing) return
  if (DIALOGS.length) DIALOGS.at(-1).close()
  else if (P()) SCREENS[U.tab].escape?.()
})
/** A file dropped from the desktop goes to the window that is open, else into the bank. */
function dropped(items) {
  const files = items.map(({ name, path }) => ({ name, path }))
  if (!files.length) return
  if (DIALOGS.length) DIALOGS.at(-1).files?.(files)
  else if (P()) openImport(files[0])
  else openGrant(files[0])
}
start({
  init(m) { U.active = m.active !== false; placeFrom(m); first() },
  route: placeFrom,
  reload: read,
  files: (m) => dropped(m.items ?? []),
  active(m) { U.active = m.active !== false; peek() },
})

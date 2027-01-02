// The frame: what is saved (`S`), what only the screen knows (`U`), the head with tabs and filters, and the messages of the app.
let S = null
const U = {
  tab: 'board', fresh: false, task: null, naming: null, dialog: null, adding: null, stage: null,
  find: '', byPerson: '', byLabel: '', byDue: '', size: 'week', group: 'person', loose: {},
  form: null, typed: false, moreForm: false, checks: {}, say: '',
  fix: null, fixSay: '', moves: false, active: true,
}
const TABS = ['board', 'timeline', 'status']
const inFresh = () => U.fresh || !S.project

// ---------- changing ----------
/**
 * One change, then what is saved is read again. `work` goes in line as a whole: when its turn comes, `S` may hold another project, so what
 * it sends is taken before. `done` is what to say, or makes it from the answer.
 */
async function run(work, done = null) {
  let r
  try { r = await inLine(work) } catch (e) {
    sayError(e)
    await load()
    return null
  }
  await load()
  const text = typeof done === 'function' ? done(r) : done
  if (text || r?.notes?.length) tell(text, r)
  return r ?? {}
}
function tell(text, r) {
  const undo = r?.undo != null && [t('common.undo'), () => run(() => call('undo', { id: r.undo }), t('undone'))]
  say([text, ...(r?.notes ?? [])].filter(Boolean).join(' · '), { act: undo || null, ms: undo ? 8000 : 4000 })
}

// ---------- the top ----------
painters.banner = () => {
  const on = !inFresh() && S.project.sample
  byId('banner').hidden = !on
  put('banner', on && [h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'sample-clear' })])
}
painters.head = () => {
  const p = S.project, fresh = inFresh()
  byId('head').hidden = !S.projects.length
  if (!S.projects.length) return put('head')
  const plan = jobOf('plan') ?? jobOf('revise')
  put('head',
    h('div', { class: 'headrow' },
      select(fresh ? 'new' : p.id, [...S.projects.map((x) => [x.id, x.name]), ['new', t('head.new_project')]], pickProject, { id: 'project', class: 'big', 'aria-label': t('head.project') }),
      !fresh && [
        menuBtn('more', t('head.project_menu'), projectItems, { id: 'project-menu' }),
        p.due && h('span', { class: 'hint due' }, t('head.due', { day: dayText(p.due) }))],
      !fresh && (S.draft || plan) && btn([plan?.state === 'running' ? spin() : svg('ai', 14), t('draft.title')], openFresh, 'small', { id: 'draft-open' }),
      h('span', { class: 'gap' }),
      fresh && p && btn([svg('back', 14), t('plan.back')], () => { U.fresh = false; paintAll() }, 'small', { id: 'plan-back' }),
      !fresh && [
        btn([svg('plus', 15), t('head.add_task')], () => openDialog('add'), 'accent small', { id: 'add-task' }),
        menuBtn('settings', t('common.menu'), () => [
          { do: 'rest', text: t('head.settings'), icon: 'calendar', go: () => openDialog('rest') },
          { do: 'archive', text: t('head.archive'), icon: 'archive', go: () => openDialog('archive') }], { id: 'more-menu' })]),
    !fresh && h('div', { class: 'headrow low' }, tabList(), h('span', { class: 'gap' }), U.tab !== 'status' && filters(p)))
}
const projectItems = () => [
  { do: 'edit', text: t('head.edit_project'), icon: 'pen', go: () => openDialog('edit') },
  { do: 'people', text: t('head.people'), icon: 'users', go: () => openDialog('people') },
  { do: 'new', text: t('head.new_project'), icon: 'plus', go: openFresh },
  { line: true },
  { do: 'delete', text: t('head.delete_project'), icon: 'trash', danger: true, go: deleteProject }]
const tabList = () => h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('name'), onkeydown: (e) => {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
  if (!step) return
  e.preventDefault()
  const k = TABS[(TABS.indexOf(U.tab) + step + TABS.length) % TABS.length]
  showTab(k)
  whenDrawn(() => byId('tab-' + k)?.focus())
} }, TABS.map((k) => h('button', { type: 'button', class: 'tab', role: 'tab', id: 'tab-' + k, 'aria-selected': String(U.tab === k), 'aria-controls': 'view', tabindex: U.tab === k ? '0' : '-1', onclick: () => showTab(k) },
  t('tab.' + k), k === 'status' && jobOf('fix')?.state === 'running' && spin())))
function filters(p) {
  const pick = (key) => (v) => { U[key] = v; paint('view') }
  return h('div', { class: 'filters', role: 'search' },
    h('input', { type: 'search', id: 'find', autocomplete: 'off', placeholder: t('filter.find'), 'aria-label': t('filter.find'), value: U.find, oninput: (e) => { U.find = e.target.value; paint('view') } }),
    select(U.byPerson, [['', t('filter.all_people')], ...p.people.map((x) => [x.id, x.name]), ['none', t('common.nobody')]], pick('byPerson'), { id: 'by-person', 'aria-label': t('filter.person') }),
    select(U.byLabel, [['', t('filter.all_labels')], ...p.labels.map((x) => [x.id, x.name]), ['none', t('common.no_label')]], pick('byLabel'), { id: 'by-label', 'aria-label': t('filter.label') }),
    select(U.byDue, [['', t('filter.all_due')], ['late', t('filter.late')], ['week', t('filter.week')], ['none', t('filter.no_date')]], pick('byDue'), { id: 'by-due', 'aria-label': t('filter.due') }),
    icoBtn('x', t('filter.clear'), clearFilters, { id: 'filter-clear', hidden: !filtering() }))
}
painters.band = () => {
  const p = S.project, b = !inFresh() && p.band
  byId('band').hidden = !b
  if (!b) return put('band')
  const text = b.finish && b.gap > 0 ? t('band.finish', { day: dayText(b.finish) }) + ' ' + gapText(b.gap) : t('band.late_tasks', { n: b.late })
  put('band', svg('alert', 15), h('span', { class: 'words' }, text), sentLine('fix.sent'), btn(t('fix.title'), fixFromBand, 'small', { id: 'band-fix' }),
    icoBtn('x', t('band.hide'), () => run(() => call('band.hide', { project: p.id })), { id: 'band-hide' }))
}

function showTab(k) {
  if (U.tab === k && !U.fresh) return
  U.tab = k
  U.fresh = false
  inLine(() => call('look', { tab: k })).catch(console.error)
  paint('banner', 'head', 'band', 'view')
  byId('app').scrollTop = 0
}
function pickProject(v) {
  if (v === 'new') return openFresh()
  U.fresh = false
  const p = find(S.projects, v)
  if (same(p.id, S.project?.id)) return paintAll()
  return run(() => call('look', { project: p.id }))
}
function openFresh() {
  U.fresh = true
  U.task = null
  paintAll()
  byId('app').scrollTop = 0
  whenDrawn(() => (byId('goal') ?? byId('draft-name'))?.focus({ preventScroll: true }))
}
async function deleteProject() {
  const p = S.project, n = p.status.total + p.archived.length
  if (!await confirmAsk(t('project.delete_ask', { name: p.name }), t('project.delete_body', { n }), t('common.delete'), true)) return
  await run(() => call('project.delete', { id: p.id }), t('project.deleted'))
}
async function clearSample() {
  const body = [S.touched > 0 && t('sample.clear_touched', { n: S.touched }), t('sample.clear_body')].filter(Boolean).join(' ')
  if (!await confirmAsk(t('sample.clear_ask'), body, t('sample.clear'), true)) return
  U.fresh = false
  await run(() => call('sample.clear'), t('sample.cleared'))
}

// ---------- the middle ----------
const VIEWS = { first: () => drawFirst(), board: () => drawBoard(), timeline: () => drawTimeline(), status: () => drawStatus() }
painters.view = () => {
  const name = inFresh() ? 'first' : U.tab, root = byId('view')
  root.className = 'in-' + name
  if (name === 'first') { root.removeAttribute('role'); root.removeAttribute('aria-labelledby') } else { root.setAttribute('role', 'tabpanel'); root.setAttribute('aria-labelledby', 'tab-' + name) }
  const clear = byId('filter-clear')
  if (clear) clear.hidden = !filtering()
  VIEWS[name]()
  tellPlace()
}
const paintAll = () => paint('task', 'banner', 'head', 'band', 'view', 'shade')

// ---------- the place in the app's history ----------
/** `new`, `3/board`, `3/board/stage-7` when another stage than the first was picked, and `3/timeline/task-42`. */
function placeOf() {
  if (inFresh()) return 'new'
  const stage = U.tab === 'board' && stageOf(U.stage)
  return [S.project.id, U.tab, stage && !same(stage.id, firstStage().id) && `stage-${stage.id}`, U.task != null && `task-${U.task}`].filter(Boolean).join('/')
}
function readPlace(at) {
  const [project, tab, ...rest] = at.split('/'), of = (k) => rest.find((x) => x.startsWith(k + '-'))?.slice(k.length + 1) ?? null
  return { fresh: at === 'new', project: Number(project) || null, tab: TABS.includes(tab) ? tab : 'board', stage: of('stage'), task: of('task') }
}
/** Ways of the app still being gone, one after the other, and the place the next reading opens. A screen on the way is no place. */
let leads = 0, way = Promise.resolve(), opened = null
const tellPlace = () => { if (!leads) markPlace(placeOf()) }
onPlace((at) => {
  if (!S) { opened = readPlace(at); return }
  leads++
  way = way.then(async () => {
    closeMenu(false)
    // An open window is left first, as with Esc. One with something typed asks, and may stay.
    await closeDialog()
    if (U.dialog || placeOf() === at) return
    // A box of the task is kept when it is left.
    document.activeElement?.leave?.()
    const screen = () => [inFresh(), S.project?.id, U.tab].join(), was = screen()
    opened = readPlace(at)
    await load()
    opened = null
    if (screen() !== was) byId('app').scrollTop = 0
  }).catch(sayError).then(() => { leads--; tellPlace() })
})

// ---------- the state ----------
let turn = 0, reading = null
/** Whoever asks while a newer reading is on its way waits for that one. */
function load() {
  const mine = ++turn
  return reading = (async () => {
    let s
    // A project that is gone is not looked at: the one before stays.
    if (opened?.project) await inLine(() => call('look', { project: opened.project, tab: opened.tab })).catch(() => {})
    try { s = await inLine(() => call('state')) } catch (e) {
      if (mine !== turn) return reading
      return S ? sayError(e) : failed(e)
    }
    if (mine !== turn) return reading
    take(s)
  })()
}
function take(s) {
  const old = S
  // What is being kept right now is newer than what was read.
  if (draftBusy && old?.draft && s.draft) s.draft = old.draft
  S = s
  if (String(old?.project?.id) !== String(s.project?.id)) {
    U.tab = TABS.includes(s.tab) ? s.tab : 'board'
    Object.assign(U, { task: null, naming: null, adding: null, stage: null, find: '', byPerson: '', byLabel: '', byDue: '', fix: null, fixSay: '', loose: {} })
    if (U.dialog && U.dialog.kind !== 'rest') U.dialog = null
  }
  if (opened) {
    const { fresh, project, tab, stage, task } = opened, here = same(project, s.project?.id)
    Object.assign(U, { fresh, task: here ? taskOf(task)?.id ?? null : null, naming: null })
    if (!fresh) U.tab = here ? tab : 'board'
    if (!fresh && U.tab === 'board') U.stage = here ? stage : null
    opened = null
  }
  // What was asked for is done: the draft is another one now.
  if (old?.job?.kind === 'revise' && !s.job && s.draft && JSON.stringify(old.draft) !== JSON.stringify(s.draft)) U.say = ''
  if (U.byPerson && U.byPerson !== 'none' && !personOf(U.byPerson)) U.byPerson = ''
  if (U.byLabel && U.byLabel !== 'none' && !labelOf(U.byLabel)) U.byLabel = ''
  if (U.task != null && !taskOf(U.task)) U.task = null
  // The assistant can start the draft, or delete the stage that a window or the box for a new task is about.
  if (old?.draft && !s.draft) {
    Object.assign(U, { checks: {}, say: '' })
    const now = s.project?.id
    if (now != null && !same(old.project?.id, now)) old.projects.some((p) => same(p.id, now)) ? U.fresh = false : begun()
  }
  const d = U.dialog, about = d?.stage ?? d?.after, gone = !!about && !stageOf(about.id)
  if (d?.stage && !gone) d.stage = stageOf(d.stage.id)
  if (d?.kind === 'stage-delete' && !gone && !stageOf(d.v.to)) d.v.to = s.project.stages.find((x) => x.id !== d.stage.id).id
  if (U.adding && !stageOf(U.adding.stage)) U.adding.stage = firstStage().id
  if (!U.form || !U.typed) U.form = formOf(s.form)
  byId('failed')?.remove()
  byId('app').hidden = false
  paintAll()
  whenDrawn(() => { if (menuFrom && !document.querySelector(menuFrom)) closeMenu(false) })
  if (gone) whenDrawn(() => closeDialog(false))
  if (old && !old.draft && s.draft && inFresh()) whenDrawn(() => { byId('app').scrollTop = 0; byId('draft-title')?.focus({ preventScroll: true }) })
}
function failed(e) {
  byId('failed')?.remove()
  document.body.append(h('div', { id: 'failed' }, h('p', {}, failText(e)), btn(t('error.retry'), load, 'accent')))
}
/** What the assistant changes, what the AI finished and a new day show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || holding) return
  peeking = true
  try {
    const r = await inLine(() => call('rev'))
    if (r.rev !== S.rev || r.today !== S.today) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || midLetter(e) || !S) return
  if (!byId('menu').hidden) return closeMenu()
  if (U.dialog) return closeDialog()
  if (U.task != null) closeTask()
})
let sizeTimer
addEventListener('resize', () => { clearTimeout(sizeTimer); sizeTimer = setTimeout(() => S && paint('view'), 100) })
narrow.addEventListener('change', () => S && paintAll())
start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    // It comes again when the language changes: everything is drawn again, after the ways still being gone.
    if (S) way = way.then(() => { closeMenu(false); return load() }).catch(sayError)
    else load()
  },
  // It draws by itself: what is typed, held or dragged stays (`paint`).
  reload: load,
  active(m) { U.active = m.active !== false; peek() },
  route: placeFrom,
})

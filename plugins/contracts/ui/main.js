// The frame: the menu at the side, which screen is open, and reading again when something changed.
//
// SCREENS.x = {
//   nav: 'list',               the menu line that is lit
//   full: true,                without the side menu
//   load: async (args) => data,
//   draw: (data, args) => nodes      what goes into .page: usually topBar(…) and a .body
//   shown: (page, data, args) => {}  after it is on the page
//   leave: async () => true          may the person go? asked before another screen opens
//   ask: (data, args) => scope   a full screen that has the question button too
//   quiet: () => false               true keeps the screen as it is when something else changed the data
//   save: async () => {}             writes down what waits, before everything is drawn in another language
// }
let R = { name: 'home', args: {} }
const past = []
let active = true
let turn = 0
/** The menu as pictures only: what the person chose, else when the window is narrow. */
let thinned = null
const thin = () => thinned ?? innerWidth < 860
let wasThin = thin()
addEventListener('resize', () => { if (thin() !== wasThin && S) reread() })

/** Opens a screen: go('detail', { id: 3 }). `swap` leaves the old one out of the way back. */
async function go(name, args = {}, { swap = false } = {}) {
  if (SCREENS[R.name]?.leave && !(await SCREENS[R.name].leave())) return false
  if (!swap) { past.push({ ...R, scroll: scrolls() }); past.splice(0, past.length - 50) }
  R = { name, args }
  closePop(false)
  await render()
  return true
}
/** One step back, or to `other` when there is none. */
async function back(other = 'home', args = {}) {
  if (SCREENS[R.name]?.leave && !(await SCREENS[R.name].leave())) return
  const to = past.pop()
  R = to ? { name: to.name, args: to.args } : { name: other, args }
  closePop(false)
  await render()
  if (to?.scroll) putScrolls(to.scroll)
}
const SCROLLS = '.menu, .page .body, .page .desk, .page .fields, .page .gridbox, .page .asks'
const scrolls = () => [...document.querySelectorAll(SCROLLS)].map((e) => [e.scrollTop, e.scrollLeft])
const putScrolls = (all) => document.querySelectorAll(SCROLLS).forEach((e, i) => { if (all[i]) { e.style.scrollBehavior = 'auto'; [e.scrollTop, e.scrollLeft] = all[i]; e.style.scrollBehavior = '' } })

/** Reads the state and the open screen. `again`: the same screen, so its places stay. */
async function render(again = false) {
  const mine = ++turn, screen = SCREENS[R.name], { args } = R
  let data
  try {
    S = await call('state')
    data = await screen.load?.(args)
  } catch (e) {
    if (mine !== turn) return
    if (again) return sayError(e)
    byId('app').hidden = false
    if (S && R.name !== 'home') { sayError(e); return back() }
    return put('app', h('main', { class: 'page', style: 'grid-column:1/-1' }, empty(t('error.open'), errorText(e), btn(t('common.again'), () => render(), 'main'))))
  }
  if (mine === turn) show(data, again)
}
/** Draws the open screen from what was read. A panel over it and the question panel stay. */
function show(data, again) {
  const screen = SCREENS[R.name], { args } = R
  const at = again ? scrolls() : null
  const focus = again && document.activeElement?.id
  const page = h('main', { class: 'page', style: screen.full ? 'grid-column:1/-1' : null })
  putIn(page, screen.draw(data, args))
  const asks = screen.ask ? screen.ask(data, args) : !screen.full && !S.first && askScope()
  if (asks) page.append(h('button', { class: 'fab', id: 'ask-open', type: 'button', onclick: () => openAsk(asks) }, svg('spark'), t('menu.ask')))
  const asking = document.querySelector('.asking'), talked = asking?.querySelector('.talk')?.scrollTop
  const over = again && document.querySelector('.drawer')
  const app = byId('app')
  wasThin = thin()
  app.className = wasThin ? 'thin' : ''
  putIn(app, !screen.full && side(screen.nav ?? R.name, args), page)
  app.hidden = false
  if (asking && asks) { page.append(asking); page.classList.add('with-ask'); asking.querySelector('.talk').scrollTop = talked }
  if (over) page.append(over)
  if (at) putScrolls(at)
  if (focus) byId(focus)?.focus({ preventScroll: true })
  screen.shown?.(page, data, args)
  markPlace(placeOf())
}
/** Something else changed the data. A screen that is `quiet` takes in what is new by itself. */
async function reload() {
  const screen = SCREENS[R.name], mine = turn, still = () => mine === turn && !screen.quiet?.()
  if (!S || !still()) return null
  S = await call('state')
  const data = await screen.load?.(R.args)
  // Not drawn after all: without `rev`, `peek` sees a difference and reads again.
  return () => { if (still()) show(data, true); else if (mine === turn) S.rev = null }
}
const reread = () => render(true)
/** Runs a change, then reads everything again. */
async function run(work) { const out = await act(work); await reread(); return out }
/** What the question panel starts with on this screen. */
const askScope = () => (R.name === 'list' && R.args.folder ? { kind: 'folder', id: R.args.folder } : { kind: 'all' })

// ---------- where the person is, for the app's back and forward ----------
// `list-12/detail-7/review-5`: a screen and what was opened from it, one after the other. Behind the name is what it shows, or its tab.
const TABBED = { alerts: [Alerts, 'set', 'sent'], intake: [Intake, 'file', 'write', 'none'], renew: [Renew, 'wait', 'done'], settings: [Sets, ...SET_TABS] }
/** The app keeps no longer way than 500 letters. */
const LONGEST = 30
const shows = ({ name, args }) => (name === 'list' ? args.folder ?? (args.mark ? 'p' + args.mark : args.party != null ? 'p' + partyMark(args.party) : null) : name === 'alerts' ? args.edit ?? args.add : name === 'talk' ? args.chat : args.id) ?? null
const stepName = (s) => [s.name, shows(s) ?? TABBED[s.name]?.[0].tab].filter((x) => x != null).join('-')
/** The screens with a way back of their own, and before them the one they came from. */
function trail(all = [...past, R]) {
  let from = all.length - 1
  while (from > 0 && all.length - from < LONGEST && (SCREENS[all[from].name].full || all[from].name === 'rules' || all[from].args.edit || all[from].args.add)) from--
  return all.slice(from)
}
const placeOf = (all) => [...trail(all).map(stepName), !all && R.name === 'review' && RV?.card === 'issue' && rvIssue() && 'issue-' + RV.issue].filter(Boolean).join('/')
function stepOf(word) {
  const [, name, what] = /^([a-z]+)(?:-(\w+))?$/.exec(word) ?? []
  if (!Object.hasOwn(SCREENS, name ?? '')) return null
  if (TABBED[name]?.slice(1).includes(what)) return { name, args: {}, tab: what }
  if (what == null) return { name, args: {} }
  if (name === 'list') return { name, args: what[0] === 'p' ? { mark: what.slice(1) } : { folder: Number(what) } }
  if (name === 'alerts') return { name, args: Number(what) ? { edit: Number(what) } : { add: what } }
  if (name === 'compare' && cmpArgs?.id === Number(what)) return { name, args: cmpArgs }
  return { name, args: { [name === 'talk' ? 'chat' : 'id']: Number(what) } }
}
/** Closes what lies over the screen, as Esc does. False when the person stays in it. */
async function uncover() {
  closePop(false)
  for (const box of [...document.querySelectorAll('.drawer, dialog[open]')].reverse()) { await box.shut(false); if (box.isConnected) return false }
  return true
}
let leads = 0
onPlace(async (at) => {
  const mine = ++leads, words = at.split('/'), issue = Number(/^issue-(\d+)$/.exec(words.at(-1))?.[1]) || null
  if (issue) words.pop()
  let steps = words.map(stepOf)
  if (steps.includes(null)) steps = [{ name: 'home', args: {} }]
  const bare = (all) => all.map((s) => [s.name, shows(s)].join('-')).join('/')
  // Another tab, or another item of the open review: the person has not left the screen.
  const here = S && bare(steps) === bare(trail())
  if (S && !((await uncover()) && (here || !SCREENS[R.name].leave || (await SCREENS[R.name].leave())))) return markPlace(placeOf())
  if (mine !== leads) return
  for (const s of steps) if (s.tab) TABBED[s.name][0].tab = s.tab
  if (here && RV && R.name === 'review') return rvLed(issue)
  if (here) return reread()
  // One step back is the plugin's own step back.
  const last = past.length > 0 && placeOf(past) === at ? past.pop() : null
  if (!last) past.splice(0, past.length, ...steps.slice(0, -1))
  const { name, args } = last ?? steps.at(-1)
  R = { name, args: issue ? { ...args, issue } : args }
  if (!S) return
  await render()
  if (last?.scroll) putScrolls(last.scroll)
})

// ---------- the frame ----------
function side(on, args) {
  const nav = (id, icon, text, open, { n = 0, soft = false, cls = '', lit = on === id } = {}) => h('button', { class: 'nav ' + cls, type: 'button', id: 'nav-' + id, title: thin() ? text : null, 'aria-current': lit ? 'page' : null, onclick: open }, svg(icon), h('span', { class: 'clip', title: text }, text), n > 0 && h('span', { class: 'n' + (soft ? ' soft' : '') }, comma(n)))
  const folder = (f) => [nav('folder-' + f.id, 'box', f.name, () => go('list', { folder: f.id }), { n: f.count, soft: true, cls: f.parent ? 'child' : '', lit: on === 'list' && args.folder === f.id }), ...S.folders.filter((x) => x.parent === f.id).map(folder)]
  const busy = S.jobs.some((j) => j.kind === 'import')
  return h('aside', { class: 'side' },
    h('div', { class: 'brand' }, seal(), h('span', {}, t('name')), icoBtn('side', t(thin() ? 'menu.unfold' : 'menu.fold'), () => { thinned = !thin(); reread() }, 's')),
    h('nav', { class: 'menu' },
      nav('home', 'home', t('menu.home'), () => go('home')),
      nav('list', 'doc', t('menu.list'), () => go('list'), { lit: on === 'list' && !args.folder }),
      nav('wait', 'check', t('menu.wait'), () => go('wait'), { n: S.wait }),
      nav('renew', 'renew', t('menu.renew'), () => go('renew'), { n: S.works }),
      busy && h('button', { class: 'nav', type: 'button', id: 'nav-busy', onclick: () => go('intake') }, spin(), h('span', {}, t('menu.busy'))),
      h('h4', {}, t('menu.folders')), S.folders.filter((f) => !f.parent).map(folder),
      h('button', { class: 'nav add', type: 'button', id: 'folder-add', onclick: async () => { const name = await askName(t('menu.folder_add')); if (name) await run(() => call('folders.add', { name })) } }, svg('plus', 14), h('span', {}, t('menu.folder_add'))),
      h('h4', {}, t('menu.dates')),
      nav('cal', 'cal', t('menu.cal'), () => go('cal')), nav('alerts', 'bell', t('menu.alerts'), () => go('alerts')), nav('parties', 'people', t('menu.parties'), () => go('parties')),
      h('h4', {}, t('menu.papers')),
      nav('review', 'scale', t('menu.review'), () => go('reviews'), { n: S.reviews, soft: true }), nav('draft', 'pen', t('menu.draft'), () => go('drafts'), { n: S.drafts, soft: true }),
      h('h4', {}), nav('set', 'gear', t('menu.set'), () => go('settings'))))
}
/** The line on top of a screen beside the menu: topBar('Title', '12건', extra buttons) */
const topBar = (title, count, ...extra) => h('header', { class: 'top' }, h('h1', { class: 'clip', title }, title), count != null && h('span', { class: 'count num' }, count), h('span', { class: 'gap' }), extra,
  icoBtn('search', t('menu.find'), () => go('search'), 'line', { id: 'find' }), btn(t('menu.new'), () => go('intake'), 'main', { id: 'new', icon: 'plus' }))

// ---------- what others change ----------
/** The app tells what its assistant changed. An assistant outside the app, and a new day, are found by looking. */
let peeking = false
async function peek() {
  if (!S || !active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await refresh()
  } catch (e) { console.warn(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
let taking = false
/** For a quiet screen: reads with `work` and draws with what it gives back, unless `busy()`. What is typed is kept in the data of the screen by then. */
async function takeIn(work, busy = () => false) {
  const { name } = R
  if (taking || busy()) return
  taking = true
  try {
    const now = await call('state'), draw = await work()
    await TYPED.composing
    if (R.name !== name || busy()) return
    S = now
    TYPED.field = null
    if (draw) drawAround(draw)
  } finally { taking = false }
}

/** Files dropped anywhere: a screen may take them itself with `drop`, else they are to be registered. */
const dropped = async (files) => { if (!files.length) return; if (SCREENS[R.name].drop) return SCREENS[R.name].drop(files); await go('intake', { files }) }
addEventListener('dragover', (e) => { if (e.dataTransfer?.types.includes('Files')) e.preventDefault() })
addEventListener('drop', (e) => { if (!e.dataTransfer?.files.length) return; e.preventDefault(); dropped([...e.dataTransfer.files]) })

// ---------- the app ----------
start({
  async init(m) {
    placeFrom(m)
    active = m.active !== false
    // It comes again with another language.
    if (S) await SCREENS[R.name].save?.()
    render(!!S)
  },
  reload,
  route: placeFrom,
  active(m) { active = m.active !== false; peek() },
  // Files the app took from outside its window: they are in the plugin's folder already.
  files: (m) => dropped(m.items.map(({ path, name }) => ({ path, name }))),
})

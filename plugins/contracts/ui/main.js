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
// }
let R = { name: 'home', args: {} }
const past = []
let active = true
let turn = 0
/** The menu as pictures only: what the person chose, else when the window is narrow. */
let thinned = null
const thin = () => thinned ?? innerWidth < 860
let wasThin = thin()
addEventListener('resize', () => { if (thin() !== wasThin && S) refresh() })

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
  if (mine !== turn) return
  const at = again ? scrolls() : null
  const focus = again && document.activeElement?.id
  const page = h('main', { class: 'page', style: screen.full ? 'grid-column:1/-1' : null })
  put(page, screen.draw(data, args))
  const asks = screen.ask ? screen.ask(data, args) : !screen.full && !S.first && askScope()
  if (asks) page.append(h('button', { class: 'fab', id: 'ask-open', type: 'button', onclick: () => openAsk(asks) }, svg('spark'), t('menu.ask')))
  // The question panel stays open from one screen to the next.
  const asking = document.querySelector('.asking'), talked = asking?.querySelector('.talk')?.scrollTop
  const app = byId('app')
  wasThin = thin()
  app.className = wasThin ? 'thin' : ''
  put(app, !screen.full && side(screen.nav ?? R.name, args), page)
  app.hidden = false
  if (asking && asks) { page.append(asking); page.classList.add('with-ask'); asking.querySelector('.talk').scrollTop = talked }
  if (at) putScrolls(at)
  if (focus) byId(focus)?.focus({ preventScroll: true })
  screen.shown?.(page, data, args)
}
const refresh = () => render(true)
/** Runs a change, then reads everything again. */
async function run(work) { const out = await act(work); await refresh(); return out }
/** What the question panel starts with on this screen. */
const askScope = () => (R.name === 'list' && R.args.folder ? { kind: 'folder', id: R.args.folder } : { kind: 'all' })

// ---------- the frame ----------
function side(on, args) {
  const nav = (id, icon, text, open, { n = 0, soft = false, cls = '', lit = on === id } = {}) => h('button', { class: 'nav ' + cls, type: 'button', id: 'nav-' + id, title: thin() ? text : null, 'aria-current': lit ? 'page' : null, onclick: open }, svg(icon), h('span', { class: 'clip', title: text }, text), n > 0 && h('span', { class: 'n' + (soft ? ' soft' : '') }, comma(n)))
  const folder = (f) => [nav('folder-' + f.id, 'box', f.name, () => go('list', { folder: f.id }), { n: f.count, soft: true, cls: f.parent ? 'child' : '', lit: on === 'list' && args.folder === f.id }), ...S.folders.filter((x) => x.parent === f.id).map(folder)]
  const busy = S.jobs.some((j) => j.kind === 'import')
  return h('aside', { class: 'side' },
    h('div', { class: 'brand' }, seal(), h('span', {}, t('name')), icoBtn('side', t(thin() ? 'menu.unfold' : 'menu.fold'), () => { thinned = !thin(); refresh() }, 's')),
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
let peeking = false
async function peek() {
  if (!S || !active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    const writing = document.activeElement?.matches?.('input:not([type=checkbox], [type=radio]), textarea, [contenteditable]')
    const covered = popFrom || document.querySelector('dialog[open], .drawer')
    if (now.rev !== S.rev && !writing && !covered && !SCREENS[R.name].quiet?.()) await refresh()
  } catch (e) { console.warn(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

/** Files dropped anywhere: a screen may take them itself with `drop`, else they are to be registered. */
const dropped = async (files) => { if (!files.length) return; if (SCREENS[R.name].drop) return SCREENS[R.name].drop(files); await go('intake', { files }) }
addEventListener('dragover', (e) => { if (e.dataTransfer?.types.includes('Files')) e.preventDefault() })
addEventListener('drop', (e) => { if (!e.dataTransfer?.files.length) return; e.preventDefault(); dropped([...e.dataTransfer.files]) })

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
    active = m.active !== false
    if (!R.name) R = { name: 'home', args: {} }
    render()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { active = m.active !== false; peek() }
  // Files the app took from outside its window: they are in the plugin's folder already.
  if (m.kind === 'files') dropped(m.items.map(({ path, name }) => ({ path, name })))
})
post({ kind: 'ready' })

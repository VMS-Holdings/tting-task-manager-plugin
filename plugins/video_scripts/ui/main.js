// The frame: the menu on the left, the place the person is at, and what the app tells the screen. Each page is in a file of its own
// and puts itself into PAGES.

/** What the menu needs: the answer of `state`. */
let S = null
const U = { active: true, folded: null, menu: false }

/**
 * name → {
 *   async load(R)   reads what the page shows and returns the function that draws it into #place
 *   leave?()        saves what is typed; false keeps the person here
 *   key?(event)     keys while nothing lies over the page
 *   files?(items)   files dropped on the window: [{ name, path }]
 *   narrow?         the menu is folded here
 *   full?           no menu at all
 * }
 */
const PAGES = {}
/** Where the person is: 'scripts/12/plan' is { page: 'desk', id: 12, side: 'plan' }. */
let R = { page: 'ideas', id: null, side: null }
const first = () => ({ page: 'ideas', id: null, side: null })
function routeOf(at) {
  const [a, b, c] = String(at).split('/')
  const id = /^\d+$/.test(b ?? '') ? Number(b) : null
  if (a === 'ideas') return { page: 'ideas', id, side: null }
  if (a === 'scripts' && id) return { page: 'desk', id, side: ['plan', 'script', 'prompter'].includes(c) ? c : null }
  if (a === 'templates') return { page: a, id: /^(own:\d+|[a-z_]+)$/.test(b ?? '') ? b : null, side: null }
  if (a === 'voices') return { page: a, id, side: null }
  if (['swipe', 'scripts', 'audience', 'channel'].includes(a)) return { page: a, id: null, side: null }
  return first()
}
const placeOf = (r) => (r.page === 'desk' ? `scripts/${r.id}/${r.side ?? 'plan'}` : [r.page, r.id].filter((x) => x != null).join('/'))

let turn = 0
/** Goes to a place such as `scripts/12/plan`. `instead`: the person does not come back to the one before. */
async function go(at, { instead = false } = {}) {
  const next = typeof at === 'string' ? routeOf(at) : at
  if (PAGES[R.page]?.leave && next.page !== R.page && !(await PAGES[R.page].leave())) return false
  R = next
  U.menu = false
  await show({ instead })
  return true
}
/** Reads and draws the place again. */
async function show({ instead = false } = {}) {
  const mine = ++turn
  const page = PAGES[R.page]
  let draw
  try {
    if (!S) S = await call('state')
    draw = await page.load(R)
  } catch (e) {
    if (mine !== turn) return
    byId('app').hidden = false
    drawMenu()
    return put('place', h('div', { class: 'page' }, h('div', { class: 'note err' }, svg('triangle-alert'), h('span', {}, errorText(e)), btn(t('error.retry'), () => { S = null; show() }, 'small'))))
  }
  if (mine !== turn) return
  byId('app').hidden = false
  drawMenu()
  draw()
  if (R.page !== show.page) byId('place').scrollTop = 0
  show.page = R.page
  markPlace(placeOf(R), instead)
}
/** After a change: what the menu shows, then the place. */
async function reread() { S = await call('state'); await show() }
/** One change at a time. A failure is told, and the screen shows what is saved. */
let working = false
async function run(work) {
  if (working) return
  working = true
  try { await work() } catch (e) { sayError(e) } finally { working = false }
  await reread().catch(sayError)
}

// ---------- the menu ----------
const narrow = () => innerWidth <= 900
const folded = () => PAGES[R.page]?.narrow || narrow() || U.folded === true
const NAV = [['ideas', 'lightbulb'], ['scripts', 'scroll-text'], ['voices', 'mic'], ['audience', 'users-round'], ['templates', 'layers'], ['channel', 'settings-2']]
const face = (name) => h('span', { class: 'face', 'aria-hidden': 'true' }, [...(name || '·')][0])
function drawMenu() {
  const c = S.channel
  const name = c?.name ?? t('channel.first')
  const here = R.page === 'desk' ? 'scripts' : R.page === 'swipe' ? 'ideas' : R.page
  byId('app').classList.toggle('folded', folded() && !U.menu)
  byId('app').classList.toggle('open', U.menu)
  byId('app').classList.toggle('full', !!PAGES[R.page]?.full)
  const count = { ideas: c?.ideas, scripts: c?.scripts }
  put('menu',
    h('button', { class: 'who', id: 'who', type: 'button', 'aria-label': t('nav.switch', { name }), title: name, onclick: (e) => switchChannel(e.currentTarget) }, face(name), h('b', { class: 'cut2' }, name), svg('chevron-down', 14)),
    btn(t('nav.new_script'), () => newScript(), 'fresh', { icon: 'plus', id: 'new-script', 'aria-label': t('nav.new_script'), title: t('nav.new_script') }),
    NAV.map(([page, icon]) => h('button', { class: 'nav', type: 'button', 'data-id': page, 'aria-current': here === page ? 'page' : null, 'aria-label': t(`nav.${page}`), title: t(`nav.${page}`), onclick: () => go(page) }, svg(icon), h('span', {}, t(`nav.${page}`)), count[page] > 0 && h('em', { class: 'num' }, comma(count[page])))),
    h('div', { class: 'recent' }, byDay(S.recent).map(([title, rows]) => [h('h3', {}, title), rows.map((s) => h('button', { class: 'nav', type: 'button', 'data-id': `s${s.id}`, 'aria-current': R.page === 'desk' && R.id === s.id ? 'page' : null, title: s.title, onclick: () => go(`scripts/${s.id}`) }, h('span', {}, s.title)))])),
    !PAGES[R.page]?.narrow && !narrow() && icoBtn('panel-left', t(U.folded ? 'nav.unfold' : 'nav.fold'), () => { U.folded = !U.folded; call('prefs.save', { key: 'folded', value: U.folded }).catch(sayError); drawMenu() }, { class: 'icon fold', id: 'fold' }))
}
/** On a narrow window the menu lies over the page. */
const menuButton = () => h('button', { class: 'icon burger', type: 'button', id: 'burger', 'aria-label': t('nav.menu'), title: t('nav.menu'), 'aria-expanded': U.menu, onclick: () => { U.menu = !U.menu; drawMenu() } }, svg('menu'))
function switchChannel(button) {
  menuAt(button, [
    ...S.channels.map((c) => [c.name, () => run(async () => { if (PAGES[R.page]?.leave && !(await PAGES[R.page].leave())) return; await call('channel.pick', { id: c.id }); R = ['ideas', 'scripts', 'voices', 'audience', 'channel'].includes(R.page) ? { page: R.page, id: null, side: null } : first() }), { icon: c.id === S.channel?.id ? 'check' : 'circle', on: c.id === S.channel?.id }]),
    [t('nav.new_channel'), () => newChannel(), { icon: 'plus' }],
  ])
}
/** The band that says the data is made up. Every list page puts it first. */
const sampleBand = () => S.sample && h('div', { class: 'sample' }, h('span', { class: 'gap' }, t('sample.on')), btn(t('sample.clear'), async () => {
  if (await confirmAsk(t('sample.ask_title'), t('sample.ask_body'), t('sample.clear'), true)) run(async () => { await call('sample.clear'); R = first(); say(t('sample.cleared')) })
}, '', { id: 'clear-sample' }))
const loadSample = () => run(() => call('sample.load'))

// ---------- keys, files, time ----------
const typing = (e) => /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName) || e.target.isContentEditable
addEventListener('keydown', (e) => {
  if (inLetter(e)) return
  const top = LAYERS.at(-1)
  if (top) {
    top.key?.(e)
    if (e.defaultPrevented) return
    if (e.key === 'Escape') { e.preventDefault(); top.close() }
    if (e.key === 'Tab' && top.node.querySelector('.shade')) holdTab(e, top.box)
    return
  }
  if (e.key === 'Escape' && U.menu) { U.menu = false; return drawMenu() }
  PAGES[R.page]?.key?.(e)
})
addEventListener('resize', () => { if (S) { if (!narrow()) U.menu = false; drawMenu() } })
/** The app says when its assistant changed something. Another window or an assistant outside the app has nobody to say it. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || working) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
onPlace(async (at) => {
  const next = at ? routeOf(at) : first()
  const page = PAGES[R.page]
  if (S && page?.leave && (next.page !== R.page || next.id !== R.id) && !(await page.leave())) return markPlace(placeOf(R))
  while (LAYERS.length) LAYERS.pop().node.remove()
  R = next
  if (S) show()
})
// The pages come after this file, so the app is answered once they are there.
addEventListener('DOMContentLoaded', () => start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    S = null
    show().then(() => { if (S && U.folded === null) { U.folded = S.prefs.folded === true; drawMenu() } })
  },
  async reload() {
    const mine = ++turn
    S = await call('state')
    const draw = await PAGES[R.page].load(R)
    return () => { if (mine === turn) { drawMenu(); draw(); markPlace(placeOf(R)); for (const l of LAYERS) l.changed?.() } }
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; if (U.active && S) { drawMenu(); peek() } },
  files(m) { if (S && m.items?.length) (LAYERS.at(-1)?.files ?? PAGES[R.page]?.files)?.(m.items) },
}))

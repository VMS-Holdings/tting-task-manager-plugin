// The frame: the bar on the left, which screen is open, reading and drawing. `S` is what `state` answers, `U` what only the screen knows.
let S = null
const U = { at: '', screen: 'cards', data: null, error: null, running: false, active: true }
let turn = 0

const PLACES = ['cards', 'canceled', 'own', 'inbox', 'checks', 'requests', 'projects', 'rules']
const NAV = [['cards', 'card'], ['canceled'], ['own'], ['inbox', 'tray', true], ['checks', 'eye'], ['requests', 'say'], ['projects', 'stack', true]]

function nav() {
  const line = (key, { name = t('nav.' + key), sign = null, cls = '', n = 0, on = U.at === key, act = () => go(key), ...props }) =>
    h('button', { type: 'button', class: cls, 'aria-current': on ? 'page' : null, onclick: act, title: name, ...props }, sign, h('span', { class: 'cut' }, name), n > 0 && h('span', { class: 'n' }, comma(n)))
  const counts = { ...S.menu, cards: S.menu.list, projects: 0 }
  byId('side').setAttribute('aria-label', t('nav.label'))
  put('side',
    NAV.map(([key, pic, gap]) => line(key, { id: 'nav-' + key, sign: pic && icon(pic), cls: [!pic && 'sub', gap && 'grp'].filter(Boolean).join(' '), n: counts[key], on: U.screen === key && (key !== 'projects' || U.at === 'projects') })),
    S.projects.filter((p) => p.open || p.todo).map((p) => line('project', { name: p.name, id: 'nav-project-' + p.id, 'data-id': p.id, sign: dot(p.color), cls: 'sub proj', n: p.todo, on: U.at === 'projects/' + p.id, act: () => go('projects/' + p.id) })),
    h('div', { class: 'gap' }), line('rules', { id: 'nav-rules', sign: icon('list') }))
}
async function clearSample() {
  if (await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('act.delete'), true)) run(async () => { await call('sample.clear'); say(t('sample.cleared')) })
}
const strip = () => S.sample && h('div', { class: 'strip' }, t('sample.on'), h('button', { class: 'link', type: 'button', id: 'sample-clear', onclick: clearSample }, t('sample.clear')))
const firstLook = () => h('div', { class: 'empty' }, startPicture(), h('h2', {}, t('cards.empty')), h('div', { class: 'row' },
  btn(t('cards.import'), () => openImport(), 'main', { id: 'import-open' }), btn(t('sample.load'), () => run(() => call('sample.load')), '', { id: 'sample-load', style: 'min-height:36px' })))
function startPicture() {
  const box = document.createElement('template')
  box.innerHTML = '<svg width="220" height="120" viewBox="0 0 220 120" fill="none" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true"><rect x="14" y="34" width="92" height="58" rx="9" fill="var(--st-asked)" stroke="var(--st-asked-ink)"/><path d="M14 52h92" stroke="var(--st-asked-ink)" stroke-width="7"/><path d="M26 78h22" stroke="var(--st-asked-ink)"/><path d="M142 14h54v92l-9-6-9 6-9-6-9 6-9-6-9 6z" fill="var(--panel)" stroke="var(--ink2)"/><path d="M153 34h32M153 47h32M153 60h18" stroke="var(--ink2)"/><path d="M153 80h32" stroke="var(--accent)" stroke-width="3"/><path d="M106 63c14 0 20-6 36-6" stroke="var(--accent)" stroke-dasharray="1 6" stroke-width="3"/><circle cx="106" cy="63" r="4" fill="var(--accent)"/><circle cx="142" cy="57" r="4" fill="var(--accent)"/></svg>'
  return box.content.firstChild
}
/** A place with nothing in it. */
const nothing = (text, ...more) => h('div', { class: 'empty small' }, h('h2', {}, text), more)

function draw() {
  if (!S) return
  byId('app').hidden = false
  nav()
  const cards = U.screen === 'cards' && S.empty
  put('page', strip(), U.error ? nothing(errorText(U.error), btn(t('act.retry'), load)) : cards ? firstLook() : U.data && SCREENS[U.screen].draw(U.data, U.at))
  drawDetail()
  markPlace(DETAIL.id ? `cards/${DETAIL.id}` : U.at)
}
/** Draws again what is known, and leaves the person where they are. */
const redraw = () => drawAround(draw)

// ---------- reading ----------
async function read() {
  const at = U.at, [s, data, card] = await Promise.all([call('state'), SCREENS[U.screen].read(U.at), readDetail()])
  return () => {
    if (at !== U.at) return
    Object.assign(U, { data, error: null })
    S = s
    card?.()
    draw()
  }
}
async function load() {
  const mine = ++turn
  try {
    const show = await read()
    if (mine === turn) drawAround(show)
  } catch (e) {
    if (mine !== turn) return
    if (U.data) return sayError(e)
    U.error = e
    if (S) draw()
    else { byId('app').hidden = false; put('page', nothing(errorText(e), btn(t('act.retry'), load))) }
  }
}
/** One change at a time, then what is saved is read again. Answers what `work` answers, or `undefined` when it failed. */
async function run(work) {
  if (U.running) return
  U.running = true
  let out
  try { out = await work() } catch (e) { sayError(e) }
  U.running = false
  await load()
  return out
}

// ---------- where the person is ----------
/** `cards/42` opens a card over the screen that is open now. */
async function go(at, led = false) {
  const [screen, id] = at.split('/')
  if (screen === 'cards' && id) {
    if (!U.at) show('cards')
    return openCard(Number(id), { led })
  }
  if (DETAIL.id && !await closeCard(led)) return markPlace(`cards/${DETAIL.id}`)
  show(PLACES.includes(screen) ? at : 'cards')
}
function show(at) {
  if (at === U.at) return
  Object.assign(U, { at, screen: at.split('/')[0], data: null, error: null })
  if (S) { byId('page').replaceChildren(); nav() }
  load()
}
onPlace((at) => go(at || 'cards', true))

/** An assistant outside the app has nobody to say what it changed, so the screen looks too. While files are read it looks more often. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.running) return
  peeking = true
  try { const now = await call('rev'); if (now.rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

addEventListener('keydown', (e) => {
  if (e.defaultPrevented || e.isComposing || byId('dialog-place').firstChild || byId('menu-place').firstChild) return
  if (DETAIL.id) detailKey(e)
  else if (!isTypedIn(e.target)) SCREENS[U.screen]?.key?.(e)
})

start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    if (!U.at) show('cards')
    else load()
  },
  route: placeFrom,
  async reload() {
    const mine = ++turn
    const show = await read()
    return () => { if (mine === turn) show() }
  },
  active(m) { U.active = m.active !== false; peek() },
  files(m) { DROP.on?.(m.items.map((i) => ({ path: i.path, name: i.name })), m) },
})

// The frame around the three screens: tabs, who is using it, and keeping up with what is saved.
const TABS = [['rooms', 'rooms'], ['day', 'day'], ['home', 'home']]
const SCREENS = { rooms: drawRooms, day: drawDay, home: drawHome }
let turn = 0

function pickTab(tab) {
  Object.assign(U, { tab, open: null, menu: null, search: null })
  if (tab === 'rooms' && innerWidth < 760) U.room = null
  if (tab === 'home') U.pane = null
  load()
}
function drawFrame() {
  const tab = ([key, icon], small) => h('button', { type: 'button', role: 'tab', id: small ? null : 'tab-' + key, 'data-key': (small ? 'b-' : 'a-') + key, 'aria-selected': String(U.tab === key), onclick: () => pickTab(key) },
    svg(icon, 20), t('tab.' + key), key === 'home' && free() && S.waiting > 0 && h('span', { class: 'count num' }, comma(S.waiting)))
  const who = me()
  const main = document.querySelector('.main') ?? h('main', { class: 'main' })
  const top = h('header', { class: 'top' }, who && h('nav', { class: 'tabs', role: 'tablist', 'aria-label': t('name') }, TABS.map((x) => tab(x))), h('h1', { class: who ? 'title' : 'title always' }, who ? t('tab.' + U.tab) : t('name')), h('span', { class: 'gap' }),
    who && h('button', { class: 'me', type: 'button', id: 'me', 'data-key': 'me', 'aria-label': t('member.current', { name: who.name }), onclick: pickMember }, h('span', { class: 'one' }, who.name), faceOf(who)))
  const bottom = who && h('nav', { class: 'bottom', role: 'tablist', 'aria-label': t('name') }, TABS.map((x) => tab(x, true)))
  // The middle stays where it is, so nothing in it loses its scroll place.
  const app = byId('app')
  app.querySelector('.top')?.remove()
  app.querySelector('.bottom')?.remove()
  if (!main.isConnected) app.append(main)
  app.prepend(top)
  if (bottom) app.append(bottom)
  return main
}
/** Draws everything again and keeps the focus and the scroll place. */
function draw() {
  if (!S) return
  const key = document.activeElement?.closest?.('#app') && document.activeElement.dataset.key
  const main = drawFrame()
  const name = me() ? U.tab : 'first'
  if (main.dataset.screen !== name) { main.replaceChildren(); main.dataset.screen = name }
  if (name === 'first') drawFirst(main)
  else SCREENS[name](main)
  if (key) document.querySelector(`#app [data-key="${key}"]`)?.focus({ preventScroll: true })
  markPlace(placeOf())
}

/** `rooms/3/search`, `home/members`: the tab and what is open in it. The room that opens by itself belongs to the tab. */
function placeOf() {
  if (!me()) return 'first'
  const inside = U.tab === 'home' ? [U.pane] : U.tab === 'rooms' ? [isNarrow() || U.room !== rv.first ? U.room : null, U.search === null ? null : 'search'] : []
  return [U.tab, ...inside].filter((x) => x != null).join('/')
}
onPlace(async (at) => {
  // An open window is left first, as with Esc.
  for (let top; (top = layers.at(-1));) { await top.leave(); if (layers.includes(top)) return markPlace(placeOf()) }
  const [name, ...inside] = at.split('/')
  const first = S ? (S.tasks.length ? 'day' : 'rooms') : null
  const tab = SCREENS[name] ? name : first, was = [U.room, U.pane, U.search].join()
  Object.assign(U, { tab, open: null, menu: null, search: null })
  if (tab === 'home') U.pane = inside[0] ?? null
  if (tab === 'rooms') {
    U.room = Number(inside.find((x) => /^\d+$/.test(x))) || null
    if (inside.includes('search')) U.search = ''
    if (rv.text) rv.text.value = ''
    rv.last = U.search === null ? 'inside' : 'list'
  }
  if (!S) return
  await load()
  if (was !== [U.room, U.pane, U.search].join()) for (const box of [rv.inside, homeView?.pane]) if (box) box.scrollTop = 0
})

function drawFirst(main) {
  if (main.firstChild) return
  const name = h('input', { id: 'first-name', class: 'line-input', maxlength: 20, placeholder: t('first.name'), 'aria-label': t('first.name'), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) start() } })
  let busy = false
  const once = async (work) => { if (busy) return; busy = true; try { await run(work) } finally { busy = false } }
  const start = () => once(async () => { await call('start', { name: name.value }); U.tab = 'rooms'; await load(); roomForm() })
  main.replaceChildren(h('div', { class: 'pane' }, h('div', { class: 'empty first' }, h('span', { class: 'art' }, scene('house')), h('h2', {}, t('first.title')), h('p', { class: 'sub' }, t('first.body')), name,
    btn(t('first.start'), start, 'main-act big', { id: 'start' }), btn(t('first.sample'), () => once(async () => { await call('sample.load'); U.tab = 'day' }), 'quiet', { id: 'load-sample' }))))
}
function pickMember() {
  let chosen = S.me
  const list = h('div', { class: 'persons' })
  const go = btn('', async () => {
    w.close()
    if (chosen === S.me) return
    await run(() => call('view.set', { me: chosen }))
    say(t('member.now', { name: me().name }))
  }, 'main-act big', { id: 'pick-go' })
  const redraw = () => {
    list.replaceChildren(...S.members.map((m) => h('button', { type: 'button', 'data-member': m.id, 'aria-pressed': String(m.id === chosen), onclick: () => { chosen = m.id; redraw(); list.querySelector(`[data-member="${m.id}"]`).focus() } }, faceOf(m), h('span', { class: 'gap' }, h('b', { class: 'one' }, m.name), h('span', { class: 'sub' }, t('role.' + m.role))), m.id === chosen && okMark())),
      ...(free() ? [h('button', { type: 'button', onclick: () => { w.close(); memberForm() } }, h('span', { class: 'face tile' }, svg('user_plus', 20)), h('b', {}, t('home.add')))] : []))
    go.textContent = t(chosen === S.me ? 'member.stay' : 'member.choose')
  }
  redraw()
  const w = sheet({ title: t('member.pick'), body: list, foot: [go] })
}

// ---------- what is saved ----------
async function load() {
  const mine = ++turn
  let next
  try {
    next = await call('state')
    if (U.tab === null) U.tab = next.tasks.length ? 'day' : 'rooms'
    if (next.me && U.tab === 'day') await loadDay(next)
    if (next.me && U.tab === 'home') await loadHome(next)
  } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    return byId('app').replaceChildren(h('div', { class: 'empty' }, h('p', {}, errorText(e)), btn(t('common.retry'), () => { byId('app').replaceChildren(); load() }, 'main-act')))
  }
  if (mine !== turn || U.filling) return
  S = next
  byId('app').hidden = false
  draw()
}
/** One change, then what is saved is read again. True when it was saved. */
async function run(work) {
  let ok = true
  try { await work() } catch (e) { ok = false; sayError(e) }
  await load()
  return ok
}
/** What the assistant or another window changes shows up by itself. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.busy) return
  peeking = true
  try { const now = await call('rev'); if (now.rev !== S.rev || now.today !== S.today) await load() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 5000)
document.addEventListener('visibilitychange', peek)

document.addEventListener('click', (e) => {
  if (!S || layers.length || !(U.open || U.menu) || e.target.closest?.('.acts, .acts-more, .fab-menu')) return
  U.open = U.menu = null
  draw()
})
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !e.isComposing) {
    if (layers.length) layers.at(-1).leave()
    else if (U.open || U.menu) { U.open = U.menu = null; draw() } else if (U.search !== null) { U.search = null; draw() }
  }
})
let narrow = innerWidth < 760
addEventListener('resize', () => { if (narrow !== innerWidth < 760) { narrow = !narrow; draw() } })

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
    document.querySelector('.main')?.replaceChildren()
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
post({ kind: 'ready' })

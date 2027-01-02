// What the screen stands on: which screen is open, reading what is saved, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. */
const U = { view: 'today', tab: 'today', deck: null, from: 'today', active: true }
let turn = 0

/** `read` asks the server, `take` keeps the answer and may name another screen to go to, `lost` runs when its deck is gone. */
const SCREENS = { today: TODAY, study: STUDY, result: RESULT, make: MAKE, decks: DECKS, deck: DECK, stats: STATS }
const TABS = ['today', 'decks', 'stats']
const TAB_OF = { today: 'today', study: 'today', result: 'today', decks: 'decks', deck: 'decks', stats: 'stats' }

function draw() {
  const key = focusKey()
  drawBanner()
  drawTop()
  SCREENS[U.view].draw()
  refocus(key)
  tellPlace()
}
function drawBanner() {
  put('banner', S.sample && U.view !== 'study' && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })))
}
function drawTop() {
  const key = focusKey(), hide = U.view === 'study'
  byId('top').hidden = hide
  for (const [k, v] of [['role', 'tabpanel'], ['aria-labelledby', 'tab-' + U.tab]]) hide ? byId('view').removeAttribute(k) : byId('view').setAttribute(k, v)
  if (hide) return put('top')
  put('top',
    h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('tabs.label'), onkeydown: moveTab }, TABS.map((v) => {
      const on = U.tab === v
      return h('button', { type: 'button', role: 'tab', id: 'tab-' + v, 'aria-selected': String(on), 'aria-controls': 'view', tabindex: on ? '0' : '-1', onclick: () => go(v) }, t('tabs.' + v))
    })),
    U.view !== 'make' && btn([S.make.state === 'reading' ? spin() : svg('plus'), t('tabs.make')], openMake, '', { id: 'make' }))
  refocus(key)
}
function moveTab(e) {
  const by = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
  if (!by) return
  e.preventDefault()
  const to = TABS[(TABS.indexOf(U.tab) + by + TABS.length) % TABS.length]
  byId('tab-' + to).focus()
  go(to)
}
async function clearSample() {
  if (!await confirmAsk(t('sample.clear'), t('sample.clear_ask'), t('sample.clear'), true)) return
  await run(async () => {
    await call('sample.clear')
    say(t('sample.cleared'))
    // The deck on the screen may have been one of the sample.
    if (U.view === 'deck' && !(await call('state')).decks.some((d) => d.id === U.deck)) await go('decks')
  })
}

// ---------- where the person is, for the back and forward of the app ----------
const BATCH = ['today/study', 'today/result']
function placeOf() {
  const deck = `decks/${U.deck}`
  return { study: BATCH[0], result: BATCH[1], deck, make: `${U.from === 'deck' ? deck : U.from}/make` }[U.view] ?? U.view
}
function tellPlace() {
  const at = placeOf()
  // The questions of a batch and its result are one step: going back to a batch that is over would only lead to the result again.
  markPlace(at, BATCH.includes(at) && BATCH.includes(PLACE.at))
}
onPlace((at) => {
  // Like the button that stops: not while an answer is on its way.
  if (sending) return markPlace(placeOf())
  if (G) closeDialog()
  const [tab, id] = at.split('/'), last = at.split('/').at(-1), deck = tab === 'decks' && Number(id) || null
  U.tab = TABS.includes(tab) ? tab : 'today'
  U.deck = deck ?? U.deck
  U.from = deck ? 'deck' : U.tab
  const to = last === 'make' || BATCH.includes(at) ? last : deck ? 'deck' : U.tab
  if (S) return go(to).then(tellPlace)
  U.view = to
  SCREENS[to].open?.()
})

// ---------- the state ----------
/** Reads what the open screen shows. What comes back draws it, and gives false when nothing could be read. */
async function read() {
  const mine = ++turn, screen = SCREENS[U.view]
  try {
    const [s, data] = await Promise.all([call('state'), screen.read?.()])
    return () => mine === turn ? take(s, data) : null
  } catch (e) {
    return () => {
      if (mine !== turn) return
      if (screen.lost && String(e?.message ?? e).includes('error.no_deck')) return void screen.lost()
      S ? sayError(e) : failed(e)
      return false
    }
  }
}
async function take(s, data) {
  const wasReading = S?.make.state === 'reading'
  S = s
  byId('app').hidden = false
  const to = SCREENS[U.view].take?.(data)
  if (to) await go(to)
  else draw()
  if (wasReading && S.make.state !== 'reading') madeCards()
}
const load = async () => await (await read())() !== false
function failed(e) {
  byId('app').hidden = false
  show(h('div', { class: 'card' }, h('p', {}, errorText(e)), h('div', { class: 'acts' }, btn(t('make.retry'), load))))
}
/** Opens a screen. `data` is what its `read` would give, when it is known already. */
async function go(view, data) {
  const was = [U.view, U.tab]
  U.view = view
  U.tab = TAB_OF[view] ?? U.tab
  SCREENS[view].open?.()
  if (data === undefined) {
    if (!await load()) return [U.view, U.tab] = was
  } else {
    turn++
    const to = SCREENS[view].take(data)
    if (to) return go(to)
    draw()
  }
  if (U.view !== view) return
  scrollTo(0, 0)
  focusFirst()
}
function focusFirst() {
  if (focusLost()) (byId('view').querySelector('[data-first]') ?? byId('view').querySelector('h1'))?.focus({ preventScroll: true })
}
/** One change, then what the screen shows is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

/** What the assistant changes, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const r = await call('rev')
    if (r.rev !== S.rev || r.today !== S.today) await refresh()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
setInterval(readMake, 1000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
addEventListener('keydown', (e) => {
  if (composing(e)) return
  if (G) { if (e.key === 'Escape') { e.preventDefault(); closeDialog() } return }
  if (U.view === 'study') studyKey(e)
})
/** The language the controls were made in. */
let madeIn = null
start({
  init(m) {
    if (madeIn !== lang) rebuildMake()
    madeIn = lang
    U.active = m.active !== false
    placeFrom(m)
    load()
  },
  reload: read,
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
})

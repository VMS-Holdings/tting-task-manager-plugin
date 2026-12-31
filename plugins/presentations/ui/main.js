// The frame: which screen is open, its place in the app's history, and what changes from outside.
// A screen in SCREENS has `open(id, rest)`, which draws into the empty #app: 'decks/3/show' is SCREENS.decks.open(3, 'show'). An answer
// of false, also a promised one, refuses the place, and the person is back where they were. It may have `turn(id, rest)`: true when it
// went to another place of its own without being opened again, false to refuse one of the same id; `draw()`; `reload()`, which reads
// again and gives the function that draws; `leave()`: false keeps the person here, a promise is waited for; `files(items)`; `key(e)`.
const goTo = (() => {
let going = 0
let here = null

function parse(place) {
  const [first, id, ...rest] = place.split('/')
  if (first === 'trash') return ['home', 'trash', '']
  if (['new', 'drafts', 'decks'].includes(first) && id && SCREENS[first]) return [first, /^\d+$/.test(id) ? Number(id) : id, rest.join('/')]
  return ['home', '', '']
}
/** Goes to a place. With `instead` the app's back button does not come back to the one before. */
async function goTo(place, instead = false) {
  if (place === U.place) return
  const mine = ++going
  const [name, id, rest] = parse(place)
  const to = SCREENS[name]
  closeLayers()
  const before = U.place
  if (here === to) {
    U.place = place
    const turned = here.turn?.(id, rest)
    if (turned === true) return markPlace(place, instead)
    U.place = before
    if (turned === false && parse(before)[1] === id) return markPlace(before)
  }
  if (here && await leaveNow() === false) return markPlace(before)
  if (mine !== going) return
  here = to
  U.place = place
  put('app')
  const opened = to.open(id, rest)
  if (opened !== false) markPlace(place, instead)
  if (opened !== false && await opened !== false) return
  if (mine !== going) return
  U.place = null
  goTo(before === place ? '' : before ?? '', true)
}
async function leaveNow() {
  try { return await here.leave?.() } catch (e) { sayError(e) }
}

let wanted = ''
onPlace((at) => { wanted = at; if (START) goTo(at) })

async function begin() {
  const known = START !== null
  try { START = await call('start') } catch (e) {
    if (known) return sayError(e)
    return put('app', h('div', { class: 'broken' }, h('h1', {}, t('name')), h('p', {}, errorText(e)), btn(t('common.retry'), begin, 'accent')))
  }
  seen = START.rev
  if (known) return here?.draw && drawAround(() => here.draw())
  goTo(wanted)
}

/** The app tells when its assistant changed something. Another window or an assistant outside the app has nobody to tell, so the screen looks too. */
let seen = 0
let peeking = false
async function peek() {
  if (!START || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const { rev } = await call('rev')
    if (rev !== seen) { seen = rev; await refresh() }
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
document.addEventListener('keydown', (e) => { if (!LAYERS.length) here?.key?.(e) })

start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    begin()
  },
  route: placeFrom,
  async reload() {
    const mine = going, on = here
    const draw = await on?.reload?.()
    return () => { if (mine === going && on === here && typeof draw === 'function') draw() }
  },
  active(m) { U.active = m.active !== false; peek() },
  files(m) {
    const items = m.items ?? []
    if (!items.length) return
    if (here?.files) here.files(items)
    else say(t('home.no_files'))
  },
})

return goTo
})()

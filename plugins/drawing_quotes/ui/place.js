// Where the person is inside the plugin, kept in the app's own history: its back and forward buttons and ⌘[ ⌘] go through it.
// A copy of kit/ui/place.js, which `npm run harness -- check` compares. It needs `post` of core.js. In an app that does not know
// places it does nothing, and the plugin moves by itself as before.
//
// A place is a short path only this plugin reads: 'items', and 'items/42' for what opens from there. It holds the names of
// screens and ids, never a text a person wrote. What is not saved yet has `new` for its id: 'items/new'.
const PLACE = { at: '', app: false, led: false, open: null }

/**
 * Called once, before the first message can come. `open(at)` goes to the place as if the person had pressed their way there: it
 * sets what the screen is drawn from, at once, also when the data is not read yet. '' and what is not there any more: the first
 * screen.
 */
function onPlace(open) { PLACE.open = open }

/** Takes `init` and `route` of the app. Everything else is left alone, so it can be given every message. */
function placeFrom(m) {
  if (m.kind !== 'init' && m.kind !== 'route') return
  if (m.kind === 'init') PLACE.app = m.places === true
  if (!PLACE.app) return
  const at = m.route?.at ?? ''
  if (at === PLACE.at) { PLACE.led ||= !at; return }
  Object.assign(PLACE, { at, led: true })
  PLACE.open(at)
}

/**
 * Called every time the screen is drawn, with the place it shows. The app learns of it when it is another one. With `instead` it
 * takes the place of the one before, which is over: the person does not come back to it.
 */
function markPlace(at, instead = false) {
  const { at: from, led } = PLACE
  PLACE.led = false
  if (at === from) return
  PLACE.at = at
  // Out of a detail is the way back. Where the app has led and the plugin settled on another place takes the place of that one.
  if (PLACE.app) post({ kind: 'place', at, move: led || !from ? 'replace' : from.startsWith(`${at}/`) ? 'back' : instead || isSaved(from, at) ? 'replace' : 'push' })
}

/** Whether `at` stands where `from` had something new: 'items/new' and then 'items/42'. Going back to it would open an empty one. */
function isSaved(from, at) {
  const was = from.split('/'), now = at.split('/'), n = was.indexOf('new')
  return n >= 0 && n < now.length && now[n] !== 'new' && was.slice(0, n).every((x, i) => x === now[i])
}

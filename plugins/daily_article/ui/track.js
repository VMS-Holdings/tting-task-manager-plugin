// What the person looks at: which cards were on the screen, which articles were opened, how long and how far. It goes to
// the plugin on this computer, which picks the next list from it.
const EACH_MS = 5000
/** Without a hand on the mouse or the keyboard for this long, nobody is reading. */
const AWAY_MS = 90_000
/** Nobody reads faster than this many times the reading time: scrolling to the end is not reading to the end. */
const FASTEST = 4
const inSight = new WeakMap()
const watched = new WeakMap()
let events = []
let sending
let lastMove = Date.now()

const present = () => U.active && !document.hidden
for (const e of ['pointermove', 'pointerdown', 'keydown', 'wheel', 'scroll']) addEventListener(e, () => { lastMove = Date.now() }, { passive: true, capture: true })

function note(id, what) {
  sending ??= setTimeout(flush, EACH_MS)
  const last = events.findLast((e) => e.id === id)
  if (!last || what.open) return events.push({ id, ...what })
  for (const [k, v] of Object.entries(what)) last[k] = k === 'seconds' ? (last[k] ?? 0) + v : typeof v === 'number' ? Math.max(last[k] ?? 0, v) : v
}
async function flush() {
  clearTimeout(sending)
  sending = undefined
  if (!events.length) return
  const sent = events
  events = []
  try { await call('track', { events: sent }) } catch (e) { console.error(e) }
}
document.addEventListener('visibilitychange', () => { if (document.hidden) flush(); else lookAgain() })

/** Cards on the screen while nobody looks at it. Their second starts when somebody does. */
const unseen = new Set()
/** A card counts as shown when more than half of it stays on the screen for a second. */
const watch = new IntersectionObserver((seen) => {
  for (const { target, isIntersecting } of seen) {
    clearTimeout(inSight.get(target))
    unseen.delete(target)
    if (isIntersecting) stayed(target)
  }
}, { threshold: 0.5 })
function stayed(card) {
  inSight.set(card, setTimeout(() => {
    if (!present()) return unseen.add(card)
    watch.unobserve(card)
    note(card.dataset.id, { shown: true })
  }, 1000))
}
function lookAgain() {
  if (!present()) return
  const cards = [...unseen]
  unseen.clear()
  cards.forEach(stayed)
}
/** Once a day for each card. */
function watchCard(card) {
  if (watched.get(card) === S.today) return
  watched.set(card, S.today)
  watch.observe(card)
}

/** How much of the open article was read, in percent. */
function readSoFar(body, seconds, minutes) {
  const r = body.getBoundingClientRect()
  if (!r.height) return 0
  const seen = ((innerHeight - r.top) / r.height) * 100
  const could = (seconds / Math.max(1, (minutes * 60) / FASTEST)) * 100
  return Math.round(Math.max(0, Math.min(100, seen, could)))
}

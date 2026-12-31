// Starts the screen and listens to the app.
let peeking = false
let seenDay = dayOf(Date.now())
/** An assistant outside the app has nobody to say that something changed, so the screen looks too. */
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.busy) return
  peeking = true
  try {
    const today = dayOf(Date.now()); const before = S
    if (today !== seenDay || (await call('rev')).rev !== S.rev) await refresh()
    if (S !== before) seenDay = today
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    load(true).then(() => { if (U.beside) { openAction(U.beside); U.beside = null } })
  },
  route: placeFrom,
  async reload() {
    const mine = ++turn
    const { name, args } = U.at
    // Answers that are on their way belong to what is read.
    await ANS?.line
    const [s, data] = await Promise.all([call('state'), SCREENS[name].load(args)])
    takeElsewhere(data)
    // What the person is typing into a form of the page is theirs: only the menu changes, and saving finds the difference.
    // A `live` screen keeps what is typed apart from what it draws.
    return () => { if (mine !== turn) return; S = s; drawFrame(); if (SCREENS[name].live?.(data) || !SCREENS[name].dirty?.()) { U.data = data; drawPage() } OPEN.panel?.reload?.() }
  },
  active(m) { U.active = m.active !== false; peek() },
})

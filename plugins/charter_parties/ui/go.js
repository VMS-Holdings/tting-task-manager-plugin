// The last script: every screen is registered, so the plugin can begin.
onPlace(async (at) => {
  // The app went back or forward. An open window closes first, and one with something not saved may keep the person here.
  for (let n = dialogs.length; n > 0 && dialogs.length; n--) if (!(await dialogs.at(-1).close())) return markPlace(W.at)
  if (!(await go(at))) markPlace(W.at)
})
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
start({
  init(m) {
    W.active = m.active !== false
    const turn = W.turn
    placeFrom(m)
    if (W.turn === turn) show()
  },
  route: placeFrom,
  async reload() {
    const mine = ++W.turn
    const [name, parts] = find(W.at)
    try {
      const [s, draw] = await Promise.all([call('state'), SCREENS[name].load(parts, W.at, true)])
      return () => { if (mine === W.turn) paint(name, s, draw) }
    } catch (e) { return () => { if (mine === W.turn) sayError(e) } }
  },
  active(m) { W.active = m.active !== false; peek() },
  // The app takes the drop itself and gives the places of the files. On a charter they are attached, elsewhere the first is read.
  files({ items = [] }) {
    if (!items.length) return
    if (READ_TAKE?.box.isConnected) READ_TAKE.take(items[0])
    else if (dialogs.length) return
    else if (find(W.at)[0] === 'contract' && CT.id != null) ctSendFiles(items)
    else openRead({ file: items[0] })
  },
})

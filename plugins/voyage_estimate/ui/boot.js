// Runs last, when every screen is registered: the app connects here.
onPlace((at) => { S.at = at; if (S.meta) go(at) })
start({
  async init(m) {
    placeFrom(m)
    S.active = m.active !== false
    NF.clear()
    try { await meta() } catch (e) { S.failed = e; byId('app').hidden = false; return redraw(true) }
    byId('app').hidden = false
    const to = m.route?.voyage ? `voyages/${m.route.voyage}/legs` : S.at
    go(to)
  },
  route(m) { placeFrom(m); if (m.route?.voyage && S.meta) go(`voyages/${m.route.voyage}/legs`) },
  async reload() {
    const at = S.at, [name, rest] = where(at), mine = turnNo
    const m = await call('state')
    let got = null, failed = null
    try { got = await SCREENS[name].load(rest) } catch (e) { failed = e }
    return () => { if (mine !== turnNo || at !== S.at) return; Object.assign(S, { meta: m, digits: m.settings.digits, data: got, failed }); redraw() }
  },
  active(m) { S.active = m.active !== false; peek() },
})

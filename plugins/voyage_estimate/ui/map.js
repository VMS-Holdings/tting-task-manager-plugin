// The route on the sea: a window over the open sheet. Degrees become pixels here; every distance comes from the server.
const TURN = 180 / Math.PI
/** Latitude in Mercator degrees. */
const northing = (lat) => Math.log(Math.tan(Math.PI / 4 + Math.max(-80, Math.min(80, lat)) / 2 / TURN)) * TURN
const latOf = (north) => (2 * Math.atan(Math.exp(north / TURN)) - Math.PI / 2) * TURN
const wrapLon = (lon) => ((lon + 180) % 360 + 360) % 360 - 180
/** The same longitude, on the turn of the globe that is nearest to `by`. */
const nearLon = (lon, by) => lon + 360 * Math.round((by - lon) / 360)
/** The sea areas are switched by these names. North America has a second shape. */
const zoneShape = { north_america: ['north_america', 'north_america_e'] }
const ZOOM = { min: 1.6, max: 160 }
let SEA = null
let LAND_PATH = null
const landPath = () => LAND_PATH ??= LAND.map((r) => { let d = ''; for (let i = 0; i < r.length; i += 2) d += `${i ? 'L' : 'M'}${r[i]} ${-northing(r[i + 1]).toFixed(2)}`; return `${d}Z` }).join('')

async function openMap() {
  const v = S.data, doc = v.doc, body = v.body, can = !!doc && (typeof canEdit === 'function' && S.at.startsWith('voyages') ? canEdit(v) : !v.readonly)
  const want = { via: Object.fromEntries(body.legs.map((l) => [l.id, structuredClone(l.via ?? [])])), zones: { ...body.zones }, route: body.route ?? 'plain' }
  const moved = new Set()
  let began = body
  /** Somebody else changed the route meanwhile: what the person did not touch here follows it, and the rest is worked out again. */
  const again_ = () => {
    const b = S.data.body
    for (const l of b.legs) if (!moved.has(l.id)) want.via[l.id] = structuredClone(l.via ?? [])
    for (const l of [...moved]) if (!b.legs.some((x) => x.id === l)) moved.delete(l)
    for (const z of Object.keys(want.zones)) if (want.zones[z] === began.zones[z]) want.zones[z] = b.zones[z]
    if (want.route === (began.route ?? 'plain')) want.route = b.route ?? 'plain'
    began = b
    say(t('wins.moved'), { ms: 10000 })
    return read()
  }
  let got = null, touched = false, turn = 0, on = null, adding = false, view = null, size = { w: 700, h: 480 }, held = null
  const pane = draw('svg', { role: 'group', 'aria-label': t('map.title'), tabindex: 0 }), side = h('div', { class: 'mapside' }), tools = h('div', { class: 'maptools' })
  const sea = h('div', { class: 'map' }, pane, tools)
  const me = win({ title: t('map.title'), w: Math.round(innerWidth * 0.9), h: Math.round(innerHeight * 0.9), cls: 'mapwin', dirty: () => touched, closed: () => watch.disconnect(), body: h('div', { class: 'mapbox' }, sea, side) })
  const watch = new ResizeObserver(() => { const w = sea.clientWidth, h_ = sea.clientHeight; if (!w || !h_) return; const first = size.w !== w || size.h !== h_; size = { w, h: h_ }; if (first && got && !view?.own) fit(); paint() })
  watch.observe(sea)

  // ---------- reading ----------
  const read = async () => {
    const mine = ++turn
    foot(true)
    try {
      const [a, b] = await Promise.all([SEA ?? call('map.sea'), call('map.route', { doc, legs: Object.fromEntries([...moved].map((id) => [id, { via: want.via[id] }])), zones: want.zones, route: want.route })])
      if (mine !== turn || W.open !== me) return
      SEA = a
      const first = !got
      got = unwrap(b)
      if (first) { on = got.legs[0]?.id ?? null; fit() }
    } catch (e) { if (mine === turn && W.open === me) { sayError(e); if (!got) side.replaceChildren(h('div', { class: 'note poor' }, errorText(e)), btn(t('act.retry'), read)) } } finally { if (mine === turn && W.open === me) { foot(false); if (got) { paint(); list() } } }
  }
  /** A leg over the date line goes on to the next turn of the globe, so that its line does not cross the whole map. */
  const unwrap = (r) => { let by = null; for (const l of r.legs) { l.points = l.points.map(([lat, lon]) => [lat, by = by == null ? lon : nearLon(lon, by)]); const start = l.points[0]?.[1] ?? 0; let z = start; l.zone = (l.zone ?? []).map(([lat, lon]) => [lat, z = nearLon(lon, z)]) } return r }
  const changed = () => { touched = true; read() }

  // ---------- the view ----------
  const X = (lon) => (lon - view.lon) * view.k + size.w / 2, Y = (lat) => (view.north - northing(lat)) * view.k + size.h / 2
  const place = (x, y) => [latOf(view.north - (y - size.h / 2) / view.k), view.lon + (x - size.w / 2) / view.k]
  const clamp = () => { view.k = Math.max(ZOOM.min, Math.min(ZOOM.max, view.k)); const half = size.h / 2 / view.k, most = Math.max(0, northing(80) - half); view.north = Math.max(-most, Math.min(most, view.north)) }
  const fit = () => {
    const all = got.legs.flatMap((l) => l.points)
    if (!all.length) { view = { lon: 100, north: 10, k: ZOOM.min }; return }
    const lon = all.map((p) => p[1]), north = all.map((p) => northing(p[0])), wide = Math.max(...lon) - Math.min(...lon), tall = Math.max(...north) - Math.min(...north)
    view = { lon: (Math.max(...lon) + Math.min(...lon)) / 2, north: (Math.max(...north) + Math.min(...north)) / 2, k: Math.min((size.w - 150) / Math.max(wide, 4), (size.h - 110) / Math.max(tall, 4)) }
    clamp()
  }
  const zoom = (by, x = size.w / 2, y = size.h / 2) => { const k = view.k, k2 = Math.max(ZOOM.min, Math.min(ZOOM.max, k * by)); view.lon += (x - size.w / 2) * (1 / k - 1 / k2); view.north -= (y - size.h / 2) * (1 / k - 1 / k2); Object.assign(view, { k: k2, own: true }); clamp(); paint() }
  const pan = (dx, dy) => { view.lon -= dx / view.k; view.north += dy / view.k; view.own = true; clamp(); paint() }

  // ---------- the points of a leg ----------
  const isVia = (id, [lat, lon]) => want.via[id].findIndex(([a, b]) => Math.abs(a - lat) < 0.01 && Math.abs(wrapLon(b - lon)) < 0.01)
  const setVia = (leg, n, p) => {
    const at = isVia(leg.id, leg.points[n]), to = [Number(p[0].toFixed(3)), Number(wrapLon(p[1]).toFixed(3))]
    if (at >= 0) want.via[leg.id][at] = to
    else want.via[leg.id].splice(leg.points.slice(1, n).filter((q) => isVia(leg.id, q) >= 0).length, 0, to)
    leg.points[n] = p
    held = `${leg.id}:${want.via[leg.id].indexOf(to)}`
    on = leg.id
    moved.add(leg.id)
    changed()
  }
  const dropVia = (leg, n) => { const at = isVia(leg.id, leg.points[n]); if (at < 0) return; want.via[leg.id].splice(at, 1); moved.add(leg.id); pane.focus(); changed() }
  /** A typed point goes where it makes the way least longer. */
  const addVia = (lat, lon) => {
    const leg = got.legs.find((l) => l.id === on)
    if (!leg) return
    const chain = [leg.points[0], ...want.via[on], leg.points.at(-1)].filter(Boolean), far = ([a, b], [c, d]) => Math.hypot(a - c, wrapLon(b - d) * Math.cos((a + c) / 2 / TURN))
    let best = 0, least = Infinity
    for (let i = 0; i < chain.length - 1; i++) { const more = far(chain[i], [lat, lon]) + far([lat, lon], chain[i + 1]) - far(chain[i], chain[i + 1]); if (more < least) { least = more; best = i } }
    want.via[on].splice(best, 0, [lat, lon])
    moved.add(on)
    adding = false
    changed()
  }

  // ---------- drawing ----------
  const line_ = (points) => points.map(([lat, lon], n) => `${n ? 'L' : 'M'}${X(lon).toFixed(1)} ${Y(lat).toFixed(1)}`).join('')
  const turns = () => { const half = size.w / 2 / view.k, out = []; for (let n = Math.floor((view.lon - half + 180) / 360); n <= Math.floor((view.lon + half + 180) / 360); n++) out.push(n * 360); return out }
  function paint() {
    if (!got || !view) return
    const focus = pane.contains(document.activeElement) ? document.activeElement.dataset?.dot : null
    const step_ = [30, 20, 10, 5, 2, 1].find((d) => d * view.k > 70) ?? 30, half = size.w / 2 / view.k, high = size.h / 2 / view.k
    const grid = []
    for (let lon = Math.ceil((view.lon - half) / step_) * step_; lon < view.lon + half; lon += step_) grid.push(`M${X(lon).toFixed(1)} 0V${size.h}`)
    for (let lat = Math.ceil(latOf(view.north - high) / step_) * step_; lat < latOf(view.north + high); lat += step_) grid.push(`M0 ${Y(lat).toFixed(1)}H${size.w}`)
    const zones = Object.keys(want.zones).filter((z) => want.zones[z]).flatMap((z) => (zoneShape[z] ?? [z]).map((shape, n) => ({ z, first: !n, ring: SEA.zones[shape] })).filter((x) => x.ring))
    const boxes = []
    /** Whether a name fits here without lying on another. */
    const room = (x, y, w) => { const b = [x, y - 11, x + w, y + 5]; if (b[2] > size.w - 4 || boxes.some((o) => b[0] < o[2] && b[2] > o[0] && b[1] < o[3] && b[3] > o[1])) return false; boxes.push(b); return true }
    const wide = (s) => [...s].reduce((n, c) => n + (c > '\u1100' ? 12.5 : 7.2), 0)
    const stops = []
    got.legs.forEach((l, n) => { if (!l.points.length) return; if (!n) stops.push([l.from, l.points[0]]); stops.push([l.to, l.points.at(-1)]) })
    const seen = new Set(stops.map(([name]) => name))
    const stopMarks = stops.filter(([name, p], n) => stops.findIndex(([m, q]) => m === name && Math.abs(q[1] - p[1]) < 1) === n).map(([name, [lat, lon]]) => {
      const x = X(lon), y = Y(lat), w = wide(name) + 6, left = !room(x + 10, y + 4, w) && room(x - 10 - w, y + 4, w)
      return [draw('circle', { class: 'call', cx: x, cy: y, r: 5.5 }), draw('text', { class: 'callname', x: x + (left ? -10 : 10), y: y + 4, 'text-anchor': left ? 'end' : 'start' }, name)]
    })
    const others = turns().flatMap((off) => SEA.ports.filter((p) => p.lat != null && !p.hidden && !seen.has(p.name)).map((p) => [p, X(p.lon + off), Y(p.lat)])).filter(([, x, y]) => x > 0 && x < size.w && y > 0 && y < size.h)
      .map(([p, x, y]) => [draw('circle', { class: 'port', cx: x, cy: y, r: 2.5 }), view.k > 9 && room(x + 6, y + 4, wide(p.name)) && draw('text', { class: 'portname', x: x + 6, y: y + 4 }, p.name)])
    const ways = got.legs.map((l) => {
      const calc = v.calc.legs[l.id], inside = []
      l.zone.forEach((p, n) => { const q = l.zone[n - 1]; if (q && Math.hypot(p[0] - q[0], p[1] - q[1]) < 1.5) inside.push(`${line_([q, p])}`) })
      return [draw('path', { class: `way under ${l.id === on ? 'on' : ''}`, d: line_(l.points), onclick: () => { on = l.id; paint(); list() } }), draw('path', { class: `way ${calc && !calc.laden ? 'ballast' : ''}`, d: line_(l.points) }), inside.length > 0 && draw('path', { class: 'way inside', d: inside.join('') })]
    })
    const dots = !can ? [] : got.legs.flatMap((l) => l.points.map((p, n) => {
      if (!n || n === l.points.length - 1) return null
      const at = isVia(l.id, p), mine = at >= 0
      return draw('circle', { class: `dot ${mine ? 'mine' : ''}`, cx: X(p[1]), cy: Y(p[0]), r: mine ? 6 : 4, 'data-dot': mine ? `${l.id}:${at}` : `${l.id}-${n}`, tabindex: mine || l.id === on ? 0 : -1, role: 'button', 'aria-label': t(mine ? 'map.via_name' : 'map.way_name', { port: l.to, lat: num(p[0], 2), lon: num(wrapLon(p[1]), 2) }),
        onpointerdown: (e) => grab(e, l, n), ondblclick: (e) => { e.stopPropagation(); dropVia(l, n) }, onkeydown: (e) => nudge(e, l, n) })
    })).filter(Boolean)
    pane.setAttribute('viewBox', `0 0 ${size.w} ${size.h}`)
    pane.replaceChildren(draw('path', { class: 'grid', d: grid.join('') }),
      ...turns().map((off) => draw('path', { class: 'land', d: landPath(), 'fill-rule': 'evenodd', 'vector-effect': 'non-scaling-stroke', transform: `translate(${X(off)} ${Y(0)}) scale(${view.k})` })),
      ...zones.flatMap(({ z, first, ring }) => turns().map((off) => { const d = `${line_(ring.map(([lat, lon]) => [lat, lon + off]))}Z`, xs = ring.map((p) => X(p[1] + off)), ys = ring.map((p) => Y(p[0])), x = (Math.min(...xs) + Math.max(...xs)) / 2, y = (Math.min(...ys) + Math.max(...ys)) / 2, name = t(`zone.${z}`)
        return draw('g', {}, draw('path', { class: 'zone', d }), first && Math.max(...xs) - Math.min(...xs) > wide(name) + 20 && room(x - wide(name) / 2, y, wide(name)) && draw('text', { class: 'zonename', x, y, 'text-anchor': 'middle' }, name)) })),
      ...others.flat().filter(Boolean), ...ways.flat().filter(Boolean), ...dots, ...stopMarks.flat())
    const to = held ?? focus
    held = null
    if (to) pane.querySelector(`[data-dot="${CSS.escape(to)}"]`)?.focus({ preventScroll: true })
  }
  const spotOf = (e) => { const r = pane.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top] }
  function follow(e, move, up) {
    const [sx, sy] = spotOf(e)
    let last = [sx, sy], far = false
    const go_ = (m) => { const [x, y] = spotOf(m); if (!far && Math.hypot(x - sx, y - sy) < 4) return; far = true; move(x, y, x - last[0], y - last[1]); last = [x, y] }
    const end = (m) => { removeEventListener('pointermove', go_); removeEventListener('pointerup', end); removeEventListener('pointercancel', end); if (far && m.type === 'pointerup') up?.(...spotOf(m)); else if (far) paint() }
    addEventListener('pointermove', go_)
    addEventListener('pointerup', end)
    addEventListener('pointercancel', end)
  }
  function grab(e, leg, n) {
    if (e.button) return
    e.stopPropagation()
    e.preventDefault()
    const was = leg.points[n]
    follow(e, (x, y) => { leg.points[n] = place(x, y); paint() }, (x, y) => { leg.points[n] = was; setVia(leg, n, place(x, y)) })
  }
  function nudge(e, leg, n) {
    const by = { ArrowUp: [0, -8], ArrowDown: [0, 8], ArrowLeft: [-8, 0], ArrowRight: [8, 0] }[e.key]
    if (!by && e.key !== 'Delete' && e.key !== 'Backspace') return
    e.preventDefault()
    e.stopPropagation()
    if (!by) return dropVia(leg, n)
    const [lat, lon] = leg.points[n]
    setVia(leg, n, place(X(lon) + by[0], Y(lat) + by[1]))
  }
  pane.addEventListener('pointerdown', (e) => { if (!e.button && view) follow(e, (x, y, dx, dy) => pan(dx, dy)) })
  pane.addEventListener('wheel', (e) => { e.preventDefault(); if (view) zoom(Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0025)), ...spotOf(e)) }, { passive: false })
  pane.addEventListener('keydown', (e) => {
    const by = { ArrowUp: [0, 60], ArrowDown: [0, -60], ArrowLeft: [60, 0], ArrowRight: [-60, 0] }[e.key]
    if (!view || e.metaKey || e.ctrlKey) return
    if (by) { e.preventDefault(); pan(...by) }
    if (e.key === '+' || e.key === '=') zoom(1.5)
    if (e.key === '-') zoom(1 / 1.5)
  })
  tools.append(icoBtn('plus', t('map.closer'), () => view && zoom(1.5)), icoBtn('minus', t('map.farther'), () => view && zoom(1 / 1.5)), icoBtn('map', t('map.fit'), () => { if (got) { fit(); paint() } }))

  // ---------- the side ----------
  function list() {
    const at = { lat: null, lon: null }, leg = got.legs.find((l) => l.id === on), miles = got.legs.reduce((n, l) => n + l.miles, 0), cheapest = Math.min(...got.routes.map((r) => r.cost ?? Infinity))
    const legRow = (l) => h('button', { type: 'button', 'aria-pressed': l.id === on, 'data-id': `way-${l.id}`, onclick: () => { on = l.id; adding = false; paint(); list() } }, h('span', { class: 'nm' }, h('b', {}, l.to), h('small', { class: 'dim' }, t('map.from', { port: l.from })), l.canals?.map((c) => h('span', { class: 'tag' }, t(`canal.${c}`)))),
      h('span', { class: 'num r' }, l.none ? '—' : t('map.miles', { n: num(l.miles, 0) }), l.zone_miles > 0 && h('small', { class: 'dim' }, t('distances.zone', { n: num(l.zone_miles, 0) }))))
    drawAround(() => side.replaceChildren(...[
      h('section', { id: 'map-legs' }, h('header', {}, h('h2', {}, t('map.legs')), h('span', { class: 'gap' }), h('span', { class: 'num dim' }, t('map.miles', { n: num(miles, 0) }))), h('div', { class: 'lines' }, got.legs.map(legRow)),
        leg?.none && h('div', { class: 'note poor' }, t('note.no_route')), leg?.short && h('p', { class: 'dim hint' }, t('check.short_guess', { port: leg.to })),
        can && leg && (adding ? h('div', { class: 'flds two-up' }, ['lat', 'lon'].map((k) => fieldOf(t(`ports.${k}`), cell({ path: `via-${k}`, value: null, min: null, label: t(`ports.${k}`), cls: 'boxed', ph: k === 'lat' ? '4.00' : '120.00', save: (x) => { at[k] = x } }))), h('div', { class: 'bar all' }, btn(t('act.add'), () => { const { lat, lon } = at; if (lat == null || lon == null) return say(t('bad.empty'), { error: true }); if (Math.abs(lat) > 80 || Math.abs(lon) > 180) return say(t('bad.range'), { error: true }); addVia(lat, lon) }, 'small main', { id: 'via-add' }), btn(t('act.cancel'), () => { adding = false; list() }, 'small quiet')))
          : h('div', { class: 'bar' }, btn([svg('plus', 14), t('map.add_via')], () => { adding = true; list(); byId('map-legs').querySelector('.cell input')?.focus() }, 'small quiet', { id: 'open-via' }), want.via[leg.id].length > 0 && btn(t('map.clear_via'), () => { want.via[leg.id] = []; moved.add(leg.id); changed() }, 'small quiet', { id: 'clear-via' })))),
      h('section', { id: 'map-routes' }, h('header', {}, h('h2', {}, t('map.routes'))), h('div', { class: 'lines ways', role: 'radiogroup', 'aria-label': t('map.routes') }, got.routes.map((r) => h('label', {}, h('input', { type: 'radio', name: 'route', checked: r.key === want.route, disabled: !can, onchange: () => { want.route = r.key; changed() } }),
        h('span', { class: 'nm' }, h('b', {}, t(`route.${r.key}`)), h('small', { class: 'dim num' }, r.zone_miles > 0 ? `${t('map.miles', { n: num(r.miles, 0) })} · ${t('distances.zone', { n: num(r.zone_miles, 0) })}` : t('map.miles', { n: num(r.miles, 0) }))),
        h('span', { class: 'num r' }, num(r.cost, 0), r.cost > cheapest + 0.5 && h('small', { class: 'poor' }, signed(r.cost - cheapest, 0))))))),
      h('section', { id: 'map-zones' }, h('header', {}, h('h2', {}, t('map.zones'))), h('div', { class: 'checks' }, Object.keys(want.zones).map((z) => h('label', {}, h('input', { type: 'checkbox', checked: want.zones[z], disabled: !can, onchange: (e) => { want.zones[z] = e.target.checked; changed() } }), t(`zone.${z}`))))),
      can && h('p', { class: 'dim hint' }, t('map.how')),
    ].filter(Boolean)))
  }
  function foot(wait) {
    me.redraw(null, [wait ? h('span', { class: 'bar', role: 'status', style: 'margin:0' }, spin(), t('map.working')) : h('span', { class: 'dim' }, t('map.not_for_sailing')), h('span', { class: 'gap' }), btn(t(can ? 'act.cancel' : 'act.close'), () => me.close()),
      can && btn(t('act.apply'), () => run(async () => { const r = await change('doc.set', { doc, sets: got.sets }); if (r.conflicts) { for (const c of r.conflicts) CLASH.delete(c.path); redraw(); return again_() } touched = false; me.close(true) }), 'main', { id: 'win-apply', disabled: wait || !touched || !got?.sets?.length })])
  }
  await read()
}

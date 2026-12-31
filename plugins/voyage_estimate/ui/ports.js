// The ports that come with the plugin, the person's own, and the distances it remembers.
const HARBOR = { q: '', show: 'all', most: 60 }
const countryName = (code) => { if (!code) return '—'; try { return new Intl.DisplayNames([lang], { type: 'region' }).of(code) ?? code } catch { return code } }
const angle = (x, plus, minus) => `${num(Math.abs(x), 2)}°${x < 0 ? minus : plus}`
const spot = (p) => p.lat == null || p.lon == null ? '—' : `${angle(p.lat, 'N', 'S')} ${angle(p.lon, 'E', 'W')}`
let COUNTRIES = null
const countries = suggest(async (q) => {
  if (!COUNTRIES) { const abc = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ']; COUNTRIES = abc.flatMap((a) => abc.map((b) => a + b)).map((c) => [c, countryName(c)]).filter(([c, n]) => n !== c) }
  const s = q.toLowerCase()
  return s ? COUNTRIES.filter(([c, n]) => c.toLowerCase() === s || n.toLowerCase().includes(s)) : []
}, ([c, n]) => [n, c], ([c]) => c)
const timeZones = suggest(async (q) => { const s = q.toLowerCase().replace(/ /g, '_'); return s ? Intl.supportedValuesOf('timeZone').filter((z) => z.toLowerCase().includes(s)) : [] }, (z) => [z, ''])

screen('ports', {
  async load() {
    const [p, far] = await Promise.all([call('ports.list', { q: HARBOR.q, mine: HARBOR.show === 'mine', hidden: HARBOR.show === 'hidden', limit: HARBOR.most }), call('distances.list', { q: HARBOR.q })])
    return { ports: p.rows, more: p.more, distances: far.rows }
  },
  draw({ ports: rows, more, distances }) {
    const look = (change) => { Object.assign(HARBOR, change, { most: 60 }); search() }
    const act = (method, args, text = null, back = null) => run(async () => { await call(method, args); await refresh(); if (text) sayGone(text, () => run(async () => { await call(back, args); await refresh() })) })
    return [nav(), h('div', { class: 'scroll fill' }, h('div', { class: 'bar wrap' }, tabbar(['all', 'mine', 'hidden'].map((k) => [k, t(`ports.${k}`)]), HARBOR.show, (show) => look({ show })), h('span', { class: 'gap' }), finder(t('ports.find'), HARBOR.q, (q) => look({ q })), btn([svg('plus'), t('ports.add')], () => openPort(null), 'main', { id: 'new-port' })),
      h('div', { class: 'portside' },
        h('section', {}, h('header', {}, h('h2', {}, t('tab.ports'))), rows.length ? h('div', { class: 'sheet', onscroll: (e) => { const s = e.target; if (more && s.scrollTop + s.clientHeight > s.scrollHeight - 200) { more = false; HARBOR.most += 100; search() } } }, h('table', { class: 'harbors' }, h('thead', {}, h('tr', {}, h('th', {}, t('ports.port')), h('th', {}, t('ports.spot')), h('th', { class: 'wide' }, t('ports.tz')), h('th', { style: 'width:36px' }))),
          h('tbody', {}, rows.map((p) => h('tr', { 'data-id': `port-${p.id ?? p.name}` }, h('td', { class: 'v two' }, p.mine ? h('button', { class: 'link', type: 'button', onclick: () => openPort(p) }, p.name) : h('b', {}, p.name), p.mine && h('span', { class: 'tag mode' }, t('ports.my')), p.zone && h('span', { class: 'tag good' }, t('ports.zone')), h('small', {}, countryName(p.country))), h('td', { class: 'v num' }, spot(p)), h('td', { class: 'v dim wide' }, p.tz || 'UTC'),
            h('td', {}, icoBtn('more', `${p.name}, ${t('ports.menu')}`, (e) => menu(e.currentTarget, p.mine ? [[t('ports.fix'), () => openPort(p), { icon: 'pencil' }], [t('act.delete'), () => act('ports.delete', { id: p.id }, t('ports.gone', { name: p.name }), 'ports.restore'), { icon: 'trash', danger: true }]]
              : [[t(p.hidden ? 'ports.show' : 'ports.hide'), () => act('ports.hide', { name: p.name, hidden: !p.hidden }), { icon: p.hidden ? 'check' : 'x' }]]), { 'aria-haspopup': 'menu' }))))))) : h('p', { class: 'dim none' }, t(HARBOR.q ? 'ports.no_match' : HARBOR.show === 'mine' ? 'ports.none_mine' : 'ports.none_hidden'))),
        h('section', {}, h('header', {}, h('h2', {}, t('distances.title')), h('span', { class: 'gap' }), btn([svg('plus', 14), t('distances.add')], () => openDistance(null), 'small', { id: 'new-distance' })), distances.length ? h('div', { class: 'sheet' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('distances.between')), h('th', { class: 'r' }, t('distances.miles')), h('th', {}, t('distances.at')), h('th', { style: 'width:36px' }))),
          h('tbody', {}, distances.map((x) => h('tr', { 'data-id': `distance-${x.id}` }, h('td', { class: 'v two' }, h('button', { class: 'link', type: 'button', onclick: () => openDistance(x) }, `${x.a} ↔ ${x.b}`), h('small', {}, canalsOf(x.canals))), h('td', { class: 'v r two num' }, num(x.miles, 0), x.zone_miles > 0 && h('small', {}, t('distances.zone', { n: num(x.zone_miles, 0) }))), h('td', { class: 'v dim' }, ago(x.at)),
            h('td', {}, icoBtn('trash', `${x.a} ↔ ${x.b}, ${t('act.delete')}`, () => act('distances.delete', { id: x.id }, t('distances.gone'), 'distances.restore')))))))) : h('p', { class: 'dim none' }, t('distances.empty')))))]
  },
})
const canalsOf = (text) => { const on = String(text ?? '').split(',').filter(Boolean); return on.length ? t('distances.canals', { names: on.map((c) => t(`canal.${c}`)).join(', ') }) : t('distances.no_canal') }
const rowField = (d, path, label, extra = {}) => h('div', { class: 'row' }, h('span', {}, label), slot(d, { path, label, ...extra }))
function openPort(p) {
  const d = draft(p ?? { name: '', country: '', lat: null, lon: null, tz: '', zone: false })
  const me = draftWin({ d, title: p ? p.name : t('ports.add'), w: 480, h: 400,
    keep: () => { const { id, mine, hidden, ...values } = d.now; return call('ports.save', { id: p?.id ?? null, values, old: p }) }, done: () => refresh(),
    body: () => h('div', { class: 'form' }, rowField(d, 'name', t('ports.name'), { kind: 'text' }), rowField(d, 'country', t('ports.country'), { kind: 'text', most: 40, list: countries }), rowField(d, 'lat', t('ports.lat'), { min: null, ph: '35.05' }), rowField(d, 'lon', t('ports.lon'), { min: null, ph: '128.90' }), rowField(d, 'tz', t('ports.tz'), { kind: 'text', list: timeZones, ph: 'Asia/Seoul' }), h('label', { class: 'row' }, h('span', {}, t('ports.zone_port')), h('input', { type: 'checkbox', checked: d.get('zone'), onchange: (e) => d.put('zone', e.target.checked) })), h('p', { class: 'dim' }, t('ports.no_spot'))) })
  me.fresh = !p
}
function openDistance(x) {
  const on = new Set(String(x?.canals ?? 'suez,panama').split(',').filter(Boolean)), d = draft(x ?? { a: '', b: '', canals: 'suez,panama', miles: null, zone_miles: 0 })
  const me = draftWin({ d, title: t(x ? 'distances.fix' : 'distances.add'), w: 480, h: 360,
    keep: () => { const { id, at, ...values } = d.now; return call('distances.save', { id: x?.id ?? null, values, old: x }) }, done: () => refresh(),
    body: () => h('div', { class: 'form' }, rowField(d, 'a', t('distances.a'), { kind: 'text', list: ports }), rowField(d, 'b', t('distances.b'), { kind: 'text', list: ports }), rowField(d, 'miles', t('distances.miles')), rowField(d, 'zone_miles', t('distances.zone_miles')),
      h('div', { class: 'row' }, h('span', {}, t('distances.open_canals')), h('div', { class: 'checks' }, ['suez', 'panama', 'kiel'].map((c) => h('label', {}, h('input', { type: 'checkbox', checked: on.has(c), onchange: (e) => { e.target.checked ? on.add(c) : on.delete(c); d.put('canals', ['suez', 'panama', 'kiel'].filter((k) => on.has(k)).join(',')) } }), t(`canal.${c}`)))))) })
  me.fresh = !x
}

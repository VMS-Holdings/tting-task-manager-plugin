// The first screen, and the numbers a person looks at every morning.
const homeSvg = (tag, props = {}, ...children) => {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag)
  for (const [k, v] of Object.entries(props)) if (v != null) k.startsWith('on') ? node.addEventListener(k.slice(2), v) : node.setAttribute(k, v)
  node.append(...children.flat().filter((c) => c != null))
  return node
}
const homeMonth = (ym) => { const [y, m] = ym.split('-').map(Number); return { from: `${ym}-01`, to: iso(new Date(y, m, 0)) } }
const homeIn = (key, ym) => { const { from, to } = homeMonth(ym); return { all: true, items: [{ key, op: 'between', value: from, value2: to }] } }
const homeSoon = () => ({ all: true, items: [{ key: 'ends', op: 'from', value: S.today }, { all: false, items: [{ key: 'status', op: 'is', value: 'on' }, { key: 'status', op: 'is', value: 'ahead' }] }] })

SCREENS.home = {
  load: () => (S.first ? null : call('home')),
  draw: (d) => (d ? [topBar(t('menu.home'), null, d.sample_review && btn(t('home.sample_review'), () => go('review', { id: d.sample_review }), '', { id: 'open-sample-review', icon: 'scale' })), h('div', { class: 'body home' }, homeBand(d), homeStats(d), h('div', { class: 'two' }, homeFolders(d), homeEnds(d)), h('div', { class: 'two' }, homeTypes(d), homeMonths(d)))] : [topBar(t('menu.home')), homeFirst()]),
  shown(page) {
    const chart = page.querySelector('.homeline')
    if (chart) new ResizeObserver(() => chart.isConnected && chart.fit()).observe(chart)
  },
}

function homeFirst() {
  const box = h('div', { class: 'body homefirst' })
  const light = (on) => (e) => { if (e.dataTransfer?.types.includes('Files')) box.classList.toggle('over', on) }
  box.addEventListener('dragover', light(true))
  box.addEventListener('dragleave', (e) => { if (!box.contains(e.relatedTarget)) box.classList.remove('over') })
  const sample = async (e) => {
    const b = e.currentTarget
    b.disabled = true
    b.prepend(spin())
    if (await act(() => call('sample.load'))) await go('home', {}, { swap: true })
    else { b.disabled = false; b.querySelector('.spin')?.remove() }
  }
  putIn(box, h('div', { class: 'hero' }, homePicture(), h('h2', {}, t('home.first')), h('p', { class: 'sub' }, t('home.first_text')),
    h('div', { class: 'row' }, btn(t('home.first_up'), () => go('intake'), 'main', { id: 'first-up', icon: 'in' }), btn(t('home.first_draft'), () => go('drafts'), '', { id: 'first-draft', icon: 'pen' }), btn(t('home.first_sample'), sample, '', { id: 'first-sample' })),
    h('p', { class: 'tiny' }, t('home.first_kinds'))))
  return box
}
/** A contract whose words turn into a card of dates: what the plugin does, without words. */
function homePicture() {
  const span = h('span', { class: 'heropic', 'aria-hidden': 'true' })
  const line = (x, y, w, c = 'var(--sheet-line)') => `<path d="M${x} ${y}h${w}" stroke="${c}" stroke-width="5" stroke-linecap="round"/>`
  const row = (y, w, c) => `<circle cx="238" cy="${y}" r="4" fill="${c}"/>${line(252, y, w, 'var(--navy-line)')}`
  span.innerHTML = `<svg viewBox="0 0 360 200" width="360" height="200" fill="none"><rect x="62" y="22" width="134" height="168" rx="4" fill="var(--sheet)" stroke="var(--sheet-line)" transform="rotate(-5 129 106)"/><path d="M60 12h108l28 28v148H60z" fill="var(--sheet)" stroke="var(--navy)" stroke-width="2.500" stroke-linejoin="round"/><path d="M168 12v28h28" fill="var(--navy-soft)" stroke="var(--navy)" stroke-width="2.500" stroke-linejoin="round"/>${line(98, 38, 44, 'var(--navy)')}${line(78, 62, 98)}${line(78, 76, 82)}<rect x="72" y="88" width="110" height="18" rx="4" fill="var(--mark)"/>${line(78, 97, 96, 'var(--care)')}${line(78, 120, 98)}${line(78, 134, 58)}<path d="M184 97c18 0 16-9 34-9" stroke="var(--navy)" stroke-width="2" stroke-dasharray="4 4" stroke-linecap="round"/><rect x="220" y="46" width="116" height="100" rx="9" fill="var(--panel)" stroke="var(--navy-line)" stroke-width="2"/>${row(68, 44, 'var(--c2)')}${row(88, 62, 'var(--c1)')}${row(108, 34, 'var(--c3)')}<rect x="284" y="118" width="40" height="17" rx="5" fill="var(--hot)"/><path d="M294 126.500h20" stroke="var(--panel)" stroke-width="4" stroke-linecap="round"/><circle cx="170" cy="164" r="20" fill="var(--sheet)" stroke="var(--seal)" stroke-width="4"/><path d="m161 164 6.500 6.500 11-12.500" stroke="var(--seal)" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/></svg>`
  return span
}

const homeBand = (d) => (d.works || d.wait) > 0 && h('div', { class: 'band' }, svg('renew'),
  h('b', {}, t(d.works && d.wait ? 'home.both' : d.works ? 'home.works' : 'home.wait', { n: d.works || d.wait, m: d.wait })), h('span', { class: 'gap' }),
  d.works > 0 && btn(t('home.go_works'), () => go('renew'), 's', { id: 'home-works' }), d.wait > 0 && btn(t('home.go_wait'), () => go('wait'), 's', { id: 'home-wait' }))

/** A big amount with the currency small beside it. */
function homeMoney(m) {
  const parts = new Intl.NumberFormat(lang, { style: 'currency', currency: m.cur, currencyDisplay: 'narrowSymbol', notation: 'compact', maximumFractionDigits: 1, useGrouping: true }).formatToParts(Number(m.sum))
  return h('b', { title: money(m.sum, m.cur) }, parts.map((p) => (p.type === 'currency' ? h('small', {}, p.value) : p.value)))
}
function homeStats(d) {
  const now = S.today.slice(0, 7)
  const stat = (name, value, open, note) => h('button', { class: 'stat', type: 'button', onclick: open }, h('span', {}, name), value, note && h('small', {}, note))
  const sum = d.money[0]
  return h('div', { class: 'stats' },
    stat(t('home.all'), h('b', {}, comma(d.all)), () => go('list', { filter: null })),
    stat(t('home.signed'), h('b', {}, comma(d.signed)), () => go('list', { filter: homeIn('signed', now) })),
    stat(t('home.ended'), h('b', {}, comma(d.ended)), () => go('list', { filter: homeIn('ends', now) })),
    stat(t('home.money'), sum ? homeMoney(sum) : h('b', { class: 'nosum' }, t('home.no_money')), () => go('list', { filter: homeIn('signed', now) }), d.money_others > 0 && t('home.others', { n: d.money_others })))
}
const homePanel = (title, extra, ...inside) => h('section', { class: 'card panel' }, h('header', {}, h('h3', {}, title), h('span', { class: 'gap' }), extra), ...inside)
const homeNone = (text) => h('div', { class: 'homenone' }, svg('doc', 28), h('p', { class: 'sub' }, text))
function homeFolders(d) {
  const most = Math.max(1, ...d.folders.map((f) => f.n))
  return homePanel(t('home.folders'), null, d.folders.some((f) => f.n) ? h('div', { class: 'bars' }, d.folders.map((f) => h('button', { class: 'bar', type: 'button', title: `${f.name} ${comma(f.n)}`, onclick: () => go('list', f.id ? { folder: f.id, filter: null } : { filter: null }) }, clip(f.name), h('span', { class: 'track' }, h('i', { style: `width:${f.n / most * 100}%` })), h('b', {}, comma(f.n))))) : homeNone(t('home.none')))
}
const homeEnds = (d) => homePanel(t('home.soon'), d.soon_total > 0 && link(t('home.soon_all', { n: d.soon_total }), () => go('list', { filter: homeSoon(), sort: [{ key: 'ends', dir: 'up' }] }), { id: 'home-soon-all' }),
  d.soon.length ? h('table', { class: 'soon' }, h('tbody', {}, d.soon.map((c) => h('tr', { 'data-id': c.id, onclick: () => go('detail', { id: c.id }) },
    h('td', {}, h('button', { type: 'button', class: 'clip', title: c.name, 'data-contract': c.id, onclick: (e) => { e.stopPropagation(); go('detail', { id: c.id }) } }, c.name)), h('td', { class: 'tiny num date' }, c.ends), h('td', { class: 'left' }, dday(c.dleft)))))) : homeNone(t('home.soon_none')))
function homeTypes(d) {
  const all = d.types.reduce((n, x) => n + x.n, 0)
  if (!all) return homePanel(t('home.types'), null, homeNone(t('home.none')))
  const open = (x) => () => go('list', { type: x.id, filter: null })
  let at = -90
  const spot = (deg, r) => `${90 + r * Math.cos(deg * Math.PI / 180)} ${90 + r * Math.sin(deg * Math.PI / 180)}`
  const shown = d.types.filter((x) => x.n > 0)
  const rings = shown.map((x) => {
    const wide = x.n / all * 360, from = at
    at += wide
    const props = { fill: 'none', stroke: `var(--c${x.tone})`, 'stroke-width': 26, class: 'ring', onclick: open(x) }
    const name = homeSvg('title', {}, `${x.name} ${comma(x.n)}`)
    if (shown.length === 1) return homeSvg('circle', { ...props, cx: 90, cy: 90, r: 58 }, name)
    return homeSvg('path', { ...props, d: `M${spot(from, 58)}A58 58 0 ${wide - 2 > 180 ? 1 : 0} 1 ${spot(from + Math.max(1, wide - 2), 58)}` }, name)
  })
  return homePanel(t('home.types'), null, h('div', { class: 'donut' },
    homeSvg('svg', { viewBox: '15 15 150 150', width: 172, height: 172, 'aria-hidden': 'true' }, rings, homeSvg('text', { x: 90, y: 97, 'text-anchor': 'middle', class: 'ringsum' }, comma(all))),
    h('div', { class: 'keys' }, d.types.map((x) => h('button', { type: 'button', class: 'key', onclick: open(x) }, h('i', { style: `background:var(--c${x.tone})` }), clip(x.name), h('b', { class: 'num' }, comma(x.n)))))))
}
function homeMonths(d) {
  const most = Math.max(2, ...d.months.map((m) => m.n)), step = Math.ceil(most / 4), top = Math.ceil(most / step) * step
  const box = h('div', { class: 'homeline' })
  const name = (ym) => new Intl.DateTimeFormat(lang, { month: 'short' }).format(day(ym + '-01'))
  box.fit = () => {
    const w = box.clientWidth, tall = box.clientHeight || 200
    if (!w) return
    const x = (k) => 46 + k * (w - 76) / Math.max(1, d.months.length - 1), y = (n) => tall - 28 - n / top * (tall - 54), road = d.months.map((m, k) => `${x(k)} ${y(m.n)}`).join('L')
    const lines = []
    for (let n = 0; n <= top; n += step) lines.push(homeSvg('path', { d: `M28 ${y(n)}H${w - 6}`, stroke: 'var(--line)' }), homeSvg('text', { x: 18, y: y(n) + 4, 'text-anchor': 'end', class: 'axis' }, comma(n)))
    box.replaceChildren(homeSvg('svg', { width: w, height: tall }, lines, homeSvg('path', { d: `M${road}L${x(d.months.length - 1)} ${y(0)}L${x(0)} ${y(0)}Z`, fill: 'var(--navy-soft)', opacity: 0.75 }), homeSvg('path', { d: `M${road}`, fill: 'none', stroke: 'var(--navy)', 'stroke-width': 2, 'stroke-linejoin': 'round' }),
      d.months.map((m, k) => {
        const open = () => go('list', { filter: homeIn('signed', m.month) })
        return homeSvg('g', { class: 'dotg', role: 'button', tabindex: 0, 'aria-label': `${name(m.month)} ${t('common.count', { n: m.n })}`, onclick: open, onkeydown: (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); open() } } },
          homeSvg('rect', { x: x(k) - 18, y: 0, width: 36, height: tall, fill: 'transparent' }), homeSvg('circle', { cx: x(k), cy: y(m.n), r: 4, fill: 'var(--panel)', stroke: 'var(--navy)', 'stroke-width': 2 }), homeSvg('text', { x: x(k), y: y(m.n) - 10, 'text-anchor': 'middle', class: 'dotn' }, comma(m.n)), homeSvg('text', { x: x(k), y: tall - 6, 'text-anchor': 'middle', class: 'axis' }, name(m.month)))
      })))
  }
  return homePanel(t('home.months'), null, d.months.some((m) => m.n) ? box : homeNone(t('home.months_none')))
}

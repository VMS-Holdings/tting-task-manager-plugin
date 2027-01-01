// The org chart: cards and the lines between them. Where there is no room for branches it is a list.
const CARD = 164, GAP = 14, RISE = 42, EDGE = 14, SHOWN = 8
/** By itself it never gets too small to read; the button fits everything. */
const ZOOM = [0.3, 1.6], READABLE = 0.72
/** With more orgs than this, only the top is open at first. */
const MANY = 40
const isList = () => innerWidth <= 860
let placed = null, centered = false

const chartShell = () => (centered = false, [h('div', { class: 'charts' },
  h('div', { class: 'mid' }, h('div', { id: 'done-strip' }), h('div', { id: 'chart-note' }), h('div', { id: 'no-org' }),
    h('div', { id: 'stagebox' }, h('div', { id: 'stage', tabindex: '-1' }), h('div', { id: 'zoom' }))),
  h('div', { id: 'side' }))])

function drawChartTab() {
  const list = isList()
  byId('stagebox').className = list ? 'listed' : ''
  put('done-strip', W.done && !U.panel && doneBox())
  drawNote()
  drawNoOrg()
  drawTree(list)
  drawZoom(list)
  drawSide()
}
function drawNote() {
  if (S.date === S.today) return put('chart-note')
  const n = S.total - S.total_today
  put('chart-note', h('p', { class: 'atnote', role: 'status' }, h('b', {}, t('date.at', { date: dayText(S.date) })), ' ', n ? t(n > 0 ? 'date.more' : 'date.less', { n: Math.abs(n) }) : t('date.same')))
}
const came = () => tag(t('chart.came'), 'came')
const gone = () => tag(t('chart.gone'), 'gone')
const personBtn = (p, cls = '') => h('button', { type: 'button', class: 'name ' + cls, onclick: (e) => { e.stopPropagation(); openPerson(p.id) } }, p.name)

function drawNoOrg() {
  const rows = [...S.no_org.map((id) => [id, S.no_org_came.includes(id) && came()]), ...S.no_org_gone.map((id) => [id, gone()])]
  if (!rows.length) return put('no-org')
  const some = U.allNoOrg ? rows : rows.slice(0, 12)
  put('no-org', h('div', { class: 'noorg' }, h('b', {}, t('chart.no_org')), h('span', { class: 'num dim' }, t('common.people', { n: S.no_org.length })),
    some.map(([id, mark]) => person(id) && h('span', { class: 'who' }, personBtn(person(id)), mark)),
    rows.length > 12 && link(U.allNoOrg ? t('common.less') : t('chart.more', { n: rows.length - 12 }), () => { U.allNoOrg = !U.allNoOrg; paint('view') }, { id: 'no-org-more' })))
}

// ---------- which orgs ----------
const differs = (o) => o.came.length > 0 || o.gone.length > 0 || !!o.lead_changed
/** Orgs to draw, each with the ones right under it. An org out of use is left out unless someone left it. */
function branches() {
  const shownOrgs = S.orgs.filter((o) => o.id === 1 || o.on || differs(o))
  const here = new Set(shownOrgs.map((o) => o.id)), kids = new Map(shownOrgs.map((o) => [o.id, []]))
  for (const o of shownOrgs) {
    if (o.id === 1) continue
    let up = o.parent
    while (up && !here.has(up)) up = org(up)?.parent
    kids.get(up ?? 1).push(o)
  }
  return { list: shownOrgs, kids }
}
function foldFirst(list, kids) {
  if (!U.folded) U.folded = new Set(list.length > MANY ? list.filter((o) => o.id !== 1 && kids.get(o.id).length).map((o) => o.id) : [])
  if (!U.flash) return
  for (const o of list) if (differs(o)) for (let up = org(o.parent); up; up = org(up.parent)) U.folded.delete(up.id)
}
const countUnder = (id, kids) => kids.get(id).reduce((n, k) => n + 1 + countUnder(k.id, kids), 0)

// ---------- a card ----------
function card(o, { kids, list }) {
  const folded = U.folded.has(o.id), under = kids.get(o.id)
  const others = o.members.filter((id) => id !== o.lead?.id)
  const fresh = new Set(o.came)
  const some = [...others.filter((id) => fresh.has(id)), ...others.filter((id) => !fresh.has(id))].slice(0, SHOWN)
  const row = (id, mark, cls) => { const p = person(id); return p && h('li', { class: cls, 'data-id': 'who' + id }, personBtn(p), p.rank && h('span', { class: 'dim' }, p.rank), p.status === 'leave' && !mark && tag(t('status.leave')), mark) }
  const lead = o.lead
  const node = h('div', { class: 'org' + (differs(o) ? ' changed' : '') + (U.flash && differs(o) ? ' flash' : '') + (U.org === o.id ? ' chosen' : ''), 'data-id': 'org' + o.id, 'data-org': o.id, onclick: () => openOrg(o.id) },
    h('button', { type: 'button', class: 'orgname', 'data-org-open': o.id, 'aria-label': t('chart.open', { org: o.name }), 'aria-pressed': String(U.org === o.id) }, o.name),
    h('p', { class: 'counts num' }, t('chart.counts', { direct: o.direct, total: o.total }), o.leave > 0 && [' ', h('span', { class: 'nowrap' }, '· ' + t('chart.on_leave', { n: o.leave }))]),
    lead ? h('p', { class: 'lead' }, h('span', { class: 'dim' }, person(lead.id)?.post || t('field.lead')), personBtn(lead, 'strong'), person(lead.id)?.rank && h('span', { class: 'dim' }, person(lead.id).rank), lead.leave && tag(t('status.leave')), fresh.has(lead.id) && came(), o.lead_changed && tag(t('chart.new_lead'), 'came'))
      : h('p', { class: 'lead none' }, svg('alert', 13), h('span', {}, t('chart.no_lead')), o.lead_changed && tag(t('chart.new_lead'), 'came')),
    (some.length > 0 || o.gone.length > 0) && h('ul', { class: 'members' }, some.map((id) => row(id, fresh.has(id) && came(), fresh.has(id) ? 'in' : '')),
      others.length > some.length && h('li', { class: 'dim num' }, t('chart.more', { n: others.length - some.length })),
      o.gone.map((id) => row(id, gone(), 'out'))),
    under.length > 0 && h('button', { type: 'button', class: 'fold num', 'data-fold': o.id, 'aria-expanded': String(!folded), 'aria-label': t(folded ? 'chart.unfold' : 'chart.fold', { org: o.name }), title: t(folded ? 'chart.unfold' : 'chart.fold', { org: o.name }), onclick: (e) => { e.stopPropagation(); folded ? U.folded.delete(o.id) : U.folded.add(o.id); paint('view'); whenDrawn(() => showCard(o.id)) } },
      list ? svg(folded ? 'right' : 'down', 15) : folded ? '+' + comma(countUnder(o.id, kids)) : svg('minus', 12)))
  return node
}

// ---------- branches ----------
function drawTree(list) {
  const { list: orgs, kids } = branches()
  foldFirst(orgs, kids)
  const root = orgs.find((o) => o.id === 1)
  const open = (o) => U.folded.has(o.id) ? [] : kids.get(o.id)
  if (list) {
    placed = null
    const item = (o) => h('li', {}, card(o, { kids, list }), open(o).length > 0 && h('ul', {}, open(o).map(item)))
    put('stage', h('ul', { class: 'treelist' }, item(root)))
  } else {
    const nodes = new Map()
    const walk = (o, depth) => { nodes.set(o.id, { o, depth, el: card(o, { kids, list }), under: open(o) }); open(o).forEach((k) => walk(k, depth + 1)) }
    walk(root, 0)
    const canvas = h('div', { class: 'canvas' }, [...nodes.values()].map((n) => n.el))
    put('stage', h('div', { class: 'sizer' }, canvas))
    place(nodes, canvas)
  }
  if (!list && !centered) { centered = true; whenDrawn(() => showCard(1)) }
  if (U.flash) {
    U.flash = false
    const first = orgs.find(differs)
    if (first && !list) whenDrawn(() => showCard(first.id))
  }
}
/** Children stand side by side under the middle of their parent, and every level begins at one height. */
function place(nodes, canvas) {
  const high = []
  for (const n of nodes.values()) { n.h = n.el.offsetHeight; high[n.depth] = Math.max(high[n.depth] ?? 0, n.h) }
  const tops = high.reduce((a, v, i) => [...a, i ? a[i - 1] + high[i - 1] + RISE : EDGE], [])
  const width = (n) => n.w = Math.max(CARD, n.under.reduce((sum, k) => sum + width(nodes.get(k.id)), 0) + GAP * Math.max(0, n.under.length - 1))
  const set = (n, left) => {
    n.x = left + n.w / 2
    n.y = tops[n.depth]
    n.el.style.left = `${n.x - CARD / 2}px`
    n.el.style.top = `${n.y}px`
    const kids = n.under.map((k) => nodes.get(k.id))
    let at = left + (n.w - kids.reduce((s, k) => s + k.w, 0) - GAP * Math.max(0, kids.length - 1)) / 2
    for (const k of kids) { set(k, at); at += k.w + GAP }
  }
  const root = nodes.get(1)
  width(root)
  set(root, EDGE)
  const w = root.w + EDGE * 2, tall = tops.at(-1) + high.at(-1) + EDGE + 10
  const lines = [...nodes.values()].flatMap((n) => n.under.map((k) => line(n, nodes.get(k.id), tops[n.depth + 1])))
  const space = document.createElement('span')
  space.innerHTML = `<svg class="lines" width="${w}" height="${tall}" aria-hidden="true"><path d="${lines.join('')}"/></svg>`
  canvas.prepend(space.firstChild)
  canvas.style.width = `${w}px`
  canvas.style.height = `${tall}px`
  placed = { w, h: tall, nodes, canvas }
  scale()
}
function line(a, b, top) {
  const y = top - RISE / 2, r = Math.min(8, Math.abs(b.x - a.x) / 2)
  if (r < 1) return `M${a.x} ${a.y + a.h}V${b.y}`
  const s = b.x > a.x ? 1 : -1
  return `M${a.x} ${a.y + a.h}V${y - r}Q${a.x} ${y} ${a.x + r * s} ${y}H${b.x - r * s}Q${b.x} ${y} ${b.x} ${y + r}V${b.y}`
}
const fitTo = (least) => {
  const s = byId('stage')
  return Math.max(least, Math.min(1, s.clientWidth / placed.w, (s.clientHeight - ZOOMBAR) / placed.h))
}
/** Room under the chart for the zoom buttons. */
const ZOOMBAR = 46
const scaleNow = () => U.zoom > 0 ? U.zoom : fitTo(U.zoom ? ZOOM[0] : READABLE)
function scale() {
  if (!placed || !byId('stage')) return
  const k = scaleNow()
  placed.canvas.style.transform = `scale(${k})`
  placed.canvas.style.setProperty('--k', k)
  const sizer = placed.canvas.parentNode
  sizer.style.width = `${placed.w * k}px`
  sizer.style.height = `${placed.h * k}px`
}
const watch = new ResizeObserver(() => { if (byId('stage') && !(U.zoom > 0)) scale() })
function drawZoom(list) {
  watch.disconnect()
  if (!list) watch.observe(byId('stage'))
  const zoom = (by) => { U.zoom = Math.min(ZOOM[1], Math.max(ZOOM[0], scaleNow() * by)); scale(); paint('view') }
  put('zoom',
    !list && [icoBtn('minus', t('chart.smaller'), () => zoom(1 / 1.2), { id: 'zoom-out' }), icoBtn('plus', t('chart.bigger'), () => zoom(1.2), { id: 'zoom-in' }),
      btn(t('chart.fit'), () => { U.zoom = 'fit'; paint('view'); whenDrawn(() => showCard(1)) }, 'small quiet', { id: 'zoom-fit', 'aria-pressed': String(!(U.zoom > 0)) })],
    U.folded?.size > 0 && btn(t('chart.expand'), () => { U.folded = new Set(); paint('view'); whenDrawn(() => showCard(1)) }, 'small quiet', { id: 'expand' }))
}
/** Brings a card into the middle when a part of it is out of sight. */
function showCard(id) {
  const el = document.querySelector(`[data-org="${id}"]`), s = byId('stage')
  if (!el || !s || isList()) return
  const a = el.getBoundingClientRect(), b = s.getBoundingClientRect()
  if (a.left >= b.left && a.right <= b.right && a.top >= b.top && a.bottom <= b.bottom) return
  s.scrollBy({ left: a.left + a.width / 2 - b.left - b.width / 2, top: a.top + a.height / 2 - b.top - b.height / 2 })
}

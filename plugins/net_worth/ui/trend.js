// The records over time, and what the difference between two of them is made of.
const METRICS = ['net', 'assets', 'loans', 'gain']
function drawTrend() {
  put('body', chartCard(), changeCard())
  drawChart()
}

// ---------- the line ----------
const SVG = 'http://www.w3.org/2000/svg'
function s(tag, props, ...children) {
  const el = document.createElementNS(SVG, tag)
  for (const [k, v] of Object.entries(props)) if (v != null) el.setAttribute(k, v)
  el.append(...children.flat().filter((c) => c != null && c !== false))
  return el
}
const sizer = new ResizeObserver(([e]) => { if (Math.round(e.contentRect.width) !== U.chartWidth) drawChart() })
function chartCard() {
  const one = S.records.length < 2
  sizer.disconnect()
  const plot = !one && h('div', { id: 'chart' })
  if (plot) sizer.observe(plot)
  return h('section', { class: 'card trend' },
    h('header', {}, h('h2', {}, t('trend.title')), !one && tabset(t('trend.title'), U.metric, METRICS.map((m) => [m, t('trend.' + m)]), (v) => { U.metric = v; still(drawTrend) }, (v) => 'metric-' + v)),
    one ? h('p', { class: 'empty' }, t('trend.one')) : plot,
    S.records.length > 0 && h('button', { class: 'unfold', type: 'button', id: 'records', 'aria-expanded': String(U.table), onclick: () => { U.table = !U.table; still(drawTrend) } }, svg('open', 14), t(U.table ? 'trend.table_close' : 'trend.table')),
    U.table && recordTable())
}
/** Three or four round numbers between the two ends. */
function ticksOf(lo, hi) {
  const raw = (hi - lo) / 4, ten = 10 ** Math.floor(Math.log10(raw))
  for (const step of [1, 2, 2.5, 5, 10, 20].map((k) => k * ten)) {
    const first = Math.ceil(lo / step), n = Math.floor(hi / step) - first + 1
    if (n <= 4) return Array.from({ length: n }, (_, i) => (first + i) * step)
  }
  return []
}
const HIGH = 230
function drawChart() {
  const plot = byId('chart')
  if (!plot) return
  const width = U.chartWidth = Math.round(plot.clientWidth), key = U.metric, name = t('trend.' + key)
  const rows = S.records.filter((r) => r[key] != null)
  if (!rows.length) return plot.replaceChildren(h('p', { class: 'empty' }, t('sum.gain_none')))
  const values = rows.map((r) => r[key]), min = Math.min(...values), max = Math.max(...values)
  const room = (max - min) * 0.14 || Math.abs(max) * 0.05 || 1, lo = min - room, hi = max + room
  const ticks = ticksOf(lo, hi)
  let texts
  for (const digits of [1, 2, 3]) { texts = ticks.map((v) => money(v, { compact: digits })); if (new Set(texts).size === texts.length) break }
  texts = texts.map((x) => veil(x))

  const probe = document.createElement('canvas').getContext('2d')
  probe.font = `12px ${getComputedStyle(document.body).fontFamily}`
  const wide = (text) => probe.measureText(text).width
  const left = Math.ceil(Math.max(...texts.map(wide))) + 14, right = 28, top = 14, bottom = 30
  const from = dateOf(rows[0].date).getTime(), span = dateOf(rows.at(-1).date).getTime() - from
  const x = (day) => span ? left + (dateOf(day).getTime() - from) / span * (width - left - right) : left + (width - left - right) / 2
  const y = (v) => top + (hi - v) / (hi - lo) * (HIGH - top - bottom)
  const points = rows.map((r) => ({ r, x: x(r.date), y: y(r[key]) }))

  const c = S.changes, ends = c ? [c.a, c.b] : []
  const band = c && ends.every((d) => rows.some((r) => r.date === d)) && s('rect', { class: 'band', x: x(c.a), y: top, width: x(c.b) - x(c.a), height: HIGH - top - bottom })
  // Dates that would run into the next one are left out, from the last back.
  const dates = []
  for (const p of [...points].reverse()) {
    const text = dayText(p.r.date), half = wide(text) / 2, at = Math.min(width - half, Math.max(half, p.x))
    if (!dates.length || at + half + 12 < dates.at(-1).at - dates.at(-1).half) dates.push({ text, at, half })
  }

  const tip = h('div', { class: 'tip', hidden: true, 'aria-hidden': 'true' })
  const mark = s('line', { class: 'mark', y1: top, y2: HIGH - bottom, visibility: 'hidden' })
  const tell = (p) => {
    dots.forEach((d) => d.classList.toggle('on', p != null && d === dots[points.indexOf(p)]))
    tip.hidden = !p
    mark.setAttribute('visibility', p ? 'visible' : 'hidden')
    if (!p) return
    mark.setAttribute('x1', p.x)
    mark.setAttribute('x2', p.x)
    tip.replaceChildren(h('span', {}, dayText(p.r.date)), h('b', {}, shown(p.r[key])))
    const half = tip.offsetWidth / 2, above = p.y - tip.offsetHeight - 12
    tip.style.left = `${Math.min(width - half, Math.max(half, p.x))}px`
    tip.style.top = `${above < 0 ? p.y + 14 : above}px`
  }
  // One stop for the Tab key: the arrows go from point to point.
  const dots = points.map((p, i) => s('circle', { class: 'dot' + (ends.includes(p.r.date) ? ' end' : ''), cx: p.x, cy: p.y, r: ends.includes(p.r.date) ? 5 : 4, tabindex: i === points.length - 1 ? 0 : -1, role: 'img', 'aria-label': `${dayText(p.r.date)}, ${name} ${shown(p.r[key])}`, 'data-id': p.r.date, 'data-key': 'dot-' + p.r.date }))
  dots.forEach((d, i) => {
    d.addEventListener('focus', () => tell(points[i]))
    d.addEventListener('blur', () => tell(null))
    d.addEventListener('keydown', (e) => {
      const to = { ArrowLeft: i - 1, ArrowRight: i + 1, Home: 0, End: dots.length - 1 }[e.key]
      if (to == null) return
      e.preventDefault()
      if (!dots[to]) return
      d.setAttribute('tabindex', -1)
      dots[to].setAttribute('tabindex', 0)
      dots[to].focus()
    })
  })
  const view = s('svg', { width, height: HIGH, viewBox: `0 0 ${width} ${HIGH}`, role: 'group', 'aria-label': t('trend.chart', { name, from: dayText(rows[0].date), to: dayText(rows.at(-1).date) }) },
    band,
    ticks.map((v, i) => [s('line', { class: v === 0 ? 'grid zero' : 'grid', x1: left, x2: width - 8, y1: y(v), y2: y(v) }), s('text', { class: 'scale', x: left - 10, y: y(v) + 4, 'text-anchor': 'end' }, texts[i])]).flat(),
    mark,
    points.length > 1 && s('polyline', { class: 'path', points: points.map((p) => `${p.x},${p.y}`).join(' ') }),
    dots,
    dates.map((d) => s('text', { class: 'scale', x: d.at, y: HIGH - 8, 'text-anchor': 'middle' }, d.text)))
  view.addEventListener('pointermove', (e) => {
    const at = e.clientX - view.getBoundingClientRect().left
    tell(points.reduce((a, b) => Math.abs(b.x - at) < Math.abs(a.x - at) ? b : a))
  })
  view.addEventListener('pointerleave', () => tell(null))
  plot.replaceChildren(view, tip)
}

function recordTable() {
  const last = S.records.at(-1).date
  const cell = (v, how) => h('td', { class: 'num' }, v == null ? '-' : shown(v, how))
  return h('div', { class: 'scroll', tabindex: '0', role: 'group', 'aria-label': t('trend.table') }, h('table', { id: 'record-table' },
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('trend.date')), METRICS.map((m) => h('th', { scope: 'col', class: 'num' }, t('trend.' + m))), h('td'))),
    h('tbody', {}, [...S.records].reverse().map((r) => h('tr', { 'data-id': r.date }, h('th', { scope: 'row' }, dayText(r.date)), cell(r.net), cell(r.assets), cell(r.loans), cell(r.gain, { sign: true }),
      h('td', { class: 'num' }, r.date !== last && btn(t('trend.delete'), () => dropRecord(r.date), 'small quiet', { 'data-key': 'record-' + r.date, 'aria-label': `${t('trend.delete')}: ${dayText(r.date)}` })))))))
}
const dropRecord = once(async (date) => {
  if (!await confirmAsk(t('trend.delete_title'), t('trend.delete_body', { date: dayText(date) }), t('trend.delete'), true)) return
  await run(async () => {
    await call('record.delete', { date })
    U.a = U.b = null
    say(t('trend.deleted'))
  })
})

// ---------- the difference ----------
function changeCard() {
  const c = S.changes
  if (!c) return h('section', { class: 'card changes', id: 'changes' }, h('h2', {}, t('change.title')), h('p', { class: 'empty' }, t('change.one')))
  const days = S.records.map((r) => r.date), opts = (list) => list.map((d) => [d, dayText(d)]).reverse()
  const pick = (a, b) => { U.a = a; U.b = b; load() }
  const top = Math.max(1, ...c.parts.map((p) => Math.abs(p.sum)), ...c.parts.flatMap((p) => p.rows.map((r) => Math.abs(r.sum))))
  return h('section', { class: 'card changes', id: 'changes' },
    h('header', {}, h('h2', {}, t('change.title')), h('div', { class: 'ends' },
      select(c.a, opts(days.filter((d) => d < c.b)), (v) => pick(v, c.b), { id: 'from', 'aria-label': t('change.from') }), h('span', { 'aria-hidden': 'true' }, '→'),
      // With a later end that is not after the start, the start is chosen again.
      select(c.b, opts(days.slice(1)), (v) => pick(c.a < v ? c.a : null, v), { id: 'to', 'aria-label': t('change.to') }))),
    h('div', { class: 'diff' }, h('strong', { class: upDown(c.diff) }, t('change.sum', { date: dayText(c.a), amount: shown(c.diff, { sign: true }) }), c.pct != null && ` (${percent(c.pct, 1, true)})`),
      h('span', { class: 'sub' }, `${shown(c.a_net)} → ${shown(c.b_net)}`)),
    h('div', { class: 'split' },
      h('div', { class: 'parts' }, c.parts.length ? c.parts.map((p) => partOf(p, top)) : h('p', { class: 'empty' }, t('change.nothing')), fromBudget(c)),
      lookBox()))
}
const budgetOf = (c) => c && U.budget?.a === c.a && U.budget.b === c.b ? U.budget.budget : null
/** What the Household budget plugin has for the same days. It stands under the parts and is none of them. */
function fromBudget(c) {
  const b = budgetOf(c)
  if (!b) return null
  const row = (name, n, how, cls = '') => h('div', {}, h('dt', {}, name), h('dd', { class: 'num ' + cls }, shown(n, how)))
  return h('section', { class: 'budget', id: 'budget', 'aria-label': t('budget.title') },
    h('header', {}, h('b', {}, t('budget.title')), h('span', { class: 'sub' }, t('budget.days', { from: dayText(b.from), to: dayText(b.to) }))),
    h('dl', {}, row(t('budget.income'), b.income), row(t('budget.expense'), b.expense), row(t(leftKey(b.left)), Math.abs(b.left), {}, upDown(b.left))),
    h('p', { class: 'hint' }, t('budget.note'), b.read_on && ` ${t('budget.read', { date: dayText(b.read_on) })}`))
}
const leftKey = (n) => n < 0 ? 'budget.over' : 'budget.left'
/** Zero is in the middle: to the right when the net worth grew by it, to the left when it shrank. */
const swing = (n, top) => h('span', { class: 'swing ' + upDown(n), 'aria-hidden': 'true' }, n !== 0 && h('i', { style: `width:${Math.max(0.8, Math.abs(n) / top * 50)}%` }))
function partOf(p, top) {
  const open = U.parts.has(p.kind)
  return h('div', { class: 'partbox', 'data-id': p.kind },
    h('button', { class: 'part', type: 'button', 'data-part': p.kind, 'data-key': 'part-' + p.kind, 'aria-expanded': String(open), onclick: () => { open ? U.parts.delete(p.kind) : U.parts.add(p.kind); still(drawTrend) } },
      svg('open', 14), h('span', { class: 'who' }, h('b', {}, t('change.' + p.kind)), h('span', { class: 'hint' }, t(`change.${p.kind}_hint`))),
      swing(p.sum, top), h('span', { class: 'num ' + upDown(p.sum) }, shown(p.sum, { sign: true }))),
    p.unsplit && h('p', { class: 'hint unsplit' }, t('change.unsplit')),
    open && h('ul', {}, p.rows.map((r) => h('li', {}, h('span', { class: 'who' }, r.name, r.how && h('span', { class: 'tag' }, t('change.' + r.how)), r.place && h('span', { class: 'sub' }, r.place)),
      swing(r.sum, top), h('span', { class: 'num' }, shown(r.sum, { sign: true }))))))
}

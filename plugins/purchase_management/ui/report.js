// What was bought: one value, one way of putting it together, one graph and the same numbers as a table.
const REPORT = { value: 'net', by: 'month', span: 'm12', from: '', to: '', look: 'bar', sum: false, at: null }
const BY = ['day', 'week', 'month', 'vendor', 'item', 'category', 'buyer']
const isTime = (by) => ['day', 'week', 'month'].includes(by)
const monthStart = (d, back) => { const x = dayOf(`${d.slice(0, 7)}-01`); x.setUTCMonth(x.getUTCMonth() - back); return x.toISOString().slice(0, 10) }
function reportDays(today) {
  const year = Number(today.slice(0, 4))
  return { d30: [addDays(today, -29), today], m3: [monthStart(today, 2), today], m12: [monthStart(today, 11), today], year: [`${year}-01-01`, today], last: [`${year - 1}-01-01`, `${year - 1}-12-31`] }[REPORT.span] ?? [REPORT.from || monthStart(today, 11), REPORT.to || today]
}
const reportValue = (value, n) => (value === 'qty' ? fmt.qty(n) : value === 'count' ? comma(n) : fmt.money(n))
const reportScale = (value) => (value === 'qty' ? 1000 : value === 'count' ? 1 : 10 ** S.digits)
function reportLabel(r, short) {
  if (/^\d{4}-\d{2}$/.test(r.key)) return new Intl.DateTimeFormat(lang, { month: 'short', year: short && r.key.slice(0, 4) === S.today.slice(0, 4) && !r.key.endsWith('-01') ? undefined : 'numeric', timeZone: 'UTC' }).format(dayOf(`${r.key}-01`))
  if (/^\d{4}-\d{2}-\d{2}$/.test(r.key)) return fmt.day(r.key)
  return r.label || t('report.unnamed')
}
function sv(tag, props = {}, ...children) {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag)
  for (const [k, v] of Object.entries(props)) if (v != null) node.setAttribute(k, v)
  node.append(...children.flat(Infinity).filter((c) => c != null && c !== false))
  return node
}
/** Round steps from the lowest to the highest value, 0 among them. */
function ticks(low, high) {
  const rough = (high - low) / 4 || 1, power = 10 ** Math.floor(Math.log10(rough))
  const step = [1, 2, 2.5, 5, 10].find((s) => s * power >= rough) * power
  const out = []
  for (let n = Math.floor(low / step); n * step < high + step * 0.999; n++) out.push(n * step)
  return out
}

/** Bars or a line. One stop for the keyboard: the arrows go from value to value, and the value shows beside the mark. */
function plot(d, rows, width) {
  const H = 280, top = 14, bottom = 30, scale = reportScale(d.value)
  const values = rows.map((r) => r.value / scale)
  const steps = ticks(Math.min(0, ...values), Math.max(0, ...values)), low = steps[0], high = steps.at(-1)
  const words = steps.map((n) => new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 1 }).format(n))
  const left = Math.max(...words.map((w) => w.length)) * 8 + 14, room = (width - left - 8) / rows.length
  const y = (n) => top + (H - top - bottom) * (1 - (n - low) / (high - low)), x = (i) => left + room * (i + 0.5)
  const thick = Math.max(1, Math.min(48, room - Math.max(1, Math.min(24, room * 0.3))))
  const every = Math.ceil(((isTime(d.by) ? 62 : 84) + 8) / room)
  const tip = h('div', { class: 'tip', 'aria-live': 'polite', hidden: true }), mark = sv('line', { class: 'cross', y1: top, y2: H - bottom, visibility: 'hidden' })
  let at = -1
  const point = (i) => {
    at = i
    tip.hidden = i < 0
    mark.setAttribute('visibility', i < 0 ? 'hidden' : 'visible')
    svgNode.querySelectorAll('.at').forEach((e) => e.classList.remove('at'))
    if (i < 0) return
    svgNode.querySelector(`[data-n="${i}"]`)?.classList.add('at')
    for (const k of ['x1', 'x2']) mark.setAttribute(k, x(i))
    tip.replaceChildren(h('b', {}, reportValue(d.value, rows[i].value)), h('span', {}, `${reportLabel(rows[i])} · ${t('report.orders_n', { n: rows[i].n })}`))
    tip.style.left = `${Math.max(0, Math.min(x(i) - tip.offsetWidth / 2, width - tip.offsetWidth))}px`
    tip.style.top = `${Math.max(0, y(Math.max(values[i], 0)) - tip.offsetHeight - 10)}px`
  }
  const near = (e) => Math.max(0, Math.min(rows.length - 1, Math.floor((e.clientX - svgNode.getBoundingClientRect().left - left) / room)))
  const bar = (n, i) => {
    const from = y(0), to = y(n), size = Math.abs(from - to), r = Math.min(4, thick / 2, size), up = n >= 0 ? 1 : -1, l = x(i) - thick / 2
    return n !== 0 && sv('path', { class: 'bar1', 'data-n': i, d: `M${l} ${from}V${to + r * up}q0 ${-r * up} ${r} ${-r * up}h${thick - 2 * r}q${r} 0 ${r} ${r * up}V${from}z` })
  }
  const svgNode = sv('svg', { class: 'chart', viewBox: `0 0 ${width} ${H}`, height: H, 'aria-hidden': 'true' },
    steps.map((n, i) => [sv('line', { class: n === 0 ? 'zero-line' : 'grid', x1: left, x2: width, y1: y(n), y2: y(n) }), sv('text', { x: left - 8, y: y(n) + 4, 'text-anchor': 'end' }, words[i])]), mark,
    REPORT.look === 'line' ? [sv('path', { class: 'line1', d: values.map((n, i) => `${i ? 'L' : 'M'}${x(i)} ${y(n)}`).join('') }), rows.length <= 62 && values.map((n, i) => sv('circle', { class: 'dot', 'data-n': i, cx: x(i), cy: y(n), r: 4 }))] : values.map(bar),
    rows.map((r, i) => i % every === 0 && (() => {
      const text = reportLabel(r, true), most = Math.floor(room * every / 11)
      const edge = x(i) + 34 > width
      return sv('text', { x: edge ? width : x(i), y: H - 10, 'text-anchor': edge ? 'end' : 'middle' }, !isTime(d.by) && text.length > most ? `${text.slice(0, Math.max(1, most - 1))}…` : text)
    })()))
  return h('div', {
    class: 'plot', id: 'report-plot', tabindex: 0, role: 'group', 'aria-label': t('report.graph', { value: t(`report.value_${d.value}`) }), onmousemove: (e) => point(near(e)), onmouseleave: () => point(-1), onfocus: () => at < 0 && point(rows.length - 1), onblur: () => point(-1),
    onkeydown: (e) => { const to = { ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: rows.length - 1 }[e.key]; if (to != null) { e.preventDefault(); point(Math.max(0, Math.min(rows.length - 1, to))) } },
  }, svgNode, tip)
}
/** What part of the whole each has. After the sixth the rest is one part. */
function shares(d) {
  const rows = d.rows.filter((r) => r.value > 0).sort((a, b) => b.value - a.value), all = rows.reduce((n, r) => n + r.value, 0)
  const rest = rows.slice(6)
  const parts = [...rows.slice(0, 6).map((r, i) => ({ name: reportLabel(r), value: r.value, look: `s${i + 1}` })), ...(rest.length ? [{ name: t('report.rest', { n: rest.length }), value: rest.reduce((n, r) => n + r.value, 0), look: 's0' }] : [])]
  let from = 0
  const spot = (part, r) => `${100 + r * Math.sin(part * 2 * Math.PI)} ${100 - r * Math.cos(part * 2 * Math.PI)}`
  const light = (i) => (e) => e.currentTarget.closest('.shares').querySelectorAll('[data-n]').forEach((x) => x.classList.toggle('faded', i >= 0 && x.dataset.n !== String(i)))
  const arcs = parts.map((p, i) => {
    const a = from, b = (from += p.value / all), big = b - a > 0.5 ? 1 : 0
    const node = sv('path', { class: p.look, 'data-n': i, 'fill-rule': 'evenodd', d: b - a > 0.9999 ? 'M100 4a96 96 0 1 1 -.01 0zM100 44a56 56 0 1 0 .01 0z' : `M${spot(a, 96)}A96 96 0 ${big} 1 ${spot(b, 96)}L${spot(b, 56)}A56 56 0 ${big} 0 ${spot(a, 56)}z` })
    node.addEventListener('mouseenter', light(i))
    node.addEventListener('mouseleave', light(-1))
    return node
  })
  return h('div', { class: 'shares' }, h('div', { class: 'ring' }, sv('svg', { viewBox: '0 0 200 200', 'aria-hidden': 'true' }, arcs), h('div', { class: 'middle' }, h('span', { class: 'hint' }, t(`report.value_${d.value}`)), h('b', {}, reportValue(d.value, all)))),
    h('ul', { class: 'legend' }, parts.map((p, i) => h('li', { 'data-n': i, onmouseenter: light(i), onmouseleave: light(-1) }, h('i', { class: p.look }), h('span', { class: 'clip', title: p.name }, p.name), h('b', {}, fmt.rate(Math.round(p.value / all * 1000) * 10)), h('span', { class: 'num' }, reportValue(d.value, p.value))))))
}

SCREENS.report = {
  async read() {
    const [from, to] = reportDays(S?.today ?? (await call('state')).today)
    return { from, to, ...await call('report.get', { value: REPORT.value, by: REPORT.by, from, to }) }
  },
  draw(d) {
    const set = (more) => { Object.assign(REPORT, more); reload() }
    const choose = (id, label, keys, now, key, change) => h('select', { id, 'aria-label': label, class: 'fit', onchange: (e) => change(e.target.value) }, keys.map((k) => h('option', { value: k, selected: k === now }, t(`report.${key}_${k}`))))
    const own = REPORT.span === 'own', time = isTime(d.by), bought = d.rows.some((r) => r.value)
    const day = (which) => h('input', { type: 'date', id: `report-${which}`, value: d[which], 'aria-label': t(`report.${which}`), style: 'width:140px', onchange: (e) => {
      const next = { from: d.from, to: d.to, [which]: e.target.value }
      if (!next.from || !next.to || next.from > next.to) { e.target.value = d[which]; return say(t('report.days_wrong'), { error: true }) }
      set(next)
    } })
    let sum = 0
    const rows = REPORT.sum && time ? d.rows.map((r) => ({ ...r, value: (sum += r.value) })) : d.rows
    const graph = () => (REPORT.look === 'share' ? shares(d) : plot(d, rows, Math.max(300, byId('page').clientWidth - (innerWidth < 600 ? 40 : 64))))
    const listed = time ? (d.rows.length > 31 ? d.rows.filter((r) => r.value || r.n) : d.rows) : [...d.rows].sort((a, b) => b.value - a.value)
    return [
      h('div', { class: 'bar' }, h('h1', {}, t('tabs.report')), choose('report-value', t('report.value'), ['net', 'total', 'qty', 'count'], d.value, 'value', (v) => set({ value: v })),
        choose('report-span', t('report.span'), ['d30', 'm3', 'm12', 'year', 'last', 'own'], REPORT.span, 'span', (v) => set({ span: v, from: d.from, to: d.to })), own && [day('from'), h('span', { 'aria-hidden': 'true' }, '~'), day('to')],
        choose('report-by', t('report.by'), BY, d.by, 'by', (v) => set({ by: v })), h('span', { class: 'gap' }),
        time && REPORT.look !== 'share' && h('label', { class: 'pair' }, h('input', { type: 'checkbox', id: 'report-sum', checked: REPORT.sum, onchange: (e) => { REPORT.sum = e.target.checked; show() } }), t('report.running')),
        seg(['bar', 'line', 'share'].map((k) => [k, t(`report.look_${k}`), { id: `report-${k}` }]), REPORT.look, (v) => { REPORT.look = v; show() }, t('report.look'))),
      !bought ? emptyState(t('report.empty'), t('report.empty_body'), [S.empty ? btn(t('sample.load'), (e) => loadSample(e.currentTarget), 'fill', { id: 'load-sample' }) : btn(t('receipts.to_orders'), () => go('orders'))]) : [
        h('div', { class: 'box graph' }, graph()),
        h('div', { class: 'box', style: 'margin-top:12px' }, h('table', { class: 'tbl' }, h('thead', {}, h('tr', {}, h('th', {}, t(`report.by_${d.by}`)), h('th', { class: 'num' }, t(`report.value_${d.value}`)), h('th', { class: 'num' }, t('report.share')), d.value !== 'count' && h('th', { class: 'num' }, t('report.value_count')))),
          h('tbody', {}, listed.map((r) => h('tr', { 'data-id': r.key || 'none' }, h('td', { class: 'name' }, h('span', { class: 'two' }, reportLabel(r))), h('td', { class: 'num' + (r.value ? '' : ' zero') }, reportValue(d.value, r.value)), h('td', { class: 'num' + (r.value ? '' : ' zero') }, d.sum ? fmt.rate(Math.round(r.value / d.sum * 1000) * 10) : '-'), d.value !== 'count' && h('td', { class: 'num' + (r.n ? '' : ' zero') }, comma(r.n))))),
          h('tfoot', {}, h('tr', {}, h('td', {}, t('report.all')), h('td', { class: 'num' }, reportValue(d.value, d.sum)), h('td', {}), d.value !== 'count' && h('td', {})))))],
    ]
  },
}
let graphTimer
addEventListener('resize', () => { clearTimeout(graphTimer); graphTimer = setTimeout(() => { if (S && U.at === 'report' && U.data?.at === 'report') drawAround(show) }, 120) })

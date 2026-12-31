// Reports: how long machines run between breakdowns, how long repairs take, and what stops them.
const RP = { span: 'months6', from: null, to: null, asset: [], location: [], criticality: [], data: null, key: null, table: new Set(), sort: 'unplanned', reason: null }
const monthText = (m) => new Intl.DateTimeFormat(lang, { month: 'short' }).format(dateOf(m + '-01'))
function reportSpan() {
  const to = new Date(), from = new Date()
  if (RP.span === 'own') return [RP.from ?? ymd(to), RP.to ?? ymd(to)]
  if (RP.span === 'days30') from.setDate(from.getDate() - 29)
  else { from.setDate(1); from.setMonth(from.getMonth() - (RP.span === 'year' ? 11 : 5)) }
  return [ymd(from), ymd(to)]
}
async function readReport() {
  const [from, to] = reportSpan()
  const ask = { from, to, asset: RP.asset, location: RP.location, criticality: RP.criticality }, key = JSON.stringify([ask, S.rev])
  if (RP.key === key) return
  RP.key = key
  try { const data = await call('report', ask); if (RP.key === key) { RP.data = data; if (U.view === 'reports') redraw() } } catch (e) { RP.key = null; sayError(e) }
}
/** Goes to a list with only what a number counted. */
function goWorks(ids) { U.at.work = null; U.only = { view: 'work', ids: new Set(ids) }; go('work', null) }

VIEWS.reports = {
  head: () => [h('div', { class: 'head' }, h('h1', {}, t('nav.reports'))), h('div', { class: 'filters' },
    h('button', { class: 'chip on', type: 'button', id: 'span', 'aria-haspopup': 'listbox', onclick: (e) => openMenu(e.currentTarget, ['days30', 'months6', 'year', 'own'].map((k) => ({ text: t('reports.span_' + k), on: RP.span === k, act: () => k === 'own' ? spanForm() : (RP.span = k, redraw()) }))) }, svg('calendar', 14), RP.span === 'own' ? `${dayText(RP.from)} – ${dayText(RP.to)}` : t('reports.span_' + RP.span), svg('down', 12)),
    filterChip(t('common.asset'), 'assets', assetOptions(), RP.asset, redraw), filterChip(t('common.location'), 'pin', optionsOf('locations'), RP.location, redraw), filterChip(t('reports.criticality'), 'late', enumOptions('criticality', ['critical', 'important', 'normal']), RP.criticality, redraw))],
  body() {
    readReport()
    const d = RP.data
    if (!d) return h('div', { class: 'board' }, h('div', { class: 'tiles' }, [1, 2, 3, 4].map(() => h('div', { class: 'wait', style: 'height:84px' }))), h('div', { class: 'two-col' }, [1, 2].map(() => h('div', { class: 'wait', style: 'height:240px' }))))
    const tile = (key, n, color, go_) => h('button', { class: 'tile ' + (n && color || ''), type: 'button', id: 'tile-' + key, onclick: go_ }, h('b', {}, num(n)), h('span', { class: 'sub' }, t('reports.tile_' + key)))
    const open = (w) => ['open', 'hold', 'doing'].includes(w.status), week = Date.now() - 7 * 864e5
    const idle = !d.total.up && !d.total.planned && !d.total.unplanned
    return h('div', { class: 'board' }, h('div', { class: 'tiles' },
      tile('high', d.tiles.high, '', () => goWorks(S.works.filter((w) => open(w) && w.priority === 'high').map((w) => w.id))),
      tile('late', d.tiles.late, 'red', () => goWorks(S.works.filter((w) => w.late).map((w) => w.id))),
      tile('pending', d.tiles.pending, '', () => showRequests({ status: ['pending'] })),
      tile('done7', d.tiles.done7, '', () => goWorks(S.works.filter((w) => w.status === 'done' && w.done >= week).map((w) => w.id)))),
    idle ? h('div', { class: 'panel' }, nothing('sensor', t('reports.empty'), null, btn(t('reports.to_assets'), () => go('assets'), 'main'))) : [
      h('div', { class: 'two-col' }, card('between', t('reports.between_title'), betweenChart, betweenTable, h('div', { class: 'facts' }, goalText('between', d.total.between, S.prefs.goal_between, (a, b) => a >= b), goalText('repair', d.total.repair, S.prefs.goal_repair, (a, b) => a <= b))),
        card('share', t('reports.share_title'), shareChart, shareTable, h('div', { class: 'facts' }, h('span', {}, t('reports.whole'), h('b', {}, percent(d.total.share)))))),
      h('div', { class: 'two-col' }, card('stops', t('reports.stops_title'), stopsChart, stopsTable), card('reasons', t('reports.reasons_title'), reasonsChart, reasonsTable)),
      worst(d)])
  },
}
const percent = (n) => n == null ? '–' : new Intl.NumberFormat(lang, { style: 'percent', maximumFractionDigits: 1 }).format(n / 100)
const goalText = (key, n, goal, good) => h('span', {}, t('reports.' + key), h('b', { class: goal == null || n == null ? '' : good(n, goal) ? 'greentext' : 'redtext' }, n == null ? t('reports.no_failure') : hours(n)), goal != null && n != null && h('span', { class: 'sub' }, ` ${t(good(n, goal) ? 'reports.goal_met' : 'reports.goal_missed', { goal: hours(goal) })}`))
/** A card with a chart that can be read as a table. */
function card(id, title, chart, table, facts = null) {
  const asTable = RP.table.has(id), d = RP.data
  return h('section', { class: 'panel', id: 'card-' + id }, h('header', {}, h('h3', {}, title), gap(), linkBtn(t(asTable ? 'common.chart' : 'common.table'), () => { asTable ? RP.table.delete(id) : RP.table.add(id); redraw() }, { 'aria-pressed': asTable, class: 'link sub' })), facts, asTable ? table(d) : chart(d))
}
const plain = (heads, rows) => h('div', { style: 'max-height:260px;overflow:auto' }, h('table', {}, h('thead', {}, h('tr', {}, heads.map((x, i) => h('th', { class: i ? 'right' : '' }, x)))), h('tbody', {}, rows.map((r) => h('tr', {}, r.map((x, i) => h('td', { class: i ? 'right' : '' }, x)))))))
const slot = (g, i, n) => g.left + (g.right - g.left) * (i + 0.5) / n
/** Lies over a chart in columns: each says what it holds and may be pressed. */
const columns = (g, n, tip, press = null) => Array.from({ length: n }, (_, i) => s('rect', { x: g.left + (g.right - g.left) * i / n, y: g.top, width: (g.right - g.left) / n, height: g.bottom - g.top, fill: 'transparent', style: press ? 'cursor:pointer' : null, onpointerenter: () => g.box.tip(slot(g, i, n), g.top + 40, tip(i)), onpointerleave: () => g.box.tip(), onclick: press && (() => press(i)) }))
const monthLabels = (g, months) => months.map((m, i) => (months.length <= 7 || i % 2 === 0) && s('text', { x: slot(g, i, months.length), y: g.h - 6, 'text-anchor': 'middle' }, monthText(m.month)))
const legend = (...items) => h('div', { class: 'legend' }, items.map(([color, text]) => h('span', {}, dot(color), text)))

function betweenChart({ months }) {
  const top = Math.max(1, ...months.flatMap((m) => [m.between ?? 0, m.repair ?? 0]))
  return [plot({ height: 200, label: t('reports.between_title'), draw(g) {
    const { y, nodes } = axisY(g, steps(0, top)), at = (key) => months.map((m, i) => m[key] == null ? null : [slot(g, i, months.length), y(m[key])])
    const a = at('between'), b = at('repair')
    return [nodes, monthLabels(g, months), s('path', { d: linePath(a), fill: 'none', stroke: 'var(--blue)', 'stroke-width': 2 }), s('path', { d: linePath(b), fill: 'none', stroke: 'var(--grey)', 'stroke-width': 1.5 }),
      a.map((p) => p && s('circle', { cx: p[0], cy: p[1], r: 4, fill: 'var(--blue)' })), b.map((p) => p && s('path', { d: `M${p[0]} ${p[1] - 5}l5 5-5 5-5-5z`, fill: 'var(--grey)' })),
      columns(g, months.length, (i) => { const m = months[i]; return [h('b', {}, monthText(m.month)), h('div', {}, `${t('reports.between')} ${hours(m.between)}${S.prefs.goal_between != null ? ` / ${t('reports.goal')} ${hours(S.prefs.goal_between)}` : ''}`), h('div', {}, `${t('reports.repair')} ${hours(m.repair)}${S.prefs.goal_repair != null ? ` / ${t('reports.goal')} ${hours(S.prefs.goal_repair)}` : ''}`), h('div', {}, t('reports.failures_n', { n: m.failures }))] })]
  } }), legend(['blue', t('reports.between')], ['', t('reports.repair')])]
}
const betweenTable = ({ months }) => plain([t('reports.month'), t('reports.between'), t('reports.repair'), t('reports.failures')], months.map((m) => [monthText(m.month), hours(m.between), hours(m.repair), num(m.failures)]))
function shareChart({ months }) {
  const low = Math.min(...months.map((m) => m.share ?? 100))
  return plot({ height: 200, label: t('reports.share_title'), draw(g) {
    const { y, nodes } = axisY(g, steps(low >= 100 ? 90 : low, 100), (v) => `${num(v, 1)}%`), p = months.map((m, i) => m.share == null ? null : [slot(g, i, months.length), y(m.share)])
    return [nodes, monthLabels(g, months), s('path', { d: linePath(p), fill: 'none', stroke: 'var(--green-mark)', 'stroke-width': 2 }), p.map((q) => q && s('circle', { cx: q[0], cy: q[1], r: 4, fill: 'var(--green-mark)' })), columns(g, months.length, (i) => [h('b', {}, monthText(months[i].month)), h('div', {}, percent(months[i].share))])]
  } })
}
const shareTable = ({ months }) => plain([t('reports.month'), t('reports.share')], months.map((m) => [monthText(m.month), percent(m.share)]))
const stopped = (assets) => assets.filter((a) => a.planned + a.unplanned > 0).sort((a, b) => b.planned + b.unplanned - a.planned - a.unplanned)
function stopsChart({ assets }) {
  const rows = stopped(assets).slice(0, 7), top = Math.max(1, ...rows.map((a) => a.planned + a.unplanned))
  if (!rows.length) return h('p', { class: 'sub' }, t('reports.no_stops'))
  return [h('div', { class: 'stops' }, rows.map((a) => h('button', { type: 'button', 'data-id': 'asset' + a.id, title: `${t('state.planned')} ${hours(a.planned)}, ${t('reports.unplanned')} ${hours(a.unplanned)}`, onclick: () => go('assets', a.id) }, h('span', { class: 'cut' }, assetOf(a.id)?.name ?? ''), h('span', { class: 'track' }, h('i', { class: 'red', style: `width:${a.unplanned / top * 100}%` }), h('i', { class: 'sky', style: `width:${a.planned / top * 100}%` })), h('span', { class: 'num' }, hours(a.planned + a.unplanned))))), legend(['red', t('reports.unplanned')], ['sky', t('state.planned')])]
}
const stopsTable = ({ assets }) => plain([t('common.asset'), t('reports.unplanned'), t('state.planned')], stopped(assets).map((a) => [assetOf(a.id)?.name ?? '', hours(a.unplanned), hours(a.planned)]))
const reasonName = (r) => r.reason || t('reports.no_reason')
function reasonsChart({ reasons }) {
  if (!reasons.length) return h('p', { class: 'sub' }, t('reports.no_failure'))
  const one = RP.reason != null && reasons.find((r) => r.reason === RP.reason)
  if (one) return [h('div', { class: 'who', style: 'margin-bottom:8px' }, icoBtn('left', t('common.back'), () => { RP.reason = null; redraw() }, { class: 'icon small' }), h('b', {}, reasonName(one))), h('div', { class: 'stops' }, one.assets.map((a) => h('button', { type: 'button', 'data-id': 'asset' + a.id, onclick: () => go('assets', a.id) }, h('span', { class: 'cut' }, assetOf(a.id)?.name ?? ''), h('span', { class: 'track' }, h('i', { class: 'red', style: `width:${a.failures / one.failures * 100}%` })), h('span', { class: 'num' }, num(a.failures)))))]
  const rows = reasons.slice(0, 7)
  return [plot({ height: 200, left: 30, right: 44, bottom: 30, label: t('reports.reasons_title'), draw(g) {
    const { y, nodes } = axisY(g, steps(0, rows[0].failures, Math.min(4, rows[0].failures))), n = rows.length, wide = Math.min(56, (g.right - g.left) / n * 0.6), yp = (v) => g.bottom - (g.bottom - g.top) * v / 100
    const room = Math.max(4, Math.floor((g.right - g.left) / n / 9))
    return [nodes, [0, 50, 100].map((v) => s('text', { x: g.right + 6, y: yp(v) + 4 }, `${v}%`)),
      rows.map((r, i) => [s('rect', { class: g.first ? 'grow' : null, x: slot(g, i, n) - wide / 2, y: y(r.failures), width: wide, height: g.bottom - y(r.failures), rx: 3, fill: 'var(--red)' }), s('text', { x: slot(g, i, n), y: g.h - 10, 'text-anchor': 'middle' }, reasonName(r).length > room ? reasonName(r).slice(0, room - 1) + '…' : reasonName(r))]),
      s('path', { d: linePath(rows.map((r, i) => [slot(g, i, n), yp(r.share)])), fill: 'none', stroke: 'var(--blue)', 'stroke-width': 2 }), rows.map((r, i) => s('circle', { cx: slot(g, i, n), cy: yp(r.share), r: 3.5, fill: 'var(--blue)' })),
      columns(g, n, (i) => [h('b', {}, reasonName(rows[i])), h('div', {}, `${t('reports.failures_n', { n: rows[i].failures })} · ${percent(rows[i].share)}`)], (i) => { RP.reason = rows[i].reason; redraw() })]
  } }), legend(['red', t('reports.failures')], ['blue', t('reports.running_share')])]
}
const reasonsTable = ({ reasons }) => plain([t('common.reason'), t('reports.failures'), t('reports.running_share')], reasons.map((r) => [linkBtn(reasonName(r), () => { RP.reason = r.reason; RP.table.delete('reasons'); redraw() }), num(r.failures), percent(r.share)]))

function worst({ assets }) {
  const RANK = { critical: 2, important: 1, normal: 0 }, value = (a) => RP.sort === 'criticality' ? RANK[assetOf(a.id)?.criticality] : a[RP.sort]
  const rows = assets.filter((a) => assetOf(a.id)).sort((a, b) => value(b) - value(a) || b.unplanned - a.unplanned)
  const head = (key, text) => h('th', { class: key === 'criticality' ? '' : 'right', 'aria-sort': RP.sort === key ? 'descending' : 'none' }, h('button', { class: 'sort', type: 'button', onclick: () => { RP.sort = key; redraw() } }, text, RP.sort === key && svg('down', 12)))
  return h('section', { class: 'panel', id: 'card-worst' }, h('header', {}, h('h3', {}, t('reports.worst_title'))), h('div', { style: 'overflow-x:auto' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('common.asset')), head('criticality', t('reports.criticality')), h('th', {}, t('common.location')), head('unplanned', t('reports.unplanned')), head('failures', t('reports.failures')), head('cost', t('reports.cost')))),
    h('tbody', {}, rows.map((r) => { const a = assetOf(r.id); return h('tr', { class: 'press', 'data-id': r.id, onclick: () => go('assets', r.id) }, h('td', {}, h('span', { class: 'who' }, dot(stateLook(a)[0] || 'none'), linkBtn(a.name, () => go('assets', r.id)), h('span', { class: 'tiny' }, stateLook(a)[1]))), h('td', {}, t('criticality.' + a.criticality)), h('td', {}, nameOf('locations', a.location) || '–'), h('td', { class: 'right' + (r.unplanned ? ' redtext' : '') }, hours(r.unplanned)), h('td', { class: 'right' }, num(r.failures)), h('td', { class: 'right' }, money(r.cost))) })))))
}
const spanForm = () => openForm({ title: t('reports.span_own'), kind: 'dialog', v: { from: RP.from ?? reportSpan()[0], to: RP.to ?? ymd(Date.now()) }, need: ['from', 'to'], word: t('common.apply'),
  fields: (f) => h('div', { class: 'pair' }, f.day('from', t('reports.from'), { max: S.today }), f.day('to', t('reports.to'), { max: S.today })),
  async save(v) { if (v.from > v.to) throw new Error('bad.to'); RP.span = 'own'; RP.from = v.from; RP.to = v.to } })

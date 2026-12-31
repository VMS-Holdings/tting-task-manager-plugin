// Machines: the tree and the table, the open machine, its form, its state and what happened to it.
const machines = { mode: 'split', states: [], places: [], levels: [], types: [], picks: new Set(), closed: new Set(), sort: ['name', 1], shown: 100, tab: 'glance', trash: false, days: 90, bar: null, past: {}, all: false }

const sorter = () => { const c = new Intl.Collator(lang, { numeric: true }); return (a, b) => a == null || a === '' ? (b == null || b === '' ? 0 : 1) : b == null || b === '' ? -1 : typeof a === 'number' && typeof b === 'number' ? a - b : c.compare(a, b) }
const byName = (list) => { const cmp = sorter(); return [...list].sort((a, b) => cmp(a.name, b.name)) }
const namesOf = (list, ids) => ids.map((id) => nameOf(list, id)).filter(Boolean).join(', ')
/** A day near today: a word, or without the year within half a year, where it cannot be mistaken. */
const goodDay = (d) => { if (d == null) return '–'; const n = daysFrom(d); return Math.abs(n) <= 1 ? relative(n, 'day') : Math.abs(n) < 180 ? new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric' }).format(typeof d === 'string' ? dateOf(d) : d) : dayText(d) }
/** Leaves every window and shows a record. */
async function leaveTo(view, id) { while (WINDOWS.length) if (!(await WINDOWS.at(-1).close())) return; go(view, id) }
/** The split view and the table. The table has no open record. */
const modes = (view, v) => {
  if (v.mode === 'table' && U.at[view] != null) v.mode = 'split'
  return segment([['split', 'list', t('assets.split')], ['table', 'table', t('assets.table')]], v.mode, (id) => { v.mode = id; if (id === 'table') { U.at[view] = null; U.detail = null } redraw() })
}
/** The filters of a screen and the button that takes them all away. `kept` are the arrays they fill. */
const filterBar = (view, kept, ...chips) => h('div', { class: 'filters' }, chips, (kept.some((k) => k.length) || U.words[view]) && linkBtn(t('common.clear_filters'), () => clearAll(view, kept), { class: 'link sub2' }))
function clearAll(view, kept) { for (const k of kept) k.length = 0; U.words[view] = ''; redraw() }
/** The first lines of a long list and a button for the rest. */
const upTo = (v, rows, line) => [rows.slice(0, v.shown).map(line), rows.length > v.shown && h('div', { class: 'more-lines' }, btn(t('assets.show_more', { n: rows.length - v.shown }), () => { v.shown += 200; redraw() }, 'small'))]
/** What was deleted, folded at the end of a list. */
const trashLines = (v, list, title, restore) => list.length > 0 && [
  h('button', { class: 'group', type: 'button', 'aria-expanded': v.trash, onclick: () => { v.trash = !v.trash; redraw() } }, title, h('span', { class: 'count soft' }, list.length), gap(), svg('down')),
  v.trash && list.map((x) => h('div', { class: 'trash-line', 'data-id': 'gone' + x.id }, h('span', { class: 'cut gap' }, x.name), h('span', { class: 'tiny' }, ago(x.deleted)), btn(t('common.restore'), () => restore(x), 'small', { 'aria-label': t('assets.restore_named', { name: x.name }) })))]
/** cols: [{ id, text, cell(x), sort(x), right }]. The first one is the name and stays in sight. */
function gridBox(kind, cols, rows, v) {
  const [key, way] = v.sort, by = cols.find((c) => c.id === key), cmp = sorter()
  const all = [...rows].sort((a, b) => way * cmp(by.sort(a), by.sort(b)))
  const open = (x) => { U.at[U.view] = x.id; openDetail() }
  const every = all.length > 0 && all.every((x) => v.picks.has(x.id))
  const col = (c, i) => (i ? '' : 'fixed2 ') + (c.right ? 'right' : '')
  return h('div', { class: 'box tablebox' }, h('div', { class: 'scroll', id: 'table' }, h('table', { class: 'tallrows' },
    h('thead', {}, h('tr', {}, h('th', { class: 'fixed1' }, h('input', { type: 'checkbox', checked: every, 'aria-label': t('assets.pick_all'), onchange: () => { every ? v.picks.clear() : all.forEach((x) => v.picks.add(x.id)); redraw() } })),
      cols.map((c, i) => h('th', { class: col(c, i), 'aria-sort': key === c.id ? (way > 0 ? 'ascending' : 'descending') : 'none' }, h('button', { class: 'sort', type: 'button', onclick: () => { v.sort = [c.id, key === c.id ? -way : 1]; redraw() } }, c.text, key === c.id && h('span', { class: way > 0 ? 'up' : '' }, svg('down', 12))))))),
    h('tbody', {}, all.slice(0, v.shown).map((x) => h('tr', { class: 'press', id: `row-${kind}-${x.id}`, 'data-id': x.id, onclick: (e) => { if (!e.target.closest('button, input')) open(x) } },
      h('td', { class: 'fixed1' }, h('input', { type: 'checkbox', checked: v.picks.has(x.id), 'aria-label': t('common.pick_named', { name: x.name }), onchange: (e) => { e.target.checked ? v.picks.add(x.id) : v.picks.delete(x.id); redraw() } })),
      cols.map((c, i) => h('td', { class: col(c, i) }, i ? c.cell(x) : h('span', { class: 'who' }, picture(x, kind === 'part' ? 'soft' : ''), h('button', { class: 'cut open', type: 'button', onclick: () => open(x) }, x.name), sampled(x)))))))),
    all.length > v.shown && h('div', { class: 'more-lines' }, btn(t('assets.show_more', { n: all.length - v.shown }), () => { v.shown += 200; redraw() }, 'small'))))
}
/** Chosen lines that are no longer there are forgotten. */
const keepPicks = (v, list) => { const ids = new Set(list.map((x) => x.id)); for (const id of v.picks) if (!ids.has(id)) v.picks.delete(id) }
/** Sends only what was changed, so that a field nobody touched keeps what another place wrote in it. */
const changedOnly = (v, first) => v.id == null ? v : Object.fromEntries(Object.entries(v).filter(([k, x]) => k === 'id' || k === 'version' || JSON.stringify(x) !== JSON.stringify(first[k])))
const idsOf = (o) => 'files' in o ? { ...o, files: o.files.map((x) => x.id) } : o
/** The drawing the person chose. The one the server picks from the name must not be saved as a choice. */
const ownArt = (x) => ({ ...x, art: x.own_art ?? '' })
const ownClash = (out) => out?.conflict ? { ...out, now: ownArt(out.now) } : out
/** A choice of a drawing for a record without a photo. */
const artField = (f) => h('div', { class: 'field', 'data-key': 'art' }, h('span', { class: 'lab' }, t('assets.art')), h('div', { class: 'arts', role: 'group', 'aria-label': t('assets.art') },
  Object.keys(DRAWINGS).filter((k) => k !== 'request').map((k) => h('button', { type: 'button', 'aria-pressed': f.v.art === k, 'aria-label': t('assets.art_' + k), title: t('assets.art_' + k), onclick: () => f.set('art', f.v.art === k ? '' : k) }, art(k)))))

const drawnBars = new Set()
/** bars: [{ text, parts: [[value, color]] }]. With `press(i)` every bar is a button over the drawing and needs `name`, `span` and `lines`. */
function barPlot({ key, height, label, bars, chosen = null, press = null, values = false }) {
  const most = Math.max(1, ...bars.map((b) => b.parts.reduce((n, [v]) => n + v, 0))), over = h('div', { class: 'over' }), calm = drawnBars.has(key)
  drawnBars.add(key)
  const ticks = steps(0, most, 3).filter((v) => v % 1 === 0 || most < 2)
  const box = plot({ height, label, left: 30, right: 4, top: values ? 18 : 10, draw: (g) => {
    const axis = axisY(g, ticks), wide = (g.right - g.left) / bars.length, w = Math.min(28, wide * .64), each = Math.ceil(bars.length / Math.max(1, Math.floor((g.right - g.left) / 54)))
    over.replaceChildren(...(press ? bars.map((b, i) => h('button', { type: 'button', 'aria-pressed': chosen === i, 'aria-label': b.name, style: `left:${g.left + wide * i}px;width:${wide}px;top:0;height:${g.bottom}px`, onclick: () => press(i), onpointerenter: () => box.tip(g.left + wide * i, 60, h('b', {}, b.span), b.lines.map((x) => h('div', {}, x))), onpointerleave: () => box.tip() })) : []))
    return [axis.nodes, bars.map((b, i) => {
      let y = 0
      const x = g.left + wide * i + (wide - w) / 2, total = b.parts.reduce((n, [v]) => n + v, 0)
      return [s('g', { class: g.first && !calm ? 'grow' : '', opacity: chosen == null || chosen === i ? 1 : .35 }, b.parts.map(([v, color]) => { if (!v) return null; const top = axis.y(y + v), low = axis.y(y); y += v; return s('rect', { x, y: top, width: w, height: Math.max(1, low - top - (y > v ? 1 : 0)), rx: 2, fill: color }) })),
        values && total > 0 && s('text', { x: x + w / 2, y: axis.y(total) - 5, 'text-anchor': 'middle' }, num(total, 2)),
        i % each === 0 && s('text', { x: x + w / 2, y: g.bottom + 16, 'text-anchor': 'middle' }, b.text)]
    })]
  } })
  return h('div', { class: 'overlaid' }, box, over)
}
const shortMonth = (v) => new Intl.DateTimeFormat(lang, { month: 'short' }).format(dateOf(v.length === 7 ? v + '-01' : v))

const stateKey = (a) => a.state === 'down' ? (a.planned ? 'planned' : 'unplanned') : a.state
const assetFilters = () => [machines.states, machines.places, machines.levels, machines.types]
const levelMark = (a) => h('span', { class: 'level ' + a.criticality }, t('criticality.' + a.criticality))
function foundAssets() {
  const m = machines, words = U.words.assets ?? ''
  return byName(S.assets.filter((a) => (!m.states.length || m.states.includes(stateKey(a))) && (!m.places.length || m.places.includes(a.location)) && (!m.levels.length || m.levels.includes(a.criticality)) && (!m.types.length || a.types.some((x) => m.types.includes(x))) &&
    has(words, a.name, a.code, nameOf('locations', a.location), a.reason, a.types.map((x) => nameOf('asset_types', x)))))
}
/** Every machine after the one it belongs to: [machine, depth, number of machines under it]. */
function assetTree(list) {
  const under = new Map(), ids = new Set(list.map((a) => a.id))
  for (const a of list) { const p = ids.has(a.parent) ? a.parent : null; under.set(p, [...(under.get(p) ?? []), a]) }
  const out = [], walk = (id, depth) => { for (const a of under.get(id) ?? []) { out.push([a, depth, under.get(a.id)?.length ?? 0]); if (!machines.closed.has(a.id)) walk(a.id, depth + 1) } }
  walk(null, 0)
  return out
}
function assetRow([a, depth, kids], folds, flat) {
  const shut = machines.closed.has(a.id), parent = flat && assetOf(a.parent)
  const row = listRow('asset', a, { picks: machines.picks, cls: 'asset-row', picture: picture(a),
    mid: [rowTitle(a, a.name), h('div', { class: 'who' }, h('span', { class: 'sub cut' }, [nameOf('locations', a.location) || a.code, parent && t('assets.under', { name: parent.name })].filter(Boolean).join(' · ')), sampled(a))],
    end: [statePill(a, false), a.reason && h('span', { class: 'tiny cut reason' }, a.reason)] })
  if (folds) row.prepend(kids ? icoBtn(shut ? 'right' : 'down', t(shut ? 'assets.unfold' : 'assets.fold', { name: a.name, n: kids }), () => { shut ? machines.closed.delete(a.id) : machines.closed.add(a.id); redraw() }, { class: 'icon small', 'aria-expanded': !shut }) : h('span', { class: 'no-fold' }))
  row.style.paddingLeft = 8 + Math.min(depth, 4) * 18 + (folds ? 0 : 6) + 'px'
  return row
}
VIEWS.assets = {
  head() {
    const m = machines, again = () => { m.shown = 100; redraw() }
    const views = modes('assets', m)
    return [headBar('assets', { views, make: [t('assets.new'), () => FORMS.asset({})], extra: S.assets.length > 0 && moreBtn([{ text: t('assets.import'), icon: 'in', act: () => FORMS.import('assets') }, { text: t('assets.labels_all'), icon: 'qr', act: () => saveLabels(foundAssets().map((a) => a.id)) }]) }),
      S.assets.length > 0 && filterBar('assets', assetFilters(), filterChip(t('common.status'), 'pending', enumOptions('state', ['up', 'unplanned', 'planned', 'off']), m.states, again), filterChip(t('common.location'), 'pin', optionsOf('locations'), m.places, again), filterChip(t('assets.criticality'), 'warn', enumOptions('criticality', ['critical', 'important', 'normal']), m.levels, again), filterChip(t('assets.types'), 'assets', optionsOf('asset_types'), m.types, again))]
  },
  body() {
    const m = machines, gone = trashLines(m, S.trash.assets, t('assets.trash'), restoreAsset)
    if (!S.assets.length) return h('div', { class: 'box alone' }, h('div', { class: 'scroll' }, nothing('conveyor', t('assets.empty'), t('assets.empty_text'), btn(t('assets.new'), () => FORMS.asset({}), 'main tall'), btn(t('assets.import'), () => FORMS.import('assets'), 'tall'), !S.sample && sampleBtn()), gone))
    keepPicks(m, S.assets)
    const found = foundAssets(), flat = found.length < S.assets.length
    const bar = pickBar(m.picks, btn([svg('qr', 14), t('assets.labels')], (e) => busy(e.currentTarget, () => saveLabels([...m.picks])), 'small'), icoBtn('trash', t('common.delete'), () => deleteAssets([...m.picks])))
    const none = nothingFound(() => clearAll('assets', assetFilters()))
    if (m.mode === 'table') return [found.length ? gridBox('asset', assetColumns(), found, m) : h('div', { class: 'box alone' }, none), m.picks.size > 0 && h('div', { class: 'under-table' }, bar)]
    const lines = flat ? found.map((a) => [a, 0, 0]) : assetTree(found), folds = !flat && lines.some((x) => x[2])
    return split('asset', [h('div', { class: 'scroll' }, found.length ? upTo(m, lines, (x) => assetRow(x, folds, flat)) : none, gone), bar], assetDetail)
  },
}
const assetColumns = () => [
  { id: 'name', text: t('common.name'), sort: (a) => a.name },
  { id: 'code', text: t('common.code'), cell: (a) => a.code, sort: (a) => a.code },
  { id: 'state', text: t('common.status'), cell: (a) => statePill(a), sort: (a) => ['unplanned', 'planned', 'up', 'off'].indexOf(stateKey(a)) },
  { id: 'level', text: t('assets.criticality'), cell: levelMark, sort: (a) => ['critical', 'important', 'normal'].indexOf(a.criticality) },
  { id: 'place', text: t('common.location'), cell: (a) => nameOf('locations', a.location) || '–', sort: (a) => nameOf('locations', a.location) },
  { id: 'types', text: t('assets.types'), cell: (a) => namesOf('asset_types', a.types) || '–', sort: (a) => namesOf('asset_types', a.types) },
  { id: 'works', text: t('assets.open_works'), cell: (a) => num(a.open_works), sort: (a) => a.open_works, right: true },
]

function assetDetail(a) {
  const m = machines
  return [
    h('div', { class: 'dhead' }, backBtn(), h('h2', {}, a.name, ' ', sampled(a)), btn([svg('edit', 14), t('common.edit')], () => FORMS.asset(assetValues(a)), '', { id: 'edit' }),
      moreBtn([{ text: t('common.copy'), icon: 'copy', act: () => FORMS.asset({ ...assetValues(a), id: undefined, version: undefined, code: '', serial: '', files: [] }) }, { text: t('assets.labels'), icon: 'qr', act: () => saveLabels([a.id]) }, { text: t('common.delete'), icon: 'trash', danger: true, act: () => deleteAssets([a.id]) }])),
    h('div', { class: 'tabrow' }, tabs([['glance', t('assets.tab_glance')], ['details', t('assets.tab_details')], ['history', t('assets.tab_history')]], m.tab, (id) => { m.tab = id; redraw() }), gap(),
      btn([svg('requests', 14), t('assets.report')], () => FORMS.request({ asset: a.id }), 'small', { id: 'ask-request' }), btn([svg('plus', 14), t('assets.new_work')], () => FORMS.work({ asset: a.id, location: a.location }), 'small line', { id: 'ask-work' })),
    h('div', { class: 'scroll', role: 'tabpanel' }, m.tab === 'glance' ? assetGlance(a) : m.tab === 'details' ? assetFacts(a) : h('div', { class: 'sec' }, storyBox('asset', a))),
  ]
}
function assetGlance(a) {
  const now = a.statuses[0], T = a.times30, all = T.up + T.planned + T.unplanned
  const share = [['up', T.up, 'green'], ['planned', T.planned, 'sky'], ['unplanned', T.unplanned, 'red']]
  return [
    h('div', { class: 'sec' }, h('div', { class: 'state-card ' + (stateLook(a)[0] || 'grey') }, h('div', { class: 'gap' }, h('div', { class: 'big' }, dot(stateLook(a)[0] || 'none'), stateLook(a)[1], a.reason && h('span', { class: 'why' }, a.reason)),
      h('div', { class: 'sub' }, [t('assets.since', { when: when(a.since) }), now?.by && nameOf('people', now.by)].filter(Boolean).join(' · ')), now?.note && h('div', { class: 'sub pre' }, now.note)),
    h('div', { class: 'card-side' }, btn(t('assets.change_state'), () => FORMS.assetStatus(a.id), 'small', { id: 'change-state' }), linkBtn(t('assets.state_log'), () => statusLog(a.id), { class: 'link sub2' })))),
    h('div', { class: 'sec' }, h('header', {}, h('h3', {}, t('assets.last30')), gap(), h('span', { class: 'share' }, T.share == null ? '–' : t('assets.share', { n: num(T.share, 1) }))),
      all > 0 && h('div', { class: 'share-bar', 'aria-hidden': 'true' }, share.map(([, ms, color]) => ms > 0 && h('span', { class: color, style: `flex-grow:${ms / all}` }))),
      h('div', { class: 'legend wide' }, share.map(([id, ms, color]) => h('span', {}, dot(color), t('state.' + id), h('b', { class: 'num' }, hours(ms / 36e5))))),
      h('p', { class: 'sub' }, a.since_failure == null ? t('assets.never_failed') : [t('assets.since_failure', { time: hours(Math.round(a.since_failure / 36e5)) }), ' ', a.between == null ? t('assets.between_later') : t('assets.between', { time: hours(Math.round(a.between / 36e5)) })])),
    h('div', { class: 'sec' }, assetPast(a)),
    a.meters.length > 0 && h('div', { class: 'sec' }, h('header', {}, h('h3', {}, t('assets.meters'))), h('div', { class: 'lines' }, a.meters.map((id) => byIdIn(S.meters, id)).filter(Boolean).map((x) => h('button', { type: 'button', onclick: () => go('meters', x.id) }, h('span', { class: 'gap' }, h('span', { class: 'cut' }, x.name), x.last && h('span', { class: 'tiny' }, when(x.last.at))), spark(x.spark, { w: 96, height: 28, color: x.state === 'caught' ? 'var(--red)' : 'var(--blue)' }), h('b', { class: 'num meter-value' }, x.last ? `${num(x.last.value)} ${x.unit}` : '–'), x.state === 'caught' && pill(t('meter_state.caught'), 'red', 'warn'))))),
    h('div', { class: 'sec' }, causesBox(a)),
  ]
}
const PAST_COLORS = [['reactive', 'var(--amber-mark)'], ['preventive', 'var(--blue)'], ['other', 'var(--ink3)']]
const kindLines = (b) => PAST_COLORS.map(([k]) => `${t('kind.' + k)} ${num(b[k])}`)
/** The bars of the works made for this machine and their list. */
function assetPast(a) {
  const m = machines, key = `${a.id}-${m.days}-${S.rev}`
  if (m.past.key !== key && m.past.asks !== key) {
    m.past = { asks: key, id: a.id, days: m.days, data: m.past.id === a.id && m.past.days === m.days ? m.past.data : null }
    call('history', { asset: a.id, days: m.days }).then((data) => { if (m.past.asks === key) { m.past = { key, id: a.id, days: m.days, data }; redraw() } }, (e) => { if (m.past.asks === key) { m.past = { key, id: a.id, days: m.days, data: null }; sayError(e); redraw() } })
  }
  const data = m.past.data, bar = m.bar?.id === a.id && m.bar.days === m.days ? data?.bars[m.bar.i] : null
  const works = (data?.works ?? []).map(workOf).filter((w) => w && (!bar || (ymd(w.created) >= bar.from && ymd(w.created) <= bar.to))).sort((x, y) => y.created - x.created)
  const span = (b) => b.from === b.to ? dayText(b.from) : `${dayText(b.from)} – ${dayText(b.to)}`
  return [h('header', {}, h('h3', {}, t('assets.past')), gap(), h('div', { class: 'seg', role: 'group', 'aria-label': t('assets.period') }, [30, 90, 365].map((n) => h('button', { type: 'button', 'aria-pressed': m.days === n, onclick: () => { m.days = n; m.bar = null; m.all = false; redraw() } }, n === 365 ? unitText(1, 'year') : unitText(n, 'day'))))),
    data ? barPlot({ key: `past-${a.id}-${m.days}`, height: 140, label: t('assets.past_label', { n: data.works.length }), chosen: bar ? m.bar.i : null, press: (i) => { m.bar = m.bar?.i === i && m.bar.id === a.id ? null : { id: a.id, days: m.days, i }; redraw() },
      bars: data.bars.map((b) => ({ text: data.step === 'month' ? shortMonth(b.from) : dayText(b.from), span: span(b), lines: kindLines(b), name: `${span(b)}: ${kindLines(b).join(', ')}`, parts: PAST_COLORS.map(([k, color]) => [b[k], color]) })) }) : m.past.key ? h('p', { class: 'sub' }, t('error.failed')) : h('div', { class: 'wait', style: 'height:140px' }),
    h('div', { class: 'legend' }, PAST_COLORS.map(([k, color]) => h('span', {}, h('i', { class: 'swatch', style: `background:${color}` }), t('kind.' + k)))),
    bar && h('div', { class: 'who picked-span' }, h('b', {}, span(bar)), linkBtn(t('assets.whole_span'), () => { m.bar = null; redraw() }, { class: 'link sub2' })),
    works.length ? workLines(works, m) : data && h('p', { class: 'sub' }, t('assets.no_works'))]
}
/** Works as lines that open them. */
const workLines = (works, v, more = () => null) => [h('div', { class: 'lines work-lines' }, works.slice(0, v.all ? 200 : 6).map((w) => h('button', { type: 'button', onclick: () => leaveTo('work', w.id) }, h('span', { class: 'gap' }, h('span', { class: 'cut' }, w.title), h('span', { class: 'tiny' }, `#${w.number} · ${dayText(w.created)}`)), more(w), workPill(w.status)))), works.length > 6 && !v.all && linkBtn(t('assets.show_more', { n: works.length - 6 }), () => { v.all = true; redraw() }, { class: 'link sub2 rest' })]
const pictureOf = (svgText) => { const n = h('div', { class: 'qr', role: 'img', 'aria-label': 'QR' }); n.innerHTML = svgText; return n }
function assetFacts(a) {
  const line = (x, end, open, shape = '') => h('button', { type: 'button', onclick: open }, picture(x, shape + ' small'), h('span', { class: 'cut gap' }, x.name), end)
  return [
    h('div', { class: 'sec' }, h('dl', { class: 'kv' }, kv(t('common.code'), a.code), kv(t('assets.criticality'), levelMark(a)), kv(t('common.location'), nameOf('locations', a.location)), kv(t('assets.maker'), a.maker), kv(t('assets.model'), a.model), kv(t('assets.serial'), a.serial), kv(t('assets.year'), a.year != null && String(a.year)), kv(t('assets.types'), namesOf('asset_types', a.types)), kv(t('common.vendor'), nameOf('vendors', a.vendor)), kv(t('common.assignees'), namesOf('people', a.assignees)), kv(t('assets.parent'), assetLink(a.parent)), kv(t('assets.simple_fixes'), t(a.simple_fixes ? 'assets.on' : 'assets.off')))),
    a.about && h('div', { class: 'sec' }, h('h3', {}, t('common.about')), h('p', { class: 'pre' }, a.about)),
    h('div', { class: 'sec' }, h('h3', {}, t('common.files')), a.files.length ? h('div', { class: 'who wrap' }, fileTiles(a.files)) : h('p', { class: 'sub' }, t('assets.no_files'))),
    h('div', { class: 'sec' }, h('header', {}, h('h3', {}, t('assets.children')), gap(), linkBtn(t('assets.add_child'), () => FORMS.asset({ parent: a.id, location: a.location }))), a.children.length ? h('div', { class: 'lines' }, a.children.map(assetOf).filter(Boolean).map((x) => line(x, statePill(x), () => go('assets', x.id)))) : h('p', { class: 'sub' }, t('assets.no_children'))),
    h('div', { class: 'sec' }, h('header', {}, h('h3', {}, t('assets.parts'))), a.parts.length ? h('div', { class: 'lines' }, a.parts.map(partOf).filter(Boolean).map((p) => line(p, stockMark(p), () => go('parts', p.id), 'soft'))) : h('p', { class: 'sub' }, t('assets.no_parts'))),
    a.qr && h('div', { class: 'sec' }, h('h3', {}, 'QR'), h('div', { class: 'who' }, pictureOf(a.qr), h('div', { class: 'qr-side' }, h('b', { class: 'num' }, a.code), h('span', { class: 'sub' }, t('assets.qr_text')), btn([svg('out', 14), t('assets.labels')], (e) => busy(e.currentTarget, () => saveLabels([a.id])), 'small')))),
  ]
}
const saveLabels = async (ids) => { try { await saveOut(await call('export.labels', { ids })) } catch (e) { sayError(e) } }
async function deleteAssets(ids) {
  const list = ids.map(assetOf).filter(Boolean), kids = S.assets.filter((a) => ids.includes(a.parent) && !ids.includes(a.id)).length
  if (!list.length || !(await confirmAsk(t('assets.delete_title', { name: list[0].name, n: list.length }), [t('assets.delete_body'), kids > 0 && t('assets.delete_kids', { n: kids })].filter(Boolean).join(' '), t('common.delete'), true))) return
  if (await act(() => call('asset.delete', { ids }))) { machines.picks.clear(); say(t('assets.deleted', { n: list.length }), { act: [t('common.undo'), () => act(() => call('asset.restore', { ids }))] }) }
}
const restoreAsset = async (x) => { if (await act(() => call('asset.restore', { ids: [x.id] }))) { say(t('assets.restored', { name: x.name })); go('assets', x.id) } }

const ASSET_KEYS = ['id', 'version', 'name', 'code', 'about', 'location', 'criticality', 'serial', 'year', 'maker', 'model', 'types', 'assignees', 'vendor', 'parent', 'parts', 'art', 'simple_fixes', 'files']
const assetValues = (a) => structuredClone(Object.fromEntries(ASSET_KEYS.map((k) => [k, ownArt(a)[k]])))
/** The machine and everything under it: none of them can be above it. */
function selfAndUnder(id) { const out = new Set([id]); for (let n = -1; n !== out.size;) { n = out.size; for (const a of S.assets) if (out.has(a.parent)) out.add(a.id) } return out }
FORMS.asset = (given = {}, done = null) => {
  const v = { name: '', code: '', about: '', location: null, criticality: 'normal', serial: '', year: null, maker: '', model: '', types: [], assignees: [], vendor: null, parent: null, parts: [], art: '', simple_fixes: false, files: [], ...given }
  const fresh = v.id == null
  if (fresh) { delete v.id; delete v.version; Object.assign(v, { state: 'up', planned: false, reason: null, since: null }) }
  const first = structuredClone(v), below = fresh ? new Set() : selfAndUnder(v.id), plate = { open: false, text: '', said: null, job: null }
  const alike = h('span', { class: 'ambertext' })
  const checkName = () => { const name = v.name.trim().toLowerCase(), same = name && S.assets.find((a) => a.id !== v.id && a.name.trim().toLowerCase() === name); alike.textContent = same ? t('assets.same_name', { code: same.code }) : '' }
  checkName()
  const win = openForm({ title: t(fresh ? 'assets.form_new' : 'assets.form_edit'), v, need: ['name'], done,
    before: (f) => plateBox(f, plate),
    fields: (f) => [
      f.text('name', t('common.name'), { first: true, change: checkName, hint: alike }),
      h('div', { class: 'pair' }, f.pick('location', t('common.location'), () => optionsOf('locations'), namePick('locations')), f.pick('parent', t('assets.parent'), () => S.assets.filter((a) => !below.has(a.id)).map((a) => ({ id: a.id, text: a.name, more: a.code })))),
      f.choose('criticality', t('assets.criticality'), ['normal', 'important', 'critical'].map((x) => [x, t('criticality.' + x)])),
      h('div', { class: 'pair' }, f.text('maker', t('assets.maker')), f.text('model', t('assets.model')), f.text('serial', t('assets.serial')), f.number('year', t('assets.year'), { step: 1, min: 1800 }), f.text('code', t('common.code'), { placeholder: fresh ? t('assets.code_auto') : '' }), f.pick('vendor', t('common.vendor'), () => optionsOf('vendors'), namePick('vendors')), f.many('types', t('assets.types'), () => optionsOf('asset_types'), namePick('asset_types')), f.many('assignees', t('common.assignees'), peopleOptions, namePick('people'))),
      f.many('parts', t('assets.parts'), () => S.parts.map((p) => ({ id: p.id, text: p.name, more: p.code }))),
      f.area('about', t('common.about')),
      f.files('files', t('common.files')),
      artField(f),
      h('div', { class: 'field' }, f.toggle('simple_fixes', t('assets.simple_fixes')), h('span', { class: 'tiny' }, t('assets.simple_fixes_text'))),
      fresh && [h('div', { class: 'cap start-cap' }, t('assets.first_state')), stateFields(f), v.state !== 'up' || v.since ? f.moment('since', t('assets.from_when'), { hint: t('assets.from_when_text') }) : linkBtn(t('assets.set_since'), () => f.set('since', Date.now()), { class: 'link sub2 self-start' })],
    ],
    save: async (x, force) => ownClash(await call('asset.save', { ...idsOf(changedOnly(x, first)), ...(fresh && x.state !== 'down' ? { planned: null, reason: null } : {}), force })) })
  return win
}
/** Text copied from a name plate, which the AI puts into the fields. The form stays usable meanwhile. */
function plateBox(f, p) {
  const redrawForm = () => { if (WINDOWS.includes(f.win)) f.win.draw() }
  if (!p.open) return h('div', { class: 'ask-ai one' }, svg('ai'), h('span', { class: 'gap' }, t('assets.plate')), btn(t('assets.plate_open'), () => { p.open = true; redrawForm(); f.win.box.querySelector('#tell')?.focus() }, 'small', { id: 'plate' }))
  const job = p.job ??= aiJob(redrawForm)
  const fill = () => p.text.trim() && job.run(() => call('ai.plate', { text: p.text }), ({ by, ...values }) => {
    p.said = t(by === 'rules' ? 'assets.plate_rules' : 'assets.plate_done')
    const about = values.about || (by === 'rules' ? p.text : ''), old = f.v.about?.trim()
    const empty = Object.fromEntries(Object.entries(values).filter(([k]) => k !== 'about' && (f.v[k] == null || f.v[k] === '' || f.ai.has(k))))
    if (old && about && !old.includes(about)) f.set('about', `${old}\n${about}`)
    f.suggest({ ...empty, ...(old ? {} : { about }) }, by)
  })
  return h('div', { class: 'ask-ai' }, h('label', { class: 'who strong', for: 'tell' }, svg('ai'), t('assets.plate')), h('textarea', { class: 'input', id: 'tell', rows: 3, maxlength: 4000, placeholder: t('assets.plate_example'), value: p.text, oninput: (e) => { p.text = e.target.value } }),
    job.on ? aiWaiting(job, t('assets.plate_busy')) : h('div', { class: 'who' }, h('span', { class: 'sub gap', role: 'status' }, p.said), btn(t('assets.plate_fill'), fill, 'small line', { id: 'fill' })))
}

/** Three big buttons, and for a stop whether it was planned and why. */
function stateFields(f) {
  const v = f.v, one = (id, color, sign) => h('button', { type: 'button', class: color, 'aria-pressed': v.state === id, onclick: () => f.set('state', id) }, svg(sign, 18), t('state.' + id))
  const plan = (on) => h('button', { type: 'button', 'aria-pressed': v.planned === on, onclick: () => f.set('planned', on) }, h('b', {}, t(on ? 'assets.planned' : 'assets.unplanned')), h('span', { class: 'tiny' }, t(on ? 'assets.planned_text' : 'assets.unplanned_text')))
  return [h('div', { class: 'three', role: 'group', 'aria-label': t('common.status') }, one('up', 'green', 'done'), one('down', 'red', 'hold'), one('off', 'grey', 'x')),
    v.state === 'down' && [h('div', { class: 'plans', role: 'group', 'aria-label': t('assets.plan') }, plan(false), plan(true)), f.pick('reason', t('common.reason'), () => optionsOf('reasons'), namePick('reasons'))]]
}
const AGO = { now: (d) => d, hour: (d) => { d.setTime(d.getTime() - 36e5); return d }, yesterday: (d) => { d.setDate(d.getDate() - 1); return d }, week: (d) => { d.setDate(d.getDate() - 7); return d } }
FORMS.assetStatus = (id) => {
  const a = assetOf(id)
  if (!a) return
  const kids = S.assets.filter((x) => x.parent === id).length
  const v = { state: a.state === 'up' ? 'down' : 'up', planned: false, reason: null, from: 'now', since: null, note: '', children: false }
  const win = openForm({ title: t('assets.state_title', { name: a.name }), v, kind: 'dialog', word: t('assets.change_state'),
    fields: (f) => [h('div', { class: 'who sub' }, t('assets.now_state'), statePill(a)), stateFields(f),
      f.choose('from', t('assets.from_when'), ['now', 'hour', 'yesterday', 'week', 'own'].map((x) => [x, t('assets.from_' + x)]), { change: () => { delete f.wrong.since; f.set('since', v.from === 'own' ? Date.now() : null) } }),
      v.from === 'own' && f.moment('since', t('assets.own_time')),
      f.area('note', t('common.note'), { rows: 2 }), kids > 0 && f.toggle('children', t('assets.with_children', { n: kids }))],
    save: async (x) => {
      const since = x.from === 'own' ? x.since : AGO[x.from](new Date()).getTime(), down = x.state === 'down'
      if (since == null || since > Date.now()) { win.f.wrong.since = t(since == null ? 'common.needed' : 'assets.no_future'); return false }
      const args = { id, state: x.state, planned: down ? x.planned : null, reason: down ? x.reason : null, since, note: x.note, children: x.children }
      const out = await call('asset.status', args)
      if (!out?.same) return out
      return await confirmAsk(t('assets.same_time'), t('assets.same_time_text', { when: when(since) }), t('assets.replace')) ? call('asset.status', { ...args, replace: true }) : false
    }, done: () => say(t('assets.state_changed', { name: a.name })) })
  return win
}
function statusLog(id) {
  const win = openWindow({ title: t('assets.state_log'), kind: 'dialog', size: 'wide', body: () => {
    const list = opened('asset')?.id === id ? opened('asset').statuses : []
    return h('div', { class: 'wide-table' }, h('table', {}, h('thead', {}, h('tr', {}, ['common.status', 'assets.start', 'assets.end', 'assets.lasted', 'common.note', 'assets.changed_by'].map((k) => h('th', {}, t(k))), h('th', {}, h('span', { class: 'unseen' }, t('common.delete'))))),
      h('tbody', {}, list.map((x) => h('tr', { 'data-id': x.id }, h('td', {}, statePill(x)), h('td', { class: 'num' }, when(x.since)), h('td', { class: 'num' }, x.until == null ? t('assets.until_now') : when(x.until)), h('td', { class: 'num' }, lasting(x.ms)), h('td', { class: 'wraps' }, x.note || '–'), h('td', {}, nameOf('people', x.by) || '–'),
        h('td', {}, icoBtn('trash', list.length < 2 ? t('assets.last_state') : t('assets.delete_state', { when: when(x.since) }), async () => { if (await confirmAsk(t('assets.delete_state_title'), t('assets.delete_state_body'), t('common.delete'), true)) { await act(() => call('asset.status_delete', { id: x.id })); win.draw() } }, { class: 'icon small', disabled: list.length < 2 })))))))
  } })
}

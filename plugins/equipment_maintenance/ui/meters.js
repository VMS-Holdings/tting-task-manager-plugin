// Readings of machines: the list, the curve, the values and the rules that make a request or a work by themselves.
const MM = { chips: { asset: [], state: [] }, days: 30, rows: null, of: null, all: false }
const RANGES = [7, 30, 90, 0]

const meterPill = (m) => m.state === 'caught' ? pill(t('meter_state.caught'), 'red', 'warn') : m.state === 'calm' ? pill(t('meter_state.calm'), 'green', 'done') : pill(t('meter_state.empty'))
const reading = (n, unit) => n == null ? '–' : `${num(n)}${/^[℃℉%°]/.test(unit) ? '' : ' '}${unit}`

/**
 * The curve of readings. `lines`: [{ value, color, text, dash }], `band`: [low, high] is what is usual, `zones`: [{ from, until, now }] is
 * where it was unusual. Dragging zooms in, two clicks or the button show everything again.
 */
function readingChart({ rows, unit, height, lines = [], band = null, zones = [], label }) {
  let view = null, dragging = null
  const all = () => [rows[0].at, Math.max(rows.at(-1).at, rows[0].at + 1)]
  const zoom = (to) => { view = to; box.redraw(); reset.hidden = !view }
  const reset = btn(t('meters.whole'), () => zoom(null), 'small', { hidden: true })
  const nearer = icoBtn('zoom', t('meters.closer'), () => { const [a, b] = view ?? all(), q = (b - a) / 4; if (b - a > 36e5) zoom([b - q * 2, b]) }, { class: 'icon small' })
  const box = plot({ height, label, left: 48, draw(g) {
    const [from, to] = view ?? all(), shown = rows.filter((r) => r.at >= from && r.at <= to)
    const values = [...shown.map((r) => r.value), ...(view ? [] : lines.map((l) => l.value)), ...(band ?? [])]
    const { y, nodes } = axisY(g, steps(Math.min(...values), Math.max(...values)))
    const x = (at) => g.left + (g.right - g.left) * (at - from) / (to - from), clampX = (at) => Math.max(g.left, Math.min(g.right, x(at)))
    const many = Math.max(2, Math.min(6, Math.floor((g.right - g.left) / 90))), ticks = Array.from({ length: many }, (_, i) => from + (to - from) * i / (many - 1))
    const cursor = s('g'), select = s('rect', { y: g.top, height: g.bottom - g.top, fill: 'var(--blue)', opacity: 0.15, width: 0 })
    const at = (e) => e.clientX - g.box.getBoundingClientRect().left
    const near = (px) => shown.reduce((best, r) => Math.abs(x(r.at) - px) < Math.abs(x(best.at) - px) ? r : best, shown[0])
    const hover = (e) => {
      const px = at(e)
      if (dragging != null) { select.setAttribute('x', Math.max(g.left, Math.min(px, dragging))); select.setAttribute('width', Math.abs(Math.min(g.right, Math.max(g.left, px)) - dragging)); return }
      if (!shown.length) return
      const r = near(px), before = rows[rows.indexOf(r) - 1], diff = before ? r.value - before.value : null
      cursor.replaceChildren(s('circle', { cx: x(r.at), cy: y(r.value), r: 5, fill: 'none', stroke: 'var(--ink)', 'stroke-width': 1.5 }))
      g.box.tip(x(r.at), y(r.value), h('b', {}, reading(r.value, unit)), diff != null && ` (${diff > 0 ? '+' : ''}${num(Number(diff.toFixed(4)))})`, h('div', {}, when(r.at)))
    }
    return [
      band && s('rect', { x: g.left, width: g.right - g.left, y: y(band[1]), height: Math.max(1, y(band[0]) - y(band[1])), fill: 'var(--green-mark)', opacity: 0.13 }),
      zones.filter((z) => z.from <= to && (z.until ?? to) >= from).map((z) => { const a = clampX(z.from), b = z.until == null ? g.right : clampX(z.until); return z.now
        ? [s('rect', { x: a, width: Math.max(2, b - a), y: g.top, height: g.bottom - g.top, fill: 'var(--red)', opacity: 0.13 }), s('path', { d: `M${a} ${g.top}V${g.bottom}`, stroke: 'var(--red)', 'stroke-width': 1.5 }), s('text', { x: a > g.w / 2 ? a - 6 : a + 6, y: g.top + 12, 'text-anchor': a > g.w / 2 ? 'end' : 'start' }, t('meters.began'))]
        : s('path', { d: `M${a} ${g.top - 4}H${Math.max(a + 6, b)}`, stroke: 'var(--ink3)', 'stroke-width': 4 }) }),
      nodes,
      lines.filter((l) => y(l.value) >= g.top && y(l.value) <= g.bottom).map((l) => [s('path', { d: `M${g.left} ${y(l.value)}H${g.right}`, stroke: l.color, 'stroke-width': 1.5, 'stroke-dasharray': '6 5' }), s('text', { x: g.right, y: y(l.value) - 5, 'text-anchor': 'end' }, l.text)]),
      ticks.map((v, i) => s('text', { x: x(v), y: g.h - 6, 'text-anchor': i === 0 ? 'start' : i === ticks.length - 1 ? 'end' : 'middle' }, to - from < 2 * 864e5 ? timeText(v) : dayText(v))),
      s('path', { class: g.first ? 'draw' : null, pathLength: g.first ? 1 : null, d: linePath(shown.map((r) => [x(r.at), y(r.value)])), fill: 'none', stroke: 'var(--blue)', 'stroke-width': 2, 'stroke-linejoin': 'round' }),
      shown.length < 60 && shown.map((r) => { const odd = r.breaks || zones.some((z) => z.now && r.at >= z.from && (z.until == null || r.at <= z.until)); return s('circle', { cx: x(r.at), cy: y(r.value), r: odd ? 4 : 2.5, fill: odd ? 'var(--red)' : 'var(--blue)' }) }),
      select, cursor,
      s('rect', { x: g.left, y: g.top, width: g.right - g.left, height: g.bottom - g.top, fill: 'transparent', onpointermove: hover, onpointerleave: () => { if (dragging == null) { g.box.tip(); cursor.replaceChildren() } },
        onpointerdown: (e) => { dragging = Math.max(g.left, at(e)); g.box.tip(); try { e.target.setPointerCapture(e.pointerId) } catch { /* a press by a script */ } },
        onpointerup: (e) => { const a = dragging, b = Math.max(g.left, Math.min(g.right, at(e))); dragging = null; if (a != null && Math.abs(a - b) > 12) { const back = (px) => from + (to - from) * (px - g.left) / (g.right - g.left); zoom([back(Math.min(a, b)), back(Math.max(a, b))]) } else select.setAttribute('width', 0) },
        ondblclick: () => zoom(null) }),
    ]
  } })
  return { box, tools: [reset, nearer] }
}
const readingTable = (rows, unit, act = null) => h('div', { class: 'scroll', style: 'max-height:240px;overflow:auto' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('meters.when')), h('th', { class: 'right' }, t('meters.value')), act && h('th', {}))), h('tbody', {}, [...rows].reverse().slice(0, 500).map((r) => h('tr', { 'data-id': 'reading' + r.id }, h('td', {}, when(r.at)), h('td', { class: 'right' }, r.breaks ? h('b', { class: 'redtext' }, reading(r.value, unit)) : reading(r.value, unit)), act && h('td', { class: 'right' }, act(r)))))))

async function readRows(meter) {
  const key = `${meter}/${MM.days}`
  const { rows } = await call('readings', { meter, days: MM.days })
  if (U.view !== 'meters' || U.at.meters !== meter) return
  MM.rows = rows
  MM.of = key
  redraw()
}

function ruleText(r, unit) {
  const value = reading(r.value, unit)
  const test = t('meters.test_' + r.test, { value })
  if (r.test.startsWith('every')) return test
  return `${test} · ${t('meters.times_' + r.times, { n: r.n, m: r.m, time: lasting(r.minutes * 6e4) })}`
}
const madeLink = (l) => l.made_number != null && linkBtn(t(l.made_kind === 'work' ? 'meters.made_work' : 'meters.made_request', { n: l.made_number }), () => go(l.made_kind === 'work' ? 'work' : 'requests', l.made_id))

VIEWS.meters = {
  head: () => [headBar('meters', { make: [t('meters.new'), () => FORMS.meter()] }), h('div', { class: 'filters' },
    filterChip(t('common.asset'), 'assets', assetOptions(), MM.chips.asset, redraw), filterChip(t('common.status'), 'meters', enumOptions('meter_state', ['caught', 'calm', 'empty']), MM.chips.state, redraw))],
  body() {
    const words = U.words.meters ?? '', c = MM.chips
    const rows = S.meters.filter((m) => (!c.asset.length || c.asset.includes(m.asset)) && (!c.state.length || c.state.includes(m.state)) && has(words, m.name, m.unit, assetOf(m.asset)?.name))
    if (!S.meters.length) return nothing('sensor', t('meters.empty'), t('meters.empty_more'), btn(t('meters.new'), () => FORMS.meter(), 'main tall'), S.sample ? null : sampleBtn())
    return split('meter', h('div', { class: 'scroll' }, rows.length ? rows.map((m) => listRow('meter', m, {
      picture: art(assetOf(m.asset)?.art ?? 'sensor'),
      mid: [rowTitle(m, m.name), h('span', { class: 'sub cut' }, assetOf(m.asset)?.name ?? nameOf('locations', m.location)), h('div', { class: 'foot' }, meterPill(m), m.overdue && h('span', { class: 'late' }, svg('late', 13), t('meters.overdue')))],
      end: [h('b', { class: 'num' }, m.last ? reading(m.last.value, m.unit) : '–'), m.last && h('span', { class: 'tiny' }, ago(m.last.at)), spark(m.spark, { color: m.state === 'caught' ? 'var(--red)' : 'var(--blue)' })],
    })) : nothingFound(() => { c.asset.length = c.state.length = 0; U.words.meters = ''; redraw() })), meterDetail)
  },
  opened: (d) => { readRows(d.id).catch(sayError) },
}
function meterDetail(d) {
  const rows = MM.of === `${d.id}/${MM.days}` ? MM.rows : null
  const alert = d.alerts.map((id) => byIdIn(S.alerts, id)).find((l) => l && !['solved', 'dismissed'].includes(l.status))
  const curve = rows?.length > 1 && readingChart({ rows, unit: d.unit, height: 260, label: t('meters.chart_of', { name: d.name }), lines: [d.warn != null && { value: d.warn, color: 'var(--amber-mark)', text: t('meters.warn_line', { value: num(d.warn) }) }, d.alarm != null && { value: d.alarm, color: 'var(--red)', text: t('meters.alarm_line', { value: num(d.alarm) }) }].filter(Boolean) })
  const removeReading = async (r) => { if (await confirmAsk(t('meters.ask_reading'), `${reading(r.value, d.unit)} · ${when(r.at)}`, t('common.delete'), true)) await act(() => call('reading.delete', { ids: [r.id] })) }
  return [
    h('div', { class: 'dhead' }, backBtn(), h('h2', {}, d.name), btn([svg('plus', 14), t('meters.write')], () => FORMS.reading(d.id), 'line', { id: 'write-reading' }), btn([svg('edit', 14), t('common.edit')], () => FORMS.meter(d)), moreBtn([
      { text: t('meters.paste'), icon: 'in', act: () => FORMS.import('readings', { meter: d.id }) },
      { text: t('common.delete'), icon: 'trash', danger: true, act: async () => { if (await confirmAsk(t('meters.ask_delete', { name: d.name }), t('meters.ask_delete_body', { n: d.readings_count }), t('common.delete'), true)) await act(() => call('meter.delete', { id: d.id })) } }])),
    h('div', { class: 'scroll' },
      h('div', { class: 'sec' }, h('div', { class: 'who', style: 'gap:16px;flex-wrap:wrap' }, h('b', { class: 'num', style: 'font-size:30px;line-height:1.1' }, d.last ? reading(d.last.value, d.unit) : '–'), h('div', {}, meterPill(d), h('div', { class: 'tiny' }, d.last ? when(d.last.at) : t('meters.none_yet'))), gap(), sampled(d), assetLink(d.asset)),
        d.overdue && h('div', { class: 'note amber', style: 'margin-top:12px' }, svg('clock'), t('meters.overdue_more')),
        alert && h('div', { class: 'note red', style: 'margin-top:12px' }, svg('alerts'), h('span', { class: 'gap' }, alertTitle(alert)), btn(t('meters.see_alert'), () => go('alerts', alert.id), 'small'))),
      h('div', { class: 'sec' }, h('header', {}, segment(RANGES.map((n) => [n, null, n ? t('meters.days', { n }) : t('common.all')]), MM.days, (n) => { MM.days = n; readRows(d.id).catch(sayError); redraw() }), gap(), curve?.tools),
        !rows ? h('div', { class: 'wait', style: 'height:260px' }) : curve ? curve.box : h('p', { class: 'sub' }, t(rows.length ? 'meters.one_value' : 'meters.no_values')),
        rows?.length > 0 && h('details', { style: 'margin-top:8px' }, h('summary', { class: 'link' }, t('meters.values', { n: rows.length })), readingTable(rows, d.unit, (r) => [icoBtn('edit', t('meters.edit_reading'), () => FORMS.reading(d.id, r), { class: 'icon small' }), icoBtn('trash', t('meters.delete_reading'), () => removeReading(r), { class: 'icon small' })]))),
      h('div', { class: 'sec' }, h('header', {}, h('h3', {}, t('meters.rules')), gap(), linkBtn(t('meters.add_rule'), () => ruleForm(d), { id: 'add-rule' })),
        d.rules.length ? h('div', { class: 'lines' }, d.rules.flatMap((r) => [h('div', { 'data-id': 'rule' + r.id }, h('input', { type: 'checkbox', checked: r.active, 'aria-label': t('meters.rule_on'), onchange: () => act(() => call('rule.save', { id: r.id, active: !r.active })) }),
          h('div', { class: 'gap' }, h('div', {}, ruleText(r, d.unit)), h('div', { class: 'tiny' }, t(r.act === 'work' ? 'meters.act_work' : 'meters.act_request'), r.priority !== 'none' && ` · ${t('priority.' + r.priority)}`)),
          icoBtn('edit', t('meters.edit_rule'), () => ruleForm(d, r)), icoBtn('trash', t('meters.delete_rule'), async () => { if (await confirmAsk(t('meters.ask_rule'), ruleText(r, d.unit), t('common.delete'), true)) await act(() => call('rule.delete', { id: r.id })) })),
          ...r.log.slice(0, MM.all ? 50 : 3).map((l) => h('div', { class: 'in', 'data-id': `made${r.id}-${l.at}` }, h('span', { class: 'gap' }, `${when(l.at)} · ${reading(l.value, d.unit)}`), l.outcome === 'made' ? madeLink(l) : h('span', { class: 'sub' }, t('meters.outcome_' + l.outcome)))),
          r.log.length > 3 && !MM.all && h('div', { class: 'in' }, linkBtn(t('meters.all_log', { n: r.log.length }), () => { MM.all = true; redraw() }))]).filter(Boolean)) : h('p', { class: 'sub' }, t('meters.no_rules'))),
      d.kind === 'gauge' && h('div', { class: 'sec' }, h('header', {}, h('h3', {}, t('meters.unusual')), gap(), h('label', { class: 'who' }, h('input', { type: 'checkbox', checked: d.watch, onchange: () => act(() => call('meter.save', { id: d.id, version: d.version, watch: !d.watch })) }), t('meters.watch'))),
        h('p', { class: 'sub' }, !d.watch ? t('meters.not_watching') : d.learning > 0 ? t('meters.learning', { n: d.learning }) : t('meters.watching'))),
      h('div', { class: 'sec' }, storyBox('meter', d)))]
}

FORMS.meter = (d = {}) => openForm({
  title: t(d.id ? 'meters.edit_title' : 'meters.new'), need: ['name', 'unit'],
  v: { id: d.id, version: d.version, name: d.name ?? '', unit: d.unit ?? '', kind: d.kind ?? 'gauge', asset: d.asset ?? null, location: d.location ?? null, every: d.every ?? 'none', every_n: d.every_n ?? 1, warn: d.warn ?? null, alarm: d.alarm ?? null, side: d.side ?? 'high', watch: d.watch ?? true },
  save: (v, force) => call('meter.save', { ...v, force }), done: (out) => go('meters', out.id),
  fields: (f) => [
    h('div', { class: 'pair' }, f.text('name', t('common.name'), { placeholder: t('meters.name_example'), first: true }), f.text('unit', t('meters.unit'), { max: 20, placeholder: '℃, A, mm/s, h' })),
    f.choose('kind', t('meters.kind'), [['gauge', t('meters.gauge')], ['counter', t('meters.counter')]], { hint: t(f.v.kind === 'gauge' ? 'meters.gauge_more' : 'meters.counter_more') }),
    h('div', { class: 'pair' }, f.pick('asset', t('common.asset'), assetOptions, { change: () => { if (f.v.location == null && f.v.asset) f.set('location', assetOf(f.v.asset)?.location ?? null) } }), f.pick('location', t('common.location'), () => optionsOf('locations'), namePick('locations'))),
    h('div', { class: 'pair' }, f.pick('every', t('meters.every'), () => enumOptions('meters.every_unit', ['none', 'hour', 'day', 'week', 'month', 'year']), { change: () => { if (f.v.every == null) f.set('every', 'none') } }), f.v.every !== 'none' && f.v.every && f.number('every_n', t('meters.every_n'), { min: 1, step: 1 })),
    h('div', { class: 'cap', style: 'margin:0' }, t('meters.limits')),
    f.choose('side', t('meters.side'), [['high', t('meters.side_high')], ['low', t('meters.side_low')]]),
    h('div', { class: 'pair' }, f.number('warn', t('meters.warn')), f.number('alarm', t('meters.alarm'))),
    f.v.kind === 'gauge' && f.toggle('watch', t('meters.watch'))],
})

FORMS.reading = (id, r = null) => {
  const m = byIdIn(S.meters, id)
  return openForm({
    title: t(r ? 'meters.edit_reading' : 'meters.write_to', { name: m?.name ?? '' }), kind: 'dialog', need: ['value', 'at'], v: { value: r?.value ?? null, at: r?.at ?? Date.now() },
    fields: (f) => [f.number('value', `${t('meters.value')} (${m?.unit ?? ''})`, { first: true, id: 'reading-value' }), f.moment('at', t('meters.when')), !r && linkBtn(t('meters.paste'), async () => { if (await f.win.close()) FORMS.import('readings', { meter: id }) }, { style: 'align-self:flex-start' })],
    save: (v) => r ? call('reading.save', { id: r.id, at: v.at, value: v.value }) : call('reading.add', { meter: id, rows: [{ at: v.at, value: v.value }] }),
    done: (out) => { if (!r) tellReadings(out); if (U.view === 'meters' && U.at.meters === id) readRows(id).catch(sayError) },
  })
}
/** What new readings did: what was skipped, what a rule made, and what is unusual. */
function tellReadings(out) {
  const made = out.made?.[0]
  if (out.alert) say(t('meters.found_alert'), { act: [t('common.open'), () => go('alerts', out.alert)] })
  else if (made) say(t(made.kind === 'work' ? 'meters.rule_made_work' : 'meters.rule_made_request', { n: made.number }), { act: [t('common.open'), () => go(made.kind === 'work' ? 'work' : 'requests', made.id)] })
  else say(t('meters.added', { n: out.added ?? 1 }) + (out.skipped ? ` ${t('meters.skipped', { n: out.skipped })}` : ''))
}
function ruleForm(m, r = {}) {
  const v = { id: r.id, meter: m.id, test: r.test ?? (m.side === 'low' ? 'below' : 'above'), value: r.value ?? m.warn ?? null, times: r.times ?? 'crossing', n: r.n ?? 5, m: r.m ?? 3, minutes: r.minutes ?? 60, base: r.base ?? m.last?.value ?? null, act: r.act ?? 'request', priority: r.priority ?? 'medium', only_after: r.only_after ?? true, active: r.active ?? true }
  openForm({
    title: t(r.id ? 'meters.edit_rule' : 'meters.add_rule'), v, need: ['value'], save: (x) => call('rule.save', x),
    fields: (f) => {
      const each = f.v.test.startsWith('every')
      return [
        f.choose('test', t('meters.test'), ['above', 'below', 'equal', 'every_up', 'every_down'].map((k) => [k, t('meters.test_name_' + k)])),
        h('div', { class: 'pair' }, f.number('value', `${t(each ? 'meters.step' : 'meters.limit')} (${m.unit})`, { min: each ? 0 : null }), each && f.number('base', t('meters.base'), { hint: t('meters.base_more') })),
        !each && f.choose('times', t('meters.times'), ['each', 'crossing', 'm_of_n', 'lasting'].map((k) => [k, t('meters.times_name_' + k)])),
        !each && f.v.times === 'm_of_n' && h('div', { class: 'pair' }, f.number('n', t('meters.last_n'), { min: 1, step: 1 }), f.number('m', t('meters.of_m'), { min: 1, step: 1 })),
        !each && f.v.times === 'lasting' && f.number('minutes', t('meters.minutes'), { min: 1, step: 1 }),
        f.choose('act', t('meters.then'), [['request', t('meters.act_request')], ['work', t('meters.act_work')]]),
        f.choose('priority', t('common.priority'), ['none', 'low', 'medium', 'high'].map((k) => [k, t('priority.' + k)])),
        f.toggle('only_after', t('meters.only_after')), f.toggle('active', t('meters.rule_on'))]
    },
  })
}

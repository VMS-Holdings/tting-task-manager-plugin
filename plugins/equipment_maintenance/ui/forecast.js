// When a part runs out and until when it has to be ordered: three days, the line of the stock and every day as a table.
FORMS.forecast = (id) => {
  const p = partOf(id)
  if (!p) return
  let span = 90, data = null, asks = 0, table = false, day = null, drawn = null
  const read = async () => {
    const mine = ++asks
    data = null; day = null; drawn = null; win.draw()
    try { const out = await call('forecast', { id, days: span }); if (mine === asks) data = out } catch (e) { if (mine === asks) { sayError(e); data = { failed: true } } }
    if (mine === asks && WINDOWS.includes(win)) win.draw()
  }
  const card = (text, d, under, color) => h('div', { class: 'date ' + (d ? color : '') }, h('span', { class: 'sub' }, text), h('b', { class: d ? '' : 'calm' }, d ? goodDay(d) : t('forecast.not_within', { n: data.days_ahead })), h('span', { class: 'tiny' }, under))
  const away = (d) => d == null ? '' : daysFrom(d) === 0 ? dayText(d) : relative(daysFrom(d), 'day')
  const open = (view, x) => leaveTo(view, x.id)
  function body() {
    if (!data) return [h('div', { class: 'dates' }, [1, 2, 3].map(() => h('div', { class: 'wait', style: 'height:88px' }))), h('div', { class: 'wait', style: 'height:300px' })]
    if (data.failed) return h('div', { class: 'empty' }, svg('warn', 28), h('p', {}, t('error.failed')), btn(t('common.retry'), read))
    const color = riskColor(data.risk), unit = p.unit, left = data.days.at(-1)
    return [
      h('div', { class: 'dates' }, card(t('parts.day_out'), data.out, data.out ? away(data.out) : t('forecast.left_then', { day: goodDay(left.day), n: qty(left.stock, unit) }), color),
        data.low == null ? h('div', { class: 'date' }, h('span', { class: 'sub' }, t('parts.day_low')), h('b', { class: 'calm' }, t('forecast.no_low')), linkBtn(t('forecast.set_low'), async () => { if (await win.close()) FORMS.part(partValues(opened('part')?.id === id ? opened('part') : await call('detail', { kind: 'part', id }))) }, { class: 'link sub2' })) : card(t('parts.day_low'), data.order_low, data.stock < data.low ? t('forecast.under_low', { n: qty(data.low, unit) }) : away(data.order_low), color),
        card(t('parts.day_keep'), data.order_out, away(data.order_out), color)),
      h('div', { class: 'facts' }, h('span', {}, t('forecast.now'), h('b', { class: data.stock <= 0 ? 'redtext' : '' }, qty(data.stock, unit))), h('span', {}, t('parts.low'), h('b', {}, data.low == null ? '–' : qty(data.low, unit))), h('span', {}, t('parts.lead'), h('b', {}, `${unitText(data.lead, 'day')} (${t('parts.lead_' + data.lead_from)})`)), gap(),
        h('span', { class: 'who' }, t('forecast.span'), h('span', { class: 'seg', role: 'group', 'aria-label': t('forecast.span') }, [30, 60, 90, 180].map((n) => h('button', { type: 'button', 'aria-pressed': n === span, onclick: () => { if (n !== span) { span = n; read() } } }, unitText(n, 'day')))))),
      data.late_orders > 0 && h('div', { class: 'note amber' }, svg('late'), t('forecast.late_orders', { n: data.late_orders })),
      drawn ??= forecastChart(data, unit, (d) => { day = day === d ? null : d; drawn.mark(day); win.draw() }),
      day ? dayBox(data.days.find((x) => x.day === day)) : h('p', { class: 'tiny' }, t('forecast.press')),
      table && dayTable(),
    ]
  }
  const dayBox = (d) => h('div', { class: 'day-box', role: 'status' }, h('div', { class: 'who' }, h('b', {}, goodDay(d.day)), h('span', { class: 'sub gap' }, t('forecast.left', { n: qty(d.stock, p.unit) })), icoBtn('x', t('common.close'), () => { day = null; drawn.mark(null); win.draw() }, { class: 'icon small' })),
    h('div', { class: 'lines' }, d.works.map((w) => h('button', { type: 'button', 'data-id': 'work' + w.id, onclick: () => open('work', w) }, svg('work'), h('span', { class: 'cut gap' }, `#${w.number} ${w.title}`), h('span', { class: 'num redtext' }, '−' + qty(w.qty, p.unit)))), d.orders.map((o) => h('button', { type: 'button', 'data-id': 'order' + o.id, onclick: () => open('orders', o) }, svg('orders'), h('span', { class: 'cut gap' }, o.number), h('span', { class: 'num greentext' }, '+' + qty(o.qty, p.unit)))),
      d.other > 0 && h('div', {}, svg('minus'), h('span', { class: 'gap' }, t('forecast.other')), h('span', { class: 'num' }, '−' + qty(d.other, p.unit))), !d.works.length && !d.orders.length && !(d.other > 0) && h('div', { class: 'sub' }, t('forecast.quiet_day'))))
  const dayTable = () => h('div', { class: 'wide-table', id: 'days' }, h('table', {}, h('thead', {}, h('tr', {}, ['common.date', 'forecast.by_work', 'forecast.by_order', 'forecast.other', 'parts.stock', 'parts.risk'].map((k, i) => h('th', { class: i && i < 5 ? 'right' : '' }, t(k))))),
    h('tbody', {}, data.days.map((d) => h('tr', { class: d.last ? 'last-day' : '' }, h('td', {}, h('span', { class: 'who' }, goodDay(d.day), d.last && pill(t('forecast.last_day'), 'blue', 'orders'))), h('td', { class: 'right' }, d.work ? '−' + num(d.work, 2) : ''), h('td', { class: 'right' }, d.order ? '+' + num(d.order, 2) : ''), h('td', { class: 'right' }, d.other ? '−' + num(d.other, 2) : ''), h('td', { class: 'right strong ' + (d.stock <= 0 ? 'redtext' : '') }, num(d.stock, 2)), h('td', {}, riskPill(d.risk)))))))
  const win = openWindow({ title: t('forecast.title', { name: p.name }), kind: 'dialog', size: 'widest', marks: () => data?.risk && riskPill(data.risk), body,
    foot: () => [btn(t(table ? 'forecast.hide_table' : 'forecast.show_table'), () => { table = !table; win.draw(); if (table) win.box.querySelector('#days')?.scrollIntoView({ block: 'start', behavior: 'smooth' }) }, '', { 'aria-expanded': table, disabled: !data?.days }), gap(), btn(t('parts.make_order'), () => FORMS.order({ items: [{ part: id }] }, () => { if (WINDOWS.includes(win)) read() }), 'main tall', { id: 'make-order' })] })
  read()
  return win
}
/** The stock of the days to come. Days with works or orders have a button; `mark(day)` shows which one is open. */
function forecastChart(data, unit, press) {
  const days = data.days, values = days.map((d) => d.stock), over = h('div', { class: 'over dots' }), tall = innerHeight >= 720 ? 320 : 240
  const ticks = steps(Math.min(0, ...values), Math.max(1, data.low ?? 0, ...values), 5)
  let chosen = null
  const mark = (d) => { chosen = d; for (const b of over.children) b.setAttribute('aria-pressed', String(b.dataset.day === d)) }
  const box = plot({ height: tall, label: t('forecast.label', { from: qty(values[0], unit), to: qty(values.at(-1), unit), day: dayText(days.at(-1).day) }), left: 44, right: 14, top: 34, draw: (g) => {
    const axis = axisY(g, ticks), x = (i) => g.left + (g.right - g.left) * i / Math.max(1, days.length - 1), points = days.map((d, i) => [x(i), axis.y(d.stock)]), line = linePath(points), zero = axis.y(0), each = Math.ceil(days.length / Math.max(2, Math.floor((g.right - g.left) / 90)))
    const flags = new Map()
    for (const [d, text] of [[data.order_low, t('parts.day_low')], [data.order_out, t('parts.day_keep')], [data.out, t('parts.day_out')]]) if (d) flags.set(d, [...(flags.get(d) ?? []), text])
    const spots = [...flags].map(([d, words]) => [days.findIndex((k) => k.day === d), words.join(' · ')]).filter(([i]) => i >= 0).sort((a, b) => a[0] - b[0])
    over.replaceChildren(...days.map((d, i) => (d.works.length || d.orders.length) && h('button', { type: 'button', 'data-day': d.day, 'aria-pressed': d.day === chosen, 'aria-label': t('forecast.open_day', { day: dayText(d.day), n: d.works.length + d.orders.length }), class: d.orders.length ? 'in' : 'out', style: `left:${x(i)}px;top:${axis.y(d.stock)}px`, onclick: () => press(d.day), onpointerenter: () => hint(i), onpointerleave: () => box.tip() })).filter(Boolean))
    const hint = (i) => box.tip(x(i), axis.y(days[i].stock), h('b', {}, goodDay(days[i].day)), h('div', {}, t('forecast.left', { n: qty(days[i].stock, unit) })))
    return [axis.nodes, s('path', { d: `${line}L${g.right} ${zero}L${g.left} ${zero}Z`, fill: 'var(--violet-mark)', opacity: .2 }), s('path', { d: line, class: g.first ? 'draw' : '', pathLength: 1, fill: 'none', stroke: 'var(--violet-mark)', 'stroke-width': 2, 'stroke-linejoin': 'round' }),
      s('path', { d: `M${g.left} ${zero}H${g.right}`, stroke: 'var(--ink)', 'stroke-width': 2 }),
      data.low != null && [s('path', { d: `M${g.left} ${axis.y(data.low)}H${g.right}`, stroke: 'var(--amber-mark)', 'stroke-width': 1.5, 'stroke-dasharray': '10 6' }), s('text', { x: g.right - 4, y: axis.y(data.low) - 6, 'text-anchor': 'end' }, `${t('parts.low')} ${num(data.low, 2)}`)],
      spots.map(([i, text], n) => { const late = x(i) > g.right - 200; return [s('path', { d: `M${x(i)} ${8 + n * 13}V${g.bottom}`, stroke: 'var(--ink3)', 'stroke-dasharray': '3 4' }), s('text', { x: x(i) + (late ? -5 : 5), y: 12 + n * 13, 'text-anchor': late ? 'end' : 'start', class: 'flag' }, text)] }),
      days.map((d, i) => i % each === 0 && s('text', { x: x(i), y: g.bottom + 17, 'text-anchor': i ? 'middle' : 'start' }, goodDay(d.day))),
      s('rect', { x: g.left, y: g.top, width: Math.max(0, g.right - g.left), height: g.bottom - g.top, fill: 'transparent', onpointermove: (e) => hint(Math.max(0, Math.min(days.length - 1, Math.round((e.offsetX - g.left) / (g.right - g.left) * (days.length - 1))))), onpointerleave: () => box.tip() })]
  } })
  return Object.assign(h('div', { class: 'overlaid' }, box, over), { mark })
}

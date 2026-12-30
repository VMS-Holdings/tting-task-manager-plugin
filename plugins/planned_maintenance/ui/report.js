// The reports: overdue, hours by month, critical parts, states, history, changes.
SCREENS.reports = () => {
  const all = (U.filters.report ??= {}), sub = U.at.sub, f = (all[sub] ??= {})
  if (all.vessel && !vesselOf(Number(all.vessel))) delete all.vessel
  return h('div', { class: 'page' }, REPORTS[sub](f, all.vessel ? { vessel: Number(all.vessel) } : {}))
}
const setIn = (f, k) => (v) => { if (v) f[k] = v; else delete f[k]; draw(); keepView() }
const shipPick = () => select(U.filters.report.vessel, [['', t('filter.vessel')], ...S.vessels.map((v) => [v.id, vesselName(v)])], setIn(U.filters.report, 'vessel'), { id: 'r-vessel', 'aria-label': t('col.vessel') })
const period = (f) => range(f, '', t('report.period'), 'date', (k, v) => setIn(f, k)(v))
const between = (f) => ({ ...(f.from && { from: f.from }), ...(f.to && { to: f.to }) })
/** One report. `r` is undefined while it is asked for; `what` and `args` go into the file. */
const report = ({ filters, what, args, r, none, above }, table) => h('div', { class: 'card wide' }, h('div', { class: 'bar wrap' }, shipPick(), filters, h('span', { class: 'gap' }), icoBtn('download', t('act.excel'), () => exportFile(what, args), { id: 'report-excel', disabled: !r?.rows.length })),
  !r ? loading() : [above, r.rows.length ? h('div', { class: 'fill', key: what }, table(r.rows), moreRows(r)) : empty(none)])
/** The answer has every row; the screen draws 200 of them at a time. */
function firstRows(name, r) {
  if (!r) return
  const n = pages.get(name) ?? 1
  return { ...r, rows: r.rows.slice(0, n * PAGE), total: r.rows.length, more: r.rows.length > n * PAGE ? () => { pages.set(name, n + 1); draw() } : null }
}
/** `heads`: keys of `col.`, with `r ` before a column of numbers. */
const lines = (heads, rows, cls = '') => h('table', { class: `rows-table ${cls}`.trim() }, h('thead', {}, h('tr', {}, heads.map((k) => { const right = k.startsWith('r '), key = right ? k.slice(2) : k; return h('th', { class: right ? 'r' : null }, key.includes('.') ? t(key) : t(`col.${key}`)) }))), h('tbody', {}, rows))
const cut = (text) => h('span', { class: 'line block', title: text }, text)
const shipCell = (id) => h('td', {}, cut(vesselOf(id)?.name ?? '-'))
const partCell = (x) => h('td', {}, nameBtn(x.name), x.path.length > 0 && h('span', { class: 'note' }, cut(x.path.join(' › '))))
const stateCell = (c) => h('td', { class: 'nowrap' }, h('span', { class: `worn ${c}` }, t(`condition.${c || 'unknown'}`)))
const goPart = (x) => go('vessel', { id: x.vessel, sub: 'parts', part: x.component })
const partRow = (x, ...cells) => h('tr', { key: x.component, 'data-component': x.component, onclick: () => goPart(x) }, shipCell(x.vessel), partCell(x), stateCell(x.condition), cells)

const REPORTS = {
  overdue: (f, about) => {
    const which = f.which ?? 'all', args = { ...about, ...between(f), which }, r = firstRows(`overdue${JSON.stringify(args)}`, askSoft('overdue', 'report.overdue', args))
    return report({ filters: [select(which, ['all', 'open', 'late'].map((k) => [k, t(`report.${k}`)]), setIn(f, 'which'), { id: 'r-which', 'aria-label': t('report.which') }), period(f)], what: 'overdue', args, r, none: t('report.none'),
      above: h('div', { class: 'sums' }, [['n_open', r?.totals.open], ['n_late', r?.totals.late], ['avg_late', r?.totals.avg_late]].map(([k, n]) => h('div', {}, h('b', { class: 'num' }, n == null ? '-' : k === 'avg_late' ? t('unit.days', { n }) : comma(n)), h('span', { class: 'note' }, t(`report.${k}`))))) },
    (rows) => lines(['vessel', 'job', 'part', 'due', 'done_on', 'r late', 'flags', 'r moves', 'reason'], rows.map((x) => h('tr', { key: `${x.job}-${x.completion}`, onclick: () => (x.completion ? openWindow({ kind: 'completion', id: x.completion }) : openJob(x.job)) }, shipCell(x.vessel), h('td', {}, nameBtn(x.name)), h('td', {}, cut(x.component_name)), h('td', { class: 'num nowrap' }, date(x.due)), h('td', { class: 'num nowrap' }, x.done_on ? date(x.done_on) : h('span', { class: 'late' }, t('report.open'))), h('td', { class: 'num r nowrap' }, t('unit.days', { n: x.late })), h('td', {}, x.critical && flagPic('critical')), h('td', { class: 'num r' }, x.moves > 0 && comma(x.moves)), h('td', {}, cut(x.reason)))), 'overdue'))
  },
  hours: (f, about) => {
    const now = Number(S.today.slice(0, 4)), year = Number(f.year ?? now), args = { ...about, year }, r = firstRows(`hours${JSON.stringify(args)}`, askSoft('monthly', 'hours.monthly', args))
    return report({ filters: select(year, Array.from({ length: 11 }, (_, i) => [now - i, String(now - i)]), setIn(f, 'year'), { id: 'r-year', 'aria-label': t('year.year') }), what: 'hours', args, r, none: t('hours.none'), above: h('p', { class: 'note under' }, t('report.hours_note')) },
      (rows) => h('table', { class: 'rows-table months' }, h('thead', {}, h('tr', {}, h('th', {}, t('col.part')), Array.from({ length: 12 }, (_, m) => h('th', { class: 'r' }, monthName(m))), h('th', { class: 'r' }, t('col.total')))), h('tbody', {}, rows.map((x) => h('tr', { key: x.component, onclick: () => go('vessel', { id: x.vessel, sub: 'hours', meter: x.component }) }, h('td', {}, nameBtn(x.name), h('span', { class: 'note' }, cut(vesselOf(x.vessel)?.name))), Array.from({ length: 12 }, (_, m) => h('td', { class: `num r${x.months?.[m] ? '' : ' none'}` }, x.months?.[m] != null ? comma(x.months[m]) : '-')), h('td', { class: 'num r' }, h('b', {}, x.total != null ? comma(x.total) : '-')))))))
  },
  critical: (f, about) => report({ what: 'critical', args: about, r: firstRows('critical', askSoft('critical', 'report.critical', about)), none: t('report.no_critical') }, (rows) => lines(['vessel', 'part', 'condition', 'r report.overdue_n', 'next', 'r jobs'], rows.map((x) => partRow(x, h('td', { class: 'r' }, square(x.overdue, 'critical')), h('td', { class: 'num nowrap' }, x.next_due ? date(x.next_due) : t('due.none')), h('td', { class: 'num r' }, comma(x.jobs)))))),
  conditions: (f, about) => {
    const args = { ...about, ...(f.condition && { condition: f.condition }) }
    return report({ filters: select(f.condition, [['', `${t('condition.fair')} · ${t('condition.bad')}`], ...['bad', 'fair', 'good'].map((k) => [k, t(`condition.${k}`)])], setIn(f, 'condition'), { id: 'r-condition', 'aria-label': t('col.condition') }), what: 'conditions', args, r: firstRows('conditions', askSoft('conditions', 'report.conditions', args)), none: t('report.none') },
      (rows) => lines(['vessel', 'part', 'condition', 'report.since', 'r report.overdue_n', 'r jobs'], rows.map((x) => partRow(x, h('td', { class: 'num nowrap' }, date(x.on)), h('td', { class: 'r' }, square(x.overdue, 'overdue')), h('td', { class: 'num r' }, comma(x.jobs))))))
  },
  history: (f, about) => historyCard(f, about, null, true, shipPick()),
  changes: (f, about) => {
    const args = { ...about, ...between(f), ...(f.target && { target: f.target }), ...(f.q?.trim() && { q: f.q.trim() }) }
    return report({ filters: [select(f.target, [['', t('report.kind_all')], ...TARGETS.map((k) => [k, t(`target.${k}`)])], setIn(f, 'target'), { id: 'r-target', 'aria-label': t('col.what') }), period(f), searchBox(f.q, setIn(f, 'q'), t('report.search_changes'), 'changes-q')], what: 'changes', args, r: askPages('changes', 'changes.list', args), none: t('report.none') },
      (rows) => lines(['when', 'who', 'what', 'field', 'from', 'to'], rows.map((c) => { const open = openChange(c); return h('tr', { key: c.id, class: open ? null : 'still', onclick: open }, h('td', { class: 'num nowrap' }, moment(c.at)), h('td', { class: 'nowrap' }, whoText(c)), h('td', {}, nameBtn(c.name || t(`target.${c.target}`), !open), h('span', { class: 'note' }, cut([t(`target.${c.target}`), vesselOf(c.vessel)?.name].filter(Boolean).join(' · ')))), h('td', { class: 'nowrap' }, changeName(c)), h('td', {}, cut(changeText(c.field, c.was))), h('td', {}, cut(changeText(c.field, c.now)))) }), 'changes'))
  },
}

// ---------- what changed ----------
const TARGETS = ['vessel', 'part', 'def', 'job', 'completion', 'hours', 'stay', 'comment', 'file', 'settings', 'move']
const changeName = (c) => fieldName(c.field)
const whoText = (c) => [c.by, c.ai && h('span', { class: 'pill ai' }, t('report.ai'))]
function changeText(k, v) {
  if (typeof v === 'number' && k === 'minutes') return took(v) || '-'
  if (typeof v === 'number' && ['hours', 'due_hours', 'done_hours', 'last_hours'].includes(k)) return hours(v)
  const warn = k === 'warn' && /^(\d+) (day|week|month|hour)$/.exec(v)
  return !warn ? valueText(k, v) : warn[2] === 'hour' ? hours(Number(warn[1])) : `${comma(Number(warn[1]))} ${t(`unit.${warn[2]}`)}`
}
const wasNow = (c) => (c.was == null && c.now == null ? '' : `${changeText(c.field, c.was)} → ${changeText(c.field, c.now)}`)
/** Where a change leads, or null when there is nothing left to open. */
function openChange({ target, target_id: id, vessel, field }) {
  if (field === 'deleted' || (vessel && !vesselOf(vessel))) return null
  return {
    vessel: () => go('vessel', { id }), part: () => (vessel ? go('vessel', { id: vessel, sub: 'parts', part: id }) : go('fleet', { sub: 'parts', part: id })), def: () => openWindow({ kind: 'def', id }),
    job: () => openJob(id), completion: () => openWindow({ kind: 'completion', id }), hours: vessel && (() => go('vessel', { id: vessel, sub: 'hours' })), stay: vessel && (() => go('vessel', { id: vessel, sub: 'year' })), settings: () => openWindow({ kind: 'settings' }),
  }[target] ?? null
}

// One week as a table, and the last eight as bars.
/** `from` is null for the week that has today. */
const K = { from: null, turn: 0, data: null }
async function loadWeek(from = K.from) {
  const mine = ++K.turn
  const data = await call('week', from ? { from } : {})
  if (mine !== K.turn) return
  Object.assign(K, { data, from: data.current ? null : data.from })
  draw()
}
const turnWeek = (from) => loadWeek(from).catch(sayError)

function drawWeek() {
  const w = K.data
  if (!w) return h('p', { class: 'none-yet' }, spin(), ' ', t('common.loading'))
  const totals = (week, row = false) => [h('td', { class: 'num share' }, share(week)), h('td', { class: 'num rate' }, week.t ? percent(week.rate) : '-')]
  return [
    h('div', { class: 'bar weekbar' }, h('h2', {}, rangeText('week.range', w.from, w.to)), h('span', { class: 'gap' }),
      btn([svg('left', 14), t('week.prev')], () => turnWeek(shiftDay(w.from, -7)), 'small', { id: 'week-prev', disabled: !w.prev }),
      btn(t('week.this'), () => turnWeek(null), 'small', { id: 'week-this', disabled: w.current }),
      btn([t('week.next'), svg('right', 14)], () => turnWeek(shiftDay(w.from, 7)), 'small', { id: 'week-next', disabled: !w.next })),
    w.rows.length ? h('div', { class: 'scroll' }, h('table', { class: 'week' },
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, h('span', { class: 'hid' }, t('week.habit'))), w.days.map((d) => h('th', { scope: 'col', class: d === w.today ? 'today' : '', 'aria-label': fullDay(d) }, h('span', {}, dayText(d, { weekday: 'short' })), h('b', { class: 'num' }, dayText(d, { day: 'numeric' })))),
        h('th', { scope: 'col', class: 'share' }, t('week.done')), h('th', { scope: 'col', class: 'rate' }, t('week.rate'), w.current && h('small', {}, t('week.so_far'))))),
      h('tbody', {}, w.rows.map(({ habit, cells, week }) => h('tr', { 'data-k': `week-${habit.id}` }, h('th', { scope: 'row' }, h('span', { class: 'whose' }, face(habit), h('button', { class: 'name', type: 'button', onclick: () => openHabit(habit.id) }, habit.name), habit.archived && tag('common.archived'))),
        cells.map((c) => h('td', { class: 'day' }, dayCell(habit, c))), totals(week)))),
      h('tfoot', {}, h('tr', {}, h('th', { scope: 'row', colspan: 8 }, t('week.all')), totals(w.total))))) : h('p', { class: 'none-yet' }, t('week.none')),
    h('section', { class: 'eight' }, h('h3', {}, t('week.eight')), h('ol', {}, w.eight.map((x) => h('li', { class: x.current ? 'current' : '' },
      h('b', { class: 'num' }, percent(x.rate)), h('span', { class: 'barbox', 'aria-hidden': 'true' }, x.rate != null && h('i', { style: `height: ${Math.max(2, x.rate)}%` })), h('span', { class: 'hint num' }, shortDay(x.from)), x.current && h('span', { class: 'hint' }, t('week.so_far')))))),
    h('div', { class: 'bar starts' }, h('label', { class: 'bar' }, t('week.starts_on'), select(w.week_start, [['monday', t('week.monday')], ['sunday', t('week.sunday')]], (day) => run('week-start', async () => { await call('week_start', { day }); if (K.from) K.from = shiftDay(K.from, 3) }), { id: 'week-start' })), h('span', { class: 'hint' }, t('week.starts_note'))),
  ]
}

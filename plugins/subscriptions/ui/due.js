// What is going to be paid: the rest of this month, twelve months, and the days.
const monthName = (month) => dateText(month, { month: 'long' })
function drawDue() {
  const d = S.due
  put('at-due',
    h('section', { class: 'part' }, h('h2', {}, t('due.left')),
      d.left.n ? h('p', { class: 'fig' }, money(d.left.sum), h('small', {}, t('top.count', { n: d.left.n }))) : h('p', { class: 'empty' }, t('due.left_none'))),
    d.months.some((m) => m.sum > 0) && yearChart(d),
    dueList(d),
    d.no_date.length > 0 && h('section', { class: 'part' }, h('h2', {}, t('due.no_date', { n: d.no_date.length })),
      d.no_date.map((id) => S.subs.find((s) => s.id === id)).filter(Boolean).map((s) => h('div', { class: 'item' }, h('span', { class: 'who' }, s.name), btn(t('due.set_date'), () => openSub(s, { at: 'date' }), 'small', { 'data-act': 'date', 'data-id': s.id })))))
}

function yearChart(d) {
  const top = Math.max(...d.months.map((m) => m.sum))
  const peak = d.months.findIndex((m) => m.month === d.peak), picked = d.months.findIndex((m) => m.month === d.month)
  /** Two amounts side by side would run into each other, so the picked month wins. The peak is in the sentence above too. */
  const told = (n) => n === picked || (n === peak && (picked < 0 || Math.abs(peak - picked) !== 1))
  return h('section', { class: 'part' }, h('h2', {}, t('due.year')),
    h('p', { class: 'lead' }, peak < 0 ? t('due.same', { amount: money(top) }) : t('due.peak', { month: monthName(d.peak), amount: money(d.months[peak].sum) })),
    h('div', { class: 'chart' }, d.months.map((m, n) => h('button', {
      class: 'bar' + (n === peak ? ' peak' : ''), type: 'button', 'data-month': m.month, 'aria-pressed': String(n === picked),
      'aria-label': t('due.bar', { month: dateText(m.month, { year: 'numeric', month: 'long' }), amount: money(m.sum) }),
      onclick: () => goMonth(n === picked ? null : m.month),
    },
    h('span', { class: 'tower' }, told(n) && h('span', { class: 'top' }, money(m.sum)), h('i', { style: `--part:${m.sum / top}` })),
    h('span', { class: 'mon' }, dateText(m.month, { month: 'short' })),
    h('span', { class: 'yr' }, n === 0 || m.month.endsWith('-01') ? m.month.slice(0, 4) : '')))))
}
async function goMonth(month) {
  U.month = month
  await load()
  if (!month && document.activeElement === document.body) byId('tab-due').focus()
}

function dueList(d) {
  const days = new Map()
  for (const x of d.list) days.set(x.date, [...(days.get(x.date) ?? []), x])
  return h('section', { class: 'part' },
    h('header', {}, h('h2', {}, d.month ? t('due.of_month', { month: monthName(d.month) }) : t('due.next30')),
      d.n > 0 && h('span', { class: 'fig' }, money(d.sum), h('small', {}, t('top.count', { n: d.n }))),
      d.month && btn(t('due.back'), () => goMonth(null), 'small', { id: 'back30' })),
    d.list.length ? h('ol', { class: 'days' }, [...days].map(([day, list]) => h('li', {}, h('h3', {}, dayText(day, true)), h('div', {}, list.map((x) => {
      const s = S.subs.find((one) => one.id === x.id)
      return h('button', { class: 'pay', type: 'button', 'data-id': x.id, 'data-date': x.date, onclick: () => s && openSub(s) },
        h('span', { class: 'who' }, x.name, x.after_trial && tag(t('due.after_trial'))),
        h('span', { class: 'much' }, money(x.amount, x.currency)),
        x.currency !== S.currency && h('span', { class: 'month' }, x.base == null ? t('due.no_rate') : money(x.base)))
    }))))) : h('p', { class: 'empty' }, t(d.month ? 'due.none_month' : 'due.none30')))
}

// How much one person worked and rested up to now, and fourteen days side by side.

/** The tab as one element, with `refresh()`. `onopen(date)` goes to a day. */
function recentTab(crewId, { onopen = (date) => go('sheet', { crew_id: crewId, date, tab: 'day' }) } = {}) {
  const el = h('div', { class: 'recent' })
  function sums(key, v) {
    const box = (kind, q) => h('div', { class: `amount-of ${kind}` }, h('span', { class: 'hint' }, t(`common.${kind}`)), h('b', { class: 'num' }, long(q)))
    return h('section', { class: 'panel sums' }, h('h3', {}, t(`recent.${key}`)), v ? h('div', { class: 'sums-two' }, box('work', v.work), box('rest', v.rest)) : h('p', { class: 'hint' }, t('recent.none')))
  }
  function column(x) {
    const label = x.off ? `${dayWeek(x.date)}, ${t('sheet.c_off')}` : t('recent.bar', { date: dayWeek(x.date), work: long(x.work), bad: x.bad ? long(x.bad) : t('common.none') })
    const bar = (cls, q) => h('i', { class: cls, style: `height:${(q / CELLS) * 100}%` })
    return h('button', { type: 'button', class: ['col', x.future && 'future', x.off && 'off', x.date === BOOT.today && 'today'].filter(Boolean).join(' '), 'data-date': x.date, disabled: x.off, 'aria-label': label, title: label, onclick: () => onopen(x.date) },
      h('span', { class: 'col-bars' }, !x.off && [bar('b-work', x.work), x.bad > 0 && bar('b-red', x.bad)]),
      h('span', { class: 'col-day num' }, dayShort(x.date)), h('span', { class: 'col-work num' }, x.off ? '' : total(x.work)),
      h('span', { class: 'col-bad num' }, x.off ? '' : x.bad ? total(x.bad) : svg('check', 13)))
  }
  function walk(e) {
    const by = { ArrowLeft: 'previousElementSibling', ArrowRight: 'nextElementSibling' }[e.key]
    if (!by) return
    e.preventDefault()
    for (let x = e.target.closest('.col')?.[by]; x; x = x[by]) if (x.matches('.col:not(:disabled)')) return x.focus()
  }
  async function read() {
    const d = await call('recent', { crew_id: crewId })
    swap(el, h('div', { class: 'recent-sums' }, sums('day', d.day), sums('week', d.week)),
      h('section', { class: 'panel chart' }, h('div', { class: 'row' }, h('h3', {}, t('recent.chart')), h('span', { class: 'gap' }), legend('work', 'bad')),
        h('div', { class: 'chart-box', role: 'group', 'aria-label': t('recent.chart'), onkeydown: walk },
          h('div', { class: 'chart-lines', 'aria-hidden': 'true' }, [24, 18, 12, 6, 0].map((x) => h('span', { style: `bottom:${(x / 24) * 100}%` }, h('b', { class: 'num' }, x ? t('time.h', { h: x }) : '0')))),
          h('div', { class: 'chart-names hint', 'aria-hidden': 'true' }, h('span', {}, t('recent.col_work')), h('span', {}, t('recent.col_bad'))),
          d.days.map(column))))
  }
  el.refresh = () => read().catch(sayError)
  read().catch((e) => el.replaceChildren(h('section', { class: 'panel nothing' }, h('p', {}, errorText(e)))))
  return el
}

// The record: the last days, the boxes, the days ahead and the cards that go wrong.
let statsDeck = null
let R = null
const STATS = {
  read: () => call('stats', statsDeck == null ? {} : { deck: statsDeck }),
  take: (r) => { R = r },
  lost: () => { statsDeck = null; load() },
  draw: drawStats,
}
function drawStats() {
  const pick = (v) => { statsDeck = S.decks.find((d) => String(d.id) === v)?.id ?? null; load() }
  show(h('div', { class: 'title' }, heading(t('tabs.stats')), h('span', { class: 'gap' }),
    select(statsDeck, [['', t('stats.all')], ...S.decks.map((d) => [d.id, d.name])], pick, { id: 'stats-deck', 'aria-label': t('stats.filter') })),
  R.any ? h('div', { class: 'stats' }, weekCard(), boxCard(), aheadCard(), oftenCard())
    : h('section', { class: 'card empty' }, h('p', {}, t('stats.empty')), h('div', { class: 'acts' },
      btn(t('today.start'), () => S.due ? startStudy({ source: 'due' }) : go('today'), 'accent', { id: 'start' }))))
}
const card = (id, title, note, ...body) => h('section', { class: 'card', id }, h('header', {}, h('h2', {}, title), note), body)
const weekday = (day) => dayText(day, { weekday: 'short' })
/** Seven columns. `rows`: how high, what is written over and under it, and the whole of it in words. */
function columns(rows) {
  const top = Math.max(1, ...rows.map((r) => r.n))
  return h('ol', { class: 'columns' }, rows.map((r) => h('li', {}, h('span', { class: 'unseen' }, r.words),
    h('div', { class: 'column', 'aria-hidden': 'true' }, h('b', { class: 'num' }, comma(r.n)), h('i', { class: r.n ? '' : 'none', style: `height:${r.n / top * 100}%` })),
    h('div', { class: 'foots', 'aria-hidden': 'true' }, h('span', {}, r.name), r.sub != null && h('span', { class: 'sub num' }, r.sub)))))
}
const weekCard = () => card('week', t('stats.week'), h('span', { class: 'sub num' }, `${t('stats.week_sum', { total: R.answered, right: R.right })} · ${percent(R.percent)}`),
  columns(R.week.map((d) => ({ n: d.seen, name: weekday(d.date), sub: percent(d.percent), words: `${dayText(d.date)}, ${count(d.seen)}, ${t('today.right')} ${percent(d.percent)}` }))),
  h('p', { class: 'hint' }, t('stats.week_note')))
const aheadCard = () => card('ahead', t('stats.ahead'), null, columns(R.ahead.map((d, i) => {
  const name = i === 0 ? t('stats.today') : i === 1 ? t('stats.tomorrow') : weekday(d.date)
  return { n: d.n, name, sub: dayText(d.date, { month: 'numeric', day: 'numeric' }), words: `${i < 2 ? name : dayText(d.date)}, ${count(d.n)}` }
})))
function boxCard() {
  const top = Math.max(1, ...R.boxes)
  return card('boxes', t('stats.boxes'), null, h('ol', { class: 'bars' }, R.boxes.map((n, i) => h('li', {},
    h('span', {}, `${t('field.box')} ${comma(i + 1)}`, h('span', { class: 'sub' }, t('stats.box', { days: R.days[i] }))),
    h('span', { class: 'bar', 'aria-hidden': 'true' }, h('i', { class: n ? '' : 'none', style: `width:${n / top * 100}%` })), h('b', { class: 'num' }, count(n))))),
  h('p', { class: 'hint' }, t('stats.boxes_note')))
}
const oftenCard = () => card('often', t('stats.often'), R.often.length > 0 && btn(t('stats.practice_often'), () => startStudy({ source: 'often', ...(statsDeck != null && { deck: statsDeck }) }), 'small', { id: 'practice-often' }),
  R.often.length ? h('div', { class: 'lines' }, R.often.map((c) => h('button', { class: 'line', type: 'button', 'data-often': c.id, 'data-key': 'often-' + c.id, onclick: () => editCard(c.id) },
    h('span', { class: 'what' }, h('b', {}, c.front), h('span', { class: 'sub' }, c.back)), h('span', { class: 'count num' }, t('stats.wrong_times', { n: c.wrong })))))
    : h('p', { class: 'sub' }, t('stats.often_none')),
  h('p', { class: 'hint' }, t('stats.often_note')))

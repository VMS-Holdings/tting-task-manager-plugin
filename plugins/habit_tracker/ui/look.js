// Looking back on four weeks: what went well, and habits to make small enough to keep.
const L = { data: null, turn: 0, asked: 0, running: false, just: null }
async function loadLook() {
  const mine = ++L.turn
  const data = await call('review.get')
  if (mine !== L.turn || L.running) return
  L.data = data
  draw()
}
async function runLook() {
  if (L.running) return
  const mine = ++L.asked
  L.turn++
  L.running = true
  draw()
  byId('review-stop').focus()
  try {
    const result = await call('review.run')
    if (mine !== L.asked) return
    L.data = { ...L.data, result }
  } catch (e) { if (mine === L.asked) sayError(e) }
  if (mine !== L.asked) return
  L.running = false
  draw()
  byId('review-again')?.focus({ preventScroll: true })
}
/** The answer that still comes is thrown away. */
function stopLook() {
  L.asked++
  L.running = false
  call('review.stop').catch(sayError)
  draw()
  ;(byId('review') ?? byId('review-again'))?.focus()
}

function drawLook() {
  if (!L.data) return h('p', { class: 'none-yet' }, spin(), ' ', t('common.loading'))
  const { days, ready, result } = L.data
  const sent = h('span', { class: 'hint' }, t('look.sent_to_ai')), few = !ready && h('p', { class: 'hint' }, t('look.too_few', { n: days }))
  const buttons = (id, text, cls) => L.running ? [btn([spin(), t('look.running')], null, cls, { id, disabled: true }), btn(t('write.stop'), stopLook, '', { id: 'review-stop' })] : btn(text, single(runLook), cls, { id, disabled: !ready })
  if (!result) return h('div', { class: 'card lookfirst' }, h('p', {}, t('look.about')), h('div', { class: 'bar' }, buttons('review', t('look.run'), 'accent'), sent), few)
  const { praise } = result
  return [
    h('div', { class: 'bar lookbar' }, h('div', {}, h('h2', {}, rangeText('look.range', result.from, result.to)), h('p', { class: 'hint' }, t('look.at', { when: new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(result.at) }))), h('span', { class: 'gap' }),
      buttons('review-again', t(result.by === 'rules' ? 'look.with_ai' : 'look.again'), 'small')),
    few, result.by === 'rules' && h('p', { class: 'warnbox' }, t('look.by_rules')),
    h('div', { class: 'cards', inert: L.running },
      h('section', { class: 'card praise' }, h('h3', {}, t('look.good')), h('p', {}, praise.fact !== 'none' && face(praise), praise.sentence ?? praiseText(praise))),
      result.cards.length ? result.cards.map(lookCard) : h('p', { class: 'card' }, t('look.none'))),
    h('p', {}, sent),
  ]
}
const praiseText = ({ fact, name, now, per, rate }) => fact === 'none' ? t('look.praise_none') : fact === 'streak' ? t('look.praise_' + per, { name, n: now }) : t('look.praise_rate', { name, rate: percent(rate) })
const FACTS = {
  partial: (c, f) => [t('look.partial', { name: c.name, days: f.days }), t('look.fact_partial', { days: f.days }), c.change?.kind === 'goal' && f.near > 0 && t('look.fact_near', { n: f.near, goal: qty(c.change.goal, c) })],
  weekday: (c, f) => [t('look.weekday', { name: c.name, day: weekday(f.day, 'long'), total: f.planned, done: f.done }), t('look.fact_weekday', { day: weekday(f.day, 'long'), total: f.planned, done: f.done })],
  low: (c, f) => [t('look.low', { name: c.name, rate: percent(f.rate) }), t('look.fact_low', { done: f.done, total: f.total })],
  reasons: (c, f) => [t('look.reasons', { name: c.name, days: f.missed }), t('look.fact_missed', { n: f.missed })],
}
const changeText = (c) => ({ goal: () => endings(t('look.to_goal', { goal: qty(c.change.goal, c) })), drop_day: () => t('look.to_drop', { day: weekday(c.change.day, 'long') }), weekly: () => t('look.to_weekly', { n: c.change.n }) })[c.change.kind]()

function lookCard(c) {
  const id = c.habit_id, just = L.just?.id === id ? L.just : null
  if (c.kept) return h('section', { class: 'card kept', 'data-id': id }, face(c), h('b', {}, c.name), h('span', { class: 'hint' }, t('look.kept')))
  const [said, ...facts] = FACTS[c.fact](c, c.facts)
  return h('section', { class: 'card', 'data-id': id },
    h('header', {}, h('button', { class: 'name', type: 'button', onclick: () => openHabit(id) }, face(c), c.name)),
    h('p', { class: 'said-line' }, c.sentence ?? said),
    h('p', { class: 'factline' }, [...facts, c.reason && t('look.reason', { n: c.reason.dates.length, name: c.reason.name })].filter(Boolean).map((x) => h('span', { class: 'tag num' }, x))),
    c.notes.length > 0 && h('ul', { class: 'notes' }, c.notes.map((n) => h('li', {}, h('span', { class: 'hint num' }, dayText(n.date, { month: 'short', day: 'numeric', weekday: 'short' })), h('span', {}, n.note)))),
    c.fact === 'reasons' && h('p', { class: 'hint tip' }, t('look.skip_tip')),
    c.applied ? h('div', { class: 'bar acts', role: 'status' }, h('span', { class: 'tag good' }, svg('check', 12), t('look.applied')), just && btn(t('common.undo'), () => { L.just = null; undo(just.batch) }, 'small', { 'data-k': `undo-${id}` }))
      : [c.change && !c.stale && h('p', { class: 'would num' }, t('look.would', { now: percent(c.now), then: percent(c.then) })), c.stale && h('p', { class: 'bad' }, t('look.stale')),
        h('div', { class: 'bar acts' }, c.change && !c.stale && btn(changeText(c), single(() => applyLook(id)), 'accent small apply'), btn(t('look.keep'), single(() => run('keep-' + id, () => call('review.keep', { habit_id: id }))), 'quiet small keep')),
        c.change && !c.stale && c.restarts && h('p', { class: 'hint' }, t('look.restarts'))])
}
const applyLook = (id) => run('apply-' + id, async () => {
  const r = await call('review.apply', { habit_id: id })
  if (r.stale) return say(t('look.stale'), { error: true, ms: 6000 })
  const just = L.just = { id, batch: r.batch }
  setTimeout(() => { if (L.just === just) { L.just = null; draw() } }, 10000)
})

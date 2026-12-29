// Today: what to look at now, and how.
const TODAY = { draw: drawToday }
/** The deck picked to practice. */
let practiceDeck = null

function drawToday() {
  if (!S.cards) return show(welcome())
  show(h('section', { class: 'card hero' }, resumeRow(), S.due ? dueNow() : allDone()), numbers(), byDeck())
}
const welcome = () => h('section', { class: 'welcome' },
  heading(t('today.welcome')), h('p', { class: 'lead' }, t('today.welcome_body')),
  h('div', { class: 'acts' },
    !S.sample && btn(t('sample.load'), async () => { await run(() => call('sample.load')); byId('start')?.focus() }, 'accent big', { id: 'load-sample' }),
    btn(t('tabs.make'), openMake, 'big', { id: 'make-first' })))

function resumeRow() {
  const s = S.study
  if (!s) return null
  return h('div', { class: 'resume' }, h('p', {}, !s.done && t('today.resume_note')),
    btn(s.done ? t('today.resume_result') : t('today.resume', { at: s.at, total: s.total }), () => go(s.done ? 'result' : 'study'), s.done ? '' : 'accent', { id: 'resume' }))
}
const dueNow = () => [
  h('div', { class: 'due' }, heading(t('today.title')), h('strong', { class: 'num' }, comma(S.due))),
  h('div', { class: 'how' }, howFields(),
    btn(t('today.start'), () => startStudy({ source: 'due' }), 'big' + (S.study && !S.study.done ? '' : ' accent'), { id: 'start' })),
]
function allDone() {
  const decks = S.decks.filter((d) => d.cards)
  const deck = decks.find((d) => d.id === practiceDeck) ?? decks[0]
  // The value of an option is a text; the id goes back as the server gave it.
  const pick = (v) => { practiceDeck = decks.find((d) => String(d.id) === v).id }
  practiceDeck = deck.id
  return [
    h('div', { class: 'done' }, heading(t('today.all_done')), S.next && h('p', { class: 'lead' }, t('today.next', { n: S.next.n, date: dayText(S.next.date) }))),
    h('div', { class: 'how' },
      field(t('today.practice_deck'), select(deck.id, decks.map((d) => [d.id, d.name]), pick, { id: 'practice-deck' })),
      howFields(),
      btn(t('today.practice'), () => startStudy({ source: 'deck', deck: practiceDeck }), 'big accent', { id: 'practice' })),
    h('p', { class: 'hint' }, t('today.practice_note')),
  ]
}
function howFields() {
  const keep = (what) => run(() => call('study.options', { direction: S.direction, method: S.method, ...what }))
  return [
    field(t('direction.label'), select(S.direction, ['forward', 'reverse'].map((v) => [v, t('direction.' + v)]), (direction) => keep({ direction }), { id: 'direction' })),
    field(t('method.label'), select(S.method, ['write', 'flip'].map((v) => [v, t('method.' + v)]), (method) => keep({ method }), { id: 'method' })),
  ]
}
const numbers = () => h('dl', { class: 'numbers' }, [['tomorrow', comma(S.tomorrow)], ['seen', comma(S.seen)], ['right', percent(S.right)]].map(([k, v]) =>
  h('div', {}, h('dt', {}, t('today.' + k)), h('dd', { class: 'num' }, v))))
const byDeck = () => h('section', { class: 'card' }, h('h2', {}, t('today.by_deck')), h('div', { class: 'lines' }, S.decks.map((d) =>
  h('button', { class: 'line', type: 'button', disabled: !d.due, 'data-due-deck': d.id, 'data-key': 'due-' + d.id, onclick: () => startStudy({ source: 'due', deck: d.id }) },
    h('span', { class: 'what' }, d.name), h('span', { class: d.due ? 'count' : 'sub' }, d.due ? t('today.deck_due', { n: d.due }) : t('today.deck_done')), d.due > 0 && svg('right')))))

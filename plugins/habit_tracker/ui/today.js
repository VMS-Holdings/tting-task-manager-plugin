// The habits of one day: pressing is enough to record.
let shown = { day: null, order: [], full: new Set() }
/** Rows are put in order when the tab is opened or the day changes, so that one just pressed stays where it is. */
function settleRows() {
  shown = { day: S.day, order: [...S.groups.flatMap((g) => g.rows), ...S.full, ...S.resting].map((r) => r.habit.id), full: new Set(S.full.map((r) => r.habit.id)) }
}
function rowGroups() {
  if (shown.day !== S.day) settleRows()
  const place = (r) => { const n = shown.order.indexOf(r.habit.id); return n < 0 ? Infinity : n }
  const inOrder = (rows) => rows.map((r, n) => [r, place(r), n]).sort((a, b) => (a[1] === b[1] ? a[2] - b[2] : a[1] - b[1])).map(([r]) => r)
  const isFull = new Set(S.full.map((r) => r.habit.id)), stays = (r) => shown.order.includes(r.habit.id) ? shown.full.has(r.habit.id) : isFull.has(r.habit.id)
  const counted = [...S.groups.flatMap((g) => g.rows), ...S.full]
  return {
    groups: SLOTS.map((slot) => ({ slot, rows: inOrder(counted.filter((r) => r.habit.slot === slot && !stays(r))) })).filter((g) => g.rows.length),
    full: inOrder(counted.filter(stays)), resting: inOrder(S.resting),
  }
}
const goToDay = (day) => { keepWhy(); U.day = day === S.today ? null : day; return load() }

function drawToday() {
  const { groups, full, resting } = rowGroups(), now = S.day === S.today, key = (name) => t(`today.${name}${now ? '' : '_day'}`)
  const title = !S.todo ? key('none') : S.done >= S.todo ? key('all_done') : t(now ? 'today.title' : 'today.title_day', { total: S.todo, done: S.done })
  return [
    h('div', { class: 'strip' }, S.strip.map(({ date, done }) => h('button', { type: 'button', 'data-day': date, 'aria-pressed': String(date === S.day), 'aria-label': `${fullDay(date)}, ${t('today.count', { n: done })}`, onclick: () => goToDay(date) },
      h('span', { class: 'hint' }, date === S.today ? t('common.today') : dayText(date, { weekday: 'short' })), h('b', { class: 'num' }, dayText(date, { day: 'numeric' })), h('span', { class: 'hint num' }, t('today.count', { n: done }))))),
    now && S.early && h('div', { class: 'bar early' }, h('span', {}, t('today.early')), link(t('today.early_go'), () => goToDay(shiftDay(S.today, -1)), { id: 'yesterday' })),
    !now && h('div', { class: 'bar ofday' }, h('b', {}, t('today.of_day', { day: fullDay(S.day) })), btn(t('today.back'), () => goToDay(S.today), 'small', { id: 'to-today' })),
    h('h2', { class: 'title' }, title),
    h('div', { class: 'groups' }, groups.map((g) => h('section', { class: 'slot', 'data-k': `slot-${g.slot}` }, h('h3', {}, t('slot.' + g.slot)), h('div', { class: 'rows' }, g.rows.map(habitRow))))),
    folded('full', t('today.full'), full), folded('resting', key('resting'), resting),
    S.archived.length > 0 && archiveBox(),
  ]
}
const folded = (name, title, rows) => rows.length > 0 && foldBox(name, title, rows.length, () => h('div', { class: 'rows' }, rows.map(habitRow)))
function foldBox(name, title, n, body) {
  const open = U.open.has(name)
  return h('section', { class: 'folded', 'data-k': 'fold-' + name }, h('button', { class: 'fold', type: 'button', id: 'fold-' + name, 'aria-expanded': String(open), onclick: () => { open ? U.open.delete(name) : U.open.add(name); draw() } }, svg(open ? 'down' : 'right', 14), title, n != null && h('span', { class: 'hint num' }, comma(n))), open && body())
}
const archiveBox = () => foldBox('archive', t('today.box', { n: S.archived_n }), null, () => h('div', { class: 'rows' }, S.archived.map((x) => h('div', { class: 'hrow', 'data-k': `away-${x.id}` },
  face(x), h('div', { class: 'what' }, h('button', { class: 'name', type: 'button', onclick: () => openHabit(x.id) }, x.name), h('p', { class: 'hint num' }, t('today.total', { n: x.total }))),
  btn(t('today.restore'), once(`restore-${x.id}`, () => restore(x)), 'small'), btn(t('today.delete'), once(`delete-${x.id}`, () => removeHabit(x)), 'small danger')))))

function habitRow({ habit, record, streak, week, starts }) {
  const { id, name } = habit, day = S.day, done = record.state === 'done', counts = habit.kind === 'amount'
  const facts = [
    starts && t('today.starts', { day: shortDay(starts) }),
    record.mark ? h('span', {}, t('status.' + record.mark)) : counts && h('span', { class: 'num' }, progress(record, habit)),
    habit.freq.type === 'weekly' && week.t > 0 && h('span', { class: 'num' }, t('today.week_part', { done: week.days > week.t ? week.days : week.d, total: week.t })),
    streak.now > 0 && h('span', { class: 'num going' }, going(streak)),
    record.note && h('span', { class: 'note' }, record.note),
  ].filter(Boolean)
  const step = qty(habit.step, habit)
  return h('div', { class: 'hrow' + (U.flash.has(id) ? ' flash' : ''), 'data-habit': id },
    h('button', { class: 'tick', type: 'button', 'aria-pressed': String(done), 'aria-label': [name, stateText(record), counts && !record.mark && progress(record, habit)].filter(Boolean).join(', '), title: t(done ? 'today.undo_do' : counts ? 'today.fill' : 'today.do', { name }), onclick: single(() => press(id, day, done ? 'clear' : 'done', tickTold)) },
      mark(record, { cls: U.cheer === id ? 'cheer' : '' }), !done && h('span', { class: 'ghost', 'aria-hidden': 'true' }, svg('check', 16))),
    face(habit),
    h('div', { class: 'what' }, h('button', { class: 'name', type: 'button', onclick: () => openHabit(id) }, name), facts.length > 0 && h('p', { class: 'facts' }, facts.map((x) => h('span', {}, x)))),
    counts && h('button', { class: 'btn do', type: 'button', 'aria-label': t('today.add_label', { name, amount: step }), onclick: () => press(id, day, 'add') }, t('today.add', { amount: step })),
    popover(`row-${id}`, h('button', { class: 'icon more', type: 'button', 'aria-label': `${name} ${t('common.more')}`, title: t('common.more') }, svg('more')), () => [
      popItem(t(counts ? 'today.write_day' : 'today.write_note'), () => openDay(habit, record), { class: 'item write' }),
      record.state !== 'missed' && popItem(t('today.missed'), () => pressMissed(id, day), { class: 'item missed' }),
      record.state !== 'skipped' && popItem(t('today.skipped'), () => press(id, day, 'skipped', () => 'today.marked_skipped'), { class: 'item skipped' }),
      (record.state !== 'empty' || record.note) && popItem(t('today.erase'), () => press(id, day, 'erase', () => 'today.erased'), { class: 'item erase' }),
    ], 'menu'),
    U.why?.id === id && U.why.day === day && whyLine(name))
}
/** What a press of the box took away or filled. Nothing when an empty day was marked, which the same box takes back. */
const tickTold = ({ was, record }) => record.state !== 'done' ? 'today.cleared' : was.mark ? 'today.marked_done' : was.amount !== record.amount && habitOf(record.habit_id)?.kind === 'amount' ? 'today.filled' : null
/** `day` is the day that was on the screen when it was pressed. `told` picks the words for what was done, which can then be taken back. */
async function press(id, day, op, told = () => null) {
  let r
  try {
    r = await call('record', { habit_id: id, date: day, op })
    if (r.record.state === 'done' && r.was.state !== 'done') {
      U.cheer = id
      setTimeout(() => { if (U.cheer === id) { U.cheer = null; draw() } }, 500)
    }
    if (op !== 'missed' && U.why?.id === id && U.why.day === day) U.why = null
    const name = habitOf(id)?.name ?? '', key = told(r), best = r.new_best && name && bestText(name, r.streak)
    if (key) say(best ? andThen(t(key, { name }), best) : t(key, { name }), undoable(r.batch))
    else if (best) say(best)
  } catch (e) { sayError(e) }
  await load()
  return r
}
async function pressMissed(id, day) {
  keepWhy()
  const r = await press(id, day, 'missed', () => 'today.marked_missed')
  if (!r || S.day !== day) return
  U.why = { id, day, text: r.record.note, was: r.record.note }
  draw()
  byId('why')?.focus()
}
const whyLine = (name) => h('div', { class: 'why' }, h('label', { class: 'field' }, h('span', { class: 'hint' }, t('today.why')),
  h('input', { type: 'text', id: 'why', autocomplete: 'off', maxlength: 200, value: U.why.text, 'aria-label': `${name} ${t('today.why_label')}`, oninput: (e) => { U.why.text = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !composing(e)) { e.preventDefault(); keepWhy() } } })),
  btn(t('common.save'), () => keepWhy(), 'small', { id: 'keep-why' }), icoBtn('x', t('common.close'), () => { U.why = null; draw() }))
/** Only the note is changed, whatever the day has become. */
async function keepWhy() {
  const why = U.why, row = rowOf(why?.id)
  U.why = null
  draw()
  if (!why || !row || why.text.trim() === why.was || S.day !== why.day) return
  const { state, amount, ver } = row.record
  try {
    const r = await call('day.save', { habit_id: why.id, date: why.day, state: state === 'partial' ? 'done' : state, amount, note: why.text, ver })
    if (r.saved) say(t('day.saved'), undoable(r.batch))
    else {
      say(t(r.wrong ? r.wrong[0].key : 'day.conflict'), { error: true, ms: 6000 })
      if (S.day === why.day) U.why = why
    }
  } catch (e) { U.why = why; sayError(e) }
  await load()
}
async function restore({ id, name }) {
  const { batch } = await call('habit.restore', { id })
  await load()
  say(t('today.restored', { name }), undoable(batch))
}
/** `then` runs once it is gone. */
async function removeHabit({ id, name }, then = () => {}) {
  const { habit } = await call('habit', { id })
  if (!await confirmAsk(t('detail.delete_title', { name }), t('detail.delete_body', { n: habit.records }), t('detail.delete'), true)) return
  await call('habit.delete', { id })
  then()
  await load()
  say(t('detail.deleted', { name }))
}

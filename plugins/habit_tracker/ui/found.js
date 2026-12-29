// What was read from the text, to be checked before it is saved.
let F = null
let lookTurn = 0, looking = Promise.resolve(), lookLater = null

function openFound(found, text) {
  F = { ...found, text, names: Object.fromEntries(habitsNow().map((x) => [x.id, x.name])), rows: found.rows.map(foundRow), habits: found.habits.map(foundHabit) }
}
const foundRow = (r) => ({ ...r, typed: plain(r.amount), bad: {}, alert: null })
const foundHabit = ({ on, quote, guess, exists, ...set }) => ({ on, quote, guess, exists, bad: {}, d: draftOf(set) })
const rowIn = ({ on, habit_id, date, action, amount, note, quote, guess, check, offer_yesterday, ver, habit_ver }) => ({ on, habit_id, date, action, amount, note, quote, guess, check, offer_yesterday, ver, habit_ver })
const blocked = (look) => !!(look?.blocked || look?.already)

/** Asks what the rows would do now. */
function relook() {
  clearTimeout(lookLater)
  lookLater = null
  const mine = ++lookTurn, f = F
  return looking = call('read.look', { rows: f.rows.map(rowIn) }).then(({ rows }) => {
    if (F !== f || mine !== lookTurn) return
    f.rows.forEach((r, n) => {
      const look = rows[n]
      if (blocked(look) !== blocked(r.look)) r.on = !blocked(look)
      if (r.moved) Object.assign(r, { ver: look.ver, habit_ver: look.habit_ver, moved: false })
      r.look = look
    })
    draw()
  }).catch(sayError)
}
/** A changed field is no longer a guess. A row moved to another habit or day starts from what is there. */
function edit(r, name, set, { moved = false, later = false } = {}) {
  Object.assign(r, set, moved && { moved })
  r.guess = r.guess.filter((x) => x !== name)
  r.check = r.check.filter((x) => x !== name)
  delete r.bad[name]
  r.alert = null
  draw()
  if (name === 'note') return
  clearTimeout(lookLater)
  if (later) lookLater = setTimeout(relook, 250)
  else relook()
}
function moveTo(r, id) {
  const was = habitOf(r.habit_id), habit = habitOf(id), did = ['add', 'total', 'done'].includes(r.action), set = { habit_id: id }
  if (did) set.action = habit.kind === 'check' ? 'done' : r.action === 'done' ? 'add' : r.action
  if (habit.kind === 'check') Object.assign(set, { amount: null, typed: '' })
  else if (did && (r.amount == null || was?.unit !== habit.unit)) Object.assign(set, { amount: habit.step, typed: plain(habit.step) })
  edit(r, 'habit', set, { moved: true })
}
function pickFor(n, id) {
  const [quote] = F.unmatched.splice(n, 1), habit = habitOf(id), counts = habit.kind === 'amount'
  F.rows.push({ on: true, habit_id: id, date: S.today, action: counts ? 'add' : 'done', amount: counts ? habit.step : null, typed: counts ? plain(habit.step) : '', note: '', quote, guess: counts ? ['date', 'amount'] : ['date'], check: [], offer_yesterday: false, ver: 0, habit_ver: habit.ver, moved: true, bad: {}, alert: null, look: null })
  draw()
  relook()
}
function asNew(n) {
  const [quote] = F.unmatched.splice(n, 1)
  F.habits.push({ on: true, quote, guess: [], exists: false, bad: {}, d: draftOf(newHabit([...quote.trim()].slice(0, 40).join(''))) })
  draw()
  document.querySelector(`[data-k="new-${F.habits.length - 1}-name"]`)?.focus()
}

function drawFound() {
  if (!F) return put('read-out')
  const n = F.rows.length + F.habits.length, rows = F.rows.filter((r) => r.on).length, habits = F.habits.filter((x) => x.on).length
  const button = !F.habits.length ? 'found.record' : !F.rows.length ? 'found.create' : 'found.save'
  const again = F.by === 'rules' && btn(t('found.again'), single(read), 'small', { id: 'read-again' })
  put('read-out', h('section', { id: 'found', class: 'card', inert: reading, 'aria-label': n ? t('found.title', { n }) : t('found.nothing') },
    h('header', {}, h('h2', {}, n ? t('found.title', { n }) : t('found.nothing'))),
    F.by === 'rules' && h('div', { class: 'warnbox bar' }, h('span', {}, t('found.by_rules')), again),
    F.more && h('p', { class: 'warnbox' }, t('found.more')),
    F.rows.map(drawRow), F.habits.map(drawNew), F.unmatched.length > 0 && drawUnmatched(),
    h('div', { class: 'bar end' }, h('span', { class: 'gap' }), btn(t(n ? 'found.discard' : 'common.close'), () => { F = null; draw(); box.focus() }, 'quiet', { id: 'discard-found' }),
      n > 0 && btn(t(button, { n: rows + habits }), once('save-found', saveFound), 'accent', { id: 'save-found', disabled: !(rows + habits) }))))
}
const tag = (key, field, cls = '') => h('span', { class: 'tag ' + cls }, field ? `${t(key)} · ${field}` : t(key))
const FIELD = { habit: 'found.habit', date: 'found.date', amount: 'found.amount', state: 'found.state', note: 'found.note' }

function drawRow(r, n) {
  const habit = habitOf(r.habit_id), look = r.look, did = !['missed', 'skipped'].includes(r.action), counts = did && habit?.kind === 'amount'
  const name = habit?.name ?? F.names[r.habit_id] ?? ''
  const unsure = (field) => r.guess.includes(field) || r.check.includes(field) ? 'unsure' : ''
  const options = habitsNow().map((x) => [x.id, [x.emoji, x.name].filter(Boolean).join(' ')])
  if (!habit) options.push([r.habit_id, name])
  const alert = r.alert ?? (look?.blocked ? t(look.blocked === 'gone' ? 'found.habit_gone' : 'found.' + look.blocked) : null)
  return h('div', { class: 'frow' + (r.on ? '' : ' off'), 'data-found': n },
    h('input', { type: 'checkbox', checked: r.on, disabled: !!look?.blocked, 'aria-label': t('found.include', { name }), onchange: () => { r.on = !r.on; draw(); relook() } }),
    h('div', { class: 'fbody' },
      h('div', { class: 'fline' },
        wrapSelect(r.habit_id, options, (id) => moveTo(r, Number(id)), { class: unsure('habit'), 'aria-label': t('found.habit'), ...invalid(r.bad.habit) }),
        h('input', { type: 'date', class: 'date ' + unsure('date'), value: r.date, min: shiftDay(S.today, -BACK), max: S.today, 'aria-label': t('found.date'), onchange: (e) => { if (e.target.value) edit(r, 'date', { date: e.target.value, offer_yesterday: false }, { moved: true }) }, ...invalid(r.bad.date) }),
        select(did ? 'done' : r.action, [['done', t('status.done')], ['missed', t('status.missed')], ['skipped', t('status.skipped')]], (v) => edit(r, 'state', { action: v !== 'done' ? v : habit?.kind === 'amount' ? 'add' : 'done' }), { 'aria-label': t('found.state') }),
        counts ? h('div', { class: 'howmuch' },
          numBox(r.typed, (typed) => { const amount = number(typed); edit(r, 'amount', { typed, amount: Number.isNaN(amount) ? null : amount }, { later: true }) }, { class: unsure('amount'), 'aria-label': `${t('found.amount')} (${unitText(habit)})`, ...invalid(r.bad.amount) }),
          h('span', { class: 'unit' }, unitText(habit)), select(r.action, [['add', t('found.add')], ['total', t('found.total')]], (action) => edit(r, 'action', { action }), { 'aria-label': `${t('found.add')} / ${t('found.total')}` })) : h('span', { class: 'howmuch' }),
        h('input', { type: 'text', autocomplete: 'off', maxlength: 200, value: r.note, placeholder: t('found.note'), 'aria-label': t('found.note'), oninput: (e) => edit(r, 'note', { note: e.target.value }), ...invalid(r.bad.note) })),
      h('div', { class: 'fnow' }, look && habit && !look.blocked && !(counts && r.amount == null) && lookLine(look, habit, r.on),
        look?.already && tag('found.already'), r.guess.map((x) => tag('found.guess', t(FIELD[x]), 'warn')), r.check.map((x) => tag('found.check', t(FIELD[x]), 'warn')),
        r.offer_yesterday && r.date === S.today && link(t('found.to_yesterday'), () => edit(r, 'date', { date: shiftDay(S.today, -1), offer_yesterday: false }, { moved: true })),
        r.quote && h('q', { title: t('found.from') }, r.quote)),
      alert && h('p', { class: 'bad', role: 'alert' }, alert), Object.values(r.bad).map((key) => h('p', { class: 'bad', role: 'alert' }, t(key)))))
}
function lookLine({ was, now, streak_was, streak }, habit, on) {
  const to = habit.kind === 'amount' && !now.mark ? t('unit.progress', { amount: recordText(now, habit), goal: qty(now.goal, habit) }) : recordText(now, habit)
  return [h('b', { class: 'num' }, t('found.change', { from: recordText(was, habit), to })),
    on && now.state === 'done' && h('span', { class: 'tag good' }, svg('check', 12), t('found.reached')), on && streak.now > (streak_was?.now ?? streak_was) && h('span', { class: 'tag good' }, inARow(streak))]
}
function drawNew(x, n) {
  const b = habitBoxes(x.d, { at: `new-${n}`, bad: x.bad, redraw: draw, touched: (name) => { x.guess = x.guess.filter((g) => g !== name && !(name === 'unit' && g === 'unit_name')) }, tags: (name) => x.guess.includes(name) && tag('found.guess', null, 'warn') })
  return h('div', { class: 'frow new' + (x.on ? '' : ' off'), 'data-found': F.rows.length + n },
    h('input', { type: 'checkbox', checked: x.on, 'aria-label': t('found.include', { name: x.d.name }), onchange: () => { x.on = !x.on; draw() } }),
    h('div', { class: 'fbody' },
      h('div', { class: 'fnow' }, tag('found.new_habit', null, 'good'), x.exists && tag('found.exists', null, 'warn'), h('b', {}, readBack(x.d)), x.quote && h('q', { title: t('found.from') }, x.quote)),
      h('div', { class: 'boxes' }, h('div', { class: 'who' }, b.emoji(), b.name()), b.kind(), b.goal(), b.unit(), b.freq(), b.slot(), b.reminders()),
      ['step', 'motto', 'start'].map((name) => x.bad[name] && h('p', { class: 'bad', role: 'alert' }, t(x.bad[name])))))
}
const drawUnmatched = () => h('div', { class: 'unmatched' }, h('h3', {}, t('found.unmatched')), F.unmatched.map((text, n) => h('div', { class: 'bar', 'data-k': `unmatched-${n}` },
  h('q', {}, text), h('span', { class: 'gap' }),
  habitsNow().length > 0 && select('', [['', t('found.pick')], ...habitsNow().map((x) => [x.id, x.name])], (id) => pickFor(n, Number(id)), { class: 'pick', 'aria-label': `${t('found.pick')}: ${text}` }),
  btn(t('found.as_new'), () => asNew(n), 'small'))))

const showWrongRow = () => { draw(); toWrong(byId('found')) }
async function saveFound() {
  if (lookLater) relook()
  await looking
  if (!F) return
  const f = F, rows = f.rows.filter((r) => r.on), habits = f.habits.filter((x) => x.on)
  for (const r of rows) r.alert = null
  for (const r of rows) if (['add', 'total'].includes(r.action) && r.amount == null) r.bad.amount = r.typed.trim() ? 'bad.amount' : 'bad.no_amount'
  for (const x of habits) x.bad = wrongIn(x.d)
  if ([...rows, ...habits].some((x) => Object.keys(x.bad).length)) return showWrongRow()
  const r = await call('read.save', { rows: rows.map(rowIn), habits: habits.map((x) => ({ ...setOf(x.d), quote: x.quote })) })
  if (F !== f) return
  if (r.wrong) {
    for (const { in: kind, at, field, key } of r.wrong) {
      if (kind === 'habits') Object.assign(habits[at].bad, badOf([{ field, key }]))
      else rows[at].bad[field === 'habit_id' ? 'habit' : field] = key
    }
    return showWrongRow()
  }
  if (r.changed) {
    for (const { at, record, habit_changed, gone } of r.changed) {
      const row = rows[at], habit = habitOf(row.habit_id)
      row.moved = true
      row.alert = gone ? t('found.habit_gone') : habit_changed || !habit ? t('found.habit_changed') : t('found.changed', { now: recordText(record ?? { amount: 0, mark: '', state: 'empty', date: row.date }, habit) })
      if (gone) row.on = false
    }
    await load()
    await relook()
    document.querySelector('#found .frow .bad')?.scrollIntoView({ block: 'nearest' })
    return
  }
  F = null
  if (box.value === f.text) setText('')
  U.flash = new Set(r.touched)
  setTimeout(() => { U.flash = new Set(); draw() }, 2200)
  await load()
  const done = r.habits && r.records ? t('found.saved', { n: r.habits + r.records }) : r.habits ? t('found.created', { n: r.habits }) : t('found.recorded', { n: r.records })
  say(r.best ? andThen(done, bestText(r.best.name, r.best)) : done, undoable(r.batch))
  box.focus({ preventScroll: true })
}
const bestText = (name, streak) => t('streak.best', { name, streak: inARow(streak) })

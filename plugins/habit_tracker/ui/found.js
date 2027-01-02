// What was read from the text, to be checked before it is saved.
let F = null
let lookTurn = 0, looking = Promise.resolve(), lookLater = null

function openFound(found, text) {
  F = { ...found, text, names: Object.fromEntries(habitsNow().map((x) => [x.id, x.name])), rows: found.rows.map(foundRow), habits: found.habits.map(foundHabit) }
  F.habits.forEach(syncStart)
  if (F.habits.some((x) => x.did.length)) relook()
}
const foundRow = (r) => ({ ...r, typed: plain(r.amount), bad: {}, alert: null })
const foundHabit = ({ on, quote, guess, exists, did, ...set }) => ({ on, quotes: [quote].filter(Boolean), guess, exists, bad: {}, d: draftOf(set), did: did.map(foundDid), look: null })
/** Something already done of a new habit. `auto` is an amount that follows the goal until the person writes one. */
const foundDid = (w) => ({ ...w, typed: plain(w.amount), auto: false, bad: {} })
const habitIn = (x) => ({ ...setOf(x.d), quote: x.quotes.join(' ') })
const didIn = (x, w) => ({ date: w.date, amount: x.d.kind === 'amount' ? w.amount : null })
const isDid = (action) => ['add', 'total', 'done'].includes(action)
const rowIn = ({ on, habit_id, date, action, amount, note, quote, guess, check, offer_yesterday, ver, habit_ver }) => ({ on, habit_id, date, action, amount, note, quote, guess, check, offer_yesterday, ver, habit_ver })
const blocked = (look) => !!(look?.blocked || look?.already)

/** Asks what the rows would do now. */
function relook() {
  clearTimeout(lookLater)
  lookLater = null
  const mine = ++lookTurn, f = F
  return looking = call('read.look', { rows: f.rows.map(rowIn), habits: f.habits.map((x) => ({ ...habitIn(x), did: x.did.map((w) => ({ on: w.on, ...didIn(x, w) })) })) }).then(({ rows, habits }) => {
    if (F !== f || mine !== lookTurn) return
    f.rows.forEach((r, n) => {
      const look = rows[n]
      if (blocked(look) !== blocked(r.look)) r.on = !blocked(look)
      if (r.moved) Object.assign(r, { ver: look.ver, habit_ver: look.habit_ver, moved: false })
      r.look = look
    })
    f.habits.forEach((x, n) => {
      x.look = habits[n]
      x.did.forEach((w, k) => {
        const now = x.look.did[k].blocked
        if (!!now !== !!w.blocked) w.on = !now
        w.blocked = now
      })
      syncStart(x)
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
  if (name !== 'note') lookSoon(later)
}
function lookSoon(later = true) {
  clearTimeout(lookLater)
  if (later) lookLater = setTimeout(relook, 250)
  else relook()
}
function moveTo(r, id) {
  const was = habitOf(r.habit_id), habit = habitOf(id), did = isDid(r.action), set = { habit_id: id }
  if (did) set.action = habit.kind === 'check' ? 'done' : r.action === 'done' ? 'add' : r.action
  if (habit.kind === 'check') Object.assign(set, { amount: null, typed: '' })
  else if (did && (r.amount == null || was?.unit !== habit.unit)) Object.assign(set, { amount: habit.step, typed: plain(habit.step) })
  edit(r, 'habit', set, { moved: true })
}
/** The text becomes a record of a habit that is there. Its day and amount go along. */
async function pickFor(loose, id) {
  const f = F, asking = call('read.pick', { from: loose, habit_id: id })
  looking = Promise.all([looking, asking]).catch(() => {})
  const row = await asking
  if (F !== f) return
  f.unmatched = f.unmatched.filter((x) => x !== loose)
  f.names[id] = habitOf(id)?.name ?? ''
  f.rows.push(foundRow(row))
  draw()
  document.querySelector(`[data-id="row-${f.rows.length - 1}"] .cover select`)?.focus()
  relook()
}

const nameKey = (name) => name.toLowerCase().replace(/\s/g, '')
const isThere = (name) => [...habitsNow(), ...S.archived].some((x) => nameKey(x.name) === nameKey(name))
/** An amount in the unit of `d`, or null when it cannot be told. */
function inUnit({ amount, unit, unit_name }, d) {
  const like = (u) => u === 'cups' ? 'times' : u
  if (!(amount > 0) || !unit) return null
  if (unit === 'custom' || d.unit === 'custom') return unit === d.unit && nameKey(unit_name) === nameKey(d.unit_name) ? amount : null
  if (like(unit) === like(d.unit)) return amount
  return unit === 'hours' && d.unit === 'min' ? amount * 60 : unit === 'min' && d.unit === 'hours' ? Math.round(amount / 60 * 100) / 100 : null
}
/** The text becomes a new habit, together with what was done. One of the same name takes the day in. */
function asNew(loose) {
  F.unmatched = F.unmatched.filter((x) => x !== loose)
  const name = [...(loose.name || loose.quote).trim()].slice(0, 40).join(''), counts = loose.amount > 0 && !!loose.unit
  let x = F.habits.find((y) => nameKey(y.d.name) === nameKey(name))
  if (x) x.on = true
  else {
    const set = newHabit(name)
    if (counts) Object.assign(set, { kind: 'amount', goal: loose.amount, unit: loose.unit, unit_name: loose.unit_name, step: defaultStep(loose.unit, loose.amount) })
    x = { on: true, quotes: [], guess: ['freq'], exists: isThere(name), bad: {}, d: draftOf(set), did: [], look: null }
    F.habits.push(x)
  }
  x.quotes.push(loose.quote)
  if (isDid(loose.action)) addDid(x, loose, counts)
  syncStart(x)
  draw()
  document.querySelector(`[data-k="new-${F.habits.indexOf(x)}-name"]`)?.focus()
  relook()
}
function addDid(x, loose, counts) {
  const amount = x.d.kind === 'amount' ? inUnit(loose, x.d) : null
  const w = foundDid({ on: !loose.blocked, date: loose.date, amount, guess: loose.guess.filter((g) => g === 'date' || (g === 'amount' && amount != null)), check: x.d.kind === 'amount' && counts && amount == null ? ['amount'] : [], offer_yesterday: loose.offer_yesterday, blocked: loose.blocked })
  if (x.d.kind === 'amount' && !counts) followGoal(x, w)
  const old = x.did.find((y) => y.date === w.date)
  if (!old) return x.did.push(w)
  const sum = old.amount == null || w.amount == null ? old.amount ?? w.amount : Math.round((old.amount + w.amount) * 100) / 100
  Object.assign(old, { on: old.on || w.on, amount: sum, typed: plain(sum), auto: false, guess: [...new Set([...old.guess, ...w.guess])], check: [...new Set([...old.check, ...w.check])] })
}
function followGoal(x, w) {
  const goal = number(x.d.goal)
  if (!(goal > 0)) return
  Object.assign(w, { amount: goal, typed: plain(goal), auto: true, guess: [...new Set([...w.guess, 'amount'])], check: [] })
  delete w.bad.amount
}
/** A habit starts no later than the first day it was done. */
function syncStart(x) {
  const days = x.did.filter((w) => w.on && w.date <= S.today && w.date >= shiftDay(S.today, -BACK)).map((w) => w.date)
  x.d.start = [S.today, ...days].sort()[0]
}
function touchNew(x, name) {
  x.guess = x.guess.filter((g) => g !== name && !(name === 'unit' && g === 'unit_name'))
  if (name === 'name') x.exists = isThere(x.d.name)
  if (x.d.kind === 'amount') for (const w of x.did) if ((name === 'kind' && !w.typed.trim()) || (w.auto && ['kind', 'goal'].includes(name))) followGoal(x, w)
  if (x.did.length) lookSoon()
}
function editDid(x, w, name, set, later = false) {
  Object.assign(w, set)
  w.guess = w.guess.filter((g) => g !== name)
  w.check = w.check.filter((g) => g !== name)
  delete w.bad[name]
  syncStart(x)
  draw()
  lookSoon(later)
}

function drawFound() {
  if (!F) return paint('read-out')
  const n = F.rows.length + F.habits.length, rows = F.rows.filter((r) => r.on).length, habits = F.habits.filter((x) => x.on).length
  const both = F.habits.some((x) => x.on && x.did.some((w) => w.on)) || (F.rows.length > 0 && F.habits.length > 0)
  const button = both ? 'found.save' : F.habits.length ? 'found.create' : 'found.record'
  const title = n ? t('found.title', { n }) : t(F.unmatched.length ? 'found.unmatched' : 'found.nothing')
  const again = F.by === 'rules' && btn(t('found.again'), single(read), 'small', { id: 'read-again' })
  paint('read-out', h('section', { id: 'found', class: 'card', inert: reading, 'aria-label': title },
    h('header', {}, h('h2', {}, title)),
    F.by === 'rules' && h('div', { class: 'warnbox bar' }, h('span', {}, t('found.by_rules')), again),
    F.more && h('p', { class: 'warnbox' }, t('found.more')),
    F.rows.map(drawRow), F.habits.map(drawNew), F.unmatched.length > 0 && drawUnmatched(n > 0),
    h('div', { class: 'bar end' }, h('span', { class: 'gap' }), btn(t(n ? 'found.discard' : 'common.close'), () => { F = null; draw(); box.focus() }, 'quiet', { id: 'discard-found' }),
      n > 0 && btn(t(button, { n: rows + habits }), once('save-found', saveFound), 'accent', { id: 'save-found', disabled: !(rows + habits) }))))
}
const tag = (key, field, cls = '') => h('span', { class: 'tag ' + cls }, field ? `${t(key)} · ${field}` : t(key))
const FIELD = { habit: 'found.habit', date: 'found.date', amount: 'found.amount', state: 'found.state', note: 'found.note' }

function drawRow(r, n) {
  const habit = habitOf(r.habit_id), look = r.look, did = isDid(r.action), counts = did && habit?.kind === 'amount'
  const name = habit?.name ?? F.names[r.habit_id] ?? ''
  const unsure = (field) => unsureOf(r, field)
  const options = habitsNow().map((x) => [x.id, [x.emoji, x.name].filter(Boolean).join(' ')])
  if (!habit) options.push([r.habit_id, name])
  const alert = r.alert ?? (look?.blocked ? t(look.blocked === 'gone' ? 'found.habit_gone' : 'found.' + look.blocked) : null)
  return h('div', { class: 'frow' + (r.on ? '' : ' off'), 'data-id': `row-${n}` },
    h('input', { type: 'checkbox', checked: r.on, disabled: !!look?.blocked, 'aria-label': t('found.include', { name }), onchange: () => { r.on = !r.on; draw(); relook() } }),
    h('div', { class: 'fbody' },
      h('div', { class: 'fline' },
        wrapSelect(r.habit_id, options, (id) => moveTo(r, Number(id)), { class: unsure('habit'), 'aria-label': t('found.habit'), ...invalid(r.bad.habit) }),
        foundDate(r, (date) => edit(r, 'date', { date, offer_yesterday: false }, { moved: true })),
        select(did ? 'done' : r.action, [['done', t('status.done')], ['missed', t('status.missed')], ['skipped', t('status.skipped')]], (v) => edit(r, 'state', { action: v !== 'done' ? v : habit?.kind === 'amount' ? 'add' : 'done' }), { 'aria-label': t('found.state') }),
        counts ? h('div', { class: 'howmuch' },
          numBox(r.typed, (typed) => { const amount = number(typed); edit(r, 'amount', { typed, amount: Number.isNaN(amount) ? null : amount }, { later: true }) }, { class: unsure('amount'), 'aria-label': `${t('found.amount')} (${unitText(habit)})`, ...invalid(r.bad.amount) }),
          h('span', { class: 'unit' }, unitText(habit)), select(r.action, [['add', t('found.add')], ['total', t('found.total')]], (action) => edit(r, 'action', { action }), { 'aria-label': `${t('found.add')} / ${t('found.total')}` })) : h('span', { class: 'howmuch' }),
        h('input', { type: 'text', autocomplete: 'off', maxlength: 200, value: r.note, placeholder: t('found.note'), 'aria-label': t('found.note'), oninput: (e) => edit(r, 'note', { note: e.target.value }), ...invalid(r.bad.note) })),
      h('div', { class: 'fnow' }, look && habit && !look.blocked && !(counts && r.amount == null) && lookLine(look, habit, r.on),
        look?.already && tag('found.already'), unsureTags(r), toYesterday(r, (date) => edit(r, 'date', { date, offer_yesterday: false }, { moved: true })),
        r.quote && h('q', { title: t('found.from') }, r.quote)),
      alert && h('p', { class: 'bad', role: 'alert' }, alert), Object.values(r.bad).map((key) => h('p', { class: 'bad', role: 'alert' }, t(key)))))
}
const unsureOf = (r, name) => r.guess.includes(name) || r.check.includes(name) ? 'unsure' : ''
const unsureTags = (r) => [r.guess.map((x) => tag('found.guess', t(FIELD[x]), 'warn')), r.check.map((x) => tag('found.check', t(FIELD[x]), 'warn'))]
const foundDate = (r, onpick) => h('input', { type: 'date', class: 'date ' + unsureOf(r, 'date'), value: r.date, min: shiftDay(S.today, -BACK), max: S.today, 'aria-label': t('found.date'), onchange: (e) => { if (e.target.value) onpick(e.target.value) }, ...invalid(r.bad.date) })
const toYesterday = (r, onpick) => r.offer_yesterday && r.date === S.today && link(t('found.to_yesterday'), () => onpick(shiftDay(S.today, -1)))
function lookLine({ was, now, streak_was, streak }, habit, on) {
  const to = habit.kind === 'amount' && !now.mark ? t('unit.progress', { amount: recordText(now, habit), goal: qty(now.goal, habit) }) : recordText(now, habit)
  return [h('b', { class: 'num' }, t('found.change', { from: recordText(was, habit), to })),
    on && now.state === 'done' && h('span', { class: 'tag good' }, svg('check', 12), t('found.reached')), on && streak.now > (streak_was?.now ?? streak_was) && h('span', { class: 'tag good' }, inARow(streak))]
}
function drawNew(x, n) {
  const b = habitBoxes(x.d, { at: `new-${n}`, bad: x.bad, redraw: draw, touched: (name) => touchNew(x, name), tags: (name) => x.guess.includes(name) && tag('found.guess', null, 'warn') })
  return h('div', { class: 'frow new' + (x.on ? '' : ' off'), 'data-id': `new-${n}` },
    h('input', { type: 'checkbox', checked: x.on, 'aria-label': t('found.include', { name: x.d.name }), onchange: () => { x.on = !x.on; draw() } }),
    h('div', { class: 'fbody' },
      h('div', { class: 'fnow' }, tag('found.new_habit', null, 'good'), x.exists && tag('found.exists', null, 'warn'), h('b', {}, readBack(x.d)), x.quotes.map((quote) => h('q', { title: t('found.from') }, quote))),
      h('div', { class: 'boxes' }, h('div', { class: 'who' }, b.emoji(), b.name()), b.kind(), b.goal(), b.unit(), b.freq(), b.slot(), b.reminders()),
      x.did.map((w, k) => drawDid(x, w, `new-${n}-did-${k}`)),
      ['step', 'motto', 'start'].map((name) => x.bad[name] && h('p', { class: 'bad', role: 'alert' }, t(x.bad[name])))))
}
function drawDid(x, w, key) {
  const counts = x.d.kind === 'amount', state = x.look?.did[x.did.indexOf(w)]?.state, streak = x.look?.streak
  const last = x.did.filter((y) => y.on).sort((a, b) => a.date.localeCompare(b.date)).at(-1) === w
  const result = [state === 'done' ? t('found.reached') : state === 'partial' ? t('status.partial') : null, last && streak?.now > 0 && inARow(streak)].filter(Boolean)
  const seen = counts ? w : { ...w, guess: w.guess.filter((g) => g !== 'amount'), check: [] }
  return h('div', { class: 'did' + (w.on ? '' : ' unused'), 'data-id': key },
    h('label', {}, h('input', { type: 'checkbox', checked: w.on, disabled: !!w.blocked, onchange: () => editDid(x, w, 'on', { on: !w.on }) }), t('found.did')),
    foundDate(w, (date) => editDid(x, w, 'date', { date, offer_yesterday: false })),
    counts && h('span', { class: 'much' }, numBox(w.typed, (typed) => { const amount = number(typed); editDid(x, w, 'amount', { typed, auto: false, amount: Number.isNaN(amount) ? null : amount }, true) }, { class: unsureOf(w, 'amount'), 'aria-label': `${t('found.amount')} (${unitText(x.d)})`, ...invalid(w.bad.amount) }), h('span', {}, unitText(x.d))),
    h('div', { class: 'fnow' }, w.on && state && state !== 'empty' && !(counts && w.amount == null) && h('b', { class: 'num' }, t('found.will', { day: longDay(w.date), result: list(result) })),
      unsureTags(seen), toYesterday(w, (date) => editDid(x, w, 'date', { date, offer_yesterday: false }))),
    w.blocked && h('p', { class: 'bad' }, t('found.' + w.blocked)), Object.values(w.bad).map((bad) => h('p', { class: 'bad', role: 'alert' }, t(bad))))
}
const drawUnmatched = (titled) => h('div', { class: 'unmatched' }, titled && h('h3', {}, t('found.unmatched')), F.unmatched.map((loose, n) => h('div', { class: 'bar', 'data-id': `loose-${n}` },
  h('q', {}, loose.quote), loose.date && loose.date !== S.today && h('span', { class: 'tag num' }, longDay(loose.date)), h('span', { class: 'gap' }),
  habitsNow().length > 0 && select('', [['', t('found.pick')], ...habitsNow().map((x) => [x.id, x.name])], (id) => { if (id) once('pick', () => pickFor(loose, Number(id)))().finally(() => { for (const el of document.querySelectorAll('select.pick')) el.value = '' }) }, { class: 'pick', 'aria-label': `${t('found.pick')}: ${loose.quote}` }),
  btn(t('found.as_new'), () => asNew(loose), 'small as-new'))))

const showWrongRow = () => { draw(); toWrong(byId('found')) }
async function saveFound() {
  if (lookLater) relook()
  await looking
  if (!F) return
  const f = F, rows = f.rows.filter((r) => r.on), habits = f.habits.filter((x) => x.on)
  for (const r of rows) r.alert = null
  for (const r of rows) if (['add', 'total'].includes(r.action) && r.amount == null) r.bad.amount = r.typed.trim() ? 'bad.amount' : 'bad.no_amount'
  const dids = habits.map((x) => x.did.filter((w) => w.on))
  habits.forEach((x, n) => {
    x.bad = wrongIn(x.d)
    for (const w of dids[n]) w.bad = x.d.kind === 'amount' && !(w.amount > 0) ? { amount: w.typed.trim() && w.amount == null ? 'bad.amount' : 'bad.no_amount' } : {}
  })
  if ([...rows, ...habits, ...dids.flat()].some((x) => Object.keys(x.bad).length)) return showWrongRow()
  const r = await call('read.save', { rows: rows.map(rowIn), habits: habits.map((x, n) => ({ ...habitIn(x), did: dids[n].map((w) => didIn(x, w)) })) })
  if (F !== f) return
  if (r.wrong) {
    for (const { in: kind, at, did, field, key } of r.wrong) {
      if (did != null) dids[at][did].bad[field] = key
      else if (kind === 'habits') Object.assign(habits[at].bad, badOf([{ field, key }]))
      else rows[at].bad[field === 'habit_id' ? 'habit' : field] = key
    }
    return showWrongRow()
  }
  if (r.changed) {
    for (const { at, record, habit_changed, gone } of r.changed) {
      const row = rows[at], habit = habitOf(row.habit_id)
      row.moved = true
      row.alert = gone ? t('found.habit_gone') : habit_changed || !habit ? t('found.habit_changed') : endings(t('found.changed', { now: recordText(record ?? { amount: 0, mark: '', state: 'empty', date: row.date }, habit) }))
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
  const made = r.did === 1 && r.habits === 1 && !r.records && dids.flat()[0].date
  const done = made ? t('found.made_one', { name: habits[0].d.name.trim(), day: made === S.today ? t('common.today').toLocaleLowerCase(lang) : longDay(made) })
    : r.did ? t('found.made_many', { habits: r.habits, records: r.records + r.did }) : r.habits && r.records ? t('found.saved', { n: r.habits + r.records }) : r.habits ? t('found.created', { n: r.habits }) : t('found.recorded', { n: r.records })
  say(r.best ? andThen(done, bestText(r.best.name, r.best)) : done, undoable(r.batch))
  box.focus({ preventScroll: true })
}
const bestText = (name, streak) => t('streak.best', { name, streak: inARow(streak) })

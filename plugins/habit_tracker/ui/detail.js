// One habit from its first day, and the window of one day.
function openHabit(id) {
  let data = null, month = null, asked = 0, gone = false
  const layer = {
    cls: 'sheet wide', habit: id,
    draw() {
      if (gone) return { title: t('detail.gone'), body: [h('p', {}, t('detail.gone'))] }
      if (!data) return { title: habitOf(id)?.name ?? t('common.loading'), body: [h('p', { class: 'none-yet' }, spin(), ' ', t('common.loading'))] }
      return { title: data.habit.name, body: habitBody(data, turnMonth, layer) }
    },
    async load() {
      const mine = ++asked
      try {
        const got = await call('habit', month ? { id, month } : { id })
        if (mine !== asked) return
        data = got
        gone = false
      } catch (e) {
        if (mine !== asked) return
        if (!String(e?.message).includes('habit_gone')) return sayError(e)
        gone = true
      }
      drawPanel()
    },
  }
  const turnMonth = (by) => {
    const [y, m] = data.month.ym.split('-').map(Number)
    month = new Date(Date.UTC(y, m - 1 + by, 1)).toISOString().slice(0, 7)
    if (month === S.today.slice(0, 7)) month = null
    layer.load()
  }
  openLayer(layer)
  layer.load()
}
function habitBody({ habit, streak, total, week, four, amount_all, month }, turnMonth, layer) {
  const counts = habit.kind === 'amount', first = month.ym + '-01'
  const fact = (label, ...value) => h('div', {}, h('dt', {}, label), h('dd', { class: 'num' }, value))
  return [
    h('div', { class: 'about' }, h('span', { class: 'bigface', 'aria-hidden': 'true' }, habit.emoji || '·'), h('div', { class: 'what' }, h('p', { class: 'plan' }, planText(habit), habit.archived && [' ', tag('common.archived')]), habit.motto && h('p', { class: 'hint' }, habit.motto),
      (habit.slot !== 'any' || habit.reminders.length > 0) && h('p', { class: 'hint' }, [habit.slot !== 'any' && t('slot.' + habit.slot), habit.reminders.length > 0 && remindText(habit.reminders)].filter(Boolean).join(' · '))),
    btn(t('detail.edit'), () => openEdit(habit), 'small', { id: 'edit-habit' })),
    h('dl', { class: 'nums' }, fact(t('detail.streak'), lasted(streak.now, streak.per)), fact(t('detail.best'), lasted(streak.best, streak.per)), fact(t('detail.total'), lasted(total, 'day')),
      fact(t('detail.week'), percent(week.t ? week.rate : null), h('small', {}, share(week))), fact(t('detail.four'), percent(four)),
      counts && fact(t('detail.month_amount'), qty(month.amount, habit)), counts && fact(t('detail.all_amount'), qty(amount_all, habit))),
    h('section', { class: 'month' },
      h('div', { class: 'bar' }, h('h3', {}, dayText(first, { year: 'numeric', month: 'long' })), h('span', { class: 'hint num' }, t('detail.month_done', { n: month.done })), h('span', { class: 'gap' }),
        icoBtn('left', t('detail.prev'), () => turnMonth(-1), { id: 'month-prev', disabled: !month.prev }), icoBtn('right', t('detail.next'), () => turnMonth(1), { id: 'month-next', disabled: !month.next })),
      h('div', { class: 'grid' }, weekOrder().map((n) => h('span', { class: 'hint head' }, weekday(n))), Array.from({ length: month.first }, () => h('span')), month.cells.map((c) => dayCell(habit, c, dayText(c.date, { day: 'numeric' })))),
      month.cells.some((c) => !c.future && !c.editable) && h('p', { class: 'hint' }, t('detail.old'))),
    month.notes.length > 0 && h('section', {}, h('h3', {}, t('detail.notes')), h('ul', { class: 'notes' }, month.notes.map((n) => h('li', {}, h('span', { class: 'hint num' }, dayText(n.date, { month: 'short', day: 'numeric', weekday: 'short' })), h('span', { class: 'hint' }, t('status.' + n.state)), h('span', {}, n.note))))),
    h('section', { class: 'ending' }, h('div', { class: 'bar' },
      habit.archived ? btn(t('today.restore'), once(`restore-${habit.id}`, () => restore(habit)), '', { id: 'restore-habit' }) : btn(t('detail.archive'), once(`archive-${habit.id}`, async () => {
        const { batch } = await call('habit.archive', { id: habit.id })
        shutLayer(layer)
        await load()
        say(t('detail.archived', { name: habit.name }), undoable(batch))
      }), '', { id: 'archive-habit' }),
      btn(t('detail.delete'), once(`delete-${habit.id}`, () => removeHabit(habit, () => shutLayer(layer))), 'danger', { id: 'delete-habit' })),
      !habit.archived && h('p', { class: 'hint' }, t('detail.archive_note'))),
  ]
}

const asState = (record) => record.state === 'partial' ? 'done' : record.state
function openDay(habit, cell) {
  const counts = habit.kind === 'amount', date = cell.date
  let was, state, typed, note, first, bad = {}, now = null, gone = false, busy = false
  const values = () => JSON.stringify([state, typed, note])
  const open = (record) => {
    was = record
    state = asState(record)
    typed = record.amount > 0 ? plain(record.amount) : ''
    note = record.note
    first = values()
  }
  open(cell)
  const change = (work, name) => { work(); delete bad[name]; drawPanel() }
  const pick = (v) => change(() => {
    state = v
    if (v === 'done' && counts && !typed.trim()) typed = plain(was.goal || habit.goal)
  }, 'amount')
  const write = (text) => change(() => { typed = text; if (number(text) > 0) state = 'done' }, 'amount')
  const move = (by) => write(plain(Math.max(0, Math.round(((number(typed) || 0) + by) * 100) / 100)))
  const step = qty(habit.step, habit)
  const amountNow = () => counts && state === 'done' ? number(typed) : counts ? 0 : null
  const layer = {
    cls: 'dialog', first: '[name="day-state"]:checked', dirty: () => values() !== first,
    draw() {
      const box = (name, label, control, extra) => field(label, control, { bad: bad[name], ...extra })
      const differs = { state: now && asState(now) !== state && asState(now) !== asState(was), amount: now && counts && now.amount !== amountNow() && now.amount !== was.amount, note: now && now.note !== note && now.note !== was.note }
      return {
        title: `${habit.emoji} ${habit.name}`.trim(),
        body: [
          h('p', { class: 'plan' }, fullDay(date)),
          box('state', t('day.state'), choice('day-state', t('day.state'), state, ['done', 'missed', 'skipped', 'empty'].map((s) => [s, t('status.' + s)]), pick), { group: true, notes: [differs.state && nowText(t('status.' + now.state))] }),
          counts && box('amount', t('day.amount'), h('div', { class: 'stepper' + (state === 'done' ? '' : ' unused') },
            icoBtn('minus', t('day.less', { amount: step }), () => move(-habit.step), { disabled: state !== 'done' }), numBox(state === 'done' ? typed : '', write, { id: 'day-amount', 'aria-label': t('day.amount'), ...invalid(bad.amount) }),
            icoBtn('plus', t('day.more', { amount: step }), () => move(habit.step)), h('span', { class: 'hint num' }, '/ ', qty(was.goal || habit.goal, habit))), { group: true, notes: [differs.amount && nowText(qty(now.amount, habit))] }),
          box('note', t('day.note'), h('textarea', { rows: 2, id: 'day-note', maxlength: 240, value: note, placeholder: t('common.optional'), oninput: (e) => change(() => { note = e.target.value }, 'note'), ...invalid(bad.note) }), { notes: [differs.note && nowText(now.note)] }),
        ],
        foot: gone ? [h('p', { class: 'warnbox', role: 'alert' }, t('detail.gone'))]
          : now ? conflictBar(t('day.conflict'), () => save({ ver: now.ver, force: true }), () => { open(now); now = null; bad = {}; drawPanel() })
            : h('div', { class: 'bar' }, h('span', { class: 'gap' }), btn(t('common.cancel'), closeLayer, 'quiet'), saveBtn()),
      }
    },
    submit: () => gone || now || save(),
  }
  const showBad = (found) => { bad = found; drawPanel(); toWrong(layerEl(layer)) }
  async function save(extra = {}) {
    if (busy) return
    const amount = amountNow()
    if (Number.isNaN(amount)) return showBad({ amount: 'bad.amount' })
    if (state === 'done' && counts && !amount) return showBad({ amount: 'bad.no_amount' })
    busy = true
    try {
      const r = await call('day.save', { habit_id: habit.id, date, state, amount, note, ver: was.ver, ...extra })
      if (r.wrong) return showBad(badOf(r.wrong))
      if (!r.saved) { now = r.now; return drawPanel() }
      shutLayer(layer)
      await load()
      say(r.new_best ? andThen(t('day.saved'), bestText(habit.name, r.streak)) : t('day.saved'), undoable(r.batch))
    } catch (e) {
      if (!String(e?.message).includes('habit_gone')) return sayError(e)
      gone = true
      drawPanel()
    } finally { busy = false }
  }
  openLayer(layer)
}

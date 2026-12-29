// Making a habit and changing one. The boxes are also used for the new habits read from a text.
const defaultStep = (unit, goal) => ['times', 'cups'].includes(unit) ? Math.min(1, goal) : goal

/** What is in the boxes: numbers stay as they are written until they are saved. */
function draftOf(set) {
  const { type, days, n } = set.freq
  return {
    name: set.name, emoji: set.emoji, motto: set.motto, kind: set.kind, goal: plain(set.goal), unit: set.unit, unit_name: set.unit_name, step: plain(set.step), ownStep: set.kind === 'amount' && set.step !== defaultStep(set.unit, set.goal),
    type, days: type === 'days' ? [...days] : [0, 1, 2, 3, 4, 5, 6], weekly: type === 'weekly' ? n : 2, interval: type === 'interval' ? n : 2, start: set.start, slot: set.slot, reminders: [...set.reminders],
  }
}
function setOf(d) {
  const check = d.kind === 'check'
  return {
    name: d.name, emoji: d.emoji, motto: d.motto, kind: d.kind, goal: check ? 1 : number(d.goal), unit: check ? 'times' : d.unit, unit_name: !check && d.unit === 'custom' ? d.unit_name : '', step: check ? 1 : number(d.step),
    freq: d.type === 'days' ? { type: 'days', days: [...d.days].sort() } : { type: d.type, n: d[d.type] }, start: d.start, slot: d.slot, reminders: d.reminders,
  }
}
/** What can be told to be wrong before it is sent. */
function wrongIn(d) {
  const set = setOf(d), bad = {}
  if (!d.name.trim()) bad.name = 'bad.name'
  if (!(set.goal > 0)) bad.goal = 'bad.goal'
  if (!(set.step > 0)) bad.step = 'bad.step'
  if (d.type === 'days' && !d.days.length) bad.freq = 'bad.days'
  if (d.kind === 'amount' && d.unit === 'custom' && !d.unit_name.trim()) bad.unit = 'bad.unit'
  if (!d.start) bad.start = 'bad.date'
  return bad
}
const badOf = (wrong) => Object.fromEntries(wrong.map(({ field, key }) => [field === 'unit_name' ? 'unit' : field, key]))
/** The boxes read back in one line. Nothing while one of them cannot be read. */
function readBack(d) {
  const { name, unit, ...bad } = wrongIn(d)
  if (Object.keys(bad).length) return ''
  const set = setOf(d), times = d.reminders.filter(Boolean)
  return [planText(set), set.slot !== 'any' && t('slot.' + set.slot), times.length > 0 && remindText([...times].sort())].filter(Boolean).join(' · ')
}
const SHOW = {
  name: (s) => s.name, emoji: (s) => s.emoji || t('edit.no_emoji'), motto: (s) => s.motto, kind: (s) => t('edit.' + s.kind), goal: (s) => qty(s.goal, s), unit: unitText, unit_name: unitText, step: (s) => qty(s.step, s),
  freq: (s) => freqText(s.freq), start: (s) => longDay(s.start), slot: (s) => t('slot.' + s.slot), reminders: (s) => s.reminders.length ? list(s.reminders.map(clock)) : '',
}

/**
 * The boxes of a habit, by name. `d` is the draft, `at` tells one form from another, `bad` what is wrong, `redraw` draws the form again.
 * `notes(name)` gives lines for below a box, `tags(name)` marks for beside its name.
 */
function habitBoxes(d, { at, bad = {}, redraw, touched = () => {}, locked = false, notes = () => [], tags = () => null }) {
  const change = (name, set) => { Object.assign(d, set); delete bad[name]; touched(name); redraw() }
  const plan = (name, set) => {
    Object.assign(d, set)
    const goal = number(d.goal), step = number(d.step)
    if (goal > 0 && (!d.ownStep || step > goal)) d.step = plain(d.ownStep ? goal : defaultStep(d.unit, goal))
    change(name, {})
  }
  const box = (name, label, control, extra = {}) => field(label, control, { bad: bad[name], tags: tags(name), ...extra, notes: [...(extra.notes ?? []), ...notes(name)] })
  const range = (from, to) => Array.from({ length: to - from + 1 }, (_, n) => [from + n, comma(from + n)])
  const counts = d.kind === 'amount'
  return {
    emoji: () => box('emoji', t('edit.emoji'), popover(`${at}-emoji`, h('button', { class: 'btn face-btn', type: 'button', 'aria-label': `${t('edit.emoji')} ${d.emoji || t('edit.no_emoji')}` }, d.emoji || svg('plus')), () => [...EMOJI, ''].map((x) =>
      h('button', { class: 'emoji' + (x ? '' : ' none'), type: 'button', 'aria-pressed': String(x === d.emoji), onclick: () => { shutPop(true); change('emoji', { emoji: x }) } }, x || t('edit.no_emoji'))), 'emojis'), { group: true }),
    name: () => box('name', t('edit.name'), h('input', { type: 'text', 'data-k': `${at}-name`, autocomplete: 'off', maxlength: 60, value: d.name, oninput: (e) => change('name', { name: e.target.value }), ...invalid(bad.name) })),
    kind: () => box('kind', t('edit.kind'), choice(`${at}-kind`, t('edit.kind'), d.kind, [['check', t('edit.check')], ['amount', t('edit.amount')]], (kind) => change('kind', { kind }), { disabled: locked }), { group: true, notes: [locked && t('edit.kind_locked')] }),
    goal: () => counts && box('goal', t('edit.goal'), numBox(d.goal, (goal) => plan('goal', { goal }), invalid(bad.goal))),
    unit: () => counts && box('unit', t('edit.unit'), h('div', { class: 'pair' }, select(d.unit, UNITS.map((u) => [u, t('unit_name.' + u)]), (unit) => plan('unit', { unit }), { disabled: locked, 'aria-label': t('edit.unit'), ...invalid(d.unit !== 'custom' && bad.unit) }),
      d.unit === 'custom' && h('input', { type: 'text', autocomplete: 'off', maxlength: 10, value: d.unit_name, disabled: locked, 'aria-label': t('edit.unit_custom'), placeholder: t('edit.unit_custom'), oninput: (e) => change('unit', { unit_name: e.target.value }), ...invalid(bad.unit) })), { group: true, notes: [locked && t('edit.unit_locked')] }),
    step: () => counts && box('step', t('edit.step'), numBox(d.step, (step) => change('step', { step, ownStep: true }), invalid(bad.step))),
    freq: () => box('freq', t('edit.freq'), h('div', { class: 'freq' },
      choice(`${at}-freq`, t('edit.freq'), d.type, [['days', t('edit.by_days')], ['weekly', t('edit.by_week')], ['interval', t('edit.by_interval')]], (type) => change('freq', { type })),
      d.type === 'days' && h('div', { class: 'days' }, weekOrder().map((n) => h('label', { class: 'dayname', 'data-k': `${at}-day-${n}` }, h('input', { type: 'checkbox', checked: d.days.includes(n), 'aria-label': weekday(n, 'long'), onchange: () => change('freq', { days: d.days.includes(n) ? d.days.filter((x) => x !== n) : [...d.days, n] }), ...invalid(bad.freq) }), h('span', {}, weekday(n))))),
      d.type === 'weekly' && select(d.weekly, range(1, 6).map(([n]) => [n, t('freq.weekly', { n })]), (n) => change('freq', { weekly: Number(n) }), { 'data-k': 'weekly', 'aria-label': t('edit.times_a_week'), ...invalid(bad.freq) }),
      d.type === 'interval' && select(d.interval, range(2, 30).map(([n]) => [n, t('freq.interval', { n })]), (n) => change('freq', { interval: Number(n) }), { 'data-k': 'interval', 'aria-label': t('edit.every'), ...invalid(bad.freq) })), { group: true }),
    slot: () => box('slot', t('edit.slot'), choice(`${at}-slot`, t('edit.slot'), d.slot, SLOTS.map((s) => [s, t('slot.' + s)]), (slot) => change('slot', { slot })), { group: true }),
    reminders: () => box('reminders', t('edit.reminders'), h('div', { class: 'times' },
      d.reminders.map((time, n) => h('span', { class: 'time', 'data-k': `${at}-time-${n}` }, h('input', { type: 'time', value: time, 'aria-label': `${t('edit.reminders')} ${comma(n + 1)}`, oninput: (e) => change('reminders', { reminders: d.reminders.with(n, e.target.value) }), ...invalid(bad.reminders) }),
        icoBtn('x', t('edit.remove_reminder', { time: time && clock(time) }), () => change('reminders', { reminders: d.reminders.toSpliced(n, 1) })))),
      d.reminders.length < 4 && btn([svg('plus', 14), t('edit.add_reminder')], () => {
        change('reminders', { reminders: [...d.reminders, { morning: '08:00', afternoon: '14:00', evening: '20:00', any: '09:00' }[d.slot]] })
        document.querySelector(`[data-k="${at}-time-${d.reminders.length - 1}"] input`)?.focus()
      }, 'small', { 'data-k': `${at}-add-time` })), { group: true, notes: d.reminders.length ? [t('edit.reminder_note')] : [] }),
    motto: () => box('motto', t('edit.motto'), h('input', { type: 'text', autocomplete: 'off', maxlength: 80, value: d.motto, placeholder: t('common.optional'), oninput: (e) => change('motto', { motto: e.target.value }), ...invalid(bad.motto) })),
    start: () => box('start', t('edit.start'), h('input', { type: 'date', class: 'date', value: d.start, onchange: (e) => change('start', { start: e.target.value }), ...invalid(bad.start) })),
  }
}

const newHabit = (name = '') => ({ name, emoji: '⭐', motto: '', kind: 'check', goal: 1, unit: 'times', unit_name: '', step: 1, freq: { type: 'days', days: [0, 1, 2, 3, 4, 5, 6] }, start: S.today, slot: 'any', reminders: [] })

/** `habit` is null for a new one. */
function openEdit(habit = null, then = () => {}) {
  let was = habit ?? newHabit(), id = habit?.id, ver = habit?.ver
  let d = draftOf(was), first = JSON.stringify(setOf(d)), bad = {}, more = false, now = null, changed = [], gone = false, busy = false
  const same = (name) => JSON.stringify(setOf(d)[name]) === JSON.stringify(was[name])
  const notes = (name) => [
    id && name === 'goal' && !same('goal') && t('edit.goal_note'),
    id && name === 'freq' && !same('freq') && t('edit.freq_note'),
    id && name === 'freq' && (was.freq.type === 'weekly') !== (d.type === 'weekly') && t('edit.restarts'),
    id && name === 'start' && t('edit.start_note'),
    now && (changed.includes(name) || (name === 'unit' && changed.includes('unit_name'))) && nowText(SHOW[name](now)),
  ]
  const layer = {
    cls: 'sheet', first: '[data-k="edit-name"]', dirty: () => JSON.stringify(setOf(d)) !== first,
    draw() {
      const b = habitBoxes(d, { at: 'edit', bad, redraw: drawPanel, locked: !!id && !!was.locked, notes })
      const back = readBack(d)
      return {
        title: t(id ? 'edit.title' : 'edit.new'),
        body: [
          h('div', { class: 'who' }, b.emoji(), b.name()), b.kind(), d.kind === 'amount' && h('div', { class: 'three' }, b.goal(), b.unit(), b.step()), b.freq(), b.slot(), b.reminders(),
          h('button', { class: 'fold', type: 'button', id: 'more-boxes', 'aria-expanded': String(more), onclick: () => { more = !more; drawPanel() } }, svg(more ? 'down' : 'right', 14), t(more ? 'common.less' : 'edit.more')),
          more && [b.motto(), b.start()],
        ],
        foot: [
          h('p', { class: 'readback', 'aria-live': 'polite' }, back),
          gone ? [h('p', { class: 'warnbox', role: 'alert' }, t('detail.gone')), h('div', { class: 'bar' }, btn(t('edit.as_new'), () => { id = ver = undefined; gone = false; save() }, 'accent', { id: 'as-new' }))]
            : now ? conflictBar(t('edit.conflict'), () => { ver = now.ver; save({ force: true }) }, () => { was = now; ver = now.ver; d = draftOf(now); first = JSON.stringify(setOf(d)); bad = {}; now = null; changed = []; drawPanel() })
              : h('div', { class: 'bar' }, h('span', { class: 'gap' }), btn(t('common.cancel'), closeLayer, 'quiet'), saveBtn()),
        ],
      }
    },
    submit: () => gone || now || save(),
  }
  const showBad = (found) => {
    bad = found
    if (bad.motto || bad.start) more = true
    drawPanel()
    toWrong(layerEl(layer))
  }
  async function save(extra = {}) {
    if (busy) return
    const local = wrongIn(d)
    if (Object.keys(local).length) return showBad(local)
    busy = true
    try {
      const set = setOf(d), send = (more) => call('habit.save', { id, ver, set, ...extra, ...more })
      let r = await send()
      if (r.duplicate) {
        if (!await confirmAsk(t('edit.same_title'), t('edit.same_body', { name: set.name.trim() }), t('edit.same_go'))) return
        r = await send({ allow_duplicate: true })
      }
      if (r.wrong) return showBad(badOf(r.wrong))
      if (r.gone) { gone = true; now = null; return drawPanel() }
      if (!r.saved) { now = r.now; changed = r.changed; if (changed.some((x) => x === 'motto' || x === 'start')) more = true; return drawPanel() }
      shutLayer(layer)
      await load()
      say(t(id ? 'edit.saved' : 'edit.created', { name: set.name.trim() }), undoable(r.batch))
      then(r.id)
    } catch (e) { sayError(e) } finally { busy = false }
  }
  openLayer(layer)
}

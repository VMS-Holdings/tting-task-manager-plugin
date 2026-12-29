// The day, time and repeat fields, shared by the event panel and the rows found in a text.
// They write straight into `e`: { start, end, start_time, end_time, repeat }.

/** The reason under a field. `showBad` fills it. */
const reason = (name) => h('span', { class: 'bad', role: 'alert', 'data-bad': name, hidden: true })
function showBad(root, bad) {
  for (const el of root.querySelectorAll('[data-bad]')) { el.textContent = bad[el.dataset.bad] ? t(bad[el.dataset.bad]) : ''; el.hidden = !bad[el.dataset.bad] }
  for (const el of root.querySelectorAll('[data-field]')) bad[el.dataset.field] ? el.setAttribute('aria-invalid', 'true') : el.removeAttribute('aria-invalid')
  root.querySelector('[aria-invalid]')?.focus()
}
function clearBad(e) {
  const name = e.target.dataset?.field
  if (!name || !e.target.hasAttribute('aria-invalid')) return
  for (const el of e.currentTarget.querySelectorAll(`[data-field="${name}"]`)) el.removeAttribute('aria-invalid')
  for (const el of e.currentTarget.querySelectorAll(`[data-bad="${name}"]`)) el.hidden = true
}

const full = (e) => isDay(e.start) && isDay(e.end) && (e.start_time === null || (isTime(e.start_time) && isTime(e.end_time)))
const lengthOf = (e) => daysTo(e.start, e.end) * 1440 + (e.start_time === null ? 0 : minutesOf(e.end_time) - minutesOf(e.start_time))
/** One hour from nine, or from the next full hour when the day is today. */
function firstHour(day) {
  const from = day === S.today ? (Math.floor(minutesOf(S.now) / 60) + 1) * 60 : 9 * 60
  return [momentOf(day, from), momentOf(day, from + 60)]
}

/** `onstart(before)` runs when the first day changes, `touched(what)` when a person changes 'date' or 'time'. */
function whenFields(e, { ids = {}, onstart = () => {}, touched = () => {}, marks = {} } = {}) {
  const box = h('div', { class: 'when' })
  let length = full(e) ? lengthOf(e) : null
  const input = (type, name, label, value, changed) => h('input', { type, id: ids[name], value: value ?? '', 'data-field': name, 'aria-label': t('event.' + label), oninput: (ev) => changed(ev.target.value || (type === 'date' ? null : '')) })
  function draw() {
    const timed = e.start_time !== null
    const end = input('date', 'end', 'end_date', e.end, (v) => { e.end = v; ended(); touched('date') })
    const endTime = timed && input('time', 'end_time', 'end_time', e.end_time, (v) => { e.end_time = v; ended(); touched('time') })
    const ended = () => { if (full(e) && lengthOf(e) >= 0) length = lengthOf(e) }
    const follow = () => {
      if (!isDay(e.start) || (timed && !isTime(e.start_time))) return
      const to = momentOf(e.start, (timed ? minutesOf(e.start_time) : 0) + (length ?? (timed ? 60 : 0)))
      e.end = end.value = to.day
      if (timed) e.end_time = endTime.value = to.time
    }
    const start = input('date', 'start', 'start_date', e.start, (v) => { const before = e.start; e.start = v; follow(); onstart(before); touched('date') })
    const startTime = timed && input('time', 'start_time', 'start_time', e.start_time, (v) => { e.start_time = v; follow(); touched('time') })
    box.replaceChildren(
      h('label', { class: 'check' }, h('input', { type: 'checkbox', id: ids.all_day, checked: !timed, onchange: (ev) => { toggle(ev.target.checked); touched('time'); draw(); box.querySelector('input').focus() } }), t('event.all_day')),
      h('div', { class: 'span' }, h('span', { class: 'name' }, t('event.start')), start, startTime, marks.date, startTime && marks.time, reason('start'), reason('start_time')),
      h('div', { class: 'span' }, h('span', { class: 'name' }, t('event.end')), end, endTime, reason('end'), reason('end_time')))
  }
  function toggle(allDay) {
    if (allDay) {
      if (e.end_time === '00:00' && isDay(e.start) && isDay(e.end) && e.end > e.start) e.end = plus(e.end, -1)
      e.start_time = e.end_time = null
    } else {
      const day = isDay(e.start) ? e.start : null
      const [from, to] = firstHour(day ?? S.today)
      const more = day && isDay(e.end) ? Math.max(0, daysTo(day, e.end)) : 0
      e.start_time = from.time
      e.end_time = to.time
      if (day) { e.start = from.day; e.end = plus(to.day, more) }
    }
    length = full(e) ? lengthOf(e) : null
  }
  draw()
  return box
}

const UNITS = ['day', 'week', 'month', 'year']
const own = (r, start) => r.every === 1 && !r.until && (r.unit !== 'week' || (r.days.length === 1 && r.days[0] === weekdayOf(start)))
/** The repeat in one sentence. */
function repeatText(r, start) {
  if (!r || !isDay(start)) return ''
  const n = Number(r.every) || 1
  if (r.unit === 'week' && !r.days.length) return ''
  const what = t('repeat.say_' + r.unit, { n, days: r.unit === 'week' ? weekdaysText(r.days) : '', day: Number(start.slice(8)), date: dates({ month: 'long', day: 'numeric' }).format(dateOf(start)) })
  return isDay(r.until) ? t('repeat.say_until', { what, date: dates({ month: 'long', day: 'numeric', ...(r.until.slice(0, 4) !== start.slice(0, 4) && { year: 'numeric' }) }).format(dateOf(r.until)) }) : what
}
function skipText(r, start) {
  if (!r || !isDay(start)) return ''
  return r.unit === 'month' && Number(start.slice(8)) > 28 ? t('repeat.short_month') : r.unit === 'year' && start.slice(5) === '02-29' ? t('repeat.short_year') : ''
}

/** Returns the fields and `follow(before)`, which moves a weekly repeat along with the first day. */
function repeatFields(e, { id = null, touched = () => {} } = {}) {
  const box = h('div', { class: 'repeat' })
  const said = h('p', { class: 'hint' })
  const first = () => isDay(e.start) ? e.start : S.today
  let picked = !e.repeat ? 'none' : own(e.repeat, first()) ? e.repeat.unit : 'custom'
  const say = () => { said.textContent = [repeatText(e.repeat, e.start), skipText(e.repeat, e.start)].filter(Boolean).join(' · '); said.hidden = !said.textContent }
  const changed = () => { say(); touched() }
  function draw() {
    const r = e.repeat
    const kind = select(picked, [['none', t('repeat.none')], ...UNITS.map((u) => [u, t('repeat.' + u)]), ['custom', t('repeat.custom')]], (v) => {
      picked = v
      e.repeat = v === 'none' ? null : v === 'custom' ? e.repeat ?? { every: 1, unit: 'week', days: [weekdayOf(first())], until: null } : { every: 1, unit: v, days: v === 'week' ? [weekdayOf(first())] : [], until: null }
      draw()
      box.querySelector('select').focus()
      touched()
    }, { id, 'aria-label': t('event.repeat') })
    box.replaceChildren(kind, ...(picked === 'custom' ? [custom(r)] : []), said)
    say()
  }
  function custom(r) {
    const every = h('input', { type: 'number', min: 1, max: 99, step: 1, inputmode: 'numeric', value: r.every ?? '', 'data-field': 'every', 'aria-label': t('repeat.every'), oninput: (ev) => { r.every = ev.target.value === '' ? null : Number(ev.target.value); changed() } })
    const unit = select(r.unit, UNITS.map((u) => [u, t('repeat.units.' + u)]), (v) => {
      r.unit = v
      r.days = v === 'week' ? [weekdayOf(first())] : []
      draw()
      box.querySelectorAll('select')[1].focus()
      touched()
    }, { 'aria-label': t('repeat.unit') })
    const order = S.week_start ? [1, 2, 3, 4, 5, 6, 7] : [7, 1, 2, 3, 4, 5, 6]
    return h('div', { class: 'custom' },
      h('div', { class: 'every' }, every, unit), reason('every'),
      r.unit === 'week' && h('div', { class: 'days', role: 'group', 'aria-label': t('repeat.days') }, order.map((n) => h('button', { type: 'button', class: 'dayname', 'data-field': 'days', 'aria-pressed': String(r.days.includes(n)), 'aria-label': weekdayName(n, 'long'), onclick: (ev) => {
        r.days = r.days.includes(n) ? r.days.filter((d) => d !== n) : [...r.days, n].sort()
        ev.currentTarget.setAttribute('aria-pressed', String(r.days.includes(n)))
        changed()
      } }, weekdayName(n)))), r.unit === 'week' && reason('days'),
      h('label', { class: 'until' }, h('span', { class: 'name' }, t('repeat.until')), h('input', { type: 'date', value: r.until ?? '', 'data-field': 'until', oninput: (ev) => { r.until = ev.target.value || null; changed() } })),
      reason('until'), h('span', { class: 'hint' }, t('repeat.until_none')))
  }
  draw()
  return { box, follow(before) {
    const r = e.repeat
    if (r?.unit === 'week' && isDay(before) && isDay(e.start) && r.days.length === 1 && r.days[0] === weekdayOf(before)) { r.days = [weekdayOf(e.start)]; draw() } else say()
  } }
}

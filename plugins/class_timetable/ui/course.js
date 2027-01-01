// The panel of a course: what is known of it, and the form that adds or corrects it beside a look at the week.
const COLORS = ['blue', 'coral', 'green', 'amber', 'teal', 'rose', 'slate', 'ink']
const DAYS = [1, 2, 3, 4, 5, 6, 7]

function openCourse(id) {
  if (!courseOf(id)) return
  const row = (label, text) => text && el('div', { class: 'fact' }, el('span', { class: 'name' }, label), el('p', { class: 'said-by' }, text))
  openPanel({
    course: id,
    title: () => courseOf(id)?.name ?? '',
    body: () => {
      const c = courseOf(id)
      if (!c) return []
      const items = S.items.filter((i) => i.course === id)
      return [
        el('div', { class: 'strip', ...tint(c) }),
        (c.teacher || c.credits != null) && el('p', {}, [c.teacher, c.credits != null && t('course.credits_n', { n: c.credits })].filter(Boolean).join(' · ')),
        el('div', { class: 'fact' }, el('span', { class: 'name' }, t('course.times')), c.times.length ? c.times.map((x) => el('p', { class: 'num' }, `${dayName(x.day, 'long')} ${x.start}–${x.end}`, x.room && el('span', { class: 'sub' }, ' ' + x.room))) : el('p', { class: 'empty' }, t('course.no_times'))),
        row(t('course.grading'), c.grading), row(t('course.memo'), c.memo),
        !c.memo && el('div', {}, link(t('course.add_memo'), () => openCourseForm(id, null, 'course-memo'))),
        el('div', { class: 'fact' }, el('span', { class: 'name' }, t('course.items')), items.length ? el('ul', { class: 'list' }, items.map((i) => itemLine(i, { course: false }))) : el('p', { class: 'empty' }, t('course.no_items'))),
        el('div', {}, btn([svg('plus', 14), t('course.add_item')], () => openItem(null, { course: id }), 'small')),
      ]
    },
    foot: () => [btn(t('course.delete'), () => deleteCourse(id), 'danger', { id: 'delete' }), el('span', { class: 'gap' }), btn(t('common.edit'), () => openCourseForm(id), 'accent', { id: 'edit', 'data-first': true })],
  })
}
const deleteCourse = (id) => mine('panel', async () => {
  const c = courseIn(P.data, id)
  if (!c) throw new Error('error.gone')
  if (!await confirmAsk(t('course.delete_title', { name: c.name }), t('course.delete_body', { n: c.items }), t('course.delete'), true)) return
  await call('course.delete', { id })
  shutPanel()
  await load()
  say(t('course.deleted'))
})

const TIME = ['day', 'start', 'end', 'room']
let timeKeys = 0
const keyed = (x) => ({ ...x, k: ++timeKeys })
/** The form of what is saved. A time keeps the key of the one it was in `was`: the same one, else the one at its place, else one of that day. */
function courseState(c, was) {
  const left = [...was?.times ?? []], sameRows = left.length === c.times.length, times = c.times.map((x) => ({ ...x }))
  const pair = (fits) => times.forEach((x, n) => { const i = x.k ? -1 : left.findIndex((y) => fits(x, y, n)); if (i >= 0) x.k = left.splice(i, 1)[0].k })
  pair(same)
  pair((x, y, n) => sameRows && was.times[n] === y)
  pair((x, y) => x.day === y.day)
  return { name: c.name, teacher: c.teacher, credits: c.credits == null ? '' : String(c.credits), color: c.color, grading: c.grading, memo: c.memo, times: times.map((x) => (x.k ? x : keyed(x))) }
}
const courseArgs = ({ times, credits, color, ...rest }) => ({ ...rest, credits: number(credits), ...(color && { color }), times: times.map(({ day, start, end, room }) => ({ day, start: start || null, end: end || null, room })) })
/** The times go out as one list, so what changed elsewhere is laid under what was typed: added and removed rows, and other values. */
function mergeTimes(was, typed, now) {
  const of = (rows, k) => rows.find((x) => x.k === k), out = []
  let clash = was.some((x) => !of(typed, x.k) && of(now, x.k) && !same(x, of(now, x.k)))
  for (const x of typed) {
    const old = of(was, x.k), next = of(now, x.k)
    if (!old) out.push(x)
    else if (!next) { if (!same(x, old)) { clash = true; out.push(x) } }
    else {
      clash ||= TIME.some((f) => !same(x[f], old[f]) && !same(next[f], old[f]) && !same(x[f], next[f]))
      out.push({ ...next, ...Object.fromEntries(TIME.filter((f) => !same(x[f], old[f])).map((f) => [f, x[f]])) })
    }
  }
  return [[...out, ...now.filter((x) => !of(was, x.k))], clash]
}

/** `at`: the time to begin with. `first`: the box to begin in. */
function openCourseForm(id = null, at = null, first = 'course-name') {
  const c = id ? courseOf(id) : { name: '', teacher: '', credits: null, color: null, grading: '', memo: '', times: [at ?? { day: 1, start: '09:00', end: '10:00', room: '' }] }
  if (!c) return
  openPanel({
    title: () => t(id ? 'course.edit' : 'course.new'),
    wide: true,
    folded: ['credits', 'color', 'grading', 'memo'],
    more: first === 'course-memo',
    state: courseState(c),
    form: { of: 'course', id, find: (s) => courseIn(s, id), stateOf: courseState, argsOf: courseArgs, merge: { times: mergeTimes } },
    body: () => {
      const s = P.state, bad = P.bad, mark = (box) => (box === first ? { 'data-first': true } : {})
      return [
        el('div', { class: 'fields' },
          field(t('course.name'), area(s.name, (v) => typed('name', v), { id: 'course-name', maxlength: 80, ...mark('course-name') }), { bad: bad.name }),
          field(t('course.teacher'), area(s.teacher, (v) => typed('teacher', v), { id: 'course-teacher', maxlength: 60 }), { bad: bad.teacher }),
          el('div', { class: 'times' }, el('span', { class: 'name' }, t('course.times')), bad.times && el('span', { class: 'bad', role: 'alert' }, words(bad.times)),
            !s.times.length && el('p', { class: 'empty' }, t('course.no_times')), s.times.map((x, n) => timeRow(x, n, id)),
            el('div', {}, link([svg('plus', 14), t('course.add_time')], () => {
              const last = s.times.at(-1)
              setTimes([...s.times, keyed(last ? { ...last, day: last.day % 7 + 1 } : { day: 1, start: '09:00', end: '10:00', room: '' })], s.times.length)
            }, { id: 'time-add' }))),
          el('div', {}, moreBtn('course-more')),
          P.more && el('div', { class: 'fold' },
            field(t('course.credits'), input('text', s.credits, (v) => typed('credits', v), { id: 'course-credits', inputmode: 'decimal', maxlength: 5 }), { bad: bad.credits }),
            el('fieldset', { class: 'colors' }, el('legend', { class: 'name' }, t('course.color')), COLORS.map((v) => el('label', { 'data-color': v, class: s.color === v ? 'on' : '' }, el('input', { type: 'radio', name: 'color', value: v, checked: s.color === v, onchange: () => typed('color', v, true) }), el('i', { class: 'dot' }), t('color.' + v)))),
            field(t('course.grading'), area(s.grading, (v) => typed('grading', v), { id: 'course-grading', maxlength: 300, lines: true }), { bad: bad.grading }),
            field(t('course.memo'), area(s.memo, (v) => typed('memo', v), { id: 'course-memo', maxlength: 2000, lines: true, ...mark('course-memo') }), { bad: bad.memo }))),
        preview(id),
      ]
    },
    foot: () => [el('span', { class: 'gap' }), saveBtn()],
    submit: async () => {
      if (number(P.state.credits) === undefined) return showWrong([{ field: 'credits', key: 'bad.credits' }])
      const fresh = !id || P.gone
      if (!await sendForm({ create: 'course.create', update: 'course.update' })) return
      shutPanel()
      await load()
      say(t(fresh ? 'course.added' : 'common.saved'))
    },
  })
  showTime(0)
}
/** Changes the times and moves the look at the week to the one that changed. */
function setTimes(times, n) {
  P.state.times = times
  for (const k of Object.keys(P.bad)) if (k.startsWith('times')) delete P.bad[k]
  drawPanel()
  showTime(n)
}
function timeRow(x, n, id) {
  const set = (name) => (v) => setTimes(P.state.times.map((y) => (y.k === x.k ? { ...y, [name]: v } : y)), n)
  const wrong = clashes(id)[n]?.wrong ?? P.bad['times.' + n]
  return el('fieldset', { class: 'time-row' + (wrong ? ' wrong' : ''), 'data-k': 'time' + x.k, 'data-id': 'time' + x.k }, el('legend', { class: 'sr' }, t('course.time_n', { n: n + 1 })),
    field(t('course.day'), select(x.day, DAYS.map((d) => [d, dayName(d)]), (v) => set('day')(Number(v)))),
    field(t('course.start'), when('time', x.start, { typed: set('start') })), field(t('course.end'), when('time', x.end, { typed: set('end') })),
    icoBtn('trash', t('course.remove_time', { n: n + 1 }), () => { setTimes(P.state.times.filter((y) => y.k !== x.k), 0); byId('time-add').focus() }),
    field(t('course.room'), area(x.room, (v) => { P.state.times[n].room = v }, { maxlength: 40 }), { cls: 'room' }),
    wrong && el('p', { class: 'conflict', role: 'alert' }, svg('warn', 14), words(wrong)))
}

// ---------- while it is typed ----------
const whole = (x) => x.start && x.end && x.start < x.end
/** For each typed time, where it meets what is there: the only sum the screen does itself. */
function clashes(id) {
  const mine = P.state.times
  const others = P.data.courses.filter((c) => c.id !== id).flatMap((c) => c.times.map((x) => ({ ...x, name: c.name })))
  return mine.map((x, n) => {
    if (!whole(x)) return { at: [] }
    const hits = [...others, ...mine.filter((_, m) => m !== n).map((y) => ({ ...y, name: P.state.name || t('draft.unnamed') }))].filter((y) => whole(y) && y.day === x.day && meets(x, y))
    return { at: hits.map((y) => ({ day: x.day, start: x.start > y.start ? x.start : y.start, end: x.end < y.end ? x.end : y.end })), wrong: hits[0] && { key: 'bad.overlap', vars: { name: hits[0].name, day: hits[0].day, start: hits[0].start, end: hits[0].end } } }
  })
}
function preview(id) {
  const mine = P.state.times.filter(whole), dark = clashes(id).flatMap((c) => c.at)
  const all = [...P.data.courses.filter((c) => c.id !== id).flatMap((c) => c.times), ...mine]
  const from = Math.min(9, ...all.map((x) => Math.floor(mins(x.start) / 60))), to = Math.max(18, ...all.map((x) => Math.ceil(mins(x.end) / 60)))
  const days = DAYS.filter((d) => d < 6 || all.some((x) => x.day === d)).map((day) => ({ day }))
  return el('div', { class: 'look', 'aria-hidden': 'true' }, el('span', { class: 'name' }, t('course.preview')),
    el('div', { class: 'board mini', id: 'look', style: `--days:${days.length};--hours:${to - from}` }, el('div', { class: 'corner' }), days.map((d) => el('div', { class: 'day' }, dayName(d.day))),
      board(days, from, to, ({ day }) => [
        P.data.courses.filter((c) => c.id !== id).flatMap((c) => c.times.filter((x) => x.day === day).map((x) => el('div', { class: 'class', ...tint(c), style: place(x.start, x.end, from) }, el('b', {}, c.name)))),
        P.state.times.map((x, n) => whole(x) && x.day === day && el('div', { class: 'mine', 'data-n': n, style: place(x.start, x.end, from) })),
        dark.filter((x) => x.day === day).map((x) => el('div', { class: 'clash', style: place(x.start, x.end, from) })),
      ])))
}
function showTime(n) {
  const box = byId('look'), cell = box?.querySelector(`[data-n="${n}"]`)
  if (!cell) return
  const b = box.getBoundingClientRect(), r = cell.getBoundingClientRect()
  if (r.top < b.top + 24 || r.bottom > b.bottom) box.scrollTop += r.top - b.top - 48
}

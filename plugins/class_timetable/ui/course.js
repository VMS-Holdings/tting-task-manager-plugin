// The panel of a course: what is known of it, and the form that adds or corrects it beside a look at the week.
const COLORS = ['blue', 'coral', 'green', 'amber', 'teal', 'rose', 'slate', 'ink']
const DAYS = [1, 2, 3, 4, 5, 6, 7]

function openCourse(id) {
  if (!courseOf(id)) return
  const row = (label, text) => text && h('div', { class: 'fact' }, h('span', { class: 'name' }, label), h('p', { class: 'said-by' }, text))
  openPanel({
    course: id,
    title: () => courseOf(id)?.name ?? '',
    body: () => {
      const c = courseOf(id)
      if (!c) return []
      const items = S.items.filter((i) => i.course === id)
      return [
        h('div', { class: 'strip', ...tint(c) }),
        (c.teacher || c.credits != null) && h('p', {}, [c.teacher, c.credits != null && t('course.credits_n', { n: c.credits })].filter(Boolean).join(' · ')),
        h('div', { class: 'fact' }, h('span', { class: 'name' }, t('course.times')), c.times.length ? c.times.map((x) => h('p', { class: 'num' }, `${dayName(x.day, 'long')} ${x.start}–${x.end}`, x.room && h('span', { class: 'sub' }, ' ' + x.room))) : h('p', { class: 'empty' }, t('course.no_times'))),
        row(t('course.grading'), c.grading), row(t('course.memo'), c.memo),
        !c.memo && h('div', {}, link(t('course.add_memo'), () => openCourseForm(id, null, 'course-memo'))),
        h('div', { class: 'fact' }, h('span', { class: 'name' }, t('course.items')), items.length ? h('ul', { class: 'list' }, items.map((i) => itemLine(i, { course: false }))) : h('p', { class: 'empty' }, t('course.no_items'))),
        h('div', {}, btn([svg('plus', 14), t('course.add_item')], () => openItem(null, { course: id }), 'small')),
      ]
    },
    foot: () => [btn(t('course.delete'), () => deleteCourse(id), 'danger', { id: 'delete' }), h('span', { class: 'gap' }), btn(t('common.edit'), () => openCourseForm(id), 'accent', { id: 'edit', 'data-first': true })],
  })
}
const deleteCourse = (id) => solo('panel', async () => {
  const c = courseOf(id)
  if (!await confirmAsk(t('course.delete_title', { name: c.name }), t('course.delete_body', { n: c.items }), t('course.delete'), true)) return
  await call('course.delete', { id })
  shutPanel()
  await load()
  say(t('course.deleted'))
})

/** `at`: the time to begin with. `first`: the box to begin in. */
function openCourseForm(id = null, at = null, first = 'course-name') {
  const c = id ? courseOf(id) : { name: '', teacher: '', credits: null, color: null, grading: '', memo: '', times: [at ?? { day: 1, start: '09:00', end: '10:00', room: '' }] }
  if (!c) return
  let keys = 0
  const keyed = (x) => ({ ...x, k: ++keys })
  openPanel({
    title: () => t(id ? 'course.edit' : 'course.new'),
    wide: true,
    folded: ['credits', 'color', 'grading', 'memo'],
    more: first === 'course-memo',
    state: { name: c.name, teacher: c.teacher, credits: c.credits == null ? '' : String(c.credits), color: c.color, grading: c.grading, memo: c.memo, times: c.times.map(keyed) },
    body: () => {
      const s = P.state, bad = P.bad, mark = (box) => (box === first ? { 'data-first': true } : {})
      return [
        h('div', { class: 'fields' },
          field(t('course.name'), area(s.name, (v) => typed('name', v), { id: 'course-name', maxlength: 80, ...mark('course-name') }), { bad: bad.name }),
          field(t('course.teacher'), area(s.teacher, (v) => typed('teacher', v), { id: 'course-teacher', maxlength: 60 }), { bad: bad.teacher }),
          h('div', { class: 'times' }, h('span', { class: 'name' }, t('course.times')), bad.times && h('span', { class: 'bad', role: 'alert' }, words(bad.times)),
            !s.times.length && h('p', { class: 'empty' }, t('course.no_times')), s.times.map((x, n) => timeRow(x, n, id)),
            h('div', {}, link([svg('plus', 14), t('course.add_time')], () => {
              const last = s.times.at(-1)
              setTimes([...s.times, keyed(last ? { ...last, day: last.day % 7 + 1 } : { day: 1, start: '09:00', end: '10:00', room: '' })], s.times.length)
            }, { id: 'time-add' }))),
          h('div', {}, moreBtn('course-more')),
          P.more && h('div', { class: 'fold' },
            field(t('course.credits'), input('text', s.credits, (v) => typed('credits', v), { id: 'course-credits', inputmode: 'decimal', maxlength: 5 }), { bad: bad.credits }),
            h('fieldset', { class: 'colors' }, h('legend', { class: 'name' }, t('course.color')), COLORS.map((v) => h('label', { 'data-color': v, class: s.color === v ? 'on' : '' }, h('input', { type: 'radio', name: 'color', value: v, checked: s.color === v, onchange: () => typed('color', v, true) }), h('i', { class: 'dot' }), t('color.' + v)))),
            field(t('course.grading'), area(s.grading, (v) => typed('grading', v), { id: 'course-grading', maxlength: 300, lines: true }), { bad: bad.grading }),
            field(t('course.memo'), area(s.memo, (v) => typed('memo', v), { id: 'course-memo', maxlength: 2000, lines: true, ...mark('course-memo') }), { bad: bad.memo }))),
        preview(id),
      ]
    },
    foot: () => [h('span', { class: 'gap' }), saveBtn()],
    submit: async () => {
      const { times, credits, color, ...rest } = P.state
      if (number(credits) === undefined) return showWrong([{ field: 'credits', key: 'bad.credits' }])
      const args = { ...rest, credits: number(credits), ...(color && { color }), times: times.map(({ day, start, end, room }) => ({ day, start: start || null, end: end || null, room })) }
      const r = id ? await call('course.update', { id, ...args }) : await call('course.create', args)
      if (r.wrong) return showWrong(r.wrong)
      shutPanel()
      await load()
      say(t(id ? 'common.saved' : 'course.added'))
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
  return h('fieldset', { class: 'time-row' + (wrong ? ' wrong' : ''), 'data-k': 'time' + x.k }, h('legend', { class: 'sr' }, t('course.time_n', { n: n + 1 })),
    field(t('course.day'), select(x.day, DAYS.map((d) => [d, dayName(d)]), (v) => set('day')(Number(v)))),
    field(t('course.start'), when('time', x.start, { typed: set('start') })), field(t('course.end'), when('time', x.end, { typed: set('end') })),
    icoBtn('trash', t('course.remove_time', { n: n + 1 }), () => { setTimes(P.state.times.filter((y) => y.k !== x.k), 0); byId('time-add').focus() }),
    field(t('course.room'), area(x.room, (v) => { P.state.times[n].room = v }, { maxlength: 40 }), { cls: 'room' }),
    wrong && h('p', { class: 'conflict', role: 'alert' }, svg('warn', 14), words(wrong)))
}

// ---------- while it is typed ----------
const whole = (x) => x.start && x.end && x.start < x.end
/** For each typed time, where it meets what is there: the only sum the screen does itself. */
function clashes(id) {
  const mine = P.state.times
  const others = S.courses.filter((c) => c.id !== id).flatMap((c) => c.times.map((x) => ({ ...x, name: c.name })))
  return mine.map((x, n) => {
    if (!whole(x)) return { at: [] }
    const hits = [...others, ...mine.filter((_, m) => m !== n).map((y) => ({ ...y, name: P.state.name || t('draft.unnamed') }))].filter((y) => whole(y) && y.day === x.day && meets(x, y))
    return { at: hits.map((y) => ({ day: x.day, start: x.start > y.start ? x.start : y.start, end: x.end < y.end ? x.end : y.end })), wrong: hits[0] && { key: 'bad.overlap', vars: { name: hits[0].name, day: hits[0].day, start: hits[0].start, end: hits[0].end } } }
  })
}
function preview(id) {
  const mine = P.state.times.filter(whole), dark = clashes(id).flatMap((c) => c.at)
  const all = [...S.courses.filter((c) => c.id !== id).flatMap((c) => c.times), ...mine]
  const from = Math.min(9, ...all.map((x) => Math.floor(mins(x.start) / 60))), to = Math.max(18, ...all.map((x) => Math.ceil(mins(x.end) / 60)))
  const days = DAYS.filter((d) => d < 6 || all.some((x) => x.day === d)).map((day) => ({ day }))
  return h('div', { class: 'look', 'aria-hidden': 'true' }, h('span', { class: 'name' }, t('course.preview')),
    h('div', { class: 'board mini', id: 'look', style: `--days:${days.length};--hours:${to - from}` }, h('div', { class: 'corner' }), days.map((d) => h('div', { class: 'day' }, dayName(d.day))),
      board(days, from, to, ({ day }) => [
        S.courses.filter((c) => c.id !== id).flatMap((c) => c.times.filter((x) => x.day === day).map((x) => h('div', { class: 'class', ...tint(c), style: place(x.start, x.end, from) }, h('b', {}, c.name)))),
        P.state.times.map((x, n) => whole(x) && x.day === day && h('div', { class: 'mine', 'data-n': n, style: place(x.start, x.end, from) })),
        dark.filter((x) => x.day === day).map((x) => h('div', { class: 'clash', style: place(x.start, x.end, from) })),
      ])))
}
function showTime(n) {
  const box = byId('look'), cell = box?.querySelector(`[data-n="${n}"]`)
  if (!cell) return
  const b = box.getBoundingClientRect(), r = cell.getBoundingClientRect()
  if (r.top < b.top + 24 || r.bottom > b.bottom) box.scrollTop += r.top - b.top - 48
}

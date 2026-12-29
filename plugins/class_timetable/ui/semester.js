// The semester: its panel, the short form over the text box, and the very first screen.
const semesterState = (s) => ({ name: s.name || t('semester.new_name'), start: s.start, end: s.end, period_start: s.period_start, period_minutes: String(s.period_minutes), study_from: s.study_from, study_to: s.study_to })
/** `set(name, value)`; the first three are enough to read a text. */
const semesterFields = (s, bad, set) => [
  field(t('semester.name'), area(s.name, (v) => set('name', v), { id: 'semester-name', maxlength: 40, 'data-first': true }), { bad: bad.name }),
  h('div', { class: 'two' },
    field(t('semester.start'), when('date', s.start, { typed: (v) => set('start', v), id: 'semester-start' }), { bad: bad.start, hint: t('semester.start_why') }),
    field(t('semester.end'), when('date', s.end, { typed: (v) => set('end', v), id: 'semester-end' }), { bad: bad.end })),
]
function openSemester(id) {
  const from = id ? S.semester : S.new_semester
  openPanel({
    title: () => t(id ? 'semester.edit' : 'semester.new'),
    state: semesterState(from),
    body: () => {
      const s = P.state, bad = P.bad
      return [
        semesterFields(s, bad, typed),
        h('div', { class: 'two' },
          field(t('semester.period_start'), when('time', s.period_start, { typed: (v) => typed('period_start', v), id: 'period-start' }), { bad: bad.period_start }),
          field(t('semester.period_minutes'), input('text', s.period_minutes, (v) => typed('period_minutes', v), { id: 'period-minutes', inputmode: 'numeric', maxlength: 3 }), { bad: bad.period_minutes, hint: t('semester.period_why') })),
        h('div', { class: 'two' },
          field(t('semester.study_from'), when('time', s.study_from, { typed: (v) => typed('study_from', v), id: 'study-from' }), { bad: bad.study_from }),
          field(t('semester.study_to'), when('time', s.study_to, { typed: (v) => typed('study_to', v), id: 'study-to' }), { bad: bad.study_to })),
        h('p', { class: 'hint' }, t('semester.study_why')),
      ]
    },
    foot: () => [id && btn(t('semester.delete'), () => deleteSemester(from), 'danger', { id: 'delete' }), h('span', { class: 'gap' }), saveBtn(id ? undefined : t('semester.create'))],
    submit: async () => {
      const args = semesterArgs(P.state)
      if (args.period_minutes == null) return showWrong([{ field: 'period_minutes', key: 'bad.period' }])
      const r = id ? await call('semester.update', { id, ...args }) : await call('semester.create', args)
      if (r.wrong) return showWrong(r.wrong)
      shutPanel()
      if (!id) U.week = null
      await load()
      say(t(id ? 'common.saved' : 'semester.created'))
    },
  })
}
const semesterArgs = (s) => ({ ...s, period_minutes: number(s.period_minutes) })
const deleteSemester = ({ id }) => solo('panel', async () => {
  const s = S.semesters.find((x) => x.id === id)
  if (!s) throw new Error('error.gone')
  if (!await confirmAsk(t('semester.delete_title', { name: s.name }), t('semester.delete_body', { courses: s.courses, items: s.items, drafts: s.drafts }), t('semester.delete'), true)) return
  await call('semester.delete', { id })
  shutPanel()
  U.week = null
  await load()
  say(t('semester.deleted'))
})
const selectSemester = (id) => solo('semester', async () => {
  try { await call('semester.select', { id }) } catch (e) { byId('semester').value = S.semester.id; throw e }
  U.week = null
  U.course = ''
  await load()
})

// ---------- the example ----------
const loadSample = () => solo('sample', async () => {
  await call('sample.load')
  U.week = null
  U.touched = false
  await load()
})
const clearSample = () => solo('sample', async () => {
  const { courses, items } = S.semester
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body', { courses, items }), t('sample.clear'), true)) return
  await call('sample.clear')
  dropSample()
  U.week = null
  await load()
  say(t('sample.cleared'))
})
/** A picture of what the buttons lead to: the classes of the example, not real ones. */
const PICTURE = [['sea', 'blue', 1, '10:00', '12:00'], ['stats', 'green', 1, '14:00', '15:30'], ['color', 'coral', 2, '13:00', '15:00'], ['sea', 'blue', 3, '10:00', '11:00'], ['stats', 'green', 3, '14:00', '15:30'], ['color', 'coral', 4, '13:00', '14:00'], ['writing', 'amber', 5, '10:00', '12:00']]
const firstScreen = () => h('div', { class: 'welcome' }, h('h1', {}, t('first.title')), h('p', { class: 'lead' }, t('first.body')),
  h('div', { class: 'bar' }, btn(t('first.try'), loadSample, 'accent', { id: 'try-sample' }), btn(t('first.make'), () => openSemester(), '', { id: 'make-semester' })),
  h('div', { class: 'board mini', 'aria-hidden': 'true', style: '--days:5;--hours:7' }, h('div', { class: 'corner' }), [1, 2, 3, 4, 5].map((day) => h('div', { class: 'day' }, dayName(day))),
    board([1, 2, 3, 4, 5].map((day) => ({ day })), 9, 16, (d) => PICTURE.filter((x) => x[2] === d.day).map(([name, color, , start, end]) => h('div', { class: 'class', 'data-color': color, style: place(start, end, 9) }, h('b', {}, t('sample.' + name)), h('span', {}, t(`sample.${name}_room`)))))))

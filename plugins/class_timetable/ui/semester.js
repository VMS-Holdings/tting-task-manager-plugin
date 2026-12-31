// The semester: its panel, the short form over the text box, and the very first screen.
const semesterState = (s) => ({ name: s.name || t('semester.new_name'), start: s.start, end: s.end, period_start: s.period_start, period_minutes: String(s.period_minutes), study_from: s.study_from, study_to: s.study_to })
/** `set(name, value)`; the first three are enough to read a text. `at`: this form and the short one may stand on the page together. */
const semesterFields = (s, bad, set, at = 'semester') => [
  field(t('semester.name'), area(s.name, (v) => set('name', v), { id: at + '-name', maxlength: 40, 'data-first': true }), { bad: bad.name }),
  el('div', { class: 'two' },
    field(t('semester.start'), when('date', s.start, { typed: (v) => set('start', v), id: at + '-start' }), { bad: bad.start, hint: t('semester.start_why') }),
    field(t('semester.end'), when('date', s.end, { typed: (v) => set('end', v), id: at + '-end' }), { bad: bad.end })),
]
function openSemester(id) {
  const from = id ? S.semester : S.new_semester
  openPanel({
    title: () => t(id ? 'semester.edit' : 'semester.new'),
    state: semesterState(from),
    free: true,
    form: { of: 'semester', id, find: (s) => s.semesters.find((x) => x.id === id), stateOf: semesterState, argsOf: semesterArgs },
    body: () => {
      const s = P.state, bad = P.bad
      return [
        semesterFields(s, bad, typed),
        el('div', { class: 'two' },
          field(t('semester.period_start'), when('time', s.period_start, { typed: (v) => typed('period_start', v), id: 'period-start' }), { bad: bad.period_start }),
          field(t('semester.period_minutes'), input('text', s.period_minutes, (v) => typed('period_minutes', v), { id: 'period-minutes', inputmode: 'numeric', maxlength: 3 }), { bad: bad.period_minutes, hint: t('semester.period_why') })),
        el('div', { class: 'two' },
          field(t('semester.study_from'), when('time', s.study_from, { typed: (v) => typed('study_from', v), id: 'study-from' }), { bad: bad.study_from }),
          field(t('semester.study_to'), when('time', s.study_to, { typed: (v) => typed('study_to', v), id: 'study-to' }), { bad: bad.study_to })),
        el('p', { class: 'hint' }, t('semester.study_why')),
      ]
    },
    foot: () => [id && deleteBtn(t('semester.delete'), () => deleteSemester(from)), el('span', { class: 'gap' }), saveBtn(id ? undefined : t('semester.create'))],
    submit: async () => {
      if (semesterArgs(P.state).period_minutes == null) return showWrong([{ field: 'period_minutes', key: 'bad.period' }])
      const fresh = !id || P.gone, r = await sendForm({ create: 'semester.create', update: 'semester.update' })
      if (!r) return
      shutPanel()
      if (fresh) goSemester(r.id)
      await load()
      say(t(fresh ? 'semester.created' : 'common.saved'))
    },
  })
}
const semesterArgs = (s) => ({ ...s, period_minutes: number(s.period_minutes) })
const deleteSemester = ({ id }) => mine('panel', async () => {
  const s = S.semesters.find((x) => x.id === id)
  if (!s) throw new Error('error.gone')
  if (!await confirmAsk(t('semester.delete_title', { name: s.name }), t('semester.delete_body', { courses: s.courses, items: s.items, drafts: s.drafts }), t('semester.delete'), true)) return
  await call('semester.delete', { id })
  shutPanel()
  goSemester()
  await load()
  say(t('semester.deleted'))
})
const selectSemester = (id) => mine('semester', async () => {
  try { await call('semester.select', { id }) } catch (e) { if (byId('semester')) byId('semester').value = S.semester.id; throw e }
  goSemester(id)
  await load()
})
/** The semester that was looked at is gone. Another one is not put in its place without a word: the person says which. */
const chooseScreen = () => el('div', { class: 'welcome', 'data-k': 'choose' }, el('h1', {}, t('semester.choose')),
  el('div', { class: 'bar' }, S.semesters.map((s) => btn(brief(s.name), () => selectSemester(s.id), '', { 'data-k': 's' + s.id, 'data-semester': s.id })), btn([svg('plus', 14), t('semester.new')], () => openSemester(), 'quiet', { id: 'semester-add' })))

// ---------- the example ----------
const loadSample = () => mine('sample', async () => {
  await call('sample.load')
  goSemester()
  U.touched = false
  await load()
})
const clearSample = () => mine('sample', async () => {
  const { courses, items } = S.semester
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body', { courses, items }), t('sample.clear'), true)) return
  await call('sample.clear')
  goSemester()
  await load()
  say(t('sample.cleared'))
})
/** A picture of what the buttons lead to: the classes of the example, not real ones. */
const PICTURE = [['sea', 'blue', 1, '10:00', '12:00'], ['stats', 'green', 1, '14:00', '15:30'], ['color', 'coral', 2, '13:00', '15:00'], ['sea', 'blue', 3, '10:00', '11:00'], ['stats', 'green', 3, '14:00', '15:30'], ['color', 'coral', 4, '13:00', '14:00'], ['writing', 'amber', 5, '10:00', '12:00']]
const firstScreen = () => el('div', { class: 'welcome' }, el('h1', {}, t('first.title')), el('p', { class: 'lead' }, t('first.body')),
  el('div', { class: 'bar' }, btn(t('first.try'), loadSample, 'accent', { id: 'try-sample' }), btn(t('first.make'), () => openSemester(), '', { id: 'make-semester' })),
  el('div', { class: 'board mini', 'aria-hidden': 'true', style: '--days:5;--hours:7' }, el('div', { class: 'corner' }), [1, 2, 3, 4, 5].map((day) => el('div', { class: 'day' }, dayName(day))),
    board([1, 2, 3, 4, 5].map((day) => ({ day })), 9, 16, (d) => PICTURE.filter((x) => x[2] === d.day).map(([name, color, , start, end]) => el('div', { class: 'class', 'data-color': color, style: place(start, end, 9) }, el('b', {}, t('sample.' + name)), el('span', {}, t(`sample.${name}_room`)))))))

// Meetings: the minutes and the activity report hold the same meetings, and both are written with the same fields.
const MEETING_KINDS = ['general', 'delegates', 'board', 'other']
const hasNote = (kind) => kind === 'general' || kind === 'delegates'
const meetingBy = (id) => F.meetings.find((m) => m.id === id) ?? null
const meetingTitle = (m) => `${t(`meeting.${m.kind}`)}, ${dated(m.day)}`

/** The whole row is sent each time, as it is when the turn of this change has come. */
async function putMeeting(id, change, ver, mine) {
  const m = meetingBy(id)
  if (!m) throw new Error('error.gone')
  const { ver: _, waived, outside, ...row } = m
  return store('meeting.put', (v, anew) => ({ id: F.id, row: { ...row, ...change, id: anew ? null : id, ver: v } }), { ver, mine: mine ?? '', now: (x) => [x.day && dated(x.day), x.place, x.total != null && t('ui.meeting.present_of', { n: x.present ?? 0, total: x.total })].filter(Boolean).join(' · ') })
}
/** Changes that are saved with one press, such as a mark. */
const setMeeting = (m, change) => act(`meeting ${m.id} ${JSON.stringify(change)}`, async () => { const at = latest(`meeting-${m.id}`, m.ver); const r = await putMeeting(m.id, change, at); saved(`meeting-${m.id}`, at, r?.ver) })

/** The fields of one meeting. One that exists saves as its fields are left; a new one when it is added. */
function meetingForm(m, draft = null) {
  const id = m ? `m${m.id}` : 'mnew'
  const now = m ?? draft
  const one = (key, label, extra = {}) => {
    const common = { id: `${id}-${key}`, label, value: now[key], ver: m?.ver ?? null, scope: m ? `meeting-${m.id}` : undefined, ...extra }
    const node = m ? field({ ...common, save: (v, ver) => putMeeting(m.id, { [key]: v }, ver, v == null ? '' : String(v)) }) : draftField(common, key, draft)
    return h('label', { class: `mf mf-${key}`, for: `${id}-${key}` }, h('span', { class: 'sub' }, label), node)
  }
  const mark = (key) => check(`${id}-${key}`, t(`ui.meeting.${key}`), now[key], (on) => { if (m) setMeeting(m, { [key]: on }); else draft[key] = on })
  return h('div', { class: 'meeting-form', id: `${id}-form` },
    one('day', t('ui.meeting.day'), { kind: 'date' }), one('time', t('ui.meeting.time'), { kind: 'time' }), one('place', t('ui.meeting.place'), { max: 80 }),
    one('total', t('ui.meeting.total'), { kind: 'number' }), one('present', t('ui.meeting.present'), { kind: 'number' }),
    hasNote(now.kind) ? h('label', { class: 'mf mf-note', for: `${id}-note` }, h('span', { class: 'sub' }, t('ui.meeting.note')), select({ id: `${id}-note`, value: now.note, label: t('ui.meeting.note'), options: [['', t('ui.pick')], ['regular', t('note.regular')], ['special', t('note.special')]], onchange: (v) => { if (m) setMeeting(m, { note: v }); else draft.note = v } }))
      : one('note', t('ui.meeting.note'), { max: 200 }),
    one('decided', t('ui.meeting.decided'), { area: 2, max: 1000 }),
    hasNote(now.kind) && h('div', { class: 'mf-marks' }, mark('plan_ok'), mark('closing_ok')),
    h('div', { class: 'mf-actions' },
      m ? btn([svg('trash', 15), t('ui.delete')], () => removeRow('meeting', m.id, meetingTitle(m)), 'quiet', { id: `${id}-delete` }) : null, h('span', { class: 'gap' }),
      m ? btn(t('ui.fold'), () => { U.meeting = null; redraw() }, '', { id: `${id}-fold` }) : [btn(t('ui.cancel'), () => { U.meeting = null; redraw() }, 'quiet'), btn(t('ui.add'), addMeeting, 'fill', { id: 'meeting-add' })]))
}
/** A field of a row that is not saved yet keeps what is typed in `draft`. */
function draftField({ id, label, value, kind = 'text', max = 200, area = 0 }, key, draft) {
  const number = kind === 'number'
  const why = h('span', { class: 'bad', id: `${id}-why`, role: 'alert' })
  const props = { id, class: `field ${number ? 'num right' : ''}`, 'aria-label': label, maxlength: number ? 24 : max, oninput: (e) => { why.textContent = ''; if (!number) { draft[key] = e.target.value; return } const r = readNumber(e.target.value); draft[key] = r.n ?? null; draft[`${key}_text`] = e.target.value; if (r.error) why.textContent = r.error } }
  const el = area ? h('textarea', { ...props, rows: area }) : h('input', { ...props, type: number ? 'text' : kind, autocomplete: 'off' })
  el.value = number ? draft[`${key}_text`] ?? (value == null ? '' : comma(value)) : value ?? ''
  return h('span', { class: 'fieldbox' }, el, why)
}
const newMeeting = (side, kind, from = {}) => ({ side, kind, day: '', time: '', place: '', total: null, present: null, decided: '', note: '', plan_ok: false, closing_ok: false, doc: t('doc.typed'), spot: '', by: 'person', ...from })
function startMeeting(side, kind, from) { U.meeting = { id: null, side, kind, draft: newMeeting(side, kind, from) }; redraw(); byId('mnew-day')?.focus() }
async function addMeeting() {
  const { draft } = U.meeting
  await act('meeting.add', async () => {
    const row = Object.fromEntries(Object.entries(draft).filter(([k]) => !k.endsWith('_text')))
    await call('meeting.put', { id: F.id, row })
    U.meeting = null
    U.kinds[draft.kind] = true
  })
}
/** Removes a row of any kind at once: it can be taken back. */
const removeRow = (what, row, name) => act(`${what}.delete ${row}`, async () => {
  const id = F.id
  const { removed } = await call(`${what}.delete`, { id, row })
  if (U.meeting?.id === row) U.meeting = null
  sayUndo(t('ui.deleted', { what: name }), id, removed)
})
const isOpen = (m) => m && U.meeting?.id === m.id
const peopleOf = (m) => (m.total == null && m.present == null ? '' : t('ui.meeting.present_of', { n: m.present ?? 0, total: m.total ?? 0 }))

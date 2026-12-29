// The panels about time: one entry, when the clock was started, and when it should have stopped.

/** `from`: an entry to correct. Without it a new one begins with the hours the server proposes. */
async function openEntry(from) {
  const id = from?.id
  let first
  try {
    first = id ? { date: from.date, from: from.from, to: from.to, next_day: from.next_day, secs: from.secs, length: dur(from.secs), overlaps: [] } : await call('entry.defaults')
    if (id) { const r = await call('entry.check', { id, date: first.date, from: first.from, to: first.to, length: first.length, secs: first.secs, changed: null }); first = { ...first, length: r.length || first.length, overlaps: r.overlaps } }
  } catch (e) { return sayError(e) }

  let secs = first.secs, dirty = null, checking = Promise.resolve(true)
  const edited = (name) => ({ oninput: () => { dirty = name }, onchange: () => check(name) })
  const box = {
    date: h('input', { type: 'date', id: 'entry-date', max: S.today, value: first.date, ...edited('date') }),
    from: timeBox({ id: 'entry-from', value: first.from, ...edited('from') }),
    to: timeBox({ id: 'entry-to', value: first.to, ...edited('to') }),
    length: h('input', { type: 'text', id: 'entry-length', autocomplete: 'off', title: t('dur.examples'), value: first.length, ...edited('length') }),
  }
  const memo = h('input', { type: 'text', id: 'entry-memo', maxlength: 200, autocomplete: 'off', value: from?.memo ?? '' })
  const subject = picker({ id: 'entry-subject', label: t('entry.subject'), onpick: () => {} })
  subject.set(id ? { id: from.subject_id, name: from.name, color: from.color } : null)
  const next = h('span', { class: 'hint' }, t('common.next_day'))
  const over = h('div', { class: 'overlaps', role: 'status' })
  const fields = {
    date: field(t('entry.date'), box.date), from: field(t('entry.from'), box.from), to: field(t('entry.to'), box.to, { more: next }), length: field(t('entry.length'), box.length),
  }
  const show = (r) => {
    next.hidden = !r.next_day
    over.replaceChildren(...(r.overlaps ?? []).map((o) => h('p', { class: 'warn' }, t('entry.overlaps', { name: nameOf(o), from: o.from, to: o.to, time: dur(o.secs) }))))
  }
  /** One at a time: each answer is where the next question starts. */
  function check(changed) {
    dirty = null
    return checking = checking.catch(() => {}).then(async () => {
      for (const k of ['from', 'to']) if (k === changed) box[k].value = tidyTime(box[k].value)
      const said = Object.fromEntries(Object.entries(box).map(([k, el]) => [k, el.value]))
      const r = await call('entry.check', { id, ...said, secs, changed })
      for (const [k, el] of Object.entries(box)) if (el.value === said[k] && r[k] !== said[k]) el.value = r[k]
      secs = r.secs
      show(r)
      showWrong(fields, r.wrong, false)
      return !r.wrong?.length
    }).catch((e) => { sayError(e); return false })
  }
  const now = () => JSON.stringify([...Object.values(box).map((el) => el.value), subject.value.id, memo.value])
  const save = once(async () => {
    if (dirty) check(dirty)
    if (!await checking) return byId('panel').querySelector('[aria-invalid]')?.focus()
    const r = await call('entry.save', { id, date: box.date.value, from: box.from.value, secs, subject_id: subject.value.id, memo: clean(memo.value) })
    if (r.wrong) return showWrong(fields, r.wrong)
    shutPanel()
    say(r.overlap ? t('entry.saved_overlap', { time: dur(r.entry.secs), overlap: dur(r.overlap) }) : t('entry.saved', { time: dur(r.entry.secs) }))
    await load()
  })
  show(first)
  openPanel({
    title: t(id ? 'entry.edit' : 'entry.new'), submit: save, first: id ? null : box.from,
    body: [fields.date.el, h('div', { class: 'three' }, fields.from.el, fields.to.el, fields.length.el), over, field(t('entry.subject'), subject.el, { tag: 'div' }).el, field(t('entry.memo'), memo).el],
    foot: [id && btn(t('common.delete'), single(() => { shutPanel(); removeEntry(id) }), 'danger', { id: 'delete' }), id && btn([svg('play', 13), t('list.continue')], single(() => { shutPanel(); goOn(id) }), '', { id: 'continue' }), h('span', { class: 'gap' }), saveBtn()],
    dirty: () => now() !== was,
  })
  const was = now()
}

/** A day and an hour. `send` gives `{ wrong }` when they cannot be used. */
function openMoment({ title, lead, day, time, labels, saveText, send }) {
  const date = h('input', { type: 'date', id: 'moment-date', value: day, max: S.today }), at = timeBox({ id: 'moment-time', value: time })
  const fields = { date: field(labels[0], date), time: field(labels[1], at) }
  openPanel({
    title, first: at, dirty: () => date.value !== day || at.value !== time, foot: [h('span', { class: 'gap' }), saveBtn(saveText)],
    body: [lead && h('p', { class: 'lead' }, lead), h('div', { class: 'two' }, fields.date.el, fields.time.el)],
    submit: once(async () => {
      at.value = tidyTime(at.value)
      const r = await send({ date: date.value, time: at.value })
      if (r?.wrong) showWrong(fields, r.wrong)
    }),
  })
}
function openStart() {
  const r = S.running
  if (!r) return
  openMoment({
    title: t('timer.edit_start'), day: r.date, time: r.from, labels: [t('timer.start_date'), t('timer.start_time')],
    send: async (moment) => {
      const said = await call('timer.update', { ...moment, id: r.id })
      if (said.wrong) return said
      shutPanel()
      await load()
    },
  })
}
/** Asks when the clock should have stopped, then goes on with `then`: what the person was about to start. */
async function openEnd(then) {
  const r = S.running
  if (!r) return
  let hour
  try { hour = await call('entry.check', { date: r.date, from: r.from, to: '', length: '60', secs: 3600, changed: 'length' }) } catch (e) { return sayError(e) }
  openMoment({
    title: t('timer.end_title'), lead: overDay() && t('timer.end_body'), day: hour.next_day ? shiftDay(r.date, 1) : r.date, time: hour.to, labels: [t('timer.end_date'), t('timer.end_time')], saveText: t('timer.end_save'),
    send: async (moment) => {
      const said = await call('timer.stop', { ...moment, id: r.id })
      if (said.wrong) return said
      shutPanel()
      sayStopped(said.entry)
      await load()
      then?.()
    },
  })
}

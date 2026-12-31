// The card at the side: its values, questions and events. Each value saves itself where it stands.
/** { id, card, keep: the keeper of the values, form: an open form } or, for a new one, { card } without an id. */
let K = null

async function openCard(id, back = null, focus = null) {
  let r
  try { r = await call('card.get', { id }) } catch (e) { return sayError(e) }
  if (r.gone) { say(t('clash.gone'), { error: true }); return load() }
  const mine = { id, card: r.card, form: null, source: false }
  const ok = await openSheet({ id: 'card', title: r.card.company, bare: true, body: null, back: back && `[data-k="${back}"]`, leave: leaveCard, sync: syncCard,
    tools: [btn([svg('copy', 15), t('panel.copy_all')], () => copyAll(id), 'small quiet', { id: 'copy-all' }), btn([svg('trash', 15), t('common.delete')], () => trashCard(mine), 'small quiet', { id: 'trash-card' })] })
  if (!ok) return
  K = mine
  buildCard(focus)
  marked()
}
async function leaveCard() {
  const k = K
  if (!k) return true
  await k.keep.flush()
  const lost = k.keep.dirty().length || k.form?.written()
  if (lost && !await confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true)) return false
  K = null
  return true
}
const cardDeadline = (c) => ({ kind: c.deadline_kind, date: c.deadline_date, time: c.deadline_time })
const fieldRow = (name, control, note = null) => h('div', { class: 'prop' }, h('span', { class: 'name' }, t('field.' + name)), h('div', { class: 'control' }, control, note))

function buildCard(focus) {
  const k = K, c = k.card
  const keep = k.keep = keeper({ id: k.id, method: 'card.update', values: c, pick: (r) => r.card, ongone: (gone) => cardGone(k, gone) })
  const live = (name, box, from) => { const f = keep.field(name, box, from); return [box.el, f.note] }
  const deadline = deadlineBox(cardDeadline(c), { id: 'card-deadline' })
  const stage = h('span', { id: 'card-stage' })
  into(byId('card'), h('div', { id: 'card-note' }),
    live('company', textBox(c.company, { label: t('field.company'), max: 60, class: 'title', id: 'card-company', needed: 'panel.company_needed' }), (x) => x.company),
    live('role', textBox(c.role, { label: t('field.role'), max: 60, class: 'subtitle', placeholder: t('field.role') }), (x) => x.role ?? ''),
    h('div', { class: 'props' },
      fieldRow('stage', stage),
      fieldRow('deadline', ...live('deadline', deadline, cardDeadline)),
      fieldRow('employment', ...live('employment', pickBox(c.employment, options('employment', EMPLOYMENTS, 'employment.none'), { label: t('field.employment') }), (x) => x.employment ?? null)),
      fieldRow('created', h('span', { class: 'num' }, dayText(c.created_on)))),
    h('section', {}, h('div', { id: 'card-questions' }), h('div', { id: 'question-form' })),
    h('section', {}, h('div', { id: 'card-events' }), h('div', { id: 'event-form' })),
    h('section', {}, h('h3', {}, t('field.memo')), live('memo', textBox(c.memo, { label: t('field.memo'), max: 5000, area: true, class: 'grows', placeholder: t('panel.memo_placeholder') }), (x) => x.memo)),
    h('section', {}, h('h3', {}, t('field.wants')), live('wants', wantsBox(c.wants), (x) => x.wants)),
    h('div', { id: 'card-source' }))
  growAll(byId('card'))
  drawCard()
  if (focus === 'deadline') deadline.el.querySelector('select').focus()
}
function drawCard() {
  const { card: c, form } = K
  if (c.trashed && !K.keep.gone) cardGone(K, 'trash')
  if (!c.trashed && K.keep.gone === 'trash') { K.keep.gone = null; put('card-note'); K.keep.flush() }
  paint('card-stage', c.stage, () => stageBtn(c))
  if (form?.kind !== 'question') put('question-form')
  if (form?.kind !== 'event') put('event-form')
  paint('card-questions', [c.questions, form?.kind === 'question'], () => [
    h('header', {}, h('h3', {}, t('field.questions')), c.progress && h('span', { class: 'hint num' }, `${c.progress.done}/${c.progress.total}`), h('span', { class: 'gap' }), c.questions.length > 0 && btn([svg('pencil', 14), t('panel.write')], () => writeCard(), 'small accent', { id: 'write-card' })),
    c.questions.length ? h('div', { class: 'rows' }, c.questions.map((q) => h('button', { type: 'button', class: 'row', 'data-id': 'q' + q.id, 'data-k': 'q' + q.id, onclick: () => writeCard(q.id) }, h('span', { class: 'n num' }, comma(q.n)),
      h('span', { class: 'what' }, h('span', { class: 'cut' }, q.text), h('span', { class: 'line' }, statusMark(q.status), h('span', { class: 'hint num' }, countText(q.count, q) + (q.limit ? spacesText(q) : ''))))))) : !form && h('p', { class: 'hint' }, t('panel.no_questions')),
    form?.kind !== 'question' && h('div', { class: 'acts' }, addButtons(addQuestion))])
  paint('card-events', [c.events, form?.kind === 'event' && form.id], () => [
    h('header', {}, h('h3', {}, t('field.events'))),
    c.events.length ? h('div', { class: 'rows' }, c.events.map((x) => h('button', { type: 'button', class: 'row' + (x.past ? ' past' : ''), hidden: form?.id === x.id, 'data-id': 'e' + x.id, 'data-k': 'e' + x.id, onclick: () => editEvent(x) }, svg('calendar', 15),
      h('span', { class: 'what' }, h('span', { class: 'line' }, h('b', {}, x.title), dueMark(x.past ? { ...x.due, hot: false } : x.due, true)), h('span', { class: 'hint' }, [t('kind.' + x.kind), whenText(x.date, x.time), x.note].filter(Boolean).join(' · ')))))) : h('p', { class: 'hint' }, t('panel.no_events')),
    form?.kind !== 'event' && h('div', { class: 'acts' }, btn([svg('plus', 14), t('panel.add_event')], () => editEvent(null), 'small', { id: 'add-event' }))])
  paint('card-source', [c.source, K.source], () => c.source && h('section', {}, btn([t(K.source ? 'panel.hide_source' : 'panel.show_source'), svg('chevron', 14)], () => { K.source = !K.source; drawCard() }, 'small quiet show', { id: 'show-source', 'aria-expanded': String(K.source) }), K.source && h('div', { class: 'words' }, c.source)))
}
/** What a new reading of the board brings to the open card. */
async function syncCard() {
  const k = K
  if (!k?.id) return
  const r = await call('card.get', { id: k.id })
  if (K !== k) return
  if (r.gone) return k.keep.gone ? null : cardGone(k, 'deleted')
  k.card = r.card
  k.keep.sync(r.card)
  drawCard()
}
/** The card went to the trash or was deleted while it was open. What was written stays in its boxes. */
function cardGone(k, gone) {
  if (K !== k) return
  k.keep.gone = gone
  const written = k.keep.dirty().length > 0 || !!k.form?.written()
  if (gone === 'deleted' && !written) { K = null; shutSheet(); say(t('clash.gone'), { error: true }); return load() }
  const copy = written && [t('clash.copy_mine'), () => toClipboard([k.keep.written(), k.form?.written() && k.form.text()].filter(Boolean).join('\n\n')), 'copy-mine']
  put('card-note', gone === 'trash'
    ? notice(t('clash.in_trash'), [[t(written ? 'clash.revive' : 'trash.restore'), () => once('revive', async () => { await call('card.restore', { ids: [k.id] }); k.keep.gone = null; put('card-note'); await k.keep.flush(); await load() }), 'revive'], copy])
    : notice(t('clash.gone'), [[t('clash.save_new'), () => once('renew', () => renewCard(k)), 'save-new'], copy]))
}
async function renewCard(k) {
  const now = Object.fromEntries(k.keep.fields.map((f) => [f.name, f.box.read() ?? f.base]))
  const { stage } = k.card, more = k.form?.written() ? k.form.give() : {}
  const questions = [...k.card.questions, ...(more.questions ?? [])], events = [...k.card.events, ...(more.events ?? [])]
  const { id } = await call('card.add', { card: { ...now, stage, questions: questions.map(({ text, limit, unit, spaces, answer }) => ({ text, limit, unit, spaces, answer })), events: events.map(({ title, kind, date, time, note }) => ({ title, kind, date, time, note })) } })
  K = null
  shutSheet()
  markFresh([id])
  await load()
  openCard(id, 'card' + id)
}

/** The keyboard goes back to the board or the writing, where the drawer was opened. */
async function writeCard(question = null) {
  const { id } = K
  if (!await closeSheet()) return
  openWrite(id, question)
}
const copyAll = (id) => once('copy', async () => {
  await Promise.all([...writers.values()].filter((w) => w.card_id === id).map((w) => saveAnswer(w, 'auto')))
  toClipboard((await call('card.copy', { id })).text)
})
const trashCard = (k) => once('trash', async () => {
  if (!await closeSheet()) return
  if (W?.id === k.id && !await show('board')) return
  await call('card.trash', { ids: [k.id] })
  await load()
  undoable(t('panel.trashed'), async () => { await call('card.restore', { ids: [k.id] }); markFresh([k.id]) })
})

function shutForm(back) {
  if (!K) return
  K.form = null
  drawCard()
  byId('panel').querySelector(back)?.focus()
}
async function addQuestion(many) {
  const k = K
  if (k.form?.written() && !await confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true)) return
  const form = questionForm(k.id, { many, cancel: () => shutForm('#add-question'), ongone: (gone) => cardGone(k, gone), done: async () => { k.form = null; await load(); byId('add-question')?.focus() } })
  k.form = { kind: 'question', ...form.mine }
  put('question-form', form)
  drawCard()
  byId('new-question').focus()
}
async function editEvent(x) {
  const k = K
  if (k.form?.written() && !await confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true)) return
  const pick = (e) => ({ title: e.title, kind: e.kind, date: e.date, time: e.time, note: e.note })
  const was = x ? pick(x) : { title: '', kind: 'interview', date: null, time: null, note: '' }
  const now = { ...was }, note = h('div', {}), back = x ? `[data-k="e${x.id}"]` : '#add-event'
  const title = h('input', { id: 'event-title', value: now.title, maxlength: 40, autocomplete: 'off', 'aria-label': t('field.event_title'), placeholder: t('field.event_title'), oninput: (e) => { now.title = e.target.value; title.removeAttribute('aria-invalid') } })
  const when = eventWhen(now, (key, v) => { now[key] = v; when.querySelector('[aria-invalid]')?.removeAttribute('aria-invalid') })
  const more = h('input', { value: now.note, maxlength: 200, autocomplete: 'off', 'aria-label': t('field.event_note'), placeholder: t('field.event_note'), oninput: (e) => { now.note = e.target.value } })
  const done = async (id = null) => { k.form = null; await load(); if (K === k) byId('panel').querySelector(id ? `[data-k="e${id}"]` : back)?.focus() }
  const add = async () => {
    const r = await call('event.add', { card_id: k.id, event: { ...now, title: now.title.trim() } })
    if (r.gone) return cardGone(k, r.gone)
    await done(r.id)
  }
  const save = x ? formSaver({
    method: 'event.update', id: x.id, was, read: () => ({ ...now }), note, done: () => done(x.id),
    names: { title: 'field.event_title', kind: 'field.event_kind', date: 'field.date', time: 'field.time', note: 'field.event_note' },
    fill: (v) => { Object.assign(now, v); title.value = now.title; more.value = now.note; for (const key of ['kind', 'date', 'time']) when.querySelector(`[data-field=${key}]`).value = now[key] ?? '' },
    renew: async (gone) => gone === 'trash'
      ? [t('clash.revive'), () => once('form', async () => { await call('card.restore', { ids: [k.id] }); await save() }), 'revive']
      : !(await call('card.get', { id: k.id })).gone && [t('clash.save_new'), () => once('form', add), 'save-new'],
  }) : add
  const submit = () => {
    if (!now.title.trim()) { title.setAttribute('aria-invalid', 'true'); title.focus(); return say(t('error.event_title'), { error: true }) }
    if (!isDay(now.date)) { const d = when.querySelector('[data-field=date]'); d.setAttribute('aria-invalid', 'true'); d.focus(); return say(t('error.date'), { error: true }) }
    return save()
  }
  const remove = () => once('form', async () => {
    const { removed } = await call('event.delete', { id: x.id })
    k.form = null
    await load()
    undoable(t('panel.event_deleted'), () => call('event.restore', { removed }))
    byId('add-event')?.focus()
  })
  const form = h('form', { class: 'adding', novalidate: true, onsubmit: (e) => { e.preventDefault(); once('form', submit) }, onkeydown: (e) => { if (e.key === 'Escape' && !e.isComposing) { e.stopPropagation(); shutForm(back) } } },
    title, when, more, note,
    h('div', { class: 'acts' }, h('button', { type: 'submit', class: 'btn accent small', id: 'save-event' }, t(x ? 'common.save' : 'common.add')), btn(t('common.cancel'), () => shutForm(back), 'small quiet'), h('span', { class: 'gap' }), x && btn(t('common.delete'), remove, 'small quiet danger', { id: 'delete-event' })))
  k.form = { kind: 'event', id: x?.id, written: () => !same(now, was), text: () => [now.title, now.note].filter(Boolean).join('\n'), give: () => ({ events: !x && now.title.trim() && isDay(now.date) ? [now] : [] }) }
  put('event-form', form)
  drawCard()
  title.focus()
}

// ---------- a new card ----------
async function newCard() {
  const boxes = {
    company: textBox('', { label: t('field.company'), max: 60, class: 'title', id: 'card-company', placeholder: t('field.company') }),
    role: textBox('', { label: t('field.role'), max: 60, class: 'subtitle', placeholder: t('field.role') }),
    stage: pickBox('writing', options('stage', STAGES), { label: t('field.stage') }),
    deadline: deadlineBox({ kind: 'unknown', date: null, time: null }),
    employment: pickBox(null, options('employment', EMPLOYMENTS, 'employment.none'), { label: t('field.employment') }),
    memo: textBox('', { label: t('field.memo'), max: 5000, area: true, class: 'grows', placeholder: t('panel.memo_placeholder') }),
    wants: wantsBox([]),
  }
  const read = () => Object.fromEntries(Object.entries(boxes).map(([k, b]) => [k, b.read()]))
  const before = read()
  const written = () => { const { stage, ...now } = read(), { stage: _, ...was } = before; return !same(now, was) }
  const back = byId('add-card') ? '#add-card' : null
  const save = () => once('new', async () => {
    const card = read(), field = boxes.company.el
    if (!card.company.trim()) { field.setAttribute('aria-invalid', 'true'); field.focus(); return say(t('panel.company_needed'), { error: true }) }
    const { id } = await call('card.add', { card: { ...card, company: card.company.trim(), deadline: card.deadline ?? { kind: 'unknown', date: null, time: null }, questions: [], events: [] } })
    shutSheet()
    markFresh([id])
    U.stage = columnOf(card.stage)
    await load()
    await openCard(id, 'card' + id)
    byId('add-question')?.focus()
  })
  await openSheet({ id: 'new-card', title: t('panel.new'), back, first: boxes.company.el,
    leave: async () => !written() || confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true),
    body: [boxes.company.el, boxes.role.el, h('div', { class: 'props' }, ['stage', 'deadline', 'employment'].map((k) => fieldRow(k, boxes[k].el))), ['memo', 'wants'].map((k) => h('section', {}, h('h3', {}, t('field.' + k)), boxes[k].el))],
    foot: [h('span', { class: 'gap' }), btn(t('common.save'), save, 'accent', { id: 'save-card' })] })
  boxes.company.el.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) save() })
}

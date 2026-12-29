// The third tab: the text to read, what was found in it, and the texts that were read before.
const LIMIT = 20000, FILE_LIMIT = 5 * 1024 * 1024
const lengthOf = (s) => { let n = 0; for (const _ of s) n++; return n }

// ---------- the text ----------
const box = byId('text')
box.oninput = () => { U.touched = true; if (!box.value) U.cut = false; drawComposer() }
box.onkeydown = (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !composing(e)) readText() }
/** The example text comes once, and never over what the person did. */
function fillSample() {
  if (!S.sample_text || box.value || U.touched) return
  box.value = U.sample = S.sample_text
  U.touched = true
}
function dropSample() {
  if (box.value === U.sample) {
    box.value = ''
    U.touched = U.cut = false
  }
  U.sample = null
}
function drawComposer() {
  const n = lengthOf(box.value), over = n > LIMIT, reading = S?.drafts.some((d) => d.state === 'reading')
  box.rows = !box.value && (S?.drafts.length || U.applied) ? 2 : 9
  box.placeholder = t('read.placeholder')
  box.setAttribute('aria-label', t('read.label'))
  over ? box.setAttribute('aria-invalid', 'true') : box.removeAttribute('aria-invalid')
  paint('composer-bar',
    U.cut && h('p', { class: 'hint' }, t('draft.cut')),
    h('div', { class: 'bar' },
      h('span', { class: 'btn filepick' + (U.file ? ' busy' : '') }, U.file ? spin() : svg('file', 14), t(U.file ? 'read.file_reading' : 'read.file'), h('input', { type: 'file', id: 'file-pick', accept: '.txt,.pdf,text/plain,application/pdf', 'aria-label': t('read.file'), disabled: U.file, onchange: pickFile })),
      h('span', { class: 'hint' }, t('read.file_kinds')), h('span', { class: 'gap' }),
      h('span', { class: 'num ' + (over ? 'bad' : 'hint'), role: over && 'alert' }, t('read.count', { n })),
      btn(t('read.go'), readText, 'accent', { id: 'read', disabled: over || !box.value.trim() || reading || U.file })),
    h('p', { class: 'hint' }, t('read.sent_to_ai')))
}
const pickFile = (e) => {
  const file = e.target.files[0]
  e.target.value = ''
  if (file) solo('file', async () => {
    if (!/\.(txt|pdf)$/i.test(file.name)) throw new Error('error.file_kind')
    if (file.size > FILE_LIMIT) throw new Error('error.file_big')
    U.file = true
    drawComposer()
    try {
      const url = await new Promise((done, fail) => { const r = new FileReader(); r.onload = () => done(r.result); r.onerror = () => fail(new Error('error.file_broken')); r.readAsDataURL(file) })
      const { text, cut } = await call('file.text', { name: file.name, data: url.slice(url.indexOf(',') + 1) })
      if (box.value.trim() && box.value !== U.sample && !await confirmAsk(t('read.swap_title'), t('read.swap_body'), t('read.swap'))) return
      box.value = text
      U.cut = cut
      U.touched = true
    } finally {
      U.file = false
      drawComposer()
    }
  })
}
const readText = () => solo('read', async () => {
  const text = box.value
  if (!text.trim()) throw new Error('error.nothing')
  if (lengthOf(text) > LIMIT) throw new Error('error.too_long')
  if (!S.semester) {
    const r = await call('semester.create', semesterArgs(U.need))
    if (r.wrong) {
      U.needBad = Object.fromEntries(r.wrong.map((w) => [w.field, w]))
      drawNeed()
      return byId('need').querySelector('[aria-invalid]')?.focus()
    }
    await load()
  }
  await call('draft.read', { text, ...(U.cut && { cut: true }) })
  // The draft keeps the text from here on.
  if (box.value === text) { box.value = ''; U.cut = false }
  U.applied = null
  await load()
})
/** Without a semester there is nothing to count the weeks from, so it is asked for first. */
function drawNeed() {
  if (S.semester) { U.need = null; return paint('need') }
  U.need ??= semesterState(S.new_semester)
  U.needBad ??= {}
  paint('need', h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('read.need_semester'))),
    semesterFields(U.need, U.needBad, (name, value) => { U.need[name] = value; if (U.needBad[name]) { delete U.needBad[name]; drawNeed() } })))
}

// ---------- corrections on their way ----------
/** By draft: what was typed and not sent, what is being sent, and what the server found wrong. */
const E = new Map()
const edits = (id) => E.get(id) ?? E.set(id, { courses: {}, items: {}, flying: null, wrong: [], sending: null }).get(id)
/** The draft with what was typed laid over it, so a late answer hides nothing. */
function seen(d) {
  const e = E.get(d.id)
  if (!e) return d
  const lay = (x, patch) => patch ? { ...x, ...patch, ...(patch.times && { times: patch.times.map((y, n) => ({ ...x.times[n], ...y })) }) } : x
  const over = (name) => d[name].map((x) => lay(lay(x, e.flying?.[name][x.n]), e[name][x.n]))
  return { ...d, courses: over('courses'), items: over('items') }
}
function change(id, list, n, patch) {
  const e = edits(id)
  e[list][n] = { ...e[list][n], ...patch }
  e.wrong = e.wrong.filter((w) => !(w.n === n && w.of + 's' === list))
  drawDrafts()
  flush(id).catch((err) => { if (!err.shown) sayError(err) })
}
/** One at a time, so the answers come in order. */
function flush(id) {
  const e = edits(id)
  return e.sending ??= (async () => {
    const rows = (o) => Object.entries(o).map(([n, patch]) => ({ n: Number(n), ...patch }))
    while (Object.keys(e.courses).length || Object.keys(e.items).length) {
      const sent = e.flying = { courses: e.courses, items: e.items }
      e.courses = {}
      e.items = {}
      let r, error
      try { r = await call('draft.update', { id, courses: rows(sent.courses), items: rows(sent.items) }) } catch (err) { error = err }
      e.flying = null
      if (error || r.wrong) {
        // What was typed stays, and goes again with the next change.
        for (const list of ['courses', 'items']) for (const [n, patch] of Object.entries(sent[list])) e[list][n] = { ...patch, ...e[list][n] }
        e.wrong = r?.wrong ?? []
        drawDrafts()
        throw error ?? Object.assign(new Error(r.wrong[0]?.key), { shown: true })
      }
      S.drafts = S.drafts.map((d) => (d.id === id ? r : d))
      drawDrafts()
    }
    load()
  })().finally(() => { e.sending = null })
}

// ---------- what was found ----------
const act = (id, work) => solo('draft' + id, async () => { await work(); await load() })
const applyDraft = (id) => act(id, async () => {
  try { await flush(id) } catch (e) { if (e.shown) return showDraftWrong(id); throw e }
  if (S.drafts.find((d) => d.id === id)?.blocked) return say(t('draft.conflict_why'), { error: true })
  const r = await call('draft.apply', { id })
  if (r.wrong) { edits(id).wrong = r.wrong; drawDrafts(); return showDraftWrong(id) }
  E.delete(id)
  // First what is saved: the card is only for a draft that is in it.
  await load()
  U.applied = { id, ...r }
  drawDrafts()
  byId('applied').scrollIntoView({ block: 'nearest' })
  byId('see-week').focus({ preventScroll: true })
})
const showDraftWrong = (id) => {
  const at = document.querySelector(`.draft[data-id="${id}"] [role=alert]`)
  at?.scrollIntoView({ block: 'center' })
  at?.closest('.found')?.querySelector('input:not([type=checkbox]), textarea')?.focus({ preventScroll: true })
}
const againDraft = (d) => act(d.id, async () => {
  if (d.state === 'ready' && !await confirmAsk(t('read.again_title'), t('read.again_body'), t('read.again'), true)) return
  await call('draft.again', { id: d.id })
  E.delete(d.id)
})
const dropDraft = (id) => act(id, async () => {
  await call('draft.discard', { id })
  E.delete(id)
  say(t('draft.discarded'), { act: [t('draft.restore'), () => act(id, () => call('draft.restore', { id }))] })
})
const undoDraft = (id) => act(id, async () => {
  const n = await call('draft.undo', { id, dry: true })
  const body = [t('draft.undo_body', { courses: n.courses, items: n.items }), n.kept > 0 && t('draft.undo_kept', { n: n.kept })].filter(Boolean).join(' ')
  if (!await confirmAsk(t('draft.undo_title'), body, t('draft.undo'), true)) return
  const r = await call('draft.undo', { id })
  if (U.applied?.id === id) U.applied = null
  say(r.times_kept?.length ? t('draft.undone_times', { names: r.times_kept.join(', ') }) : t('draft.undone'), { ms: 6000 })
})
const deleteDraft = (id) => act(id, async () => {
  if (!await confirmAsk(t('draft.delete_title'), t('draft.delete_body'), t('draft.delete'), true)) return
  await call('draft.delete', { id })
  if (U.applied?.id === id) U.applied = null
  say(t('draft.deleted'))
})
const showSource = (id) => solo('source', async () => {
  const { text } = await call('draft.text', { id })
  openPanel({ title: () => t('draft.source_title'), body: () => h('div', { class: 'source-text', tabindex: 0 }, text) })
})

const quote = (text) => text && h('p', { class: 'quote' }, h('span', { class: 'name' }, t('draft.quote')), text)
const checksOf = (list) => list?.length > 0 && h('p', { class: 'checks' }, h('span', { class: 'tag' }, t('draft.check')), h('span', {}, list.map(words).join(' · ')))
const wrongOf = (list) => list.map((w) => h('p', { class: 'bad', role: 'alert' }, words(w)))
const cell = (label, control, cls = '') => h('label', { class: 'cell ' + cls }, h('span', { class: 'name' }, label), control)
const commit = (send) => ({ onchange: (e) => send(e.target.value) })
/** A number goes out only when it is one. */
const commitNumber = (key, send) => ({ onchange: (e) => { const n = number(e.target.value); n === undefined ? say(t(key), { error: true }) : send(n) } })
function openBtn(key) {
  const open = U.open.has(key)
  return h('button', { class: 'icon', type: 'button', 'data-k': 'more', 'aria-expanded': String(open), 'aria-label': t('draft.details'), title: t('draft.details'), onclick: () => { open ? U.open.delete(key) : U.open.add(key); drawDrafts() } }, svg(open ? 'down' : 'right'))
}

function foundCourse(d, c) {
  const set = (patch) => change(d.id, 'courses', c.n, patch), key = `${d.id}.c${c.n}`, open = U.open.has(key)
  const wrong = edits(d.id).wrong.filter((w) => w.of === 'course' && w.n === c.n)
  const kept = c.exists != null && c.differ && c.times_do === 'keep'
  const setTime = (n, patch) => set({ times: c.times.map(({ day, start, end, room, on, quote }, m) => ({ day, start, end, room, on, quote, ...(m === n && patch) })) })
  return h('div', { class: 'found course' + (c.on ? '' : ' off'), 'data-k': 'c' + c.n },
    h('div', { class: 'coursehead' }, tick(c.on, (on) => set({ on }), { 'data-k': 'on', 'aria-label': t('draft.include', { name: c.name || t('draft.unnamed') }) }),
      cell(t('course.name'), area(c.name, null, { maxlength: 80, ...commit((name) => set({ name })) }), 'title'),
      cell(t('course.teacher'), area(c.teacher, null, { maxlength: 60, ...commit((teacher) => set({ teacher })) })),
      cell(t('course.credits'), input('text', c.credits, null, { inputmode: 'decimal', maxlength: 5, ...commitNumber('bad.credits', (credits) => set({ credits })) })), openBtn(key)),
    wrongOf(wrong.filter((w) => w.row == null)),
    c.exists != null && h('p', { class: 'hint in' }, t('draft.exists_course')), c.exists != null && c.name_in_text === false && h('p', { class: 'checks in' }, h('span', { class: 'tag' }, t('draft.check')), h('span', {}, t('draft.name_guess'))),
    c.exists != null && c.differ && h('div', { class: 'differ in', role: 'group', 'aria-label': t('draft.differ') }, h('span', { class: 'tag' }, t('draft.differ')),
      ['keep', 'replace'].map((v) => h('button', { class: 'btn small', type: 'button', 'data-k': v, 'aria-pressed': String(c.times_do === v), onclick: () => set({ times_do: v }) }, c.times_do === v && svg('check', 13), t('draft.' + v)))),
    c.times.map((x, n) => {
      const clash = c.on && x.on && !kept && x.conflict
      return h('div', { class: 'draft-time' + (x.on && !kept ? '' : ' off') + (clash ? ' clashes' : ''), 'data-k': 't' + n },
        tick(x.on, (on) => setTime(n, { on }), { 'data-k': 'on', disabled: kept, 'aria-label': t('draft.include_time', { n: n + 1 }) }),
        cell(t('course.day'), select(x.day, DAYS.map((v) => [v, dayName(v)]), (v) => setTime(n, { day: Number(v) }), { disabled: kept })),
        cell(t('course.start'), when('time', x.start, { disabled: kept, done: (v) => setTime(n, { start: v || null }) })),
        cell(t('course.end'), when('time', x.end, { disabled: kept, done: (v) => setTime(n, { end: v || null }) })),
        cell(t('course.room'), area(x.room ?? '', null, { maxlength: 40, disabled: kept, ...commit((room) => setTime(n, { room })) }), 'title'),
        h('div', { class: 'notes' }, clash && h('p', { class: 'conflict' }, svg('warn', 14), h('div', {}, h('p', {}, words({ key: 'draft.conflict', vars: x.conflict })), h('p', {}, t('draft.conflict_why')))),
          checksOf(x.checks), wrongOf(wrong.filter((w) => w.row === n)), open && quote(x.quote)))
    }),
    open && h('div', { class: 'in' }, cell(t('course.grading'), area(c.grading ?? '', null, { maxlength: 300, lines: true, ...commit((grading) => set({ grading })) }), 'full')))
}
function courseChoices(d, now) {
  const here = d.semester === S.semester?.id ? S.courses.map((c) => ['c' + c.id, brief(c.name, 28)]) : []
  const found = d.courses.filter((c) => c.exists == null).map((c) => ['d' + c.n, brief(c.name || t('draft.unnamed'), 28)])
  const all = [['', t('item.no_course')], ...found, ...here]
  // A course of another semester is known here only by the draft that names it.
  if (now && !all.some(([v]) => v === now)) all.push([now, brief(d.courses.find((c) => 'c' + c.exists === now || 'd' + c.n === now)?.name || t('draft.unnamed'), 28)])
  return all
}
function foundItem(d, i) {
  const key = `${d.id}.i${i.n}`, open = U.open.has(key), exam = i.kind === 'exam'
  const set = (patch) => change(d.id, 'items', i.n, patch)
  return h('div', { class: 'found draft-item' + (i.on ? '' : ' off'), 'data-k': 'i' + i.n, 'data-kind': i.kind },
    tick(i.on, (on) => set({ on }), { 'data-k': 'on', disabled: exam && !i.date && !i.on, 'aria-label': t('draft.include', { name: i.title || t('draft.unnamed') }) }),
    cell(t('item.kind'), select(i.kind, ['task', 'exam'].map((k) => [k, t('kind.' + k)]), (kind) => set({ kind, ...(kind === 'task' ? { end_time: null } : !i.date && { on: false }) }))),
    cell(t('item.title'), area(i.title, null, { maxlength: 120, ...commit((title) => set({ title })) }), 'title'),
    // The date was all that kept it out, so giving one puts it in.
    cell(t('item.date'), when('date', i.date, { done: (v) => set({ date: v || null, ...(!i.date && v && !i.exists && { on: true }), ...(!v && exam && { on: false }) }) })),
    cell(t(exam ? 'item.start' : 'item.due_time'), when('time', i.time, { done: (v) => set({ time: v || null }) })),
    exam ? cell(t('item.end'), when('time', i.end_time, { done: (v) => set({ end_time: v || null }) })) : h('span', { class: 'cell none' }),
    cell(t('item.weight'), input('text', i.weight, null, { inputmode: 'decimal', maxlength: 5, ...commitNumber('bad.weight', (weight) => set({ weight })) })), openBtn(key),
    h('div', { class: 'notes' }, i.exists && h('p', { class: 'checks' }, h('span', { class: 'tag' }, t('draft.exists_item'))), checksOf(i.checks), wrongOf(edits(d.id).wrong.filter((w) => w.of === 'item' && w.n === i.n))),
    open && h('div', { class: 'more', 'data-k': 'open' },
      cell(t('item.course'), select(i.course ?? '', courseChoices(d, i.course), (v) => set({ course: v || null }))),
      exam && [cell(t('item.place'), area(i.place ?? '', null, { maxlength: 40, ...commit((v) => set({ place: v })) })), cell(t('item.scope'), area(i.scope ?? '', null, { maxlength: 1000, lines: true, ...commit((v) => set({ scope: v })) }), 'full')],
      cell(t('item.memo'), area(i.memo ?? '', null, { maxlength: 2000, lines: true, ...commit((v) => set({ memo: v })) }), 'full'), quote(i.quote)))
}

const againBtn = (d, cls) => btn(t('read.again'), () => againDraft(d), 'again ' + cls)
const sourceBtn = (d) => btn(t('draft.source'), () => showSource(d.id), 'quiet source')
const discardBtn = (d) => btn(t('draft.discard'), () => dropDraft(d.id), 'quiet discard')
function draftCard(raw) {
  const d = raw.state === 'ready' ? seen(raw) : raw
  const other = d.semester !== S.semester?.id && h('p', { class: 'hint' }, t('draft.of', { name: d.semester_name }))
  const shell = (...inside) => h('section', { class: 'card draft', 'data-id': d.id, 'data-state': d.state, 'data-k': `${d.id}.${d.state}` }, inside)
  const head = h('p', { class: 'head sub' }, d.head)
  if (d.state === 'reading') return shell(h('header', {}, h('h2', { class: 'row1' }, spin(), t('read.reading')), btn(t('read.stop'), () => act(d.id, () => call('draft.stop', { id: d.id })), 'small stop')), head, other, h('p', { class: 'hint' }, t('read.wait')))
  if (d.state === 'failed') return shell(h('header', {}, h('h2', {}, t('read.failed'))), d.error && h('p', {}, errorText(d.error)), head, other, missedLines(d),
    // What is added by hand goes into the chosen semester.
    h('div', { class: 'bar' }, againBtn(d, 'accent'), !other && [btn(t('read.by_hand'), () => openCourseForm()), btn(t('course.add_item'), () => openItem())], sourceBtn(d), discardBtn(d)))
  const on = d.courses.some((c) => c.on) || d.items.some((i) => i.on)
  return shell(h('header', {}, h('h2', {}, t('draft.title', { courses: d.courses.length, items: d.items.length })), sourceBtn(d)), other,
    d.cut && h('p', { class: 'hint' }, t('draft.cut')), d.dropped > 0 && h('p', { class: 'hint' }, t('draft.dropped', { n: d.dropped })), d.left_out > 0 && h('p', { class: 'hint' }, t('draft.left_out', { n: d.left_out })), missedLines(d),
    d.courses.map((c) => foundCourse(d, c)),
    d.items.length > 0 && h('div', { class: 'founds' },
      h('div', { class: 'heads', 'aria-hidden': 'true' }, h('span', {}), ['item.kind', 'item.title', 'item.date', 'item.start', 'item.end', 'item.weight'].map((k) => h('span', {}, t(k)))),
      d.items.map((i) => foundItem(d, i))),
    d.blocked && h('p', { class: 'conflict' }, svg('warn', 14), h('span', {}, t('draft.conflict_why'))),
    h('div', { class: 'bar' }, againBtn(d, 'quiet'), h('span', { class: 'gap' }), discardBtn(d), btn(t('draft.apply'), () => applyDraft(d.id), 'accent apply', { disabled: d.blocked || !on })))
}
/** What putting a text in did: only what is not zero is worth a sentence. */
const madeText = (m) => [m.courses + m.tasks + m.exams > 0 && t('draft.applied', m), m.changed > 0 && t('draft.changed', { n: m.changed })].filter(Boolean).join(' · ') || t('draft.nothing')
const missedLines = (d) => d.missed_lines.length > 0 && h('div', { class: 'missed' }, h('p', {}, t('draft.missed')), h('ul', {}, d.missed_lines.map((line) => h('li', {}, line))),
  d.state === 'ready' && d.semester === S.semester?.id && h('div', {}, btn(t('read.by_hand'), () => openCourseForm(), 'small by-hand')))
const pastLine = (p) => h('li', { class: 'past', 'data-id': p.id, 'data-k': 'past' + p.id },
  h('div', { class: 'what' }, h('p', { class: 'head' }, p.head), h('p', { class: 'sub' }, [p.made ? madeText(p.made) : t('draft.state_' + p.state), p.semester_name].filter(Boolean).join(' · '))),
  h('div', { class: 'acts' }, p.state === 'applied' ? btn(t('draft.undo'), () => undoDraft(p.id), 'small') : btn(t('draft.restore'), () => act(p.id, () => call('draft.restore', { id: p.id })), 'small'),
    btn(t('draft.source'), () => showSource(p.id), 'quiet small'), btn(t('draft.delete'), () => deleteDraft(p.id), 'quiet small')))
function drawDrafts() {
  const a = U.applied
  paint('drafts',
    a && h('section', { class: 'card applied', id: 'applied' }, svg('check', 18), h('p', { class: 'what' }, madeText(a)),
      btn(t('draft.see_week'), () => goTab('week'), 'accent', { id: 'see-week' }), btn(t('draft.undo'), () => undoDraft(a.id), '', { id: 'undo' })),
    S.drafts.map(draftCard),
    S.past.length > 0 && h('details', { class: 'group', 'data-k': 'past' }, h('summary', {}, svg('right', 14), h('h2', {}, t('draft.past')), h('span', { class: 'hint num' }, comma(S.past.length))), h('ul', { class: 'list' }, S.past.map(pastLine))))
}
function drawRead() {
  fillSample()
  drawNeed()
  drawComposer()
  drawDrafts()
}

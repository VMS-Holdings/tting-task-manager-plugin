// The third tab: the text to read, what was found in it, and the texts that were read before.
const LIMIT = 20000, FILE_LIMIT = 5 * 1024 * 1024
const lengthOf = (s) => { let n = 0; for (const _ of s) n++; return n }

// ---------- the text ----------
const box = byId('text')
box.oninput = () => { U.touched = true; if (!box.value) U.cut = false; drawComposer() }
// What came from outside while a field held the cursor shows as soon as it is left.
byId('drafts').addEventListener('focusout', () => setTimeout(() => { if (S) drawDrafts() }))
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
    U.cut && el('p', { class: 'hint' }, t('draft.cut')),
    el('div', { class: 'bar' },
      el('span', { class: 'btn filepick' + (U.file ? ' busy' : '') }, U.file ? spin() : svg('file', 14), t(U.file ? 'read.file_reading' : 'read.file'), el('input', { type: 'file', id: 'file-pick', accept: '.txt,.pdf,text/plain,application/pdf', 'aria-label': t('read.file'), disabled: U.file, onchange: pickFile })),
      el('span', { class: 'hint' }, t('read.file_kinds')), el('span', { class: 'gap' }),
      el('span', { class: 'num ' + (over ? 'bad' : 'hint'), role: over && 'alert' }, t('read.count', { n })),
      btn(t('read.go'), readText, 'accent', { id: 'read', disabled: over || !box.value.trim() || reading || U.file })),
    el('p', { class: 'hint' }, t('read.sent_to_ai')))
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
const readText = () => mine('read', async () => {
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
    goSemester(r.id)
    await load()
  }
  await call('draft.read', { text, semester: S.semester.id, ...(U.cut && { cut: true }) })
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
  paint('need', el('section', { class: 'card' }, el('header', {}, el('h2', {}, t('read.need_semester'))),
    semesterFields(U.need, U.needBad, (name, value) => { U.need[name] = value; U.needTyped = true; if (U.needBad[name]) { delete U.needBad[name]; drawNeed() } }, 'need')))
}

// ---------- corrections on their way ----------
/**
 * What the person corrected, by draft. A field is named by its path: `courses.2.times.0.start` is the start of the first time of the
 * course with n=2. `rows`: what is not saved yet, { v, was, near, box, text, clash }. `refused`: what is typed and is no value.
 * `mine`: what the server made of the last correction. `wrong`: what it found when the draft was put in.
 */
const E = new Map()
const edits = (id) => E.get(id) ?? E.set(id, { rows: {}, refused: {}, mine: {}, wrong: [], sending: null }).get(id)
const readyDraft = (id) => S.drafts.find((d) => d.id === id && d.state === 'ready')
function steps(d, path) {
  const [list, n, ...rest] = path.split('.')
  return [d?.[list].find((x) => String(x.n) === n), rest]
}
function valueAt(d, path) { const [row, rest] = steps(d, path); return rest.reduce((o, k) => o?.[k], row) }
function layAt(d, path, v) {
  const [row, rest] = steps(d, path), last = rest.pop(), o = rest.reduce((x, k) => x?.[k], row)
  if (o) o[last] = v
}
/** The draft with what was typed laid over it, so a late answer hides nothing. */
function seen(d) {
  const e = E.get(d.id)
  if (!e) return d
  const out = structuredClone(d)
  for (const [path, x] of Object.entries(e.rows)) layAt(out, path, x.v)
  for (const [path, text] of Object.entries(e.refused)) layAt(out, path, text)
  return out
}
const SLOT = ['day', 'start', 'end', 'room', 'on']
const slotOf = (x) => x && Object.fromEntries(SLOT.map((k) => [k, x[k] ?? null]))
/** The time a path leads to, with how many there are: an assistant may have added or taken out others since. */
function nearOf(d, path) {
  const [, , list, m] = path.split('.')
  if (list !== 'times') return null
  const all = valueAt(d, path.split('.').slice(0, 3).join('.'))
  return { slot: slotOf(all?.[m]), of: all?.length }
}
/** Where the field of a correction is now, or null when it is not there any more. */
function whereNow(d, path, { near, was }) {
  const [list, n, times, m, k] = path.split('.')
  if (times !== 'times') return steps(d, path)[0] ? path : null
  const all = valueAt(d, `${list}.${n}.times`) ?? [], at = (i) => `${list}.${n}.times.${i}.${k}`
  if (same(slotOf(all[m]), near.slot)) return at(m)
  const moved = all.findIndex((x) => same(slotOf(x), near.slot))
  if (moved >= 0) return at(moved)
  return all.length === near.of ? at(m) : null
}
/** `patch`: the fields that changed of `courses.2`, say. `box`: the field the first of them was typed in. It knows what stood there before. */
function change(id, base, patch, box) {
  const d = readyDraft(id)
  if (!d) return
  const e = edits(id)
  Object.entries(patch).forEach(([k, v], i) => {
    const path = `${base}.${k}`, now = valueAt(d, path), typedIn = i === 0 && box
    const fresh = !typedIn || (path in e.mine && same(e.mine[path], now))
    delete e.refused[path]
    e.rows[path] = { v, was: fresh ? now : box.was, near: (typedIn && box.near) || nearOf(d, path), box: typedIn, text: typedIn?.value }
  })
  const [list, n] = base.split('.')
  e.wrong = e.wrong.filter((w) => !(String(w.n) === n && w.of + 's' === list))
  drawDrafts()
  send(id)
}
const send = (id) => flush(id).catch((err) => { if (!err.shown) sayError(err) })
/** Sorts out what can go. What another one changed meanwhile waits for the person to say which value it is to be. */
function sendable(id) {
  const e = edits(id), d = readyDraft(id), go = {}
  let lost = false
  for (const [path, x] of Object.entries(e.rows)) {
    const at = whereNow(d, path, x), now = at && valueAt(d, at)
    if (!at) lost = true
    if (!at || same(now, x.v)) { delete e.rows[path]; continue }
    if (at !== path) { delete e.rows[path]; e.rows[at] = x }
    x.near = nearOf(d, at)
    x.clash = !same(now, x.was)
    if (!x.clash) go[at] = x
  }
  if (lost) say(t('gone.edit'), { error: true, ms: 8000 })
  return go
}
/** The arguments of `draft.update`. The times of a course are one list there. */
function argsFor(d, go) {
  const out = { courses: {}, items: {} }
  for (const [path, x] of Object.entries(go)) {
    const [list, n, k, m, part] = path.split('.'), row = out[list][n] ??= { n: Number(n), was: {} }
    const now = valueAt(d, `${list}.${n}.${k}`)
    if (k !== 'times') { row[k] = x.v; row.was[k] = now ?? null; continue }
    row.was.times = now.map(slotOf)
    row.times ??= now.map((y) => ({ ...slotOf(y), quote: y.quote }))
    row.times[m][part] = x.v
  }
  return { id: d.id, courses: Object.values(out.courses), items: Object.values(out.items) }
}
/** One at a time, so the answers come in order. */
function flush(id) {
  const e = edits(id)
  return e.sending ??= own(async () => {
    for (let moved = 0; readyDraft(id);) {
      const go = sendable(id)
      if (!Object.keys(go).length) return drawDrafts()
      const r = await call('draft.update', argsFor(readyDraft(id), go))
      if (r.wrong) {
        // What was typed stays, and goes again with the next change.
        e.wrong = r.wrong
        drawDrafts()
        throw Object.assign(new Error(r.wrong[0]?.key), { shown: true })
      }
      if (r.moved) {
        if (++moved > 3) throw new Error('error.failed')
        await load()
        if (behind) return
        continue
      }
      S.drafts = S.drafts.map((d) => (d.id === id ? r : d))
      corrected++
      owed = true
      for (const [path, x] of Object.entries(go)) {
        e.mine[path] = valueAt(r, path)
        if (e.rows[path] === x) delete e.rows[path]
        if (x.box) TYPED.saved(x.box, x.text)
      }
      drawDrafts()
    }
  }).finally(() => { e.sending = null })
}
/** After a reading: what was corrected in a draft that is no longer open goes, and the person hears of it. */
function keepDrafts(was, news) {
  const card = TYPED.field?.closest?.('.draft')
  let lost = card && !readyDraft(Number(card.dataset.id)) && was.drafts.some((d) => d.id === Number(card.dataset.id) && d.state === 'ready')
  for (const [id, e] of E) {
    const now = readyDraft(id)
    if (!now) {
      lost ||= Object.keys(e.rows).length + Object.keys(e.refused).length > 0
      E.delete(id)
      continue
    }
    if (!same(now, was.drafts.find((d) => d.id === id))) e.wrong = []
    if (Object.keys(e.rows).length && !e.sending) setTimeout(() => send(id))
  }
  if (lost) news.push(t('gone.draft'))
}

// ---------- what was found ----------
const act = (id, work) => mine('draft' + id, async () => { await work(); await load() })
const applyDraft = (id) => act(id, async () => {
  try { await flush(id) } catch (e) { if (e.shown) return showDraftWrong(id); throw e }
  // What is still in a box is not in the draft, so it is settled first.
  if (Object.keys({ ...E.get(id)?.rows, ...E.get(id)?.refused }).length) return showDraftWrong(id)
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
  const n = await call('draft.undo_check', { id })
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
  openPanel({ draft: id, free: true, title: () => t('draft.source_title'), body: () => el('div', { class: 'source-text', tabindex: 0 }, text) })
})

const quote = (text) => text && el('p', { class: 'quote' }, el('span', { class: 'name' }, t('draft.quote')), text)
const checksOf = (list) => list?.length > 0 && el('p', { class: 'checks' }, el('span', { class: 'tag' }, t('draft.check')), el('span', {}, list.map(words).join(' · ')))
const wrongOf = (list) => list.map((w) => el('p', { class: 'bad', role: 'alert' }, words(w)))
const cell = (label, control, cls = '') => el('label', { class: 'cell ' + cls }, el('span', { class: 'name' }, label), control)
const commit = (was, set) => ({ was, onchange: (e) => set(e.target.value, e.target) })
/** A number goes out only when it is one. What is none stays in its box, and says so. */
const commitNumber = (id, path, set) => ({ was: valueAt(readyDraft(id), path), 'aria-invalid': path in edits(id).refused && 'true', onchange: (e) => {
  const text = e.target.value, n = number(text)
  if (n !== undefined) return set(n, e.target)
  delete edits(id).rows[path]
  edits(id).refused[path] = text
  drawDrafts()
} })
const refusedOf = (id, path, key, cls = '') => path in edits(id).refused && el('p', { class: 'bad ' + cls, role: 'alert' }, t(key))
/** A field that an assistant changed while the person did: they say which of the two values it is to be. */
function clashesOf(d, base, label, shown, cls = '') {
  const e = edits(d.id), now = readyDraft(d.id)
  return Object.entries(e.rows).filter(([path, x]) => x.clash && path.startsWith(base + '.')).map(([path, x]) => {
    const k = path.split('.').pop(), v = valueAt(now, path)
    const settle = (work) => () => { work(); send(d.id); drawDrafts() }
    return el('div', { class: 'conflict ' + cls, role: 'alert', 'data-k': 'clash' + path }, svg('warn', 14), el('div', {}, el('p', {}, t('moved.value', { field: t(label(k)), value: v == null || v === '' ? '–' : shown?.[k]?.(v) ?? String(v) })),
      el('div', { class: 'bar' }, btn(t('moved.mine'), settle(() => { x.was = v }), 'small keep-mine'), btn(t('moved.theirs'), settle(() => { delete e.rows[path] }), 'small take-theirs'))))
  })
}
function openBtn(key) {
  const open = U.open.has(key)
  return el('button', { class: 'icon', type: 'button', 'data-k': 'more', 'aria-expanded': String(open), 'aria-label': t('draft.details'), title: t('draft.details'), onclick: () => { open ? U.open.delete(key) : U.open.add(key); drawDrafts() } }, svg(open ? 'down' : 'right'))
}

function foundCourse(d, c) {
  const base = `courses.${c.n}`, set = (patch, box) => change(d.id, base, patch, box), key = `${d.id}.c${c.n}`, open = U.open.has(key)
  const wrong = edits(d.id).wrong.filter((w) => w.of === 'course' && w.n === c.n), saved = steps(readyDraft(d.id), base)[0]
  const kept = c.exists != null && c.differ && c.times_do === 'keep'
  const text = (k) => commit(saved[k], (v, box) => set({ [k]: v }, box))
  return el('div', { class: 'found course' + (c.on ? '' : ' off'), 'data-k': 'c' + c.n, 'data-id': 'c' + c.n },
    el('div', { class: 'coursehead' }, tick(c.on, (on) => set({ on }), { 'data-k': 'on', 'aria-label': t('draft.include', { name: c.name || t('draft.unnamed') }) }),
      cell(t('course.name'), area(c.name, null, { maxlength: 80, ...text('name') }), 'title'),
      cell(t('course.teacher'), area(c.teacher, null, { maxlength: 60, ...text('teacher') })),
      cell(t('course.credits'), input('text', c.credits, null, { inputmode: 'decimal', maxlength: 5, ...commitNumber(d.id, `${base}.credits`, (credits, box) => set({ credits }, box)) })), openBtn(key)),
    refusedOf(d.id, `${base}.credits`, 'bad.credits', 'in'), wrongOf(wrong.filter((w) => w.row == null)), clashesOf(d, base, (k) => 'course.' + k, { day: dayName }, 'in'),
    c.exists != null && el('p', { class: 'hint in' }, t('draft.exists_course')), c.exists != null && c.name_in_text === false && el('p', { class: 'checks in' }, el('span', { class: 'tag' }, t('draft.check')), el('span', {}, t('draft.name_guess'))),
    c.exists != null && c.differ && el('div', { class: 'differ in', role: 'group', 'aria-label': t('draft.differ') }, el('span', { class: 'tag' }, t('draft.differ')),
      ['keep', 'replace'].map((v) => el('button', { class: 'btn small', type: 'button', 'data-k': v, 'aria-pressed': String(c.times_do === v), onclick: () => set({ times_do: v }) }, c.times_do === v && svg('check', 13), t('draft.' + v)))),
    c.times.map((x, n) => {
      const clash = c.on && x.on && !kept && x.conflict
      const slot = (k, v, box) => set({ [`times.${n}.${k}`]: v }, box)
      const field = (k) => ({ was: saved.times[n]?.[k], near: nearOf(readyDraft(d.id), `${base}.times.${n}.${k}`) })
      return el('div', { class: 'draft-time' + (x.on && !kept ? '' : ' off') + (clash ? ' clashes' : ''), 'data-k': 't' + n, 'data-id': 't' + n },
        tick(x.on, (on) => slot('on', on), { 'data-k': 'on', disabled: kept, 'aria-label': t('draft.include_time', { n: n + 1 }) }),
        cell(t('course.day'), select(x.day, DAYS.map((v) => [v, dayName(v)]), (v) => slot('day', Number(v)), { disabled: kept })),
        cell(t('course.start'), when('time', x.start, { disabled: kept, ...field('start'), done: (v, box) => slot('start', v || null, box) })),
        cell(t('course.end'), when('time', x.end, { disabled: kept, ...field('end'), done: (v, box) => slot('end', v || null, box) })),
        cell(t('course.room'), area(x.room ?? '', null, { maxlength: 40, disabled: kept, ...field('room'), onchange: (e) => slot('room', e.target.value, e.target) }), 'title'),
        el('div', { class: 'notes' }, clash && el('p', { class: 'conflict' }, svg('warn', 14), el('div', {}, el('p', {}, words({ key: 'draft.conflict', vars: x.conflict })), el('p', {}, t('draft.conflict_why')))),
          checksOf(x.checks), wrongOf(wrong.filter((w) => w.row === n)), open && quote(x.quote)))
    }),
    open && el('div', { class: 'in' }, cell(t('course.grading'), area(c.grading ?? '', null, { maxlength: 300, lines: true, ...text('grading') }), 'full')))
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
  const key = `${d.id}.i${i.n}`, open = U.open.has(key), exam = i.kind === 'exam', base = `items.${i.n}`
  const set = (patch, box) => change(d.id, base, patch, box), saved = steps(readyDraft(d.id), base)[0]
  const text = (k) => commit(saved[k], (v, box) => set({ [k]: v }, box)), choices = courseChoices(d, i.course)
  return el('div', { class: 'found draft-item' + (i.on ? '' : ' off'), 'data-k': 'i' + i.n, 'data-id': 'i' + i.n, 'data-kind': i.kind },
    tick(i.on, (on) => set({ on }), { 'data-k': 'on', disabled: exam && !i.date && !i.on, 'aria-label': t('draft.include', { name: i.title || t('draft.unnamed') }) }),
    cell(t('item.kind'), select(i.kind, ['task', 'exam'].map((k) => [k, t('kind.' + k)]), (kind) => set({ kind, ...(kind === 'task' ? { end_time: null } : !i.date && { on: false }) }))),
    cell(t('item.title'), area(i.title, null, { maxlength: 120, ...text('title') }), 'title'),
    // The date was all that kept it out, so giving one puts it in.
    cell(t('item.date'), when('date', i.date, { was: saved.date, done: (v, box) => set({ date: v || null, ...(!i.date && v && !i.exists && { on: true }), ...(!v && exam && { on: false }) }, box) })),
    cell(t(exam ? 'item.start' : 'item.due_time'), when('time', i.time, { was: saved.time, done: (v, box) => set({ time: v || null }, box) })),
    exam ? cell(t('item.end'), when('time', i.end_time, { was: saved.end_time, done: (v, box) => set({ end_time: v || null }, box) })) : el('span', { class: 'cell none' }),
    cell(t('item.weight'), input('text', i.weight, null, { inputmode: 'decimal', maxlength: 5, ...commitNumber(d.id, `${base}.weight`, (weight, box) => set({ weight }, box)) })), openBtn(key),
    el('div', { class: 'notes' }, i.exists && el('p', { class: 'checks' }, el('span', { class: 'tag' }, t('draft.exists_item'))), checksOf(i.checks), refusedOf(d.id, `${base}.weight`, 'bad.weight'), wrongOf(edits(d.id).wrong.filter((w) => w.of === 'item' && w.n === i.n)),
      clashesOf(d, base, (k) => 'item.' + ({ time: exam ? 'start' : 'due_time', end_time: 'end' }[k] ?? k), { date: dayText, kind: (v) => t('kind.' + v), course: (v) => choices.find(([c]) => c === v)?.[1] })),
    open && el('div', { class: 'more', 'data-k': 'open' },
      cell(t('item.course'), select(i.course ?? '', choices, (v) => set({ course: v || null }))),
      exam && [cell(t('item.place'), area(i.place ?? '', null, { maxlength: 40, ...text('place') })), cell(t('item.scope'), area(i.scope ?? '', null, { maxlength: 1000, lines: true, ...text('scope') }), 'full')],
      cell(t('item.memo'), area(i.memo ?? '', null, { maxlength: 2000, lines: true, ...text('memo') }), 'full'), quote(i.quote)))
}

const againBtn = (d, cls) => btn(t('read.again'), () => againDraft(d), 'again ' + cls)
const sourceBtn = (d) => btn(t('draft.source'), () => showSource(d.id), 'quiet source')
const discardBtn = (d) => btn(t('draft.discard'), () => dropDraft(d.id), 'quiet discard')
function draftCard(raw) {
  const d = raw.state === 'ready' ? seen(raw) : raw
  const other = d.semester !== S.semester?.id && el('p', { class: 'hint' }, t('draft.of', { name: d.semester_name }))
  const shell = (...inside) => el('section', { class: 'card draft', 'data-id': d.id, 'data-state': d.state, 'data-k': `${d.id}.${d.state}` }, inside)
  const head = el('p', { class: 'head sub' }, d.head)
  if (d.state === 'reading') return shell(el('header', {}, el('h2', { class: 'row1' }, spin(), t('read.reading')), btn(t('read.stop'), () => act(d.id, () => call('draft.stop', { id: d.id })), 'small stop')), head, other, el('p', { class: 'hint' }, t('read.wait')))
  if (d.state === 'failed') return shell(el('header', {}, el('h2', {}, t('read.failed'))), d.error && el('p', {}, errorText(d.error)), head, other, missedLines(d),
    // What is added by hand goes into the chosen semester.
    el('div', { class: 'bar' }, againBtn(d, 'accent'), !other && [btn(t('read.by_hand'), () => openCourseForm()), btn(t('course.add_item'), () => openItem())], sourceBtn(d), discardBtn(d)))
  const on = d.courses.some((c) => c.on) || d.items.some((i) => i.on)
  return shell(el('header', {}, el('h2', {}, t('draft.title', { courses: d.courses.length, items: d.items.length })), sourceBtn(d)), other,
    d.cut && el('p', { class: 'hint' }, t('draft.cut')), d.dropped > 0 && el('p', { class: 'hint' }, t('draft.dropped', { n: d.dropped })), d.left_out > 0 && el('p', { class: 'hint' }, t('draft.left_out', { n: d.left_out })), missedLines(d),
    d.courses.map((c) => foundCourse(d, c)),
    d.items.length > 0 && el('div', { class: 'founds' },
      el('div', { class: 'heads', 'aria-hidden': 'true' }, el('span', {}), ['item.kind', 'item.title', 'item.date', 'item.start', 'item.end', 'item.weight'].map((k) => el('span', {}, t(k)))),
      d.items.map((i) => foundItem(d, i))),
    d.blocked && el('p', { class: 'conflict' }, svg('warn', 14), el('span', {}, t('draft.conflict_why'))),
    el('div', { class: 'bar' }, againBtn(d, 'quiet'), el('span', { class: 'gap' }), discardBtn(d), btn(t('draft.apply'), () => applyDraft(d.id), 'accent apply', { disabled: d.blocked || !on })))
}
/** What putting a text in did: only what is not zero is worth a sentence. */
const madeText = (m) => [m.courses + m.tasks + m.exams > 0 && t('draft.applied', m), m.changed > 0 && t('draft.changed', { n: m.changed })].filter(Boolean).join(' · ') || t('draft.nothing')
const missedLines = (d) => d.missed_lines.length > 0 && el('div', { class: 'missed' }, el('p', {}, t('draft.missed')), el('ul', {}, d.missed_lines.map((line) => el('li', {}, line))),
  d.state === 'ready' && d.semester === S.semester?.id && el('div', {}, btn(t('read.by_hand'), () => openCourseForm(), 'small by-hand')))
const pastLine = (p) => el('li', { class: 'past', 'data-id': p.id, 'data-k': 'past' + p.id },
  el('div', { class: 'what' }, el('p', { class: 'head' }, p.head), el('p', { class: 'sub' }, [p.made ? madeText(p.made) : t('draft.state_' + p.state), p.semester_name].filter(Boolean).join(' · '))),
  el('div', { class: 'acts' }, p.state === 'applied' ? btn(t('draft.undo'), () => undoDraft(p.id), 'small') : btn(t('draft.restore'), () => act(p.id, () => call('draft.restore', { id: p.id })), 'small'),
    btn(t('draft.source'), () => showSource(p.id), 'quiet small'), btn(t('draft.delete'), () => deleteDraft(p.id), 'quiet small')))
function drawDrafts() {
  const a = U.applied
  paint('drafts',
    a && el('section', { class: 'card applied', id: 'applied' }, svg('check', 18), el('p', { class: 'what' }, madeText(a)),
      btn(t('draft.see_week'), () => goTab('week'), 'accent', { id: 'see-week' }), btn(t('draft.undo'), () => undoDraft(a.id), '', { id: 'undo' })),
    S.drafts.map(draftCard),
    S.past.length > 0 && el('details', { class: 'group', 'data-k': 'past' }, el('summary', {}, svg('right', 14), el('h2', {}, t('draft.past')), el('span', { class: 'hint num' }, comma(S.past.length))), el('ul', { class: 'list' }, S.past.map(pastLine))))
}
function drawRead() {
  fillSample()
  drawNeed()
  drawComposer()
  drawDrafts()
}

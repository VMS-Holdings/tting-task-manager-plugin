// The form of one tab: contact, summary or an entry, with the list of entries beside it and the paper next to that.
const FORM = {
  experience: { fields: ['role', 'company', ['dates', 'place'], 'about', 'did'], must: ['company'], by: 'company', from: 'place' },
  projects: { fields: ['title', 'org', ['dates', 'url'], 'did'], must: ['title'], by: 'title' },
  education: { fields: ['degree', 'school', 'place', ['year'], 'minor', 'gpa', 'did'], must: ['degree'], by: 'degree' },
  certifications: { fields: ['name', 'issuer', ['year'], 'did'], must: ['name'], by: 'name' },
  coursework: { fields: ['name', 'school', ['year'], 'skill', 'did'], must: ['name'], by: 'name' },
  involvement: { fields: ['role', 'org', ['dates', 'place'], 'did'], must: ['role', 'org'], by: 'org' },
  awards: { fields: ['name', 'issuer', ['year'], 'did'], must: ['name', 'issuer'], by: 'name' },
  publications: { fields: ['type', 'title', 'venue', ['year'], 'did'], must: ['type', 'title'], by: 'title' },
  skills: { fields: ['text'], must: ['text'] },
  references: { fields: ['name', 'phone', 'email', 'relation', 'company', 'title'], must: ['name', 'email', 'relation'], by: 'name' },
  military: { fields: ['rank', 'branch', ['dates', 'place'], 'did'], must: ['rank', 'branch'], by: 'branch' },
  agents: { fields: ['name', ['year'], 'skill', 'did'], must: ['name'], by: 'name' },
}
/** Front, back, start, end: how an entry is called in the list and at the top of the form. */
const CALLED = {
  experience: ['role', 'company', 'start', 'end'], projects: ['title', 'org', 'start', 'end'], education: ['degree', 'school', 'year'], certifications: ['name', 'issuer', 'year'], coursework: ['name', 'school', 'year'],
  involvement: ['role', 'org', 'start', 'end'], awards: ['name', 'issuer', 'year'], publications: ['title', 'venue', 'year'], references: ['name', 'company'], military: ['rank', 'branch', 'start', 'end'], agents: ['name', 'skill', 'year'],
}
const CONTACT = ['name', 'email', 'phone', 'linkedin', 'website', 'title', 'country', 'state', 'city']
const HIDES = ['country', 'state', 'city']
const MOST = { about: 300, text: 500, did: 500, summary: 2000, entries: 50 }
const ownFields = (kind) => FORM[kind].fields.flat().filter((f) => f !== 'did').flatMap((f) => (f === 'dates' ? ['start', 'end'] : [f]))
const linted = (kind) => ['experience', 'projects', 'involvement', 'military'].includes(kind)

// ---------- dates ----------
const thisMonth = () => S.today.split('-').map(Number)
/** How the process keeps what it could read. `2015-13` is not such a date, and stays the words it was typed as. */
const KEPT_DATE = /^((?:19|20)\d\d)(?:-(0[1-9]|1[0-2]))?$/
/** A kept date in the resume's words. What could not be read stays as it was typed. */
function showDate(value, l = O.doc.about.lang) {
  if (value === 'now') return V.now[l] ?? ''
  const m = KEPT_DATE.exec(value ?? '')
  if (!m?.[2]) return value ?? ''
  return new Intl.DateTimeFormat(l, { year: 'numeric', month: 'long', timeZone: 'UTC' }).format(Date.UTC(+m[1], m[2] - 1, 1))
}
const monthNo = (value, late = false) => { const m = KEPT_DATE.exec(value ?? ''); return m ? m[1] * 12 + (m[2] ? m[2] - 1 : late ? 11 : 0) : null }

// ---------- what is open ----------
let F = null // { part, kind, id, rev, was, body, ctl, dirty, fromDraft, box, warn, bad, lint, saving, root }
const spare = (x) => JSON.parse(JSON.stringify(x))
const alike = (a, b) => JSON.stringify(a) === JSON.stringify(b)
const entryOfForm = (kind, id, doc = O.doc) => section(kind, doc)?.entries.find((e) => e.id === id)

/** What is kept, in the shape this form writes: `{ contact }`, `{ text }` or `{ f, did, about_on }`. */
function bodyOf(part, doc = O.doc) {
  const [kind, id] = part.split('/')
  if (kind === 'contact') return contactBody(doc.contact)
  if (kind === 'summary') return { text: cleanRich(doc.summary.text) }
  const e = entryOfForm(kind, Number(id), doc)
  return e || id === 'new' ? entryBody(kind, e) : null
}
const contactBody = (c) => ({ contact: { ...Object.fromEntries(CONTACT.map((k) => [k, c[k] ?? ''])), ...Object.fromEntries(HIDES.map((k) => [`hide_${k}`, !!c[`hide_${k}`]])) } })
const entryBody = (kind, e) => ({ f: Object.fromEntries(ownFields(kind).map((k) => [k, e?.f[k] ?? ''])), did: (e?.did ?? []).map(cleanRich).filter(Boolean), about_on: !!e?.about_on })
function revOf(part) {
  const [kind, id] = part.split('/')
  return kind === 'contact' ? O.doc.contact.rev : kind === 'summary' ? O.doc.summary.rev : entryOfForm(kind, Number(id))?.rev ?? 0
}
function startForm(kind, id = null) {
  const part = ['contact', 'summary'].includes(kind) ? kind : `${kind}/${id ?? 'new'}`
  const was = bodyOf(part)
  F = { part, kind, id, rev: revOf(part), was, body: spare(was), ctl: {}, dirty: false, fromDraft: false, warn: {}, bad: {}, lint: id ? O.lint[id] : null, refused: [] }
  const d = O.drafts[part]
  if (d) {
    const body = { ...spare(was), ...d.body }
    if (body.f) body.f = { ...was.f, ...body.f }
    if (!alike(body, was)) Object.assign(F, { rev: d.base ?? F.rev, body, dirty: true, fromDraft: true })
  }
}
function closeForm() {
  if (!F) return
  flushDraft()
  clearTimeout(F.lintTimer)
  clearTimeout(F.sheetTimer)
  F.box?.close()
  F = null
}

// ---------- drafts ----------
function flushDraft() {
  if (!F || !F.pending) return
  clearTimeout(F.draftTimer)
  F.pending = false
  const { part, rev: base } = F
  const body = spare(F.body)
  O.drafts[part] = { base, body, at: Date.now() }
  call('draft.put', { id: O.id, part, base, body }).catch(sayError)
}
function dropDraft() {
  clearTimeout(F.draftTimer)
  F.pending = false
  F.fromDraft = false
  if (!O.drafts[F.part]) return
  delete O.drafts[F.part]
  return call('draft.drop', { id: O.id, part: F.part }).catch(sayError)
}

/** Something was written: everything that follows the words is brought up to date. */
function wrote(field) {
  if (field && F.bad[field]) { delete F.bad[field]; drawBad(field) }
  F.dirty = !alike(F.body, F.was)
  if (F.dirty) {
    F.pending = true
    clearTimeout(F.draftTimer)
    F.draftTimer = setTimeout(flushDraft, 1000)
  } else dropDraft()
  drawHead()
  drawRow()
  drawAsks()
  for (const k of ['did', 'summary', 'about', 'text', ...Object.keys(F.ctl)]) tooLong(k)
  laterLint()
  laterSheets()
  F.box?.refresh()
}
function put1(field, value) {
  const at = F.body.contact ?? F.body.f
  if (at[field] === value) return
  at[field] = value
  wrote(field)
}
/** Shows `body` in the fields that differ from it. The rest, and the caret, stay as they are. */
function refill(body) {
  F.body = spare(body)
  for (const c of Object.values(F.ctl)) c.show()
  drawHead()
  drawAsks()
}

/** Three ways out while something is not saved. → may we go? */
async function leaveForm() {
  if (!F) return true
  await F.saving
  await readDates()
  if (!F?.dirty) return true
  const how = await askLeave()
  if (how === 'save') return saveForm()
  if (how !== 'drop') return false
  await dropDraft()
  F.body = spare(F.was)
  F.dirty = false
  return true
}

// ---------- saving ----------
const letters = (s) => [...s].length
function checkForm() {
  const bad = {}
  if (F.body.f) for (const k of FORM[F.kind].must) if (!F.body.f[k].trim()) bad[k] = t('ui.bad.required')
  for (const k of [...Object.keys(F.body.contact ?? F.body.f ?? {}), 'did', 'summary']) { const n = overBy(k); if (n) bad[k === 'summary' ? 'did' : k] = n }
  return bad
}
/** Why this field is too long, or null. */
function overBy(k) {
  if (k === 'did') {
    if (!F.body.did) return null
    if (F.body.did.length > 20) return t('ui.bad.many', { n: 20 })
    const at = F.body.did.findIndex((d) => letters(plainOf(d)) > MOST.did)
    return at < 0 ? null : t('ui.bad.long_at', { at: at + 1, n: letters(plainOf(F.body.did[at])) - MOST.did })
  }
  const text = k === 'summary' ? (F.body.text == null ? '' : plainOf(F.body.text)) : (F.body.contact ?? F.body.f)?.[k]
  if (typeof text !== 'string') return null
  const over = letters(text.trim()) - (MOST[k] ?? 200)
  return over > 0 ? t('ui.bad.long', { n: over }) : null
}
function tooLong(k) {
  const id = k === 'summary' ? 'did' : k
  const why = overBy(k)
  if (k === 'summary' && F.kind !== 'summary') return
  if (k === 'did' && F.kind === 'summary') return
  if (why) { F.bad[id] = why; F.over = { ...F.over, [id]: true }; drawBad(id) } else if (F.over?.[id]) { F.over[id] = false; delete F.bad[id]; drawBad(id) }
}
function showProblem(p) {
  if (p.kind === 'required') for (const k of p.fields) F.bad[k] = t('ui.bad.required')
  else if (p.kind === 'long' && p.field) F.bad[p.field === 'text' && F.kind === 'summary' ? 'did' : p.field] = p.n == null ? t('ui.bad.long', { n: p.over }) : t('ui.bad.long_at', { at: p.n + 1, n: p.over })
  else return false
  showBad()
  return true
}
function showBad() {
  const all = Object.keys(F.bad)
  all.forEach(drawBad)
  const first = Object.keys(F.ctl).find((k) => all.includes(k))
  if (first) { F.ctl[first].focus(); F.ctl[first].wrap.scrollIntoView({ block: 'center' }) }
}
function send(f, sent, { force = false, rev = f.rev, asNew = false } = {}) {
  const to = { id: O.id, rev, ...(force && { force }) }
  if (f.kind === 'contact') return call('contact.save', { ...to, contact: sent.contact })
  if (f.kind === 'summary') return call('summary.save', { ...to, text: sent.text })
  return call('entry.save', { ...to, section: f.kind, entry: asNew ? null : f.id, ...(asNew && { rev: 0 }), ...sent })
}
/** → was it saved? */
async function saveForm() {
  const f = F
  if (!f) return true
  if (f.saving) return f.saving
  f.saving = (async () => {
    await readDates()
    f.bad = checkForm()
    if (Object.keys(f.bad).length) { showBad(); return false }
    clearTimeout(f.draftTimer)
    f.pending = false
    const button = byId('save')
    button.disabled = true
    const sent = spare(f.body)
    const ask = async (how) => {
      const r = await send(f, sent, how)
      if (r.ok !== false && F === f) settleForm(f, sent, r)
      return r
    }
    try {
      const saved = await apply(await ask({}), {
        mine: sent, again: ask,
        problem: showProblem,
        theirs: () => { dropDraft(); f.dirty = false },
        drop: () => { dropDraft(); f.dirty = false },
      })
      if (saved && F === f) showSaved()
      else if (F === f && f.dirty) f.pending = true
      return saved
    } catch (e) {
      f.pending = true
      sayError(e)
      if (isGone(e)) { f.dirty = f.pending = false; await load() }
      return false
    } finally { if (button.isConnected) button.disabled = false }
  })()
  try { return await f.saving } finally { f.saving = null }
}
/** What was sent is now what is kept. Words written meanwhile stay unsaved. */
function settleForm(f, sent, r) {
  if (!r.open) return
  const last = f.part
  O = r.open
  if (FORM[f.kind] && r.id != null) { f.id = r.id; f.part = `${f.kind}/${r.id}` }
  delete O.drafts[last]
  f.rev = revOf(f.part)
  f.was = bodyOf(f.part)
  f.fromDraft = false
  f.lint = O.lint[f.id] ?? f.lint
  if (alike(f.body, sent)) refill(f.was)
  f.dirty = !alike(f.body, f.was)
}
function showSaved() {
  const b = byId('save')
  if (!b) return
  b.classList.add('done')
  b.replaceChildren(svg('ok', 15), t('ui.saved'))
  clearTimeout(F.savedTimer)
  F.savedTimer = setTimeout(() => { if (b.isConnected) { b.classList.remove('done'); b.replaceChildren(t('ui.save')) } }, 1500)
}

/**
 * What somebody else changed since `was` goes into `mine`, field by field. `clear` is false when both changed the same field to
 * something else: that one stays as it is in `mine`.
 */
function merge(was, mine, now) {
  const body = spare(mine)
  let clear = true
  const each = (a, b, c, out) => {
    for (const k of new Set([...Object.keys(b), ...Object.keys(c)])) {
      const [x, y, z] = [a?.[k] ?? '', b[k] ?? '', c[k] ?? '']
      if (['f', 'contact'].includes(k)) each(x, y, z, out[k])
      else if (alike(x, z) || alike(y, z)) continue
      else if (alike(x, y)) out[k] = spare(z)
      else clear = false
    }
  }
  each(was, mine, now, body)
  return { body, clear }
}
const sayClash = () => say(t('ui.clash.head'), { ms: 6000 })

/** The resume was read again. Only what nobody is writing in changes. */
function updateForm() {
  if (!F) return
  if (F.id != null && FORM[F.kind] && !entryOfForm(F.kind, F.id)) {
    if (!F.dirty) return pickEntry(section(F.kind).entries[0]?.id ?? null, true)
  } else {
    const now = bodyOf(F.part)
    const rev = revOf(F.part)
    if (alike(now, F.was)) { if (!F.fromDraft) F.rev = rev } else if (!F.dirty) { F.was = now; F.rev = rev; refill(now) } else if (F.told !== rev) followForm(now, rev)
    if (!F.dirty && F.id != null) F.lint = O.lint[F.id] ?? null
  }
  drawSide()
  drawHead()
  laterSheets(0)
  F.onopen?.()
}

/** While there are words not saved. What both changed is settled when the person saves. */
function followForm(now, rev) {
  F.told = rev
  const { body, clear } = merge(F.was, F.body, now)
  if (clear) { F.was = now; if (!F.fromDraft) F.rev = rev } else sayClash()
  if (alike(body, F.body)) { if (clear) wrote() } else { refill(body); wrote() }
}

// ---------- choosing an entry ----------
async function pickEntry(id, sure = false) {
  if (F && id === F.id) return true
  if (!sure && !(await leaveForm())) return false
  if (!O) return false
  const { kind } = F
  closeForm()
  startForm(kind, id)
  drawSide()
  drawFields(true)
  laterSheets(0)
  return true
}

function drawForm(view, entry) {
  closeForm()
  const kind = V.tab
  const peeking = S.view.peek !== false
  if (FORM[kind]) {
    const { entries } = section(kind)
    const kept = entries.find((e) => O.drafts[`${kind}/${e.id}`])
    const has = (id) => entries.some((e) => e.id === id)
    startForm(kind, entry === null || has(entry) ? entry : O.drafts[`${kind}/new`] ? null : kept?.id ?? entries[0]?.id ?? null)
  } else startForm(kind)
  const root = h('section', { class: 'box form', 'aria-label': tabName(kind) })
  const work = h('div', { class: `work${FORM[kind] ? '' : ' alone'}${peeking ? ' peeking' : ''}` },
    FORM[kind] && h('aside', { class: 'box side', id: 'side' }), root,
    h('aside', { class: 'pages', 'aria-label': t('ui.peek') }, switchBox(t('ui.peek'), () => S.view.peek !== false, setPeek), h('div', { class: 'sheets', id: 'sheets' })))
  view.append(work)
  if (FORM[kind]) drawSide()
  drawFields()
  laterSheets(0)
}
function setPeek(on) {
  setView('peek', on)
  document.querySelector('.work')?.classList.toggle('peeking', on)
  document.querySelectorAll('.pages .sw input, .looking input').forEach((i) => { i.checked = on })
  laterSheets(0)
}
/** A switch with its name. `read` tells whether it is on. */
function switchBox(label, read, flip, extra = {}) {
  return h('label', { class: 'sw', ...extra.wrap }, !extra.after && h('span', {}, label), h('input', { type: 'checkbox', role: 'switch', checked: read(), id: extra.id, disabled: extra.disabled, onchange: (e) => flip(e.target.checked) }), h('i'), extra.after && h('span', {}, label))
}

// ---------- the list of entries ----------
function called(kind, f) {
  if (kind === 'skills') return { front: f.text.trim(), sub: '' }
  const [front, back, start, end] = CALLED[kind].map((k) => (f[k] ?? '').trim())
  const range = [showDate(start), showDate(end)].filter(Boolean)
  const when = range[0] === range[1] ? range[0] : range.join(' - ')
  return { front: front || back, sub: [front && back, when].filter(Boolean).join(', ') }
}
const numbered = (kind, n) => `${tabName(kind)} ${comma(n)}`
function drawSide() {
  const side = byId('side')
  if (!side || !F || V.drag) return
  const { kind } = F
  const s = section(kind)
  const held = side.contains(document.activeElement) ? [document.activeElement.closest('[data-entry]')?.dataset.entry, document.activeElement.dataset.do, document.activeElement.id] : null
  const isNew = F.id == null || !!O.drafts[`${kind}/new`]
  const rows = s.entries.map((e, i) => itemRow(e, i))
  if (isNew) rows.push(itemRow(null, s.entries.length))
  side.replaceChildren(
    h('header', {}, h('span', {}, tabName(kind)), h('button', { class: 'add', id: 'add', type: 'button', 'aria-label': t('ui.add', { section: tabName(kind) }), title: t('ui.add', { section: tabName(kind) }), onclick: addEntry }, svg('plus', 16))),
    h('div', { class: 'rows' }, rows),
    ...(kind === 'experience' && V.experiences ? [h('div', { class: 'bring' }, btn(t('ui.bring.open'), experiencesWindow, 'small', { id: 'bring' }))] : []),
    ...(['skills', 'references'].includes(kind) ? [] : [h('div', { class: 'sort' }, switchBox(t('ui.by_date'), () => section(kind).by_date, setByDate, { id: 'by-date' }))]))
  drawRow()
  drawLint()
  if (held) (side.querySelector(`[data-entry="${held[0]}"] [data-do="${held[1]}"]`) ?? (held[2] ? byId(held[2]) : null))?.focus({ preventScroll: true })
}
function itemRow(e, i) {
  const { kind } = F
  const on = (e?.id ?? null) === F.id
  const words = called(kind, on ? F.body.f : O.drafts[`${kind}/${e?.id ?? 'new'}`]?.body?.f ?? e?.f ?? { text: '' })
  const order = 10 + i * 10
  const name = words.front || numbered(kind, i + 1)
  return h('div', { class: `item${on ? ' on' : ''}${e?.hidden ? ' off' : ''}`, 'data-entry': e?.id ?? 'new', 'data-id': e?.id ?? 'new', 'data-n': i, style: `--at:${order}` },
    e && h('button', { class: 'grip', type: 'button', 'data-do': 'grip', 'aria-label': t('ui.move', { name }), title: t('ui.move_tip'), onpointerdown: (ev) => dragEntry(ev, e), onkeydown: (ev) => moveByKey(ev, e) }, svg('grip', 14)),
    h('button', { class: 'pick', type: 'button', 'data-do': 'pick', 'aria-current': on ? 'true' : null, onclick: () => pickEntry(e?.id ?? null) }, rowWords(kind, words, name, e?.hidden, !on && !!O.drafts[`${kind}/${e?.id ?? 'new'}`])),
    e && icoBtn('dots', t('ui.more', { name }), (ev) => entryMenu(ev.currentTarget, e), { 'data-do': 'more', 'aria-haspopup': 'menu' }))
}
function rowWords(kind, words, name, hidden, left) {
  const marks = [hidden && h('span', { title: t('ui.hidden') }, svg('eyeoff', 14)), ]
  const dot = left && h('span', { class: 'left', role: 'img', 'aria-label': t('ui.unsaved'), title: t('ui.unsaved') })
  if (kind === 'skills' && words.front) {
    const cut = /^([^:：]*[:：])(.*)$/s.exec(words.front)
    return h('span', { class: 'full' }, marks, cut ? [h('b', {}, cut[1]), cut[2]] : words.front, dot)
  }
  return [h('b', {}, marks, name, dot), h('small', {}, words.sub || (words.front ? '' : t('ui.nothing')))]
}
/** The chosen line follows what is typed. */
function drawRow() {
  const row = byId('side')?.querySelector('.item.on')
  if (!row) return
  const words = called(F.kind, F.body.f)
  const e = entryOfForm(F.kind, F.id)
  row.querySelector('.pick').replaceChildren(...[rowWords(F.kind, words, words.front || numbered(F.kind, Number(row.dataset.n) + 1), e?.hidden, false)].flat())
  F.root?.style.setProperty('--at', Number(row.style.getPropertyValue('--at')) + 2)
}
async function addEntry() {
  if (section(F.kind).entries.length >= MOST.entries) return say(t('ui.bad.many', { n: MOST.entries }), { error: true })
  if (F.id == null) return focusFirst()
  if (await pickEntry(null)) focusFirst()
}
const focusFirst = () => Object.values(F.ctl)[0]?.focus()

function entryMenu(anchor, e) {
  const { kind } = F
  const now = () => entryOfForm(kind, e.id)
  menu(anchor, [
    { label: t('ui.hide'), note: t('ui.hide_note'), checked: () => !!now()?.hidden, keep: true, on: () => run(async () => apply(await call('entry.hide', { id: O.id, section: kind, entry: e.id, hidden: !now().hidden }))) },
    null,
    { label: t('ui.delete_entry'), icon: 'bin', danger: true, on: () => deleteEntry(kind, e) },
  ])
}
async function deleteEntry(kind, e) {
  const words = called(kind, e.f)
  if (!(await confirmAsk(t('ui.entry_ask'), [words.front, words.sub].filter(Boolean).join(', '), t('ui.delete_entry'), true))) return
  await run(async () => {
    if (F?.id === e.id) { await dropDraft(); F.dirty = false }
    if (await apply(await call('entry.delete', { id: O.id, section: kind, entry: e.id }))) say(t('ui.entry_deleted'), { act: [t('ui.undo'), () => step('undo')], ms: 8000 })
  })
}
const setByDate = (on) => run(async () => {
  const { kind } = F
  const before = section(kind).entries.map((e) => e.id)
  if (!(await apply(await call('section.save', { id: O.id, section: kind, by_date: on })))) return
  const moved = !alike(before, section(kind).entries.map((e) => e.id))
  if (on) say(t(moved ? 'ui.sorted' : 'ui.sorted_same'), { act: [t('ui.undo'), () => step('undo')], ms: 8000 })
})
const saySorted = () => say(t('ui.cannot_move'), { act: [t('ui.sort_off'), () => setByDate(false)], ms: 8000 })
const moveEntry = (e, to) => run(async () => apply(await call('entry.move', { id: O.id, section: F.kind, entry: e.id, to })))

async function moveByKey(ev, e) {
  const by = ev.altKey && { ArrowUp: -1, ArrowDown: 1 }[ev.key]
  if (!by) return
  ev.preventDefault()
  const s = section(F.kind)
  if (s.by_date) return saySorted()
  const to = s.entries.findIndex((x) => x.id === e.id) + by
  if (to >= 0 && to < s.entries.length) await moveEntry(e, to)
}
function dragEntry(ev, e) {
  if (ev.button) return
  const grip = ev.currentTarget
  const row = grip.closest('.item')
  const sorted = section(F.kind).by_date
  const from = ev.clientY
  let moving = false
  const rows = [...row.parentNode.querySelectorAll('.item:not([data-entry="new"])')]
  const boxes = rows.map((r) => r.getBoundingClientRect())
  const at = rows.indexOf(row)
  let to = at
  grip.setPointerCapture(ev.pointerId)
  const move = (m) => {
    const dy = m.clientY - from
    if (!moving && Math.abs(dy) < 4) return
    if (sorted) { stop(); return saySorted() }
    if (!moving) { moving = V.drag = true; row.classList.add('dragged') }
    const middle = boxes[at].top + boxes[at].height / 2 + dy
    to = boxes.filter((b, i) => i !== at && b.top + b.height / 2 < middle).length
    row.style.transform = `translateY(${dy}px)`
    rows.forEach((r, i) => {
      if (i === at) return
      const shift = i > at && i <= to ? -1 : i < at && i >= to ? 1 : 0
      r.style.transition = 'transform .15s'
      r.style.transform = shift ? `translateY(${shift * boxes[at].height}px)` : ''
    })
  }
  const stop = async () => {
    grip.removeEventListener('pointermove', move)
    grip.removeEventListener('pointerup', stop)
    grip.removeEventListener('pointercancel', stop)
    V.drag = false
    if (!moving) return
    if (to !== at) await moveEntry(e, to)
    drawSide()
  }
  grip.addEventListener('pointermove', move)
  grip.addEventListener('pointerup', stop)
  grip.addEventListener('pointercancel', stop)
}

// ---------- the check of the sentences ----------
function laterLint() {
  if (!F.body.f || F.kind === 'skills') return
  clearTimeout(F.lintTimer)
  const f = F
  f.lintTimer = setTimeout(async () => {
    const mine = (f.lintNo = (f.lintNo ?? 0) + 1)
    const lint = await call('lint', { id: O.id, section: f.kind, f: f.body.f, did: f.body.did }).catch((e) => (console.error(e), null))
    if (F !== f || mine !== f.lintNo || !lint) return
    f.lint = lint
    drawLint()
  }, 500)
}
let keptOpen = false
function drawLint() {
  const side = byId('side')
  const row = side?.querySelector('.item.on')
  side?.querySelector('.lint')?.remove()
  const { lint } = F
  if (!row || !lint || (!lint.bad.length && !lint.good)) return
  row.after(h('div', { class: 'lint', style: `--at:${Number(row.style.getPropertyValue('--at')) + 1}` },
    lint.bad.map((b) => {
      const ns = [b.n ?? []].flat()
      const words = (b.words ?? []).map((w) => `“${w}”`).join(', ')
      const where = ns.length && linted(F.kind) ? t('ui.lint_at', { n: ns.map((n) => comma(n + 1)).join(', ') }) : ''
      let turnOf = 0
      return h('button', { class: 'f', type: 'button', onclick: () => {
        if (b.key.startsWith('date') || !F.box) return (F.ctl.dates ?? F.ctl.year)?.focus()
        const n = ns[turnOf++ % Math.max(1, ns.length)] ?? 0
        F.box.pick(n, (b.words ?? []).find((w) => plainOf(F.body.did[n] ?? '').toLowerCase().includes(w.toLowerCase())))
      } }, svg('warn', 14), h('span', {}, t('lint.' + b.key, { n: ns.length }), (words || where) && h('small', {}, [words, where].filter(Boolean).join(' · '))))
    }),
    lint.good > 0 && h('button', { class: 'g', type: 'button', 'aria-expanded': String(keptOpen), onclick: () => { keptOpen = !keptOpen; drawLint() } },
      svg(keptOpen ? 'down' : 'right', 14), h('span', {}, t('ui.lint_good', { n: lint.good }))),
    keptOpen && h('ul', { class: 'kept' }, (lint.kept ?? []).map((k) => h('li', {}, svg('ok', 13), h('span', {}, t('kept.' + k)))))))
}

// ---------- the paper beside ----------
function laterSheets(ms = 300) {
  if (!F) return
  clearTimeout(F.sheetTimer)
  if (innerWidth < 1200 || S.view.peek === false) return
  F.sheetTimer = setTimeout(drawSheets, ms)
}
let sheetNo = 0
async function drawSheets() {
  const mine = ++sheetNo
  const f = F
  const paper = await call('paper', { id: O.id, ...(f.dirty && { draft: { part: f.part, body: f.body } }) }).catch((e) => (console.error(e), null))
  const photo = await photoOf(O?.id, O?.has_photo && O.doc.look.photo)
  const box = byId('sheets')
  if (mine !== sheetNo || !paper || !box || F?.kind !== f.kind) return
  box.replaceChildren(...paper.pages.map((_, i) => { const s = paperSvg(paper, i, { photo }); s.classList.add('sheet'); return s }))
  const at = paper.blocks?.find((b) => b.part === F.part) ?? paper.blocks?.find((b) => b.part === F.kind)
  if (at && f.shownPart !== F.part) {
    f.shownPart = F.part
    const page = box.children[at.p]
    const k = page.clientWidth / paper.w
    const y = page.offsetTop - box.offsetTop + at.y * k
    if (y + Math.min(at.h * k, 120) > box.scrollTop + box.clientHeight || y < box.scrollTop) box.scrollTop = y - 40
  }
}
addEventListener('resize', () => { if (F && innerWidth >= 1200 && !byId('sheets')?.firstChild) laterSheets(200) })

// ---------- the fields ----------
const named = (key, vars) => t(key, vars).split(/<b>|<\/b>/).map((x, i) => (i % 2 ? h('b', {}, x) : x))
function question(field) {
  const kind = F.kind
  const parts = named(`ui.q.${kind}.${field}`)
  const { by, fields, must } = FORM[kind]
  const line = fields.flat()
  const who = by && line.indexOf(field) > line.indexOf(by) ? F.body.f[by].trim() : ''
  const short = [...who].length > 20 ? [...who].slice(0, 20).join('') + '…' : who
  return [...parts, short && ` (${short})`, must.includes(field) && [' *', h('span', { class: 'sr' }, t('ui.required'))]].flat().filter(Boolean)
}
/** The questions that carry the name of the company or the school. */
function drawAsks() {
  if (!FORM[F.kind]) return
  for (const [field, c] of Object.entries(F.ctl)) c.ask?.replaceChildren(...question(field))
}
function drawBad(field) {
  const c = F.ctl[{ start: 'dates', end: 'dates' }[field] ?? field]
  if (!c) return
  const why = F.bad[field] ?? F.warn[field]
  c.wrap.classList.toggle('bad', !!why)
  for (const i of c.inputs ?? []) i.setAttribute('aria-invalid', String(!!why))
  c.err.replaceChildren(...(why ? [why] : []))
  c.err.hidden = !why
}
/** One question with its answer. `show` puts what the form holds into it. */
function field1(name, { ask, control, inputs, show, focus, wide = true, side = null, half = false, note = null }) {
  const err = h('div', { class: 'err', id: `e-${name}`, role: 'alert', hidden: true })
  const label = ask ?? h(inputs?.[0]?.id ? 'label' : 'span', { class: 'q', for: inputs?.[0]?.id })
  const wrap = h('div', { class: `field${wide ? ' w' : ''}${half ? ' half' : ''}` }, h('div', { class: 'lab' }, label, side), control, h('div', { class: 'after' }, err, note))
  for (const i of inputs ?? []) i.setAttribute('aria-describedby', err.id)
  F.ctl[name] = { wrap, err, inputs, show, focus: focus ?? (() => inputs[0].focus()), ask: ask ? null : label }
  return wrap
}
const example = (kind, field) => (raw(`ui.ph.${kind}.${field}`) ? t(`ui.ph.${kind}.${field}`) : null)
function textField(name, opts = {}) {
  const input = h('input', { class: 'in', id: `f-${name}`, value: F.body.f[name], placeholder: example(F.kind, name), autocomplete: 'off', oninput: () => put1(name, input.value) })
  return field1(name, { control: input, inputs: [input], show: () => { if (input.value !== F.body.f[name]) input.value = F.body.f[name] }, ...opts })
}

function drawFields(slide = false) {
  const root = document.querySelector('.form')
  const f = F
  F.root = root
  F.ctl = {}
  F.box?.close()
  const body = F.kind === 'contact' ? contactFields() : F.kind === 'summary' ? summaryFields() : entryFields()
  root.classList.remove('slide')
  root.replaceChildren(h('div', { class: 'fhead', id: 'fhead' }), h('div', { class: 'draft', id: 'draft', hidden: true }, svg('pen', 15), h('span', {}, t('ui.draft')), btn(t('ui.discard'), discardDraft, 'small', { id: 'discard' })),
    body, h('div', { class: 'savebar' }, h('span', { class: 'unsaved', id: 'unsaved', hidden: true }, t('ui.unsaved')), btn(t('ui.save'), saveForm, 'main', { id: 'save' })))
  root.scrollTop = 0
  if (slide) { void root.offsetWidth; root.classList.add('slide'); setTimeout(() => root.classList.remove('slide'), 400) }
  drawHead()
  drawAsks()
  drawRow()
  drawLint()
  if (F.body.f && f.dirty) { laterLint(); for (const k of ['start', 'end']) if (k in F.body.f) checkDates() }
  if (slide && innerWidth <= 900) requestAnimationFrame(() => byId('side')?.querySelector('.item.on')?.scrollIntoView({ block: 'start' }))
}
async function discardDraft() {
  await dropDraft()
  F.dirty = false
  F.rev = revOf(F.part)
  F.was = bodyOf(F.part) ?? F.was
  F.warn = {}
  F.bad = {}
  refill(F.was)
  Object.keys(F.ctl).forEach(drawBad)
  drawSide()
  laterSheets(0)
}
function drawHead() {
  const head = byId('fhead')
  if (!head) return
  markPlace(placeOf())
  byId('unsaved').hidden = !F.dirty
  byId('draft').hidden = !(F.dirty && F.fromDraft)
  const looking = () => switchBox(t('ui.peek'), () => S.view.peek !== false, setPeek, { wrap: { class: 'sw looking' } })
  let title = tabName(F.kind)
  let sub = ''
  let hidden = false
  if (FORM[F.kind]) {
    const list = section(F.kind).entries
    const n = list.findIndex((e) => e.id === F.id)
    const words = F.kind === 'skills' ? { front: '', sub: '' } : called(F.kind, F.body.f)
    title = words.front || numbered(F.kind, (n < 0 ? list.length : n) + 1)
    sub = words.sub
    hidden = !!list[n]?.hidden
  }
  const key = JSON.stringify([title, sub, hidden, lang])
  if (head.dataset.key === key) return
  head.dataset.key = key
  head.replaceChildren(...[h('h2', {}, title), hidden && h('span', { class: 'badge' }, t('ui.hidden')), sub && h('span', { class: 'sub' }, sub), looking()].filter(Boolean))
}

function entryFields() {
  const { kind } = F
  const make = (name, opts) => ({ dates: datesField, year: yearField, about: aboutField, did: didField, relation: relationField }[name] ?? { text: skillsField, url: urlField, email: emailField }[name] ?? textField)(name, opts)
  return h('div', { class: 'fields' }, FORM[kind].fields.map((x) => (Array.isArray(x) ? (x.length === 1 ? make(x[0], { wide: false, half: true }) : x.map((y) => make(y, { wide: false }))) : make(x, x === 'company' && kind === 'experience' ? { side: aboutSwitch() } : undefined))))
}
/** A field with a yellow remark that does not stop saving. */
function remarked(name, look, wrong, note) {
  const line = h('div', { class: 'note', hidden: true }, note)
  const wrap = textField(name, { ...look, note: line })
  const { inputs: [input] } = F.ctl[name]
  const check = () => { const v = input.value.trim(); line.hidden = !v || !wrong(v) }
  input.addEventListener('blur', check)
  input.addEventListener('input', () => { if (!line.hidden) check() })
  check()
  return wrap
}
const wrongMail = (v) => !/^[^\s@]+@[^\s@]+$/.test(v)
const urlField = (name, look) => remarked(name, look, (v) => /\s/.test(v), t('ui.bad_url'))
const emailField = (name, look) => remarked(name, look, wrongMail, t('ui.bad_mail'))

function relationField(name) {
  const radios = ['personal', 'work'].map((v) => h('input', { type: 'radio', name: 'relation', value: v, id: v === 'personal' ? 'f-relation' : null, checked: F.body.f[name] === v, onchange: () => put1(name, v) }))
  const ask = h('span', { class: 'q', id: 'q-relation' })
  const wrap = field1(name, { ask, control: h('div', { class: 'radios', role: 'radiogroup', 'aria-labelledby': 'q-relation' }, radios.map((r) => h('label', { class: 'radio' }, r, t(`ui.relation_${r.value}`)))), show: () => radios.forEach((r) => { r.checked = F.body.f[name] === r.value }), focus: () => radios[0].focus() })
  F.ctl[name].ask = ask
  return wrap
}
/** The switch stands with the company, the words about it open under the dates. */
const aboutSwitch = () => switchBox(t('ui.about_on'), () => F.body.about_on, (on) => { F.body.about_on = on; F.ctl.about.show(); wrote(); if (on) F.ctl.about.focus() }, { id: 'about-on' })
function aboutField(name) {
  const area = h('textarea', { class: 'in', id: 'f-about', rows: '2', placeholder: example(F.kind, name), oninput: () => put1(name, area.value) }, F.body.f.about)
  const wrap = field1(name, { control: area, inputs: [area], show: () => {
    if (area.value !== F.body.f.about) area.value = F.body.f.about
    wrap.hidden = !F.body.about_on
    const sw = byId('about-on')
    if (sw) sw.checked = F.body.about_on
  } })
  wrap.hidden = !F.body.about_on
  return wrap
}
function skillsField(name) {
  const area = h('textarea', { class: 'in', id: 'f-text', rows: '3', placeholder: example(F.kind, name), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) e.preventDefault() }, oninput: () => {
    if (/\n/.test(area.value)) { const at = area.selectionStart; area.value = area.value.replace(/\s*\n\s*/g, ' '); area.setSelectionRange(at, at) }
    put1(name, area.value)
  } }, F.body.f.text)
  const find = h('button', { class: 'btn small', type: 'button', id: 'skills-find', onclick: () => skillsWindow((line) => { if (area.value.trim()) return addSkills(line); area.value = line; put1(name, line); area.focus() }) }, svg('spark', 14), t('ui.skills.find'))
  return field1(name, { control: area, inputs: [area], side: find, note: h('div', { class: 'hint', style: 'margin-top:6px' }, t('ui.skills.hint')), show: () => { if (area.value !== F.body.f.text) area.value = F.body.f.text } })
}
/** What is written stays. The new skills are a line of their own, opened unless the form holds unsaved words. */
async function addSkills(text) {
  await run(async () => {
    const r = await call('entry.save', { id: O.id, section: 'skills', entry: null, rev: 0, f: { text }, did: [], about_on: false })
    if (!(await apply(r))) return
    if (F?.kind === 'skills' && !F.dirty) await pickEntry(r.id, true)
    say(t('ui.skills.added'), { act: [t('ui.undo'), () => step('undo')], ms: 8000 })
  })
}
const DID_TIP = (kind) => (linted(kind) ? t('ui.tip_did') : t('ui.tip_note'))
function didField(name) {
  const { kind } = F
  const f = F
  const [front] = CALLED[kind]
  const args = () => ({ id: O.id, section: kind, f: spare(f.body.f) })
  F.box = didBox({
    list: F.body.did, id: 'did', label: t(`ui.q.${kind}.did`).replace(/<\/?b>/g, ''), placeholder: example(kind, 'did') ?? '', tip: DID_TIP(kind),
    onchange: (list) => { if (F !== f) return; if (alike(F.body.did, list)) return; F.body.did = list; wrote('did') },
    ai: {
      need: () => (f.body.f[front].trim() ? '' : t(`ui.ai.need_${front}`)),
      next: ({ mode, did, not }) => call('ai.next', { ...args(), did, mode, not }),
      rewrite: ({ text, ask }) => call('ai.rewrite', { ...args(), did: f.body.did, text, ask }),
      many: linted(kind) ? ({ add }) => manyWindow(f.body.f[front], add) : null,
    },
  })
  const ask = h('span', { class: 'q' })
  const wrap = field1(name, { ask, control: F.box.el, show: () => { if (!alike(F.box.get(), F.body.did)) F.box.set(F.body.did) }, focus: () => F.box.focus() })
  F.ctl[name].ask = ask
  return wrap
}

// ---------- date fields ----------
/** Reads what was typed. Dates that cannot be read are kept as they are, with a remark. */
async function readDates() {
  const f = F
  if (!f?.reading?.size) return
  const jobs = [...f.reading.values()]
  f.reading.clear()
  await Promise.all(jobs.map((j) => j()))
}
function dateInput(name, { year = false, label }) {
  const f = F
  f.reading ??= new Map()
  const input = h('input', { class: 'in', id: `f-${name}`, value: showDate(F.body.f[name]), placeholder: year ? example(F.kind, 'year') : t('ui.date_ph'), 'aria-label': label, autocomplete: 'off', 'aria-haspopup': 'dialog' })
  let timer
  let close = null
  const show = () => { if (document.activeElement !== input || !f.reading.has(name)) input.value = showDate(F.body.f[name]) }
  const read = async () => {
    clearTimeout(timer)
    f.reading.delete(name)
    const text = input.value
    const r = text.trim() ? await call('date.read', { text, lang: O.doc.about.lang }).catch(() => null) : null
    if (F !== f || input.value !== text) return
    if (r?.split && name === 'start') {
      F.body.f.start = r.split[0]
      F.body.f.end = r.split[1]
      F.ctl.dates.show()
      wrote('start')
    } else if (r?.ok) put1(name, r.value)
    if (document.activeElement !== input) input.value = showDate(F.body.f[name])
    checkDates()
  }
  input.addEventListener('input', () => {
    put1(name, input.value)
    if (year) return
    f.reading.set(name, read)
    clearTimeout(timer)
    timer = setTimeout(read, 500)
  })
  const openCal = (focus = false) => {
    if (input.readOnly || close) return
    const set = (value) => {
      close?.()
      f.reading.delete(name)
      put1(name, value)
      input.value = showDate(value)
      checkDates()
      if (name === 'start' && !F.body.f.end) byId('f-end').focus()
      else { input.focus(); close?.() }
    }
    close = calendar(input, { name, year, value: F.body.f[name], set, focus, onclose: () => { close = null } })
  }
  input.addEventListener('focus', () => openCal())
  input.addEventListener('click', () => openCal())
  input.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowDown') { e.preventDefault(); close?.(); openCal(true) }
    if (e.key === 'Tab' || e.key === 'Enter') close?.()
  })
  input.addEventListener('blur', () => { if (f.reading.has(name)) read(); else if (F === f) show() })
  return { input, show }
}
async function checkDates() {
  const f = F
  if (!f || !('start' in (f.body.f ?? {}))) return
  const { start, end } = f.body.f
  const odd = (v) => !!v.trim() && v !== 'now' && monthNo(v) == null
  const late = !odd(start) && !odd(end) && start && end && (await call('date.check', { start, end }).catch(() => ({}))).late
  if (F !== f || f.body.f.start !== start || f.body.f.end !== end) return
  f.warn.start = odd(start) || odd(end) ? t('ui.date_odd') : late ? t('ui.date_late') : null
  drawBad('start')
}
function datesField(name, look) {
  const [a, b] = [dateInput('start', { label: t('ui.start') }), dateInput('end', { label: t('ui.end') })]
  let last = ''
  const lock = () => { const on = F.body.f.end === 'now'; b.input.readOnly = on; sw.querySelector('input').checked = on }
  const sw = switchBox(t(F.kind === 'experience' ? 'ui.now_work' : 'ui.now_on'), () => F.body.f.end === 'now', (on) => {
    if (on) last = F.body.f.end
    F.reading.delete('end')
    put1('end', on ? 'now' : last === 'now' ? '' : last)
    b.input.value = showDate(F.body.f.end)
    lock()
    checkDates()
  }, { id: 'now' })
  const ask = h('label', { class: 'q', for: 'f-start' })
  const wrap = field1(name, { ...look, ask, side: sw, control: h('div', { class: 'pair' }, a.input, h('i', { 'aria-hidden': 'true' }, '-'), b.input), inputs: [a.input, b.input], show: () => { a.show(); b.show(); lock() } })
  F.ctl[name].ask = ask
  lock()
  return wrap
}
function yearField(name, look) {
  const y = dateInput(name, { year: true })
  return field1(name, { ...look, control: y.input, inputs: [y.input], show: y.show })
}
/** Months of a year, or years. What lies ahead, and what would turn the period around, cannot be chosen. */
function calendar(input, { name, year, value, set, focus, onclose }) {
  const [nowY, nowM] = thisMonth()
  const nowAt = nowY * 12 + nowM - 1
  const { start, end } = F.body.f
  const [low, high] = name === 'start' ? [0, Math.min(nowAt, monthNo(end, true) ?? nowAt)] : name === 'end' ? [monthNo(start) ?? 0, nowAt] : [0, (nowY + 8) * 12 + 11]
  const m = KEPT_DATE.exec(value ?? '')
  let y = m ? +m[1] : Math.floor(Math.min(nowAt, high) / 12)
  if (year) y -= (y - nowY - 8) % 12 === 0 ? 11 : ((((y - nowY - 8) % 12) + 12) % 12) - 1
  const box = h('div', { class: 'cal', role: 'dialog', 'aria-label': t(year ? 'ui.cal.year' : 'ui.cal.month'), onpointerdown: (e) => e.preventDefault() })
  const names = new Intl.DateTimeFormat(lang, { month: 'short', timeZone: 'UTC' })
  const draw = () => {
    const by = year ? 12 : 1
    const cells = Array.from({ length: 12 }, (_, i) => {
      const at = year ? (y + i) * 12 : y * 12 + i
      const v = year ? String(y + i) : `${y}-${String(i + 1).padStart(2, '0')}`
      const off = year ? y + i > nowY + 8 || y + i < 1900 : at < low || at > high
      return h('button', { type: 'button', disabled: off, class: (value === v ? 'on' : '') + ((year ? y + i === nowY : at === nowAt) ? ' now' : ''), 'aria-pressed': String(value === v), onclick: () => set(v) }, year ? v : names.format(Date.UTC(2020, i, 1)))
    })
    box.replaceChildren(h('div', { class: 'yr' },
      icoBtn('left', t('ui.cal.before'), () => { y -= by; draw() }, { disabled: year ? y <= 1900 : y * 12 <= Math.max(low, 1900 * 12) }),
      h('b', { 'aria-live': 'polite' }, year ? `${y} - ${y + 11}` : String(y)),
      icoBtn('right', t('ui.cal.after'), () => { y += by; draw() }, { disabled: year ? y + 11 >= nowY + 8 : (y + 1) * 12 > high })),
    h('div', { class: 'cells' }, cells),
    ...(year ? [] : [h('button', { class: 'only', type: 'button', disabled: y * 12 + 11 < low || y * 12 > high, onclick: () => set(String(y)) }, t('ui.cal.only', { y: String(y) }))]))
  }
  draw()
  box.addEventListener('keydown', (e) => {
    const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -4, ArrowDown: 4 }[e.key]
    if (!by) return
    e.preventDefault()
    const cells = [...box.querySelectorAll('.cells button')]
    const to = cells[cells.indexOf(document.activeElement) + by]
    if (to && !to.disabled) to.focus()
  })
  const close = popover(input, box, { focus: false, onclose })
  if (focus) (box.querySelector('.cells .on:not(:disabled)') ?? [...box.querySelectorAll('.cells button:not(:disabled)')].at(-1))?.focus()
  return close
}

// ---------- contact ----------
const COUNTRIES = 'AF AL DZ AD AO AG AR AM AU AT AZ BS BH BD BB BY BE BZ BJ BT BO BA BW BR BN BG BF BI KH CM CA CV CF TD CL CN CO KM CG CD CR CI HR CU CY CZ DK DJ DM DO EC EG SV GQ ER EE SZ ET FJ FI FR GA GM GE DE GH GR GD GT GN GW GY HT HN HK HU IS IN ID IR IQ IE IL IT JM JP JO KZ KE KI KW KG LA LV LB LS LR LY LI LT LU MO MG MW MY MV ML MT MH MR MU MX FM MD MC MN ME MA MZ MM NA NR NP NL NZ NI NE NG KP MK NO OM PK PW PS PA PG PY PE PH PL PT PR QA KR RO RU RW KN LC VC WS SM ST SA SN RS SC SL SG SK SI SB SO ZA SS ES LK SD SR SE CH SY TW TJ TZ TH TL TG TO TT TN TR TM TV UG UA AE GB US UY UZ VU VA VE VN YE ZM ZW'.split(' ')
function contactFields() {
  const of = (name, { control, ...look } = {}) => {
    const input = h('input', { class: 'in', id: `f-${name}`, value: F.body.contact[name], placeholder: example('contact', name), autocomplete: 'off', list: name === 'country' ? 'countries' : null, oninput: () => put1(name, input.value) })
    const show = () => {
      if (input.value !== F.body.contact[name]) input.value = F.body.contact[name]
      if (look.side) look.side.querySelector('input').checked = !F.body.contact[`hide_${name}`]
    }
    const wrap = field1(name, { wide: false, ask: h('label', { class: 'q', for: input.id }, named(`ui.q.contact.${name}`)), control: control ? control(input) : input, inputs: [input], show, ...look })
    return { wrap, input }
  }
  const remark = (name, wrong, text) => {
    const line = h('div', { class: 'note', hidden: true }, text)
    const { wrap, input } = of(name, { note: line })
    const check = () => { const v = input.value.trim(); line.hidden = !v || !wrong(v) }
    input.addEventListener('blur', check)
    input.addEventListener('input', () => { if (!line.hidden) check() })
    check()
    return wrap
  }
  const shown = (name) => of(name, { side: switchBox(t('ui.show_on_paper'), () => !F.body.contact[`hide_${name}`], (on) => { F.body.contact[`hide_${name}`] = !on; wrote() }, { id: `show-${name}` }) }).wrap
  const linked = of('linkedin', { control: (i) => h('div', { class: 'pre' }, h('span', { 'aria-hidden': 'true' }, 'linkedin.com/in/'), i) })
  linked.input.addEventListener('input', () => {
    const id = /linkedin\.com\/in\/([^/?#\s]*)/i.exec(linked.input.value)
    if (id) { linked.input.value = id[1]; put1('linkedin', id[1]) }
  })
  const countries = new Intl.DisplayNames(lang, { type: 'region' })
  const face = h('div', { class: 'face' })
  F.onopen = async () => {
    const src = await photoOf(O.id, O.has_photo)
    if (!face.isConnected) return
    face.replaceChildren(src ? h('img', { src, alt: t('ui.photo') }) : h('span', { class: 'none', 'aria-hidden': 'true' }, svg('face', 22)), btn(t(src ? 'ui.photo_change' : 'ui.photo_add'), () => openPhoto(), 'small', { id: 'photo-open' }))
  }
  queueMicrotask(() => F?.onopen?.())
  return h('div', { class: 'fields' }, of('name').wrap, remark('email', wrongMail, t('ui.bad_mail')), of('phone').wrap, linked.wrap, remark('website', (v) => /\s/.test(v), t('ui.bad_url')),
    of('title', { note: h('div', { class: 'hint', style: 'margin-top:5px' }, t('ui.title_note')) }).wrap, shown('country'), shown('state'), shown('city'),
    h('div', { class: 'field' }, h('div', { class: 'lab' }, h('span', { class: 'q' }, h('b', {}, t('ui.photo')))), face),
    h('datalist', { id: 'countries' }, [...new Set(COUNTRIES.map((c) => countries.of(c)))].sort((a, b) => a.localeCompare(b, lang)).map((n) => h('option', { value: n }))))
}

// ---------- summary ----------
/** Words as chips. `Enter` or a comma adds one. */
function chipsInput({ id, label, placeholder, list, most, onchange }) {
  const chips = h('div', { class: 'chips' })
  const input = h('input', { class: 'in', id, placeholder, 'aria-label': label, autocomplete: 'off' })
  const draw = () => {
    chips.hidden = !list.length
    chips.replaceChildren(...list.map((x, i) => h('span', { class: 'chip got' }, x, h('button', { class: 'x', type: 'button', 'aria-label': t('ui.chip_off', { name: x }), onclick: () => { list.splice(i, 1); draw(); onchange?.(list); input.focus() } }, svg('x', 11)))))
    input.disabled = list.length >= most
  }
  const add = (later = false) => {
    if (!input.value.trim()) return
    for (const x of input.value.split(/[,、，]/).map((s) => s.trim()).filter(Boolean)) if (list.length < most && !list.includes(x)) list.push(x)
    input.value = ''
    onchange?.(list)
    // The new chip moves what is below, and the press that took the focus away would miss it.
    later ? setTimeout(draw, 200) : draw()
  }
  input.addEventListener('keydown', (e) => {
    if (e.isComposing || e.keyCode === 229) return
    if (e.key === 'Enter' || e.key === ',') { e.preventDefault(); add() }
    if (e.key === 'Backspace' && !input.value && list.length) { list.pop(); draw(); onchange?.(list) }
  })
  input.addEventListener('blur', () => add(true))
  input.addEventListener('input', () => onchange?.(list))
  draw()
  return Object.assign(h('div', { class: 'stack', style: 'gap:7px' }, chips, input), { typing: () => !!input.value.trim(), take: () => add() })
}
const sums = new Map() // resume → { title, from, skills, made: [text], busy, why }
function summaryFields() {
  const f = F
  const { id } = O
  F.box = didBox({ list: F.body.text ? [F.body.text] : [], one: true, id: 'did', label: t('ui.q.summary').replace(/<\/?b>/g, ''), placeholder: t('ui.ph.summary'), tip: t('ui.tip_summary'),
    onchange: ([text = '']) => { if (F !== f || F.body.text === text) return; F.body.text = text; wrote('did') } })
  const words = field1('did', { ask: h('span', { class: 'q' }, named('ui.q.summary')), control: F.box.el, show: () => { if ((F.box.get()[0] ?? '') !== F.body.text) F.box.set(F.body.text ? [F.body.text] : []) }, focus: () => F.box.focus() })

  const roles = () => [...new Set((section('experience')?.entries ?? []).filter((e) => !e.hidden).map((e) => (e.f.role ?? '').trim()).filter(Boolean))]
  if (!sums.has(id)) sums.set(id, { title: '', from: roles().length > 0, skills: [], made: [] })
  const m = sums.get(id)
  const pick = h('div')
  const made = h('div', { class: 'stack', style: 'gap:10px', 'aria-live': 'polite' })
  const title = () => (m.from ? (roles().includes(m.title) ? m.title : roles()[0] ?? '') : m.title)
  const drawTitle = () => {
    const from = m.from && roles().length
    pick.replaceChildren(from ? select(title(), roles().map((r) => [r, r]), (v) => { m.title = v }, { class: 'in', id: 'sum-title', 'aria-label': t('ui.sum.title') })
      : h('input', { class: 'in', id: 'sum-title', value: m.title, placeholder: t('ui.ph.experience.role'), 'aria-label': t('ui.sum.title'), oninput: (e) => { m.title = e.target.value; drawMade() } }))
  }
  const write = async () => {
    skills.take()
    const turnNo = (m.turn = (m.turn ?? 0) + 1)
    m.busy = true
    m.why = null
    drawMade()
    const r = await call('ai.summary', { id, title: title(), skills: m.skills, not: m.made.slice(-10) }).catch((e) => ({ ok: false, why: errorText(e) }))
    if (m.turn !== turnNo) return
    m.busy = false
    if (r.ok && r.text) m.made = [...m.made, r.text].slice(-10)
    else m.why = r.why ?? t('ui.ai.failed')
    if (made.isConnected) drawMade()
  }
  const drawMade = () => {
    go1.disabled = !!m.busy || !title().trim()
    made.replaceChildren(...[
      m.busy && h('div', { class: 'busy' }, spin(), h('span', { class: 't' }, t('ui.ai.writing')), btn(t('ui.stop'), () => { m.turn++; m.busy = false; drawMade() }, 'small')),
      m.why && h('div', { class: 'fail-line' }, m.why, btn(t('ui.ai.retry'), write, 'small')),
      ...m.made.map((text, i) => h('div', { class: 'made-one' }, h('div', { class: 'words' }, richNodes(text, true)), h('div', { class: 'row' }, h('small', {}, comma(i + 1)),
        icoBtn('copy', t('ui.copy'), () => navigator.clipboard.writeText(plainOf(text)).then(() => say(t('ui.copied')), () => say(t('error.failed'), { error: true }))),
        btn(t('ui.sum.use'), () => { F.box.replace([text]); const at = plainOf(text).indexOf('[__]'); at >= 0 ? F.box.pick(0, '[__]') : F.box.focus() }, 'small')))).reverse(),
    ].filter(Boolean))
  }
  const skills = chipsInput({ id: 'sum-skills', label: t('ui.sum.skills'), placeholder: t('ui.chip_ph'), list: m.skills, most: 8 })
  const go1 = h('button', { class: 'btn main', type: 'button', id: 'sum-write', onclick: write }, svg('spark', 15), t('ui.sum.write'))
  const panel = h('aside', { class: 'panel' }, h('h3', {}, svg('spark', 15), t('ui.sum.head')),
    h('div', {}, h('div', { class: 'lab' }, h('span', { class: 'q' }, h('b', {}, t('ui.sum.title'))), roles().length > 0 && switchBox(t('ui.sum.from'), () => m.from, (on) => { m.from = on; m.title = on ? '' : title(); drawTitle(); drawMade() }, { id: 'sum-from' })), pick),
    h('div', {}, h('div', { class: 'lab' }, h('span', { class: 'q' }, h('b', {}, t('ui.sum.skills')), ' ', t('ui.up_to', { n: 8 }))), skills),
    go1, made)
  drawTitle()
  drawMade()
  return h('div', { class: 'sumwork' }, words, panel)
}

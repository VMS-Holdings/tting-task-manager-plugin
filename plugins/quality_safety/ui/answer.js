// Answering one inspection, a page at a time. The checklist editor uses the same page to try a form without keeping anything.

/** Every question of a form in order. Questions of the first page have no section. */
function questions(form) {
  const out = []
  const into = (items, at, depth, parent) => (items ?? []).forEach((item) => { out.push({ item, depth, parent, ...at }); (item.rules ?? []).forEach((r) => into(r.items, at, depth + 1, item)) })
  into(form.cover, { section: null, page: null }, 0, null)
  form.pages.forEach((page) => page.sections.forEach((section) => into(section.items, { section, page }, 0, null)))
  return out
}
const sectionsOf = (form) => form.pages.flatMap((page) => page.sections.map((section) => ({ page, section })))
const isShown = (rec, q) => !q.parent || rec.visible.includes(q.item.id)
const inUnit = (item, v) => `${dec(v)}${item.spec?.unit ? ` ${item.spec.unit}` : ''}`
/** What was answered, in words. Empty when nothing was. */
function shownAnswer(rec, item) {
  const a = rec.answers[item.id]; const v = a?.value
  if (item.type === 'measure') {
    const last = Object.values(rec.measured[item.id]?.last ?? {})
    return last.map((r) => r.skip ? t('verdict.skipped') : inUnit(item, r.value)).join(' · ')
  }
  if (item.type === 'photo') return a?.photos?.length ? t('photo.count', { n: a.photos.length }) : ''
  if (v == null || v === '' || v === false) return ''
  const word = (id) => item.options.find((o) => o.id === id)?.text ?? ''
  return { choice: () => word(v), multi: () => v.map(word).join(', '), check: () => t('answer.checked'), number: () => dec(v), slider: () => `${dec(v)} / ${dec(item.range?.max ?? 0)}`, date: () => when(v), signature: () => t('sign.by', { name: v.name }) }[item.type]?.() ?? String(v)
}
const verdictOf = (rec, item) => rec.measured[item.id]?.verdict ?? null

// ---------- one sitting ----------
let ANS = null
function openAnswers(rec, trial) {
  const a = { id: rec.id, base: rec, trial, at: 0, only: false, tried: false, notes: {}, sample: {}, retry: {}, loading: {}, over: [], failed: new Map(), wrong: new Set(), uploads: new Set(), cards: new Map(), later: new Map(), began: new Map(), factsFrom: null, line: Promise.resolve() }
  const left = rec.missing[0] && questions(rec.form).find((q) => q.item.id === rec.missing[0].item)
  a.at = trial ? rec.form.cover?.length ? 0 : 1 : Object.keys(rec.answers).length ? pageAt(rec, left) ?? rec.form.pages.length : 0
  a.head = h('div', { class: 'anshead' }); a.list = h('div', {}); a.foot = h('div', { class: 'ansfoot' }); a.aside = h('aside', { class: 'aside-only outline beside' })
  a.root = h('div', { class: 'wrap' }, h('div', { class: 'cols answering' }, h('div', {}, a.head, a.list, a.foot), a.aside))
  return a
}
const pageAt = (rec, q) => q ? q.page ? rec.form.pages.indexOf(q.page) + 1 || null : 0 : null
/** Gives the page of this inspection. The element stays the same while the person is on it. */
function answerView(rec, { trial = null, item = null } = {}) {
  if (ANS?.id !== rec.id || ANS.trial !== trial) {
    ANS = openAnswers(rec, trial)
    if (!trial && ANS.at > 0) item ??= rec.missing[0]?.item
  }
  // What was read before the last answer was kept is older than what is on the screen.
  else if (rec.rev >= ANS.base.rev) ANS.base = rec
  drawAnswers()
  if (item) setTimeout(() => showQuestion(item))
  return ANS.root
}
function leaveAnswers() { flushTyping(); const line = ANS?.line; ANS = null; return line }
/** The record with what is on its way or could not be kept yet laid over it. */
function answered() {
  const over = [...ANS.failed.values(), ...ANS.over].filter((o) => o.set); const facts = ANS.badFacts?.set
  if (!over.length && !facts) return ANS.base
  const answers = { ...ANS.base.answers }
  for (const { id, set } of over) answers[id] = { note: '', photos: [], actions: [], readings: [], ...answers[id], ...set }
  return { ...ANS.base, ...facts, answers }
}
/** Notes that are open and say something that is not kept yet: `[item, text]`. */
const openNotes = () => Object.entries(ANS.notes).map(([id, text]) => [id, text.trim()]).filter(([id, text]) => text && text !== (answered().answers[id]?.note ?? ''))
/** Something would be lost by leaving now. */
const answersDirty = () => !!ANS && !ANS.trial && (openNotes().length > 0 || ANS.failed.size > 0 || !!ANS.badFacts || ANS.wrong.size > 0 || ANS.uploads.size > 0)
/** The person has left the inspection, so its own page can no longer say that something was not kept. */
const sayLost = (why, again) => say(why, { error: true, ms: 12000, act: [t('common.retry'), again] })
/**
 * Shows a change at once and keeps it. Changes go one after another. Gives the answer, or null when it was not kept: the card then says why.
 * `windowed`: an open window holds what was typed, so the reason is said there and nothing is left on the card.
 */
function commit(id, set, method = 'inspection.answer', args = null, { windowed = false, was } = {}) {
  const a = ANS; const mark = { id, set }; const key = set ? id : `${method}|${id}`
  if (!set) a.failed.delete(key)
  a.over.push(mark)
  const done = a.line = a.line.then(async () => {
    let r = null; let why = null; let blocked = false
    // What could not be kept before goes along, under what is newer.
    const sent = set && { ...a.failed.get(key)?.set, ...set }
    const body = sent ? { set: sent } : args
    try {
      r = a.trial ? a.trial(method, { item: id, ...body }) : await call(method, { id: a.id, item: id, ...body, ...(was !== undefined && { was }) })
      if (r.conflict) {
        const { item } = questions(r.conflict.form).find((q) => q.item.id === id)
        const pick = await askWhose([[item.ask, shownAnswer(r.conflict, item) || '–', String(set.value ?? '–')]])
        if (!pick) throw new Error('common.conflict')
        TYPED.field = null
        r = pick === 'mine' ? await call(method, { id: a.id, item: id, ...body }) : { record: r.conflict }
      }
      if (r.blocked) { why = r.blocked.map(whyText).join(' '); blocked = true; r = null } else a.base = r.record
    } catch (e) { why = e.message === 'common.conflict' ? t(e.message) : errorText(e) }
    a.over.splice(a.over.indexOf(mark), 1)
    if (why === null) a.failed.delete(key)
    else if (windowed || (blocked && !set)) { say(why, { error: true, ms: 7000 }); const card = a.cards.get(`q-${id}`); if (card) card.ctrl.shown = null }
    else if (ANS !== a) sayLost(why, () => change(method, { id: a.id, item: id, ...body }, { said: t('common.saved') }))
    else a.failed.set(key, { id, set: sent, why, again: () => commit(id, sent, method, args) })
    if (ANS === a) { if (!a.trial) U.data = a.base; drawAnswers() }
    return r
  })
  drawAnswers()
  return done
}
/** Keeps an answer that takes the place of another one, or takes it out, and offers the old one back. `back(answer now)` gives what to keep again. */
async function putAnswer(id, set, words, back) {
  const a = ANS; const had = answered().answers[id]
  if (!await commit(id, set) || (a.trial && ANS !== a)) return
  say(words, { act: [t('common.undo'), () => {
    if (ANS?.id === a.id && ANS.trial === a.trial) commit(id, back(answered().answers[id]))
    else if (!a.trial) change('inspection.answer', { id: a.id, item: id, set: back(had) })
  }] })
}
function reply(item, value) {
  const old = answered().answers[item.id]?.value ?? null
  if (old === null || old === false) return commit(item.id, { value })
  return putAnswer(item.id, { value }, t(value === null ? 'common.deleted' : 'answer.changed'), () => ({ value: old }))
}
/** Sends facts of the first page. Gives why they were not kept, or null. */
async function sendFacts(a, set) {
  const from = a.factsFrom ?? a.base
  a.factsFrom = null
  const elsewhere = Object.keys(set).some((key) => JSON.stringify(from[key]) !== JSON.stringify(a.base[key]))
  const save = (more) => call('inspection.edit', { id: a.id, rev: elsewhere ? from.rev : a.base.rev, set, ...more })
  try {
    let r = await save()
    if (r.conflict) {
      const pick = await askClash(r.conflict, set, from)
      if (pick === 'mine') r = await save({ rev: r.conflict.rev, force: true })
      else if (pick === 'latest') { r = { record: r.conflict }; TYPED.field = null; a.freshFacts = true }
      else return t('common.conflict')
    }
    if (r.blocked) return r.blocked.map(whyText).join(' ')
    if (r.record) a.base = r.record
    if (a.factsFrom) a.factsFrom = a.base
    return null
  } catch (e) { return errorText(e) }
}
/** The facts of the first page. Gives why they were not kept, or null. `windowed` as for `commit`, but the caller says it. */
function commitFacts(set, { windowed = false } = {}) {
  const a = ANS
  return a.line = a.line.then(async () => {
    const sent = windowed ? set : { ...a.badFacts?.set, ...set }
    const why = await sendFacts(a, sent)
    if (!windowed) {
      a.badFacts = why && { set: sent, why, again: () => commitFacts({}) }
      if (why && ANS !== a) sayLost(why, () => change('inspection.edit', { id: a.id, rev: a.base.rev, set: sent }, { said: t('common.saved') }))
    }
    if (ANS === a) { U.data = a.base; drawAnswers() }
    return why
  })
}
/** Keeps what is typed a moment after the last letter, or at once when the field is left. */
function typing(key, what) {
  const later = ANS.later
  clearTimeout(later.get(key)?.timer)
  const run = () => { clearTimeout(later.get(key)?.timer); later.delete(key); what() }
  later.set(key, { run, timer: setTimeout(run, 600) })
}
const FACTS = ['title', 'at', 'inspector', 'place', 'doc_no', 'note']
/**
 * Before `rec`, read anew, is drawn. What is typed stays in its field, but where the text was kept already and another one has come
 * from elsewhere, the field lets go of it: put back, it would be kept again over the new one.
 */
function takeElsewhere(rec) {
  const a = ANS; const field = document.activeElement; const card = field?.closest('.q')
  if (!a || a.trial || rec?.id !== a.id || !card || TYPED.composing || a.later.size || a.over.length || a.failed.size || a.wrong.size || a.badFacts) return
  const differs = (of) => JSON.stringify(of(rec)) !== JSON.stringify(of(a.base))
  if (card.id === 'q-facts') { if (differs((r) => FACTS.map((key) => r[key]))) { TYPED.field = null; a.freshFacts = true } }
  else if (field.closest('.ctrl') && differs((r) => r.answers[card.id.slice(2)]?.value)) TYPED.field = null
}
/** Lets go of what was typed: something was chosen instead. */
function dropTyping(key) { clearTimeout(ANS.later.get(key)?.timer); ANS.later.delete(key) }
function flushTyping() { if (ANS) for (const { run } of [...ANS.later.values()]) run() }

// ---------- drawing only what changed ----------
function part(node, facts, draw) {
  const now = JSON.stringify([lang, facts])
  if (node.shown === now) return
  node.shown = now
  node.replaceChildren(...[draw()].flat(Infinity).filter((c) => c != null && c !== false))
}
/** Puts the nodes in this order and leaves those that are already right where they are. */
function inOrder(box, nodes) {
  nodes.forEach((n, i) => { if (box.children[i] !== n) box.insertBefore(n, box.children[i] ?? null) })
  while (box.children.length > nodes.length) box.lastChild.remove()
}
function drawAnswers() { drawAround(() => {
  const a = ANS; const rec = answered(); const form = rec.form
  const all = questions(form); const last = form.pages.length
  a.at = Math.min(a.at, last)
  const page = form.pages[a.at - 1]
  const empty = new Set(rec.missing.map((m) => m.item)).size
  part(a.head, [a.at, last, page?.title, rec.title, rec.score, rec.done, rec.total, a.only, rec.flagged.length, !!a.trial], () => [
    h('div', { class: 'row' },
      icoBtn('chevron-left', t('common.back'), () => a.trial ? endTrial() : go('inspections')),
      h('div', { class: 'gap' }, h('div', { class: 'sub clip' }, a.only ? rec.title : `${t('answer.page', { n: a.at + 1, of: last + 1 })} · ${rec.title}`), h('h1', { class: 'title clip' }, a.only ? t('answer.flags', { n: rec.flagged.length }) : page ? page.title || rec.checklist.title : t('answer.cover'))),
      !a.trial && btn(t('answer.words'), byWords, 'soft small', { icon: 'sparkles', id: 'by-words' }),
      h('div', { style: 'text-align:right' }, h('div', { class: 'sub' }, t('answer.score')), h('div', { class: 'score' }, score(rec.score))),
      !a.trial && moreBtn(() => inspectionMenu(a.base))),
    h('div', { class: 'track', role: 'progressbar', 'aria-label': t('answer.progress'), 'aria-valuenow': rec.done, 'aria-valuemin': 0, 'aria-valuemax': rec.total }, h('i', { style: `width:${rec.total ? rec.done / rec.total * 100 : 0}%` }))])

  const nodes = []
  const node = (key, make) => { if (!a.cards.has(key)) a.cards.set(key, make()); return a.cards.get(key) }
  const cards = (list) => list.forEach((q) => { const box = node(`q-${q.item.id}`, () => newCard(q.item)); drawCard(box, rec, q); nodes.push(box) })
  if (a.only) {
    const bad = all.filter((q) => rec.flagged.includes(q.item.id))
    cards(bad)
    if (!bad.length) nodes.push(node('none', () => h('div', { class: 'empty' }, svg('circle-check', 28), h('p', {}, t('answer.no_flags')))))
  } else {
    if (rec.sent_back && a.at === 0) { const box = node('back', () => h('div', { style: 'margin-top:12px' })); part(box, rec.sent_back, () => strip('', 'undo-2', t('inspect.sent_back', { why: rec.sent_back.why }))); nodes.push(box) }
    if (a.at === 0) {
      if (!a.trial) { const box = node('facts', () => h('section', { class: 'q', id: 'q-facts', style: 'margin-top:12px' })); drawFacts(box, rec); nodes.push(box) }
      cards(all.filter((q) => !q.page && isShown(rec, q)))
      if (!nodes.length) nodes.push(node('nothing', () => h('div', { class: 'empty' }, h('p', {}, t('answer.cover_empty')))))
    } else page.sections.forEach((s) => {
      const box = node(`part-${s.id}`, () => h('div', { id: `part-${s.id}`, class: 'partbox' }))
      const sum = rec.sections[s.id]; const lock = rec.locked.includes(s.id) ? gateOf(rec, s) : null
      part(box, [s.title, sum, lock?.id, sectionsOf(form).length], () => [
        h('div', { class: 'part' }, (s.title || page.sections.length > 1) && h('h2', {}, s.title || t('answer.part')), sum && sub(h('span', { class: 'num' }, `${sum.done}/${sum.total}`)), gap(), sum && sum.max > 0 && sectionsOf(form).length > 1 && sub(h('span', { class: 'num' }, score(sum)))),
        lock && strip('', 'lock', t('answer.locked', { title: lock.title || t('answer.part') }), btn(t('answer.pass'), () => passSection(lock), 'small'))])
      nodes.push(box)
      cards(all.filter((q) => q.section === s && isShown(rec, q)))
    })
  }
  inOrder(a.list, nodes); a.list.style.paddingTop = a.only ? '12px' : ''

  const ends = a.at === last || a.only
  part(a.foot, [a.at, last, a.only, a.tried && empty, form.approval, a.ending, !!a.trial], () => [
    a.tried && empty > 0 && h('div', { class: 'strip risk', role: 'alert' }, svg('circle-alert', 18), h('span', { class: 'gap' }, t('block.items', { n: empty })), btn(t('answer.first_empty'), firstEmpty, 'small')),
    !a.only && btn(t('common.previous'), () => turnPage(a.at - 1), '', { icon: 'chevron-left', disabled: a.at === 0 }), gap(),
    btn(t('answer.only_flags'), () => { a.only = !a.only; drawAnswers(); byId('page').scrollTo(0, 0) }, `quiet${a.only ? ' on' : ''}`, { icon: 'flag', id: 'only-flags', 'aria-pressed': a.only }),
    a.trial ? btn(t('edit.trial_end'), endTrial, ends ? 'go' : '') : btn(t(form.approval ? 'answer.ask_approval' : 'answer.finish'), finish, ends ? 'go' : '', { icon: 'check', id: 'finish', disabled: !!a.ending }),
    !ends && btn(t('common.next'), () => turnPage(a.at + 1), 'go')])
  part(a.aside, [a.at, sectionsOf(form).map(({ section: s }) => [s.title, rec.sections[s.id], rec.locked.includes(s.id)]), empty], () => [
    h('div', { class: 'sub', style: 'padding:8px' }, t('answer.parts')),
    sectionsOf(form).map(({ page: p, section: s }) => { const sum = rec.sections[s.id] ?? {}; const full = sum.total > 0 && sum.done === sum.total; return h('button', { type: 'button', 'aria-current': form.pages[a.at - 1] === p ? 'true' : null, onclick: () => { a.only = false; turnPage(form.pages.indexOf(p) + 1, `part-${s.id}`) } }, svg(rec.locked.includes(s.id) ? 'lock' : full ? 'circle-check' : 'chevron-right', 15), h('span', { class: 'gap' }, s.title || p.title || t('answer.part')), full && h('span', { class: 'sr' }, t('answer.full')), h('span', { class: 'sub num' }, `${sum.done ?? 0}/${sum.total ?? 0}`)) }),
    empty > 0 && h('div', { class: 'strip risk', style: 'margin:10px 0 0;font-size:13px' }, h('span', { class: 'gap' }, t('answer.empty_must', { n: empty })), link(t('answer.go_there'), firstEmpty))])
}) }
function turnPage(n, to = null) {
  flushTyping()
  ANS.at = Math.max(0, Math.min(ANS.base.form.pages.length, n)); ANS.only = false
  drawAnswers()
  if (to) byId(to)?.scrollIntoView({ block: 'start' }); else byId('page').scrollTo(0, 0)
}
function showQuestion(id) {
  const q = questions(ANS.base.form).find((x) => x.item.id === id)
  if (!q) return
  ANS.at = pageAt(ANS.base, q); ANS.only = false
  drawAnswers()
  const card = byId(`q-${id}`)
  card?.scrollIntoView({ block: 'center' })
  card?.querySelector('.ctrl button:not(:disabled), .ctrl input, .ctrl textarea')?.focus({ preventScroll: true })
}
function firstEmpty() { ANS.tried = true; const m = ANS.base.missing[0]; if (m) showQuestion(m.item) }
/** The part that has to be passed before this one opens. */
function gateOf(rec, section) {
  const all = sectionsOf(rec.form).map((x) => x.section)
  return all.slice(0, all.indexOf(section)).findLast((s) => s.gate && !rec.locked.includes(s.id)) ?? section
}
function passSection(section) {
  askWhy(t('answer.pass'), t('answer.pass_why'), t('answer.pass'), (why) => commit(null, null, 'inspection.pass', { section: section.id, why }, { windowed: true }))
}
/** A window with one text that must not be empty. `what(text)` keeps it open when it gives null. */
/** Reasons written for a record that changed meanwhile, for the next try. */
const WHY = {}
function askWhy(title, label, go, what, { danger = false } = {}) {
  const key = `${title} ${U.at.args.id}`
  const box = h('textarea', { rows: 3, maxlength: 1000, value: WHY[key] ?? '', oninput: () => { ok.disabled = !box.value.trim() } })
  const ok = btn(go, async () => { ok.disabled = true; if (await what(box.value.trim()) === null) ok.disabled = false; else m.close(true) }, `go${danger ? ' danger' : ''}`, { id: 'modal-go', disabled: !WHY[key] })
  delete WHY[key]
  const m = modal({ title, body: field(label, box, { must: true }), foot: [btn(t('common.cancel'), () => m.close(), 'quiet'), ok], dirty: () => !!box.value.trim() })
  m.keep = () => { WHY[key] = box.value.trim(); return !!WHY[key] }
}

// ---------- the first page ----------
function drawFacts(box, rec) {
  const set = (key) => (v) => { ANS.factsFrom ??= ANS.base; typing(`facts-${key}`, () => commitFacts({ [key]: v })) }
  const now = (key, props) => h('input', { ...props, value: props.value, oninput: (e) => set(key)(e.target.value), onchange: flushTyping })
  if (ANS.freshFacts) { box.shown = null; ANS.freshFacts = false }
  else if (box.contains(document.activeElement) && document.activeElement.matches('input, textarea') && !ANS.badFacts) return
  part(box, [rec.title, rec.at, rec.inspector, rec.place, rec.doc_no, rec.note, S.places, ANS.badFacts?.why], () => h('div', { class: 'fields' },
    field(t('field.title'), now('title', { type: 'text', maxlength: 200, value: rec.title }), { all: true }),
    field(t('field.at'), h('input', { type: 'datetime-local', value: rec.at ? typedOf(rec.at) : '', onchange: (e) => e.target.value && commitFacts({ at: e.target.value }) })),
    field(t('field.inspector'), personBox(rec.inspector, (who) => commitFacts({ inspector: who }), { label: t('field.inspector') })),
    field(t('field.place'), textBox(rec.place, S.places, set('place'), { label: t('field.place') })),
    field(t('field.doc_no'), now('doc_no', { type: 'text', maxlength: 200, value: rec.doc_no })),
    field(t('field.note'), h('textarea', { rows: 2, maxlength: 5000, value: rec.note ?? '', oninput: (e) => set('note')(e.target.value), onchange: flushTyping }), { all: true }),
    ANS.badFacts && h('div', { class: 'strip risk all', style: 'margin:0' }, h('span', { class: 'gap' }, ANS.badFacts.why), btn(t('common.retry'), ANS.badFacts.again, 'small'))))
}

// ---------- a question ----------
function newCard(item) {
  const box = h('section', { class: 'q', id: `q-${item.id}`, tabindex: -1, 'aria-label': item.ask })
  box.ask = h('div', {}); box.ctrl = h('div', { class: 'ctrl' }); box.more = h('div', {}); box.tools = h('div', { class: 'tools' })
  box.append(box.ask, box.ctrl, box.more, box.tools)
  return takesPhotos(box, (files) => addPhotos(item.id, files))
}
function drawCard(box, rec, { item, depth, section }) {
  const a = rec.answers[item.id] ?? { value: null, note: '', photos: [], actions: [], readings: [] }
  const needs = rec.missing.filter((m) => m.item === item.id).map((m) => m.why)
  const locked = !!section && rec.locked.includes(section.id)
  const flagged = rec.flagged.includes(item.id)
  box.className = `q${needs.length ? ' need' : ''}${flagged ? ' flag' : ''}${depth ? ' child' : ''}${locked ? ' locked' : ''}`
  box.style.marginLeft = depth > 1 ? `${depth * 20}px` : ''
  box.inert = locked
  part(box.ask, [item.ask, item.must, item.help], () => [h('p', { class: `ask${item.must ? ' must' : ''}` }, item.ask, item.must && h('span', { class: 'sr' }, ` (${t('answer.must')})`)), item.help && item.type !== 'measure' && h('p', { class: 'hint asked' }, item.help)])
  // A field that is being typed in is the newest there is.
  const live = box.ctrl.contains(document.activeElement) && document.activeElement.matches('input:not([type=range]), textarea') && TYPED.field === document.activeElement
  if (!live) part(box.ctrl, [item, a.value, item.type === 'photo' ? a.photos : 0, item.type === 'measure' ? [rec.measured[item.id], rec.previous?.[item.id], ANS.sample[item.id], ANS.retry[item.id], a.readings] : 0], () => CONTROLS[item.type]?.(item, a, rec) ?? null)
  const open = item.id in ANS.notes
  const older = (rec.older?.[item.id] ?? []).filter((o) => !a.actions?.includes(o.id))
  const linked = (a.actions ?? []).map((id) => rec.actions?.find((x) => x.id === id) ?? { id })
  const failed = [...ANS.failed.values()].filter((f) => f.id === item.id)
  const asks = needs.filter((w) => !['answer', 'measure'].includes(w) || ANS.tried)
  part(box.more, [open, a.note, a.photos, ANS.loading[item.id], linked, older, failed.map((f) => f.why), asks, item.type === 'measure' && [rec.measured[item.id]?.verdict, a.seen, rec.measured[item.id]?.last]], () => [
    item.type === 'measure' && ['out', 'critical'].includes(verdictOf(rec, item)) && outOfSpec(item, a, linked),
    open ? noteEditor(item, a) : a.note && h('div', { class: 'noted' }, a.note),
    (a.photos?.length > 0 || ANS.loading[item.id] > 0) && h('div', { class: 'photos' }, a.photos.map((id) => photo(id, { onremove: () => removePhoto(item.id, id) })), Array.from({ length: ANS.loading[item.id] ?? 0 }, () => h('span', { class: 'photo busy' }, spin()))),
    linked.map((x) => h('div', { class: 'linked' }, svg('list-checks'), h('button', { type: 'button', class: 'link gap', onclick: () => openAction(x.id) }, [x.no, x.title].filter(Boolean).join(' ') || t('kind.action')), x.status && statusPill('action', x.status))),
    !ANS.trial && older.map((o) => h('div', { class: 'linked' }, svg('link'), h('span', { class: 'gap' }, t('answer.older', { no: o.no }), h('span', { class: 'sub', style: 'display:block' }, o.title)), btn(t('answer.link'), () => commit(item.id, null, 'inspection.decide', { make: [], link: [{ item: item.id, action: o.id }], skip: [] }), 'small'))),
    asks.length > 0 && h('p', { class: 'badline asks' }, [...new Set(asks)].map((w) => t(`need.${w}`)).join(' ')),
    failed.map((f) => h('div', { class: 'strip risk', style: 'margin:10px 0 0', role: 'alert' }, h('span', { class: 'gap' }, f.why), btn(t('common.retry'), f.again, 'small')))])
  part(box.tools, [!!a.note, item.type, !!ANS.trial], () => [
    btn(t(a.note ? 'answer.note_edit' : 'common.note'), () => { ANS.notes[item.id] = a.note ?? ''; drawAnswers(); box.querySelector('.noting textarea')?.focus() }, 'quiet', { icon: 'message-square-plus' }),
    item.type !== 'photo' && !ANS.trial && btn(t('common.photo'), () => pickPhotos((files) => addPhotos(item.id, files)), 'quiet', { icon: 'image' }),
    !ANS.trial && btn(t('kind.action'), () => actionFrom(item), 'quiet', { icon: 'square-plus' })])
}
function noteEditor(item, a) {
  const keepNote = () => { const text = ANS.notes[item.id].trim(); if (!text) return; delete ANS.notes[item.id]; commit(item.id, { note: text }) }
  const box = h('textarea', { rows: 3, maxlength: 5000, value: ANS.notes[item.id], 'aria-label': t('common.note'), placeholder: t('answer.note_hint'), oninput: () => { ANS.notes[item.id] = box.value; ok.disabled = !box.value.trim() }, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) keepNote() } })
  const ok = btn(t('common.save'), keepNote, 'go small', { disabled: !ANS.notes[item.id].trim() })
  const shut = () => { delete ANS.notes[item.id]; drawAnswers() }
  return h('div', { class: 'noting' }, box, h('div', { class: 'bar' }, a.note && btn(t('common.delete'), () => { delete ANS.notes[item.id]; const old = a.note; putAnswer(item.id, { note: '' }, t('common.deleted'), () => ({ note: old })) }, 'quiet small danger'), gap(), btn(t('common.cancel'), shut, 'quiet small'), ok))
}
async function addPhotos(id, files) {
  const a = ANS
  if (a.trial) return
  const had = answered().answers[id]?.photos ?? []
  if (had.length + (a.loading[id] ?? 0) + files.length > 10) return sayError(new Error('error.photo_many'))
  const load = (n) => { a.loading[id] = Math.max(0, (a.loading[id] ?? 0) + n); if (ANS === a) drawAnswers() }
  load(files.length)
  const run = (async () => {
    const made = []
    for (const f of files) { try { made.push(await keepPhoto(f)) } catch (e) { sayError(e) } load(-1) }
    if (made.length && ANS === a) commit(id, { photos: [...(answered().answers[id]?.photos ?? []), ...made] })
    return { id, ok: made.length === files.length }
  })()
  a.uploads.add(run)
  await run
  a.uploads.delete(run)
}
function removePhoto(id, file) {
  const now = answered().answers[id]?.photos ?? []; const at = now.indexOf(file)
  putAnswer(id, { photos: now.filter((x) => x !== file) }, t('common.deleted'), (answer) => { const photos = (answer?.photos ?? []).filter((x) => x !== file); photos.splice(at, 0, file); return { photos } })
}
/** A new corrective action about this answer. */
function actionFrom(item) {
  flushTyping()
  const rec = answered(); const a = rec.answers[item.id]; const verdict = verdictOf(rec, item)
  const lacks = ['out', 'critical'].includes(verdict) && (item.help && !a?.seen ? 'need.seen' : !a?.note && 'need.note')
  if (lacks) { showQuestion(item.id); return say(t(lacks), { error: true }) }
  newAction({ title: (a?.note || item.ask).split('\n')[0].slice(0, 200), type: item.type === 'measure' ? 'nonconformity' : 'corrective', priority: verdict === 'critical' ? 'high' : 'medium', place: rec.place, source: { kind: 'inspection', id: rec.id, item: item.id, title: rec.title } })
}

// ---------- ways to answer ----------
const OPTION_TONE = (o) => o.flag ? 'red' : o.na ? 'blue' : o.color
const options = (item, on, onpick) => h('div', { class: `answers${item.options.length <= 3 && item.options.every((o) => o.text.length <= 16) ? ' across' : ''}`, role: 'group', 'aria-label': item.ask }, item.options.map((o) => h('button', { type: 'button', class: `ans ${OPTION_TONE(o)}`, 'aria-pressed': on(o.id), 'data-option': o.id, onclick: () => onpick(o.id) }, o.text)))
const typed = (item, to) => ({ oninput: (e) => typeOver(item, () => to(e.target.value)), onchange: flushTyping })
/** Notes which answer is typed over, so that one that comes from elsewhere meanwhile is not lost. */
function typeOver(item, what) {
  if (!ANS.began.has(item.id)) ANS.began.set(item.id, answered().answers[item.id]?.value ?? null)
  typing(item.id, what)
}
function commitTyped(item, value) {
  const was = ANS.began.get(item.id)
  ANS.began.delete(item.id)
  return commit(item.id, { value }, 'inspection.answer', null, { was })
}
const CONTROLS = {
  choice: (item, a) => options(item, (id) => a.value === id, (id) => reply(item, answered().answers[item.id]?.value === id ? null : id)),
  multi: (item, a) => options(item, (id) => (a.value ?? []).includes(id), (id) => { const had = answered().answers[item.id]?.value ?? []; if (!had.includes(id)) return commit(item.id, { value: [...had, id] }); const now = had.filter((x) => x !== id); reply(item, now.length ? now : null) }),
  check: (item, a) => h('div', { class: 'answers' }, h('button', { type: 'button', class: 'ans green', 'data-option': 'true', 'aria-pressed': !!a.value, onclick: () => reply(item, a.value ? null : true) }, t(a.value ? 'answer.checked' : 'answer.check'))),
  text: (item, a) => {
    const to = (v) => commitTyped(item, v.trim() || null)
    if (!item.stock) return h('textarea', { rows: 2, maxlength: 5000, 'aria-label': item.ask, value: a.value ?? '', ...typed(item, to) })
    const box = suggestBox({ value: a.value ?? '', label: item.ask, oninput: (v) => typeOver(item, () => to(v)), onpick: (v) => { dropTyping(item.id); to(v) }, find: findStock })
    box.querySelector('input').addEventListener('change', flushTyping)
    return box
  },
  number: (item, a) => {
    const bad = h('p', { class: 'badline', hidden: true }, t('error.number')); ANS.wrong.delete(item.id)
    const to = (v) => { const n = readNumber(v); const wrong = v.trim() !== '' && n === null; bad.hidden = !wrong; box.setAttribute('aria-invalid', wrong); isWrong(item.id, wrong); if (!wrong) commitTyped(item, n) }
    const box = h('input', { type: 'text', inputmode: 'decimal', class: 'num', style: 'max-width:200px', 'aria-label': item.ask, value: numberText(a.value), ...typed(item, to) })
    return [box, bad]
  },
  slider: (item, a) => {
    const { min = 0, max = 10, step = 1 } = item.range ?? {}
    const now = h('b', { class: 'num' }, a.value == null ? '–' : dec(a.value))
    return h('div', { class: 'sliding' }, h('div', { class: 'bar' }, now, gap(), a.value != null && link(t('answer.clear'), () => reply(item, null))),
      h('input', { type: 'range', min, max, step, value: a.value ?? min, class: a.value == null ? 'unset' : '', 'aria-label': item.ask, 'aria-valuetext': a.value == null ? t('answer.unset') : null, oninput: (e) => { now.textContent = dec(Number(e.target.value)) }, onchange: (e) => commit(item.id, { value: Number(e.target.value) }), onclick: (e) => { if (a.value == null && Number(e.target.value) === min) commit(item.id, { value: min }) } }),
      h('div', { class: 'bar sub num' }, dec(min), gap(), dec(max)))
  },
  date: (item, a) => h('div', { class: 'bar' }, h('input', { type: 'datetime-local', style: 'max-width:240px', 'aria-label': item.ask, value: a.value ?? '', onchange: (e) => commit(item.id, { value: e.target.value || null }) }), btn(t('answer.now'), () => reply(item, typedOf(Date.now())), 'quiet small')),
  signature: (item, a) => {
    const sign = async () => { const got = await askSign(item.ask, a.value?.name ?? answered().inspector?.name ?? ''); if (got) reply(item, { file: got.sign, name: got.name, at: Date.now() }) }
    if (ANS.trial) return btn(t('answer.sign'), () => commit(item.id, { value: a.value ? null : { file: null, name: personName(S.me), at: Date.now() } }), a.value ? 'soft' : '', { icon: a.value ? 'check' : 'pen-line' })
    return a.value ? h('div', { class: 'bar' }, signed(a.value.file, a.value.name), h('span', { class: 'gap' }, a.value.name, h('span', { class: 'sub', style: 'display:block' }, when(a.value.at))), btn(t('answer.sign_again'), sign, 'quiet small'), icoBtn('trash-2', t('common.delete'), () => reply(item, null))) : btn(t('answer.sign'), sign, '', { icon: 'pen-line' })
  },
  photo: (item, a) => a.photos?.length >= 10 ? null : h('button', { type: 'button', class: 'droparea', disabled: !!ANS.trial, onclick: () => pickPhotos((files) => addPhotos(item.id, files)) }, svg('camera', 20), h('span', {}, t('photo.drop'))),
  measure,
}
/** A number that cannot be read is not kept, so leaving and finishing look at it first. */
const isWrong = (id, wrong) => ANS?.wrong[wrong ? 'add' : 'delete'](id)
async function findStock(q) {
  const got = await call('stock', { q }).catch(() => ({ rows: [] }))
  const from = got.at ? `${t('common.from_stock')} · ${t('common.as_of', { date: day(got.at) })}` : t('common.from_stock')
  return got.rows.slice(0, 20).map((r) => ({ words: r.name, sub: [r.detail, r.sku].filter(Boolean).join(' · '), value: r.name, from }))
}

// ---------- measuring ----------
const VERDICT_TONE = { in: 'good', out: 'warn', critical: 'risk' }
/** The band of the spec, with the value on it. */
function specBand(spec, value, verdict) {
  const known = ['min', 'low', 'target', 'high', 'max'].map((k) => [k, spec?.[k]]).filter(([, v]) => v != null)
  if (!known.some(([k]) => k !== 'target')) return null
  const values = known.map(([, v]) => v); const least = Math.min(...values); const most = Math.max(...values)
  const wide = most - least || Math.abs(most) * 0.2 || 1
  const from = least - wide * (known.length > 1 ? 0.16 : 1); const to = most + wide * (known.length > 1 ? 0.16 : 1)
  const at = (v) => Math.max(0, Math.min(100, (v - from) / (to - from) * 100))
  const inside = (k, l, r) => h('i', { class: k, style: `left:${l == null ? 0 : at(l)}%;right:${r == null ? 0 : 100 - at(r)}%` })
  let edge = -100
  const ticks = known.filter(([k, v]) => { const room = at(v) - edge >= 8 && (k !== 'target' || !known.some(([o, w]) => o !== 'target' && Math.abs(at(w) - at(v)) < 8)); if (room) edge = at(v); return room })
  return h('div', { class: 'spec', role: 'img', 'aria-label': known.map(([k, v]) => `${t(`field.${k === 'target' ? 'goal' : k}`)} ${dec(v)}`).join(', ') }, h('div', { class: 'band' }, inside('near', spec.min, spec.max), inside('in', spec.low, spec.high)),
    ticks.map(([, v]) => h('span', { class: 'tick', style: `left:${at(v)}%` }, dec(v))), value != null && h('span', { class: `dot ${VERDICT_TONE[verdict] === 'good' ? '' : VERDICT_TONE[verdict] ?? ''}`, style: `left:${at(value)}%` }))
}
function measure(item, a, rec) {
  const m = rec.measured[item.id] ?? {}; const last = m.last ?? {}; const many = item.samples ?? 1
  const next = Array.from({ length: many }, (_, i) => i + 1).find((n) => !last[n])
  const n = Math.min(many, ANS.sample[item.id] ?? next ?? many)
  const r = last[n]; const again = !!ANS.retry[item.id]; const now = again ? null : r
  const pick = (to) => { ANS.sample[item.id] = to; delete ANS.retry[item.id]; drawAnswers() }
  const bad = h('p', { class: 'badline', hidden: true }, t('error.number')); ANS.wrong.delete(item.id)
  const keepValue = async (entered = false) => {
    const v = readNumber(box.value)
    const wrong = box.value.trim() !== '' && v === null
    bad.hidden = !wrong; box.setAttribute('aria-invalid', wrong); isWrong(item.id, wrong)
    if (v === null || (now && !now.skip && v === now.value) || box.sent === v) return
    box.sent = v; TYPED.field = null; ANS.sample[item.id] = n
    const got = await commit(item.id, null, 'inspection.measure', now && !now.skip ? { sample: n, reading: now.id, value: v } : { sample: n, value: v })
    if (!got) { box.sent = null; return }
    if (!ANS) return
    delete ANS.retry[item.id]
    const kept = got.record.measured[item.id]?.last ?? {}
    const free = Array.from({ length: many }, (_, i) => i + 1).find((x) => !kept[x])
    if (kept[n]?.verdict !== 'out' && kept[n]?.verdict !== 'critical' && free) { ANS.sample[item.id] = free; drawAnswers(); if (entered) byId(`q-${item.id}`)?.querySelector('.measure input')?.focus({ preventScroll: true }) } else drawAnswers()
  }
  const locked = !!now && !now.skip && !now.editable
  const box = h('input', { type: 'text', inputmode: 'decimal', class: 'num', 'aria-label': `${item.ask}${many > 1 ? ` ${t('answer.sample', { n, of: many })}` : ''}`, value: now && !now.skip ? numberText(now.value) : '', readOnly: locked, onchange: () => keepValue(), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); keepValue(true) } } })
  const prior = rec.previous?.[item.id]; const before = last[n - 1]
  const facts = [many > 1 && t('answer.sample', { n, of: many }), item.spec?.target != null && t('answer.target', { value: inUnit(item, item.spec.target) }), r?.try > 1 && t('answer.try', { n: r.try })].filter(Boolean).join(' · ')
  const past = [before && !before.skip && t('answer.before', { value: inUnit(item, before.value) }), prior && t('answer.previous', { value: prior.shown, date: day(prior.at) })].filter(Boolean).join(' · ')
  const counted = Object.values(last).filter((x) => !x.skip).length
  return [
    (facts || many > 1) && h('div', { class: 'bar', style: 'justify-content:space-between' }, h('span', { class: 'sub num' }, facts), many > 1 && h('span', { class: 'samples', role: 'group', 'aria-label': t('answer.samples') }, Array.from({ length: many }, (_, i) => { const s = last[i + 1]; const word = s ? s.skip ? t('verdict.skipped') : s.verdict ? t(`verdict.${s.verdict}`) : inUnit(item, s.value) : t('answer.unset'); return h('button', { type: 'button', class: s?.skip ? 'skipped' : VERDICT_TONE[s?.verdict] ?? '', 'aria-pressed': n === i + 1, 'aria-label': `${t('answer.sample', { n: i + 1, of: many })}, ${word}`, onclick: () => pick(i + 1) }, i + 1) }))),
    specBand(item.spec, now && !now.skip ? now.value : null, now?.verdict),
    h('div', { class: 'measure' }, box, item.spec?.unit && h('span', {}, item.spec.unit), now && (now.skip ? pill(t('verdict.skipped')) : verdictPill(now.verdict)), gap(),
      r && !again && btn(t('answer.again'), () => { ANS.retry[item.id] = true; drawAnswers(); byId(`q-${item.id}`).querySelector('.measure input').focus() }, 'small', { icon: 'rotate-ccw' }),
      again && btn(t('common.cancel'), () => { delete ANS.retry[item.id]; drawAnswers() }, 'quiet small'),
      !r && btn(t('answer.skip'), () => askWhy(t('answer.skip'), t('answer.skip_why'), t('answer.skip'), async (skip) => { const got = await commit(item.id, null, 'inspection.measure', { sample: n, skip }, { windowed: true }); if (got && ANS) { delete ANS.sample[item.id]; drawAnswers() } return got }), 'quiet small')),
    bad, now?.skip && h('p', { class: 'hint' }, now.skip), locked && h('p', { class: 'hint' }, t('answer.locked_value')), past && h('p', { class: 'hint num' }, past),
    counted > 1 && h('p', { class: 'hint num' }, [t('answer.avg', { value: inUnit(item, Math.round(m.avg * 1e4) / 1e4) }), t('answer.min', { value: dec(m.min) }), t('answer.max', { value: dec(m.max) }), m.skipped > 0 && t('answer.skipped', { n: m.skipped })].filter(Boolean).join(' · '))]
}
/** Outside the spec: the guidance first, then a note, measuring again and an action, in this order. */
function outOfSpec(item, a, linked) {
  const read = !item.help || a.seen
  const open = (n) => read && (n === 0 || !!a.note)
  const tried = (a.readings ?? []).some((r) => r.try > 1)
  const steps = [
    ['answer.do_note', !!a.note, () => { ANS.notes[item.id] = a.note ?? ''; drawAnswers(); byId(`q-${item.id}`).querySelector('.noting textarea')?.focus() }],
    ['answer.do_again', tried, () => { const last = answered().measured[item.id].last; const worst = Object.values(last).find((r) => r.verdict === 'critical') ?? Object.values(last).find((r) => r.verdict === 'out'); ANS.sample[item.id] = worst.sample; ANS.retry[item.id] = true; drawAnswers(); byId(`q-${item.id}`).querySelector('.measure input')?.focus() }],
    !ANS.trial && ['answer.do_action', linked.length > 0, () => actionFrom(item)],
  ].filter(Boolean)
  const now = steps.findIndex(([, done]) => !done)
  return [item.help && h('div', { class: 'noted', style: 'display:flex;gap:10px;align-items:center' }, h('span', { class: 'gap' }, item.help), a.seen ? pill(t('answer.seen'), 'good', 'check') : btn(t('answer.see'), () => commit(item.id, { seen: true }), 'small')),
    h('ol', { class: 'todos' }, steps.map(([key, done, what], n) => h('li', {}, btn(t(key), what, `small ${read && n === now ? 'soft' : 'quiet'}`, { icon: done ? 'circle-check' : null, disabled: !open(n), 'aria-label': done ? `${t(key)}, ${t('answer.full')}` : null }))))]
}

// ---------- by words ----------
/** Asks the AI. `stop()` lets go of it: a late answer changes nothing. */
function askAi(method, args) {
  let off = false
  const answer = call(method, args).then((r) => off ? null : r, (e) => { if (off) return null; throw e })
  return { answer, stop: () => { off = true } }
}
const waitingLine = (text, onstop) => h('div', { class: 'waiting', role: 'status' }, spin(), h('span', { class: 'gap' }, text), btn(t('common.stop'), onstop, 'quiet small'))
function byWords() {
  flushTyping()
  let asked = null; let text = ''
  const write = (error = null) => {
    asked = null
    const box = h('textarea', { id: 'words-text', rows: 5, maxlength: 5000, value: text, placeholder: t('answer.words_example'), oninput: () => { text = box.value; ok.disabled = !text.trim() } })
    const ok = btn(t('answer.words_read'), read, 'go', { id: 'words-read', icon: 'sparkles', disabled: !text.trim() })
    m.draw(h('div', { class: 'stack' }, field(t('answer.words_label'), box, { hint: t('common.sent_to_ai') }), error && h('p', { class: 'badline', role: 'alert' }, error)))
    m.foot(btn(t('common.cancel'), () => m.close(), 'quiet'), ok)
    box.focus()
  }
  const read = async () => {
    const job = asked = askAi('ai.answers', { id: ANS.id, text })
    m.draw(h('div', { class: 'stack' }, h('p', { class: 'prose' }, text), waitingLine(t('answer.words_wait'), () => { job.stop(); write() }))); m.foot()
    try { await ANS.line; const got = await job.answer; if (got && asked === job && OPEN.modal === m) got.rows.length ? choose(got) : plain(got.left || text, t('answer.words_none')) } catch (e) { if (OPEN.modal === m) write(errorText(e)) }
  }
  /** Adds the words to the note of the inspection. Gives why they were not kept, or null. */
  const keepRest = async (rest) => { await ANS.line; return commitFacts({ note: [answered().note, rest].filter(Boolean).join('\n') }, { windowed: true }) }
  /** The words no question took, to be kept as a note. They stay here until they are. */
  const plain = (rest, lead, error = null) => {
    text = rest
    const box = h('textarea', { rows: 5, maxlength: 5000, value: rest, oninput: () => { text = box.value; ok.disabled = !text.trim() } })
    const ok = btn(t('answer.words_note'), async () => {
      ok.disabled = true
      const why = await keepRest(text.trim())
      if (OPEN.modal !== m) return why && say(why, { error: true, ms: 7000 })
      if (why) return plain(text, lead, why)
      m.close(true); say(t('common.saved'))
    }, 'go', { id: 'words-save' })
    m.draw(h('div', { class: 'stack' }, h('p', {}, lead), field(t('answer.words_left'), box), error && h('p', { class: 'badline', role: 'alert' }, error)))
    m.foot(btn(t('answer.words_back'), () => write(), 'quiet'), gap(), ok)
  }
  const choose = (got) => {
    const on = new Set(got.rows.filter((r) => !r.answered)); let rest = !!got.left; let busy = false
    const ok = btn(t('answer.words_save'), save, 'go', { id: 'words-save' })
    const count = () => { ok.disabled = busy || (!on.size && !rest) }
    async function save() {
      busy = true; count()
      const a = ANS; const rows = [...on]; const keepLeft = rest
      const done = await Promise.all(rows.map((r) => { const had = answered().answers[r.item]?.note; const set = { ...(r.value != null ? { value: r.value } : {}), ...(r.note ? { note: had && had !== r.note ? `${had}\n${r.note}` : r.note } : {}) }; return commit(r.item, set) }))
      const n = done.filter(Boolean).length; const words = n ? t('answer.words_done', { n }) : ''
      const why = keepLeft && ANS === a ? await keepRest(got.left) : null
      if (ANS !== a) return
      if (why && OPEN.modal === m) return plain(got.left, words, why)
      m.close(true)
      const lost = n < rows.length && [...a.failed.values()].find((f) => rows.some((r) => r.item === f.id))
      if (lost) showQuestion(lost.id)
      say(why || lost ? [words, why || lost.why].filter(Boolean).join(' ') : words || t('common.saved'), why || lost ? { error: true, ms: 7000 } : {})
    }
    m.draw(h('div', { class: 'stack' }, h('div', { class: 'bar' }, pill(t('common.ai'), 'ai', 'sparkles'), sub(t('answer.words_check'))),
      h('ul', {}, got.rows.map((r) => h('li', { class: 'line' }, checkbox(h('span', {}, h('span', { class: 'strong' }, r.ask), h('span', { class: 'sub', style: 'display:block' }, t('answer.words_from', { text: r.from }), r.answered && ` · ${t('answer.words_had')}`), r.note && h('span', { class: 'sub', style: 'display:block' }, `${t('common.note')}: ${r.note}`)), on.has(r), (v) => { v ? on.add(r) : on.delete(r); count() }), gap(), r.shown && pill(r.shown, 'run')))),
      got.left && checkbox(h('span', {}, t('answer.words_left'), h('span', { class: 'sub prose', style: 'display:block' }, got.left)), rest, (v) => { rest = v; count() })))
    m.foot(btn(t('answer.words_back'), () => write(), 'quiet'), gap(), ok); count()
  }
  const m = modal({ title: t('answer.words'), dirty: () => !!text.trim(), onclose: () => asked?.stop() })
  write()
}

// ---------- the end ----------
/** Keeps everything that is still open: typed answers and notes, pictures on their way, and once more what failed. Gives what could not be kept. */
async function settle(a) {
  const tried = new Set()
  while (ANS === a) {
    flushTyping()
    for (const [id, note] of openNotes()) { delete a.notes[id]; commit(id, { note }) }
    for (const [key, f] of a.failed) if (!tried.has(key)) { tried.add(key); f.again() }
    if (a.badFacts && !tried.has(a)) { tried.add(a); a.badFacts.again() }
    drawAnswers()
    const lost = (await Promise.all([...a.uploads])).find((x) => !x.ok)
    const line = a.line; await line
    if (ANS !== a) return null
    const wrong = questions(a.base.form).find((q) => a.wrong.has(q.item.id) && isShown(a.base, q))
    if (wrong) return { item: wrong.item.id, words: t('error.number') }
    if (lost) return { item: lost.id }
    const failed = [...a.failed].find(([key]) => tried.has(key))
    if (failed) return { item: failed[1].id, words: failed[1].why }
    if (a.badFacts && tried.has(a)) return { words: a.badFacts.why }
    if (line === a.line && !a.later.size && !a.uploads.size && !a.failed.size && !a.badFacts && !openNotes().length) return null
  }
}
async function finish() {
  const a = ANS
  if (a.ending) return
  a.ending = true
  let r = null
  try {
    const why = await settle(a)
    if (ANS !== a) return
    if (why) { a.ending = false; if (why.item) showQuestion(why.item); else turnPage(0); if (why.words) say(why.words, { error: true, ms: 7000 }); return }
    r = await change('inspection.finish', { id: a.id, rev: a.base.rev }, { quiet: true, reload: false })
  } finally { a.ending = false }
  if (ANS !== a) return
  if (!r) return drawAnswers()
  if (r.blocked) {
    if (r.missing) { a.base = { ...a.base, missing: r.missing }; a.tried = true; a.only = false; drawAnswers() } else { drawAnswers(); say(r.blocked.map(whyText).join(' '), { error: true, ms: 7000 }) }
    return
  }
  leaveAnswers()
  await load(true)
  const flags = (r.flags ?? []).filter((f) => !f.actions?.length)
  if (flags.length) decideFlags(r.record, flags)
  else say(t(r.record.status === 'approval' ? 'answer.asked' : 'answer.finished'))
}
const dueFor = (priority) => { const n = S.prefs.due?.[priority]; if (n == null || priority === 'none') return ''; const d = asDate(S.today); d.setDate(d.getDate() + n); return dayOf(d.getTime()) }
/** Problem answers nobody has decided about, for an inspection that ended before. */
const openFlags = (rec) => questions(rec.form).filter((q) => rec.undecided?.includes(q.item.id)).map(({ item }) => ({ item, a: rec.answers[item.id] })).map(({ item, a }) => {
  const verdict = verdictOf(rec, item); const priority = verdict === 'critical' ? 'high' : 'medium'
  return { item: item.id, ask: item.ask, answer: shownAnswer(rec, item), note: a?.note, verdict, title: (a?.note || item.ask).split('\n')[0].slice(0, 200), priority, due: dueFor(priority), actions: [], older: rec.older?.[item.id] ?? [] }
})
/** What to do about each problem answer. The drafts of the rules are there at once; the AI rewrites only the ones nobody touched. */
function decideFlags(rec, flags) {
  const rows = flags.map((f) => ({ f, title: f.title, description: f.note ?? '', type: f.type ?? (f.verdict ? 'nonconformity' : 'corrective'), priority: f.priority, assignee: null, due: f.due ?? '', touched: false, ai: false, same: f.older?.[0] ?? null, end: null, bad: null }))
  let job = askAi('ai.actions', { id: rec.id }); let waiting = true; let note = null; let busy = false
  const left = () => rows.filter((r) => !r.end)
  const soon = async () => { await pressing; if (OPEN.modal === m) draw() }
  const all = { assignee: null, due: '' }
  const drafts = rows.map(() => h('div', { class: 'draft' })); const top = h('div', { class: 'stack', style: 'margin-bottom:8px' }); const bulk = h('div', {})
  const send = async (make, link, skip) => {
    if (busy) return
    const bad = make.filter((r) => !r.title.trim())
    if (bad.length) { bad.forEach((r) => { r.bad = t('error.required') }); return draw() }
    busy = true; draw()
    const got = await change('inspection.decide', { id: rec.id, make: make.map((r) => ({ item: r.f.item, title: r.title.trim(), description: r.description, type: r.type, priority: r.priority, assignee: r.assignee, due: r.due || null })), link: link.map((r) => ({ item: r.f.item, action: r.same.id })), skip: skip.map((r) => r.f.item) })
    busy = false
    if (got) { make.forEach((r, n) => { r.end = { made: got.made?.[n] } }); link.forEach((r) => { r.end = { linked: r.same } }); skip.forEach((r) => { r.end = { skipped: true } }) }
    if (!left().length) { job?.stop(); waiting = false }
    draw()
  }
  const drawRow = (r, n) => {
    const box = drafts[n]
    if (r.end) { const x = r.end.made ?? r.end.linked; return part(box, ['end', r.end], () => h('div', { class: 'bar' }, svg(r.end.skipped ? 'minus' : 'circle-check', 16), h('span', { class: 'gap' }, r.f.ask), r.end.skipped ? sub(t('finish.skipped')) : link(t(r.end.made ? 'finish.made' : 'finish.linked', { no: x?.no ?? '' }), async () => { if (await m.close()) openAction(x.id) }))) }
    const mine = (key) => (v) => { r[key] = v; r.touched = true; if (key === 'priority' && !r.dated) r.due = dueFor(v); soon() }
    // Drawing the row anew would break a character that is still being made.
    const mineNow = () => { r.touched = true; box.querySelector('.pill.ai')?.remove() }
    part(box, [r.ai, r.priority, r.type, r.due, r.assignee, r.same, r.bad, busy, r.fresh], () => [
      h('div', { class: 'bar' }, h('span', { class: 'strong gap' }, r.f.ask), r.f.answer && pill(r.f.answer, r.f.verdict === 'out' ? 'warn' : 'risk')),
      r.f.note && h('p', { class: 'sub' }, r.f.note),
      h('div', { class: 'stack', style: 'gap:8px;margin-top:8px' },
        h('input', { type: 'text', maxlength: 200, value: r.title, 'aria-label': t('field.title'), 'aria-invalid': r.bad ? 'true' : null, oninput: (e) => { r.title = e.target.value; r.bad = null; e.target.removeAttribute('aria-invalid'); box.querySelector('.badline')?.remove(); mineNow() } }), r.bad && h('p', { class: 'badline' }, r.bad),
        h('textarea', { rows: 2, maxlength: 5000, value: r.description, placeholder: t('field.description'), 'aria-label': t('field.description'), oninput: (e) => { r.description = e.target.value; mineNow() } }),
        h('div', { class: 'trio pair' }, select(r.type, wordsFor('action_type', ACTION_TYPES), mine('type'), { 'aria-label': t('action_type.title') }), select(r.priority, ['none', 'low', 'medium', 'high'].map((p) => [p, t(`priority.${p}`)]), mine('priority'), { 'aria-label': t('priority.title') }), personBox(r.assignee, mine('assignee'), { label: t('field.assignee') }), h('input', { type: 'date', value: r.due, 'aria-label': t('field.due'), onchange: (e) => { r.dated = true; mine('due')(e.target.value) } })),
        r.same && h('div', { class: 'linked', style: 'margin:0' }, svg('link'), h('span', { class: 'gap' }, t('finish.same', { no: r.same.no }), h('span', { class: 'sub', style: 'display:block' }, r.same.title)), btn(t('answer.link'), () => send([], [r], []), 'small', { disabled: busy })),
        h('div', { class: 'bar' }, r.ai && !r.touched && pill(t('common.ai'), 'ai', 'sparkles'), gap(), btn(t('finish.skip'), () => send([], [], [r]), 'quiet small', { disabled: busy }), btn(t('finish.make'), () => send([r], [], []), 'soft small', { disabled: busy })))])
    box.querySelectorAll('input[type=text]').forEach((i) => { if (i.getAttribute('role') === 'combobox') i.placeholder = t('field.assignee') })
  }
  const draw = () => drawAround(() => {
    part(top, [waiting, note], () => waiting ? waitingLine(t('finish.wait'), () => { job.stop(); waiting = false; draw() }) : note && h('p', { class: 'hint' }, note))
    part(bulk, [left().length > 1, all.due], () => left().length > 1 && h('details', { class: 'fold' }, h('summary', {}, h('span', { class: 'chev' }, svg('chevron-right')), t('finish.together')), h('div', { class: 'in trio pair' }, field(t('field.assignee'), personBox(all.assignee, (v) => { all.assignee = v; left().forEach((r) => { r.assignee = v }); soon() }, { label: t('field.assignee') })), field(t('field.due'), h('input', { type: 'date', value: all.due, onchange: (e) => { all.due = e.target.value; left().forEach((r) => { r.due = all.due; r.dated = true }); soon() } })))))
    rows.forEach(drawRow)
    if (left().length) m.foot(btn(t('finish.skip_all'), () => send([], [], left()), 'quiet', { id: 'skip-all', disabled: busy }), btn(t('finish.make_all'), () => send(left(), [], []), 'go', { id: 'make-all', disabled: busy }))
    else m.foot(btn(t('inspect.report_open'), () => { m.close(true); go('inspection', { id: rec.id, view: 'report' }) }, '', { icon: 'file-text' }), btn(t('common.close'), () => m.close(true), 'go', { id: 'finish-close' }))
  })
  const m = modal({ title: t('answer.flags', { n: rows.length }), body: [top, bulk, drafts], dirty: () => busy || left().some((r) => r.touched || r.dated || r.assignee), onclose: () => job.stop() })
  draw()
  job.answer.then((got) => {
    if (!got) return
    waiting = false
    if (got.by === 'rules') note = t('finish.rules')
    else for (const x of got.rows) {
      const r = rows.find((y) => y.f.item === x.item)
      if (!r || r.end) continue
      if (x.same) r.same = x.same
      if (r.touched) continue
      Object.assign(r, { title: x.title || r.title, description: x.description || r.description, type: x.type || r.type, priority: x.priority || r.priority, ai: true, fresh: 1 })
      if (!r.dated) r.due = dueFor(r.priority)
    }
    if (OPEN.modal === m) draw()
  }).catch((e) => { console.error(e); waiting = false; note = t('finish.rules'); if (OPEN.modal === m) draw() })
}

// ---------- trying a form without keeping anything ----------
/** Works out what the server would say, for a form that is not saved yet. */
function trialRun(title, form) {
  const answers = {}; const passed = new Set()
  const judge = (spec, v) => !spec || !['min', 'low', 'high', 'max'].some((k) => spec[k] != null) ? null : (spec.min != null && v < spec.min) || (spec.max != null && v > spec.max) ? 'critical' : (spec.low != null && v < spec.low) || (spec.high != null && v > spec.high) ? 'out' : 'in'
  const worst = (list) => ['critical', 'out', 'in'].find((x) => list.includes(x)) ?? null
  const record = () => {
    const measured = {}; const visible = []; const flagged = []; const missing = []; const sections = {}; const locked = []
    const total = { got: 0, max: 0, done: 0, total: 0 }
    const visit = (item, sum) => {
      const a = answers[item.id] ?? {}; const v = a.value; visible.push(item.id)
      const last = Object.fromEntries((a.readings ?? []).map((r) => [r.sample, r]))
      const read = Object.values(last).filter((r) => !r.skip)
      if (item.type === 'measure' && Object.keys(last).length) { const values = read.map((r) => r.value); measured[item.id] = { last, verdict: worst(read.map((r) => r.verdict)), avg: values.reduce((x, y) => x + y, 0) / (values.length || 1), min: Math.min(...values), max: Math.max(...values), skipped: Object.keys(last).length - read.length } }
      const picked = item.options?.filter((o) => item.type === 'multi' ? v?.includes(o.id) : v === o.id) ?? []
      const done = item.type === 'measure' ? Object.keys(last).length >= (item.samples ?? 1) : item.type === 'photo' ? a.photos?.length > 0 : v != null
      const scores = item.options?.filter((o) => !o.na).map((o) => o.score ?? 0) ?? []
      const [got, max] = picked.some((o) => o.na) ? [0, 0] : item.type === 'choice' ? [picked[0]?.score ?? 0, Math.max(0, ...scores)] : item.type === 'multi' ? [picked.reduce((n, o) => n + (o.score ?? 0), 0), scores.reduce((n, s) => n + Math.max(0, s), 0)] : item.type === 'check' ? [v ? item.score ?? 0 : 0, Math.max(0, item.score ?? 0)] : item.type === 'slider' && item.scored ? [v ?? 0, item.range?.max ?? 0] : [0, 0]
      for (const s of [sum, total]) if (s) { s.got += got; s.max += max; s.done += done ? 1 : 0; s.total++ }
      const verdict = measured[item.id]?.verdict
      if (picked.some((o) => o.flag) || verdict === 'out' || verdict === 'critical') flagged.push(item.id)
      if (item.must && !done) missing.push({ item: item.id, why: item.type === 'measure' ? 'measure' : 'answer' })
      if (item.help && !a.seen && (verdict === 'out' || verdict === 'critical')) missing.push({ item: item.id, why: 'seen' })
      for (const r of item.rules ?? []) {
        const values = item.type === 'measure' ? read.map((x) => x.value) : v == null ? [] : [v]
        const hit = item.type === 'check' ? !!v !== !!r.when.options?.includes('off') : r.when.op === 'is' ? picked.some((o) => r.when.options?.includes(o.id)) : values.some((x) => r.when.op === 'over' ? x > r.when.a : r.when.op === 'under' ? x < r.when.a : x >= r.when.a && x <= r.when.b)
        if (!hit) continue
        if (r.need?.note && !a.note) missing.push({ item: item.id, why: 'note' })
        r.items?.forEach((x) => visit(x, sum))
      }
    }
    form.cover?.forEach((x) => visit(x, null))
    let shut = false
    for (const { section } of sectionsOf(form)) {
      const sum = sections[section.id] = { got: 0, max: 0, done: 0, total: 0 }; const from = [flagged.length, missing.length]
      section.items.forEach((x) => visit(x, sum))
      if (shut) locked.push(section.id)
      if (section.gate && !passed.has(section.id) && (flagged.length > from[0] || missing.length > from[1])) shut = true
    }
    const full = (s) => ({ ...s, pct: s.max > 0 ? Math.round(s.got / s.max * 10000) / 100 : null })
    return { id: 'trial', rev: 0, title: title || t('edit.untitled'), checklist: { title }, form, answers: { ...answers }, visible, flagged, missing, locked, measured, sections: Object.fromEntries(Object.entries(sections).map(([k, s]) => [k, full(s)])), score: full(total), done: total.done, total: total.total, inspector: S.me, actions: [] }
  }
  const act = (method, args) => {
    const a = { note: '', photos: [], actions: [], readings: [], value: null, ...answers[args.item] }
    if (method === 'inspection.pass') passed.add(args.section)
    else if (method === 'inspection.measure') {
      const item = questions(form).find((q) => q.item.id === args.item).item
      const r = { id: args.reading ?? `r${Math.random()}`, sample: args.sample, value: args.value ?? null, skip: args.skip ?? null, verdict: args.skip ? null : judge(item.spec, args.value), at: Date.now(), editable: true, try: a.readings.filter((x) => x.sample === args.sample && x.id !== args.reading).length + 1 }
      answers[args.item] = { ...a, readings: [...a.readings.filter((x) => x.id !== args.reading), r] }
    } else answers[args.item] = { ...a, ...args.set }
    return { record: record() }
  }
  return { act, record }
}

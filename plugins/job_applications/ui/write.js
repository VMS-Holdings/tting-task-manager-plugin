// The writing screen: one card, its questions, and the answer that saves itself.
/** { id, card, at: the question on the screen, keep, adding: an open form, gone } */
let W = null
/** Answers by question. One that is not saved yet stays here even when the screen is left. */
const writers = new Map()
const lines = (text) => (text ?? '').replace(/\r\n?/g, '\n')

function writerOf(q, cardId) {
  let w = writers.get(q.id)
  if (w) return w
  const box = h('textarea', { id: 'answer', spellcheck: 'false', value: lines(q.answer) })
  // `state`: saved, waiting, saving, failed, long, clash, trash, deleted
  w = { id: q.id, card_id: cardId, q, box, base: q.answer, text: lines(q.answer), state: 'saved', touched: false, placed: false, timer: 0, chain: Promise.resolve(), theirs: null }
  box.addEventListener('input', () => {
    w.text = box.value
    w.touched = w.placed = true
    if (['saved', 'saving', 'failed', 'long'].includes(w.state)) w.state = 'waiting'
    clearTimeout(w.timer)
    w.timer = setTimeout(() => saveAnswer(w, 'auto'), 1500)
    drawAnswer()
  })
  box.addEventListener('focus', () => { w.placed = true })
  box.addEventListener('blur', () => { if (w.later) takeAnswer(w, w.later) })
  writers.set(q.id, w)
  return w
}
const unsaved = (w) => w.text !== lines(w.base)
/** The answer as the server has it now. Only for a box that holds nothing unsaved. */
function setAnswer(w, q) {
  w.q = q
  w.base = q.answer
  w.text = lines(q.answer)
  w.later = null
  w.theirs = null
  w.state = 'saved'
  writeInto(w.box, w.text)
}
/** A new reading of the board. What is not saved stays in the box, and so does a character that is not finished. */
function takeAnswer(w, q) {
  w.q = q
  w.later = null
  if (w.state === 'trash' && !W?.card.trashed) { w.state = 'waiting'; saveAnswer(w, 'auto') }
  if (q.answer === w.base || unsaved(w) || w.state === 'saving' || w.theirs) return
  if (typedIn(w.box) && TYPED.composing) { w.later = q; return }
  setAnswer(w, q)
}

/**
 * One saving after another for each question. `why`: `auto` while writing, `leave` when the question is left, `manual` for
 * the button. An answer nobody changed is not sent, except by the button.
 */
function saveAnswer(w, why, force = false) {
  clearTimeout(w.timer)
  w.chain = w.chain.then(() => sendAnswer(w, why, force)).catch((e) => { w.state = 'failed'; w.error = errorText(e); console.error(e) }).then(() => { if (W?.at === w.id) drawAnswer() })
  return w.chain
}
async function sendAnswer(w, why, force) {
  if (['trash', 'deleted'].includes(w.state)) return null
  if (w.theirs != null && !force) { if (why === 'leave') await keepMine(w); return null }
  const text = w.text
  if (!force && why !== 'manual' && !unsaved(w) && !(why === 'leave' && w.touched)) return null
  if (lettersOf(text) > ANSWER_TOP) { w.state = 'long'; return null }
  w.state = 'saving'
  if (W?.at === w.id) drawAnswer()
  const r = await call('answer.save', { id: w.id, base: w.base, text, why, ...(force && { force: true }) })
  if (r.gone) { w.state = r.gone; await answerGone(w); return r }
  if (r.conflict && lines(r.conflict.answer) !== text) {
    w.theirs = r.conflict.answer
    w.state = 'clash'
    return r
  }
  w.theirs = null
  w.base = r.conflict ? r.conflict.answer : r.question.answer
  if (r.question) w.q = r.question
  if (why !== 'auto') w.touched = false
  w.state = unsaved(w) ? 'waiting' : 'saved'
  load()
  return r
}
/** Puts an answer that is not saved among the kept versions, before something else takes its place. */
async function keepMine(w) {
  if (!unsaved(w) || w.keptMine === w.text) return
  await call('answer.keep', { id: w.id, text: w.text })
  w.keptMine = w.text
}
/** Everything that was written, before the page goes out of sight. */
const flushAnswers = (why = 'leave') => Promise.all([...writers.values()].map((w) => saveAnswer(w, why)))

// ---------- opening and leaving ----------
async function openWrite(id, question = null) {
  let r
  try { r = await call('card.get', { id }) } catch (e) { return sayError(e) }
  if (r.gone) { say(t('clash.gone'), { error: true }); return load() }
  if (W && !await leaveWrite()) return
  if (U.view !== 'write') U.scroll = scrollY
  W = { id, card: r.card, at: null, adding: null, gone: null }
  U.view = 'write'
  for (const q of r.card.questions) { const w = writers.get(q.id); if (w) takeAnswer(w, q) }
  const first = r.card.questions.find((q) => q.id === question) ?? r.card.questions.find((q) => q.status !== 'done') ?? r.card.questions[0]
  buildWrite()
  draw()
  scrollTo(0, 0)
  await openQuestion(first?.id ?? null)
}
function buildWrite() {
  put('write', h('div', { id: 'write-head' }), h('div', { id: 'write-note' }), h('div', { id: 'questions' }), h('div', { class: 'desk' }, h('div', { id: 'editor' }), h('aside', { id: 'side' })))
}
async function openQuestion(id, focus = true) {
  leaveQuestion()
  W.at = id
  W.adding = null
  W.keep = null
  buildEditor()
  buildSide()
  drawWrite()
  if (focus && id && !narrow.matches) writers.get(id).box.focus({ preventScroll: true })
  await readDraft()
}
function leaveQuestion() {
  const w = writers.get(W?.at)
  if (!w) return
  W.keep?.flush()
  saveAnswer(w, 'leave').then(() => { if (W?.at !== w.id && w.state === 'saved') writers.delete(w.id) })
}
const sureToLeave = async () => !W.adding?.written() || confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true)
/** To a question by its tab. */
async function turnTo(id, focus) {
  if (await sureToLeave() && W?.card.questions.some((q) => q.id === id)) await openQuestion(id, focus)
}
/** False: something in a form was not to be lost. */
async function leaveWrite() {
  if (!await sureToLeave()) return false
  leaveQuestion()
  W = null
  put('write')
  return true
}

// ---------- what is seen ----------
function drawWrite() {
  const c = W.card
  paint('write-head', [c.company, c.role, c.stage, c.due, c.stage === 'writing' && cardDeadline(c)], () => [
    btn([svg('left', 15), t('write.back')], () => show('board'), 'quiet', { id: 'back' }),
    h('div', { class: 'who' }, h('h1', {}, c.company), c.role && h('p', {}, c.role)),
    c.due && h('button', { type: 'button', class: 'pill', id: 'write-due', title: t('field.deadline'), onclick: () => openCard(c.id, null, 'deadline') }, dueMark(c.due), c.deadline_kind === 'date' && h('span', { class: 'hint num' }, whenText(c.deadline_date, c.deadline_time)), svg('pencil', 12)),
    stageBtn(c), h('span', { class: 'gap' }),
    btn([svg('copy', 15), t('panel.copy_all')], () => copyAll(c.id), 'quiet', { id: 'copy-answers' })])
  drawCardNote()
  drawTabs()
}
function drawTabs() {
  marked()
  const list = W.card.questions
  const states = list.map((q) => { const w = writers.get(q.id); return w ? statusOf(w.text, q) : q.status })
  paint('questions', [list.map((q) => q.id), states, W.at, !!W.adding], () => list.length > 0 && [
    h('div', { class: 'qtabs', role: 'tablist', onkeydown: (e) => {
      const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key], n = list.findIndex((q) => q.id === W.at) + by
      if (by && list[n]) { e.preventDefault(); turnTo(list[n].id, false).then(() => byId('questions').querySelector('[aria-selected=true]')?.focus()) }
    } }, list.map((q, n) => {
      const on = q.id === W.at && !W.adding
      return h('span', { class: 'qtab' + (on ? ' on' : '') }, h('button', { type: 'button', role: 'tab', 'data-id': q.id, 'data-question': q.id, 'aria-selected': String(on), tabindex: q.id === W.at ? 0 : -1, title: q.text, onclick: () => turnTo(q.id) }, h('b', {}, t('write.tab', { n: n + 1 })), statusMark(states[n])),
        on && icoBtn('dots', t('write.menu', { n: n + 1 }), (e) => questionMenu(e.currentTarget, q, n), { id: 'question-menu', 'aria-haspopup': 'menu' }))
    })),
    !W.adding && btn([svg('plus', 14), t('panel.add_question')], () => addHere(false), 'small quiet', { id: 'add-question' })])
}
const questionMenu = (anchor, q, n) => openMenu(anchor, t('write.menu', { n: n + 1 }), [
  { text: t('write.move_left'), value: 'left', disabled: !n, run: () => moveQuestion(q, -1) },
  { text: t('write.move_right'), value: 'right', disabled: n === W.card.questions.length - 1, run: () => moveQuestion(q, 1) },
  { text: t('common.delete'), value: 'delete', danger: true, run: () => deleteQuestion(q, n) },
])
const moveQuestion = (q, by) => once('question', async () => { await call('question.move', { id: q.id, by }); await load(); byId('question-menu')?.focus() })
const deleteQuestion = (q, n) => once('question', async () => {
  const w = writers.get(q.id)
  if ((w?.text ?? q.answer).trim() && !await confirmAsk(t('write.delete_title'), t('write.delete_body'), t('common.delete'), true)) return
  if (w) { clearTimeout(w.timer); await w.chain }
  await call('question.delete', { id: q.id })
  writers.delete(q.id)
  W.at = null
  W.keep = null
  const rest = W.card.questions.filter((x) => x.id !== q.id)
  W.card = { ...W.card, questions: rest }
  await openQuestion(rest[Math.min(n, rest.length - 1)]?.id ?? null)
  await load()
  say(t('write.question_deleted'))
})
function addHere(many) {
  leaveQuestion()
  const before = W.at
  const back = () => openQuestion(before ?? W.card.questions[0]?.id ?? null)
  const form = questionForm(W.id, { many, cancel: back, ongone: (gone) => { W.gone = gone; drawCardNote() }, done: (ids) => led(async () => { W.adding = null; await load(); if (W) openQuestion(ids[0]) }, true) })
  W.adding = { ...form.mine, many }
  W.keep = null
  put('editor', h('div', { class: 'addhere' }, h('h2', {}, t(many ? 'panel.paste_questions' : 'panel.add_question')), form))
  put('side')
  drawTabs()
  byId('new-question').focus()
}

function buildEditor() {
  const q = W.card.questions.find((x) => x.id === W.at)
  if (!q) return put('editor', h('div', { class: 'none' }, h('p', {}, t('write.none')), h('div', { class: 'acts' }, addButtons(addHere))))
  const w = writerOf(q, W.id)
  const keep = W.keep = keeper({ id: q.id, method: 'question.update', values: q, pick: (r) => r.question, ongone: (gone) => { w.state = gone; answerGone(w) } })
  const text = keep.field('text', textBox(q.text, { label: t('field.question'), max: 1000, area: true, class: 'grows question', id: 'question-text', needed: 'error.question_text' }), (x) => x.text)
  const limit = keep.field('limit', limitBox(q, { id: 'limit' }), ({ limit: n, unit, spaces }) => ({ limit: n, unit, spaces }))
  w.box.placeholder = t('write.placeholder')
  w.box.setAttribute('aria-label', t('field.answer'))
  put('editor', h('div', { class: 'ask' }, text.box.el, text.note, h('div', { class: 'limits' }, h('span', { class: 'hint' }, t('write.limit_label')), limit.box.el), limit.note),
    h('div', { id: 'answer-note' }), w.box,
    h('div', { id: 'answer-alerts' }),
    h('div', { class: 'state' }, h('button', { type: 'button', id: 'count', 'aria-expanded': 'false', title: t('count.all'), onclick: () => { U.counts = !U.counts; drawAnswer() } }), h('span', { id: 'saved', role: 'status' }), h('span', { class: 'gap' }),
      btn(t('write.keep_now'), keepRecord, 'small quiet', { id: 'keep-now' }), btn(t('write.history'), openHistory, 'small quiet', { id: 'history' })),
    h('div', { id: 'counts' }))
  growAll(byId('editor'))
  drawAnswer()
}
const keepRecord = () => once('keep', async () => {
  const w = writers.get(W.at)
  let r = null
  w.chain = w.chain.then(async () => { r = await sendAnswer(w, 'manual', false) })
  try { await w.chain } catch (e) { w.chain = Promise.resolve(); w.state = 'failed'; throw e } finally { drawAnswer() }
  if (r?.question) say(t(r.kept ? 'write.kept' : 'write.kept_same'))
})

/** What follows the answer as it is written: its length, whether it is saved, and what to look at. Never the box itself. */
function drawAnswer() {
  const w = writers.get(W?.at)
  if (!w || !byId('count') || W.adding) return
  const q = W.card.questions.find((x) => x.id === w.id) ?? w.q, n = count(w.text, q.unit, q.spaces), over = q.limit && n > q.limit ? n - q.limit : 0
  paint('count', [n, q.limit, q.unit, q.spaces], () => [h('b', { class: over ? 'over' : null }, over ? `${countText(n, q)} · ${t('count.over_' + q.unit, { n: over })}` : countText(n, q)), h('span', { class: 'hint' }, spacesText(q)), svg('chevron', 12)])
  byId('count').setAttribute('aria-expanded', String(!!U.counts))
  paint('counts', [!!U.counts, U.counts && w.text], () => U.counts && h('table', {}, h('caption', {}, t('count.all')), h('thead', {}, h('tr', {}, h('td'), h('th', { scope: 'col' }, t('count.with_spaces')), h('th', { scope: 'col' }, t('count.without_spaces')))),
    h('tbody', {}, UNITS.map((u) => h('tr', {}, h('th', { scope: 'row' }, t('unit.' + u)), u === 'words' ? h('td', { colspan: 2 }, comma(count(w.text, u, true))) : [true, false].map((s) => h('td', {}, comma(count(w.text, u, s)))))))))
  const state = { saved: 'saved', waiting: 'saving', saving: 'saving', failed: 'unsaved' }[w.state]
  paint('saved', [w.state], () => w.state === 'long' ? h('span', { class: 'bad' }, t('error.answer_long')) : state && [h('span', { class: w.state === 'failed' ? 'bad' : 'hint' }, t('write.' + state)), w.state === 'failed' && link(t('write.save_again'), () => saveAnswer(w, 'auto'), { id: 'save-again' })])
  const holes = blanksIn(w.text), low = w.text.toLowerCase()
  const others = (w.q.others ?? []).filter((x) => low.includes(x.toLowerCase()))
  paint('answer-alerts', [holes, others], () => [
    holes > 0 && h('div', { class: 'alert' }, svg('pencil', 13), h('span', {}, t('write.blanks', { n: holes })), link(t('write.next_blank'), () => nextBlank(w), { id: 'next-blank' })),
    others.length > 0 && h('div', { class: 'alert' }, svg('alert', 13), h('span', {}, t('write.others', { names: others.join(', ') })))])
  drawAnswerNote(w)
  drawTabs()
}
function nextBlank(w) {
  const all = [...w.text.matchAll(BLANK)]
  const m = all.find((x) => x.index >= w.box.selectionEnd) ?? all[0]
  w.box.focus()
  w.box.setSelectionRange(m.index, m.index + m[0].length)
}

// ---------- changed or gone somewhere else ----------
function drawAnswerNote(w) {
  paint('answer-note', [w.theirs, w.state === 'deleted' && W.gone !== 'deleted'], () => {
    if (w.theirs != null) return clashNotice(w.theirs, {
      mine: () => saveAnswer(w, 'auto', true),
      take: () => once('take', async () => { await keepMine(w); setAnswer(w, { ...w.q, answer: w.theirs }); drawAnswer(); await load() }),
    })
    if (w.state === 'deleted' && W.gone !== 'deleted') return notice(t('clash.gone'), [[t('clash.save_new'), () => once('renew', () => renewQuestion(w)), 'save-new'], [t('clash.copy_mine'), () => toClipboard(w.text), 'copy-mine']])
  })
}
async function answerGone(w) {
  if (W?.id === w.card_id) {
    if (w.state === 'trash') W.gone = 'trash'
    else if ((await call('card.get', { id: w.card_id })).gone) W.gone = 'deleted'
    if (W?.at === w.id) { drawCardNote(); drawAnswer() }
  } else if (unsaved(w)) say(t(w.state === 'trash' ? 'clash.in_trash' : 'clash.gone'), { error: true, ms: 10000, acts: [[t('clash.copy_mine'), () => toClipboard(w.text)]] })
}
async function renewQuestion(w) {
  const { text, limit, unit, spaces } = { ...w.q, ...W.keep?.values }
  const r = await call('question.add', { card_id: w.card_id, questions: [{ text, limit, unit, spaces, answer: w.text }] })
  if (r.gone) { W.gone = r.gone; return drawCardNote() }
  writers.delete(w.id)
  W.at = null
  W.keep = null
  await load()
  await openQuestion(r.ids[0])
}
const mineOf = (id) => [...writers.values()].filter((w) => w.card_id === id && unsaved(w))
function drawCardNote() {
  const gone = W.gone ?? (W.card.trashed ? 'trash' : null), mine = mineOf(W.id), written = mine.length > 0 || !!W.keep?.dirty().length || !!W.adding?.written()
  paint('write-note', [gone, written], () => {
    if (!gone) return null
    const words = () => [W.keep?.written(), ...mineOf(W.id).map((w) => w.text), W.adding?.text()].filter(Boolean).join('\n\n')
    return notice(t(gone === 'trash' ? 'clash.in_trash' : 'clash.gone'), [gone === 'trash' && [t(written ? 'clash.revive' : 'trash.restore'), revive, 'revive'], written && [t('clash.copy_mine'), () => toClipboard(words()), 'copy-mine']])
  })
}
const revive = () => once('revive', async () => {
  await call('card.restore', { ids: [W.id] })
  W.gone = null
  for (const w of writers.values()) if (w.card_id === W.id && w.state === 'trash') w.state = 'waiting'
  if (W.keep) W.keep.gone = null
  await Promise.all([W.keep?.flush(), ...mineOf(W.id).map((w) => saveAnswer(w, 'auto'))])
  await load()
})

/** What a new reading of the board brings to the writing. */
function syncWrite(r) {
  if (r.gone) {
    if (!mineOf(W.id).length && !W.adding?.written()) { W = null; put('write'); U.view = 'board'; say(t('clash.gone'), { error: true }); return }
    W.gone = r.gone
    return drawCardNote()
  }
  W.card = r.card
  W.gone = r.card.trashed ? 'trash' : null
  for (const q of r.card.questions) { const w = writers.get(q.id); if (w) takeAnswer(w, q) }
  const here = r.card.questions.find((q) => q.id === W.at), w = writers.get(W.at)
  if (here) W.keep?.sync(here)
  else if (W.at && !W.adding) {
    if (w && unsaved(w)) { w.state = 'deleted'; w.theirs = null } else { writers.delete(W.at); W.at = null; W.keep = null; openQuestion(r.card.questions[0]?.id ?? null, false) }
  }
  if (!W.at && !W.adding && r.card.questions.length) openQuestion(r.card.questions[0].id, false)
}

// ---------- kept versions ----------
const openHistory = () => once('history', async () => {
  const w = writers.get(W.at)
  await saveAnswer(w, 'auto')
  const { rows } = await call('answer.history', { id: w.id })
  const list = h('div', { class: 'versions' }), one = h('div', { class: 'version' })
  const pick = (r) => {
    into(list, rows.map((x) => h('button', { type: 'button', class: 'row', 'aria-pressed': String(x === r), 'data-k': 'v' + x.id, onclick: () => { pick(x); list.querySelector('[aria-pressed=true]').focus() } }, h('span', { class: 'what' }, h('b', { class: 'num' }, momentText(x.at)), h('span', { class: 'hint' }, `${t('why.' + x.why)} · ${t('count.' + w.q.unit, { n: x.count })}`)))))
    into(one, h('div', { class: 'words' }, r.text), h('div', { class: 'acts' }, btn(t('write.restore'), () => restore(r), 'accent small', { id: 'restore-version' }), btn([svg('copy', 14), t('common.copy')], () => toClipboard(r.text), 'small')))
  }
  const restore = (r) => once('restore', async () => {
    await keepMine(w)
    const { question } = await call('answer.restore', { id: w.id, history_id: r.id })
    setAnswer(w, question)
    w.touched = false
    shutSheet()
    drawAnswer()
    await load()
    say(t('write.restored'))
  })
  if (rows.length) pick(rows[0])
  await openSheet({ id: 'versions', title: t('write.history'), wide: rows.length > 0, back: '#history', body: rows.length ? h('div', { class: 'kept' }, list, one) : h('p', { class: 'hint' }, t('write.no_history')) })
})

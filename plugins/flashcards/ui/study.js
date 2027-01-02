// Answering: one question, what was said beside what is right, and why.
const STUDY = { open: () => { now = null }, read: () => call('study.state'), take: takeStudy, draw: drawStudy }
/** The batch as the server has it. After an answer it stands at the next question already. */
let Y = null
/** The question on the screen: `{ card, deck, kind, ask, flip, at, total, answer, flipped, next }`. */
let now = null
let sending = false
/** Answers the model is still reading. */
const pending = new Set()

async function startStudy(args) {
  if (sending) return
  sending = true
  let study
  try { study = await call('study.start', args) } catch (e) { sayError(e) }
  sending = false
  study ? await go('study', study) : await load()
}
const afterStop = (y) => y.result.answers.length ? 'result' : 'today'
function takeStudy(study) {
  // Read while an answer was on its way: it may stand at the next question before that answer is shown.
  if (sending) return
  if (!study) return 'today'
  Y = study
  if (now?.answer) {
    now.answer = study.result.answers.find((a) => a.id === now.answer.id) ?? now.answer
    return
  }
  if (!study.question) return afterStop(study)
  if (!now) return setQuestion()
  if (now.card === study.question.card) return void Object.assign(now, study.question)
  const gone = now.card
  setQuestion()
  call('cards.get', { id: gone }).catch(() => say(t('study.deleted')))
}
function setQuestion() {
  now = { ...Y.question, at: Y.at, total: Y.total, direction: Y.direction, practice: Y.practice, answer: null, flipped: false }
  saidBox.value = ''
  // core.js puts back what was typed after it drew: not into the box of another question.
  queueMicrotask(() => { saidBox.value = '' })
  saidBad.textContent = ''
  tell('')
}

// ---------- drawing ----------
const saidBox = h('textarea', { id: 'said', rows: 2, 'data-first': true, spellcheck: 'false', autocomplete: 'off', autocapitalize: 'off', autocorrect: 'off', 'aria-describedby': 'question', oninput: () => { saidBad.textContent = '' }, onkeydown: saidKey })
const saidBad = h('span', { class: 'bad', role: 'alert' })
const saidName = h('span', { class: 'name' })
const saidField = h('label', { class: 'field' }, saidName, saidBox, saidBad)
const studyHead = h('header', { class: 'studyhead' })
const studyCard = h('section', { class: 'card question' })
const studyKeys = h('p', { class: 'hint keys' })
const studyRoot = h('div', { class: 'study' }, studyHead, studyCard, studyKeys)

const askText = (q) => t('study.ask_' + (q.direction === 'reverse' ? q.kind === 'term' ? 'reverse_term' : 'reverse' : q.kind))
const sizeOf = (text) => text.length <= 16 ? 'short' : text.length <= 60 ? 'middle' : 'long'
function drawStudy() {
  if (!now) return
  const a = now.answer
  fill(studyHead,
    btn(t('study.stop'), stopStudy, 'quiet', { id: 'stop' }),
    h('div', { class: 'way', 'aria-hidden': 'true' }, h('i', { style: `width:${(now.at - (a ? 0 : 1)) / now.total * 100}%` })),
    h('span', { class: 'num' }, t('study.progress', { at: now.at, total: now.total })))
  fill(studyCard,
    h('p', { class: 'about' }, h('span', { class: 'sub' }, now.deck), now.practice && h('span', { class: 'tag' }, t('study.practice'))),
    h('p', { class: 'asking' }, askText(now)),
    h('p', { id: 'question', class: sizeOf(now.ask), tabindex: '-1' }, now.ask),
    a ? answered(a) : now.flip ? flipping() : writing())
  studyKeys.textContent = a ? '' : t(now.flip ? 'study.keys_flip' : 'study.keys_write')
  show(studyRoot)
}
const writeNote = h('span', { class: 'hint' })
const writeCheck = btn('', check, 'accent big', { id: 'check' })
const writeDunno = btn('', () => sendAnswer({ dunno: true }), 'big', { id: 'dunno' })
const writeBar = h('div', { class: 'foot' }, writeNote, h('span', { class: 'gap' }), writeDunno, writeCheck)
function writing() {
  const back = now.direction === 'reverse'
  saidName.textContent = t('study.answer')
  saidBox.placeholder = t(back ? 'study.placeholder_reverse' : 'study.placeholder')
  writeNote.textContent = back ? '' : t('study.sent_to_ai')
  writeCheck.textContent = t('study.check')
  writeDunno.textContent = t('study.dunno')
  return [saidField, writeBar]
}
const flipping = () => now.flipped
  ? [h('dl', { class: 'pair' }, wantRow(now.flip.want), exampleRow(now.flip)), h('div', { class: 'foot picks' }, pickButtons((verdict) => sendAnswer({ verdict }), true))]
  : h('div', { class: 'foot center' }, btn(t('study.flip'), flip, 'accent big', { id: 'flip', 'data-first': true }))
const pickButtons = (pick, keys = false) => [
  btn([keys && h('kbd', { 'aria-hidden': 'true' }, '1'), t('study.pick_wrong')], () => pick('wrong'), 'wrong', { id: 'pick-wrong' }),
  btn([keys && h('kbd', { 'aria-hidden': 'true' }, '2'), t('study.pick_right')], () => pick('right'), 'right', { id: 'pick-right' })]

const aiTag = (on) => on && h('span', { class: 'tag', title: t('common.by_ai_note') }, t('common.by_ai'))
const wantRow = (want, ai) => h('div', { class: 'want' }, h('dt', {}, t('study.want')), h('dd', {}, want, ' ', aiTag(ai)))
const exampleRow = (x) => x.example && h('div', { class: 'example' }, h('dt', {}, t('study.example')), h('dd', {}, x.example, ' ', aiTag(x.example_ai)))
/** What was said over what is right. The letters that differ are marked in both, so a missing letter shows too. */
function pair(a) {
  let said = a.said || h('span', { class: 'sub' }, t('study.said_nothing')), want = a.want
  if (a.said && a.direction === 'reverse' && a.verdict === 'wrong') [said, want] = marked(a.said, a.want, a.kind)
  return h('dl', { class: 'pair' },
    a.method === 'write' && h('div', { class: 'mine' }, h('dt', {}, t('study.said')), h('dd', {}, said)),
    wantRow(want, a.back_ai && a.direction === 'forward'), exampleRow(a))
}
const statusOf = (a) => a.verdict ?? (a.grading || pending.has(a.id) ? 'grading' : 'open')
const verdictText = (a) => ({ right: () => t('study.right'), wrong: () => t('study.wrong'), grading: () => t('study.grading'), open: () => t(a.failed ? 'study.failed' : 'study.pick') })[statusOf(a)]()
const verdictIcon = (s) => s === 'grading' ? spin() : svg({ right: 'check', wrong: 'x', open: 'ask' }[s], 20)
const boxText = (a) => a.verdict && (a.box ? t('study.box', { ...a.box }) : !a.review && t('study.unchanged'))
const boxSteps = ({ from, to }) => h('span', { class: 'steps', 'aria-hidden': 'true' }, [1, 2, 3, 4, 5].map((n) => h('i', { class: n === to ? 'to' : n === from ? 'from' : '' }, n)))
function answered(a) {
  const s = statusOf(a)
  now.next ??= btn('', nextQuestion, 'accent big', { id: 'next' })
  now.next.textContent = t(Y.done ? 'study.to_result' : 'study.next')
  now.foot ??= h('div', { class: 'foot' })
  fill(now.foot,
    a.verdict && btn(t(a.verdict === 'right' ? 'study.to_wrong' : 'study.to_right'), () => setVerdict(a.id, a.verdict === 'right' ? 'wrong' : 'right'), 'quiet', { id: 'change' }),
    btn(t('study.edit'), () => editCard(a.card), 'quiet', { id: 'edit-card' }), h('span', { class: 'gap' }), now.next)
  return [pair(a),
    h('div', { id: 'verdict', 'data-verdict': s },
      h('p', { class: 'mark' }, verdictIcon(s), h('strong', {}, verdictText(a))),
      a.why && h('p', { class: 'why' }, a.why),
      a.hint && h('p', { class: 'clue' }, h('span', { class: 'sub' }, t('study.hint')), a.hint),
      !a.verdict && h('div', { class: 'picks' }, pickButtons((v) => setVerdict(a.id, v))),
      boxText(a) && h('p', { class: 'boxline' }, a.box && boxSteps(a.box), h('span', {}, boxText(a)))),
    now.foot]
}

// ---------- answering ----------
function check() { return sendAnswer(saidBox.value.trim() ? { said: saidBox.value } : { dunno: true }) }
async function sendAnswer(given) {
  if (sending || !now || now.answer) return
  sending = true
  let error
  try {
    const r = await call('study.answer', { card: now.card, ...given })
    turn++
    Y = r.study
    now.answer = r.answer
  } catch (e) { error = e }
  sending = false
  if (error) {
    if (badField(error) === 'said') { saidBad.textContent = errorText(error); return saidBox.focus() }
    if (!String(error?.message ?? error).includes('error.no_card')) sayError(error)
    return load()
  }
  const a = now.answer
  if (a.ask_ai) grade(a.id)
  drawStudy()
  now.next.focus({ preventScroll: true })
  tellVerdict(a)
}
/** The screen does not wait for this. */
async function grade(id) {
  pending.add(id)
  let a
  try { a = await call('study.grade', { id }) } catch (e) { console.error(e) }
  pending.delete(id)
  a ? placeAnswer(a) : load()
}
/** An answer that changed, on whichever screen shows it. */
function placeAnswer(a) {
  if (U.view === 'result') return load()
  if (U.view !== 'study' || now?.answer?.id !== a.id) return
  const before = statusOf(now.answer)
  turn++
  now.answer = a
  const key = focusKey()
  drawStudy()
  refocus(key)
  if (focusLost()) now.next.focus({ preventScroll: true })
  if (a.verdict || before !== statusOf(a)) tellVerdict(a)
}
const tellVerdict = (a) => tell([verdictText(a), a.why, a.hint && `${t('study.hint')}: ${a.hint}`, boxText(a)].filter(Boolean).join('. '))
async function setVerdict(id, verdict) {
  try { placeAnswer(await call('study.verdict', { id, verdict })) } catch (e) { sayError(e); load() }
}
function flip() {
  now.flipped = true
  drawStudy()
  // Not on a button: another press of the space bar would pick for the person.
  byId('question').focus({ preventScroll: true })
  tell(now.flip.want)
}
function nextQuestion() {
  if (sending || !now?.answer) return
  if (!Y.question) return go(afterStop(Y))
  setQuestion()
  drawStudy()
  scrollTo(0, 0)
  focusFirst()
}
function stopStudy() { if (!sending) go(afterStop(Y)) }

function saidKey(e) {
  if (e.key !== 'Enter' || e.shiftKey || composing(e)) return
  e.preventDefault()
  // Held down from the question before, it would answer this one with nothing.
  if (!e.repeat) check()
}
function studyKey(e) {
  const on = e.target instanceof Element ? e.target : document.body
  if (e.metaKey || e.ctrlKey || e.altKey || on.closest('input, textarea, select')) return
  // A key that is still down from the answer must not press what has the focus now.
  if (e.repeat && (e.key === 'Enter' || e.key === ' ')) return e.preventDefault()
  const button = on.closest('button')
  if (now?.answer) {
    if (e.key === 'Enter' && !button) { e.preventDefault(); nextQuestion() }
  } else if (now?.flip && !now.flipped) {
    if (e.key === ' ' && (!button || button.id === 'flip')) { e.preventDefault(); flip() }
  } else if (now?.flip && (e.key === '1' || e.key === '2')) {
    e.preventDefault()
    sendAnswer({ verdict: e.key === '1' ? 'wrong' : 'right' })
  }
}

// ---------- the letters that differ ----------
/** For each letter of both, whether it is outside their longest common subsequence. Spaces and case do not count. */
function differ(x, y) {
  const w = y.length + 1, size = new Uint16Array((x.length + 1) * w)
  const same = (i, j) => x[i].toLowerCase() === y[j].toLowerCase()
  for (let i = x.length - 1; i >= 0; i--) for (let j = y.length - 1; j >= 0; j--)
    size[i * w + j] = same(i, j) ? size[(i + 1) * w + j + 1] + 1 : Math.max(size[(i + 1) * w + j], size[i * w + j + 1])
  const a = x.map((c) => !!c.trim()), b = y.map((c) => !!c.trim())
  for (let i = 0, j = 0; i < x.length && j < y.length;) {
    if (same(i, j)) a[i++] = b[j++] = false
    else size[(i + 1) * w + j] >= size[i * w + j + 1] ? i++ : j++
  }
  return { a, b, off: [...a, ...b].filter(Boolean).length }
}
function marked(said, want, kind) {
  const x = [...said.normalize('NFC')], y = [...want.normalize('NFC')]
  // Either side of a slash is an answer by itself, so the nearest one is compared.
  const cuts = kind === 'word' ? y.flatMap((c, i) => c === '/' || c === '／' ? [i] : []) : []
  const parts = [-1, ...cuts].map((c, i) => [c + 1, cuts[i] ?? y.length]).filter(([from, to]) => to > from)
  // A front that is only a slash has no side.
  if (!parts.length) parts.push([0, y.length])
  const best = parts.map(([from, to]) => ({ from, ...differ(x, y.slice(from, to)) })).reduce((p, q) => q.off < p.off ? q : p)
  return [markLetters(x, best.a), markLetters(y, y.map((_, i) => !!best.b[i - best.from]))]
}
function markLetters(letters, off) {
  const out = []
  letters.forEach((c, i) => {
    if (i && off[i] === off[i - 1]) out.at(-1).append(c)
    else out.push(h(off[i] ? 'mark' : 'span', {}, c))
  })
  return out
}

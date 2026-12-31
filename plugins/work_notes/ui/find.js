// Looking for words, and asking. The box is made once and never drawn again while it is typed in.
const F = {}
const isFinding = () => !!(U.query || U.ask)
let findTimer, findTurn = 0

function makeFinder() {
  F.box = h('input', { type: 'text', id: 'find', role: 'searchbox', enterkeyhint: 'search', autocomplete: 'off', spellcheck: 'false', oninput: typedFind, onkeydown: (e) => {
    if (e.isComposing) return
    if (e.key === 'Enter') { e.preventDefault(); askNow() } else if (e.key === 'Escape' && (F.box.value || isFinding())) { e.stopPropagation(); stopFinding() }
  } })
  F.clear = icoBtn('x', '', () => { stopFinding(); F.box.focus() }, { id: 'find-clear' })
  F.go = btn('', askNow, '', { id: 'ask' })
  F.stop = btn('', () => { U.ask = null; drawFinder(); drawMain(true); F.box.focus() }, 'quiet', { id: 'ask-stop' })
  F.sent = h('p', { class: 'hint' })
  put('finder', h('div', { class: 'line' }, svg('search', 17), F.box, F.clear, F.sent, F.stop, F.go))
}
function drawFinder() {
  const busy = !!U.ask?.busy
  byId('finder').hidden = !S || S.empty
  F.box.placeholder = t('find.placeholder')
  F.box.setAttribute('aria-label', t('find.label'))
  F.clear.setAttribute('aria-label', t('find.clear'))
  F.clear.title = t('find.clear')
  F.clear.hidden = !F.box.value && !isFinding()
  F.go.replaceChildren(busy ? spin() : svg('sparkles', 15), t(busy ? 'find.asking' : 'find.ask'))
  F.go.disabled = busy || !F.box.value.trim()
  F.stop.textContent = t('find.stop')
  F.stop.hidden = !busy
  F.sent.textContent = t('find.sent')
}
function clearFinder() {
  clearTimeout(findTimer)
  findTurn++
  F.box.value = U.query = ''
  U.found = U.ask = null
  drawFinder()
}
function stopFinding() { clearFinder(); drawMain(true) }
function typedFind() {
  const q = F.box.value.trim()
  if (!q) return stopFinding()
  U.menu = null
  drawFinder()
  clearTimeout(findTimer)
  findTimer = setTimeout(async () => { U.query = q; await look(); drawMain() }, 150)
}
/** Words again: the box changed, or the notes did. */
async function look() {
  if (!U.query) return
  const mine = ++findTurn
  try {
    // The plugin finds by the parts of a question; the whole of it as words would find nothing.
    const found = await call('find', { text: U.query, question: U.query === U.ask?.q })
    if (mine === findTurn) U.found = found
  } catch (e) { sayError(e) }
}
async function askNow() {
  const q = F.box.value.trim()
  if (!q || U.ask?.busy) return
  clearTimeout(findTimer)
  const mine = U.ask = { q, busy: true }
  const words = U.query !== q || !U.found
  U.query = q
  drawFinder()
  drawMain(true)
  if (words) look().then(() => { if (U.ask === mine && mine.busy) drawMain() })
  try { mine.r = await call('ask', { question: q }) } catch (e) {
    if (U.ask !== mine) return
    U.ask = null
    sayError(e)
  }
  if (U.ask && U.ask !== mine) return
  mine.busy = false
  if (mine.r?.found && U.query === q) { findTurn++; U.found = mine.r.found }
  drawFinder()
  drawMain(true)
}

function foundView() {
  return [U.ask && answerView(U.ask), U.found && wordsView(U.found)]
}
function wordsView(r) {
  const none = !r.notes.length && !r.tasks.length
  if (none && U.ask && (U.ask.busy || U.ask.r.sentences?.length || U.ask.r.by === 'empty')) return null
  return h('section', { id: 'found' },
    none ? h('div', { class: 'empty' }, h('p', {}, t(U.ask ? 'find.nothing' : 'find.none'))) : null,
    r.notes.length > 0 && [h('h3', {}, t('find.words')), h('div', { class: 'hits' }, r.notes.map((x) => h('button', { type: 'button', class: 'hit' + (N?.id === x.id ? ' now' : ''), 'data-hit': x.id, 'data-id': 'h' + x.id, onclick: () => openNote(x.id, { text: x.in_source ? null : x.line, source: x.in_source ? x.line : null }) },
      h('span', { class: 'line' }, badge('kind', x.kind), h('b', {}, marked(titleOf(x), r.words)), h('span', { class: 'gap' }), h('span', { class: 'hint num' }, day(x.date))),
      x.line && x.line !== x.title && h('span', { class: 'sub' }, x.in_source && h('span', { class: 'from' }, t('find.in_source')), marked(x.line, r.words))))), r.more > 0 && h('p', { class: 'hint' }, t('find.more', { n: r.more }))],
    r.tasks.length > 0 && [h('h3', {}, t('find.tasks')), h('div', { class: 'hits' }, r.tasks.map((x) => h('button', { type: 'button', class: 'hit', 'data-id': 'ht' + x.id, onclick: () => openTask(x) },
      h('span', { class: 'line' }, badge('status', x.status), h('span', {}, marked(x.text, r.words)), h('span', { class: 'gap' }), (x.owner || x.due) && h('span', { class: 'hint num' }, [x.owner, x.due && day(x.due, true)].filter(Boolean).join(' · '))))))])
}

// ---------- the answer ----------
function answerView(a) {
  if (a.busy) return h('section', { class: 'answer', 'aria-busy': 'true' }, h('h2', {}, a.q), h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i')))
  const { by, sentences = [] } = a.r
  const text = by === 'empty' ? t('find.no_notes') : by === 'words' ? t('find.no_ai') : !sentences.length ? t('find.no_answer') : null
  return h('section', { class: 'answer', id: 'answer' }, h('h2', {}, a.q),
    text && h('div', { class: 'line' }, h('p', {}, text), by === 'words' && btn(t('find.retry'), askNow, 'small', { 'data-id': 'retry' })),
    sentences.length > 0 && [h('ul', {}, sentences.map((s, n) => h('li', {}, h('p', {}, s.text), h('div', { class: 'cites' }, s.cites.map((c) => citeView(c, n)))))),
      h('div', { class: 'bar' }, btn([svg('copy', 15), t('find.copy')], () => toClipboard(answerText(a, false)), 'small', { id: 'answer-copy' }), btn([svg('note', 15), t('find.save')], () => keepAnswer(a), 'small', { id: 'answer-save', disabled: !!a.kept }))])
}
const citeView = (c, n) => {
  const go = c.task_id == null ? () => openNote(c.note_id, { line: c.line }) : () => once('cite', async () => {
    const { note } = await call('task.get', { id: c.task_id })
    await (note ? openNote(note.id, { task: c.task_id }) : goTask(c.task_id))
  })
  return h('button', { type: 'button', class: 'cite', onclick: go, 'data-id': `c${n}-${c.note_id}-${c.task_id}-${c.line}` },
    h('b', {}, c.task_id == null ? c.title || t('list.untitled') : t('field.tasks')), h('span', {}, c.task_id == null ? c.line < 0 ? '' : c.quote.replace(MARK, '') : c.text))
}
/** The answer in the marks of a note, with what it stands on below. */
function answerText(a, asNote) {
  const cites = a.r.sentences.flatMap((s) => s.cites)
  const from = [...new Set(cites.map((c) => c.task_id == null ? `${c.title || t('list.untitled')} (${c.date})` : c.text))]
  const lines = a.r.sentences.map((s) => (asNote ? '- ' : '') + s.text.replace(/\s*\n\s*/g, ' '))
  return [...lines, ...(asNote ? [] : ['']), (asNote ? '# ' : '') + t('copy.answer_sources'), ...from.map((x) => '- ' + x)].join('\n')
}
const keepAnswer = (a) => once('answer', async () => {
  const note = { title: [...a.q.replace(/\s+/g, ' ')].slice(0, 60).join(''), kind: 'memo', date: S.today, people: [], tags: [], summary: '', body: answerText(a, true) }
  const { batch } = await call('note.add', { note })
  a.kept = true
  await load()
  undoable(t('panel.saved'), () => run(async () => { await call('undo', { batch }); a.kept = false }))
})

// The end of a batch, or where it was stopped.
const RESULT = { open: () => { rowOrder = [] }, read: () => call('study.state'), take: takeResult, draw: drawResult }
/** Rows stay where they were first shown: one that is graded late must not slide under the pointer. */
let rowOrder = []
function takeResult(study) {
  if (!study?.result.answers.length) return 'today'
  Y = study
  const known = new Set(rowOrder)
  rowOrder.push(...study.result.answers.map((a) => a.id).filter((id) => !known.has(id)))
}
function drawResult() {
  const r = Y.result, rows = rowOrder.map((id) => r.answers.find((a) => a.id === id)).filter(Boolean)
  const wrong = rows.some((a) => a.verdict === 'wrong')
  const left = Y.done && Y.left > 0
  // The number of cards and the percent count the same answers: those with a verdict.
  const notes = [r.grading > 0 && h('span', { class: 'busy' }, spin(), t('result.grading', { n: r.grading })), r.open > 0 && h('span', {}, t('result.open', { n: r.open }))].filter(Boolean)
  const title = r.decided ? t('result.title', { total: r.decided, right: r.right }) : notes.shift().textContent
  show(h('div', { id: 'result' },
    h('section', { class: 'card score' },
      h('div', {}, heading(title),
        h('p', { class: 'sub notes' }, [
          notes,
          r.tomorrow > 0 && h('span', {}, t('result.tomorrow', { n: r.tomorrow }))])),
      h('strong', { class: 'num' }, percent(r.percent))),
    h('div', { class: 'acts' },
      !Y.done && btn(t('result.resume'), () => go('study'), 'accent', { id: 'resume' }),
      left && btn(t('result.next_batch', { n: Y.left }), nextBatch, 'accent', { id: 'next-batch' }),
      wrong && btn(t('result.again'), () => startStudy({ source: 'wrong' }), '', { id: 'again' }),
      btn(t('result.finish'), finishStudy, Y.done && !left ? 'accent' : '', { id: 'finish' })),
    h('ol', { class: 'card answers' }, rows.map(answerRow))))
}
function answerRow(a) {
  const s = statusOf(a)
  // One key for them all: the button that takes the place of the pressed one gets its focus.
  const pick = (verdict, key, cls) => btn(t('study.' + key), () => setVerdict(a.id, verdict), 'small ' + cls, { 'data-pick': verdict, 'data-key': `${a.id}-pick` })
  return h('li', { 'data-answer': a.id, 'data-verdict': s },
    h('p', { class: 'mark' }, verdictIcon(s), h('strong', {}, verdictText(a))),
    h('div', { class: 'body' },
      h('p', { class: 'asked' }, a.ask), pair(a),
      a.why && h('p', { class: 'why' }, a.why),
      a.hint && h('p', { class: 'clue' }, h('span', { class: 'sub' }, t('study.hint')), a.hint),
      boxText(a) && h('p', { class: 'boxline sub' }, boxText(a))),
    h('div', { class: 'picks' }, a.verdict
      ? a.verdict === 'right' ? pick('wrong', 'to_wrong', 'quiet') : pick('right', 'to_right', 'quiet')
      : [pick('wrong', 'pick_wrong', 'wrong'), pick('right', 'pick_right', 'right')]))
}
async function nextBatch() {
  let study
  try { study = await call('study.next') } catch (e) { sayError(e); return load() }
  go('study', study)
}
/** A batch that is not done stays, to go on with later. */
async function finishStudy() {
  if (Y.done) try { await call('study.end') } catch (e) { return sayError(e) }
  go('today')
}

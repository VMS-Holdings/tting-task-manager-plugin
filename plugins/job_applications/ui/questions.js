// Adding questions: one by hand, or several out of a posting. Used in the card's drawer and on the writing screen.
/** `done(ids)` hears what was added. `ongone` hears that the card is not there any more. */
function questionForm(cardId, { many = false, done, cancel, ongone }) {
  const root = h('form', { class: 'adding', onsubmit: (e) => { e.preventDefault(); once('question', add) } })
  const text = h('textarea', { class: 'grows', id: 'new-question', rows: many ? 4 : 2, maxlength: many ? null : 1000, 'aria-label': t(many ? 'panel.paste_questions' : 'field.question'), placeholder: t(many ? 'panel.paste_placeholder' : 'field.question') })
  const limit = limitBox({ limit: null, unit: 'chars', spaces: true })
  const found = h('div', { class: 'found' })
  const go = h('button', { type: 'submit', class: 'btn accent small', id: 'save-question' }, t('common.add'))
  let rows = [], timer, turn = 0
  async function find() {
    const mine = ++turn
    let r = { questions: [] }
    if (text.value.trim()) try { r = await call('questions.find', { text: text.value }) } catch (e) { return sayError(e) }
    if (mine !== turn) return
    rows = r.questions
    drawFound()
  }
  function drawFound() {
    into(found, rows.map((q, n) => h('div', { class: 'found-row' }, h('span', { class: 'n num' }, comma(n + 1)), h('span', { class: 'what' }, q.text, h('span', { class: 'hint' }, limitText(q))), icoBtn('x', t('common.remove'), () => { rows.splice(n, 1); drawFound() }))),
      !rows.length && text.value.trim() && h('p', { class: 'hint' }, t('panel.none_found')))
    go.textContent = t('panel.found', { n: rows.length })
    go.hidden = !rows.length
  }
  async function add() {
    if (!many && !text.value.trim()) { text.setAttribute('aria-invalid', 'true'); text.focus(); return say(t('error.question_text'), { error: true }) }
    const questions = many ? rows : [{ text: text.value.trim(), ...limit.read() }]
    if (!questions.length) return
    const r = await call('question.add', { card_id: cardId, questions })
    if (r.gone) return ongone(r.gone)
    done(r.ids)
  }
  text.addEventListener('input', () => { text.removeAttribute('aria-invalid'); grow(text); if (many) { clearTimeout(timer); timer = setTimeout(find, 300) } })
  root.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) { e.stopPropagation(); cancel() } })
  into(root, text, many ? found : limit.el, h('div', { class: 'acts' }, go, btn(t('common.cancel'), cancel, 'small quiet')))
  if (many) go.hidden = true
  root.mine = { written: () => !!text.value.trim(), text: () => text.value, give: () => ({ questions: many ? rows : [{ text: text.value.trim(), ...limit.read() }] }) }
  return root
}
const addButtons = (open) => [btn([svg('plus', 14), t('panel.add_question')], () => open(false), 'small', { id: 'add-question' }), btn([svg('text', 14), t('panel.paste_questions')], () => open(true), 'small', { id: 'paste-questions' })]

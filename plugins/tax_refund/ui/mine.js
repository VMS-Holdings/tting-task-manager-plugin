// My records: what was earned, the family, what was spent, and what happened this year.
const head = (title, ...acts) => h('header', {}, h('h2', {}, title), h('div', { class: 'acts' }, acts.map(([text, run, id]) => btn([svg('plus', 14), text], run, 'small', { id }))))
/** One record as a line that opens its panel. */
const recLine = (kind, r, { name, facts, worth, notes = [] }) => h('button', { class: 'item' + (U.fresh.has(r.id) ? ' fresh' : ''), type: 'button', 'data-id': r.id, 'data-key': `${kind}-${r.id}`, onclick: () => openRecord(kind, { id: r.id }) },
  h('span', { class: 'who' }, h('b', {}, name), facts && h('span', { class: 'sub' }, facts)), worth && h('span', { class: 'worth num' }, worth),
  notes.length > 0 && h('span', { class: 'why' }, notes.map((n) => h('span', {}, n))))

function drawMine() {
  drawIncome()
  drawFamily()
  drawSpending()
  drawNote()
}
function drawIncome() {
  const { jobs, sides, side } = S
  put('mine-income', head(t('mine.income'), [t('mine.add_job'), () => openRecord('job'), 'add-job'], [t('mine.add_side'), () => openRecord('side'), 'add-side']),
    !jobs.length && !sides.length && h('p', { class: 'empty' }, t('mine.income_empty')),
    jobs.map((r) => recLine('job', r, {
      name: r.name, facts: monthsText(r.from, r.to), worth: [h('b', {}, t('mine.gross', { amount: shown(r.gross) })), r.held != null && h('span', { class: 'sub' }, t('mine.held', { amount: shown(r.held) }))],
      notes: r.held == null ? [t('mine.need_tax')] : [],
    })),
    sides.map((r) => recLine('side', r, { name: r.name, facts: monthsText(r.month, r.month), worth: [h('b', {}, t('mine.side_line', { amount: shown(r.gross) })), h('span', { class: 'sub' }, t('mine.held', { amount: shown(r.held) }))] })),
    sides.length > 0 && h('button', { class: 'item', type: 'button', id: 'side-answers', onclick: () => openRecord('side_answers') },
      h('span', { class: 'who' }, h('b', {}, t('mine.side_answers')), h('span', { class: 'sub' }, t('mine.side_answers_line', { amount: shown(side.expense) }))),
      side.asks_expense && h('span', { class: 'why' }, h('span', {}, t('sum.side_expense_missing')))))
}
function drawFamily() {
  put('mine-family', head(t('mine.family'), [t('common.add'), () => openRecord('family'), 'add-family']),
    h('button', { class: 'item', type: 'button', id: 'me', onclick: () => openRecord('me') },
      h('span', { class: 'who' }, h('b', {}, t('common.me')), h('span', { class: 'sub' }, t('mine.me_line'))), S.me.unknown > 0 && h('span', { class: 'worth' }, h('span', { class: 'tag warn' }, t('mine.me_unknown', { n: S.me.unknown })))),
    S.family.map((r) => recLine('family', r, { name: r.label, facts: r.basic ? t('mine.basic') : null, notes: r.note ? [noteText(r.note)] : [] })),
    !S.family.length && h('p', { class: 'empty' }, t('mine.family_empty')),
    S.same_people.map((name) => h('p', { class: 'warn' }, t('mine.same_person', { name }))))
}
function drawSpending() {
  const by = new Map(S.spends.map((r) => [r.id, r]))
  put('mine-spending', head(t('mine.spending'), [t('common.add'), () => openRecord('spend'), 'add-spend']),
    !S.spends.length && h('p', { class: 'empty' }, t('mine.spending_empty')),
    S.areas.map((a) => h('div', { class: 'area' },
      h('h3', {}, h('span', {}, t('area.' + a.key)), a.saves > 0 && h('span', { class: 'sub' }, t('mine.saves', { amount: shown(a.saves) })), h('span', { class: 'num' }, shown(a.sum))),
      a.ids.map((id) => by.get(id)).filter(Boolean).map((r) => recLine('spend', r, {
        name: veil(r.label), facts: [r.label !== t('cat.' + r.category) && t('cat.' + r.category), monthsText(r.from, r.to), r.who].filter(Boolean).join(' · '),
        worth: h('b', {}, r.counted > 0 && r.counted < r.amount ? t('mine.part_of', { total: shown(r.amount), counted: shown(r.counted) }) : shown(r.amount)),
        notes: r.notes.map((n) => noteText(n)),
      })))))
}

// ---------- what happened this year ----------
/** One box for two tabs: it is moved, never made again. */
const noteBox = h('textarea', { id: 'note', rows: '5', maxlength: '2000', spellcheck: 'false' })
const N = { state: h('span', { class: 'sub', role: 'status' }), under: h('div'), base: '', v: 0, timer: null, saving: null, clash: null }
const noteDirty = () => noteBox.value !== N.base
function growNote() {
  noteBox.style.height = 'auto'
  if (noteBox.scrollHeight) noteBox.style.height = `${Math.max(112, Math.min(noteBox.scrollHeight + 2, 300))}px`
}
noteBox.addEventListener('input', () => {
  growNote()
  N.state.textContent = ''
  clearTimeout(N.timer)
  N.timer = setTimeout(saveNote, 700)
  if (U.tab === 'check') drawFindBar()
})
noteBox.addEventListener('blur', () => saveNote())
/** What is saved goes in the box, unless something is being written there. */
function drawNote() {
  noteBox.placeholder = t('mine.note_placeholder')
  noteBox.setAttribute('aria-label', t('mine.note_label'))
  if (!noteDirty() || !N.known) {
    if (noteBox.value !== S.note.text) { noteBox.value = S.note.text; growNote() }
    Object.assign(N, { base: S.note.text, v: S.note.v, known: true })
  }
}
/** Saves by itself. While one saving is under way the next waits for it, so the numbers of the versions follow each other. */
async function saveNote() {
  clearTimeout(N.timer)
  if (!S || !N.known || N.clash) return
  while (N.saving) await N.saving
  if (!noteDirty() || N.clash) return
  N.saving = sendNote(noteBox.value)
  try { await N.saving } finally { N.saving = null }
}
async function sendNote(text) {
  N.state.textContent = t('mine.note_saving')
  try {
    const r = await call('note.save', { text, v: N.v })
    if (r.conflict) {
      N.state.textContent = ''
      if (r.conflict.text === text) return Object.assign(N, { base: text, v: r.conflict.v })
      N.clash = r.conflict
      return drawNoteClash()
    }
    Object.assign(N, { base: text, v: r.v })
    N.state.textContent = t('mine.note_saved')
    await load()
  } catch (e) {
    N.state.textContent = ''
    sayError(e)
  }
}
function drawNoteClash() {
  const settleWith = (text) => {
    Object.assign(N, { base: N.clash.text, v: N.clash.v, clash: null })
    noteBox.value = text
    drawNoteClash()
    growNote()
    saveNote()
  }
  N.under.replaceChildren(...kids([N.clash && h('div', { class: 'clash', role: 'alert' }, h('b', {}, t('panel.changed')), h('p', {}, t('panel.now', { value: N.clash.text || t('panel.empty_value') })),
    h('div', { class: 'acts' }, btn(t('panel.use_mine'), () => settleWith(noteBox.value), 'small', { id: 'note-mine' }), btn(t('panel.use_now'), () => settleWith(N.clash.text), 'small', { id: 'note-now' })))]))
}

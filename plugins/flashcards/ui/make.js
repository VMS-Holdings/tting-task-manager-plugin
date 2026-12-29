// Cards out of a text: the box to paste in, what was found, and what is put in a deck.
const MAKE = { open: openedMake, read: () => call('make.state'), take: takeMake, draw: drawMake }
const LETTERS = 12000
let M = null
/** The controls, made once: a redraw in the middle of writing would break what is being composed. */
const W = {}
/** The rows on the screen, by the id of the proposal. */
const rowsById = new Map()
let keepTimer = null
/** Changes of the box so far, and how many of them the server has. */
let written = 0, kept = 0
let textBad = ''
/** What was just put in a deck. */
let saved = null
let starting = false
/** What is being saved, one after another. */
let lastSave = Promise.resolve()

async function openMake() {
  U.from = U.view === 'deck' ? 'deck' : U.tab
  if (U.view === 'deck') try { await call('make.target', { deck: U.deck }) } catch (e) { console.error(e) }
  go('make')
}
function openedMake() {
  saved = null
  textBad = ''
  if (!W.root) buildMake()
}
/** The app has another language now: the controls are made again with what is in them. */
function rebuildMake() {
  if (!W.root) return
  const { text, kind, level } = writtenNow()
  textBad = ''
  rowsById.clear()
  buildMake()
  W.text.value = text
  W.kind.value = kind
  W.level.value = level
}
function takeMake(m) {
  M = m
  Object.assign(S.make, { state: m.state, done: m.done, total: m.total, rows: m.rows.length })
}

function buildMake() {
  W.text = h('textarea', { id: 'text', rows: 8, spellcheck: 'false', 'data-first': true, 'aria-label': t('make.text'), 'aria-describedby': 'text-bad', placeholder: t('make.placeholder'), oninput: () => { textBad = ''; keepDraft(); drawWriting() } })
  W.kind = select('word', kindOptions(), () => { keepDraft(0); drawWriting() }, { id: 'kind' })
  W.level = select('auto', ['auto', 'easy', 'hard'].map((v) => [v, t('make.level_' + v)]), () => keepDraft(0), { id: 'level' })
  W.levelField = field(t('make.level'), W.level)
  W.count = h('span', { class: 'hint num' })
  W.bad = h('p', { class: 'bad', id: 'text-bad', role: 'alert' })
  W.extract = btn(t('make.extract'), () => begin('start'), '', { id: 'extract' })
  W.split = btn(t('make.split'), () => begin('split'), '', { id: 'split' })
  W.stop = btn(t('make.stop'), async () => { await run(() => call('make.stop')); W.text.focus() }, 'small', { id: 'stop-make' })
  W.status = h('div', { class: 'status' })
  W.found = h('h2', {})
  W.chooseAll = btn('', () => changeAll(!allChosen()), 'small', { id: 'choose-all' })
  W.discard = btn(t('make.discard'), discardAll, 'small quiet', { id: 'discard' })
  W.aiNote = h('p', { class: 'hint' }, `${t('common.by_ai')}: ${t('common.by_ai_note')}`)
  W.rows = h('div', { class: 'rows' })
  W.target = select('', [], (v) => setTarget(v), { id: 'target' })
  W.newName = h('input', { id: 'new-name', autocomplete: 'off', placeholder: t('make.default_name'), oninput: () => { W.nameBad.textContent = '' }, onchange: () => setTarget('') })
  W.nameBad = h('span', { class: 'bad', role: 'alert' })
  W.nameField = field(t('make.new_name'), W.newName, W.nameBad)
  W.save = btn('', saveProposals, 'accent big', { id: 'save-proposals' })
  W.saved = h('div', {})
  W.list = h('section', { class: 'card proposals' },
    h('header', {}, W.found, h('span', { class: 'gap' }), W.chooseAll, W.discard),
    h('p', { class: 'hint' }, t('make.proposals_note')), W.aiNote,
    h('div', { class: 'row heads', 'aria-hidden': 'true' }, h('span'), ['front', 'back', 'example'].map((k) => h('span', {}, t('field.' + k)))),
    W.rows, h('div', { class: 'saving' }, field(t('make.target'), W.target), W.nameField, h('span', { class: 'gap' }), W.save))
  W.root = h('div', { class: 'make' },
    h('div', { class: 'title' }, heading(t('make.title')), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => go(U.from), { id: 'close-make' })),
    W.saved,
    h('section', { class: 'card composer' }, W.text, h('div', { class: 'under' }, W.bad, W.count),
      h('div', { class: 'how' }, field(t('kind.label'), W.kind), W.levelField, h('span', { class: 'gap' }), h('div', { class: 'acts' }, W.split, W.extract)),
      h('p', { class: 'hint' }, t('make.sent_to_ai')), W.status),
    W.list)
}

// ---------- drawing ----------
function drawMake() {
  // Not over what is being written, or was written and is not saved yet.
  if (written === kept && !starting && document.activeElement !== W.text) {
    if (W.text.value !== M.text) W.text.value = M.text
    W.kind.value = M.kind
    W.level.value = M.level
  }
  drawWriting()
  fill(W.status, statusRow())
  fill(W.saved, saved && savedCard())
  drawProposals()
  show(W.root)
}
/** Made for a table: at least half of the lines that are not empty have a tab. */
function looksLikeTable(text) {
  const lines = text.split(/\r?\n/).filter((l) => l.trim())
  return lines.length > 0 && lines.filter((l) => l.includes('\t')).length * 2 >= lines.length
}
function drawWriting() {
  const text = W.text.value, reading = M.state === 'reading', n = [...text].length, long = n > LETTERS, table = looksLikeTable(text)
  W.text.readOnly = reading
  W.count.textContent = t('make.letters', { n, max: LETTERS })
  W.count.classList.toggle('bad', long)
  W.bad.textContent = long ? t('error.too_long') : textBad
  W.bad.textContent ? W.text.setAttribute('aria-invalid', 'true') : W.text.removeAttribute('aria-invalid')
  W.levelField.hidden = W.kind.value !== 'word'
  W.kind.disabled = W.level.disabled = reading
  W.extract.disabled = W.split.disabled = reading || long
  W.extract.classList.toggle('accent', !table)
  W.split.classList.toggle('accent', table)
}
function statusRow() {
  const n = M.rows.length
  if (M.state === 'reading') return [spin(), h('span', { class: 'num' }, t('make.reading', { done: Math.min(M.done + 1, M.total), total: M.total })), W.stop]
  const failed = M.state === 'failed' && h('p', { class: 'bad' }, t(n ? 'make.failed_some' : 'make.failed'))
  const again = failed && M.by !== 'split' && btn(t('make.retry'), () => begin('start'), 'small', { id: 'retry-make' })
  const lines = M.skipped.slice(0, 10).map((l) => comma(l)).join(', '), more = M.skipped.length - 10
  return [failed, again,
    M.state === 'stopped' && n > 0 && h('p', {}, t('make.stopped')),
    M.state === 'done' && !n && h('p', {}, t(M.by === 'split' ? 'make.none_split' : 'make.none')),
    M.dropped > 0 && h('p', { class: 'sub' }, t('make.dropped', { n: M.dropped })),
    M.skipped.length > 0 && h('p', { class: 'sub' }, t('make.skipped', { lines: more > 0 ? t('make.skipped_more', { n: more, lines }) : lines })),
    M.cut && h('p', { class: 'sub' }, t('make.cut', { n: 300 }))]
}
const savedCard = () => h('section', { class: 'card savedcard' },
  h('div', {}, h('h2', {}, t('make.saved', { n: saved.n })), h('p', { class: 'sub' }, t('make.saved_to', { name: saved.name }))),
  h('div', { class: 'acts' }, btn(t('make.show_deck'), () => openDeck(saved.deck), '', { id: 'show-saved' }),
    btn(t('make.study_now'), () => startStudy({ source: 'due', deck: saved.deck }), 'accent', { id: 'study-saved' })))

const chosenNow = () => M.rows.filter((p) => (rowsById.get(p.id)?.p ?? p).chosen).length
const allChosen = () => chosenNow() > 0 && M.rows.every((p) => p.chosen || p.duplicate)
/** Leaving a box draws the list again while the mouse is still down on a button: the button must stay where and what it is, or the press is lost. */
const setText = (el, text) => { if (el.textContent !== text) el.textContent = text }
function drawProposals() {
  const ids = new Set(M.rows.map((p) => p.id))
  for (const id of [...rowsById.keys()]) if (!ids.has(id)) rowsById.delete(id)
  W.list.hidden = !M.rows.length
  setText(W.found, t('make.proposals', { n: M.rows.length }))
  setText(W.chooseAll, t(allChosen() ? 'make.choose_none' : 'make.choose_all'))
  W.aiNote.hidden = !M.rows.some((p) => p.back_ai || p.example_ai || rowsById.get(p.id)?.wasAi())
  fill(W.rows, M.rows.map((p) => {
    if (!rowsById.has(p.id)) rowsById.set(p.id, makeRow(p))
    return rowsById.get(p.id).show(p)
  }))
  const n = chosenNow()
  setText(W.save, t('make.save', { n }))
  W.save.disabled = !n || M.state === 'reading'
  const options = [['', t('make.target_new')], ...S.decks.map((d) => [d.id, d.name])], made = JSON.stringify(options)
  if (W.target.made !== made) {
    W.target.made = made
    W.target.replaceChildren(...options.map(([value, name]) => h('option', { value }, name)))
  }
  W.target.value = M.target.deck ?? ''
  W.nameField.hidden = M.target.deck != null
  if (document.activeElement !== W.newName) W.newName.value = M.target.name ?? ''
}
/** One proposal. Its boxes stay the same elements for as long as it is there. */
function makeRow(first) {
  const r = { p: first, busy: 0, bad: {} }
  const cell = (key) => {
    const c = { marks: h('span', { class: 'marks' }) }
    const size = () => { c.grow.dataset.text = c.el.value }
    c.el = h('textarea', { rows: 1, 'aria-label': t('field.' + key), oninput: () => { size(); if (r.bad[key]) { delete r.bad[key]; r.show(r.p) } }, onchange: () => { if (c.el.value !== r.p[key]) keepRow(r, { [key]: c.el.value }) },
      onkeydown: (e) => { if (e.key === 'Enter' && !e.shiftKey && !composing(e)) { e.preventDefault(); c.el.blur() } } })
    c.grow = h('span', { class: 'grow' }, c.el)
    c.node = h('div', { class: 'cell ' + key }, c.grow, c.marks)
    c.set = (value) => { if (c.el.value !== value) c.el.value = value; size() }
    return c
  }
  const cells = { front: cell('front'), back: cell('back'), example: cell('example') }
  cells.example.el.placeholder = t('field.example')
  const on = h('input', { type: 'checkbox', onchange: () => keepRow(r, { chosen: on.checked }) })
  const quote = icoBtn('search', t('make.quote'), () => showQuote(r.p.quote))
  const node = h('div', { class: 'row', 'data-proposal': first.id }, on, cells.front.node, cells.back.node, cells.example.node, quote)
  r.wasAi = () => cells.back.ai || cells.example.ai
  r.focusBad = () => cells[Object.keys(r.bad)[0]].el.focus()
  r.show = (p) => {
    // An older answer must not undo what is still on its way.
    if (!r.busy) r.p = p
    p = r.p
    on.checked = p.chosen
    on.setAttribute('aria-label', t('make.choose', { front: p.front }))
    node.classList.toggle('off', !p.chosen)
    quote.hidden = !p.quote
    const tagOf = (key) => {
      const c = cells[key], on = p[key + '_ai']
      c.ai ||= on
      const tag = aiTag(c.ai)
      if (tag && !on) tag.style.visibility = 'hidden'
      return tag
    }
    const marks = { front: p.duplicate && h('span', { class: 'tag warn' }, t('make.duplicate')), back: tagOf('back'), example: tagOf('example') }
    for (const [key, c] of Object.entries(cells)) {
      if (!r.busy && !r.bad[key] && document.activeElement !== c.el) c.set(p[key] ?? '')
      r.bad[key] ? c.el.setAttribute('aria-invalid', 'true') : c.el.removeAttribute('aria-invalid')
      fill(c.marks, r.bad[key] && h('span', { class: 'bad', role: 'alert' }, t(r.bad[key])), marks[key])
    }
    return node
  }
  return r
}

// ---------- changing ----------
function keepRow(r, what) {
  r.busy++
  Object.assign(r.p, what)
  drawProposals()
  lastSave = lastSave.then(async () => {
    let p, error
    try { p = await call('make.update', { id: r.p.id, ...what }) } catch (e) { error = e }
    r.busy--
    const key = error && /bad\.[a-z_]+/.exec(String(error?.message ?? error))?.[0]
    if (key) r.bad[Object.keys(what)[0]] = key
    else if (error) sayError(error)
    if (p) M.rows = M.rows.map((x) => x.id === p.id ? p : x)
    if (U.view === 'make') drawProposals()
  })
}
async function changeMake(work) {
  try { await lastSave; takeMake(await work()) } catch (e) { badName(e) || sayError(e) }
  if (U.view === 'make') drawMake()
}
const changeAll = (chosen) => changeMake(() => call('make.choose', { chosen }))
function badName(e) {
  if (badField(e) !== 'name') return false
  W.nameBad.textContent = errorText(e)
  W.newName.focus()
  return true
}
const newDeck = () => ({ deck: null, name: W.newName.value.trim() || t('make.default_name') })
function setTarget(value) {
  const deck = S.decks.find((d) => String(d.id) === value)
  return changeMake(() => call('make.target', deck ? { deck: deck.id } : newDeck()))
}
async function discardAll() {
  if (!await confirmAsk(t('make.discard'), t('make.discard_ask', { n: M.rows.length }), t('make.discard'), true)) return
  await lastSave
  await run(() => call('make.discard'))
}
async function saveProposals() {
  if (starting) return
  starting = true
  try {
    await lastSave
    if (written !== kept) await saveDraft()
    const stuck = M.rows.map((p) => rowsById.get(p.id)).find((r) => r.p.chosen && Object.keys(r.bad).length)
    if (stuck) return stuck.focusBad()
    if (M.target.deck == null && newDeck().name !== M.target.name) takeMake(await call('make.target', newDeck()))
    const r = await call('make.save')
    if (r.wrong) {
      for (const { id, bad } of r.wrong) rowsById.get(id).bad[badField(bad)] = bad
      drawProposals()
      return rowsById.get(r.wrong[0].id).focusBad()
    }
    saved = r
    rowsById.clear()
    // Empty, or the next text when one was written meanwhile.
    if (written === kept) W.text.value = r.text
    await load()
    tell(t('make.saved', { n: r.n }))
    scrollTo(0, 0)
    byId('study-saved')?.focus({ preventScroll: true })
  } catch (e) { badName(e) || sayError(e) } finally { starting = false }
}
/** What is written stays when the person goes away. */
function keepDraft(ms = 500) {
  written++
  clearTimeout(keepTimer)
  keepTimer = setTimeout(saveDraft, ms)
}
async function saveDraft() {
  clearTimeout(keepTimer)
  const mine = written
  try { await call('make.draft', writtenNow()); kept = Math.max(kept, mine) } catch (e) { console.error(e) }
}
const writtenNow = () => ({ text: W.text.value, kind: W.kind.value, level: W.level.value })
async function begin(how, replace = false) {
  if (starting) return
  starting = true
  clearTimeout(keepTimer)
  textBad = ''
  const { level, ...rest } = writtenNow()
  const args = { ...rest, ...(how === 'start' && { level }), ...(replace && { replace }) }
  const mine = written
  let waiting
  try {
    await lastSave
    waiting = (await call('make.' + how, args)).waiting
    if (!waiting) { kept = Math.max(kept, mine); saved = null; rowsById.clear() }
  } catch (e) {
    if (/error\.(empty_text|too_long)/.test(String(e?.message ?? e))) { textBad = errorText(e); W.text.focus() } else sayError(e)
  }
  starting = false
  if (waiting && await confirmAsk(t('make.replace_title'), t('make.replace', { n: waiting }), t('make.replace_ok'), true)) return begin(how, true)
  if (written !== kept) keepDraft(0)
  if (waiting) return
  if (textBad) return drawWriting()
  await load()
}

/** The place in the text a card came from: spaces and line breaks may differ. */
function showQuote(quote) {
  const words = quote.trim().split(/\s+/).map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
  const found = new RegExp(words.join('\\s+')).exec(W.text.value)
  if (!found) return say(t('make.quote_none'))
  const { index } = found, look = getComputedStyle(W.text)
  // A selection does not scroll its box by itself, so a copy of the text up to it is measured.
  const copy = h('div', { style: 'position:absolute;visibility:hidden;white-space:pre-wrap;overflow-wrap:break-word;box-sizing:border-box' }, W.text.value.slice(0, index + found[0].length))
  for (const k of ['font', 'letterSpacing', 'lineHeight', 'padding']) copy.style[k] = look[k]
  copy.style.width = W.text.clientWidth + 'px'
  document.body.append(copy)
  const bottom = copy.offsetHeight
  copy.remove()
  W.text.focus({ preventScroll: true })
  W.text.setSelectionRange(index, index + found[0].length)
  W.text.scrollTop = Math.max(0, bottom - W.text.clientHeight / 2)
  W.text.scrollIntoView({ block: 'center' })
}

/** While a text is read, on any screen. */
let looking = false
async function readMake() {
  if (S?.make.state !== 'reading' || looking || !U.active || document.hidden) return
  looking = true
  try {
    const mine = turn, m = await call('make.state')
    if (mine !== turn) return
    takeMake(m)
    if (U.view === 'make') drawMake()
    if (m.state !== 'reading') { drawTop(); madeCards() }
  } catch (e) { console.error(e) } finally { looking = false }
}
/** The reading has ended, whoever saw it first. */
function madeCards() {
  const n = S.make.rows
  if (!n) return
  const text = t('make.proposals', { n })
  if (U.view === 'make') tell(text)
  else if (U.view !== 'study') say(text, { ms: 8000, act: [t('tabs.make'), openMake] })
}

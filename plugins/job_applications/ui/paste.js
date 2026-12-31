// The box to paste a posting into, and what was made of it to look over before it is saved.
const POSTING_TOP = 15000
const pasteBox = h('textarea', { id: 'paste-text', rows: 5, spellcheck: 'false' })
const lettersOf = (text) => [...text].length
let keepTimer
/** What is written and changed here stays when the person goes to another screen. */
function keepPaste(ms = 500) {
  clearTimeout(keepTimer)
  keepTimer = setTimeout(keepNow, ms)
}
function keepNow() {
  clearTimeout(keepTimer)
  keepTimer = 0
  return U.reading ? null : call('paste.save', { text: pasteBox.value, open: !!U.pasting, preview: U.preview }).catch(console.error)
}
pasteBox.addEventListener('input', () => { U.pasteError = ''; drawPasteState(); keepPaste() })
pasteBox.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); readPosting() } })

function openPaste() {
  U.pasting = true
  draw()
  keepPaste()
  ;(U.preview ? byId('preview').querySelector('h2') : pasteBox).focus()
}
async function togglePaste() {
  if (U.view !== 'board') { if (!await show('board')) return } else if (U.pasting) { U.pasting = false; keepPaste(); return draw() }
  openPaste()
}

function drawFirst() {
  paint('first', [S.empty && !U.preview], () => S.empty && !U.preview && [
    h('h1', {}, t('first.title')), h('p', { class: 'lead' }, t('first.body')),
    btn(t('first.sample'), () => once('sample', async () => { await call('sample.load'); await load(); byId('tab-board')?.focus() }), 'accent big', { id: 'load-sample' }),
    h('p', { class: 'hint' }, t('first.sample_hint')), h('h2', {}, t('first.or'))])
}

const pasteState = { error: h('p', { class: 'bad', role: 'alert' }), acts: h('div', { class: 'acts' }) }
function drawComposer() {
  const on = (S.empty || U.pasting) && !U.preview
  byId('composer').hidden = !on
  if (!on) return
  if (!pasteBox.isConnected) put('composer', pasteBox, pasteState.error, h('div', { class: 'under' }, h('p', { class: 'hint' }), pasteState.acts))
  pasteBox.placeholder = t('paste.placeholder')
  pasteBox.setAttribute('aria-label', t('paste.label'))
  pasteBox.readOnly = !!U.reading
  byId('composer').querySelector('.hint').textContent = t('common.sent_to_ai')
  drawPasteState()
}
function drawPasteState() {
  const n = lettersOf(pasteBox.value), blank = !pasteBox.value.trim()
  const error = n > POSTING_TOP ? t('paste.too_long', { n }) : U.pasteError
  if (pasteState.error.textContent !== error) pasteState.error.textContent = error
  pasteState.error.hidden = !error
  paint(pasteState.acts, [S.empty, S.mine, blank, n > POSTING_TOP, U.reading], () => U.reading
    ? [btn(t('common.stop'), stopReading, '', { id: 'read-stop' }), btn([spin(), t('paste.reading')], null, 'accent', { id: 'read', disabled: true })]
    : [S.empty && btn(t('paste.direct'), newCard, 'quiet', { id: 'add-card' }), (S.empty || (blank && !S.mine)) && btn(t('paste.sample'), putSample, '', { id: 'paste-sample' }),
      btn([svg('sparkle', 15), t('paste.read')], readPosting, blank && S.empty ? '' : 'accent', { id: 'read', disabled: blank || n > POSTING_TOP })])
}
const putSample = () => once('posting', async () => {
  const { text } = await call('read.sample')
  if (pasteBox.value.trim() && pasteBox.value !== text && !await confirmAsk(t('paste.replace_title'), t('paste.replace_body'), t('paste.replace'))) return
  pasteBox.value = text
  U.pasteError = ''
  drawPasteState()
  keepPaste(0)
  byId('read').focus()
})

async function readPosting() {
  if (U.reading || !pasteBox.value.trim() || lettersOf(pasteBox.value) > POSTING_TOP) return
  clearTimeout(keepTimer)
  const mine = U.reading = {}
  U.pasteError = ''
  U.pasting = true
  U.preview = null
  drawPaste()
  let r
  try { r = await call('read', { text: pasteBox.value }) } catch (e) { r = { error: errorText(e) } }
  if (U.reading !== mine) return
  U.reading = null
  if (r.error) U.pasteError = r.error
  else if (!r.stopped) takePreview(r.preview)
  drawPaste()
  if (U.preview && U.view === 'board') byId('preview').querySelector('h2')?.focus({ preventScroll: true })
}
function stopReading() {
  U.reading = null
  call('read.stop').then(() => keepPaste(0)).catch(sayError)
  drawPaste()
  say(t('paste.stopped'))
  pasteBox.focus()
}
function takePreview(p) {
  U.lit = []
  U.preview = p?.cards.length ? p : null
  if (p && !p.cards.length) { U.pasteError = t('paste.nothing'); U.pasting = true }
}
/** Goes on with what was pasted before. A reading begun before this screen opened is waited for. */
function takePaste(begin) {
  if (!begin && U.reading !== 'away') return
  const { text, open, preview, running } = S.paste, was = U.reading
  if (begin && text && !pasteBox.value) { pasteBox.value = text; U.pasting = open }
  U.reading = running ? 'away' : null
  if (running) U.pasting = true
  else if (preview) { takePreview(preview); U.pasting = U.pasting || open }
  else if (was) U.pasteError = t('paste.nothing')
  if (begin || !running) drawPreview()
}
/** The box, or what was made of it: only one of them is there. */
function drawPaste() {
  if (!S) return
  draw()
  drawPreview()
}

// ---------- looking it over ----------
const touched = () => { U.preview.touched = true; drawSave(); keepPaste() }
/** The mark on a value that may be wrong. It says why, and goes when the person says it is right or changes it. */
function doubt(checks, key) {
  if (!checks?.[key]) return null
  const settle = () => { delete checks[key]; root.remove() }
  const why = h('span', { class: 'why', hidden: true }, t('check.' + checks[key]), link(t('common.right'), () => { settle(); touched() }))
  const mark = h('button', { type: 'button', class: 'doubt', 'aria-expanded': 'false', onclick: () => { why.hidden = !why.hidden; mark.setAttribute('aria-expanded', String(!why.hidden)) } }, t('common.check'))
  const root = Object.assign(h('span', { class: 'doubts' }, mark, why), { settle })
  return root
}
/** One line of the preview: a name, a box and the doubt about it. `lines` are where in the posting it stands. */
function madeLine(name, control, { lines = [], marks = [] } = {}) {
  const from = lines.filter(Boolean)
  return h('div', { class: 'made-line', 'data-lines': from.join(' ') },
    from.length ? h('button', { type: 'button', class: 'name from', 'aria-label': t('preview.see_source', { field: name }), onclick: () => light(from) }, name) : h('span', { class: 'name' }, name),
    h('div', { class: 'control' }, control, marks))
}
function drawPreview() {
  const p = U.preview, on = !!p || !!U.reading
  byId('preview').hidden = !on || U.view !== 'board'
  if (U.reading) return put('preview', h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  if (!p) return put('preview')
  put('preview',
    h('header', {}, h('h2', { tabindex: -1 }, t('preview.title', { n: p.cards.length })), h('p', { class: 'hint' }, t('preview.source_hint'))),
    p.by === 'rules' && notice(t('preview.by_rules'), [[t('preview.again'), readAgain, 'read-again']], { tone: 'calm' }),
    h('div', { class: 'sides' },
      h('div', { class: 'mades', onfocusin: (e) => { const at = e.target.closest('[data-lines]')?.dataset.lines; if (at) light(at.split(' ').map(Number)) } }, p.cards.map(madeCard)),
      h('aside', { id: 'source', 'aria-label': t('preview.source') }, h('header', {}, h('h3', {}, t('preview.source')), icoBtn('x', t('common.close'), () => light([]))),
        h('div', { class: 'words', tabindex: 0 }, p.source.split('\n').map((x) => h('div', {}, x || ' '))))),
    h('div', { class: 'savebar' }, btn(t('preview.discard'), dropPreview, 'quiet', { id: 'drop-preview' }), btn(t('preview.back'), backToText, 'quiet', { id: 'back-to-text' }), h('span', { class: 'gap' }), btn('', saveCards, 'accent', { id: 'save-cards' })))
  growAll(byId('preview'))
  light(U.lit)
  drawSave()
}
function light(lines) {
  U.lit = lines
  const root = byId('source')
  if (!root) return
  root.classList.toggle('lit', lines.length > 0)
  const words = root.querySelector('.words')
  ;[...words.children].forEach((el, i) => el.classList.toggle('on', lines.includes(i + 1)))
  const first = words.querySelector('.on')
  if (first) words.scrollTop = Math.max(0, first.offsetTop - words.clientHeight / 3)
}
const chosen = () => U.preview.cards.filter((c) => c.on)
function drawSave() {
  const b = byId('save-cards')
  if (!b) return
  const n = chosen().length
  into(b, working.has('save') && spin(), t('preview.save', { n }))
  b.disabled = !n || working.has('save')
}

function madeCard(c, n) {
  const el = h('article', { class: 'made' + (c.on ? '' : ' off'), 'data-made': n })
  const again = (focus) => { const next = madeCard(c, n); el.replaceWith(next); growAll(next); next.querySelector(focus)?.focus(); touched() }
  /** Listens to a box: writes what it holds, and a value changed by hand is no longer in doubt. */
  const on = (box, write, mark) => {
    let was = box.read()
    box.changed = () => { const v = box.read(); if (v === undefined || same(v, was)) return; was = v; write(v); mark?.settle(); touched() }
    return box.el
  }
  const text = (of, key, name, max, mark, more = {}) => on(textBox(of[key], { label: t(name), max, ...more }), (v) => { of[key] = v }, mark)
  const marks = Object.fromEntries(['company', 'role', 'deadline'].map((k) => [k, doubt(c.check, k)]))
  const company = text(c, 'company', 'field.company', 60, marks.company)
  into(el,
    h('div', { class: 'made-top', 'data-lines': c.lines?.company ?? '' },
      h('input', { type: 'checkbox', checked: c.on, 'aria-label': t('preview.include', { company: c.company }), onchange: (e) => { c.on = e.target.checked; el.classList.toggle('off', !c.on); touched() } }),
      h('div', { class: 'control strong' }, company, marks.company)),
    c.same != null && notice(t('preview.same'), [[t('preview.same_open'), () => openCard(c.same)]], { tone: 'calm' }),
    madeLine(t('field.role'), text(c, 'role', 'field.role', 60, marks.role), { lines: [c.lines?.role], marks: marks.role }),
    madeLine(t('field.employment'), on(pickBox(c.employment, options('employment', EMPLOYMENTS, 'employment.none'), { label: t('field.employment') }), (v) => { c.employment = v })),
    madeLine(t('field.stage'), on(pickBox(c.stage, options('stage', STAGES), { label: t('field.stage') }), (v) => { c.stage = v })),
    madeLine(t('field.deadline'), on(deadlineBox({ kind: c.deadline_kind, date: c.deadline_date, time: c.deadline_time }, { wait: 0 }), (v) => { [c.deadline_kind, c.deadline_date, c.deadline_time] = [v.kind, v.date, v.time] }, marks.deadline), { lines: [c.lines?.deadline], marks: marks.deadline }),
    c.questions.length > 0 && h('h3', {}, t('field.questions')),
    c.questions.map((q, i) => {
      const asked = doubt(q.check, 'text'), most = doubt(q.check, 'limit'), unit = doubt(q.check, 'unit')
      return h('div', { class: 'made-part', 'data-lines': q.line ?? '' }, h('span', { class: 'n num' }, comma(i + 1)),
        h('div', { class: 'control' }, text(q, 'text', 'field.question', 1000, asked, { area: true, class: 'grows' }), asked,
          on(limitBox(q), (v) => { if (v.limit !== q.limit) most?.settle(); if (v.unit !== q.unit) unit?.settle(); Object.assign(q, v) }), most, unit),
        icoBtn('x', t('common.remove'), () => { c.questions.splice(i, 1); again() }))
    }),
    c.events.length > 0 && h('h3', {}, t('field.events')),
    c.events.map((x, i) => {
      const title = doubt(x.check, 'title'), date = doubt(x.check, 'date')
      return h('div', { class: 'made-part', 'data-lines': x.line ?? '' }, svg('calendar', 15),
        h('div', { class: 'control event' }, text(x, 'title', 'field.event_title', 40, title), title, eventWhen(x, (k, v) => { x[k] = v; if (k === 'date' || k === 'time') date?.settle(); touched() }), date,
          text(x, 'note', 'field.event_note', 200, null, { placeholder: t('field.event_note') })),
        icoBtn('x', t('common.remove'), () => { c.events.splice(i, 1); again() }))
    }),
    c.wants.length > 0 && h('div', { class: 'made-line', 'data-lines': (c.lines?.wants ?? []).filter(Boolean).join(' ') }, h('span', { class: 'name' }, t('field.wants')), h('div', { class: 'control' }, on(wantsBox(c.wants), (v) => { c.wants = v }))))
  return el
}

// ---------- the end of it ----------
const sureToLose = async () => !U.preview.touched || confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true)
async function readAgain() {
  if (!await sureToLose()) return
  pasteBox.value = U.preview.source
  readPosting()
}
async function backToText() {
  if (!await sureToLose()) return
  if (!pasteBox.value.trim()) pasteBox.value = U.preview.source
  U.preview = null
  U.pasting = true
  drawPaste()
  keepPaste(0)
  pasteBox.focus()
}
async function dropPreview() {
  if (!await sureToLose()) return
  U.preview = null
  U.pasting = false
  pasteBox.value = ''
  drawPaste()
  keepPaste(0)
  byId('open-paste')?.focus()
}
const saveCards = () => once('save', async () => {
  const cards = chosen()
  if (!cards.length) return
  clearTimeout(keepTimer)
  const kept = { text: pasteBox.value, preview: structuredClone(U.preview) }
  drawSave()
  try {
    const send = (allow) => call('cards.save', { cards, source: U.preview.source, allow_same: allow })
    let r = await send(false)
    if (r.same) {
      // Those the person saw marked and turned on again need no second question.
      const seen = new Set(cards.map((c) => c.same))
      const names = r.same.filter((x) => !seen.has(x.id)).map((x) => [x.company, x.role].filter(Boolean).join(' · '))
      if (names.length && !await confirmAsk(t('preview.same_title'), t('preview.same_body', { names: names.join(', ') }), t('preview.same_save'))) return
      r = await send(true)
    }
    U.preview = null
    U.pasting = false
    pasteBox.value = ''
    markFresh(r.ids)
    U.stage = columnOf(cards[0].stage)
    await load()
    drawPreview()
    const n = cards.findIndex((c) => c.questions.length)
    undoable(t('preview.saved'), () => undoSave(r.batch, kept), n >= 0 && [t('preview.write_now'), () => openWrite(r.ids[n]), 'write-now'])
    byId('board').querySelector(`[data-card="${r.ids[0]}"] .open`)?.focus({ preventScroll: true })
  } finally { working.delete('save'); drawSave() }
})
async function undoSave(batch, kept) {
  await call('cards.undo', { batch })
  if (U.preview || U.reading || pasteBox.value.trim()) return
  pasteBox.value = kept.text
  U.preview = kept.preview
  U.pasting = true
  drawPreview()
  keepPaste(0)
}

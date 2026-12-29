// The box to write in, and the rows to check before they are saved.
const box = h('textarea', { id: 'text', rows: '2', spellcheck: 'false' })
let keepTimer
const draftNow = () => ({ text: box.value, preview: U.preview })
/** What is being written stays when the person goes to another screen. */
function keepDraft(ms = 500) {
  clearTimeout(keepTimer)
  keepTimer = setTimeout(() => { if (!U.reading) call('draft.save', draftNow()).catch(console.error) }, ms)
}
function setText(text) { box.value = text; grow(); drawComposer() }
function grow() { box.style.height = 'auto'; box.style.height = `${Math.min(box.scrollHeight + 2, 260)}px` }

box.addEventListener('input', () => { grow(); U.boxError = null; drawComposer(); keepDraft() })
box.addEventListener('keydown', (e) => {
  if (e.key !== 'Enter' || e.shiftKey || e.isComposing || e.keyCode === 229) return
  e.preventDefault()
  readText()
})

/** Made once: a redraw in the middle of typing would break the input of Korean, Japanese and Chinese. */
const C = {}
function makeComposer() {
  C.go = btn('', readText, 'accent', { id: 'read' })
  C.stop = btn('', stopReading, '', { id: 'stop' })
  C.file = h('button', { class: 'btn quiet', type: 'button', id: 'file', onclick: pickFile })
  C.hand = h('button', { class: 'btn quiet', type: 'button', id: 'hand', onclick: () => openEntry() })
  C.error = h('p', { class: 'bad', role: 'alert' })
  C.note = h('p', { class: 'hint' })
  put('composer', box, C.error, h('div', { class: 'bar' }, C.file, C.hand, h('span', { class: 'gap' }), C.stop, C.go), C.note)
}
function drawComposer() {
  box.placeholder = t('write.placeholder')
  box.setAttribute('aria-label', t('write.label'))
  box.readOnly = !!U.reading
  C.go.replaceChildren(...(U.reading ? [spin(), t('write.reading')] : [t('write.read')]))
  C.go.disabled = !!U.reading || !box.value.trim()
  C.stop.textContent = t('write.stop')
  C.stop.hidden = !U.reading
  C.file.replaceChildren(svg('file', 15), t('write.file'))
  C.hand.replaceChildren(svg('plus', 15), t('write.by_hand'))
  C.file.disabled = C.hand.disabled = !!U.reading
  C.error.textContent = U.boxError ?? ''
  C.error.hidden = !U.boxError
  C.note.textContent = t('write.sent_to_model')
}

async function readText() {
  if (U.reading || !box.value.trim()) return
  clearTimeout(keepTimer)
  const mine = U.reading = {}
  U.boxError = null
  U.preview = null
  drawComposer()
  drawPreview()
  try {
    const r = await call('read', { text: box.value })
    if (U.reading !== mine) return
    U.reading = null
    if (!r.stopped) usePreview(r.preview)
  } catch (e) {
    if (U.reading !== mine) return
    U.reading = null
    U.boxError = errorText(e)
  }
  drawComposer()
  drawPreview()
}
function stopReading() {
  U.reading = null
  call('read.stop').catch(console.error)
  drawComposer()
  drawPreview()
  box.focus()
}
function usePreview(p) {
  U.preview = p
  for (const r of p?.rows ?? []) r.text ??= typed(r.amount)
}

// ---------- files ----------
const FILE_MAX = 256 * 1024
/** UTF-8 first, then the older encoding spreadsheets of this language use, then EUC-KR. */
function decode(bytes) {
  const old = { ja: 'shift_jis', 'zh-Hans': 'gb18030', es: 'windows-1252', fr: 'windows-1252', 'pt-BR': 'windows-1252' }[lang]
  for (const name of ['utf-8', old, 'euc-kr'].filter(Boolean)) {
    try {
      const text = new TextDecoder(name, { fatal: true }).decode(bytes)
      if (!text.includes('\0')) return text
    } catch { /* not this one */ }
  }
  throw new Error('error.file')
}
const isText = (name) => /\.(txt|csv)$/i.test(name ?? '')
function addText(bytes) {
  const text = decode(bytes).trim()
  if (!text) throw new Error('error.file')
  setText([box.value.trimEnd(), text].filter(Boolean).join('\n'))
  keepDraft()
  box.focus()
}
async function takeFile(name, read) {
  U.boxError = null
  try {
    if (U.reading) return
    if (!isText(name)) throw new Error('error.file_kind')
    addText(await read())
  } catch (e) {
    U.boxError = errorText(e)
    drawComposer()
  }
}
const fromFile = (f) => takeFile(f.name, async () => {
  if (f.size > FILE_MAX) throw new Error('error.too_long')
  return new Uint8Array(await f.arrayBuffer())
})
function pickFile() {
  const el = h('input', { type: 'file', accept: '.txt,.csv,text/plain,text/csv', style: 'display:none' })
  el.addEventListener('change', () => { if (el.files[0]) fromFile(el.files[0]); el.remove() })
  el.addEventListener('cancel', () => el.remove())
  document.body.append(el)
  el.click()
}
addEventListener('dragover', (e) => e.preventDefault())
addEventListener('drop', (e) => { e.preventDefault(); if (e.dataTransfer?.files[0]) fromFile(e.dataTransfer.files[0]) })

// ---------- the rows ----------
const chosen = () => U.preview.rows.filter((r) => r.on)
function drawPreview() {
  const p = U.preview
  byId('preview').hidden = !p && !U.reading
  if (U.reading) return put('preview', h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i')))
  if (!p) return put('preview')
  const none = !p.rows.length
  put('preview',
    h('h2', {}, none ? t('check.none') : t('check.title', { n: p.rows.length })),
    p.by === 'rules' && h('div', { class: 'note' }, h('span', {}, t('check.no_model')), btn(t('check.again'), readText, 'small', { id: 'again' })),
    !none && h('div', { class: 'rows' },
      h('div', { class: 'row heads', 'aria-hidden': 'true' }, h('span'), ['date', 'type', 'memo', 'category', 'method', 'amount'].map((k) => h('span', { class: k }, t('field.' + k))), h('span')),
      p.rows.map(rowOf)),
    leftOut(p),
    h('div', { class: 'bar end' }, btn(t('check.drop_all'), dropAll, 'quiet', { id: 'drop' }), !none && h('button', { class: 'btn accent', type: 'button', id: 'save', onclick: saveRows })))
  drawSave()
}
function drawSave() {
  const b = byId('save')
  if (!b) return
  const n = chosen().length
  b.textContent = t('check.save', { n })
  b.disabled = !n || U.saving
}

function rowOf(r) {
  const redraw = (name) => { const next = rowOf(r); el.replaceWith(next); next.querySelector(`.${name} select`).focus(); drawSave(); keepDraft() }
  const known = (field) => { r.guessed = r.guessed.filter((g) => g !== field); if (r.bad) delete r.bad[field] }
  /** A box with what is to be known about it below. */
  const cell = (name, control, ...marks) => {
    const guess = r.guessed.includes(name), bad = r.bad?.[name]
    if (guess) control.classList.add('guess')
    if (bad) control.setAttribute('aria-invalid', 'true')
    return h('label', { class: 'cell ' + name }, h('span', { class: 'name' }, t('field.' + name)), control, h('span', { class: 'marks' }, guess && h('span', { class: 'mark' }, t('check.guessed')), marks, bad && h('span', { class: 'bad' }, t(bad))))
  }
  const typedIn = (name, set) => (e) => {
    set(e.target.value)
    if (r.guessed.includes(name) || r.bad?.[name]) {
      known(name)
      e.target.classList.remove('guess')
      e.target.removeAttribute('aria-invalid')
      e.target.nextElementSibling.querySelectorAll('.mark:not(.stay), .bad').forEach((x) => x.remove())
    }
    keepDraft()
  }
  const el = h('div', { class: 'row' + (r.on ? '' : ' off') },
    h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('check.pick'), onchange: (e) => { r.on = e.target.checked; el.classList.toggle('off', !r.on); drawSave(); keepDraft() } }),
    cell('date', h('input', { type: 'date', value: r.date, oninput: typedIn('date', (v) => { r.date = v }) }), r.time && h('span', { class: 'mark stay' }, r.time)),
    cell('type', select(r.type, typeOpts(), (v) => {
      if (sideOf(v) !== sideOf(r.type)) { r.category = otherOf(v); r.learn = false; known('category') }
      r.type = v
      redraw('type')
    })),
    cell('memo', h('input', { type: 'text', maxlength: '60', value: r.memo, placeholder: catName(r.category), oninput: typedIn('memo', (v) => { r.memo = v }) }), r.there && h('span', { class: 'mark warn stay' }, t('check.there'))),
    cell('category', select(r.category, catOpts(r.type), (v) => { r.category = v; r.learn = true; known('category'); redraw('category') })),
    cell('method', select(r.method, methodOpts(), (v) => { r.method = v || null; known('method'); redraw('method') })),
    cell('amount', h('input', { type: 'text', inputmode: 'decimal', class: 'num', value: r.text, oninput: typedIn('amount', (v) => {
      r.text = v
      if (r.check) { r.check = false; el.querySelector('.amount .mark')?.remove() }
    }) }), r.check && h('span', { class: 'mark warn' }, t('check.look'))),
    icoBtn('x', t('check.remove'), () => { U.preview.rows.splice(U.preview.rows.indexOf(r), 1); drawPreview(); keepDraft() }))
  return el
}

function leftOut(p) {
  const without = (list, x) => () => { list.splice(list.indexOf(x), 1); drawPreview(); keepDraft() }
  const line = (list, x, text, why, preset) => h('li', {}, h('span', { class: 'what' }, text), h('span', { class: 'why' }, why), link(t('check.add_one'), () => openEntry(preset, without(list, x))))
  const lines = [
    ...p.dropped.map((x) => line(p.dropped, x, x.text, t('reason.' + x.reason), { memo: x.text.slice(0, 60), text: typed(x.amount) })),
    ...p.missed.map((x) => line(p.missed, x, x.text, t('check.missed', { amount: money(x.amount) }), { memo: x.text.slice(0, 60), text: typed(x.amount) })),
    ...p.unread.map((x) => line(p.unread, x, x, t('check.unread'), { memo: x.slice(0, 60) })),
  ]
  return lines.length > 0 && h('div', { class: 'left' }, h('h3', {}, t('check.left_out')), h('ul', {}, lines))
}

async function dropAll() {
  U.preview = null
  U.boxError = null
  setText('')
  drawPreview()
  keepDraft(0)
  box.focus()
}
async function saveRows() {
  const rows = chosen()
  if (!rows.length || U.saving) return
  const kept = { text: box.value, preview: structuredClone(U.preview) }
  U.saving = true
  drawSave()
  clearTimeout(keepTimer)
  try {
    const items = rows.map(({ type, date, time, memo, category, method, text, learn }) => ({ type, date, time, memo, category, method, amount: text, learn }))
    const r = await call('entries.add', { items, close_draft: true })
    if (r.wrong) return showWrong(rows, r.wrong)
    U.preview = null
    setText('')
    drawPreview()
    await showSaved(r)
    say(t('check.saved', { n: r.ids.length }), { ms: 10000, act: [t('check.undo'), () => undo(r.batch, kept)] })
  } catch (e) {
    sayError(e)
  } finally {
    U.saving = false
    drawSave()
  }
}
function showWrong(rows, wrong) {
  for (const r of rows) r.bad = null
  for (const w of wrong) rows[w.row].bad = Object.fromEntries(w.bad.map((b) => [b.field, b.key]))
  drawPreview()
  const first = document.querySelector('#preview [aria-invalid]')
  first?.focus()
  first?.scrollIntoView({ block: 'center' })
  say(t('check.fill'), { error: true })
}
async function undo(batch, kept) {
  try {
    await call('entries.undo', { batch })
    U.preview = kept.preview
    setText(kept.text)
    keepDraft(0)
    drawPreview()
    await load()
  } catch (e) { sayError(e) }
}
/** Goes to the month of what was saved and marks the new entries for a moment. */
async function showSaved(r) {
  if (!r.months.includes(U.month ?? S.this_month)) U.month = [...r.months].sort().at(-1)
  U.filter = null
  U.fresh = new Set(r.ids)
  await load()
  setTimeout(() => { U.fresh = new Set() }, 3000)
}

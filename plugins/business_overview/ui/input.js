// The box to paste into. Its text is kept while it is written, and stays when the box is closed.
const MAX = { chars: 30000, lines: 600 }
const box = h('textarea', { id: 'paste', rows: '7', spellcheck: 'false' })
/** `v` counts what was typed, so an answer from before it is not put over it. */
const W = { v: 0, csv: false, timer: null, flying: null, unsaved: false, error: null, sending: false }
const writing = () => !!(W.timer || W.flying || W.unsaved)
const status = () => W.sending ? 'reading' : S?.draft?.status ?? 'text'

function keepText(ms = 500) {
  clearTimeout(W.timer)
  W.timer = setTimeout(saveText, ms)
}
async function saveText() {
  clearTimeout(W.timer)
  W.timer = null
  const mine = W.flying = call('draft.save', { text: box.value, csv: W.csv })
  try {
    await mine
    W.unsaved = false
  } catch (e) {
    // Until it is saved, what the server has is older than what is in the box.
    if (!W.unsaved) sayError(e)
    W.unsaved = true
  } finally { if (W.flying === mine) W.flying = null }
}
/** What is not saved yet is saved when the screen is left. */
function flush() {
  if (W.timer) saveText()
  if (D?.timer) sendDraft()
}
/** Lets go of what was being typed: it is about to be replaced. */
async function dropText() {
  clearTimeout(W.timer)
  W.timer = null
  await W.flying?.catch(() => {})
  W.unsaved = false
}
function setText(text, csv) {
  box.value = text
  W.csv = csv
  W.v++
  W.error = null
  drawWrite()
}
box.addEventListener('input', () => {
  W.v++
  W.error = null
  if (!box.value.trim()) W.csv = false
  drawWrite()
  keepText()
})
box.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); if (!C.read.disabled) readText() } })

/** Made once: a redraw in the middle of typing would break the input of Korean, Japanese and Chinese. */
const C = {}
function makeInput() {
  C.title = h('h2')
  C.close = h('button', { class: 'icon', type: 'button', id: 'input-close', onclick: closeInput }, svg('x'))
  C.picker = h('input', { type: 'file', accept: '.csv,.tsv,.txt', hidden: true, onchange: () => { const f = C.picker.files[0]; C.picker.value = ''; if (f) takeFile(f) } })
  C.file = btn('', () => C.picker.click(), '', { id: 'file' })
  C.hand = btn('', () => openMonth(S.month), '', { id: 'hand' })
  C.size = h('span', { class: 'hint num' })
  C.stop = btn('', stopReading, '', { id: 'stop' })
  C.read = btn('', () => readText(), 'accent', { id: 'read' })
  C.error = h('p', { class: 'bad', role: 'alert' })
  C.note = h('p', { class: 'hint', role: 'status' })
  C.last = h('div', { class: 'last' })
  C.write = h('div', { class: 'write' }, box, C.error, h('div', { class: 'bar' }, C.file, C.picker, C.hand, gap(), C.size, C.stop, C.read), C.note, C.last)
  C.draft = h('div', { class: 'draft' })
  put('composer', h('header', {}, C.title, C.close), C.write, C.draft)
}
function drawInput() {
  byId('composer').hidden = !U.open
  if (!U.open) return
  C.title.textContent = t('input.title')
  C.close.setAttribute('aria-label', t('input.close'))
  C.close.title = t('input.close')
  C.write.hidden = status() === 'ready'
  C.draft.hidden = status() !== 'ready'
  drawWrite()
}
function drawWrite() {
  const at = status(), busy = at === 'reading', text = box.value
  const size = { chars: [...text].length, lines: text ? text.replace(/\n$/, '').split('\n').length : 0 }
  const long = size.chars > MAX.chars || size.lines > MAX.lines
  box.placeholder = t('input.placeholder')
  box.setAttribute('aria-label', t('input.label'))
  box.readOnly = busy
  C.file.replaceChildren(svg('file', 15), t('input.file'))
  C.hand.replaceChildren(svg('edit', 15), t('input.by_hand'))
  C.file.disabled = busy
  C.read.replaceChildren(...(busy ? [spin(), t('input.reading')] : [t(at === 'failed' ? 'input.retry' : 'input.read')]))
  C.read.disabled = busy || long || !text.trim()
  C.stop.textContent = t('input.stop')
  C.stop.hidden = !busy
  C.size.textContent = text && !long && !busy ? t('input.size', size) : ''
  const error = long ? t('input.too_long', size) : W.error ?? (at === 'failed' ? t('input.failed') : '')
  if (C.error.textContent !== error) C.error.textContent = error
  C.error.hidden = !error
  const sample = at === 'text' && S?.draft?.sample && !writing()
  C.note.textContent = busy ? t('input.reading_note') : [sample && t('input.sample'), t('input.sent')].filter(Boolean).join(' ')
  C.last.replaceChildren(...(S?.undo && !U.applied && !busy ? [h('span', {}, t('draft.applied', { month: monthName(S.undo.month) })), undoBtn()] : []))
  C.last.hidden = !C.last.firstChild
}
function openInput() {
  U.open = true
  if (S.empty || U.tab !== 'now') U.tab = 'now'
  still(draw)
  scrollTo(0, 0)
  if (status() === 'text' || status() === 'failed') box.focus({ preventScroll: true })
}
function closeInput() {
  flush()
  U.open = false
  draw()
  byId('open-input')?.focus({ preventScroll: true })
}

const readText = once(async (text = box.value, csv = W.csv) => {
  W.error = null
  W.sending = true
  drawInput()
  await dropText()
  try { await call('read', { text, csv }) } catch (e) { W.error = errorText(e) }
  W.sending = false
  U.touched = false
  await load()
  drawInput()
})
const stopReading = once(async () => {
  await run(() => call('read.stop'))
  box.focus({ preventScroll: true })
})

// ---------- files ----------
/** A mark at the start says UTF-16. Then UTF-8, the older encoding spreadsheets of this language use, and EUC-KR. */
function decode(bytes) {
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return new TextDecoder('utf-16le').decode(bytes)
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return new TextDecoder('utf-16be').decode(bytes)
  const old = { ja: 'shift_jis', 'zh-Hans': 'gb18030', es: 'windows-1252', fr: 'windows-1252', 'pt-BR': 'windows-1252' }[lang]
  for (const name of ['utf-8', old, 'euc-kr'].filter(Boolean)) {
    try {
      const text = new TextDecoder(name, { fatal: true }).decode(bytes)
      if (!text.includes('\0')) return text
    } catch { /* not this one */ }
  }
  return null
}
async function takeFile(file) {
  const wrong = (key) => { W.error = t(key); drawWrite() }
  if (/\.(xlsx?|xlsm|xlsb|ods|numbers)$/i.test(file.name)) return wrong('input.excel')
  if (!/\.(csv|tsv|txt)$/i.test(file.name)) return wrong('input.wrong_file')
  if (file.size > 2 ** 20) return wrong('error.too_long')
  try {
    const text = decode(new Uint8Array(await file.arrayBuffer()))?.replace(/\r\n?/g, '\n').trimEnd()
    if (!text) return wrong(text === '' ? 'error.nothing' : 'input.wrong_file')
    const had = box.value.trimEnd()
    setText(had ? `${had}\n\n${text}` : text, /\.csv$/i.test(file.name) && (!had || W.csv))
    keepText(0)
    box.focus({ preventScroll: true })
  } catch (e) { sayError(e) }
}
/** A file dropped beside the box would open instead of this screen. */
for (const kind of ['dragover', 'drop']) addEventListener(kind, (e) => { if (e.dataTransfer?.types.includes('Files')) e.preventDefault() })

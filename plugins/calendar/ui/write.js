// Events from a text: the box, and the rows to check before they are saved.
const LINES = 100, LETTERS = 5000, FILE_SIZE = 1 << 20
const W = { text: '', preview: null, reading: null, error: null }
let keepTimer
/** What is being written stays when the person goes to another screen. */
function keepDraft(ms = 500) {
  clearTimeout(keepTimer)
  keepTimer = setTimeout(sendDraft, ms)
}
function sendDraft() {
  clearTimeout(keepTimer)
  keepTimer = null
  if (!W.reading) call('draft.save', { text: W.text, preview: W.preview }).catch(console.error)
}
const flushDraft = () => { if (keepTimer) sendDraft() }

/** A reading that began before this screen was opened is waited for. */
function takeDraft(begin) {
  const d = S.draft
  if (begin && d?.text) W.text = d.text
  if (d?.reading) { W.reading = 'away'; return }
  W.reading = null
  setPreview(d?.preview ?? null)
  if (P?.id === 'write-panel') { drawBox(); drawFound() }
}
const setPreview = (p) => { W.preview = p }

let box, found
function openWrite() {
  box = h('textarea', { id: 'text', rows: 7, spellcheck: 'false', 'aria-label': t('write.label'), placeholder: t('write.placeholder'), value: W.text, oninput: () => { W.text = box.value; W.error = null; drawBox(); keepDraft() } })
  found = h('div', { id: 'found' })
  openPanel('write-panel', t('write.title'), [box, h('div', { id: 'tools' }), found], { wide: true, first: box, foot: [], redraw: followLists(), leave: async () => { flushDraft(); return true } })
  drawBox()
  drawFound()
}
/** The rows offer the calendars there are, also one that was added while they are checked. */
function followLists() {
  let was = JSON.stringify(S.lists)
  return () => { if (was !== (was = JSON.stringify(S.lists))) drawFound() }
}
function drawBox() {
  if (P?.id !== 'write-panel') return
  if (box.value !== W.text) box.value = W.text
  box.readOnly = !!W.reading
  const at = byId('tools').contains(document.activeElement) ? handle(document.activeElement) : null
  const file = h('input', { type: 'file', id: 'file', class: 'unseen', accept: '.txt,.csv,.md,text/plain,text/csv,text/markdown', tabindex: -1, 'aria-label': t('write.file'), onchange: () => { if (file.files[0]) takeFile(file.files[0]); file.value = '' } })
  put('tools',
    W.error && h('p', { class: 'bad', role: 'alert' }, W.error),
    h('div', { class: 'row' },
      btn(W.reading ? [spin(), t('write.reading')] : [svg('sparkle', 15), t('write.read')], readText, 'accent', { id: 'read', disabled: !!W.reading || !W.text.trim() }),
      W.reading && btn(t('write.stop'), stopReading, '', { id: 'read-stop' }),
      !W.reading && btn(t('write.example'), putExample, 'quiet', { id: 'example' }),
      !W.reading && btn([svg('file', 15), t('write.file')], () => file.click(), 'quiet', { 'data-f': 'pick' }), file),
    h('p', { class: 'hint' }, t('write.sent_to_ai')))
  if (at) (byId('tools').querySelector(`${at}:not(:disabled)`) ?? box).focus()
}

const linesOf = (text) => text.replace(/\r\n?/g, '\n').split('\n').length
const manyLines = () => t('error.too_many_lines', { n: linesOf(W.text.trim()) })
const longText = () => t('error.too_long', { n: [...W.text.trim()].length })
const tooMuch = () => linesOf(W.text.trim()) > LINES ? manyLines() : [...W.text.trim()].length > LETTERS ? longText() : null
/** The server only names the limit; the number is counted here. */
const readError = (e) => /too_many_lines/.test(e.message) ? manyLines() : /too_long/.test(e.message) ? longText() : errorText(e)
async function readText() {
  if (W.reading || !W.text.trim()) return
  W.error = tooMuch()
  if (W.error) return drawBox()
  clearTimeout(keepTimer)
  keepTimer = null
  const mine = W.reading = {}
  W.preview = null
  drawBox()
  drawFound()
  byId('read-stop')?.focus()
  try {
    const r = await call('read', { text: W.text })
    if (W.reading !== mine) return
    if (!r.stopped) setPreview(r.preview)
  } catch (e) {
    if (W.reading !== mine) return
    W.error = readError(e)
  }
  W.reading = null
  if (P?.id !== 'write-panel') {
    if (W.preview) say(t(W.preview.rows.length ? 'write.found' : 'write.none', { n: W.preview.rows.length }), { ms: 10000, act: [t('write.title'), openWrite] })
    return
  }
  drawBox()
  drawFound()
  if (W.preview) byId('rows')?.scrollIntoView({ block: 'nearest' })
}
async function stopReading() {
  W.reading = null
  drawBox()
  drawFound()
  box.focus()
  try { await call('read.stop'); say(t('write.stopped')) } catch (e) { sayError(e) }
}
async function putExample() {
  try {
    const { text } = await call('sample.text')
    if (W.text.trim() && W.text !== text && !await confirmAsk(t('write.example_ask'), t('write.example_body'), t('write.example_do'))) return
    setText(text)
  } catch (e) { sayError(e) }
}
function setText(text) {
  W.text = text
  W.error = null
  drawBox()
  keepDraft()
  box.focus()
}

function readFile(file) {
  return new Promise((resolve, reject) => {
    const r = new FileReader()
    r.onload = () => resolve(new Uint8Array(r.result))
    r.onerror = () => reject(new Error('error.file'))
    r.readAsArrayBuffer(file)
  })
}
/** Korean files saved by old programs are EUC-KR. */
function decode(bytes) {
  const wide = bytes[0] === 0xff && bytes[1] === 0xfe ? 'utf-16le' : bytes[0] === 0xfe && bytes[1] === 0xff ? 'utf-16be' : null
  for (const name of wide ? [wide] : ['utf-8', 'euc-kr']) {
    try {
      const text = new TextDecoder(name, { fatal: true }).decode(bytes)
      if (!/[\u0000-\u0008\u000e-\u001a]/.test(text)) return text
    } catch { continue }
  }
  throw new Error('error.file_text')
}
async function takeFile(file) {
  try {
    if (file.size > FILE_SIZE) throw new Error('error.file_big')
    const text = decode(await readFile(file)).replace(/\r\n?/g, '\n').trim()
    setText([W.text.trimEnd(), text].filter(Boolean).join('\n'))
    W.error = tooMuch()
  } catch (e) { W.error = errorText(e) }
  drawBox()
}

function drawFound() {
  if (P?.id !== 'write-panel') return
  const p = W.preview, open = found.querySelector('.missed')?.open
  P.foot.hidden = !p
  if (!p) return found.replaceChildren(...(W.reading ? [h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i'))] : []))
  found.replaceChildren(...[
    h('h3', { role: 'status' }, t(p.rows.length ? 'write.found' : 'write.none', { n: p.rows.length })),
    p.by === 'rules' && h('div', { class: 'note' }, h('span', {}, t('write.by_rules')), btn(t('write.again'), readText, 'small', { id: 'read-again' })),
    h('div', { id: 'rows' }, p.rows.map(foundRow)),
    p.missed.length > 0 && h('details', { class: 'missed', open: open ?? !p.rows.length }, h('summary', {}, t('write.missed', { n: p.missed.length })), h('ul', {}, p.missed.map((line, n) => h('li', { 'data-id': `missed-${n}` }, h('span', { class: 'text' }, line), btn(t('write.take'), () => take(n), 'small', { 'aria-label': t('write.take_line', { line }) }))))),
  ].filter(Boolean))
  drawSave()
}
function drawSave() {
  const n = W.preview.rows.filter((r) => r.on).length
  P.foot.replaceChildren(btn(t('write.discard'), discard, 'quiet', { id: 'discard' }), h('span', { class: 'gap' }), btn(t('write.save', { n }), saveRows, 'accent', { id: 'save-rows', disabled: !n }))
}
const rowIds = new WeakMap()
let rowsMade = 0
const rowId = (r) => { if (!rowIds.has(r)) rowIds.set(r, `row-${++rowsMade}`); return rowIds.get(r) }
function foundRow(r) {
  const guess = (what) => r.guess?.[what] && h('span', { class: 'tag guess', 'data-guess': what, title: t('write.guess_why') }, t('write.guess'))
  const row = h('div', { class: 'found' + (r.on ? '' : ' off'), role: 'group', 'aria-label': r.title, 'data-id': rowId(r) })
  const touched = (what) => {
    if (r.guess?.[what]) { r.guess[what] = false; for (const el of row.querySelectorAll(`[data-guess="${what}"]`)) el.remove() }
    keepDraft()
  }
  const repeat = repeatFields(r, { touched: keepDraft })
  const on = h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('write.include', { title: r.title }), onchange: () => { r.on = on.checked; row.classList.toggle('off', !r.on); drawSave(); keepDraft() } })
  const labeled = (name, control) => h('label', { class: 'field' }, h('span', { class: 'name' }, t('event.' + name)), control, reason(name))
  row.addEventListener('input', clearBad)
  row.append(on, h('div', { class: 'cells' },
    h('div', { class: 'top' }, h('input', { class: 'title', value: r.title, 'data-field': 'title', 'aria-label': t('event.title'), oninput: (e) => { r.title = e.target.value; keepDraft() } }), r.have && tag(t('write.have'), 'have'),
      icoBtn('x', t('write.leave_out', { title: r.title }), () => { const n = W.preview.rows.indexOf(r); W.preview.rows.splice(n, 1); drawFound(); keepDraft(); (byId('rows').children[Math.min(n, W.preview.rows.length - 1)]?.querySelector('input') ?? box).focus() })), reason('title'),
    whenFields(r, { onstart: repeat.follow, touched, marks: { date: guess('date'), time: guess('time') } }),
    h('div', { class: 'three' },
      h('div', { class: 'field' }, h('span', { class: 'name' }, t('event.repeat')), repeat.box),
      labeled('list', select(r.list, S.lists.map((l) => [l.id, l.name]), (v) => { r.list = Number(v); keepDraft() }, { 'data-field': 'list' })),
      labeled('place', h('input', { value: r.place ?? '', 'data-field': 'place', oninput: (e) => { r.place = e.target.value; keepDraft() } }))),
    r.source && h('div', { class: 'evidence' }, h('span', { class: 'name' }, t('write.source')), h('q', {}, r.source))))
  return row
}
function take(n) {
  const [line] = W.preview.missed.splice(n, 1)
  W.preview.rows.push({ title: line, start: null, end: null, start_time: null, end_time: null, repeat: null, list: S.lists[0].id, place: '', source: line, guess: {}, have: false, on: true })
  drawFound()
  keepDraft()
  byId('rows').lastChild.querySelector('[data-field="start"]').focus()
}
function clearDraft() {
  clearTimeout(keepTimer)
  keepTimer = null
  Object.assign(W, { text: '', preview: null, error: null })
}
async function discard() {
  clearDraft()
  drawBox()
  drawFound()
  box.focus()
  try { await call('draft.save', { text: '', preview: null }) } catch (e) { sayError(e) }
}
const saveRows = once(async () => {
  const rows = W.preview.rows.filter((r) => r.on)
  const rowOf = (r) => byId('rows').children[W.preview.rows.indexOf(r)]
  const point = (r, bad) => { showBad(rowOf(r), bad); say(t(Object.values(bad)[0]), { error: true }) }
  const empty = rows.find((r) => !isDay(r.start))
  if (empty) return point(empty, { start: 'bad.date' })
  const draft = { text: W.text, preview: structuredClone(W.preview) }
  clearTimeout(keepTimer)
  keepTimer = null
  const { bad, ids, batch, first } = await call('save', { rows })
  if (bad) {
    const wrong = Object.keys(bad).map(Number).sort((a, b) => b - a)
    return wrong.forEach((n) => point(rows[n], bad[n]))
  }
  clearDraft()
  shutPanel()
  mark(ids)
  await reveal(rows.map((r) => r.list))
  await goTo(first)
  say(t('write.saved', { n: ids.length }), { ms: 10000, act: [t('event.undo'), () => run(async () => {
    await call('undo', { batch, draft })
    Object.assign(W, draft)
  })] })
})

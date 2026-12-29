// The box to write or paste in, the files, the first screen and the line about the sample.
const box = h('textarea', { id: 'text', rows: '3', spellcheck: 'false' })
let keepTimer
/** What is being written stays when the person goes to another screen. */
function keepDraft(ms = 500) {
  clearTimeout(keepTimer)
  keepTimer = setTimeout(sendDraft, ms)
}
function sendDraft() {
  clearTimeout(keepTimer)
  keepTimer = null
  call('draft.save', { text: box.value, preview: U.preview }).catch(console.error)
}
function setText(text) { box.value = text; drawComposer() }
/** Lower while there are rows to check below it. */
function grow() {
  box.style.height = 'auto'
  if (box.scrollHeight) box.style.height = `${Math.min(box.scrollHeight + 2, U.preview ? 120 : 320)}px`
}
box.addEventListener('input', () => { U.boxError = null; drawComposer(); keepDraft() })

const writing = () => !S || S.empty || U.open || !!U.reading || !!U.preview

/** Made once: a redraw in the middle of typing would break the input of Korean, Japanese and Chinese. */
const C = {}
function makeComposer() {
  C.file = h('input', { type: 'file', id: 'file', class: 'unseen', accept: '.txt,.csv,text/plain,text/csv', onchange: () => { if (C.file.files[0]) fromFile(C.file.files[0]); C.file.value = '' } })
  C.fileText = h('span')
  C.fileBtn = h('label', { class: 'btn quiet' }, C.file, svg('file', 15), C.fileText)
  C.open = h('button', { class: 'opener', type: 'button', id: 'open-composer', onclick: openBox })
  C.hand = btn('', () => openRecord('job'), 'quiet', { id: 'by-hand' })
  C.close = btn('', closeBox, 'quiet', { id: 'close-composer' })
  C.stop = btn('', stopReading, '', { id: 'stop-read' })
  C.go = btn('', readText, 'accent', { id: 'read' })
  C.error = h('p', { class: 'bad', role: 'alert' })
  C.note = h('p', { class: 'hint' })
  C.drop = h('div', { class: 'drop' })
  C.bar = h('div', { class: 'bar' }, C.fileBtn, C.hand, h('div', { class: 'go' }, C.close, C.stop, C.go))
  put('composer', C.open, box, C.error, C.bar, C.note, C.drop)
}
function drawComposer() {
  const on = writing(), first = !S || S.empty
  byId('composer').classList.toggle('on', on)
  box.placeholder = t('write.placeholder')
  box.setAttribute('aria-label', t('write.label'))
  box.readOnly = !!U.reading
  C.open.replaceChildren(svg('plus', 16), h('b', {}, t('write.open')), h('span', {}, t('write.placeholder')))
  C.fileText.textContent = t('write.file')
  C.hand.textContent = t('write.by_hand')
  C.close.textContent = t('common.close')
  C.stop.textContent = t('write.stop')
  C.go.replaceChildren(...(U.reading ? [spin(), t('write.reading')] : [t('write.read')]))
  C.go.disabled = !!U.reading || !box.value.trim()
  C.file.disabled = C.hand.disabled = !!U.reading
  C.fileBtn.classList.toggle('disabled', !!U.reading)
  C.error.textContent = U.boxError ?? ''
  C.error.hidden = !U.boxError
  C.note.textContent = t('write.sent_to_ai')
  C.drop.textContent = t('write.drop')
  C.open.hidden = on
  box.hidden = C.bar.hidden = C.note.hidden = !on
  C.hand.hidden = !first
  C.close.hidden = first || !!U.reading || !!U.preview
  C.stop.hidden = !U.reading
  grow()
}
function openBox() {
  U.open = true
  drawComposer()
  box.focus()
}
function closeBox() {
  U.open = false
  U.boxError = null
  drawComposer()
  C.open.focus()
}

// ---------- reading ----------
const LINES = 200, LETTERS = 15000
async function readText() {
  const text = box.value
  if (U.reading || !text.trim()) return
  U.boxError = text.trim().split('\n').length > LINES || [...text].length > LETTERS ? t('error.too_long') : null
  if (U.boxError) return drawComposer()
  const mine = U.reading = {}
  usePreview(null)
  sendDraft()
  drawComposer()
  drawCheck()
  reveal(byId('preview'), 'end')
  try {
    const p = await call('read', { text })
    // The person stopped it, or asked again: this answer is not wanted.
    if (U.reading !== mine) return
    usePreview(p)
  } catch (e) {
    if (U.reading !== mine) return
    U.boxError = errorText(e)
  }
  U.reading = null
  drawComposer()
  drawCheck()
  if (U.preview) reveal(byId('preview'))
  sendDraft()
}
function stopReading() {
  U.reading = null
  U.open = true
  drawComposer()
  drawCheck()
  box.focus()
}

// ---------- files ----------
const FILE_MAX = 2 * 1024 * 1024
function decode(bytes) {
  for (const name of ['utf-8', 'euc-kr']) {
    try {
      const text = new TextDecoder(name, { fatal: true }).decode(bytes)
      if (!text.includes('\0')) return text
    } catch { /* not this one */ }
  }
  throw new Error('error.file')
}
async function takeFile(name, read) {
  if (U.reading || P) return
  U.boxError = null
  try {
    if (!/\.(txt|csv)$/i.test(name ?? '')) throw new Error('error.file_kind')
    const text = decode(await read()).replace(/\r\n?/g, '\n').trim()
    if (!text) throw new Error('error.file')
    addText(text)
  } catch (e) {
    U.boxError = errorText(e)
  }
  U.open = true
  drawComposer()
  box.focus()
}
const fromFile = (f) => takeFile(f.name, async () => {
  if (f.size > FILE_MAX) throw new Error('error.file_big')
  return new Uint8Array(await f.arrayBuffer())
})
/** Never over what is already written. */
function addText(text) {
  if (!box.value.includes(text)) setText([box.value.trimEnd(), text].filter(Boolean).join('\n'))
  keepDraft()
}
const over = (on) => byId('composer').classList.toggle('over', on)
addEventListener('dragover', (e) => { e.preventDefault(); if (e.dataTransfer?.types.includes('Files') && !P) { if (S && !S.empty && !writing()) { U.open = true; drawComposer() } over(true) } })
addEventListener('dragleave', (e) => { if (!e.relatedTarget) over(false) })
addEventListener('drop', (e) => {
  over(false)
  const files = e.dataTransfer?.files
  if (!files?.length) return
  e.preventDefault()
  files.length > 1 ? takeFile('') : fromFile(files[0])
})

// ---------- the sample ----------
/** Puts the sample text in the box and stops there. */
function trySample() {
  if (U.reading) return
  U.open = true
  U.boxError = null
  addText(t('sample.text'))
  drawComposer()
  reveal(byId('composer'))
  box.focus({ preventScroll: true })
}
const clearSample = once(async () => {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true)) return
  await call('sample.clear')
  await load()
  say(t('sample.cleared'))
})
const loadSample = once(async () => {
  await call('sample.load')
  await load()
  scrollTo(0, 0)
})
function drawBanner() {
  const line = (text, ...acts) => h('div', { class: 'banner' }, h('span', {}, text), h('div', { class: 'acts' }, acts))
  if (S.sample_offer) return put('banner', line(t('sample.offer'),
    btn(t('sample.offer_keep'), once(async () => { await call('sample.keep'); await load() }), 'small quiet', { id: 'keep-sample' }), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })))
  put('banner', S.sample > 0 && line(t('sample.on'),
    btn(t('sample.clear'), clearSample, 'small quiet', { id: 'clear-sample' }), S.sample_try && btn(t('sample.try'), trySample, 'small', { id: 'try-text' })))
}
function drawFirst() {
  byId('app').classList.toggle('first', S.empty)
  put('below', S.empty && h('div', { class: 'start' },
    h('div', { class: 'acts' }, btn(t('write.try_sample'), loadSample, '', { id: 'try-sample' }), btn(t('write.try_text'), trySample, '', { id: 'try-text' })),
    h('p', { class: 'hint' }, t('write.scope'))))
}

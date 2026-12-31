// The box to paste into. Made once: a redraw in the middle of typing would break the input of Korean, Japanese and Chinese.
const LIMIT = 10000
const FILE_MAX = 1024 * 1024
const box = h('textarea', { id: 'text', rows: 3, spellcheck: 'false' })
const C = {}
let keepTimer
const sizeOf = (text) => [...text].length

/** What is being written stays when the person goes to another screen. */
function keepDraft(ms = 500) {
  clearTimeout(keepTimer)
  keepTimer = setTimeout(() => { keepTimer = null; if (!U.reading) call('draft.save', { text: box.value, preview: U.preview }).catch(console.error) }, ms)
}
/** Leaving the screen does not wait for the pause in the typing. */
const flushDraft = () => { if (keepTimer) keepDraft(0) }
function growBox() { box.style.height = 'auto'; box.style.height = `${Math.min(box.scrollHeight + 2, 440)}px` }
function setText(text) { box.value = text; U.boxError = ''; drawComposer() }

function makeComposer() {
  C.closed = h('button', { type: 'button', id: 'open-composer', onclick: openComposer })
  C.go = btn('', readText, 'accent', { id: 'read' })
  C.stop = btn('', stopReading, '', { id: 'stop' })
  C.file = btn('', () => C.input.click(), 'quiet', { id: 'file' })
  C.blank = btn('', () => newNote(), 'quiet', { id: 'blank' })
  C.close = btn('', () => { U.open = false; drawComposer(); C.closed.focus() }, 'quiet')
  C.input = h('input', { type: 'file', id: 'file-input', accept: '.txt,.md,text/plain,text/markdown', hidden: true, onchange: (e) => { const f = e.target.files[0]; if (f) fromFile(f); e.target.value = '' } })
  C.error = h('p', { class: 'bad', role: 'alert' })
  C.sent = h('p', { class: 'hint' })
  C.full = h('div', {}, box, C.error, h('div', { class: 'bar' }, C.file, C.blank, C.input, h('span', { class: 'gap' }), C.close, C.stop, C.go), C.sent)
  put('composer', C.closed, C.full)
}
function openComposer() { U.open = true; drawComposer(); box.focus() }
box.addEventListener('input', () => { U.boxError = ''; drawComposer(); keepDraft() })
box.addEventListener('keydown', (e) => {
  if (e.key !== 'Enter' || !(e.metaKey || e.ctrlKey) || e.isComposing) return
  e.preventDefault()
  readText()
})

function drawComposer() {
  const open = S?.empty || U.open || U.reading, n = sizeOf(box.value)
  byId('composer').hidden = !!U.preview
  byId('composer').classList.toggle('closed', !open)
  C.closed.hidden = open
  C.full.hidden = !open
  C.closed.replaceChildren(svg('plus'), h('span', {}, box.value.trim().split('\n')[0] || t('write.closed')))
  box.placeholder = t('write.placeholder')
  box.setAttribute('aria-label', t('write.label'))
  box.readOnly = !!U.reading
  C.go.replaceChildren(...(U.reading ? [spin(), t('write.reading')] : [t('write.read')]))
  C.go.disabled = !!U.reading || !box.value.trim() || n > LIMIT
  C.stop.textContent = t('write.stop')
  C.stop.hidden = !U.reading
  C.file.replaceChildren(svg('file', 15), t('write.file'))
  C.blank.replaceChildren(svg('note', 15), t('write.blank'))
  C.file.disabled = !!U.reading
  C.close.textContent = t('write.close')
  C.close.hidden = !!S?.empty || !!U.reading
  C.input.setAttribute('aria-label', t('write.file'))
  const error = n > LIMIT ? t('write.over', { n }) : U.boxError
  if (C.error.textContent !== error) C.error.textContent = error
  C.error.hidden = !error
  C.sent.textContent = t('write.sent')
  if (open) growBox()
}

async function readText() {
  if (U.reading || !box.value.trim() || sizeOf(box.value) > LIMIT) return
  clearTimeout(keepTimer)
  put('say')
  const mine = U.reading = {}
  U.boxError = ''
  U.preview = null
  drawComposer()
  drawPreview()
  drawFirst()
  let r
  try { r = await call('read', { text: box.value }) } catch (e) { r = { error: errorText(e) } }
  if (U.reading !== mine) return
  U.reading = null
  if (r.error) U.boxError = r.error
  else if (!r.stopped) usePreview(r.preview)
  drawWriting()
  if (U.preview) byId('preview').querySelector('h2')?.focus()
}
function stopReading() {
  U.reading = null
  U.open = true
  call('read.stop').then(() => keepDraft(0)).catch(console.error)
  drawWriting()
  say(t('write.stopped'))
  box.focus()
}
/** The box, or what was made of it: only one of them is there. */
function drawWriting() {
  drawFirst()
  drawComposer()
  drawPreview()
}

// ---------- files ----------
/** UTF-8 first, then the older encoding files in this language use. */
function decode(bytes) {
  for (const name of ['utf-8', { ko: 'euc-kr', ja: 'shift_jis', 'zh-Hans': 'gb18030' }[lang] ?? 'windows-1252']) {
    try {
      const text = new TextDecoder(name, { fatal: true }).decode(bytes)
      if (!text.includes('\0') && text.trim()) return text.replace(/\r\n?/g, '\n').trim()
    } catch { /* not this one */ }
  }
  return null
}
async function takeFile(name, read) {
  if (U.reading || U.preview) return
  U.open = true
  try {
    const text = /\.(txt|md|markdown)$/i.test(name ?? '') ? decode(await read()) : undefined
    if (text) setText([box.value.trimEnd(), text].filter(Boolean).join('\n'))
    else U.boxError = t(text === null ? 'write.bad_file' : 'write.file_kind')
  } catch (e) { U.boxError = errorText(e) }
  drawComposer()
  keepDraft()
  box.focus()
}
const fromFile = (f) => takeFile(f.name, async () => f.size > FILE_MAX ? new Uint8Array(1) : new Uint8Array(await f.arrayBuffer()))
const fromApp = (f) => takeFile(f.name ?? f.path, async () => new Uint8Array((await call('file.read', { path: f.path })).bytes))
addEventListener('dragover', (e) => { if (!U.drag) e.preventDefault() })
addEventListener('drop', (e) => { if (U.drag) return; e.preventDefault(); if (e.dataTransfer?.files[0]) fromFile(e.dataTransfer.files[0]) })

// ---------- the first screen ----------
function drawFirst() {
  const first = !!S?.empty && !U.preview
  byId('app').classList.toggle('first', first)
  put('hero', first && [h('h1', {}, t('first.title')), h('p', { class: 'lead' }, t('first.body'))])
  put('tries', first && [
    btn([svg('sparkles', 15), t('first.example')], useExample, '', { id: 'example', disabled: !!U.reading }),
    btn(t('first.sample'), () => once('sample', () => run(() => call('sample.load'))), '', { id: 'sample', disabled: !!U.reading }),
    h('p', { class: 'hint' }, t('first.sample_hint'))])
}
async function useExample() {
  if (box.value.trim() && box.value !== S.example && !await confirmAsk(t('first.replace_title'), t('first.replace_body'), t('first.replace'))) return
  setText(S.example)
  keepDraft()
  C.go.focus()
}

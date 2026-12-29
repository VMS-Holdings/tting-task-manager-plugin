// The box to write or paste in, the files, the first screen and the line about the sample.
const box = h('textarea', { id: 'text', rows: '3', spellcheck: 'false' })
let keepTimer
/** What is being written stays when the person goes to another screen. */
function keepDraft(ms = 500) {
  clearTimeout(keepTimer)
  keepTimer = setTimeout(() => { if (!U.reading) call('draft.save', { text: box.value, preview: U.preview }).catch(console.error) }, ms)
}
function setText(text) { box.value = text; grow(); drawComposer() }
/** Lower while there are rows to check below it. */
function grow() {
  box.style.height = 'auto'
  box.style.height = `${Math.min(box.scrollHeight + 2, U.preview ? 120 : 320)}px`
}
box.addEventListener('input', () => { grow(); U.boxError = null; drawComposer(); keepDraft() })

const writing = () => !S || S.empty || U.open || !!U.reading || !!U.preview

/** Made once: a redraw in the middle of typing would break the input of Korean, Japanese and Chinese. */
const C = {}
function makeComposer() {
  C.open = btn('', openBox, '', { id: 'open' })
  C.file = btn('', pickFile, 'quiet', { id: 'file' })
  C.hand = btn('', () => openItem(), 'quiet', { id: 'hand' })
  C.bulk = btn('', startBulk, 'quiet', { id: 'bulk' })
  C.rates = btn('', openRates, 'quiet', { id: 'rates' })
  C.close = btn('', closeBox, 'quiet', { id: 'fold' })
  C.stop = btn('', stopReading, '', { id: 'stop' })
  C.go = btn('', readText, 'accent', { id: 'read' })
  C.error = h('p', { class: 'bad', role: 'alert' })
  C.note = h('p', { class: 'hint' })
  put('composer', box, C.error, h('div', { class: 'bar' }, C.open, C.file, C.hand, C.bulk, C.rates, h('div', { class: 'go' }, C.close, C.stop, C.go)), C.note)
}
function drawComposer() {
  const on = writing(), first = !S || S.empty
  byId('composer').className = on ? 'on' : ''
  box.placeholder = t('write.placeholder')
  box.setAttribute('aria-label', t('write.label'))
  box.readOnly = !!U.reading
  C.open.replaceChildren(svg('plus', 15), t('write.open'))
  C.file.replaceChildren(svg('file', 15), t('write.file'))
  C.hand.textContent = t('write.by_hand')
  C.bulk.textContent = t('write.bulk')
  C.rates.textContent = t('write.rates')
  C.close.textContent = t('write.close')
  C.stop.textContent = t('write.stop')
  C.go.replaceChildren(...(U.reading ? [spin(), t('write.reading')] : [t('write.read')]))
  C.go.disabled = !!U.reading || !box.value.trim()
  C.file.disabled = C.hand.disabled = !!U.reading
  C.error.textContent = U.boxError ?? ''
  C.note.textContent = t('write.sent_to_model')
  box.hidden = C.go.hidden = C.note.hidden = !on
  C.error.hidden = !U.boxError
  C.open.hidden = on
  C.bulk.hidden = C.rates.hidden = first
  C.close.hidden = !on || first || !!U.reading || !!U.preview
  C.stop.hidden = !U.reading
}
function openBox() {
  U.open = true
  drawComposer()
  grow()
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
function tooMuch(text) {
  const lines = text.trim().split('\n').length, letters = [...text.trim()].length
  return lines > LINES ? t('error.too_many_lines', { n: lines }) : letters > LETTERS ? t('error.too_many_letters', { n: letters }) : null
}
async function readText() {
  if (U.reading || !box.value.trim()) return
  U.boxError = tooMuch(box.value)
  if (U.boxError) return drawComposer()
  clearTimeout(keepTimer)
  const mine = U.reading = {}
  U.preview = null
  drawComposer()
  drawCheck()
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
  drawCheck()
  grow()
  if (U.preview) reveal(byId('preview'))
  keepDraft()
}
function stopReading() {
  U.reading = null
  U.open = true
  call('read.stop').catch(console.error)
  drawComposer()
  drawCheck()
  box.focus()
}

// ---------- files ----------
const FILE_MAX = 2 * 1024 * 1024
/** UTF-8 first, then the older encoding the spreadsheets of this language use, then EUC-KR. */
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
async function takeFile(name, read) {
  if (U.reading || P) return
  U.boxError = null
  try {
    if (!/\.(txt|csv)$/i.test(name ?? '')) throw new Error('error.file_kind')
    const bytes = await read()
    if (bytes.length > FILE_MAX) throw new Error('error.file_size')
    const text = decode(bytes).replace(/\r\n?/g, '\n').trim()
    if (!text) throw new Error('error.file')
    U.open = true
    setText([box.value.trimEnd(), text].filter(Boolean).join('\n'))
    keepDraft()
    box.focus()
  } catch (e) {
    U.open = true
    U.boxError = errorText(e)
    drawComposer()
  }
}
const fromFile = (f) => takeFile(f.name, async () => {
  if (f.size > FILE_MAX) throw new Error('error.file_size')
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
addEventListener('drop', (e) => {
  const f = e.dataTransfer?.files[0]
  if (!f) return
  e.preventDefault()
  fromFile(f)
})

// ---------- the sample ----------
/** Puts the sample text in the box and stops there. */
async function trySample() {
  if (U.reading) return
  try {
    const { text } = await call('sample.text')
    if (box.value.trim() && box.value !== text && !await confirmAsk(t('first.replace_title'), t('first.replace_body'), t('first.replace'))) return
    U.open = true
    U.preview = null
    U.boxError = null
    drawCheck()
    setText(text)
    keepDraft()
    reveal(byId('composer'))
    box.focus({ preventScroll: true })
    box.setSelectionRange(0, 0)
    box.scrollTop = 0
  } catch (e) { sayError(e) }
}
const clearSample = once(async () => {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body', { n: S.sample.items }), t('sample.clear'), true)) return
  U.a = U.b = U.only = null
  await run(() => call('sample.clear'))
})
function drawBanner() {
  const { items, records, try: more, offer } = S.sample
  if (offer) return put('banner', h('div', { class: 'banner' }, h('span', {}, t('sample.offer')), h('div', { class: 'acts' },
    btn(t('sample.keep'), () => run(() => call('sample.keep')), 'small quiet', { id: 'offer-keep' }), btn(t('sample.clear'), clearSample, 'small', { id: 'offer-clear' }))))
  put('banner', items + records > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.banner')), h('div', { class: 'acts' },
    btn(t('sample.clear'), clearSample, 'small quiet', { id: 'clear-sample' }), more && btn(t('sample.try'), trySample, 'small', { id: 'sample-try' }))))
}

// ---------- the first screen ----------
const currencySelect = (id) => select(S.base, S.currencies.map((c) => [c, currencyName(c)]), async (v) => {
  U.preview = null
  await run(() => call('currency.set', { currency: v }))
  drawCheck()
  drawPanel()
}, { id, 'aria-label': t('currency.label') })
function drawFirst() {
  byId('app').classList.toggle('first', S.empty)
  put('below', S.empty && h('div', { class: 'start' },
    h('div', { class: 'ways' },
      h('div', { class: 'acts' }, btn(t('first.sample'), once(() => run(() => call('sample.load'))), '', { id: 'load-sample' }), btn(t('first.try'), trySample, '', { id: 'try' })),
      h('p', { class: 'hint' }, t('first.sample_hint'))),
    h('label', { class: 'currency' }, h('span', {}, t('currency.label')), currencySelect('currency'))))
}

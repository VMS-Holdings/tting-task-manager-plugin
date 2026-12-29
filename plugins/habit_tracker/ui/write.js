// The box to write in, on the first screen and above the tabs.
const MAX = 2000
const box = h('textarea', { id: 'text', rows: 2, oninput: () => { clearTimeout(keeping); keeping = setTimeout(keepText, 600); draw() }, onblur: () => keepText(),
  onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !composing(e)) { e.preventDefault(); read() } } })
KEPT.add(box)
let keeping, asked = 0, reading = false
/** What the server has, and the last reading of the state that may not know it yet. */
const kept = { text: '', turn: 0, last: Promise.resolve() }

function keepText() {
  clearTimeout(keeping)
  const text = box.value
  if (text === kept.text || letters(text) > MAX) return
  kept.text = text
  kept.turn = Infinity
  const mine = kept.last = kept.last.then(() => call('text.keep', { text })).catch(sayError).then(() => { if (kept.last === mine) kept.turn = turn })
}
function syncText(text, mine) {
  if (mine <= kept.turn || reading || box.value !== kept.text) return
  kept.text = text
  if (box.value !== text) box.value = text
}
function setText(text) { box.value = text; keepText() }

function composer(first) {
  const n = letters(box.value), long = n > MAX
  box.placeholder = t(first ? 'first.placeholder' : 'write.placeholder')
  box.setAttribute('aria-label', t(first ? 'first.title' : 'write.label'))
  box.readOnly = reading
  long ? box.setAttribute('aria-invalid', 'true') : box.removeAttribute('aria-invalid')
  return h('section', { id: 'composer', class: first ? 'tall' : '' }, box,
    h('div', { class: 'bar' },
      h('span', { class: 'hint' }, t('write.sent_to_ai')),
      n > MAX - 200 && h('span', { class: 'num ' + (long ? 'bad' : 'hint'), role: long ? 'alert' : null }, t('write.count', { n, max: MAX }), long && ` · ${t('error.too_long')}`),
      h('span', { class: 'gap' }),
      !first && !reading && btn([svg('plus', 14), t('write.make')], () => openEdit(), 'quiet', { id: 'make' }),
      reading && btn(t('write.stop'), stopReading, '', { id: 'read-stop' }),
      btn([reading && spin(), t(reading ? 'write.reading' : first ? 'first.make' : 'write.read')], single(read), 'accent', { id: 'read', disabled: reading || long || !box.value.trim() })))
}
async function read() {
  const text = box.value
  if (reading || !text.trim() || letters(text) > MAX) return
  keepText()
  const mine = ++asked
  reading = true
  draw()
  byId('read-stop').focus()
  try {
    const found = await call('read', { text })
    if (mine !== asked) return
    reading = false
    openFound(found, text)
  } catch (e) {
    if (mine !== asked) return
    reading = false
    sayError(e)
  }
  draw()
  if (document.activeElement === document.body) (byId('save-found') ?? box).focus({ preventScroll: true })
}
/** The answer that still comes is thrown away. */
function stopReading() {
  asked++
  reading = false
  draw()
  box.focus()
}

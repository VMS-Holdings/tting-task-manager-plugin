// The box to write in: adding at once, suggestions, handing over to the AI, and what the first screen puts around it.
const box = h('textarea', { id: 'text', rows: '2', spellcheck: 'false', 'aria-autocomplete': 'list', 'aria-controls': 'suggest' })
const C = {}
/** What the server was last known to hold. It tells a change made elsewhere from one made here. */
const D = { text: '', preview: 'null', mark: 0, edit: 0, saved: 0 }

/** One after another: a draft saved late would bring back what was just put on the list. */
let queue = Promise.resolve()
const inLine = (work) => (queue = queue.catch(() => {}).then(work))

// ---------- the draft ----------
let textTimer = null
function keepText(ms = 400) {
  D.mark++
  clearTimeout(textTimer)
  textTimer = setTimeout(saveText, ms)
}
function saveText() {
  clearTimeout(textTimer)
  textTimer = null
  return inLine(async () => {
    const text = box.value
    if (text === D.text) return
    await call('draft.save', { text })
    D.text = text
    D.mark++
  }).catch((e) => { if (!/too_long/.test(e.message)) sayError(e) })
}
const isSavedText = () => !textTimer && box.value === D.text
function setText(text) {
  box.value = text
  grow()
  drawComposer()
}
function grow() {
  box.style.height = 'auto'
  if (box.scrollHeight) box.style.height = `${Math.min(box.scrollHeight + 2, 300)}px`
}
/** Takes over the draft of the server, unless the person has changed theirs since. `mark`: D.mark when the server was asked. */
function takeDraft({ text, preview }, mark) {
  if (mark !== D.mark || U.sorting || U.putting) return
  if (text !== D.text && isSavedText()) {
    D.text = text
    setText(text)
  }
  if (D.edit === D.saved && JSON.stringify(preview ?? null) !== D.preview) usePreview(preview)
}

// ---------- the box ----------
/** Made once: drawing it again in the middle of a word would break the input of Korean, Japanese and Chinese. */
function makeComposer() {
  C.add = btn('', addText, '', { id: 'add' })
  C.sort = btn('', sortText, 'accent', { id: 'sort' })
  C.stop = btn('', stopSorting, '', { id: 'stop' })
  C.keys = h('span', { class: 'hint' })
  C.bad = h('p', { class: 'bad', role: 'alert' })
  C.note = h('p', { class: 'hint note' })
  C.list = h('ul', { id: 'suggest', role: 'listbox', hidden: true })
  C.start = h('div', { class: 'start' })
  put('composer', h('div', { class: 'box' }, box, C.bad, h('div', { class: 'bar' }, C.keys, h('span', { class: 'gap' }), C.stop, C.add, C.sort), C.list), C.note, C.start)
}
function drawComposer() {
  const busy = !!U.sorting, blank = !box.value.trim()
  box.placeholder = t('write.placeholder')
  box.setAttribute('aria-label', t('write.label'))
  C.list.setAttribute('aria-label', t('write.suggestions'))
  box.readOnly = busy
  C.keys.textContent = t('write.keys')
  C.add.textContent = t('write.add')
  C.add.disabled = busy || blank
  C.sort.replaceChildren(...(busy ? [spin(), t('write.sorting')] : [t('write.sort')]))
  C.sort.disabled = busy || blank
  C.stop.textContent = t('write.stop')
  C.stop.hidden = !busy
  C.bad.textContent = U.problem ?? ''
  C.bad.hidden = !U.problem
  C.note.textContent = t('write.sent_to_ai')
}
/** Nothing on the list and nothing bought: only the box, a word about it and two ways to begin. */
function drawFirst() {
  const first = isFirst()
  byId('app').classList.toggle('first', first)
  byId('board').hidden = first
  put('head', first && h('h1', {}, t('write.lead')))
  C.start.hidden = !first || !!U.preview || !!U.sorting
  C.start.replaceChildren(...(first ? [btn(t('first.try'), trySample, '', { id: 'try' }), btn(t('list.pick'), openPick, '', { id: 'pick-first' })] : []))
}
let trying = false
async function trySample() {
  if (trying) return
  trying = true
  try { await fillSample() } finally { trying = false }
}
async function fillSample() {
  if (box.value.trim() && !await confirmAsk(t('first.replace_title'), t('first.replace_body'), t('first.replace'))) return
  await run(async () => {
    clearTimeout(textTimer)
    textTimer = null
    const { memo } = await inLine(() => call('sample.load'))
    U.problem = null
    D.text = memo
    usePreview(null)
    setText(memo)
    U.focus = '#sort'
    say(t('first.tried'), { ms: 8000 })
  })
}

box.addEventListener('input', () => {
  U.problem = null
  grow()
  drawComposer()
  keepText()
  askSuggest()
})
box.addEventListener('blur', shutSuggest)
box.addEventListener('keydown', (e) => {
  if (e.isComposing || e.keyCode === 229) return
  const n = G.rows.length
  if (n && (e.key === 'ArrowDown' || (e.key === 'ArrowUp' && G.at >= 0))) {
    e.preventDefault()
    G.at = e.key === 'ArrowDown' ? (G.at + 2) % (n + 1) - 1 : G.at - 1
    return drawSuggest()
  }
  if (n && e.key === 'Escape') {
    e.stopPropagation()
    return shutSuggest()
  }
  if (e.key !== 'Enter' || e.shiftKey) return
  e.preventDefault()
  if (e.metaKey || e.ctrlKey) sortText()
  else if (G.at >= 0) takeSuggest(G.at)
  else addText()
})

// ---------- adding at once ----------
async function addText() {
  const text = box.value
  if (U.sorting || !text.trim()) return
  shutSuggest()
  clearBox()
  try {
    const r = await inLine(() => call('add', { text }))
    D.text = ''
    D.mark++
    await showPut(r)
  } catch (e) {
    setText([text, box.value].filter(Boolean).join('\n'))
    U.problem = errorText(e)
    drawComposer()
    keepText()
  }
}
/** Emptied before the answer, so that the next thing can be typed right away. */
function clearBox() {
  clearTimeout(textTimer)
  textTimer = null
  U.problem = null
  setText('')
  box.focus()
}

// ---------- suggestions ----------
const G = { rows: [], qty: '', at: -1, turn: 0 }
let suggestTimer
const oneThing = (text) => text.trim() && text.length <= 100 && !/[\n、，]|(?<!\d),|,(?!\d)/.test(text)
function askSuggest() {
  clearTimeout(suggestTimer)
  const mine = ++G.turn, text = box.value
  if (!oneThing(text)) return shutSuggest()
  if (G.at >= 0) { G.at = -1; drawSuggest() }
  suggestTimer = setTimeout(async () => {
    const r = await call('suggest', { text }).catch(() => null)
    if (mine !== G.turn || document.activeElement !== box) return
    Object.assign(G, { rows: r?.rows ?? [], qty: r?.qty ?? '', at: -1 })
    drawSuggest()
  }, 120)
}
function shutSuggest() {
  clearTimeout(suggestTimer)
  G.turn++
  G.rows = []
  G.at = -1
  drawSuggest()
}
function drawSuggest() {
  C.list.hidden = !G.rows.length
  C.list.replaceChildren(...G.rows.map((r, i) => h('li', { role: 'option', id: 'suggest-' + i, 'aria-selected': String(i === G.at), 'aria-label': [what({ name: r.name, qty: G.qty }), r.bought && t('write.bought_before'), aisleName(r.aisle)].filter(Boolean).join(', '), onmousedown: (e) => e.preventDefault(), onclick: () => takeSuggest(i) },
    h('span', { class: 'what' }, what({ name: r.name, qty: G.qty })), r.bought && h('span', { class: 'tag' }, t('write.bought_before')), h('span', { class: 'hint' }, aisleName(r.aisle)))))
  if (G.at < 0) return box.removeAttribute('aria-activedescendant')
  box.setAttribute('aria-activedescendant', 'suggest-' + G.at)
  byId('suggest-' + G.at).scrollIntoView({ block: 'nearest' })
}
async function takeSuggest(i) {
  const text = box.value, item = { name: G.rows[i].name, qty: G.qty }
  shutSuggest()
  clearBox()
  try {
    const r = await call('add.items', { items: [item] })
    keepText(0)
    await showPut(r)
  } catch (e) {
    if (!box.value) setText(text)
    sayError(e)
  }
}

// ---------- handing over to the AI ----------
const MAX_LINES = 100, MAX_LETTERS = 5000
function tooMuch(text) {
  const lines = text.split('\n').filter((l) => l.trim()).length, letters = [...text].length
  if (lines > MAX_LINES) return t('write.too_many_lines', { n: lines })
  if (letters > MAX_LETTERS) return t('write.too_many_letters', { n: letters })
}
const newReq = () => `${Date.now()}-${Math.random().toString(36).slice(2)}`
async function sortText() {
  const text = box.value
  if (U.sorting || U.putting || !text.trim()) return
  shutSuggest()
  U.problem = tooMuch(text)
  if (U.problem) return drawComposer()
  const mine = U.sorting = { req: newReq() }
  drawWriting()
  try {
    await saveText()
    if (U.sorting !== mine) return
    const r = await call('sort', { text, req: mine.req })
    if (U.sorting !== mine) return r.preview && !U.sorting && dropLate()
    U.sorting = null
    if (r.preview) usePreview(r.preview)
  } catch (e) {
    if (U.sorting !== mine) return
    U.sorting = null
    U.problem = errorText(e)
  }
  drawWriting()
  if (U.preview) byId('preview').scrollIntoView({ block: 'nearest', behavior: 'smooth' })
}
function drawWriting() {
  drawComposer()
  drawFirst()
  drawCheck()
}
function stopSorting() {
  if (!U.sorting) return
  const { req } = U.sorting
  U.sorting = null
  call('cancel', { req }).catch(console.error)
  if (D.edit !== D.saved) keepPreview()
  drawWriting()
  say(t('write.stopped'))
  box.focus()
}
/** The answer had been kept before the stop arrived: what is on the screen goes back in its place. */
function dropLate() {
  if (!U.preview) return inLine(() => call('preview.discard')).catch(console.error)
  D.edit++
  savePreview()
}

// The box to paste into, and what was found in it: rows to check before they are saved.
const box = h('textarea', { id: 'text', rows: '2', spellcheck: 'false' })
let keepTimer
const draftNow = () => ({ text: box.value, preview: U.preview && { ...U.preview, rows: U.preview.rows.map(({ bad, ...r }) => r) } })
/** What is being written stays when the person goes to another screen. */
function keepDraft(ms = 500) {
  clearTimeout(keepTimer)
  keepTimer = setTimeout(() => { if (!U.finding) call('draft.save', draftNow()).catch(console.error) }, ms)
}
function setText(text) { box.value = text; drawComposer(); grow() }
function grow() { box.style.height = 'auto'; box.style.height = `${Math.min(box.scrollHeight + 2, 260)}px` }
box.addEventListener('input', () => { grow(); U.boxError = null; drawComposer(); keepDraft() })

/** Made once: a redraw in the middle of typing would break the input of Korean, Japanese and Chinese. */
const C = {}
function makeComposer() {
  C.open = h('button', { class: 'openbox', type: 'button', id: 'open-box', 'aria-expanded': 'false', onclick: () => { openBox(); box.focus() } })
  C.go = btn('', findSubs, 'accent', { id: 'find' })
  C.stop = btn('', stopFinding, '', { id: 'stop' })
  C.file = btn('', pickFile, 'quiet', { id: 'file' })
  C.hand = btn('', () => openSub(), 'quiet', { id: 'hand' })
  C.rates = btn('', () => openRates(), 'quiet', { id: 'rates' })
  C.fold = btn('', () => { U.open = false; drawComposer(); C.open.focus() }, 'quiet')
  C.error = h('p', { class: 'bad', role: 'alert' })
  C.note = h('p', { class: 'hint' })
  put('composer', C.open, box, C.error, h('div', { class: 'acts' }, C.file, C.hand, C.rates, h('span', { class: 'gap' }), C.fold, C.stop, C.go), C.note)
}
function openBox() { U.open = true; drawComposer(); grow() }
function drawComposer() {
  const busy = !!U.finding, open = S?.empty || U.open || busy || !!U.preview
  byId('composer').classList.toggle('folded', !open)
  C.open.replaceChildren(t('write.open'))
  C.open.hidden = open
  box.placeholder = t('write.placeholder')
  box.setAttribute('aria-label', t('write.label'))
  box.readOnly = busy
  box.hidden = C.go.hidden = C.note.hidden = !open
  C.go.replaceChildren(...(busy ? [spin(), t('write.finding')] : [t('write.find')]))
  C.go.disabled = busy || !box.value.trim()
  C.stop.textContent = t('write.stop')
  C.stop.hidden = !busy
  C.fold.textContent = t('write.fold')
  C.fold.hidden = !open || S?.empty || busy || !!U.preview
  C.file.replaceChildren(svg('file', 15), t('write.file'))
  C.hand.replaceChildren(svg('plus', 15), t('write.hand'))
  C.rates.textContent = t('write.rates')
  C.rates.hidden = !!S?.empty
  C.file.disabled = C.hand.disabled = C.rates.disabled = busy
  C.error.textContent = U.boxError ?? ''
  C.error.hidden = !U.boxError
  C.note.textContent = t('write.sent_to_ai')
}

// ---------- the first screen ----------
function drawFirst() {
  const first = S.empty, busy = !!U.finding
  byId('app').classList.toggle('first', first)
  put('hero', h('h1', { class: first ? '' : 'unseen' }, t(first ? 'first.lead' : 'name')))
  put('start', first && [
    h('span', { class: 'or' }, t('first.or')),
    btn(t('first.try'), trySample, '', { id: 'sample-text', disabled: busy }),
    btn(t('first.look'), () => run(() => call('sample.load')), '', { id: 'sample-load', disabled: busy }),
    h('label', { class: 'currency' }, t('first.currency'), currencySelect(busy))])
}
const currencySelect = (disabled) => {
  const el = select(S.currency, currencyOpts(), async (v) => { if (!await changeCurrency(v)) byId('currency').value = S.currency }, { id: 'currency', disabled })
  return el
}
const sampleText = async () => (await call('sample.text')).text
async function trySample() {
  try {
    const text = await sampleText()
    if (box.value.trim() && box.value !== text && !await confirmAsk(t('first.replace_title'), t('first.replace_body'), t('first.replace'))) return
    U.preview = null
    U.boxError = null
    drawPreview()
    setText(text)
    keepDraft()
    C.go.focus()
  } catch (e) { sayError(e) }
}
/** Rates are for the old currency, so they go. The sample text follows the new one as long as nobody changed it. */
async function changeCurrency(currency, typedRates = false) {
  // The choice is made. A redraw must not put it back over what the assistant sets later.
  TYPED.field = null
  if ((typedRates || S.rates.some((r) => r.rate)) && !await confirmAsk(t('rates.clear_title'), t('rates.clear_body'), t('rates.clear'), true)) return false
  let done = false
  await run(async () => {
    const follow = box.value.trim() && box.value === await sampleText()
    await call('currency.set', { currency })
    done = true
    if (!follow) return
    U.preview = null
    drawPreview()
    setText(await sampleText())
    keepDraft()
  })
  if (U.preview) sumRows()
  return done
}

// ---------- finding ----------
const LINES = 300, LETTERS = 20000
function tooMuch(text) {
  const lines = text.split('\n').filter((x) => x.trim()).length, letters = [...text].length
  return lines > LINES ? t('write.too_many', { n: lines }) : letters > LETTERS ? t('write.too_long', { n: letters }) : null
}
async function findSubs() {
  if (U.finding || !box.value.trim()) return
  U.boxError = tooMuch(box.value)
  if (U.boxError) return drawComposer()
  clearTimeout(keepTimer)
  const mine = U.finding = {}
  U.preview = null
  drawFinding()
  C.stop.focus()
  try {
    const r = await call('find', { text: box.value })
    if (U.finding !== mine) return
    if (!r.stopped) usePreview(r.preview)
  } catch (e) {
    if (U.finding !== mine) return
    U.boxError = errorText(e)
  }
  U.finding = null
  drawFinding()
  const title = byId('found')
  title?.focus({ preventScroll: true })
  title?.scrollIntoView({ block: 'start' })
  if (!title) box.focus()
}
function drawFinding() { drawFirst(); drawComposer(); drawPreview() }
function stopFinding() {
  U.finding = null
  call('find.stop').catch(console.error)
  drawFinding()
  box.focus()
}
function usePreview(p) {
  U.preview = p
  U.sum = null
  U.rest = false
  if (!p) return
  p.none ??= !p.rows.length
  for (const r of p.rows) r.text ??= typed(r.amount, r.currency)
  sumRows()
}

// ---------- files ----------
const FILE_MAX = 2 * 1024 * 1024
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
async function takeFile(name, read) {
  if (U.finding || P || !S) return
  U.boxError = null
  try {
    if (!/\.(txt|csv)$/i.test(name ?? '')) throw new Error('error.file_kind')
    const text = decode(await read()).trim()
    if (!text) throw new Error('error.file')
    openBox()
    setText([box.value.trimEnd(), text].filter(Boolean).join('\n'))
    keepDraft()
    box.focus()
  } catch (e) {
    U.boxError = errorText(e)
    openBox()
  }
}
const fromFile = (f) => takeFile(f.name, async () => {
  if (f.size > FILE_MAX) throw new Error('error.file_big')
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
const itemOf = (r) => ({ name: r.name ?? '', note: r.note ?? '', category: r.category, amount: r.text, currency: r.currency, every: r.every, unit: r.unit, date: r.date || null, day: r.day, trial: r.trial, autorenew: r.autorenew, was_amount: r.was_amount, there: r.there })
const sumRows = later(() => call('sum', { items: U.preview ? chosen().map(itemOf) : [] }), (r) => { U.sum = r; drawSum() })
function drawSum() {
  const el = byId('found-sum')
  if (!el || !U.sum) return
  el.replaceChildren(t('check.month', { amount: money(U.sum.month) }), ...(U.sum.no_rate ? [' ', h('span', { class: 'sub' }, t('top.no_rate', { n: U.sum.no_rate }))] : []))
}
function drawPreview() {
  const p = U.preview
  byId('preview').hidden = !p && !U.finding
  if (U.finding) return put('preview', h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  if (!p) return put('preview')
  const some = p.rows.length > 0
  put('preview',
    h('header', {}, h('h2', { id: 'found', tabindex: '-1' }, p.none && !some ? t('check.none') : t('check.title', { n: p.rows.length })), some && h('span', { id: 'found-sum', 'aria-live': 'polite' })),
    p.by === 'rules' && h('div', { class: 'note' }, h('span', {}, t('check.by_rules')), btn(t('check.again'), findSubs, 'small', { id: 'again' })),
    some && h('div', { class: 'rows' },
      h('div', { class: 'row heads', 'aria-hidden': 'true' }, h('span'), ['name', 'category', 'amount', 'cycle', 'date'].map((k) => h('span', { class: k }, t('field.' + k))), h('span', { class: 'trial' }, t('list.trial')), h('span')),
      p.rows.map(rowOf)),
    leftOver(p),
    h('div', { class: 'acts end' }, btn(t('check.discard'), discard, 'quiet', { id: 'discard' }), some && btn('', saveRows, 'accent', { id: 'save' })))
  drawSum()
  drawSave()
}
function drawSave() {
  const b = byId('save')
  if (!b || !U.preview) return
  const n = chosen().length
  b.textContent = t('check.save', { n })
  b.disabled = !n || !!U.saving
}

let cellSeq = 0
/** The boxes of a row are made once; `paint` only changes the marks around them. */
function rowOf(r, n) {
  const cells = []
  let all = false
  const cell = (name, guess, ...boxes) => {
    const marks = h('div', { class: 'marks', id: `marks-${++cellSeq}` })
    for (const [, el] of boxes) el.setAttribute('aria-describedby', marks.id)
    cells.push({ name, guess, boxes, marks, key: '' })
    return h('div', { class: 'cell ' + name }, h('div', { class: 'boxes' }, boxes.map(([, el]) => el)), marks)
  }
  /** `known`: a person has said it, so it is no guess and no error any more. */
  const edit = (known, set) => (v) => {
    set(v)
    r.guess = (r.guess ?? []).filter((g) => g !== known)
    if (r.bad) delete r.bad[known]
    paint()
    sumRows()
    keepDraft()
  }
  const input = (props, label, value, change) => h('input', { type: 'text', autocomplete: 'off', 'aria-label': t(label), value, oninput: (e) => change(e.target.value), ...props })
  const pick = h('input', { type: 'checkbox', checked: r.on, onchange: (e) => { r.on = e.target.checked; paint(); drawSave(); sumRows(); keepDraft() } })
  const trial = h('input', { type: 'checkbox', checked: r.trial, 'aria-label': t('field.trial'), onchange: (e) => { r.trial = e.target.checked; if (r.bad) delete r.bad.date; paint(); sumRows(); keepDraft() } })
  const why = h('div', { class: 'why' })
  const el = h('div', { class: 'row', 'data-row': n, 'data-id': `row-${n}` }, pick,
    cell('name', null, ['name', input({ maxlength: '40', placeholder: t('field.name') }, 'field.name', r.name ?? '', edit('name', (v) => { r.name = v; r.there = null }))]),
    cell('category', 'category', ['category', select(r.category, S.categories.map((c) => [c, catName(c)]), edit('category', (v) => { r.category = v }), { 'aria-label': t('field.category') })]),
    cell('amount', null,
      ['amount', input({ inputmode: 'decimal', class: 'num' }, 'field.amount', r.text, edit('amount', (v) => { r.text = v; r.was_amount = null; r.check = false }))],
      ['currency', select(r.currency, S.currencies.map((c) => [c, c]), edit('currency', (v) => { r.currency = v; r.there = null; r.was_amount = null; r.check = false }), { 'aria-label': t('field.currency') })]),
    cell('cycle', 'every',
      ['every', input({ inputmode: 'numeric', maxlength: '2', class: 'num' }, 'field.every', String(r.every ?? ''), edit('every', (v) => { r.every = v }))],
      ['every', select(r.unit, UNITS.map((u) => [u, t('unit.' + u)]), edit('every', (v) => { r.unit = v }), { 'aria-label': t('field.unit') })]),
    cell('date', 'date', ['date', input({ type: 'date' }, r.autorenew ? 'field.date' : 'field.end_date', r.date ?? '', edit('date', (v) => { r.date = v || null }))]),
    h('label', { class: 'cell trial' }, trial, h('span', { 'aria-hidden': 'true' }, t('field.trial'))),
    icoBtn('x', t('check.leave_out'), () => leaveOut(r), { class: 'icon drop' }), why)

  function paint() {
    el.classList.toggle('off', !r.on)
    pick.setAttribute('aria-label', t('check.include', { name: r.name?.trim() || t('check.unnamed') }))
    for (const c of cells) {
      const guess = !!c.guess && !!r.guess?.includes(c.guess), check = c.name === 'amount' && r.check
      const bad = c.boxes.map(([f]) => r.bad?.[f]).find(Boolean)
      for (const [f, x] of c.boxes) {
        x.classList.toggle('guess', guess)
        x.toggleAttribute('aria-invalid', !!r.bad?.[f])
        if (r.bad?.[f]) x.setAttribute('aria-invalid', 'true')
      }
      const key = [guess, check, bad].join()
      if (key === c.key) continue
      c.key = key
      c.marks.replaceChildren(...[
        guess && h('span', { class: 'mark', title: t('check.guess_hint') }, t('check.guess')),
        check && h('span', { class: 'mark warn', title: t('check.check_hint') }, t('check.check')),
        bad && h('span', { class: 'bad', role: 'alert' }, t(bad))].filter(Boolean))
    }
    const notes = [
      r.was_amount != null && tag(t('check.price_up', { amount: money(r.was_amount, r.currency) })),
      r.stale && tag(t('check.stale'), 'warn'),
      r.there && tag(t(r.there.cancelled ? 'check.there_cancelled' : r.there.differs ? 'check.there_change' : 'check.there'), 'warn'),
      !r.autorenew && tag(t('list.ends'))].filter(Boolean)
    const lines = r.lines ?? []
    why.replaceChildren(...notes, ...(all ? lines : lines.slice(0, 1)).map((x) => h('q', {}, x)))
    if (lines.length > 1) why.append(link(all ? t('write.fold') : t('check.more_lines', { n: lines.length - 1 }), () => { all = !all; paint(); why.lastElementChild.focus() }, { 'aria-expanded': String(all) }))
  }
  paint()
  return el
}
function leaveOut(r) {
  const p = U.preview, at = p.rows.indexOf(r)
  p.rows.splice(at, 1)
  if (!p.rows.length && !p.missed.length && !p.rest.length) U.preview = null
  drawPreview()
  drawComposer()
  sumRows()
  keepDraft()
  const next = document.querySelectorAll('#preview .drop')
  ;(next[Math.min(at, next.length - 1)] ?? byId('found') ?? box).focus()
}

/** Lines that made no row: first the ones that do come round again. */
function leftOver(p) {
  const take = (list, x, lines) => link(t('check.take'), async () => {
    try {
      const { row } = await call('line.take', { lines })
      if (U.preview !== p || !list.includes(x)) return
      list.splice(list.indexOf(x), 1)
      p.rows.push({ ...row, on: true, text: typed(row.amount, row.currency) })
      drawPreview()
      sumRows()
      keepDraft()
      const el = document.querySelector(`#preview [data-row="${p.rows.length - 1}"]`)
      el?.scrollIntoView({ block: 'center' })
      el?.querySelector('.name input').focus({ preventScroll: true })
    } catch (e) { sayError(e) }
  })
  const line = (list, x, lines) => h('li', {}, h('span', { class: 'what' }, lines.map((l) => h('q', {}, l))), take(list, x, lines))
  return [
    p.missed.length > 0 && h('div', { class: 'left' }, h('h3', {}, t('check.missed')), h('ul', {}, p.missed.map((m) => line(p.missed, m, m.lines)))),
    p.rest.length > 0 && h('div', { class: 'left' },
      folder('rest', t('check.rest', { n: p.rest.length }), !!U.rest, () => { U.rest = !U.rest; drawPreview(); byId('rest').focus() }),
      U.rest && h('ul', {}, p.rest.map((x) => line(p.rest, x, [x]))))]
}

function closePreview() {
  U.preview = null
  U.boxError = null
  setText('')
  drawPreview()
}
function reopen(kept) {
  if (box.value.trim() || U.preview) return
  U.open = true
  usePreview(kept.preview)
  setText(kept.text)
  drawPreview()
  keepDraft(0)
}
function discard() {
  const kept = { text: box.value, preview: U.preview }
  closePreview()
  keepDraft(0)
  if (!C.open.hidden) C.open.focus()
  else box.focus()
  sayUndo(t('check.discarded'), () => reopen(kept))
}
async function saveRows() {
  const p = U.preview, rows = p && chosen()
  if (!rows?.length || U.saving) return
  U.saving = true
  drawSave()
  clearTimeout(keepTimer)
  try {
    const kept = { text: box.value, preview: p }
    const r = await call('subs.save', { items: rows.map(itemOf), close_draft: true, sample: !!p.sample })
    if (r.wrong?.length) return showWrong(rows, r.wrong)
    for (const x of p.rows) delete x.bad
    U.open = false
    closePreview()
    U.ask = true
    await showSaved(r.ids)
    byId('tab-list')?.focus({ preventScroll: true })
    byId('top').scrollIntoView({ block: 'nearest' })
    sayUndo(t('check.saved', { n: r.ids.length }), () => undoSave(r.batch, kept))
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
  first?.focus({ preventScroll: true })
  first?.scrollIntoView({ block: 'center' })
  say(t('check.fill'), { error: true })
}
async function undoSave(batch, kept) {
  await run(async () => {
    await call('subs.undo', { batch })
    U.ask = false
    if (kept) reopen(kept)
    say(t('check.undone'))
  })
}
/** Goes to the list and marks what is new for a moment. */
async function showSaved(ids) {
  Object.assign(U, { tab: 'list', q: '', cat: '', fresh: new Set(ids) })
  await load()
  setTimeout(() => { U.fresh = new Set() }, 3000)
}

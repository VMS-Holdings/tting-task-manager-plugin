// Putting moves in: a text or a list to read, a file, or by hand. What was read is checked in draft.js.
/** `reading`: ours, or 'away' when it began before this screen opened. `open`: the text box is shown above the rows. */
const W = { reading: null, base: null, error: null, none: null, waiting: null, open: false, hand: null, done: null }
const TEXT_MAX = 4000, FILE_MAX = 2 * 1024 * 1024
let keepTimer
/** Made once: a redraw would break typing in Korean, Japanese and Chinese. */
const memoBox = h('textarea', { id: 'text', rows: 9, spellcheck: 'false',
  oninput: () => { W.error = W.none = null; paint('panel'); keepInput() },
  onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); readNow() } } })
const keepNow = () => call('input.save', { text: memoBox.value, date: W.base ?? S.today }).catch(console.error)
function keepInput() { clearTimeout(keepTimer); keepTimer = setTimeout(keepNow, 600) }
function setMemo(text, date) {
  memoBox.value = text ?? ''
  W.base = text && date && date !== S.today ? date : null
}
const hasDraft = () => D ? D.rows.length > 0 || !!D.table?.need_map : !!S.draft?.left

function openWrite() {
  W.hand = null
  if (hasDraft()) W.done = null
  openPanel({ kind: 'write' })
  loadDraft()
}
const writeBody = () => {
  if (W.hand) return handBody()
  const rows = hasDraft(), folded = (rows || W.done) && !W.open && !W.reading && !W.waiting
  return [
    W.done && !rows && doneBox(),
    (rows || W.done) && h('div', { class: 'addmore' },
      folder('write-open', t('write.text'), !folded, () => { W.open = folded; paint('panel'); if (folded) whenDrawn(() => memoBox.focus()) }),
      btn([svg('plus', 14), t('write.hand')], () => openHand(), 'small quiet', { id: 'by-hand' })),
    !folded && inputBox(),
    rows && draftBody(),
  ]
}
const writeFoot = () => W.hand ? handFoot() : hasDraft() ? draftFoot() : []

function inputBox() {
  const busy = !!W.reading, text = memoBox.value
  memoBox.placeholder = t('write.placeholder')
  memoBox.setAttribute('aria-label', t('write.text'))
  memoBox.readOnly = busy
  // A pasted list is not read by the model, so the limit of letters is not for it.
  const listy = /^[^\n]*(\t|[,;][^\n]*[,;])/.test(text), long = !listy && text.length > TEXT_MAX
  return h('div', { class: 'input' + (busy ? ' busy' : '') },
    memoBox,
    h('div', { class: 'under' },
      h('label', { class: 'filter', for: 'base-date', title: t('write.base_help') }, h('span', {}, t('write.base')), h('input', { type: 'date', id: 'base-date', value: W.base ?? S.today, disabled: busy, onchange: (e) => { if (sane(e.target.value)) { W.base = e.target.value; keepInput() } } })),
      h('span', { class: 'gap' }),
      !listy && text.length > 0 && h('span', { class: 'num ' + (long ? 'bad' : 'hint') }, t('write.chars', { n: comma(text.length), max: comma(TEXT_MAX) }))),
    W.error && h('p', { class: 'bad', role: 'alert' }, W.error),
    W.none && h('p', { class: 'note', role: 'alert' }, [t('write.nothing'), W.none.dropped > 0 && t('draft.dropped', { n: W.none.dropped }), W.none.private && t('draft.private')].filter(Boolean).join(' ')),
    W.waiting && h('div', { class: 'note', role: 'alert' }, h('b', {}, t('write.waiting')), h('p', {}, t('write.waiting_body')), h('div', { class: 'acts' },
      btn(t('write.append'), () => readNow({ ...W.waiting, mode: 'append' }), 'small accent', { id: 'read-append' }), btn(t('write.replace'), () => readNow({ ...W.waiting, mode: 'replace' }), 'small', { id: 'read-replace' }))),
    h('div', { class: 'acts' },
      h('input', { type: 'file', id: 'file', class: 'unseen', accept: '.csv,.txt,.tsv,text/csv,text/plain', disabled: busy, onchange: (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) readFile(f) } }),
      h('label', { class: 'btn quiet' + (busy ? ' still' : ''), for: 'file' }, svg('file', 15), t('write.file')),
      !(hasDraft() || W.done) && btn([svg('plus', 15), t('write.hand')], () => openHand(), 'quiet', { id: 'by-hand', disabled: busy }),
      h('span', { class: 'gap' }),
      busy && btn(t('write.stop'), stopReading, '', { id: 'stop' }),
      btn(busy ? [spin(), t('write.reading')] : [svg('ai', 15), t(W.error ? 'write.again' : 'write.read')], () => readNow(), W.waiting ? '' : 'accent', { id: 'read', disabled: busy || !text.trim() })),
    h('p', { class: 'hint' }, t('write.sent_to_ai')))
}
async function readNow({ mode, file } = {}) {
  if (W.reading) return
  if (!file && !memoBox.value.trim()) { W.error = t('error.nothing'); return paint('panel') }
  clearTimeout(keepTimer)
  const mine = W.reading = {}
  Object.assign(W, { error: null, none: null, waiting: null })
  paint('panel')
  try {
    const r = await call('read', { text: file ? '' : memoBox.value, date: W.base ?? S.today, ...(mode && { mode }), ...(file && { file }) })
    if (W.reading !== mine) return
    W.reading = null
    if (r.waiting) W.waiting = { file }
    else if (r.none) W.none = r
    else if (!r.stopped) {
      useDraft(r)
      W.open = false
      W.done = null
      whenDrawn(() => { byId('draft-title')?.focus({ preventScroll: true }); if (byId('panel-body')) byId('panel-body').scrollTop = 0 })
    }
  } catch (e) {
    if (W.reading !== mine) return
    W.reading = null
    W.error = failText(e)
  }
  paint('panel')
}
function stopReading() {
  W.reading = null
  call('read.stop').catch(console.error)
  paint('panel')
  say(t('write.stopped'))
  whenDrawn(() => memoBox.focus())
}
async function readFile(f) {
  W.error = null
  try {
    if (f.size > FILE_MAX) throw new Error(`error.too_big:${(Math.ceil(f.size / 1e5) / 10).toFixed(1)}`)
    await readNow({ file: { name: f.name, data: await toBase64(f) } })
  } catch (e) { W.error = failText(e); paint('panel') }
}

/** Dropped on the window from outside: the app gives a path, not the file. */
async function readDropped({ path, name }) {
  if (!await mayLeave()) return
  openWrite()
  try { await readNow({ file: { name: name ?? path, data: (await call('file.read', { path })).data } }) }
  catch (e) { W.error = failText(e); paint('panel') }
}

// ---------- registered ----------
/** What was saved, and where to go from here. The chart is already on the day when it can be seen beside this. */
function doneBox() {
  const r = W.done, seen = !!U.panel && !covers() && U.tab === 'chart' && S.date === (r.first ?? S.today)
  const strip = !U.panel
  const close = icoBtn('x', t('common.close'), () => { W.done = null; paint('panel', 'view', 'top') }, { id: 'done-close' })
  return h('section', { id: 'done', class: strip ? 'strip' : '' },
    h('div', { class: 'donehead' }, svg('check', 18), h('h3', {}, t('draft.done')), !strip && [h('span', { class: 'gap' }), close]),
    h('p', { class: 'num' }, t('draft.done_counts', { today: r.today, planned: r.planned })),
    r.unnumbered > 0 && h('p', { class: 'num' }, t('draft.unnumbered', { n: r.unnumbered })),
    r.info > 0 && h('p', { class: 'num' }, t('draft.done_info', { n: r.info })),
    strip && h('span', { class: 'gap' }),
    h('div', { class: 'acts' },
      !strip && btn(t('draft.to_chart'), toChart, seen ? '' : 'accent', { id: 'done-chart' }),
      r.batch && r.today + r.planned > 0 && btn(t('draft.to_notice'), () => openNotice({ batch: r.batch }), seen || strip ? 'accent' : '', { id: 'done-notice' }),
      r.batch && btn(t('common.undo'), undoDone, 'quiet', { id: 'done-undo' })),
    strip && close)
}
async function toChart() {
  const day = W.done?.first
  if (covers()) U.panel = null
  U.tab = 'chart'
  U.org = U.orgForm = null
  await setDate(day)
}
async function undoDone() {
  await guard(async () => {
    const r = await call('cancel', { batch: W.done.batch })
    if (!r.ok) return say(r.problems.map(problemText).join(' '), { error: true, ms: 8000 })
    W.done = null
    U.date = null
    await load({ gone: false })
    say(t('draft.undone'))
  })
}

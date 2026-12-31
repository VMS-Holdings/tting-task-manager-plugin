// Putting the month's records in: the text or the file, the table to check before anything is saved, and the table to type in.
const TEXT_MAX = 4000, FILE_MAX = 2 * 1024 * 1024, ROWS_FIRST = 60
/** By month: `open` what the person chose, `text` what they typed. `late` is the last change of a row still on its way. */
const Inp = { open: {}, text: {}, bad: null, file: null, late: Promise.resolve(), editing: new Set(), shut: new Set(), rows: new Map(), keys: new Set(), same: false, columns: null, max: ROWS_FIRST, month: '', work: null, told: null }
const inputBox = h('textarea', { id: 'input-text', rows: 5, spellcheck: 'false' })
const inputFile = filePicker('input-file', (f) => openFile(f))

const reading = () => !!S.jobs.read?.busy
/** Open by itself while there is something in it, but never over the ledger. */
const inputOpen = () => {
  const l = S.ledger
  return !!l && !l.closed && (Inp.open[l.month] ?? (!covers.matches && !!(l.draft || l.sample_text || S.jobs.read)))
}
const inputText = () => Inp.text[S.ledger.month] ?? S.ledger.draft?.text ?? S.ledger.sample_text ?? ''

function makeInput() {
  return h('section', { id: 'input', 'aria-labelledby': 'input-title', tabindex: '-1' },
    h('header', {}, h('h2', { id: 'input-title' }), h('span', { id: 'input-x' })),
    h('div', { id: 'input-in' }, inputBox, inputFile, h('div', { id: 'input-acts' }), h('div', { id: 'input-state', role: 'status' }), h('div', { id: 'input-hint' }), h('div', { id: 'draft' }, h('div', { id: 'draft-head' }), h('ul', { id: 'draft-rows' }), h('div', { id: 'draft-more' }))),
    h('footer', { id: 'draft-foot' }, h('p', { id: 'draft-sum', class: 'num' }), btn('', clearDraft, 'quiet', { id: 'draft-clear' }), btn('', applyDraft, 'accent', { id: 'draft-apply' })))
}
function openInput() {
  if (!S.ledger || S.ledger.closed) return
  Inp.open[S.ledger.month] = true
  drawLedger()
  byId('input').scrollIntoView({ block: 'nearest' })
  inputBox.focus({ preventScroll: true })
}
function closeInput() {
  Inp.open[S.ledger.month] = false
  drawLedger()
  byId('open-input')?.focus({ preventScroll: true })
}

/** A first line in columns: such a text is read as a table and has another limit. */
function looksTable(text) {
  const [a, b] = text.split('\n').filter((x) => x.trim())
  return !!a && /\t|[,;]/.test(a) && [/\t/, /,/, /;/].some((by) => a.split(by).length > 1 && b?.split(by).length === a.split(by).length)
}
const overText = (text) => looksTable(text) ? 0 : Math.max(0, [...text.trim()].length - TEXT_MAX)

function drawInput() {
  const on = !!S.ledger && inputOpen(), cover = on && covers.matches
  byId('ledger-grid').classList.toggle('with-input', on)
  byId('input').classList.toggle('cover', cover)
  for (const id of ['top', 'ledger-bar', 'ledger-top', 'ledger-main', 'ledger-side']) byId(id).inert = cover
  if (!dialogs.length) document.body.classList.toggle('held', cover)
  mark()
  if (!show('input', on)) return
  const l = S.ledger, d = l.draft, busy = reading()
  if (Inp.month !== l.month) { askWork(l.month); Object.assign(Inp, { month: l.month, work: null, told: null, bad: null, file: null, same: false, columns: null, max: ROWS_FIRST }); for (const x of [Inp.editing, Inp.shut, Inp.rows]) x.clear() }
  if (inputBox.value !== inputText()) inputBox.value = inputText()
  inputBox.readOnly = busy
  inputBox.placeholder = t('input.placeholder')
  inputBox.setAttribute('aria-label', t('input.label'))
  inputFile.setAttribute('aria-label', t('input.file'))
  byId('input').classList.toggle('checking', !!d)
  byId('input-title').textContent = t('input.title')
  paint('input-x', 0, () => icoBtn('x', t('common.close'), closeInput, { id: 'input-close' }))
  drawReading()
  drawDraft()
}
function drawReading() {
  const { month, draft: d } = S.ledger, busy = reading(), text = inputText(), over = overText(text), failed = S.jobs.read?.error
  paint('input-acts', [month, busy, !!d, !text.trim(), over > 0, Inp.work?.people > 0], () => [
    Inp.work?.people > 0 && btn(t('hours.take'), takeWork, '', { id: 'input-work', disabled: busy }),
    btn([svg('file', 15), t('input.file')], () => inputFile.click(), '', { disabled: busy, title: t('input.file_hint'), 'data-key': 'pick-file' }),
    btn(t('input.hand'), openHand, '', { id: 'input-hand' }), h('span', { class: 'gap' }),
    busy ? btn(t('common.stop'), () => once('stop', () => change('read.stop', { month })), '', { id: 'input-stop' }) : btn(t('input.read'), readText, d ? '' : 'accent', { id: 'input-read', disabled: !text.trim() || over > 0 })])
  paint('input-state', [busy, failed, over, Inp.bad, !!Inp.file, !text.trim()], () => [
    busy && h('p', { class: 'state' }, spin(), t('input.busy')),
    !busy && failed && h('p', { class: 'state bad' }, h('span', {}, jobText(failed, t('input.failed'))), btn(t('input.again'), () => Inp.file ? startRead(Inp.file) : readText(), 'small', { id: 'input-again', disabled: !Inp.file && (!text.trim() || over > 0) })),
    over > 0 && h('p', { class: 'bad' }, t('input.over', { max: TEXT_MAX, n: over })),
    Inp.bad && h('p', { class: 'bad', role: 'alert' }, Inp.bad)])
  paint('input-hint', !!Inp.work?.old, () => [h('p', { class: 'hint' }, sentences(t('input.to_ai'), t('input.by_code'))), Inp.work?.old && h('p', { class: 'hint', id: 'input-old' }, t('hours.old'))])
}
inputBox.addEventListener('input', () => { Inp.text[S.ledger.month] = inputBox.value; Inp.bad = Inp.file = null; drawReading() })
inputBox.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); readText() } })

function notRead(month, e) {
  if (S.ledger?.month !== month) return sayError(e)
  Inp.bad = failText(e)
  drawReading()
}
/** Reading again replaces the rows that wait, so they are asked about. */
const mayReplace = async () => !S.ledger.draft?.rows.length || confirmAsk(t('input.replace_title'), t('input.replace_body'), t('input.replace_ok'), true)
const startRead = (what) => once('read', async () => {
  const { month } = S.ledger
  if (reading() || !await mayReplace()) return
  Inp.bad = null
  for (const x of [Inp.editing, Inp.shut]) x.clear()
  Object.assign(Inp, { same: false, columns: null, max: ROWS_FIRST })
  try { await change('read', { month, ...what }) } catch (e) { notRead(month, e) }
})
function readText() {
  const text = inputText()
  if (!text.trim() || overText(text)) return
  Inp.text[S.ledger.month] = text
  Inp.file = null
  return startRead({ text })
}
/** Whether the attendance plugin has the month. In the background: the screen does not wait for it. */
async function askWork(month) {
  let work = null
  try { work = await call('hours.read', { month }) } catch (e) { console.error(e) }
  if (Inp.month !== month) return
  Inp.work = work
  if (S.ledger?.month === month && inputOpen()) drawReading()
}
const takeWork = () => once('read', async () => {
  const { month } = S.ledger, el = byId('input-work')
  if (reading() || !await mayReplace()) return
  el?.replaceChildren(spin(), t('hours.take'))
  Object.assign(Inp, { bad: null, file: null, same: false, columns: null, max: ROWS_FIRST })
  for (const x of [Inp.editing, Inp.shut]) x.clear()
  Inp.text[month] = ''
  try {
    const work = await call('hours.read', { month })
    if (Inp.month === month) Inp.work = work
    await change('hours.take', { month })
  } catch (e) { notRead(month, e) } finally { el?.replaceChildren(t('hours.take')) }
})
const TOLD = ['leave', 'other_leave', 'absent', 'nights', 'leave_worked', 'missing']
function drawWork({ until, read_on, people }) {
  const open = Inp.told ?? people.length <= 5
  const line = (p) => h('li', {}, h('b', {}, p.name), ' ', [t('hours.worked', { time: `${Math.floor(p.worked / 60)}:${two(p.worked % 60)}` }), ...TOLD.filter((k) => p[k] > 0).map((k) => t('hours.' + k, { n: p[k] }))].join(' · '))
  return [h('p', { class: 'hint' }, sentences(t('hours.by'), until && t('hours.until', { date: dayText(until) }))), read_on && h('p', { class: 'note' }, t('hr.read_on', { date: dayText(read_on) })),
    people.length > 0 && [h('button', { type: 'button', class: 'btn quiet small', 'data-key': 'told', 'aria-expanded': String(open), onclick: () => { Inp.told = !open; drawDraft() } }, h('span', { class: 'turn' + (open ? ' on' : '') }, svg('right', 14)), t('hours.told', { n: people.length })),
      open && h('div', { class: 'told' }, h('p', { class: 'hint' }, t('hours.told_hint')), h('ul', {}, people.map(line)))]]
}
async function openFile(f) {
  if (!S.ledger) return
  Inp.bad = f.size > FILE_MAX ? t('input.file_big', { n: comma(Math.ceil((f.size - FILE_MAX) / 1024)) }) : null
  if (Inp.bad) return drawReading()
  const { month } = S.ledger
  let file
  try { file = await readFile(f) } catch (e) { return sayError(e) }
  if (S.ledger?.month !== month) return
  const { sample_text, draft } = S.ledger
  // A text that was read already, or the sample, would look like what the file says.
  if ([sample_text, draft?.text].includes(inputText())) Inp.text[month] = ''
  Inp.file = file
  await startRead(file)
  if (S.ledger) drawReading()
}
const dropsHere = () => S && U.tab === 'ledger' && !dialogs.length
addEventListener('dragover', (e) => { if (dropsHere() && e.dataTransfer?.types.includes('Files')) { e.preventDefault(); byId('input')?.classList.add('dropping') } })
addEventListener('dragleave', (e) => { if (!e.relatedTarget) byId('input')?.classList.remove('dropping') })
addEventListener('drop', (e) => {
  if (!dropsHere() || !e.dataTransfer?.files.length) return
  e.preventDefault()
  byId('input')?.classList.remove('dropping')
  if (!S.ledger || S.ledger.closed) return
  openInput()
  openFile(e.dataTransfer.files[0])
})

// ---------- the table to check ----------
const entered = () => S.ledger.items.filter((i) => ['hours', 'days', 'once'].includes(i.kind))
function drawDraft() {
  const l = S.ledger, d = l.draft
  show('draft', !!d)
  show('draft-foot', !!d)
  if (!d) return Inp.rows.clear()
  const same = d.rows.filter((r) => r.state === 'same' && !Inp.editing.has(r.id)), seen = d.rows.filter((r) => Inp.same || !same.includes(r)), shown = seen.slice(0, Inp.max)
  const columns = d.columns && (Inp.columns ?? !d.rows.length)
  paint('draft-head', [d.by, d.dropped, d.nothing, d.unread, d.columns, d.choices, columns, d.rows.length, d.notes, Inp.told], () => [
    d.rows.length > 0 && h('h3', {}, t('input.check')),
    d.by === 'table' && h('p', { class: 'hint' }, t('input.by_table')),
    d.by === 'attendance' && drawWork(d.notes),
    !d.rows.length && h('p', {}, t(d.by === 'attendance' ? 'hours.nothing' : d.by === 'table' ? 'input.no_rows' : 'input.nothing')),
    d.dropped > 0 && h('p', { class: 'hint' }, t('input.dropped', { n: d.dropped })),
    d.unread?.length > 0 && h('p', { class: 'hint' }, t('input.unread', { names: d.unread.join(', ') })),
    d.columns && [h('button', { type: 'button', class: 'btn quiet small', 'data-key': 'columns', 'aria-expanded': String(columns), onclick: () => { Inp.columns = !columns; drawDraft() } }, h('span', { class: 'turn' + (columns ? ' on' : '') }, svg('right', 14)), t('input.columns')), columns && drawColumns(d)]])

  const list = byId('draft-rows'), at = list.contains(document.activeElement) ? handle(document.activeElement) : null
  for (const id of Inp.rows.keys()) if (!d.rows.some((r) => r.id === id)) Inp.rows.delete(id)
  shown.forEach((r, i) => {
    const open = r.state === 'fix' ? !Inp.shut.has(r.id) : Inp.editing.has(r.id)
    const key = JSON.stringify([lang, d.key, r, open]), had = Inp.rows.get(r.id), row = had?.key === key ? had : { key, el: draftRow(l, r, open) }
    if (row !== had) { had?.el.replaceWith(row.el); Inp.rows.set(r.id, row) }
    if (list.children[i] !== row.el) list.insertBefore(row.el, list.children[i] ?? null)
  })
  while (list.children.length > shown.length) list.lastChild.remove()
  if (at && !list.contains(document.activeElement)) (list.querySelector(at) ?? byId('input')).focus({ preventScroll: true })

  paint('draft-more', [seen.length - shown.length, same.length, Inp.same], () => [
    seen.length > shown.length && btn(t('ledger.rest', { n: seen.length - shown.length }), () => { Inp.max += 300; drawDraft() }, 'quiet small', { 'data-key': 'rows-more' }),
    same.length > 0 && btn([h('span', { class: 'turn' + (Inp.same ? ' on' : '') }, svg('right', 14)), t('input.same', { n: same.length })], () => { Inp.same = !Inp.same; drawDraft() }, 'quiet small', { 'data-key': 'rows-same', 'aria-expanded': String(Inp.same) })])
  // These buttons are never made again: a field that is left by pressing one of them saves first, and the press has to arrive.
  const n = d.rows.filter((r) => r.on).length
  byId('draft-sum').replaceChildren(...(n ? [t('total.net'), ' ', ...fromTo(l.totals.net, d.to)] : []))
  byId('draft-clear').textContent = t('input.clear')
  byId('draft-apply').textContent = t('input.apply', { n })
  byId('draft-apply').disabled = !n || reading()
  show('draft-apply', d.rows.length > 0)
}
function drawColumns(d) {
  const nameOf = (use) => use === '' ? t('input.unused') : use === 'name' ? t('common.name') : itemOf(Number(use))?.name ?? use
  return h('div', { class: 'columns' }, d.columns.map((c) => h('label', {}, h('span', {}, c.head || t('input.column', { n: c.n + 1 }), c.sample && h('small', {}, c.sample)),
    select(c.as, (d.choices ?? []).map((x) => [x, nameOf(x)]), (v) => {
      Inp.columns = true
      sendColumn(S.ledger, c.n, v)
    }, { 'data-key': 'col-' + c.n }))))
}
/** Changes of the table go one after another, and applying waits for the last. */
function sendLate(job) {
  Inp.late = Inp.late.then(job).catch((e) => { sayError(e); Inp.rows.clear(); if (S.ledger) drawDraft() })
  return Inp.late
}
/** `key`: the table it was pressed in. */
const sendRow = ({ month, draft: { key } }, args) => sendLate(() => change('draft.row', { month, key, ...args }))
/** The change of a column before this one had the table read again under a new key. `keys`: the ones the table has had. */
function sendColumn({ month, draft }, n, use) {
  if (!Inp.keys.has(draft.key)) Inp.keys = new Set([draft.key])
  const { keys } = Inp
  return sendLate(async () => {
    const now = S.ledger?.month === month && keys.has(S.ledger.draft?.key) ? S.ledger.draft : draft
    const as = Object.fromEntries(now.columns.map((x) => [x.n, x.n === n ? use : x.as]))
    keys.add((await change('draft.columns', { month, key: now.key, as })).key)
  })
}
/** Same names are told apart by the department and the number. */
function peopleOptions(first = []) {
  const all = [...S.ledger.lines], names = new Map()
  for (const x of all) names.set(x.name, (names.get(x.name) ?? 0) + 1)
  all.sort((a, b) => first.includes(b.staff) - first.includes(a.staff))
  return all.map((x) => [x.staff, names.get(x.name) > 1 ? `${x.name} (${[x.dept, x.number].filter(Boolean).join(', ')})` : x.name])
}
function draftRow(l, r, open) {
  const x = r.staff && lineOf(r.staff), i = r.item && itemOf(r.item), set = (patch) => sendRow(l, { id: r.id, ...patch }), fix = r.state === 'fix'
  const toggle = () => { const bag = fix ? Inp.shut : Inp.editing; bag.has(r.id) ? bag.delete(r.id) : bag.add(r.id); drawDraft(); if (!open) byId('draft-rows').querySelector(`[data-key="${CSS.escape(r.id + '-staff')}"]`)?.focus() }
  const next = r.value == null ? null : r.how === 'add' ? Math.round(((r.was ?? 0) + r.value) * 100) / 100 : r.value
  return h('li', { class: r.state + (r.on || fix ? '' : ' off'), 'data-id': `${l.draft.key}-${r.id}` },
    h('input', { type: 'checkbox', checked: r.on, disabled: fix, 'data-key': r.id + '-on', 'aria-label': t('input.include', { name: x?.name ?? r.said ?? '', item: i?.name ?? '' }), onchange: (e) => set({ on: e.target.checked }) }),
    h('div', { class: 'what' },
      h('p', {}, h('b', {}, x?.name ?? (r.said || t('input.no_name'))), ' ', i?.name ?? h('span', { class: 'bad' }, t('input.no_item')), ' ', tag(t('input.state_' + r.state), { new: 'new', change: 'warn', fix: 'stop' }[r.state])),
      next != null && i && h('p', { class: 'num' }, r.state !== 'same' && [amountOf(i.kind, r.was ?? 0), ' → '], h('b', {}, amountOf(i.kind, next)), r.gain ? h('span', { class: 'gain' }, `${t(i.side === 'pay' ? 'input.pay' : 'input.deduct')} ${signedWon(r.gain)}`) : null),
      fix && r.fix && h('p', { class: 'bad' }, r.fix),
      r.state === 'change' && h('div', { class: 'how', role: 'group', 'aria-label': t('input.how') }, ['set', 'add'].map((k) => h('button', { type: 'button', 'aria-pressed': String(r.how === k), 'data-key': `${r.id}-${k}`, onclick: () => r.how !== k && set({ how: k }) }, t('input.how_' + k)))),
      r.quotes?.length > 0 && h('p', { class: 'quote' }, r.quotes.map((q) => h('q', {}, q))),
      open && draftFields(r, i, set)),
    icoBtn('pencil', `${t('input.edit')}: ${x?.name ?? r.said ?? ''} ${i?.name ?? ''}`, toggle, { 'data-key': r.id + '-edit', 'aria-expanded': String(open) }))
}
function draftFields(r, i, set) {
  const fix = r.state === 'fix', away = r.staff && !lineOf(r.staff), full = fix && r.staff && r.item && r.value != null
  // With nothing empty, the server asks about the person first, then about the value.
  const ask = !full ? null : away || r.candidates?.length ? 'staff' : 'value'
  const mark = (name, empty) => ({ 'data-key': `${r.id}-${name}`, ...(fix && (empty || ask === name) && { 'aria-invalid': 'true' }) })
  const value = h('input', { type: 'text', inputmode: 'decimal', autocomplete: 'off', class: 'num', value: r.value == null ? '' : i?.kind === 'once' ? comma(r.value) : decimal(r.value), ...mark('value', r.value == null) })
  value.addEventListener('change', () => {
    const n = i?.kind === 'once' ? readMoney(value.value) : readHours(value.value)
    if (Number.isNaN(n)) { value.setAttribute('aria-invalid', 'true'); return say(t('bad.number_only'), { error: true, ms: 6000 }) }
    set({ value: n })
  })
  value.addEventListener('keydown', onEnter(() => value.blur()))
  const pick = (name, now, options, label) => field(label, select(now ?? '', [...(now == null ? [['', t('input.pick')]] : []), ...options], (v) => v && set({ [name]: Number(v) }), mark(name, now == null)))
  const all = [[away ? null : r.staff, pick('staff', away ? null : r.staff, peopleOptions(r.candidates), t('input.who'))], [r.item, pick('item', r.item, entered().map((x) => [x.id, x.name]), t('input.item'))], [r.value, field(t('input.unit_' + (i?.kind ?? 'any')), value)]]
  // What is missing comes first.
  return h('div', { class: 'fields' }, all.sort(([a], [b]) => (a != null) - (b != null)).map(([, el]) => el),
    ask && !away && btn(t('input.right'), () => set({ [ask]: r[ask] }), 'small', { 'data-key': r.id + '-right' }))
}
async function clearDraft() {
  const { month, draft: d } = S.ledger, text = inputText()
  if (!d || d.rows.length && !await confirmAsk(t('input.clear_title'), t('input.clear_body'), t('input.clear'), true)) return
  Inp.text[month] = text
  await once('clear', () => change('draft.clear', { month, key: d.key }))
}
const applyDraft = () => once('apply', async () => {
  const { month, draft: { key } } = S.ledger
  await Inp.late
  await change('draft.apply', { month, key })
  Lg.hid = ''
  if (S.ledger?.month !== month) return
  if (!S.ledger.draft) delete Inp.text[month]
  if (!S.ledger.draft || covers.matches) Inp.open[month] = false
  drawLedger()
  byId('applied').scrollIntoView({ block: 'nearest' })
})
const undoDraft = () => once('undo', async () => {
  const { month } = S.ledger, { n, kept } = await change('undo', { month })
  say(kept ? t('input.undone_kept', { n, kept }) : t('input.undone', { n }), { ms: 6000 })
})

// ---------- the table to type in ----------
function openHand() {
  const { month } = S.ledger, boxes = new Map(), busy = new Set()
  let q = '', late = Promise.resolve(), waits = 0, shape = '', names = new Map()
  const now = (x, i) => { const v = x.cells[i.id]?.value; return v == null ? '' : i.kind === 'once' ? comma(v) : decimal(v) }
  const sums = h('p', { class: 'num hand-sums' }), bad = h('p', { class: 'bad', role: 'alert' }), rows = h('tbody')
  function save(x, i, el) {
    const value = i.kind === 'once' ? readMoney(el.value) : readHours(el.value), wrong = (text) => { el.setAttribute('aria-invalid', 'true'); bad.textContent = `${x.name} · ${i.name}: ${text}` }
    if (Number.isNaN(value)) return wrong(t('bad.number_only'))
    waits++
    changing++
    busy.add(el)
    late = late.then(() => call('record.set', { month, staff: x.staff, item: i.id, value })).then(() => { el.removeAttribute('aria-invalid'); if (!rows.querySelector('[aria-invalid="true"]')) bad.textContent = '' }, (e) => wrong(failText(e)))
      .then(() => { changing--; busy.delete(el); return --waits ? null : load() })
  }
  /** The same box each time, so what is typed in it stays when a row or an item comes or goes. */
  const cell = (x, i) => {
    const key = `hand-${x.staff}-${i.id}`
    if (!boxes.has(key)) {
      const el = h('input', { type: 'text', inputmode: 'decimal', autocomplete: 'off', class: 'num', value: now(x, i), 'aria-label': `${x.name} ${i.name}`, 'data-key': key })
      el.defaultValue = el.value
      el.addEventListener('change', () => save(x, i, el))
      el.addEventListener('focus', () => { if (!TYPED.drawing) el.select() })
      boxes.set(key, { el, staff: x.staff, i })
    }
    return h('td', { class: 'num' }, boxes.get(key).el)
  }
  const found = (r) => { r.hidden = !r.dataset.name.includes(q) }
  function fill() {
    const items = entered()
    rows.replaceChildren(...S.ledger.lines.map((x) => h('tr', { 'data-id': x.staff, 'data-name': x.name.replace(/\s/g, '').toLowerCase() }, h('th', { scope: 'row' }, h('b', {}, x.name), h('small', {}, x.dept)), x.no_terms ? h('td', { colspan: items.length, class: 'hint' }, t('ledger.no_terms')) : items.map((i) => cell(x, i)))))
    for (const r of rows.children) found(r)
  }
  rows.addEventListener('keydown', (e) => {
    const el = e.target, td = el.closest('td')
    if (e.isComposing || !td) return
    const whole = el.selectionStart === 0 && el.selectionEnd === el.value.length
    const beside = (way) => { let r = td.parentElement; do r = r[way]; while (r && (r.hidden || !r.querySelector('input'))); return r?.children[td.cellIndex].querySelector('input') }
    const next = e.key === 'ArrowDown' || e.key === 'Enter' ? beside('nextElementSibling') : e.key === 'ArrowUp' ? beside('previousElementSibling')
      : e.key === 'ArrowLeft' && (whole || el.selectionEnd === 0) ? td.previousElementSibling?.querySelector('input') : e.key === 'ArrowRight' && (whole || el.selectionStart === el.value.length) ? td.nextElementSibling?.querySelector('input') : null
    if (!next && !['ArrowDown', 'ArrowUp', 'Enter'].includes(e.key)) return
    e.preventDefault()
    next ? next.focus() : e.key === 'Enter' && el.blur()
  })
  const find = h('input', { type: 'search', autocomplete: 'off', placeholder: t('ledger.find'), 'aria-label': t('ledger.find'), oninput: (e) => { q = e.target.value.replace(/\s/g, '').toLowerCase(); for (const r of rows.children) found(r) } })
  const d = openDialog({ id: 'hand', title: () => t('input.hand_title', { month: monthText(month) }), month, wide: true,
    // Leaving the field saves it, so only what could not be saved is asked about.
    guard: () => { document.activeElement?.blur(); return !!rows.querySelector('[aria-invalid="true"]') },
    make: (close) => (fill(), {
      body: [h('div', { class: 'hand-top' }, S.ledger.lines.length > 8 && find, h('p', { class: 'hint' }, t('input.hand_hint'))), bad,
        h('div', { class: 'scroll' }, h('table', { class: 'table' }, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('common.name')), entered().map((i) => h('th', { scope: 'col', class: 'num' }, i.name, h('small', {}, t('input.unit_' + i.kind)))))), rows))],
      foot: [sums, btn(t('common.close'), () => close(), 'accent', { id: 'hand-done' })] }) })
  d.fresh = () => {
    const l = S.ledger, was = shape, had = names
    if (l.closed) return overFor(d, 'gone.closed', { month: monthText(month) })
    names = new Map(l.lines.map((x) => [x.staff, x.name]))
    const out = [...had].filter(([id]) => !names.has(id)).map(([, name]) => name)
    if (out.length) sayGone('gone.person', { name: out.join(', ') })
    shape = JSON.stringify([entered(), l.lines.map((x) => [x.staff, x.name, x.dept, x.no_terms])])
    if (was && was !== shape) d.draw()
    sums.replaceChildren(...['pay', 'deduct', 'net'].map((k) => h('span', {}, t('total.' + k), ' ', h('b', {}, won(l.totals[k])))))
    for (const { el, staff, i } of boxes.values()) {
      const x = lineOf(staff)
      if (!x || busy.has(el) || el === document.activeElement && el.value !== el.defaultValue || el.getAttribute('aria-invalid')) continue
      const v = now(x, i)
      if (el.value !== v) el.value = v
      el.defaultValue = v
    }
  }
  d.fresh()
  rows.querySelector('input')?.focus()
}
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !dialogs.length && !e.isComposing && byId('input')?.classList.contains('cover') && !byId('input').hidden) { e.preventDefault(); closeInput() } })

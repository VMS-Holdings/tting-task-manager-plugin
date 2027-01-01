// Taking in card uses: a file, a pasted table, or one by hand. What was read stays here when the window is closed.
const IMPORT = { win: null, way: 'file', text: '', facts: null, bad: {}, busy: false, source: null, table: null, on: null, skip: new Set(), pairs: true, refunds: true }
const IMPORT_FIELDS = ['datetime', 'day', 'time', 'shop', 'amount', 'refund', 'supply', 'vat', 'currency', 'issuer', 'number', 'approval', 'status', 'kind', 'abroad', 'biz_number', 'tax_type', 'trade']
const TABLE_FILES = '.xlsx,.csv,.tsv,.txt'
const ROW_HEIGHT = 34

function openImport() {
  IMPORT.facts ??= newFacts()
  const under = DROP.on
  DROP.on = (items) => { if (IMPORT.way === 'file' && !IMPORT.table) readTable({ path: items[0].path }) }
  IMPORT.win = dialog('import', { title: t('import.title'), width: 900, body: importBody, foot: importFoot, onclose: () => { DROP.on = under; IMPORT.win = null } })
  IMPORT.win.box.classList.add('steady')
  fillRows()
}
/** Draws the window again. The rows come after: which ones are seen is known once the box has its size. */
function drawImport() {
  if (!IMPORT.win) return
  IMPORT.win.draw()
  fillRows()
}

function importBody() {
  if (IMPORT.table) return tableView(IMPORT.table)
  if (IMPORT.busy) return h('div', { class: 'reading', role: 'status' }, spin(), t('import.reading'))
  const ways = h('div', { class: 'seg', role: 'group', 'aria-label': t('import.title') }, ['file', 'paste', 'hand'].map((way) => h('button', { type: 'button', id: 'import-' + way, 'aria-pressed': IMPORT.way === way, onclick: () => { IMPORT.way = way; drawImport() } }, t('import.by_' + way))))
  return [ways, { file: fileWay, paste: pasteWay, hand: () => factsForm(IMPORT.facts, IMPORT.bad) }[IMPORT.way]()]
}
const fileWay = () => dropOn(h('div', { class: 'slot drop-table' }, icon('tray', 28), h('p', {}, t('import.drop')), btn(t('import.pick'), () => pickFiles(TABLE_FILES, readFile, false), '', { id: 'import-pick' }), h('p', { class: 'hint' }, t('import.limit'))), readFile)
const pasteWay = () => [h('label', { class: 'field paste' }, h('span', {}, t('import.paste')), h('textarea', { id: 'import-text', class: 'num', wrap: 'off', spellcheck: 'false', value: IMPORT.text, oninput: (e) => { IMPORT.text = e.target.value } })), h('p', { class: 'hint' }, t('import.limit'))]

function importFoot() {
  const { table, busy, way } = IMPORT
  if (table) {
    const n = IMPORT.on.size
    return [btn(t('import.again'), () => { Object.assign(IMPORT, { table: null, source: null }); drawImport() }, '', { id: 'import-again', disabled: busy, style: 'min-height:36px' }), h('span', { class: 'grow' }),
      table.missing.length > 0 && h('span', { class: 'bad', id: 'import-missing', role: 'status' }, t('import.missing', { field: table.missing.map(importFieldName).join(', ') })),
      btn(t('import.save', { n }), addTable, 'main', { id: 'import-save', disabled: busy || !n || table.missing.length > 0 })]
  }
  if (busy || way === 'file') return []
  return [h('span', { class: 'grow' }), way === 'paste' ? btn(t('import.read'), readText, 'main', { id: 'import-read' }) : btn(t('import.add_one'), addOne, 'main', { id: 'import-save' })]
}

// ---------- reading ----------
async function readFile(files) {
  const file = files[0]
  if (!file) return
  if (/\.xls$/i.test(file.name)) return say(t('error.old_xls'), { ms: 8000 })
  if (file.size > 10 * 1024 * 1024) return say(t('bad.table_big'), { ms: 8000 })
  if (!await tellOnce()) return
  setBusy(true)
  try {
    const items = await handOver([file])
    await readTable(items?.[0]?.path ? { path: items[0].path } : { name: file.name, data: await base64(file) })
  } catch (e) { setBusy(false); sayError(e) }
}
function readText() {
  if (!IMPORT.text.trim()) { byId('import-text').focus(); return say(t('error.no_table')) }
  readTable({ text: IMPORT.text })
}
const setBusy = (busy) => { IMPORT.busy = busy; drawImport() }
/** `source`: {text}, {path} or {name, data}. It is kept, since another sheet of the same file is read from it. */
async function readTable(source, more = {}) {
  if (!await tellOnce()) return
  setBusy(true)
  let table = null
  try { table = await call('import.read', { ...source, ...more }) } catch (e) { sayError(e) }
  IMPORT.busy = false
  if (table) { Object.assign(IMPORT, { source, skip: new Set(), pairs: true, refunds: true }); putTable(table) }
  drawImport()
}
function putTable(table) {
  IMPORT.table = table
  IMPORT.on = new Set(table.rows.filter((r) => r.on).map((r) => r.n))
}
async function mapColumn(i, value) {
  const { table, skip } = IMPORT
  value === '-' ? skip.add(i) : skip.delete(i)
  const field = value === '-' || !value ? null : value
  // One column for each field: the one that had it before gives it up.
  const fields = table.columns.map((c, n) => n === i ? field : c.field === field ? null : c.field)
  setBusy(true)
  try { putTable(await call('import.map', { token: table.token, sheet: table.sheet, fields })) } catch (e) { sayImportError(e) }
  setBusy(false)
}
/** The server keeps a table for half an hour. After that it is read again from the start. */
function sayImportError(e) {
  if (String(e.message).includes('error.import_gone')) IMPORT.table = null
  sayError(e)
}

// ---------- the table before it is saved ----------
const importFieldName = (key) => t('field.' + (key === 'datetime' ? 'used' : key))
/** A row without a day, a shop or an amount can not become a card use. */
const canTake = (r) => !!(r.card.day && r.card.shop && r.card.amount)
const BAD_MARKS = ['bad_day', 'bad_time', 'bad_amount', 'bad_currency', 'bad_shop', 'bad_sum']

function tableView(table) {
  const { counts, columns, rows } = table, able = rows.filter(canTake), all = able.length > 0 && able.every((r) => IMPORT.on.has(r.n))
  const head = h('input', { type: 'checkbox', checked: all, disabled: !able.length, 'aria-label': t('import.check_all'), onchange: () => { IMPORT.on = new Set(all ? [] : able.map((r) => r.n)); drawImport() } })
  head.indeterminate = !all && IMPORT.on.size > 0
  const tick = (key, text) => table[key] > 0 && h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'import-' + key, checked: IMPORT[key], onchange: (e) => { IMPORT[key] = e.target.checked } }), t(text, { n: table[key] }))
  const options = [['', t('import.pick_field')], ...IMPORT_FIELDS.map((f) => [f, importFieldName(f)]), ['-', t('import.skip')]]
  return [
    h('div', { class: 'import-top' }, h('b', { class: 'num', role: 'status', id: 'import-counts' }, t('import.counts', counts)), IMPORT.busy && spin(),
      table.sheets.length > 1 && h('label', { class: 'tick' }, t('import.sheet'), select(table.sheet, table.sheets.map((s) => [s, s]), (sheet) => readTable(IMPORT.source, { sheet }), { id: 'import-sheet', disabled: IMPORT.busy })),
      tick('pairs', 'import.pairs'), tick('refunds', 'import.refunds')),
    table.by === 'rules' && h('p', { class: 'hint', id: 'import-by-rules' }, t('import.by_rules')),
    h('div', { class: 'grid-box', id: 'import-rows', onscroll: fillRows }, h('table', { class: 'grid', style: `width:${34 + 150 + columns.length * 132}px` },
      h('colgroup', {}, h('col', { style: 'width:34px' }), h('col', { style: 'width:150px' }), columns.map(() => h('col', { style: 'width:132px' }))),
      h('thead', {}, h('tr', {}, h('th', {}, h('label', { class: 'pick' }, head)), h('th', { scope: 'col' }, t('field.state')), columns.map((c, i) => h('th', { scope: 'col' }, h('span', { class: 'cut', title: c.head }, c.head || t('import.column', { n: i + 1 })),
        select(c.field ?? (IMPORT.skip.has(i) ? '-' : ''), options, (v) => mapColumn(i, v), { id: 'column-' + i, disabled: IMPORT.busy, class: c.field ? null : 'open', 'aria-label': `${t('import.column', { n: i + 1 })} ${c.head}` }))))),
      h('tbody', { id: 'import-body' }, spaceRow(rows.length, columns.length)))),
  ]
}
/** Stands for `n` rows that are not drawn, so that the box can be scrolled to where it was. */
const spaceRow = (n, columns) => h('tr', { 'aria-hidden': 'true' }, h('td', { colspan: columns + 2, style: `height:${n * ROW_HEIGHT}px;padding:0;border:0` }))
/** Only the rows that are seen are in the page: there can be 5,000. */
function fillRows() {
  const box = byId('import-rows'), body = byId('import-body')
  if (!box || !IMPORT.table) return
  const { rows, columns } = IMPORT.table, from = Math.max(0, Math.floor(box.scrollTop / ROW_HEIGHT) - 6), to = Math.min(rows.length, from + Math.ceil(box.clientHeight / ROW_HEIGHT) + 14)
  if (body.dataset.seen === `${from}-${to}`) return
  body.dataset.seen = `${from}-${to}`
  const focused = body.contains(document.activeElement) && document.activeElement.closest('tr').dataset.id
  const space = (n) => spaceRow(n, columns.length)
  body.replaceChildren(...[from > 0 && space(from), ...rows.slice(from, to).map((r, i) => importRow(r, from + i)), to < rows.length && space(rows.length - to)].filter(Boolean))
  if (focused) body.querySelector(`[data-id="${focused}"] input`)?.focus({ preventScroll: true })
}
function importRow(r, i) {
  const bad = r.marks.some((m) => BAD_MARKS.includes(m)), able = canTake(r), marks = r.marks.map((m) => t('import.' + m)).join(' · ')
  return h('tr', { 'data-id': r.n, class: bad ? 'is-check' : r.marks.length ? 'is-done' : null },
    h('td', {}, h('label', { class: 'pick' }, h('input', { type: 'checkbox', checked: IMPORT.on.has(r.n), disabled: !able, title: able ? null : marks, 'aria-label': t('import.row', { n: i + 1 }), onchange: (e) => { e.target.checked ? IMPORT.on.add(r.n) : IMPORT.on.delete(r.n); drawImport() } }))),
    h('td', { class: 'mark-cell', title: marks || null }, marks && h('span', { class: `state ${bad ? 'is-check' : 'is-done'}` }, icon(bad ? 'check' : 'copy', 13), h('span', { class: 'cut' }, marks))),
    r.cells.map((c, n) => h('td', { class: ['amount', 'refund', 'supply', 'vat'].includes(IMPORT.table.columns[n]?.field) ? 'r num' : 'num', title: c }, c)))
}

// ---------- saving ----------
async function addTable() {
  const { table, on, pairs, refunds } = IMPORT, days = table.rows.filter((r) => on.has(r.n)).map((r) => r.card.day).sort()
  let failed = null
  const out = await run(async () => {
    showDay(days[0])
    try { return await call('import.add', { token: table.token, rows: [...on], pairs, refunds }) } catch (e) { failed = e }
  })
  if (failed) { sayImportError(failed); return drawImport() }
  if (out) added(out)
}
async function addOne() {
  const { values, bad } = readFacts(IMPORT.facts)
  IMPORT.bad = bad
  if (Object.keys(bad).length) return showWrongFact()
  const out = await run(async () => {
    showDay(values.day)
    try { return await call('card.add', values) } catch (e) {
      const key = badKey(e)
      if (!BAD_FACT[key]) throw e
      IMPORT.bad = { [BAD_FACT[key]]: 'bad.' + key }
    }
  })
  if (Object.keys(IMPORT.bad).length) return showWrongFact()
  if (out) added({ n: 1, ...out })
}
function showWrongFact() {
  drawImport()
  IMPORT.win?.box.querySelector('[aria-invalid="true"]')?.focus()
}
function added(out) {
  IMPORT.win?.close(true)
  Object.assign(IMPORT, { table: null, source: null, text: '', facts: null, bad: {}, on: null })
  say(t('import.saved', { n: out.n }), { act: undoAct(out.undo) })
}

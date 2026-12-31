// Bringing data in: a file or a pasted table, its columns, and the rows before they are saved.
const FILE_KINDS = ['members', 'share_entries', 'bank_txs', 'vouchers', 'approvals', 'card_payments', 'allocations', 'projects', 'services']
const FILE_LIMIT = 10 * 1024 * 1024
/** Columns a kind cannot do without. In an inner list one of them is enough. */
const FILE_NEEDS = {
  members: ['no', 'name'], share_entries: [['member_no', 'member_name'], 'amount'], bank_txs: ['date', ['in', 'out', 'amount']], vouchers: ['date', 'amount'], approvals: ['no'],
  card_payments: ['code', 'date', 'amount'], allocations: ['code', 'project', 'amount'], projects: ['name'], services: ['user_no', 'date', 'project'],
}
/** The open window. A new object for every file, so an answer that comes late finds that it is not wanted any more. */
let IN = null
const kindName = (kind) => t(kind === 'card_payments' ? 'table.card_only' : `table.${kind}`)

function openImport() {
  if (IN) return
  IN = { step: 'org', win: null, history: null, pasted: '', org: { name: '', owner: '' } }
  IN.win = openDialog({
    title: t('import.title'), id: 'importing', onclose: () => { IN = null },
    dirty: () => !!IN && (IN.step === 'rows' ? IN.touched.size > 0 || Object.keys(IN.fixes).length > 0 || IN.over.size > 0 : !!IN.pasted.trim()),
  })
  const { box } = IN.win
  box.addEventListener('dragover', (e) => { e.preventDefault(); box.querySelector('.drop')?.classList.add('over') })
  box.addEventListener('dragleave', (e) => { if (!box.contains(e.relatedTarget)) box.querySelector('.drop')?.classList.remove('over') })
  box.addEventListener('drop', (e) => { e.preventDefault(); box.querySelector('.drop')?.classList.remove('over'); if (IN.step === 'file') takeFile(e.dataTransfer.files[0]) })
  if (S.org > 0) toFile()
  else {
    drawImport()
    IN.win.body.querySelector('input, .chips .btn')?.focus()
  }
}
/** What the app hands over when files are dropped on the plugin: `[{ name, b64 }]` or `[{ name, path }]`. */
function importFiles(items) {
  if (!S || !items?.length) return
  openImport()
  if (IN.step === 'file') readTable({ name: items[0].name, ...(items[0].path ? { path: items[0].path } : { data: items[0].b64 }) })
}
function toFile() {
  Object.assign(IN, { step: 'file', busy: false, error: null, file: null })
  drawImport()
  byId('choose-file').focus()
  readBatches()
}
async function readBatches() {
  const mine = IN
  try {
    const { rows } = await call('batches')
    if (IN !== mine) return
    IN.history = rows
    if (IN.step === 'file') drawAround(drawImport)
  } catch (e) { console.error(e) }
}

function drawImport() {
  const { win, step } = IN
  const [body, foot] = { org: orgStep, file: fileStep, rows: rowsStep }[step]()
  const only = (list) => list.flat(Infinity).filter((c) => c != null && c !== false)
  win.body.replaceChildren(...only([IN.error && h('p', { class: 'note bad', role: 'alert' }, IN.error), IN.done && h('p', { class: 'note', role: 'status' }, IN.done), body]))
  win.foot.replaceChildren(...only([foot]))
}
function importFailed(e) {
  if (!IN) return sayError(e)
  Object.assign(IN, { busy: false, error: errorText(e) })
  drawImport()
  IN.win.body.scrollTo(0, 0)
}

// ---------- whose data it is ----------
function orgStep() {
  if (S.orgs.length) return [[h('h3', {}, t('org.first')), h('div', { class: 'chips' }, S.orgs.map((o) => btn(o.name, async () => { await setScope({ org: o.id }); if (IN) toFile() })))], null]
  const { org } = IN
  const save = async () => {
    if (!org.name.trim()) return importFailed(new Error('error.need_name'))
    let failed = null
    await run(async () => {
      try {
        const { ids } = await call('save', { table: 'orgs', rows: [{ values: { name: org.name.trim(), owner: org.owner.trim() } }] })
        U.org = ids[0]
      } catch (e) { failed = e }
    })
    if (failed) importFailed(failed)
    else if (IN) toFile()
  }
  const enter = (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); save() } }
  return [[h('h3', { class: 'ask' }, t('org.first')),
    field(t('org.name'), h('input', { value: org.name, placeholder: t('org.name_hint'), maxlength: 60, 'aria-required': true, oninput: (e) => { org.name = e.target.value }, onkeydown: enter })),
    field(t('org.owner'), h('input', { value: org.owner, maxlength: 60, oninput: (e) => { org.owner = e.target.value }, onkeydown: enter }))],
  btn(t('import.next'), save, 'go', { id: 'import-next' })]
}

// ---------- the file or the pasted table ----------
function fileStep() {
  if (IN.busy) return [h('p', { class: 'reading', role: 'status' }, spin(), t('import.reading')), btn(t('edit.cancel'), toFile)]
  const picker = h('input', { type: 'file', id: 'file', class: 'unseen', tabindex: -1, accept: '.xlsx,.xls,.csv,.tsv,.txt', 'aria-label': t('import.choose'), onchange: (e) => takeFile(e.target.files[0]) })
  const next = btn(t('import.next'), () => readTable({ text: IN.pasted }), 'go', { id: 'import-next', disabled: !IN.pasted.trim() })
  return [[
    h('div', { class: 'drop' }, h('span', { class: 'strong' }, t('import.drop')), btn(t('import.choose'), () => picker.click(), '', { id: 'choose-file' }), h('span', { class: 'hint' }, t('import.types')), picker),
    h('div', { class: 'pasting' }, field(t('import.paste'), h('textarea', { id: 'paste', rows: 4, placeholder: t('import.paste_hint'), spellcheck: 'false', value: IN.pasted, oninput: (e) => { IN.pasted = e.target.value; next.disabled = !IN.pasted.trim() } }))),
    IN.history?.length > 0 && h('section', { class: 'batches' }, h('h3', {}, t('import.history')), h('ul', {}, IN.history.map(batchLine))),
  ], [h('span', { class: 'hint gap' }, t('import.kept'), S.ai && [h('br'), t('ai.sent')]), next]]
}
function takeFile(file) {
  if (!file) return
  if (file.size > FILE_LIMIT) return importFailed(new Error('error.file_big'))
  const mine = IN
  const reader = new FileReader()
  reader.onload = () => { if (IN === mine) readTable({ name: file.name, data: reader.result.slice(reader.result.indexOf(',') + 1) }) }
  reader.onerror = () => { if (IN === mine) importFailed(reader.error) }
  reader.readAsDataURL(file)
}
async function readTable(source) {
  const file = { name: source.name ?? t('import.pasted'), touched: new Set(), fixes: {}, over: new Set(), reading: true, map: null, check: null, checking: false, ask: 0, look: 0 }
  Object.assign(IN, { busy: true, error: null, done: null, file })
  drawImport()
  try {
    const { token, sheets, sheet } = await call('import.read', source)
    if (IN?.file !== file) return
    Object.assign(IN, file, { token, sheets, sheet, step: 'rows', busy: false, chosen: {}, day_first: null })
    await mapTable()
    IN?.win.body.querySelector('select')?.focus()
  } catch (e) { if (IN?.file === file) { IN.step = 'file'; importFailed(e) } }
}
function batchLine(b) {
  return h('li', {}, h('div', { class: 'cut' }, h('span', { class: 'strong' }, b.file), h('div', { class: 'hint' }, t('import.batch', { kind: kindName(b.kind), n: b.rows, at: when(b.at) }))),
    b.undone ? h('span', { class: 'pill' }, t('import.undone'))
      : b.blocked ? h('span', { class: 'hint' }, t('import.blocked', { month: monthName(b.blocked) }))
        : btn(t('import.undo'), async () => {
          if (b.touched > 0 && !await confirmAsk(t('ask.batch_title'), t('ask.batch_body', { n: b.touched }), t('ask.batch_yes'), true)) return
          let failed = null
          await run(async () => { try { await call('import.undo', { batch: b.id }) } catch (e) { failed = e } })
          if (!IN) return failed && sayError(failed)
          if (failed) return importFailed(failed)
          Object.assign(IN, { error: null, done: t('said.undone') })
          await readBatches()
        }, '', { 'aria-label': `${b.file} ${t('import.undo')}` }))
}

// ---------- what each column is ----------
/** Draws with the rules at once. The model's answer comes later and changes only what the person has not touched. */
async function mapTable() {
  const mine = ++IN.ask
  const ask = { token: IN.token, sheet: IN.sheet, ...IN.chosen }
  IN.touched = new Set()
  IN.fixes = {}
  IN.over = new Set()
  IN.byModel = null
  IN.asking = S.ai
  const first = await call('import.map', { ...ask, ai: false })
  if (!IN || mine !== IN.ask) return
  takeMap(first)
  if (!S.ai) return
  let answer = null
  try { answer = await call('import.map', { ...ask, ai: true }) } catch (e) { console.error(e) }
  if (!IN || mine !== IN.ask) return
  IN.asking = false
  IN.byModel = !!answer && (answer.by === 'ai' || answer.columns.some((c) => c.by === 'ai'))
  if (IN.byModel) takeMap(answer)
  else drawAround(drawImport)
}
function takeMap(map) {
  const mine = IN.map
  const same = mine && map.kind === mine.kind && map.header === mine.header
  // Another kind has other columns, so what the person chose for the first one says nothing here.
  if (mine && !same && IN.touched.size) return drawAround(drawImport)
  IN.map = { ...map, columns: map.columns.map((c) => (same && IN.touched.has(c.at) ? mine.columns.find((x) => x.at === c.at) : { ...c })) }
  for (const at of IN.touched) onlyOnce(at)
  if (map.day_first === 'ask') IN.day_first ??= false
  checkTable()
}
/** One field is in one column: choosing it takes it away from the other. */
function onlyOnce(at) {
  const { columns } = IN.map
  const { field: name } = columns.find((c) => c.at === at)
  if (name && name !== 'skip') for (const c of columns) if (c.at !== at && c.field === name) Object.assign(c, { field: 'skip', by: 'me' })
}
const chosenColumns = () => Object.fromEntries(IN.map.columns.filter((c) => c.field && c.field !== 'skip').map((c) => [c.at, c.field]))
function missingColumns() {
  const have = new Set(Object.values(chosenColumns()))
  return FILE_NEEDS[IN.map.kind].filter((n) => ![n].flat().some((x) => have.has(x))).map((n) => fieldLabel(IN.map.kind, [n].flat()[0]))
}
const checkArgs = () => ({
  token: IN.token, kind: IN.map.kind, sheet: IN.sheet, header: IN.map.header, columns: chosenColumns(), fixes: IN.fixes, over: [...IN.over],
  ...(IN.map.day_first === 'ask' && { day_first: IN.day_first }),
})
async function checkTable() {
  const mine = ++IN.look
  IN.error = null
  if (missingColumns().length) { IN.check = null; IN.checking = false; return drawAround(drawImport) }
  IN.checking = true
  drawAround(drawImport)
  try {
    const check = await call('import.check', checkArgs())
    if (!IN || mine !== IN.look) return
    Object.assign(IN, { check, checking: false })
    // A line may be another one after a change.
    const changed = new Set(check.rows.filter((r) => r.state === 'changed').map((r) => r.line))
    for (const line of IN.over) if (!changed.has(line) && check.rows.length < 200) IN.over.delete(line)
    drawAround(drawImport)
  } catch (e) { if (IN && mine === IN.look) { IN.checking = false; importFailed(e) } }
}
const remap = (change) => { Object.assign(IN, change); mapTable().catch(importFailed) }

function rowsStep() {
  const { map, sheets, check } = IN
  if (!map) return [h('p', { class: 'reading', role: 'status' }, spin(), t('import.reading')), null]
  const missing = missingColumns()
  const n = check ? check.new + IN.over.size : 0
  const select = (label, options, now, onpick, id) => field(label, h('select', { id, onchange: (e) => onpick(e.target.value) }, options.map(([v, text]) => h('option', { value: v, selected: String(v) === String(now) }, text))))
  const count = Math.max(1, Math.min(20, sheets[IN.sheet]?.rows ?? 1), map.header + 1)
  const sum = check && [
    t('import.sum', { new: check.new, same: check.same, unread: check.unread }), check.changed > 0 && t('import.sum_changed', { n: check.changed }), check.closed > 0 && t('import.sum_closed', { n: check.closed }),
  ].filter(Boolean).join(', ')
  return [[
    h('div', { class: 'choices' },
      select(t('import.kind'), FILE_KINDS.map((k) => [k, kindName(k)]), map.kind, (kind) => remap({ chosen: { ...IN.chosen, header: map.header, kind } }), 'import-kind'),
      sheets.length > 1 && select(t('import.sheet'), sheets.map((s, i) => [i, s.name]), IN.sheet, (sheet) => remap({ sheet: Number(sheet), chosen: {} }), 'import-sheet'),
      select(t('import.header'), Array.from({ length: count }, (_, i) => [i, t('import.header_at', { n: i + 1 })]), map.header, (header) => remap({ chosen: { ...IN.chosen, header: Number(header) } }), 'import-header'),
      map.day_first === 'ask' && select(t('import.day_first'), [['', t('import.month')], ['1', t('import.day')]], IN.day_first ? '1' : '', (v) => { IN.day_first = !!v; checkTable() }, 'import-day')),
    h('div', { class: 'told' }, h('span', { class: 'strong' }, t('import.columns')),
      h('span', { class: 'hint', role: 'status' }, !S.ai ? t('ai.off') : IN.asking ? [spin(), t('ai.reading_columns')] : IN.byModel ? null : t('ai.rules'))),
    previewTable(),
    h('p', { class: 'summed', role: 'status' }, missing.length ? h('span', { class: 'amber strong' }, t('import.need', { fields: missing.join(', ') }))
      : IN.checking || !check ? [spin()] : [h('span', { class: 'strong' }, sum), h('span', { class: 'hint' }, check.months.map((m) => t('import.month_rows', { month: monthName(m.month), n: m.n })).join(', '))]),
  ], [
    h('span', { class: 'hint gap' }, t('import.kept')),
    btn(t('import.back'), async () => { if (IN.touched.size + IN.over.size + Object.keys(IN.fixes).length && !await confirmAsk(t('ask.leave_title'), t('ask.leave_body'), t('ask.leave_yes'), true)) return; IN.map = null; toFile() }),
    btn(check && !n ? t('import.nothing_new') : t('import.save', { n }), saveTable, 'go', { id: 'import-save', disabled: !n || IN.checking || IN.busy || missing.length > 0 }),
  ]]
}
function previewTable() {
  const { map, check } = IN
  const right = (name) => ['in', 'out', 'amount', 'balance', 'opening', 'plan', 'cancelled', 'minutes'].includes(name)
  const head = h('tr', {}, check && h('th', { scope: 'col' }, h('span', { class: 'unseen' }, t('field.status'))), map.columns.map((c) => h('th', { scope: 'col', class: right(c.field) && 'end' },
    h('select', { 'aria-label': c.name || t('import.columns'), id: `column-${c.at}`, onchange: (e) => { Object.assign(c, { field: e.target.value, by: 'me' }); IN.touched.add(c.at); onlyOnce(c.at); checkTable() } },
      h('option', { value: 'skip', selected: !c.field || c.field === 'skip' }, t('import.skip')),
      map.fields.map((f) => h('option', { value: f, selected: f === c.field }, fieldLabel(map.kind, f)))),
    h('div', { class: 'given' }, h('span', { class: 'cut' }, c.name || '\u00a0'), c.by === 'ai' && h('span', { class: 'ai' }, svg('spark', 12), t('import.by_ai'))),
    c.field === 'skip' && c.by === 'rule' && h('div', { class: 'given apart' }, t('import.private')))))
  const body = check
    ? check.rows.map((r) => h('tr', { 'data-id': `line-${r.line}`, class: ['unread', 'changed'].includes(r.state) && 'marked' }, h('td', {}, lineState(r)), map.columns.map((c) => h('td', { class: right(c.field) && 'end' }, c.field && c.field !== 'skip' && cellOf(r, c.field)))))
    : map.first.map((line) => h('tr', {}, map.columns.map((c) => h('td', { class: right(c.field) && 'end' }, line[c.at]))))
  return h('div', { class: 'scroll wide preview', id: 'preview' }, h('table', { class: 'mini', 'aria-label': t('import.title') }, h('thead', {}, head), h('tbody', {}, body)))
}
function lineState(r) {
  const tag = stateTag({ new: 'fit', unread: 'look', changed: 'look' }[r.state] ?? 'off', t(`import.state.${r.state}`))
  if (r.state !== 'changed') return tag
  return [tag, h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: IN.over.has(r.line), onchange: (e) => { IN.over[e.target.checked ? 'add' : 'delete'](r.line); drawAround(drawImport) } }), t('import.use_new'))]
}
function cellOf(r, name) {
  const error = r.errors?.[name]
  const fixed = IN.fixes[r.line]?.[name]
  const value = r.values[name] ?? ''
  if (error || fixed != null) return [
    h('input', { value: fixed ?? value, name, 'aria-invalid': error ? true : null, 'aria-label': `${t('import.header_at', { n: r.line })} ${fieldLabel(IN.map.kind, name)}`, onchange: (e) => { IN.fixes[r.line] = { ...IN.fixes[r.line], [name]: e.target.value }; checkTable() } }),
    error && h('div', { class: 'bad' }, t(`import.bad.${error}`)),
  ]
  const was = r.state === 'changed' ? r.was?.[name] : undefined
  const read = (v) => (typeof v === 'number' && ['in', 'out'].includes(name) ? money(v) : typeof v === 'boolean' || typeof v === 'number' ? shownValue(IN.map.kind, name, v) : typeof raw(`value.${v}`) === 'string' ? t(`value.${v}`) : String(v ?? ''))
  return [read(value), was !== undefined && read(was) !== read(value) && h('div', { class: 'was' }, read(was) || t('unit.empty'))]
}
async function saveTable() {
  IN.busy = true
  drawAround(drawImport)
  const mine = IN
  let failed = null
  let r = null
  await run(async () => {
    try {
      r = await call('import.save', { ...checkArgs(), name: IN.name })
      // The rows went to the months of their dates. An empty month would look as if nothing had come in.
      if (r.month && !mine.check.months.some((m) => m.month === S.month)) U.month = r.month
    } catch (e) { failed = e }
  })
  if (failed || !r) { mine.busy = false; return importFailed(failed ?? new Error('error.failed')) }
  mine.win.close(true)
  say(t('said.added', { n: r.added + r.changed }), { act: [t('said.undo'), () => run(async () => { await call('import.undo', { batch: r.batch }); say(t('said.undone')) })] })
}

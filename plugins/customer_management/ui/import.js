// Bringing in a table in four steps: what, which file, which column goes where, and a look before anything is saved.
const IMPORT_ROWS = 5000
const IMPORT_BYTES = 10 * 1024 * 1024
const IMPORT_STEPS = ['what', 'file', 'map', 'check']
const ENCODINGS = ['utf-8', 'euc-kr', 'shift_jis', 'gb18030', 'windows-1252', 'utf-16le', 'utf-16be']
/** Which old encoding a file most likely has, by the language of the app. */
const LIKELY = { ko: 'euc-kr', ja: 'shift_jis', 'zh-Hans': 'gb18030' }
const IMPORT_KINDS = { contact: ['contact'], company: ['company'], both: ['contact', 'company'], deal: ['deal', 'company', 'contact'] }
const freshImport = (what = 'contact') => ({ step: 0, what, mode: 'both', by: 'file', name: '', size: 0, bytes: null, encoding: null, book: null, sheet: 0, text: '', table: null, problem: null, map: null, touched: new Set(), check: null, result: null, undone: false, busy: null, turn: 0, seen: null })
let IMP = freshImport()
const redrawImport = () => { if (G.page === 'import') drawAround(draw) }

PAGES.import = {
  load: async () => null,
  draw(g) {
    if (IMP.seen !== g) {
      if (IMP.result) IMP = freshImport()
      IMP.seen = g
      if (IMPORT_KINDS[g.what] && !IMP.table) IMP.what = g.what
    }
    const body = IMP.result ? importDone() : [importWhat, importFrom, importMap, importCheck][IMP.step]()
    const foot = !IMP.result && h('div', { class: 'import-foot' }, IMP.step > 0 && btn(t('do.back'), () => importStep(IMP.step - 1), '', { id: 'import-back' }), btn(t('do.cancel'), async () => { if (await mayDiscard(!!IMP.table)) { IMP.turn++; IMP = freshImport(); back() } }, 'quiet'), h('span', { class: 'gap hint', role: 'status' }, importBlock() && t(importBlock())), importNext())
    return [h('div', { class: 'import-page' }, h('div', { class: 'import-in' }, h('div', { class: 'page-head' }, h('h1', { class: 'gap' }, t('import.title'))),
      h('ol', { class: 'steps', 'aria-label': t('import.steps') }, IMPORT_STEPS.map((s, i) => { const past = !!IMP.result || i < IMP.step; return h('li', { class: past ? 'past' : '', 'aria-current': !IMP.result && i === IMP.step ? 'step' : null }, h('span', { class: 'no' }, past ? svg('check', 13) : i + 1), t(`import.step_${s}`)) })), body)), foot].filter(Boolean)
  },
  fixed: true,
}
function importNext() {
  if (IMP.step === 3) return btn(IMP.busy === 'run' ? [spin(), t('import.running')] : t('import.run', { n: importable() }), importRun, 'accent', { id: 'import-run', disabled: !!importBlock() || !!IMP.busy })
  return btn(t('do.next'), () => importStep(IMP.step + 1), 'accent', { id: 'import-next', disabled: !!importBlock() || !!IMP.busy })
}
/** The records that would change, or the links when only those are new. */
const importable = () => (IMP.check ? IMP.check.added + IMP.check.edited || IMP.check.linked : 0)
/** Why the next step has to wait, as a text key. */
function importBlock() {
  if (IMP.step === 1 && !IMP.table) return IMP.by === 'text' && IMP.text.trim() ? null : 'import.need_table'
  if (IMP.step === 2) {
    const used = (IMP.map ?? []).filter(Boolean).map((m) => `${m.kind}.${m.key}`)
    if (new Set(used).size < used.length) return 'import.twice'
    const has = (...keys) => keys.some((k) => used.includes(k))
    const person = has('contact.email', 'contact.first', 'contact.last')
    const firm = has('company.name', 'company.domain')
    if (!{ contact: person, company: firm, both: person || firm, deal: has('deal.name') }[IMP.what]) return `import.need_${IMP.what}`
  }
  if (IMP.step === 3 && IMP.check && !importable()) return 'import.nothing_left'
  return null
}
async function importStep(to) {
  const mine = ++IMP.turn
  IMP.busy = null
  if (to === 2 && IMP.step === 1 && IMP.by === 'text' && !IMP.table && !await importSplit(IMP.text, mine)) return
  if (mine !== IMP.turn) return
  IMP.step = to
  if (to === 2 && !IMP.map) return importGuess(mine)
  if (to === 3) { IMP.check = null; return importLook(mine) }
  redrawImport()
  byId('page').querySelector('.import-page')?.scrollTo(0, 0)
}
/** Work that the person can leave: what comes after they have gone on is dropped. */
async function importWork(name, mine, work) {
  IMP.busy = name
  IMP.problem = null
  redrawImport()
  let got = null
  try { got = await work() } catch (e) { if (mine === IMP.turn) IMP.problem = errorText(e) }
  if (mine !== IMP.turn) return null
  IMP.busy = null
  return got
}

// ---------- 1: what ----------
function importWhat() {
  const pick = (name, value, title, body, icon) => h('label', { class: 'choice' }, h('input', { type: 'radio', name: `import-${name}`, id: `import-${name}-${value}`, checked: IMP[name] === value, onchange: () => { if (name === 'what') { IMP.map = null; IMP.touched.clear() } IMP[name] = value; redrawImport() } }), icon, h('span', { class: 'gap' }, h('b', {}, title), h('span', { class: 'hint' }, body)))
  const group = (name, cls, list) => h('section', { role: 'radiogroup', 'aria-labelledby': `import-ask-${name}` }, h('h2', { id: `import-ask-${name}` }, t(`import.${name}`)), h('div', { class: 'choices ' + cls }, list))
  return h('div', { class: 'import-what' }, group('what', 'two', ['contact', 'company', 'both', 'deal'].map((k) => pick('what', k, t(`import.what_${k}`), t(`import.what_${k}_body`), h('span', { class: 'faces' }, (k === 'both' ? ['contact', 'company'] : [k]).map((x) => face(x, '')))))),
    IMP.what === 'deal' ? h('p', { class: 'hint' }, t('import.deal_mode')) : group('mode', '', ['both', 'new', 'edit'].map((k) => pick('mode', k, t(`import.mode_${k}`), t(`import.mode_${k}_body`)))))
}

// ---------- 2: the file ----------
function importFrom() {
  const by = (k) => h('button', { type: 'button', 'aria-pressed': IMP.by === k, onclick: () => { IMP.by = k; IMP.table = IMP.map = IMP.problem = null; if (k === 'file' && IMP.bytes) importRead(); else redrawImport() } }, t(`import.by_${k}`))
  const file = h('input', { type: 'file', id: 'import-file', class: 'sr', accept: '.csv,.tsv,.txt,.xlsx,.xls', 'aria-label': t('import.choose'), onchange: () => { if (file.files[0]) importFile(file.files[0]) } })
  const drop = h('div', { class: 'drop' + (IMP.name ? ' has' : ''), id: 'import-drop' }, svg(IMP.name ? 'file' : 'save', 26), IMP.name ? h('div', {}, h('b', { class: 'cut' }, IMP.name), h('div', { class: 'hint' }, sizeText(IMP.size))) : h('b', {}, t('import.drop')),
    h('label', { class: 'btn' + (IMP.name ? '' : ' accent') }, t(IMP.name ? 'import.other' : 'import.choose'), file), !IMP.name && h('p', { class: 'hint' }, t('import.limits', { rows: IMPORT_ROWS })))
  const over = (on) => (e) => { e.preventDefault(); drop.classList.toggle('over', on) }
  drop.addEventListener('dragenter', over(true))
  drop.addEventListener('dragover', over(true))
  drop.addEventListener('dragleave', over(false))
  drop.addEventListener('drop', (e) => { over(false)(e); const got = e.dataTransfer?.files[0]; if (got) importFile(got) })
  const text = IMP.by === 'text' && h('textarea', { id: 'import-text', rows: 9, 'aria-label': t('import.by_text'), placeholder: t('import.text_hint'), oninput: (e) => { const was = [importBlock(), !!IMP.table].join(); IMP.text = e.target.value; IMP.table = IMP.map = null; if (was !== [importBlock(), false].join()) redrawImport() } }, IMP.text)
  const pickers = h('div', { class: 'import-picks' },
    IMP.encoding && h('label', { class: 'field' }, h('span', {}, t('import.encoding')), choose('import-encoding', t('import.encoding'), ENCODINGS.map((e) => [e, t(`import.enc_${e.replace(/-/g, '_')}`)]), IMP.encoding, (v) => { IMP.encoding = v; importRead() })),
    IMP.book?.sheets.length > 1 && h('label', { class: 'field' }, h('span', {}, t('import.sheet')), choose('import-sheet', t('import.sheet'), IMP.book.sheets.map((s, i) => [i, s.name]), IMP.sheet, (v) => { IMP.sheet = Number(v); importRead() })))
  return h('div', { class: 'import-from' }, h('div', { class: 'switch', role: 'group', 'aria-label': t('import.step_file') }, by('file'), by('text')), text || drop, IMP.by === 'file' && pickers.childElementCount > 0 && pickers,
    IMP.problem && h('div', { class: 'notice bad-notice', role: 'alert' }, IMP.problem), IMP.busy && h('p', { class: 'hint waiting', role: 'status' }, spin(), t('import.reading')),
    IMP.table && h('section', {}, h('h2', {}, t('import.seen', { n: IMP.table.rows.length })), importPeek(IMP.table)))
}
function choose(id, label, options, value, onpick) {
  const node = h('select', { id, 'aria-label': label, onchange: () => onpick(node.value) }, options.map(([v, text]) => h('option', { value: v }, text)))
  node.value = value
  return node
}
const sizeText = (n) => new Intl.NumberFormat(lang, { style: 'unit', unit: n < 1e6 ? 'kilobyte' : 'megabyte', unitDisplay: 'short', maximumFractionDigits: 1 }).format(n < 1e6 ? Math.max(n / 1e3, .1) : n / 1e6)
const importPeek = ({ head, rows }) => h('div', { class: 'grid-wrap', tabindex: 0, role: 'group', 'aria-label': t('import.preview') }, h('table', { class: 'grid' }, h('thead', {}, h('tr', {}, head.map((x) => h('th', { scope: 'col' }, x || t('none'))))), h('tbody', {}, rows.slice(0, 3).map((r) => h('tr', {}, head.map((_, i) => h('td', { class: 'cut', title: r[i] }, r[i] ?? '')))))))

/** A `File` from the file field or the drop box. The app gives a dropped file as a path, which the screen cannot read. */
async function importFile(file) {
  if (!(file instanceof Blob)) return say(t('import.pick_instead'), { error: true })
  IMP.turn++
  Object.assign(IMP, { step: 1, by: 'file', name: file.name, size: file.size, bytes: null, encoding: null, book: null, sheet: 0, table: null, map: null, busy: null, problem: null })
  IMP.touched.clear()
  const refuse = (key) => { IMP.name = ''; IMP.problem = t(key, { rows: IMPORT_ROWS }); redrawImport() }
  if (file.size > IMPORT_BYTES) return refuse('import.too_big')
  if (!file.size) return refuse('import.empty')
  const mine = IMP.turn
  const bytes = new Uint8Array(await file.arrayBuffer())
  if (mine !== IMP.turn) return
  if (bytes[0] === 0xd0 && bytes[1] === 0xcf) return refuse('import.old_format')
  const zipped = bytes[0] === 0x50 && bytes[1] === 0x4b
  if (!zipped && /\.xlsx?$/i.test(file.name)) return refuse('import.broken')
  IMP.bytes = bytes
  if (zipped) {
    const book = await importWork('read', mine, () => openBook(bytes).catch((e) => { console.error(e); return 'broken' }))
    if (mine !== IMP.turn) return
    if (!book || book === 'broken') return refuse('import.broken')
    IMP.book = book
  } else IMP.encoding = guessEncoding(bytes)
  importRead()
}
/** Reads the bytes again: with another encoding, or another sheet. */
async function importRead() {
  const mine = ++IMP.turn
  IMP.map = IMP.table = null
  if (IMP.encoding) return importSplit(new TextDecoder(IMP.encoding).decode(IMP.bytes), mine)
  const table = await importWork('read', mine, () => IMP.book.read(IMP.sheet).catch((e) => { console.error(e); return { broken: true } }))
  if (!table) return
  if (table.broken) { IMP.problem = t('import.broken'); redrawImport() } else importTake(table)
}
async function importSplit(text, mine) {
  const table = await importWork('read', mine, () => call('import.split', { text }))
  return table ? importTake(table) : (redrawImport(), false)
}
function importTake(table) {
  IMP.problem = !table.head.length || !table.rows.length ? t('import.no_rows') : table.rows.length > IMPORT_ROWS ? t('import.too_many', { n: table.rows.length, rows: IMPORT_ROWS }) : null
  IMP.table = IMP.problem ? null : table
  redrawImport()
  return !!IMP.table
}
/** UTF-8 when it is valid, else the encodings that fit the language of the app first. The last one takes any bytes. */
function guessEncoding(bytes) {
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return 'utf-16le'
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return 'utf-16be'
  const fits = (e) => { try { new TextDecoder(e, { fatal: true }).decode(bytes); return true } catch { return false } }
  const mine = LIKELY[lang] ?? 'windows-1252'
  return ['utf-8', mine, 'euc-kr', 'shift_jis', 'gb18030'].find(fits) ?? 'windows-1252'
}

// ---------- spreadsheets ----------
const BOOK_TOP = 80 * 1024 * 1024
/** A zip as `name → () => bytes`, read from the list at its end. */
function unzip(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  let end = bytes.length - 22
  while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end--
  if (end < 0) throw new Error('no zip')
  const files = new Map()
  let left = BOOK_TOP
  for (let n = view.getUint16(end + 10, true), at = view.getUint32(end + 16, true); n > 0; n--) {
    if (view.getUint32(at, true) !== 0x02014b50) throw new Error('bad zip')
    const [method, size, nameLength, extra, note, start] = [view.getUint16(at + 10, true), view.getUint32(at + 20, true), view.getUint16(at + 28, true), view.getUint16(at + 30, true), view.getUint16(at + 32, true), view.getUint32(at + 42, true)]
    files.set(new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + nameLength)), async () => {
      const from = start + 30 + view.getUint16(start + 26, true) + view.getUint16(start + 28, true)
      const packed = bytes.subarray(from, from + size)
      if (method === 0) return packed
      if (method !== 8) throw new Error('unknown packing')
      const parts = []
      const reader = new Blob([packed]).stream().pipeThrough(new DecompressionStream('deflate-raw')).getReader()
      for (let got = await reader.read(); !got.done; got = await reader.read()) {
        if ((left -= got.value.length) < 0) throw new Error('too large when unpacked')
        parts.push(got.value)
      }
      return new Uint8Array(await new Blob(parts).arrayBuffer())
    })
    at += 46 + nameLength + extra + note
  }
  return files
}
const tagsIn = (node, name) => [...node.getElementsByTagNameNS('*', name)]
/** The words of a cell or of a shared text, without the reading aids of Japanese. */
const wordsIn = (node) => tagsIn(node, 't').filter((x) => x.parentNode.localName !== 'rPh').map((x) => x.textContent).join('')
/** What a number format makes of a number: `day`, `percent` or null. */
function formatKind(id, code) {
  if ((id >= 14 && id <= 22) || (id >= 27 && id <= 36) || (id >= 45 && id <= 47) || (id >= 50 && id <= 58)) return 'day'
  if (id === 9 || id === 10) return 'percent'
  const bare = (code ?? '').replace(/"[^"]*"|\\.|_.|\*./g, '').replace(/\[(?!h+\]|m+\]|s+\])[^\]]*\]/gi, '')
  return /[ymdhs]/i.test(bare) && !/general/i.test(bare) ? 'day' : bare.includes('%') ? 'percent' : null
}
/** A day number of a spreadsheet as `YYYY-MM-DD`, with ` HH:MM` when it has a time. */
function sheetDay(n, from1904) {
  const pad = (x) => String(x).padStart(2, '0')
  const minutes = Math.round((n % 1) * 1440)
  const clock = `${pad(Math.floor(minutes / 60) % 24)}:${pad(minutes % 60)}`
  if (n < 1 && !from1904) return clock
  const whole = Math.floor(n) + (minutes === 1440 ? 1 : 0)
  const d = new Date(Date.UTC(from1904 ? 1904 : 1899, from1904 ? 0 : 11, (from1904 ? 1 : 30) + whole + (!from1904 && whole < 60 ? 1 : 0)))
  if (Number.isNaN(d.getTime())) return String(n)
  return d.toISOString().slice(0, 10) + (minutes % 1440 ? ` ${clock}` : '')
}
async function openBook(bytes) {
  const files = unzip(bytes)
  const xml = async (name) => {
    if (!files.has(name)) return null
    const doc = new DOMParser().parseFromString(new TextDecoder().decode(await files.get(name)()), 'application/xml')
    if (doc.getElementsByTagName('parsererror').length) throw new Error(`bad ${name}`)
    return doc
  }
  const book = await xml('xl/workbook.xml')
  const links = new Map(tagsIn(await xml('xl/_rels/workbook.xml.rels'), 'Relationship').map((r) => [r.getAttribute('Id'), r.getAttribute('Target')]))
  const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
  const sheets = tagsIn(book, 'sheet').filter((s) => !/hidden/i.test(s.getAttribute('state') ?? '')).map((s) => {
    const to = links.get(s.getAttributeNS(REL, 'id') || s.getAttribute('r:id')) ?? ''
    return { name: s.getAttribute('name'), file: to.startsWith('/') ? to.slice(1) : `xl/${to}` }
  }).filter((s) => files.has(s.file) && !s.file.includes('chartsheet'))
  if (!sheets.length) throw new Error('no sheet')
  const from1904 = /^(1|true)$/.test(tagsIn(book, 'workbookPr')[0]?.getAttribute('date1904') ?? '')
  const shared = tagsIn(await xml('xl/sharedStrings.xml') ?? new Document(), 'si').map(wordsIn)
  const styles = await xml('xl/styles.xml') ?? new Document()
  const codes = new Map(tagsIn(styles, 'numFmt').map((f) => [Number(f.getAttribute('numFmtId')), f.getAttribute('formatCode')]))
  const formats = [...tagsIn(styles, 'cellXfs')[0]?.children ?? []].map((x) => { const id = Number(x.getAttribute('numFmtId')); return formatKind(id, codes.get(id)) })
  const text = (cell) => {
    const type = cell.getAttribute('t') ?? 'n'
    if (type === 'inlineStr') return wordsIn(cell)
    const value = tagsIn(cell, 'v')[0]?.textContent ?? ''
    if (type === 's') return shared[Number(value)] ?? ''
    if (type === 'b') return t(value === '1' ? 'flag.yes' : 'flag.no')
    if (type === 'e') return ''
    if (type !== 'n' || value === '' || Number.isNaN(Number(value))) return value
    const format = formats[Number(cell.getAttribute('s') ?? 0)]
    if (format === 'day') return sheetDay(Number(value), from1904)
    const tidy = (n) => String(Number(n.toPrecision(15)))
    return format === 'percent' ? `${tidy(Number(value) * 100)}%` : tidy(Number(value))
  }
  const read = async (n) => {
    const table = []
    let next = 0
    for (const row of tagsIn(await xml(sheets[n].file), 'row')) {
      const at = (Number(row.getAttribute('r')) || next + 1) - 1
      next = at + 1
      const cells = []
      let col = -1
      for (const cell of tagsIn(row, 'c')) {
        const letters = /^[A-Z]+/.exec(cell.getAttribute('r') ?? '')?.[0]
        col = letters ? [...letters].reduce((sum, c) => sum * 26 + c.charCodeAt(0) - 64, 0) - 1 : col + 1
        const value = col < 200 ? text(cell).trim() : ''
        if (value) cells[col] = value
      }
      if (cells.length) { while (table.length && table.length < at && table.length <= IMPORT_ROWS + 1) table.push([]); table.push(cells) }
    }
    const [head = [], ...rows] = table
    const width = rows.reduce((w, r) => Math.max(w, r.length), head.length)
    const even = (r) => Array.from({ length: width }, (_, i) => r[i] ?? '')
    return { head: even(head), rows: rows.map(even) }
  }
  return { sheets, read }
}

// ---------- 3: which column goes where ----------
async function importGuess(mine) {
  const { head, rows } = IMP.table
  const got = await importWork('map', mine, () => call('import.map', { what: IMP.what, head, rows: rows.slice(0, 3) }))
  if (mine !== IMP.turn) return
  IMP.map = got ? head.map((_, i) => got.map[i] ?? null) : head.map(() => null)
  redrawImport()
}
/** Only fills columns that still have no place: what the person has chosen stays. */
async function importAsk() {
  const mine = ++IMP.turn
  const { head, rows } = IMP.table
  const got = await importWork('ai', mine, () => call('import.map_ai', { what: IMP.what, head, rows: rows.slice(0, 3), map: IMP.map }))
  if (got) {
    const taken = new Set(IMP.map.filter(Boolean).map((m) => `${m.kind}.${m.key}`))
    let n = 0
    got.map.forEach((m, i) => { if (!m || IMP.map[i] || IMP.touched.has(i) || taken.has(`${m.kind}.${m.key}`)) return; IMP.map[i] = m; taken.add(`${m.kind}.${m.key}`); n++ })
    say(t(got.by === 'rules' ? 'import.ai_silent' : n ? 'import.ai_done' : 'import.ai_none', { n }))
  }
  if (mine === IMP.turn) redrawImport()
}
function importMap() {
  if (!IMP.map) return h('div', { class: 'panel', role: 'status', 'aria-label': t('import.reading') }, [60, 90, 75, 85].map((w) => h('div', { class: 'wait-line', style: `width:${w}%` })))
  const left = IMP.map.filter((m) => !m).length
  const kinds = IMPORT_KINDS[IMP.what]
  const named = (kind, key) => (kinds.length > 1 ? t('import.field_of', { kind: t(`kind.${kind}`), name: t(`field.${key}`) }) : t(`field.${key}`))
  const place = (i) => {
    const m = IMP.map[i]
    const node = h('select', { id: `import-to-${i}`, 'aria-label': t('import.to_of', { name: IMP.table.head[i] || i + 1 }), onchange: () => { const [kind, key] = node.value.split('.'); IMP.map[i] = key ? { kind, key, keep: m?.keep ?? false } : null; IMP.touched.add(i); redrawImport() } }, h('option', { value: '' }, t('import.skip')),
      kinds.map((k) => h('optgroup', { label: t(`kind.${k}`) }, S.fields[k].filter((f) => f.edit).map((f) => h('option', { value: `${k}.${f.key}` }, named(k, f.key))))))
    node.value = m ? `${m.kind}.${m.key}` : ''
    if (m && !node.value) node.append(h('option', { value: `${m.kind}.${m.key}`, selected: true }, named(m.kind, m.key)))
    return node
  }
  return h('div', { class: 'import-map' }, h('div', { class: 'map-head' }, h('p', { class: 'gap' }, left ? t('import.left', { n: left }) : t('import.all_mapped')), IMP.busy === 'ai' ? [h('span', { class: 'hint waiting', role: 'status' }, spin(), t('import.asking')), btn(t('do.cancel'), () => { IMP.turn++; IMP.busy = null; redrawImport() }, 'small')]
    : left > 0 && btn([svg('spark'), t('import.ask')], importAsk, 'ai small', { id: 'import-ai' })),
  IMP.problem && h('div', { class: 'notice bad-notice', role: 'alert' }, IMP.problem),
  h('div', { class: 'grid-wrap' }, h('table', { class: 'grid mapping' }, h('thead', {}, h('tr', {}, ['column', 'values', 'to', 'keep'].map((k) => h('th', { scope: 'col' }, t(`import.map_${k}`))))),
    h('tbody', {}, IMP.table.head.map((name, i) => h('tr', { 'data-id': `col-${i}`, class: IMP.map[i] ? '' : 'unmapped' }, h('td', {}, h('b', {}, name || t('import.no_name', { n: i + 1 }))), h('td', { class: 'hint' }, IMP.table.rows.slice(0, 3).map((r) => h('div', { class: 'cut' }, r[i] || t('none')))),
      h('td', { class: 'compact' }, place(i)), h('td', {}, IMP.map[i] && IMP.what !== 'deal' && h('label', { class: 'check' }, h('input', { type: 'checkbox', id: `import-keep-${i}`, checked: IMP.map[i].keep, onchange: (e) => { IMP.map[i].keep = e.target.checked } }), h('span', {}, t('import.keep'))))))))))
}

// ---------- 4: a look, then the work ----------
const importArgs = () => ({ what: IMP.what, mode: IMP.what === 'deal' ? 'new' : IMP.mode, map: IMP.map, table: IMP.table })
async function importLook(mine) {
  const got = await importWork('check', mine, () => call('import.check', importArgs()))
  if (mine !== IMP.turn) return
  IMP.check = got
  redrawImport()
}
const importCounts = (c, keys) => h('div', { class: 'counts' }, keys.map((k) => h('div', { class: c[k] ? '' : 'zero' }, h('b', { class: 'num' }, comma(c[k])), h('span', { class: 'hint' }, t(`import.n_${k}`)))))
function importCheck() {
  const c = IMP.check
  if (!c) return IMP.problem ? nothing(t('load.failed'), IMP.problem, btn(t('do.retry'), () => importLook(++IMP.turn))) : h('div', { class: 'panel' }, h('p', { class: 'waiting', role: 'status' }, spin(), t('import.checking')), h('div', { class: 'wait-line' }), h('div', { class: 'wait-line', style: 'width:70%' }))
  return h('div', { class: 'import-check' }, h('p', { class: 'lead' }, t('import.before', { n: IMP.table.rows.length })), importCounts(c, ['added', 'edited', 'linked', 'skipped']),
    c.new_stage > 0 && h('div', { class: 'notice' }, t('import.new_stage', { n: c.new_stage, stage: S.stages[0].name })), c.missing > 0 && h('div', { class: 'notice' }, t('import.missing', { n: c.missing })),
    c.wrong.length > 0 ? h('section', {}, h('h2', {}, t('import.wrong', { n: c.wrong.length })), h('p', { class: 'hint' }, t('import.wrong_body')), h('div', { class: 'grid-wrap' }, h('table', { class: 'grid' }, h('thead', {}, h('tr', {}, ['line', 'value', 'why'].map((k) => h('th', { scope: 'col' }, t(`import.wrong_${k}`))))),
      h('tbody', {}, c.wrong.slice(0, 200).map((w) => h('tr', {}, h('td', { class: 'num' }, comma(w.line)), h('td', { class: 'cut' }, w.value || t('none')), h('td', { class: 'late' }, t(w.error))))))), c.wrong.length > 200 && h('p', { class: 'hint' }, t('import.wrong_more', { n: c.wrong.length - 200 })))
      : h('p', { class: 'fine' }, svg('check', 15), t('import.no_wrong')))
}
async function importRun() {
  if (IMP.busy) return
  const job = IMP
  job.busy = 'run'
  redrawImport()
  const got = await run(() => call('import.run', importArgs()))
  job.busy = null
  if (got && answerOk(got)) job.result = { ...got, wrong: job.check.wrong.length }
  if (G.page !== 'import' && job.result) undoable(t('import.done'), got.batch)
  redrawImport()
}
function importDone() {
  const { batch } = IMP.result
  const kind = IMP.what === 'both' ? 'contact' : IMP.what
  const undoIt = async () => {
    const got = await run(() => call('undo', { batch }))
    if (!got) return
    IMP.undone = true
    say(got.kept ? t('say.kept', { n: got.kept }) : t('say.undone'))
    redrawImport()
  }
  return h('div', { class: 'import-check done' }, h('div', { class: 'done-mark ' + (IMP.undone ? 'back' : '') }, svg(IMP.undone ? 'redo' : 'check', 26)), h('h2', {}, t(IMP.undone ? 'import.undone' : 'import.done')), !IMP.undone && importCounts(IMP.result, ['added', 'edited', 'linked', 'wrong']),
    h('div', { class: 'row' }, btn(t(`import.see_${kind}`), () => go(kind), 'accent', { id: 'import-see' }), btn(t('import.again'), () => { IMP = { ...freshImport(IMP.what), seen: G }; redrawImport() }), !IMP.undone && batch && btn(t('import.undo'), undoIt, 'quiet', { id: 'import-undo' })))
}

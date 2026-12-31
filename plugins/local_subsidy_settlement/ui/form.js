// The form of one's own city: its file or its pasted table, which data goes into each of its columns, and how it comes out.
const FORM_MAPS = {
  spending: ['no', 'date', 'category', 'text', 'party', 'number', 'pay', 'fund', 'total', 'subsidy', 'f1', 'f2', 'f3', 'note'],
  category: ['category', ...['budget', 'spent', 'left'].flatMap((x) => ['total', 'subsidy', 'f1', 'f2', 'f3'].map((y) => `${x}.${y}`)), 'rate', 'reason'],
  fund: ['name', 'grant', 'ratio', 'spent', 'spent_ratio', 'left', 'interest', 'back'],
}
const mapName = (m) => (m ? m.split('.').map((x, i) => (i && x === 'total' ? t('word.sum') : t(`form.map.${x}`))).join(' · ') : t('form.map.blank'))
const letters = (n) => (n >= 26 ? letters(Math.floor(n / 26) - 1) : '') + String.fromCharCode(65 + (n % 26))

/** Where a file or a pasted text comes in. `box.text` keeps what was typed. */
const source = (box, { title, note, accept, onfile, ontext, rows = 5 }) => [
  h('div', { class: 'take' }, svg('file', 24), h('div', {}, h('b', {}, title), h('p', { class: 'sub' }, note)),
    btn(t('bank.choose_file'), () => byId('file').click(), '', { id: 'choose-file' }), Object.assign(fileField(onfile, accept), { className: 'unseen', tabIndex: -1 })),
  h('textarea', { id: 'paste', rows, 'aria-label': t('bank.paste'), placeholder: t('bank.paste'), value: box.text, oninput: (e) => { box.text = e.target.value; ontext?.() } }),
]

function openForm(id = null) {
  const project = U.project
  const F = { file: null, text: '', name: '', names: [], list: [], at: 0, rev: null, busy: !!id, error: null, clash: null, preview: null, turn: 0, was: null }
  const now = () => F.list[F.at]
  const paint = async () => { await TYPED.composing; d.draw() }
  const dirty = () => { d.dirty = true; F.error = null; look() }

  // ---------- reading ----------
  async function readFile(file) {
    F.name ||= file.text ? t('report.own') : file.name.replace(/\.[^.]+$/, '')
    Object.assign(F, { file, list: [], names: [], at: 0, preview: null })
    await take(null, 0)
  }
  /** Reads one sheet by the names of its columns first, and then asks the model about the same one. */
  async function take(sheet, at, header) {
    const mine = ++F.turn, { file } = F
    F.busy = true
    F.error = null
    paint()
    let item
    try {
      const r = await call('form.read', { file, sheet: sheet ?? undefined, header, ai: false })
      if (mine !== F.turn || d.closed) return
      item = { key: sheet ?? r.sheets[0] ?? r.sheet.name, sheet: r.sheet, raw: r.raw, header: r.header, touched: new Set(), unit: false, ai: 'busy' }
      F.names = r.sheets
      F.list[at] = item
      F.at = at
      d.dirty = true
    } catch (e) { if (mine === F.turn) F.error = errorText(e) }
    if (mine !== F.turn) return
    F.busy = false
    look()
    paint()
    if (item) guess(item, file)
  }
  async function guess(item, file) {
    try {
      const r = await call('form.read', { file, sheet: item.key || undefined, header: item.header, ai: true })
      if (item.ai !== 'busy' || !F.list.includes(item)) return
      item.ai = r.failed ? 'failed' : 'done'
      if (!r.failed) {
        if (!item.unit) item.sheet.unit = r.sheet.unit
        // What the person has chosen stays, and a column of another shape of row does not fit.
        r.sheet.columns.forEach((c, i) => { if (item.sheet.columns[i] && !item.touched.has(i) && (!c.map || FORM_MAPS[item.sheet.unit].includes(c.map))) item.sheet.columns[i].map = c.map })
      }
    } catch (e) { console.error(e); item.ai = 'failed' }
    if (d.closed) return
    look()
    paint()
  }

  // ---------- how it comes out ----------
  let soon, lookTurn = 0
  function look() {
    clearTimeout(soon)
    if (!F.list.length) return
    const mine = ++lookTurn
    soon = setTimeout(async () => {
      try { const r = await call('form.preview', { project, sheets: F.list.map((x) => x.sheet) }); if (mine === lookTurn && !d.closed) { F.preview = r; paint() } } catch (e) { if (mine === lookTurn) sayError(e) }
    }, 250)
  }

  // ---------- drawing ----------
  const sheets = () => {
    const left = F.names.filter((n) => !F.list.some((x) => x.key === n))
    if (F.list.length < 2 && !left.length) return null
    return h('div', { class: 'sheets' }, h('b', {}, t('form.sheets')),
      F.list.map((x, i) => h('span', { class: 'pill', 'data-id': i }, h('button', { type: 'button', 'aria-pressed': i === F.at, onclick: () => { F.at = i; d.draw() } }, x.sheet.name || x.key),
        F.list.length > 1 && icoBtn('x', `${x.sheet.name || x.key} ${t('act.delete')}`, () => { F.list.splice(i, 1); F.at = Math.min(F.at, F.list.length - 1); dirty(); d.draw() }))),
      left.length > 0 && F.file && btn([svg('plus', 12), t('form.add_sheet')], (e) => menu(e.currentTarget, left.map((n) => ({ text: n, on: () => take(n, F.list.length) }))), 'small', { id: 'add-sheet' }))
  }
  const headerOf = (x) => x.raw && h('div', { class: 'stage' },
    h('div', { class: 'row-of-fields' }, ['header_from', 'header_to'].map((k, i) => field(t(`form.${k}`), select(x.raw.map((_, n) => [n, t('form.row_n', { n: n + 1 })]), x.header[i], (v) => {
      const next = [...x.header]
      next[i] = Number(v)
      if (next[0] > next[1]) next[1 - i] = next[i]
      take(x.key, F.at, next)
    }, { id: `form-${k}` })))),
    h('div', { class: 'tbl wide raw' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }), x.raw[0]?.map((_, i) => h('th', { scope: 'col' }, letters(i))))), h('tbody', {}, x.raw.map((line, n) => h('tr', { class: n >= x.header[0] && n <= x.header[1] ? 'head-row' : null }, h('th', { scope: 'row' }, comma(n + 1)), line.map((c) => h('td', {}, c))))))))
  const columnsOf = (x) => h('div', { class: 'stage' },
    h('div', { class: 'unit-line' }, h('b', { id: 'unit-name' }, t('form.unit')), segment(t('form.unit'), ['spending', 'category', 'fund'].map((u) => [u, t(`form.unit_${u}`), `unit-${u}`]), x.sheet.unit, (u) => {
      x.sheet.unit = u
      x.unit = true
      for (const c of x.sheet.columns) if (c.map && !FORM_MAPS[u].includes(c.map)) c.map = ''
      dirty()
      d.draw()
    })),
    h('div', { class: 'unit-line' }, h('b', {}, t('form.columns')), h('span', { class: 'sub', role: 'status' }, x.ai === 'busy' ? working(t('form.ai_reading')) : x.ai === 'failed' ? h('span', { class: 'warnt' }, t('form.ai_failed')) : x.ai && t('form.ai_note')), x.ai === 'busy' && btn(t('act.stop'), () => { x.ai = null; d.draw() }, 'small quiet')),
    h('div', { class: 'maps' }, x.sheet.columns.map((c, i) => h('div', { class: 'pair-up' + (c.map ? '' : ' blank') }, h('label', { for: `map-${i}`, title: c.title }, c.title || letters(i)),
      select([['', t('form.map.blank')], ...FORM_MAPS[x.sheet.unit].map((m) => [m, mapName(m)])], c.map, (v) => { c.map = v; x.touched.add(i); dirty(); d.draw() }, { id: `map-${i}` })))))

  // ---------- saving ----------
  async function save() {
    if (!F.name.trim()) { F.error = t('error.name'); d.draw(); byId('form-name').focus(); return }
    const r = await change('form.save', { id: id ?? undefined, rev: F.rev ?? undefined, name: F.name.trim(), sheets: F.list.map((x) => x.sheet) }, { conflict: (n) => { F.clash = n }, refused: (f) => { F.error = refusedText(f) }, gone: () => { id = null; F.rev = null; F.error = t('conflict.gone') } })
    if (!r) return d.draw()
    d.shut()
    RP.form = `own:${r.id}`
    await reloadAll()
    say(t('form.saved'))
  }
  const fill = (f) => Object.assign(F, { rev: f.rev, name: f.name, list: f.sheets.map((x) => ({ key: x.name, sheet: structuredClone(x), touched: new Set(), unit: true, ai: null })), at: 0, was: f })
  const clashRows = () => {
    const c = F.clash, rows = c.name !== F.name ? [[t('form.name'), c.name, F.name]] : []
    F.list.forEach((x) => x.sheet.columns.forEach((col, i) => { const other = c.sheets?.find((y) => y.name === x.sheet.name)?.columns[i]; if (!other || other.map !== col.map) rows.push([`${x.sheet.name} · ${col.title}`, other ? mapName(other.map) : '–', mapName(col.map)]) }))
    return rows
  }

  const d = openMine({
    title: id ? t('report.edit_form') : t('form.title'), width: 880,
    files: (items) => readFile(items[0]),
    draw: () => {
      const x = now()
      return {
        body: [
          F.clash && clash(clashRows(), () => { F.rev = F.clash.rev; F.clash = null; save() }, () => { fill(F.clash); F.clash = null; d.dirty = false; look(); d.draw() }),
          !x && !F.busy && source(F, { title: t('form.file'), note: t('import.limit'), accept: '.xlsx,.xls,.csv', onfile: readFile, ontext: () => { d.dirty = !!F.text.trim(); byId('form-read').disabled = !F.text.trim() } }),
          !x && !F.busy && h('p', { class: 'sub' }, t('form.note'), ' ', t('form.ai_note')),
          F.busy && h('p', { class: 'wait', role: 'status' }, working(t('import.reading'))),
          x && [
            field(t('form.name'), h('input', { id: 'form-name', class: F.name ? null : 'need', value: F.name, maxlength: 120, oninput: (e) => { F.name = e.target.value; d.dirty = true } }), { need: true }),
            sheets(), headerOf(x), columnsOf(x),
            h('div', { class: 'stage' }, h('b', {}, t('form.preview')), h('p', { class: 'sub' }, t('form.note')), F.preview ? h('div', { class: 'sheetbox small' }, h('div', { class: 'paper', lang: 'ko' }, F.preview.tables.map((y, i) => paperTable({ ...y, rows: y.rows.slice(0, 12) }, i, true)))) : h('p', { class: 'wait' }, working(t('import.reading')))),
          ],
          F.error && h('p', { class: 'bad', role: 'alert' }, F.error),
        ],
        foot: [x && F.file && btn(t('import.again'), () => { F.turn++; Object.assign(F, { file: null, list: [], preview: null, busy: false }); d.draw() }, 'quiet'), h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()),
          x || F.busy ? btn(t('form.save'), save, 'main', { id: 'dialog-ok', disabled: !x || F.busy }) : btn(t('act.next'), () => readFile({ text: F.text }), 'main', { id: 'form-read', disabled: !F.text.trim() })],
      }
    },
  })
  if (id) call('form.get', { id }).then((f) => { fill(f); F.busy = false; look(); d.draw() }, (e) => { sayError(e); d.shut() })
}

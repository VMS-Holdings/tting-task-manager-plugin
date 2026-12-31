// The window that takes a bank file or a pasted table, shows how it was read, and puts the new lines in.
const BANK_FILES = '.xlsx,.xls,.csv,.txt'
const ROLES = ['', 'date', 'time', 'memo', 'party', 'in', 'out', 'amount', 'side', 'balance']

/** `F` of contract.md, when a file is there already. `paste` puts the cursor where a table is pasted. */
function openImport(file = null, paste = false) {
  const I = { account: BANK.account ?? P().accounts.at(-1).id, file: null, text: '', sheet: null, header: null, roles: null, read: null, error: null, busy: false, saving: false, turn: 0 }
  let wait
  /** Every answer that is not the last one asked for is dropped: a large file can come after the choice made since. */
  async function read(d) {
    const mine = ++I.turn
    clearTimeout(wait)
    I.busy = true
    I.error = null
    d.draw()
    try {
      const r = await call('bank.read', args())
      if (mine !== I.turn || d.closed) return
      Object.assign(I, { read: r, sheet: r.sheet, header: r.header, roles: r.roles })
    } catch (e) {
      if (mine !== I.turn || d.closed) return
      I.error = errorText(e)
    }
    I.busy = false
    await TYPED.composing
    d.draw()
  }
  const args = () => ({ project: U.project, account: I.account, file: I.file, ...(I.sheet == null ? {} : { sheet: I.sheet }), ...(I.header == null ? {} : { header: I.header }), ...(I.roles ? { roles: I.roles } : {}) })
  const take = (d, f) => { Object.assign(I, { file: f, sheet: null, header: null, roles: null, read: null }); read(d) }
  const again = (d) => { I.turn++; Object.assign(I, { file: null, text: '', sheet: null, header: null, roles: null, read: null, error: null, busy: false }); d.dirty = false; d.draw() }
  async function save(d) {
    if (I.busy || I.saving || !I.read?.new) return
    I.saving = true
    I.error = null
    d.draw()
    const r = await change('bank.save', args(), { refused: (x) => { I.error = refusedText(x) } })
    I.saving = false
    if (!r) return d.draw()
    d.shut()
    sayUndo(t('import.done', { n: r.added }), r.undo)
  }
  const accounts = (d) => manyAccounts() && h('div', { class: 'field' }, h('span', { class: 'label' }, t('import.account')), segment(t('import.account'), P().accounts.map((a) => [a.id, t(`account.${a.kind}`), `i-account-${a.kind}`]), I.account, (id) => { I.account = id; if (I.file) read(d); else d.draw() }))
  const wrong = () => I.error && h('p', { class: 'bad', role: 'alert', id: 'import-error' }, I.error)

  const source = (d) => [
    accounts(d), wrong(),
    h('div', { class: 'drop small' }, h('p', {}, t('import.drop')), fileField((f) => take(d, f), BANK_FILES)),
    h('div', { class: 'field' }, h('label', { for: 'paste' }, t('import.paste')), h('textarea', { id: 'paste', rows: 6, spellcheck: 'false', value: I.text, oninput: (e) => {
      I.text = e.target.value
      d.dirty = !!I.text.trim()
      clearTimeout(wait)
      byId('import-read').disabled = !d.dirty
      // Someone who types it is not cut off between two rows: only a paste is read by itself.
      if (d.dirty && e.inputType === 'insertFromPaste') wait = setTimeout(() => take(d, { text: I.text }), 50)
    } })),
    h('p', { class: 'sub' }, t('import.limit')),
  ]
  function columns(d) {
    const { titles, head, header } = I.read
    const wide = Math.max(titles.length, ...head.map((r) => r.length))
    const role = (i, v) => {
      // One column for each meaning: the one that had it before lets it go.
      I.roles = Array.from({ length: wide }, (_, k) => (k === i ? v : v && I.roles[k] === v ? '' : I.roles[k] ?? ''))
      d.dirty = true
      read(d)
    }
    return h('div', { class: 'tbl sheet', id: 'columns' }, h('table', {}, h('thead', {}, h('tr', {}, Array.from({ length: wide }, (_, i) => h('th', { scope: 'col' },
      select(ROLES.map((x) => [x, t(`import.role.${x || 'none'}`)]), I.roles[i] ?? '', (v) => role(i, v), { id: `role-${i}`, class: I.roles[i] ? 'set' : '', 'aria-label': titles[i] || t('form.row_n', { n: i + 1 }) }))))),
    h('tbody', {}, head.map((r, k) => h('tr', { class: k === header ? 'titles' : k < header ? 'before' : null }, Array.from({ length: wide }, (_, i) => h('td', { title: r[i] || null }, r[i] ?? '')))))))
  }
  const found = () => {
    const r = I.read, one = (key, n, cls) => h('div', { class: cls }, h('dt', {}, t(`import.${key}`)), h('dd', {}, comma(n)))
    return [
      h('dl', { class: 'counts', role: 'status' }, one('new', r.new, r.new ? 'ok' : null), one('same', r.same, null), one('bad', r.bad_n, r.bad_n ? 'warn' : null)),
      r.year_set && h('p', { class: 'warnbox' }, svg('warn', 14), h('span', {}, t('import.year', { year: String(r.year_set) }))),
      r.bad_n > 0 && h('ul', { class: 'badrows', tabindex: 0, 'aria-label': t('import.bad') }, r.bad.map((b) => h('li', {}, h('b', {}, t('import.bad_row', { row: b.row })), h('span', { class: 'cause' }, t(b.why)), h('span', { class: 'sub' }, b.text)))),
    ]
  }
  const result = (d) => {
    const r = I.read
    return [
      h('div', { class: 'from' }, h('b', {}, I.file.name ?? t('bank.paste')), btn(t('import.again'), () => again(d), 'small', { id: 'other-file' }), h('span', { class: 'gap' }),
        r.sheets.length > 1 && h('label', { class: 'pickone' }, t('import.sheet'), select(r.sheets.map((s) => [s, s]), I.sheet, (s) => { Object.assign(I, { sheet: s, header: null, roles: null }); read(d) }, { id: 'sheet' })),
        h('label', { class: 'pickone' }, t('form.header'), select([[-1, t('word.none')], ...Array.from({ length: Math.max(r.head.length, r.header + 1) }, (_, i) => [i, t('form.row_n', { n: i + 1 })])], I.header, (n) => { Object.assign(I, { header: Number(n), roles: null }); read(d) }, { id: 'header' }))),
      accounts(d),
      h('div', { class: 'sheetbox' }, h('h3', { class: 'step' }, t('import.columns')), columns(d)),
      wrong() || h('div', { class: 'found' + (I.busy ? ' old' : ''), 'aria-busy': I.busy }, found()),
    ]
  }
  const reading = () => h('span', { class: 'busy', role: 'status' }, spin(), t('import.reading'), I.file?.name && h('span', { class: 'sub' }, I.file.name))
  const d = openDialog({
    title: t('import.title'), width: 880, files: (items) => take(d, items[0]),
    draw: (d) => ({
      body: I.read ? result(d) : source(d),
      foot: [I.busy && reading(), I.busy && !I.read && btn(t('act.stop'), () => again(d), 'small'), h('span', { class: 'gap' }), !I.busy && I.read && !I.error && !I.read.new && h('span', { class: 'sub' }, t('import.nothing')),
        btn(t('act.cancel'), () => d.close()),
        !I.read && !I.busy && btn(t('act.next'), () => take(d, { text: I.text }), 'main', { id: 'import-read', disabled: !I.text.trim() }),
        I.read && btn(I.saving ? [spin(), t('act.saving')] : t('import.ok', { n: I.read.new }), () => save(d), 'main', { id: 'dialog-ok', disabled: I.busy || I.saving || !!I.error || !I.read.new })],
    }),
  })
  d.onclose = () => { I.turn++; clearTimeout(wait) }
  if (file) take(d, file)
  else if (paste) byId('paste').focus()
}

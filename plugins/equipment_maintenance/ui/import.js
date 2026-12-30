// Puts in parts, machines or readings from a spreadsheet or pasted rows: match the columns, look, then put in.
const COLUMNS = {
  parts: ['name', 'code', 'about', 'price', 'types', 'location', 'bin', 'stock', 'low', 'high', 'assets', 'vendor', 'vendor_code', 'lead', 'unit'],
  assets: ['name', 'code', 'about', 'location', 'criticality', 'serial', 'year', 'maker', 'model', 'types', 'parent', 'vendor'],
  readings: ['at', 'value'],
}
FORMS.import = (kind, { meter = null } = {}) => {
  const I = { file: null, text: '', read: null, map: {}, sheet: null, day_first: null, same: 'skip', plan: null, waiting: false, wrong: null }
  let turn = 0
  const source = () => ({ kind, file: I.file?.id, text: I.file ? undefined : I.text, sheet: I.sheet })
  const all = () => ({ ...source(), map: I.map, day_first: I.day_first, same: I.same, meter })
  async function step(work) {
    const mine = ++turn
    I.waiting = true; I.wrong = null; win.draw()
    try { await work(() => mine === turn) } catch (e) { if (mine === turn) I.wrong = errorText(e) } finally { if (mine === turn) { I.waiting = false; win.draw() } }
  }
  const read = () => step(async (still) => { const out = await call('import.read', source()); if (!still()) return; I.read = out; I.map = { ...out.map }; I.sheet = out.sheet; I.plan = null; await look(still) })
  async function look(still) { if (COLUMNS[kind].slice(0, kind === 'readings' ? 2 : 1).some((k) => I.map[k] == null)) { I.plan = null; return } const out = await call('import.plan', all()); if (still()) I.plan = out }
  const change = () => step(look)
  const start = () => [
    h('p', { class: 'sub' }, t('import.about_' + kind)),
    h('div', { class: 'drop' }, svg('in', 22), h('p', {}, t('import.choose')), fileBtn(t('import.file'), async ([file]) => { I.wrong = null; if (/\.xls$/i.test(file.name)) { I.wrong = t('error.old_excel'); return win.draw() } if (file.size > 10 * 1024 * 1024) { I.wrong = t('error.import_big'); return win.draw() } I.file = await sendFile(file); await read() }, { accept: '.xlsx,.csv,.tsv,.txt', multiple: false, cls: 'main' })),
    field(t('import.paste'), h('textarea', { class: 'input', rows: 7, id: 'paste', value: I.text, placeholder: t('import.paste_' + kind), oninput: (e) => { I.text = e.target.value; next.disabled = !I.text.trim() } }))]
  const next = btn(t('import.next'), () => read(), 'main tall', { id: 'import-next', disabled: true })
  const matching = () => [
    h('div', { class: 'who' }, h('b', {}, I.file?.name ?? t('import.pasted')), h('span', { class: 'sub' }, t('import.rows', { n: I.read.rows })), gap(), linkBtn(t('import.other'), () => { I.read = I.file = I.plan = null; I.wrong = null; win.draw() })),
    I.read.sheets.length > 1 && field(t('import.sheet'), h('select', { class: 'input', onchange: (e) => { I.sheet = e.target.value; read() } }, I.read.sheets.map((x) => h('option', { value: x, selected: x === I.sheet }, x)))),
    h('div', {}, h('div', { class: 'cap' }, t('import.match')), h('div', { class: 'matches' }, COLUMNS[kind].map((k) => { const label = t('import.col_' + k); return h('label', {}, h('span', {}, label, ['name', 'at', 'value'].includes(k) && h('span', { class: 'redtext' }, ' *')), h('select', { class: 'input', 'aria-label': label, onchange: (e) => { if (e.target.value === '') delete I.map[k]; else I.map[k] = Number(e.target.value); if (k === 'at') I.day_first = null; change() } }, h('option', { value: '' }, t('import.not_there')), I.read.columns.map((c, i) => h('option', { value: i, selected: I.map[k] === i }, c || t('import.column', { n: i + 1 }))))) }))),
    I.read.sample.length > 0 && h('div', { style: 'overflow-x:auto;border:1px solid var(--line);border-radius:8px;flex:none' }, h('table', {}, h('thead', {}, h('tr', {}, I.read.columns.map((c, i) => h('th', {}, c || t('import.column', { n: i + 1 }))))), h('tbody', {}, I.read.sample.slice(0, 3).map((r) => h('tr', {}, r.map((c) => h('td', {}, c))))))),
    (I.plan?.dates === 'ask' || I.day_first != null) && field(t('import.date_order'), h('div', { class: 'seg', role: 'group', style: 'align-self:flex-start' }, [[false, 'import.month_first'], [true, 'import.day_first']].map(([v, k]) => h('button', { type: 'button', 'aria-pressed': I.day_first === v, onclick: () => { I.day_first = v; change() } }, t(k))))),
    kind !== 'readings' && field(t('import.same'), h('div', { class: 'seg', role: 'group', style: 'align-self:flex-start' }, ['skip', 'over'].map((v) => h('button', { type: 'button', 'aria-pressed': I.same === v, onclick: () => { I.same = v; change() } }, t('import.same_' + v))))),
    I.plan && I.plan.dates !== 'ask' && preview(I.plan)]
  const preview = (p) => {
    const makes = Object.entries(p.makes).filter(([, x]) => x.length)
    return [h('div', { class: 'who', style: 'flex-wrap:wrap' }, pill(t('import.n_new', { n: p.new }), 'green'), p.same > 0 && pill(t(I.same === 'over' ? 'import.n_over' : 'import.n_skip', { n: p.same }), 'amber'), p.bad.length > 0 && pill(t('import.n_bad', { n: p.bad.length }), 'red')),
      makes.length > 0 && h('div', { class: 'note blue' }, svg('plus'), h('div', {}, h('b', {}, t('import.makes')), makes.map(([k, x]) => h('div', {}, `${t('import.make_' + k)}: ${x.join(', ')}`)))),
      p.bad.length > 0 && h('div', { class: 'lines' }, p.bad.slice(0, 50).map((b) => h('div', {}, h('span', { class: 'sub' }, t('import.row', { n: b.row })), h('span', { class: 'gap cut' }, b.text), h('span', { class: 'redtext' }, t(b.why))))),
      p.rows.length > 0 && h('div', { class: 'lines' }, p.rows.slice(0, 20).map((r) => h('div', {}, h('span', { class: 'sub' }, t('import.row', { n: r.row })), h('span', { class: 'gap cut' }, r.name), h('span', { class: 'sub num' }, Object.entries(r.read ?? {}).map(([k, v]) => kind === 'readings' ? num(v) : `${t('import.col_' + k)} ${k === 'year' ? v : num(v)}`).join(' · ')), pill(t('import.how_' + r.how), { new: 'green', over: 'amber', skip: '' }[r.how]))))]
  }
  const n = () => I.plan && I.plan.dates !== 'ask' ? I.plan.new + (I.same === 'over' ? I.plan.same : 0) : 0
  const win = openWindow({ title: t('import.title_' + kind), size: 'wide', dirty: () => !!(I.file || I.text.trim()),
    marks: () => I.waiting && spin(),
    body: () => [I.wrong && h('div', { class: 'note red', role: 'alert' }, svg('warn'), I.wrong), I.read ? matching() : start()],
    foot: () => [gap(), btn(t('common.cancel'), () => win.close(), 'tall'), I.read ? btn(t('import.put_in', { n: n() }), (e) => busy(e.currentTarget, async () => {
      const out = await call('import.run', all())
      await win.close(true)
      await load()
      say([t('import.done', { n: out.added + out.changed }), out.skipped > 0 && t('import.done_skipped', { n: out.skipped })].filter(Boolean).join(' '))
      if (kind === 'readings' && meter) { MM.of = null; readRows(meter).catch(sayError); if (out.alert || out.rules?.length) tellReadings({ added: out.added, made: out.rules, alert: out.alert }) }
    }), 'main tall', { id: 'import-run', disabled: I.waiting || !n() }) : next] })
  return win
}

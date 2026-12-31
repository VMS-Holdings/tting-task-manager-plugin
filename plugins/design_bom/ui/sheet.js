// A BOM from a spreadsheet: the file or pasted cells, what each column is, which item each line is, and in.
const COLUMNS = ['number', 'ext', 'name', 'qty', 'refs', 'seq', 'note', 'level', 'rev', 'unit']

/** id, v: the item whose BOM it is. Without them a new assembly is made. onuse(out) runs once it is in. */
function openSheet({ id, v, onuse } = {}) {
  const X = { step: 0, text: '', source: null, grid: null, header: null, columns: [], rows: null, sure: new Set(), only: false, shown: 100, mode: 'add', job: null, asked: 0, picks: {}, shut: new Map(), unseen: 0, failed: false, by: null, busy: false, has: false, parent: { name: '', category: 'assembly' } }
  if (id) call('items.get', { id }).then((item) => { X.has = item.bom_count > 0; box.draw() }, () => {})
  /** Lines that do not go in because of a line above them: it is left out, or it keeps the BOM it has. */
  function shut() {
    const out = new Map()
    let top = null
    for (const r of X.rows) {
      if (r.level === 0) continue
      if (top && r.level > top.level) { out.set(r.line, top.act === 'skip' ? 'skip' : 'kept'); continue }
      top = r.act === 'skip' || r.act === 'link' && r.kept_bom ? r : null
    }
    return out
  }
  function problemOf(r) {
    if (r.act === 'new' ? !r.name?.trim() : r.problem === 'name') return 'name'
    if (r.problem === 'level' || r.act === 'link' && ['doc', 'loop'].includes(r.problem)) return r.problem
    return goodAmount(r.qty) ? null : 'qty'
  }
  const goes = (r) => r.level !== 0 && r.act !== 'skip' && !X.shut.has(r.line)
  const open = (r) => goes(r) && (r.act === 'choose' || !!problemOf(r) || r.how === 'ai' && r.act === 'link' && !X.sure.has(r.line))
  const left = () => X.rows.filter(open).length
  const going = () => X.rows.filter(goes)
  /** An answer that comes after the table, a column or the step has changed is for something else. */
  function forget() { X.asked++; X.busy = false; X.job?.stop() }

  async function read(args) {
    forget()
    const mine = X.asked
    X.busy = true; box.draw()
    try {
      const grid = await call('bom.sheet', args)
      if (mine !== X.asked) return
      Object.assign(X, { grid, source: args, header: grid.header, columns: [...grid.columns], step: 1, failed: false })
      if (!X.parent.name && args.upload) X.parent.name = stem(args.upload.name).slice(0, 120)
    } catch (e) { if (mine !== X.asked) return; sayError(e) }
    X.busy = false; box.draw()
  }
  const file = async (list) => {
    forget()
    const mine = X.asked
    X.busy = true; box.draw()
    try { const up = await upload(list[0]); if (mine === X.asked) await read({ upload: up }) } catch (e) { if (mine === X.asked) { X.busy = false; box.draw(); sayError(e) } }
  }
  const take = (out) => {
    Object.assign(X, { rows: out.rows.map((r) => ({ ...r, unread: !goodAmount(r.qty) })), step: 2, shown: 100, only: false, picks: Object.fromEntries(out.rows.filter((r) => r.how === 'ai' && r.item).map((r) => [r.line, r.item.id])) })
    X.sure.clear(); box.draw()
  }
  /** A line that becomes a new item is asked without its words, or the server would still take it for the item it was matched to. */
  function ask(picks) {
    const plain = new Set(picks && X.rows.filter((r) => r.act === 'new' && r.item).map((r) => r.line))
    const at = { number: X.columns.indexOf('number'), ext: X.columns.indexOf('ext'), name: X.columns.indexOf('name') }
    const rows = X.grid.rows.map((cells, n) => plain.has(n) ? cells.map((c, i) => i === at.number || i === at.ext ? '' : i === at.name ? `\u2063${n}` : c) : cells)
    return call('bom.match', { ...(id && { id }), rows, header: X.header, columns: X.columns, ...(picks && { picks: Object.fromEntries(Object.entries(picks).filter(([n]) => !plain.has(Number(n)))) }) })
  }
  async function match() {
    forget()
    const mine = X.asked
    X.busy = true; box.draw()
    try { const out = await ask(null); if (mine !== X.asked) return; Object.assign(X, { busy: false, by: null, unseen: 0 }); take(out) } catch (e) { if (mine !== X.asked) return; X.busy = false; box.draw(); sayError(e) }
  }
  /** What is wrong with every line is looked at again after each choice, as one can be inside another. `undo` takes the choice back. */
  async function recheck(undo) {
    const mine = ++X.asked
    X.busy = true; box.draw()
    try {
      const out = await ask(X.picks)
      if (mine !== X.asked) return
      const now = new Map(out.rows.map((n) => [n.line, n]))
      for (const r of X.rows) { const n = now.get(r.line); Object.assign(r, { problem: n.problem, kept_bom: n.kept_bom }, n.item && { item: n.item }) }
    } catch (e) { undo(); if (mine !== X.asked) return; sayError(e) }
    X.busy = false; box.draw()
  }
  function change(r, to) {
    const was = { act: r.act, item: r.item, how: r.how }, pick = X.picks[r.line], sure = X.sure.has(r.line)
    Object.assign(r, to)
    if (to.item) { X.picks[r.line] = to.item.id; X.sure.add(r.line) }
    recheck(() => { Object.assign(r, was); if (pick == null) delete X.picks[r.line]; else X.picks[r.line] = pick; if (!sure) X.sure.delete(r.line) })
  }
  function ai() {
    forget()
    X.failed = false
    X.job = asking('ai.sheet', { ...(id && { id }), rows: X.grid.rows, header: X.header, columns: X.columns }, { over: () => { X.job = null },
      done: (out) => { Object.assign(X, { by: out.by, header: out.header, columns: [...out.columns], failed: out.by === 'rules', unseen: out.unseen ?? 0 }); take(out) }, failed: () => { X.failed = true; box.draw() } })
    box.draw()
  }
  async function put(v2 = v) {
    if (X.mode === 'replace' && X.has && !await confirmAsk(t('sheet.replace_title'), t('sheet.replace_body'), t('sheet.replace'), true)) return
    const lost = X.rows.filter((r) => X.shut.has(r.line) && r.act !== 'skip').length
    const out = await act(() => call('bom.import', { ...(id ? { id, v: v2 } : { parent: { name: X.parent.name.trim(), category: X.parent.category } }), mode: X.mode, rows: X.rows.map(({ unread, ...r }) => ({ ...r, qty: decimal(r.qty) ?? r.qty, ...(X.shut.has(r.line) && r.act === 'choose' && { act: 'skip' }) })) }), { again: put, seen: () => box.close() })
    if (!out) return
    box.close()
    onuse?.(out)
    say([t('sheet.done', { n: out.put }), out.made > 0 && t('sheet.made', { n: out.made }), lost > 0 && t('sheet.lost', { n: lost }), out.kept?.length && t('sheet.kept', { names: out.kept.slice(0, 3).join(', ') })].filter(Boolean).join(' '), { ms: 7000 })
    if (!id) go('item', { id: out.id })
  }

  // ---------- the three steps ----------
  const first = () => {
    const zone = h('div', { class: 'sheet-drop' }, svg('sheet', 30), h('b', {}, t('sheet.drop')), h('p', { class: 'dim small' }, t('sheet.drop_body')), fileButton(t('common.choose_file'), file, { accept: '.xlsx,.csv,.tsv,.txt', icon: 'up', id: 'sheet-file' }))
    return [X.busy ? h('div', { class: 'note teal', role: 'status' }, spin(), t('common.working')) : dropZone(zone, file),
      field(t('sheet.paste'), h('textarea', { rows: 6, class: 'mono', id: 'sheet-text', 'aria-label': t('sheet.paste'), placeholder: t('sheet.paste_hint'), oninput: (e) => { X.text = e.target.value; foot() } }, X.text))]
  }
  const columns = () => {
    const { grid } = X
    const wide = Math.max(1, ...grid.rows.slice(0, 40).map((r) => r.length))
    const set = (i, key) => { forget(); if (key) X.columns = X.columns.map((c) => c === key ? null : c); X.columns[i] = key || null; box.draw() }
    return [!id && parentFields(), h('div', { class: 'tools' }, grid.sheets.length > 1 && [h('span', { class: 'dim' }, t('sheet.sheet')), pick(t('sheet.sheet'), grid.sheet, grid.sheets.map((s) => [s, s]), (sheet) => read({ ...X.source, sheet }), { id: 'sheet-sheet' })],
      h('span', { class: 'dim' }, t('sheet.header')), pick(t('sheet.header'), X.header ?? '', [['', t('sheet.no_header')], ...grid.rows.slice(0, 10).map((_, i) => [i, t('sheet.row', { n: i + 1 })])], (n) => { forget(); X.header = n === '' ? null : Number(n); box.draw() }, { id: 'sheet-header' }),
      h('span', { class: 'dim small' }, t('sheet.lines', { n: grid.rows.length - (X.header == null ? 0 : X.header + 1) })), h('span', { class: 'gap' }), btn(t('sheet.ai'), ai, { icon: 'ai', cls: 'small', id: 'sheet-ai', why: X.job ? t('common.reading_ai') : X.busy ? t('common.working') : null })),
    grid.more && note('', 'warn', t('error.rows_many')), X.job?.live && waitingLine(t('sheet.ai_working'), () => { X.job.stop(); box.draw() }), X.failed && note('', 'warn', t('sheet.ai_failed')),
    h('div', { class: 'box scroll', id: 'sheet-columns' }, h('table', { class: 'raw' }, h('thead', {}, h('tr', {}, Array.from({ length: wide }, (_, i) => h('th', {}, pick(t('sheet.column', { n: i + 1 }), X.columns[i] ?? '', [['', t('sheet.unused')], ...COLUMNS.map((c) => [c, t(`field.${c}`)])], (c) => set(i, c), { class: X.columns[i] ? 'set' : '' }))))),
      h('tbody', {}, grid.rows.slice(0, Math.max(8, (X.header ?? 0) + 6)).map((r, n) => h('tr', { 'data-id': n, class: n === X.header ? 'title-row' : X.header != null && n < X.header ? 'off-row' : null }, Array.from({ length: wide }, (_, i) => h('td', { class: X.columns[i] ? '' : 'dim', title: r[i] }, r[i] ?? '')))))))]
  }
  const parentFields = () => h('div', { class: 'two' }, field(t('sheet.parent'), stockName({ value: X.parent.name, id: 'sheet-parent', 'aria-label': t('sheet.parent'), oninput: (n) => { X.parent.name = n; foot() }, onpick: (r) => { X.parent.name = r.name; box.draw() } })),
    field(t('field.category'), seg(t('field.category'), X.parent.category, [['product', t('category.product')], ['assembly', t('category.assembly')]], (c) => { X.parent.category = c; box.draw() })))
  const lines = () => {
    const lost = X.rows.filter((r) => X.shut.has(r.line) && r.act !== 'skip').length
    const rows = X.only ? X.rows.filter(open) : X.rows
    const like = X.rows.filter((r) => goes(r) && r.how === 'ai' && r.act === 'link' && !X.sure.has(r.line))
    const levels = X.rows.some((r) => r.level > 1)
    return [X.failed && note('', 'warn', t('common.by_rules')), X.unseen > 0 && note('', 'warn', t('sheet.unseen', { n: X.unseen })), lost > 0 && note('', 'warn', t('sheet.will_lose', { n: lost })),
      h('div', { class: 'tools' }, check(t('sheet.only_open', { n: left() }), X.only, (on) => { X.only = on; box.draw() }, { id: 'sheet-only' }), like.length > 0 && btn(t('sheet.all_right', { n: like.length }), () => { for (const r of like) X.sure.add(r.line); box.draw() }, { cls: 'small', icon: 'ok', id: 'sheet-sure' }), h('span', { class: 'gap' }),
        X.has && [h('span', { class: 'dim small' }, t('sheet.now_bom')), seg(t('sheet.now_bom'), X.mode, [['add', t('sheet.add')], ['replace', t('sheet.replace')]], (m) => { X.mode = m; box.draw() }, { add: 'sheet-add', replace: 'sheet-replace' })]),
      h('div', { class: 'box scroll', id: 'sheet-lines' }, rows.length ? h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'right' }, t('sheet.line')), levels && h('th', { class: 'right' }, t('field.level')), h('th', {}, t('sheet.in_file')), h('th', { class: 'right' }, t('field.qty')), h('th', {}, t('sheet.what')), h('th', {}, t('sheet.item')))),
        h('tbody', {}, rows.slice(0, X.shown).map((r) => lineRow(r, levels)))) : empty(t('sheet.none_open'))), rows.length > X.shown && h('div', { class: 'acts' }, btn(t('common.more'), () => { X.shown += 200; box.draw() }, { cls: 'small' }))]
  }
  const lineRow = (r, levels) => {
    const off = X.shut.get(r.line)
    const judge = () => { const bad = goes(r) && r.act !== 'choose' ? problemOf(r) : null; return bad && t(`sheet.bad_${bad}`) }
    const wrong = h('div', { class: 'small red-text', hidden: !judge() }, judge())
    const link = (item) => change(r, { act: 'link', item, how: r.how === 'ai' && r.item?.id === item.id ? 'ai' : 'pick' })
    const act = (a) => { if (a === 'link' && !r.item) { box.draw(); return find() } if (r.item && a !== 'skip') change(r, { act: a }); else { r.act = a; box.draw() } }
    const find = () => chooseItem({ title: t('sheet.find'), q: r.name || r.number, keep: (x) => x.kind !== 'doc', done: link })
    const read = (q) => { const n = decimal(q); return n != null && /[.,]/.test(q) ? `= ${amount(n)}` : '' }
    const shown = h('div', { class: 'small dim' }, read(String(r.qty ?? '')))
    const text = String(X.grid.rows[r.line]?.[X.columns.indexOf('qty')] ?? '').trim()
    const what = r.level === 0 ? h('span', { class: 'dim' }, t('sheet.top')) : off ? h('span', { class: 'dim' }, t(`sheet.off_${off}`)) : r.act === 'link' && r.item ? h('span', { class: 'level' }, h('span', { class: 'num' }, r.item.number), h('span', { class: 'cut' }, r.item.name), r.how === 'ai' && (X.sure.has(r.line) ? svg('ok', 14) : [h('span', { class: 'pill amber' }, t('sheet.alike')), btn(t('sheet.right'), () => { X.sure.add(r.line); box.draw() }, { cls: 'small' })]), icoBtn('find', `${r.name || r.number} ${t('sheet.find')}`, find, { size: 14 })) :
      r.act === 'choose' ? h('span', { class: 'level' }, r.choices.length > 0 && pick(t('sheet.choose'), '', [['', t('sheet.choose')], ...r.choices.map((c) => [c.id, `${c.number} ${c.name}`])], (x) => { const c = r.choices.find((b) => String(b.id) === x); if (c) link(c) }, { class: 'bad' }), btn(t('sheet.find'), find, { cls: 'small quiet' })) :
      r.act === 'new' ? h('span', { class: 'dim' }, t('sheet.will_make')) : h('span', { class: 'dim' }, '-')
    return h('tr', { 'data-id': r.line, class: goes(r) ? null : 'off-row' }, h('td', { class: 'right num dim' }, r.line), levels && h('td', { class: 'right num' }, r.level), h('td', { class: 'wide named', title: `${r.number} ${r.name}` }, (r.number || r.ext) && h('span', { class: 'num dim' }, `${r.number || r.ext} `), r.name, r.kept_bom && goes(r) && r.act === 'link' && h('div', { class: 'small dim' }, t('sheet.kept_bom')), wrong),
      h('td', { class: 'right num' }, r.unread ? [h('input', { type: 'text', inputmode: 'decimal', class: `qty${goodAmount(r.qty) ? '' : ' bad'}`, value: r.qty ?? '', 'aria-label': `${r.name || r.number} ${t('field.qty')}`, oninput: (e) => { r.qty = e.target.value; e.target.classList.toggle('bad', !goodAmount(r.qty)); shown.textContent = read(r.qty); wrong.hidden = !judge(); wrong.textContent = judge() ?? ''; const all = byId('sheet-only')?.nextElementSibling; if (all) all.textContent = t('sheet.only_open', { n: left() }); foot() } }), shown] :
        [amount(r.qty), /[.,]/.test(text) && text !== amount(r.qty) && h('div', { class: 'small dim' }, t('sheet.written', { text }))]),
      h('td', {}, r.level !== 0 && !(off && r.act !== 'skip') && pick(`${r.name || r.number} ${t('sheet.what')}`, r.act === 'choose' ? '' : r.act, [...(r.act === 'choose' ? [['', t('sheet.act_choose')]] : []), ['link', t('sheet.act_link')], ['new', t('sheet.act_new')], ['skip', t('sheet.act_skip')]], act)), h('td', {}, what))
  }

  const nextWhy = () => [!X.columns.some((c) => c === 'name' || c === 'number' || c === 'ext') && t('sheet.need_name'), !X.columns.includes('qty') && t('sheet.need_qty')].filter(Boolean)
  const putWhy = () => [X.busy && t('common.working'), left() && t('sheet.open', { n: left() }), !going().length && t('sheet.nothing'), !id && !X.parent.name.trim() && t('sheet.need_parent')].filter(Boolean)
  const main = () => X.step === 0 ? btn(t('sheet.next'), () => read({ text: X.text }), { cls: 'main', why: X.busy ? t('common.working') : X.text.trim() ? null : t('sheet.need_text'), id: 'sheet-next' }) :
    X.step === 1 ? btn(t('sheet.check'), match, { cls: 'main', why: X.busy ? t('common.working') : nextWhy(), id: 'sheet-next' }) : btn(t('sheet.put', { n: going().length }), () => put(), { cls: 'main', why: putWhy(), id: 'sheet-put' })
  const foot = () => (byId('sheet-next') ?? byId('sheet-put'))?.replaceWith(main())
  const steps = () => h('div', { class: 'steps' }, ['one', 'two', 'three'].map((k, i) => [i > 0 && svg('right', 12), h('span', { class: `pill${i === X.step ? ' teal' : ''}`, 'aria-current': i === X.step ? 'step' : null }, t(`sheet.step_${k}`))]))
  const box = dialog(() => { if (X.rows) X.shut = shut(); return ({ title: t('sheet.title'), body: h('div', { class: 'form' }, steps(), [first, columns, lines][X.step]()),
    foot: [X.step > 0 && btn(t('sheet.back'), () => { forget(); X.step--; X.failed = false; box.draw() }, { icon: 'left' }), h('span', { class: 'dim small cut' }, t(X.step === 2 ? 'sheet.note_put' : 'sheet.note_ai')), h('span', { class: 'gap' }), main()] }) },
  { cls: 'huge', closed: forget, sure: () => X.step === 0 && !X.text.trim() || confirmAsk(t('common.throw_title'), t('sheet.throw_body'), t('common.throw'), true) })
}

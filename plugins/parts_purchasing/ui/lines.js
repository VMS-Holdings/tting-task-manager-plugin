// The lines of a document while they are edited, and what the pages of requests, quotes and orders share.

// ---------- buttons and saving ----------
/** A button for work that takes time: it shows that it works, and a second press does nothing until the first is over. */
function doBtn(text, work, cls = '', extra = {}) {
  const b = btn(text, async () => {
    if (b.dataset.busy) return
    b.dataset.busy = '1'
    b.setAttribute('aria-busy', 'true')
    try { await work() } finally { delete b.dataset.busy; b.removeAttribute('aria-busy') }
  }, cls, extra)
  return b
}
/** Saves what `args()` gives and calls `done` with the saved document. A clash asks which value stays and saves again. */
async function store(method, args, { done, look, remake = true }) {
  const send = async (ver) => {
    const r = await act(() => call(method, { ...args(), ...(ver !== undefined && { ver, ...(ver === null && { id: null }) }) }))
    const ok = r && saved(r, r.gone && !remake ? null : send, { look })
    if (ok) await done(ok)
  }
  await send()
}
/** Asks the server for sums while the person types: only the last answer counts. */
function feed(work, show) {
  let timer, turn = 0
  return () => {
    clearTimeout(timer)
    const mine = ++turn
    timer = setTimeout(async () => {
      try { const r = await work(); if (mine === turn) show(r) } catch (e) { if (mine === turn) show(null, e) }
    }, 160)
  }
}
/** A choice of a few, all in sight. */
const segments = (label, value, options, onpick) => h('div', { class: 'segments', role: 'group', 'aria-label': label }, options.map(([v, text]) => h('button', { type: 'button', 'aria-pressed': v === value, onclick: () => onpick(v) }, text)))

// ---------- money of a whole document ----------
/** A discount is an amount or a percentage, never both. `o` is changed in place. */
function discountInput(o, onchange, { label = t('item.discount'), extra = {} } = {}) {
  let pct = o.discount == null || o.discount_pct != null
  const set = (v) => { o.discount = pct ? null : v; o.discount_pct = pct ? v : null; onchange() }
  const value = numInput(o.discount ?? o.discount_pct, set, { 'aria-label': label, ...extra })
  return h('span', { class: 'joined' }, value, pick(pct ? 'pct' : 'sum', [['pct', '%'], ['sum', t('item.amount')]], (v) => { pct = v === 'pct'; set(typed(value.value)) }, { 'aria-label': t('item.discount_as') }))
}
/** Lines such as "customs papers 20,000", which can be below zero. Changes `o.extras` in place. */
function extrasEditor(o, onchange) {
  const box = h('div', { class: 'extras' })
  const row = (x) => {
    const node = h('div', { class: 'extra' }, input(x.name, (v) => { x.name = v; onchange() }, { 'aria-label': t('item.extra_name'), placeholder: t('item.extra_name'), maxlength: 80 }),
      numInput(x.amount, (v) => { x.amount = v; onchange() }, { 'aria-label': t('item.extra_amount'), placeholder: '0' }),
      icoBtn('x', t('item.extra_remove'), () => { o.extras.splice(o.extras.indexOf(x), 1); node.remove(); onchange() }))
    return node
  }
  o.extras ??= []
  box.append(...o.extras.map(row))
  const add = btn([svg('plus', 14), t('item.extra_add')], () => { const x = { name: '', amount: null }; o.extras.push(x); const node = row(x); box.append(node); node.querySelector('input').focus() }, 'quiet')
  return [box, add]
}
const cleanExtras = (list) => (list ?? []).filter((x) => x.name?.trim() || x.amount != null)
/** What makes up a total, for the band at the bottom. */
const sumParts = (s) => [
  h('span', { class: 'sub num' }, t('item.sum_lines', { sum: money(s.subtotal, s.currency) })),
  Number(s.discount_amount) !== 0 && h('span', { class: 'sub num' }, t('item.sum_discount', { sum: money(s.discount_amount, s.currency) })),
  Number(s.packing ?? 0) !== 0 && h('span', { class: 'sub num' }, t('item.sum_packing', { sum: money(s.packing, s.currency) })),
  Number(s.freight ?? 0) !== 0 && h('span', { class: 'sub num' }, t('item.sum_freight', { sum: money(s.freight, s.currency) })),
  (s.extras ?? []).map((x) => h('span', { class: 'sub num' }, `${x.name} ${money(x.amount, s.currency)}`)),
  h('span', {}, t('item.total'), ' ', h('b', {}, money(s.total, s.currency)), s.currency !== s.base && s.total_base != null && h('span', { class: 'sub num' }, ` ${money(s.total_base, s.base)}`)),
]

// ---------- the table that is typed in ----------
const LINE_KEYS = ['id', 'part_id', 'number', 'number_kind', 'name', 'spec', 'maker', 'gear', 'model', 'serial', 'unit', 'qty', 'memo', 'hazard']
const ORDER_KEYS = ['price', 'discount', 'discount_pct', 'days', 'quality']
const newLine = () => ({ part_id: null, number: '', number_kind: 'own', name: '', spec: '', maker: '', gear: '', model: '', serial: '', unit: 'EA', qty: null, memo: '', hazard: false })
const isBlank = (l) => !l.part_id && l.qty == null && l.price == null && !['name', 'number', 'spec', 'memo'].some((k) => String(l[k] ?? '').trim())
/** The units of the trade, and anything else typed by hand. */
const unitInput = (value, onpick, extra = {}) => input(value, onpick, { list: 'units', maxlength: 10, 'aria-label': t('item.unit'), autocomplete: 'off', ...extra })
const unitList = () => h('datalist', { id: 'units' }, F.units.map((u) => h('option', { value: u })))
/** The same control with its name above it, for the opened part of a line. */
const more1 = (label, control) => h('label', { class: 'field' }, h('span', {}, label), control)

/**
 * `extra: 'order'` adds prices. `onfocus(line)` runs when the person enters a line. Gives `{ node, value(), show(lines), count() }`;
 * `show` puts the amounts of `totals` beside the lines.
 */
function lineEditor({ lines, ship, onchange = () => {}, extra, onfocus }) {
  const priced = extra === 'order', span = priced ? 7 : 6
  const rows = []
  const body = h('tbody'), title = h('h2')
  let keys = 0
  const shipNow = () => (typeof ship === 'function' ? ship() : ship)
  const changed = () => { title.textContent = t('item.title', { n: rows.filter((r) => !isBlank(r.line)).length }); rows.forEach((r, i) => { r.no.textContent = i + 1 }); onchange() }
  const make = (from) => {
    const line = { ...newLine(), ...(priced && { price: null, discount: null, discount_pct: null, days: null, quality: 'unknown' }), ...from }
    const key = `line-${++keys}`, r = { line, no: h('span', { class: 'sub num' }), amount: h('span', { class: 'num' }), wrong: h('span', { class: 'late sub' }) }
    const text = (k, label, props = {}) => input(line[k], (v) => { line[k] = v; changed() }, { 'aria-label': label, maxlength: 512, autocomplete: 'off', ...props })
    const cell = (k, control) => (line.unsure?.includes(k) ? unsureField(h('span', { class: 'cellfield' }, control), true) : control)
    const mark = line.match === 'sure' ? state(t('item.matched'), 'go') : line.match === 'check' ? state(t('item.check'), 'wait') : null
    const last = (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); if (rows.at(-1) === r) add([{}]); else rows[rows.indexOf(r) + 1].name.focus() } }
    r.name = text('name', t('item.name'), { onkeydown: last })
    const inside = () => h('div', { class: 'form' },
      more1(t('item.spec'), text('spec', t('item.spec'))), more1(t('item.maker'), text('maker', t('item.maker'))),
      more1(t('item.number_kind'), pick(line.number_kind, codes('number_kind', CODES.number_kind), (v) => { line.number_kind = v; changed() })),
      more1(t('item.gear'), text('gear', t('item.gear'))), more1(t('item.model'), text('model', t('item.model'))), more1(t('item.serial'), text('serial', t('item.serial'))),
      priced && [more1(t('item.discount_each'), discountInput(line, changed, { label: t('item.discount_each') })), more1(t('item.days'), numInput(line.days, (v) => { line.days = asNumber(v); changed() })),
        more1(t('item.quality'), pick(line.quality, codes('quality', CODES.quality), (v) => { line.quality = v; changed() }))],
      more1(t('item.memo'), text('memo', t('item.memo'))),
      h('label', { class: 'check', style: 'align-self:end' }, h('input', { type: 'checkbox', checked: line.hazard, onchange: (e) => { line.hazard = e.target.checked; changed() } }), t('item.hazard')),
      priced && h('span', { style: 'align-self:end' }, link(t('item.past_prices'), (e) => pricesNote(e.currentTarget, { part_id: line.part_id, number: line.number, maker: line.maker }), { 'aria-expanded': false })))
    const under = h('tr', { class: 'inside', hidden: true }, h('td', { colspan: span }))
    const open = icoBtn('down', t('item.details'), () => {
      const on = under.hidden
      if (on && !under.firstChild.firstChild) under.firstChild.append(inside())
      under.hidden = !on
      open.setAttribute('aria-expanded', String(on))
      if (on) under.querySelector('input')?.focus()
    }, { 'aria-expanded': false })
    r.node = h('tr', { 'data-id': key, onfocusin: () => onfocus?.(line), onclick: () => onfocus?.(line) }, h('td', { class: 'no' }, r.no), h('td', { class: 'w-number' }, cell('number', text('number', t('item.number'), { maxlength: 80 }))),
      h('td', { class: 'w-name' }, r.name, mark), h('td', { class: 'w-qty' }, cell('qty', numInput(line.qty, (v) => { line.qty = asNumber(v); changed() }, { 'aria-label': t('item.qty'), onkeydown: last }))),
      h('td', { class: 'w-unit' }, unitInput(line.unit, (v) => { line.unit = v; changed() })),
      priced && [h('td', { class: 'w-price' }, numInput(line.price, (v) => { line.price = v; changed() }, { 'aria-label': t('item.price') }), r.wrong), h('td', { class: 'num w-amount' }, r.amount)],
      h('td', { class: 'w-tools' }, open, icoBtn('x', t('item.remove'), () => {
        const at = rows.indexOf(r)
        rows.splice(at, 1); r.node.remove(); under.remove(); changed()
        if (!isBlank(line)) say(t('item.removed'), { act: [t('common.undo'), () => { rows.splice(Math.min(at, rows.length), 0, r); place(); changed() }] })
      })))
    r.under = under
    return r
  }
  const place = () => body.replaceChildren(...rows.flatMap((r) => [r.node, r.under]))
  const add = (list, focus = true) => {
    while (list.length && list.some((x) => !isBlank({ ...newLine(), ...x })) && rows.length && isBlank(rows.at(-1).line)) rows.pop()
    const made = list.map(make)
    rows.push(...made)
    place(); changed()
    if (focus) made[0]?.name.focus()
  }
  add(lines?.length ? lines : [{}], false)
  const node = h('div', { class: 'editor' }, unitList(),
    h('div', { class: 'bar' }, title, h('span', { class: 'gap' }), btn([svg('stock', 15), t('item.from_parts')], () => partPicker({ ship: shipNow(), done: (items) => add(items.map((x) => ({ ...x, id: undefined }))) }), 'quiet'),
      btn([svg('upload', 15), t('item.from_table')], () => importWin({ kind: 'lines', ship: shipNow(), done: (r) => add((r?.lines ?? r ?? []).map((x) => ({ ...x, id: undefined }))) }), 'quiet')),
    h('div', { class: 'table edit' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, '#'), h('th', {}, t('item.number')), h('th', {}, t('item.name')), h('th', { class: 'num' }, t('item.qty')), h('th', {}, t('item.unit')),
      priced && [h('th', { class: 'num' }, t('item.price')), h('th', { class: 'num w-amount' }, t('item.amount'))], h('th', { 'aria-label': t('item.details') }))), body)),
    btn([svg('plus', 15), t('item.add')], () => add([{}]), 'quiet add'))
  const kept = () => rows.filter((r) => !isBlank(r.line))
  return {
    node, count: () => kept().length,
    value: () => kept().map((r) => Object.fromEntries([...LINE_KEYS, 'request_line_id', ...(priced ? ORDER_KEYS : [])].filter((k) => r.line[k] !== undefined).map((k) => [k, r.line[k]]))),
    show: (list, currency) => kept().forEach((r, i) => { const x = list?.[i]; r.amount.textContent = x?.amount == null ? '' : money(x.amount, currency); r.wrong.textContent = x?.error ? errText(x.error) : '' }),
  }
}

// ---------- what the pages share ----------
/** The columns of the lines of a document. `more` are those of this kind of document, put before the unit's place in the table. */
const itemCols = (more = []) => [
  { key: 'no', head: '#', num: true, cell: (r) => r.no },
  { key: 'number', head: t('item.number'), cell: (r) => r.number && h('span', { class: 'num', title: code('number_kind', r.number_kind) }, r.number, wasMark(r.was, 'number')), text: (r) => r.number },
  { key: 'name', head: t('item.name'), fixed: true, text: (r) => r.name,
    cell: (r) => h('span', { class: 'linename' }, h('button', { class: 'link clip', type: 'button', title: r.name, 'aria-expanded': false, onclick: (e) => pricesNote(e.currentTarget, { part_id: r.part_id, number: r.number, maker: r.maker }) }, r.name), wasMark(r.was, 'name'), r.hazard && h('span', { class: 'wait', title: t('item.hazard'), role: 'img', 'aria-label': t('item.hazard') }, svg('hazard', 15))) },
  { key: 'spec', head: t('item.spec'), on: false }, { key: 'maker', head: t('item.maker'), on: false },
  { key: 'qty', head: t('item.qty'), num: true, cell: (r) => [qty(r.qty), wasMark(r.was, 'qty')], text: (r) => r.qty },
  ...more.filter((c) => c.early),
  { key: 'unit', head: t('item.unit'), cell: (r) => [r.unit, wasMark(r.was, 'unit')], text: (r) => r.unit },
  ...more.filter((c) => !c.early),
  { key: 'memo', head: t('item.memo'), on: false },
]
/** The csv of the lines of a document, and putting lines of a file into a draft. */
const linesOut = (kind, id) => btn([svg('download'), t('item.export')], () => exportFile({ what: 'lines', format: 'csv', kind, id, lang: lang === 'ko' ? 'ko' : 'en' }), 'quiet')
const stay = (d) => [d.port, [d.eta, d.etd].filter(Boolean).map(date).join(' ~ ')].filter(Boolean).join(', ')
/** The first card of a page: the ship and when it is in port. */
const shipCard = (d) => card('ship', t('item.ship'), [h('b', { class: 'clip' }, d.ship.name), h('span', { class: 'sub' }, stay(d))], link(t('item.look'), () => shipDrawer(d)))
function shipDrawer(d) {
  const s = F.ships.find((x) => x.id === d.ship.id)
  openWin({ side: true, title: () => d.ship.name, body: () => [facts([[t('item.imo'), s?.imo], [t('item.port'), d.port], [t('item.eta'), date(d.eta)], [t('item.etd'), date(d.etd)], [t('item.terms'), [d.terms, d.terms_place].filter(Boolean).join(', ')], [t('item.memo'), s?.memo]]) || h('p', { class: 'sub' }, t('item.no_stay'))] })
}
const historyCard = (c) => card('history', t('item.history'), [h('b', {}, t('item.documents', { n: c.history.length })), c.history[0] && h('span', { class: 'sub clip' }, t('item.began', { number: c.history[0].number }))], link(t('item.look_all'), () => historyDrawer(c)))
/** Closing a case and opening it again, for the menu of a page. */
const caseItems = (d) => [d.can.close && [t('item.close_case'), () => closeCase(d.case)], d.can.open && [t('item.open_case'), () => act(() => call('cases.open', { id: d.case.id }))]]
/** Reads the open document. When it is gone the screen goes back to its list and says so. */
async function docOf(method, id, args = { id }) {
  if (id == null) return null
  try { return await call(method, args) } catch (e) {
    if (!/error\.gone/.test(String(e?.message))) throw e
    if (U.id === id) { U.id = null; U.sub = null }
    say(errText(e), { error: true })
    return null
  }
}
/** The page beside a list. While another document is read the one before stays, dimmed and out of reach. */
function pageOf(data, id, draw, blank) {
  if (id == null) return blankPage(blank)
  if (!data.doc) return h('div', { class: 'page' }, h('div', { class: 'load' }, spin(), t('common.loading')))
  const page = draw(data.doc)
  if (data.at !== id) { page.inert = true; page.classList.add('old') }
  return page
}
/** Deletes without asking; the line at the bottom takes it back. */
async function drop(method, id, tab) {
  const r = await act(() => call(method, { id }))
  if (!r) return
  await go(tab)
  sayUndo(t('common.deleted'), r)
}
/** A window with one name in it: who approved. Several at once say which were refused and why. */
function approveWin(method, ids) {
  let by = F.prefs.approver ?? '', failed = null
  const win = openWin({
    title: () => t('item.approve_title', { n: ids.length }), w: 420,
    body: () => (failed ? h('ul', { class: 'lines' }, failed.map((x) => h('li', { class: 'todo', style: 'grid-template-columns:auto minmax(0,1fr)' }, h('b', { class: 'num' }, x.number), h('span', { class: 'late' }, errText(x.why))))) : field(t('item.approver'), input(by, (v) => { by = v }, { 'data-first': true, maxlength: 60 }))),
    foot: () => [h('span', { class: 'gap' }), failed ? btn(t('common.close'), () => win.close(true), 'main') : doBtn(t('item.approve'), async () => {
      const r = await act(() => call(method, { ids, by }))
      if (!r) return
      // One without a number was deleted meanwhile.
      const gone = r.failed.filter((x) => !x.number).map((x) => x.id), left = r.failed.filter((x) => x.number)
      for (const id of [...r.done, ...gone]) chosenOf(method.split('.')[0]).delete(id)
      if (gone.length && !r.done.length && !left.length) { win.close(true); say(t('error.gone'), { error: true }) } else if (left.length) { failed = left; win.draw() } else { win.close(true); say(t('item.approved', { n: r.done.length })) }
      redraw()
    }, 'main', { id: 'approve-go' })],
  })
}
/** A window that asks for a text before something is done. `need` makes it required. */
function noteWin({ title, label, confirm, need = false, danger = false, work }) {
  let note = ''
  const yes = doBtn(confirm, async () => { if (await act(() => work(note))) await win.close(true) }, danger ? 'danger' : 'main', { disabled: need })
  const win = openWin({
    title: () => title, w: 460, dirty: () => !!note.trim(),
    body: () => field(label, h('textarea', { rows: 3, 'data-first': true, maxlength: 1000, oninput: (e) => { note = e.target.value; yes.disabled = need && !note.trim() } })),
    foot: () => [need && h('span', { class: 'sub' }, t('common.required')), h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close()), yes],
  })
}

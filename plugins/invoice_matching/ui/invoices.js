// The list of invoices: what waits, what is late, where it stands, and the table itself.
const LIST = { filter: {}, limit: 100, data: null, reading: new Map() }
const PAGE = 100
const NO_FILTER = { q: '', state: '', result: '', supplier: '', ship: '', late: false, age: '', sort: '', dir: '' }
Object.assign(LIST.filter, NO_FILTER)
const AGES = { late: 'list.age_late', week: 'list.age_week', month: 'list.age_month', later: 'list.age_later', none: 'list.age_none' }
const STATES = ['new', 'hold', 'rejected', 'approved']
const EDGE = { new: 'new', hold: 'hold', rejected: 'stop', approved: 'done' }

/** What the list is narrowed to now, for the server: the neighbors of an invoice and the file to export follow it. */
const listFilter = () => ({ ...LIST.filter })
const isNarrowed = () => ['q', 'state', 'result', 'supplier', 'ship', 'late', 'age'].some((k) => LIST.filter[k])
function narrow(change) {
  Object.assign(LIST.filter, change)
  LIST.limit = PAGE
  return reread()
}

// Drawn with the colors of the plugin, so they hold on both themes. The keys are the only thing that comes from outside.
const DRAWINGS = {
  papers: '<ellipse cx="95" cy="112" rx="70" ry="6" fill="var(--tertiary)"/><g transform="rotate(-7 66 60)"><rect x="34" y="16" width="66" height="86" rx="5" fill="var(--panel)" stroke="var(--sea-line)" stroke-width="2"/><path d="M44 32h28M44 46h46M44 58h46M44 70h46" stroke="var(--sea-line)" stroke-width="3"/></g><g transform="rotate(6 124 60)"><rect x="90" y="14" width="66" height="86" rx="5" fill="var(--panel)" stroke="var(--sea)" stroke-width="2"/><path d="M100 30h28M100 44h46M100 56h46" stroke="var(--sea)" stroke-width="3"/><rect x="97" y="63" width="52" height="11" rx="3" fill="var(--look-soft)" stroke="var(--look-edge)" stroke-width="1.5"/><path d="M101 68.500h34" stroke="var(--look-edge)" stroke-width="3"/></g><circle cx="150" cy="92" r="14" fill="var(--sea)"/><path d="m143.500 92.500 4.500 4.500 8.500-9.500" stroke="var(--on-sea)" stroke-width="3"/>',
  orders: '<ellipse cx="95" cy="112" rx="64" ry="6" fill="var(--tertiary)"/><rect x="58" y="16" width="74" height="90" rx="6" fill="var(--panel)" stroke="var(--sea)" stroke-width="2"/><rect x="80" y="10" width="30" height="12" rx="4" fill="var(--sea)"/><path d="M84 40h36M84 56h36M84 72h36M84 88h22" stroke="var(--sea-line)" stroke-width="3"/><path d="m67 40 3 3 5-6M67 56l3 3 5-6M67 72l3 3 5-6" stroke="var(--sea)" stroke-width="2.500"/>',
  costs: '<ellipse cx="95" cy="112" rx="70" ry="6" fill="var(--tertiary)"/><rect x="42" y="52" width="22" height="54" rx="3" fill="var(--panel)" stroke="var(--sea-line)" stroke-width="2"/><rect x="42" y="74" width="22" height="32" rx="3" fill="var(--sea-line)"/><rect x="84" y="28" width="22" height="78" rx="3" fill="var(--panel)" stroke="var(--sea-line)" stroke-width="2"/><rect x="84" y="46" width="22" height="60" rx="3" fill="var(--sea)"/><rect x="126" y="40" width="22" height="66" rx="3" fill="var(--panel)" stroke="var(--sea-line)" stroke-width="2"/><path d="M126 40h22" stroke="var(--look-edge)" stroke-width="4"/><path d="M34 106h122" stroke="var(--sea)" stroke-width="2"/>',
  suppliers: '<ellipse cx="95" cy="112" rx="70" ry="6" fill="var(--tertiary)"/><path d="M44 52h102v54H44z" fill="var(--panel)" stroke="var(--sea)" stroke-width="2"/><path d="M38 52 50 26h90l12 26z" fill="var(--sea-soft)" stroke="var(--sea)" stroke-width="2"/><path d="M66 26l-6 26M95 26v26M124 26l6 26" stroke="var(--sea-line)" stroke-width="2"/><rect x="82" y="70" width="26" height="36" rx="2" fill="var(--sea)"/><rect x="54" y="66" width="18" height="16" rx="2" fill="var(--sea-soft)" stroke="var(--sea-line)" stroke-width="2"/><rect x="118" y="66" width="18" height="16" rx="2" fill="var(--sea-soft)" stroke="var(--sea-line)" stroke-width="2"/>',
}
function drawing(name) {
  const box = h('span', { 'aria-hidden': 'true' })
  box.innerHTML = `<svg width="190" height="124" viewBox="0 0 190 124" fill="none" stroke-linecap="round" stroke-linejoin="round">${DRAWINGS[name]}</svg>`
  return box
}

// ---------- above the table ----------
function sampleBand() {
  if (!SHARED.has.sample) return null
  return h('div', { class: 'band-line', id: 'sample-band' }, sampleTag(), h('span', { class: 'grow' }, t(SHARED.has.mine ? 'list.sample_with_mine' : 'list.sample_on')),
    workBtn(t('list.sample_read'), readSample, 'small', { id: 'sample-read' }), workBtn(t('list.sample_clear'), clearSample, 'small', { id: 'sample-clear' }))
}
async function clearSample() {
  await call('sample.clear')
  Object.assign(LIST.filter, NO_FILTER)
  say(t('list.sample_cleared'))
  await reread()
}
async function readSample() {
  const ai = await aiAllowed()
  if (ai === null) return
  await call('sample.read', { ai })
  say(t('reading.waits'))
  await reread()
}

function tiles({ tiles: all, base, no_rate: noRate }) {
  const f = LIST.filter
  const none = { state: '', result: '', late: false, age: '' }
  const tile = (key, label, n, amount, on, change) => h('button', { class: `tile ${key}${amount?.length > 13 ? ' longest' : amount?.length > 9 ? ' longer' : ''}`, type: 'button', 'data-tile': key, 'aria-pressed': on, title: amount == null ? null : money(amount, base), onclick: () => narrow({ ...none, ...(on ? {} : change) }) },
    h('span', {}, h('span', { class: 'cut' }, label), amount != null && h('em', {}, t('count.invoices', { n }))), h('b', {}, amount == null ? t('count.invoices', { n }) : [num(amount), ' ', h('small', {}, base)]))
  return [
    h('div', { class: 'tiles', id: 'tiles' }, STATES.map((k) => tile(k, t(`state.${k}`), all[k].n, all[k].amount, f.state === k, { state: k })),
      tile('look', t('result.look'), all.look.n, null, f.result === 'look', { result: 'look' }), tile('late', t('list.late'), all.late.n, null, f.late, { late: true })),
    noRate > 0 && h('p', { class: 'sub under-tiles' }, t('list.no_rate', { n: noRate })),
  ]
}

/** Whole percents that add up to 100: what rounding leaves goes to the largest remainders. */
function shares(counts) {
  const sum = counts.reduce((a, b) => a + b, 0)
  const exact = counts.map((n) => (n * 100) / sum), out = exact.map(Math.floor)
  const order = exact.map((x, i) => [x - out[i], i]).sort((a, b) => b[0] - a[0])
  for (let i = 0; i < 100 - out.reduce((a, b) => a + b, 0); ) out[order[i][1]]++, order.splice(i, 1)
  return out
}
function ring(counts) {
  const sum = counts.reduce((a, b) => a + b, 0)
  let at = 0
  const box = h('span', { 'aria-hidden': 'true' })
  const several = counts.filter(Boolean).length > 1
  box.innerHTML = `<svg width="104" height="104" viewBox="0 0 42 42">${counts.map((n, i) => {
    const part = (n * 100) / sum, from = at
    at += part
    return n ? `<circle r="15.9155" cx="21" cy="21" fill="none" stroke-width="7" stroke="var(--${EDGE[STATES[i]]}-edge)" stroke-dasharray="${Math.max(part - (several ? 0.8 : 0), 0.6)} 100" stroke-dashoffset="${-from}" transform="rotate(-90 21 21)"/>` : ''
  }).join('')}</svg>`
  return box
}
function charts({ ages, tiles: all }) {
  const { folded } = SHARED
  const fold = icoBtn(folded ? 'caret' : 'rise', t(folded ? 'list.unfold' : 'list.fold'), async () => {
    SHARED.folded = !folded
    drawAround(() => SCREENS.invoices.draw())
    try { await call('fold', { folded: !folded }) } catch (e) { sayError(e) }
  }, { id: 'fold', 'aria-expanded': !folded })
  if (folded) return h('div', { class: 'charts folded' }, h('h2', { class: 'cut' }, `${t('list.ages')} · ${t('list.states')}`), fold)
  const top = Math.max(...ages.map((a) => Number(a.amount)), 0)
  const counts = STATES.map((k) => all[k].n), any = counts.some(Boolean), parts = any ? shares(counts) : []
  return h('div', { class: 'charts' },
    h('section', { class: 'chart' }, h('h2', {}, t('list.ages')), h('div', { class: 'ages' }, ages.map((a) => {
      const wide = Number(a.amount), on = LIST.filter.age === a.key
      return h('button', { class: `age ${a.key}`, type: 'button', 'data-id': a.key, 'aria-pressed': on, onclick: () => narrow({ state: '', result: '', late: false, age: on ? '' : a.key }) },
        h('span', { class: 'cut' }, t(AGES[a.key])), h('span', {}, wide > 0 && h('i', { style: `width:${(wide / top) * 100}%` })), h('span', { class: 'num' }, `${num(a.amount)} · ${t('count.invoices', { n: a.n })}`))
    }))),
    h('section', { class: 'chart' }, h('h2', {}, t('list.states')), any
      ? h('div', { class: 'ring' }, ring(counts), h('ul', { class: 'legend' }, STATES.map((k, i) => h('li', { style: `--edge:var(--${EDGE[k]}-edge)` }, h('i'), h('span', { class: 'cut' }, t(`state.${k}`)), h('span', { class: 'gap' }), h('span', { class: 'num' }, `${t('count.invoices', { n: counts[i] })} · ${parts[i]}%`)))))
      : h('p', { class: 'sub' }, t('list.none_found'))),
    fold)
}

// ---------- the table ----------
const roomy = () => innerWidth >= 1180
const COLUMNS = () => [
  { key: 'result', label: t('list.result') },
  { key: 'number', label: t('field.number'), sort: 'number' },
  { key: 'received', label: t('field.received'), sort: 'received' },
  roomy() && { key: 'issued', label: t('field.issued'), sort: 'issued' },
  { key: 'supplier', label: t('field.supplier'), sort: 'supplier' },
  { key: 'ship', label: t('field.ship'), sort: 'ship' },
  { key: 'total', label: t('field.amount'), sort: 'total', num: true },
  { key: 'base', label: LIST.data.base, name: t('field.base_total', { base: LIST.data.base }), sort: 'base', num: true },
  { key: 'state', label: t('list.state'), sort: 'state' },
  { key: 'due', label: t('field.due'), sort: 'due' },
  { key: 'days', label: t('list.left'), num: true },
].filter(Boolean)
/** Up, down, and then the order of the plugin again. */
function sortBy(key) {
  const { sort, dir } = LIST.filter
  narrow(sort !== key ? { sort: key, dir: 'asc' } : dir === 'asc' ? { dir: 'desc' } : { sort: '', dir: '' })
}
function heads(columns) {
  const { sort, dir } = LIST.filter
  return h('tr', { id: 'heads' }, columns.map((c) => {
    if (!c.sort) return h('th', { scope: 'col', class: c.num ? 'num' : '' }, c.label)
    const on = sort === c.sort
    return h('th', { scope: 'col', class: c.num ? 'num' : '', 'aria-sort': on ? (dir === 'asc' ? 'ascending' : 'descending') : 'none' },
      h('button', { class: 'sort', type: 'button', title: t('list.sort_by', { name: c.name ?? c.label }), onclick: () => sortBy(c.sort) }, c.label, on && svg(dir === 'asc' ? 'rise' : 'caret', 14)))
  }))
}

const openInvoice = (id) => goTo(`invoices/${id}`)
function readingRow(r, columns) {
  const goes = r.reading === 'reading' || r.reading === 'waiting'
  const name = r.number || r.file || t('list.no_number')
  const ask = (method, more) => async () => { await call(method, { id: r.id, ...more }); await reread() }
  return h('tr', { class: 'reading', 'data-id': r.id, 'data-number': r.number },
    h('td', {}, h('span', { class: `res ${goes ? 'none' : 'stop'}` }, r.reading === 'reading' ? spin() : svg(goes ? 'none' : 'look'), t(`reading.${r.reading}`))),
    h('td', { colspan: columns.length - 1 }, h('div', { class: 'reading-line' }, h('button', { class: 'link cut', type: 'button', onclick: () => openInvoice(r.id) }, name),
      !goes && r.error && h('span', { class: 'sub why' }, t(r.error)),
      h('span', { class: 'acts' }, goes
        ? workBtn(t('act.stop'), ask('invoice.stop'), 'small', { id: `stop-${r.id}` })
        : [workBtn(t('reading.again'), ask('invoice.read', { lines: 'keep' }), 'small', { id: `again-${r.id}` }), btn(t('reading.by_hand'), () => openInvoice(r.id), 'small')]))))
}
function daysCell(r) {
  if (r.days == null) return '—'
  return r.late ? h('span', { class: 'late-day', title: t('days.over_long', { n: -r.days }) }, daysText(r.days)) : daysText(r.days)
}
function invoiceRow(r, columns) {
  if (r.reading) return readingRow(r, columns)
  const cells = {
    result: () => h('td', { title: r.first ? reason(r.first) : null }, result(r.result)),
    number: () => h('td', {}, h('span', { class: 'number' }, h('button', { class: 'link', type: 'button', onclick: () => openInvoice(r.id) }, r.number || t('list.no_number')),
      r.sample && SHARED.has.mine && sampleTag(), r.refund && h('span', { class: 'tag' }, t('list.refund')))),
    received: () => h('td', { class: 'day' }, day(r.received)),
    issued: () => h('td', { class: 'day' }, day(r.issued)),
    supplier: () => h('td', {}, r.supplier ? h('span', { class: 'two', title: r.supplier.name }, r.supplier.name) : h('span', { class: 'sub' }, t('list.no_supplier'))),
    ship: () => h('td', {}, r.ship ? h('span', { class: 'two', title: r.ship }, r.ship) : '—'),
    total: () => h('td', { class: 'num' }, money(r.total, r.currency)),
    base: () => h('td', { class: 'num' }, num(r.base_total)),
    state: () => h('td', {}, pill(r.state)),
    due: () => h('td', { class: 'day' }, day(r.due)),
    days: () => h('td', { class: 'num' }, daysCell(r)),
  }
  return h('tr', { class: 'go', 'data-id': r.id, 'data-number': r.number, onclick: (e) => { if (!e.target.closest('button') && !String(getSelection())) openInvoice(r.id) } }, columns.map((c) => cells[c.key]()))
}

const choice = (id, label, any, options, value, onpick) => h('select', { class: 'field pick-one', id, 'aria-label': label, onchange: (e) => onpick(e.target.value) },
  h('option', { value: '' }, any), options.map(([v, text]) => h('option', { value: v, selected: String(v) === String(value) }, text)))
function table({ rows, count, more }) {
  const f = LIST.filter, columns = COLUMNS()
  return h('section', { class: 'box', 'aria-label': t('tab.invoices') },
    h('header', { class: 'wrap' }, searchField(t('list.search'), f.q, (q) => { Object.assign(f, { q }); LIST.limit = PAGE }),
      choice('f-state', t('list.state'), t('list.any_state'), STATES.map((k) => [k, t(`state.${k}`)]), f.state, (state) => narrow({ state })),
      choice('f-result', t('list.result'), t('list.any_result'), ['ok', 'look', 'stop', 'none'].map((k) => [k, t(`result.${k}`)]), f.result, (v) => narrow({ result: v })),
      choice('f-supplier', t('field.supplier'), t('list.any_supplier'), SHARED.suppliers.map((s) => [s.id, s.name]), f.supplier, (v) => narrow({ supplier: v && Number(v) })),
      choice('f-ship', t('field.ship'), t('list.any_ship'), SHARED.ships.map((s) => [s, s]), f.ship, (ship) => narrow({ ship })),
      isNarrowed() && btn([svg('x', 14), t('list.clear')], clearFilter, 'quiet', { id: 'clear-filter' }),
      h('span', { class: 'gap' }), workBtn([svg('sheet'), t('list.export')], exportList, '', { id: 'export' })),
    rows.length
      ? h('div', { class: 'scroll', id: 'list-scroll' }, h('table', { class: 'invoices' }, h('thead', {}, heads(columns)), h('tbody', { id: 'rows' }, rows.map((r) => invoiceRow(r, columns)))))
      : h('div', { class: 'none-here' }, h('p', {}, t('list.none_found')), isNarrowed() && btn(t('list.clear'), clearFilter)),
    more && h('div', { class: 'more-line' }, workBtn(t('act.more'), () => { LIST.limit += PAGE; return reread() }, '', { id: 'more' }), h('span', { class: 'sub' }, `${comma(rows.length)} / ${comma(count)}`)))
}
const clearFilter = () => narrow({ ...NO_FILTER, sort: LIST.filter.sort, dir: LIST.filter.dir })
async function exportList() {
  const kept = await call('export', listFilter())
  say(t('list.exported', { n: kept.n, file: kept.name }))
  await handOver(kept)
}

function bySupplier({ suppliers, sum, base }) {
  if (!suppliers.length) return null
  const keys = [...STATES, 'total']
  const cell = (row, k) => h('td', { class: `num${k === 'total' ? ' sum' : ''}` }, isZero(row[k]) ? h('span', { class: 'sub' }, '—') : num(row[k]))
  return h('section', { class: 'box' }, h('header', {}, h('h2', {}, t('list.by_supplier')), h('span', { class: 'sub' }, base)),
    h('div', { class: 'scroll', id: 'supplier-scroll' }, h('table', { id: 'by-supplier' },
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('field.supplier')), keys.map((k) => h('th', { scope: 'col', class: 'num' }, t(k === 'total' ? 'list.sum' : `state.${k}`))))),
      h('tbody', {}, suppliers.map((s) => h('tr', { class: s.id == null ? '' : 'go', 'data-id': s.id ?? 'none', onclick: (e) => { if (s.id != null && !e.target.closest('button')) goTo(`suppliers/${s.id}`) } },
        h('td', {}, s.id == null ? t('list.no_supplier') : h('button', { class: 'link two', type: 'button', onclick: () => goTo(`suppliers/${s.id}`) }, s.name)), keys.map((k) => cell(s, k))))),
      h('tfoot', {}, h('tr', {}, h('td', {}, t('list.sum')), keys.map((k) => cell(sum, k)))))))
}

/** Says when an invoice that was being read is there. */
function tellRead(rows) {
  for (const r of rows) {
    if (LIST.reading.has(r.id) && !r.reading) say(t('reading.done', { name: r.number || r.file }), { act: [t('act.open'), () => openInvoice(r.id)] })
  }
  LIST.reading = new Map(rows.filter((r) => r.reading === 'reading' || r.reading === 'waiting').map((r) => [r.id, true]))
}
const firstScreen = () => nothingYet('papers', t('list.empty_title'), t('list.empty_body'),
  btn([svg('up'), t('tab.upload')], () => pickFiles({ what: 'invoice' }), 'main', { id: 'first-upload' }),
  workBtn(t('list.look_around'), async () => { await call('sample.load'); await reread() }, '', { id: 'sample-load' }),
  btn(t('list.write'), () => goTo('invoices/new'), 'quiet', { id: 'write' }), btn(t('list.paste'), openPaste, 'quiet', { id: 'paste' }))

SCREENS.invoices = {
  async read() {
    const data = await call('invoices', { ...listFilter(), limit: LIST.limit, offset: 0 })
    return () => { LIST.data = data; tellRead(data.rows); this.draw() }
  },
  draw() {
    const { data } = LIST
    if (!SHARED.has.mine && !SHARED.has.sample) return put('screen', firstScreen())
    put('screen', h('div', { class: 'page' }, sampleBand(), tiles(data), charts(data), table(data), bySupplier(data)))
  },
  files: (items) => sendFiles(items),
}
let wasRoomy = roomy()
addEventListener('resize', () => {
  if (roomy() === wasRoomy) return
  wasRoomy = roomy()
  if (HERE.at === 'invoices' && LIST.data) drawAround(() => SCREENS.invoices.draw())
})

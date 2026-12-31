// The first screen, what needs doing, and the lists of quotes, delivery notes and invoices.
const VIEWS = {
  quote: ['all', 'draft', 'sent', 'accepted', 'expired', 'declined', 'invoiced'],
  delivery: ['all', 'draft', 'issued', 'invoiced', 'void'],
  invoice: ['all', 'unpaid', 'draft', 'sent', 'partial', 'overdue', 'paid', 'written_off', 'void'],
}
/** Views that gather several states. Their names are in `list.view`. */
const GATHER = ['all', 'unpaid', 'today', 'soon', 'later']
const COLS = {
  quote: ['date', 'number', 'ref', 'customer', 'status', 'due', 'total'],
  delivery: ['date', 'number', 'ref', 'customer', 'status', 'total'],
  invoice: ['date', 'number', 'order_no', 'customer', 'status', 'due', 'total', 'left'],
}
const WIDTHS = { date: 112, number: 124, ref: 110, order_no: 110, status: 92, due: 116, staff: 100, promise: 116, files: 72 }
const SMALL_WIDTHS = { ...WIDTHS, date: 106, number: 102, status: 88, due: 106 }
const SORTS = ['date', 'number', 'ref', 'order_no', 'customer', 'status', 'due', 'total', 'left', 'staff']
const AMOUNTS = ['total', 'left']
/** What each list shows, which rows are ticked and how far it is scrolled. It stays while a document is open beside it. */
const LISTS = Object.fromEntries(Object.keys(VIEWS).map((kind) => [kind, { kind, view: 'all', q: '', filter: {}, rows: [], picked: new Map(), top: 0, rev: null, turn: 0 }]))

const look = (kind) => S.settings.ui.lists?.[kind] ?? {}
/** Keeps how a list looks: its columns, their widths and its order. */
function keepLook(kind, patch) {
  const lists = { ...S.settings.ui.lists, [kind]: { ...look(kind), ...patch } }
  S.settings.ui.lists = lists
  saveUi({ lists })
}
const orderOf = (L) => ({ sort: look(L.kind).sort ?? 'date', desc: look(L.kind).desc ?? true })
const askFor = (L) => ({ kind: L.kind, view: L.view, q: L.q, filter: L.filter, ...orderOf(L) })
const ownView = (L) => S.views.find((v) => `v${v.id}` === L.view)
const viewName = (kind, view) => S.views.find((v) => `v${v.id}` === view)?.name ?? t(view === 'all' ? `list.all.${kind}` : GATHER.includes(view) ? `list.view.${view}` : `st.${view}`)
const colName = (kind, key) => (key.startsWith('fields.') ? key.slice(7) : key === 'due' && kind === 'quote' ? t('list.col.until') : t(`list.col.${key}`))
const isNarrowed = (L) => !!L.q || Object.keys(L.filter).length > 0

async function readRows(ask, count) {
  const rows = []
  let last
  do {
    last = await call('docs.list', { ...ask, offset: rows.length, limit: 100 })
    rows.push(...last.rows)
  } while (last.more && rows.length < count)
  return { ...last, rows }
}
/** The customer the list is narrowed to. A place that opens the list knows only the id. */
async function filterCustomer(L) {
  const id = L.filter.customer
  if (!id || L.customer?.id === id) return L.customer
  try { return { id, name: (await call('customers.get', { id })).display } } catch (e) { console.error(e); return { id, name: t('list.col.customer') } }
}
/** Reads as many rows as were shown, so that the person stays where they were. */
async function readList(L, count = 100) {
  const turn = ++L.turn, rev = S.rev, ids = [...L.picked.keys()]
  const [{ rows, total, sum, left, more }, customer] = await Promise.all([readRows(askFor(L), count), filterCustomer(L)])
  // What is ticked can have left the view, by the change itself: it stays ticked, as it is now.
  const seen = new Map(rows.map((r) => [r.id, r])), away = ids.filter((id) => !seen.has(id))
  if (away.length) for (const r of (await readRows({ kind: L.kind, view: 'all', ids: away }, away.length)).rows) seen.set(r.id, r)
  if (turn !== L.turn) return false
  Object.assign(L, { rows, total, sum, left, more, rev, customer })
  for (const id of ids) if (L.picked.has(id)) seen.has(id) ? L.picked.set(id, seen.get(id)) : L.picked.delete(id)
  return true
}
async function readMore(L) {
  if (L.reading || !L.more) return
  L.reading = true
  const turn = L.turn
  try {
    const got = await call('docs.list', { ...askFor(L), offset: L.rows.length, limit: 100 })
    if (turn !== L.turn) return
    const have = new Set(L.rows.map((r) => r.id))
    const rows = got.rows.filter((r) => !have.has(r.id))
    L.rows.push(...rows)
    L.more = got.more
    const table = document.querySelector('#list-scroll tbody'), minis = document.querySelector('#list-scroll > .minis')
    if (L.more && table) table.append(...rows.map((r) => sheetRow(L, r, columnsOf(L, byId('list-scroll').clientWidth))))
    else if (L.more && minis) minis.append(...rows.map((r) => miniRow(L, r)))
    else paintRows(L)
  } catch (e) { sayError(e) } finally { L.reading = false }
}
/** Shows other rows of the same list: a view, a filter or an order was chosen. */
async function relist(L, patch = {}) {
  Object.assign(L, patch, { top: 0 })
  L.picked.clear()
  try { if (await readList(L)) redrawList(L) } catch (e) { sayError(e) }
}
const redrawList = (L) => { if (KINDS[U.at.split('/')[0]] === L.kind && byId('list-side')) drawAround(() => drawListSide(L, !!byId('doc-side'))) }

/** The next time the list is drawn it shows this view and filter from the top. */
function startList(L, view, filter = {}) {
  Object.assign(L, { view, filter, q: '', top: 0, rev: null })
  L.picked.clear()
}
/** Opens a list with its view and filter set: for what counts documents elsewhere. */
function openList(kind, { view = 'all', filter = {} } = {}) {
  startList(LISTS[kind], view, filter)
  go(PLACES[kind], { force: U.at === PLACES[kind] })
}

// ---------- the screen ----------
const isView = (kind, name) => VIEWS[kind].includes(name) || GATHER.includes(name) || S.views.some((v) => v.kind === kind && `v${v.id}` === name)
const formAt = (parts) => (parts[1] === 'new' || parts[2] === 'edit') && SCREENS.form
function listScreen(kind) {
  const L = LISTS[kind]
  return {
    async draw(parts, box) {
      if (formAt(parts)) return SCREENS.form.draw(parts, box)
      if (parts[1] && isView(kind, parts[1])) {
        startList(L, parts[1])
        U.at = parts[0]
        // A view is no place of its own. Without this the app would take the shorter place for its way back.
        PLACE.led = true
        markPlace(parts[0], true)
      }
      const mine = here(), open = Number(parts[1]) || null
      if (L.rev !== S.rev) {
        const done = waitingIn(box)
        try { await Promise.all([readList(L, L.rows.length), kind === 'invoice' && !open && readSummary()]) } finally { done() }
        if (!mine()) return
      } else if (kind === 'invoice' && !open && SUM.rev !== S.rev) { await readSummary(); if (!mine()) return }
      box.replaceChildren()
      const from = L.open
      L.open = open
      const left = h('div', { id: 'list-side', class: open ? '' : 'list-page' })
      if (!open) {
        box.append(left)
        drawListSide(L, false)
        scrollList(L.top)
        if (from) document.querySelector(`#list-scroll tr[data-id="${from}"] .no`)?.focus({ preventScroll: true })
        return
      }
      const right = h('div', { id: 'doc-side' })
      box.append(h('div', { class: 'beside open' }, left, right))
      drawListSide(L, true)
      const at = document.querySelector(`#list-scroll [data-id="${open}"]`)
      scrollList(from ? L.miniTop ?? 0 : 0)
      at?.scrollIntoView({ block: 'nearest' })
      if (L.pressed) at?.querySelector('.mini-open').focus({ preventScroll: true })
      L.pressed = false
      return parts[2] === 'pay' && SCREENS.pay_one ? SCREENS.pay_one.draw(parts, right) : drawDetail(open, right)
    },
    async reload(parts) {
      if (formAt(parts)) return SCREENS.form.reload?.(parts)
      const open = Number(parts[1]) || null
      const [, , right] = await Promise.all([readList(L, L.rows.length), kind === 'invoice' && !open && readSummary(),
        open && (parts[2] === 'pay' && SCREENS.pay_one ? SCREENS.pay_one.reload?.(parts) : readDetail(open))])
      return () => {
        if (!byId('list-side')) return drawPage()
        drawListSide(L, !!open)
        if (parts[2] === 'pay') return typeof right === 'function' && right()
        if (open) { right(); paintDetail() }
      }
    },
    holds() {
      const parts = U.at.split('/')
      return !!(formAt(parts) ? SCREENS.form : parts[2] === 'pay' ? SCREENS.pay_one : null)?.holds?.()
    },
    resize() {
      const parts = U.at.split('/')
      if (formAt(parts)) SCREENS.form.resize?.()
      else if (byId('list-side') && !byId('doc-side')) drawAround(() => drawListSide(L, false))
    },
    /** What an export from here takes: the ticked ones, else what the list shows. */
    exports: () => ({ what: kind, list: L.picked.size ? { kind, ids: [...L.picked.keys()] } : askFor(L) }),
    find: (q) => { L.q = q.trim(); L.filter = {}; L.view = 'all'; if (U.at.includes('/')) { L.rev = null; go(PLACES[kind]) } else relist(L) },
  }
}
Object.assign(SCREENS, { quotes: listScreen('quote'), deliveries: listScreen('delivery'), invoices: listScreen('invoice') })
const scrollList = (top) => byId('list-scroll')?.scrollTo({ top, behavior: 'instant' })

function drawListSide(L, beside) {
  const scroll = h('div', { class: 'scroll', id: 'list-scroll', tabindex: -1, onscroll: (e) => {
    const el = e.target
    L[beside ? 'miniTop' : 'top'] = el.scrollTop
    if (el.scrollTop + el.clientHeight > el.scrollHeight - 600) readMore(L)
  } })
  const none = !L.rows.length
  put('list-side', L.picked.size ? pickedBar(L, beside) : listHead(L, beside),
    !beside && !L.picked.size && L.kind === 'invoice' && S.counts.invoice > 0 && SUM.now && sumBand(SUM.now),
    chips(L), none ? emptyList(L, beside) : scroll)
  if (!none) paintRows(L)
}
function paintRows(L) {
  const scroll = byId('list-scroll')
  if (!scroll) return
  const beside = !!byId('doc-side')
  drawAround(() => scroll.replaceChildren(beside ? h('div', { class: 'minis' }, L.rows.map((r) => miniRow(L, r))) : sheet(L, scroll.clientWidth),
    ...(L.more ? [h('p', { class: 'list-end sub' }, spin(), t('loading'))] : [])))
}
/** Only the ticks and the bar above change: the rows stay as they are. */
function paintPicked(L) {
  const beside = !!byId('doc-side')
  drawAround(() => {
    const bar = L.picked.size > 0, had = !!document.querySelector('#list-side > .picked')
    if (bar || had) {
      const top = byId('list-scroll')?.scrollTop
      if (bar !== had) { drawListSide(L, beside); scrollList(top) } else document.querySelector('#list-side > .picked').replaceWith(pickedBar(L, beside))
    }
    for (const el of document.querySelectorAll('#list-scroll [data-id]')) {
      const on = L.picked.has(Number(el.dataset.id))
      if (el.matches('tr')) el.setAttribute('aria-selected', String(on))
      el.querySelector('input').checked = on
    }
    const all = document.querySelector('#list-scroll [data-key="all"]')
    if (all) tickAll(all, L)
  })
}
const tickAll = (box, L) => { box.checked = L.picked.size > 0 && L.rows.every((r) => L.picked.has(r.id)); box.indeterminate = L.picked.size > 0 && !box.checked }
function pick(L, row, on, e) {
  const [a, b] = [L.rows.indexOf(L.lastPick), L.rows.indexOf(row)]
  const rows = e?.shiftKey && a >= 0 ? L.rows.slice(Math.min(a, b), Math.max(a, b) + 1) : [row]
  for (const r of rows) on ? L.picked.set(r.id, r) : L.picked.delete(r.id)
  L.lastPick = row
  paintPicked(L)
}
const unpick = (L) => { L.picked.clear(); paintPicked(L) }

function listHead(L, beside) {
  const { kind } = L, at = PLACES[kind]
  return h('div', { class: 'page-head' + (beside || kind !== 'invoice' ? ' under' : '') },
    h('h1', {}, h('button', { class: 'view-name', type: 'button', id: 'view', 'aria-haspopup': 'menu', onclick: (e) => openViews(e.currentTarget, L) }, h('span', { class: 'clip' }, viewName(kind, L.view)), svg('down'))),
    h('span', { class: 'gap' }),
    icoBtn('filter', t('list.search'), () => openSearch(L), { 'data-key': 'search', class: beside ? '' : 'line' }),
    beside ? icoBtn('plus', t(`new.${at}`), () => go(`${at}/new`), { class: 'line' }) : btn([svg('plus'), t('new.any')], () => go(`${at}/new`), 'fill', { 'aria-label': t(`new.${at}`) }),
    icoBtn('more', t('list.menu'), (e) => openMenu(e.currentTarget, listMenu(L, beside)), { class: beside ? '' : 'line', 'aria-haspopup': 'menu', id: 'list-more' }))
}
function listMenu(L, beside) {
  const { kind } = L, { sort, desc } = orderOf(L)
  const order = (key) => ({ text: colName(kind, key) + (key === sort ? ` · ${t(desc ? 'list.down' : 'list.up')}` : ''), on: key === sort, do: () => sortBy(L, key) })
  return [{ title: t('list.order') }, ...['date', 'number', 'customer', ...(kind === 'delivery' ? [] : ['due']), 'total'].map(order), 'line',
    { text: t('list.columns'), icon: 'filter', do: () => openColumns(L) },
    !beside && Object.keys(look(kind).widths ?? {}).length > 0 && { text: t('list.widths_back'), icon: 'undo', do: () => { keepLook(kind, { widths: {} }); paintRows(L) } },
    { text: t('list.fields'), icon: 'settings', do: () => go('settings/fields') }, 'line',
    { text: t('list.import'), icon: 'up', do: () => openImport(kind) },
    { text: t('list.export'), icon: 'payment', do: () => openExport({ what: kind }) },
    { text: t('list.export_view'), icon: 'payment', do: () => openExport({ what: kind, list: askFor(L) }) }]
}
function sortBy(L, key) {
  const { sort, desc } = orderOf(L)
  keepLook(L.kind, { sort: key, desc: key === sort ? !desc : ['date', 'due', 'total', 'left'].includes(key) })
  relist(L)
}

// ---------- the table ----------
const smallList = (width) => width < 920
/** What the list can do without where there is no room, so that the amount still to come is seen without moving sideways. */
const spare = (kind, width) => [...(smallList(width) ? ['ref', 'order_no'] : []), ...(width < 760 && kind !== 'delivery' ? ['date'] : []), ...(width < 560 ? ['date', 'due', ...(kind === 'invoice' ? ['total'] : [])] : [])]
function columnsOf(L, width) {
  const own = ownView(L)?.columns
  const cols = own?.length ? own : look(L.kind).cols
  return cols?.length ? cols : COLS[L.kind].filter((c) => !spare(L.kind, width).includes(c))
}
function sheet(L, width) {
  const { kind } = L, cols = columnsOf(L, width), widths = look(kind).widths ?? {}, { sort, desc } = orderOf(L)
  const small = smallList(width), usual = small ? SMALL_WIDTHS : WIDTHS
  const digits = Math.max(...AMOUNTS.map((c) => amount(L[c === 'total' ? 'sum' : c]).length), ...L.rows.map((x) => amount(x.total).length))
  const wide = (c) => widths[c] ?? (c === 'customer' ? null : AMOUNTS.includes(c) ? Math.max(small ? 100 : 116, digits * 8 + 22) : usual[c] ?? 120)
  const edge = width < 560 ? 40 : 52, least = edge + 44 + cols.reduce((n, c) => n + (wide(c) ?? 110), 0)
  const head = (c) => h('th', { class: AMOUNTS.includes(c) ? 'num' : '', 'data-col': c, 'aria-sort': SORTS.includes(c) ? (sort === c ? (desc ? 'descending' : 'ascending') : 'none') : null },
    SORTS.includes(c) ? h('button', { type: 'button', onclick: () => sortBy(L, c) }, colName(kind, c), sort === c && (desc ? ' ↓' : ' ↑')) : colName(kind, c), gripOf(L, c))
  const all = h('input', { type: 'checkbox', 'aria-label': t('list.pick_all'), 'data-key': 'all', onclick: () => {
    const on = !L.rows.every((r) => L.picked.has(r.id))
    L.picked = new Map(on ? L.rows.map((r) => [r.id, r]) : [])
    paintPicked(L)
  } })
  tickAll(all, L)
  return h('table', { class: 'sheet', style: `--least:${least}px`, onkeydown: moveInRows },
    h('colgroup', {}, h('col', { style: `width:${edge}px` }), cols.map((c) => h('col', { 'data-col': c, style: wide(c) ? `width:${wide(c)}px` : null })), h('col', { style: 'width:44px' })),
    h('thead', {}, h('tr', {}, h('th', {}, all), cols.map(head), h('th', { 'aria-label': t('list.more_for_row') }))),
    h('tbody', {}, L.rows.map((r) => sheetRow(L, r, cols))),
    !L.more && L.rows.length > 1 && h('tfoot', {}, h('tr', {}, h('td'), cols.map((c, n) => h('td', { class: AMOUNTS.includes(c) ? 'num' : '' }, n === 0 ? t('list.count', { n: L.total }) : c === 'total' ? amount(L.sum) : c === 'left' ? amount(L.left) : null)), h('td'))))
}
function sheetRow(L, r, cols) {
  const on = L.picked.has(r.id)
  return h('tr', { 'data-id': r.id, 'aria-selected': on, onclick: (e) => { if (!e.target.closest('button, input') && !String(getSelection())) openRow(L, r.id) } },
    h('td', { onclick: (e) => { if (e.target.tagName !== 'INPUT') { e.stopPropagation(); pick(L, r, !L.picked.has(r.id), e) } } }, tick(L, r)),
    cols.map((c) => h('td', { class: AMOUNTS.includes(c) ? 'num' : '' }, cellOf(L, r, c))),
    h('td', {}, icoBtn('down', t('list.more_for', { number: r.number }), (e) => openMenu(e.currentTarget, rowMenu(L, r)), { class: 'go small', 'aria-haspopup': 'menu' })))
}
const tick = (L, r) => h('input', { type: 'checkbox', checked: L.picked.has(r.id), 'aria-label': t('list.pick', { number: r.number }), onclick: (e) => pick(L, r, e.target.checked, e) })
const marks = (r) => [r.files > 0 && h('span', { class: 'mark', role: 'img', 'aria-label': t('list.has_files', { n: r.files }), title: t('list.has_files', { n: r.files }) }, svg('clip', 13)), r.mailed && h('span', { class: 'mark', role: 'img', 'aria-label': t('list.mailed'), title: t('list.mailed') }, svg('mail', 13))]
const lateNote = (r) => (r.status === 'overdue' && r.late_days > 0 ? h('span', { class: 'sub late' }, t('list.late', { n: r.late_days })) : null)
function cellOf(L, r, c) {
  if (c === 'number') return h('span', { class: 'row number' }, h('button', { class: 'link no clip', type: 'button', title: r.number, onclick: () => openRow(L, r.id) }, r.number), marks(r))
  if (c === 'date') return day(r.date)
  if (c === 'customer') return h('span', { class: 'two', title: r.customer_name }, r.customer_name)
  if (c === 'status') return h('div', { class: 'state' }, state(r.status), lateNote(r))
  if (c === 'due') return h('div', { class: 'state' }, day(r.due), r.promise && r.left > 0 && h('span', { class: 'sub' }, t('list.promise', { day: shortDay(r.promise) })))
  if (c === 'total') return amount(r.total)
  if (c === 'promise') return day(r.promise)
  if (c === 'files') return r.files > 0 ? comma(r.files) : null
  if (c === 'left') return h('span', { class: r.left > 0 && r.status !== 'void' ? 'strong' : 'sub' }, amount(r.left))
  return h('span', { class: 'clip cell sub' }, c.startsWith('fields.') ? r.fields?.[c.slice(7)] : c === 'staff' ? r.staff_name : r[c])
}
function miniRow(L, r) {
  const here = L.open === r.id
  return h('div', { class: 'mini', 'data-id': r.id, 'aria-current': here ? 'true' : null, onkeydown: moveInRows, onclick: (e) => { if (!e.target.closest('button, input')) { L.pressed = true; openRow(L, r.id) } } },
    tick(L, r),
    h('button', { class: 'mini-open', type: 'button', onclick: () => { L.pressed = true; openRow(L, r.id) } },
      h('span', { class: 'row strong' }, h('span', { class: 'clip', title: r.customer_name }, r.customer_name), h('span', { class: 'num' }, amount(r.total))),
      h('span', { class: 'sub clip' }, `${r.number} · ${day(r.date)}`),
      h('span', { class: 'row states' }, state(r.status), lateNote(r), marks(r))))
}
const openRow = (L, id) => go(`${PLACES[L.kind]}/${id}`)
/** Up and down go to the same thing in the next row. */
function moveInRows(e) {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
  const row = step && e.target.closest('[data-id]')
  if (!row) return
  const next = step > 0 ? row.nextElementSibling : row.previousElementSibling
  if (!next) return
  e.preventDefault()
  next.querySelector(e.target.matches('input') ? 'input' : '.no, .mini-open')?.focus()
}
/** The edge of a column's head: dragged, it sets the width. */
function gripOf(L, c) {
  return h('span', { class: 'grip', 'aria-hidden': 'true', onclick: (e) => e.stopPropagation(), onpointerdown: (e) => {
    e.preventDefault()
    const grip = e.currentTarget, table = grip.closest('table'), col = table.querySelector(`col[data-col="${CSS.escape(c)}"]`)
    const from = e.clientX, was = grip.closest('th').offsetWidth, least = parseFloat(table.style.getPropertyValue('--least')) - was
    let now = was
    grip.setPointerCapture(e.pointerId)
    grip.onpointermove = (m) => { now = Math.max(64, Math.min(600, was + m.clientX - from)); col.style.width = `${now}px`; table.style.setProperty('--least', `${least + now}px`) }
    grip.onpointerup = grip.onpointercancel = () => {
      grip.onpointermove = grip.onpointerup = grip.onpointercancel = null
      if (now !== was) { keepLook(L.kind, { widths: { ...look(L.kind).widths, [c]: Math.round(now) } }); paintRows(L) }
    }
  } })
}
function rowMenu(L, r) {
  const at = PLACES[r.kind]
  return [
    { text: t('edit'), icon: 'pen', disabled: r.status === 'void', why: r.status === 'void' ? t('list.is_void') : null, do: () => go(`${at}/${r.id}/edit`) },
    { text: t('detail.pdf'), icon: 'pdf', do: () => savePdf({ what: 'docs', ids: [r.id], as: 'own' }) },
    { text: t('detail.mail'), icon: 'mail', do: () => openMail({ what: 'doc', id: r.id }) },
    r.kind === 'invoice' && r.left > 0 && !['void', 'written_off'].includes(r.status) && { text: t('detail.pay'), icon: 'payment', do: () => openPay(r.id) },
    { text: t('detail.copy'), icon: 'copy', do: () => openDocForm(r.kind, { copy: r.id }) },
  ]
}

// ---------- several at once ----------
/** The state of each document as it is seen, so that one changed meanwhile is left alone. */
const revsOf = (rows) => Object.fromEntries(rows.map((r) => [r.id, r.rev]))
const marked = (to) => (out) => (!out.changed ? t('list.none_changed') : out.skipped ? t(`list.marked_some.${to}`, { n: out.changed }) : t(`list.marked.${to}`, { n: out.changed }))
function pickedBar(L, beside) {
  const rows = [...L.picked.values()], ids = rows.map((r) => r.id), { kind } = L
  const send = kind === 'delivery' ? 'issued' : 'sent'
  const mark = (to) => (e) => change('docs.status', { ids, to, revs: revsOf(rows) }, marked(to), e?.currentTarget)
  const drafts = rows.some((r) => r.status === 'draft')
  const pdf = (e) => (ids.length === 1 ? savePdf({ what: 'docs', ids, as: 'own' }, e.currentTarget) : openMenu(e.currentTarget, [
    { text: t('list.pdf_one'), icon: 'pdf', do: () => savePdf({ what: 'docs', ids, as: 'own', merged: true }) },
    { text: t('list.pdf_each'), icon: 'copy', do: () => savePdf({ what: 'docs', ids, as: 'own', merged: false }) }]))
  const more = [
    beside && { text: t('list.bulk'), icon: 'pen', do: () => openBulk(L) },
    beside && { text: t('list.export'), icon: 'payment', do: () => openExport({ what: kind, list: { kind, ids } }) },
    kind === 'quote' && { text: t('detail.accept'), icon: 'check', do: mark('accepted') },
    kind === 'quote' && { text: t('detail.decline'), icon: 'x', do: mark('declined') }, (beside || kind === 'quote') && 'line',
    { text: t('delete'), icon: 'trash', danger: true, do: () => removeDocs(kind, rows) }]
  return h('div', { class: 'picked' + (beside ? ' tight' : ''), role: 'toolbar', 'aria-label': t('list.picked', { n: ids.length }) },
    btn(t(`list.mark.${send}`), mark(send), 'small', { disabled: !drafts, title: drafts ? null : t('list.no_drafts') }),
    btn([svg('pdf'), t('detail.pdf')], pdf, 'small', { 'data-key': 'pdf', 'aria-haspopup': ids.length > 1 ? 'menu' : null }),
    !beside && btn(t('list.bulk'), () => openBulk(L), 'small'),
    !beside && btn(t('list.export'), () => openExport({ what: kind, list: { kind, ids } }), 'small'),
    icoBtn('more', t('more'), (e) => openMenu(e.currentTarget, more), { class: 'line', 'aria-haspopup': 'menu' }),
    h('span', { class: 'gap' }),
    h('span', { class: 'picked-sum' }, h('b', {}, t('list.picked', { n: ids.length })), !beside && h('span', { class: 'num' }, money(rows.reduce((n, r) => n + r.total, 0)))),
    icoBtn('x', t('list.unpick'), () => unpick(L)))
}
addEventListener('keydown', (e) => {
  const L = LISTS[KINDS[U.at.split('/')[0]]]
  if (!L || OVER.length || e.defaultPrevented || e.isComposing || !byId('list-side') || typing(document.activeElement)) return
  if (e.key === 'Escape' && L.picked.size) { e.preventDefault(); unpick(L) }
  if (e.key === 'ArrowDown' && document.activeElement === document.body) { e.preventDefault(); document.querySelector('#list-scroll .no, #list-scroll [aria-current] .mini-open')?.focus() }
})

/** Asks and deletes. What a payment holds on to stays, and the payments are shown. */
async function removeDocs(kind, rows) {
  const one = rows.length === 1
  if (one) {
    const now = await work(() => call('docs.get', { id: rows[0].id }))
    if (!now) return false
    if (now.why.delete) return showBlocked([{ number: now.number, payments: now.payments.map((p) => ({ id: p.payment, number: p.number })) }])
  }
  if (!(await confirmAsk(one ? t('list.delete_one', { number: rows[0].number }) : t(`list.delete_many.${kind}`, { n: rows.length }), t('list.delete_body'), t('delete'), true))) return false
  return work(async () => {
    const { deleted, blocked } = await call('docs.delete', { ids: rows.map((r) => r.id) })
    for (const r of rows) if (!blocked.some((b) => b.id === r.id)) LISTS[kind].picked.delete(r.id)
    const gone = blocked.every((b) => b.id !== LISTS[kind].open) && rows.some((r) => r.id === LISTS[kind].open)
    if (gone && U.at.includes('/')) { await load(); go(PLACES[kind], { force: true, instead: true }) } else await refresh()
    if (deleted) say(t('list.deleted', { n: deleted }))
    if (blocked.length) showBlocked(blocked)
    return true
  })
}
function showBlocked(blocked) {
  const d = openDialog(t('list.blocked'), h('div', { class: 'stack' }, h('p', {}, t('list.blocked_body')),
    h('ul', { class: 'plain-list' }, blocked.map((b) => h('li', {}, h('b', {}, b.number), h('span', { class: 'row wrap' }, b.payments.map((p) => link(p.number, () => { d.close(); go(`payments/${p.id}`) })))))))
    , [h('span', { class: 'gap' }), btn(t('close'), () => d.close(), 'fill')], { width: 440 })
}

/**
 * A dialog with fields. `draw(problems)` gives them; `save()` does the work and gives { problems } when a value does not hold.
 * What it throws is said in the dialog, where the person is.
 */
function askDialog(title, draw, saveText, save, o = {}) {
  let changed = false, problems = {}, said = null
  const fields = h('div', { class: 'ask', oninput: () => { changed = true }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.matches('input:not([type=checkbox], [role=combobox])')) { e.preventDefault(); press() } } })
  const paint = () => fields.replaceChildren(...[draw(problems, paint), said && h('p', { class: 'bad', role: 'alert' }, said)].flat().filter(Boolean))
  const button = btn(saveText, () => press(), 'fill', { id: 'dialog-save' })
  const press = () => work(async () => {
    problems = {}
    said = null
    try {
      const out = await save()
      if (out?.problems) { for (const p of out.problems) problems[p.field] ??= t(p.key, p.vars); return repaint() }
    } catch (e) { said = errorText(e); return repaint() }
    changed = false
    d.close()
    await refresh()
  }, button)
  const repaint = () => { drawAround(paint); fields.querySelector('[aria-invalid]')?.focus() }
  paint()
  const d = openDialog(title, fields, [o.foot?.(() => d), h('span', { class: 'gap' }), btn(t('cancel'), async () => { if (await mayLose({ holds: () => changed })) d.close() }, 'quiet'), button], { width: 480, holds: () => changed, ...o })
  return d
}
const must = (field, text) => ({ problems: [{ field, key: text }] })

/** One field of every document that is ticked. */
function openBulk(L) {
  const { kind } = L, ids = [...L.picked.keys()]
  const fields = ['staff', ...(kind === 'delivery' ? [] : ['due']), 'ref', ...(kind === 'invoice' ? ['order_no'] : []), 'notes', ...(kind === 'delivery' ? [] : ['terms_text']), ...S.settings.fields[kind].map((f) => `fields.${f.name}`)]
  const v = { field: fields[0], value: '' }
  const control = () => {
    const on = (e) => { v.value = e.target.value }
    if (v.field === 'staff') return select([['', t('list.no_staff')], ...S.staff.filter((s) => !s.hidden).map((s) => [String(s.id), s.name])], v.value, (x) => { v.value = x })
    if (v.field === 'due') return h('input', { type: 'date', value: v.value, oninput: on })
    if (['notes', 'terms_text'].includes(v.field)) return h('textarea', { rows: 4, value: v.value, oninput: on })
    return h('input', { value: v.value, oninput: on })
  }
  askDialog(t('list.bulk_title', { n: ids.length }), (bad, paint) => [
    field(t('list.bulk_field'), select(fields.map((f) => [f, colName(kind, f)]), v.field, (x) => { v.field = x; v.value = ''; paint() })),
    field(t('list.bulk_value'), control(), { error: bad.value })],
  t('list.bulk_save'), async () => {
    const out = await call('docs.bulk', { ids, revs: revsOf([...L.picked.values()]), field: v.field, value: v.field === 'staff' ? Number(v.value) || null : v.value })
    sayDone(!out.changed ? t('list.none_changed') : out.skipped ? t('list.bulk_some', { n: out.changed, skipped: out.skipped }) : t('list.bulk_done', { n: out.changed }), out.undo)
  })
}

// ---------- views ----------
function openViews(at, L) {
  const { kind } = L
  const starred = (view) => S.stars.some((s) => s.kind === kind && s.view === view)
  let q = ''
  const box = h('div', { class: 'views' })
  const row = (view, own) => {
    const name = viewName(kind, view), on = starred(view)
    return h('div', { class: 'view-row' },
      h('button', { class: 'pick', type: 'button', role: 'menuitemradio', 'aria-checked': L.view === view, onclick: () => { me.close(); L.view === view && !isNarrowed(L) ? null : showView(L, view) } }, h('span', { class: 'gap clip' }, name), L.view === view && svg('check', 14)),
      own && icoBtn('pen', t('list.view_edit', { name }), () => { me.close(); openView(L, own) }, { class: 'small' }),
      icoBtn('star', t(on ? 'list.unstar' : 'list.star', { name }), () => star(view, !on), { class: 'small star', 'aria-pressed': on }))
  }
  const paint = () => {
    const named = (view) => viewName(kind, view).toLocaleLowerCase(lang).includes(q.trim().toLocaleLowerCase(lang))
    const own = S.views.filter((v) => v.kind === kind), all = [...VIEWS[kind], ...own.map((v) => `v${v.id}`)]
    const group = (title, views) => views.length > 0 && [h('p', { class: 'menu-title' }, title), views.map((v) => row(v, own.find((o) => `v${o.id}` === v)))]
    const stars = all.filter((v) => starred(v) && named(v)), has = (v) => named(v) && !starred(v)
    const parts = [group(t('list.starred'), stars), group(t('list.own_views'), all.filter((v) => v.startsWith('v') && own.some((o) => `v${o.id}` === v) && has(v))), group(t('list.views'), VIEWS[kind].filter(has))]
    box.replaceChildren(...(parts.some(Boolean) ? parts.flat(Infinity).filter(Boolean) : [h('p', { class: 'menu-title' }, t('list.no_view'))]))
  }
  const star = async (view, on) => {
    try { await call('views.star', { kind, view, on }) } catch (e) { return sayError(e) }
    S.stars = on ? [...S.stars, { kind, view }] : S.stars.filter((s) => !(s.kind === kind && s.view === view))
    paint()
    ;[...box.querySelectorAll('.star')].find((b) => b.getAttribute('aria-label') === t(on ? 'list.unstar' : 'list.star', { name: viewName(kind, view) }))?.focus()
  }
  paint()
  const me = openMenu(at, [h('div', { class: 'view-find' }, h('input', { 'aria-label': t('list.find_view'), placeholder: t('list.find_view'), oninput: (e) => { q = e.target.value; paint() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) box.querySelector('.pick')?.click() } })), box, 'line',
    { text: t('list.view_new'), icon: 'plus', do: () => openView(L) }])
}
const showView = (L, view) => relist(L, { view, filter: {}, q: '' })

const RULES = { number: 'text', ref: 'text', order_no: 'text', customer: 'customer', status: 'status', date: 'date', due: 'date', item: 'text', total: 'amount', left: 'amount', staff: 'staff' }
const OPS = { text: ['has', 'is', 'not', 'empty'], customer: ['is', 'not'], status: ['is', 'not'], staff: ['is', 'not', 'empty'], date: ['is', 'from', 'to', 'empty'], amount: ['is', 'from', 'to'] }
const ruleType = (f) => (f.startsWith('fields.') ? 'text' : RULES[f])
const ruleFields = (kind) => [...Object.keys(RULES).filter((f) => !(f === 'order_no' && kind !== 'invoice') && !(f === 'left' && kind !== 'invoice') && !(f === 'due' && kind === 'delivery')), ...S.settings.fields[kind].map((f) => `fields.${f.name}`)]
const statuses = (kind) => VIEWS[kind].filter((v) => !GATHER.includes(v)).map((s) => [s, t(`st.${s}`)])
/** A field for a customer already kept. `value` is its id. */
function customerField(id, name, onpick, extra = {}) {
  return combo({ value: name ?? '', label: t('list.col.customer'), extra, ontype: () => onpick(null, ''),
    load: async (q) => (await call('customers.list', { q, hidden: false, sort: 'display', desc: false, offset: 0, limit: 20 })).rows.map((c) => ({ id: c.id, name: c.display, sub: c.company !== c.display ? c.company : '' })),
    onpick: (c) => onpick(c.id, c.name) })
}
/** Up to five conditions that all hold, and the columns to show. */
function openView(L, own) {
  const { kind } = L
  const v = structuredClone(own ?? { kind, name: '', rules: [{ field: 'status', op: 'is', value: 'draft' }], columns: [] })
  const first = (f) => ({ status: 'draft', staff: String(S.staff[0]?.id ?? '') })[ruleType(f)] ?? ''
  const names = {}
  const value = (r, n) => {
    const type = ruleType(r.field), extra = { 'aria-label': t('list.rule_value', { n: n + 1 }) }
    if (r.op === 'empty') return h('span')
    if (type === 'status') return select(statuses(kind), r.value, (x) => { r.value = x }, extra)
    if (type === 'staff') return select(S.staff.map((s) => [String(s.id), s.name]), String(r.value), (x) => { r.value = Number(x) }, extra)
    if (type === 'customer') return customerField(r.value, names[r.value] ?? r.name, (id, name) => { r.value = id ?? ''; if (id) names[id] = name }, extra)
    if (type === 'date') return h('input', { type: 'date', value: r.value, ...extra, oninput: (e) => { r.value = e.target.value } })
    if (type === 'amount') return number(r.value, (x) => { r.value = x }, extra)
    return h('input', { value: r.value, ...extra, oninput: (e) => { r.value = e.target.value } })
  }
  const columns = columnPicker(kind, v.columns.length ? v.columns : COLS[kind])
  const show = () => askDialog(t(own ? 'list.view_change' : 'list.view_new'), (bad, paint) => [
    field(t('list.view_name'), h('input', { value: v.name, maxlength: 60, oninput: (e) => { v.name = e.target.value } }), { need: true, error: bad.name }),
    h('h3', {}, t('list.rules')),
    h('div', { class: 'stack' }, v.rules.map((r, n) => h('div', { class: 'rule' },
      select(ruleFields(kind).map((f) => [f, colName(kind, f)]), r.field, (x) => { Object.assign(r, { field: x, op: OPS[ruleType(x)][0], value: first(x) }); paint() }, { 'aria-label': t('list.rule_field', { n: n + 1 }) }),
      select(OPS[ruleType(r.field)].map((o) => [o, t(`list.op.${ruleType(r.field)}.${o}`)]), r.op, (x) => { r.op = x; paint() }, { 'aria-label': t('list.rule_op', { n: n + 1 }) }),
      value(r, n), icoBtn('x', t('list.rule_remove', { n: n + 1 }), () => { v.rules.splice(n, 1); paint() }))), bad.rules && h('p', { class: 'bad', role: 'alert' }, bad.rules),
    h('div', {}, btn([svg('plus'), t('list.rule_add')], () => { v.rules.push({ field: 'number', op: 'has', value: '' }); paint() }, 'small', { disabled: v.rules.length >= 5, title: v.rules.length >= 5 ? t('list.rule_most') : null }))),
    h('h3', {}, t('list.columns')), columns],
  t('save'), async () => {
    if (!v.name.trim()) return must('name', 'list.name_needed')
    if (!v.rules.length || v.rules.some((r) => r.op !== 'empty' && String(r.value ?? '') === '')) return must('rules', 'list.rules_needed')
    const out = await call('views.save', { view: { ...v, name: v.name.trim(), rules: v.rules.map(({ field, op, value }) => ({ field, op, value: op === 'empty' ? '' : value })), columns: columns.value() } })
    if (!out.ok) return out
    Object.assign(L, { view: `v${out.id}`, filter: {}, q: '', top: 0 })
    L.picked.clear()
  }, { width: 600, foot: (d) => own && btn(t('list.view_delete'), () => {
    d().close()
    if (L.view === `v${own.id}`) L.view = 'all'
    change('views.delete', { id: own.id }, t('list.view_deleted'))
  }, 'quiet danger') })
  const unknown = v.rules.filter((r) => r.field === 'customer' && r.value)
  if (!unknown.length) return show()
  Promise.all(unknown.map(async (r) => { names[r.value] = (await call('customers.get', { id: Number(r.value) })).display })).catch((e) => console.error(e)).then(show)
}

// ---------- columns ----------
/** Ticks for the columns and arrows for their order. `el.value()` gives the keys. */
function columnPicker(kind, now) {
  let list = now.map((key) => ({ key, on: true }))
  const box = h('div', { class: 'cols' })
  const move = (n, by) => { const [c] = list.splice(n, 1); list.splice(n + by, 0, c); paint(); box.children[n + by].querySelectorAll('.icon')[by < 0 ? 0 : 1].focus(); box.dispatchEvent(new Event('input', { bubbles: true })) }
  const paint = () => box.replaceChildren(...list.map((c, n) => h('div', { class: 'row' },
    h('label', { class: 'check gap' }, h('input', { type: 'checkbox', checked: c.on, disabled: c.key === 'number', onchange: (e) => { c.on = e.target.checked } }), colName(kind, c.key)),
    icoBtn('down', t('list.col_up', { name: colName(kind, c.key) }), () => move(n, -1), { class: 'small flip', disabled: n === 0 }), icoBtn('down', t('list.col_down', { name: colName(kind, c.key) }), () => move(n, 1), { class: 'small', disabled: n === list.length - 1 }))))
  paint()
  call('docs.columns', { kind }).then(({ columns }) => { list = [...list.filter((c) => columns.some((x) => x.key === c.key)), ...columns.filter((x) => !list.some((c) => c.key === x.key)).map((x) => ({ key: x.key, on: false }))]; paint() }, sayError)
  box.value = () => list.filter((c) => c.on).map((c) => c.key)
  return box
}
function openColumns(L) {
  const own = ownView(L), { kind } = L
  const picker = columnPicker(kind, own?.columns?.length ? own.columns : look(kind).cols?.length ? look(kind).cols : COLS[kind])
  askDialog(t('list.columns'), () => [picker], t('save'), async () => {
    if (own?.columns?.length) await call('views.save', { view: { ...own, columns: picker.value() } })
    else keepLook(kind, { cols: picker.value() })
  }, { width: 380, foot: (d) => btn(t('list.columns_back'), () => { d().close(); keepLook(kind, { cols: [] }); redrawList(L) }, 'quiet') })
}

// ---------- looking closely ----------
function openSearch(L) {
  const { kind } = L, f = structuredClone(L.filter)
  let customer = f.customer ? L.customer : null
  const text = (key) => h('input', { value: f[key] ?? '', oninput: (e) => { f[key] = e.target.value } })
  const range = (a, b, make, name) => h('div', { class: 'range' }, make(a, t('list.from_of', { name })), h('span', { class: 'sub' }, '~'), make(b, t('list.to_of', { name })))
  const date = (key, label) => h('input', { type: 'date', 'aria-label': label, value: f[key] ?? '', oninput: (e) => { f[key] = e.target.value } })
  const sum = (key, label) => number(f[key] ?? '', (x) => { f[key] = x }, { 'aria-label': label })
  f.status ??= []
  askDialog(t('list.search'), () => [
    field(t('list.col.number'), text('number')), field(t('list.col.ref'), text('ref')), kind === 'invoice' && field(t('list.col.order_no'), text('order_no')),
    field(t('list.col.date'), range('from', 'to', date, t('list.col.date'))),
    kind !== 'delivery' && field(colName(kind, 'due'), range('due_from', 'due_to', date, colName(kind, 'due'))),
    h('div', { class: 'field' }, h('span', { class: 'label' }, t('list.col.status')), h('div', { class: 'row wrap checks', role: 'group', 'aria-label': t('list.col.status') }, statuses(kind).map(([s, name]) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: f.status.includes(s), onchange: (e) => { f.status = e.target.checked ? [...f.status, s] : f.status.filter((x) => x !== s) } }), name)))),
    field(t('list.item_name'), text('item')), field(t('list.col.total'), range('min', 'max', sum, t('list.col.total'))),
    field(t('list.col.customer'), customerField(f.customer, customer?.name, (id, name) => { f.customer = id; customer = id ? { id, name } : null })),
    S.staff.length > 0 && field(t('list.col.staff'), select([['', t('list.any')], ...S.staff.map((s) => [String(s.id), s.name])], String(f.staff ?? ''), (x) => { f.staff = Number(x) || null })),
    S.taxes.length > 0 && field(t('list.tax'), select([['', t('list.any')], ...S.taxes.map((x) => [String(x.id), `${x.name} ${x.rate}%`])], String(f.tax ?? ''), (x) => { f.tax = Number(x) || null }))],
  t('list.search_go'), async () => {
    const filter = Object.fromEntries(Object.entries(f).filter(([, x]) => (Array.isArray(x) ? x.length : x != null && x !== '')))
    const was = { filter: L.filter, view: L.view, q: L.q, customer: L.customer }
    Object.assign(L, { filter, q: '', top: 0, customer })
    try { await readList(L) } catch (e) { Object.assign(L, was); throw e }
    L.picked.clear()
    redrawList(L)
  }, { width: 560 })
}
/** What narrows the list, each with a way to drop it. */
function chips(L) {
  const { filter: f, kind } = L
  const span = (a, b, show) => (a && b ? (a === b ? show(a) : `${show(a)} ~ ${show(b)}`) : a ? t('list.since', { v: show(a) }) : t('list.until', { v: show(b) }))
  const all = [
    L.q && [`‘${L.q}’`, () => { L.q = '' }],
    f.number && [`${t('list.col.number')}: ${f.number}`, 'number'], f.ref && [`${t('list.col.ref')}: ${f.ref}`, 'ref'], f.order_no && [`${t('list.col.order_no')}: ${f.order_no}`, 'order_no'],
    (f.from || f.to) && [`${t('list.col.date')}: ${span(f.from, f.to, day)}`, 'from', 'to'], (f.due_from || f.due_to) && [`${colName(kind, 'due')}: ${span(f.due_from, f.due_to, day)}`, 'due_from', 'due_to'],
    f.status && [f.status.map((s) => t(`st.${s}`)).join(', '), 'status'], f.item && [`${t('nav.items')}: ${f.item}`, 'item'],
    (f.min || f.max) && [`${t('list.col.total')}: ${f.min && f.max ? span(f.min, f.max, shown) : f.min ? t('list.least', { v: shown(f.min) }) : t('list.most', { v: shown(f.max) })}`, 'min', 'max'], f.customer && [L.customer?.name, 'customer'],
    f.staff && [`${t('list.col.staff')}: ${S.staff.find((s) => s.id === f.staff)?.name ?? ''}`, 'staff'], f.tax && [S.taxes.find((x) => x.id === f.tax)?.name, 'tax'],
  ].filter(Boolean)
  if (!all.length) return null
  const drop = (keys) => { if (typeof keys[0] === 'function') keys[0](); else { L.filter = { ...f }; for (const k of keys) delete L.filter[k] } relist(L) }
  return h('div', { class: 'chips' }, all.map(([text, ...keys]) => h('span', { class: 'chip' }, h('span', { class: 'clip' }, text), icoBtn('x', t('list.drop', { what: text }), () => drop(keys)))),
    all.length > 1 && link(t('list.drop_all'), () => relist(L, { q: '', filter: {} })))
}
function emptyList(L, beside) {
  const { kind } = L, at = PLACES[kind]
  if (S.counts[kind] > 0) return h('div', { class: 'empty' }, h('p', {}, t('list.nothing')), (isNarrowed(L) || L.view !== 'all') && btn(t('list.drop_all'), () => showView(L, 'all')))
  return h('div', { class: 'empty' }, svg(kind, 32), h('p', {}, t(`list.empty.${kind}`)), !beside && h('div', { class: 'row wrap' }, btn(t(`new.${at}`), () => go(`${at}/new`)), btn(t('read'), () => go('read'), 'quiet')))
}

// ---------- what is still to come in ----------
const SUM = { now: null, rev: null }
async function readSummary() { const rev = S.rev; Object.assign(SUM, { now: await call('summary'), rev }) }
function sumBand(s) {
  const cell = (name, n, cls, filter) => h('button', { class: `sum-cell ${cls}`, type: 'button', onclick: () => openList('invoice', filter) }, h('span', {}, name), h('b', {}, money(n)))
  const part = (n, cls) => n > 0 && h('i', { class: cls, style: `width:${(n / s.receivable) * 100}%` })
  return h('section', { class: 'sum', 'aria-label': t('home.summary') },
    h('div', { class: 'sum-line' }, cell(t('home.receivable'), s.receivable, 'first', { view: 'unpaid' }), cell(t('home.overdue'), s.overdue, s.overdue > 0 ? 'late' : '', { view: 'overdue' }),
      cell(t('home.today'), s.today, s.today > 0 ? 'today' : '', { view: 'today' }), cell(t('home.soon'), s.soon, '', { view: 'soon' }),
      h('span', { class: 'gap' }), h('div', { class: 'sum-cell' }, h('span', {}, t('home.days')), h('b', {}, s.days == null ? '–' : t('home.n_days', { n: s.days })))),
    s.receivable > 0 && h('div', { class: 'sum-bar', 'aria-hidden': 'true' }, part(s.overdue, 'late'), part(s.today, 'today'), part(s.soon, 'soon')))
}

// ---------- home ----------
const HOME = { data: null }
async function readHome() {
  const data = await call('home')
  if (!data.todo.length) data.waiting = (await call('docs.list', { kind: 'quote', view: 'sent', q: '', filter: {}, sort: 'date', desc: true, offset: 0, limit: 1 })).total
  HOME.data = data
}
SCREENS.home = {
  async draw(parts, box) {
    if (S.empty) return box.append(welcome())
    const mine = here(), done = waitingIn(box)
    try { await readHome() } finally { done() }
    if (mine()) box.replaceChildren(homePage())
  },
  async reload() {
    if (!S.empty) await readHome()
    return () => put('page', S.empty ? welcome() : homePage())
  },
}
const FLOW = '<svg class="flow" viewBox="0 0 560 170" fill="none" aria-hidden="true"><g stroke="var(--ink2)" stroke-width="1.5"><path d="M24 34h118a10 10 0 0 1 10 10v64a10 10 0 0 1-10 10H62l-20 18v-18H24a10 10 0 0 1-10-10V44a10 10 0 0 1 10-10z" fill="var(--panel)"/><path d="M32 56h70M32 74h98M32 92h52" stroke-linecap="round"/></g><path d="M112 56h20M94 92h26" stroke="var(--act)" stroke-width="5" stroke-linecap="round"/><path d="M172 78h26m-7-7 7 7-7 7" stroke="var(--act)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><g stroke="var(--ink2)" stroke-width="1.5"><path d="M222 20h84l24 24v106a6 6 0 0 1-6 6H222a6 6 0 0 1-6-6V26a6 6 0 0 1 6-6z" fill="var(--panel)"/><path d="M306 20v24h24"/><path d="M232 48h40M232 74h82M232 90h82M232 106h82" stroke-linecap="round"/></g><rect x="274" y="124" width="42" height="14" rx="3" fill="var(--act)"/><path d="M350 78h26m-7-7 7 7-7 7" stroke="var(--act)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><g stroke="var(--ink2)" stroke-width="1.5"><rect x="396" y="36" width="150" height="98" rx="10" fill="var(--panel)"/><path d="M396 62h150M412 82h56M412 98h40M412 114h48" stroke-linecap="round"/></g><circle cx="514" cy="100" r="19" fill="var(--st-good)"/><path d="m506 100 6 6 11-12" stroke="var(--panel)" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/></svg>'
function welcome() {
  const flow = h('div', { class: 'flow-box' })
  flow.innerHTML = FLOW
  return h('div', { class: 'scroll' }, h('div', { class: 'welcome' }, h('h1', {}, t('home.welcome')), flow,
    h('div', { class: 'row wrap' }, btn([svg('text'), t('read')], () => go('read'), 'fill', { id: 'start-read' }), btn(t('home.start_blank'), () => openDocForm('quote', {}), '', { id: 'start-blank' })),
    S.sample_ok && link(t('home.start_sample'), () => loadSample(), { id: 'start-sample' })))
}
function homePage() {
  const { summary, todo, todo_n, recent, month, waiting } = HOME.data
  const most = Math.max(month.billed, month.received, 1)
  const line = (name, n, color) => h('div', {}, h('div', { class: 'row between' }, h('span', {}, name), h('b', { class: 'num' }, money(n))), h('div', { class: 'bar', style: `width:${Math.max(n, 0) / most * 100}%;margin-top:4px;background:var(--st-${color})` }))
  return h('div', { class: 'scroll pad', id: 'home-scroll' }, h('div', { class: 'home' }, sumBand(summary),
    h('section', {}, h('div', { class: 'section-head' }, h('h2', {}, t('home.todo')), todo_n > 6 && link(t('home.all', { n: todo_n }), () => go('todos'))),
      todo.length ? h('div', { class: 'todo' }, todo.slice(0, 6).map(todoRow)) : h('p', { class: 'sub calm' }, t(summary.overdue_n === 0 && waiting === 0 ? 'home.clear' : 'home.no_todo'))),
    h('div', { class: 'home-two' },
      h('section', {}, h('div', { class: 'section-head' }, h('h2', {}, t('home.recent'))), h('div', { class: 'todo' }, recent.map((r) => h('button', { class: 'todo-row recent', type: 'button', onclick: () => go(`${PLACES[r.kind]}/${r.id}`) },
        svg(r.kind), h('span', { class: 'row' }, h('span', { class: 'clip', title: r.customer_name }, r.customer_name), h('span', { class: 'sub number' }, r.number)), h('span', { class: 'num' }, amount(r.total)), state(r.status))))),
      h('section', {}, h('div', { class: 'section-head' }, h('h2', {}, t('home.month'))), h('div', { class: 'stack month' }, line(t('home.billed'), month.billed, 'sent'), line(t('home.received'), month.received, 'good'))))))
}
const TODO_ICON = { overdue: 'alarm', slower: 'alarm', slow: 'customer', today: 'clock', expiring: 'quote', accepted: 'quote', deliveries: 'delivery' }
function todoRow(d) {
  const sub = [d.kind === 'overdue' || d.kind === 'slower' ? d.number : ['today', 'accepted', 'deliveries', 'expiring'].includes(d.kind) ? [d.customer_name, d.number].filter(Boolean).join(' ') : null,
    ['overdue', 'slower'].includes(d.kind) && d.more_days > 0 && t('home.do.more_days', { n: d.more_days })].filter(Boolean).join(' · ')
  return h('button', { class: 'todo-row' + (['overdue', 'slower'].includes(d.kind) ? ' late' : ''), type: 'button', onclick: () => go(d.target) },
    svg(TODO_ICON[d.kind]), h('span', {}, h('b', { class: 'strong' }, t(`home.do.${['overdue', 'slower'].includes(d.kind) ? (d.n > 1 ? 'late_many' : 'late') : d.kind}`, { name: d.customer_name, days: d.days, n: d.n })), ' ', h('span', { class: 'sub' }, sub)), h('span', { class: 'num strong' }, money(d.amount)), svg('right', 14))
}
SCREENS.todos = {
  async draw(parts, box) {
    const mine = here(), done = waitingIn(box)
    let todo
    try { ({ todo } = await call('todos')) } finally { done() }
    if (mine()) box.replaceChildren(...todosPage(todo))
  },
  async reload() { const { todo } = await call('todos'); return () => put('page', todosPage(todo)) },
}
const todosPage = (todo) => [h('div', { class: 'page-head under' }, icoBtn('left', t('list.to_home'), () => go('home')), h('h1', {}, t('home.todo')), todo.length > 0 && h('span', { class: 'sub' }, comma(todo.length))),
  h('div', { class: 'scroll pad', id: 'todo-scroll' }, h('div', { class: 'home' }, todo.length ? h('div', { class: 'todo' }, todo.map(todoRow)) : h('p', { class: 'sub calm' }, t('home.no_todo'))))]

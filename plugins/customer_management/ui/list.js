// The page of deals, contacts and companies: saved views, tools, choosing several, and the table. The board is in board.js.
const LISTS = {}
/** What only the screen knows about a list. `drafts` holds what was changed in a view and not saved, by the view's id. */
const listOf = (kind) => (LISTS[kind] ??= { view: null, q: '', page: 0, size: 50, drafts: {}, chips: [], picked: new Set(), show: {}, numbers: false })
const SHAPE = ['filter', 'sort', 'columns', 'pins', 'layout']
const shapeIn = (from) => Object.fromEntries(SHAPE.map((k) => [k, from[k]]))
/** The same text for the same content, whatever the order of the keys. */
const print = (x) => JSON.stringify(x, (_, v) => (v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1))) : v))
const viewOf = (kind) => S.views[kind].find((v) => v.id === listOf(kind).view) ?? S.views[kind][0]
const viewName = (v) => v.name || t(`view.${v.builtin}`)
const shapeOf = (kind) => { const v = viewOf(kind); return { ...shapeIn(v), ...listOf(kind).drafts[v.id] } }
const cleanShape = (shape) => ({ ...shapeIn(shape), filter: cleanFilter(shape.filter) })
const isChanged = (kind) => print(cleanShape(shapeOf(kind))) !== print(cleanShape(viewOf(kind)))
const isNarrowed = (kind) => !!listOf(kind).q.trim() || condCount(cleanFilter(shapeOf(kind).filter)) > 0

/** Changes the open view on the screen only. `typing` leaves the tools and panels as they are, so that no letter is lost. */
function change(kind, patch, { typing = false } = {}) {
  const l = listOf(kind)
  const v = viewOf(kind)
  l.drafts[v.id] = { ...l.drafts[v.id], ...patch }
  if (print(shapeOf(kind)) === print(shapeIn(v))) delete l.drafts[v.id]
  if (patch.filter || patch.sort) toFirstPage(kind)
  return typing ? refind(kind) : reload()
}
function toFirstPage(kind) {
  Object.assign(listOf(kind), { page: 0, show: {} })
  byId('sheet')?.scrollTo(0, 0)
}
function clearNarrowing(kind) {
  listOf(kind).q = ''
  if (byId('q')) { byId('q').value = ''; TYPED.field = null }
  change(kind, { filter: { quick: [], any: [] } })
}

// ---------- reading ----------
function asked(kind) {
  const l = listOf(kind)
  const shape = shapeOf(kind)
  const base = { q: l.q.trim(), filter: cleanFilter(shape.filter) }
  if (kind === 'deal' && shape.layout === 'board') return { board: { ...base, sort: boardSort(shape), show: l.show }, numbers: l.numbers }
  return { list: { kind, ...base, sort: shape.sort.filter((s) => s.key !== 'pos'), page: l.page, size: l.size }, numbers: kind === 'deal' && l.numbers }
}
async function loadList(kind) {
  const want = asked(kind)
  const args = want.board ?? want.list
  const [data, numbers] = await Promise.all([call(want.board ? 'board' : 'list', args), want.numbers && call('numbers', { q: args.q, filter: args.filter })])
  const last = Math.max(0, Math.ceil(data.total / listOf(kind).size) - 1)
  if (want.list?.page > last) { listOf(kind).page = last; return loadList(kind) }
  return { ...data, want: print(want), board: !!want.board, numbers }
}
let finding = 0
/** Reads the list again and leaves the field the person types in alone. */
async function refind(kind) {
  const mine = ++finding
  try {
    const data = await loadList(kind)
    if (mine !== finding || G.page !== kind || !byId('results')) return
    shown.page = data
    byId('views').replaceWith(viewBar(kind))
    if (!byId('tools').contains(document.activeElement)) byId('tools').replaceWith(toolBar(kind))
    put('results', results(kind, data))
  } catch (e) { sayError(e) }
}
for (const kind of ['deal', 'contact', 'company']) PAGES[kind] = { fixed: true, load: () => loadList(kind), draw: (_, data) => drawList(kind, data) }
function drawList(kind, data) {
  if (data.want !== print(asked(kind))) setTimeout(() => refind(kind))
  return [viewBar(kind), toolBar(kind), h('div', { id: 'results' }, results(kind, data))]
}
function results(kind, data) {
  const l = listOf(kind)
  const there = new Set(data.ids)
  l.picked = new Set([...l.picked].filter((id) => there.has(id)))
  const above = [data.numbers && numberStrip(data.numbers), l.picked.size > 0 && pickedBar(kind, data)]
  if (!data.total && isNarrowed(kind)) above.push(nothing(t(`list.no_match.${kind}`), null, btn(t('filter.clear'), () => clearNarrowing(kind))))
  else if (!data.total && !data.board) above.push(nothing(t(`list.empty.${kind}`), null, btn(t(`list.add.${kind}`), () => openCreate(kind), 'accent'), btn(t('do.import'), () => go('import', { what: kind }))))
  else return [...above, data.board ? boardView(data) : [sheet(kind, data), footBar(kind, data)]]
  return data.board ? above : [...above, footBar(kind, data)]
}
function numberStrip(n) {
  const cell = (name, value, under) => h('div', {}, h('span', { class: 'hint' }, t(`board.sum_${name}`)), h('b', {}, value), h('span', { class: 'hint num' }, under))
  const sum = (name) => cell(name, money(n[name].sum), t('board.mean', { value: money(n[name].mean) }))
  return h('div', { class: 'numbers' }, ['all', 'weighted', 'open', 'won', 'fresh'].map(sum), cell('days', n.days.mean == null ? t('none') : t('days', { n: n.days.mean }), t('list.count.deal', { n: n.days.n })))
}

// ---------- saved views ----------
function viewBar(kind) {
  const open = viewOf(kind)
  const changed = isChanged(kind)
  const tab = (v) => h('span', { class: 'view', role: 'presentation', 'data-view': v.id },
    h('button', { type: 'button', role: 'tab', 'aria-selected': v === open, onclick: () => openView(kind, v.id) }, h('span', { class: 'cut' }, viewName(v)), v === open && changed && h('span', { class: 'dot', role: 'img', 'aria-label': t('view.changed'), title: t('view.changed') })),
    v === open && icoBtn('dots', t('view.menu', { name: viewName(v) }), (e) => viewMenu(e.currentTarget, kind, v), { class: 'small', id: 'view-menu' }))
  const tabs = h('div', { role: 'tablist', 'aria-label': t('view.label'), id: 'view-tabs' }, S.views[kind].map(tab))
  dragSort(tabs, { item: '.view', grip: '[role=tab]', axis: 'x', done: (nodes) => orderViews(kind, nodes.map((n) => Number(n.dataset.view))) })
  return h('div', { class: 'views', id: 'views' }, tabs, icoBtn('plus', t('view.new'), (e) => newView(e.currentTarget, kind), { class: 'small', id: 'view-new' }), h('span', { class: 'gap' }),
    changed && [btn(t('view.revert'), () => revertView(kind), 'quiet small', { id: 'view-revert' }), btn(t('do.save'), () => saveView(kind, open, shapeOf(kind)), 'small', { id: 'view-save', 'aria-label': t('view.save') })],
    btn([svg('plus', 15), t(`list.add.${kind}`)], () => openCreate(kind), 'accent small', { id: 'add' }))
}
function openView(kind, id) {
  const l = listOf(kind)
  if (viewOf(kind).id === id) return
  Object.assign(l, { view: id, chips: [], picked: new Set() })
  toFirstPage(kind)
  reload()
}
function revertView(kind) {
  delete listOf(kind).drafts[viewOf(kind).id]
  toFirstPage(kind)
  reload()
}
/** Saves a view that is there, or with `v` null a new one, and opens it. `S` learns it at once: the page is read before the new `boot` is. */
async function saveView(kind, v, shape, name = v?.name) {
  const l = listOf(kind)
  const body = cleanShape(shape)
  const from = viewOf(kind).id
  const done = await run(async () => {
    const { id } = await call('view.save', { ...(v && { id: v.id }), kind, ...(name && { name }), ...body })
    if (v) Object.assign(v, body, { name })
    else { S.views[kind].push({ id, builtin: null, name, ...body }); l.view = id }
    return true
  })
  if (!done) return
  if (!v || print(cleanShape({ ...shapeIn(v), ...l.drafts[from] })) === print(body)) delete l.drafts[from]
  say(t('say.saved'))
}
async function newView(anchor, kind) {
  const name = await askText(anchor, t('view.new_name'))
  if (name) saveView(kind, null, shapeOf(kind), name)
}
function viewMenu(anchor, kind, v) {
  const all = S.views[kind]
  const at = all.indexOf(v)
  const move = (way) => { const ids = all.map((x) => x.id); ids.splice(at + way, 0, ...ids.splice(at, 1)); orderViews(kind, ids) }
  menu(anchor, [
    { text: t('view.rename'), icon: 'pen', work: async () => { const name = await askText(byId('view-menu'), t('view.new_name'), viewName(v)); if (name) saveView(kind, v, v, name) } },
    { text: t('view.copy'), icon: 'copy', work: () => saveView(kind, null, shapeOf(kind), t('view.copy_name', { name: viewName(v) })) },
    { text: t('view.left'), icon: 'left', disabled: at === 0, work: () => move(-1) },
    { text: t('view.right'), icon: 'right', disabled: at === all.length - 1, work: () => move(1) },
    { label: t('view.first') }, null,
    { text: t('view.remove'), icon: 'trash', danger: true, disabled: v.builtin === 'all', work: () => removeView(kind, v) },
  ])
}
function orderViews(kind, ids) {
  const open = viewOf(kind).id
  listOf(kind).view = open
  S.views[kind].sort((a, b) => ids.indexOf(a.id) - ids.indexOf(b.id))
  drawAround(draw)
  run(() => call('view.order', { kind, ids }))
}
async function removeView(kind, v) {
  if (!await confirmAsk(t('view.remove_title', { name: viewName(v) }), t('view.remove_body'), t('do.delete'), true)) return
  run(async () => {
    await call('view.remove', { id: v.id })
    S.views[kind] = S.views[kind].filter((x) => x !== v)
    delete listOf(kind).drafts[v.id]
    listOf(kind).view = null
  })
}

// ---------- tools ----------
const findSoon = later((kind) => refind(kind))
function toolBar(kind) {
  const l = listOf(kind)
  const shape = shapeOf(kind)
  const board = kind === 'deal' && shape.layout === 'board'
  const count = condCount(cleanFilter(shape.filter))
  const sort = board ? boardSort(shape) : shape.sort.find((s) => s.key !== 'pos')
  const sorted = sort && sort.key !== 'pos'
  const q = h('input', { id: 'q', type: 'search', value: l.q, maxlength: 200, autocomplete: 'off', 'aria-label': t(`list.find.${kind}`), placeholder: t('list.find_hint'), oninput: (e) => { l.q = e.target.value; toFirstPage(kind); findSoon(kind) } })
  const tool = (icon, text, work, extra) => btn([svg(icon, 15), h('span', { class: 'words' }, text)], work, 'small', { 'aria-label': text, title: text, ...extra })
  const layout = (to, icon) => h('button', { type: 'button', id: `as-${to}`, 'aria-pressed': shape.layout === to, 'aria-label': t(`list.as_${to}`), title: t(`list.as_${to}`), onclick: () => shape.layout !== to && change(kind, { layout: to }) }, svg(icon, 15))
  const bar = h('div', { class: fitted, id: 'tools' },
    h('div', { class: 'tool-group' }, h('div', { class: 'search' }, svg('search', 15), q),
      btn([svg('filter', 15), count ? t('filter.title_n', { n: count }) : t('filter.title')], () => openFilters(kind), 'small', { id: 'filter', 'aria-pressed': count > 0, 'aria-expanded': SIDE?.name === 'filters' }),
      btn([svg('sort', 15), h('span', { class: 'cut' }, sorted ? t(`list.sorted_${sort.dir}`, { name: t(`field.${sort.key}`) }) : t('list.sort'))], (e) => sortMenu(e.currentTarget, kind, board), 'small', { id: 'sort', 'aria-pressed': !!sorted })),
    h('div', { class: 'tool-group quick' }, h('span', { class: 'bar-line' }), quickChips(kind)),
    h('div', { class: 'tool-group end' },
      kind === 'deal' && tool('sum', t('board.numbers'), () => { l.numbers = !l.numbers; reload() }, { id: 'numbers', 'aria-pressed': l.numbers }),
      kind !== 'deal' && tool('copy', t('list.dups'), () => go('dups', { kind }), { id: 'dups' }),
      tool('file', t('do.import'), () => go('import', { what: kind }), { id: 'import' }),
      kind === 'deal' && [icoBtn('steps', t('stages.title'), () => openStages(), { id: 'stages' }), h('span', { class: 'switch', role: 'group', 'aria-label': t('list.layout') }, layout('table', 'table'), layout('board', 'board'))]))
  FITTING.disconnect()
  FITTING.observe(bar)
  return bar
}
/** On a narrow page the tools give up their words first; when that is not enough the quick filters take a line of their own. */
let fitted = 'tools'
const FITTING = new ResizeObserver(() => requestAnimationFrame(() => {
  const bar = byId('tools')
  if (!bar) return
  const last = bar.lastElementChild
  const wraps = () => last.offsetTop > bar.firstElementChild.offsetTop + 8
  fitted = ['tools', 'tools tight', 'tools two', 'tools two tight'].find((cls) => { bar.className = cls; return !wraps() }) ?? bar.className
}))
const BOARD_SORTS = ['pos', 'close', 'amount', 'created', 'last_activity', 'name']
const boardSort = (shape) => shape.sort.find((s) => BOARD_SORTS.includes(s.key)) ?? { key: 'pos', dir: 'asc' }
const firstDir = (kind, key) => (['money', 'int', 'percent', 'moment'].includes(fieldOf(kind, key)?.type) ? 'desc' : 'asc')
function sortMenu(anchor, kind, board) {
  const shape = shapeOf(kind)
  const now = board ? boardSort(shape) : shape.sort.find((s) => s.key !== 'pos')
  const by = (key, dir) => change(kind, { sort: key ? [{ key, dir }] : [] })
  const none = !now || now.key === 'pos'
  menu(anchor, [
    { text: t(board ? 'board.by_hand' : 'list.unsorted'), on: none, work: () => by(null) },
    ...(board ? BOARD_SORTS.slice(1) : columnsOf(shape)).map((key) => ({ text: t(`field.${key}`), on: now?.key === key, work: () => by(key, now?.key === key ? now.dir : firstDir(kind, key)) })), null,
    ...['asc', 'desc'].map((dir) => ({ text: t(`list.${dir}`), icon: dir === 'asc' ? 'up' : 'down', disabled: none, on: !none && now.dir === dir, work: () => by(now.key, dir) })),
  ])
}

// ---------- the table ----------
const RIGHT = ['money', 'int', 'percent']
/** The name first, then the pinned ones, then the rest. */
function columnsOf({ columns, pins }) {
  const rest = columns.filter((k) => k !== 'name')
  return ['name', ...rest.filter((k) => pins.includes(k)), ...rest.filter((k) => !pins.includes(k))]
}
function sheet(kind, data) {
  const l = listOf(kind)
  const shape = shapeOf(kind)
  const keys = columnsOf(shape)
  const pins = keys.filter((k) => shape.pins.includes(k))
  const sort = shape.sort.find((s) => s.key !== 'pos')
  const cls = (key, ...more) => [pins.includes(key) && 'pin', key === pins.at(-1) && 'last-pin', RIGHT.includes(fieldOf(kind, key)?.type) && 'end', ...more].filter(Boolean).join(' ')
  const at = (key) => (pins.includes(key) ? { style: `left: var(--pin-${pins.indexOf(key)}, 0px)` } : {})
  const picked = data.rows.filter((r) => l.picked.has(r.id)).length
  const every = h('input', { type: 'checkbox', 'aria-label': t('list.pick_page'), checked: picked > 0 && picked === data.rows.length, onchange: (e) => { for (const r of data.rows) l.picked[e.target.checked ? 'add' : 'delete'](r.id); redrawList(kind) } })
  every.indeterminate = picked > 0 && picked < data.rows.length
  const head = (key) => {
    const dir = sort?.key === key ? sort.dir : null
    const next = { asc: 'desc', desc: null }[dir] ?? (dir ? null : 'asc')
    return h('th', { scope: 'col', class: cls(key), ...at(key), 'aria-sort': dir ? `${dir}ending` : 'none' }, h('div', { class: 'head' }, key === 'name' && every,
      h('button', { class: 'by', type: 'button', onclick: () => change(kind, { sort: next ? [{ key, dir: next }] : [] }) }, t(`field.${key}`), dir && svg(dir === 'asc' ? 'up' : 'down', 13)), h('span', { class: 'gap' }),
      icoBtn('dots', t('list.column_menu', { name: t(`field.${key}`) }), (e) => columnMenu(e.currentTarget, kind, key), { class: 'small' })))
  }
  const table = h('table', {}, h('thead', {}, h('tr', {}, keys.map(head), h('th', { class: 'adder' }, icoBtn('plus', t('list.columns'), (e) => chooseColumns(e.currentTarget, kind), { class: 'small', id: 'columns' })))),
    h('tbody', {}, data.rows.map((rec) => h('tr', { 'data-id': rec.id, 'aria-selected': l.picked.has(rec.id), class: SIDE?.name === 'preview' && SIDE.id === rec.id ? 'shown' : null },
      keys.map((key) => h('td', { class: cls(key), ...at(key) }, key === 'name' ? nameCell(kind, rec, data) : valueCell(rec, key))), h('td')))))
  const box = h('div', { class: 'sheet', id: 'sheet' }, table)
  PINNING.disconnect()
  PINNING.observe(box)
  for (const th of table.querySelectorAll('th.pin')) PINNING.observe(th)
  return box
}
/** Each pinned column stands where the ones before it end. Those that would cover most of a narrow table scroll along instead. */
const PINNING = new ResizeObserver(() => requestAnimationFrame(() => {
  const box = byId('sheet')
  if (!box) return
  let left = 0
  box.querySelectorAll('th.pin').forEach((th, i) => {
    const fits = i === 0 || left + th.offsetWidth < box.clientWidth * 0.6
    box.style.setProperty(`--pin-${i}`, fits ? `${left}px` : 'auto')
    left += th.offsetWidth
  })
}))
const nameCell = (kind, rec, data) => h('div', { class: 'who' }, pickBox(kind, rec), face(kind, kind === 'contact' ? rec.name : ''),
  h('button', { class: 'link name cut', type: 'button', title: rec.name, onclick: () => openRecord(rec.id, data.ids) }, rec.name), btn(t('do.preview'), () => openPreview(rec.id), 'small peek'))
function valueCell(rec, key) {
  const f = fieldOf(rec.kind, key)
  const value = valueOf(rec, key)
  if (!f.edit) return showValue(rec, key)
  return h('button', { class: 'cell', type: 'button', 'aria-label': t('list.cell', { name: t(`field.${key}`), value: plain(rec.kind, key, value) }), onclick: (e) => editValue(e.currentTarget, rec, key) }, f.type === 'url' && value ? value : showValue(rec, key))
}
const pickBox = (kind, rec) => h('input', { type: 'checkbox', 'aria-label': t('list.pick', { name: rec.name }), checked: listOf(kind).picked.has(rec.id), onchange: () => togglePick(kind, rec.id) })
function togglePick(kind, id) {
  const { picked } = listOf(kind)
  if (!picked.delete(id)) picked.add(id)
  redrawList(kind)
}
/** Draws what was read again, after a change that only the screen knows. */
const redrawList = (kind) => { if (G.page === kind && byId('results')) drawAround(() => put('results', results(kind, shown.page))) }
function columnMenu(anchor, kind, key) {
  const shape = shapeOf(kind)
  const keys = columnsOf(shape)
  const pinned = shape.pins.includes(key)
  const mates = keys.filter((k) => k !== 'name' && shape.pins.includes(k) === pinned)
  const at = mates.indexOf(key)
  const move = (way) => { const other = mates[at + way]; change(kind, { columns: keys.map((k) => (k === key ? other : k === other ? key : k)) }) }
  const by = (dir) => ({ text: t(`list.${dir}`), icon: dir === 'asc' ? 'up' : 'down', work: () => change(kind, { sort: [{ key, dir }] }) })
  menu(anchor, [by('asc'), by('desc'), null, { text: t('list.filter_by'), icon: 'filter', work: () => openChip(kind, key) },
    { text: t(pinned ? 'list.unpin' : 'list.pin'), icon: 'pin', work: () => change(kind, { pins: pinned ? shape.pins.filter((k) => k !== key) : [...shape.pins, key] }) },
    ...(key === 'name' ? [] : [{ text: t('view.left'), icon: 'left', disabled: at === 0, work: () => move(-1) }, { text: t('view.right'), icon: 'right', disabled: at === mates.length - 1, work: () => move(1) }, null, { text: t('do.remove'), icon: 'x', work: () => dropColumn(kind, key) }])])
}
const dropColumn = (kind, key) => { const { columns, pins } = shapeOf(kind); return change(kind, { columns: columns.filter((k) => k !== key), pins: pins.filter((k) => k !== key) }) }
function chooseColumns(anchor, kind) {
  const box = h('div', { class: 'picker' })
  const set = async (columns, focus) => {
    await change(kind, { columns, pins: shapeOf(kind).pins.filter((k) => columns.includes(k)) })
    fill()
    byId(focus)?.focus()
  }
  const fill = () => {
    const on = columnsOf(shapeOf(kind))
    const off = S.fields[kind].filter((f) => f.column && !on.includes(f.key)).map((f) => f.key)
    const swap = (i, way) => { const next = [...on]; [next[i], next[i + way]] = [next[i + way], next[i]]; return next }
    const mark = (key, checked) => h('label', { class: 'check gap' }, h('input', { type: 'checkbox', id: `column-${key}`, checked, disabled: key === 'name', onchange: () => set(checked ? on.filter((k) => k !== key) : [...on, key], `column-${key}`) }), h('span', { class: 'cut' }, t(`field.${key}`)))
    const chosen = h('div', {}, on.map((key, i) => h('div', { class: 'picker-row', 'data-key': key }, h('span', { class: 'grip' + (i ? '' : ' off'), 'aria-hidden': 'true' }, svg('grip', 14)), mark(key, true),
      i > 0 && [icoBtn('up', t('list.move_up', { name: t(`field.${key}`) }), () => set(swap(i, -1), `up-${key}`), { class: 'small', id: `up-${key}`, disabled: i === 1 }), icoBtn('down', t('list.move_down', { name: t(`field.${key}`) }), () => set(swap(i, 1), `down-${key}`), { class: 'small', id: `down-${key}`, disabled: i === on.length - 1 })])))
    dragSort(chosen, { item: '.picker-row', grip: '.grip:not(.off)', axis: 'y', done: (nodes) => set(nodes.map((n) => n.dataset.key).sort((a, b) => (b === 'name') - (a === 'name'))) })
    box.replaceChildren(h('div', { class: 'label' }, t('list.columns')), chosen, ...(off.length ? [h('hr'), ...off.map((key) => h('div', { class: 'picker-row' }, h('span', { class: 'grip off' }), mark(key, false)))] : []))
  }
  fill()
  popover(anchor, box, { cls: 'columns', label: t('list.columns') })
}
function footBar(kind, data) {
  const l = listOf(kind)
  const pages = Math.max(1, Math.ceil(data.total / l.size))
  const turnTo = (page) => { l.page = page; byId('sheet')?.scrollTo(0, 0); reload() }
  const size = h('select', { class: 'compact', id: 'page-size', 'aria-label': t('list.page_size'), onchange: () => { l.size = Number(size.value); turnTo(0) } }, [25, 50, 100].map((n) => h('option', { value: n }, t('list.per_page', { n }))))
  size.value = l.size
  return h('div', { class: 'foot-bar' }, h('span', { class: 'gap num' }, t(`list.count.${kind}`, { n: data.total })),
    icoBtn('left', t('list.page_before'), () => turnTo(l.page - 1), { class: 'small', disabled: l.page === 0 }), h('b', { class: 'num', 'aria-label': t('list.page_of', { n: l.page + 1, all: pages }) }, pages > 1 ? `${comma(l.page + 1)} / ${comma(pages)}` : comma(1)), icoBtn('right', t('list.page_after'), () => turnTo(l.page + 1), { class: 'small', disabled: l.page >= pages - 1 }), size,
    h('span', { class: 'gap export' }, btn(t('do.export'), (e) => exportList(kind, e.currentTarget), 'small', { id: 'export', disabled: !data.total })))
}
async function exportList(kind, button) {
  button.disabled = true
  button.prepend(spin())
  try {
    const { list } = asked(kind)
    handOver((await call('export', { kind, q: list.q, filter: list.filter, sort: list.sort, columns: columnsOf(shapeOf(kind)) })).file)
  } catch (e) { sayError(e) } finally {
    button.disabled = false
    button.querySelector('.spin')?.remove()
  }
}

// ---------- several at once ----------
function pickedBar(kind, data) {
  const l = listOf(kind)
  const n = l.picked.size
  return h('div', { class: 'picked-bar', role: 'region', 'aria-label': t('list.picked_label') }, h('span', { class: 'num' }, t(`list.picked.${kind}`, { n })),
    n < data.total && btn(t('list.pick_all', { n: data.total }), () => { l.picked = new Set(data.ids); redrawList(kind) }, 'small', { id: 'pick-all' }),
    btn([svg('pen', 14), t('list.set_value')], () => setMany(kind), 'small', { id: 'pick-edit' }), btn([svg('task', 14), t('kind.task')], () => taskMany(kind), 'small', { id: 'pick-task' }), btn([svg('trash', 14), t('do.delete')], () => trashMany(kind), 'small', { id: 'pick-delete' }),
    h('span', { class: 'gap' }), icoBtn('x', t('list.unpick'), () => { l.picked = new Set(); redrawList(kind) }, { class: 'small' }))
}
/** The question about several is over once the change was made; what is chosen stays, except after deleting. */
async function many(win, method, args, words) {
  const answer = await run(() => call(method, args))
  if (!answer || !answerOk(answer)) return false
  win.done()
  undoable(t(words, { n: answer.n }), answer.batch)
  return true
}
function setMany(kind) {
  const ids = [...listOf(kind).picked]
  let key = ''
  let c = null
  const save = () => {
    const value = c.read()
    if (value === undefined) { c.node.setAttribute('aria-invalid', 'true'); c.node.focus(); return say(t(badKey(fieldOf(kind, key).type)), { error: true }) }
    if (key !== 'stage') return many(win, 'rec.bulk', { ids, field: key, value }, 'list.changed')
    win.done()
    moveDeals(ids, value)
  }
  const win = openWindow(() => {
    c = key ? control(kind, key, key === 'stage' ? S.stages[0].id : null) : null
    const which = h('select', { id: 'many-field', onchange: () => { key = which.value; win.redraw() } }, h('option', { value: '' }, t('filter.choose')), S.fields[kind].filter((f) => f.bulk).map((f) => h('option', { value: f.key }, t(`field.${f.key}`))))
    which.value = key
    return {
      title: t(`list.set_title.${kind}`, { n: ids.length }),
      body: h('div', { class: 'form' }, field(t('list.which_field'), which), c && field(t('list.new_value'), c.node), c && key !== 'stage' && h('p', { class: 'hint' }, t('list.empty_clears'))),
      foot: [btn(t('list.set_value'), save, 'accent', { id: 'many-save', disabled: !key }), btn(t('do.cancel'), () => win.close(), 'quiet')],
    }
  })
}
const MANY_REMINDS = [0, 10, 30, 60, 1440]
function taskMany(kind) {
  const ids = [...listOf(kind).picked]
  const pick = (id, options, value = '') => { const node = h('select', { id }, options.map(([v, text]) => h('option', { value: v }, text))); node.value = value; return node }
  const title = h('input', { id: 'many-title', maxlength: 300, autocomplete: 'off', oninput: () => { save.disabled = !title.value.trim() } })
  const type = pick('many-type', ['todo', 'call', 'email'].map((x) => [x, t(`opt.task_type.${x}`)]), 'todo')
  const priority = pick('many-priority', [['', t('edit.empty')], ...['low', 'medium', 'high'].map((x) => [x, t(`opt.priority.${x}`)])])
  const due = h('input', { id: 'many-due', type: 'date', value: plusDays(S.today, 7), max: '2200-12-31' })
  const time = h('input', { id: 'many-time', type: 'time' })
  const remind = pick('many-remind', [['', t('edit.empty')], ...MANY_REMINDS.map((n) => [n, t(`list.remind_${n}`)])])
  const owner = ownerSelect(S.settings.me, { id: 'many-owner' })
  const make = async () => {
    if (due.validity.badInput || (!due.value && (time.value || remind.value))) { due.setAttribute('aria-invalid', 'true'); due.focus(); return say(t('bad.date'), { error: true }) }
    const task = { title: title.value.trim(), task_type: type.value, priority: priority.value || null, due: due.value || null, due_time: time.value || null, remind: remind.value === '' ? null : Number(remind.value), owner: owner.value || null }
    save.disabled = true
    await many(win, 'act.bulk', { ids, task }, 'list.tasks_made')
    save.disabled = false
  }
  const save = btn(t('list.make_tasks'), make, 'accent', { id: 'many-make', disabled: true })
  const win = openWindow(() => ({
    title: t('list.task_title', { n: ids.length }),
    body: h('div', { class: 'form' }, h('p', { class: 'hint' }, t('list.task_each')), field(t('list.task_name'), title, { must: true }), h('div', { class: 'pair' }, field(t('list.task_due'), due), field(t('edit.pick_time'), time)), h('div', { class: 'pair' }, field(t('list.task_type'), type), field(t('field.priority'), priority)), h('div', { class: 'pair' }, field(t('list.remind'), remind), field(t('field.owner'), owner))),
    foot: [save, btn(t('do.cancel'), () => win.close(), 'quiet')],
  }), { dirty: () => !!title.value.trim() })
}
/** The number has to be written, so that a slip of the hand cannot delete a thousand. */
function trashMany(kind) {
  const ids = [...listOf(kind).picked]
  const count = h('input', { id: 'many-count', inputmode: 'numeric', autocomplete: 'off', oninput: () => { yes.disabled = !right() } })
  const right = () => count.value.replace(/[\s.,\u00a0\u202f]/g, '') === String(ids.length)
  const remove = async () => { yes.disabled = true; if (!await many(win, 'rec.trash', { ids }, 'list.trashed')) yes.disabled = !right() }
  count.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing && right()) remove() })
  const yes = btn(t('do.delete'), remove, 'accent danger', { id: 'many-delete', disabled: true })
  const win = openWindow(() => ({
    title: t(`list.trash_title.${kind}`, { n: ids.length }),
    body: h('div', { class: 'form' }, h('p', {}, t('list.trash_body')), field(t('list.trash_count', { n: ids.length }), count)),
    foot: [yes, btn(t('do.cancel'), () => win.close(), 'quiet')],
  }))
}

// ---------- order by dragging ----------
/** A press that turned into a drag is not a click on what lies under it. */
function swallowClick() {
  const stop = (e) => { e.preventDefault(); e.stopPropagation() }
  addEventListener('click', stop, { capture: true, once: true })
  setTimeout(() => removeEventListener('click', stop, true))
}
/** Lets the `item`s in `box` be dragged by their `grip` along one axis. `done(nodes)` gets them in the new order. */
function dragSort(box, { item, grip, axis, done }) {
  const at = (e) => (axis === 'x' ? e.clientX : e.clientY)
  const middle = (node) => { const r = node.getBoundingClientRect(); return axis === 'x' ? (r.left + r.right) / 2 : (r.top + r.bottom) / 2 }
  box.addEventListener('pointerdown', (e) => {
    const node = e.target.closest(grip)?.closest(item)
    if (!node || e.button) return
    const home = node.nextSibling
    const from = at(e)
    let moving = false
    const move = (ev) => {
      if (!moving && Math.abs(at(ev) - from) < 5) return
      if (!node.isConnected) return stop()
      moving = true
      node.classList.add('moving')
      const next = [...box.querySelectorAll(item)].filter((x) => x !== node).find((x) => at(ev) < middle(x)) ?? null
      if (node.nextElementSibling !== next) box.insertBefore(node, next)
    }
    const stop = () => {
      removeEventListener('pointermove', move)
      removeEventListener('pointerup', drop)
      removeEventListener('pointercancel', giveUp)
      removeEventListener('keydown', key, true)
      node.classList.remove('moving')
    }
    const drop = () => { stop(); if (moving) { swallowClick(); if (node.nextSibling !== home) done([...box.querySelectorAll(item)]) } }
    const giveUp = () => { stop(); box.insertBefore(node, home) }
    const key = (ev) => { if (moving && ev.key === 'Escape') { ev.preventDefault(); ev.stopImmediatePropagation(); giveUp() } }
    addEventListener('pointermove', move)
    addEventListener('pointerup', drop)
    addEventListener('pointercancel', giveUp)
    addEventListener('keydown', key, true)
  })
}

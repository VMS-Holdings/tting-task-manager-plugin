// Works as a table: which columns, in which order, sorted by one, and an open work in a panel at the side.
const WORK_COLUMNS = {
  title: { show: (w) => h('span', { class: 'who' }, clashMark(w), h('button', { class: 'open cut strong', type: 'button', onclick: () => openHere(w) }, w.title), sampled(w)), by: (w) => w.title },
  number: { show: (w) => '#' + w.number, by: (w) => w.number }, status: { show: statusBtn, by: (w) => WORK_STATES.indexOf(w.status) }, priority: { show: (w) => prio(w.priority), by: (w) => RANK[w.priority] },
  kind: { show: (w) => t('kind.' + w.kind), by: (w) => w.kind }, assignees: { show: (w) => w.assignees.length ? h('span', { class: 'cut' }, w.assignees.map((id) => nameOf('people', id)).join(', ')) : '–', by: (w) => nameOf('people', w.assignees[0]) || null },
  due: { show: (w) => ACTIVE.includes(w.status) ? workDue(w) ?? '–' : dueText(w) || '–', by: (w) => w.due }, asset: { show: (w) => h('span', { class: 'cut' }, assetOf(w.asset)?.name ?? '–'), by: (w) => assetOf(w.asset)?.name ?? null },
  ready: { show: (w) => readyPill(w) ?? '–', by: (w) => ({ no: 0, some: 1, all: 2 })[w.ready] ?? null }, category: { show: (w) => h('span', { class: 'cut' }, w.categories.map((id) => nameOf('categories', id)).join(', ') || '–'), by: (w) => nameOf('categories', w.categories[0]) || null },
  location: { show: (w) => h('span', { class: 'cut' }, nameOf('locations', w.location) || '–'), by: (w) => nameOf('locations', w.location) || null }, created: { show: (w) => dayText(w.created), by: (w) => w.created }, done: { show: (w) => dayText(w.done), by: (w) => w.done },
  total: { show: (w) => money(w.total), by: (w) => w.total, right: true }, request: { show: (w) => w.request_number ? '#' + w.request_number : '–', by: (w) => w.request_number },
}
const COLUMN_NAMES = { title: 'common.title', number: 'common.number', status: 'common.status', priority: 'common.priority', kind: 'work.kind', assignees: 'common.assignees', due: 'common.due', asset: 'common.asset', ready: 'work.ready', category: 'work.category', location: 'common.location', created: 'work.created', done: 'work.done', total: 'common.total', request: 'work.request_number' }
const FIRST_COLUMNS = ['number', 'status', 'priority', 'kind', 'assignees', 'due', 'asset', 'ready']
const PAGE = 25
const TABLE = { columns: keptColumns(), sort: 'number', down: true, page: 0, trash: false, dragged: null }
// The frame may be without storage of its own: the columns are then kept until the app is closed.
function keptColumns() {
  try { const kept = JSON.parse(localStorage.getItem('work_columns')); if (Array.isArray(kept)) return kept.filter((k) => k in WORK_COLUMNS && k !== 'title') } catch { /* no storage */ }
  return [...FIRST_COLUMNS]
}
function setColumns(list) {
  TABLE.columns = list
  try { localStorage.setItem('work_columns', JSON.stringify(list)) } catch { /* no storage */ }
  redraw()
}
/** Puts column `id` where column `at` is, or moves it by a number of places. */
function moveColumn(id, at) {
  const list = TABLE.columns.filter((k) => k !== id), was = TABLE.columns.indexOf(id)
  const to = typeof at === 'number' ? Math.max(0, Math.min(list.length, was + at)) : TABLE.columns.indexOf(at)
  if (to < 0 || to === was) return
  list.splice(to, 0, id)
  setColumns(list)
}
const openHere = (w) => { U.at.work = w.id; openDetail() }

function sortedWorks(found) {
  const by = WORK_COLUMNS[TABLE.sort].by, order = new Intl.Collator(lang, { numeric: true })
  return found.map((w) => [by(w), w]).sort(([a], [b]) => a == null || b == null ? nullLast(a, b) : (TABLE.down ? -1 : 1) * (typeof a === 'number' ? a - b : order.compare(a, b))).map(([, w]) => w)
}
WORK_VIEWS.table = (found) => {
  if (TABLE.trash) return beside(trashTable())
  for (const id of WK.picks) if (!found.some((w) => w.id === id)) WK.picks.delete(id)
  const all = sortedWorks(found), pages = Math.max(1, Math.ceil(all.length / PAGE))
  TABLE.page = Math.min(TABLE.page, pages - 1)
  const rows = all.slice(TABLE.page * PAGE, (TABLE.page + 1) * PAGE), whole = rows.length > 0 && rows.every((w) => WK.picks.has(w.id))
  const head = (k) => {
    const on = TABLE.sort === k, name = t(COLUMN_NAMES[k]), free = k !== 'title'
    return h('th', { class: [free ? '' : 'fixed2', WORK_COLUMNS[k].right ? 'right' : ''].join(' '), 'aria-sort': on ? (TABLE.down ? 'descending' : 'ascending') : 'none', draggable: free ? 'true' : null,
      ondragstart: (e) => { TABLE.dragged = k; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', k) }, ondragover: (e) => { if (TABLE.dragged && free) { e.preventDefault(); e.currentTarget.classList.add('drop-here') } }, ondragleave: (e) => e.currentTarget.classList.remove('drop-here'), ondragend: () => { TABLE.dragged = null },
      ondrop: (e) => { e.preventDefault(); const id = TABLE.dragged; TABLE.dragged = null; if (free && id) moveColumn(id, k) } },
    h('button', { class: 'sort', type: 'button', 'data-id': 'col-' + k, title: free ? t('work.move_hint') : null, onclick: () => { if (on) TABLE.down = !TABLE.down; else { TABLE.sort = k; TABLE.down = false } TABLE.page = 0; redraw() }, onkeydown: (e) => { if (free && e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); moveColumn(k, e.key === 'ArrowLeft' ? -1 : 1); document.querySelector(`[data-id="col-${k}"]`)?.focus() } } }, name, h('span', { class: 'arrow' + (on ? ' on' : '') + (on && !TABLE.down ? ' up' : '') }, svg('down', 12))))
  }
  const line = (w) => h('tr', { class: 'press', id: 'row-work-' + w.id, 'data-id': w.id, 'aria-current': U.at.work === w.id ? 'true' : null, onclick: (e) => { if (!e.target.closest('button, input, label')) openHere(w) } },
    h('td', { class: 'fixed1' }, h('input', { type: 'checkbox', checked: WK.picks.has(w.id), 'aria-label': t('common.pick_named', { name: w.title }), onchange: (e) => { e.target.checked ? WK.picks.add(w.id) : WK.picks.delete(w.id); redraw() } })),
    h('td', { class: 'fixed2' }, WORK_COLUMNS.title.show(w)), TABLE.columns.map((k) => h('td', { class: WORK_COLUMNS[k].right ? 'right' : '' }, WORK_COLUMNS[k].show(w))))
  return beside([h('div', { class: 'scroll' }, rows.length ? h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'fixed1' }, h('input', { type: 'checkbox', id: 'pick-page', checked: whole, 'aria-label': t('work.pick_page'), onchange: () => { for (const w of rows) whole ? WK.picks.delete(w.id) : WK.picks.add(w.id); redraw() } })), head('title'), TABLE.columns.map(head))), h('tbody', {}, rows.map(line))) : nothingFound(clearWorks)),
    workPickBar(), tableFoot(all.length, pages)])
}
/** The table with the open work beside it. */
function beside(nodes) {
  const data = opened('work'), at = U.at.work
  const shut = () => { U.at.work = null; U.detail = null; redraw() }
  return h('div', { class: 'beside' }, h('div', { class: 'box tablebox' }, nodes), at != null && h('aside', { class: 'box detail side-panel', id: 'detail', 'data-id': at, 'aria-label': t('nav.work'), onkeydown: (e) => { if (e.key === 'Escape' && !WINDOWS.length && !menuOpen) shut() } },
    h('div', { class: 'side-shut' }, icoBtn('right', t('work.shut_panel'), shut, { id: 'shut-panel' })), data ? workDetail(data) : h('div', { style: 'padding:20px;display:grid;gap:14px' }, h('div', { class: 'wait', style: 'width:60%;height:24px' }), h('div', { class: 'wait', style: 'height:120px' }))))
}
function tableFoot(n, pages) {
  const from = TABLE.page * PAGE, turn2 = (d) => { TABLE.page += d; redraw(); document.querySelector('.tablebox .scroll')?.scrollTo(0, 0) }
  return h('div', { class: 'foot-bar slim' }, btn([svg('table', 14), t('work.columns')], columnWindow, 'small', { id: 'columns' }), S.trash.works.length > 0 && btn([svg('trash', 14), t('work.see_deleted', { n: S.trash.works.length })], () => { TABLE.trash = true; WK.picks.clear(); redraw() }, 'small', { id: 'see-deleted' }), gap(),
    n > 0 && h('span', { class: 'sub num' }, t('work.range', { from: from + 1, to: Math.min(n, from + PAGE), n })), icoBtn('left', t('work.page_before'), () => turn2(-1), { disabled: !TABLE.page, id: 'page-before' }), icoBtn('right', t('work.page_next'), () => turn2(1), { disabled: TABLE.page >= pages - 1, id: 'page-next' }))
}
function trashTable() {
  const words = U.words.work ?? '', no = numberIn(words), list = S.trash.works.filter((w) => !words.trim() || (no != null ? w.number === no : has(words, w.title)))
  return [h('div', { class: 'note' , style: 'border-radius:0' }, svg('trash'), h('span', { class: 'gap' }, t('work.deleted_text')), btn(t('work.back_to_works'), () => { TABLE.trash = false; redraw() }, 'small', { id: 'hide-deleted' })),
    h('div', { class: 'scroll' }, list.length ? h('table', {}, h('thead', {}, h('tr', {}, ['common.title', 'common.number', 'work.deleted_when'].map((k) => h('th', {}, t(k))), h('th', {}))), h('tbody', {}, list.slice(0, 500).map((w) => h('tr', { 'data-id': 'gone' + w.id }, h('td', {}, h('span', { class: 'cut' }, w.title)), h('td', {}, '#' + w.number), h('td', {}, when(w.deleted)), h('td', { class: 'right' }, btn(t('common.restore'), async () => { if (await act(() => call('work.restore', { ids: [w.id] }))) { if (!S.trash.works.length) TABLE.trash = false; redraw(); say(t('work.restored', { number: w.number })) } }, 'small')))))) : h('div', { class: 'empty' }, h('p', {}, t('common.nothing_found'))))]
}
/** Which columns there are and in which order: by dragging a line or with its two buttons. */
function columnWindow() {
  let dragged = null
  const line = (k, i, list) => h('div', { 'data-id': 'column-' + k, draggable: 'true', ondragstart: (e) => { dragged = k; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', k) }, ondragover: (e) => { if (dragged) e.preventDefault() }, ondrop: (e) => { e.preventDefault(); if (dragged) moveColumn(dragged, k); dragged = null; win.draw() } },
    h('span', { class: 'ico grab' }, svg('drag')), h('label', { class: 'who gap' }, h('input', { type: 'checkbox', checked: true, onchange: () => { setColumns(TABLE.columns.filter((x) => x !== k)); win.draw() } }), t(COLUMN_NAMES[k])),
    icoBtn('down', t('work.column_up', { name: t(COLUMN_NAMES[k]) }), () => { moveColumn(k, -1); win.draw() }, { class: 'icon small turned', disabled: !i }), icoBtn('down', t('work.column_down', { name: t(COLUMN_NAMES[k]) }), () => { moveColumn(k, 1); win.draw() }, { class: 'icon small', disabled: i === list.length - 1 }))
  const win = openWindow({
    title: t('work.columns'), kind: 'dialog',
    body: () => { const left = Object.keys(WORK_COLUMNS).filter((k) => k !== 'title' && !TABLE.columns.includes(k)); return [TABLE.columns.length > 0 && h('div', { class: 'lines' }, TABLE.columns.map(line)), left.length > 0 && h('div', { class: 'field' }, h('div', { class: 'lab' }, t('work.more_columns')), h('div', { class: 'lines' }, left.map((k) => h('label', { 'data-id': 'column-' + k }, h('input', { type: 'checkbox', checked: false, onchange: () => { setColumns([...TABLE.columns, k]); win.draw() } }), t(COLUMN_NAMES[k])))))] },
    foot: () => [btn(t('work.first_columns'), () => { setColumns([...FIRST_COLUMNS]); win.draw() }, 'tall', { id: 'first-columns' }), gap(), btn(t('common.close'), () => win.close(), 'main tall')],
  })
}
/** What a file of the list holds: in the table the order on the screen, and only the chosen lines when there are some. */
WORK_VIEWS.ids = () => WK.picks.size ? [...WK.picks] : (WK.view === 'table' ? sortedWorks(foundWorks()) : WK.view === 'todo' ? tabWorks(foundWorks()) : foundWorks()).map((w) => w.id)

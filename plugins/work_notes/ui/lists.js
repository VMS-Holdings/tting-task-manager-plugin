// The notes and the tasks: tabs, filters, tables and boards.
const PERIODS = { all: 'all', today: 'today', 7: 'days7', 30: 'days30' }
const DUES = { all: 'all', late: 'late', week: 'week', none: 'no_due' }
const isNotes = () => S.view.tab === 'notes'
const viewNow = () => S.view[S.view.tab]

/** Changes what is looked at, which stays until the next time. */
async function setView(change) {
  change(S.view)
  U.viewing++
  drawMain()
  try { await call('view.set', { view: S.view }) } catch (e) { sayError(e) }
  U.viewing--
  await load()
}
const clearFilters = (v) => {
  Object.assign(v.notes, { kind: [], tag: [], person: [], period: 'all' })
  Object.assign(v.tasks, { status: [], owner: [], due: 'all' })
}
const isFiltered = () => { const v = viewNow(); return isNotes() ? v.kind.length + v.tag.length + v.person.length > 0 || v.period !== 'all' : v.status.length + v.owner.length > 0 || v.due !== 'all' }

/** Goes to what has just been saved. */
async function showNew({ notes, tasks }) {
  clearFinder()
  U.place = 'list'
  U.limit = 200
  freshen({ notes, tasks })
  await setView((v) => { v.tab = notes.length ? 'notes' : 'tasks'; clearFilters(v) })
  byId('main').scrollIntoView({ block: 'nearest' })
}
/** Reads again after tasks were added. When the filters would hide them, the filters go. */
async function showTasks(ids) {
  freshen({ tasks: ids })
  await load()
  if (!isNotes() && ids.some((id) => !S.tasks.rows.some((x) => x.id === id))) await setView(clearFilters)
}
/** Shows one task in the list. When the filters hide it, the filters go. */
async function goTask(id) {
  clearFinder()
  U.place = 'list'
  freshen({ tasks: [id] })
  const there = () => S.tasks.rows.some((x) => x.id === id)
  await setView((v) => { v.tab = 'tasks' })
  if (!there()) await setView(clearFilters)
  if (!there()) return say(t('error.gone'), { error: true })
  const row = () => document.querySelector(`#main [data-task="${id}"]`)
  if (!row()) { U.limit = S.tasks.rows.length; drawMain(true) }
  row()?.scrollIntoView({ block: 'center' })
}

function drawMain(force) {
  if (force === true) leaveLine('main')
  const what = !S || S.empty ? null : isFinding() ? foundView() : U.place === 'trash' ? trashView() : listView()
  what ? paint('main', drawMain, [what], force === true) : put('main')
  tellPlace()
}
function listView() {
  const notes = isNotes(), v = viewNow(), all = notes ? S.notes.all : S.tasks.all
  const rows = (notes ? S.notes : S.tasks).rows
  const tab = (id, n) => h('button', { type: 'button', role: 'tab', id: 'tab-' + id, 'aria-selected': String(S.view.tab === id), onclick: () => { if (S.view.tab === id) return; U.menu = null; U.limit = 200; setView((x) => { x.tab = id }) } }, t('tabs.' + id), h('span', { class: 'num' }, comma(n)))
  const layout = (id) => h('button', { type: 'button', id: 'layout-' + id, 'aria-pressed': String(v.layout === id), onclick: () => setView(() => { v.layout = id }) }, svg(id, 14), t('tabs.' + id))
  return [
    h('div', { class: 'tabs' }, h('div', { class: 'tablist', role: 'tablist' }, tab('notes', S.notes.all), tab('tasks', S.tasks.open)), h('span', { class: 'gap' }),
      h('div', { class: 'segments' }, layout('table'), layout('board')),
      btn([svg('trash', 15), h('span', { class: 'word' }, t('tabs.trash')), S.trash > 0 && h('span', { class: 'num' }, comma(S.trash))], openTrash, 'quiet', { id: 'open-trash', 'aria-label': `${t('tabs.trash')}${S.trash ? ` ${comma(S.trash)}` : ''}`, title: t('tabs.trash') })),
    all > 0 && h('div', { class: 'filters' }, notes ? noteFilters(v) : taskFilters(v), isFiltered() && rows.length > 0 && clearButton()),
    !all && !U.adding ? h('div', { class: 'empty' }, h('p', {}, t(notes ? 'list.no_notes' : 'list.no_tasks')), !notes && addButton())
      : !rows.length && !(U.adding && !notes) ? h('div', { class: 'empty' }, h('p', {}, t('filter.none')), clearButton())
      : notes ? (v.layout === 'board' ? noteBoard(rows) : noteTable(rows, v)) : (v.layout === 'board' ? taskBoard(rows) : taskTable(rows, v)),
    rows.length > U.limit && h('div', { class: 'more' }, btn(t('list.more'), () => { U.limit += 200; drawMain() }, '', { 'data-id': 'more' })),
    all > 0 && footLine(notes, all, rows.length),
  ]
}
const clearButton = () => btn(t('filter.clear'), () => setView(clearFilters), 'small quiet', { id: 'filter-clear' })
function footLine(notes, all, n) {
  const sum = S.tasks.sum
  return h('p', { class: 'foot', id: 'count' }, [n === all ? t('list.count', { n }) : t('list.count_of', { all, n }),
    !notes && t('list.done', { percent: sum.percent == null ? '-' : percent(sum.percent) }), !notes && sum.late > 0 && t('list.late', { n: sum.late })].filter(Boolean).join(' · '))
}

// ---------- filters ----------
const noteFilters = (v) => [
  filter('kind', KINDS.map((k) => [k, t('kind.' + k)]), v.kind, (x) => { v.kind = x }),
  filter('tag', S.tags.map((x) => [x.name, x.name, x.n]), v.tag, (x) => { v.tag = x }, 'tags'),
  filter('person', S.people.map((x) => [x.name, x.name, x.n]), v.person, (x) => { v.person = x }, 'people'),
  filter('period', Object.entries(PERIODS).map(([k, key]) => [k, t('filter.' + key)]), v.period, (x) => { v.period = x }),
]
const taskFilters = (v) => [
  filter('status', STATUSES.map((k) => [k, t('status.' + k)]), v.status, (x) => { v.status = x }),
  filter('owner', [...S.owners.filter((x) => x.name).map((x) => [x.name, x.name, x.n]), ['', t('filter.no_owner')]], v.owner, (x) => { v.owner = x }),
  filter('due', Object.entries(DUES).map(([k, key]) => [k, t('filter.' + key)]), v.due, (x) => { v.due = x }),
]
/** Several may be chosen when `chosen` is a list. */
function filter(id, options, chosen, set, field = id) {
  const many = Array.isArray(chosen), open = U.menu === id
  const label = t(id === 'period' ? 'filter.period' : 'field.' + field)
  const names = options.filter(([v]) => many ? chosen.includes(v) : v === chosen && v !== 'all').map(([, name]) => name)
  const shut = () => { U.menu = null; drawMain(); byId('filter-' + id)?.focus() }
  return h('div', { class: 'filter', 'data-menu': id, 'data-id': 'filter-' + id, onkeydown: (e) => { if (e.key === 'Escape' && open) { e.stopPropagation(); shut() } } },
    h('button', { type: 'button', class: 'btn small' + (names.length ? ' on' : ''), id: 'filter-' + id, 'aria-expanded': String(open), 'aria-haspopup': 'true', onclick: () => { U.menu = open ? null : id; drawMain(); if (!open) document.querySelector('.menu input')?.focus() } },
      h('span', {}, label), names.length > 0 && h('b', {}, names.slice(0, 2).join(', ') + (names.length > 2 ? ` +${names.length - 2}` : '')), svg('chevron', 14)),
    open && h('div', { class: 'menu', role: 'group', 'aria-label': label }, options.length ? options.map(([v, name, n]) => h('label', {},
      h('input', { type: many ? 'checkbox' : 'radio', name: 'f-' + id, checked: many ? chosen.includes(v) : chosen === v, 'data-id': `f-${id}-${v}`,
        onchange: (e) => { U.limit = 200; setView(() => set(many ? (e.target.checked ? [...chosen, v] : chosen.filter((x) => x !== v)) : v)) } }),
      h('span', {}, name), n != null && h('span', { class: 'num' }, comma(n)))) : h('p', { class: 'hint' }, t('filter.empty'))))
}
const shutMenu = () => { U.menu = null; drawMain() }
addEventListener('pointerdown', (e) => { if (U.menu && !e.target.closest?.(`[data-menu="${U.menu}"]`)) shutMenu() })
addEventListener('focusin', (e) => { if (U.menu && !e.target.closest?.(`[data-menu="${U.menu}"]`)) shutMenu() })

// ---------- order ----------
const NOTE_BY = {
  title: (r) => r.title, kind: (r) => KINDS.indexOf(r.kind), date: (r) => r.date, people: (r) => r.people.join(', '), tags: (r) => r.tags.join(', '),
  tasks: (r) => r.tasks.all ? r.tasks.done / r.tasks.all : null,
}
const TASK_BY = { text: (r) => r.text, status: (r) => STATUSES.indexOf(r.status), owner: (r) => r.owner, due: (r) => r.due, note: (r) => r.note?.title }
/** What is empty stays last in both directions. */
function ordered(rows, sort, by) {
  if (!sort || !by[sort.by]) return rows
  const get = by[sort.by], words = new Intl.Collator(lang, { numeric: true })
  const none = (v) => v == null || v === ''
  return [...rows].sort((a, b) => {
    const x = get(a), y = get(b)
    if (none(x) || none(y)) return none(x) - none(y)
    return (typeof x === 'number' ? x - y : words.compare(x, y)) * (sort.desc ? -1 : 1)
  })
}
function heads(v, cols) {
  return h('thead', {}, h('tr', {}, cols.map(([key, cls]) => {
    const on = v.sort?.by === key, label = t('field.' + key)
    if (key === 'done') return h('th', { class: cls, scope: 'col' }, h('span', { class: 'unseen' }, label))
    return h('th', { class: cls, scope: 'col', 'aria-sort': on ? (v.sort.desc ? 'descending' : 'ascending') : null },
      h('button', { type: 'button', 'data-id': 'sort-' + key, title: t('list.sort', { name: label }), onclick: () => setView(() => { v.sort = !on ? { by: key, desc: false } : v.sort.desc ? null : { by: key, desc: true } }) }, label, on && svg(v.sort.desc ? 'down' : 'up', 12)))
  })))
}

// ---------- notes ----------
const progress = (r) => r.tasks.all > 0 && h('span', { class: 'progress num', role: 'img', 'aria-label': t('list.progress', r.tasks), title: t('list.progress', r.tasks) }, `${r.tasks.done}/${r.tasks.all}`)
const dots = (...parts) => parts.flat().filter(Boolean).flatMap((x, i) => i ? [h('i', {}, '·'), x] : [x])
const freshOf = (key) => U.fresh.has(key) ? ' fresh' : ''
/** The whole row opens the note; the title in it is the button for the keyboard. */
const rowOpens = (id) => (e) => { if (!e.target.closest('select, input, a, button:not(.open)')) openNote(id) }
function noteTable(rows, v) {
  return h('table', { class: 'list notes' }, heads(v, [['title', 'first'], ['kind', 'wide'], ['date', 'date'], ['people', 'wide'], ['tags', 'wide'], ['tasks', 'wide end']]),
    h('tbody', {}, ordered(rows, v.sort, NOTE_BY).slice(0, U.limit).map((r) => h('tr', { class: 'opens' + freshOf('n' + r.id) + (N?.id === r.id ? ' now' : ''), 'data-note': r.id, 'data-id': 'row-n' + r.id, onclick: rowOpens(r.id) },
      h('td', { class: 'first' }, h('button', { type: 'button', class: 'open', 'data-id': 'n' + r.id }, titleOf(r)), r.summary && h('p', { class: 'sub' }, r.summary),
        h('p', { class: 'under' }, badge('kind', r.kind), dots(r.people.length > 0 && r.people.join(', '), progress(r)), r.tags.map(tagMark))),
      h('td', { class: 'wide' }, badge('kind', r.kind)), h('td', { class: 'date num' }, day(r.date)), h('td', { class: 'wide' }, r.people.join(', ')),
      h('td', { class: 'wide' }, h('div', { class: 'marks' }, r.tags.map(tagMark))), h('td', { class: 'wide end' }, progress(r))))))
}
function noteBoard(rows) {
  return board('note', 'kind', KINDS, rows, (r) => [
    pick('kind', r.kind, (v, was) => move('note', r.id, v, was), 'pn' + r.id),
    h('button', { type: 'button', class: 'open', 'data-id': 'n' + r.id }, titleOf(r)),
    h('p', { class: 'sub' }, h('span', { class: 'num' }, day(r.date)), r.tags.map(tagMark))])
}

// ---------- tasks ----------
const dueMark = (r) => r.late && h('span', { class: 'late' }, t('filter.late'))
const ownerOf = (r, key) => inPlace('owner', r.owner, { label: t('field.owner'), key, onsave: (v, was) => setTask(r.id, { owner: v ?? '' }, { owner: was ?? '' }) })
const dueOf = (r, key) => inPlace('date', r.due, { label: t('field.due'), key, cls: 'num', onsave: (v, was) => setTask(r.id, { due: v }, { due: was }) })
const noteLink = (r, key) => r.note && h('button', { type: 'button', class: 'goto', 'data-id': key, onclick: () => openNote(r.note.id) }, titleOf(r.note))
function taskTable(rows, v) {
  return [h('table', { class: 'list todo' }, heads(v, [['done', 'box'], ['text', 'first'], ['status', 'status'], ['owner', 'wide'], ['due', 'due'], ['note', 'wide']]),
    h('tbody', {}, ordered(rows, v.sort, TASK_BY).slice(0, U.limit).map((r) => h('tr', { class: r.status + freshOf('t' + r.id), 'data-task': r.id, 'data-id': 'row-t' + r.id },
      h('td', { class: 'box' }, doneBox(r, (status, was) => setTask(r.id, { status }, { status: was }), 'd' + r.id)),
      h('td', { class: 'first' }, h('button', { type: 'button', class: 'open', 'data-id': 't' + r.id, onclick: () => openTask(r) }, r.text),
        r.owner && h('p', { class: 'under' }, r.owner), r.note && h('p', { class: 'under' }, noteLink(r, 'u' + r.id))),
      h('td', { class: 'status' }, pick('status', r.status, (status, was) => setTask(r.id, { status }, { status: was }), 's' + r.id)),
      h('td', { class: 'wide' }, ownerOf(r, 'o' + r.id)),
      h('td', { class: 'due' }, dueOf(r, 'e' + r.id), dueMark(r)),
      h('td', { class: 'wide' }, noteLink(r, 'l' + r.id)))))), h('div', { class: 'adding' }, U.adding ? addForm() : addButton())]
}
const addButton = () => btn([svg('plus', 15), t('list.add_task')], () => {
  if (viewNow().layout === 'board') return openTask(null)
  U.adding = { text: '', owner: '', due: null }
  drawMain()
  byId('new-text')?.focus()
}, 'quiet', { id: 'add-task' })
function addForm() {
  const x = U.adding
  const shut = () => leaveTask(x, 'new-text', () => { if (U.adding !== x) return; U.adding = null; drawMain(true); byId('add-task')?.focus() })
  const save = () => once('task', async () => {
    if (!x.text.trim()) { say(t('bad.text'), { error: true }); return byId('new-text').focus() }
    const next = U.adding = { text: '', owner: '', due: null }
    const show = () => { drawMain(true); byId('new-text')?.focus() }
    show()
    let ids
    try { ({ ids } = await call('task.add', { items: [{ ...x, text: x.text.trim() }] })) } catch (e) {
      if (U.adding === next && !next.text) { U.adding = x; show() }
      throw e
    }
    await showTasks(ids)
  })
  return h('form', { class: 'add', onsubmit: (e) => { e.preventDefault(); save() }, onkeydown: (e) => { if (e.key === 'Escape' && !e.isComposing) { e.stopPropagation(); shut() } else if (e.key === 'Enter' && e.isComposing) e.preventDefault() } }, taskFields(x, 'new'),
    h('button', { type: 'submit', class: 'btn accent small' }, t('panel.save')), icoBtn('x', t('panel.cancel'), shut))
}
/** Asks before a task that was typed and not saved is lost. */
const leaveTask = (x, box, shut) => once('leave', async () => {
  if (x.text.trim() && !await confirmAsk(t('panel.leave_title'), x.text.trim(), t('panel.leave'), true)) return byId(box)?.focus()
  shut()
})
/** Boxes for a new task. */
const taskFields = (x, id) => [
  h('input', { type: 'text', id: id + '-text', maxlength: 80, autocomplete: 'off', value: x.text, 'aria-label': t('field.text'), placeholder: t('list.new_task'), oninput: (e) => { x.text = e.target.value } }),
  h('input', { type: 'text', id: id + '-owner', class: 'short', maxlength: 20, list: 'names-owners', autocomplete: 'off', value: x.owner, 'aria-label': t('field.owner'), placeholder: t('field.owner'), oninput: (e) => { x.owner = e.target.value } }),
  h('input', { type: 'date', id: id + '-due', class: 'short', min: '2000-01-01', max: '2099-12-31', value: x.due ?? '', 'aria-label': t('field.due'), title: t('field.due'), oninput: (e) => { x.due = e.target.value || null } }),
]
function taskBoard(rows) {
  return [board('task', 'status', STATUSES, rows, (r) => [
    pick('status', r.status, (v, was) => move('task', r.id, v, was), 'pt' + r.id),
    h('button', { type: 'button', class: 'open', 'data-id': 't' + r.id, onclick: () => openTask(r) }, r.text),
    (r.owner || r.due) && h('p', { class: 'sub' }, dots(r.owner, r.due && h('span', { class: 'num' }, day(r.due, true), ' ', dueMark(r)))), r.note && h('p', { class: 'sub' }, noteLink(r, 'l' + r.id))]), h('div', { class: 'more' }, addButton())]
}

// ---------- boards ----------
const move = (what, id, value, was) => { const key = what === 'note' ? 'kind' : 'status'; return run(() => saveFields(what + '.update', id, { [key]: value }, { [key]: was })) }
function board(what, by, values, rows, inside) {
  const shown = rows.slice(0, U.limit)
  return h('div', { class: 'board of' + values.length }, values.map((value) => {
    const mine = shown.filter((r) => r[by] === value)
    const over = (e) => { if (U.drag?.what === what) { e.preventDefault(); col.classList.add('over') } }
    const col = h('section', { class: 'column', 'aria-label': t(`${by}.${value}`), ondragover: over, ondragenter: over,
      ondragleave: (e) => { if (!col.contains(e.relatedTarget)) col.classList.remove('over') },
      ondrop: (e) => { const d = U.drag; if (d?.what !== what) return; e.preventDefault(); col.classList.remove('over'); U.drag = null; if (d.from !== value) move(what, d.id, value, d.from); else later() } },
    h('header', {}, badge(by, value), h('span', { class: 'num' }, comma(rows.filter((r) => r[by] === value).length))),
    mine.map((r) => h('article', { class: `item ${what === 'task' ? r.status : 'opens'}${freshOf(what[0] + r.id)}${what === 'note' && N?.id === r.id ? ' now' : ''}`, [`data-${what}`]: r.id, 'data-id': `row-${what[0]}${r.id}`, draggable: 'true', onclick: what === 'note' ? rowOpens(r.id) : null,
      ondragstart: (e) => { U.drag = { what, id: r.id, from: value }; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', r.title ?? r.text); e.currentTarget.classList.add('moving') },
      ondragend: (e) => { U.drag = null; U.down = false; e.currentTarget.classList.remove('moving'); later() } }, inside(r))),
    !mine.length && h('p', { class: 'hint' }, t('list.none_here')))
    return col
  }))
}

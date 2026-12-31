// The rooms: the list of them (or what a search finds), and the inside of one.
const TASK_SORTS = ['dirty', 'hard', 'often', 'name']
const UNIT_DAYS = { day: (n) => n, week: (n) => n * 7, month: (n) => Math.round(n * 30.4375), year: (n) => n * 365 }
const daysOf = (x) => x.type === 'repeat' ? UNIT_DAYS[x.unit](x.every) : Infinity
const isNarrow = () => innerWidth < 760
/** What this screen keeps between two draws. */
const rv = { root: null, sorts: null, last: 'inside', first: null }

const cleanRank = (x) => x.type === 'demand' ? -1 : x.paused ? 101 : x.clean ?? 100
function sortTasks(list) {
  const by = {
    dirty: (a, b) => cleanRank(a) - cleanRank(b),
    hard: (a, b) => b.effort - a.effort,
    often: (a, b) => (daysOf(a) === daysOf(b) ? 0 : daysOf(a) - daysOf(b)),
    name: (a, b) => a.name.localeCompare(b.name, lang, { numeric: true }),
  }[S.view.task_sort]
  return by ? [...list].sort(by) : list
}
const tasksIn = (r) => S.tasks.filter((x) => x.room === r.id)
const mineOnly = (list) => S.view.mine ? list.filter((x) => x.mine) : list
function shownRooms() {
  const list = S.view.mine ? S.rooms.filter((r) => mineOnly(tasksIn(r)).length) : S.rooms
  return S.view.room_sort ? dirtyFirst(list) : list
}
const facesOf = (x) => x.follow ? room(x.room)?.members ?? [] : x.members

async function deleteRoom(r) {
  if (!await confirmAsk(t('rooms.delete_ask', { name: r.name }), t('rooms.delete_body', { n: tasksIn(r).length }), t('common.delete'), true)) return false
  return run(async () => { await call('room.delete', { id: r.id }); if (U.room === r.id) U.room = null; say(t('common.deleted')) })
}
function openRoom(id) {
  U.room = id
  U.open = U.menu = null
  rv.last = 'inside'
  draw()
  rv.inside.scrollTop = 0
  if (isNarrow()) byId('rooms-back')?.focus({ preventScroll: true })
}
function openSearch(on) {
  U.search = on ? '' : null
  U.open = U.menu = null
  rv.text.value = ''
  rv.last = on ? 'list' : 'inside'
  draw()
  rv.list.scrollTop = 0
  byId(on ? 'search-text' : 'search').focus()
}
async function toggleMine() {
  await run(() => call('view.set', { mine: !S.view.mine }))
  if (!isNarrow() && S.view.mine && !shownRooms().some((r) => r.id === U.room)) { U.room = null; draw() }
}

function drawRooms(main) {
  if (!rv.root || rv.root.parentNode !== main) buildRooms(main)
  const none = !S.rooms.length
  rv.none.hidden = !none
  rv.root.hidden = none
  if (none) {
    U.room = null
    rv.none.replaceChildren(emptyBox('house', t('rooms.empty'), t('rooms.empty_body'), free() && [btn(t('rooms.first'), () => roomForm(), 'main-act big', { id: 'first-room', 'data-key': 'first-room' }), btn([svg('spark'), t('rooms.bulk')], () => bulkForm(), 'quiet', { id: 'first-bulk', 'data-key': 'first-bulk' })]))
    return
  }
  if (!room(U.room)) U.room = rv.first = isNarrow() ? null : (shownRooms()[0] ?? S.rooms[0]).id
  rv.listBox.hidden = isNarrow() && U.room !== null
  rv.insideBox.hidden = U.room === null
  drawRoomList()
  if (U.room !== null) drawInside(room(U.room))
}
/** The scrolling boxes and the search field are made once, so they keep their place and what is typed. */
function buildRooms(main) {
  rv.text = h('input', { type: 'search', id: 'search-text', class: 'search-text', maxlength: 60, value: U.search ?? '', placeholder: t('rooms.search_hint'), 'aria-label': t('rooms.search'), oninput: (e) => { U.search = e.target.value; U.open = null; rv.last = 'list'; drawFound() } })
  rv.searching = h('div', { class: 'bar-row' }, h('button', { class: 'round', type: 'button', id: 'search-back', 'aria-label': t('common.back'), title: t('common.back'), onclick: () => openSearch(false) }, svg('back', 20)), rv.text)
  rv.bar = h('div', { class: 'bar-row' })
  rv.cards = h('div')
  rv.list = h('div', { class: 'pane' }, rv.bar, rv.searching, rv.cards)
  rv.inside = h('div', { class: 'pane' })
  rv.listBox = h('section', { class: 'list', id: 'rooms-list', 'aria-label': t('tab.rooms'), onpointerdown: () => { rv.last = 'list' } }, rv.list)
  rv.insideBox = h('section', { class: 'inside', id: 'rooms-inside', onpointerdown: () => { rv.last = 'inside' } }, rv.inside)
  rv.root = h('div', { class: 'wide rooms' }, rv.listBox, rv.insideBox)
  rv.none = h('div', { class: 'pane no-rooms' })
  main.replaceChildren(rv.root, rv.none)
}
/** Puts the + and its menu beside the scrolling box, as the last children of `box`. */
function placeAdder(box, nodes) {
  for (const old of box.querySelectorAll(':scope > .add-wrap, :scope > .fab, :scope > .fab-menu')) old.remove()
  box.append(...[nodes].flat().filter(Boolean))
}
function fabOf(name, text, items) {
  const nodes = adder(name, text, items, { fab: true })
  nodes[1].id = name
  return nodes
}

// ---------- the list ----------
function drawRoomList() {
  const found = U.search !== null
  rv.bar.hidden = found
  rv.searching.hidden = !found
  const add = [['spark', t('rooms.bulk'), () => bulkForm()], ['plus', t('rooms.make'), () => roomForm()]]
  placeAdder(rv.listBox, free() && !found && (isNarrow() ? fabOf('add-room', t('rooms.make'), add) : adder('add-room', t('rooms.make'), add, { cls: 'add' })))
  if (found) return drawFound()
  rv.bar.replaceChildren(
    h('button', { class: 'round', type: 'button', id: 'search', 'data-key': 'search', 'aria-label': t('rooms.search'), title: t('rooms.search'), onclick: () => openSearch(true) }, svg('search', 20)), h('span', { class: 'gap' }),
    press(S.view.mine, t('rooms.mine'), 'filter', toggleMine, { id: 'rooms-mine', 'data-key': 'rooms-mine' }),
    press(S.view.room_sort, t('rooms.sort'), 'down', () => run(() => call('view.set', { room_sort: !S.view.room_sort })), { id: 'rooms-sort', 'data-key': 'rooms-sort', title: t('sort.dirty') }))
  const list = shownRooms()
  rv.cards.replaceChildren(...(list.length ? list.map(roomCard) : [h('div', { class: 'empty' }, h('h3', {}, t('rooms.mine_none')))]))
}
function roomCard(r) {
  const n = mineOnly(tasksIn(r)).length
  const here = !isNarrow() && r.id === U.room
  const body = h('button', { class: 'body card', type: 'button', 'data-key': 'r' + r.id, 'aria-current': here ? 'true' : null, onclick: () => openRoom(r.id) },
    scene(r.kind, true), h('span', { class: 'what' }, h('span', { class: 'name two' }, r.name), h('span', { class: 'sub' }, n ? t('rooms.count', { n }) : t('rooms.none'))),
    r.clean != null && cleanBar({ clean: r.clean, late: false }))
  const wrap = h('div', { class: 'room', 'data-id': 'r' + r.id, 'data-room': r.id }, body)
  if (free()) swipable(wrap, body, { left: { icon: 'x', label: t('rooms.delete_ask', { name: r.name }), act: () => deleteRoom(r) } })
  return wrap
}
function drawFound() {
  const text = U.search.trim().toLocaleLowerCase(lang)
  const list = S.tasks.filter((x) => x.name.toLocaleLowerCase(lang).includes(text))
  const cards = cardsFor('list', () => sortTasks(list).map((x) => taskCard(x, { faces: facesOf(x), roomName: room(x.room)?.name, on: { edit: (y) => taskForm({ task: y }) } })))
  rv.cards.replaceChildren(h('p', { class: 'sub found', role: 'status' }, list.length ? t('rooms.found', { n: list.length }) : ''), ...(list.length ? cards : [h('div', { class: 'empty' }, h('h3', {}, t('rooms.not_found')))]))
}
/** The same task can stand in the list and in the room; only the one that was pressed opens. */
function cardsFor(place, make) {
  const open = U.open
  if (U.search !== null && !isNarrow() && rv.last !== place) U.open = null
  try { return make() } finally { U.open = open }
}

// ---------- the inside ----------
function drawInside(r) {
  const all = tasksIn(r), list = sortTasks(mineOnly(all)), narrow = isNarrow()
  const kinds = [['turns', 'task.repeat', 'repeat'], ['day', 'task.once', 'once'], ['check', 'task.demand', 'demand']].map(([icon, key, type]) => [icon, t(key), () => taskForm({ room: r.id, type })])
  const add = [['spark', t('rooms.bulk'), () => bulkForm()], ...(narrow ? kinds.reverse() : kinds)]
  const sorting = rv.sorts ?? !!S.view.task_sort
  placeAdder(rv.insideBox, free() && narrow && fabOf('add-task', t('task.add'), add))
  rv.insideBox.setAttribute('aria-label', r.name)
  const pickSort = (key) => run(() => call('view.set', { task_sort: S.view.task_sort === key ? null : key }))
  const over = h('div', { class: 'over' },
    narrow && h('button', { class: 'round', type: 'button', id: 'rooms-back', 'data-key': 'rooms-back', 'aria-label': t('common.back'), title: t('common.back'), onclick: () => { U.room = null; U.open = U.menu = null; draw(); document.querySelector(`[data-key="r${r.id}"]`)?.focus({ preventScroll: true }) } }, svg('back', 20)),
    h('h2', { class: 'plate' }, h('span', { class: 'one' }, r.name)), h('span', { class: 'gap' }),
    free() && h('button', { class: 'round', type: 'button', id: 'edit-room', 'data-key': 'edit-room', 'aria-label': t('room.edit'), title: t('room.edit'), onclick: () => roomForm(r) }, svg('gear', 20)))
  const bar = h('div', { class: 'bar-row' },
    free() && S.members.length > 1 && all.length > 0 && h('button', { class: 'btn ask', type: 'button', id: 'split', 'aria-label': t('split.title'), title: t('split.title'), 'data-key': 'split', onclick: () => splitForm(r) }, svg('spark'), h('span', {}, t('split.title'))),
    free() && !narrow && adder('add-task', t('task.add'), add), h('span', { class: 'gap' }),
    all.length > 0 && h('span', { class: 'bar-end' }, press(S.view.mine, t('rooms.mine'), 'filter', toggleMine, { id: 'tasks-mine', 'data-key': 'tasks-mine' }),
    press(!!S.view.task_sort, t('rooms.sort'), sorting ? 'up' : 'down', () => { rv.sorts = !sorting; draw() }, { id: 'tasks-sort', 'data-key': 'tasks-sort', 'aria-expanded': String(sorting) })))
  const sorts = sorting && all.length > 0 && h('div', { class: 'chips sorts', role: 'group', 'aria-label': t('rooms.sort') }, TASK_SORTS.map((key) => h('button', { class: 'chip', type: 'button', 'data-sort': key, 'data-key': 'sort-' + key, 'aria-pressed': String(S.view.task_sort === key), onclick: () => pickSort(key) }, t('sort.' + key))))
  const cards = cardsFor('inside', () => list.map((x) => taskCard(x, { faces: facesOf(x), on: { edit: (y) => taskForm({ task: y }) } })))
  const empty = !list.length && h('div', { class: 'empty' }, h('h3', {}, t(all.length ? 'rooms.mine_none' : 'task.empty')), !all.length && free() && btn(t('task.from_list'), () => pickTasks({ room: r }), 'main-act', { id: 'from-list', 'data-key': 'from-list' }))
  rv.inside.replaceChildren(...[narrow && h('div', { class: 'stay' }, over), h('div', { class: 'hero' }, scene(r.kind), !narrow && over), h('div', { class: 'work' }, bar, sorts, cards, empty)].filter(Boolean))
}

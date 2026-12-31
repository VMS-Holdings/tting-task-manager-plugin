// Work: the to-do list, the filters the three views share, and what is done to a work from a list.
/** Works another screen chose (`U.only`): then the list holds only those. */
const onlyWorks = () => U.only?.view === 'work' ? U.only.ids : null
const newFilter = () => ({ assignee: [], due: [], priority: [], asset: [], status: [], kind: [], location: [], category: [], ready: [] })
/** What the work screen shows. `more`: filters taken out of the menu. */
const WK = { view: 'todo', tab: 'open', sort: 'due', filter: newFilter(), saved: null, more: new Set(), picks: new Set() }
const FIRST_FILTERS = ['assignee', 'due', 'priority', 'asset']
const ACTIVE = ['open', 'hold', 'doing']
const WORK_STATES = ['open', 'hold', 'doing', 'done', 'cancelled']
const RANK = { high: 0, medium: 1, low: 2, none: 3 }
const FILTERS = {
  assignee: ['common.assignees', 'person', () => [...S.names.people.map((p) => ({ id: p.id, text: p.name, more: p.team ? t('story.team') : '' })), { id: 0, text: t('work.nobody') }]],
  due: ['common.due', 'calendar', () => enumOptions('work', ['due_late', 'due_today', 'due_week', 'due_none'])],
  priority: ['common.priority', 'late', () => enumOptions('priority', PRIORITIES)],
  asset: ['common.asset', 'assets', () => assetOptions()],
  status: ['common.status', 'open', () => enumOptions('work_status', WORK_STATES)],
  kind: ['work.kind', 'work', () => enumOptions('kind', ['reactive', 'preventive', 'other'])],
  location: ['common.location', 'pin', () => optionsOf('locations')],
  category: ['work.category', 'list', () => optionsOf('categories')],
  ready: ['work.ready', 'parts', () => enumOptions('work', ['ready_all', 'ready_some', 'ready_no'])],
}

/** Opens the work screen with only these filters on: { priority: ['high'] }. tab: 'open' or 'closed'. */
function showWorks(filter = {}, tab = 'open') {
  WK.filter = { ...newFilter(), ...structuredClone(filter) }
  U.only = null
  WK.saved = null
  WK.tab = tab
  U.words.work = ''
  U.at.work = null
  U.detail = null
  go('work')
}
const clearWorks = () => { U.only = null; WK.filter = newFilter(); WK.saved = null; U.words.work = ''; redraw() }

const TESTS = {
  assignee: (w, on) => on.some((id) => id === 0 ? !w.assignees.length : w.assignees.includes(id)),
  due: (w, on) => on.some((d) => d === 'due_none' ? w.due == null : d === 'due_late' ? w.late : w.due != null && (d === 'due_today' ? daysFrom(w.due) === 0 : daysFrom(w.due) >= 0 && daysFrom(w.due) < 7)),
  category: (w, on) => w.categories.some((c) => on.includes(c)),
  ready: (w, on) => on.includes('ready_' + w.ready),
}
function foundWorks() {
  if (U.only !== WK.only) { WK.only = U.only; if (onlyWorks()) { WK.filter = newFilter(); WK.saved = null; U.words.work = '' } }
  const words = (U.words.work ?? '').trim(), no = numberIn(words)
  const on = Object.entries(WK.filter).filter(([, v]) => v.length)
  const only = onlyWorks(), left = S.works.filter((w) => (!only || only.has(w.id)) && on.every(([k, v]) => TESTS[k] ? TESTS[k](w, v) : v.includes(w[k])))
  if (!words) return left
  if (no != null) return [...left.filter((w) => w.number === no), ...left.filter((w) => w.number !== no && (w.request_number === no || has(String(no), w.title, w.about)))]
  return left.filter((w) => { const a = assetOf(w.asset); return has(words, w.title, w.about, a?.name, a?.code, nameOf('locations', w.location), w.assignees.map((id) => nameOf('people', id)), '#' + w.number) })
}
/** The earlier one of the start and the due time. */
const beginOf = (w) => w.start == null ? w.due : w.due == null ? w.start : Math.min(w.start, w.due)
const nullLast = (a, b) => a == null ? (b == null ? 0 : 1) : b == null ? -1 : a - b
const SORTS = { due: (a, b) => nullLast(a.due, b.due), created: (a, b) => b.created - a.created, priority: (a, b) => RANK[a.priority] - RANK[b.priority] || nullLast(a.due, b.due), updated: (a, b) => b.updated - a.updated }

// ---------- a work in a list ----------
/** When it is due: how late it is, or the day. */
function workDue(w) {
  if (w.due == null) return null
  if (w.late) { const d = -daysFrom(w.due); return h('span', { class: 'late' }, svg('late', 13), d > 0 ? t('work.late_days', { n: d }) : t('work.late_today', { time: timeText(w.due) })) }
  return h('span', { class: 'sub' }, dueText(w))
}
const dueText = (w) => w.due == null ? '' : w.due_time ? when(w.due) : Math.abs(daysFrom(w.due)) <= 1 ? relative(daysFrom(w.due), 'day') : dayText(w.due)
/** The state as a pill that changes it on the spot. */
const statusBtn = (w) => { const [color, icon] = WORK_LOOK[w.status]; return h('button', { class: 'pill ' + color, type: 'button', 'aria-haspopup': 'listbox', 'aria-label': t('work.status_now', { status: t('work_status.' + w.status) }), onclick: (e) => openMenu(e.currentTarget, WORK_STATES.slice(0, 4).map((s) => ({ text: t('work_status.' + s), icon: WORK_LOOK[s][1], on: s === w.status, act: () => setStatus(w, s) }))) }, svg(icon, 12), t('work_status.' + w.status), svg('down', 11)) }
const READY_LOOK = { all: ['green', 'done'], some: ['amber', 'warn'], no: ['red', 'x'] }
const readyPill = (w) => w.ready && pill(t('work.ready_' + w.ready), ...READY_LOOK[w.ready])
const clashMark = (w) => w.clash && h('span', { class: 'ico ambertext', role: 'img', 'aria-label': t('work.clash'), title: t('work.clash') }, svg('warn', 14))
const workRow = (w) => listRow('work', w, {
  picks: WK.picks, picture: picture(w),
  mid: [rowTitle(w, w.title, clashMark(w)), h('span', { class: 'sub cut' }, assetOf(w.asset)?.name || nameOf('locations', w.location) || t('requests.no_place')), h('div', { class: 'foot' }, statusBtn(w), gap(), ACTIVE.includes(w.status) ? workDue(w) : w.done && h('span', { class: 'sub' }, dayText(w.done)))],
  end: [w.assignees.length ? faces(w.assignees) : h('span', { class: 'face none', title: t('work.nobody'), role: 'img', 'aria-label': t('work.nobody') }, svg('person', 13)), h('span', { class: 'who' }, sampled(w), h('span', { class: 'tiny num' }, '#' + w.number)), prio(w.priority)],
})

// ---------- the screen ----------
const WORK_VIEWS = {}
VIEWS.work = {
  head: () => [foundWorks() && headBar('work', { views: segment([['todo', 'list', t('work.view_todo')], ['table', 'table', t('work.view_table')], ['calendar', 'calendar', t('work.view_calendar')]], WK.view, (v) => { WK.view = v; WK.picks.clear(); if (v !== 'todo') { U.at.work = null; U.detail = null } redraw() }), make: [t('work.new'), () => FORMS.work()] }), (S.works.length > 0 || S.trash.works.length > 0) && workFilters()],
  body() {
    if (!S.works.length && !S.trash.works.length) return nothing('tool', t('work.empty'), t('work.empty_text'), btn(t('work.new'), () => FORMS.work(), 'tall main'), !S.sample && sampleBtn())
    const found = foundWorks()
    return WORK_VIEWS[WK.view](found)
  },
}
function workFilters() {
  const f = WK.filter, shown = Object.keys(FILTERS).filter((k) => FIRST_FILTERS.includes(k) || WK.more.has(k) || f[k].length), left = Object.keys(FILTERS).filter((k) => !shown.includes(k))
  const now = byIdIn(S.views, WK.saved)
  return h('div', { class: 'filters' }, onlyWorks() && h('span', { class: 'chip on' }, t('work.only', { n: onlyWorks().size }), icoBtn('x', t('work.only_off'), () => { U.only = null; redraw() }, { class: 'icon small', id: 'only-off' })), shown.map((k) => filterChip(t(FILTERS[k][0]), FILTERS[k][1], FILTERS[k][2](), f[k], redraw)),
    left.length > 0 && h('button', { class: 'chip', type: 'button', 'aria-haspopup': 'menu', onclick: (e) => openMenu(e.currentTarget, left.map((k) => ({ text: t(FILTERS[k][0]), icon: FILTERS[k][1], act: () => { WK.more.add(k); redraw() } }))) }, svg('filter', 14), t('work.add_filter')),
    Object.values(f).some((x) => x.length) && btn(t('common.clear_filters'), clearWorks, 'small plain'), gap(),
    h('button', { class: 'chip', type: 'button', id: 'my-filters', 'aria-pressed': !!now, 'aria-haspopup': 'menu', onclick: (e) => openMenu(e.currentTarget, [...S.views.map((x) => ({ text: x.name, on: x.id === WK.saved, act: () => useView(x) })), ...(S.views.length ? [{ cap: t('work.my_filters') }] : []), { text: t('work.save_filter'), icon: 'plus', act: () => nameView() }, ...(S.views.length ? [{ text: t('work.manage_filters'), icon: 'edit', act: manageViews }] : [])]) }, svg('list', 14), h('span', { class: 'cut' }, now?.name ?? t('work.my_filters'))),
    icoBtn('out', t('work.export_csv'), (e) => busy(e.currentTarget, async () => { const ids = WORK_VIEWS.ids?.() ?? foundWorks().map((w) => w.id); if (!ids.length) return say(t('common.nothing_found')); await saveOut(await call('export.works', { ids })) }), { id: 'export-csv' }))
}
const useView = (x) => { WK.filter = Object.fromEntries(Object.entries(newFilter()).map(([k, none]) => [k, Array.isArray(x.filter?.[k]) ? [...x.filter[k]] : none])); WK.saved = x.id; redraw() }
const nameView = (x = null) => openForm({ title: t(x ? 'work.rename_filter' : 'work.save_filter'), kind: 'dialog', v: { id: x?.id, name: x?.name ?? '' }, need: ['name'], fields: (f) => f.text('name', t('common.name'), { first: true, max: 60 }), save: (v) => call('view.save', { id: v.id, name: v.name.trim(), filter: x ? x.filter : WK.filter }), done: (out) => { if (!x) WK.saved = out.id; WINDOWS.at(-1)?.draw(); redraw() } })
function manageViews() {
  const win = openWindow({ title: t('work.my_filters'), kind: 'dialog', body: () => S.views.length ? h('div', { class: 'lines' }, S.views.map((x) => h('div', { 'data-id': 'view' + x.id }, h('span', { class: 'cut gap' }, x.name),
    btn(t('work.filter_from_now'), async () => { if (await act(() => call('view.save', { id: x.id, name: x.name, filter: WK.filter }))) { WK.saved = x.id; say(t('work.filter_kept', { name: x.name })) } win.draw() }, 'small'),
    icoBtn('edit', t('work.rename_filter'), () => nameView(x)), icoBtn('trash', t('common.delete'), async () => { if (await confirmAsk(t('work.delete_filter', { name: x.name }), '', t('common.delete'), true)) { await act(() => call('view.delete', { id: x.id })); if (WK.saved === x.id) WK.saved = null; win.draw(); redraw() } })))) : h('p', { class: 'sub' }, t('work.no_filters')) })
}

// ---------- to do ----------
const tabWorks = (found) => onlyWorks() ? [...found] : found.filter((w) => ACTIVE.includes(w.status) === (WK.tab !== 'closed'))
WORK_VIEWS.todo = (found) => {
  const closed = WK.tab === 'closed', only = onlyWorks(), some = tabWorks(found)
  if (numberIn(U.words.work ?? '') == null) some.sort(closed && WK.sort === 'due' ? (a, b) => (b.done ?? b.updated) - (a.done ?? a.updated) : SORTS[WK.sort])
  for (const id of WK.picks) if (!some.some((w) => w.id === id)) WK.picks.delete(id)
  const sorted = (k) => t('work.sort_' + (closed && k === 'due' ? 'done' : k))
  const list = [h('div', { class: 'tabs list-tabs' }, only ? h('span', { class: 'strong' }, t('work.only', { n: some.length })) : h('div', { class: 'tabs', role: 'tablist' }, [['open', t('work.view_todo')], ['closed', t('work.tab_closed')]].map(([id, text]) => h('button', { type: 'button', role: 'tab', id: 'tab-' + id, 'aria-selected': id === WK.tab, onclick: () => { WK.tab = id; WK.picks.clear(); redraw() } }, text))), gap(),
    h('button', { type: 'button', class: 'sub who', id: 'sort', 'aria-haspopup': 'listbox', 'aria-label': t('work.sorted', { by: sorted(WK.sort) }), onclick: (e) => openMenu(e.currentTarget, Object.keys(SORTS).map((k) => ({ text: sorted(k), on: k === WK.sort, act: () => { WK.sort = k; redraw() } }))) }, sorted(WK.sort), svg('down', 12))),
  h('div', { class: 'scroll' }, !some.length ? (found.length || !S.works.length || Object.values(WK.filter).every((x) => !x.length) && !U.words.work ? h('div', { class: 'empty' }, art('tool', 'round big'), h('p', {}, t(closed ? 'work.none_closed' : 'work.none_open'))) : nothingFound(clearWorks)) : closed || only ? someRows('work-closed', some, workRow) : todoGroups(some)), workPickBar()]
  return split('work', list, workDetail)
}
/** Mine, my team's, made by me, the rest: a work is only in the first it fits. What starts after today waits folded at the end. */
function todoGroups(some) {
  WK.folded ??= FOLDED.add('work-later')
  const me = S.prefs.me, team = byIdIn(S.names.people, me)?.team_id, later = some.filter((w) => w.status !== 'doing' && beginOf(w) != null && daysFrom(beginOf(w)) > 0), now = some.filter((w) => !later.includes(w))
  const kinds = me == null ? [['all', () => true]] : [['mine', (w) => w.assignees.includes(me)], ['team', (w) => team != null && w.assignees.includes(team)], ['made', (w) => w.by === me], ['rest', () => true]]
  const lots = Object.fromEntries(kinds.map(([id]) => [id, []]))
  for (const w of now) lots[kinds.find(([, fits]) => fits(w))[0]].push(w)
  return [kinds.map(([id]) => lots[id].length > 0 && group('work-' + id, t('work.group_' + id), lots[id].length, someRows('work-' + id, lots[id], workRow))),
    later.length > 0 && group('work-later', t('work.group_later'), later.length, someRows('work-later', later, workRow))]
}

// ---------- changing works ----------
/** One of the four buttons or the pill: done opens the window that closes the work, opening it again asks first. */
async function setStatus(w, status) {
  if (status === w.status) return
  if (status === 'done') return FORMS.complete(w.id)
  if (!ACTIVE.includes(w.status) && !(await confirmAsk(t('work.reopen_title', { number: w.number }), t('work.reopen_body'), t('work.reopen')))) return
  await act(() => call('work.set', { ids: [w.id], status }))
}
/** The bar under the list or the table while works are chosen. */
function workPickBar() {
  const ids = [...WK.picks], some = S.works.filter((w) => WK.picks.has(w.id))
  const set = (what) => act(() => call('work.set', { ids, ...what }))
  const menu = (id, icon, label, items) => h('button', { class: 'chip', type: 'button', id: 'set-' + id, 'aria-haspopup': 'menu', onclick: (e) => openMenu(e.currentTarget, items) }, svg(icon, 14), label)
  const form = (id, icon, label, open) => h('button', { class: 'chip', type: 'button', id: 'set-' + id, onclick: open }, svg(icon, 14), label)
  return pickBar(WK.picks, h('div', { class: 'who wraps' },
    menu('status', 'open', t('common.status'), ACTIVE.map((s) => ({ text: t('work_status.' + s), icon: WORK_LOOK[s][1], act: async () => { const shut = some.filter((w) => !ACTIVE.includes(w.status)).length; if (!shut || await confirmAsk(t('work.reopen_many', { n: shut }), t('work.reopen_body'), t('work.reopen'))) set({ status: s }) } }))),
    menu('priority', 'late', t('common.priority'), PRIORITIES.map((p) => ({ text: t('priority.' + p), icon: dot(PRIO[p]), act: () => set({ priority: p }) }))),
    form('assignees', 'person', t('common.assignees'), () => openForm({ title: t('work.set_assignees', { n: ids.length }), kind: 'dialog', v: { assignees: [] }, word: t('common.apply'), fields: (f) => f.many('assignees', t('common.assignees'), peopleOptions, { ...namePick('people'), hint: t('work.empty_clears') }), save: (v) => call('work.set', { ids, assignees: v.assignees }) })),
    form('due', 'calendar', t('common.due'), () => openForm({ title: t('work.set_due', { n: ids.length }), kind: 'dialog', v: { due: null, due_time: false }, word: t('common.apply'), fields: (f) => dueField(f, t('work.empty_clears')), save: (v) => call('work.set', { ids, ...v }) })),
    btn(t('common.delete'), () => deleteWorks(ids), 'small danger')))
}
async function deleteWorks(ids) {
  const some = S.works.filter((w) => ids.includes(w.id))
  if (!(await confirmAsk(some.length === 1 ? t('work.delete_one', { number: some[0].number }) : t('work.delete_many', { n: some.length }), t('work.delete_body'), t('common.delete'), true))) return
  if (!(await act(() => call('work.delete', { ids })))) return
  WK.picks.clear()
  if (ids.includes(U.at.work)) { U.at.work = null; U.detail = null }
  redraw()
  say(t('work.deleted', { n: some.length }), { act: [t('common.undo'), () => act(() => call('work.restore', { ids }))] })
}

// ---------- the form ----------
const noonOf = (day) => { const d = dateOf(day); d.setHours(12); return d.getTime() }
const clockOf = (ms) => { const d = new Date(ms); return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}` }
/** The due day with a time that may stay empty: then it is noon and `due_time` is false. */
function dueField(f, hint = null) {
  const { v } = f
  const day = h('input', { class: 'input', type: 'date', id: 'due', 'aria-label': t('common.due'), value: v.due ? ymd(v.due) : '' }), clock = h('input', { class: 'input clock', type: 'time', 'aria-label': t('work.due_clock'), value: v.due && v.due_time ? clockOf(v.due) : '' })
  const read = () => {
    const on = day.value || (clock.value ? (day.value = ymd(Date.now())) : '')
    f.set('due_time', !!(on && clock.value), false)
    f.set('due', !on ? null : clock.value ? new Date(`${on}T${clock.value}`).getTime() : noonOf(on), false)
  }
  day.addEventListener('change', read)
  clock.addEventListener('change', read)
  return field(t('common.due'), h('div', { class: 'who' }, day, clock), { key: 'due', wrong: f.wrong.due, hint })
}
const startField = (f) => field(t('work.start'), h('input', { class: 'input', type: 'date', value: f.v.start ? ymd(f.v.start) : '', onchange: (e) => f.set('start', e.target.value ? dateOf(e.target.value).getTime() : null, false) }), { key: 'start', wrong: f.wrong.start })
/** Hours and minutes; `v[key]` holds the minutes. */
function lengthField(f, key, label, need = false) {
  const n = f.v[key], part = (id, value, most) => h('input', { class: 'input', type: 'number', min: 0, max: most, inputmode: 'numeric', 'aria-label': `${label}, ${t('work.' + id)}`, value: value || '' })
  const hour = part('hours', n ? Math.floor(n / 60) : '', 999), min = part('minutes', n ? n % 60 : '', 59)
  const read = () => f.set(key, Math.round(Number(hour.value || 0) * 60 + Number(min.value || 0)) || null, false)
  hour.addEventListener('input', read)
  min.addEventListener('input', read)
  return field(label, h('div', { class: 'who length' }, hour, h('span', { class: 'sub' }, t('work.hours')), min, h('span', { class: 'sub' }, t('work.minutes'))), { key, need, wrong: f.wrong[key] })
}
const WORK_KEYS = ['title', 'about', 'priority', 'kind', 'asset', 'location', 'assignees', 'estimate', 'start', 'due', 'due_time', 'categories', 'vendor']
/**
 * base: the values to start with, `id` and `version` of the one that is changed, `copy` (a work whose parts come along),
 * `request` ({ id, number, again }: saving approves it) or `alert`.
 */
FORMS.work = (base = {}, done = null) => {
  const editing = base.id != null, { request = null, alert = null, copy = null } = editing ? {} : base
  const v = { ...(editing ? { id: base.id, version: base.version } : { parts: (base.parts ?? []).map((p) => ({ part: p.part, qty: p.qty, price: p.own_price ?? null })) }), title: '', about: '', priority: 'none', kind: 'reactive', asset: null, location: null, assignees: [], estimate: null, start: null, due: null, due_time: false, categories: [], vendor: null, ...copyOf(base, WORK_KEYS.filter((k) => base[k] != null)), files: [...(base.files ?? [])] }
  const place = () => { if (v.location == null && v.asset != null) v.location = assetOf(v.asset)?.location ?? null; win.draw() }
  const partLine = (f, p) => { const part = partOf(p.part); return h('div', { 'data-id': 'new-part' + p.part }, picture(part ?? { art: 'other' }, 'soft'), h('span', { class: 'cut gap' }, part?.name), h('span', { class: 'sub num' }, qty(p.qty, part?.unit)), icoBtn('x', t('common.remove_named', { name: part?.name ?? '' }), () => f.set('parts', v.parts.filter((x) => x !== p)), { class: 'icon small' })) }
  const win = openForm({
    title: editing ? t('work.edit') : request ? t('work.from_request', { number: request.number }) : t('work.new'), v, need: ['title'], done(out) {
      if (done) return done(out)
      if (editing) return
      if (request) return say(t('work.made', { number: out.number }), { act: [t('work.see'), () => go('work', out.work)] })
      go('work', out.id)
      say(t('work.made', { number: out.number }))
    },
    word: request ? t('requests.approve') : null,
    fields: (f) => [f.text('title', t('common.title'), { first: true }), f.area('about', t('common.about'), { max: 4096 }),
      f.choose('priority', t('common.priority'), PRIORITIES.toReversed().map((p) => [p, t('priority.' + p)])), f.choose('kind', t('work.kind'), ['reactive', 'preventive', 'other'].map((k) => [k, t('kind.' + k)])),
      h('div', { class: 'pair' }, f.pick('asset', t('common.asset'), assetOptions, { change: place }), f.pick('location', t('common.location'), () => optionsOf('locations'), namePick('locations'))),
      f.many('assignees', t('common.assignees'), peopleOptions, namePick('people')),
      h('div', { class: 'pair' }, startField(f), dueField(f)),
      h('div', { class: 'pair' }, lengthField(f, 'estimate', t('work.estimate')), f.pick('vendor', t('common.vendor'), () => optionsOf('vendors'), namePick('vendors'))),
      f.many('categories', t('work.category'), () => optionsOf('categories'), namePick('categories')),
      !editing && h('div', { class: 'field' }, h('div', { class: 'lab' }, t('work.parts'), gap(), linkBtn(t('work.add_part'), () => pickParts({ asset: v.asset, taken: v.parts, take: (rows) => f.set('parts', mergeParts(v.parts, rows)) }))), v.parts.length > 0 && h('div', { class: 'lines' }, v.parts.map((p) => partLine(f, p)))),
      f.files('files', t('common.files'))],
    save({ files, ...rest }, force) {
      const work = { ...rest, files: files.map((x) => x.id) }
      if (request) return call('request.approve', { id: request.id, again: request.again, work })
      return call('work.save', { ...work, force, ...(alert ? { alert } : {}), ...(copy ? { copy } : {}) })
    },
  })
  return win
}
/** The same part at the same price is one line. */
function mergeParts(have, more) {
  const out = have.map((x) => ({ ...x }))
  for (const x of more) { const same = out.find((y) => y.part === x.part && y.price === x.price); if (same) same.qty = Math.round((same.qty + x.qty) * 100) / 100; else out.push({ ...x }) }
  return out
}

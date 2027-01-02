// Corrective actions: list, board, calendar, and the panel that opens over any screen.
const ACTIONS_FIRST = { view: 'list', tile: '', q: '', sort: 'due', status: '', type: '', priority: '', assignee: '', place: '', label: '', due: '', archived: false, month: '' }
const ACTION_STATES = ['todo', 'doing', 'done', 'cannot']
const ACTION_TYPES = ['corrective', 'nonconformity', 'work', 'maintenance', 'repair', 'risk']
const PRIORITIES = ['none', 'low', 'medium', 'high']
const wordsFor = (group, list) => list.map((x) => [x, t(`${group}.${x}`)])
/** Filters without a field in this view do not count: the lanes are the statuses, and the calendar shows the due days. */
const unseen = (k) => ({ list: [], board: ['status', 'due'], calendar: ['due'] })[k.view] ?? []
const actionAsk = (k) => ({ kind: 'action', q: k.q, sort: k.sort, f: { tile: k.tile, status: unseen(k).includes('status') ? '' : k.status, type: k.type, priority: k.priority, assignee: Number(k.assignee) || null, place: k.place, label: k.label, due: unseen(k).includes('due') ? '' : k.due, archived: k.archived } })
const monthOf = (k) => k.month || S.today.slice(0, 7)
/** The days a month is drawn with, from the first day of its first week. */
function monthDays(month) {
  const first = asDate(`${month}-01`); const start = new Intl.Locale(lang).getWeekInfo?.().firstDay ?? new Intl.Locale(lang).weekInfo?.firstDay ?? 1
  const back = (first.getDay() - start % 7 + 7) % 7
  const last = new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate()
  return Array.from({ length: Math.ceil((back + last) / 7) * 7 }, (_, i) => dayOf(new Date(first.getFullYear(), first.getMonth(), i - back + 1).getTime()))
}
const dueWords = (a) => a.due ? `${day(a.due)}${a.time ? ` ${a.time}` : ''}` : '–'
SCREENS.actions = {
  nav: 'actions',
  load() {
    const k = kept('actions', ACTIONS_FIRST); const ask = actionAsk(k)
    if (k.view === 'calendar') { const days = monthDays(monthOf(k)); ask.f.from = days[0]; ask.f.to = days.at(-1); ask.sort = 'due' }
    return call('list', { ...ask, offset: 0, limit: k.view === 'list' ? limitsOf('actions').limit : 500 })
  },
  draw(d) {
    const k = kept('actions', ACTIONS_FIRST); const c = d.counts; const o = d.options
    const set = (key) => (v) => { k[key] = v; keep('actions'); reread() }
    const top = h('div', { class: 'top' }, h('h1', {}, t('nav.actions')), gap(), c.all > 0 && seg(k.view, [['list', t('action.list'), { icon: 'list', id: 'view-list' }], ['board', t('action.board'), { icon: 'columns-3', id: 'view-board' }], ['calendar', t('action.calendar'), { icon: 'calendar-days', id: 'view-calendar' }]], set('view'), t('action.view')), btn(t('action.add'), () => newAction(), 'go', { icon: 'plus', id: 'action-add' }))
    if (!c.all && !isFiltered(k, ['view', 'sort', 'month'])) return h('div', { class: 'wrap' }, top, h('div', { class: 'empty' }, svg('list-checks', 30), h('h2', {}, t('action.none')), h('p', {}, t('action.none_body')), h('div', { class: 'bar' }, btn(t('action.add'), () => newAction(), 'go', { icon: 'plus' })), link(t('inspect.archived_show'), () => set('archived')(true))))
    const tile = (key, icon, tone) => h('button', { type: 'button', class: 'tile', 'aria-pressed': k.tile === key, onclick: () => set('tile')(k.tile === key ? '' : key) }, h('span', { class: `fig ${tone}` }, svg(icon, 19)), h('span', {}, h('b', {}, comma(c[key] ?? 0)), h('span', { class: 'sub' }, t(`action.tile_${key}`))))
    return h('div', { class: 'wrap' }, top,
      h('div', { class: 'tiles' }, tile('open', 'list-checks', ''), tile('late', 'timer', c.late ? 'risk' : ''), tile('week', 'calendar', 'warn'),
        h('div', { class: 'tile' }, h('span', { class: 'fig good' }, svg('circle-check', 19)), h('span', {}, h('b', {}, c.all ? percent(Math.round(c.done / c.all * 100)) : '–'), h('span', { class: 'sub' }, c.all ? `${t('action.rate')} · ${comma(c.done)}/${comma(c.all)}` : t('action.rate'))))),
      h('div', { class: 'filters' }, searchBox(k.q, set('q'), t('action.search'), 'action-search'),
        !unseen(k).includes('status') && filter(t('field.status'), k.status, wordsFor('status', ACTION_STATES), set('status')), filter(t('action_type.title'), k.type, wordsFor('action_type', ACTION_TYPES), set('type')), filter(t('priority.title'), k.priority, wordsFor('priority', PRIORITIES), set('priority')),
        filter(t('field.assignee'), k.assignee, people(o.assignees), set('assignee')), filter(t('field.place'), k.place, (o.places ?? []).map((x) => [x, x]), set('place')),
        o.labels?.length > 0 && filter(t('field.labels'), k.label, o.labels.map((x) => [x, x]), set('label')), !unseen(k).includes('due') && filter(t('field.due'), k.due, ['late', 'today', 'week', 'none'].map((x) => [x, t(`action.due_${x}`)]), set('due')),
        isFiltered(k, ['view', 'sort', 'month', 'archived', ...unseen(k)]) && btn(t('common.clear_filters'), () => { Object.assign(k, ACTIONS_FIRST, { view: k.view, sort: k.sort, month: k.month, archived: k.archived }); keep('actions'); reread() }, 'quiet small'),
        k.view === 'list' && select(k.sort, ['due', 'priority', 'created'].map((s) => [s, t(`action.sort_${s}`)]), set('sort'), { class: 'filter tail', 'aria-label': t('common.sort') }),
        moreBtn(() => [[t(k.archived ? 'inspect.archived_hide' : 'inspect.archived_show'), () => set('archived')(!k.archived), { icon: 'archive' }], [t('common.csv'), () => { const { f, q, sort } = actionAsk(k); saveFile({ what: 'list', kind: 'action', f, q, sort, as: 'csv' }) }, { icon: 'download' }]], { class: `icon${k.view === 'list' ? '' : ' tail'}` })),
      k.archived && strip('', 'archive', t('inspect.archived_on'), btn(t('inspect.archived_hide'), () => set('archived')(false), 'small')),
      { list: actionTable, board: actionBoard, calendar: actionCalendar }[k.view](d, k, set))
  },
  left() { PICKED.action.clear(); limitsOf('actions').limit = PAGE },
}
function actionTable(d, k) {
  if (!d.rows.length) return h('div', { class: 'empty' }, h('p', {}, t('common.no_match')))
  return [h('div', { class: 'tablebox' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, tickAll('action', d.rows)), ['kind.action', 'field.assignee', 'field.due', 'priority.title', 'field.status'].map((x) => h('th', {}, t(x))), h('th', {}, h('span', { class: 'sr' }, t('common.more'))))),
    h('tbody', {}, d.rows.map((a) => h('tr', { 'data-id': `action-${a.id}`, 'aria-selected': PICKED.action.has(a.id) || OPEN.panel?.id === a.id },
      h('td', {}, tick('action', a)),
      h('td', { class: 'main' }, link(a.title, () => openAction(a.id)), h('span', { class: 'sub', style: 'display:flex;gap:6px;align-items:center' }, h('span', { class: 'num' }, `${a.no} · ${t(`action_type.${a.type}`)}`), a.repeat && svg('repeat', 12), samplePill(a))),
      h('td', {}, a.assignee ? h('span', { class: 'bar', style: 'flex-wrap:nowrap' }, avatar(a.assignee.name), a.assignee.name) : '–'),
      h('td', { class: `num nowrap${a.late ? ' bad' : ''}` }, dueWords(a), a.late && h('span', { class: 'sub bad', style: 'display:block' }, t('common.ago_days', { n: a.late_days }))),
      h('td', {}, priorityPill(a.priority) ?? '–'), h('td', {}, statusPill('action', a.status)), h('td', { class: 'r' }, moreBtn(() => actionMenu(a)))))))),
  moreRows(d, limitsOf('actions')),
  manyBar('action', (ids) => [
    h('select', { 'aria-label': t('field.status'), onchange: (e) => e.target.value && bulkActions(ids, { to: e.target.value }) }, h('option', { value: '' }, t('field.status')), wordsFor('status', ACTION_STATES).map(([v, w]) => h('option', { value: v }, w))),
    btn(t('field.assignee'), () => bulkWho(ids), 'small', { icon: 'user' }), btn(t('field.due'), () => bulkDue(ids), 'small', { icon: 'calendar' }),
    btn(t(k.archived ? 'common.restore' : 'common.archive'), () => archiveActions(ids, !k.archived), 'small', { icon: k.archived ? 'archive-restore' : 'archive' }), btn(t('common.delete'), () => deleteActions(ids.map((id) => ({ id }))), 'small danger', { icon: 'trash-2' })])]
}
const failedWords = (r, key) => r.failed?.length ? t(key, { n: r.failed.length, nos: r.failed.map((x) => x.no).join(', ') }) : null
async function bulkActions(ids, set) {
  if (ids.length > 100) return say(t('action.many'), { error: true })
  const r = await forMany('action', 'action.bulk', ids, set)
  if (r) say([r.n > 0 && t('action.bulk_done', { n: r.n }), failedWords(r, 'action.bulk_failed')].filter(Boolean).join(' '), { error: !!r.failed?.length, ms: r.failed?.length ? 8000 : 4000 })
}
function bulkWho(ids) {
  let who = null
  const m = modal({ title: t('action.bulk_who', { n: ids.length }), body: field(t('field.assignee'), personBox(null, (w) => { who = w; ok.disabled = !who }, { label: t('field.assignee') })), foot: [] })
  const ok = btn(t('common.save'), () => { m.close(true); bulkActions(ids, { assignee: who }) }, 'go', { id: 'modal-go', disabled: true })
  m.foot(btn(t('common.cancel'), () => m.close(), 'quiet'), ok)
}
function bulkDue(ids) {
  const date = h('input', { type: 'date', oninput: () => { ok.disabled = !date.value } })
  const ok = btn(t('common.save'), () => { m.close(true); bulkActions(ids, { due: date.value }) }, 'go', { id: 'modal-go', disabled: true })
  const m = modal({ title: t('action.bulk_due', { n: ids.length }), body: field(t('field.due'), date), foot: [btn(t('common.cancel'), () => m.close(), 'quiet'), ok] })
}
async function archiveActions(ids, on) {
  const r = await forMany('action', 'action.archive', ids, { on })
  if (!r) return
  const failed = failedWords(r, 'action.archive_failed'); const did = ids.filter((id) => !r.failed?.some((x) => x.id === id))
  say([did.length && t(on ? 'common.archived' : 'common.restored'), failed].filter(Boolean).join(' '), { error: !!failed, ms: 7000, act: did.length ? [t('common.undo'), () => change('action.archive', { ids: did, on: !on })] : null })
}
/** A repeating one asks whether the next ones go too. */
async function deleteActions(rows) {
  const ids = rows.map((r) => r.id)
  const gone = async (more) => { const r = await forMany('action', 'action.delete', ids, more, { said: t('common.deleted'), reload: false }); if (!r) return; if (ids.includes(OPEN.panel?.id)) OPEN.panel.close(true); await load() }
  if (rows.length === 1 && rows[0].repeat) {
    const m = modal({ title: t('action.delete_ask', { n: 1 }), body: h('p', {}, t('action.delete_series')), foot: [btn(t('common.cancel'), () => m.close(), 'quiet'), gap(), btn(t('action.only_this'), () => { m.close(true); gone({}) }, 'danger'), btn(t('action.all_next'), () => { m.close(true); gone({ series: true }) }, 'danger go', { id: 'modal-go' })] })
  } else if (await confirmAsk(t('action.delete_ask', { n: ids.length }), t('action.delete_body'), t('common.delete'), true)) gone({})
}
const actionMenu = (a) => [
  ...ACTION_STATES.filter((s) => s !== a.status).map((s) => [t('action.move_to', { status: t(`status.${s}`) }), () => moveAction(a, s), { icon: 'arrow-right' }]),
  ['done', 'cannot'].includes(a.status) && [t(a.archived ? 'common.restore' : 'common.archive'), () => archiveActions([a.id], !a.archived), { icon: a.archived ? 'archive-restore' : 'archive' }],
  [t('common.delete'), () => deleteActions([a]), { icon: 'trash-2', danger: true }],
]

// ---------- moving ----------
/** Moves an action. When the new state needs a note or a picture, a window takes them first. */
async function moveAction(a, to, proof = null) {
  if (a.status === to) return
  const from = a.status
  const r = await change('action.move', { id: a.id, ...(a.rev != null ? { rev: a.rev } : {}), to, ...proof }, { quiet: true, reload: false })
  if (!r) return null
  if (r.need?.length) { proofWindow(a, to, r.need); return null }
  if (r.blocked) { say(r.blocked.map(whyText).join(' '), { error: true, ms: 7000 }); await load(); return null }
  await load(); OPEN.panel?.reload()
  const undo = proof || r.next ? null : [t('common.undo'), () => moveAction({ ...r.record, id: a.id }, from)]
  say(r.next ? t('action.next_made', { no: r.next.no, date: day(r.next.due) }) : t('action.moved', { status: t(`status.${to}`) }), undo ? { act: undo } : {})
  return r
}
/** What was written for a move that found the action changed meanwhile, for the next try. */
const PROOF = {}
function proofWindow(a, to, need) {
  const left = PROOF[a.id]; delete PROOF[a.id]
  const photos = [...left?.photos ?? []]; const strips = h('div', { class: 'photos', style: 'margin:0' }); let busy = 0
  const draw = () => { strips.replaceChildren(...photos.map((id) => photo(id)), ...Array.from({ length: busy }, () => h('span', { class: 'photo busy' }, spin()))); ok.disabled = busy > 0 || (need.includes('note') && !note.value.trim()) || (need.includes('photo') && !photos.length) }
  const add = async (files) => { if (photos.length + files.length > 10) return sayError(new Error('error.photo_many')); busy += files.length; draw(); for (const f of files) { try { photos.push(await keepPhoto(f)) } catch (e) { sayError(e) } busy--; draw() } }
  const note = h('textarea', { rows: 3, maxlength: 5000, placeholder: t('action.proof_hint'), value: left?.note ?? '', oninput: () => draw() })
  const ok = btn(t('action.move_to', { status: t(`status.${to}`) }), async () => { ok.disabled = true; if (await moveAction(a, to, { note: note.value.trim(), photos })) m.close(true); else draw() }, 'go', { id: 'modal-go' })
  const m = modal({ title: t('action.proof_title', { status: t(`status.${to}`) }), body: takesPhotos(h('div', { class: 'stack' }, h('p', { class: 'sub' }, a.title), field(t('common.note'), note, { must: need.includes('note') }), field(t('common.photo'), h('div', { class: 'stack', style: 'gap:8px' }, strips, h('button', { type: 'button', class: 'droparea', onclick: () => pickPhotos(add) }, svg('camera', 20), h('span', {}, t('photo.drop')))), { must: need.includes('photo') })), add), foot: [btn(t('common.cancel'), () => m.close(), 'quiet'), ok], dirty: () => !!note.value.trim() || photos.length > 0 || busy > 0 })
  m.keep = () => { if (!note.value.trim() && !photos.length) return false; PROOF[a.id] = { note: note.value, photos }; return true }
  draw(); note.focus()
}

// ---------- board ----------
let CARRIED = null
const carries = (node, a) => { node.draggable = true; node.addEventListener('dragstart', (e) => { CARRIED = a; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', a.title); node.classList.add('dragged') }); node.addEventListener('dragend', () => { CARRIED = null; node.classList.remove('dragged') }); return node }
const takes = (node, what) => { node.addEventListener('dragover', (e) => { if (CARRIED) { e.preventDefault(); node.classList.add('over') } }); node.addEventListener('dragleave', (e) => { if (!node.contains(e.relatedTarget)) node.classList.remove('over') }); node.addEventListener('drop', (e) => { node.classList.remove('over'); if (!CARRIED) return; e.preventDefault(); const a = CARRIED; CARRIED = null; what(a) }); return node }
function actionBoard(d) {
  return [h('div', { class: 'board' }, ACTION_STATES.map((s) => {
    const mine = d.rows.filter((a) => a.status === s)
    return takes(h('section', { class: 'lane', 'aria-label': t(`status.${s}`) }, h('header', {}, statusPill('action', s), h('span', { class: 'sub num' }, comma(mine.length))),
      mine.map((a) => carries(h('div', { class: 'item', 'data-id': `action-${a.id}` }, h('div', { style: 'display:flex;gap:4px;align-items:flex-start' }, h('span', { class: 'gap' }, h('button', { type: 'button', class: 'link plain', onclick: () => openAction(a.id) }, a.title)), moreBtn(() => actionMenu(a), { class: 'icon tiny', 'aria-label': `${a.title}: ${t('common.more')}` })),
        h('div', { class: 'sub num', style: 'margin:2px 0 8px' }, a.no), h('div', { class: 'bar', style: 'gap:6px' }, priorityPill(a.priority), a.due && h('span', { class: `sub num${a.late ? ' bad' : ''}` }, dueWords(a)), gap(), a.assignee && h('span', { title: a.assignee.name }, avatar(a.assignee.name), h('span', { class: 'sr' }, a.assignee.name)))), a)),
      !mine.length && h('p', { class: 'sub', style: 'padding:4px 6px' }, t('action.lane_empty'))), (a) => moveAction(a, s))
  })), d.rows.length < d.total && h('p', { class: 'sub', style: 'margin-top:8px' }, t('action.first_n', { n: d.rows.length, total: d.total }))]
}

// ---------- calendar ----------
async function setDue(a, due) {
  if (a.due === due) return
  const old = a.due
  await change('action.save', { id: a.id, rev: a.rev, set: { due } }, { said: t('action.due_moved', { date: day(due) }), undo: (r) => change('action.save', { id: a.id, rev: r.record.rev, set: { due: old } }) })
}
function actionCalendar(d, k, set) {
  const month = monthOf(k); const days = monthDays(month)
  const go = (by) => { const x = asDate(`${month}-01`); x.setMonth(x.getMonth() + by); set('month')(dayOf(x.getTime()).slice(0, 7)) }
  const chip = (a) => carries(h('button', { type: 'button', class: `item clip${a.late ? ' late' : ['done', 'cannot'].includes(a.status) ? ' closed' : ''}`, 'data-id': `action-${a.id}`, title: a.title, onclick: () => openAction(a.id) }, a.title), a)
  const week = new Intl.DateTimeFormat(lang, { weekday: 'short' })
  return h('div', {}, h('div', { class: 'bar', style: 'margin-bottom:10px' }, icoBtn('chevron-left', t('action.month_before'), () => go(-1)), h('h2', {}, new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(asDate(`${month}-01`))), icoBtn('chevron-right', t('action.month_after'), () => go(1)), month !== S.today.slice(0, 7) && btn(t('common.today'), () => set('month')(''), 'small'), gap(), sub(t('action.calendar_hint'))),
    h('div', { class: 'month' }, days.slice(0, 7).map((x) => h('div', { class: 'dow' }, week.format(asDate(x)))),
      days.map((x) => { const mine = d.rows.filter((a) => a.due === x); const rest = mine.length - 3
        return takes(h('div', { class: `day${x.slice(0, 7) === month ? '' : ' out'}${x === S.today ? ' today' : ''}`, 'data-day': x }, h('span', { class: 'd', 'aria-label': day(x) }, String(asDate(x).getDate())), mine.slice(0, 3).map(chip), rest > 0 && h('button', { type: 'button', class: 'item', onclick: () => { const m = modal({ title: day(x), body: mine.map((a) => h('div', { class: 'line' }, h('span', { class: 'what' }, link(a.title, () => { m.close(true); openAction(a.id) })), statusPill('action', a.status))) }) } }, `+${rest}`)), (a) => setDue(a, x)) })))
}

// ---------- making one ----------
/** Labels as chips. `labels` is changed in place. */
const labelBox = (labels, onchange) => chipsBox(labels, onchange, { label: t('field.labels'), placeholder: t('action.label_add'), words: (x) => x, free: (text) => text, same: (a, b) => a.toLowerCase() === b.toLowerCase(),
  find: (q) => [...S.labels.filter((x) => like(x, q) && !labels.includes(x)).slice(0, 8), ...(q && !S.labels.some((x) => x.toLowerCase() === q.toLowerCase()) ? [q] : [])].map((x) => ({ words: x, value: x })) })
const REPEATS = () => [['', t('common.none')], ...['day', 'week', 'month', 'year'].map((x) => [x, t(`repeat.${x}`)])]
/** The window for a new action. `set` fills it in, with `source` saying where it came from; `after(record)` runs when it is kept. */
function newAction(set = {}, after = null) {
  const a = { title: '', description: '', type: 'corrective', priority: 'medium', due: '', time: '', assignee: null, place: '', labels: [], repeat: null, source: null, ...set }
  a.labels = [...a.labels]
  let dated = !!set.due
  if (!dated) a.due = dueFor(a.priority)
  const first = JSON.stringify(a)
  const due = h('input', { type: 'date', value: a.due, onchange: () => { a.due = due.value; dated = true } })
  const bad = h('p', { class: 'badline', role: 'alert', hidden: true })
  const title = h('input', { type: 'text', maxlength: 200, value: a.title, placeholder: t('action.title_hint'), oninput: () => { a.title = title.value; ok.disabled = !a.title.trim() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && a.title.trim()) save() } })
  const save = async () => {
    if (ok.disabled) return
    if (a.repeat && !a.due) { bad.textContent = t('action.repeat_due'); bad.hidden = false; return due.focus() }
    ok.disabled = true
    const { due: when, ...rest } = a
    const r = await change('action.save', { set: { ...rest, title: a.title.trim(), time: a.time || null, ...(dated ? { due: when || null } : {}) } }, { said: (x) => t('action.made', { no: x.record.no }) })
    ok.disabled = false
    if (r) { m.close(true); after?.(r.record) }
  }
  const ok = btn(t('action.make'), save, 'go', { id: 'modal-go', disabled: !a.title.trim() })
  const m = modal({ title: t('action.new'), dirty: () => JSON.stringify(a) !== first, foot: [btn(t('common.cancel'), () => m.close(), 'quiet'), ok], body: h('div', { class: 'stack' },
    a.source && h('p', { class: 'sub bar' }, svg('link', 13), h('span', { class: 'gap' }, `${t(`kind.${a.source.kind}`)}${a.source.title ? ` · ${a.source.title}` : ''}`)),
    field(t('field.title'), title, { must: true }), field(t('field.description'), h('textarea', { rows: 3, maxlength: 5000, value: a.description, oninput: (e) => { a.description = e.target.value } })),
    h('div', { class: 'trio pair' }, field(t('priority.title'), select(a.priority, wordsFor('priority', PRIORITIES), (v) => { a.priority = v; if (!dated) { a.due = dueFor(v); due.value = a.due } })), field(t('action_type.title'), select(a.type, wordsFor('action_type', ACTION_TYPES), (v) => { a.type = v })),
      field(t('field.due'), due), field(t('field.assignee'), personBox(a.assignee, (w) => { a.assignee = w }, { label: t('field.assignee') })), field(t('field.place'), textBox(a.place, S.places, (v) => { a.place = v }, { label: t('field.place') })), field(t('field.repeat'), select(a.repeat ?? '', REPEATS(), (v) => { a.repeat = v || null }))),
    field(t('field.labels'), labelBox(a.labels, () => {})), bad) })
  return m
}

// ---------- the panel ----------
/** Opens one action at the right of any screen. */
async function openAction(id) {
  if (OPEN.panel?.id === id) return OPEN.panel.reload()
  if (OPEN.panel && !await OPEN.panel.close()) return
  const before = document.activeElement
  let rec = null; let rows = []; let line = Promise.resolve(); let turn = 0; let lost = false; let asking = false; const talk = { text: '', photos: [], busy: 0 }
  const inside = h('div', { class: 'in stack' }, h('div', { class: 'waiting' }, spin(), t('inspect.reading')))
  const head = h('header', {}, gap(), icoBtn('x', t('common.close'), () => me.close(), { id: 'panel-close' }))
  const box = h('aside', { id: 'panel', role: 'dialog', 'aria-label': t('kind.action'), tabindex: -1 }, head, inside)
  const mark = () => document.querySelectorAll('tr[data-id^="action-"]').forEach((tr) => tr.setAttribute('aria-selected', PICKED.action.has(Number(tr.dataset.id.slice(7))) || tr.dataset.id === `action-${OPEN.panel?.id}`))
  const me = { id, close: async (sure = false) => {
    if (OPEN.panel !== me) return true
    if (asking) return false
    document.activeElement?.closest?.('#panel') && document.activeElement.blur()
    if (sure !== true) {
      asking = true
      await line
      const go = !(talk.text.trim() || talk.photos.length || talk.busy || lost) || await confirmAsk(t('common.unsaved'), t('common.unsaved_body'), t('common.discard'), true)
      asking = false
      if (OPEN.panel !== me) return true
      if (!go) return false
    }
    OPEN.panel = null; put('aside'); mark(); markHere(); before?.isConnected && before.focus?.({ preventScroll: true }); return true
  }, reload: async () => {
    const mine = ++turn
    try {
      const [r, past] = await Promise.all([call('get', { kind: 'action', id }), call('history', { kind: 'action', id })])
      await pressing; await TYPED.composing
      if (mine !== turn || OPEN.panel !== me) return
      rec = r; rows = past.rows; lost = false
      drawAround(draw)
    } catch (e) { if (OPEN.panel === me) inside.replaceChildren(h('div', { class: 'empty' }, svg('circle-alert', 28), h('p', {}, errorText(e)), btn(t(String(e?.message).includes('gone') ? 'common.close' : 'common.retry'), () => String(e?.message).includes('gone') ? me.close(true) : me.reload()))) }
  } }
  /** One after another, each with the newest `rev`: a field that is left by pressing something else must not swallow that press. */
  const act = (method, args, how) => line = line.then(async () => { while (U.busy) await new Promise((r) => setTimeout(r, 30)); const r = await change(method, { id, rev: rec.rev, ...args }, how); if (r?.record) rec = { ...rec, rev: r.record.rev }; return r })
  const save = async (set, from = null) => { const r = await act('action.save', { set, ...(from && { rev: from.rev }) }, from ? { base: from } : {}); lost = !r; return r }
  /** The record as it was when typing into a field began. When that field was changed elsewhere since, saving asks whose text stays. */
  const begun = {}
  const begin = (key) => { begun[key] ??= rec }
  const saveTyped = (key, v) => { const from = begun[key]; delete begun[key]; if (v !== (rec[key] ?? '')) save({ [key]: v }, from && (from[key] ?? '') !== (rec[key] ?? '') ? from : null) }
  const draw = () => {
    head.replaceChildren(h('span', { class: 'sub num' }, rec.no), samplePill(rec) || '', gap(), moreBtn(() => actionMenu(rec).filter((x) => x && x[2].icon !== 'arrow-right')), icoBtn('x', t('common.close'), () => me.close(), { id: 'panel-close' }))
    const text = (key, tag, props) => h(tag, { maxlength: 5000, value: rec[key] ?? '', 'aria-label': t(`field.${key}`), onchange: (e) => { const v = e.target.value.trim(); if (key === 'title' && !v) { e.target.value = rec.title; return } saveTyped(key, v) }, ...props, oninput: (e) => { begin(key); props.oninput?.(e) } })
    const needs = Object.entries(rec.need ?? {}).filter(([, v]) => v?.length)
    const lineOf = [...(rec.feed ?? []).map((x) => ({ ...x, said: true })), ...rows.filter((x) => x.what !== 'did.commented' && !(x.what === 'did.moved' && rec.feed?.some((f) => f.move && Math.abs(f.at - x.at) < 2000)))].sort((x, y) => y.at - x.at)
    inside.replaceChildren(...[
      text('title', 'textarea', { rows: 1, maxlength: 200, class: 'titled', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); e.target.blur() } }, oninput: (e) => grow(e.target) }),
      h('span', { class: 'seg', role: 'group', 'aria-label': t('field.status'), style: 'align-self:start' }, ACTION_STATES.map((s) => h('button', { type: 'button', 'aria-pressed': rec.status === s, 'data-to': s, onclick: async () => { await line; moveAction(rec, s) } }, t(`status.${s}`)))),
      needs.filter(([to]) => to !== rec.status).map(([to, v]) => h('div', { class: 'strip', style: 'margin:0' }, h('span', {}, t('action.need_line', { status: t(`status.${to}`), what: v.map((x) => t(`common.${x}`)).join(', ') })))),
      rec.status === 'done' && h('div', { class: `strip ${rec.effect === true ? 'good' : rec.effect === false ? 'risk' : ''}`, style: 'margin:0' }, h('span', { class: 'gap' }, t(rec.effect == null ? 'action.effect_ask' : rec.effect ? 'action.effect_yes' : 'action.effect_no')), rec.effect == null ? [btn(t('action.effect_yes'), () => act('action.effect', { ok: true }), 'small'), btn(t('action.effect_no'), () => act('action.effect', { ok: false }), 'small')] : [rec.effect === false && btn(t('action.follow'), () => newAction({ title: rec.title, description: rec.description, type: rec.type, priority: rec.priority, assignee: rec.assignee, place: rec.place, labels: rec.labels, source: { kind: 'action', id, title: rec.title, no: rec.no } }, (x) => openAction(x.id)), 'small'), btn(t('action.effect_again'), () => act('action.effect', { ok: !rec.effect }), 'quiet small')]),
      h('div', { class: 'props' },
        h('span', {}, t('priority.title')), select(rec.priority, wordsFor('priority', PRIORITIES), (v) => save({ priority: v }), { 'aria-label': t('priority.title') }),
        h('span', {}, t('field.due')), h('div', {}, h('div', { class: 'bar', style: 'flex-wrap:nowrap' }, h('input', { type: 'date', value: rec.due ?? '', 'aria-label': t('field.due'), class: rec.late ? 'bad' : '', onchange: (e) => save({ due: e.target.value || null }) }), h('input', { type: 'time', value: rec.time ?? '', 'aria-label': t('action.time'), style: 'max-width:110px', disabled: !rec.due, onchange: (e) => save({ time: e.target.value || null }) })), rec.late && h('p', { class: 'badline', style: 'margin-top:3px' }, t('common.ago_days', { n: rec.late_days }))),
        h('span', {}, t('field.assignee')), personBox(rec.assignee, (w) => save({ assignee: w }), { label: t('field.assignee') }),
        h('span', {}, t('field.place')), (() => { let last = rec.place ?? ''; const b = textBox(rec.place, S.places, () => begin('place'), { label: t('field.place') }); const put = () => { const v = b.querySelector('input').value.trim(); if (v !== last) { last = v; saveTyped('place', v) } }; b.querySelector('input').addEventListener('blur', () => setTimeout(put, 130)); return b })(),
        h('span', {}, t('field.type')), select(rec.type, wordsFor('action_type', ACTION_TYPES), (v) => save({ type: v }), { 'aria-label': t('field.type') }),
        h('span', {}, t('field.labels')), labelBox([...rec.labels], (v) => save({ labels: [...v] })),
        h('span', {}, t('field.repeat')), select(rec.repeat ?? '', REPEATS(), (v) => v && !rec.due ? (say(t('action.repeat_due'), { error: true }), drawAround(draw)) : save({ repeat: v || null }), { 'aria-label': t('field.repeat') }),
        rec.source && [h('span', {}, t('common.source')), h('div', {}, sourceLink(rec.source))]),
      h('label', { class: 'field' }, h('span', {}, t('field.description')), text('description', 'textarea', { rows: 3 })),
      h('details', { class: 'fold', id: 'panel-need' }, h('summary', {}, h('span', { class: 'chev' }, svg('chevron-right')), h('span', { class: 'gap' }, t('field.need')), sub(needs.length ? needs.map(([to, v]) => `${t(`status.${to}`)}: ${v.map((x) => t(`common.${x}`)).join(', ')}`).join(' · ') : t('common.none'))),
        h('div', { class: 'in' }, ['doing', 'done', 'cannot'].map((to) => h('div', { class: 'line' }, h('span', { class: 'what' }, t(`status.${to}`)), ['note', 'photo'].map((x) => checkbox(t(`common.${x}`), rec.need?.[to]?.includes(x), (v) => { const now = structuredClone(rec.need ?? {}); now[to] = v ? [...(now[to] ?? []), x] : now[to].filter((y) => y !== x); save({ need: now }) })))))),
      h('h3', {}, t('action.feed')), composer(),
      h('ul', { class: 'feed' }, lineOf.map((x) => x.said ? h('li', { class: 'said' }, h('b', {}, whoText(x.who)), ' ', x.move && [pill(t('action.moved', { status: t(`status.${x.move}`) })), ' '], x.text && h('span', { class: 'prose' }, x.text), ' ', sub(when(x.at)), x.photos?.length > 0 && h('div', { class: 'photos', style: 'margin-top:4px' }, x.photos.map((p) => photo(p)))) : historyLine(x))),
    ].flat(Infinity).filter((x) => x != null && x !== false))
    grow(inside.querySelector('.titled'))
  }
  const composer = () => {
    const strips = h('div', { class: 'photos', style: 'margin:0' })
    const field = h('textarea', { rows: 2, id: 'panel-say', maxlength: 5000, value: talk.text, placeholder: t('action.comment_hint'), 'aria-label': t('action.comment_hint'), oninput: () => { talk.text = field.value; show() }, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) send() } })
    const add = async (files) => { if (talk.photos.length + files.length > 10) return sayError(new Error('error.photo_many')); talk.busy += files.length; show(); for (const f of files) { try { talk.photos.push(await keepPhoto(f)) } catch (e) { sayError(e) } talk.busy--; if (box.isConnected) drawAround(draw) } }
    const send = async () => { if (ok.disabled) return; ok.disabled = true; TYPED.field = null; const r = await act('action.comment', { text: talk.text.trim(), photos: talk.photos }); if (r) { Object.assign(talk, { text: '', photos: [] }); await me.reload() } else show() }
    const ok = btn(t('action.comment'), send, 'soft small')
    const show = () => { strips.replaceChildren(...talk.photos.map((id) => photo(id, { onremove: () => { talk.photos = talk.photos.filter((x) => x !== id); show() } })), ...Array.from({ length: talk.busy }, () => h('span', { class: 'photo busy' }, spin()))); strips.hidden = !strips.childNodes.length; ok.disabled = talk.busy > 0 || !(talk.text.trim() || talk.photos.length) }
    show()
    return takesPhotos(h('div', { class: 'stack', style: 'gap:6px' }, field, strips, h('div', { class: 'bar' }, btn(t('common.photo'), () => pickPhotos(add), 'quiet small', { icon: 'image' }), gap(), ok)), add)
  }
  put('aside', box)
  OPEN.panel = me; mark(); markHere()
  box.focus({ preventScroll: true })
  await me.reload()
}
function grow(field) { if (!field) return; field.style.height = 'auto'; field.style.height = `${field.scrollHeight + 2}px` }

// ---------- history ----------
const isDay = (v, shape) => shape.test(v) && !Number.isNaN(asDate(v).getTime())
/** A value of the history: a locale key such as `priority.high`, a day, or words. */
const pastValue = (v) => v == null || v === '' ? t('common.none') : has(v) && String(v).includes('.') ? t(v) : isDay(v, /^\d{4}-\d\d-\d\d$/) ? day(v) : isDay(v, /^\d{4}-\d\d-\d\dT\d\d:\d\d$/) ? when(v) : String(v)
function historyLine(x) {
  const name = x.field && (has(x.field) ? t(x.field) : x.field)
  return h('li', {}, h('b', {}, whoText(x.who)), ' ', x.field ? [`${name}: `, x.old != null && [h('span', { class: 'was' }, pastValue(x.old)), ' → '], pastValue(x.new)] : t(x.what, x.vars ?? {}), ' ', sub(when(x.at)))
}
/** Everything that happened to one record, the newest first. Fills itself. */
function historyList(kind, id) {
  const box = h('ul', { class: 'feed' }, h('li', {}, spin()))
  const read = () => call('history', { kind, id }).then(({ rows }) => box.replaceChildren(...rows.length ? rows.map(historyLine) : [h('li', { class: 'sub' }, t('action.no_history'))]), (e) => box.replaceChildren(h('li', {}, errorText(e), ' ', link(t('common.retry'), read))))
  read()
  return box
}

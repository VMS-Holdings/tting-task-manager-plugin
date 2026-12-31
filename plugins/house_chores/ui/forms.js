// The windows that write: a room, a task, tasks picked from the list, and what the model read or proposed.
const same = (a, b) => a.trim().toLocaleLowerCase(lang) === b.trim().toLocaleLowerCase(lang)
const idOf = (x) => x?.id ?? x ?? null
const failure = (e) => /error\.([a-z_]+)/.exec(String(e?.message ?? e))?.[1]
let suggested = null
async function suggestions(kind) {
  suggested ??= await call('suggest')
  return (suggested[kind] ?? []).map((x) => ({ ...x, name: t('chore.' + x.key) }))
}
/** Shows a room after something was made in it. */
async function showRoom(id) {
  Object.assign(U, { tab: 'rooms', room: id, search: null, open: null, menu: null })
  await load()
  document.querySelector(`#app [data-room="${id}"]`)?.scrollIntoView({ block: 'nearest' })
}
/** Who can do a task: the people chosen for it, or those of its room, or everyone. */
function ableFor(ids, roomId) {
  const some = ids.length ? ids : room(roomId)?.members ?? []
  return S.members.filter((m) => !some.length || some.includes(m.id))
}
const goodEvery = (n) => Number.isInteger(n) && n >= 1 && n <= 999

// ---------- a form that is saved once ----------
const FIELD_OF = { name: 'name', name_long: 'name', name_taken: 'name', every: 'every', due: 'due', day: 'due', days: 'days', months: 'months', room: 'room', member: 'who', memo: 'memo', effort: 'effort' }
/**
 * `fields(why)` gives the nodes; `why(key)` is the error of a field. `check()` gives {field: error key}.
 * `send(force)` saves. `refill()` takes in what is saved now and answers false when the thing is gone.
 */
function formPage({ title, fields, value, check, send, refill = null, left = [], go }) {
  let errors = {}, note = null, busy = false
  const box = h('div', { oninput: (e) => {
    const f = e.target.closest('.f')
    f?.querySelector(':scope > .why')?.remove()
    f?.querySelector('[aria-invalid]')?.removeAttribute('aria-invalid')
    e.target.removeAttribute('aria-invalid')
  } })
  const button = btn('', () => save(), 'big', { id: go.id })
  const why = (key) => errors[key] ? t('error.' + errors[key]) : null
  const noteBox = () => note && h('div', { class: 'note-line bad clash', role: 'alert' }, h('span', { class: 'gap' }, t(note === 'gone' ? 'changed.gone' : 'changed.title')), note === 'changed' && h('span', { class: 'chips' },
    btn(t('changed.view'), () => { errors = {}; note = refill() ? null : 'gone'; page.draw(); start = value() }, 'small', { id: 'clash-view' }), btn(t('changed.keep'), () => save(true), 'small', { id: 'clash-keep' })))
  const page = {
    draw() {
      const at = box.contains(document.activeElement) && document.activeElement.id
      box.replaceChildren(...[noteBox(), fields(why)].flat(Infinity).filter(Boolean))
      button.textContent = go.text()
      button.disabled = busy || note === 'gone'
      if (at) byId(at)?.focus({ preventScroll: true })
    },
    close: () => w.close(),
  }
  function point() {
    page.draw()
    const bad = box.querySelector(note ? '.clash' : '[aria-invalid]')
    if (!bad) return
    bad.closest('.f, .clash').scrollIntoView({ block: 'center' })
    ;(bad.matches('input, select, textarea') ? bad : bad.querySelector('input, select, textarea, button'))?.focus({ preventScroll: true })
  }
  async function save(force = false) {
    if (busy) return
    errors = check()
    if (Object.keys(errors).length) return point()
    busy = button.disabled = true
    try {
      await send(force, page)
    } catch (e) {
      const key = failure(e)
      if (key === 'changed' && refill) note = 'changed'
      else if (key === 'gone' && refill) note = 'gone'
      else if (FIELD_OF[key]) errors = { [FIELD_OF[key]]: key }
      else sayError(e)
      await load()
    } finally { busy = false }
    if (box.isConnected) point()
  }
  page.draw()
  let start = value()
  const w = panel({ title, body: box, foot: [...left, button], dirty: () => value() !== start })
  return page
}
const trashBtn = (name, act) => h('button', { class: 'trash', type: 'button', id: 'form-delete', 'aria-label': name, title: name, onclick: act }, svg('trash', 20))
const textInput = (id, value, onchange, extra = {}) => h('input', { type: 'text', id, value, maxlength: 40, autocomplete: 'off', oninput: (e) => onchange(e.target.value), ...extra })

// ---------- a room ----------
const kindPick = (kind, onchange) => h('div', { class: 'kinds' }, ROOM_KINDS.map((k) => h('button', { type: 'button', id: 'kind-' + k, 'aria-pressed': String(k === kind), onclick: () => onchange(k) }, scene(k, true), h('span', { class: 'two' }, t('kind.' + k)))))
const kindName = (kind) => kind === 'custom' ? '' : t('kind.' + kind)

function roomForm(given = null) {
  const id = idOf(given)
  let old = id && room(id)
  const unused = ROOM_KINDS.find((k) => !S.rooms.some((r) => r.kind === k)) ?? ROOM_KINDS[0]
  const v = { mode: 'new', kind: unused, name: kindName(unused), members: [], from: S.rooms[0]?.id ?? null, copy: null }
  const fill = () => Object.assign(v, { kind: old.kind, name: old.name, members: old.members, rev: old.rev })
  if (old) fill()
  let named = !!old && old.name !== kindName(old.kind)
  const copyName = () => v.copy ?? t('room.copy_name', { name: room(v.from)?.name ?? '' })
  const setKind = (k) => { v.kind = k; if (!named) v.name = kindName(k); page.draw() }
  const people = (why) => S.members.length > 1 && field(t('room.who'), peoplePick(v.members.filter(member), (ids) => { v.members = ids }), { why: why('who') })
  const nameField = (value, onchange, why) => field(t('room.name'), textInput('room-name', value, onchange, { 'data-first': '', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) byId('room-next').click() } }), { why: why('name') })
  const modes = () => !old && S.rooms.length > 0 && h('div', { class: 'seg modes', role: 'group', 'aria-label': t('rooms.make') }, [['new', 'room.new'], ['copy', 'room.copy']].map(([m, key]) => h('button', { type: 'button', id: 'mode-' + m, 'aria-pressed': String(v.mode === m), onclick: () => { v.mode = m; page.draw() } }, t(key))))
  function fields(why) {
    if (v.mode === 'copy') return [modes(), h('p', { class: 'lead' }, t('room.copy_note')),
      field(t('room.copy_from'), select(v.from, S.rooms.map((r) => [r.id, r.name]), (x) => { v.from = Number(x); page.draw() }, { id: 'copy-from' }), { why: why('room') }),
      nameField(copyName(), (x) => { v.copy = x }, why)]
    return [modes(), old && h('p', { class: 'lead' }, t('room.edit_note')), field(t('room.type'), kindPick(v.kind, setKind)),
      nameField(v.name, (x) => { v.name = x; named = true }, why), people(why)]
  }
  const page = formPage({
    title: t(old ? 'room.edit' : 'rooms.make'), fields,
    value: () => JSON.stringify([v.mode, v.kind, v.name, v.members, v.from, v.copy]),
    check: () => (v.mode === 'copy' ? copyName() : v.name).trim() ? {} : { name: 'name' },
    refill() { old = room(id); if (old) fill(); return !!old },
    left: old ? [trashBtn(t('rooms.delete_ask', { name: old.name }), async () => { if (await deleteRoom(old)) page.close() })] : [],
    go: { id: 'room-next', text: () => t(old ? 'common.save' : v.mode === 'copy' ? 'room.copy_go' : 'common.next') },
    async send(force) {
      const data = { kind: v.kind, name: v.name.trim(), members: v.members.filter(member) }
      if (v.mode === 'copy') {
        const made = await call('room.copy', { from: v.from, name: copyName().trim() })
        page.close()
        await showRoom(made.id)
        return say(t('common.saved'))
      }
      if (!old) {
        const twins = S.rooms.filter((r) => (r.kind === v.kind && v.kind !== 'custom') || same(r.name, data.name))
        const to = twins.length ? await askTwin(twins) : 'new'
        return to && pickTasks({ ...(to === 'new' ? data : { room: to }), made: () => page.close() })
      }
      await call('room.update', { id, ...(!force && { rev: v.rev }), ...data })
      page.close()
      say(t('common.saved'))
      await load()
    },
  })
}

/** One of the rooms that are there already, `new`, or null when the person goes back. */
function askTwin(twins) {
  return new Promise((resolve) => {
    let answer = null
    const pick = (x) => () => { answer = x; w.close() }
    const w = sheet({ title: twins.length === 1 ? t('room.same', { name: twins[0].name }) : t('room.same', { name: twins.map((r) => r.name).join(', ') }), body: h('div', { class: 'persons twins' },
      twins.map((r) => h('button', { type: 'button', 'data-twin': r.id, onclick: pick(r) }, scene(r.kind, true), h('span', { class: 'gap' }, h('b', { class: 'two' }, r.name), h('span', { class: 'sub' }, t('room.same_add') + ' · ' + (r.count ? t('rooms.count', { n: r.count }) : t('rooms.none')))))),
      h('button', { type: 'button', id: 'same-new', onclick: pick('new') }, h('span', { class: 'face tile' }, svg('plus', 20)), h('b', {}, t('room.same_new')))) })
    const shut = w.close
    w.close = () => { shut(); resolve(answer) }
  })
}

// ---------- tasks picked from the list ----------
/** For a room that is there (`room`), or for one that is made together with its tasks (`kind`, `name`, `members`). */
function pickTasks({ room: given = null, kind, name, members, made = null }) {
  const there = given && room(idOf(given))
  const rows = []
  const has = (n) => !!there && S.tasks.some((x) => x.room === there.id && same(x.name, n))
  let busy = false
  const list = h('div', { class: 'picks' })
  const own = textInput('own-task', '', () => { ownWhy.hidden = true; count() }, { maxlength: 60, placeholder: t('room.own_hint'), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); addOwn() } } })
  const ownWhy = h('p', { class: 'why', role: 'alert', hidden: true }, t('error.name_taken'))
  const go = btn('', () => make(), 'big', { id: 'make-tasks' })
  const bare = !there && btn(t('room.make_empty'), () => save([]), 'quiet', { id: 'make-empty' })
  const count = () => {
    const n = rows.filter((r) => r.on).length + (own.value.trim() ? 1 : 0)
    go.disabled = busy || !n
    go.textContent = n ? t(there ? 'room.add_tasks' : 'room.make', { n }) : t('room.make_none')
  }
  function draw(r) {
    const next = h('div', { class: 'pick' + (r.on ? ' on' : '') }, checkbox(r.name, r.on, (on) => { r.on = on; r.why = null; draw(r); r.node.querySelector('input').focus(); count() }),
      r.on && [field(t('task.every'), everyPick(r, () => {}), { why: r.why && t('error.every') }), h('div', { class: 'f' }, h('span', { class: 'l' }, t('task.state')), statePick(r.state, (x) => { r.state = x })), h('div', { class: 'f' }, h('span', { class: 'l' }, t('effort.title')), effortPick(r.effort, (n) => { r.effort = n }))])
    r.node ? r.node.replaceWith(next) : list.append(next)
    r.node = next
  }
  function addOwn() {
    const text = own.value.trim()
    if (!text) return true
    if (has(text)) { ownWhy.hidden = false; own.focus(); return false }
    let r = rows.find((x) => same(x.name, text))
    if (!r) rows.push(r = { name: text, every: 1, unit: 'day', effort: 1, state: 0.5 })
    r.on = true
    draw(r)
    own.value = ''
    count()
    r.node.scrollIntoView({ block: 'nearest' })
    own.focus({ preventScroll: true })
    return true
  }
  function make() {
    if (!addOwn()) return
    const on = rows.filter((r) => r.on)
    for (const r of on) if (r.why !== !goodEvery(r.every)) { r.why = !goodEvery(r.every); draw(r) }
    const bad = on.find((r) => r.why)
    if (bad) { bad.node.scrollIntoView({ block: 'center' }); return bad.node.querySelector('input[type=number]').focus({ preventScroll: true }) }
    save(on.map(({ name: n, every, unit, effort, state }) => ({ name: n, type: 'repeat', every, unit, effort, state })))
  }
  async function save(tasks) {
    if (busy) return
    busy = true
    count()
    if (bare) bare.disabled = true
    try {
      const id = there ? there.id : (await call('room.add', { kind, name, members, tasks })).id
      if (there) await call('task.add', { room: id, tasks })
      w.close()
      made?.()
      say(t('common.saved'))
      await showRoom(id)
    } catch (e) { sayError(e); await load() } finally { busy = false; if (bare) bare.disabled = false; count() }
  }
  const title = t('room.pick_title', { name: there ? there.name : name })
  const w = panel({ title, dirty: () => rows.some((r) => r.on) || !!own.value.trim(), foot: [bare, go],
    body: h('div', {}, h('p', { class: 'lead' }, t('room.pick_body')), list, h('div', { class: 'f own' }, h('label', { class: 'l', for: 'own-task' }, t('room.own')), h('div', { class: 'own-line' }, own, h('button', { class: 'round', type: 'button', id: 'own-add', 'aria-label': t('task.add'), title: t('task.add'), onclick: addOwn }, svg('plus', 20))), ownWhy)) })
  count()
  suggestions(there ? there.kind : kind).then((found) => {
    for (const x of found) if (!has(x.name) && !rows.some((r) => same(r.name, x.name))) { const r = { ...x, state: 0.5, on: false }; rows.push(r); draw(r) }
    if (w.node.contains(document.activeElement)) (list.querySelector('input') ?? own).focus({ preventScroll: true })
  }, sayError)
}

// ---------- a task ----------
const TYPE_FIELDS = { repeat: ['every', 'months', 'state', 'rotate', 'must', 'days'], once: ['due', 'must'], demand: [] }
/** `plan` ({day, member}) goes with a new task into that day's plan. */
function taskForm({ task: given = null, room: into = null, type = null, plan = null } = {}) {
  const id = idOf(given)
  let old = id && task(id)
  const kind = old ? old.type : type ?? 'repeat'
  const uses = (key) => TYPE_FIELDS[kind].includes(key)
  const v = { name: '', room: idOf(into), every: 1, unit: 'week', due: plan?.day ?? S.today, effort: 1, memo: '', state: 0.5, members: [], rotate: false, turn: null, must: false, days: null, months: null }
  let moved = false, turned = false, memoOn = false, list = []
  const fill = () => {
    for (const k of Object.keys(v)) v[k] = old[k]
    v.members = old.follow ? [] : old.members
    v.state ??= 0.5
    moved = turned = false
    memoOn = !!old.memo
    rev = old.rev
  }
  let rev = null
  if (old) fill()
  let more = S.members.length > 1 || v.members.length > 0 || v.rotate || v.must || !!v.days
  const found = () => list.find((x) => same(x.name, v.name))
  const readList = async () => { const r = room(v.room); list = r ? await suggestions(r.kind) : [] ; page.draw() }
  const able = () => ableFor(v.members, v.room)
  const nextUp = () => able().find((m) => m.id === v.turn) ?? able()[0]
  const crowd = (key) => S.tasks.filter((x) => x[key] && x.id !== id).length >= 3 && h('p', { class: 'note-line' }, t('task.many'))
  const toggle = (key, on, onchange, body = null) => h('div', { class: 'f tog' }, checkbox(t('task.' + key), on, (x) => { onchange(x); page.draw(); if (x) byId('on-' + key).closest('.f').nextElementSibling?.scrollIntoView({ block: 'nearest' }) }, { id: 'on-' + key, body: body && t(body) }))
  function useSuggested(key) {
    const x = list.find((s) => s.key === key)
    if (x) { v.name = x.name; v.effort = x.effort; if (kind === 'repeat') Object.assign(v, { every: x.every, unit: x.unit }) } else v.name = ''
    page.draw()
    if (!x) byId('task-name').focus()
  }
  const turnField = h('div')
  const drawTurn = () => turnField.replaceChildren(...(v.rotate ? [field(t('task.turn'), select(nextUp()?.id, able().map((m) => [m.id, m.name]), (x) => { v.turn = Number(x); turned = true }, { id: 'task-turn' })), crowd('rotate')].filter(Boolean) : []))
  function moreFields(why) {
    drawTurn()
    return [field(t('task.who'), peoplePick(v.members.filter(member), (ids) => { v.members = ids; drawTurn() }, { none: t('task.follow') }), { why: why('who') }),
      uses('rotate') && [toggle('rotate', v.rotate, (on) => { v.rotate = on }, 'task.rotate_body'), turnField],
      uses('must') && [toggle('must', v.must, (on) => { v.must = on }, 'task.must_body'), v.must && crowd('must')],
      uses('days') && [toggle('days', !!v.days, (on) => { v.days = on ? [] : null }), v.days && field(t('task.days'), weekdayPick(v.days, (x) => { v.days = x }), { why: why('days') })]]
  }
  const fields = (why) => [
    list.length > 0 && field(t('task.suggest'), select(found()?.key ?? '', [['', t('task.own')], ...list.map((x) => [x.key, x.name])], useSuggested, { id: 'task-suggest' })),
    field(t('task.name'), textInput('task-name', v.name, (x) => { v.name = x; const s = byId('task-suggest'); if (s) s.value = found()?.key ?? '' }, { maxlength: 60, 'data-first': '' }), { why: why('name') }),
    (old || !idOf(into)) && field(t('task.room'), select(room(v.room) ? v.room : '', [...(room(v.room) ? [] : [['', t('task.pick_room')]]), ...S.rooms.map((r) => [r.id, r.name])], (x) => { v.room = x ? Number(x) : null; readList() }, { id: 'task-room' }), { why: why('room') }),
    uses('every') && field(t('task.every'), everyPick(v, () => {}, { id: 'task-every' }), { why: why('every') }),
    uses('due') && field(t('task.due'), h('input', { type: 'date', id: 'task-due', value: v.due, min: S.today, onchange: (e) => { v.due = e.target.value } }), { why: why('due') }),
    uses('months') && [toggle('season', !!v.months, (on) => { v.months = on ? [] : null }, 'task.season_body'), v.months && field(t('task.months'), monthPick(v.months, (x) => { v.months = x }), { why: why('months') })],
    uses('state') && field(t('task.state'), statePick(v.state, (x) => { v.state = x; moved = true })),
    field(t('effort.title'), effortPick(v.effort, (n) => { v.effort = n }), { why: why('effort'), help: t('effort.help') }),
    toggle('memo', memoOn, (on) => { memoOn = on }), memoOn && field(t('task.memo'), h('textarea', { id: 'task-memo', maxlength: 500, value: v.memo, oninput: (e) => { v.memo = e.target.value } }), { why: why('memo') }),
    h('button', { class: 'more-line', type: 'button', id: 'task-more', 'aria-expanded': String(more), onclick: () => { more = !more; page.draw() } }, t('common.more'), svg(more ? 'up' : 'down')),
    more && moreFields(why)]
  const page = formPage({
    title: t(old ? 'task.edit' : 'task.' + kind), fields, value: () => JSON.stringify([v, memoOn]),
    check: () => {
      const bad = {
        name: !v.name.trim(), room: !room(v.room), every: uses('every') && !goodEvery(v.every), due: uses('due') && (!v.due || (v.due < S.today && v.due !== old?.due)),
        months: uses('months') && v.months?.length === 0, days: uses('days') && v.days?.length === 0,
      }
      if (bad.days) more = true
      return Object.fromEntries(Object.keys(bad).filter((k) => bad[k]).map((k) => [k, k]))
    },
    refill() { old = task(id); if (old) { fill(); readList() } return !!old },
    left: old ? [trashBtn(t('task.delete_ask', { name: old.name }), async () => { if (await deleteTask(old)) page.close() })] : [],
    go: { id: 'task-save', text: () => t('common.save') },
    async send(force) {
      const who = v.members.filter(member)
      const input = { name: v.name.trim(), type: kind, effort: v.effort, memo: memoOn ? v.memo.trim() : '', follow: !who.length, members: who,
        ...(uses('every') && { every: v.every, unit: v.unit, months: v.months, days: v.days, rotate: v.rotate }), ...(uses('due') && { due: v.due }), ...(uses('must') && { must: v.must }),
        ...(uses('state') && moved && { state: v.state }), ...(v.rotate && (turned || !old?.rotate) && { turn: nextUp()?.id }) }
      const got = old ? await call('task.update', { id, ...(!force && { rev }), room: v.room, task: input }) : await call('task.add', { room: v.room, task: input, ...(plan && { plan }) })
      page.close()
      say(t('task.saved'))
      await load()
      document.querySelector(`#app [data-task="${id ?? got?.id}"]`)?.scrollIntoView({ block: 'nearest' })
    },
  })
  readList().catch(sayError)
}

// ---------- windows that ask the model ----------
/** A window whose middle and buttons change from step to step. */
function steps({ title, broad = false, dirty }) {
  let ask = null
  const box = h('div')
  const w = panel({ title, broad, body: box, foot: [h('span')], dirty })
  const foot = w.node.querySelector('footer')
  const shut = w.close
  w.close = () => { ask?.stop(); shut() }
  return {
    close: () => w.close(),
    open: () => w.node.isConnected,
    show(body, buttons) { box.replaceChildren(...[body].flat(Infinity).filter(Boolean)); foot.replaceChildren(...buttons.filter(Boolean)); box.parentNode.scrollTop = 0 },
    /** The answer, or null when it was stopped or failed (which is told here). */
    async ask(method, args, text) {
      ask = askModel(method, args)
      let stopped = false
      box.querySelector('.wait-here').replaceChildren(waitLine(text, () => { stopped = true; ask.stop() }))
      byId('stop').focus()
      box.querySelector('.wait-here').scrollIntoView({ block: 'nearest' })
      try {
        const got = await ask.answer
        if (stopped) say(t('ai.stopped'))
        return got
      } catch (e) { sayError(e); return null } finally { ask = null }
    },
  }
}
const waitHere = () => h('div', { class: 'wait-here', 'aria-live': 'polite' })
const facesText = (ids) => {
  const seen = ids.map(member).filter(Boolean)
  return h('span', { class: 'faces', role: 'group', 'aria-label': seen.map((m) => m.name).join(', ') || t('common.anyone') }, seen.length ? [seen.slice(0, 4).map((m) => faceOf(m)), seen.length > 4 && h('b', {}, '+' + (seen.length - 4)), seen.length < 3 && h('span', { class: 'one' }, seen.map((m) => m.name).join(', '))] : h('span', {}, t('common.anyone')))
}

// ---------- rooms and tasks from a text ----------
/** `given` is read at once. `made` is called when tasks were made from it. */
function bulkForm({ given = '', made = null } = {}) {
  let text = given, rows = null
  const page = steps({ title: t('bulk.title'), broad: true, dirty: () => !!(rows || text.trim()) })
  const chosen = () => rows.filter((r) => r.on)
  function write(why = null) {
    rows = null
    const area = h('textarea', { id: 'bulk-text', class: 'long', maxlength: 2000, value: text, placeholder: t('bulk.hint'), oninput: (e) => { text = e.target.value; left.textContent = comma(text.length) + ' / ' + comma(2000); area.removeAttribute('aria-invalid'); box.querySelector('.why')?.remove() } })
    const left = h('span', { class: 'num' }, comma(text.length) + ' / ' + comma(2000))
    const box = field(t('bulk.label'), area, { why })
    const go = btn([svg('spark', 18), t('bulk.read')], read, 'big', { id: 'bulk-read' })
    async function read() {
      if (!text.trim()) return write(t('error.text_empty'))
      area.readOnly = go.disabled = true
      const got = await page.ask('bulk.read', { text: text.trim() }, t('bulk.reading'))
      if (!page.open()) return
      if (!got) return write()
      if (!got.rows.length) return write(t('bulk.none'))
      rows = got.rows.map((r) => ({ ...r, on: !r.exists, asked: r.check ?? [], check: undefined, was: [r.name, r.room], wide: (r.check ?? []).length > 0, days: r.days ?? null, members: r.members ?? [], every: r.every ?? null, unit: r.unit ?? 'week', due: r.due ?? null, effort: r.effort ?? 1 }))
      review(got.by === 'rules')
    }
    page.show([h('p', { class: 'lead' }, t('bulk.body')), box, h('div', { class: 'ends small' }, h('span', {}, t('ai.sent')), left), waitHere()], [go])
    area.focus()
  }
  // ---- the table to check
  const exists = (r) => r.name === r.was[0] && r.room === r.was[1] ? r.exists : !!r.room && S.tasks.some((x) => x.room === r.room && same(x.name, r.name))
  const placeOf = (r) => r.room ? 'r' + r.room : 'n' + r.room_name
  const nextOf = (r) => { const all = ableFor(r.members, r.room); return all.find((m) => m.id === r.turn) ?? all[0] }
  let make, table
  function count() {
    const n = chosen().length
    make.disabled = !n
    make.textContent = n ? t('bulk.make', { n }) : t('room.make_none')
  }
  function review(byRules) {
    table = h('div')
    make = btn('', save, 'big', { id: 'bulk-make' })
    drawTable()
    page.show([byRules && rulesLine(), h('p', { class: 'lead' }, t('bulk.check', { n: rows.length })), table], [btn(t('bulk.rewrite'), () => write(), 'quiet', { id: 'bulk-rewrite' }), make])
    count()
    table.querySelector('input').focus({ preventScroll: true })
  }
  function drawTable() {
    const places = new Map()
    for (const r of rows) places.set(placeOf(r), [...(places.get(placeOf(r)) ?? []), r])
    table.replaceChildren(...[...places.values()].flatMap((group) => {
      const r = group[0], there = r.room && room(r.room)
      return [h('div', { class: 'read-room' }, scene(there ? there.kind : r.kind, true), there ? h('h3', { class: 'one' }, there.name) : [textInput('', r.room_name, (x) => { for (const y of group) y.room_name = x }, { id: null, 'aria-label': t('room.name'), onchange: () => { const at = r; drawTable(); at.node?.scrollIntoView({ block: 'nearest' }) } }), h('span', { class: 'badge new' }, t('bulk.new_room'))]), ...group.map((x) => { x.node = null; return drawRow(x) })]
    }))
  }
  function drawRow(r) {
    const redraw = (at) => { drawRow(r); r.node.querySelector(`[data-at="${at}"]`)?.focus({ preventScroll: true }) }
    const whenText = r.type === 'repeat' ? (goodEvery(r.every) ? everyText(r) : '') : r.type === 'once' ? (r.due ? everyText(r) : '') : t('task.any_time')
    const node = h('section', { class: 'read card' + (r.on ? '' : ' off'), 'aria-label': r.name },
      h('div', { class: 'read-top' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: r.on, 'data-at': 'on', 'aria-label': t('bulk.include', { name: r.name }), onchange: (e) => { r.on = e.target.checked; r.why = null; redraw('on'); count() } })),
        h('button', { class: 'read-sum', type: 'button', 'data-at': 'sum', 'aria-expanded': String(!!r.wide), onclick: () => { r.wide = !r.wide; redraw('sum') } },
          h('span', { class: 'gap' }, h('b', { class: 'two' }, r.name || t('task.name')), h('span', { class: 'sub read-when' }, whenText && h('span', {}, whenText), dots(r.effort), r.rotate && h('span', {}, svg('turns', 14), t('task.rotate')))),
          exists(r) && h('span', { class: 'badge wait' }, t('bulk.exists')), r.asked.length > 0 && h('span', { class: 'badge ask' }, t('bulk.verify')),
          S.members.length > 1 && facesText(r.members), svg(r.wide ? 'up' : 'pen', 18))),
      r.wide && editRow(r, redraw))
    r.node?.replaceWith(node)
    r.node = node
    return node
  }
  function editRow(r, redraw) {
    const label = (key, asked) => t(key) + (r.asked.includes(asked) ? ' · ' + t('bulk.verify') : '')
    const f = (key, asked, control) => { const n = field(label(key, asked), control, { why: r.why?.[asked] && t('error.' + asked) }); if (r.asked.includes(asked)) n.classList.add('asked'); return n }
    const news = new Map(rows.filter((x) => !x.room).map((x) => ['n' + x.room_name, x]))
    const move = (to) => { if (to[0] === 'r') Object.assign(r, { room: Number(to.slice(1)) }); else { const x = news.get(to); Object.assign(r, { room: null, kind: x.kind, room_name: x.room_name }) } drawTable(); r.node.scrollIntoView({ block: 'nearest' }); r.node.querySelector('[data-at="room"]')?.focus({ preventScroll: true }) }
    return h('div', { class: 'read-edit' },
      f('task.name', 'name', textInput('', r.name, (x) => { r.name = x; r.node.querySelector('.read-sum b').textContent = x || t('task.name') }, { id: null, maxlength: 60, onchange: () => redraw('name'), 'data-at': 'name' })),
      f('task.room', 'room', select(placeOf(r), [...S.rooms.map((x) => ['r' + x.id, x.name]), ...[...news.keys()].map((k) => [k, k.slice(1)])], move, { 'data-at': 'room' })),
      f('room.type', 'type', select(r.type, [['repeat', t('task.repeat')], ['once', t('task.once')], ['demand', t('task.demand')]], (x) => { r.type = x; r.why = null; redraw('type') }, { 'data-at': 'type' })),
      r.type === 'repeat' && f('task.every', 'every', everyPick(r, () => {})),
      r.type === 'once' && f('task.due', 'due', h('input', { type: 'date', value: r.due, min: S.today, 'data-at': 'due', onchange: (e) => { r.due = e.target.value || null; redraw('due') } })),
      f('effort.title', 'effort', effortPick(r.effort, (n) => { r.effort = n })),
      r.type === 'repeat' && h('div', { class: 'full' }, f('task.days', 'days', weekdayPick(r.days ?? [], (x) => { r.days = x.length ? x : null }))),
      S.members.length > 1 && h('div', { class: 'full' }, f('task.who', 'members', peoplePick(r.members.filter(member), (x) => { r.members = x; if (r.rotate) redraw('rotate') }))),
      r.type === 'repeat' && h('div', { class: 'f' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: r.rotate, 'data-at': 'rotate', onchange: (e) => { r.rotate = e.target.checked; redraw('rotate') } }), h('span', {}, t('task.rotate')))),
      r.type === 'repeat' && r.rotate && f('task.turn', 'turn', select(nextOf(r)?.id, ableFor(r.members, r.room).map((m) => [m.id, m.name]), (x) => { r.turn = Number(x) }, { 'data-at': 'turn' })))
  }
  async function save() {
    for (const r of chosen()) {
      const why = { name: !r.name.trim(), every: r.type === 'repeat' && !goodEvery(r.every), due: r.type === 'once' && (!r.due || r.due < S.today) }
      r.why = Object.values(why).some(Boolean) ? why : null
      if (r.why) { r.wide = true; drawRow(r) }
    }
    const bad = chosen().find((r) => r.why)
    if (bad) { bad.node.scrollIntoView({ block: 'center' }); const at = bad.node.querySelector('[aria-invalid]'); return (at.matches('input') ? at : at.querySelector('input')).focus({ preventScroll: true }) }
    make.disabled = true
    try {
      const got = await call('bulk.add', { rows: chosen().map((r) => ({ room: r.room, kind: r.kind, room_name: r.room_name.trim(), name: r.name.trim(), type: r.type, effort: r.effort, members: r.members.filter(member),
        every: r.type === 'repeat' ? r.every : null, unit: r.type === 'repeat' ? r.unit : null, due: r.type === 'once' ? r.due : null, days: r.type === 'repeat' ? r.days : null, rotate: r.type === 'repeat' && r.rotate, turn: r.rotate ? nextOf(r)?.id ?? null : null })) })
      page.close()
      say(t('bulk.made', { n: got.n }))
      await load()
      made?.()
    } catch (e) { sayError(e); count() }
  }
  write()
  if (given) byId('bulk-read').click()
}

// ---------- who does what ----------
function splitForm(given = null) {
  let into = idOf(given), rows = null, touched = false
  const loose = () => S.tasks.filter((x) => x.follow && !room(x.room)?.members.length).length
  const page = steps({ title: t('split.title'), dirty: () => touched })
  let scope = into || !loose() ? 'room' : 'unset'
  into ??= S.rooms.find((r) => r.count)?.id ?? S.rooms[0]?.id ?? null
  function choose() {
    rows = null
    touched = false
    const n = scope === 'unset' ? loose() : S.tasks.filter((x) => x.room === into).length
    const option = (key, text, count, extra) => h('div', { class: 'pick scope' + (scope === key ? ' on' : '') }, h('label', { class: 'check' }, h('input', { type: 'radio', name: 'scope', checked: scope === key, id: 'scope-' + key, onchange: () => { scope = key; choose(); byId('scope-' + key).focus() } }), h('span', {}, text, h('small', { class: 'more-text' }, count ? t('rooms.count', { n: count }) : t('rooms.none')))), extra)
    const go = btn([svg('spark', 18), t('split.go')], async () => {
      go.disabled = true
      const got = await page.ask('split.read', scope === 'room' ? { room: into } : {}, t('split.thinking'))
      if (!page.open()) return
      if (!got) { choose(); return byId('split-go').focus() }
      const same = (a, b) => a.length === b.length && a.every((id) => b.includes(id))
      rows = got.rows.filter((r) => task(r.task)).map((r) => ({ ...r, to: r.to.filter(member), was: task(r.task), on: true })).filter((r) => !same(r.from, r.to))
      review(got.by === 'rules')
    }, 'big', { id: 'split-go', disabled: !n })
    page.show([h('p', { class: 'lead' }, t('split.body')), option('room', given ? t('split.all', { name: room(into)?.name ?? '' }) : t('split.pick_room'), S.tasks.filter((x) => x.room === into).length, (scope === 'room' || !given) && h('div', { class: 'f' }, select(into, S.rooms.map((r) => [r.id, r.name]), (x) => { into = Number(x); scope = 'room'; choose(); byId('scope-place').focus() }, { id: 'scope-place', 'aria-label': t('task.room') }))),
      option('unset', t('split.unset'), loose(), null), h('p', { class: 'small' }, t('split.sent')), waitHere()], [go])
  }
  /** Who takes turns from now on, and who no longer does. */
  const turnsNote = (r) => {
    const x = task(r.task) ?? r.was, before = x.able.length ? x.able : S.members.map((m) => m.id), after = r.to.length ? r.to : S.members.map((m) => m.id)
    const out = before.filter((id) => !after.includes(id)).map((id) => member(id)?.name).filter(Boolean)
    return h('p', { class: 'reason turns-note' }, t('split.turns'), out.length > 0 && h('b', {}, t('split.leaves', { names: out.join(', ') })))
  }
  let apply
  const count = () => { const n = rows.filter((r) => r.on).length; apply.disabled = !n; apply.textContent = t('split.apply', { n }) }
  function review(byRules) {
    apply = btn('', save, 'big', { id: 'split-apply' })
    const back = btn(t('common.back'), () => { choose(); byId('split-go').focus() }, 'quiet', { id: 'split-back' })
    if (!rows.length) { page.show(h('div', { class: 'empty' }, h('h3', {}, t('split.none'))), [back]); return back.focus() }
    page.show([byRules && rulesLine(), h('div', {}, rows.map(drawRow))], [back, apply])
    count()
    apply.focus({ preventScroll: true })
  }
  function drawRow(r) {
    const x = task(r.task) ?? r.was
    const redraw = (at) => { drawRow(r); r.node.querySelector(`[data-at="${at}"]`)?.focus({ preventScroll: true }) }
    const node = h('section', { class: 'read card' + (r.on ? '' : ' off'), 'aria-label': x.name },
      h('div', { class: 'read-top' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: r.on, 'data-at': 'on', 'aria-label': x.name, onchange: (e) => { r.on = e.target.checked; touched = true; redraw('on'); count() } })),
        h('div', { class: 'gap' }, h('b', { class: 'two' }, x.name), h('span', { class: 'sub read-when' }, h('span', {}, room(x.room)?.name), dots(x.effort), r.rotate && h('span', { class: 'badge turn' }, svg('turns', 13), t('task.rotate'))))),
      h('div', { class: 'swap' }, h('div', {}, h('small', { class: 'sub' }, t('split.now')), facesText(r.from)), svg('right', 18),
        h('button', { type: 'button', 'data-at': 'to', 'aria-expanded': String(!!r.wide), 'aria-label': t('split.edit', { name: x.name }), onclick: () => { r.wide = !r.wide; redraw('to') } }, h('small', { class: 'sub' }, t('split.to')), h('span', { class: 'to' }, facesText(r.to), svg(r.wide ? 'up' : 'pen')))),
      r.wide && h('div', { class: 'read-people' }, peoplePick(r.to, (ids) => { r.to = ids; r.on = touched = true; r.node.querySelector('.turns-note')?.replaceWith(turnsNote(r)); r.node.querySelector('.to').replaceChildren(facesText(ids), svg('up')); r.node.querySelector('[data-at="on"]').checked = true; r.node.classList.remove('off'); count() })),
      r.rotate && turnsNote(r),
      r.why && h('p', { class: 'reason' }, h('span', { class: 'sub' }, t('split.why') + ' '), r.why))
    r.node?.replaceWith(node)
    r.node = node
    return node
  }
  async function save() {
    apply.disabled = true
    try {
      const got = await call('split.apply', { rows: rows.filter((r) => r.on).map((r) => ({ task: r.task, rev: r.rev, to: r.to.filter(member) })) })
      page.close()
      await load()
      say([t('split.applied', { n: got.n }), got.skipped > 0 && t('ai.skipped', { n: got.skipped })].filter(Boolean).join('. '), { ms: 6000, act: got.n > 0 && [t('common.undo'), () => run(() => call('split.undo', { undo: got.undo }))] })
    } catch (e) { sayError(e); count() }
  }
  choose()
  byId('split-go').focus()
}

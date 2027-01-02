// The day: seven dates, how much of the effort is done, the tasks by room, and the windows that change the plan.
let dayView = null
/** What is being told in words outlives the screen: `text` is still written, `ask` is on its way, `got` waits to be looked at. */
const dayTell = { text: '', ask: null, got: null, none: false }

async function loadDay(next) {
  const limited = next.members.find((m) => m.id === next.me)?.role === 'limited'
  if (!U.day || U.day < next.today || U.day > addDays(next.today, 6)) U.day = next.today
  next.day = await call('day', { day: U.day, all: next.view.all && !limited })
}
const dayOfAll = () => S.view.all && free()

function drawDay(main) {
  if (!S.day) return
  if (!main.firstChild) buildDay(main)
  const v = dayView
  v.week.replaceChildren(...[0, 1, 2, 3, 4, 5, 6].map((n) => {
    const day = addDays(S.today, n)
    return h('button', { type: 'button', 'data-day': day, 'data-key': 'day-' + day, 'aria-pressed': String(day === U.day), 'aria-label': dateText(day), onclick: () => dayGo(day) }, intl({ weekday: 'short' }).format(asDate(day)), h('b', { class: 'num' }, asDate(day).getDate()))
  }))
  dayPoints(v)
  const adds = free() && S.rooms.length > 0
  v.add.replaceChildren(...(adds ? [adder('add-plan', t('day.add'), dayAdds(), { cls: 'add' })] : []))
  v.tools.classList.toggle('few', !free())
  const tool = (id, icon, text, onclick, extra = {}) => h('button', { class: 'btn line', type: 'button', id, 'data-key': id, onclick, ...extra }, svg(icon), h('span', {}, text))
  v.tools.replaceChildren(...[
    free() && tool('all', 'users', t('day.all'), () => run(() => call('view.set', { all: !S.view.all })), { class: 'btn', 'aria-pressed': String(S.view.all) }),
    tool('alarms', 'clock', t('day.alarm'), () => alarmSheet()),
    tool('share', 'share', t('day.share'), shareSheet),
    free() && tool('replan', 'refresh', t('day.replan'), dayReplan),
  ].filter(Boolean))
  v.tell.hidden = !free() || U.day !== S.today || !S.tasks.length
  drawTell()
  v.short.replaceChildren(...(free() && S.tasks.length && S.short > 0 ? [h('button', { class: 'note-line short-line', type: 'button', id: 'day-short', 'data-key': 'day-short', onclick: () => amountForm() }, svg('must'), h('span', { class: 'gap' }, t('day.short', { n: S.short })), h('b', {}, t('day.zero_go')), svg('right'))] : []))
  v.lines.replaceChildren(...dayLines())
  dayDid(v.did)
  main.querySelectorAll(':scope > .fab, :scope > .fab-menu').forEach((x) => x.remove())
  // The round button would lie over the buttons of an open card.
  if (adds && !U.open) main.append(...adder('add-plan-round', t('day.add'), dayAdds(), { fab: true }).filter(Boolean))
}
function buildDay(main) {
  const v = dayView = {
    week: h('div', { class: 'week', role: 'group', 'aria-label': t('tab.day') }),
    title: h('span', { class: 'gap' }), gear: h('span', { class: 'slot' }), cheer: h('p', { class: 'cheer' }), fill: h('i'), pct: h('b', { class: 'num' }), of: h('p', { class: 'of' }),
    add: h('div', { class: 'slot' }), tools: h('div', { class: 'tools' }), short: h('div', { class: 'slot' }), lines: h('div', { class: 'lines' }), did: h('details', { class: 'did', open: true }),
  }
  v.meter = h('div', { class: 'meter' }, v.fill, v.pct)
  const points = h('section', { class: 'points card' }, h('header', {}, svg('star', 18), v.title, v.gear), h('div', { class: 'in' }, v.cheer, v.meter, v.of))
  v.text = h('textarea', { id: 'tell-text', maxlength: 500, rows: 2, placeholder: t('tell.hint'), value: dayTell.text, 'aria-describedby': 'tell-sent',
    oninput: (e) => { dayTell.text = e.target.value; if (dayTell.none) { dayTell.none = false; drawTell() } },
    onkeydown: (e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); sendTell() } } })
  v.send = h('div', { class: 'slot' })
  v.note = h('div', { class: 'slot' })
  v.tell = h('section', { class: 'tell card' }, h('label', { for: 'tell-text' }, svg('spark'), t('tell.label')), v.text, v.send, v.note, h('p', { class: 'sub sent', id: 'tell-sent' }, t('ai.sent')))
  v.list = h('div', { class: 'list' }, v.week, v.short, v.lines, v.did)
  v.all = h('div', { class: 'wide day' }, h('div', { class: 'aside' }, points, v.add, v.tools, v.tell), v.list)
  main.replaceChildren(v.all)
}
function dayGo(day) {
  if (day === U.day) return
  Object.assign(U, { day, open: null, menu: null })
  dayView.list.scrollTop = dayView.all.scrollTop = 0
  load()
}
const dayAdds = () => [['day', t('day.from_depot'), depotSheet], ['plus', t('day.once'), () => taskForm({ type: 'once', plan: { day: U.day, member: S.me } })]]

function dayPoints(v) {
  const { done, total, pct } = S.day.points, today = U.day === S.today
  v.title.textContent = t(today ? 'day.today' : 'day.other')
  v.gear.replaceChildren(...(free() ? [h('button', { class: 'round plain', type: 'button', id: 'amounts', 'data-key': 'amounts', 'aria-label': t('day.amounts'), title: t('day.amounts'), onclick: () => amountForm() }, svg('gear', 18))] : []))
  v.cheer.textContent = t(!total ? 'day.nothing' : !today ? 'day.cheer_future' : pct >= 100 ? 'day.cheer3' : pct >= 50 ? 'day.cheer2' : pct > 0 ? 'day.cheer1' : 'day.cheer0')
  v.meter.classList.toggle('full', pct >= 100)
  v.fill.style.width = pct + '%'
  v.pct.textContent = percentText(pct)
  v.of.textContent = total ? t('day.of', { total, done }) : ''
}

function dayLines() {
  const { rows, did, zero } = S.day
  if (!S.tasks.length) return [emptyBox('house', t('day.no_tasks'), t('day.no_tasks_body'), free() && btn(t('day.go_rooms'), () => pickTab('rooms'), 'main-act'))]
  if (!rows.length) {
    if (did.length) return [emptyBox('living', t(U.day === S.today ? 'day.finished' : 'day.nothing'), null)]
    if (zero && !dayOfAll()) return [emptyBox('bedroom', t('day.zero'), t('amount.body'), free() && btn(t('day.zero_go'), () => amountForm(), 'main-act'))]
    return [emptyBox('living', t('day.nothing'), null, free() && btn(t('day.add'), depotSheet))]
  }
  const on = { edit: (x) => taskForm({ task: x }), give: (row) => giveSheet(backTo(row)), alarm: (row) => alarmSheet(backTo(row)), out: takeOut, pin: (row) => run(() => call('plan.pin', { id: row.id, pinned: !row.pinned })) }
  const out = []
  let at = null
  for (const row of rows) {
    const x = task(row.task)
    if (!x) continue
    if (x.room !== at) { at = x.room; out.push(h('h2', { class: 'room-name' }, h('span', { class: 'two' }, room(at)?.name))) }
    out.push(taskCard(x, { row, faces: [row.member], on }))
  }
  return out
}
/** The buttons under a card are gone once pressed, so the window gives the focus back to the card. */
function backTo(row) {
  document.querySelector(`[data-key="p${row.id}"]`)?.focus({ preventScroll: true })
  return row
}
/** The face of someone who may have been deleted since. */
const faceOnce = (id) => member(id) ? faceOf(member(id)) : h('span', { class: 'face tile', 'aria-hidden': 'true' }, svg('user', 16))
function dayDid(box) {
  const { did } = S.day
  box.hidden = !did.length
  box.replaceChildren(h('summary', { 'data-key': 'did' }, t('day.did', { n: did.length })), h('div', { class: 'card' }, did.map((x) => h('div', { class: 'row' }, x.waiting ? h('span', { class: 'ok later', 'aria-hidden': 'true' }, svg('clock', 14)) : okMark(),
    h('span', { class: 'gap two' }, x.name), x.waiting && h('span', { class: 'badge wait' }, t('day.did_wait')), h('span', { class: 'sub num' }, t('points', { n: x.points })), S.members.length > 1 && h('span', { class: 'slot', role: 'img', 'aria-label': x.member_name, title: x.member_name }, faceOnce(x.member))))))
}

// ---------- changing the plan ----------
const planBack = (undo) => ({ act: [t('common.undo'), () => run(() => call('plan.restore', { undo }))], ms: 6000 })
const takeOut = (row) => run(async () => { const { undo } = await call('plan.remove', { id: row.id }); say(t('day.removed', { name: task(row.task).name }), planBack(undo)) })
async function dayReplan() {
  if (!await confirmAsk(t('day.replan_ask'), t('day.replan_body'), t('day.replan'))) return
  await run(async () => { await call('plan.replan'); say(t('day.replanned')) })
}
const loadText = (id) => { const { used = 0, cap = 0 } = S.day.loads[id] ?? {}; return cap ? t('give.load', { used, cap }) : t('give.rest') }
const usual = (x, id) => !x.able.length || x.able.includes(id)

function giveSheet(row) {
  const x = task(row.task)
  const give = (to) => {
    w.close()
    if (to === row.member) return
    run(async () => {
      const { undo } = await call('plan.give', { id: row.id, to })
      say(to ? t('day.given', { task: x.name, name: member(to).name }) : t('day.removed', { name: x.name }), planBack(undo))
    })
  }
  const line = (m) => h('button', { type: 'button', 'data-member': m.id, 'aria-pressed': String(m.id === row.member), onclick: () => give(m.id) }, faceOf(m),
    h('span', { class: 'gap' }, h('b', { class: 'one' }, m.name), h('span', { class: 'sub' }, loadText(m.id), !usual(x, m.id) && ' · ' + t('give.not_usual'))), m.id === row.member && okMark())
  const w = sheet({ title: t('give.title', { name: x.name }), body: h('div', { class: 'persons' }, S.members.map(line), h('button', { type: 'button', id: 'give-nobody', onclick: () => give(null) }, h('span', { class: 'face tile' }, svg('out', 20)), h('b', {}, t('give.nobody')))) })
}

/** Tasks nobody planned for the day, to give several of them at once. */
function depotSheet() {
  const pick = new Set()
  let to = S.me, dirty = false, able = false, text = ''
  const list = h('div', { class: 'depot' }), tops = h('div', { class: 'chips' }), who = h('div')
  const go = btn('', async () => {
    const tasks = [...pick], name = member(to).name
    w.close()
    await run(async () => { await call('plan.add', { day: U.day, member: to, tasks }); say(t('depot.given', { name, n: tasks.length })) })
  }, 'main-act big', { id: 'depot-go' })
  const find = h('input', { type: 'search', id: 'depot-find', class: 'search-text', maxlength: 60, placeholder: t('rooms.search_hint'), 'aria-label': t('rooms.search'), oninput: (e) => { text = e.target.value.trim().toLocaleLowerCase(lang); redraw() } })
  const open = () => S.tasks.filter((x) => !x.wait && S.day.taken[x.id] !== to && (!able || usual(x, to)))
  const dirt = (x) => x.paused ? 1000 : x.clean ?? -1
  const line = (x) => {
    const holder = member(S.day.taken[x.id])
    return h('label', { class: 'check line', 'data-id': 'x' + x.id }, h('input', { type: 'checkbox', checked: pick.has(x.id), 'data-pick': x.id, onchange: (e) => { e.target.checked ? pick.add(x.id) : pick.delete(x.id); foot() } }),
      h('span', { class: 'gap' }, h('span', { class: 'two' }, x.name), h('small', { class: 'more-text sub' }, [dirty && room(x.room)?.name, everyText(x), holder && t('depot.has', { name: holder.name }), !usual(x, to) && t('give.not_usual')].filter(Boolean).join(' · '))),
      holder && faceOf(holder), h('span', { class: 'amount' }, dots(x.effort), x.paused ? h('small', { class: 'sub' }, t('task.paused')) : x.clean != null && h('span', { class: 'bar t-' + toneOf(x.clean), role: 'img', 'aria-label': t('clean.pct', { n: x.clean }) }, h('i', { style: `width:${x.clean}%` }))))
  }
  const foot = () => { go.disabled = !pick.size; go.textContent = pick.size ? t('depot.give', { name: member(to).name, n: pick.size }) : t('depot.pick') }
  const redraw = () => {
    const key = document.activeElement?.dataset?.v
    const fit = open()
    for (const id of pick) if (!fit.some((x) => x.id === id)) pick.delete(id)
    const all = fit.filter((x) => x.name.toLocaleLowerCase(lang).includes(text))
    const chip = (v, on, text, act) => h('button', { class: 'chip', type: 'button', 'data-v': v, 'aria-pressed': String(on), onclick: () => { act(); redraw() } }, text)
    tops.replaceChildren(chip('room', !dirty, t('depot.by_room'), () => { dirty = false }), chip('dirty', dirty, t('depot.by_dirty'), () => { dirty = true }), h('span', { class: 'gap' }), chip('able', able, t('depot.can_only'), () => { able = !able }))
    list.replaceChildren(...(!all.length ? [h('p', { class: 'sub none' }, t(fit.length ? 'rooms.not_found' : 'depot.none'))]
      : dirty ? all.toSorted((a, b) => dirt(a) - dirt(b)).map(line)
        : S.rooms.flatMap((r) => { const own = all.filter((x) => x.room === r.id); return own.length ? [h('h3', {}, h('span', { class: 'one' }, r.name)), ...own.map(line)] : [] })))
    foot()
    if (key) tops.querySelector(`[data-v="${key}"]`)?.focus({ preventScroll: true })
  }
  if (dayOfAll() && S.members.length > 1) who.append(h('p', { class: 'sub' }, t('depot.who')), peoplePick([to], ([id]) => { to = id; redraw() }, { none: null, one: true }))
  redraw()
  const w = sheet({ title: t('depot.title'), body: [who, h('div', { class: 'find-line' }, find), tops, list], foot: [go] })
  w.follow = () => { if (!member(to)) return w.close(); redraw() }
}

// ---------- when to be told ----------
/** A time is written piece by piece, so it is saved when the hand rests or leaves the field. */
function timeField(label, value, save) {
  let last = value, rest
  const commit = () => {
    clearTimeout(rest)
    const v = field.value
    if (!v || v === last) return
    last = v
    // It is saved, so what comes from elsewhere now may take its place.
    if (TYPED.field === field) TYPED.field = null
    save(v)
  }
  const field = h('input', { type: 'time', value, 'aria-label': label, oninput: () => { clearTimeout(rest); rest = setTimeout(commit, 1200) }, onblur: commit, onkeydown: (e) => { if (e.key === 'Enter') commit() } })
  return field
}
const clockText = (date) => `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`
/** Seven in the evening, or the next hour when that is gone today. */
function alarmGuess() {
  const now = clockText(new Date())
  if (U.day !== S.today || now < '19:00') return '19:00'
  return now < '23:00' ? `${Number(now.slice(0, 2)) + 1}:00` : '23:59'
}
function alarmSheet(target = null) {
  const day = U.day, daily = h('section', { class: 'alarm-day', 'data-id': 'daily' }), list = h('div', { class: 'alarm-rows' })
  let rows = S.day.rows.map((row) => ({ ...row, why: null }))
  const save = async (work, done) => { try { await work(); say(done) } catch (e) { sayError(e) } await load() }
  let alarm = me().alarm
  const setDaily = (at) => { alarm = at; drawDaily(); save(() => call('member.alarm', { id: S.me, alarm: at }), at ? t('alarm.saved', { time: at }) : t('alarm.cleared')) }
  const drawDaily = () => daily.replaceChildren(checkbox(t('alarm.daily'), !!alarm, (on) => { setDaily(on ? '19:00' : null); byId('alarm-daily').focus() }, { body: t('alarm.daily_body', { name: me().name }), id: 'alarm-daily' }), ...(alarm ? [timeField(t('alarm.daily'), alarm, (at) => { alarm = at; save(() => call('member.alarm', { id: S.me, alarm: at }), t('alarm.saved', { time: at })) })] : []))
  const setRow = async (row, at) => {
    const had = row.why, same = !!at === !!row.remind
    row.why = null
    try { await call('plan.remind', { id: row.id, at }); row.remind = at; say(at ? t('alarm.saved', { time: at }) : t('alarm.cleared')) } catch (e) { row.why = errorText(e) }
    // A new field would lose the part of the time that is being written.
    if (!same || had !== row.why) drawRows()
    await load()
  }
  const drawRow = (row) => {
    const x = task(row.task)
    if (!x) return null
    const set = async () => { await setRow(row, alarmGuess()); focusRow(row) }
    return h('div', { class: 'alarm-row', 'data-id': row.id, 'data-row': row.id }, dayOfAll() && S.members.length > 1 && h('span', { class: 'slot', role: 'img', 'aria-label': member(row.member)?.name }, faceOnce(row.member)),
      h('span', { class: 'gap two' }, x.name),
      row.remind ? [timeField(t('alarm.time', { name: x.name }), row.remind, (at) => setRow(row, at)), icoBtn('x', t('alarm.clear', { name: x.name }), async () => { await setRow(row, null); focusRow(row) })]
        : h('button', { class: 'btn small', type: 'button', 'aria-label': t('alarm.time', { name: x.name }), onclick: set }, svg('clock'), t('alarm.set')),
      row.why && h('p', { class: 'why', role: 'alert' }, row.why))
  }
  const focusRow = (row) => list.querySelector(`[data-row="${row.id}"] :is(input, .btn)`)?.focus()
  // Someone may already be in the next field when the last one is saved.
  const drawRows = () => {
    const at = document.activeElement?.closest?.('.alarm-row')?.dataset.row
    list.replaceChildren(...(rows.length ? rows.map(drawRow).filter(Boolean) : [h('p', { class: 'sub none' }, t(U.day === S.today ? 'alarm.none' : 'day.nothing'))]))
    if (at) focusRow({ id: at })
  }
  drawDaily()
  drawRows()
  const w = sheet({ title: t('alarm.title'), foot: [btn(t('common.close'), () => w.close(), 'main-act big')], body: [daily, h('p', { class: 'note-line info' }, svg('bell'), t('alarm.note')), free() && [h('h3', { class: 'alarm-title' }, U.day === S.today ? t('alarm.tasks') : dateText(U.day)), list]] })
  /** Rows that changed elsewhere are drawn again, all others are left alone: one may hold half a time. */
  w.follow = () => {
    const writing = (node) => !!TYPED.field && !!node?.contains(TYPED.field)
    if (!me()) return w.close()
    if (me().alarm !== alarm && !writing(daily)) { alarm = me().alarm; drawDaily() }
    if (U.day !== day) return
    const was = new Map(rows.map((row) => [row.id, row]))
    if (rows.length === S.day.rows.length && S.day.rows.every((row) => was.has(row.id))) {
      for (const row of S.day.rows) {
        const old = was.get(row.id), node = list.querySelector(`[data-row="${row.id}"]`)
        if (old.remind === row.remind || writing(node)) continue
        old.remind = row.remind
        node?.replaceWith(drawRow(old))
      }
    } else if (!writing(list)) {
      rows = S.day.rows.map((row) => ({ ...row, why: was.get(row.id)?.why ?? null }))
      drawRows()
    }
  }
  if (target) { const at = list.querySelector(`[data-row="${target.id}"]`); at?.classList.add('here'); at?.scrollIntoView({ block: 'nearest' }); focusRow(target) }
}

async function shareSheet() {
  let text
  try { ({ text } = await call('plan.text', { day: U.day, all: dayOfAll() })) } catch (e) { return sayError(e) }
  const area = h('textarea', { class: 'share-text', readOnly: true, value: text, 'aria-label': t('share.title'), rows: Math.min(14, text.split('\n').length + 1) })
  const copy = async () => {
    let ok = true
    try { await navigator.clipboard.writeText(text) } catch { area.focus(); area.select(); ok = document.execCommand('copy') }
    if (ok) say(t('common.copied'))
    else say(t('error.failed'), { error: true })
  }
  sheet({ title: t('share.title'), body: [h('p', { class: 'sub share-note' }, t('share.body')), area], foot: [btn([svg('copy'), t('common.copy')], copy, 'main-act big', { id: 'copy', 'data-first': true })] })
}

// ---------- how much each weekday takes ----------
const amountQueue = new Map()
let amountBusy = false, amountRest = null
/** One at a time and only the last of each weekday, so a slow answer never brings an older number back. */
async function saveAmount(id, weekday, points) {
  amountQueue.set(`${id}-${weekday}`, { id, weekday, points })
  clearTimeout(amountRest)
  if (amountBusy) return
  amountBusy = true
  while (amountQueue.size) {
    const [key, args] = amountQueue.entries().next().value
    amountQueue.delete(key)
    try { await call('member.points', args) } catch (e) { sayError(e) }
  }
  amountBusy = false
  clearTimeout(amountRest)
  amountRest = setTimeout(() => { amountRest = null; load() }, 1000)
}
function amountForm(id = S.me) {
  let points = new Map(S.members.map((m) => [m.id, [...m.points]]))
  const rows = h('div', { class: 'amount-rows' }), notes = h('div', { class: 'notes', role: 'status' })
  const note = () => {
    const have = [...points.values()].flat().reduce((a, b) => a + b, 0), short = S.need - have, low = points.get(id).some((n) => n < S.floor)
    notes.replaceChildren(...[short > 0 && h('p', { class: 'note-line' }, t('amount.short', { need: S.need, have, short })), low && h('p', { class: 'note-line low' }, t('amount.floor', { n: S.floor }))].filter(Boolean))
  }
  let drawn
  const redraw = () => {
    drawn = points.get(id)
    rows.replaceChildren(...drawn.map((n, day) => h('div', { class: 'amount-row', 'data-id': day }, h('span', { class: 'day-name' }, weekdayText(day)), amountWheel(day, n, (v) => { points.get(id)[day] = v; saveAmount(id, day, v); note() }))))
    note()
  }
  redraw()
  const w = panel({ title: t('amount.title'), body: [S.members.length > 1 && peoplePick([id], ([m]) => { id = m; redraw() }, { none: null, one: true }), h('p', { class: 'amount-note' }, t('amount.body')), rows], foot: [notes] })
  w.follow = () => {
    if (!member(id)) return w.close()
    // What was read before the last number was saved would bring an older one back.
    if (amountBusy || amountRest) return
    points = new Map(S.members.map((m) => [m.id, points.has(m.id) && m.points.every((n, day) => n === points.get(m.id)[day]) ? points.get(m.id) : [...m.points]]))
    if (points.get(id) !== drawn) redraw()
    else note()
  }
}
/** A strip of numbers that slides sideways; the one in the middle is chosen. */
function amountWheel(day, value, onchange) {
  const name = weekdayText(day, 'long'), clamp = (v) => Math.max(0, Math.min(99, v))
  const cells = h('div', { class: 'cells' })
  const strip = h('div', { class: 'strip', role: 'spinbutton', tabindex: 0, 'aria-label': name, 'aria-valuemin': 0, 'aria-valuemax': 99 }, cells)
  const set = (v) => { v = clamp(v); if (v === value) return; value = v; redraw(); onchange(v) }
  const step = (icon, key, by) => icoBtn(icon, t(key, { day: name }), () => set(value + by))
  const box = h('div', { class: 'wheel' }, step('minus', 'amount.less', -1), strip, step('plus', 'amount.more', 1))
  const redraw = () => {
    strip.setAttribute('aria-valuenow', value)
    strip.setAttribute('aria-valuetext', value ? t('points', { n: value }) : t('amount.rest'))
    box.classList.toggle('low', value < S.floor)
    cells.replaceChildren(...[-3, -2, -1, 0, 1, 2, 3].map((d) => { const v = value + d; return h('button', { type: 'button', tabindex: -1, 'aria-hidden': 'true', disabled: v < 0 || v > 99, class: d ? null : 'mid num', onclick: () => set(v) }, v < 0 || v > 99 ? '' : !d && !v ? [comma(0), h('small', {}, t('amount.rest'))] : comma(v)) }))
  }
  let from = null, moved = false, rolled = 0
  strip.addEventListener('pointerdown', (e) => { if (e.button === 0) { from = { x: e.clientX, value }; moved = false } })
  strip.addEventListener('pointermove', (e) => {
    if (!from) return
    const dx = e.clientX - from.x, wide = strip.clientWidth / 5
    if (!moved && Math.abs(dx) < 6) return
    if (!moved) { moved = true; strip.setPointerCapture(e.pointerId); cells.classList.add('held') }
    const next = clamp(from.value - Math.round(dx / wide)), left = dx - (from.value - next) * wide
    set(next)
    cells.style.transform = `translateX(${Math.max(-wide / 2, Math.min(wide / 2, left))}px)`
  })
  const end = () => { from = null; cells.classList.remove('held'); cells.style.transform = '' }
  strip.addEventListener('pointerup', end)
  strip.addEventListener('pointercancel', end)
  strip.addEventListener('click', (e) => { if (moved) { e.stopPropagation(); moved = false } }, true)
  strip.addEventListener('wheel', (e) => {
    if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return
    e.preventDefault()
    rolled += e.deltaX
    const by = Math.trunc(rolled / 24)
    if (by) { rolled -= by * 24; set(value + by) }
  }, { passive: false })
  strip.addEventListener('keydown', (e) => {
    const to = { ArrowLeft: value - 1, ArrowDown: value - 1, ArrowRight: value + 1, ArrowUp: value + 1, PageDown: value - 5, PageUp: value + 5, Home: 0, End: 99 }[e.key]
    if (to === undefined) return
    e.preventDefault()
    set(to)
  })
  redraw()
  return box
}

// ---------- telling in words ----------
function drawTell() {
  const v = dayView
  if (!v) return
  const held = v.tell.contains(document.activeElement) && document.activeElement !== v.text
  v.send.replaceChildren(dayTell.ask ? h('button', { class: 'btn', type: 'button', id: 'stop', onclick: () => dayTell.ask?.stop() }, spin(), h('span', {}, `${t('tell.reading')} · ${t('common.stop')}`))
    : dayTell.got ? btn([svg('check'), t('tell.see')], showTell, '', { id: 'tell-see' }) : btn([svg('send'), t('tell.send')], sendTell, '', { id: 'tell-send' }))
  v.note.replaceChildren(...(dayTell.none ? [h('p', { class: 'note-line', role: 'alert' }, t('tell.none'))] : dayTell.got ? [h('p', { class: 'note-line info', role: 'status' }, t('tell.ready'))] : []))
  if (held) v.send.firstChild.focus({ preventScroll: true })
}
async function sendTell() {
  if (dayTell.ask) return
  const text = dayTell.text.trim()
  if (!text) { say(t('error.text_empty'), { error: true }); return dayView.text.focus() }
  const ask = askModel('tell.read', { text })
  Object.assign(dayTell, { ask, got: null, none: false })
  drawTell()
  let got = null
  try { got = await ask.answer; if (!got) say(t('ai.stopped')) } catch (e) { sayError(e) }
  dayTell.ask = null
  if (got) { if (got.moves.length + got.dones.length + got.missed.length) dayTell.got = got; else dayTell.none = true }
  drawTell()
  if (!dayTell.got) return
  if (U.tab === 'day' && !layers.length && !U.busy) showTell()
  else say(t('tell.ready'), { act: [t('tell.see'), showTell], ms: 10000 })
}
/** What was understood, to check and correct before anything changes. */
function showTell() {
  const { got } = dayTell
  if (!got) return
  dayTell.got = null
  drawTell()
  let touched = false
  const OUT = 'out'
  const moves = got.moves.map((x) => ({ ...x, on: true, from: x.member })), dones = got.dones.map((x) => ({ ...x, on: !x.exists && !!x.day && !!x.member }))
  const missed = [...got.missed]
  const picked = () => [...moves, ...dones].filter((x) => x.on)
  const go = btn('', async () => {
    const bad = dones.find((x) => x.on && (!x.day || !x.member))
    if (bad) return say(t(bad.day ? 'error.member' : 'error.day'), { error: true })
    go.disabled = true
    const bare = ({ on, from, ...x }) => x
    const ok = await run(async () => {
      const { n, skipped } = await call('tell.apply', { moves: moves.filter((x) => x.on).map(bare), dones: dones.filter((x) => x.on).map(bare) })
      say([t('tell.applied', { n }), skipped && t('ai.skipped', { n: skipped })].filter(Boolean).join(' '))
    })
    if (!ok) return foot()
    dayTell.text = dayView.text.value = ''
    w.close()
  }, 'main-act big', { id: 'tell-apply' })
  const foot = () => { const n = picked().length; go.disabled = !n; go.textContent = t('tell.apply', { n }) }
  const change = (x, set) => (value) => { set(value); x.on = touched = true; redraw() }
  const who = (value, onchange, out) => select(value, [...(value === '' ? [['', '—']] : []), ...S.members.map((m) => [m.id, m.name]), ...(out ? [[OUT, t('tell.drop')]] : [])], onchange, { 'aria-label': t(out ? 'split.to' : 'approve.who') })
  const line = (x, under, badge, ...fields) => h('div', { class: 'tell-line card' + (x.on ? '' : ' off') }, checkbox([h('span', { class: 'two' }, task(x.task)?.name), under && h('small', { class: 'more-text sub' }, under), badge && h('span', { class: 'badge wait' }, badge)], x.on, (on) => { x.on = on; touched = true; redraw() }), h('div', { class: 'to' }, fields))
  const days = (n, way) => Array.from({ length: n }, (_, i) => { const d = addDays(S.today, i * way); return [d, dateText(d, 'short')] })
  const ahead = days(7, 1), past = days(31, -1)
  const moveLine = (x) => line(x, `${member(x.from)?.name} · ${dateText(x.day, 'short')}`, null, svg('right'), who(x.to ?? OUT, change(x, (v) => { x.to = v === OUT ? null : Number(v); x.to_day = x.to ? x.to_day ?? x.day : null }), true),
    x.to && select(x.to_day ?? x.day, ahead, change(x, (v) => { x.to_day = v }), { 'aria-label': t('approve.day') }))
  const doneLine = (x) => line(x, null, x.exists ? t('tell.exists') : !x.day || !x.member ? t('bulk.verify') : member(x.member)?.role === 'limited' ? t('day.did_wait') : null, who(x.member ?? '', change(x, (v) => { x.member = Number(v) }), false),
select(x.day ?? '', [...(x.day ? [] : [['', '—']]), ...past], change(x, (v) => { x.day = v; x.exists = false }), { 'aria-label': t('approve.day') }))
  const missLine = (x) => h('div', { class: 'tell-line missed card' }, h('div', { class: 'gap' }, h('b', { class: 'said-words' }, x.words), h('small', { class: 'more-text sub' }, t('tell.why_' + x.why, { name: member(x.member)?.name ?? '' }))),
    x.why === 'no_chore' && h('button', { class: 'btn small', type: 'button', 'data-key': 'make-missed', onclick: () => bulkForm({ given: x.words, made: () => { missed.splice(missed.indexOf(x), 1); redraw(); if (!moves.length && !dones.length && !missed.length) w.close() } }) }, svg('plus'), t('tell.make')))
  const box = h('div', { class: 'tell-lines' })
  const redraw = () => {
    const all = 'input, select', at = [...box.querySelectorAll(all)].indexOf(document.activeElement)
    box.replaceChildren(...[got.by === 'rules' && rulesLine(), moves.length > 0 && h('h3', {}, t('tell.moves')), ...moves.map(moveLine), dones.length > 0 && h('h3', {}, t('tell.dones')), ...dones.map(doneLine), missed.length > 0 && h('h3', {}, t('tell.missed')), ...missed.map(missLine)].filter(Boolean))
    if (at >= 0) box.querySelectorAll(all)[at]?.focus()
    foot()
  }
  redraw()
  const w = panel({ title: t('tell.title'), body: box, foot: [moves.length || dones.length ? go : btn(t('common.close'), () => w.close(), 'big', { id: 'tell-close' })], dirty: () => touched })
}

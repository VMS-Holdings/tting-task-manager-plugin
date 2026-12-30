// What every screen is made of: people, dates, the card of a task, windows over the screen, and fields.
// `S` is what is saved, `U` is what only the screen knows.
let S = null
const U = { tab: null, room: null, day: null, open: null, menu: null, filling: null, search: null, active: true }

// ---------- people, rooms, tasks ----------
const member = (id) => S.members.find((m) => m.id === id)
const me = () => member(S.me)
/** False for a person who may only do their own tasks. */
const free = () => !!me() && me().role !== 'limited'
const task = (id) => S.tasks.find((x) => x.id === id)
const room = (id) => S.rooms.find((r) => r.id === id)
function faceOf(m, cls = '') {
  const span = h('span', { class: 'face ' + cls, title: m?.name, 'aria-hidden': 'true' })
  const drawn = /^face:(\d+)$/.exec(m?.photo ?? '')
  if (m && !drawn) span.append(h('img', { src: m.photo, alt: '' }))
  else span.innerHTML = face(drawn ? Number(drawn[1]) : 2)
  return span
}

// ---------- days ----------
const asDate = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const asDay = (date) => `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
const addDays = (day, n) => { const d = asDate(day); d.setDate(d.getDate() + n); return asDay(d) }
const intl = (options) => new Intl.DateTimeFormat(lang, options)
/** With the year when it is not this one. `weekday`: 'long', 'short' or false. */
const dateText = (day, weekday = 'long', month = 'long') => intl({ month, day: 'numeric', ...(weekday && { weekday }), ...(day.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }) }).format(asDate(day))
/** 0 is Monday. */
const weekdayText = (n, style = 'short') => intl({ weekday: style }).format(new Date(2024, 0, 1 + n))
const monthText = (n, style = 'short') => intl({ month: style }).format(new Date(2024, n - 1, 1))
/** Every day but only on some weekdays reads as those weekdays. */
const everyText = (x) => x.type === 'repeat' ? [!(x.days?.length && x.unit === 'day' && x.every === 1) && t('every.' + x.unit, { n: x.every }), x.days?.map((d) => weekdayText(d)).join(', ')].filter(Boolean).join(' · ') : x.type === 'once' ? t('task.due_on', { date: dateText(x.due, false) }) : t('task.any_time')

// ---------- small parts ----------
const dots = (n) => h('span', { class: 'dots', role: 'img', 'aria-label': t('effort.n', { n }) }, [1, 2, 3].map((i) => h('i', { class: i <= n && 'on' })))
const toneOf = (pct) => pct > 50 ? 'green' : pct > 25 ? 'yellow' : 'red'
const cleanBar = ({ clean, late }) => h('span', { class: 'clean t-' + toneOf(clean) },
  h('span', { class: 'bar', role: 'img', 'aria-label': t('clean.pct', { n: clean }) }, h('i', { style: `width:${clean}%` })), t('clean.' + (late ? 'late' : toneOf(clean))))
const okMark = (size = 14) => h('span', { class: 'ok', 'aria-hidden': 'true' }, svg('check', size))
const emptyBox = (kind, title, body, ...acts) => h('div', { class: 'empty' }, h('span', { class: 'art' }, scene(kind)), h('h3', {}, title), body && h('p', { class: 'sub' }, body), acts)
const press = (on, text, icon, onclick, extra = {}) => h('button', { class: 'btn', type: 'button', 'aria-pressed': String(on), onclick, ...extra }, text, icon && svg(icon))

/** A round + on a narrow screen, a wide button elsewhere. `items`: [icon, text, act]. */
function adder(name, text, items, { fab = false, cls = '' } = {}) {
  const on = U.menu === name
  const toggle = (e) => { e.stopPropagation(); if (items.length === 1) return items[0][2](); U.menu = on ? null : name; draw() }
  const menu = on && h('div', { class: 'fab-menu', role: 'menu' }, items.map(([icon, label, act]) => h('button', { type: 'button', role: 'menuitem', onclick: () => { U.menu = null; draw(); document.querySelector(`[data-key="${name}"], [data-key="${name}-fab"]`)?.focus({ preventScroll: true }); act() } }, svg(icon, 18), label)))
  if (fab) return [menu, h('button', { class: 'fab', type: 'button', 'data-key': name + '-fab', 'aria-label': text, 'aria-expanded': String(on), onclick: toggle }, svg('plus', 26))]
  return h('div', { class: 'add-wrap' }, h('button', { class: 'btn main-act ' + cls, type: 'button', id: name, 'data-key': name, 'aria-expanded': String(on), onclick: toggle }, svg('plus', 18), text), menu)
}

// ---------- dragging a card sideways ----------
/** `left` and `right` are { icon, label, act }: what shows when the card is pulled that way. */
function swipable(wrap, body, { left, right }) {
  const REACH = 72
  let from = null, at = 0, rest = 0, moved = false, wheelEnd
  const side = (way, x) => x && h('span', { class: way === 'left' ? 'swipe-out' : 'swipe-over', hidden: true }, h('button', { type: 'button', tabindex: '-1', 'aria-label': x.label, title: x.label, onclick: (e) => { e.stopPropagation(); go(0); x.act() } }, svg(x.icon, 20)))
  const out = side('left', left), over = side('right', right)
  wrap.prepend(...[out, over].filter(Boolean))
  function go(x, soft = true) {
    at = Math.max(left ? -REACH : 0, Math.min(right ? REACH : 0, x))
    body.style.transition = soft ? '' : 'none'
    body.style.transform = at ? `translateX(${at}px)` : ''
    wrap.classList.toggle('pulled', at !== 0)
    if (out) out.hidden = at >= 0
    if (over) over.hidden = at <= 0
  }
  const settle = () => { rest = Math.abs(at) > REACH / 2 ? Math.sign(at) * REACH : 0; go(rest) }
  body.addEventListener('pointerdown', (e) => { if (e.button === 0) { from = { x: e.clientX, y: e.clientY }; moved = false } })
  body.addEventListener('pointermove', (e) => {
    if (!from) return
    const dx = e.clientX - from.x
    if (!moved && (Math.abs(dx) < 8 || Math.abs(dx) < Math.abs(e.clientY - from.y))) return
    if (!moved) { moved = true; body.setPointerCapture(e.pointerId) }
    go(rest + dx, false)
  })
  const end = () => { if (from && moved) settle(); from = null }
  body.addEventListener('pointerup', end)
  body.addEventListener('pointercancel', end)
  body.addEventListener('click', (e) => { if (moved || rest) { e.stopImmediatePropagation(); e.preventDefault(); if (!moved) { rest = 0; go(0) } moved = false } }, true)
  body.addEventListener('wheel', (e) => {
    if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return
    e.preventDefault()
    go(at - e.deltaX, false)
    clearTimeout(wheelEnd)
    wheelEnd = setTimeout(settle, 140)
  }, { passive: false })
  body.addEventListener('dragstart', (e) => e.preventDefault())
  if (left) body.addEventListener('keydown', (e) => { if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); left.act() } })
}

// ---------- the card of a task ----------
/**
 * `row` is the line of a day's plan; without it the card stands in its room. `faces` are member ids.
 * `on` has edit(task) and, for a line of the plan, give(row), alarm(row), out(row), pin(row).
 */
function taskCard(x, { row = null, faces = [], roomName = null, on }) {
  const key = row ? 'p' + row.id : 't' + x.id
  const wrap = h('article', { class: 'task' + (row ? ' pinned' : ''), 'data-task': x.id, 'data-row': row?.id })
  if (S.members.length > 1 && faces.length) {
    const seen = faces.map(member).filter(Boolean)
    wrap.append(h('span', { class: 'who', role: 'img', 'aria-label': seen.map((m) => m.name).join(', ') }, seen.slice(0, 3).map((m) => faceOf(m)), seen.length > 3 && h('span', { class: 'face more' }, '+' + (seen.length - 3))))
  }
  if (U.open === key) { wrap.append(...taskActs(x, key, row, on)); return wrap }
  const last = x.last_day ? t('task.last', { date: dateText(x.last_day) }) : t('task.never')
  const badge = (cls, icon, text) => h('span', { class: 'badge ' + cls }, svg(icon, 13), text)
  const side = x.wait ? h('span', { class: 'badge wait' }, t('task.waiting'))
    : x.paused ? h('span', { class: 'clean sub' }, svg('pause', 22), h('br'), t('task.paused'), h('br'), t('task.resumes', { month: monthText(x.resumes, 'long') }))
      : x.type === 'demand' ? h('span', { class: 'tick' + (x.done_today ? ' on' : ''), role: 'img', 'aria-label': t(x.done_today ? 'task.done_today' : 'task.not_today') }, svg('check', 24))
        : cleanBar(x)
  const body = h('button', { class: 'body card', type: 'button', 'data-key': key, 'aria-label': t('act.open', { name: x.name }), onclick: (e) => { e.stopPropagation(); U.open = key; U.menu = null; draw(); (document.querySelector('.acts .done') ?? document.querySelector('.acts .back'))?.focus({ preventScroll: true }) } },
    h('span', {}, roomName && h('span', { class: 'sub' }, roomName), h('span', { class: 'name two' }, x.name),
      (x.type !== 'once' || x.last_day) && h('span', { class: 'last two' }, last),
      h('span', { class: 'every' }, everyText(x), row?.remind && h('span', {}, svg('bell', 14), row.remind),
        x.must && badge('must', 'must', t('task.must_badge')), x.rotate && x.turn && badge('turn', 'turns', t('task.next', { name: member(x.turn)?.name ?? '' })))),
    h('span', { class: 'side' }, side),
    x.memo && h('span', { class: 'memo' }, h('b', {}, t('task.memo')), x.memo),
    h('span', { class: 'foot' }, dots(x.effort)))
  wrap.append(body)
  if (row && free()) wrap.append(h('button', { class: 'pin', type: 'button', 'data-key': key + '-pin', 'aria-pressed': String(row.pinned), 'aria-label': t(row.pinned ? 'act.unpin' : 'act.pin'), title: t(row.pinned ? 'act.unpin' : 'act.pin'), onclick: () => on.pin(row) }, svg('pin', 18)))
  else if (row?.pinned) wrap.append(h('span', { class: 'pin', role: 'img', 'aria-label': t('act.pin') }, svg('pin', 18)))
  if (free()) swipable(wrap, body, row
    ? { left: { icon: 'out', label: t('act.out'), act: () => on.out(row) }, right: { icon: 'swap', label: t('act.give'), act: () => on.give(row) } }
    : { left: { icon: 'x', label: t('common.delete'), act: () => deleteTask(x) } })
  const filling = U.filling?.key === key && U.filling
  if (filling) fill(body, filling)
  return wrap
}
function taskActs(x, key, row, on) {
  const close = () => { U.open = null; draw(); document.querySelector(`[data-key="${key}"]`)?.focus({ preventScroll: true }) }
  const act = (cls, icon, label, run) => h('button', { class: cls, type: 'button', 'aria-label': label, title: label, onclick: (e) => { e.stopPropagation(); run() } }, svg(icon, 24))
  const more = row && free()
  return [
    h('div', { class: 'acts' + (free() ? '' : ' no-edit') + (more ? ' with-more' : ''), role: 'group', 'aria-label': x.name }, act('back', 'back', t('act.back'), close),
      x.wait ? h('span', { class: 'waiting' }, t('task.waiting')) : h('button', { class: 'done', type: 'button', onclick: (e) => { e.stopPropagation(); finish(x, key) } }, t('act.done')),
      x.wait ? h('span', { class: 'waiting' }) : act('past', 'history', t('act.past'), () => pastSheet(x, key)),
      free() && act('edit', 'gear', t('act.edit'), () => { close(); on.edit(x) })),
    more && h('div', { class: 'acts-more' }, [['swap', 'act.give', on.give], ['bell', 'act.alarm', on.alarm], ['out', 'act.out', on.out]].map(([icon, text, run]) => h('button', { type: 'button', onclick: (e) => { e.stopPropagation(); U.open = null; draw(); run(row) } }, svg(icon), t(text)))),
  ].filter(Boolean)
}
/** The bar runs to 100 and changes its color on the way. */
function fill(body, { from }) {
  const bar = body.querySelector('.clean')
  if (!bar) return
  const i = bar.querySelector('i')
  const tone = (n) => { bar.className = 'clean t-' + toneOf(n); bar.lastChild.textContent = t('clean.' + toneOf(n)) }
  i.style.width = from + '%'
  requestAnimationFrame(() => requestAnimationFrame(() => { i.style.width = '100%' }))
  for (const edge of [26, 51]) if (from < edge) setTimeout(() => tone(edge), 700 * (edge - from) / (100 - from))
}
let audio
function chime() {
  if (!S.sound) return
  try {
    audio ??= new AudioContext()
    const now = audio.currentTime, gain = audio.createGain()
    gain.connect(audio.destination)
    gain.gain.setValueAtTime(0.09, now)
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.2)
    for (const [hz, at] of [[660, 0], [990, 0.07]]) { const o = audio.createOscillator(); o.frequency.value = hz; o.connect(gain); o.start(now + at); o.stop(now + 0.2) }
  } catch (e) { console.warn(e) }
}
/** Marks a task done, today or on `day`. Asks when it was done that day already. True when it was saved. */
async function finish(x, key, day = null) {
  if (U.filling || U.busy) return false
  U.busy = true
  try {
    let got = await call('done', { task: x.id, day })
    if (got.again) {
      const body = got.day === S.today ? t('again.today', { name: x.name }) : t('again.day', { name: x.name, date: dateText(got.day, false) })
      if (!await confirmAsk(t('again.title'), body, t('again.go'))) return false
      got = await call('done', { task: x.id, day, again: true })
    }
    U.open = null
    if (got.wait) say(t('act.wait_sent'))
    else {
      chime()
      say(t('act.got', { n: got.points }))
      U.filling = { key, from: x.clean ?? 0 }
      draw()
      await new Promise((r) => setTimeout(r, 760))
    }
    return true
  } catch (e) { sayError(e); return false } finally { U.filling = null; U.busy = false; await load() }
}
function pastSheet(x, key) {
  let day = S.today
  const draws = () => {
    const pick = h('input', { type: 'date', class: 'date', value: day, min: addDays(S.today, -365), max: S.today, 'aria-label': t('past.pick'), onchange: (e) => { const v = e.target.value; day = v && v <= S.today && v >= addDays(S.today, -365) ? v : day; redraw() } })
    return [h('div', { class: 'days3' }, ['past.today', 'past.yesterday', 'past.two'].map((k, n) => { const d = addDays(S.today, -n); return h('button', { type: 'button', 'aria-pressed': String(d === day), onclick: () => { day = d; redraw() } }, t(k), h('small', {}, dateText(d, false))) })),
      h('label', { class: 'f date-line' }, h('span', { class: 'l' }, t('past.pick')), pick)]
  }
  const box = h('div', {}, draws())
  const redraw = () => box.replaceChildren(...draws())
  const w = sheet({ title: t('past.title', { name: x.name }), body: box, foot: [btn(t('past.go'), async () => { if (await finish(x, key, day)) w.close() }, 'main-act big', { id: 'past-go' })] })
}
async function deleteTask(x) {
  if (!await confirmAsk(t('task.delete_ask', { name: x.name }), t('task.delete_body'), t('common.delete'), true)) return false
  return run(async () => { await call('task.delete', { id: x.id }); say(t('common.deleted')) })
}

// ---------- windows over the screen ----------
const layers = []
/** `leave` answers whether the window may close (it asks when something was written). */
function openLayer(node, { leave = async () => true, label } = {}) {
  const back = document.activeElement
  const shade = h('div', { class: 'shade', onmousedown: (e) => { if (e.target === shade) w.leave() } }, node)
  const w = {
    node,
    close() {
      const n = layers.indexOf(w)
      if (n < 0) return
      layers.splice(n, 1)
      shade.remove()
      byId('app').inert = layers.length > 0
      if (layers.length) layers.at(-1).node.parentNode.inert = false
      const target = back?.isConnected ? back : document.querySelector(`[data-key="${back?.dataset?.key}"]`)
      target?.focus({ preventScroll: true })
    },
    async leave() { if (!w.asking) { w.asking = true; try { if (await leave()) w.close() } finally { w.asking = false } } },
  }
  node.setAttribute('role', 'dialog')
  node.setAttribute('aria-modal', 'true')
  if (label) node.setAttribute('aria-label', label)
  if (layers.length) layers.at(-1).node.parentNode.inert = true
  layers.push(w)
  byId('layers').append(shade)
  byId('app').inert = true
  const first = node.querySelector('[data-first]') ?? node.querySelector('.in input:not([type=hidden]), .in textarea, .in select, .in button') ?? node.querySelector('footer button, button')
  first?.focus({ preventScroll: true })
  return w
}
/** A white window for one short choice. */
function sheet({ title, body, foot, leave }) {
  const w = openLayer(h('section', { class: 'sheet' }, h('header', {}, title, icoBtn('x', t('common.close'), () => w.leave())), h('div', { class: 'in' }, body), foot && h('footer', {}, foot)), { leave, label: title })
  return w
}
/** The sky-colored page of a form. `dirty()` tells whether closing loses something. */
function panel({ title, body, foot, broad = false, dirty = () => false }) {
  let w
  const leave = async () => !dirty() || confirmAsk(t('discard.title'), t('discard.body'), t('discard.go'), true)
  const node = h('section', { class: 'panel' + (broad ? ' broad' : '') }, h('header', {}, icoBtn('x', t('common.close'), () => w.leave()), h('span', {}, title)), h('div', { class: 'in' }, body), foot && h('footer', {}, foot))
  w = openLayer(node, { leave, label: title })
  return w
}

// ---------- fields ----------
let fieldSeq = 0
/** `why` is an error under the field. */
function field(label, control, { why = null, help = null } = {}) {
  const id = control.id || `f${++fieldSeq}`
  const simple = /^(INPUT|SELECT|TEXTAREA)$/.test(control.tagName)
  if (simple) control.id = id
  else { control.setAttribute('role', 'group'); control.setAttribute('aria-label', label) }
  if (why) control.setAttribute('aria-invalid', 'true')
  const note = help && h('p', { class: 'help', hidden: true }, help)
  return h('div', { class: 'f' }, h('span', { class: 'l' }, h(simple ? 'label' : 'span', simple ? { for: id } : {}, label), help && h('button', { type: 'button', 'aria-label': help, onclick: () => { note.hidden = !note.hidden } }, svg('help'))), note, control, why && h('p', { class: 'why', role: 'alert' }, why))
}
const checkbox = (text, on, onchange, { body = null, id = null } = {}) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: on, id, onchange: (e) => onchange(e.target.checked) }), h('span', {}, text, body && h('small', { class: 'more-text' }, body)))
function effortPick(value, onchange) {
  const box = h('div', { class: 'effort' })
  const redraw = () => box.replaceChildren(h('span', {}, t('effort.easy')), ...[1, 2, 3].map((n) => h('button', { type: 'button', class: n <= value && 'on', 'aria-pressed': String(n === value), 'aria-label': t('effort.pick', { n }), onclick: () => { value = n; onchange(n); redraw(); box.children[n].focus() } })), h('span', {}, t('effort.hard')))
  redraw()
  return box
}
/** Chips to choose several people. `none` is the chip that stands for nobody chosen. */
function peoplePick(ids, onchange, { none = t('common.anyone'), one = false } = {}) {
  const box = h('div', { class: 'people' })
  const redraw = () => box.replaceChildren(...[none && h('button', { type: 'button', class: 'person plain', 'aria-pressed': String(!ids.length), onclick: () => pick([]) }, none), ...S.members.map((m) => h('button', { type: 'button', class: 'person', 'data-member': m.id, 'aria-pressed': String(ids.includes(m.id)), onclick: () => pick(one ? [m.id] : ids.includes(m.id) ? ids.filter((x) => x !== m.id) : [...ids, m.id]) }, faceOf(m), h('span', { class: 'one' }, m.name)))].filter(Boolean))
  const pick = (next) => { const at = [...box.children].indexOf(document.activeElement); ids = next; onchange(ids); redraw(); box.children[at]?.focus() }
  redraw()
  return box
}
/** Chips to choose several numbers: weekdays or months. `options`: [value, text]. */
function manyPick(values, options, onchange) {
  const box = h('div', { class: 'chips' })
  const redraw = () => box.replaceChildren(...options.map(([v, text]) => h('button', { type: 'button', class: 'chip', 'data-v': v, 'aria-pressed': String(values.includes(v)), onclick: () => { values = values.includes(v) ? values.filter((x) => x !== v) : [...values, v].sort((a, b) => a - b); onchange(values); redraw(); box.querySelector(`[data-v="${v}"]`).focus() } }, text)))
  redraw()
  return box
}
const weekdayPick = (values, onchange) => manyPick(values, [0, 1, 2, 3, 4, 5, 6].map((n) => [n, weekdayText(n)]), onchange)
const monthPick = (values, onchange) => manyPick(values, Array.from({ length: 12 }, (_, i) => [i + 1, monthText(i + 1)]), onchange)
/** `value` is { every, unit }. */
function everyPick(value, onchange, extra = {}) {
  const n = h('input', { type: 'number', min: 1, max: 999, step: 1, inputmode: 'numeric', value: value.every ?? '', 'aria-label': t('task.every'), oninput: (e) => { value.every = e.target.value === '' ? null : Number(e.target.value); onchange(value) }, ...extra })
  return h('div', { class: 'pair' }, n, select(value.unit, ['day', 'week', 'month', 'year'].map((u) => [u, t('unit.' + u)]), (u) => { value.unit = u; onchange(value) }, { 'aria-label': t('task.every') }))
}
const statePick = (value, onchange) => h('div', {}, h('input', { type: 'range', min: 0, max: 1, step: 0.01, value, 'aria-label': t('task.state'), oninput: (e) => onchange(Number(e.target.value)) }), h('div', { class: 'ends' }, h('span', {}, t('task.dirty')), h('span', {}, t('task.clean'))))

// ---------- asking the model ----------
/** One question to the model. After `stop()` its answer is let go and `answer` gives null. */
function askModel(method, args) {
  let off = false, let_go
  const stopped = new Promise((r) => { let_go = r })
  const answer = Promise.race([stopped, call(method, args)]).then((v) => off ? null : v, (e) => { if (off) return null; throw e })
  return { answer, stop() { off = true; let_go(null) } }
}
const waitLine = (text, stop) => h('div', { class: 'note-line info waiting-line', role: 'status' }, spin(), h('span', { class: 'gap' }, text), btn(t('common.stop'), stop, 'small', { class: 'btn small', id: 'stop' }))
const rulesLine = () => h('p', { class: 'note-line' }, t('ai.rules'))

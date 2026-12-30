// Pieces that several places use: days, tasks and what marks them, boxes, the menu, and dragging by hand.
const LIMITS = { project: 40, goal: 5000, people: 1000, person: 20, role: 40, label: 20, stage: 20, title: 120, note: 5000, check: 120, blocked: 200, say: 500, fix: 300 }
const narrow = matchMedia('(max-width: 639.98px)')
const calm = matchMedia('(prefers-reduced-motion: reduce)')

// ---------- days ----------
// A day is read as midnight UTC, so no time zone moves it.
const DAY = 864e5
const at0 = (day) => Date.UTC(+day.slice(0, 4), day.slice(5, 7) - 1, +day.slice(8, 10))
const plus = (day, n) => new Date(at0(day) + n * DAY).toISOString().slice(0, 10)
const between = (a, b) => Math.round((at0(b) - at0(a)) / DAY)
const weekday = (day) => new Date(at0(day)).getUTCDay()
const sane = (day) => /^20\d\d-\d\d-\d\d$/.test(day)
const isOff = (day) => S.off.includes(weekday(day))
const earliest = (days) => days.reduce((a, b) => (b < a ? b : a))
const latest = (days) => days.reduce((a, b) => (b > a ? b : a))
const dayForms = new Map()
function dayForm(options) {
  const key = lang + JSON.stringify(options)
  if (!dayForms.has(key)) dayForms.set(key, new Intl.DateTimeFormat(lang, { timeZone: 'UTC', ...options }))
  return dayForms.get(key)
}
/** The year is said only when it could be another one. */
const dayText = (day) => dayForm({ month: 'short', day: 'numeric', ...(Math.abs(between(S.today, day)) > 300 && { year: 'numeric' }) }).format(at0(day))
/** `formatRange` writes both years across New Year, and in ja and zh it changes the date's own form. */
function spanText(a, b) {
  if (!a || a === b) return dayText(b)
  return a.slice(0, 4) === b.slice(0, 4) && !/^(ja|zh)/.test(lang) ? dayForm({ month: 'short', day: 'numeric' }).formatRange(at0(a), at0(b)) : `${dayText(a)} – ${dayText(b)}`
}
const weekdayName = (n, weekday = 'long') => dayForm({ weekday }).format(Date.UTC(2023, 0, 1 + n))
const gapText = (gap) => gap == null ? '' : gap > 0 ? t('gap.late', { n: gap }) : gap < 0 ? t('gap.early', { n: -gap }) : t('gap.fit')
const daysText = (n) => t('unit.days', { n })

/** Where a bar goes when it is moved by `n` days: its working days stay as many, and a chosen day off stays chosen. */
function movedDates({ start, due, days }, n) {
  if (!start) return { start: null, due: plus(due, n) }
  if (!n) return { start, due }
  const to = plus(start, n)
  if (start === due) return { start: to, due: to }
  let end = to
  for (let left = (days ?? 1) - (isOff(to) ? 0 : 1); left > 0;) { end = plus(end, 1); if (!isOff(end)) left-- }
  return { start: to, due: end }
}
function sizedDates({ start, due }, n, edge) {
  if (edge === 'start') { const to = plus(start ?? due, n); return { start: to > due ? due : to, due } }
  const to = plus(due, n)
  if (!start) return n > 0 ? { start: due, due: to } : { start, due }
  return { start, due: to < start ? start : to }
}
function workdays(start, due) {
  let n = 0
  for (let day = start ?? due; day <= due; day = plus(day, 1)) if (!isOff(day)) n++
  return Math.max(1, n)
}

// ---------- what is in the project ----------
const same = (a, b) => a != null && b != null && String(a) === String(b)
const find = (list, id) => list?.find((x) => same(x.id, id)) ?? null
const taskOf = (id) => find(S.project?.tasks, id)
const personOf = (id) => find(S.project?.people, id)
const labelOf = (id) => find(S.project?.labels, id)
const stageOf = (id) => find(S.project?.stages, id)
const firstStage = () => S.project.stages[0]
const lastStage = () => S.project.stages.at(-1)
const checkText = (task) => t('board.checks', { done: task.checks.filter((c) => c.done).length, total: task.checks.length })

// ---------- finding ----------
const filtering = () => !!(U.find.trim() || U.byPerson || U.byLabel || U.byDue)
function fits(task) {
  const words = U.find.trim().toLowerCase()
  if (words && ![task.title, task.note, task.blocked, personOf(task.person)?.name, labelOf(task.label)?.name].some((x) => x?.toLowerCase().includes(words))) return false
  if (U.byPerson && (U.byPerson === 'none' ? task.person != null : !same(task.person, U.byPerson))) return false
  if (U.byLabel && (U.byLabel === 'none' ? task.label != null : !same(task.label, U.byLabel))) return false
  if (U.byDue === 'late') return task.mark === 'late'
  if (U.byDue === 'week') return !task.done && !!task.due && task.due >= S.today && task.due <= plus(S.today, 7)
  if (U.byDue === 'none') return !task.due
  return true
}
function clearFilters() {
  Object.assign(U, { find: '', byPerson: '', byLabel: '', byDue: '' })
  paint('head', 'view')
}
const nothingFits = () => h('div', { class: 'strip' }, h('span', {}, t('filter.nothing')), btn(t('filter.clear'), clearFilters, 'small', { id: 'filter-clear-2' }))

// ---------- marks ----------
const chip = (icon, text, cls = '', extra = {}) => h('span', { class: 'chip ' + cls, ...extra }, icon && svg(icon, 13), h('span', {}, text))
const labelChip = (label) => label && h('span', { class: 'label', 'data-c': label.color }, label.name)
function markChip(task, all = false) {
  if (task.mark === 'done') return chip('check', t('mark.done'), 'quiet')
  if (task.mark === 'late') return chip('alert', t('mark.late', { n: task.lateDays }), 'late')
  if (task.mark === 'soon') return chip('clock', t('mark.soon'), 'soon')
  return all && task.mark === 'later' ? chip('clock', t('mark.later'), 'quiet') : null
}
const meter = (percent, cls = '') => h('span', { class: 'meter ' + cls, 'aria-hidden': 'true' }, h('i', { style: `width:${Math.max(0, Math.min(100, percent))}%` }))

// ---------- boxes ----------
/** Enter that only ends a Korean, Japanese or Chinese letter. WebKit says so with 229 instead of `isComposing`. */
const midLetter = (e) => e.isComposing || e.keyCode === 229
let fieldSeq = 0
function field(label, control, { hint = null, cls = '' } = {}) {
  const box = control.matches('input, select, textarea') ? control : control.querySelector('input, select, textarea')
  if (box && !box.id) box.id = 'box-' + ++fieldSeq
  if (box && hint) box.setAttribute('aria-describedby', box.id + '-hint')
  return h('div', { class: 'field ' + cls }, box ? h('label', { for: box.id }, label) : h('span', { class: 'fieldname' }, label), control, hint && h('span', { class: 'hint', id: box && box.id + '-hint' }, hint))
}
/** Every letter goes to `use`. */
const liveBox = (props, value, use, tag = 'input') => h(tag, { autocomplete: 'off', ...(tag === 'input' && { type: 'text' }), ...props, value: value ?? '', oninput: (e) => { e.target.removeAttribute('aria-invalid'); use(e.target.value) } })
/** Kept when it is left, or with Enter. `kept` lets a redraw tell what is not kept yet. */
function commitBox(props, value, keep, tag = 'input') {
  const { lines, ...rest } = props
  const el = h(tag, { autocomplete: 'off', ...(tag === 'input' && { type: 'text' }), ...rest, value: value ?? '' })
  el.kept = el.value
  el.leave = () => {
    if (drawing || !el.isConnected || el.value === el.kept) return
    if (el.type === 'date' && (el.validity?.badInput || (el.value && !sane(el.value)))) return
    el.kept = el.value
    keep(el.value)
  }
  el.addEventListener('blur', el.leave)
  if (!lines) el.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !midLetter(e)) { e.preventDefault(); el.leave() } })
  return el
}
/** A picked day is kept a moment later: a typed year passes through 0002 on its way, and Tab moves on by itself. */
function dateBox(props, value, keep) {
  const el = commitBox({ type: 'date', ...props }, value, (v) => keep(v || null))
  let timer
  el.addEventListener('change', () => { clearTimeout(timer); timer = setTimeout(el.leave, 600) })
  return el
}
/** A box that is as tall as its text. `flush` calls `grow` before it puts the scrolling back. */
function growing(el) {
  el.grow = () => { el.style.height = 'auto'; el.style.height = el.scrollHeight + 2 + 'px' }
  el.addEventListener('input', el.grow)
  return el
}
/** Gives a box the whole line when half a line would cut what it holds. */
const pen = document.createElement('canvas').getContext('2d')
function makeRoom() {
  const tight = [...document.querySelectorAll('.boxes > .field:not(.whole) > :is(select, input:not([type=date]))')].filter((el) => {
    const s = getComputedStyle(el), text = el.matches('select') ? el.selectedOptions[0]?.textContent : el.value || el.placeholder
    pen.font = `${s.fontWeight} ${s.fontSize} ${s.fontFamily}`
    return text && pen.measureText(text).width > el.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight)
  })
  for (const el of tight) el.parentNode.classList.add('whole')
}
const linesOf = (text) => text.split(/\r?\n/).map((s) => s.trim()).filter(Boolean)
/** Runs `use` with the lines when more than one is pasted. */
const onLines = (use) => (e) => {
  const lines = linesOf(e.clipboardData?.getData('text/plain') ?? '')
  if (lines.length < 2) return
  e.preventDefault()
  use(lines)
}
/** One title and Enter, again and again. Several lines are asked about first. */
function titleBox(props, value, use, add, close) {
  return growing(h('textarea', { rows: 1, maxlength: LIMITS.title, autocomplete: 'off', placeholder: t('board.add_hint'), 'aria-label': t('task.title'), ...props, value: value ?? '',
    oninput: (e) => use(e.target.value),
    onkeydown: (e) => {
      if (midLetter(e)) return
      if (e.key === 'Enter') { e.preventDefault(); if (e.target.value.trim()) add([e.target.value.trim()]) }
      if (e.key === 'Escape' && close) { e.preventDefault(); e.stopPropagation(); close() }
    },
    onpaste: onLines(async (lines) => {
      if (lines.length > 50) return sayError('error.many_rows')
      if (await confirmAsk(t('board.paste_ask', { n: lines.length }), t('board.paste_body'), t('board.paste_yes'))) add(lines)
    }) }))
}

// ---------- the menu ----------
let menuFrom = null, menuEnd = null
/**
 * `items`: `{ head }`, `{ line: true }` or `{ do, text, icon, on, danger, disabled, go }`. With `many`, items are switched on
 * and off and `many(ids)` hears what is on when the menu closes.
 */
function openMenu(anchor, label, items, many = null) {
  const root = byId('menu'), from = spot(anchor)
  if (!root.hidden && menuFrom === from) return closeMenu()
  closeMenu(false)
  menuFrom = from
  const boxes = items.map((x) => {
    if (x.head) return h('div', { class: 'menuhead', role: 'presentation' }, x.head)
    if (x.line) return h('hr')
    const tick = h('span', { class: 'tick' }, x.on && svg('check', 14))
    return h('button', { type: 'button', class: 'item' + (x.danger ? ' danger' : ''), role: many ? 'menuitemcheckbox' : x.on === undefined ? 'menuitem' : 'menuitemradio', 'aria-checked': x.on === undefined ? null : String(!!x.on),
      tabindex: '-1', disabled: x.disabled, 'data-do': x.do, onclick: (e) => {
        if (!many) { clicked = menuFrom; closeMenu(); return x.go() }
        x.on = !x.on
        e.currentTarget.setAttribute('aria-checked', String(x.on))
        tick.replaceChildren(...(x.on ? [svg('check', 14)] : []))
      } }, x.on !== undefined ? tick : x.icon && svg(x.icon, 15), h('span', {}, x.text))
  })
  menuEnd = many && (() => many(items.filter((x) => x.on).map((x) => x.do)))
  root.setAttribute('role', 'menu')
  root.setAttribute('aria-label', label)
  root.replaceChildren(...boxes)
  root.hidden = false
  root.style.cssText = 'left:0;top:0'
  const a = anchor.getBoundingClientRect(), m = root.getBoundingClientRect()
  const under = innerHeight - a.bottom - 12, above = a.top - 12, up = m.height > under && above > under
  const left = a.left + m.width > innerWidth - 8 ? a.right - m.width : a.left
  root.style.cssText = `left:${Math.max(8, Math.min(left, innerWidth - m.width - 8))}px;${up ? `bottom:${innerHeight - a.top + 4}px` : `top:${a.bottom + 4}px`};max-height:${Math.max(120, up ? above : under)}px`
  anchor.setAttribute('aria-expanded', 'true')
  root.querySelector('button:not(:disabled)')?.focus({ preventScroll: true })
}
function closeMenu(back = true) {
  const root = byId('menu')
  if (root.hidden) return
  root.hidden = true
  const anchor = menuFrom && document.querySelector(menuFrom), end = menuEnd
  anchor?.setAttribute('aria-expanded', 'false')
  menuFrom = menuEnd = null
  if (back) anchor?.focus({ preventScroll: true })
  end?.()
}
addEventListener('pointerdown', (e) => {
  if (byId('menu').hidden || byId('menu').contains(e.target)) return
  // The button that opened it closes it by its own click.
  if (menuFrom && e.target.closest?.(menuFrom)) return
  closeMenu(false)
}, true)
byId('menu').addEventListener('keydown', (e) => {
  const all = [...byId('menu').querySelectorAll('button:not(:disabled)')], i = all.indexOf(document.activeElement)
  const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: all.length - 1 }[e.key]
  if (to !== undefined) { e.preventDefault(); all[(to + all.length) % all.length]?.focus() }
  if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); closeMenu() }
})
const menuBtn = (icon, label, items, extra = {}) => icoBtn(icon, label, (e) => openMenu(e.currentTarget, label, items()), { 'aria-haspopup': 'menu', ...extra })

// ---------- dragging ----------
/** Follows a held pointer by hand: HTML5 dragging cannot be relied on in the app's webview. Escape and a lost pointer let go. */
function follow(e, { begin, move, end, scroll = () => false }) {
  if (e.button !== 0 || e.pointerType === 'touch') return
  const el = e.currentTarget, x0 = e.clientX, y0 = e.clientY, id = e.pointerId
  let on = false, last = e, frame = 0
  const step = () => {
    frame = requestAnimationFrame(step)
    if (scroll(last, last.clientX - x0, last.clientY - y0)) move(last)
  }
  const onMove = (ev) => {
    if (ev.pointerId !== id) return
    if (!ev.buttons) return finish(false)
    last = ev
    if (!on) {
      if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < 5) return
      on = holding = true
      try { el.setPointerCapture(id) } catch { /* it is gone already */ }
      document.body.classList.add('dragging')
      begin(ev)
      frame = requestAnimationFrame(step)
    }
    move(ev)
  }
  const onUp = (ev) => ev.pointerId === id && finish(true)
  const onLost = (ev) => ev.pointerId === id && finish(false)
  const onKey = (ev) => { if (on && ev.key === 'Escape') { ev.preventDefault(); ev.stopImmediatePropagation(); finish(false, true) } }
  function finish(ok, held = false) {
    for (const [k, f] of [['pointermove', onMove], ['pointerup', onUp], ['pointercancel', onLost], ['keydown', onKey]]) removeEventListener(k, f, true)
    cancelAnimationFrame(frame)
    if (!on) return
    on = holding = false
    if (ok) dropped = performance.now()
    // After Escape the button is still held: its click comes whenever it is let go.
    else if (held) addEventListener('pointerup', () => { dropped = performance.now() }, { capture: true, once: true })
    document.body.classList.remove('dragging')
    end(ok, last)
    flush()
  }
  for (const [k, f] of [['pointermove', onMove], ['pointerup', onUp], ['pointercancel', onLost], ['keydown', onKey]]) addEventListener(k, f, true)
}
/** Scrolls a box while the pointer is near its edge and was moved that way. True when it did. */
function edgeScroll(box, ev, dx, dy, left = 0) {
  if (!box) return false
  const r = box.getBoundingClientRect(), NEAR = 48
  const pull = (at, lo, hi, went) => at < lo + NEAR && went < 0 ? Math.max(-16, (at - lo - NEAR) / 3) : at > hi - NEAR && went > 0 ? Math.min(16, (at - hi + NEAR) / 3) : 0
  const x = box.scrollLeft, y = box.scrollTop
  if (dx) box.scrollLeft += pull(ev.clientX, r.left + left, r.right, dx)
  if (dy) box.scrollTop += pull(ev.clientY, r.top, r.bottom, dy)
  return box.scrollLeft !== x || box.scrollTop !== y
}

// ---------- the AI at work ----------
const jobOf = (kind) => S.job?.kind === kind ? S.job : null
const working = (text, hint, id) => h('div', { class: 'working', role: 'status' }, spin(), h('span', {}, h('b', {}, text), hint && h('span', { class: 'hint' }, hint)), h('span', { class: 'gap' }), btn(t('plan.stop'), () => run(() => call('plan.stop')), 'small', { id }))
const failedLine = (job) => h('p', { class: 'failed', role: 'alert' }, svg('alert', 15), h('span', {}, errorText(job.error)))
const sentLine = (key) => h('p', { class: 'hint sent' }, svg('ai', 13), h('span', {}, t(key)))

// The first tab: the week as a board, and beside it what is now, next and coming.
const courseIn = (s, id) => s.courses.find((c) => c.id === id)
const itemIn = (s, id) => s.items.find((i) => i.id === id)
const courseOf = (id) => courseIn(S, id)
const itemOf = (id) => itemIn(S, id)
const tint = (course) => ({ 'data-color': course?.color ?? 'none' })
const dot = (course) => el('i', { class: 'dot', 'aria-hidden': 'true', ...tint(course) })

// ---------- the board ----------
const place = (start, end, from) => `top:calc(var(--hour) * ${(mins(start) - from * 60) / 60});height:calc(var(--hour) * ${(mins(end) - mins(start)) / 60})`
const hoursOf = (from, to) => Array.from({ length: to - from }, (_, n) => from + n)
/** The hours and one column per day. `cells(day)` stands in the column; `now` is a time and the day it falls on. */
const board = (days, from, to, cells, { now, column } = {}) => [
  el('div', { class: 'gutter', 'aria-hidden': 'true' }, hoursOf(from, to).map((n) => el('span', { style: `top:calc(var(--hour) * ${n - from})` }, n))),
  days.map((d) => el('div', { class: 'col' + (d.today ? ' today' : ''), 'data-k': 'col' + d.day, ...column?.(d) }, cells(d),
    d.today && now && mins(now) >= from * 60 && mins(now) <= to * 60 && el('i', { class: 'now', 'data-k': 'now', 'aria-hidden': 'true', style: `top:calc(var(--hour) * ${(mins(now) - from * 60) / 60})` }))),
]
const meets = (a, b) => a.start < b.end && b.start < a.end
/** Preparations at the same time stand side by side: each gets its lane and how many there are. Next to a class they keep to the right half. */
function lanes(list, classes) {
  const out = []
  let group = [], end = ''
  const close = () => { const of = Math.max(0, ...group.map((g) => g.lane)) + 1; const half = group.some(({ it }) => classes.some((c) => meets(c, { start: it.time, end: it.end_time }))); out.push(...group.map((g) => ({ ...g, of, half }))); group = [] }
  for (const it of [...list].sort((a, b) => a.time.localeCompare(b.time))) {
    if (it.time >= end) { close(); end = '' }
    const taken = new Set(group.filter((g) => g.it.end_time > it.time).map((g) => g.lane))
    let lane = 0
    while (taken.has(lane)) lane++
    group.push({ it, lane })
    if (it.end_time > end) end = it.end_time
  }
  close()
  return out
}

function classCell(c, from, shared) {
  const course = courseOf(c.course), when = `${c.start}–${c.end}`
  return el('button', { class: 'class' + (shared ? ' shared' : ''), type: 'button', 'data-course': c.course, 'data-k': `c${c.course}-${c.start}`, ...tint(course), style: place(c.start, c.end, from),
    title: [course?.name, when, c.room].filter(Boolean).join('\n'), 'aria-label': [course?.name, dayName(c.day, 'long'), when, c.room].filter(Boolean).join(', '), onclick: () => openCourse(c.course) },
    el('b', {}, course?.name), c.room && el('span', {}, c.room))
}
function prepCell({ it, lane, of, half }, from) {
  const wide = (half ? 50 : 100) / of
  return el('button', { class: 'prep' + (it.done ? ' off' : ''), type: 'button', 'data-item': it.id, 'data-k': 'p' + it.id, ...tint(courseOf(it.course)), style: `${place(it.time, it.end_time, from)};left:${(half ? 50 : 0) + lane * wide}%;width:${wide}%`,
    title: `${it.title}\n${span(it.time, it.end_time)}`, 'aria-label': `${t('kind.prep')}, ${it.title}, ${span(it.time, it.end_time)}`, onclick: () => openItem(it.id) }, el('b', {}, it.title))
}
function dayCells(d, w) {
  const preps = lanes(d.preps.map(itemOf).filter((i) => i?.time && i.end_time), d.classes)
  return [
    d.classes.map((c) => classCell(c, w.from_hour, preps.some(({ it }) => meets(c, { start: it.time, end: it.end_time })))),
    preps.map((p) => prepCell(p, w.from_hour)),
  ]
}
const ICON = { task: 'task', exam: 'exam', prep: 'prep' }
const dueChip = (i) => el('button', { class: `due ${i.kind}` + (i.done ? ' off' : ''), type: 'button', 'data-k': 'd' + i.id, ...tint(courseOf(i.course)), title: [`${t('kind.' + i.kind)}: ${i.title}`, i.time].filter(Boolean).join('\n'), onclick: () => openItem(i.id) },
  el('span', { class: 'sr' }, t('kind.' + i.kind)), svg(i.done ? 'check' : ICON[i.kind], 13), el('span', { class: 'what' }, i.title), i.time && el('span', { class: 'num' }, i.time))
function dueOf(d) {
  const all = d.due.map(itemOf).filter(Boolean)
  const shown = all.length <= 3 || U.day === d.date ? all : all.slice(0, 2)
  return el('div', { class: 'dues' + (d.today ? ' today' : ''), 'data-k': 'due' + d.day }, shown.map(dueChip),
    shown.length < all.length && el('button', { class: 'due rest', type: 'button', 'data-k': 'rest', title: all.slice(2).map((i) => i.title).join('\n'), onclick: () => { U.day = d.date; drawWeek() } }, t('week.more', { n: all.length - 2 })))
}
/** Where an empty place was pressed: the half hour it is in. */
function slotAt(e, w) {
  const col = e.currentTarget, r = col.getBoundingClientRect()
  const at = Math.min(23 * 60, Math.floor((w.from_hour * 60 + (e.clientY - r.top) / r.height * (w.to_hour - w.from_hour) * 60) / 30) * 30)
  return { start: clock(at), end: clock(Math.min(at + 60, 1439)) }
}
const ghost = el('span', { class: 'ghost', 'aria-hidden': 'true' })
/** Adding by pressing an empty place is a shortcut of "add a course", so it is for the mouse only. */
const pickable = (w) => (d) => ({
  onclick: (e) => { if (e.target === e.currentTarget) openCourseForm(null, { day: d.day, ...slotAt(e, w), room: '' }) },
  onmousemove: (e) => {
    if (e.target !== e.currentTarget) return ghost.remove()
    const s = slotAt(e, w)
    if (ghost.parentNode !== e.currentTarget) e.currentTarget.append(ghost)
    ghost.style = place(s.start, s.end, w.from_hour)
    ghost.textContent = t('week.add_at', { day: dayName(d.day, 'long'), time: s.start })
  },
  onmouseleave: () => ghost.remove(),
})

function drawWeek() {
  const w = S.week
  if (!w) return paint('week')
  const days = w.days.filter((d) => d.shown)
  const range = fmt({ month: 'short', day: 'numeric', ...(yearOf(w.monday) || yearOf(w.sunday)) }).formatRange(dateOf(w.monday), dateOf(w.sunday))
  const loose = S.courses.filter((c) => !c.times.length)
  paint('week', el('div', { class: 'weekly' },
    el('div', { class: 'main' },
      el('div', { class: 'weekbar' },
        el('h2', {}, w.phase === 'in' ? t('week.number', { n: w.number }) : t('week.' + w.phase)), el('span', { class: 'range num' }, range),
        icoBtn('left', t('week.prev'), () => goWeek(addDays(w.monday, -7)), { id: 'prev' }), icoBtn('right', t('week.next'), () => goWeek(addDays(w.monday, 7)), { id: 'next' }),
        btn(t('week.today'), () => goWeek(null), 'small', { id: 'today', disabled: w.today_in }), el('span', { class: 'gap' }),
        S.courses.length > 0 && btn([svg('plus', 14), t('week.add_course')], () => openCourseForm(), 'small', { id: 'add-course' })),
      el('div', { id: 'grid', class: 'board', role: 'group', 'aria-label': t('week.grid'), style: `--days:${days.length};--hours:${w.to_hour - w.from_hour}` },
        el('div', { class: 'corner' }),
        days.map((d) => el('div', { class: 'day' + (d.today ? ' today' : ''), 'data-k': 'day' + d.day, 'aria-current': d.today && 'date' }, el('span', {}, dayName(d.day)), el('b', { class: 'num' }, fmt({ day: 'numeric' }).format(dateOf(d.date))))),
        el('div', { class: 'corner' }), days.map(dueOf),
        board(days, w.from_hour, w.to_hour, (d) => dayCells(d, w), { now: S.time, column: pickable(w) }),
        !S.courses.length && el('div', { class: 'blank', 'data-k': 'blank' }, el('p', {}, t('week.empty')), el('div', { class: 'bar' }, btn(t('week.read'), () => goTab('read'), 'accent'), btn([svg('plus', 14), t('week.add_course')], () => openCourseForm(), '', { id: 'add-course' })))),
      (loose.length > 0 || S.credits > 0) && el('div', { class: 'loose' },
        loose.length > 0 && [el('span', { class: 'hint' }, t('week.no_time')), loose.map((c) => el('button', { class: 'chip', type: 'button', 'data-course': c.id, 'data-k': 'l' + c.id, onclick: () => openCourse(c.id) }, dot(c), c.name))],
        el('span', { class: 'gap' }), S.credits > 0 && el('span', { class: 'hint num' }, t('week.credits_total', { n: S.credits })))),
    drawSide()))
}
async function goWeek(day) {
  U.week = day
  U.day = null
  await load()
}

// ---------- beside the board ----------
const nextWhen = (c) => `${c.days_left > 1 ? dayText(c.date) : leftText(c.days_left)} ${c.start}–${c.end}`
const classLine = (c, when, cls = '') => el('button', { class: 'line ' + cls, type: 'button', 'data-k': `t${c.course}-${c.date}-${c.start}`, onclick: () => openCourse(c.course) }, dot(courseOf(c.course)),
  el('span', { class: 'what' }, el('b', {}, courseOf(c.course)?.name), el('span', { class: 'sub num' }, [when, c.room].filter(Boolean).join(' · '))))
const daysLeft = (i) => i.days_left != null && i.group !== 'ended' && el('span', { class: 'left num' + (i.group === 'overdue' ? ' late' : i.days_left <= 1 ? ' soon' : '') }, leftText(i.days_left))
const doneBtn = (i) => i.kind === 'exam' ? el('span', { class: 'done', 'aria-hidden': 'true' }, svg('exam', 16))
  : el('button', { class: 'done' + (i.done ? ' on' : ''), type: 'button', 'data-k': 'done' + i.id, 'aria-pressed': String(i.done), 'aria-label': t(i.done ? 'item.reopen' : 'item.done', { title: i.title }), title: t(i.done ? 'item.reopen' : 'item.done', { title: i.title }), onclick: () => setDone(i.id, !i.done) }, svg('check', 12))
const setDone = (id, done) => mine('done' + id, async () => {
  await call('item.done', { ids: [id], done })
  await load()
  if (done) say(t('item.done_said'), { act: [t('item.undo'), () => setDone(id, false)] })
})
function drawSide() {
  const now = S.now_class, next = S.next_class, coming = S.upcoming.map(itemOf).filter(Boolean)
  return el('aside', { class: 'side' },
    el('section', { class: 'card' + (now ? ' live' : ''), ...(now && tint(courseOf(now.course))) },
      now && [el('header', {}, el('h3', {}, t('side.now')), el('span', { class: 'left soon num' }, t('side.left', { n: now.minutes_left }))), classLine(now, `${now.start}–${now.end}`, 'big')],
      next ? [el('header', {}, el('h3', {}, t('side.next'))), classLine(next, nextWhen(next), now ? '' : 'big')] : [el('header', {}, el('h3', {}, t('side.next'))), el('p', { class: 'empty' }, t('side.no_next'))]),
    el('section', { class: 'card' }, el('header', {}, el('h3', {}, t('side.today'))),
      S.today_classes.length ? S.today_classes.map((c) => classLine(c, `${c.start}–${c.end}`, c.end <= S.time ? 'past' : '')) : el('p', { class: 'empty' }, t('side.none_today'))),
    el('section', { class: 'card' }, el('header', {}, el('h3', {}, t('side.coming')), link(t('side.all'), () => goTab('items'), { id: 'see-all' })),
      coming.length ? coming.map((i) => el('div', { class: 'soonest', 'data-k': 'u' + i.id }, doneBtn(i),
        el('button', { class: 'line', type: 'button', 'data-k': 'open', title: i.title, onclick: () => openItem(i.id) }, el('span', { class: 'what' }, el('b', {}, i.title), el('span', { class: 'sub num' }, [t('kind.' + i.kind), dayText(i.date), i.time].filter(Boolean).join(' · ')))), daysLeft(i)))
        : el('p', { class: 'empty' }, t('side.none_coming'))))
}

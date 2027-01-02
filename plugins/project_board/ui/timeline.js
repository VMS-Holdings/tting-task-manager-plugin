// The timeline: bars over days, what waits for what, and bars that are moved with the pointer or the keyboard.
/** Geometry of what is drawn now: the first day, the width of a day, where the days begin, and the place of every bar. */
let G = null
let tlSeen = null
const SPAN = { back: 400, ahead: 800 }
const xOf = (day) => G.left + between(G.first, day) * G.w
const stillEnd = (task) => task.to && task.to > task.due ? task.to : null

function sizes(wide) {
  const small = narrow.matches, left = small ? 0 : wide < 820 ? 172 : 216, room = wide - left
  const w = U.size === 'week' ? Math.max(28, Math.min(44, Math.floor(room / 27))) : Math.max(9, Math.min(16, Math.floor(room / 84)))
  return { small, left, room, w, row: small ? 46 : 26, head: small ? 26 : 24, bar: small ? 22 : 18 }
}
function groupsOf(tasks) {
  const p = S.project, by = { person: [p.people, t('common.nobody')], label: [p.labels, t('common.no_label')], stage: [p.stages, null] }[U.group]
  if (!by) return tasks.length ? [{ key: 'all', name: null, tasks }] : []
  const [list, none] = by, key = U.group
  return [...list.map((x) => ({ key: String(x.id), name: x.name, tasks: tasks.filter((k) => same(k[key], x.id)) })), { key: 'none', name: none, tasks: tasks.filter((k) => k[key] == null) }].filter((g) => g.tasks.length)
}
const byDate = (a, b) => ((a.start ?? a.due) + a.due).localeCompare((b.start ?? b.due) + b.due)

function drawTimeline() {
  const p = S.project, tasks = p.tasks.filter(fits), dated = tasks.filter((k) => k.due), old = byId('tl-scroll')
  const at = G && old && { key: G.key, day: G.first, w: G.w, x: old.scrollLeft, y: old.scrollTop }
  if (at) tlSeen = at
  if (!p.tasks.some((k) => k.due) && !tasks.length) return put('view', h('div', { id: 'timeline' }, filtering() && p.tasks.length ? nothingFits() : emptyTimeline()))

  G = sizes(byId('view').clientWidth || 900)
  G.key = [p.id, U.size, G.small].join()
  const days = [S.today, p.start, p.due, p.status.finish, ...dated.flatMap((k) => [k.start, k.due, k.to])].filter(Boolean)
  const lo = earliest([...days, plus(S.today, -Math.ceil(G.room / 3 / G.w))]), hi = latest([...days, plus(S.today, Math.ceil(G.room * 2 / 3 / G.w))])
  const from = latest([lo, plus(S.today, -SPAN.back)]), to = earliest([hi, plus(S.today, SPAN.ahead)])
  G.first = plus(from, -7 - (weekday(from) + 6) % 7)
  G.count = between(G.first, to) + 22
  G.places = new Map()

  const rows = []
  let y = 0
  const place = (height, node) => { rows.push(node); y += height }
  for (const g of groupsOf(tasks)) {
    if (g.name != null) place(G.head, h('div', { class: 'tl-group', style: `height:${G.head}px` }, h('span', { class: 'tl-side' }, h('b', { class: 'one' }, g.name), h('span', { class: 'hint num' }, comma(g.tasks.length)))))
    for (const k of g.tasks.filter((x) => x.due).sort(byDate)) {
      G.places.set(String(k.id), y)
      place(G.row, taskRow(k))
    }
    const loose = g.tasks.filter((x) => !x.due)
    if (!loose.length) continue
    const open = U.loose[g.key] ?? loose.length <= 3
    place(G.head, h('div', { class: 'tl-row', style: `height:${G.head}px` }, h('span', { class: 'tl-side' },
      h('button', { type: 'button', class: 'folder small', 'data-loose': g.key, 'aria-expanded': String(open), onclick: () => { U.loose[g.key] = !open; paint('view') } }, svg(open ? 'down' : 'right', 13), h('span', {}, t('time.no_date', { n: loose.length }))))))
    if (open) for (const k of loose) place(G.row, looseRow(k))
  }

  const wide = G.left + G.count * G.w
  put('view',
    h('div', { id: 'timeline' },
      timeBar(),
      !dated.length && h('div', { class: 'strip' }, h('span', {}, tasks.length ? t('time.empty') : t('filter.nothing')), !tasks.length && btn(t('filter.clear'), clearFilters, 'small', { id: 'filter-clear-2' })),
      h('p', { class: 'unseen', id: 'tl-keys' }, t('time.keys')),
      h('div', { id: 'tl-scroll', class: G.small ? 'small' : '', style: `--side:${G.left}px;scroll-padding-left:${G.left}px`, onscroll: (e) => { if (G.key) tlSeen = { key: G.key, day: G.first, w: G.w, x: e.target.scrollLeft, y: e.target.scrollTop } } },
        h('div', { class: 'tl-in', style: `width:${wide}px` },
          axis(p),
          h('div', { class: 'tl-body', style: `min-height:${y}px` },
            backdrop(p),
            joins(dated, y, wide),
            rows,
            !G.small && h('div', { class: 'tl-side tl-rest' }),
            h('div', { id: 'tl-live' })))),
      h('div', { id: 'tl-tip', role: 'status', hidden: true })))
  const box = byId('tl-scroll')
  if (tlSeen?.key === G.key) {
    box.scrollLeft = (tlSeen.x / tlSeen.w + between(G.first, tlSeen.day)) * G.w
    box.scrollTop = tlSeen.y
  } else toToday(false)
}
const emptyTimeline = () => h('div', { class: 'empty' }, svg('calendar', 26), h('p', {}, t('time.empty')), btn([svg('plus', 14), t('head.add_task')], () => openDialog('add'), '', { id: 'timeline-add' }))

function toToday(smooth = true) {
  const box = byId('tl-scroll')
  slide(box, xOf(S.today) - G.left - (box.clientWidth - G.left) / 3, smooth)
}
const slide = (box, left, smooth = true) => smooth && !calm.matches ? box.scrollTo({ left, behavior: 'smooth' }) : (box.scrollLeft = left)
function step(way) {
  const box = byId('tl-scroll'), weeks = Math.max(1, Math.floor((box.clientWidth - G.left) * 0.75 / (7 * G.w)))
  slide(box, box.scrollLeft + way * weeks * 7 * G.w)
}
function timeBar() {
  return h('div', { class: 'timebar' },
    h('div', { class: 'joined' },
      icoBtn('left', t('time.prev'), () => step(-1), { id: 'time-prev' }),
      btn(t('time.today'), () => toToday(), 'small quiet', { id: 'time-today' }),
      icoBtn('right', t('time.next'), () => step(1), { id: 'time-next' })),
    h('div', { class: 'switch', role: 'group', 'aria-label': t('time.size') }, ['week', 'month'].map((k) => h('button', { type: 'button', id: 'size-' + k, 'aria-pressed': String(U.size === k), onclick: () => { U.size = k; paint('view') } }, t('time.' + k)))),
    h('span', { class: 'gap' }),
    h('label', { class: 'groupby' }, h('span', { class: 'hint' }, t('time.group')), select(U.group, [['stage', t('time.by_stage')], ['person', t('time.by_person')], ['label', t('time.by_label')], ['none', t('time.by_none')]], (v) => { U.group = v; U.loose = {}; paint('view') }, { id: 'time-group' })))
}

// ---------- the days ----------
function axis(p) {
  const months = [], cells = []
  for (let i = 0; i < G.count;) {
    const day = plus(G.first, i), next = plus(day.slice(0, 8) + '01', 32).slice(0, 8) + '01', n = Math.min(between(day, next), G.count - i)
    months.push(h('div', { class: 'tl-month', style: `left:${i * G.w}px;width:${n * G.w}px` }, n * G.w > 50 && h('span', {}, dayForm({ month: lang.startsWith('zh') ? 'short' : 'long', ...(day.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }) }).format(at0(day)))))
    i += n
  }
  for (let i = 0; i < G.count; i++) {
    const day = plus(G.first, i), today = day === S.today
    if (U.size === 'month' && !today && (weekday(day) !== 1 || Math.abs(between(S.today, day)) < 2)) continue
    cells.push(h('div', { class: 'tl-day' + (today ? ' today' : isOff(day) ? ' off' : ''), style: `left:${i * G.w}px;width:${G.w}px`, title: today ? t('time.today') : null },
      h('span', {}, +day.slice(8)), G.w >= 40 && h('span', { class: 'wd' }, weekdayName(weekday(day), 'narrow'))))
  }
  return h('div', { class: 'tl-axis' }, h('div', { class: 'tl-corner' }), h('div', { class: 'tl-days', 'aria-hidden': 'true' }, months, cells,
    p.due && h('div', { class: 'tl-flag', style: `left:${xOf(p.due) - G.left + G.w}px` }, svg('flag', 11), h('span', {}, t('time.due')))))
}
function backdrop(p) {
  const week = 7 * G.w, first = weekday(G.first)
  const stripes = S.off.map((o) => { const a = (o - first + 7) % 7 * G.w; return `linear-gradient(90deg,transparent ${a}px,var(--off) ${a}px,var(--off) ${a + G.w}px,transparent ${a + G.w}px)` })
  return h('div', { class: 'tl-back', 'aria-hidden': 'true', style: `left:${G.left}px` + (stripes.length ? `;background-image:${stripes.join(',')};background-size:${week}px 100%` : '') },
    h('i', { class: 'tl-now', style: `left:${xOf(S.today) - G.left + G.w / 2}px` }),
    p.due && h('i', { class: 'tl-due', style: `left:${xOf(p.due) - G.left + G.w}px` }))
}
const SVG = 'http://www.w3.org/2000/svg'
/** Thin lines from the end of a task to the start of the one that waits for it. */
function joins(dated, height, wide) {
  const root = document.createElementNS(SVG, 'svg'), half = G.small ? 33 : G.row / 2
  for (const [k, v] of Object.entries({ class: 'tl-joins', width: wide, height, 'aria-hidden': 'true' })) root.setAttribute(k, v)
  for (const k of dated) for (const id of k.before) {
    const b = taskOf(id)
    if (!b?.due || !G.places.has(String(id))) continue
    const x1 = xOf(b.due) + G.w - 1, y1 = G.places.get(String(id)) + half, x2 = xOf(k.start ?? k.due) + 1, y2 = G.places.get(String(k.id)) + half
    const turnY = y2 > y1 ? y2 - half : y2 + half
    const d = x2 - x1 >= 8 ? `M${x1} ${y1}H${x2 - 5}V${y2}H${x2}` : `M${x1} ${y1}h4V${turnY}H${x2 - 6}V${y2}H${x2}`
    const path = document.createElementNS(SVG, 'path')
    path.setAttribute('d', d + `m-3.5 -3l3.5 3l-3.5 3`)
    path.dataset.ends = ` ${id} ${k.id} `
    root.append(path)
  }
  return root
}
function lightUp(id) {
  for (const x of byId('timeline')?.querySelectorAll('.tl-joins path') ?? []) x.classList.toggle('lit', id != null && x.dataset.ends.includes(` ${id} `))
}

// ---------- the rows ----------
const stateIcon = (task) => task.done ? svg('check', 13) : task.blocked ? svg('ban', 13) : task.mark === 'late' ? svg('alert', 13) : null
const barStyle = (start, due) => `left:${xOf(start ?? due) + 1}px;width:${(between(start ?? due, due) + 1) * G.w - 2}px`
function sideTitle(task) {
  return h('span', { class: 'tl-side' }, h('button', { type: 'button', class: 'tl-name', tabindex: task.due ? '-1' : '0', 'data-open': task.id, title: task.title, onclick: () => openTask(task.id) },
    h('span', { class: 'state' + (task.done ? '' : ' bad') }, stateIcon(task)), h('span', { class: 'one' }, task.title)))
}
function taskRow(task) {
  const label = labelOf(task.label), end = stillEnd(task), wide = (between(task.start ?? task.due, task.due) + 1) * G.w
  const percent = task.checks.length ? task.checks.filter((c) => c.done).length / task.checks.length * 100 : 0
  const said = [t('time.bar', { title: task.title, start: dayText(task.start ?? task.due), due: dayText(task.due) }), task.done && t('mark.done'), task.mark === 'late' && t('mark.late', { n: task.lateDays }), task.blocked && t('board.blocked'), task.checks.length > 0 && checkText(task), end && t('task.expected', { start: dayText(task.from ?? task.due), due: dayText(end) })].filter(Boolean).join(', ')
  return h('div', { class: 'tl-row' + (task.done ? ' done' : ''), 'data-id': task.id, style: `height:${G.row}px` },
    sideTitle(task),
    end && h('span', { class: 'tl-over', 'aria-hidden': 'true', 'data-over': task.id, title: t('task.expected', { start: dayText(task.from ?? task.due), due: dayText(end) }), style: `left:${xOf(plus(task.due, 1)) - 3}px;width:${between(task.due, end) * G.w + 2}px` }),
    h('button', { type: 'button', class: 'tl-bar' + (task.mark === 'late' ? ' late' : ''), 'data-bar': task.id, 'data-c': label?.color ?? 'none', style: barStyle(task.start, task.due), 'aria-label': said, 'aria-describedby': 'tl-keys', title: `${task.title}\n${spanText(task.start, task.due)}`,
      onpointerdown: (e) => dragBar(e, task), onclick: () => { settleNudge(); openTask(task.id) }, onkeydown: (e) => barKey(e, task), onblur: () => { if (!drawing) settleNudge() },
      onpointerenter: () => lightUp(task.id), onpointerleave: () => lightUp(null), onfocus: () => lightUp(task.id) },
      percent > 0 && h('i', { class: 'fill', style: `width:${percent}%` }),
      !G.small && [h('i', { class: 'edge start', 'data-edge': 'start' }), h('i', { class: 'edge due', 'data-edge': 'due' })],
      wide >= 64 && h('span', { class: 'one' }, task.title)))
}
function looseRow(task) {
  const today = () => setDates(task, { start: S.base, due: S.base })
  return h('div', { class: 'tl-row', 'data-id': task.id, style: `height:${G.row}px` }, sideTitle(task),
    h('button', { type: 'button', class: 'tl-loose', 'data-set-date': task.id, 'aria-label': `${t('time.set_date')}, ${task.title}`, onpointerdown: (e) => dragLoose(e, task), onclick: today }, svg('calendar', 12), h('span', {}, t('time.set_date'))))
}
const setDates = (task, dates) => run(() => call('task.set', { id: task.id, ...dates }), t('time.moved'))

// ---------- moving a bar ----------
/** What is seen while a bar moves: the bar, where it would land, the bars it pushes, and the days in words. Nothing is kept. */
function preview(task) {
  let want = null, busy = false, over = false
  const bar = document.querySelector(`[data-bar="${CSS.escape(String(task.id))}"]`), tip = byId('tl-tip'), live = byId('tl-live')
  document.querySelector(`[data-over="${CSS.escape(String(task.id))}"]`)?.setAttribute('hidden', '')
  bar?.classList.add('moving')
  for (const x of byId('timeline').querySelectorAll('.tl-joins path')) if (x.dataset.ends.includes(` ${task.id} `)) x.setAttribute('hidden', '')
  const top = G.places.get(String(task.id))
  const outline = (y, start, due, cls) => h('div', { class: 'tl-ghost ' + cls, style: `${barStyle(start, due)};top:${y + (G.row - G.bar) / 2}px;height:${G.bar}px` })
  const words = (dates, more = '') => {
    tip.hidden = false
    tip.replaceChildren(h('b', {}, spanText(dates.start, dates.due)), ...(more ? [h('span', {}, more)] : []))
    const r = bar?.getBoundingClientRect(), box = byId('tl-scroll').getBoundingClientRect()
    const x = r ? r.left : tip.at?.x ?? box.left, y = r ? r.bottom : tip.at?.y ?? box.top
    tip.style.left = Math.max(box.left + G.left + 4, Math.min(x, box.right - tip.offsetWidth - 8)) + 'px'
    tip.style.top = (y + 6 + tip.offsetHeight > innerHeight ? y - G.bar - 8 - tip.offsetHeight : y + 6) + 'px'
  }
  async function ask() {
    if (busy || !want || over) return
    const now = want
    busy = true
    want = null
    try {
      const r = await inLine(() => call('shift.preview', { id: task.id, ...now }))
      if (!want && !over) {
        const landed = r.start !== now.start || r.due !== now.due
        live.replaceChildren(...(landed && top != null ? [outline(top, r.start, r.due, 'land')] : []),
          ...r.pushed.filter((x) => G.places.has(String(x.id))).map((x) => outline(G.places.get(String(x.id)), x.start, x.due, 'pushed')))
        words(r, [r.pushed.length > 0 && t('time.pushes', { n: r.pushed.length }), landed && r.notes?.[0]].filter(Boolean).join(' · '))
      }
    } catch (e) { console.error(e) }
    busy = false
    ask()
  }
  return {
    to(dates) {
      if (bar) bar.style.cssText = barStyle(dates.start, dates.due)
      words(dates)
      if (dates.start === task.start && dates.due === task.due) { want = null; return live.replaceChildren() }
      want = dates
      ask()
    },
    end() { over = true; tip.hidden = true; live.replaceChildren(); bar?.classList.remove('moving') },
  }
}
const sideScroll = (ev, dx) => edgeScroll(byId('tl-scroll'), ev, dx, 0, G.left)
function dragBar(e, task) {
  if (G.small) return
  settleNudge()
  const edge = e.target.closest('[data-edge]')?.dataset.edge, box = byId('tl-scroll'), x0 = e.clientX + box.scrollLeft
  let by = 0, dates = { start: task.start, due: task.due }, seen
  follow(e, {
    scroll: sideScroll,
    begin() { seen = preview(task) },
    move(ev) {
      const n = Math.round((ev.clientX + box.scrollLeft - x0) / G.w)
      if (n === by) return
      by = n
      dates = edge ? sizedDates(task, n, edge) : movedDates(task, n)
      seen.to(dates)
    },
    end(ok) {
      seen.end()
      if (ok && (dates.start !== task.start || dates.due !== task.due)) return setDates(task, dates)
      paint('view')
    },
  })
}
/** A task without a day is dropped on one. */
function dragLoose(e, task) {
  if (G.small) return
  const box = byId('tl-scroll'), el = e.currentTarget
  let day = null, seen, bar
  follow(e, {
    scroll: sideScroll,
    begin() {
      seen = preview(task)
      bar = h('div', { class: 'tl-ghost land' })
      el.parentNode.append(bar)
      el.classList.add('lifted')
    },
    move(ev) {
      const r = box.getBoundingClientRect(), inside = ev.clientX > r.left + G.left && ev.clientX < r.right && ev.clientY > r.top && ev.clientY < r.bottom
      const now = inside ? plus(G.first, Math.floor((ev.clientX - r.left - G.left + box.scrollLeft) / G.w)) : null
      byId('tl-tip').at = { x: ev.clientX, y: ev.clientY + 10 }
      if (now === day) return
      day = now
      bar.hidden = !day
      if (!day) { byId('tl-tip').hidden = true; return }
      bar.style.cssText = `${barStyle(day, day)};top:${(G.row - G.bar) / 2}px;height:${G.bar}px`
      seen.to({ start: day, due: day })
    },
    end(ok) {
      seen.end()
      bar.remove()
      el.classList.remove('lifted')
      if (ok && day) setDates(task, { start: day, due: day })
    },
  })
}

/** Days moved with the keyboard are kept together, a moment after the last press, so that one undo takes them all back. */
let nudged = null
function barKey(e, task) {
  const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
  if (e.key === 'Escape' && nudged) {
    e.preventDefault()
    e.stopPropagation()
    clearTimeout(nudged.timer)
    nudged.seen.end()
    nudged = null
    holding = false
    return paint('view')
  }
  if (!by || G.small || e.altKey || e.metaKey || e.ctrlKey) return
  e.preventDefault()
  if (!nudged) { holding = true; nudged = { task, now: { start: task.start, due: task.due, days: task.days }, seen: preview(task) } }
  const dates = e.shiftKey ? sizedDates(nudged.now, by, 'due') : movedDates(nudged.now, by)
  nudged.now = { ...dates, days: workdays(dates.start, dates.due) }
  nudged.seen.to(dates)
  clearTimeout(nudged.timer)
  nudged.timer = setTimeout(settleNudge, 700)
}
function settleNudge() {
  if (!nudged) return
  const { task, now, seen, timer } = nudged
  clearTimeout(timer)
  nudged = null
  seen.end()
  holding = false
  if (now.start !== task.start || now.due !== task.due) return setDates(task, { start: now.start, due: now.due })
  flush()
}

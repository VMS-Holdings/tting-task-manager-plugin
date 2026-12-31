// The calendar: month and week, the panel of drafts without a date, one post up close, and filling the empty days.

// ---------- the days on the screen ----------
const Range = { key: '', slots: [], pastKey: '', past: [] }
const calDay = () => U.day ?? S.today
function calDays() {
  const day = calDay()
  if (U.span === 'week') {
    const n = isNarrow() ? 3 : 7, from = n === 3 ? day : weekStart(day)
    return { n, from, to: addDays(from, n - 1) }
  }
  const from = weekStart(`${day.slice(0, 7)}-01`)
  let to = addDays(weekStart(addDays(addMonths(day, 1), -1)), 6)
  const ahead = addDays(weekStart(S.today), 27)
  if (day.slice(0, 7) === S.today.slice(0, 7) && to < ahead) to = ahead
  return { n: 7, from, to }
}
/** Reads the empty times and the older posts of the days shown. Gives true when something new came. */
async function readRange() {
  const { from, to } = U.sched === 'calendar' ? calDays() : { from: S.today, to: addDays(S.today, 27) }
  const jobs = []
  const key = [S.rev, S.now, S.tz, from, to].join('|')
  if (Range.key !== key) {
    Range.key = key
    if (to < S.today) Range.slots = []
    else jobs.push(call('slots', { from: from < S.today ? S.today : from, to }).then((r) => { if (Range.key === key) Range.slots = r.slots ?? [] }))
  }
  const pastKey = S.older && from < addDays(S.today, -99) ? [S.rev, from, to].join('|') : ''
  if (Range.pastKey !== pastKey) {
    Range.pastKey = pastKey
    if (!pastKey) Range.past = []
    else jobs.push(call('posts.range', { from, to }).then((r) => { if (Range.pastKey === pastKey) Range.past = r.posts ?? [] }))
  }
  if (!jobs.length) return false
  try { await Promise.all(jobs) } catch (e) { Range.key = Range.pastKey = ''; throw e }
  return true
}
const slotsShown = () => Range.slots.filter((s) => !U.filter.channels.length || U.filter.channels.includes(s.channel))
const byTime = (a, b) => (a.time < b.time ? -1 : a.time > b.time ? 1 : 0)

// ---------- cards ----------
/** In a narrow cell only the first channel is drawn, and `tight` tells how many more there are. */
const headOf = (p) => p.channels.length ? h('span', { class: `chs${p.channels.length > 2 ? ' many' : ''}` }, channelIcons(p.channels), p.channels.length > 1 && h('span', { class: 'more tight' }, `+${p.channels.length - 1}`)) : h('span', { class: 'chs' }, svg('file', 15))
const pictureOn = (p) => p.thumb != null && (p.video ? h('span', { class: 'filmed' }, thumb(p.thumb), svg('play', 12)) : thumb(p.thumb))
const repeatMark = (p) => p.repeat && t('post.repeat_mark', { until: dayText(p.repeat.until), n: p.repeat.left })
const signs = (p) => (p.repeat || p.notes_n > 0) && h('span', { class: 'signs' },
  p.repeat && h('span', { role: 'img', 'aria-label': repeatMark(p), title: repeatMark(p) }, svg('repeat', 12)),
  p.notes_n > 0 && h('span', { title: t('post.notes_n', { n: p.notes_n }), role: 'img', 'aria-label': t('post.notes_n', { n: p.notes_n }) }, svg('note', 12), comma(p.notes_n)))
const wordsOn = (p, cls) => h('span', { class: `${cls}${p.text.trim() ? '' : ' hint'}` }, p.text.trim().replace(/\n\s*\n/g, '\n') || t('post.empty_text'))
function postCard(p) {
  const look = lookOf(p)
  const el = h('button', { type: 'button', class: `post ${look}`, 'data-post': p.id, 'data-id': `post-${p.id}`, onclick: () => openPost(el, p.id) },
    h('span', { class: 'post-top' }, headOf(p), h('time', {}, timeShort(p.time)), mark(look)),
    h('span', { class: 'post-body' }, wordsOn(p, 'two'), pictureOn(p)),
    (p.tags.length > 0 || signs(p)) && h('span', { class: 'post-end' }, tagBars(p.tags), signs(p)))
  return liftable(el, p)
}
const slotCard = (s) => {
  const c = channelOf(s.channel)
  const label = t('sched.slot', { channel: c.name, when: whenText(s.date, s.time) })
  return h('button', { type: 'button', class: 'slot', 'data-slot': `${s.channel}-${s.date}-${s.time}`, 'data-id': `slot-${s.channel}-${s.date}-${s.time}`, 'aria-label': label, title: s.kind === 'tip' ? `${label} · ${t('sched.tip')}` : label, onclick: () => openCompose({ date: s.date, time: s.time, channels: [s.channel] }) },
    serviceIcon(c.service, 16), h('span', {}, timeShort(s.time)))
}
const ghostCard = (g) => {
  const c = channelOf(g.channel)
  return h('div', { class: 'post ghost', title: g.reason }, h('span', { class: 'post-top' }, h('span', { class: 'chs' }, c && serviceIcon(c.service, 18)), h('time', {}, timeShort(g.time)), h('span', { class: 'mark ai', 'aria-hidden': 'true' }, svg('wand', 12))),
    h('span', { class: 'post-body' }, h('span', { class: 'two' }, g.title), g.thumb != null && thumb(g.thumb)))
}

/** A card that can be carried to another day, to another hour, or (a draft) to the panel of drafts without a date. */
function liftable(el, p) {
  if (p.status === 'posted') return el
  draggable(el, {
    over(x, y) {
      const panel = under(x, y, '[data-panel="tray"]')
      if (panel) return p.status === 'draft' && p.date ? panel : null
      if (under(x, y, '.cal-head')) return null
      const cell = under(x, y, '.cal [data-date]')
      if (!cell || cell.dataset.shut != null) return null
      const same = cell.dataset.date === p.date && (cell.dataset.hour == null || cell.dataset.hour === p.time?.slice(0, 2))
      return same ? null : cell
    },
    async drop(place) {
      if (!(await steady(p))) return
      if (place.dataset.panel) return movePost(p, null, null)
      movePost(p, place.dataset.date, place.dataset.hour == null ? null : `${place.dataset.hour}:00`)
    },
  })
  return el
}
async function movePost(p, date, time) {
  const r = await run(() => call('post.move', { id: p.id, date, time }))
  if (r) sayUndo(r.post?.date ? t('sched.moved', { when: whenLong(r.post.date, r.post.time) }) : t('sched.undated_done'), r.undo)
}

// ---------- month and week ----------
let slideTo = ''
let aimAt = null
function moveCalendar(way) {
  const day = calDay()
  slideTo = way < 0 ? 'slide-left' : 'slide-right'
  show({ day: U.span === 'month' ? addMonths(day, way) : addDays(day, way * calDays().n) })
}
function goToDay(day) {
  aimAt = day
  slideTo = day === calDay() ? '' : day < calDay() ? 'slide-left' : 'slide-right'
  shownKey = null
  show({ day: day === S.today ? null : day })
}
const addButton = (date, time) => h('button', { type: 'button', class: 'add', 'aria-label': t('sched.add_on', { date: time ? whenText(date, time) : dayText(date) }), title: t('side.new_post'),
  onclick: () => openCompose({ date, time: time ?? (date === S.today ? clock() : '12:00'), channels: U.filter.channels.filter(Boolean).length ? U.filter.channels.filter(Boolean) : undefined }) }, svg('plus', 15))

/** What stands on each day, in the order of time: `{ p }` a post, `{ s }` an empty time, `{ g }` what is proposed for it. */
function calendarItems() {
  const days = new Map()
  const add = (date, item) => days.has(date) ? days.get(date).push(item) : days.set(date, [item])
  for (const p of allPosts()) if (p.date && matches(p)) add(p.date, { time: p.time, p })
  const ghosts = Fill.on ? (Fill.items ?? []).filter((g) => g.use) : []
  for (const g of ghosts) add(g.date, { time: g.time, g })
  if (S.show_slots) for (const s of slotsShown()) if (channelOf(s.channel) && !isPast(s.date, s.time) && !ghosts.some((g) => g.channel === s.channel && g.date === s.date && g.time === s.time)) add(s.date, { time: s.time, s })
  for (const list of days.values()) list.sort(byTime)
  return days
}
const cardOf = (i) => i.p ? postCard(i.p) : i.s ? slotCard(i.s) : ghostCard(i.g)
const DAY_MOST = 5
function monthGrid(from, to) {
  const items = calendarItems(), rows = [], month = calDay().slice(0, 7)
  for (let start = from; start <= to; start = addDays(start, 7)) {
    rows.push(h('div', { class: 'week-row', 'data-week': start }, [0, 1, 2, 3, 4, 5, 6].map((i) => {
      const date = addDays(start, i), past = date < S.today
      const all = items.get(date) ?? [], real = all.filter((x) => !x.s)
      let room = DAY_MOST - Math.min(DAY_MOST, real.length), left = DAY_MOST
      const shown = all.filter((x) => x.s ? room-- > 0 : left-- > 0)
      return h('div', { class: `cell${past ? ' past' : ''}${date.slice(0, 7) !== month ? ' other' : ''}${date === S.today ? ' today' : ''}`, 'data-date': date, 'data-id': date, 'data-shut': past, role: 'group', 'aria-label': dayLong(date) },
        h('header', {}, h('span', { class: 'day' }, date.endsWith('-01') ? say_(date, { month: 'short', day: 'numeric' }) : String(+date.slice(8)))),
        !past && addButton(date),
        shown.map(cardOf),
        real.length > DAY_MOST && h('button', { type: 'button', class: 'more', 'data-id': `more-${date}`, onclick: (e) => openDay(e.currentTarget, date, real) }, t('sched.more_n', { n: real.length - DAY_MOST })))
    })))
  }
  return [h('div', { class: 'cal-head' }, [0, 1, 2, 3, 4, 5, 6].map((i) => h('span', { title: dayName(addDays(from, i), 'long') }, dayName(addDays(from, i))))), h('div', { class: slideTo }, rows)]
}
function openDay(anchor, date, items) {
  const box = pop(anchor, [h('header', {}, h('span', {}, dayLong(date)), h('span', { class: 'count' }, comma(items.length)), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => closePop())), h('div', { class: 'list' }, items.map(cardOf))], { cls: 'day-list', side: 'right', label: dayLong(date) })
  return box
}
const hourText = (hour) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', hour: 'numeric' }).format(new Date(`2026-01-01T${hour}:00:00Z`))
function weekGrid(from, n) {
  const items = calendarItems(), days = Array.from({ length: n }, (_, i) => addDays(from, i)), nowHour = clock().slice(0, 2)
  const cells = Array.from({ length: 24 }, (_, i) => String(i).padStart(2, '0')).map((hour) => days.map((date, i) => {
    const past = date < S.today || (date === S.today && hour < nowHour), now = date === S.today && hour === nowHour
    return h('div', { class: `hour${i ? '' : ' first'}${past ? ' past' : ''}`, 'data-date': date, 'data-hour': hour, 'data-id': `${date}-${hour}`, 'data-shut': past || now },
      !i && hour % 2 === 0 && hour > 0 && h('span', { class: 'at' }, hourText(hour)),
      (items.get(date) ?? []).filter((x) => x.time.slice(0, 2) === hour).map(cardOf),
      !past && addButton(date, now ? clock() : `${hour}:00`))
  }))
  return [h('div', { class: 'cal-head', style: `--days:${n}` }, days.map((d) => h('span', { class: d === S.today ? 'today' : '', title: dayLong(d) }, `${dayName(d)} ${+d.slice(8)}`))),
    h('div', { class: `hours ${slideTo}`, style: `--days:${n}` }, days.includes(S.today) && h('div', { class: 'now-line', id: 'now-line' }), cells)]
}
/** Puts the line of the present moment where the clock is. */
function placeNow() {
  const line = byId('now-line'), cell = line && document.querySelector(`.hour[data-date="${S.today}"][data-hour="${clock().slice(0, 2)}"]`)
  if (cell) line.style.top = `${cell.offsetTop + clock().slice(3) / 60 * cell.offsetHeight}px`
}
/** Scrolls to today, or to the day that was asked for, when other days come on the screen. */
function aimCalendar() {
  const box = document.querySelector('.cal-scroll'), day = aimAt ?? calDay()
  aimAt = null
  if (!box) return
  const { from, to } = calDays()
  const here = S.today >= from && S.today <= to
  const target = U.span === 'week' ? box.querySelector(`.hour[data-hour="${String(here ? Math.max(0, clock().slice(0, 2) - 1) : 8).padStart(2, '0')}"]`) : box.querySelector(`[data-week="${weekStart(day)}"]`)
  if (target) box.scrollTop += target.getBoundingClientRect().top - box.getBoundingClientRect().top - box.querySelector('.cal-head').offsetHeight - (U.span === 'week' ? 12 : 0)
}

const rangeText = (from, to) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', year: 'numeric', month: from.slice(0, 7) === to.slice(0, 7) ? 'long' : 'short' }).formatRange(noon(from), noon(to))
function drawCalendar(root) {
  const { n, from, to } = calDays()
  const undated = S.posts.filter((p) => p.status === 'draft' && !p.date), undatedShown = undated.filter(matches)
  const slots = S.show_slots
  root.append(
    h('div', { class: 'tools', 'data-fit': true },
      icoBtn('left', t('sched.prev'), () => moveCalendar(-1), { class: 'small', size: 18, id: 'prev' }),
      icoBtn('right', t('sched.next'), () => moveCalendar(1), { class: 'small', size: 18, id: 'next' }),
      h('button', { type: 'button', class: 'month', id: 'month', 'data-id': 'month', title: t('when.pick_day'), onclick: (e) => openJump(e.currentTarget, calDay(), goToDay) }, U.span === 'month' ? monthText(calDay()) : rangeText(from, to)),
      btn(t('sched.today'), () => goToDay(S.today), 'small', { id: 'today' }),
      seg(U.span, [['month', t('sched.month')], ['week', t('sched.week')]], (span) => { slideTo = ''; show({ span }) }),
      h('span', { class: 'gap' }),
      btn(t('sched.fill'), () => { Fill.on ? closeFill() : openFill() }, `ai s3${Fill.on ? ' on' : ''}`, { icon: 'wand', id: 'fill', title: t('sched.fill') }),
      filterButton(),
      btn(t('sched.tray'), () => { Fill.on = false; show({ tray: !U.tray }) }, `quiet s2${U.tray && !Fill.on ? ' on' : ''}`, { icon: 'tray', n: undatedShown.length, id: 'tray', title: t('sched.tray'), 'aria-expanded': String(U.tray && !Fill.on) }),
      zoneButton(),
      icoBtn('dots', t('common.more'), (e) => menu(e.currentTarget, [
        { label: t('sched.show_slots'), icon: 'clock', on: slots, act: () => run(() => call('settings.set', { show_slots: !slots })) },
        { label: t('sched.csv'), icon: 'upload', act: openCsv },
        { label: t('sched.save_view'), icon: 'bookmark', act: () => saveView() },
      ]), { id: 'more' })),
    h('div', { class: 'body' },
      h('div', { class: 'cal' }, h('div', { class: 'cal-scroll' }, U.span === 'month' ? monthGrid(from, to) : weekGrid(from, n))),
      Fill.on ? fillPanel() : U.tray && trayPanel(undatedShown, undated.length)))
  slideTo = ''
}

/** A small month to jump to a day. */
function openJump(anchor, day, ok) {
  let month = `${day.slice(0, 7)}-01`
  const box = pop(anchor, [], { cls: 'jump', label: t('when.pick_day') })
  const move = (k) => { month = addMonths(month, k); paint() }
  const paint = () => {
    const start = weekStart(month)
    const focus = holdFocus(box.el)
    fill(box.el,
      h('header', {}, icoBtn('left', t('sched.prev'), () => move(-1), { class: 'small', size: 18 }), h('b', { class: 'gap' }, monthText(month)), icoBtn('right', t('sched.next'), () => move(1), { class: 'small', size: 18 })),
      h('div', { class: 'jump-days' }, [0, 1, 2, 3, 4, 5, 6].map((i) => h('span', { 'aria-hidden': 'true' }, say_(addDays(start, i), { weekday: 'narrow' }))),
        Array.from({ length: 42 }, (_, i) => addDays(start, i)).map((d) => h('button', { type: 'button', 'data-day': d, 'data-id': d, 'aria-pressed': d === day, 'aria-label': dayLong(d), class: `${d.slice(0, 7) !== month.slice(0, 7) ? 'other' : ''}${d === S.today ? ' today' : ''}`, onclick: () => { closePop(); ok(d) } }, String(+d.slice(8))))))
    focus()
  }
  paint()
  box.place()
  box.el.addEventListener('keydown', (e) => {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[e.key]
    if (!step) return
    e.preventDefault()
    const to = addDays(document.activeElement.dataset.day ?? addDays(day, -step), step)
    if (!box.el.querySelector(`[data-day="${to}"]`)) { month = `${to.slice(0, 7)}-01`; paint() }
    box.el.querySelector(`[data-day="${to}"]`)?.focus()
  })
}

// ---------- drafts without a date ----------
/** `col` tells the columns of a board apart, where a post can stand in several. */
function bigCard(p, { when = false, lift = true, col = '' } = {}) {
  const look = lookOf(p), names = p.channels.map((id) => channelOf(id)?.name).filter(Boolean)
  const el = h('button', { type: 'button', class: `big-card ${look}`, 'data-post': p.id, 'data-id': `${col}post-${p.id}`, onclick: () => openPost(el, p.id) },
    when ? [h('span', { class: 'post-top' }, h('span', { class: 'gap' }, p.date ? t('when.at', { date: relDay(p.date) ?? dayText(p.date), time: timeText(p.time) }) : t('when.no_date')), look === 'late' && mark(look)),
      h('span', { class: 'owner' }, headOf(p), names.length < 2 && h('span', { class: 'cut' }, names[0] ?? t('sched.no_channel')))]
      : h('span', { class: 'post-top' }, headOf(p), h('span', { class: 'gap' }), badge(look)),
    wordsOn(p, 'three'), pictureOn(p), (p.tags.length > 0 || signs(p)) && h('span', { class: 'post-end' }, tagBars(p.tags), signs(p)))
  return lift ? liftable(el, p) : el
}
function trayPanel(shown, all) {
  return h('aside', { class: 'panel', 'data-panel': 'tray', 'data-id': 'panel', 'aria-label': t('sched.undated') },
    h('header', {}, h('span', {}, t('sched.undated')), h('span', { class: 'count' }, comma(shown.length)), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => show({ tray: false }))),
    h('div', { class: 'list' }, shown.length ? shown.map((p) => bigCard(p)) : all ? noMatch() : empty('tray', t('sched.undated_empty'), t('sched.undated_body'))))
}

// ---------- filling the empty days ----------
const Fill = { on: false, step: 'ask', weeks: 2, channels: null, items: null, free: [], by: null, empty: null, turn: 0 }
function openFill() {
  Object.assign(Fill, { on: true, step: 'ask', items: null, empty: null, channels: Fill.channels?.filter(channelOf) ?? S.channels.filter((c) => !c.paused).map((c) => c.id) })
  show({ menu: false })
}
function closeFill() { Fill.on = false; Fill.turn++; draw() }
async function askFill() {
  const turn = ++Fill.turn
  Fill.step = 'wait'
  draw()
  try {
    const r = await call('ai.fill', { weeks: Fill.weeks, channels: Fill.channels })
    if (turn !== Fill.turn) return
    Object.assign(Fill, { step: 'done', by: r.by, empty: r.empty, free: r.free ?? [], items: (r.items ?? []).filter((x) => channelOf(x.channel)).map((x, i) => ({ ...x, key: i, use: true })) })
    if (Fill.items.length) {
      const first = Fill.items.map((x) => x.date).sort()[0], { from, to } = calDays()
      if (first < from || first > to) return goToDay(first)
    }
  } catch (e) {
    if (turn !== Fill.turn) return
    Fill.step = 'ask'
    sayError(e)
  }
  draw()
}
async function saveFill() {
  const items = Fill.items.filter((x) => x.use).map(({ kind, id, channel, date, time }) => ({ kind, id, channel, date, time }))
  const r = await run(() => call('plan.apply', { items }))
  if (!r) return
  closeFill()
  sayUndo([t('fill.saved', { n: r.n }), r.skipped > 0 && t('fill.skipped', { n: r.skipped })].filter(Boolean).join('. '), r.undo)
}
const checkRow = (id, on, onchange, ...what) => h('label', { class: 'check-row', 'data-id': `check-${id}` }, h('input', { type: 'checkbox', checked: on, onchange }), ...what)
const flip = (list, id) => list.includes(id) ? list.filter((x) => x !== id) : [...list, id]
function fillPanel() {
  const n = Fill.items?.filter((x) => x.use).length ?? 0
  const ask = () => [
    h('p', { class: 'hint' }, t('fill.body')),
    h('div', { class: 'labelled' }, h('span', {}, t('fill.weeks')), seg(Fill.weeks, [1, 2, 4].map((w) => [w, t('fill.weeks_n', { n: w })]), (w) => { Fill.weeks = w; draw() })),
    h('div', { class: 'labelled', role: 'group', 'aria-label': t('fill.channels') }, h('span', {}, t('fill.channels')), S.channels.map((c) => checkRow(c.id, Fill.channels.includes(c.id), () => { Fill.channels = flip(Fill.channels, c.id); draw() }, serviceIcon(c.service, 20), h('span', { class: 'cut' }, c.name))),
      !S.channels.length && btn(t('side.add_channel'), () => editChannel(null), 'small', { icon: 'plus' })),
  ]
  const wait = () => [h('p', { role: 'status' }, t('fill.waiting')), h('div', { class: 'waiting', 'aria-hidden': 'true' }, [1, 2, 3].map(() => h('div', { class: 'shimmer' })))]
  const done = () => Fill.empty || !Fill.items.length
    ? empty(Fill.empty === 'slots' ? 'clock' : 'bulb', t(Fill.empty === 'slots' ? 'fill.no_slots' : 'fill.no_items'), null, Fill.empty === 'slots' ? S.channels.length > 0 && btn(t('channel.times'), (e) => S.channels.length > 1 ? menu(e.currentTarget, S.channels.map((c) => ({ label: c.name, dot: serviceIcon(c.service, 18), act: () => editChannel(c.id) }))) : editChannel(S.channels[0].id), '', { icon: 'clock' }) : btn(t('idea.new'), () => openIdea({}), '', { icon: 'plus' }))
    : [Fill.by === 'rules' && h('div', { class: 'note-line' }, svg('warn', 15), t('fill.by_rules')), Fill.items.map(fillRow)]
  return h('aside', { class: 'panel', 'data-panel': 'fill', 'data-id': 'panel', 'aria-label': t('fill.title') },
    h('header', {}, h('span', { class: 'ai-ink' }, svg('wand')), h('span', {}, t('fill.title')), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), closeFill, { id: 'fill-close' })),
    h('div', { class: `list${Fill.step === 'done' ? '' : ' roomy'}` }, { ask, wait, done }[Fill.step]()),
    h('footer', { class: 'stack' }, Fill.step === 'ask' ? [h('span', { class: 'hint' }, t('fill.sent')), btn(t('fill.go'), askFill, 'accent', { id: 'fill-go', disabled: !Fill.channels.length })]
      : Fill.step === 'wait' ? h('div', { class: 'flow' }, h('span', { class: 'hint gap' }, t('ideas.meanwhile')), btn(t('common.stop'), () => { Fill.turn++; Fill.step = 'ask'; draw() }, 'small', { icon: 'stop', id: 'fill-stop' }))
        : h('div', { class: 'flow' }, btn(t('common.back'), () => { Fill.step = 'ask'; Fill.items = null; draw() }, 'quiet', { id: 'fill-back' }), h('span', { class: 'gap' }), Fill.items.length > 0 && btn(t('fill.save', { n }), saveFill, 'accent', { id: 'fill-save', disabled: !n }))))
}
function fillRow(x) {
  const c = channelOf(x.channel), taken = (s) => Fill.items.some((o) => o !== x && o.use && o.channel === s.channel && o.date === s.date && o.time === s.time)
  const at = (s) => `${s.date} ${s.time}`
  const times = [{ date: x.date, time: x.time }, ...Fill.free.filter((s) => s.channel === x.channel && at(s) !== at(x) && !taken(s))].sort((a, b) => at(a) < at(b) ? -1 : 1)
  return h('div', { class: `pick-row${x.use ? '' : ' off'}`, 'data-id': `fill-${x.key}` },
    h('input', { type: 'checkbox', checked: x.use, 'aria-label': t('ideas.include', { title: x.title }), onchange: () => { x.use = !x.use; draw() } }),
    h('div', { class: 'fill-what' },
      h('div', { class: 'flow wrap' }, serviceIcon(c.service, 18), h('span', { class: 'hint fill-where' }, c.name), h('span', { class: `badge${x.kind === 'idea' ? '' : ' draft'}` }, svg(x.kind === 'idea' ? 'bulb' : 'draft', 12), t(`fill.${x.kind === 'idea' ? 'idea' : 'draft'}`))),
      h('div', { class: 'flow top' }, h('span', { class: 'three gap' }, x.title), x.thumb != null && thumb(x.thumb)),
      select(at(x), times.map((s) => [at(s), `${say_(s.date, { weekday: 'short', month: 'numeric', day: 'numeric' })} ${timeText(s.time)}`]), (v) => { [x.date, x.time] = v.split(' '); draw() }, { 'aria-label': t('fill.time') }),
      x.reason && h('p', { class: 'hint' }, x.reason)))
}

// ---------- one post up close ----------
const Near = { box: null, id: null, rev: null, got: null, tab: 0 }
async function openPost(anchor, id) {
  const card = postOf(id)
  if (!card) return
  const box = pop(anchor, [], { cls: 'view', side: 'right', label: card.date ? whenLong(card.date, card.time) : t('when.no_date'), onclose: () => { if (Near.box === box) Near.box = null } })
  Object.assign(Near, { box, id, rev: card.rev, got: null, tab: 0 })
  paintPost(card)
  await readPost()
}
async function readPost() {
  const { box, id } = Near
  try {
    const got = await call('post.get', { id })
    if (Near.box !== box || Near.id !== id) return
    Near.got = got
    Near.rev = got.post.rev
    paintPost({ ...postOf(id), ...got.post })
  } catch (e) { if (Near.box === box) { closePop(true); sayError(e) } }
}
/** After reading again: an open preview follows its post, and closes when the post is gone. */
function refreshOpenPost() {
  if (!Near.box) return
  const card = postOf(Near.id)
  if (!card) { while (pops.length) closePop() } else if (card.rev !== Near.rev) readPost()
}
function paintPost(p) {
  const { box, got } = Near
  const card = postOf(p.id) ?? p
  const variants = got?.post.variants ?? null
  const v = variants?.[Math.min(Near.tab, variants.length - 1)]
  const c = v ? channelOf(v.channel) : p.channels.length === 1 ? channelOf(p.channels[0]) : null
  const files = (v?.files ?? []).map((id) => got.files[id]).filter(Boolean)
  const look = lookOf(p), close = () => { while (pops.length) closePop() }
  const comment = v?.extra?.comment
  const lacks = p.status === 'draft' && p.channels.length && variants ? variants.flatMap((x) => problemsOf(x.channel, x, got.files).map((q) => variants.length > 1 ? t('problem.in', { channel: channelOf(x.channel)?.name ?? '', why: problemText(q) }) : problemText(q))) : []
  const focus = holdFocus(box.el)
  const at = box.el.querySelector('section')?.scrollTop ?? 0
  fill(box.el,
    h('header', {}, h('span', { class: 'cut' }, p.date ? whenLong(p.date, p.time) : t('when.no_date')), badge(look), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), close)),
    h('section', {},
      variants?.length > 1 && h('div', { class: 'pick-one', role: 'group', 'aria-label': t('filter.channels') }, variants.map((x, i) => h('button', { type: 'button', 'aria-pressed': String(v === x), 'aria-label': channelOf(x.channel)?.name, 'data-v': i, onclick: () => { Near.tab = i; paintPost(p) } }, channelIcon(x.channel, 30)))),
      h('div', { class: 'owner' }, c ? [serviceIcon(c.service, 30), h('span', { class: 'cut' }, c.name), v?.kind && service(c.service).kinds?.length > 1 && h('span', { class: 'hint' }, t(`kind.${v.kind}`))] : p.channels.length ? [channelIcons(p.channels, 30, 6)] : [svg('file', 20), h('span', { class: 'hint' }, t('sched.no_channel'))]),
      lacks.length > 0 && h('div', { class: 'note-line', id: 'lacks' }, svg('warn', 15), h('span', {}, lacks.map((x) => h('span', { class: 'lack' }, x)))),
      h('div', { class: 'copy' },
        h('div', { class: 'gap' }, (v?.parts ?? [p.text]).map((text, i, all) => h('div', { class: 'piece' }, h('p', { class: text.trim() ? '' : 'hint' }, text.trim() ? text : t('post.empty_text')), all.length > 1 && icoBtn('copy', t('post.copy_part', { n: i + 1 }), () => copyWords(text), { class: 'small', size: 14 }))),
          comment && h('div', { class: 'piece comment' }, h('p', {}, h('b', {}, `${t('extra.comment')} `), comment), icoBtn('copy', t('post.copy_comment'), () => copyWords(comment), { class: 'small', size: 14 }))),
        files.length ? h('div', { class: 'shots' }, files.map((f) => h('span', { class: `shot${f.kind === 'video' ? ' filmed' : ''}` }, thumb(f.id, f.name), f.kind === 'video' && svg('play', 18), f.missing ? h('span', { class: 'why' }, t('compose.file_missing')) : icoBtn('download', `${t('post.download')}: ${f.name}`, () => downloadFile(f), { class: 'small', size: 14 })))) : !got && pictureOn(p)),
      h('div', { class: 'tags' }, p.tags.map(tagPill), icoBtn('tag', t('post.add_tag'), (e) => pickTags(e.currentTarget, p.tags, (tags, id) => retag(p, tags, id)), { class: 'small', size: 14 })),
      (p.repeat || got?.group?.length > 0) && h('div', { class: 'facts' },
        p.repeat && h('span', { class: 'hint' }, svg('repeat', 13), repeatMark(p)),
        got?.group?.length > 0 && link(t('post.group', { n: got.group.length }), () => { close(); showPosts([p.id, ...got.group.map((g) => g.id)]) }))),
    h('footer', {},
      btn(t('post.copy'), () => copyWords(v ? v.parts.join('\n\n') : p.text), '', { icon: 'copy', id: 'copy-post' }),
      p.status === 'draft' ? nextStep(card, { cls: 'accent', id: 'next-step', before: close })
        : p.status === 'scheduled' && btn(t('post.posted'), () => { close(); markPosted(card) }, 'accent', { icon: 'check', id: 'mark-posted' }),
      h('span', { class: 'gap' }),
      h('button', { type: 'button', class: 'icon line', 'aria-label': p.notes_n ? t('post.notes_n', { n: p.notes_n }) : t('post.notes'), title: t('post.notes'), onclick: (e) => openNotes(e.currentTarget, p.id) }, svg('note'), p.notes_n > 0 && h('span', { class: 'dot-n' }, comma(p.notes_n))),
      icoBtn('edit', t('common.edit'), () => { close(); openCompose({ id: p.id }) }, { class: 'line', id: 'edit-post' }),
      icoBtn('dots', t('common.more'), (e) => postMenu(e.currentTarget, card), { class: 'line' })))
  box.el.querySelector('section').scrollTop = at
  box.place()
  focus()
}
/** Only the tag that was pressed changes: the others may have changed elsewhere since the list was opened. */
function retag(p, tags, id) {
  const now = postOf(p.id)?.tags ?? p.tags
  return run(() => call('post.tags', { id: p.id, tags: tags.includes(id) ? [...now.filter((x) => x !== id), id] : now.filter((x) => x !== id) }))
}
async function downloadFile(f) {
  try { const { file } = await call('file.save', { id: f.id }); if (await saveFile(file)) say(t('csv.example_saved')) } catch (e) { sayError(e) }
}

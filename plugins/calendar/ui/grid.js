// The calendar itself: the month, the week, and their shapes on a narrow screen.
const HEAD = 30, LANE = 22, HOUR = 46, WEEKDAYS = 25
const narrow = () => innerWidth < 600
const itemTitle = (i) => i.amount == null ? i.title : `${i.title} ${money(i.amount, i.currency)}`
const listOf = (id) => S.lists.find((l) => l.id === id)
const whose = (i) => i.source === 'mine' ? listOf(i.list)?.name ?? '' : t('other.' + i.source)
const mine = (i) => i.source === 'mine'
/** The time of an item in words, or the days when it has none. */
function itemTime(i) {
  if (i.start_time) return i.start === i.end ? clocks(i.start_time, i.end_time) : t('when.range', { from: `${shortDay(i.start, null)} ${clock(i.start_time)}`, to: `${shortDay(i.end, null)} ${clock(i.end_time)}` })
  if (i.at) return i.kind === 'start' ? clock(i.at) : t('when.until_time', { time: clock(i.at) })
  return i.start === i.end ? t('grid.all_day') : daysText(i.start, i.end)
}
const whole = (i) => [itemTime(i), itemTitle(i), whose(i), i.place].filter(Boolean).join(' · ')
const look = (i) => mine(i) ? { class: 'mine', 'data-color': listOf(i.list)?.color ?? 'slate' } : { class: 'other', 'data-source': null, 'data-from': i.source }
const isFresh = (i) => mine(i) && U.fresh.has(i.id)

function openItem(i, day) {
  if (mine(i)) openEvent(i.id, i.start)
  else openFrom(i, day)
}
/** One item on the calendar. `more` are the props of the place it is put in. */
function bar(b, more = {}, inside = null) {
  const i = S.items[b.key], { class: kind, ...rest } = look(i)
  const begins = i.start_time ?? (i.kind === 'start' ? i.at : null), time = begins && !b.before && i.start === i.end && clock(begins)
  return h('button', { type: 'button', ...rest, 'data-key': b.key, title: whole(i), 'aria-label': `${i.start === i.end ? shortDay(i.start) + ' · ' : ''}${whole(i)}`, onclick: () => openItem(i), ...more, class: ['bar', kind, b.before && 'before', b.after && 'after', isFresh(i) && 'fresh', more.class].filter(Boolean).join(' ') },
    inside ?? [!mine(i) && svg(i.source, 12), h('span', { class: 'cut' }, time && h('span', { class: 'at' }, time), itemTitle(i), i.at && !time && ` ${itemTime(i)}`)])
}

/** What fits in `slots` lanes: the parts of the bars, and how many are left out of each column. */
function fit(bars, slots) {
  const cols = Array.from({ length: 7 }, (_, c) => bars.filter((b) => c >= b.col && c < b.col + b.span))
  const room = cols.map((list) => list.every((b) => b.lane < slots) ? slots : slots - 1)
  const parts = []
  for (const b of bars) {
    let from = null
    for (let c = b.col; c <= b.col + b.span; c++) {
      const seen = c < b.col + b.span && b.lane < room[c]
      if (seen && from === null) from = c
      if (!seen && from !== null) {
        parts.push({ ...b, col: from, span: c - from, before: b.before || from > b.col, after: b.after || c < b.col + b.span })
        from = null
      }
    }
  }
  return { parts, left: cols.map((list, c) => list.filter((b) => b.lane >= room[c]).length) }
}
const place = (b) => ({ style: `--col:${b.col};--span:${b.span};--lane:${b.lane}` })
const moreBtn = (n, day) => n > 0 && h('button', { type: 'button', class: 'more', 'data-f': 'more' + day, onclick: () => openDay(day) }, t('grid.more', { n }))

function dayNumber(day, first) {
  const long = first || day.endsWith('-01')
  return long ? dates({ month: 'short', day: 'numeric' }).format(dateOf(day)) : String(Number(day.slice(8)))
}
const dateBtn = (d, text) => h('button', { type: 'button', class: 'date', 'data-f': 'date' + d.date, 'aria-label': t('grid.day', { date: dayText(d.date), n: d.keys.length }), 'aria-current': d.date === S.today ? 'date' : null, title: t('grid.open_day', { date: dayText(d.date) }), onclick: () => openDay(d.date) }, h('span', {}, text))
/** The empty part of a day. The keyboard gets the same from the day panel and the `n` key. */
const emptyBtn = (when, onclick, more = {}) => h('button', { type: 'button', class: 'blank', tabindex: -1, 'aria-label': t('grid.new_at', { when }), onclick, ...more })
const weekdayRow = () => h('div', { class: 'weekdays', 'aria-hidden': 'true' }, S.days.slice(0, 7).map((d) => h('span', {}, weekdayName(weekdayOf(d.date)))))
const outside = (day) => S.view === 'month' && day.slice(0, 7) !== S.date.slice(0, 7)

function slotsNow() {
  const rows = S.weeks.length
  return Math.max(2, Math.floor(((byId('grid').clientHeight - WEEKDAYS) / rows - HEAD - 3) / LANE))
}
function month(slots) {
  return [weekdayRow(), h('div', { class: 'weeks' }, S.weeks.map((w, n) => {
    const days = S.days.slice(n * 7, n * 7 + 7), { parts, left } = fit(w.bars, slots)
    return h('div', { class: 'week' },
      days.map((d, c) => h('div', { class: 'cell' + (outside(d.date) ? ' outside' : '') + (d.date === S.today ? ' today' : ''), 'data-day': d.date, style: `--lane:${slots - 1}` },
        emptyBtn(dayText(d.date), () => newEvent({ start: d.date })), dateBtn(d, dayNumber(d.date, n + c === 0)), moreBtn(left[c], d.date))),
      parts.map((b) => bar(b, place(b))))
  }))]
}

function week() {
  const slots = 4, all = S.week.bars, { parts, left } = fit(all, slots)
  const lanes = Math.min(slots, Math.max(1, ...all.map((b) => b.lane + 1)))
  const perDay = S.days.map((_, c) => S.week.blocks.filter((b) => b.col === c))
  return [
    h('div', { class: 'heads' }, h('span'), S.days.map((d) => h('div', { class: 'head' + (d.date === S.today ? ' today' : '') }, h('span', { class: 'weekday' }, weekdayName(weekdayOf(d.date))), dateBtn(d, dayNumber(d.date, d === S.days[0]))))),
    h('div', { id: 'allday', style: `--lanes:${lanes}` }, h('span', { class: 'gutter' }, t('grid.all_day')),
      h('div', { class: 'week' }, S.days.map((d, c) => h('div', { class: 'cell', 'data-allday': d.date, style: `--lane:${slots - 1}` }, emptyBtn(dayText(d.date), () => newEvent({ start: d.date })), moreBtn(left[c], d.date))), parts.map((b) => bar(b, place(b))))),
    h('div', { id: 'hours', tabindex: 0, role: 'group', 'aria-label': periodText() },
      h('div', { class: 'gutter', 'aria-hidden': 'true' }, Array.from({ length: 23 }, (_, n) => h('span', { style: `top:${(n + 1) * HOUR}px` }, clock(`${two(n + 1)}:00`)))),
      S.days.map((d, c) => h('div', { class: 'col' + (d.date === S.today ? ' today' : ''), 'data-day': d.date }, hourBlank(d.date), perDay[c].map((b) => block(b)), d.date === S.today && h('i', { class: 'now', title: t('grid.now') })))),
  ]
}
function hourBlank(day) {
  const at = (e) => Math.min(1410, Math.max(0, Math.floor(e.offsetY / HOUR * 2) * 30))
  const ghost = h('span', { class: 'ghost' })
  return emptyBtn(dayText(day), (e) => {
    const from = e.detail ? at(e) : 540, start = momentOf(day, from), end = momentOf(day, from + 60)
    newEvent({ start: day, start_time: start.time, end: end.day, end_time: end.time })
  }, { onpointermove: (e) => {
    const from = at(e)
    ghost.style.top = `${from / 60 * HOUR}px`
    ghost.textContent = clock(momentOf(day, from).time)
    if (!ghost.isConnected) e.currentTarget.append(ghost)
  }, onpointerleave: () => ghost.remove() })
}
/** Is a column too narrow for two times next to each other? */
const tight = () => byId('grid').clientWidth < 820
function block(b) {
  const i = S.items[b.key], high = Math.max(20, (b.bottom - b.top) / 60 * HOUR - 2), lines = Math.floor((high - 6) / 16)
  const thin = b.slots > 1, short = thin || tight(), time = !thin || lines > 2, own = time ? lines - 1 : lines
  return bar(b, { class: thin ? 'block thin' : 'block', style: `top:${b.top / 60 * HOUR}px;height:${high}px;left:calc(${b.slot / b.slots * 100}% + 1px);width:calc(${100 / b.slots}% - 3px)` },
    lines < 2
      ? [!mine(i) && svg(i.source, 12), h('span', { class: 'cut' }, h('span', { class: 'at' }, clock(i.start_time)), itemTitle(i))]
      : [h('span', { class: 'cut name', style: `-webkit-line-clamp:${own}` }, !mine(i) && svg(i.source, 12), itemTitle(i)), time && h('span', { class: 'cut at' }, short ? clock(i.start_time) : clocks(i.start_time, i.end_time)), i.place && !thin && lines > 3 && h('span', { class: 'cut at' }, i.place)])
}

/** A line of a day: in the day panel, and on a narrow screen. */
function dayRow(key, day) {
  const i = S.items[key], { class: kind, ...rest } = look(i)
  return h('button', { type: 'button', class: ['line', kind, isFresh(i) && 'fresh'].filter(Boolean).join(' '), ...rest, 'data-key': key, onclick: () => openItem(i, day) },
    h('span', { class: 'when' }, i.start_time && i.start === i.end ? [h('span', {}, clock(i.start_time)), h('span', { class: 'hint' }, clock(i.end_time))] : h('span', { class: 'word' }, i.at ? itemTime(i) : t('grid.all_day'))),
    mine(i) ? h('i', { class: 'strip' }) : svg(i.source, 15),
    h('span', { class: 'what' }, h('span', { class: 'name' }, itemTitle(i), i.sample && !mine(i) && tag(t('sample.mark'))), h('span', { class: 'hint' }, [i.start !== i.end && itemTime(i), whose(i), i.place].filter(Boolean).join(' · '))))
}
const tag = (text, cls = '') => h('span', { class: 'tag ' + cls }, text)
const dayRows = (d) => d?.keys.length ? h('div', { class: 'lines' }, d.keys.map((k) => dayRow(k, d.date))) : h('p', { class: 'empty' }, t('day.empty'))

const colorsOf = (d) => d.keys.slice(0, 3).map((k) => { const { class: kind, ...rest } = look(S.items[k]); return h('i', { class: 'dot ' + kind, ...rest }) })
function smallMonth() {
  const picked = S.days.find((d) => d.date === U.day) ?? S.days.find((d) => d.date === S.today) ?? S.days.find((d) => !outside(d.date))
  return [weekdayRow(), h('div', { class: 'days' }, S.days.map((d, n) => h('button', { type: 'button', class: 'cell' + (outside(d.date) ? ' outside' : '') + (d.date === S.today ? ' today' : ''), 'data-day': d.date, 'aria-pressed': String(d === picked), 'aria-label': t('grid.day', { date: dayText(d.date), n: d.keys.length }), onclick: () => { U.day = d.date; drawGrid() } },
    h('span', { class: 'date' }, h('span', {}, d.date === S.today ? String(Number(d.date.slice(8))) : dayNumber(d.date, n === 0))), h('span', { class: 'dots' }, colorsOf(d), d.keys.length > 0 && h('span', { class: 'count' }, comma(d.keys.length)))))),
  h('section', { id: 'day-list' }, dayHead(picked.date), dayRows(picked))]
}
const dayHead = (day) => h('header', {}, h('h2', {}, dayText(day), day === S.today && tag(t('when.today'))), icoBtn('plus', t('grid.new_at', { when: dayText(day) }), () => newEvent({ start: day }), { 'data-f': 'add' + day }))
const smallWeek = () => S.days.map((d) => h('section', { class: 'daily', 'data-day': d.date }, dayHead(d.date), dayRows(d)))

let shownFrom = null
function drawGrid() {
  const grid = byId('grid'), small = narrow()
  grid.className = (S.view === 'month' ? 'monthly' : 'weekly') + (small ? ' small' : '')
  grid.style.setProperty('--rows', S.weeks?.length ?? 1)
  const slots = !small && S.view === 'month' ? slotsNow() : 0
  const hours = byId('hours'), top = hours?.scrollTop ?? 0
  const drawn = paint('grid', [S.view, small, slots, S.view === 'week' && tight(), S.today, S.date, S.days, S.weeks, S.week, S.items, S.lists.map((l) => [l.name, l.color]), small && U.day], () => small ? S.view === 'month' ? smallMonth() : smallWeek() : S.view === 'month' ? month(slots) : week())
  if (byId('hours') && drawn) {
    const same = shownFrom === S.from && hours
    byId('hours').scrollTop = same ? top : Math.min(7 * 60, ...S.week.blocks.map((b) => b.top)) / 60 * HOUR - 8
  }
  shownFrom = byId('hours') ? S.from : null
  drawNow()
}
function drawNow() {
  const line = document.querySelector('.now')
  if (line) line.style.top = `${minutesOf(S.now) / 60 * HOUR}px`
}

// The cards on the desktop of tting-os: `next`, what comes next, and `month`, on which days there is something.
const HEAD = 18
const ROW = 24
/** With the time under the name, where they do not fit side by side. */
const TALL = 38
/** Below this height there is room for one week of the month. */
const LOW = 150
/** One cell wide. */
const narrow = () => innerWidth <= 200
let S = null
let W = { widget: 'next', compact: false }
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'calendar' } })
const all = (cls, title, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, 'aria-label': title, onclick: open }, children)
const note = (text) => all('note', null, h('span', {}, text))

const startOf = (i) => i.start_time ?? i.at
const isOn = (i) => i.on === S.today && i.start_time && (i.start < S.today || i.start_time <= S.now)
const said = (i) => [nearDay(i.on), itemTime(i), i.title].join(' · ')
const why = () => t(S.off ? 'grid.none_shown' : S.waiting ? 'other.waiting' : S.failed ? 'widget.failed' : S.own ? 'look.empty' : 'widget.empty')
const timeOf = (i) => i.start_time || i.kind === 'start' ? startOf(i) && clock(startOf(i)) : itemTime({ ...i, start: i.on, end: i.on })
/** `null` when there is only room for the name. */
const beside = (i) => narrow() && !startOf(i) ? null : timeOf(i) ?? t('grid.all_day')
const highOf = (i) => narrow() && beside(i) ? TALL : ROW
const row = (i) => h('button', { class: 'row', type: 'button', 'data-id': i.key, title: said(i), 'aria-label': said(i), style: `height:${highOf(i)}px`, onclick: open },
  i.source === 'mine' ? h('i', { class: 'strip', 'data-color': i.color }) : h('span', { class: 'from', 'data-from': i.source }, svg(i.source, 13)),
  h('span', { class: 'what' }, h('span', { class: 'name' }, i.title), beside(i) && h('span', { class: 'at' }, beside(i))))
function next() {
  const moment = `${S.today}T${S.now}`, ahead = S.next.filter((i) => i.over > moment), [first] = ahead
  if (!first) return note(why())
  if (W.compact) {
    const at = startOf(first), today = first.on === S.today
    const big = isOn(first) ? t('grid.now') : !today ? nearDay(first.on) : at ? clock(at) : t('grid.all_day')
    return all('compact', said(first), h('strong', { class: big.length > 6 ? 'long' : null }, big), h('span', {}, !today && at ? `${clock(at)} ${first.title}` : first.title))
  }
  const out = []
  let left = innerHeight, day = null
  for (const i of ahead) {
    left -= highOf(i) + (i.on === day ? 0 : HEAD)
    if (left < 0 && day) break
    if (i.on !== day) out.push(h('p', { class: 'head' }, h('span', {}, i.on === S.today && !narrow() ? `${t('when.today')} · ${shortDay(i.on)}` : nearDay(i.on)), !day && S.failed && !narrow() && h('span', { class: 'part', title: t('widget.failed') }, t('widget.part'))))
    day = i.on
    out.push(row(i))
  }
  return out
}

const dayName = (d) => t('grid.day', { date: dayText(d.date), n: d.n })
function month() {
  const now = S.days.find((d) => d.date === S.today)
  if (W.compact) return all('compact', dayName(now), h('span', {}, weekdayName(weekdayOf(S.today), 'long')), h('strong', {}, String(Number(S.today.slice(8)))), h('span', {}, t('look.count', { n: now.n })))
  const low = innerHeight < LOW, at = S.days.indexOf(now), from = at - at % 7
  const days = low ? S.days.slice(from, from + 7) : S.days
  const cell = (d) => h('span', { class: ['day', d.date === S.today && 'today', !low && d.date.slice(0, 7) !== S.today.slice(0, 7) && 'outside'].filter(Boolean).join(' ') },
    h('b', {}, String(Number(d.date.slice(8)))), h('span', { class: 'dots' }, d.marks.map((m) => h('i', m.source === 'mine' ? { class: 'dot', 'data-color': m.color } : { class: 'dot other', 'data-from': m.source }))))
  return all('month', dayName(now), !low && h('span', { class: 'name' }, dates({ month: 'long' }).format(dateOf(S.today))),
    h('span', { class: 'grid' }, days.slice(0, 7).map((d) => h('span', { class: 'weekday' }, weekdayName(weekdayOf(d.date), narrow() ? 'narrow' : 'short'))), days.map(cell)))
}

function draw() { if (S) put('widget', W.widget === 'month' ? month() : next()) }
const read = async () => { const s = await call('glance'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** Right after the app has started, the plugin's server may not answer yet. */
let retry
function load() {
  clearTimeout(retry)
  return read().then((show) => { show(); if (!asked) readPlaces() }, (e) => { if (!S) put('widget', note(errorText(e))); retry = setTimeout(load, 3000) })
}

/** The other places are only remembered while the plugin runs. They start with the app too, and some answer later than this. */
const READ_AGAIN = [0, 20_000, 60_000]
const EVERY = 600_000
let asked = 0
async function readPlaces() {
  setTimeout(readPlaces, READ_AGAIN[++asked] ? READ_AGAIN[asked] - READ_AGAIN[asked - 1] : EVERY)
  if (document.hidden) return
  await Promise.all(S.places.map((id) => call('others.read', { id, from: S.from, to: S.to }).catch(console.error)))
  peek()
}
/** What the person changes in the plugin's window, what the window read, and the time: the app tells a widget of none. */
async function peek() {
  if (!S || document.hidden) return
  try {
    const now = await call('rev')
    if (['rev', 'news', 'today'].some((k) => now[k] !== S[k])) refresh()
    else if (now.now !== S.now) { S.now = now.now; drawAround(draw) }
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); load() },
  reload: read,
  route: look,
})

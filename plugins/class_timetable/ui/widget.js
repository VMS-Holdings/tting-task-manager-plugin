// The card on the desktop of tting-os: the class that is on or comes next, and the nearest deadlines. It is in sight of everybody who
// passes, so there are no grades, absences or memos on it. Pressing it opens the plugin.
let S = null
let compact = false
const TALL = 160, NARROW = 160

/** The day as short as it can be: within a week the weekday is enough, but the one of today is seven days off. */
const dayWord = (c) => c.days_left < 2 ? leftText(c.days_left) : c.days_left < 7 ? fmt({ weekday: 'short' }).format(dateOf(c.date)) : fmt({ month: 'numeric', day: 'numeric' }).format(dateOf(c.date))
/** What is still ahead first. What is late has its place when nothing else is. */
function deadlines() {
  const all = S.items.filter((i) => i.kind !== 'prep' && !['undated', 'ended'].includes(i.group))
  return [...all.filter((i) => i.group !== 'overdue'), ...all.filter((i) => i.group === 'overdue')]
}
const line = (cls, ...inside) => el('span', { class: cls }, inside)
const dot = (color) => el('i', { class: 'dot', 'aria-hidden': 'true', 'data-color': color ?? 'none' })
const left = (i) => el('b', { class: 'left' + (i.group === 'overdue' ? ' late' : i.days_left <= 1 ? ' soon' : '') }, leftText(i.days_left))

function draw() {
  if (!S) return
  const now = S.now_class, c = now ?? S.next_class, course = c && S.courses.find((x) => x.id === c.course), due = deadlines()
  const inside = []
  if (!S.semester || (!S.courses.length && !S.items.length)) inside.push(line('empty', t('widget.empty')))
  else if (compact) {
    if (c) inside.push(line('hint', now ? t('side.now') : dayWord(c)), line(now ? 'big words' : 'big', now ? t('side.left', { n: now.minutes_left }) : c.start), line('name', dot(course?.color), line('cut', course?.name)))
    else if (due.length) inside.push(line('big words', leftText(due[0].days_left)), line('two', due[0].title))
    else inside.push(line('empty', t('widget.none')))
  } else {
    if (c) inside.push(
      line('row', dot(course?.color), line('cut strong', course?.name), el('b', { class: 'when' }, now ? t('side.left', { n: now.minutes_left }) : `${dayWord(c)} ${c.start}`)),
      line('row sub', line('cut', [now ? t('side.now') : t('side.next'), c.room || `${c.start}–${c.end}`].join(' · '))))
    else inside.push(line('row sub none', t('widget.none')))
    const rows = due.slice(0, innerHeight < TALL ? 1 : innerWidth <= NARROW ? 2 : 3)
    inside.push(line('dues', rows.length ? rows.map((i) => line('row', svg(i.kind, 13), line('cut', i.title), left(i))) : line('row sub', t('widget.no_due'))))
  }
  const said = [c && [course?.name, now ? t('side.now') : dayWord(c), `${c.start}–${c.end}`, c.room].filter(Boolean).join(' '), !compact && due[0] && `${due[0].title} ${leftText(due[0].days_left)}`].filter(Boolean).join('\n')
  paint('widget', el('button', { class: 'all' + (compact ? ' compact' : ''), type: 'button', id: 'open', title: said || t('widget.title'), onclick: () => post({ kind: 'go', route: { screen: 'plugin', key: 'class_timetable' } }) }, inside))
}
async function look() {
  const s = await call('state')
  return () => { S = s; draw() }
}
/** `init` comes again when the language changes: what was shown stays when that reading fails. */
const fail = (e) => { if (S) console.error(e); else paint('widget', el('p', { class: 'empty' }, errorText(e))) }
const sized = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)

start({
  init(m) { sized(m); look().then((show) => show(), fail) },
  reload: look,
  route: sized,
})
// Nobody tells a widget what the person changes in the window, that a class has ended or that a day has begun.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try { const r = await call('rev'); if (['rev', 'today', 'time'].some((k) => r[k] !== S[k])) await refresh() } catch (e) { console.error(e) }
}, 5000)

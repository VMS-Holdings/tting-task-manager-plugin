// How days and the time that is left are written, for the screen and the widgets alike. `S` is what the server said last.
const shapes = new Map()
function dates(how) {
  const key = lang + JSON.stringify(how)
  if (!shapes.has(key)) shapes.set(key, new Intl.DateTimeFormat(lang, how))
  return shapes.get(key)
}
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const isDay = (day) => /^(19[7-9]|2\d\d)\d-\d\d-\d\d$/.test(day ?? '')
/** The year is said only when it could be taken for another one. */
const farAway = (day) => Math.abs(dateOf(day) - dateOf(S.today)) > 180 * 86400000 && { year: 'numeric' }
const dayText = (day) => dates({ month: 'short', day: 'numeric', weekday: 'short', ...farAway(day) }).format(dateOf(day))
const clock = (time) => dates({ hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(new Date(2024, 0, 1, ...time.split(':').map(Number)))
const whenText = (day, time) => [dayText(day), time && clock(time)].filter(Boolean).join(' ')
/** A moment the server wrote, YYYY-MM-DDTHH:MM… of this computer. */
const momentText = (at) => whenText(at.slice(0, 10), at.slice(11, 16))
function dueText(due, event = false) {
  if (['days', 'hours', 'minutes'].includes(due.kind)) return t('due.' + due.kind, { n: due.n })
  if (['today', 'past'].includes(due.kind)) return t(event ? 'due.event_' + due.kind : 'due.' + due.kind)
  return t('deadline.' + due.kind)
}

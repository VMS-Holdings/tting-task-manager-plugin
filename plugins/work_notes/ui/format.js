// Days as people write them, for the screen and the widget.
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
/** The year is written only when the day is far from today. */
function dayText(day, today, weekday = false) {
  const near = Math.abs(dateOf(day) - dateOf(today)) < 180 * 86400e3
  return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(near ? weekday && { weekday: 'short' } : { year: 'numeric' }) }).format(dateOf(day))
}
const DAY_MS = 86400e3
function dueText(due, today) {
  const n = Math.round((dateOf(due) - dateOf(today)) / DAY_MS)
  return n < 7 ? new Intl.RelativeTimeFormat(lang, { numeric: 'auto' }).format(n, 'day') : dayText(due, today)
}

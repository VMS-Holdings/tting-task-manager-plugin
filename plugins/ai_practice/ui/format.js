// How dates, times, scores and what comes next are written: the same in the window and in the widgets.
const day = (at) => new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric' }).format(at)
const when = (at) => new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', hour: 'numeric', minute: '2-digit' }).format(at)
const clock = (secs) => { const n = Math.max(0, Math.min(359999, Math.floor(secs))); return [n / 3600, (n / 60) % 60, n % 60].map((x) => String(Math.floor(x)).padStart(2, '0')).join(':') }
const pct = (n) => `${new Intl.NumberFormat(lang, { maximumFractionDigits: 2 }).format(n)}%`
/** The colour of a score: below 50, below 80 and above. */
const tone = (n) => (n < 50 ? 'bad' : n < 80 ? 'mid' : 'good')
const dueAt = (time) => (time.due ? new Date(`${time.due}T${time.due_time || '23:59'}:${time.due_time ? '00' : '59'}`).getTime() : null)
const dueText = (time) => (time.due_time ? when(dueAt(time)) : day(dueAt(time)))
function startUnit(c) {
  const goOn = c.status === 'none' || c.status === 'done' ? null : c.units.find((u) => u.key === c.last && u.open) ?? c.units.find((u) => u.open && u.status !== 'done')
  return (goOn ?? c.units[0]).key
}
/** The first thing left to do in a course. Null while what is left is being written. */
const nextUnit = (c) => c.units.find((u) => u.need && u.open && u.status !== 'done') ?? null

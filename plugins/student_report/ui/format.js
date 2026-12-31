// Days, numbers and names of kinds as a person reads them: the same on the screen and in the widgets.
const pad = (n) => String(n).padStart(2, '0')
const dayOf = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
const dateOf = (day) => new Date(`${day}T00:00:00`)
const addDays = (day, n) => { const d = dateOf(day); d.setDate(d.getDate() + n); return dayOf(d) }
/** 2026.12.30 */
const dots = (day) => day.replaceAll('-', '.')
/** 26.12.30 */
const shortDots = (day) => dots(day).slice(2)
const isDay = (v) => /^\d{4}-\d\d-\d\d$/.test(v) && !Number.isNaN(+dateOf(v)) && dayOf(dateOf(v)) === v
const monthName = (day) => t(`month.${+day.slice(5, 7)}`)
/** For buttons. */
const shortMonth = (day) => /^(ko|ja|zh)/.test(lang) ? monthName(day) : new Intl.DateTimeFormat(lang, { month: 'short' }).format(dateOf(day))
const weekday = (day) => new Intl.DateTimeFormat(lang, { weekday: 'short' }).format(dateOf(day))
const longDay = (day) => `${new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long', day: 'numeric' }).format(dateOf(day))} (${weekday(day)})`
const monthDay = (day) => new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric' }).format(dateOf(day))
/** The month before the one of `day`, first to last day. */
const lastMonth = (day) => { const d = dateOf(day); return [dayOf(new Date(d.getFullYear(), d.getMonth() - 1, 1)), dayOf(new Date(d.getFullYear(), d.getMonth(), 0))] }
const thisMonth = (day) => [`${day.slice(0, 8)}01`, day]
/** A score or an average without zeros at its end. */
const score = (n) => String(Math.round(n * 100) / 100)
const inUnit = (n, unit) => t(unit === 'count' ? 'unit.counts' : 'unit.points', { n: typeof n === 'number' ? score(n) : n })
const size = (bytes) => bytes < 1024 ? `${bytes}B` : bytes < 1048576 ? `${Math.round(bytes / 1024)}KB` : `${(bytes / 1048576).toFixed(1)}MB`
const first = (name) => [...name.trim()][0] ?? ''
const LOOK = { present: 'here', early: 'early', absent: 'absent', late: 'late', makeup: 'makeup' }
const KINDS = ['achievement', 'monthly', 'weekly', 'quiz', 'other']

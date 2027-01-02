// How numbers, days and states are written, on every screen and on the widgets. `S` is what the server keeps.
const money = (n) => n == null ? '–' : new Intl.NumberFormat(lang, { style: 'currency', currency: S.prefs.currency, currencyDisplay: 'narrowSymbol', minimumFractionDigits: 0, maximumFractionDigits: Math.max(S.prefs.digits, n % 1 ? 2 : 0) }).format(n)
const num = (n, most = 4) => n == null ? '–' : new Intl.NumberFormat(lang, { maximumFractionDigits: most }).format(n)
const qty = (n, unit) => n == null ? '–' : `${num(n, 2)}${unit ? (lang === 'ko' || lang === 'ja' || lang === 'zh-Hans' ? '' : ' ') + unit : ''}`
const dateOf = (ymd) => { const [y, m, d] = ymd.split('-').map(Number); return new Date(y, m - 1, d) }
const ymd = (d) => { d = new Date(d); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }
const sameYear = (d) => d.getFullYear() === new Date().getFullYear()
/** A day as text: Jan 9, with the year when it is not this one. */
const dayText = (v) => { if (v == null) return '–'; const d = typeof v === 'string' ? dateOf(v) : new Date(v); return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(sameYear(d) ? {} : { year: 'numeric' }) }).format(d) }
const timeText = (ms) => new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(ms)
const daysFrom = (v) => Math.round((dateOf(typeof v === 'string' ? v : ymd(v)) - dateOf(ymd(Date.now()))) / 864e5)
const relative = (n, unit) => new Intl.RelativeTimeFormat(lang, { numeric: 'auto' }).format(n, unit)
/** A moment as text: today 08:12, yesterday 17:00, Jan 2 09:30. */
const when = (ms) => { if (ms == null) return '–'; const n = daysFrom(ms); return `${Math.abs(n) <= 1 ? relative(n, 'day') : dayText(ms)} ${timeText(ms)}` }
/** How long ago: 12 minutes ago. */
function ago(ms) {
  const min = Math.round((ms - Date.now()) / 6e4)
  if (min >= 0) return relative(0, 'second')
  if (min > -60) return relative(min, 'minute')
  if (Math.abs(min) < 1440) return relative(Math.round(min / 60), 'hour')
  return Math.abs(min) < 43200 ? relative(Math.round(min / 1440), 'day') : dayText(ms)
}
const unitText = (n, unit) => new Intl.NumberFormat(lang, { style: 'unit', unit, unitDisplay: lang === 'ko' || lang === 'ja' || lang === 'zh-Hans' ? 'long' : 'short', maximumFractionDigits: 1 }).format(n)
/** A length of time: 3 days 4 hr, 50 min. */
function lasting(ms) {
  if (ms == null) return '–'
  const min = Math.round(ms / 6e4)
  if (min < 60) return unitText(min, 'minute')
  if (min < 2880) { const m = min % 60; return unitText(Math.floor(min / 60), 'hour') + (m ? ' ' + unitText(m, 'minute') : '') }
  const hours = Math.round(min / 60) % 24
  return unitText(Math.floor(Math.round(min / 60) / 24), 'day') + (hours ? ' ' + unitText(hours, 'hour') : '')
}
const hours = (n) => n == null ? '–' : unitText(n, 'hour')

/** A day near today: a word, or without the year within half a year, where it cannot be mistaken. */
const goodDay = (d) => { if (d == null) return '–'; const n = daysFrom(d); return Math.abs(n) <= 1 ? relative(n, 'day') : Math.abs(n) < 180 ? new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric' }).format(typeof d === 'string' ? dateOf(d) : d) : dayText(d) }

// ---------- works and machines ----------
const ACTIVE = ['open', 'hold', 'doing']
/** The earlier one of the start and the due time. */
const beginOf = (w) => w.start == null ? w.due : w.due == null ? w.start : Math.min(w.start, w.due)
const nullLast = (a, b) => a == null ? (b == null ? 0 : 1) : b == null ? -1 : a - b
/** Whether a work begins after today. One that somebody is at is never later. */
const isLater = (w) => w.status !== 'doing' && beginOf(w) != null && daysFrom(beginOf(w)) > 0
const dueText = (w) => w.due == null ? '' : w.due_time ? when(w.due) : Math.abs(daysFrom(w.due)) <= 1 ? relative(daysFrom(w.due), 'day') : dayText(w.due)
/** How long a late work is late. */
const lateText = (w) => { const d = -daysFrom(w.due); return d > 0 ? t('work.late_days', { n: d }) : t('work.late_today', { time: timeText(w.due) }) }
/** The state of an asset, or of one line of its record. */
function stateLook(a) { return a.state === 'up' ? ['green', t('state.up')] : a.state === 'off' ? ['', t('state.off')] : [a.planned ? 'sky' : 'red', t(a.planned ? 'state.planned' : 'state.unplanned')] }

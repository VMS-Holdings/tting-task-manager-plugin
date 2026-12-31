// How amounts, days and times are written, on the screen and in the widgets. `S` is what the plugin knows.
const DECIMALS = { KRW: 0, USD: 2, JPY: 0, CNY: 2, EUR: 2, BRL: 2 }
const scale = () => 10 ** DECIMALS[S.settings.currency]
/** An amount of the smallest unit, without decimals that are zero. */
function money(n) {
  if (n == null) return t('none')
  const whole = n % scale() === 0
  const digits = whole ? 0 : DECIMALS[S.settings.currency]
  return t(`money.${S.settings.currency}`, { n: new Intl.NumberFormat(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n / scale()) })
}
/** The same with thousands or millions as a word, for where there is little room. */
const shortMoney = (n) => t(`money.${S.settings.currency}`, { n: new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 1, useGrouping: 'always' }).format(n / scale()) })

// ---------- days and times ----------
const asDate = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d) }
const isoOf = (date) => `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
const isoDay = (ms) => isoOf(new Date(ms))
const plusDays = (iso, n) => { const d = asDate(iso); d.setDate(d.getDate() + n); return isoOf(d) }
/** The same day `n` months later, or the last day of that month. */
function plusMonths(iso, n) {
  const [y, m, d] = iso.split('-').map(Number)
  const last = new Date(y, m - 1 + n + 1, 0)
  return isoOf(new Date(last.getFullYear(), last.getMonth(), Math.min(d, last.getDate())))
}
const daysBetween = (a, b) => Math.round((asDate(b) - asDate(a)) / 864e5)
const NEAR = { '-1': 'when.yesterday', 0: 'when.today', 1: 'when.tomorrow' }
/** Today, tomorrow and yesterday by name, the year only for a day of another year that is far away. */
function dayText(iso, { near = true } = {}) {
  if (!iso) return t('none')
  const word = near && NEAR[daysBetween(S.today, iso)]
  if (word) return t(word)
  return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(iso.slice(0, 4) !== S.today.slice(0, 4) && Math.abs(daysBetween(S.today, iso)) > 180 && { year: 'numeric' }) }).format(asDate(iso))
}
const timeText = (ms) => new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(ms)
const clockText = (hhmm) => { const [a, b] = hhmm.split(':').map(Number); return timeText(new Date(2026, 0, 1, a, b)) }
const momentText = (ms) => (ms == null ? t('none') : `${dayText(isoDay(ms))} ${timeText(ms)}`)
const dueText = (act) => (act.due ? [dayText(act.due), act.due_time && clockText(act.due_time)].filter(Boolean).join(' ') : t('none'))
/** For `<input type=date>` and `<input type=time>`, and back. */
const dayTime = (ms) => { const d = new Date(ms); return [isoOf(d), `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`] }
const msOf = (day, time) => { const d = asDate(day); const [a, b] = (time || '00:00').split(':').map(Number); d.setHours(a, b); return d.getTime() }

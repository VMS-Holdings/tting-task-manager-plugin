// Days, times and money in the words of the person, the same on the screen and in the widgets. `S.today` is what they are told from.
const DAY = 86400000
const isDay = (s) => /^[1-9]\d{3}-\d\d-\d\d$/.test(s ?? '')
const isTime = (s) => /^\d\d:\d\d$/.test(s ?? '')
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const two = (n) => String(n).padStart(2, '0')
const dayOf = (d) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`
const plus = (day, n) => { const d = dateOf(day); d.setDate(d.getDate() + n); return dayOf(d) }
const daysTo = (from, to) => Math.round((Date.parse(to) - Date.parse(from)) / DAY)
/** 1 is Monday, 7 is Sunday. */
const weekdayOf = (day) => dateOf(day).getDay() || 7
const minutesOf = (time) => { const [h, m] = time.split(':').map(Number); return h * 60 + m }
/** The day and time `minutes` after the start of `day`. */
const momentOf = (day, minutes) => ({ day: plus(day, Math.floor(minutes / 1440)), time: `${two(Math.floor((((minutes % 1440) + 1440) % 1440) / 60))}:${two(((minutes % 60) + 60) % 60)}` })

const shapes = new Map()
function dates(how) {
  const key = lang + JSON.stringify(how)
  if (!shapes.has(key)) shapes.set(key, new Intl.DateTimeFormat(lang, how))
  return shapes.get(key)
}
/** The year is said only when it could be taken for another one. */
const withYear = (day) => day.slice(0, 4) !== S.today.slice(0, 4) && Math.abs(daysTo(S.today, day)) > 180 && { year: 'numeric' }
const dayText = (day) => dates({ month: 'long', day: 'numeric', weekday: 'short', ...withYear(day) }).format(dateOf(day))
const shortDay = (day, weekday = 'short') => dates({ month: 'short', day: 'numeric', ...(weekday && { weekday }) }).format(dateOf(day))
// `formatRange` writes both years when they differ, even the ones nobody could mistake.
function rangeText(from, to, how) {
  const f = dates({ ...how, ...(withYear(from) && withYear(to)) }), a = dateOf(from), b = dateOf(to)
  return a.getFullYear() === b.getFullYear() ? f.formatRange(a, b) : t('when.range', { from: f.format(a), to: f.format(b) })
}
const daysText = (from, to) => from === to ? dayText(from) : rangeText(from, to, { month: 'long', day: 'numeric', weekday: 'short' })
const weekdayName = (n, weekday = 'short') => dates({ weekday }).format(new Date(2024, 0, n))
const clock = (time) => dates({ hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(new Date(2024, 0, 1, ...time.split(':').map(Number)))
const clocks = (from, to) => t('when.range', { from: clock(from), to: clock(to) })
const minutesText = (n) => n < 60 ? t('when.minutes', { n }) : n % 60 ? t('when.hours_minutes', { h: Math.floor(n / 60), m: n % 60 }) : t('when.hours', { n: n / 60 })
function farText(n) { return n === 0 ? t('when.today') : n === 1 ? t('when.tomorrow') : n > 1 ? t('when.in_days', { n }) : t('when.ago', { n: -n }) }
const nearDay = (day) => { const n = daysTo(S.today, day); return n === 0 || n === 1 ? farText(n) : shortDay(day) }
function weekdaysText(days) {
  const list = [...days].sort((a, b) => a - b)
  if (lang === 'ko') return `${list.map((n) => weekdayName(n)).join(', ')}요일`
  if (lang === 'ja') return `${list.map((n) => weekdayName(n)).join('・')}曜日`
  return new Intl.ListFormat(lang, { type: 'conjunction' }).format(list.map((n) => weekdayName(n, 'long')))
}
/** `minor` is in the smallest unit of the currency. */
function money(minor, currency) {
  const places = ['KRW', 'JPY', 'VND', 'CLP'].includes(currency) ? 0 : 2
  const how = { minimumFractionDigits: places, maximumFractionDigits: places }
  const n = minor / 10 ** places
  if (lang === 'ko' && currency === 'KRW') return `${new Intl.NumberFormat(lang, how).format(n)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency, currencyDisplay: 'narrowSymbol', ...how }).format(n)
}

const itemTitle = (i) => i.amount == null ? i.title : `${i.title} ${money(i.amount, i.currency)}`
const mine = (i) => i.source === 'mine'
/** The time of an item in words, or the days when it has none. */
function itemTime(i) {
  if (i.start_time) return i.start === i.end ? clocks(i.start_time, i.end_time) : t('when.range', { from: `${shortDay(i.start, null)} ${clock(i.start_time)}`, to: `${shortDay(i.end, null)} ${clock(i.end_time)}` })
  if (i.at) return i.kind === 'start' ? clock(i.at) : t('when.until_time', { time: clock(i.at) })
  return i.start === i.end ? t('grid.all_day') : daysText(i.start, i.end)
}

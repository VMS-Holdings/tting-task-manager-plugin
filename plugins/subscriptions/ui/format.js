// How amounts, days and cycles are written, on the screen and in the widgets. `S` is what the server says.

const catName = (id) => t('cat.' + id)

const placesOf = (cur) => cur === 'KRW' || cur === 'JPY' ? 0 : 2
const digits = (minor, cur, how) => new Intl.NumberFormat(lang, { minimumFractionDigits: placesOf(cur), maximumFractionDigits: placesOf(cur), ...how }).format(minor / 10 ** placesOf(cur))
/** An amount in the smallest unit of its currency. `how`: `SHORT`, or nothing for all of its digits. */
const money = (minor, cur = S.currency, how) => lang === 'ko' && cur === 'KRW' ? `${digits(minor, cur, how)}원` : digits(minor, cur, { style: 'currency', currency: cur, ...how })
const SHORT = { notation: 'compact', currencyDisplay: 'narrowSymbol', minimumFractionDigits: 0, maximumFractionDigits: 1 }
/** For an input: the digits as they are written here, without the currency. */
const typed = (minor, cur) => minor == null ? '' : digits(minor, cur)
const currencyName = (cur) => { try { return new Intl.DisplayNames(lang, { type: 'currency' }).of(cur) } catch { return cur } }
const percent = (n) => new Intl.NumberFormat(lang, { style: 'percent' }).format(n / 100)

const dateOf = (day) => { const [y, m, d = 1] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const dateText = (day, how) => new Intl.DateTimeFormat(lang, how).format(dateOf(day))
/** The year is written only when the day could be taken for one of another year. */
function dayText(day, weekday) {
  const far = Math.abs(dateOf(day) - dateOf(S.today)) > 330 * 864e5
  return dateText(day, { month: 'long', day: 'numeric', ...(far && { year: 'numeric' }), ...(weekday && { weekday: 'short' }) })
}
const inDays = (n) => n === 0 ? t('when.today') : t('when.in_days', { n })
const cycleText = (every, unit) => t('cycle.' + unit, { n: Number(every) })

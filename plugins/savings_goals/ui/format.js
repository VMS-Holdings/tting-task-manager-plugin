// How amounts, days and states are written, on the screen and in the widgets. `S` is what the server says.
const digits = (minor, how) => new Intl.NumberFormat(lang, { minimumFractionDigits: S.places, maximumFractionDigits: S.places, ...how }).format(minor / 10 ** S.places)
const SHORT = { notation: 'compact', minimumFractionDigits: 0, maximumFractionDigits: 1 }
/** An amount in the smallest unit of the currency. */
const money = (minor, short = false) => {
  const how = short ? SHORT : {}
  return lang === 'ko' && S.currency === 'KRW' ? `${digits(minor, how)}원` : digits(minor, { style: 'currency', currency: S.currency, ...how })
}
const percent = (n) => new Intl.NumberFormat(lang, { style: 'percent' }).format(n / 100)

const dateOf = (day) => { const [y, m, d = 1] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const dateText = (day, how) => new Intl.DateTimeFormat(lang, how).format(dateOf(day))
const monthText = (month) => dateText(month, { year: 'numeric', month: 'long' })
const dayText = (day) => dateText(day, { year: 'numeric', month: 'long', day: 'numeric' })

const stateText = (g) => t('state.' + g.state, { amount: money(g.state === 'late' ? g.left : g.more) })

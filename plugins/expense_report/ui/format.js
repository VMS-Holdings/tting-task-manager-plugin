// Money and days as a person writes them, for the screens and the widgets. `S` is what was read: its `settings` and `today`.
const digitsOf = (currency) => S.settings.currencies.find((c) => c.code === currency)?.digits ?? 2
const baseCurrency = () => S.settings.base_currency
/** 1234567 -> "1,234,567", or "12,345.67" when the currency has cents. */
function money(n, currency = baseCurrency()) {
  if (n == null) return ''
  const d = digitsOf(currency)
  return new Intl.NumberFormat(lang, { minimumFractionDigits: d, maximumFractionDigits: d }).format(n / 10 ** d)
}
/** With the sign of its currency, for sums that stand alone. */
function moneyFull(n, currency = baseCurrency()) {
  const d = digitsOf(currency)
  return new Intl.NumberFormat(lang, { style: 'currency', currency, currencyDisplay: 'narrowSymbol', minimumFractionDigits: d, maximumFractionDigits: d }).format((n ?? 0) / 10 ** d)
}
const asDate = (d) => new Date(`${d}T12:00:00Z`)
const dayFormat = (options) => (d) => (d ? new Intl.DateTimeFormat(lang, { timeZone: 'UTC', ...options }).format(asDate(d)) : '')
const day = (d) => dayFormat({ year: 'numeric', month: '2-digit', day: '2-digit' })(d)
/** Without the year when it is this one. */
const shortDay = (d) => (d?.slice(0, 4) === S.today.slice(0, 4) ? dayFormat({ month: '2-digit', day: '2-digit' })(d) : day(d))
const moment = (ms) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }).format(ms)

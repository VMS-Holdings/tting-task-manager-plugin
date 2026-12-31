// How amounts, days and budgets are written, on the screen and in the widgets. `S` is what the server says.

// ---------- money and days ----------
/** `S.currency` in its smallest unit. `how`: `SIGNED`, `SHORT` or nothing. */
function money(minor, how) {
  const digits = { minimumFractionDigits: S.places, maximumFractionDigits: S.places, ...how }, n = minor / 10 ** S.places
  if (lang === 'ko' && S.currency === 'KRW') return `${new Intl.NumberFormat(lang, digits).format(n)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency: S.currency, currencyDisplay: 'narrowSymbol', ...digits }).format(n)
}
const SIGNED = { signDisplay: 'exceptZero' }
const SHORT = { notation: 'compact', minimumFractionDigits: 0, maximumFractionDigits: 1 }
/** For an input: the digits as they are written here, without the currency. */
const typed = (minor) => minor == null ? '' : new Intl.NumberFormat(lang, { minimumFractionDigits: S.places, maximumFractionDigits: S.places }).format(minor / 10 ** S.places)
const currencyName = (cur) => { try { return `${new Intl.DisplayNames(lang, { type: 'currency' }).of(cur)} (${cur})` } catch { return cur } }
const percent = (n) => new Intl.NumberFormat(lang, { style: 'percent' }).format(n / 100)

const dateOf = (day) => { const [y, m, d = 1] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const monthName = (month) => new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(dateOf(month))
const dayName = (day) => new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', weekday: 'short' }).format(dateOf(day))
function monthShift(month, by) { const d = dateOf(month); d.setMonth(d.getMonth() + by); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}` }

// ---------- what the numbers say ----------
const catName = (id) => t('cat.' + id)
const targetName = (id) => id === 'total' ? t('budget.total') : catName(id)
const leftText = (b, how) => t(b.over ? 'budget.over' : 'budget.left', { amount: money(Math.abs(b.left), how) })
const aDayText = (m, how) => t('budget.a_day', { amount: money(m.a_day, how) })
/** The spending next to that of the month before. */
function compareText(c, how) {
  if (!c) return t('compare.none')
  if (c.diff === 0) return t('compare.same')
  const more = c.diff > 0
  return t(`compare.${c.same_days ? 'days' : 'month'}_${more ? 'more' : 'less'}`, { amount: money(Math.abs(c.diff), how) }) + (c.percent == null ? '' : ` (${more ? '+' : '-'}${percent(c.percent)})`)
}

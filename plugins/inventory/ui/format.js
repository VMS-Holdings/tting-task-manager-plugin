// How numbers and days are written and read, on the screen and in the widgets.
/** A quantity or a price. `how`: `SHORT` or nothing. Quantities have up to 4 decimals. */
const amount = (n, how) => new Intl.NumberFormat(lang, { maximumFractionDigits: 4, ...how }).format(n)
const SHORT = { notation: 'compact', maximumFractionDigits: 1 }
// Languages that write 1.234,5 rather than 1,234.5.
const commaDecimal = () => /^(es|fr|pt)/.test(lang)
/** A quantity or a price as text for an input: no grouping, the decimal mark of the language. */
const plain = (n) => (n == null ? '' : commaDecimal() ? String(n).replace('.', ',') : String(n))
/** What a person typed as a number, or null. `digits` after the decimal mark at most. */
function parseNum(text, { digits = 4, max = 999999999, minus = false } = {}) {
  let s = String(text ?? '').replace(/[\s\u00a0\u202f]/g, '')
  const [group, mark] = commaDecimal() ? ['.', ','] : [',', '.']
  if (new RegExp(`^-?\\d{1,3}(\\${group}\\d{3})+(\\${mark}\\d+)?$`).test(s)) s = s.replaceAll(group, '')
  if (mark === ',') s = s.replace(',', '.')
  if (!/^-?\d+(\.\d+)?$/.test(s)) return null
  const n = Number(s)
  if ((s.split('.')[1] ?? '').length > digits || Math.abs(n) > max || (n < 0 && !minus)) return null
  return n
}
/** The key of what is wrong with a number that was refused: too large, or else `key`. */
const numFault = (text, key) => (parseNum(text, { digits: 99, max: Infinity }) > 999999999 ? 'bad.too_big' : key)
/** Adds quantities without the errors of floating point. */
const sum = (list) => list.reduce((a, n) => a + Math.round((n || 0) * 10000), 0) / 10000
const minus = (a, b) => sum([a, -(b || 0)])
/** +5, −3, 0 */
const signed = (n, how) => (n > 0 ? '+' : n < 0 ? '−' : '') + amount(Math.abs(n), how)
const DAY = 86400000
const two = (n) => String(n).padStart(2, '0')
const ymd = (at) => { const d = new Date(at); return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}` }
const hm = (at) => { const d = new Date(at); return `${two(d.getHours())}:${two(d.getMinutes())}` }
const stamp = (at) => `${ymd(at)} ${hm(at)}`
const dayStart = (at) => new Date(at).setHours(0, 0, 0, 0)
const addDays = (at, n) => { const d = new Date(at); d.setDate(d.getDate() + n); return d.getTime() }

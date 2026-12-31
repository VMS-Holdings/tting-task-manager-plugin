// How money, numbers and days are written, for the screen and for the widgets. `S` is what each of them has read.
const decimals = (cur) => (['KRW', 'JPY', 'VND', 'CLP'].includes(cur) ? 0 : 2)
/** Decimal text to the digits of a currency, without its sign. */
const num = (v, cur) => (v === '' || v == null ? '' : new Intl.NumberFormat(lang, { minimumFractionDigits: decimals(cur), maximumFractionDigits: decimals(cur) }).format(v))
/** A quantity or a rate: as many digits as were written. */
const plain = (v) => (v === '' || v == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: 3 }).format(v))
/** For places without room: 1.2M. */
const SHORT = { notation: 'compact', minimumFractionDigits: 0, maximumFractionDigits: 1 }
function money(v, cur, how = { minimumFractionDigits: decimals(cur), maximumFractionDigits: decimals(cur) }) {
  if (v === '' || v == null) return ''
  if (lang === 'ko' && cur === 'KRW') return `${new Intl.NumberFormat(lang, how).format(v)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency: cur, currencyDisplay: 'narrowSymbol', ...how }).format(v)
}
const asDate = (d) => new Date(`${d}T12:00:00`)
const day = (d) => (d ? new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'numeric', day: 'numeric' }).format(asDate(d)) : '')
const dayLong = (d) => (d ? new Intl.DateTimeFormat(lang, { dateStyle: 'long' }).format(asDate(d)) : '')
/** Without the year when it is this year. */
const dayShort = (d) => (!d ? '' : d.slice(0, 4) === (S?.today ?? '').slice(0, 4) ? new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric' }).format(asDate(d)) : day(d))
const when = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)
const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
function addDays(d, n) { const x = asDate(d); x.setDate(x.getDate() + n); return iso(x) }
/** What a person typed, as decimal text: "1,200,000" or "1.2,50" by the language; null when it is not a number. */
function parseNum(text) {
  const s = String(text ?? '').trim().replace(/[\s\u00a0\u202f₩$€¥원円元]|R\$/g, '')
  if (!s) return ''
  const dot = new Intl.NumberFormat(lang).format(1.5).replace(/\d/g, '')
  const clean = dot === ',' ? s.replace(/\.(?=\d{3}(\D|$))/g, '').replace(',', '.') : s.replace(/,/g, '')
  return /^-?(\d+(\.\d*)?|\.\d+)$/.test(clean) ? clean.replace(/\.$/, '') : null
}
const stateOf = (r) => (r.state === 'overdue' ? t('state.overdue', { n: r.days }) : r.state === 'sent' && r.kind !== 'quote' ? t('state.sent_invoice') : t(`state.${r.state}`))

/** A text whose variables came from the process: money and dates are written out in the person's language. */
function say_(key, vars = {}) {
  const out = {}
  for (const [k, v] of Object.entries(vars ?? {})) {
    out[k] = typeof v !== 'string' ? v : /^\d{4}-\d\d-\d\d$/.test(v) ? day(v) : vars.currency && /^(n|amount|total|balance|rest|room)$/.test(k) && /^-?[\d.]+$/.test(v) ? money(v, vars.currency) : v
  }
  return t(key, out)
}

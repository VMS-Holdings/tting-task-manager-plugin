// How amounts, days and items are written, on the screen and in the widgets. `S` is what the server says.

// ---------- money and days ----------
/** Minor units of a currency. The base currency has its short sign, others the one that tells them apart. */
function money(minor, { cur = S.base, sign = false, compact = null } = {}) {
  const places = S.places[cur] ?? 2, n = minor / 10 ** places
  const how = { signDisplay: sign ? 'exceptZero' : 'auto', ...(compact != null ? { notation: 'compact', maximumFractionDigits: compact } : { minimumFractionDigits: places, maximumFractionDigits: places }) }
  if (lang === 'ko' && cur === 'KRW') return `${new Intl.NumberFormat(lang, how).format(n)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency: cur, currencyDisplay: cur === S.base ? 'narrowSymbol' : 'symbol', ...how }).format(n)
}
/** An average can have six decimals: two are enough to read, unless it is below one. */
function brief(text) {
  const point = new Intl.NumberFormat(lang).formatToParts(1.5).find((p) => p.type === 'decimal').value
  const at = text.lastIndexOf(point), digits = (s) => s.replace(/\D/g, '')
  if (at < 0 || text.length - at <= 3 || !Number(digits(text.slice(0, at)))) return text
  return new Intl.NumberFormat(lang, { maximumFractionDigits: 2 }).format(Number(`${digits(text.slice(0, at))}.${digits(text.slice(at))}`))
}
/** A price the server wrote for this language, with the sign of a foreign currency. */
function priced(box, cur) {
  const text = box && brief(box)
  if (!text || cur === S.base) return text
  let put = false
  return new Intl.NumberFormat(lang, { style: 'currency', currency: cur, currencyDisplay: 'symbol' }).formatToParts(1)
    .map((p) => p.type === 'currency' || p.type === 'literal' ? p.value : put ? '' : (put = true, text)).join('')
}
const HIDDEN = '•••'
/** What the person may want to keep from the eyes of others: amounts, quantities and prices, never percentages. */
const veil = (text, sign = '') => S.hide ? sign + HIDDEN : text
const shown = (minor, how) => veil(money(minor, how), how?.sign && minor ? minor > 0 ? '+' : '-' : '')
const percent = (n, digits = 1, sign = false) => new Intl.NumberFormat(lang, { style: 'percent', minimumFractionDigits: digits, maximumFractionDigits: digits, signDisplay: sign ? 'exceptZero' : 'auto' }).format(n / 100)
const upDown = (n) => n > 0 ? 'up' : n < 0 ? 'down' : ''
/** What a rate is written in. */
const baseUnit = () => lang === 'ko' && S.base === 'KRW' ? '원' : S.base
const currencyName = (cur) => { try { return `${new Intl.DisplayNames(lang, { type: 'currency' }).of(cur)} (${cur})` } catch { return cur } }

const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
/** The year only when it is not this one. */
const dayText = (day) => new Intl.DateTimeFormat(lang, { ...(day.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }), month: 'short', day: 'numeric' }).format(dateOf(day))
/** What the net worth changed by since the record the server compares with, about a month back. */
const sinceText = ({ delta }, how) => delta && (delta.amount ? t('sum.since', { amount: shown(delta.amount, { sign: true, ...how }), date: dayText(delta.from) }) : t('sum.no_change', { date: dayText(delta.from) }))
/** When it ends, counted from today. */
const endText = (i) => i.days_left < 0 ? t('list.passed') : t(i.kind === 'loan' ? 'list.days_left_loan' : 'list.days_left', { n: i.days_left })
/** 30 days ahead is soon. */
const SOON = 30

// ---------- kinds ----------
const KINDS = ['cash', 'invest', 'other', 'loan']
const MODES = ['units', 'total']
const kindOpts = () => KINDS.map((k) => [k, t('kind.' + k)])
const modeOpts = () => MODES.map((m) => [m, t('mode.' + m)])
const valueBoxes = (kind, mode) => kind === 'invest' ? mode === 'total' ? ['cost', 'value'] : ['qty', 'avg', 'price'] : ['amount']
const boxName = (box, kind) => t('field.' + (kind === 'loan' && box === 'amount' ? 'left' : kind === 'loan' && box === 'end_date' ? 'end_loan' : box))
const placed = (x) => [x.name, x.place].filter(Boolean).join(' · ')

// Numbers, dates and lengths of time: how a person reads them, and what a person may type for them.
const pad = (n) => String(n).padStart(2, '0')
const MADE = new Map()
function intl(kind, options) {
  const key = lang + kind + JSON.stringify(options)
  if (!MADE.has(key)) MADE.set(key, new Intl[kind](lang, options))
  return MADE.get(key)
}

// ---------- dates and times ----------
// "2026-11-05 13:00" is the clock on the quay. It is read as UTC and written as UTC, so no time zone of this computer gets in.
const ms = (s) => Date.UTC(+s.slice(0, 4), +s.slice(5, 7) - 1, +s.slice(8, 10), +(s.slice(11, 13) || 0), +(s.slice(14, 16) || 0))
const stamp = (n) => new Date(n).toISOString().slice(0, 16).replace('T', ' ')
const DAY = 86_400_000
const dayText = (s, options) => intl('DateTimeFormat', { timeZone: 'UTC', ...options }).format(ms(s))
const dateText = (s) => dayText(s, { year: 'numeric', month: 'short', day: 'numeric' })
const shortDate = (s) => dayText(s, { month: 'short', day: 'numeric' })
/** The end of a day is 24:00 of that day, not 00:00 of the next one. */
const endOf = (s) => (s.slice(11) === '00:00' ? { d: stamp(ms(s) - DAY).slice(0, 10), t: '24:00' } : { d: s.slice(0, 10), t: s.slice(11) })
const atText = (s) => `${dateText(s)} ${s.slice(11)}`
const shortAt = (s, end) => { const { d, t: clock } = end ? endOf(s) : { d: s.slice(0, 10), t: s.slice(11) }; return `${shortDate(d)} ${clock}` }
const weekday = (n) => intl('DateTimeFormat', { timeZone: 'UTC', weekday: 'short' }).format(Date.UTC(2024, 0, 1 + n))
const today = () => { const d = new Date(); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}` }

/** `0930`, `930`, `9:30`, `9`, `2400` → "09:30". Null when it is no time of a day. */
function readClock(text) {
  const s = text.normalize('NFKC').trim()
  const m = /^(\d{1,2})\s*[:.h시]\s*(\d{1,2})?\s*분?$/i.exec(s) ?? /^(\d{1,2})(\d{2})$/.exec(s) ?? /^(\d{1,2})$/.exec(s)
  if (!m) return null
  const [hour, minute] = [+m[1], +(m[2] ?? 0)]
  return minute < 60 && (hour < 24 || (hour === 24 && !minute)) ? `${pad(hour)}:${pad(minute)}` : null
}
/** Whether this language writes the day before the month. */
const dayFirst = () => { const parts = intl('DateTimeFormat', { month: 'numeric', day: 'numeric' }).formatToParts(0).map((p) => p.type); return parts.indexOf('day') < parts.indexOf('month') }
/** `2026-11-05`, `20261105`, `11-5`, `1105` → "2026-11-05". Without a year it is the one that comes nearest to `near`. */
function readDate(text, near = today()) {
  const s = text.normalize('NFKC').trim()
  let p = /^\d{8}$/.test(s) ? [s.slice(0, 4), s.slice(4, 6), s.slice(6)] : /^\d{4}$/.test(s) ? [s.slice(0, 2), s.slice(2)] : /^[\d\s./\-년월일]+$/.test(s) ? s.split(/\D+/).filter(Boolean) : []
  const real = (y, m, d) => { const v = new Date(Date.UTC(y, m - 1, d)); return v.getUTCFullYear() === +y && v.getUTCMonth() === m - 1 && v.getUTCDate() === +d ? v.toISOString().slice(0, 10) : null }
  if (p.length === 3) {
    if (p[2].length === 4) p = dayFirst() ? [p[2], p[1], p[0]] : [p[2], p[0], p[1]]
    return p[0].length === 4 ? real(...p) : null
  }
  if (p.length !== 2) return null
  if (dayFirst() && !/^\d{4}$/.test(s)) p.reverse()
  const y = +near.slice(0, 4), from = ms(near)
  return [y - 1, y, y + 1].map((x) => real(x, ...p)).filter(Boolean).sort((a, b) => Math.abs(ms(a) - from) - Math.abs(ms(b) - from))[0] ?? null
}
const joinAt = (d, clock) => (clock === '24:00' ? stamp(ms(d) + DAY) : `${d} ${clock}`)
/** Both in one field: `2026-11-05 13:00`, `11-05 1300`. */
function readAt(text, near) {
  const m = /^(.+?)[\sT]+([\d:.]+)$/.exec(text.trim())
  const d = m && readDate(m[1], near), clock = m && readClock(m[2])
  return d && clock ? joinAt(d, clock) : null
}

// ---------- numbers ----------
const decimals = (min, max = min) => intl('NumberFormat', { minimumFractionDigits: min, maximumFractionDigits: max })
const minus = (s) => s.replace('-', '−')
/** A decimal text such as "14000.5", with at least `min` places. */
const numText = (s, min = 0) => (s == null || s === '' ? '' : decimals(min, Math.max(min, Math.min(8, String(s).split('.')[1]?.length ?? 0))).format(Number(s)))
/** Whole smallest units: 4305000 with 2 digits is 43,050.00. */
const money = (units, digits) => minus(decimals(digits).format(units / 10 ** digits))
const dayCount = (n, places = 6) => decimals(0, places).format(Number(n))
/** What a person typed → { value: "48000" }, { value: null } when it is empty, or { error }. */
function readNum(text) {
  let s = text.normalize('NFKC').replace(/[\s'’]/g, '')
  if (!s) return { value: null }
  const point = intl('NumberFormat', {}).formatToParts(1.5).find((p) => p.type === 'decimal').value
  const group = point === ',' ? '.' : ','
  // One separator that has no three digits behind it can only be the decimal one, in any language.
  const lone = s.split(group).length === 2 && !s.includes(point) && !/[.,]\d{3}$/.test(s)
  s = lone ? s.replace(group, '.') : s.replaceAll(group, '').replace(point, '.')
  if (!/^-?(\d+\.?\d*|\.\d+)$/.test(s)) return { error: 'error.number' }
  const [whole, part = ''] = s.replace('-', '').split('.')
  const rest = part.replace(/0+$/, '')
  return { value: `${s.startsWith('-') ? '-' : ''}${whole.replace(/^0+(?=\d)/, '') || '0'}${rest ? `.${rest}` : ''}` }
}

// ---------- lengths of time, in hundredths of a minute ----------
function split(cm) { const m = Math.round(Math.abs(cm) / 100); return { d: Math.floor(m / 1440), h: Math.floor(m / 60) % 24, m: m % 60 } }
function span(cm, show = S.view?.calc.show) {
  if (cm == null) return '—'
  const sign = cm < 0 ? '−' : ''
  if (show === 'days') return sign + t('est.days', { n: decimals(6).format(Math.abs(cm) / 144_000) })
  const { d, h: hours, m } = split(cm)
  return sign + t('span.dhm', { d, clock: `${pad(hours)}:${pad(m)}` })
}
const clockSpan = (cm) => { const { d, h: hours, m } = split(cm); return d ? span(cm, 'dhm') : `${pad(hours)}:${pad(m)}` }

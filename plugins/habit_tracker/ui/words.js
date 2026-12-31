// Numbers, days, habits and records in words and shapes.
const EMOJI = ['💧', '📖', '🚶', '🏃', '🧘', '💪', '🌱', '🍎', '🥗', '💊', '😴', '⏰', '✍️', '🎧', '🎨', '🧹', '💰', '🗣️', '🙏', '⭐']
const UNITS = ['times', 'cups', 'ml', 'min', 'hours', 'km', 'pages', 'custom']
const SLOTS = ['morning', 'afternoon', 'evening', 'any']
/** Days back that can be written. */
const BACK = 90

const percent = (n) => n == null ? '-' : new Intl.NumberFormat(lang, { style: 'percent' }).format(n / 100)
/** A number as it stands in a box. */
const plain = (n) => n == null ? '' : new Intl.NumberFormat(lang, { useGrouping: false, maximumFractionDigits: 2 }).format(n)
/** What is written in a box: null when it is empty, NaN when it is not a number. */
function number(text) {
  let s = text.normalize('NFKC').replace(/\s/g, '')
  if (!s) return null
  const [point, group] = new Intl.NumberFormat(lang).format(1.5).includes(',') ? [',', '.'] : ['.', ',']
  if (new RegExp(`^\\d{1,3}(\\${group}\\d{3})+(\\${point}\\d+)?$`).test(s)) s = s.replaceAll(group, '')
  s = s.replace(',', '.')
  return /^(\d+\.?\d*|\.\d+)$/.test(s) ? Number(s) : NaN
}
const numBox = (text, oninput, extra = {}) => h('input', { type: 'text', inputmode: 'decimal', autocomplete: 'off', maxlength: 12, value: text, oninput: (e) => oninput(e.target.value), ...extra, class: 'num ' + (extra.class ?? '') })

// Days are names, not moments: UTC keeps them from moving with the time zone.
const utc = (day) => new Date(day + 'T00:00:00Z')
const dayText = (day, options) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', ...options }).format(utc(day))
function shiftDay(day, n) { const d = utc(day); d.setUTCDate(d.getUTCDate() + n); return d.toISOString().slice(0, 10) }
const year = (day) => day.slice(0, 4) === S.today.slice(0, 4) ? {} : { year: 'numeric' }
const shortDay = (day) => dayText(day, { month: 'short', day: 'numeric' })
const longDay = (day) => dayText(day, { ...year(day), month: 'long', day: 'numeric' })
const fullDay = (day) => dayText(day, { ...year(day), month: 'long', day: 'numeric', weekday: 'long' })
/** The year is only needed when neither end is in this one. */
function rangeText(key, from, to) {
  const far = [from, to].every((day) => year(day).year), text = (day) => far ? longDay(day) : dayText(day, { month: 'long', day: 'numeric' })
  return t(key, { from: text(from), to: text(to) })
}
/** 0 is Monday. */
const weekday = (n, width = 'short') => dayText(shiftDay('2024-01-01', n), { weekday: width })
const weekOrder = () => S.week_start === 'sunday' ? [6, 0, 1, 2, 3, 4, 5] : [0, 1, 2, 3, 4, 5, 6]
const clock = (time) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', timeStyle: 'short' }).format(new Date(`2024-01-01T${time}:00Z`))
const list = (items) => items.join(['ja', 'zh-Hans'].includes(lang) ? '、' : ', ')

const qty = (n, habit) => t('unit.' + habit.unit, { n, unit: habit.unit_name })
const unitText = (habit) => habit.unit === 'custom' ? habit.unit_name : t('unit_name.' + habit.unit)
const face = (habit) => h('span', { class: 'face', 'aria-hidden': 'true' }, habit.emoji || '·')
function freqText({ type, days, n }) {
  if (type === 'weekly') return t('freq.weekly', { n })
  if (type === 'interval') return t('freq.interval', { n })
  return days.length === 7 ? t('freq.daily') : t('freq.days', { days: list(weekOrder().filter((d) => days.includes(d)).map((d) => weekday(d))) })
}
const planText = (set) => set.kind === 'amount' ? t('freq.amount', { freq: freqText(set.freq), goal: qty(set.goal, set) })
  : set.freq.type === 'weekly' ? freqText(set.freq) : t('freq.once', { freq: freqText(set.freq) })
const remindText = (times) => t('freq.remind', { times: list(times.map(clock)) })

/** Korean picks the ending by the sound before it: 6잔으로, 3회로. */
const endings = (text) => text.replace(/(.)\(으\)로/gu, (_, c) => {
  const code = c.charCodeAt(0) - 0xac00
  const closed = code >= 0 && code < 11172 ? code % 28 && code % 28 !== 8 : '036'.includes(c)
  return c + (closed ? '으로' : '로')
})

/** `2일째` while it goes on, `2일` as a length, `연속 2일` in a sentence. */
const going = ({ now, per }) => t('streak.' + per, { n: now })
const lasted = (n, per) => t(`streak.${per}s`, { n })
const inARow = ({ now, per }) => t('streak.now_' + per, { n: now })
const progress = (record, habit) => t('unit.progress', { amount: comma(record.amount), goal: qty(record.goal || habit.goal, habit) })
/** `amount` is `0` for today, which is still going on, and an empty day before that. */
function recordText(record, habit) {
  if (habit.kind === 'check' || record.mark) return t('status.' + record.state)
  return record.amount > 0 || record.date === S.today ? qty(record.amount, habit) : t('status.empty')
}
const share = (week) => week.t ? [t('week.share', { done: week.d, total: week.t }), week.days > week.t && ' ' + t('week.over', { n: week.days })] : [t('week.rested')]

// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  minus: '<path d="M5 12h14"/>',
  more: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
/** What is done, missed and still to come of a week. */
const weekBar = ({ d, l, left }) => h('div', { class: 'parts', 'aria-hidden': 'true' }, [['met', d], ['lost', l], ['left', left]].map(([name, n]) => n > 0 && h('i', { class: name, 'data-k': name, style: `flex-grow: ${n}` })))
const countsText = ({ d, l, left }) => t('sum.counts', { done: d, lost: l, left })

const SHAPES = { done: 'check', missed: 'x', skipped: 'minus' }
/** The state of a day as a shape: full, filled from below, ×, a line, an empty box, a dot. */
function mark(cell, { cls = '' } = {}) {
  const { state, amount, goal, planned = true, future = false } = cell
  const kind = state === 'empty' && !planned ? 'off' : state
  const part = state === 'partial' ? `--part: ${Math.round(Math.min(85, Math.max(18, amount / goal * 100)))}%` : null
  return h('i', { class: `mark ${kind}${future ? ' future' : ''} ${cls}`, style: part, 'aria-hidden': 'true' }, SHAPES[kind] && svg(SHAPES[kind], 16))
}
const stateText = (cell) => cell.future ? t('status.future') : t('status.' + (cell.state === 'empty' && cell.planned === false ? 'off' : cell.state))
/** One day of the week table or of the month. */
function dayCell(habit, cell, text = null) {
  const label = [habit.name, fullDay(cell.date), stateText(cell), habit.kind === 'amount' && cell.amount > 0 && progress(cell, habit), cell.note].filter(Boolean).join(', ')
  return h('button', { class: 'cell' + (cell.date === S.today ? ' today' : ''), type: 'button', 'data-cell': `${habit.id}:${cell.date}`, 'aria-label': label, title: cell.note || null, disabled: !cell.editable, onclick: () => openDay(habit, cell) },
    text && h('span', { class: 'date num' }, text), mark(cell))
}

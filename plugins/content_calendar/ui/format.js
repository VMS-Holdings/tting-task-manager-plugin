// What the screen and the widgets write the same way: icons, days and times. `S` is what is saved: the answer of `state`, in a widget of `glance`.
let S = null

function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const channelOf = (id) => S.channels.find((c) => c.id === id)
const serviceName = (id) => t(`service.${id}`)
function serviceIcon(id, size = 24, { off = false, label } = {}) {
  const name = label ?? serviceName(id)
  const el = h('span', { class: `ch${off ? ' off' : ''}`, title: name, role: 'img', 'aria-label': name, style: `--c:var(--c-${id});--s:${size}px` })
  el.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${CHANNEL_ICONS[id]}</svg>`
  return el
}
const goalLine = (c) => t('side.goal_desc', { done: c.week.posted, left: c.week.scheduled })
const goalBar = (c) => h('i', { class: `goal${c.week.posted >= c.goal ? ' done' : ''}` }, h('i', { style: `width:${Math.min(100, c.week.posted / c.goal * 100)}%` }))

// ---------- dates. The server sends every moment as `date` (YYYY-MM-DD) and `time` (HH:mm) in the time zone of the screen. ----------
const noon = (date) => new Date(`${date}T12:00:00Z`)
const say_ = (date, opt) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', ...opt }).format(noon(date))
const addDays = (date, n) => { const d = noon(date); d.setUTCDate(d.getUTCDate() + n); return d.toISOString().slice(0, 10) }
/** 0 is Sunday. */
const weekday = (date) => noon(date).getUTCDay()
const weekStart = (date) => addDays(date, -((weekday(date) - S.week_start + 7) % 7))
const addMonths = (date, n) => { const d = noon(`${date.slice(0, 7)}-01`); d.setUTCMonth(d.getUTCMonth() + n); return d.toISOString().slice(0, 10) }
const dayText = (date) => say_(date, { month: 'long', day: 'numeric', ...(date.slice(0, 4) !== S.today.slice(0, 4) && Math.abs(noon(date) - noon(S.today)) > 180 * 864e5 && { year: 'numeric' }) })
const dayLong = (date) => say_(date, { month: 'long', day: 'numeric', weekday: 'long' })
const monthText = (date) => say_(date, { year: 'numeric', month: 'long' })
const dayName = (date, style = 'short') => say_(date, { weekday: style })
const timeText = (time) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', hour: 'numeric', minute: '2-digit' }).format(new Date(`2026-01-01T${time}:00Z`))
/** For the small cards of the calendar. */
const timeShort = (time) => lang === 'en' ? timeText(time).replace(/\s?AM$/i, 'a').replace(/\s?PM$/i, 'p') : `${+time.slice(0, 2)}${time.slice(2)}`
const whenText = (date, time) => t('when.at', { date: dayText(date), time: timeText(time) })
const whenLong = (date, time) => t('when.at', { date: dayLong(date), time: timeText(time) })
const relDay = (date) => date === S.today ? t('when.today') : date === addDays(S.today, 1) ? t('when.tomorrow') : date === addDays(S.today, -1) ? t('when.yesterday') : null
/** HH:mm now, in the time zone of the screen. */
const clock = () => new Intl.DateTimeFormat('en-GB', { timeZone: S.tz, hour: '2-digit', minute: '2-digit' }).format(new Date())
const isPast = (date, time) => date < S.today || (date === S.today && time <= clock())

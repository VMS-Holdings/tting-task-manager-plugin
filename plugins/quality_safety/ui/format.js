// Days, times and states in words: the same on the plugin's own screen and on its widgets. `S.today` is the day of the server.
const has = (key) => typeof raw(key) === 'string'
const asDate = (v) => typeof v === 'number' ? new Date(v) : new Date(v.length === 10 ? `${v}T00:00` : v)
const pad = (n) => String(n).padStart(2, '0')
/** `YYYY-MM-DD` of this computer. */
const dayOf = (v) => { const d = asDate(v); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}` }
/** What a `datetime-local` field holds. */
const typedOf = (ms) => { const d = asDate(ms); return `${dayOf(ms)}T${pad(d.getHours())}:${pad(d.getMinutes())}` }
const sameYear = (d) => d.getFullYear() === asDate(S.today).getFullYear()
const day = (v) => { if (!v) return t('common.date_none'); const d = asDate(v); return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(sameYear(d) ? {} : { year: 'numeric' }) }).format(d) }
const clock = (v) => new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(asDate(v))
const when = (v) => v ? `${day(v)} ${clock(v)}` : ''
const daysUntil = (v) => Math.round((asDate(dayOf(v)) - asDate(S.today)) / 864e5)
/** `3시간 20분` */
function span(ms) {
  const all = Math.max(0, Math.ceil(ms / 60000)); const hours = Math.floor(all / 60); const m = all % 60
  return !hours ? t('common.minutes', { m }) : m ? t('common.hours_minutes', { h: hours, m }) : t('common.hours', { h: hours })
}
const wsWhen = (ms) => dayOf(ms) === S.today ? `${t('common.today')} ${clock(ms)}` : when(ms)
/** The state of a step in words: the server gives times and lengths as numbers. */
const wsStage = (note, vars = {}, more = {}) => note ? t(note, Object.fromEntries(Object.entries({ ...more, ...vars }).map(([k, v]) => [k, typeof v === 'number' ? k === 'at' || k.endsWith('_at') ? wsWhen(v) : k === 'ms' || k.endsWith('_ms') ? span(v) : v : typeof v === 'string' && has(v) ? t(v) : v]))) : ''

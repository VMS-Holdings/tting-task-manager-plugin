// Days as every page and every widget writes them. `S` holds what was read last, with the `today` of the server.
const day = (s) => { const [y, m, d] = s.split('-').map(Number); return new Date(y, m - 1, d) }
const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
const plusDays = (s, n) => { const d = day(s); d.setDate(d.getDate() + n); return iso(d) }
const longDay = (s) => new Intl.DateTimeFormat(lang, { dateStyle: 'long' }).format(day(s))
const dtext = (n) => (n == null ? t('common.no_end') : n === 0 ? 'D-day' : n > 0 ? 'D-' + n : 'D+' + -n)
/** 12월 31일, with the year when it is another one. */
const shortDay = (s) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(s.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }) }).format(day(s))

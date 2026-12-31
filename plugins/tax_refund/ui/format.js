// How amounts, names and days are written, on the screen and in the widgets. `S` is what the server says.
const HIDDEN = '•••'
const won = (n) => (n < 0 ? '-' : '') + t('won', { n: comma(Math.abs(n)) })
/** Money outside the boxes and panels: the person may want to keep it from the eyes of others. */
const shown = (n) => S?.hide ? HIDDEN : won(n)
/** For a small place: 40.8만원, ₩408.3K. */
const brief = (n) => S?.hide ? HIDDEN : t('won', { n: new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 1 }).format(n) })
/** Amounts inside a text the person wrote. */
const AMOUNTS = /\d{1,3}(?:[,.\u00a0\u202f]\d{3})+|\d{5,}|\d+(?:\.\d+)?(?=\s*(?:억|만|천|원|万|億|千|mil\b))/g
const veil = (text) => S?.hide ? text.replace(AMOUNTS, HIDDEN) : text
/** What goes in a sentence: `{won}` and `{t}` become texts. `open`: also while the amounts are hidden. */
const fill = (vars, open) => Object.fromEntries(Object.entries(vars ?? {}).map(([k, v]) => [k,
  v?.won != null ? (open ? won : shown)(v.won) : v?.t ? t(v.t, fill(v.vars, open)) : k === 'year' ? String(v) : v]))
/** A name the person wrote, or `{t}` for one of the texts. */
const nameText = (name) => name?.t ? t(name.t, fill(name.vars)) : veil(name ?? '')
const noteText = (note, open = false) => t(note.key, fill(note.vars, open))

const monthFormat = () => new Intl.DateTimeFormat(lang, { month: 'short' })
const monthDay = (n) => new Date(2026, n - 1, 1)
const monthText = (n) => monthFormat().format(monthDay(n))
const monthsText = (from, to) => from === to ? monthText(from) : monthFormat().formatRange(monthDay(from), monthDay(to))
const dateText = (day) => { const [y, m, d] = day.split('-').map(Number); return new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'short', day: 'numeric' }).format(new Date(y, m - 1, d)) }
/** The year only when it is not this one. */
const dayText = (day) => { const [y, m, d] = day.split('-').map(Number); return new Intl.DateTimeFormat(lang, { ...(day.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }), month: 'short', day: 'numeric' }).format(new Date(y, m - 1, d)) }

/** The bar is what was paid or what is due, whichever is more; its end is what comes back or is left to pay. */
const share = (r) => h('div', { class: 'share ' + r.kind, 'aria-hidden': 'true' }, h('i', { style: `flex-grow:${Math.min(r.paid, r.tax)}` }), h('b', { style: `flex-grow:${r.amount}` }))

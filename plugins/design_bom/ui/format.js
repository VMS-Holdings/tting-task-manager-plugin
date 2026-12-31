// How days, versions and warnings are written, for the screen and for the widgets. `S` is the state each of them keeps.
const day = (d, long = false) => {
  if (!d) return '-'
  const [y, m, n] = d.split('-').map(Number)
  const far = long || y !== Number(S.today.slice(0, 4)) && Math.abs(new Date(y, m - 1, n) - new Date(S.today)) > 1000 * 60 * 60 * 24 * 180
  return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(far && { year: 'numeric' }) }).format(new Date(y, m - 1, n))
}
const dayOf = (at) => { const d = new Date(at); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }
const lotName = (n) => n == null ? '-' : `LOT-${String(n).padStart(5, '0')}`
const revText = (r) => r || '-'

/** Why a lot of the first screen needs a look. */
const warnText = (w) => w.why === 'old' ? t('home.warn_old') : w.level === 'red' ? t('home.warn_red', { rev: w.rev }) : t('home.warn_due', { rev: w.rev })
/** Where a supplier stands with an item. */
const pairWords = (p) => p.state === 'old' ? t(p.obsolete ? 'home.pair_obsolete' : 'home.pair_old', { rev: revText(p.sent_rev) }) : p.state === 'late' ? t('home.pair_late', { n: p.days_late }) : t(`pair.${p.state}`)

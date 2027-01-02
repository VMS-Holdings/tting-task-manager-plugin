// The card on the desktop of tting-os: what customers owe and how much of it is late, as sums of the whole business. Anyone who
// passes by sees it, so no customer is named. In its smallest size, only what they owe.
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'sales_ledger' } })
/** 530만원, $5.3K: for where the whole amount has no room. */
function rough(minor) {
  const n = minor / 10 ** S.places, how = { notation: 'compact', maximumFractionDigits: 1 }
  if (lang === 'ko' && S.currency === 'KRW') return `${new Intl.NumberFormat(lang, how).format(n)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency: S.currency, currencyDisplay: 'narrowSymbol', ...how }).format(n)
}
const short = (minor, most) => { const whole = money(minor); return whole.length > most ? rough(minor) : whole }

function draw() {
  if (!S) return
  const button = (cls, title, ...inside) => put('widget', h('button', { class: cls, type: 'button', id: 'open', title, onclick: open }, inside))
  if (S.empty) return button('empty', null, t('widget.empty'))
  const { receivable, overdue, overdue_customers: late } = S.owing
  const owed = S.sample ? t('widget.sample', { name: t('top.receivable') }) : t('top.receivable')
  if (compact) {
    const sum = short(receivable, 8)
    return button('one', `${owed} ${money(receivable)}`, h('b', { class: sum.length > 9 && 'long' }, sum), h('span', {}, owed))
  }
  const row = (name, value, cls) => h('span', { class: 'row' }, h('span', {}, name), h('b', { class: cls }, value))
  button('all', [`${owed} ${money(receivable)}`, `${t('top.overdue')} ${money(overdue)}`].join('\n'),
    row(owed, short(receivable, 12)),
    row(t('top.overdue'), overdue > 0 ? short(overdue, 12) : t('top.none_overdue'), overdue > 0 ? 'late' : 'none'),
    late > 0 && row(t('widget.late'), comma(late)))
}
async function look() {
  const next = await call('glance')
  return () => { S = next; draw() }
}
/** `init` comes again when the language changes: what was shown stays when that reading fails. */
const fail = (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'empty' }, errorText(e))) }
const sized = (m) => { compact = m.route?.compact === true; draw() }

start({
  init(m) { sized(m); look().then((show) => show(), fail) },
  reload: look,
  route: sized,
})
// What the person changes in the plugin's own window is told to nobody else, and money gets late with the days.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card says so until one works.
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await refresh()
  } catch (e) { console.error(e) }
}, 5000)

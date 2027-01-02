// The two cards on the desktop of tting-os: the next deadlines, and the hire of this month. In the smallest size, one number or day.
// The app draws the title and the card. As many lines as fit, never a scrollbar.
let S = null
let compact = false
let what = 'next'
let rev = null
const LINE = 28
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'charter_parties', ...(at && { at }) } })
const only = (text, cls = '') => h('button', { type: 'button', class: `only ${cls}`, onclick: () => open() }, h('span', {}, text))
const big = (top, under, at, cls = '') => h('button', { type: 'button', class: 'big', title: under, onclick: () => open(at) }, h('b', { class: cls }, top), h('span', {}, under))

function drawNext() {
  const soon = S.rows.filter((d) => d.left <= 7)
  if (compact) return S.count || S.rows.length ? big(comma(S.upto), t('widget.upto'), '', S.upto > 0 ? 'due' : '') : only(t('widget.start'))
  if (!soon.length) return only(t(S.count ? 'widget.empty' : 'widget.start'))
  return soon.slice(0, Math.max(1, Math.floor(innerHeight / LINE))).map((d) => {
    const text = [dueName(d), named(d.vessel)].filter(Boolean).join(' · ')
    return h('button', { type: 'button', class: `row ${d.left < 0 ? 'late' : d.left === 0 ? 'due' : ''}`, 'data-id': d.key, title: `${leftText(d.left)} ${text}`, onclick: () => open(d.place) }, h('b', {}, leftText(d.left)), h('span', {}, text))
  })
}
/** Paid and left of one currency on one side, as a bar with what is left. The bar needs only the share, not a sum. */
function sumLine(currency, side, { paid, left }) {
  const [a, b] = [Math.abs(Number(paid)), Math.abs(Number(left))]
  if (!a && !b) return null
  const text = b ? `${currency} ${num(left)}` : t('widget.settled')
  const part = (a / (a + b)) * 100
  return h('button', { type: 'button', class: 'sum', title: `${t(`widget.${side}`)}: ${t('turn.paid')} ${num(paid)}, ${t('widget.left')} ${num(left)} ${currency}`, onclick: () => open('schedule/hire') },
    h('span', {}, t(`widget.${side}`)), h('b', {}, text), h('i', {}, h('i', { style: `width:${part}%` })))
}
function drawHire() {
  if (compact) return S.next ? big(dayText(S.next.date), S.next.amount == null ? t('turn.rate_open') : `${S.next.currency} ${num(S.next.amount)}`, S.next.place, S.next.left < 0 ? 'late' : '') : only(t(S.count ? 'widget.no_hire' : 'widget.start'))
  const lines = S.sums.flatMap((s) => [sumLine(s.currency, 'pay', s.in), sumLine(s.currency, 'get', s.out), s.open > 0 && h('button', { type: 'button', class: 'row', onclick: () => open('schedule/hire') }, h('span', {}, `${s.currency} · ${t('widget.open', { n: s.open })}`))]).filter(Boolean)
  return lines.length ? lines.slice(0, Math.max(1, Math.floor(innerHeight / 40))) : only(t(S.count ? 'widget.no_hire' : 'widget.start'))
}
function draw() {
  if (!S) return
  put('widget', what === 'hire' ? drawHire() : drawNext())
}
const read = async () => {
  const [now, s] = await Promise.all([call('rev'), call('widget', { what })])
  return () => { rev = now.rev; S = { rows: [], sums: [], ...s }; draw() }
}
const look = (m) => {
  if (!m.route) return
  compact = m.route.compact === true
  if (m.route.widget) what = m.route.widget
  draw()
}
const load = () => read().then((show) => show(), (e) => put('widget', only(errorText(e))))
addEventListener('resize', draw)

// A day passes without a change of the storage, so the card is read again now and then as well.
let looks = 0
setInterval(async () => {
  if (document.hidden || rev === null) return
  try { if ((await call('rev')).rev !== rev || ++looks % 60 === 0) await load() } catch (e) { console.error(e) }
}, 5000)

start({ init(m) { look(m); load() }, reload: read, route: look })

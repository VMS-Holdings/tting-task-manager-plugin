// Two cards on the desktop of tting-os: how long until the report is due, and what is still to be looked at in it.
// The app draws the title and the card; pressing it opens the plugin.
const ROW = 30
const SIGN = { fix: 'M12 5v9M12 19v.1', blank: 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14z', look: 'M9 8a3 3 0 1 1 4 3c-1 .5-1 1-1 2.5M12 19v.1' }
let G = null
let rev = null
let which = 'due'
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'social_enterprise_report' } })

const asDate = (s) => { const [y, m, d] = s.split('-').map(Number); return new Date(y, m - 1, d) }
const day = (s) => new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric' }).format(asDate(s))
const daysText = (n) => (n === 0 ? t('due.today') : n > 0 ? `D-${n}` : t('due.over', { n: -n }))
function sign(level) {
  const NS = 'http://www.w3.org/2000/svg'
  const svg = document.createElementNS(NS, 'svg')
  for (const [k, v] of Object.entries({ width: 14, height: 14, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': 2.8, 'stroke-linecap': 'round' })) svg.setAttribute(k, v)
  svg.appendChild(document.createElementNS(NS, 'path')).setAttribute('d', SIGN[level])
  return h('span', { class: `sign ${level}`, role: 'img', 'aria-label': t(`state.${level}`) }, svg)
}
/** The same words as on the screen of the plugin. */
function titleOf(k) {
  const vars = Object.fromEntries(Object.entries(k.vars).map(([name, v]) => [name, name === 'field' ? t(`f.${v}`) : name === 'kind' ? t(`code.${v}`) : name === 'date' ? day(v) : v ?? '']))
  return t(`checks.${k.id}`, vars)
}
const sampleMark = (r) => r?.sample && h('span', { class: 'mark' }, t('widget.sample'))

function due() {
  const { report: r, next } = G
  const big = !r ? daysText(next.days) : r.submitted ? t(r.status === 'submitted' ? 'widget.submitted' : `status.${r.status}`) : daysText(r.days)
  const card = (...inside) => h('button', { type: 'button', class: `card${compact ? ' small' : ''}`, onclick: open }, inside)
  if (compact) return card(h('strong', { class: `day${/^D-/.test(big) ? '' : ' word'}` }, big))
  const left = [r?.blank > 0 && t('widget.blank', { n: r.blank }), r?.fix > 0 && t('widget.fix', { n: r.fix })].filter(Boolean).join(' · ')
  const under = !r ? [t('widget.until', { date: day(next.due) }), ' · ', h('span', { class: 'do' }, t('widget.create'))]
    : r.status === 'fix_asked' && r.fix_due ? t('widget.until', { date: day(r.fix_due) })
      : r.submitted ? t('widget.sent', { date: day(r.submitted) }) : left || t('widget.none')
  return card(h('span', { class: 'top' }, h('strong', { class: `day${/^D-/.test(big) ? '' : ' word'}` }, big), h('span', { class: 'year' }, t('widget.year', { year: String(r?.year ?? next.year) })), sampleMark(r)), h('span', { class: 'under' }, under))
}
function checks() {
  const { report: r, checks: list } = G
  const all = r ? r.fix + r.blank + r.look : 0
  if (!all) return h('button', { type: 'button', class: 'card calm', onclick: open }, h('strong', {}, t(r ? 'widget.none' : 'widget.create')), h('span', { class: 'under' }, r ? t('widget.done_all') : t('widget.until', { date: day(G.next.due) })), sampleMark(r))
  const room = Math.max(1, Math.floor(innerHeight / ROW))
  // The mark of the sample and the count of the rest share the last line.
  const last = r.sample || all > room
  const rows = list.slice(0, last ? Math.max(1, room - 1) : room)
  const rest = all - rows.length
  return [rows.map((k) => h('button', { type: 'button', class: 'line', title: titleOf(k), onclick: open }, sign(k.level), h('span', { class: 'text' }, titleOf(k)))),
    last && h('div', { class: 'line end' }, rest > 0 && h('span', {}, t('widget.more', { n: rest })), sampleMark(r))]
}
function draw() {
  if (G) put('widget', which === 'checks' && !compact ? checks() : due())
}
const read = async () => {
  const [g, now] = await Promise.all([call('glance'), call('rev')])
  return () => { G = g; rev = now.rev; draw() }
}
const look = (m) => { which = m.route?.widget ?? which; compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)

// Nobody tells the card of a change made outside the app, and D-120 becomes D-119 at midnight.
let today = new Date().toDateString()
setInterval(async () => {
  if (!G || document.hidden) return
  const now = new Date().toDateString()
  try { if (now !== today || (await call('rev')).rev !== rev) { today = now; await refresh() } } catch (e) { console.error(e) }
}, 5000)

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', h('p', { class: 'under fail' }, errorText(e)))) },
  reload: read,
  route: look,
})

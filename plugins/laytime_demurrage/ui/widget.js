// The card on the desktop: from when each ship that is in port now goes on demurrage, the earliest first. In the smallest size only
// the earliest one, as a day and a time.
const ROW = 40
let S = null
let rev = null
let readAt = 0
let compact = false
const go = (id) => post({ kind: 'go', route: { screen: 'plugin', key: 'laytime_demurrage', ...(id && { at: `calc/${id}` }) } })
const ms = (s) => Date.UTC(+s.slice(0, 4), +s.slice(5, 7) - 1, +s.slice(8, 10), +s.slice(11, 13), +s.slice(14, 16))
const day = (s, o) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', month: 'short', day: 'numeric', ...o }).format(ms(s))
/** What was left when it was read, less the time that has gone by since. */
const left = (r) => (r.left_min == null ? null : r.left_min - Math.floor((Date.now() - readAt) / 60_000))
function leftText(min) {
  const days = Math.floor(min / 1440), clock = `${String(Math.floor(min / 60) % 24).padStart(2, '0')}:${String(min % 60).padStart(2, '0')}`
  return t('widget.left', { time: days ? t('span.dhm', { d: days, clock }) : clock })
}
const isOn = (r) => r.on || (left(r) != null && left(r) <= 0)

function draw() {
  if (!S) return
  const { rows } = S
  if (!rows.length) return put('widget', h('button', { type: 'button', class: 'empty', onclick: () => go() }, t('widget.empty')))
  const name = (r) => [r.vessel, r.port_name].filter(Boolean).join(' · ')
  if (compact) {
    const [r] = rows
    return put('widget', h('button', { type: 'button', class: `one ${isOn(r) ? 'late' : ''}`, 'data-calc': r.calc, 'aria-label': `${name(r)} ${r.dem_at ? `${day(r.dem_at)} ${r.dem_at.slice(11)}` : ''}`, onclick: () => go(r.calc) },
      isOn(r) ? h('b', {}, t('widget.on')) : r.dem_at ? [h('b', {}, day(r.dem_at)), h('span', { class: 'clock' }, r.dem_at.slice(11))] : h('span', {}, t('widget.unknown'))))
  }
  const fit = Math.max(1, Math.floor((innerHeight + 4) / ROW))
  put('widget', rows.slice(0, fit).map((r) => h('button', { type: 'button', class: `row ${isOn(r) ? 'late' : ''}`, 'data-calc': r.calc, onclick: () => go(r.calc) },
    h('span', { class: 'who' }, h('b', {}, r.vessel || r.port_name), h('span', {}, [r.sample && t('widget.sample'), r.vessel && r.port_name].filter(Boolean).join(' · '))),
    h('span', { class: 'when' }, h('b', {}, r.dem_at ? `${day(r.dem_at)} ${r.dem_at.slice(11)}` : t('widget.unknown')), h('span', {}, isOn(r) ? t('widget.on') : left(r) != null ? leftText(left(r)) : '')))))
}
async function read() {
  const now = (await call('rev')).rev
  const s = await call('running')
  return () => { S = s; rev = now; readAt = Date.now(); draw() }
}
const look = (m) => { compact = m.route?.compact === true; draw() }
let busy = false
async function peek() {
  if (document.hidden || busy || !S) return
  busy = true
  try { if ((await call('rev')).rev !== rev || Date.now() - readAt > 600_000) (await read())() } catch (e) { console.error(e) } finally { busy = false }
}
setInterval(peek, 4000)
setInterval(() => { if (!document.hidden) draw() }, 60_000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', h('p', { class: 'empty' }, errorText(e)))) },
  reload: read,
  route: look,
})

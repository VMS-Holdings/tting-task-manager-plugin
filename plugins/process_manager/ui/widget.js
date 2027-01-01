// The card on the desktop of tting-os: how busy the computer was in the last minute, and the apps that used the most of its CPU, as
// many as fit. In its smallest size only the CPU. Pressing it opens the plugin.
const TOP = 40, ROW = 22
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'process_manager' } })

function draw() {
  if (!S) return
  const card = (cls, ...inside) => put('widget', h('button', { class: `all${compact ? ' compact' : ''}${cls}`, type: 'button', id: 'open', title: t('widget.title'), onclick: open }, inside))
  const say = (text) => card(' none', h('span', { class: 'soft', title: text }, text))
  if (S.days == null) return say(t('widget.off'))
  if (S.refused) return say(t(compact ? 'widget.refused' : 'error.no_permission'))
  if (!S.now) return say(t('widget.empty'))
  const { cpu, mem, mem_total: total, apps } = S.now
  const sum = (k, v) => h('span', { class: 'sum' }, h('span', { class: 'soft' }, t('perf.' + k)), h('b', {}, `${num(v, 0)}%`))
  if (compact) return card('', sum('cpu', cpu))
  const rows = apps.slice(0, Math.max(0, Math.floor((innerHeight - TOP) / ROW)))
  card('', h('span', { class: 'sums' }, sum('cpu', cpu), sum('memory', mem / total * 100)),
    rows.map((a) => h('span', { class: 'row' }, h('span', { class: 'name' }, a.name), h('b', {}, percent(a.cpu)))))
}

const read = async () => { const s = await call('history.last'); return () => { S = s; draw() } }
const load = () => read().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'all none soft' }, errorText(e))) })
const look = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)
// A new row comes once a minute, and the app does not tell a widget of it.
let peeking = false
setInterval(async () => {
  if (peeking || document.hidden) return
  peeking = true
  try { const show = await read(); if (document.activeElement?.id === 'open') drawAround(show); else show() } catch (e) { console.error(e) } finally { peeking = false }
}, 10000)

start({
  init(m) { look(m); load() },
  reload: read,
  route: look,
})

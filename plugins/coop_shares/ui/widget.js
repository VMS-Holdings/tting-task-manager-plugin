// The card on the desktop of tting-os: is there something to check today? In its smallest size, only the held deposits.
let compact = false
let sum = null
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'coop_shares' } })

function draw() {
  if (!S) return
  if (!S.setup) return put('widget', h('button', { class: 'empty', type: 'button', title: t('widget.first'), onclick: open }, t('widget.first')))
  const { held, gaps } = S.counts
  if (compact) return put('widget', h('button', { class: 'one', type: 'button', onclick: open }, h('b', { class: held ? 'due' : null }, comma(held)), h('span', {}, t('widget.held'))))
  const line = (key, value, due) => h('button', { class: 'row', type: 'button', id: `w-${key}`, onclick: open }, h('span', {}, t(`widget.${key}`)), h('b', { class: due ? 'due' : null }, value))
  put('widget', line('held', comma(held), held > 0), line('gaps', comma(gaps), gaps > 0), line('capital', money(sum), false))
}
async function look() {
  const s = await call('state')
  const now = s.setup ? (await call('home', {})).amount : null
  return () => { S = s; sum = now; draw() }
}
const fail = (e) => put('widget', h('p', { class: 'empty' }, failText(e)))
const sized = (m) => { compact = m.route?.compact === true; draw() }

start({
  init(m) { sized(m); look().then((show) => show(), fail) },
  reload: look,
  route: sized,
})
// What the person changes in the plugin's own window is told to nobody else.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try { const r = await call('rev'); if (r.rev !== S.rev || r.today !== S.today) await refresh() } catch (e) { console.error(e) }
}, 5000)

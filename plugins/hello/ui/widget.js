// The card on the desktop of tting-os: the newest greetings, as many as fit. In its smallest size, who was greeted last.
// The app draws the title and the card; pressing a line opens the plugin.
const ROW = 32
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'hello' } })

function draw() {
  if (!S) return
  const [last] = S.rows
  if (compact && last) return put('widget', h('button', { class: 'last', type: 'button', 'data-id': last.id, title: last.text || last.name, onclick: open }, last.name || last.text))
  const rows = S.rows.slice(0, Math.max(1, Math.floor(innerHeight / ROW)))
  put('widget', rows.length
    ? rows.map((g) => h('button', { class: 'row', type: 'button', 'data-id': g.id, title: g.text || g.name, onclick: open }, g.text || g.name))
    : h('button', { class: 'row empty', type: 'button', onclick: open }, t('widget.empty')))
}
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)
// The app says what the assistant changed. What the person changes in the window of the plugin only shows here by asking.
let peeking = false
setInterval(async () => {
  if (peeking || document.hidden || !LINK.heard) return
  peeking = true
  // Without `S` the first reading has failed.
  try { if (!S || (await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}, 3000)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'row empty' }, errorText(e))) }) },
  reload: read,
  route: look,
})

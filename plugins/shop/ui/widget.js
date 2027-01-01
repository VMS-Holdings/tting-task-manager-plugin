// The card on the desktop of tting-os: what waits for the person in the shop, by kind. In its smallest size, how much in all.
// Only numbers: the desktop is seen by others, so no buyer is named.
const CELL = 42
const ALWAYS = [['buy', 'orders.state.buy'], ['ship', 'orders.state.ship'], ['asks', 'home.asks']]
const REST = [['link', 'widget.link'], ['check', 'widget.check'], ['late', 'home.late'], ['orders', 'home.today']]
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'shop' } })

const cell = (n, label, cls = '') => h('button', { class: `cell ${cls}${n ? '' : ' none'}`, type: 'button', title: label, onclick: open }, h('span', {}, label), h('b', {}, comma(n)))
function draw() {
  if (!S) return
  const cols = innerWidth >= 240 ? 2 : 1, room = compact ? 1 : cols * Math.max(1, Math.floor(innerHeight / CELL))
  byId('widget').style.gridTemplateColumns = `repeat(${compact ? 1 : cols}, minmax(0, 1fr))`
  if (compact) return put('widget', cell(S.link + S.buy + S.ship + S.asks + S.check, t('widget.todo'), 'only'))
  // Where not all fits, what has something waiting comes before what has nothing.
  const rest = room < ALWAYS.length + REST.length ? [...REST].sort((a, b) => !S[a[0]] - !S[b[0]]) : REST
  put('widget', [...ALWAYS, ...rest].slice(0, room).map(([k, key]) => cell(S[k], t(key), k)))
}
const read = async () => { const s = await call('base.glance'); return () => { S = s; draw() } }
const look = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)
// What the person changes in the window of the plugin only shows here by asking.
let peeking = false
setInterval(async () => {
  if (peeking || document.hidden || !LINK.heard) return
  peeking = true
  try { if (!S || (await call('base.rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}, 3000)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'fail' }, errorText(e))) }) },
  reload: read,
  route: look,
})

// The card on the desktop of tting-os: how many parts wait for a quote, and the oldest of them with what holds each up.
const HEAD = 32, ROW = 40
let S = null
let compact = false
let told = ''
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'drawing_quotes' } })
const press = (cls, title, ...inside) => h('button', { class: cls, type: 'button', title, onclick: open }, inside)

function row(p) {
  const name = p.number || p.name || p.file_name || t('widget.unnamed'), why = p.why?.key ? t(`widget.why.${p.why.key}`, { n: p.why.n }) : ''
  const second = p.number ? p.name : ''
  const b = press(`row ${second ? '' : 'lone'}`, [name, second, why].filter(Boolean).join(', '), h('b', {}, name), second && h('span', { class: 'name' }, second), h('span', { class: `why ${p.why?.key === 'price' ? 'fine' : ''}` }, why))
  b.dataset.id = p.id
  return b
}
function draw() {
  if (!S) return
  const all = t('widget.count', { n: S.open })
  if (!S.open) return put('widget', press('empty', t('widget.empty'), t('widget.empty')))
  if (compact) return put('widget', press('compact', all, h('strong', {}, comma(S.open)), h('span', {}, t('widget.compact'))))
  put('widget', press('sum', all, h('strong', {}, t('widget.n', { n: S.open }))), S.items.slice(0, Math.max(1, Math.floor((innerHeight - HEAD) / ROW))).map(row))
}
const read = async () => { const s = await call('summary'); return () => { S = s; told = JSON.stringify(s); draw() } }
const look = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)
/** The app does not say what the person changes in the plugin's own window. */
async function peek() {
  if (!LINK.heard || document.hidden) return
  try { const s = await call('summary'); if (JSON.stringify(s) !== told) { S = s; told = JSON.stringify(s); drawAround(draw, true) } } catch (e) { if (!S) console.error(e) }
}
setInterval(peek, 4000)
document.addEventListener('visibilitychange', peek)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'empty', role: 'alert' }, errorText(e))) }) },
  reload: read,
  route: look,
})

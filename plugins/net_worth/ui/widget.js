// The cards on the desktop of tting-os: `net`, the net worth and what it changed by, and `due`, what ends next.
const ROW = 32
/** Above this many letters an amount is written short. */
const WIDE = 17
/** From this height on there is room for the sums below the net worth. */
const HIGH = 150
let S = null
let W = { widget: 'net', compact: false }
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'net_worth' } })
const all = (cls, title, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick: open }, children)
const empty = (key) => all('empty', null, h('span', {}, t(key)))

function net() {
  if (S.empty) return empty('widget.net_empty')
  const m = S.sum, full = shown(m.net), short = shown(m.net, { compact: 1 })
  if (W.compact) return all('net compact', full, h('strong', {}, short))
  const since = sinceText(m), lacks = m.no_rate > 0 && t('sum.no_rate', { n: m.no_rate })
  const line = (name, amount, cls = '') => h('span', { class: 'line' }, h('span', { class: 'sub' }, name), h('span', { class: cls }, amount))
  const lines = [
    line(t('sum.assets'), shown(m.assets)), line(t('sum.loans'), shown(m.loans)),
    m.gain?.amount != null && line(t('sum.gain'), shown(m.gain.amount, { sign: true }), upDown(m.gain.amount)),
  ].filter(Boolean)
  return all('net', full, h('strong', {}, full.length > WIDE ? short : full), since && h('span', { class: upDown(m.delta.amount) }, since),
    lacks && h('span', { class: 'warn' }, lacks), innerHeight >= HIGH && lines)
}

/** The nearest end first. What is past its end stands below, until the person settles it. */
function due() {
  const dated = S.items.filter((i) => i.days_left != null), past = (i) => i.days_left < 0
  const items = dated.sort((a, b) => past(a) - past(b) || Math.abs(a.days_left) - Math.abs(b.days_left))
  if (!items.length) return empty('widget.due_empty')
  const mark = (i) => past(i) ? 'warn' : i.days_left <= SOON ? 'soon' : 'sub'
  const [first] = items
  if (W.compact) return all('compact', placed(first), h('b', {}, first.name), h('span', { class: `wrap ${mark(first)}` }, endText(first)))
  return items.slice(0, Math.max(1, Math.floor(innerHeight / ROW))).map((i) =>
    h('button', { class: 'row', type: 'button', 'data-id': i.id, title: placed(i), onclick: open }, h('span', {}, i.name), h('span', { class: mark(i) }, endText(i))))
}

function draw() { if (S) put('widget', W.widget === 'due' ? due() : net()) }
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. */
async function peek() {
  if (!S || document.hidden) return
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', h('button', { class: 'all empty', type: 'button', onclick: open }, h('span', {}, errorText(e))))) },
  reload: read,
  route: look,
})

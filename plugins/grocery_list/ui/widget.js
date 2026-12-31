// The cards on the desktop of tting-os: `list`, what to buy in the order of the aisles, and `due`, what has run out or soon will.
const MORE = 24
/** One cell wide: a row takes two lines, and has no room for a mark beside the name. */
const narrow = () => innerWidth <= 200
const rowHeight = () => narrow() ? 46 : 30
let S = null
let W = { widget: 'list', compact: false }
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'grocery_list' } })
const all = (cls, title, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick: open }, children)
const note = (text) => all('note' + (innerHeight < 150 ? ' short' : ''), text, h('span', { class: 'sub' }, text))

/** As many rows as fit, and how many more there are. */
function rows(list, draw) {
  const fit = Math.max(1, Math.floor(innerHeight / rowHeight()))
  if (list.length <= fit) return list.map(draw)
  const shown = Math.max(1, Math.floor((innerHeight - MORE) / rowHeight()))
  return [list.slice(0, shown).map(draw), h('button', { class: 'more sub', type: 'button', onclick: open }, t('widget.others', { n: list.length - shown }))]
}
function row(id, said, ...children) {
  return h('button', { class: 'row', type: 'button', 'data-id': id, title: said, 'aria-label': said, onclick: open }, children)
}

function toBuy() {
  if (!S.to_buy.length) return note(t('list.empty'))
  if (W.compact) return all('', S.to_buy.map(what).join(', '), h('strong', { class: 'number' }, comma(S.to_buy.length)), h('span', { class: 'sub' }, S.to_buy.slice(0, 3).map((x) => x.name).join(', ')))
  return rows(S.to_buy, (x) => {
    const mark = x.mark && t('mark.' + x.mark), tagged = x.mark === 'must' && !narrow()
    const beside = [x.mark === 'must' && !tagged && mark, x.qty, x.mark === 'maybe' && mark].filter(Boolean).join(' · ')
    return row(x.id, [what(x), x.note, mark].filter(Boolean).join(', '), h('span', { class: 'name' }, x.name), tagged && h('span', { class: 'tag' }, mark), beside && h('span', { class: 'side sub' }, beside))
  })
}

function due() {
  if (!S.due.length) return note(t(S.any_gap ? 'due.empty' : 'due.empty_new'))
  const said = (d) => `${d.name}: ${t('due.' + d.state)}, ${whenText(d)}`
  const [first] = S.due
  if (W.compact) return all('', said(first), h('strong', {}, first.name), h('span', { class: 'line sub' }, whenText(first)), S.due.length > 1 && h('span', { class: 'line sub' }, t('widget.others', { n: S.due.length - 1 })))
  return rows(S.due, (d) => row(d.key, said(d), h('span', { class: 'name' }, d.name), h('span', { class: 'side sub' }, whenText(d))))
}

function draw() { if (S) put('widget', W.widget === 'due' ? due() : toBuy()) }
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. */
async function peek() {
  if (document.hidden) return
  // The first reading failed: right after the app has started the server may not answer yet.
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', note(errorText(e))) }) },
  reload: read,
  route: look,
})

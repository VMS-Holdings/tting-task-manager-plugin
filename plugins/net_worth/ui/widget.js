// The cards on the desktop of tting-os: `net`, the net worth and what it changed by, and `due`, what ends next.
const ROW = 32
/** How an amount is written when it is too wide, and when that is too wide as well. */
const SHORTER = [{ compact: 1 }, { compact: 0 }]
let S = null
let W = { widget: 'net', compact: false }
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'net_worth' } })
const all = (cls, title, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick: open }, children)
const empty = (key) => all('empty', null, h('span', {}, t(key)))

/** A text with an amount in it, for `fit`. `write` gets how to write the amount. */
const sized = (tag, cls, write, ways = SHORTER) => h(tag, { class: cls, 'data-shorter': JSON.stringify(ways.map(write)) }, write())

function net() {
  if (S.empty) return empty('widget.net_empty')
  const m = S.sum, full = shown(m.net), sum = (how = SHORTER[0]) => shown(m.net, how)
  if (W.compact) return all('net compact', full, sized('strong', null, sum, SHORTER.slice(1)))
  const line = (key, minor, sign) => h('span', { class: 'line' }, h('span', { class: 'sub' }, t('sum.' + key)), sized('span', sign && upDown(minor), (how) => shown(minor, { sign, ...how })))
  return all('net', full, sized('strong', null, (how) => shown(m.net, how)),
    m.delta && sized('span', `wrap ${upDown(m.delta.amount)}`, (how) => sinceText(m, how)),
    m.no_rate > 0 && h('span', { class: 'wrap warn' }, t('sum.no_rate', { n: m.no_rate })),
    line('assets', m.assets), line('loans', m.loans),
    m.gain?.amount != null && line('gain', m.gain.amount, true))
}

/** The nearest end first. What is past its end stands below, until the person settles it. */
function due() {
  const dated = S.items.filter((i) => i.days_left != null), past = (i) => i.days_left < 0
  const items = dated.sort((a, b) => past(a) - past(b) || Math.abs(a.days_left) - Math.abs(b.days_left))
  if (!items.length) return empty('widget.due_empty')
  const mark = (i) => past(i) ? 'warn' : i.days_left <= SOON ? 'soon' : 'sub'
  const [first] = items
  if (W.compact) return all('compact', placed(first), h('b', {}, first.name), h('span', { class: `wrap ${mark(first)}` }, endText(first)))
  return items.slice(0, Math.ceil(innerHeight / ROW)).map((i) =>
    h('button', { class: 'row', type: 'button', 'data-id': i.id, title: placed(i), onclick: open }, h('span', {}, i.name), h('span', { class: mark(i) }, endText(i))))
}

/** Writes short what is too wide, then leaves out the last lines that find no room. Assets and loans stand together or not at all. */
function fit() {
  const place = byId('widget'), last = (of) => [...place.querySelectorAll(of)].at(-1)
  for (const el of place.querySelectorAll('[data-shorter]')) for (const text of JSON.parse(el.dataset.shorter)) if (el.scrollWidth > el.clientWidth) el.textContent = text
  while (place.scrollHeight > innerHeight && place.querySelector('.line, .row + .row')) last('.line, .row').remove()
  if (place.querySelectorAll('.line').length === 1) last('.line').remove()
}
function draw() {
  if (!S) return
  put('widget', W.widget === 'due' ? due() : net())
  fit()
}
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. */
async function peek() {
  if (document.hidden) return
  // The first reading failed.
  if (!S) return refresh()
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

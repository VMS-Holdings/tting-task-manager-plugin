// The cards on the desktop of tting-os: `todo`, what waits to be checked or settled, and `ends`, which contracts end next.
// Others see a desktop too: a contract stands there by its type and its day. Its name, party and amount are inside the plugin.
let S = null
let W = { widget: 'todo', compact: false }
const open = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'contracts', at } })
/** So narrow that a line is parted in two. */
const slim = () => innerWidth < 200
const tinyDay = (s) => new Intl.DateTimeFormat(lang, { month: 'numeric', day: 'numeric', ...(s.slice(0, 4) !== S.today.slice(0, 4) && { year: '2-digit' }) }).format(day(s))
const rowTall = () => (slim() ? 44 : 28)

const whole = (at, cls, ...children) => h('button', { class: `whole ${cls}`, type: 'button', onclick: open(at) }, children)
const figure = (at, value, words) => whole(at, 'figure', h('strong', { class: value.length > 5 ? 'long' : '' }, value), h('span', {}, words))
const row = (at, id, name, sub, end, cls = '') => h('button', { class: `row ${cls}`, type: 'button', 'data-id': id, onclick: open(at) }, h('b', {}, name), sub && h('span', { class: 'sub' }, sub), end)
const dday = (n) => h('span', { class: 'end' + (n < 0 ? ' past' : n <= 7 ? ' now' : n <= 30 ? ' near' : '') }, dtext(n))
/** As many lines as fit. When there are more, the last one says how many. */
function lines(rows, total, at) {
  const fit = Math.max(1, Math.floor(innerHeight / rowTall()))
  if (total <= fit) return rows
  const shown = rows.slice(0, Math.max(1, fit - 1)), left = total - shown.length
  return fit > 1 ? [...shown, h('button', { class: 'row more', type: 'button', onclick: open(at) }, h('span', { class: 'sub' }, t('widget.more', { n: left })))] : shown
}
const typeName = (x) => x.type ?? t('widget.no_type')

function todo() {
  const n = S.wait + S.works_total, at = S.works_total ? 'renew-wait' : S.wait ? 'wait' : 'home'
  if (!n) return whole('home', 'empty', h('span', {}, t('widget.none')), S.next && !W.compact && h('span', { class: 'tiny' }, t('widget.next', { date: shortDay(S.next) })))
  if (W.compact) return figure(at, comma(n), t('widget.left'))
  return lines([
    ...S.works.map((w) => row('renew-wait', `w${w.id}`, typeName(w), t((slim() ? 'renew.kind_' : 'widget.') + w.kind), w.dleft != null && dday(w.dleft))),
    S.wait > 0 && row('wait', 'wait', t('widget.check'), null, h('span', { class: 'end' }, t('widget.n', { n: S.wait }))),
  ].filter(Boolean), S.works_total + (S.wait > 0), at)
}
function ends() {
  const [first] = S.ends
  if (!first) return whole('list', 'empty', h('span', {}, t('widget.no_ends')))
  if (W.compact) return figure(`detail-${first.id}`, dtext(first.dleft), typeName(first))
  return lines(S.ends.map((c) => row(`detail-${c.id}`, `c${c.id}`, typeName(c), slim() ? tinyDay(c.ends) : shortDay(c.ends), dday(c.dleft), 'dated')), S.ends_total, 'home')
}

function draw() {
  if (S) put('widget', S.first ? whole('home', 'empty', h('span', {}, t('widget.first'))) : W.widget === 'ends' ? ends() : todo())
}
async function read() {
  const now = await call('glance')
  return () => { S = now; draw() }
}
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** The app tells a widget neither what the person changes in the window nor of a new day. The first reading may have failed too. */
async function peek() {
  if (document.hidden) return
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.warn(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  // It comes again with another language: what is drawn already stays when the reading fails.
  init(m) { look(m); read().then((show) => show(), (e) => { if (!S) put('widget', whole('home', 'empty', h('span', {}, errorText(e)))) }) },
  reload: read,
  route: look,
})

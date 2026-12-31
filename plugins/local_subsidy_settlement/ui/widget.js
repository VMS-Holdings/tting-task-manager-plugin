// Two cards on the desktop: what is left to give back, and what is still to be looked at. The app draws the title and the card;
// pressing it opens the plugin.
const W = { data: null, id: 'left', compact: false, rev: null }
const LINE = 28
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'local_subsidy_settlement' } })
const won = (n) => (n < 0 ? `−${comma(-n)}` : comma(n))
const longDay = (d) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeZone: 'UTC' }).format(new Date(`${d}T00:00:00Z`))
const card = (cls, ...inside) => put('widget', h('button', { type: 'button', class: `card ${cls}`, onclick: open }, inside))

function draw() {
  const s = W.data
  if (!s) return
  if (!s.project) return card('quiet', h('span', { class: 'text' }, t('widget.empty')))
  W.id === 'checks' ? checks(s) : left(s)
}
function left({ project, left: n, due }) {
  const text = n == null ? t('widget.undecided') : n < 0 ? t('widget.extra', { amount: won(-n) }) : t('word.won', { n: won(n) })
  // The largest sum still has to stand on one line of a single cell.
  const size = n == null || n < 0 ? 14 : Math.max(11, Math.min(W.compact ? 20 : 26, Math.floor((innerWidth - 20) / (text.length * 0.6))))
  card(W.compact ? 'one' : 'left', !W.compact && h('span', { class: 'sub' }, project.name), h('b', { class: n == null || n < 0 ? 'text' : 'sum', style: `font-size:${size}px` }, text), !W.compact && due && h('span', { class: 'sub' }, t('widget.due', { date: longDay(due) })))
}
function checks({ project, checks: list, n }) {
  if (!n) return card('one good', h('b', { class: 'text' }, t('widget.all_good')))
  if (W.compact) return card('one', h('b', { class: 'big' }, comma(n)))
  const lines = list.slice(0, Math.max(0, Math.min(3, Math.floor((innerHeight - 62) / LINE))))
  card('checks', h('span', { class: 'sub' }, project.name), h('b', { class: 'big' }, t('widget.n', { n })), lines.map((c) => h('span', { class: 'line' }, h('span', {}, t(c.key)), (c.n != null || c.amount != null) && h('b', {}, c.n != null ? comma(c.n) : won(c.amount)))))
}

const read = async () => { const s = await call('widget'); return () => { W.data = s; draw() } }
const look = (m) => { W.id = m.route?.widget ?? W.id; W.compact = m.route?.compact === true; draw() }
/** The app does not tell a widget what was changed in the window of the plugin. */
setInterval(async () => {
  if (document.hidden || !W.data) return
  try { const { rev } = await call('rev'); if (rev !== W.rev) { const first = W.rev === null; W.rev = rev; if (!first) await refresh() } } catch (e) { console.error(e) }
}, 5000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', h('p', { class: 'text' }, errorText(e)))) },
  reload: read,
  route: look,
})

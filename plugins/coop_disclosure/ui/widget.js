// The card on the desktop: how many days are left, and what still has to be decided and written.
let W = null
let compact = false
let rev = null
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'coop_disclosure', at: 'due' } })
const dated = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric' }).format(new Date(y, m - 1, d)) }

function draw() {
  if (!W) return
  const days = W.state === 'none' ? t('widget.start') : W.state === 'submitted' ? t('widget.submitted') : W.state === 'not_required' ? t('widget.not_required')
    : W.left === 0 ? t('widget.today') : W.left < 0 ? t('widget.past', { n: -W.left }) : t('widget.left', { n: W.left })
  const words = W.state !== 'open'
  const under = W.state === 'open' ? W.date && t('widget.until', { date: dated(W.date) }) : W.state === 'submitted' ? W.submitted_on && dated(W.submitted_on) : W.state === 'not_required' ? t('widget.year', { year: String(W.year) }) : null
  const count = (key, n) => h('span', { class: n ? 'count some' : 'count' }, h('span', {}, t(`widget.${key}`)), h('b', {}, comma(n ?? 0)))
  put('widget', h('button', { type: 'button', class: compact ? 'card compact' : 'card', onclick: open },
    h('span', { class: 'main' }, h('b', { class: `days${words ? ' words' : ''}${W.state === 'open' && W.left <= 7 ? ' hot' : ''}` }, days), !compact && under && h('span', { class: 'under' }, under, W.sample && h('i', {}, t('widget.sample')))),
    !compact && W.state === 'open' && h('span', { class: 'counts' }, count('decide', W.decide), count('write', W.write))))
}
const read = async () => { const [w, r] = [await call('widget'), await call('rev')]; return () => { W = w; rev = `${r.rev} ${r.today}`; draw() } }
const look = (m) => { compact = m.route?.compact === true; draw() }
setInterval(async () => {
  if (document.hidden || rev === null) return
  try { const r = await call('rev'); if (`${r.rev} ${r.today}` !== rev) await refresh() } catch (e) { console.warn(e) }
}, 5000)

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', h('p', { class: 'under' }, errorText(e)))) },
  reload: read,
  route: look,
})

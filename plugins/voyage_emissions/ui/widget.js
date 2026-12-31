// The card on the desktop of tting-os: the allowances of the year so far, what they come to by its end, and what is to be put right.
// In its smallest size, only the allowances.
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'voyage_emissions' } })
const pieces = (x) => new Intl.NumberFormat(lang, { maximumFractionDigits: compact && x >= 1000 ? 0 : 1 }).format(x)

function draw() {
  if (!S) return
  if (!S.ships) return put('widget', h('button', { class: 'empty', type: 'button', title: t('widget.first'), onclick: open }, t(compact ? 'top.add_ship' : 'widget.first')))
  const so_far = `${t('ship.eu')} ${S.year}`
  if (compact) return put('widget', h('button', { class: 'one', type: 'button', onclick: open }, h('b', {}, pieces(S.eua)), h('span', {}, so_far)))
  const row = (id, label, value, cls) => h('button', { class: 'row', type: 'button', id: `w-${id}`, title: label, onclick: open }, h('span', {}, label), h('b', { class: cls }, value))
  put('widget', row('eua', so_far, pieces(S.eua)),
    // There is none early in the year and for a year that is over.
    S.end == null ? row('uka', t('home.uk'), pieces(S.uka)) : row('end', t('home.end'), pieces(S.end)),
    row('fix', t('band.fix'), comma(S.fix), S.fix > 0 && 'fix'))
}
async function look() {
  const boot = await call('boot')
  const { eua, uka, end } = await call('overview', { year: boot.year })
  const next = { rev: boot.rev, at: Date.now(), ships: boot.ships.length, year: boot.year, fix: boot.checks, eua, uka, end }
  return () => { S = next; draw() }
}
/** `init` comes again when the language changes: what was shown stays when that reading fails. */
const fail = (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'empty' }, errorText(e))) }
const sized = (m) => { compact = m.route?.compact === true; draw() }

start({
  init(m) { sized(m); look().then((show) => show(), fail) },
  reload: look,
  route: sized,
})
// What the person changes in the plugin's own window is told to nobody else, and the forecast moves on with the days.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try { if (Date.now() - S.at > 600000 || (await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) }
}, 5000)

// The card on the desktop of tting-os: how many on board are within the rules now, and how many work or rest while breaking them.
// In its smallest size, only the worst of the three.
const KINDS = ['bad_work', 'bad_rest', 'ok']
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'rest_hours' } })

function draw() {
  if (!S) return
  const words = !S.crew ? 'widget.first' : KINDS.every((k) => !S.n[k]) && 'now.nobody_on'
  if (words) return put('widget', h('button', { class: 'empty', type: 'button', title: t(words), onclick: open }, t(compact && !S.crew ? 'now.add_crew' : words)))
  const number = (k) => h('b', { class: S.n[k] > 0 && k }, comma(S.n[k]))
  if (compact) {
    const k = KINDS.find((x) => S.n[x] > 0)
    return put('widget', h('button', { class: 'one', type: 'button', onclick: open }, number(k), h('span', {}, t(`now.${k}`))))
  }
  put('widget', KINDS.map((k) => h('button', { class: 'row', type: 'button', id: `w-${k}`, onclick: open }, h('span', {}, t(`now.${k}`)), number(k))))
}
async function look() {
  const [boot, now] = await Promise.all([call('boot'), call('now')])
  const next = { rev: boot.rev, at: Date.now(), crew: boot.crew.length, n: now.counts }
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
// What the person changes in the plugin's own window is told to nobody else, and who may work moves on with the clock.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try { if (Date.now() - S.at > 60000 || (await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) }
}, 5000)

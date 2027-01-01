// The card on the desktop of tting-os: how many things there are to look into, how many people work here, and how much is coming.
// It is always in sight, so it asks for numbers only: no names, orgs or reasons.
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'hr_records' } })

function draw() {
  if (!S) return
  if (S.empty) return put('widget', h('button', { class: 'empty', type: 'button', title: t('first.title'), onclick: open }, t(compact ? 'widget.empty' : 'first.title')))
  if (compact) return put('widget', h('button', { class: 'one', type: 'button', title: t('side.todo'), onclick: open }, h('b', {}, comma(S.todo)), h('span', {}, t('side.todo'))))
  const row = (id, label, n, cls = '') => h('button', { class: `row ${cls}`, type: 'button', id: `w-${id}`, title: label, onclick: open }, h('span', {}, label), h('b', {}, comma(n)))
  put('widget', row('todo', t('side.todo'), S.todo, 'head'), row('staff', t('widget.staff'), S.total), row('coming', t('side.coming'), S.coming))
}
async function look() {
  const next = await call('counts')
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
// What the person changes in the plugin's own window is told to nobody else, and a new day moves people in and out.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await refresh()
  } catch (e) { console.error(e) }
}, 5000)

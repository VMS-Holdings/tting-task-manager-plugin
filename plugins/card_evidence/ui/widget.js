// Two cards on the desktop of tting-os. `todo`: how many card uses still need something. `due`: the open requests, the earliest first.
// The app draws the title and the ground. Pressing anything opens the plugin.
const ROW = 32
const SIGNS = {
  blank: '<path d="M10.5 2.5 13.5 5.5 6 13H3v-3z"/>', short: '<path d="M4 2h8v12l-2-1.5L8 14l-2-1.5L4 14z" stroke-dasharray="2 2"/>', check: '<path d="M8 2 14.5 13.5h-13zM8 6.5v3M8 11.6v.01"/>',
}
let D = null
let at = { widget: 'todo', compact: false }
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'card_evidence' } })
const whole = (cls, ...inside) => h('button', { type: 'button', class: 'whole ' + cls, onclick: open }, inside)
const only = (key) => whole('only', t(key))
const figure = (n, text, cls = '') => [h('b', { class: cls }, comma(n)), h('span', { class: 'name' }, text)]
function sign(name) {
  const box = h('span', { class: `mark is-${name}`, 'aria-hidden': 'true' })
  box.innerHTML = `<svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">${SIGNS[name]}</svg>`
  return box
}

function todo({ empty, counts }) {
  const states = Object.keys(SIGNS), sum = states.reduce((n, s) => n + counts[s], 0)
  if (empty) return only('widget.empty')
  if (!sum) return only('widget.all_ready')
  if (at.compact) return whole('one', figure(sum, t('widget.left')))
  return whole('three', states.map((s) => h('span', { class: 'col' }, h('span', { class: 'top' }, sign(s), h('b', {}, comma(counts[s]))), h('span', { class: 'name' }, t('state.' + s)))))
}
function due({ requests, late }) {
  if (!requests.length) return only('widget.no_due')
  if (at.compact) return whole('one', figure(late, t('widget.late'), late ? 'late' : ''))
  const room = Math.max(1, Math.floor(innerHeight / ROW)), more = requests.length > room, shown = requests.slice(0, more ? Math.max(1, room - 1) : room)
  return [
    ...shown.map((r) => h('button', { type: 'button', class: 'row', 'data-id': r.id, title: r.card.shop, onclick: open }, h('span', { class: 'cut' }, r.card.shop),
      h('span', { class: r.days < 0 ? 'days late' : 'days' }, r.days < 0 ? t('requests.days_late', { n: -r.days }) : t('requests.days_left', { n: r.days })))),
    more && room > 1 && h('button', { type: 'button', class: 'row dim', onclick: open }, t('card.more', { n: requests.length - shown.length })),
  ]
}
const draw = () => { if (D) put('widget', at.widget === 'due' ? due(D) : todo(D)) }

async function read() {
  if (at.widget === 'due') {
    const [s, ...lists] = await Promise.all([call('state'), ...['asked', 'answered'].map(async (state) => (await call('requests', { state })).requests.filter((r) => r.state === state))])
    return () => { D = { rev: s.rev, late: s.menu.late, requests: lists.flat().sort((a, b) => a.days - b.days) }; draw() }
  }
  const [s, cards] = await Promise.all([call('state'), call('cards', { place: 'list', size: 15 })])
  return () => { D = { rev: s.rev, empty: s.empty, counts: cards.counts }; draw() }
}
async function load() {
  try { (await read())() } catch (e) { if (D) console.error(e); else put('widget', h('p', { class: 'only' }, errorText(e))) }
}
// The app does not say what the person changes in the plugin's own window.
let looking = false
setInterval(async () => {
  if (document.hidden || looking || !LINK.heard) return
  looking = true
  try { if (!D || (await call('rev')).rev !== D.rev) await load() } catch (e) { console.error(e) } finally { looking = false }
}, 3000)
addEventListener('resize', draw)

function look(m) {
  const { widget = 'todo', compact = false } = m.route ?? {}, other = widget !== at.widget
  at = { widget, compact }
  if (other) D = null
  return other
}
start({
  init(m) { look(m); load() },
  route(m) { if (look(m)) load(); else draw() },
  reload: read,
})

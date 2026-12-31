// The card on the desktop of tting-os: the deck worked on last, with its first slide, and the ones before it where there is room.
// The app draws the title and the card. Pressing a deck opens it.
const ROW = 52
let R = null
let compact = false
let active = true
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'presentations', at } })
const facts = (r) => r.making ? t('widget.making', r.making) : `${t('common.slides', { n: r.slides })} · ${when(r.edited)}`
const sample = (r) => r.sample && h('span', { class: 'tag' }, t('home.sample_tag'))
function shot(r) {
  const cover = R.covers[r.id]
  const box = h('span', { class: 'shot' })
  if (!cover) return box
  box.style.background = cover.desk ?? ''
  const paper = paperOf(cover, { small: true })
  if (cover.h / cover.w > 0.76) paper.firstElementChild?.setAttribute('preserveAspectRatio', 'xMidYMin slice')
  box.append(paper)
  return box
}
const deck = (r, cls, ...inside) => h('button', { class: cls, type: 'button', 'data-id': r.id, title: r.name, onclick: () => open(`decks/${r.id}`) }, inside)

function draw() {
  if (!R) return
  const [last, ...rest] = R.rows
  if (!last) return put('widget', h('div', { class: 'empty' }, !compact && h('p', {}, t('widget.empty')), h('button', { class: 'new', type: 'button', onclick: () => open('new/topic') }, t('widget.new'))))
  if (compact || (innerWidth < 150 && innerHeight < 100)) return put('widget', deck(last, 'one', h('b', { class: 'line2' }, last.name), h('span', { class: 'hint num' }, last.making ? `${last.making.done} / ${last.making.total}` : t('common.slides', { n: last.slides }))))
  const low = innerHeight < 150, wide = innerWidth >= 400, tall = innerHeight >= 370
  const words = h('span', { class: 'words' }, h('b', { class: !low && (innerWidth < 200 || innerHeight >= 230) ? 'line2' : 'line1' }, last.name), h('span', { class: 'facts' }, h('span', { class: 'hint num line1' }, facts(last)), sample(last)))
  const main = deck(last, 'main' + (low ? ' low' : ''), shot(last), words)
  const room = tall ? innerHeight - Math.min(innerWidth * 9 / 16, innerHeight * 0.55) - 80 : innerHeight
  const columns = tall && wide ? 2 : 1
  const roomy = tall || innerWidth >= 500
  const n = tall || wide ? Math.max(0, Math.floor(room / ROW)) * columns : 0
  const list = rest.slice(0, n).map((r) => deck(r, 'row', innerWidth >= 200 && roomy && shot(r), h('span', { class: 'words' }, h('b', { class: 'line1' }, r.name), h('span', { class: 'hint num line1' }, roomy || r.making ? facts(r) : when(r.edited)))))
  put('widget', h('div', { class: 'board' + (list.length ? tall ? ' tall' : ' wide' : '') }, main, list.length > 0 && h('div', { class: 'list', style: `grid-template-columns:repeat(${columns},minmax(0,1fr))` }, list)))
}
const read = async () => { const r = await call('recent', { n: 24 }); return () => { R = r; draw() } }
const look = (m) => { if (m.route) compact = m.route.compact === true; draw() }
async function first() {
  try { (await read())() } catch (e) { put('widget', h('div', { class: 'empty' }, h('p', {}, errorText(e)), h('button', { class: 'new', type: 'button', onclick: first }, t('common.retry')))) }
}
/** The app does not tell a widget what the person changes in the window of the plugin. */
async function peek() {
  if (!R || !active || document.hidden) return
  try { if ((await call('rev')).rev !== R.rev) await refresh(); else draw() } catch (e) { console.error(e) }
}
setInterval(peek, 5000)
addEventListener('resize', draw)

start({
  init(m) { active = m.active !== false; look(m); first() },
  reload: read,
  route: look,
  active(m) { active = m.active !== false; peek() },
})

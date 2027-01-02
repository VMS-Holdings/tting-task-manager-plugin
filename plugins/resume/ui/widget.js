// The card on the desktop of tting-os: what is still to fill in before each resume can go out. In its smallest size, how much of the
// last changed one. Other people see a desktop too, so nothing of the contact is here.
const ROW = 42
/** One cell wide, what is left takes a second line. */
const TALL = 58
let S = null
let compact = false
const open = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'resume', at } })
const whole = (at, cls, ...children) => h('button', { class: `whole ${cls}`, type: 'button', 'data-id': at, onclick: open(at) }, children)

/** The same things the screen lists before it makes a file. */
const left = (r) => r.name_empty + r.blanks + r.drafts + (r.missing > 0) + r.over
const state = (r) => r.empty && !r.drafts ? t('widget.nothing') : !left(r) ? [t('widget.ready'), t('widget.pages', { n: r.pages })].join(' · ')
  : [r.over && t('widget.over'), r.blanks > 0 && t('widget.blanks', { n: r.blanks }), r.drafts > 0 && t('widget.drafts', { n: r.drafts }), r.name_empty && t('widget.no_name'), r.missing > 0 && t('widget.missing')].filter(Boolean).join(' · ')
const looks = (r) => r.empty && !r.drafts ? ['none', ''] : left(r) ? ['', comma(left(r))] : ['done', '✓']
const placeOf = (r) => `list/${r.id}/${r.empty ? 'contact' : 'finish'}`

function draw() {
  if (!S) return
  const [first] = S.rows
  if (!first) return put('widget', whole('list', '', h('span', {}, t('widget.empty'))))
  if (compact) {
    const [cls, mark] = looks(first), words = cls === 'none' ? t('widget.nothing') : cls ? t('widget.pages', { n: first.pages }) : t('widget.todo')
    return put('widget', whole(placeOf(first), cls, mark && h('strong', {}, mark), h('span', { class: 'name', title: first.name }, first.name), h('span', {}, words)))
  }
  const high = innerWidth <= 200 ? TALL : ROW
  put('widget', S.rows.slice(0, Math.max(1, Math.floor(innerHeight / high))).map((r) => {
    const [cls, mark] = looks(r), says = state(r)
    return h('button', { class: `row ${cls}`, type: 'button', 'data-id': r.id, title: `${r.name}: ${says}`, style: `height:${high}px`, onclick: open(placeOf(r)) },
      h('span', { class: 'mark', 'aria-hidden': 'true' }, mark), h('span', { class: 'what' }, h('b', {}, r.name), h('span', { class: 'sub' }, says)))
  }))
}
const read = async () => { const s = await call('glance'); return () => { S = s; draw() } }
/** What the person changes in the plugin's window: the app does not tell a widget. A first read that failed is tried again. */
async function peek() {
  if (document.hidden) return
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.typed !== S.typed) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
const look = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (!S) put('widget', whole('list', '', h('span', {}, errorText(e)))) }) },
  reload: read,
  route: look,
})

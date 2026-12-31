// The card on the desktop of tting-os: when the next meeting is and what is left for it. In one cell, only the day.
// The app draws the title and the card; pressing it opens the plugin.
let W = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'coop_meetings', at: W?.meeting ? `m/${W.meeting.id}/info` : '' } })

function when(m) {
  if (m.days === 0) return t('widget.today')
  if (m.days > 0) return t('widget.days', { n: m.days })
  return m.date ? new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric' }).format(new Date(`${m.date}T00:00:00`)) : '–'
}
const leftText = ({ code, n, of }) => t(`widget.${code}`, { n, of })
function draw() {
  if (!W) return
  const m = W.meeting
  if (!m) return put('widget', h('button', { class: 'one empty', type: 'button', onclick: open }, t('widget.empty')))
  const about = `${m.name}, ${when(m)}, ${leftText(m.left)}`
  put('widget', compact
    ? h('button', { class: 'one', type: 'button', 'aria-label': about, title: about, onclick: open }, h('b', { class: 'day' }, when(m)))
    : h('button', { class: 'all', type: 'button', 'aria-label': about, title: about, onclick: open },
      h('span', { class: 'what' }, h('span', { class: 'name' }, m.name), h('span', { class: `left ${m.left.code}` }, m.sample ? `${t('status.sample')} · ${leftText(m.left)}` : leftText(m.left))),
      h('b', { class: 'day' }, when(m))))
}
const read = async () => { const w = await call('widget'); return () => { W = w; draw() } }
const look = (m) => { compact = m.route?.compact === true; draw() }

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', h('p', { class: 'one empty' }, errorText(e)))) },
  reload: read,
  route: look,
})
// The day turns, and an assistant outside the app says nothing when it changes something.
setInterval(() => { if (!document.hidden) refresh() }, 30000)

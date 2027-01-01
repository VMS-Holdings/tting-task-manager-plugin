// The card on the desktop of tting-os: how much was studied today, what is being timed and the time of this week. A taller card
// has the subjects of the week too, the smallest one only the time of today. Pressing it opens the plugin.
const TOP = 78, ROW = 22
let S = null
let compact = false, active = true, readAt = 0
let shown = ''

/** Seconds of what runs now, by the server's clock and what has passed here since. */
const running = () => S.running ? Math.max(0, S.now - S.running.start + Math.floor((Date.now() - readAt) / 1000)) : 0

function draw() {
  if (!S) return
  const r = S.running, secs = running()
  const today = dur(S.sums.today + (r?.in_today ? secs : 0))
  const row = (color, name, time) => ({ color, name, time })
  const rows = []
  if (!compact) {
    rows.push(r ? { ...row(r.color, nameOf(r), dur(secs)), live: true } : { hint: t(S.empty ? 'widget.empty' : 'timer.idle'), alone: true })
    if (!S.empty) rows.push({ hint: t('sum.week'), time: dur(S.sums.week + (r?.in_week ? secs : 0)) })
    const by = S.sums.week_by.map((w) => ({ ...w }))
    if (r?.in_week) (by.find((w) => w.subject_id === r.subject_id) ?? by[by.push({ subject_id: r.subject_id, secs: 0 }) - 1]).secs += secs
    by.sort((x, y) => y.secs - x.secs)
    for (const w of by.slice(0, Math.max(0, Math.floor((innerHeight - TOP) / ROW)))) {
      const s = S.subjects.find((x) => x.id === w.subject_id)
      rows.push(row(s?.color, nameOf(s), dur(w.secs)))
    }
  }
  // Runs every second while the clock does: the button stays, and with it the focus, until a text is another one.
  const now = JSON.stringify([today, rows, compact])
  if (now === shown) return
  shown = now
  keepFocus(() => put('widget', h('button', { class: 'all' + (compact ? ' compact' : ''), type: 'button', id: 'open', title: t('widget.title'), onclick: () => post({ kind: 'go', route: { screen: 'plugin', key: 'study_timer' } }) },
    h('span', { class: 'today' }, today),
    rows.map((x) => h('span', { class: 'row' + (x.alone ? ' alone' : '') }, x.hint ? h('span', { class: 'what hint' }, x.hint) : [x.live ? h('span', { class: 'live', style: tint(x.color), role: 'img', 'aria-label': t('widget.live') }, svg('clock', 13)) : dot(x.color), h('span', { class: 'what' }, x.name)], x.time && h('b', {}, x.time))))))
}

const read = async () => { const s = await call('state', { days: 1 }); return () => { S = s; readAt = Date.now(); draw() } }
const load = () => read().then((show) => show(), (e) => { if (!S) put('widget', h('p', { class: 'hint' }, errorText(e))) })
const look = (m) => { compact = m.route?.compact === true; draw() }

/** The app does not tell a widget what the person changes in the plugin's own window. */
let peeking = false
async function peek() {
  if (!active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (!S || now.rev !== S.rev || now.today !== S.today) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 3000)
setInterval(() => { if (S?.running && active && !document.hidden) draw() }, 1000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

start({
  init(m) { active = m.active !== false; shown = ''; look(m); load() },
  reload: read,
  route: look,
  active(m) { active = m.active !== false; peek() },
})

// The cards on the desktop of tting-os: `next`, which posts go up next, and `week`, how the week goes on each channel.
const HEAD = 20
const ROW = 26
const TALL = 36
const CHANNEL = 33
/** One cell wide, also when it is higher. */
const narrow = () => innerWidth < 200
/** One cell high: the day stands beside each post instead of above. */
const flat = () => !narrow() && innerHeight < 110
let W = { widget: 'next', compact: false }
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'content_calendar', ...(at && { at }) } })
const all = (cls, title, at, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, 'aria-label': title, onclick: () => open(at) }, children)
const words = (...lines) => all('words', lines.join('. '), '', lines.map((x) => h('span', {}, x)))
const head = (text, side) => h('p', { class: 'head' }, h('span', { class: 'cut' }, text), side && !narrow() && h('span', { class: 'side' }, side))

const textOf = (p) => p.text.trim().replace(/\s+/g, ' ') || t('post.empty_text')
const shortDay = (date) => relDay(date) ?? say_(date, { month: 'short', day: 'numeric' })
const iconOf = (p, size) => { const c = channelOf(p.channels[0]); return c && serviceIcon(c.service, size) }
const placeOf = (p) => `schedule/list/queue/posts-${p.id}`
/** Posts whose time has come first, then the others by day. */
function next() {
  if (!S.started) return words(t('widget.start'))
  if (!S.next.length) return words(t('sched.queue_empty'), ...(S.drafts ? [t('widget.drafts', { n: S.drafts })] : []))
  const [first] = S.next
  if (W.compact) return S.due ? all('compact due', `${t('sched.due')}: ${textOf(first)}`, 'schedule/list/queue', h('strong', {}, comma(S.due)), h('span', { class: 'two' }, t('sched.due')))
    : all('compact', `${whenText(first.date, first.time)} ${textOf(first)}`, placeOf(first), h('span', {}, iconOf(first, 18)), h('strong', { class: 'long' }, first.date === S.today ? timeText(first.time) : shortDay(first.date)), h('span', { class: 'two' }, textOf(first)))
  const high = narrow() ? TALL : ROW, line = flat() ? 0 : HEAD, out = []
  let left = innerHeight, group = null
  for (const p of S.next) {
    const key = p.due ? 'due' : p.date
    left -= high + (key === group ? 0 : line)
    if (left < 0 && group) break
    if (key !== group && line) out.push(head(p.due ? t('sched.due') : shortDay(p.date), !group && t('side.upcoming', { n: S.scheduled })))
    group = key
    const other = p.date !== S.today, at = p.due && flat() ? t('sched.due') : p.due && other ? shortDay(p.date) : flat() && other ? t('when.at', { date: shortDay(p.date), time: timeText(p.time) }) : timeText(p.time), said = `${whenText(p.date, p.time)} · ${channelOf(p.channels[0])?.name ?? ''} · ${textOf(p)}`
    out.push(h('button', { class: `row${p.due ? ' due' : ''}`, type: 'button', 'data-id': `post-${p.id}`, title: said, 'aria-label': `${p.due ? `${t('look.due')}: ` : ''}${said}`, style: `height:${high}px`, onclick: () => open(placeOf(p)) },
      iconOf(p, 18), h('span', { class: 'what' }, h('span', { class: 'cut' }, textOf(p)), h('span', { class: 'at' }, at))))
  }
  return out
}

function week() {
  const goals = S.channels.filter((c) => c.goal > 0), sum = (list, of) => list.reduce((n, c) => n + of(c), 0)
  if (!S.channels.length) return words(t('widget.start'))
  const shown = S.channels.filter((c) => c.goal > 0 || c.week.posted || c.week.scheduled)
  const said = S.streak ? [S.streak.weeks > 0 && t('sched.streak', { n: S.streak.weeks }), t(`sched.streak_${S.streak.state}`)].filter(Boolean).join(' · ') : t('sched.streak_risk')
  if (!shown.length) return words(said)
  if (W.compact) {
    // What goes over the goal of one channel does not make up for another.
    const done = goals.length ? sum(goals, (c) => Math.min(c.week.posted, c.goal)) : sum(S.channels, (c) => c.week.posted), goal = sum(goals, (c) => c.goal)
    const label = t(goals.length ? 'widget.goal' : 'widget.posted'), big = goals.length ? `${comma(done)}/${comma(goal)}` : comma(done)
    return all('compact', `${label}: ${big}`, '', h('strong', {}, big), h('span', { class: 'two' }, label))
  }
  const n = Math.max(1, Math.floor((innerHeight - HEAD) / CHANNEL))
  return [head(said, shown.length > n && `+${comma(shown.length - n)}`), shown.slice(0, n).map((c) => {
    const about = [c.name, c.goal > 0 && t('side.goal', { done: c.week.posted, goal: c.goal }), goalLine(c), c.paused && t('channel.paused_mark')].filter(Boolean).join(' · ')
    return h('button', { class: 'row', type: 'button', 'data-id': `channel-${c.id}`, title: about, 'aria-label': about, style: `height:${CHANNEL}px`, onclick: () => open(`channel-${c.id}/queue`) },
      serviceIcon(c.service, 22, { off: c.paused }), h('span', { class: 'channel' }, h('span', { class: 'pair' }, h('span', { class: 'cut' }, c.name), h('span', { class: 'at' }, c.goal > 0 ? `${comma(c.week.posted)}/${comma(c.goal)}` : comma(c.week.posted))),
        c.goal > 0 ? goalBar(c) : !narrow() && h('span', { class: 'at cut' }, goalLine(c))))
  })]
}

function draw() { if (S) put('widget', W.widget === 'week' ? week() : next()) }
const read = async () => { const s = await call('glance'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** Right after the app has started, the plugin's server may not answer yet. What is drawn stays when it cannot be read just then. */
let retry
function load() {
  clearTimeout(retry)
  return read().then((show) => show(), (e) => { if (!S) put('widget', words(errorText(e))); retry = setTimeout(load, 3000) })
}
/** The app tells a widget neither what the person changes in the plugin's window nor that the time of a post has come. */
async function peek() {
  if (!S || document.hidden) return
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today || S.next.some((p) => !p.due && p.at <= Date.now())) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

start({
  init(m) { look(m); load() },
  reload: read,
  route: look,
})

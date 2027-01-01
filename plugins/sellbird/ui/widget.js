// The card on the desktop of tting-os: how many emails wait for a yes, how many conversations need the person, and whether Sellbird is
// at work. The smallest one only has the sum. Pressing it opens the plugin.
let S = null
let compact = false, active = true

function draw() {
  if (!S) return
  const on = S.phase === 'on'
  const one = (n, text) => h('span', { class: 'one' }, h('b', {}, comma(n ?? 0)), h('span', {}, text))
  const busy = ['installing', 'starting', 'stopping'].includes(S.phase)
  const inside = compact
    ? [on ? h('b', {}, comma((S.emails ?? 0) + (S.replies ?? 0))) : busy ? spin() : h('b', { class: 'word' }, t('widget.off'))]
    : on ? [h('span', { class: 'counts' }, one(S.emails, t('widget.emails')), one(S.replies, t('widget.replies'))), h('span', { class: 'state' }, t(S.paused ? 'widget.paused' : S.running ? 'work.on' : 'work.off'))]
      : [h('span', { class: 'state alone' }, t(busy ? `phase.${S.phase}` : S.installed ? 'off.title' : 'widget.empty'))]
  put('widget', h('button', { class: 'all' + (compact ? ' compact' : ''), type: 'button', id: 'open', title: t('widget.title'), 'aria-label': compact ? `${t('widget.title')} ${busy ? t(`phase.${S.phase}`) : inside[0].textContent}` : null, onclick: () => post({ kind: 'go', route: { screen: 'plugin', key: 'sellbird' } }) }, inside))
}

const read = async () => { const s = await call('waits'); return () => { S = s; draw() } }
/** What is there stays when it cannot be read again. */
async function reload() {
  try { return await read() } catch (e) { return () => { if (!S) put('widget', h('p', { class: 'bad' }, failText(e))) } }
}
const look = (m) => { compact = m.route?.compact === true; draw() }

/** The app does not tell a widget what the person changes in the plugin's own window. */
let peeking = false
async function peek() {
  if (!active || document.hidden || peeking) return
  peeking = true
  try {
    if (!S || (await call('rev')).rev !== S.rev) await refresh()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)

start({
  init(m) { active = m.active !== false; look(m); refresh() },
  reload,
  route: look,
  active(m) { active = m.active !== false; peek() },
})

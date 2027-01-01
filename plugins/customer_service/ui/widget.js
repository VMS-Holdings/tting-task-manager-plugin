// The card on the desktop of tting-os: how many inquiries wait for an answer, and what else needs a look. Only counts, never a
// customer or what they wrote, since others can see the desktop. Pressing it opens the plugin.
let S = null
let compact = false, active = true

function draw() {
  if (!S) return
  const line = (key, n, cls = '') => h('span', { class: 'line ' + (n ? cls : '') }, h('span', {}, t('widget.' + key)), h('b', {}, comma(n)))
  drawAround(() => put('widget', h('button', { class: 'all' + (compact ? ' compact' : ''), type: 'button', id: 'open', title: t('widget.title'), onclick: () => post({ kind: 'go', route: { screen: 'plugin', key: 'customer_service' } }) },
    !S.tickets && !S.alerts && !compact ? h('span', { class: 'hint' }, t('widget.empty')) : [
      h('span', { class: 'main' }, h('b', { class: 'big' }, comma(S.reply)), h('span', { class: 'label' }, t('widget.reply'))),
      !compact && h('span', { class: 'lines' }, line('wait', S.wait), line('late', S.late, 'late'), line('alerts', S.alerts))])))
}

/** What was there stays when it cannot be read again. */
async function read() {
  try { const s = await call('cx.glance'); return () => { S = s; draw() } }
  catch (e) { return () => { if (!S) put('widget', h('p', { class: 'hint' }, errorText(e))) } }
}
const look = (m) => { compact = m.route?.compact === true; draw() }

/** The app does not tell a widget what the person changes in the plugin's own window, nor what the help desks bring in. */
let peeking = false
async function peek() {
  if (!active || document.hidden || peeking) return
  if (!S) return refresh()
  peeking = true
  // `cx.rev` is the same counts as one text.
  try { if (await call('cx.rev') !== JSON.stringify(S)) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
document.addEventListener('visibilitychange', peek)

let peeks = null
start({
  init(m) { active = m.active !== false; look(m); refresh(); peeks ??= setInterval(peek, 3000) },
  reload: read,
  route: look,
  active(m) { active = m.active !== false; peek() },
})

// The card on the desktop of tting-os: the newest own reels with their views, shares and saves, as many as fit. The smallest card has
// only the views of the newest one. Pressing it opens the plugin.
let S = null
let compact = false, active = true, readAt = 0

// Pictures in place of words: in some languages "shares" and "saves" alone fill the line.
Object.assign(ICONS, {
  views: '<path d="M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0"/><circle cx="12" cy="12" r="3"/>',
  shares: '<path d="M14.54 21.69a.5.5 0 0 0 .94-.03l6.5-19a.5.5 0 0 0-.64-.63l-19 6.5a.5.5 0 0 0-.02.93l7.93 3.18a2 2 0 0 1 1.11 1.11z"/><path d="m21.85 2.15-10.94 10.94"/>',
  saves: '<path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z"/>',
})
const figure = (r, key) => r[key] != null && h('span', { class: 'fig', title: t('field.' + key) }, h('span', { role: 'img', 'aria-label': t('field.' + key) }, svg(key, 13)), count(r[key]))
const numbers = (r) => r.views == null && r.score == null ? (r.hours_left ? t('trials.waiting', { n: r.hours_left }) : t('trials.no_numbers')) : ['views', 'shares', 'saves'].map((key) => figure(r, key))

function draw() {
  if (!S) return
  const all = [...S.reels].sort((a, b) => b.posted_at - a.posted_at || b.id - a.id), first = all[0]
  const row = (r) => h('span', { class: 'row', 'data-id': r.id }, h('span', { class: 'line' }, h('b', {}, r.name || t('reels.no_name')), r.trial && tag(t('reels.trial'))), h('span', { class: 'nums' }, numbers(r)))
  const small = () => first ? [h('b', { class: 'big' }, count(first.views)), h('span', { class: 'nums' }, t('field.views'))] : h('span', { class: 'hint' }, t('widget.empty_short'))
  drawAround(() => put('widget', h('button', { class: 'all' + (compact ? ' compact' : ''), type: 'button', id: 'open', title: t('widget.title'), onclick: () => post({ kind: 'go', route: { screen: 'plugin', key: 'marketing' } }) },
    compact ? small() : all.length ? all.slice(0, Math.max(1, Math.floor((innerHeight - 4) / (innerWidth > 160 ? 40 : 56)))).map(row) : h('span', { class: 'hint' }, t('widget.empty')))))
}

/** What was there stays when it cannot be read again. */
async function read() {
  try { const s = await call('state'); return () => { S = s; readAt = Date.now(); draw() } }
  catch (e) { return () => { if (!S) put('widget', h('p', { class: 'hint' }, errorText(e))) } }
}
const look = (m) => { compact = m.route?.compact === true; draw() }

/** The app does not tell a widget what the person changes in the plugin's own window. The hours left pass without a change. */
let peeking = false
async function peek() {
  if (!active || document.hidden || peeking) return
  if (!S) return refresh()
  peeking = true
  try { if ((await call('rev')).rev !== S.rev || Date.now() - readAt > 600_000) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

let peeks = null
start({
  init(m) { active = m.active !== false; look(m); refresh(); peeks ??= setInterval(peek, 3000) },
  reload: read,
  route: look,
  active(m) { active = m.active !== false; peek() },
})

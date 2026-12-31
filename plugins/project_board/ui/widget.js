// The card on the desktop of tting-os: how far each project is and when it will end, the one looked at last first.
const ROW = 58
/** One cell wide: the name has a line of its own, and so has each fact. */
const NARROW = 80
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'project_board' } })
const day = (iso) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', month: 'short', day: 'numeric' }).format(Date.parse(iso))
const gap = (n) => n == null ? null : n > 0 ? t('gap.late', { n }) : n < 0 ? t('gap.early', { n: -n }) : t('gap.fit')

/** Short words under the bar. What makes a project late comes first. */
function facts(p) {
  if (!p.total) return [[t('widget.no_tasks')]]
  if (p.allDone) return [[t('status.all_done')]]
  const some = [p.late > 0 && [t('status.late', { n: p.late }), true], p.finish && [t('draft.finish', { day: day(p.finish) }), p.gap > 0]].filter(Boolean)
  return some.length ? some : [[t('status.done_of', { done: p.done, total: p.total })]]
}
function row(p) {
  const percent = `${comma(p.percent)}%`, words = facts(p), said = [p.name, percent, ...words.map(([w]) => w), !p.allDone && p.finish && gap(p.gap)].filter(Boolean).join(', ')
  if (compact) return h('button', { class: 'one', type: 'button', title: said, 'aria-label': said, onclick: open }, h('b', {}, percent), h('span', { class: p.late ? 'late' : null }, p.late ? t('status.late', { n: p.late }) : p.name))
  return h('button', { class: 'row', type: 'button', 'data-id': p.id, title: said, 'aria-label': said, onclick: open },
    h('span', { class: 'name' }, p.name), h('b', {}, percent),
    h('span', { class: 'bar' }, h('i', { style: `width:${p.percent}%` })),
    h('span', { class: 'facts' }, words.map(([w, late]) => h('span', { class: late ? 'late' : null }, w))))
}
function draw() {
  if (!S) return
  if (!S.projects.length) return put('widget', h('button', { class: 'empty', type: 'button', title: t('widget.first'), onclick: open }, t(compact ? 'widget.none' : 'widget.first')))
  const seen = S.projects.filter((p) => p.id === S.seen), rest = S.projects.filter((p) => p.id !== S.seen)
  put('widget', [...seen, ...rest].slice(0, compact ? 1 : Math.max(1, Math.floor(innerHeight / (innerWidth <= 200 ? NARROW : ROW)))).map(row))
}
async function look() {
  const s = await call('brief')
  return () => { S = s; draw() }
}
const sized = (m) => { compact = m.route?.compact === true; draw() }

start({
  // It comes again when the language changes: what was shown stays when that reading fails.
  init(m) { sized(m); look().then((show) => show(), (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'empty' }, errorText(e))) }) },
  reload: look,
  route: sized,
})
addEventListener('resize', draw)
// What the person changes in the plugin's own window is told to nobody else.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try { const r = await call('rev'); if (r.rev !== S.rev || r.today !== S.today || r.seen !== S.seen) await refresh() } catch (e) { console.error(e) }
}, 5000)

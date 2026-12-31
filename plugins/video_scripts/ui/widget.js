// The two cards on the desktop of tting-os: `writing` is the script changed last, `next` what was picked to film next.
// The app draws the title and the card. A press opens that place of the plugin.
const EVERY = 3000
const W = { data: null, which: 'writing', compact: false, active: true, asking: false }
const opens = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'video_scripts', at } })
const named = (button) => { button.setAttribute('aria-label', [...button.querySelectorAll('*')].filter((x) => !x.children.length && x.textContent).map((x) => x.textContent).join(', ')); return button }
const card = (cls, at, ...inside) => named(h('button', { class: `card ${cls}`, type: 'button', onclick: opens(at) }, inside))
const bar = (part) => h('span', { class: 'bar', 'aria-hidden': 'true' }, h('i', { style: `width:${Math.round(Math.min(1, Math.max(0, part)) * 100)}%` }))

/** What a job says, and how far it is. Null when nothing is written now. */
function jobOf({ job }) {
  if (!job || job.state === 'done') return null
  if (job.state === 'waiting') return { text: t('widget.waiting'), part: 0 }
  if (['stopped', 'failed'].includes(job.state)) return { text: t('widget.stopped'), part: (job.percent ?? 0) / 100 }
  return { text: t('widget.job', { n: job.percent }), part: job.percent / 100, runs: true }
}
function writing() {
  const s = W.data.writing
  if (!s) return card('empty', 'scripts', h('span', {}, t('widget.nothing')))
  const job = jobOf(s), stage = t(`scripts.stage_${s.stage}`), at = `scripts/${s.id}`
  const written = s.stage === 'script'
  if (W.compact) return card('small', at, h('b', { class: job ? 'words' : '' }, job?.text ?? (written ? s.length : stage)), h('small', {}, t('count.target', { time: s.target })), bar(job?.part ?? s.part))
  return card('writing', at, h('b', { class: 'title' }, s.title), W.data.many && h('small', { class: 'from' }, s.channel),
    h('span', { class: 'facts' }, h('span', { class: job?.runs ? 'runs' : '' }, job?.text ?? stage), !job && h('span', { class: 'time' }, written ? t('widget.length', { now: s.length, target: s.target }) : t('count.target', { time: s.target }))),
    bar(job?.part ?? s.part))
}
const FOOT = 34, LINE = 19, PAD = 12
function next() {
  const { rows, considering, new: fresh } = W.data.next, { many } = W.data
  if (W.compact) return card('small', 'ideas', h('b', { class: 'words' }, t('widget.considering', { n: considering })), h('small', {}, t('widget.new_ideas', { n: fresh })))
  const room = innerHeight - FOOT, tall = (lines) => PAD + LINE * lines + (many ? 16 : 0)
  const lines = rows.length * tall(2) <= room ? 2 : 1
  const shown = rows.slice(0, Math.max(1, Math.floor(room / tall(lines))))
  return h('div', { class: 'next' },
    rows.length ? h('ul', {}, shown.map((r) => h('li', {}, named(h('button', { class: 'idea', type: 'button', 'data-id': r.id, title: r.title, onclick: opens(`ideas/${r.id}`) }, h('span', { class: `title l${lines}` }, r.title), many && h('small', { class: 'from' }, r.channel))))))
      : card('empty', 'ideas', h('span', {}, t('widget.no_next'))),
    named(h('button', { class: 'foot', type: 'button', onclick: opens('ideas') }, h('span', {}, t('widget.new_ideas', { n: fresh })), considering > shown.length && h('span', {}, t('widget.considering', { n: considering })))))
}
const draw = () => { if (W.data) put('widget', W.which === 'next' ? next() : writing()) }
const read = async () => { const data = await call('widget'); return () => { W.data = data; draw() } }
const look = (m) => { W.which = m.route?.widget === 'next' ? 'next' : 'writing'; W.compact = m.route?.compact === true; draw() }
const failed = (e) => { if (!W.data) put('widget', card('empty', '', h('span', {}, errorText(e)))) }
/** The app does not tell a card what the person changes in the window of the plugin. */
async function peek() {
  if (!W.active || document.hidden || W.asking || !LINK.heard) return
  W.asking = true
  try { if ((await call('rev')).rev !== W.data?.rev) await refresh() } catch (e) { failed(e) } finally { W.asking = false }
}
setInterval(peek, EVERY)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', () => drawAround(draw))

start({
  init(m) { W.active = m.active !== false; look(m); read().then((show) => show()).catch(failed) },
  reload: read,
  route: look,
  active(m) { W.active = m.active !== false; peek() },
})

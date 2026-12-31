// The cards on the desktop of tting-os: `work`, what is to do now, `stopped`, the machines that do not run, and `order`, the parts
// to order and by when.
const MORE = 20
/** How long an answer stands when nothing was changed: works get late by themselves. */
const FRESH = 3e5
const RISKS = ['top', 'high', 'medium', 'low', 'none']
let S = null
let W = { widget: 'work', compact: false }
let readAt = 0
/** One cell wide, also when it is higher: what stands beside a name goes below it. */
const narrow = () => innerWidth < 200
const rowHeight = () => narrow() ? 46 : 28
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'equipment_maintenance', at } })
const all = (cls, title, at, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick: () => open(at) }, children)
const words = (text, at) => all('words', text, at, h('span', {}, text))

const dayFirst = (a, b) => b.late - a.late || nullLast(a.due, b.due) || a.created - b.created
/** Each gives the place it opens, its lines, and what to say when there is none. A line: { id, name, side, bad, look, more }. */
const CARDS = {
  work() {
    const asset = (w) => S.assets.find((a) => a.id === w.asset)?.name
    const lines = S.works.filter((w) => ACTIVE.includes(w.status) && !isLater(w)).sort(dayFirst)
    const late = lines.filter((w) => w.late).length
    return { at: 'work', none: S.works.length ? t('work.none_open') : t('work.empty'), short: late > 0 && `${t('work.due_late')} ${comma(late)}`,
      lines: lines.map((w) => ({ id: w.id, name: w.title, side: w.late ? lateText(w) : dueText(w) || t('work_status.' + w.status), bad: w.late, more: [asset(w), t('work_status.' + w.status)] })) }
  },
  stopped() {
    const lines = S.assets.filter((a) => a.state === 'down').sort((a, b) => a.planned - b.planned || a.since - b.since)
    return { at: 'assets', none: S.assets.length ? t('widget.stopped_none') : t('assets.empty'),
      lines: lines.map((a) => ({ id: a.id, name: a.name, side: ago(a.since), look: stateLook(a), more: [stateLook(a)[1], a.reason] })) }
  },
  order() {
    const lines = [...S.order].sort((a, b) => a.order_by.localeCompare(b.order_by) || RISKS.indexOf(a.risk) - RISKS.indexOf(b.risk))
    return { at: 'parts', none: S.parts.length ? t('parts.no_drafts') : t('parts.empty'),
      lines: lines.map((r) => { const p = S.parts.find((x) => x.id === r.part); return { id: r.part, name: p?.name ?? '', side: goodDay(r.order_by), bad: daysFrom(r.order_by) <= 0, more: [r.qty > 0 && qty(r.qty, p?.unit)] } }) }
  },
}
const row = (at) => (x) => h('button', { class: 'row', type: 'button', 'data-id': x.id, title: [x.name, x.side, ...x.more].filter(Boolean).join(' · '), onclick: () => open(`${at}/${x.id}`) },
  x.look && h('i', { class: 'dot ' + x.look[0], role: 'img', 'aria-label': x.look[1] }), h('span', { class: 'name' }, x.name), h('span', { class: x.bad ? 'side bad' : 'side' }, x.side))

function draw() {
  if (!S) return
  const { at, none, short, lines } = CARDS[W.widget]()
  if (!lines.length) return put('widget', words(none, at))
  if (W.compact) return put('widget', all('compact', lines[0].name, at, h('strong', {}, comma(lines.length)), h('span', { class: short ? 'bad' : 'sub' }, short || lines[0].name)))
  const fits = Math.max(1, Math.floor(innerHeight / rowHeight()))
  const n = lines.length <= fits ? fits : Math.max(1, Math.floor((innerHeight - MORE) / rowHeight()))
  put('widget', lines.slice(0, n).map(row(at)), lines.length > n && h('button', { class: 'more', type: 'button', onclick: () => open(at) }, t('card.more', { n: lines.length - n })))
}
async function read() {
  const [s, order] = await Promise.all([call('state'), W.widget === 'order' ? call('suggest') : null])
  return () => { S = { ...s, order: order?.rows ?? [] }; readAt = Date.now(); draw() }
}
const look = (m) => { W = { widget: Object.hasOwn(CARDS, m.route?.widget ?? '') ? m.route.widget : W.widget, compact: m.route?.compact === true }; draw() }
/** The app does not tell a widget what the person changes in the plugin's window. After a failure it reads again. */
async function peek() {
  if (!LINK.heard || document.hidden) return
  try {
    if (!S || Date.now() - readAt > FRESH || (await call('rev')).rev !== S.rev) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (!S) put('widget', words(errorText(e), W.widget === 'stopped' ? 'assets' : W.widget === 'order' ? 'parts' : 'work')) }) },
  reload: read,
  route: look,
})

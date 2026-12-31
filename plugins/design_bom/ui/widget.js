// The cards on the desktop of tting-os: `todo`, what the first screen says to look after, and `soon`, the versions that change within a week.
const MORE = 20
/** One cell wide, also when it is higher. */
const narrow = () => innerWidth < 200
/** The reason stands under the name where there is room, and beside it on a flat card. */
const tall = () => narrow() || innerHeight > 150
let S = null
let W = { widget: 'todo', compact: false }
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'design_bom', ...(at && { at }) } })
const all = (cls, title, onclick, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick }, children)
const words = (text, onclick = () => open()) => all('words', text, onclick, h('span', {}, text))
const change = (from, to) => `${revText(from)} → ${revText(to)}`

/** A warning about a part inside the lot names the part. */
const lotWhy = (w) => w.item && w.why !== 'old' ? t('lot.warn_child', { name: w.item.name, rev: revText(w.rev) }) : warnText(w)

/** The groups of the first screen in its order, with what is late or runs with an old version on top. */
function todoLines() {
  const { lots, pairs, approvals, ready } = S.home
  const of = (group, id, at, name, why, side, red = false) => ({ id: `${group}-${id}`, at, name, why, side, red })
  return [
    ...lots.map((r) => of('lots', r.id, `lots/${r.id}`, `${r.number} ${r.item.name}`, lotWhy(r.warn), r.warn.why === 'old' ? t('status.old') : r.warn.item ? `→ ${revText(r.warn.rev)}` : change(r.rev, r.warn.rev), r.warn.level === 'red')),
    ...pairs.map((p) => of('pairs', `${p.supplier}-${p.item.id}`, `suppliers/${p.supplier}/${p.item.id}`, `${p.supplier_name} ${p.item.name}`, pairWords(p), p.state === 'late' ? t('sup.late', { n: p.days_late }) : p.state === 'old' ? change(p.sent_rev, p.rev) : t(`pair.${p.state}`), p.state === 'late')),
    ...approvals.map((c) => of('approvals', c.id, `changes/${c.id}`, `${c.number} ${c.name}`, `${t('home.approvals')} · ${t('home.items', { n: c.count })}`, t('home.approvals'))),
    ...ready.map((d) => of('ready', d.id, `deliveries/${d.id}`, `${d.supplier.name} ${d.lines[0]?.item.name ?? ''}`, `${t('home.ready')} · ${t('home.items', { n: d.lines.length })}`, t('home.ready'))),
  ].sort((a, b) => b.red - a.red)
}
function soonLines() {
  return S.home.soon.map((r) => {
    const what = r.kind === 'end' ? t('home.last_day', { rev: revText(r.from_rev) }) : change(r.from_rev, r.rev)
    const when = r.day === S.today ? t('common.today') : day(r.day)
    return { id: `${r.kind}-${r.item.id}-${r.day}`, at: `items/${r.item.id}`, name: r.item.name, what, when, side: `${when} · ${what}`, why: [when, what, r.kind === 'open' && t('home.if_approved', { number: r.change?.number ?? '' })].filter(Boolean).join(' · ') }
  })
}
const compactTodo = ([x], n) => all(`compact${x.red ? ' red' : ''}`, `${x.name}: ${x.why}`, () => open(), h('strong', {}, comma(n)), h('span', { class: 'sub wrap' }, t('nav.home')))
const compactSoon = ([x]) => all('compact', `${x.name}: ${x.why}`, () => open(x.at), h('strong', {}, x.when), h('span', { class: 'sub wrap' }, `${x.what} · ${x.name}`))

function card() {
  const soon = W.widget === 'soon', lines = soon ? soonLines() : todoLines()
  if (!lines.length) return words(t(!S.counts.items && !S.counts.changes ? 'widget.empty' : soon ? 'home.soon_none' : 'home.calm'))
  if (W.compact) return soon ? compactSoon(lines) : compactTodo(lines, lines.length)
  const two = tall(), height = two ? 44 : 32
  const fits = Math.max(1, Math.floor(innerHeight / height))
  const n = lines.length <= fits ? fits : Math.max(1, Math.floor((innerHeight - MORE) / height))
  const row = (x) => h('button', { class: `row${two ? ' two' : ''}`, type: 'button', 'data-id': x.id, title: `${x.name}: ${x.why}`, onclick: () => open(x.at) },
    h('span', {}, x.name), h('span', { class: x.red ? 'warn' : 'sub' }, two && !narrow() ? x.why : x.side))
  return [lines.slice(0, n).map(row), lines.length > n && h('p', { class: 'more' }, t('card.more', { n: lines.length - n }))]
}

function draw() {
  if (!S) return
  byId('widget').classList.toggle('narrow', narrow())
  put('widget', card())
}
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** The app tells a widget neither what the person changes in the plugin's window nor that a new day began. After a failure it reads again. */
async function peek() {
  if (!LINK.heard || document.hidden) return
  try { if (!S || (await call('rev')).rev !== S.rev || dayOf(Date.now()) !== S.today) refresh() } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

start({
  // `init` comes again with another language: what is drawn stays when it cannot be read just then.
  init(m) { look(m); read().then((show) => show(), (e) => { if (!S) put('widget', words(errorText(e))) }) },
  reload: read,
  route: look,
})

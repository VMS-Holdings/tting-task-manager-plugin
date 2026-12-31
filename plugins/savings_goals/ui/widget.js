// The cards on the desktop of tting-os: `month`, what this month still takes, and `progress`, how full each goal is.
const GOAL = 39
/** Below this width a name and its amount stand under each other. */
const NARROW = 200
/** From this width on there is room for the amounts beside the percentage. */
const AMOUNTS = 400
let S = null
let W = { widget: 'month', compact: false }
const open = (id) => post({ kind: 'go', route: { screen: 'plugin', key: 'savings_goals', at: id == null ? 'goals' : `goals/${id}` } })
const head = (title, ...children) => h('button', { class: 'head alone', type: 'button', title, onclick: () => open() }, children)
const amount = (n, tag = 'span') => h(tag, { class: 'amount', 'data-short': money(n, true) }, money(n))
const pair = (name, ...value) => h('span', { class: 'pair' }, h('span', {}, name), value)

/** An amount without room is written short, and the large one also smaller. */
function fit() {
  const tight = (el) => el.scrollWidth > el.clientWidth
  for (const el of document.querySelectorAll('.amount')) if (tight(el)) el.textContent = el.dataset.short
  const large = document.querySelector('strong')
  for (let size = 26; large && tight(large) && size > 14;) large.style.fontSize = `${--size}px`
}

function month() {
  const told = S.more ? amount(S.more, 'strong') : h('span', { class: 'said' }, S.late ? t('widget.late', { n: S.late }) : t('list.ok'))
  if (W.compact) return head(money(S.more), told)
  const lines = [
    S.more > 0 && S.late > 0 && h('span', { class: 'warn' }, t('widget.late_out', { n: S.late })),
    S.pool > 0 && h('span', { class: 'sub' }, pair(t('sum.pool'), amount(S.pool))),
  ].filter(Boolean)
  const top = head(null, told, lines)
  top.classList.remove('alone')
  put('widget', top)
  const room = Math.floor((innerHeight - top.offsetHeight - 6) / (innerWidth < NARROW ? 40 : 28))
  const goals = S.goals.filter((g) => g.more > 0).slice(0, Math.max(0, room))
  if (!goals.length) { top.classList.add('alone'); return top }
  return [top, h('div', { class: 'rows' }, goals.map((g) =>
    h('button', { class: 'need', type: 'button', 'data-id': g.id, title: g.name, onclick: () => open(g.id) }, pair(g.name, amount(g.more)))))]
}

function progress() {
  const [first] = S.goals
  if (W.compact) return head(stateText(first), h('strong', {}, percent(first.percent)), h('span', { class: 'name' }, first.name))
  const goals = S.goals.slice(0, Math.max(1, Math.floor(innerHeight / GOAL)))
  return [
    goals.map((g) => h('button', { class: 'goal', type: 'button', 'data-id': g.id, title: `${g.name}: ${stateText(g)}`, onclick: () => open(g.id) },
      pair(g.name, h('span', {}, innerWidth >= AMOUNTS && h('span', { class: 'sub' }, t('list.held_of', { held: money(g.held), target: money(g.target) })), h('b', {}, percent(g.percent)))),
      h('span', { class: 'track', 'aria-hidden': 'true' }, h('i', { style: `width:${g.percent}%` })))),
    innerHeight - goals.length * GOAL >= 40 && h('div', { class: 'total' }, pair(t('sum.saved'), amount(S.saved, 'b'))),
  ]
}

function draw() {
  if (!S) return
  document.body.classList.toggle('compact', W.compact)
  if (!S.goals.length) return put('widget', head(null, h('span', { class: 'none' }, t(W.compact ? 'widget.none' : 'write.none_yet'))))
  put('widget', W.widget === 'progress' ? progress() : month())
  fit()
}
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window, and a new month: the app tells a widget of neither. A first read that failed is tried again. */
async function peek() {
  if (document.hidden) return
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.month !== S.month) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => S || put('widget', head(null, h('span', { class: 'none' }, errorText(e))))) },
  reload: read,
  route: look,
})

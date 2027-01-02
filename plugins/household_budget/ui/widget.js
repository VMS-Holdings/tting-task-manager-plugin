// The cards on the desktop of tting-os: `month`, what is left of this month's budget, and `budgets`, which category is nearly out.
/** Below this width a name and its amount stand under each other. */
const NARROW = 200
const LINE = 18
let S = null
let W = { widget: 'month', compact: false }
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'household_budget' } })
const all = (...children) => h('button', { class: 'all', type: 'button', onclick: open }, children)
const only = (key) => all(h('span', { class: 'wrap sub' }, t(key)))
/** A text with an amount in it. `write` gets how to write the amount: in full, and short when that is too wide. */
const sized = (tag, cls, write) => h(tag, { class: cls, title: write(), 'data-short': write(SHORT) }, write())
const track = (b) => h('span', { class: 'track', 'aria-hidden': 'true' }, h('i', { style: `width:${Math.min(100, b.percent)}%` }))
const pair = (name, write, cls = '') => h('span', { class: `pair ${cls}` }, h('span', { class: 'wide sub' }, name), sized('span', 'wide', write))
/** What is left of a budget, or what went over it. */
const amount = (b) => sized('strong', b.over ? 'bad' : '', (how) => money(Math.abs(b.left), how))

function month() {
  const m = S.month, total = m.bars.find((b) => b.target === 'total')
  const name = total ? t(total.over ? 'widget.over' : 'widget.left') : t('sum.spend')
  const large = total ? amount(total) : sized('strong', '', (how) => money(m.spend, how))
  if (W.compact) return all(h('span', { class: 'wrap sub' }, name), large)
  const daily = m.a_day != null
  const line = (how) => !total ? compareText(m.compare, how) : daily ? aDayText(m, how) : t('budget.of', { spent: money(total.spent, how), budget: money(total.budget, how) })
  const card = all(h('span', { class: 'sub' }, name), large, total && track(total), sized('span', 'wrap', line),
    total && daily && pair(t('sum.spend'), (how) => money(m.spend, how)),
    pair(t('sum.income'), (how) => money(m.income, how)),
    m.forecast != null && pair(t('sum.forecast'), (how) => money(m.forecast, how)))
  if (total?.over) card.classList.add('over')
  return card
}

/** The server gives the most used first. */
function budgets() {
  const rows = S.month.bars.filter((b) => b.target !== 'total'), [first] = rows
  if (!first) return only('widget.no_budgets')
  if (W.compact) return all(h('span', { class: 'wide sub' }, catName(first.target)), amount(first), h('span', { class: 'wrap sub' }, t(first.over ? 'widget.over' : 'widget.left')))
  const high = innerWidth < NARROW ? 58 : 43
  return rows.slice(0, Math.max(1, Math.floor(innerHeight / high))).map((b) =>
    h('button', { class: `budget${b.over ? ' over' : ''}`, type: 'button', 'data-id': b.target, title: `${catName(b.target)}: ${leftText(b)}`, onclick: open },
      h('span', { class: 'pair' }, h('span', { class: 'wide' }, catName(b.target)), sized('span', 'wide state', (how) => leftText(b, how))), track(b)))
}

/** The large amount gets smaller before it is written short. What still has no room: the last lines go. */
function fit() {
  const place = byId('widget'), find = (of) => [...place.querySelectorAll(of)]
  const tight = (el) => el.scrollWidth > el.clientWidth || (el.parentElement.matches('.pair') && el.parentElement.scrollWidth > el.parentElement.clientWidth)
  const smaller = (el, to) => { for (let size = parseFloat(getComputedStyle(el).fontSize); tight(el) && size > to;) el.style.fontSize = `${--size}px` }
  const short = (el) => { el.textContent = el.dataset.short; el.style.fontSize = '' }
  for (const el of find('strong')) { smaller(el, 20); if (tight(el)) { short(el); smaller(el, 14) } }
  for (const el of find('span.wide[data-short]')) if (tight(el)) { short(el); smaller(el, 11) }
  const [line] = find('.wrap[data-short]'), over = () => place.scrollHeight > innerHeight
  if (line?.offsetHeight > 2 * LINE) short(line)
  while (over() && find('.all > .pair').length) find('.all > .pair').at(-1).remove()
  if (line && over()) short(line)
}
function draw() {
  if (!S) return
  document.body.classList.toggle('compact', W.compact)
  put('widget', S.empty ? only('widget.empty') : W.widget === 'budgets' ? budgets() : month())
  fit()
}
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. A first read that failed is tried again. */
async function peek() {
  if (document.hidden) return
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => S || put('widget', all(h('span', { class: 'wrap sub' }, errorText(e))))) },
  reload: read,
  route: look,
})

// The cards on the desktop of tting-os: `month`, what subscriptions come to a month, and `next`, what is charged in the next 30 days.
const NARROW = 200
let S = null
let W = { widget: 'month', compact: false }
const open = (at) => () => post({ kind: 'go', route: { screen: 'plugin', key: 'subscriptions', at } })
const all = (at, ...children) => h('button', { class: 'all', type: 'button', onclick: open(at) }, children)
const only = (at, text) => all(at, h('span', { class: 'wrap sub' }, text))
const sized = (tag, cls, write) => h(tag, { class: cls, title: write(), 'data-short': write(SHORT) }, write())
const pair = (name, write) => h('span', { class: 'pair' }, h('span', { class: 'wide sub' }, name), sized('span', 'wide', write))

function month() {
  const s = S.top, missing = s.no_rate > 0 && t('top.no_rate', { n: s.no_rate })
  // Nothing can be added up: 0 would be wrong.
  if (missing && !s.month) return only('list', missing)
  const large = sized('strong', '', (how) => money(s.month, S.currency, how))
  if (W.compact) return all('list', h('span', { class: 'wrap sub' }, t('top.month')), large)
  return all('list', h('span', { class: 'sub' }, t('top.month')), large,
    missing && h('span', { class: 'wrap sub' }, missing),
    pair(t('top.week'), (how) => money(s.week.sum, S.currency, how)),
    pair(t('due.left'), (how) => money(S.due.left.sum, S.currency, how)),
    pair(t('top.year'), (how) => money(s.year, S.currency, how)),
    s.trial_month != null && sized('span', 'wrap sub last', (how) => t('top.trial', { amount: money(s.trial_month, S.currency, how) })))
}

function next() {
  const [first] = S.due.list
  if (!first) return only('due', t('due.none30'))
  const when = (x) => inDays(Math.round((dateOf(x.date) - dateOf(S.today)) / 864e5))
  const amount = (x) => (how) => money(x.amount, x.currency, how)
  if (W.compact) return all('due', h('span', { class: 'wide sub' }, first.name), sized('strong', '', amount(first)), h('span', { class: 'wide sub' }, when(first)))
  const narrow = innerWidth < NARROW, high = narrow ? 58 : 43
  return S.due.list.slice(0, Math.max(1, Math.floor(innerHeight / high))).map((x) => {
    const more = x.after_trial ? t(narrow ? 'list.trial' : 'due.after_trial') : S.subs.find((s) => s.id === x.id)?.status === 'to_cancel' && t('list.to_cancel')
    return h('button', { class: 'pay', type: 'button', 'data-id': `${x.id}:${x.date}`, title: `${x.name}: ${amount(x)()}, ${dayText(x.date)}`, onclick: open('due') },
      h('span', { class: 'pair' }, h('span', { class: 'wide' }, x.name), sized('span', 'wide much', amount(x))),
      h('span', { class: 'wide sub' }, [when(x), more].filter(Boolean).join(' · ')))
  })
}

/** The large amount gets smaller before it is written short. What still has no room: the last lines go. */
function fit() {
  const place = byId('widget'), find = (of) => [...place.querySelectorAll(of)]
  const tight = (el) => el.scrollWidth > el.clientWidth || (el.parentElement.matches('.pair') && el.parentElement.scrollWidth > el.parentElement.clientWidth)
  const smaller = (el, to) => { for (let size = parseFloat(getComputedStyle(el).fontSize); tight(el) && size > to;) el.style.fontSize = `${--size}px` }
  const short = (el) => { el.textContent = el.dataset.short; el.style.fontSize = '' }
  for (const el of find('strong')) { smaller(el, 20); if (tight(el)) { short(el); smaller(el, 14) } }
  for (const el of find('span.wide[data-short]')) if (tight(el)) { short(el); smaller(el, 11) }
  const over = () => place.scrollHeight > innerHeight
  while (over() && find('.all > .pair, .all > .last').length) find('.all > .pair, .all > .last').at(-1).remove()
}
function draw() {
  if (!S) return
  document.body.classList.toggle('compact', W.compact)
  put('widget', S.empty ? only('list', t('widget.empty')) : W.widget === 'next' ? next() : month())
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
  init(m) { look(m); read().then((show) => show(), (e) => S || put('widget', only('list', errorText(e)))) },
  reload: read,
  route: look,
})

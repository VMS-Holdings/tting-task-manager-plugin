// The cards on the desktop of tting-os: `unpaid`, how much is still to come in and how much of it is late, and `care`, whom to look
// after and what is due next.
const LINE = 18
let S = null
let W = { widget: 'unpaid', compact: false }
/** One cell wide, also when it is higher. */
const narrow = () => innerWidth < 200
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'quotes_invoices', ...(at && { at }) } })
const all = (at, ...children) => h('button', { class: 'all', type: 'button', onclick: () => open(at) }, children)
const words = (text) => all('', h('span', { class: 'wrap sub' }, text))
/** An amount, and how it is written when it has no room. `write` gets how. */
const sized = (tag, cls, write) => h(tag, { class: cls, title: write(), 'data-short': write(SHORT) }, write())
const pair = (name, write, cls = '') => h('span', { class: `pair ${cls}` }, h('span', { class: 'sub' }, name), sized('span', 'one', write))
const some = (v) => Number(v) > 0

function unpaid() {
  const there = S.money.filter((m) => some(m.total)), [first, ...others] = there
  if (!first) return words(t('aging.none'))
  const large = sized('strong', '', (how) => money(first.total, first.currency, how))
  const sum = (rows, key) => (how) => rows.filter((m) => some(m[key])).map((m) => money(m[key], m.currency, how)).join(' · ')
  const late = there.some((m) => some(m.overdue))
  const more = others.length > 0 && sized('span', 'one sub', (how) => `+ ${sum(others, 'total')(how)}`)
  const share = Math.min(100, (Number(first.overdue) / Number(first.total)) * 100)
  if (W.compact) return all('aging.contacts', large, late ? h('span', { class: 'wrap late' }, t('list.overdue'), ' ', sized('span', '', sum(there, 'overdue'))) : more || h('span', { class: 'wrap sub' }, t('sums.total')))
  return all('aging.contacts', large, more, innerHeight > 150 && some(first.overdue) && h('span', { class: 'track', 'aria-hidden': 'true' }, h('i', { style: `width:${share}%` })),
    late && pair(t('list.overdue'), sum(there, 'overdue'), 'late'),
    there.some((m) => some(m.today)) && pair(t('state.due_today'), sum(there, 'today')),
    there.some((m) => some(m.soon30)) && pair(t('list.soon30'), sum(there, 'soon30')),
    first.average_days != null && h('span', { class: 'pair' }, h('span', { class: 'sub' }, t('list.average')), h('span', { class: 'one' }, t('list.average_days', { n: first.average_days }))))
}

const lines = () => [
  ...S.care.map((r) => ({ id: r.key, at: r.doc_id ? `${String(r.key).startsWith('quote') ? 'quote' : 'invoice'}/${r.doc_id}` : `contacts/${r.contact_id}`, name: r.title, why: r.why, amount: r.amount, currency: r.currency, late: r.act === 'remind' })),
  ...S.soon.map((r) => ({ id: `soon:${r.id}`, at: `invoice/${r.id}`, name: r.contact || r.number, why: r.due === S.today ? t('state.due_today') : t('pay.due', { date: dayShort(r.due) }), amount: r.balance, currency: r.currency })),
]
function care() {
  const rows = lines(), [first] = rows
  if (!first) return words(t('widget.calm'))
  const amount = (r, tag, cls = '') => sized(tag, cls, (how) => money(r.amount, r.currency, how))
  if (W.compact) return all(first.at, h('span', { class: 'wrap name', title: `${first.name}: ${first.why}` }, first.name), amount(first, 'span', `one${first.late ? ' late' : ' sub'}`))
  return rows.slice(0, Math.max(1, Math.floor(innerHeight / 43))).map((r) => h('button', { class: 'row', type: 'button', 'data-id': r.id, title: `${r.name}: ${r.why}`, onclick: () => open(r.at) },
    narrow() ? [h('b', {}, r.name), amount(r, 'span', `one${r.late ? ' late' : ' sub'}`)] : [h('span', { class: 'pair' }, h('b', {}, r.name), amount(r, 'span', 'one')), h('span', { class: `why ${r.late ? 'late' : 'sub'}` }, r.why)]))
}

/** The large amount gets smaller before it is written short. What still has no room: the last lines go. */
function fit() {
  const place = byId('widget'), find = (of) => [...place.querySelectorAll(of)]
  const tight = (el) => el.scrollWidth > el.clientWidth || (el.parentElement.matches('.pair') && el.parentElement.scrollWidth > el.parentElement.clientWidth)
  const smaller = (el, to) => { for (let size = parseFloat(getComputedStyle(el).fontSize); tight(el) && size > to;) el.style.fontSize = `${--size}px` }
  const short = (el) => { el.textContent = el.dataset.short; el.style.fontSize = '' }
  for (const el of find('strong')) { smaller(el, 18); if (el.dataset.short && tight(el)) { short(el); smaller(el, 14) } }
  for (const el of find('.one, .why')) if (tight(el)) { if (el.dataset.short) short(el); smaller(el, 11) }
  for (const el of find('.wrap')) if (el.offsetHeight > 2 * LINE) el.querySelectorAll('[data-short]').forEach(short)
  const full = () => find('.all > *').at(-1).getBoundingClientRect().bottom - find('.all > *')[0].getBoundingClientRect().top + 8
  while (find('.all > .pair').length && full() > innerHeight) find('.all > .pair').at(-1).remove()
}
function draw() {
  if (!S) return
  document.body.classList.toggle('compact', W.compact)
  put('widget', S.empty ? words(t(W.compact ? 'home.recent_none' : 'widget.empty')) : W.widget === 'care' ? care() : unpaid())
  fit()
}
const read = async () => { const s = await call('glance'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** The app tells a widget neither what the person changes in the plugin's window nor that a new day began. A first read that failed is tried again. */
async function peek() {
  if (!LINK.heard || document.hidden) return
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

start({
  // `init` comes again with another language: what is drawn stays when it cannot be read just then.
  init(m) { look(m); read().then((show) => show(), (e) => S || put('widget', words(errorText(e)))) },
  reload: read,
  route: look,
})

// The cards on the desktop of tting-os: `refund`, what comes back or is left to pay, and `left`, the to-dos and papers still open.
const MORE = 20
/** Above this many letters an amount does not fit in two cells. */
const WIDE = 16
/** One cell wide, also when it is higher: amounts are written short, and what stands beside a name goes below it. */
const narrow = () => innerWidth < 200
const rowHeight = () => narrow() ? 46 : 32
let S = null
let W = { widget: 'refund', compact: false }
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'tax_refund', ...(at && { at }) } })
const all = (cls, title, onclick, ...children) => h('button', { class: `all ${cls}`, type: 'button', title, onclick }, children)
const words = (text, onclick = () => open()) => all('words', text, onclick, h('span', {}, text))

function refund() {
  const r = S.result
  if (!r || r.kind === 'no_income') return words(t('sum.need_income'))
  if (r.kind === 'zero') return words(t('sum.zero'))
  const label = t('sum.' + r.kind), full = shown(r.amount), title = `${label} ${full}`
  if (W.compact) return all('compact', title, () => open(), h('strong', {}, brief(r.amount)), h('span', { class: 'sub wrap' }, label))
  const amount = narrow() ? brief : shown
  const line = ([key, n]) => h('span', { class: 'line' }, h('span', { class: 'sub' }, t('sum.' + key)), h('span', {}, n == null ? t('common.unknown') : amount(n)))
  const warn = r.kind === 'tax_only' ? t('sum.need_held', { name: r.need_held.join(', ') }) : r.side_expense_missing && t('sum.side_expense_missing')
  // The heights of widget.css: the label and the amount, then the bar, then the warning, then what still fits of the sums.
  let room = innerHeight - 50
  const take = (height) => room >= height && (room -= height, true)
  const bar = r.kind !== 'tax_only' && !S.hide && take(16), warned = !!warn && take(34)
  const lines = [['paid', r.paid], ['tax', r.tax], ['income_deduct', r.income_deduct], ['credit', r.credit]].filter(() => !S.hide && room >= (narrow() ? 50 : 34) && take(narrow() ? 42 : 26))
  return all('sums', title, () => open(), h('span', { class: 'sub' }, label), h('strong', {}, full.length > WIDE ? brief(r.amount) : amount(r.amount)),
    bar && share(r), warned && h('span', { class: 'warn wrap' }, warn), lines.map(line))
}

/** In the order of the screen: the to-dos first while money still counts for the year, then the papers. The nearest day is on top. */
function openLines() {
  const byDay = (a, b) => (a.due ?? '9999').localeCompare(b.due ?? '9999')
  const todos = S.todos.filter((r) => !r.done).sort(byDay).map((r) => ({ id: `todo-${r.id}`, name: veil(r.text), side: r.late ? t('todo.late') : r.due && dayText(r.due), late: r.late }))
  const papers = S.docs.filter((d) => !d.on).map((d) => ({ id: `doc-${d.rec}-${d.doc}`, name: t('doc.' + d.doc), side: nameText(d.name) }))
  return S.phase === 'year' ? [...todos, ...papers] : [...papers, ...todos]
}
function left() {
  const lines = openLines(), go = () => open('try')
  if (!lines.length) return words(t(S.empty ? 'widget.left_empty' : 'widget.left_none'), go)
  if (W.compact) return all('compact', lines[0].name, go, h('strong', {}, comma(lines.length)), h('span', { class: 'sub wrap' }, lines[0].name))
  const fits = Math.max(1, Math.floor(innerHeight / rowHeight()))
  const n = lines.length <= fits ? fits : Math.max(1, Math.floor((innerHeight - MORE) / rowHeight()))
  return [
    lines.slice(0, n).map((x) => h('button', { class: 'row', type: 'button', 'data-id': x.id, title: [x.name, x.side].filter(Boolean).join(' · '), onclick: go },
      h('span', {}, x.name), x.side && h('span', { class: x.late ? 'warn' : 'sub' }, x.side))),
    lines.length > n && h('p', { class: 'more' }, t('card.more', { n: lines.length - n })),
  ]
}

function draw() {
  if (!S) return
  byId('widget').classList.toggle('narrow', narrow())
  put('widget', W.widget === 'left' ? left() : refund())
}
const read = async () => { const s = await call('state'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** The app tells a widget neither what the person changes in the plugin's window nor that a new day began. After a failure it reads again. */
async function peek() {
  if (!LINK.heard || document.hidden) return
  try {
    const now = S && await call('rev')
    if (!S || now.rev !== S.rev || now.today !== S.today) refresh()
  } catch (e) { console.error(e) }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
addEventListener('resize', draw)

start({
  init(m) { look(m); read().then((show) => show(), (e) => put('widget', words(errorText(e)))) },
  reload: read,
  route: look,
})

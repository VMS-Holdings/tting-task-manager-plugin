// The two cards on the desktop: invoices to look at, and invoices that are due. As many lines as fit; in one cell, how many.
// The app draws the title and the card; pressing a line opens that invoice.
const ROW = 34
const KIND = document.body.dataset.widget
let CARD = null
let compact = false
let known = null
const open = (id) => post({ kind: 'go', route: { screen: 'plugin', key: 'invoice_matching', at: id == null ? 'invoices' : `invoices/${id}` } })

/** What is different, as short as it can be said: the amount, else the result in a word. */
function difference(r) {
  const { amount, percent, currency } = r.first?.vars ?? {}
  if (amount != null && currency) return `${num(amount, { sign: true })} ${currency}`
  return percent != null ? `${num(percent, { sign: true })}%` : t(`result.${r.result}`)
}
function line(r) {
  const name = r.supplier?.name || t('list.no_supplier')
  const more = KIND === 'due' ? h('span', { class: r.late ? 'late-day' : 'much' }, daysText(r.days)) : h('span', { class: 'much' }, difference(r))
  return h('button', { class: 'row', type: 'button', 'data-id': r.id, title: r.first && KIND === 'review' ? reason(r.first) : null, 'aria-label': [r.number, name, t(`result.${r.result}`), more.textContent].filter(Boolean).join(', '), onclick: () => open(r.id) },
    h('span', { class: `res ${r.result}` }, svg(RESULT_ICON[r.result], 15)), h('span', { class: 'cut' }, name), more)
}
function draw() {
  if (!CARD) return
  const { n, rows } = CARD[KIND]
  if (compact) return put('widget', h('button', { class: `last${n ? '' : ' empty'}`, type: 'button', 'aria-label': t(n ? `widget.${KIND}_n` : `widget.${KIND}_empty`, { n }), onclick: () => open() }, t('count.invoices', { n })))
  put('widget', n ? rows.slice(0, Math.max(1, Math.floor(innerHeight / ROW))).map(line) : h('button', { class: 'empty', type: 'button', onclick: () => open() }, t(`widget.${KIND}_empty`)))
}
async function read() {
  const [{ rev }, card] = [await call('rev'), await call('widgets')]
  return () => { CARD = card; known = rev; draw() }
}
const look = (m) => { compact = m.route?.compact === true; draw() }
addEventListener('resize', draw)
let peeking = false
let today = new Date().toDateString()
// The app does not tell a widget what the person changes in the plugin's own window.
setInterval(async () => {
  if (!LINK.heard || document.hidden || peeking) return
  peeking = true
  try {
    const { rev } = await call('rev'), day = new Date().toDateString()
    if (rev !== known || day !== today) { today = day; await refresh() }
  } catch (e) { console.error(e) } finally { peeking = false }
}, 5000)

start({
  init(m) { look(m); read().then((show) => show(), (e) => { if (CARD) console.error(e); else put('widget', h('p', { class: 'empty' }, errorText(e))) }) },
  reload: read,
  route: look,
})

// The card on the desktop of tting-os: the latest month, how many things are left to check and when it is paid. Anyone who
// passes by sees it, so there is no amount and no name in it.
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'payroll' } })
const date = (text, how) => { const [y, m, d] = text.split('-').map(Number); return new Intl.DateTimeFormat(lang, how).format(new Date(y, m - 1, d || 1)) }

function draw() {
  if (!S) return
  const l = S.ledger, button = (cls, ...inside) => put('widget', h('button', { class: cls, type: 'button', id: 'open', onclick: open }, inside))
  if (!l) return button('empty', t(S.staff ? 'widget.no_ledger' : compact ? 'staff.add' : 'widget.first'))
  const word = (...all) => all.filter(Boolean).join(' · ')
  const left = h('b', { class: l.to_check > 0 && 'check' }, comma(l.to_check))
  if (compact) {
    return button('one', h('span', { class: 'small' }, word(l.sample && t('widget.sample'), date(l.month, { month: 'long' }))),
      l.closed ? h('b', { class: 'word' }, t('ledger.closed')) : left,
      h('span', { class: 'small' }, l.closed ? date(l.pay_day, { month: 'short', day: 'numeric' }) : t('widget.to_check')))
  }
  const row = (name, value) => h('div', { class: 'row' }, name, value)
  button('all', row(h('b', {}, date(l.month, { year: 'numeric', month: 'short' })), h('span', {}, word(l.sample && t('widget.sample'), t(l.closed ? 'ledger.closed' : 'ledger.open')))),
    !l.closed && row(h('span', {}, t('widget.to_check')), left),
    row(h('span', {}, t('ledger.pay_day')), h('b', {}, date(l.pay_day, { month: 'short', day: 'numeric' }))))
}
async function look() {
  const next = await call('glance')
  return () => { S = next; draw() }
}
/** `init` comes again when the language changes: what was shown stays when that reading fails. */
const fail = (e) => { if (S) console.error(e); else put('widget', h('p', { class: 'empty' }, errorText(e))) }
const sized = (m) => { compact = m.route?.compact === true; draw() }

start({
  init(m) { sized(m); look().then((show) => show(), fail) },
  reload: look,
  route: sized,
})
// What the person changes in the plugin's own window is told to nobody else.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card says so until one works.
  if (!S) return refresh()
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) }
}, 5000)

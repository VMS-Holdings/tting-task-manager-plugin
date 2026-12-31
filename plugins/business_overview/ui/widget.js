// The card on the desktop of tting-os: the latest month with data, what was left of it, and how many things stand out.
// In its smallest size, only what was left.
let S = null
let compact = false
const open = () => post({ kind: 'go', route: { screen: 'plugin', key: 'business_overview' } })
/** 530만원, $5.3M: for where the whole amount has no room. */
const rough = (minor) => {
  const text = new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 1 }).format(Math.abs(minor) / 10 ** S.places)
  return money(0).replace('0', () => text).replace(/^/, plus(minor))
}

function draw() {
  if (!S) return
  if (S.empty) return put('widget', h('button', { class: 'empty', type: 'button', title: t('first.title'), onclick: open }, t(compact ? 'top.input' : 'first.title')))
  const value = S.profit.value, none = value == null, whole = none ? t('now.missing') : money(value)
  if (compact) return put('widget', h('button', { class: 'one', type: 'button', title: whole, onclick: open }, h('b', { class: none ? 'none' : rough(value).replace(/\s/g, '').length > 8 ? 'long' : '' }, none ? whole : rough(value)), h('span', {}, t('profit.title')), h('span', {}, shortMonth(S.month))))
  const row = (id, label, text, cls, title = label) => h('button', { class: `row ${cls ?? ''}`, type: 'button', id: `w-${id}`, title, onclick: open }, h('span', {}, label), h('b', {}, text))
  put('widget', row('month', monthName(S.month), S.in_progress ? t('top.in_progress') : '', 'head'),
    row('profit', t('profit.title'), whole.length > 12 && !none ? rough(value) : whole, none && 'none', whole),
    row('signals', t('signals.title'), grouped(S.signals.length)))
}
async function look() {
  const next = await call('state')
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
// What the person changes in the plugin's own window is told to nobody else, and a month is over with the days.
setInterval(async () => {
  if (document.hidden) return
  // The first reading failed: the card shows why until one works.
  if (!S) return refresh()
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await refresh()
  } catch (e) { console.error(e) }
}, 5000)

// The cards on the desktop of tting-os: `low`, what is running out, and `last`, what came in and went out most recently.
/** The lowest line there is. */
const HEAD = 14
let S = null
let W = { widget: 'low', compact: false }
const open = (at) => post({ kind: 'go', route: { screen: 'plugin', key: 'inventory', at } })
const whole = (at, ...children) => h('button', { class: 'whole', type: 'button', onclick: () => open(at) }, children)
/** A number that is written short where it does not fit. The large one gets smaller first: a short 0.0005 is 0. */
const number = (tag, cls, write, ...more) => h(tag, { class: cls, title: write(), 'data-short': write(SHORT) }, write(), more)
const head = (text, side) => h('p', { class: 'head' }, h('span', {}, text), side)
const row = (id, at, said, ...children) => h('button', { class: 'row', type: 'button', 'data-id': id, title: said, 'aria-label': said, onclick: () => open(at) }, children)

const LOW = {
  none: () => t(!S.items ? 'pick.no_items' : !S.safety ? 'widget.unset' : 'low.fine_title'),
  one() {
    const g = S.groups.find((x) => x.n)
    return g && whole('low', number('strong', g.name, (how) => amount(g.n, how)), h('span', {}, t(`status.${g.name}`)))
  },
  lines() {
    const names = S.groups.flatMap((g) => g.rows).map((i) => i.name)
    const nameOf = (i) => (i.line && names.indexOf(i.name) !== names.lastIndexOf(i.name) ? `${i.name} · ${i.line}` : i.name)
    return S.groups.filter((g) => g.n).flatMap((g) => [head(`${t(`status.${g.name}`)} ${amount(g.n)}`),
      ...g.rows.map((i) => row(i.id, `items/item/id-${i.id}`, `${nameOf(i)}: ${t('field.stock')} ${amount(i.stock)}, ${t('field.safety')} ${amount(i.safety)}`,
        h('span', { class: 'name' }, nameOf(i)), number('span', `value ${g.name}`, (how) => amount(i.stock, how).replace('-', '−'), h('span', { class: 'sub of' }, ` / ${amount(i.safety)}`))))])
  },
}

const dayName = (day) => (day === S.today ? t('date.today') : day.slice(0, 4) === S.today.slice(0, 4) ? day.slice(5) : day)
const LAST = {
  none: () => t('history.empty_title'),
  one() {
    const [r] = S.last
    return r && whole(`history/tx-${r.id}`, h('span', {}, t(`kind.${r.kind}`)), number('strong', r.kind, (how) => signed(r.total, how)), h('span', { class: 'sub' }, dayName(ymd(r.at))))
  },
  lines() {
    const out = []
    let day = null
    for (const r of S.last) {
      const now = ymd(r.at)
      if (now !== day) out.push(head(dayName(now), now === S.today && h('span', { class: 'day-sum sub' }, `${t('kind.in')} ${amount(S.sum.in)} · ${t('kind.out')} ${amount(S.sum.out)}`)))
      day = now
      const what = [r.first, r.n > 1 && t('history.and_more', { n: r.n - 1 })].filter(Boolean).join(' ')
      out.push(row(r.id, `history/tx-${r.id}`, `${t(`kind.${r.kind}`)} · ${what}: ${signed(r.total)}`,
        h('span', { class: `ico ${r.kind}` }, svg(r.kind, 15, 2)), h('span', { class: 'name' }, what), number('span', `value ${r.kind}`, (how) => signed(r.total, how))))
    }
    return out
  },
}
const CARDS = { low: LOW, last: LAST }

/** As many lines as there is room for, and no day or state without a line under it. */
function fill(lines) {
  const box = byId('widget')
  let n = Math.min(lines.length, Math.max(2, Math.floor(innerHeight / HEAD)))
  for (; ; n--) {
    while (n > 2 && lines[n - 1].matches('.head')) n--
    put('widget', lines.slice(0, n))
    if (n <= 2 || box.scrollHeight <= innerHeight) return
  }
}
function draw() {
  if (!S) return
  const card = CARDS[W.widget] ?? LOW, lines = card.lines()
  if (!lines.length) put('widget', whole(W.widget === 'last' ? 'history' : 'low', h('span', { class: 'sub' }, card.none())))
  else if (W.compact) put('widget', card.one())
  else fill(lines)
  for (const el of document.querySelectorAll('[data-short]')) {
    const tight = () => el.scrollWidth > el.clientWidth
    if (el.matches('strong')) for (let size = 30; tight() && size > 18;) el.style.fontSize = `${--size}px`
    if (tight()) el.firstChild.textContent = el.dataset.short
  }
}

const read = async () => { const s = await call('glance'); return () => { S = s; draw() } }
const look = (m) => { W = { widget: m.route?.widget ?? W.widget, compact: m.route?.compact === true }; draw() }
/** What the person changes in the plugin's window, and a new day: the app tells a widget of neither. A first reading that failed is tried again. */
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
  init(m) { look(m); read().then((show) => show(), (e) => S || put('widget', whole('', h('span', { class: 'sub' }, errorText(e))))) },
  reload: read,
  route: look,
})

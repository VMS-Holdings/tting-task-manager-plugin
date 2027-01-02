// What the other plugins know about this month. It goes in only when the person puts it in here.
/** Months asked about, and per value what was chosen: `on`, `use` (`keep` or `theirs`) and the lines that `stay`. */
const O = { asking: null, asked: null, picks: new Map(), folded: true, saving: false }
const pluginName = (id) => t('from.plugin.' + id)

/** Asked when a month is opened, when the screen comes back, and each minute. The screen does not wait for it. */
async function askOthers() {
  const month = S?.month
  if (!month || !U.active || document.hidden || O.asking === month) return
  O.asking = O.asked = month
  try {
    const r = await call('others.read', { month })
    if (S.month === month && !O.saving && JSON.stringify(r.others) !== JSON.stringify(S.others)) {
      S.others = r.others
      still(draw)
    }
  } catch (e) { console.error(e) } finally { if (O.asking === month) O.asking = null }
}
setInterval(askOthers, 60000)

/** What was chosen for a value. Another value, or other lines here, is a new choice. */
function pickOf(o) {
  const was = O.picks.get(o.list)
  if (was?.stamp === o.stamp) return was
  const now = { stamp: o.stamp, on: !o.asks, use: null, stay: new Set(o.again ? o.own.filter((x) => !x.same_name).map((x) => x.key) : []), open: false }
  O.picks.set(o.list, now)
  return now
}
const amountOf = (r) => r.amount == null ? '–' : money(r.amount)
const goesIn = (o) => { const p = pickOf(o); return o.asks ? p.use === 'theirs' : p.on }
const afterOf = (o) => o.sum + o.own.filter((x) => pickOf(o).stay.has(x.key)).reduce((sum, x) => sum + x.counts, 0)

function othersCard() {
  const { offers, notes } = S.others
  if (!offers.length && !notes.length) return null
  const fresh = offers.filter((o) => !o.declined), left = offers.filter((o) => o.declined)
  return h('section', { class: 'card others', id: 'others' },
    h('header', {}, h('h2', {}, t('from.title')), S.empty && select(S.month, monthOpts(S.month), goMonth, { id: 'others-month', 'aria-label': t('top.month') })),
    fresh.length > 0 && h('div', { class: 'cards' }, fresh.map(offerPart)),
    notes.map((n) => h('p', { class: 'why' }, h('b', {}, nameOf(n.list)), ' ', t('from.why.' + n.why, { month: monthName(S.month), name: pluginName(n.plugin), theirs: n.currency, ours: S.currency, n: n.n, most: n.most }))),
    left.length > 0 && h('button', { class: 'fold', type: 'button', id: 'others-left', 'aria-expanded': String(!O.folded), onclick: () => { O.folded = !O.folded; still(draw) } }, svg(O.folded ? 'right' : 'down'), t('from.declined', { n: left.length })),
    !O.folded && left.length > 0 && h('div', { class: 'cards' }, left.map(offerPart)),
    (fresh.length > 0 || !O.folded && left.length > 0) && h('div', { class: 'bar put' }, gap(), btn(t('draft.apply'), takeOthers, 'accent', { id: 'others-take', disabled: O.saving || !offers.some(goesIn) })))
}
function offerPart(o) {
  const p = pickOf(o), name = nameOf(o.list), list = !GROUPS.includes(o.list), stock = o.list === 'stock', key = `other-${o.list}`
  const again = () => still(draw)
  const title = h('span', { class: 'title' }, name)
  return h('article', { class: 'part', 'data-other': o.list, 'data-id': o.list },
    h('header', {},
      o.asks ? h('b', {}, title) : h('label', {}, h('input', { type: 'checkbox', checked: p.on, 'data-key': `${key}-on`, 'aria-label': t('draft.include', { name }), onchange: (e) => { p.on = e.target.checked; again() } }), title),
      h('span', { class: 'tag' }, pluginName(o.plugin)),
      h('span', { class: 'hint' }, [list ? t('now.as_of', { date: dayName(o.until) }) : o.until && S.in_progress ? t('from.until', { date: dayName(o.until) }) : t('now.for_month', { month: shortMonth(S.month) }), list && t(stock ? 'draft.products' : 'draft.customers', { n: o.rows.length })].filter(Boolean).join(' · ')),
      gap(), h('strong', { class: 'num' }, money(o.sum)),
      list && h('button', { class: 'link', type: 'button', 'data-key': `${key}-open`, 'aria-expanded': String(p.open), 'aria-label': `${name}: ${t(p.open ? 'draft.hide' : 'draft.show')}`, onclick: () => { p.open = !p.open; again() } }, t(p.open ? 'draft.hide' : 'draft.show'))),
    h('ul', { class: 'checks' }, h('li', {}, t('from.about.' + o.list)),
      o.no_currency && h('li', {}, t('from.no_currency', { name: pluginName(o.plugin), ours: currencyName(S.currency) })),
      stock && outOf(o.rows),
      o.left > 0 && h('li', {}, t('from.why.left', { n: o.left })),
      o.read_on && h('li', {}, t('from.read_on', { name: pluginName(o.plugin), date: dayName(o.read_on) })),
      o.again && h('li', {}, t('from.again'), !o.asks && ` ${t('draft.now', { before: money(o.now), after: money(o.sum) })}`)),
    list && p.open && h('ul', { class: 'inner' }, o.rows.map((r) => h('li', {}, h('span', {}, r.name, r.qty != null && h('span', { class: 'hint' }, ` ${t('table.qty')} ${quantity(r.qty)}`), r.out && [' ', markTag(r.out)], r.oldest && h('span', { class: 'hint' }, ` ${t('table.oldest')} ${dayName(r.oldest)}`)), h('span', { class: 'num' }, amountOf(r))))),
    o.asks && [
      h('div', { class: 'now' }, h('p', {}, t(o.none ? 'from.none' : 'from.own'), ' ', h('b', {}, p.use === 'theirs' ? t('draft.now', { before: money(o.now), after: money(afterOf(o)) }) : money(o.now))),
        h('div', { class: 'seg', role: 'group', 'aria-label': name }, ['keep', 'theirs'].map((use) => h('button', { type: 'button', 'data-key': `${key}-${use}`, 'aria-pressed': String((p.use ?? (o.declined ? 'keep' : null)) === use), onclick: () => choose(o, use) }, t(use === 'keep' ? 'from.keep' : 'from.use'))))),
      p.use === 'theirs' && o.own.length > 0 && h('div', { class: 'goes' }, h('p', { class: 'hint' }, t('from.goes')),
        h('ul', { class: 'inner' }, o.own.map((x) => h('li', { 'data-id': x.key }, h('label', {}, h('input', { type: 'checkbox', checked: x.same_name || !p.stay.has(x.key), disabled: x.same_name, 'data-key': `${key}-line-${x.key}`, onchange: (e) => { e.target.checked ? p.stay.delete(x.key) : p.stay.add(x.key); again() } }), x.name), h('span', { class: 'num' }, amountOf(x))))))])
}
function outOf(rows) {
  const n = (why) => rows.filter((r) => r.out === why).length, all = rows.filter((r) => r.out).length
  return all > 0 && h('li', {}, `${t('draft.left_out', { n: all })} (${['negative', 'no_price', 'not_stock'].filter(n).map((why) => t('stock.why_' + why, { n: n(why) })).join(' · ')})`)
}
async function choose(o, use) {
  pickOf(o).use = use
  still(draw)
  if ((use === 'keep') !== o.declined) await run(() => call('others.decline', { month: S.month, list: o.list, on: use === 'keep' }))
}
const takeOthers = once(async () => {
  const month = S.month, values = S.others.offers.filter(goesIn).map((o) => ({ list: o.list, stamp: o.stamp, ...(o.asks && { stay: [...pickOf(o).stay] }) }))
  O.saving = true
  still(draw)
  await run(async () => {
    try {
      await call('others.take', { month, values })
      U.applied = true
    } finally { O.saving = false }
  })
  if (U.applied && S.undo) { scrollTo(0, 0); byId('undo')?.focus({ preventScroll: true }) }
})

const cameFrom = (list) => S.from[list] && t(S.from[list].all ? 'from.came' : 'from.came_part', { name: pluginName(S.from[list].plugin) })
const rowCame = (list, key) => S.from[list]?.keys.includes(key) && pluginName(S.from[list].plugin)

// What other plugins know that is not written here yet: possible entries, and the subscription payments next to the budget.
const FIRST = 4
/** Shown once the plugins were asked: what was kept from last time may be out of date. */
const offersNow = () => U.asked.has(S.month.month) ? S.offers : null
const fromName = (plugin) => t('offers.from_' + plugin)

let reading = null
async function readOffers() {
  const month = S?.month.month
  if (!month || !U.active || document.hidden || reading === month) return
  reading = month
  let found = null
  try { found = await call('offers.read', { month }) } catch (e) { console.error(e) }
  if (reading === month) reading = null
  if (!found) return
  const first = !U.asked.has(month)
  U.asked.add(month)
  if (S.month.month !== month || (!first && JSON.stringify(found) === JSON.stringify(S.offers))) return
  S.offers = found
  if (!P) draw()
}
setInterval(readOffers, 60000)

function offersCard() {
  const o = offersNow()
  if (!o?.rows.length) return null
  const rows = U.allOffers ? o.rows : o.rows.slice(0, FIRST), more = o.rows.length - rows.length
  const notes = [...Object.entries(o.late).map(([id, on]) => t('offers.read_on', { name: fromName(id), date: dayName(on) })), ...otherNote(o, 'quotes_invoices')]
  return h('section', { class: 'card offers', id: 'offers' },
    h('header', {}, h('h3', {}, t('offers.title')), o.rows.length > 1 && btn(t('offers.skip_all', { n: o.rows.length }), () => markOffers(o.rows, 'done'), 'small quiet', { id: 'skip-all' })),
    h('ul', {}, rows.map(offerRow)),
    more > 0 && btn(t('offers.more', { n: more }), () => { U.allOffers = true; draw() }, 'small', { id: 'more-offers' }),
    notes.map((n) => h('p', { class: 'hint' }, n)))
}
const otherNote = (o, id) => o.other[id] ? [t('offers.other', { name: fromName(id), n: o.other[id] })] : []
function offerRow(o) {
  const name = o.name || catName(o.category)
  return h('li', { 'data-id': `${o.from.plugin}|${o.from.rows[0]}` },
    h('div', { class: 'offer' },
      h('span', { class: 'memo' }, name),
      h('span', { class: 'sub' }, [fromName(o.from.plugin), dayName(o.date)].join(' · ')),
      h('span', { class: 'num ' + o.type }, o.amount == null ? h('span', { class: 'hint' }, t('offers.no_amount')) : money(o.type === 'expense' ? -o.amount : o.amount, SIGNED)),
      !o.twin && h('span', { class: 'acts' }, btn(t('offers.take'), () => takeOffer(o), 'small', { 'aria-label': `${t('offers.take')}: ${name}` }), icoBtn('x', `${t('offers.skip')}: ${name}`, () => markOffers([o], 'done')))),
    o.twin && h('div', { class: 'note twin' },
      h('span', {}, t('offers.twin', { entry: [dayName(o.twin.date), o.twin.memo || catName(o.twin.category), money(o.twin.amount)].join(' · ') })),
      h('span', { class: 'acts' }, btn(t('offers.same'), () => markOffers([o], 'done'), 'small', { 'aria-label': `${t('offers.same')}: ${name}` }), btn(t('offers.apart'), () => markOffers([o], 'apart'), 'small', { 'aria-label': `${t('offers.apart')}: ${name}` }))))
}
const takeOffer = (o) => openEntry({ type: o.type, amount: o.amount, date: o.date, category: o.category, method: o.method, memo: o.memo, from: o.from, learn: o.from.plugin === 'subscriptions' })

const markOffers = async (rows, mark) => {
  const offers = rows.map((o) => o.from)
  try {
    await call('offers.mark', { offers, mark })
    await load()
    if (mark === 'done') say(t('offers.skipped', { n: rows.length }), { ms: 10000, act: [t('check.undo'), () => run(() => call('offers.mark', { offers, mark: 'open' }))] })
  } catch (e) { sayError(e) }
}

/** Under the total budget: what the subscriptions of the month still take. */
function plannedLine() {
  const o = offersNow(), p = o?.planned
  if (!p) return null
  const notes = [
    p.unsure > 0 && t('planned.unsure', { n: p.unsure, amount: money(p.unsure_amount) }),
    p.written > 0 && t('planned.written', { n: p.written }),
    ...otherNote(o, 'subscriptions'),
    o.late.subscriptions && t('offers.read_on', { name: fromName('subscriptions'), date: dayName(o.late.subscriptions) }),
  ].filter(Boolean)
  return h('div', { class: 'planned' },
    p.count > 0 && h('div', { class: 'line' }, h('span', { class: 'who' }, t('planned.title', { n: p.count }), ' ', h('span', { class: 'hint' }, fromName('subscriptions'))), h('span', { class: 'state' }, money(p.amount))),
    p.count > 0 && p.left != null && h('p', { class: p.left < 0 ? 'bad' : '' }, t(p.left < 0 ? 'planned.over' : 'planned.left', { amount: money(Math.abs(p.left)) })),
    notes.map((n) => h('p', { class: 'hint' }, n)))
}

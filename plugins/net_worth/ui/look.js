// Why it changed: one sentence and up to three cards, beside the numbers they speak of.
const PART = { saved: 'money', market: 'price', fx: 'fx', revalue: 'revalue', filled: 'filled' }
function lookBox() {
  const look = S.look, busy = U.looking || S.looking
  const sent = budgetOf(S.changes) ? 'look.sent_budget' : 'look.sent'
  const go = (text, cls) => btn(text, askLook, cls, { id: 'look' })
  const place = (...x) => h('div', { class: 'look', 'aria-busy': busy ? 'true' : null }, x)
  if (busy) return place(h('div', { class: 'bar' }, h('span', { class: 'busy' }, spin(), t('look.busy')), btn(t('look.stop'), stopLook, 'small', { id: 'look-stop' })), h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  if (!look) return place(go(t('look.go'), 'accent'), h('p', { class: 'hint' }, t(sent)))
  if (!look.cards.length && !look.changed) return place(h('p', { class: 'empty' }, t('change.nothing')))
  const plain = look.by === 'rules'
  return place(
    look.changed ? h('div', { class: 'note' }, h('span', {}, t('look.changed')), go(t('look.again'), 'small'))
      : plain && h('div', { class: 'note' }, h('span', {}, t('look.no_model')), go(t('look.retry'), 'small')),
    h('div', { class: look.changed ? 'told old' : 'told', id: 'told', tabindex: '-1' }, h('p', { class: 'headline' }, look.headline), h('ol', {}, look.cards.map(factCard))),
    (look.changed || plain) && h('p', { class: 'hint' }, t(sent)))
}
function factCard(c) {
  const part = PART[c.fact], budget = c.fact === 'budget', signed = !!part
  const name = part ? t('change.' + part) : budget ? `${t('budget.title')} · ${t(leftKey(c.sum))}` : c.fact === 'stale' ? t('look.stale', { n: c.n }) : null
  const act = { items: () => showItems(c.action.ids), invest: () => showItems(c.action.ids, 'invest'), rates: openRates, bulk: startBulk, open: () => openById(c.action.ids[0]) }[c.action?.do]
  return h('li', { class: 'fact', 'data-id': c.fact },
    (name || c.sum != null) && h('div', { class: 'about' }, h('span', {}, name), c.sum != null && h('b', { class: signed || budget ? upDown(c.sum) : '' }, shown(budget ? Math.abs(c.sum) : c.sum, { sign: signed }))),
    h('p', {}, c.sentence),
    (c.rows.length > 0 || c.rates.length > 0) && h('ul', {},
      c.rows.map((r) => h('li', { 'data-id': `${c.fact}-${r.id}` }, r.role && h('span', { class: 'sub' }, t('look.' + r.role)),
        S.items.some((i) => i.id === r.id) ? link(r.name, () => openById(r.id)) : h('span', {}, r.name),
        r.days != null && h('span', { class: 'sub' }, t(c.fact === 'stale' ? 'look.days_ago' : 'look.in_days', { n: r.days })),
        r.sum != null && h('span', { class: 'num ' + (signed ? upDown(r.sum) : '') }, shown(r.sum, { sign: signed })))),
      c.rates.map((r) => h('li', {}, h('span', {}, `1 ${r.currency}`), h('span', { class: 'num' }, `${r.from} → ${r.to}`)))),
    act && btn(t('look.' + c.action.do), act, 'small', { 'data-key': 'fact-' + c.fact }))
}
function openById(id) {
  const item = S.items.find((i) => i.id === id)
  if (item) openItem(item)
}
async function askLook() {
  if (U.looking || !S.changes) return
  const mine = U.looking = {}
  still(drawBody)
  byId('look-stop')?.focus({ preventScroll: true })
  try { await call('look', { a: S.changes.a, b: S.changes.b }) } catch (e) { if (U.looking === mine) sayError(e) }
  if (U.looking !== mine) return
  U.looking = null
  const held = document.activeElement?.id === 'look-stop'
  await load()
  if (held) (byId('told') ?? byId('look'))?.focus({ preventScroll: true })
}
function stopLook() {
  U.looking = null
  S.looking = false
  call('look.stop').catch(console.error)
  still(drawBody)
  byId('look')?.focus({ preventScroll: true })
}
/** From the line after a change: goes to the difference and looks at once. */
async function lookNow() {
  U.a = U.b = null
  await load()
  goTab('trend')
  byId('changes')?.scrollIntoView({ block: 'start' })
  await askLook()
}

// The items: what the assets are made of, the list by kind or by place, and the ones that are gone.
const invested = (i) => i.kind === 'invest'
/** 30 days ahead is soon. */
const SOON = 30

function drawItems() {
  const only = U.only && S.mix.some((m) => m.kind === U.only) ? U.only : null
  const rows = S.items.filter((i) => !only || i.kind === only)
  put('body', S.mix.length > 0 && mixCard(only),
    S.items.length > 0 && h('section', { class: 'card list', id: 'list' },
      h('header', {}, tabset(t('tab.items'), U.by, [['kind', t('list.by_kind')], ['place', t('list.by_place')]], (v) => { U.by = v; still(drawItems) }, (v) => 'by-' + v),
        only && btn(t('list.all'), () => pickKind(null), 'small', { id: 'all' })),
      rows.length ? (U.by === 'place' ? placeGroups(rows) : kindGroups(rows)) : h('p', { class: 'empty' }, t('list.none'))),
    S.closed.length > 0 && closedCard())
}
function pickKind(kind) { U.only = kind; still(drawItems) }

function mixCard(only) {
  const pick = (kind) => () => pickKind(only === kind ? null : kind)
  const whole = S.mix.reduce((n, m) => n + m.sum, 0)
  return h('section', { class: 'card mix', id: 'mix' }, h('h2', {}, t('list.mix')),
    h('div', { class: 'bar3', 'aria-hidden': 'true' }, S.mix.map((m) => h('i', { class: m.kind + (only && only !== m.kind ? ' dim' : ''), style: `flex-grow:${m.sum / whole}`, onclick: pick(m.kind) }))),
    h('div', { class: 'keys' }, S.mix.map((m) => h('button', { type: 'button', 'data-key': 'mix-' + m.kind, 'data-kind': m.kind, 'aria-pressed': String(only === m.kind), onclick: pick(m.kind) },
      h('i', { class: 'dot ' + m.kind, 'aria-hidden': 'true' }), h('span', { class: 'who' }, t('kind.' + m.kind)), h('b', {}, shown(m.sum)), m.pct != null && h('span', { class: 'pct' }, percent(m.pct))))))
}

const worthOf = (i) => i.base ?? 0
const byWorth = (a, b) => worthOf(b) - worthOf(a)
const total = (rows) => rows.reduce((n, i) => n + worthOf(i), 0)
function kindGroups(rows) {
  return KINDS.map((k) => [k, rows.filter((i) => i.kind === k).sort(byWorth)]).filter(([, list]) => list.length)
    .map(([k, list]) => group(t('kind.' + k), shown(total(list)), list))
}
function placeGroups(rows) {
  const names = [...new Set(rows.map((i) => i.place || ''))]
  return names.map((name) => {
    const list = rows.filter((i) => (i.place || '') === name), loans = list.filter((i) => i.kind === 'loan'), assets = list.filter((i) => i.kind !== 'loan')
    const sums = [assets.length && t('list.assets', { amount: shown(total(assets)) }), loans.length && t('list.loans', { amount: shown(total(loans)) })].filter(Boolean).join(' · ')
    return { name, worth: total(assets), el: group(name || t('list.no_place'), sums, [...assets.sort(byWorth), ...loans.sort(byWorth)]) }
  }).sort((a, b) => !a.name - !b.name || b.worth - a.worth).map((g) => g.el)
}
const group = (name, sum, list) => h('section', { class: 'group' }, h('h3', {}, h('span', {}, name), h('span', { class: 'sum' }, sum)), h('div', {}, list.map(itemRow)))

function itemRow(i) {
  const abroad = i.currency !== S.base, mixed = S.items.some((x) => !x.sample)
  const g = i.gain
  return h('button', { class: 'item' + (U.fresh.has(i.id) ? ' fresh' : ''), type: 'button', 'data-id': i.id, 'data-key': 'item-' + i.id, onclick: () => openItem(i) },
    h('span', { class: 'who' }, h('b', {}, i.name), i.sample && mixed && h('span', { class: 'tag' }, t('list.sample')),
      h('span', { class: 'sub' }, U.by === 'place' ? t('kind.' + i.kind) : i.place)),
    h('span', { class: 'facts' }, itemFacts(i)),
    h('span', { class: 'gain ' + upDown(g?.own ?? 0) }, g && [h('span', {}, g.base == null ? shown(g.own, { cur: i.currency, sign: true }) : shown(g.base, { sign: true })), g.pct != null && h('span', { class: 'rate' }, percent(g.pct, 2, true))]),
    h('span', { class: 'worth' }, h('b', {}, i.base == null ? shown(i.own, { cur: i.currency }) : shown(i.base)),
      abroad && i.base != null && h('span', { class: 'sub' }, shown(i.own, { cur: i.currency })), i.base == null && h('span', { class: 'warn' }, t('list.no_rate'))),
    h('span', { class: 'pct' }, i.pct == null ? '' : percent(i.pct)))
}
function itemFacts(i) {
  const b = i.boxes, cost = (text) => veil(priced(text, i.currency))
  const facts = invested(i)
    ? i.mode === 'units' ? [t('list.units', { qty: veil(b.qty) }), b.avg && t('list.avg', { amount: cost(b.avg) }), b.price && t('list.price', { amount: cost(b.price) })]
      : [b.cost && b.value && t('list.cost', { amount: cost(b.cost) })]
    : [b.rate && t('list.rate', { rate: b.rate })]
  const why = i.gain_why && t('list.' + i.gain_why)
  const left = i.days_left
  return [
    ...[...facts, why].filter(Boolean).map((x) => h('span', {}, x)),
    left != null && (left < 0 ? h('span', { class: 'warn' }, t('list.passed')) : h('span', { class: left <= SOON ? 'soon' : '' }, t(i.kind === 'loan' ? 'list.days_left_loan' : 'list.days_left', { n: left }))),
    i.old && h('span', { class: 'warn' }, t('list.old', { n: i.age })),
  ]
}

function closedCard() {
  const open = U.closedOpen ?? !S.items.length
  return h('section', { class: 'card gone' }, h('h2', {}, h('button', { class: 'unfold', type: 'button', id: 'closed', 'aria-expanded': String(open), onclick: () => { U.closedOpen = !open; still(drawItems) } }, svg('open', 14), t('list.closed', { n: S.closed.length }))),
    open && h('ul', {}, S.closed.map((i) => h('li', { 'data-closed': i.id }, h('span', { class: 'who' }, h('b', {}, i.name), h('span', { class: 'sub' }, [i.place, i.closed_on && t('list.closed_on', { date: dayText(i.closed_on) })].filter(Boolean).join(' · '))),
      i.closed_value != null && h('span', { class: 'num' }, shown(i.closed_value, { cur: i.currency })),
      btn(t('list.reopen'), () => reopen(i.id), 'small', { 'data-key': 'reopen-' + i.id, 'aria-label': `${t('list.reopen')}: ${i.name}` })))))
}
const reopen = once(async (id) => {
  try {
    const r = await call('item.reopen', { id })
    U.a = U.b = null
    await showFresh([id])
    saySaved(t('list.reopened'), r)
  } catch (e) { sayError(e); load() }
})
/** Shows these items in the list. */
function showItems(ids, only = null) {
  U.bulk = bulkChanged().length ? U.bulk : null
  U.only = only
  U.fresh = new Set(ids)
  goTab('items')
  const first = ids.map((id) => document.querySelector(`.item[data-id="${id}"]`)).filter(Boolean).sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top)[0]
  reveal(first ?? byId('list'))
  first?.focus({ preventScroll: true })
  setTimeout(() => { U.fresh = new Set() }, 3000)
}

// The top of the screen: the net worth, what it changed by, and the sums it is made of.
function drawTop() {
  if (S.empty) return put('top', h('h1', {}, t('first.title')), h('p', { class: 'lead' }, t('first.body')))
  const m = S.sum
  const since = m.delta && (m.delta.amount ? t('sum.since', { amount: shown(m.delta.amount, { sign: true }), date: dayText(m.delta.from) }) : t('sum.no_change', { date: dayText(m.delta.from) }))
  put('top',
    h('section', { class: 'sums' },
      h('div', { class: 'net' }, h('h1', {}, t('sum.net')), h('strong', { id: 'net' }, shown(m.net)),
        since && h('button', { class: 'since ' + upDown(m.delta.amount), type: 'button', id: 'since', onclick: () => { goTab('trend'); reveal(byId('changes')) } }, since, svg('open', 14))),
      h('dl', {},
        h('div', {}, h('dt', {}, t('sum.assets')), h('dd', {}, shown(m.assets))),
        h('div', {}, h('dt', {}, t('sum.loans')), h('dd', {}, shown(m.loans)),
          m.interest && m.interest.month > 0 && h('dd', { class: 'sub' }, t('sum.interest', { amount: shown(m.interest.month) })),
          m.interest?.missing > 0 && h('dd', { class: 'sub' }, t('sum.interest_missing', { n: m.interest.missing }))),
        m.gain && gainSum(m.gain)),
      btn([svg(S.hide ? 'eye' : 'shut', 15), t(S.hide ? 'sum.show' : 'sum.hide')], toggleHide, 'quiet', { id: 'hide' })),
    (m.no_rate > 0 || m.no_price > 0) && h('div', { class: 'lacks' },
      m.no_rate > 0 && h('div', {}, h('span', { class: 'warn' }, t('sum.no_rate', { n: m.no_rate })), btn(t('sum.set_rate'), openRates, 'small', { id: 'set-rate' })),
      m.no_price > 0 && h('div', {}, h('span', {}, t('sum.no_price', { n: m.no_price })))))
}
const gainSum = (g) => h('div', { class: 'wide' }, h('dt', {}, t('sum.gain')),
  g.amount == null ? h('dd', { class: 'none' }, t('sum.gain_none'))
    : h('dd', { class: upDown(g.amount) }, shown(g.amount, { sign: true }), g.pct != null && h('span', { class: 'rate' }, percent(g.pct, 2, true))),
  g.skipped > 0 && h('dd', { class: 'sub' }, t('sum.gain_skipped', { n: g.skipped })),
  g.foreign && h('dd', { class: 'sub' }, t('sum.gain_foreign')))
function toggleHide() {
  S.hide = !S.hide
  still(draw)
  call('hide.set', { on: S.hide }).catch(sayError)
}

const TABS = ['items', 'trend']
function drawTabs() {
  if (S.empty) return put('tabs')
  const pick = (v) => { goTab(v); byId('tab-' + v).focus() }
  put('tabs', h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('name'), onkeydown: (e) => {
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') pick(TABS[(TABS.indexOf(U.tab) + 1) % 2])
  } }, TABS.map((v) => h('button', { type: 'button', role: 'tab', id: 'tab-' + v, 'aria-selected': String(U.tab === v), 'aria-controls': 'body', tabindex: U.tab === v ? '0' : '-1', onclick: () => pick(v) }, t('tab.' + v)))))
}
function goTab(v) {
  U.tab = v
  still(() => { drawTabs(); drawBody() })
  readBudget()
}
function drawBody() {
  const el = byId('body')
  if (S.empty) { el.removeAttribute('role'); put('body'); return markPlace(placeOf()) }
  el.setAttribute('role', 'tabpanel')
  el.setAttribute('aria-labelledby', 'tab-' + U.tab)
  U.tab === 'trend' ? drawTrend() : U.bulk ? drawBulk() : drawItems()
  markPlace(placeOf())
}
/** The tab, and `items/bulk` while the values of many items are being written. An item opens in a dialog. */
const placeOf = () => S.empty ? 'items' : U.tab === 'items' && U.bulk ? 'items/bulk' : U.tab
onPlace(async (at) => {
  const trend = at === 'trend', bulk = at === 'items/bulk'
  if (P) await closePanel()
  // The new values stay while the other tab is open, and are asked about before the list takes their place.
  if (P || (!trend && !bulk && U.bulk && !await mayStopBulk())) return markPlace(placeOf())
  U.tab = trend ? 'trend' : 'items'
  if (!trend) U.bulk = bulk && (!S || S.items.length) ? U.bulk ?? newBulk() : null
  if (S) goTab(U.tab)
})

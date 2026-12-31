// The estimate: the same contract on the left, and on the right what the port will take, rate by rate and day by day.
const estOf = () => S.view.estimate.ports[U.sel] ?? S.view.estimate.pools[U.sel] ?? {}
const estDays = (v) => (v == null ? '—' : t('est.days', { n: dayCount(v) }))

function drawEstimate() {
  region('est', JSON.stringify([lang, U.sel, port()?.pool, portsOf().map((p) => p.id), S.view.calc.pools.length]), () => [pool() && poolForm(), h('div', { class: 'est' }, h('div', { class: 'left' }, !pool() && estContract(), estNote()), h('div', { class: 'right' }, pool() ? portsOf().map((p) => estRates(p.id, true)) : [estRates(U.sel), estHolidays()], estResult()))])
}
const live2 = (key, make, cls) => part(() => [estOf(), S.view.calc.currency, S.view.digits, key?.()], make, cls)
const G = (label, box, unit, ats = []) => [h('div', { class: 'g' }, typeof label === 'string' ? h('span', { class: 'lb' }, label) : label, box, unit ?? h('span')), wrong(...ats)]
const auto = (text) => live(h('output', { class: 'in num auto' }), (n) => { n.textContent = text() })

function estContract() {
  const pay = payPath()
  return h('section', { class: 'block' }, h('header', {}, h('h2', {}, t('calc.terms')), h('span', { class: 'gap' }), link(t('clause.title'), clauseWin, { id: 'clause' })),
    F(t('calc.basis'), ['currency'], basisSeg(), choice('currency', { label: t('calc.currency'), cls: 'cur', list: () => [...new Set([S.view.calc.currency, ...CURRENCIES])].map((c) => [c, c]) })),
    F(t('calc.qty'), [at('qty'), at('unit')], numField(at('qty'), { label: t('calc.qty') }), field(at('unit'), { label: t('calc.unit'), cls: 'unit2', maxlength: 12 })),
    F(t('calc.rate'), [at('rate')], rateField(at('rate'), { label: t('calc.rate') }), per()),
    F(t('calc.term'), [at('term')], termField(), icon('dots', t('calc.term_more'), termsWin, { id: 'term-more', class: 'icon tight' })),
    F(t('calc.dem'), [`${pay}/dem`], rateField(`${pay}/dem`, { label: t('calc.dem'), places: digits }), per()),
    F(t('calc.des'), [`${pay}/des`], halfField(pay), tick(`${pay}/half`, t('calc.half'), { title: t('calc.half_long') })))
}
function estNote() {
  return portsOf().map((p) => h('section', { class: 'block' }, h('header', {}, h('h2', {}, `${t('port.memo')}${pool() ? ` · ${portName(p.id)}` : ''}`)), field(at('note', p.id), { tag: 'textarea', rows: pool() ? 2 : 5, label: t('port.memo'), maxlength: 4000 }), wrong(at('note', p.id))))
}
function estRates(id, named = false) {
  const e = () => S.view.estimate.ports[id] ?? {}
  const path = (k) => `port/${id}/${k}`
  return h('section', {}, h('h2', {}, named ? portName(id) : t('est.rates')),
    h('div', { class: 'g3' }, h('span', { class: 'lb' }, t('est.contract')), named ? auto(() => { const v = valueAt(path('rate')); return numText(HOURLY() ? perHour(v) : v) }) : rateField(path('rate'), { label: `${t('est.rates')} ${t('est.contract')}` }), per(), auto(() => estDays(e().allowed_days))),
    h('div', { class: 'g3' }, h('span', { class: 'lb' }, t('est.actual')), rateField(path('est/rate'), { label: `${t('est.rates')} ${t('est.actual')}` }), per(), auto(() => estDays(e().actual_days))), wrong(path('rate'), path('est/rate')))
}
function estHolidays() {
  const k = (x) => at(`est/${x}`)
  const every = () => port()?.term?.key === 'shinc'
  const box = (x) => live(numField(k(x), { label: t(NAMES[x]) }), (n) => { n.disabled = every() && ['holidays', 'worked', 'const'].includes(x) })
  const days = h('span', { class: 'unit' }, t('calc.d'))
  const byConst = () => valueAt(k('by')) === 'const'
  const only = (on, node) => live(node, (n) => { n.hidden = !on() })
  return h('section', {}, h('h2', {}, t('est.holidays_title')),
    G(t('est.by'), part(() => [byConst(), every()], () => seg(t('est.by'), [['const', t('est.by_const')], ['count', t('est.by_count')]].map(([v, x]) => [v, x, { 'data-key': `by-${v}`, disabled: every() }]), valueAt(k('by')), (v) => save(k('by'), v)))),
    only(byConst, h('div', {}, G(t('est.const'), box('const'), days.cloneNode(true), [k('const')]))),
    only(byConst, h('div', {}, G(t('est.count'), auto(() => dayCount(estOf().holidays ?? 0)), days.cloneNode(true)))),
    only(() => !byConst(), h('div', {}, G(link(t('est.count'), () => holidaysWin(U.sel), { id: 'holidays-est', class: 'link lb' }), box('holidays'), days.cloneNode(true), [k('holidays')]))),
    G(t('est.worked'), box('worked'), days.cloneNode(true), [k('worked')]), G(t('est.uncounted'), box('uncounted'), days.cloneNode(true), [k('uncounted')]), G(t('est.margin'), box('margin'), days, [k('margin')]))
}
function estResult() {
  const line = (label, value, cls = '') => h('div', { class: 'g' }, h('span', { class: 'lb' }, label), h('output', { class: `in num auto ${cls}` }, value), h('span', { class: 'unit' }, t('calc.d')))
  const settled = () => S.view.calc.ports.filter((p) => !p.pool).length + S.view.calc.pools.length
  return [h('section', { id: 'est-result' }, h('h2', {}, t('est.result')), live2(null, () => {
    const e = estOf()
    if (e.saved == null) return h('p', { class: 'hint' }, t('est.need'))
    const over = Number(e.saved) < 0, cls = kindClass(e.kind)
    return [line(t(over ? 'est.over' : 'est.saved'), dayCount(Math.abs(Number(e.saved))), over ? 'dem' : 'des'),
      h('div', { class: 'g sumline' }, h('span', { class: 'lb' }, e.kind === 'even' ? t('sum.even') : cls ? t(`sum.${cls}`) : t('list.amount')), e.amount == null ? h('span', { class: 'hint wide' }, t('problem.price')) : h('b', { class: `num big ${cls}` }, money(e.amount, digits()), ' ', h('small', {}, S.view.calc.currency)))]
  }, 'stack')),
  h('section', { id: 'est-stay' }, h('h2', {}, t('est.stay_title')), live2(null, () => { const e = estOf(); return ['work', 'idle', 'stay'].map((x) => line(t(`est.${x}`), e[x] == null ? '—' : dayCount(e[x]), x === 'stay' ? 'strong' : '')) }, 'stack')),
  part(() => [S.view.estimate.total, settled()], () => {
    const e = S.view.estimate.total
    return settled() > 1 && e.amount != null && h('section', {}, h('div', { class: 'g sumline' }, h('h2', {}, t('est.all')), h('b', { class: `num big ${kindClass(e.kind)}` }, money(e.amount, digits()), ' ', h('small', {}, S.view.calc.currency))))
  }, 'stack')]
}

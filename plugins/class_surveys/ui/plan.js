// Taking together: what can be done in one visit, and which port does it best. The dates are the plugin's own sums and show at once;
// the reason the model writes comes after.
function openPlan(vessel) {
  let data = null, saved = [], advice = null, failed = null, turn = 0
  const p = openPanel({ width: 640, name: 'plan', draw: () => ({ title: t('plan.title'), sub: data?.vessel.name, body: body() }) })
  const body = () => {
    if (failed) return nothing(errorText(failed), btn(t('error.retry'), () => start()))
    if (!data) return h('div', { class: 'wait' }, spin(), t('common.loading'))
    if (!data.groups.length) return nothing(t('plan.empty'))
    const rows = h('section', {}, h('h3', {}, t('vessel.ports')), !data.ports.length && h('p', { class: 'hint before' }, t('plan.no_ports')), portRows(saved, vessel))
    return data.ports.length ? [groups(), ports(), rows] : [rows, groups()]
  }
  const book = (items, port, cls, extra) => btn(t('plan.book'), () => openBooking({ vessel, items: items.map((i) => i.id), port }), cls, extra)
  const groups = () => h('section', {}, h('h3', {}, t('plan.groups')), data.groups.map((g, n) => h('div', { class: 'group' },
    h('header', {}, h('b', { class: g.now ? 'miss' : 'date' }, g.now ? t('plan.now') : t('plan.period', { from: g.from, to: g.to })), g.now && h('span', { class: 'hint' }, t('plan.earliest')), g.items.length === 1 && h('span', { class: 'tag' }, t('plan.single')), h('span', { class: 'gap' }),
      !data.ports.length && book(g.items, null, n ? 'small' : 'fill small', { 'data-key': `group-${n}` })),
    h('ul', {}, g.items.map((i) => h('li', { 'data-id': `item-${i.id}` }, statePic(i.state, { size: 15, named: true }), h('span', { class: 'grow' }, link(itemTitle(i), () => openItem(i.id), { class: 'link plain' }), i.or_mid && [' ', h('span', { class: 'tag' }, t('item.or_mid'))]), h('span', { class: 'date' }, i.due)))))))
  const counted = (k, n) => [t(k), n > 0 && ` ${comma(n)}`]
  const names = (list) => h('ul', {}, list.map((i) => h('li', { 'data-id': `item-${i.id}` }, itemTitle(i))))
  /** The order is the sum's own, so nothing moves under the pointer when the advice comes. */
  const ports = () => {
    const best = data.ports.some((x) => x.id === advice?.port) ? advice.port : data.pick
    return h('section', {}, h('h3', {}, t('plan.ports')), data.ports.map((x) => h('div', { class: 'group port' + (x.id === best ? ' best' : ''), 'data-id': `port-${x.id}`, 'data-port': x.id },
      h('header', {}, h('b', {}, x.port), h('span', { class: 'date hint' }, t('plan.period', { from: x.arrive, to: x.depart })), x.id === best && h('span', { class: 'tag sea' }, t('plan.pick')), h('span', { class: 'gap' }),
        book(x.can, x, x.id === best ? 'fill small' : 'small', { disabled: !x.can.length, 'data-key': `port-${x.id}` })),
      h('div', { class: 'compare' },
        h('div', {}, h('span', { class: 'hint' }, counted('plan.can', x.can.length)), x.can.length ? names(x.can) : h('p', { class: 'hint' }, t('plan.none_can'))),
        h('div', {}, h('span', { class: 'hint' }, counted('plan.miss', x.miss.length)), x.miss.length ? h('div', { class: 'miss' }, names(x.miss)) : h('p', {}, t('plan.none')))),
      x.id === best && h('div', { class: 'why', 'aria-live': 'polite' }, svg('spark'), advice ? h('div', {}, advice.why, advice.by === 'rules' && h('div', { class: 'hint' }, t('plan.by_rules'))) : h('div', { class: 'wait' }, spin(), t('plan.thinking'))))))
  }
  async function start(own) {
    const mine = ++turn, before = JSON.stringify(data)
    let got, all
    try { [got, all] = await Promise.all([call('plan', { vessel }), call('vessel', { id: vessel })]) } catch (e) {
      if (mine !== turn) return
      if (isGone(e)) return leavePanel(p, e, own)
      if (data) sayError(e); else { failed = e; p.redraw() }
      return
    }
    if (mine !== turn) return
    failed = null
    saved = all.ports
    data = got
    // The model is asked again only when there is something new to weigh.
    const news = JSON.stringify(got) !== before
    if (news) advice = null
    p.redraw()
    if (!news || !data.pick || !data.groups.length) return
    let said
    try { said = await call('plan.advise', { vessel }) } catch (e) { console.error(e); said = { port: data.pick, why: '', by: 'rules' } }
    if (JSON.stringify(data) !== JSON.stringify(got)) return
    advice = said
    p.redraw()
  }
  p.reread = start
  start()
}

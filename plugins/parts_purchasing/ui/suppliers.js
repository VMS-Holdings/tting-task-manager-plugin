// Who sells the parts: a list beside one supplier with its ratings and orders.
const FIRMS = { text: '', hidden: false }
/** Ratings that are being written, by supplier: looking at another one keeps them. */
const RATES = new Map()

const starsOf = (n) => h('span', { class: 'stars', 'aria-hidden': 'true' }, [1, 2, 3, 4, 5].map((i) => h('span', { class: i <= Math.round(Number(n)) ? null : 'off' }, svg('star', 14))))
const rateSays = (s) => (s.asked > 0 ? new Intl.NumberFormat(lang, { style: 'percent', maximumFractionDigits: 0 }).format(s.answered / s.asked) : t('common.none'))
const supplierFields = (s) => Object.fromEntries(['name', 'contact', 'email', 'phone', 'currency', 'memo', 'hidden'].map((k) => [k, s?.[k] ?? (k === 'currency' ? F.prefs.base : k === 'hidden' ? false : '')]))

/** Adds a supplier, or changes `supplier`. `done` gets the saved one. */
function supplierWin({ supplier = null, name = '', done }) {
  const f = { ...supplierFields(supplier), ...(name && { name }) }, was = supplierFields(supplier)
  let bad = null
  const send = async () => {
    bad = f.name.trim() ? null : t('common.required')
    if (bad) { win.draw(); return win.box.querySelector('[data-first]').focus() }
    await keep('suppliers.save', { id: supplier?.id ?? null, ver: supplier?.ver ?? null, fields: f }, (r) => { win.close(true); say(t('common.saved')); done?.(r) }, () => win.close(true))
  }
  const text = (k, extra = {}) => field(t('suppliers.' + k), input(f[k], (v) => { f[k] = v }, { maxlength: 200, ...extra }))
  const win = openWin({
    title: () => (supplier ? t('suppliers.edit') : t('suppliers.add')), w: 520, dirty: () => differs(f, was),
    body: () => h('div', { class: 'form' }, field(t('suppliers.name'), input(f.name, (v) => { f.name = v }, { maxlength: 120, 'data-first': true, required: true }), { wide: true, bad }),
      text('contact'), field(t('suppliers.currency'), pick(f.currency, F.currencies.map((c) => [c.code, c.code]), (v) => { f.currency = v })), text('email', { type: 'email' }), text('phone', { type: 'tel' }),
      field(t('suppliers.memo'), h('textarea', { rows: 2, maxlength: 2000, value: f.memo, oninput: (e) => { f.memo = e.target.value } }), { wide: true })),
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(supplier ? t('common.save') : t('suppliers.add_it'), send, 'main')],
  })
}

const firmRow = (s, on) => h('li', { class: 'doc firm-row' + (on ? ' on' : ''), 'data-id': s.id }, h('button', { type: 'button', 'aria-current': on ? 'true' : null, onclick: () => go(`suppliers/${s.id}`) },
  h('span', { class: 'l1' }, h('b', { class: 'clip' }, s.name), s.hidden && state(t('suppliers.hidden')), s.sample && sampleTag()), h('span', { class: 'r' }, s.currency),
  h('span', { class: 'l2' }, s.stars != null ? [starsOf(s.stars), h('span', { class: 'num' }, s.stars)] : t('suppliers.no_stars')), h('span', { class: 'r num' }, t('suppliers.answers', { rate: rateSays(s) }))))

function rateForm(s) {
  const RATE = RATES.get(s.id) ?? { stars: 0, reason: '', bad: null }
  RATES.set(s.id, RATE)
  const send = async () => {
    RATE.bad = RATE.stars <= 2 && !RATE.reason.trim() ? t('suppliers.why_low') : null
    if (RATE.bad) { redraw(); return byId('rate-reason').focus() }
    await act(async () => { await call('suppliers.rate', { id: s.id, stars: RATE.stars, reason: RATE.reason }); RATES.delete(s.id) })
  }
  return h('div', { class: 'rate' }, h('div', { class: 'stars pick-stars', role: 'group', 'aria-label': t('suppliers.stars') }, [1, 2, 3, 4, 5].map((n) => h('button', { type: 'button', class: n <= RATE.stars ? null : 'off', 'aria-pressed': n === RATE.stars, 'aria-label': t('suppliers.n_stars', { n }), title: t('suppliers.n_stars', { n }), onclick: () => { Object.assign(RATE, { stars: n, bad: null }); redraw() } }, svg('star', 20)))),
    RATE.stars > 0 && [input(RATE.reason, (v) => { RATE.reason = v }, { id: 'rate-reason', maxlength: 500, 'aria-label': t('suppliers.reason'), placeholder: t('suppliers.reason'), 'aria-invalid': RATE.bad ? 'true' : null }), btn(t('suppliers.rate'), send), RATE.bad && h('span', { class: 'late sub' }, RATE.bad)])
}
function firmPage(s) {
  const unrate = async (r) => { if (await confirmAsk(t('suppliers.unrate_title'), r.reason || t('suppliers.n_stars', { n: r.stars }), t('common.delete'), true)) act(() => call('suppliers.unrate', { rating_id: r.id })) }
  const hide = () => keep('suppliers.save', { id: s.id, ver: s.ver, fields: { ...supplierFields(s), hidden: !s.hidden } }, () => {}, () => {})
  return docPage({
    back: 'suppliers', tags: [s.hidden && state(t('suppliers.hidden')), s.sample && sampleTag()], meta: s.currency, title: s.name,
    act: btn([svg('pen', 15), t('common.edit')], () => supplierWin({ supplier: s })),
    more: () => [[s.hidden ? t('suppliers.show_again') : t('suppliers.hide'), hide], !s.used && [t('common.delete'), async () => { const r = await act(() => call('suppliers.delete', { id: s.id })); if (r) { go('suppliers'); sayUndo(t('common.deleted'), r) } }, { danger: true, icon: 'trash' }]],
    body: [
      h('div', { class: 'cards figures' }, card('star', t('suppliers.stars'), [h('b', {}, s.stars ?? t('suppliers.no_stars')), s.stars != null && h('span', { class: 'sub' }, t('suppliers.n_ratings', { n: s.ratings.length }))]),
        card('quotes', t('suppliers.rate_of'), [h('b', {}, rateSays(s)), s.asked > 0 && h('span', { class: 'sub' }, t('suppliers.of_asked', { asked: s.asked, answered: s.answered }))]),
        card('orders', t('nav.orders'), [h('b', {}, t('suppliers.n_orders', { n: s.orders.length })), s.orders[0] && h('span', { class: 'sub' }, t('suppliers.last_order', { date: date(s.orders[0].date) }))])),
      facts([[t('suppliers.contact'), s.contact], [t('suppliers.phone'), s.phone], [t('suppliers.email'), s.email], [t('suppliers.memo'), s.memo]]),
      h('div', { class: 'bar' }, h('h2', {}, t('suppliers.stars'))), rateForm(s),
      s.ratings.length > 0 && h('ul', { class: 'lines ratings' }, s.ratings.map((r) => h('li', { 'data-id': r.id }, h('span', { role: 'img', 'aria-label': t('suppliers.n_stars', { n: r.stars }) }, starsOf(r.stars)), h('span', { class: 'reason' }, r.reason), h('span', { class: 'sub num' }, shortDate(r.date)), icoBtn('trash', t('common.delete'), () => unrate(r))))),
      h('div', { class: 'bar' }, h('h2', {}, t('suppliers.orders'))),
      s.orders.length ? h('ul', { class: 'lines', id: 'supplier-orders' }, s.orders.map((o) => h('li', { 'data-id': o.id }, h('button', { class: 'todo', type: 'button', onclick: () => go(`orders/${o.id}`) }, stateOf('order_state', o.state), h('span', { class: 'clip' }, h('span', { class: 'strong num' }, o.number), ' ', h('span', { class: 'sub num' }, shortDate(o.date))), h('b', { class: 'num' }, money(o.total, o.currency)))))) : h('p', { class: 'nothing' }, t('suppliers.no_orders')),
    ],
  })
}
SCREENS.suppliers = {
  async load(id) {
    const [list, one] = await Promise.all([call('suppliers.list', { text: FIRMS.text, hidden: FIRMS.hidden }), docOf('suppliers.get', id)])
    return { rows: list.rows, one }
  },
  draw(d, id) {
    const add = (cls = '') => btn([svg('plus'), t('suppliers.add')], () => supplierWin({ done: (r) => go(`suppliers/${r.id}`) }), cls, { id: 'add-supplier' })
    const none = !d.rows.length && !FIRMS.text && !FIRMS.hidden
    if (none && !d.one && !F.suppliers.length) return [topBar(t('nav.suppliers')), h('div', { class: 'scroll whole' }, emptyBox(t('suppliers.empty'), [add('main')]))]
    const page = id && d.one?.id === id ? firmPage(d.one) : id ? h('div', { class: 'page' }, h('div', { class: 'load' }, spin(), t('common.loading'))) : blankPage(t('suppliers.choose'))
    return [topBar(t('nav.suppliers'), h('span', { class: 'gap' }), add()), split('suppliers', {
      tools: h('div', { class: 'tools' }, finder(FIRMS.text, t('suppliers.find'), (text) => { FIRMS.text = text; reread() }, { id: 'find-suppliers' }), h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: FIRMS.hidden, onchange: (e) => { FIRMS.hidden = e.target.checked; reread() } }), t('suppliers.with_hidden'))),
      rows: d.rows.length ? d.rows.map((s) => firmRow(s, s.id === id)) : h('li', { class: 'none' }, t('suppliers.none_found')), page, open: !!id,
    })]
  },
}

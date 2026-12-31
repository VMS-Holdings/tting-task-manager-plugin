// Taking in money: a new payment, a changed one, a refund.
const { openPayment } = (() => {
/** What an unpaid thing is called: the opening balance and a refund have no number. */
const openName = (o) => o.kind === 'sale' ? o.number : t(o.kind === 'opening' ? 'ledger.opening' : 'ledger.lone_refund')

async function openPayment({ id = null, customer_id = null, sale_id = null, amount = null } = {}) {
  let old = null, linked = null
  try {
    if (id) old = await call('payment.get', { id })
    const at = old ? old.sale_id : sale_id
    if (at) linked = (await call('sale.get', { id: at })).sale
  } catch (e) { sayError(e); return load() }
  const from = (p) => ({ customer_id: p.customer_id, customer: p.customer, date: p.date, amount: Math.abs(p.amount), refund: p.amount < 0, method: p.method, sale_id: p.sale_id, payer: p.payer, memo: p.memo })
  const s = old ? from(old) : { customer_id: customer_id ?? linked?.customer_id ?? null, customer: '', date: S.today, amount, refund: false, method: 'bank', sale_id, payer: '', memo: '' }
  s.customer ||= customerOf(s.customer_id)?.name ?? linked?.customer ?? ''

  let turn = 0, timer, got = null, sheet, amountBox
  const places = h('div', { class: 'opens' }), sum = h('div', { class: 'outcome', 'aria-live': 'polite' })
  const args = (x = s) => ({ id, customer_id: x.customer_id, date: x.date, amount: typeof x.amount === 'number' && !Number.isNaN(x.amount) ? (x.refund ? -Math.abs(x.amount) : x.amount) : null, method: x.method, sale_id: x.refund ? null : x.sale_id, payer: x.payer, memo: x.memo })

  function check(wait = 150) {
    clearTimeout(timer)
    const mine = ++turn
    if (!s.customer_id) { got = null; return drawSpots() }
    timer = setTimeout(async () => {
      try {
        const now = await call('payment.check', args())
        if (mine !== turn) return
        got = now
        drawSpots()
      } catch (e) { if (mine === turn) sayError(e) }
    }, wait)
  }
  function drawSpots() { drawOpens(); drawSum() }
  function drawOpens() {
    const at = keyOf(document.activeElement)
    if (!got || s.refund) return places.replaceChildren()
    const row = (key, on, onpick, ...inside) => h('li', { 'data-id': key }, h('button', { type: 'button', class: 'pickrow', 'data-key': key, 'aria-pressed': String(on), onclick: onpick }, inside))
    const gone = s.sale_id && !got.open.some((o) => o.sale_id === s.sale_id) && linked?.id === s.sale_id && linked
    places.replaceChildren(h('div', { class: 'field', role: 'group', 'aria-label': t('pay.sale') }, h('span', { class: 'name' }, t('pay.sale')), h('ul', {},
      row('open-any', !s.sale_id, () => { s.sale_id = null; check(0) }, h('span', { class: 'who' }, t('pay.oldest')), !got.open.length && h('span', { class: 'hint' }, t('pay.open_none'))),
      gone && row('open-kept', true, () => {}, h('span', { class: 'who' }, dayText(gone.date), ' ', h('span', { class: 'sub' }, gone.number)), ' ', h('span', { class: 'num' }, money(gone.total))),
      got.open.map((o, n) => row('open-' + (o.sale_id ?? n), !!o.sale_id && o.sale_id === s.sale_id, () => {
        s.sale_id = o.sale_id ?? null
        s.amount = o.left
        amountBox.value = inBox(o.left, placesOf())
        amountBox.dispatchEvent(new Event('input', { bubbles: true }))
        check(0)
      }, h('span', { class: 'who' }, dayText(o.date), ' ', h('span', { class: 'sub' }, openName(o))), ' ', h('span', { class: 'num' }, money(o.left), ' ',
        o.overdue_days > 0 && h('span', { class: 'sub warn' }, t('paid.late', { n: o.overdue_days }))))))))
    if (at) places.querySelector(at)?.focus({ preventScroll: true })
  }
  function drawSum() {
    const has = args().amount != null
    sum.replaceChildren(...[
      got && h('p', { class: 'line' }, has ? t('pay.balance', { before: money(got.balance), after: money(got.after) }) : got.balance < 0 ? t('form.now_prepaid', { amount: money(-got.balance) }) : t('form.now', { amount: money(got.balance) })),
      got && has && got.prepaid > 0 && h('p', { class: 'hint' }, t('pay.prepaid', { amount: money(got.prepaid) })),
      got?.same && h('p', { class: 'note' }, t('pay.same')),
    ].filter(Boolean))
  }

  function choose(c, el) {
    el.value = c.name
    s.customer = c.name
    if (s.customer_id === c.id) return
    s.customer_id = c.id
    s.sale_id = null
    // Not by an `input` event: that would open the list again.
    delete sheet.bad.customer_id
    noteBad()
    check(0)
  }
  function customerBox() {
    return findBox({ id: 'pay-customer', value: s.customer, placeholder: t('form.customer_find'),
      list: (words) => S.customers.filter((c) => !c.hidden && (sameKey(words) === sameKey(customerOf(s.customer_id)?.name) || fits(c.name, words))).slice(0, 40)
        .map((c) => ({ key: c.id, label: c.name, hint: c.balance ? money(c.balance) : '', pick: (el) => choose(c, el) })),
      ontype: (words) => {
        s.customer = words
        const c = S.customers.find((x) => sameKey(x.name) === sameKey(words))
        if ((c?.id ?? null) === s.customer_id) return
        s.customer_id = c?.id ?? null
        s.sale_id = null
        check()
      } })
  }

  async function save() {
    if (Number.isNaN(s.amount)) return showBad({ amount: { key: 'bad.number' } })
    const out = await run(() => call('payment.save', id ? { id, ...newIn(args(), args(sheet.base)) } : args()))
    if (!out || topSheet() !== sheet) return
    if (out.wrong) return showBad(out.wrong)
    shutSheet()
    say(t('pay.saved'))
  }
  const drop = once(async () => {
    const { customers: [c] } = await call('payment.delete_check', { ids: [id] })
    if (!await confirmAsk(t('pay.delete_title'), t('pay.delete_body', { customer: c.name, before: money(c.before), after: money(c.after) }), t('act.delete'), true)) return
    await owned(async () => {
      if (!await run(() => call('payment.delete', { ids: [id] }))) return
      if (topSheet() === sheet) shutSheet()
      say(t('pay.deleted'))
    })
  })
  /** Brings the boxes up to what is saved now. */
  async function renew() {
    const now = id ? from(await call('payment.get', { id })) : null
    const to = now && same(s.sale_id, sheet.base.sale_id) ? now.sale_id : s.sale_id
    const found = to ? await call('sale.get', { id: to }).catch((e) => { if (!isGone(e)) throw e }) : null
    return () => {
      const both = !!now && merge(s, sheet.base, now)
      // A sale is of one customer: the one saved now does not go with another customer chosen here.
      if (now && s.customer_id !== now.customer_id && s.sale_id === now.sale_id) s.sale_id = null
      linked = found?.sale ?? null
      const lost = !!s.sale_id && s.sale_id === to && !found, nobody = !!s.customer_id && s.customer_id !== now?.customer_id && !customerOf(s.customer_id)
      if (lost) s.sale_id = null
      if (nobody) Object.assign(s, { customer_id: null, customer: '', sale_id: null })
      drawSheets()
      check(0)
      if (nobody || lost) say(t(nobody ? 'gone.picked_customer' : 'gone.picked_sale'), { error: true, ms: 8000 })
      else if (both) sayBoth()
      return both || nobody || lost
    }
  }

  sheet = openSheet({
    id: 'payment', place: id && `payment-${id}`, title: () => t(id ? 'pay.edit' : 'pay.new'), state: s, submit: save, renew, gone: 'gone.payment',
    make: () => {
      amountBox = moneyBox(s.amount, (n) => { s.amount = n; check() }, { id: 'pay-amount', 'data-first': !!s.customer_id })
      return [
        field('customer_id', t('pay.customer'), customerBox()),
        h('div', { class: 'pair' },
          field('date', t('pay.date'), dateBox(s.date, { id: 'pay-date', typed: (v) => { s.date = v; check() } })),
          field('amount', t('pay.amount'), amountBox)),
        sum,
        places,
        h('div', { class: 'pair' },
          field('method', t('pay.method'), select(s.method, ['bank', 'cash', 'card', 'other', 'adjust'].map((m) => [m, t('method.' + m)]), (v) => { s.method = v; check() }, { id: 'pay-method' })),
          field('payer', t('pay.payer'), textBox(s, 'payer', { id: 'pay-payer' }))),
        field('memo', t('pay.memo'), textBox(s, 'memo', { id: 'pay-memo' })),
        h('div', { class: 'field' }, tick(s.refund, [t('pay.refund'), h('span', { class: 'hint' }, t('pay.refund_hint'))], (on) => { s.refund = on; check(0) }, { id: 'pay-refund' })),
      ]
    },
    foot: () => [btn(t('act.save'), null, 'accent', { type: 'submit', id: 'pay-save' }), id && [h('span', { class: 'gap' }), btn(t('act.delete'), drop, 'danger quiet', { id: 'pay-delete' })]],
    onclose: () => { clearTimeout(timer); turn++ },
  })
  check(0)
}
return { openPayment }
})()

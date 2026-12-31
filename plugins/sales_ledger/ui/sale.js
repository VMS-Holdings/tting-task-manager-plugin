// A sale as its statement, what came in for it, and several of them on one sheet.
const { openSale, openBundle } = (() => {
  const paperOf = (made) => {
    const paper = h('div', { id: 'statement' })
    // The server escapes everything a person wrote in it.
    paper.innerHTML = made.html
    return paper
  }
  const fileOf = (ids) => btn([svg('download', 15), t('sale.file')], once(async () => saveMade(await call('statement.file', { ids }), t('sale.print_hint'))), 'accent', { id: 'sale-file' })
  const textOf = (made) => btn([svg('copy', 15), t('sale.text')], () => copyText(made.text), '', { id: 'sale-text' })

  async function openSale(id) {
    let got, made
    const read = async () => { const now = await Promise.all([call('sale.get', { id }), call('statement', { ids: [id] })]); return () => { [got, made] = now } }
    try { (await read())() } catch (e) { sayError(e); return load() }

    const make = () => {
      const { sale, filled_by: filled, returns } = got
      const line = (day, what, amount, open, key) => h('li', { 'data-id': key }, h('button', { type: 'button', 'data-key': key, onclick: open }, h('span', {}, dayShort(day)), h('span', { class: 'sub' }, what), h('b', {}, money(amount)), svg('open', 14)))
      return h('div', { class: 'saleview' },
        h('div', { class: 'sheetpaper' }, paperOf(made)),
        h('section', { class: 'paidside' },
          h('div', { class: 'bar' }, h('h3', {}, t('sale.state')), h('span', { class: 'tags' }, paidTags(sale)), sale.paid.left > 0 && !sale.is_return && h('b', {}, t('sale.left', { amount: money(sale.paid.left) }))),
          sale.origin && h('p', {}, `${t('sale.origin')} `, link(t('sale.open_origin', { number: sale.origin.number }), () => openSale(sale.origin.id), { id: 'sale-origin' })),
          !sale.is_return && sale.total > 0 && [h('h3', {}, t('sale.filled_by')), filled.length ? h('ul', { class: 'prices' }, filled.map((p) => line(p.date, p.method ? t('method.' + p.method) : '', p.amount, () => openPayment({ id: p.payment_id }), `filled-${p.payment_id}`))) : !(got.filled_other > 0) && h('p', { class: 'hint' }, t('sale.filled_none')), got.filled_other > 0 && h('p', { class: 'hint' }, t('sale.filled_other', { amount: money(got.filled_other) }))],
          returns.length > 0 && [h('h3', {}, t('sale.returns')), h('ul', { class: 'prices' }, returns.map((r) => line(r.date, r.number, r.total, () => openSale(r.id), `return-${r.id}`)))]))
    }
    const foot = () => {
      const { sale } = got
      return [fileOf([id]), textOf(made),
        !sale.is_return && sale.paid.left > 0 && btn(t('sale.pay'), () => openPayment({ customer_id: sale.customer_id, sale_id: id, amount: sale.paid.left }), '', { id: 'sale-pay' }),
        !sale.is_return && btn(t('sale.return'), () => openSaleForm({ as: 'return', id }), '', { id: 'sale-return' }),
        h('span', { class: 'acts last' }, btn(t('sale.again'), () => openSaleForm({ as: 'copy', id }), 'quiet', { id: 'sale-again' }), btn(t('act.edit'), () => openSaleForm({ as: 'edit', id }), 'quiet', { id: 'sale-edit' }), btn(t('act.delete'), remove, 'quiet danger', { id: 'sale-delete' }))]
    }
    const remove = once(async () => {
      const { customers: [c], payments, returns } = await call('sale.delete_check', { ids: [id] })
      if (!await confirmAsk(t('sale.delete_title'), inRow(t('sale.delete_body', { customer: c.name, before: money(c.before), after: money(c.after) }), payments + returns > 0 && t('sale.delete_links')), t('act.delete'), true)) return
      await owned(async () => {
        if (!await run(() => call('sale.delete', { ids: [id] }))) return
        if (topSheet() === sheet) shutSheet()
        say(t('sale.deleted'))
      })
    })
    const sheet = openSheet({ id: 'sale', place: `sale-${id}`, gone: 'gone.sale', title: () => `${t('sale.title')} ${got.sale.number}`, wide: true, make, foot, renew: async () => {
      const keep = await read()
      return () => { keep(); drawSheets() }
    } })
    byId('sale-file')?.focus({ preventScroll: true })
  }

  async function openBundle(ids) {
    let made
    try { made = await call('statement', { ids }) } catch (e) { return sayError(e) }
    openSheet({ id: 'sale', place: `bundle-${ids.join('.')}`, gone: 'gone.sale', title: () => t('sale.bundle'), wide: true, make: () => h('div', { class: 'saleview' }, h('div', { class: 'sheetpaper' }, paperOf(made))), foot: () => [fileOf(ids), textOf(made)],
      renew: async () => { const now = await call('statement', { ids }); return () => { made = now; drawSheets() } } })
    byId('sale-file')?.focus({ preventScroll: true })
  }
  return { openSale, openBundle }
})()

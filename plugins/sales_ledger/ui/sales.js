// The first tab: three numbers, the text to read or its draft, and the sales so far.
const salesView = (() => {
  const PAGE = 50, BUNDLE = 50
  const F = { text: '', customer_id: null, period: 'all', from: '', to: '', status: '', item_id: null, item_name: null }
  let parts = null, L = null, asked = 0, timer = 0, shown = PAGE, toList = false, filterSign = ''
  const picked = new Set()

  // ---------- the filter ----------
  const filter = (today) => {
    const { from, to } = spanOf(F.period, F.from, F.to, today)
    return Object.fromEntries(Object.entries({ customer_id: F.customer_id, item_id: F.item_id, item_name: F.item_name, from, to, status: F.status, text: F.text.trim() }).filter(([, v]) => v != null && v !== ''))
  }
  const filtered = () => Object.keys(filter()).length > 0
  function reset(next = {}) {
    Object.assign(F, { text: '', customer_id: null, period: 'all', from: '', to: '', status: '', item_id: null, item_name: null }, next)
    if (F.from || F.to) F.period = 'custom'
    if (parts) parts.search.value = F.text
    shown = PAGE
    picked.clear()
  }
  function change(next, ms = 0) {
    Object.assign(F, next)
    shown = PAGE
    picked.clear()
    drawFilter()
    clearTimeout(timer)
    timer = setTimeout(look, ms)
  }
  function enter({ filter: f } = {}) {
    if (!f) return
    reset(f)
    toList = true
  }

  /** What the list is of can be deleted elsewhere: then it is of all of them again. */
  function known(s) {
    const lost = [['customer_id', s.customers], ['item_id', s.items]].filter(([k, list]) => F[k] != null && !list.some((x) => x.id === F[k]))
    for (const [k] of lost) F[k] = null
    if (lost.length) sayGone('gone.filter')
  }
  /** An answer to another filter than the last one asked for is dropped. */
  async function read(s) {
    known(s)
    const mine = ++asked, want = filter(s.today)
    try {
      let got = await call('sales.list', { ...want, limit: shown, offset: 0 })
      // The server may give fewer at once than asked for.
      while (mine === asked && got.rows.length < Math.min(shown, got.count)) {
        const more = await call('sales.list', { ...want, limit: PAGE, offset: got.rows.length })
        if (!more.rows.length) break
        got = { ...got, rows: [...got.rows, ...more.rows] }
      }
      return () => {
        if (mine !== asked) return
        L = got
        for (const id of picked) if (!L.rows.some((r) => r.id === id)) picked.delete(id)
      }
    } catch (e) {
      if (mine !== asked) return () => {}
      throw e
    }
  }
  function fill() {
    if (parts.list.hidden || !L) return
    drawFilter()
    drawRows()
    if (toList) { toList = false; reveal(parts.list) }
  }

  // ---------- drawing ----------
  /** The boxes of the filter are made once, so that typing in them is never cut off. */
  function make() {
    parts = {
      head: h('div', { id: 'sales-head' }), read: h('div', { id: 'sales-read' }), start: h('div', { class: 'start' }),
      list: h('section', { class: 'card', id: 'sales-list' }), title: h('header'), filters: h('div', { class: 'salefilters' }), rows: h('div', { id: 'sales-rows' }),
      search: h('input', { type: 'search', id: 'sale-search', autocomplete: 'off', oninput: (e) => change({ text: e.target.value }, 200) }),
      who: h('span'), when: h('span'), what: h('span'), days: h('span', { class: 'days' }), more: h('span', { class: 'acts' }),
    }
    parts.filters.append(h('label', { class: 'search' }, svg('search', 15), parts.search), parts.who, parts.when, parts.what, parts.days, parts.more)
    parts.list.append(parts.title, parts.filters, parts.rows)
    put('view-sales', parts.head, parts.read, parts.start, parts.list)
  }
  function draw() {
    if (!parts) make()
    const d = S.draft, checking = d && (d.state === 'applied' || (d.state === 'ready' && !d.nothing)), first = S.empty && !checking
    byId('view-sales').classList.toggle('first', first)
    first ? parts.head.replaceChildren(h('h1', {}, t('sales.empty'))) : drawTop()
    parts.start.replaceChildren(...(first && d?.state !== 'reading' ? [btn(t('sample.load'), loadSample, '', { id: 'sample-load' }), btn(t('sales.new'), () => openSaleForm({}), 'quiet', { id: 'sale-new' })] : []))
    checking ? draftView.draw(parts.read) : composer.draw(parts.read)
    parts.list.hidden = first
    if (first) return parts.title.replaceChildren()
    drawTitle()
    drawFilter()
    if (L) drawRows()
  }
  function drawTop() {
    const { month, change: diff, receivable, prepaid, overdue, overdue_customers: places } = S.top
    const sum = (tab, name, amount, under, cls = '') => h('button', { class: 'sum', type: 'button', id: 'top-' + name, onclick: () => goTab(tab) }, h('span', { class: 'name' }, t('top.' + name)), h('strong', {}, money(amount)), h('span', { class: 'sub ' + cls }, under))
    parts.head.replaceChildren(h('div', { class: 'sums' },
      sum('report', 'month', month, diff == null ? t('top.nothing_before') : t('top.versus_last', { change: percent(diff, true) }), diff == null ? '' : diff < 0 ? 'down' : 'up'),
      sum('receive', 'receivable', receivable, prepaid > 0 ? `${t('top.prepaid')} ${money(prepaid)}` : '\u00a0'),
      sum('receive', 'overdue', overdue, places > 0 ? t('top.places', { n: places }) : t('top.none_overdue'), places > 0 ? 'warn' : '')))
  }
  function drawTitle() {
    parts.title.replaceChildren(h('h2', {}, t('sales.title')), h('div', { class: 'acts' },
      btn(t('act.export'), once(async () => saveMade(await call('export', { what: 'sales', ...filter() }))), 'quiet', { id: 'sales-export', disabled: !L?.count }),
      btn([svg('plus', 15), t('sales.new')], () => openSaleForm({ customer_id: F.customer_id }), '', { id: 'sale-new' })))
  }
  function drawFilter() {
    parts.search.placeholder = t('sales.search')
    parts.search.setAttribute('aria-label', t('sales.search'))
    // Made again only when they are others: one of them may be open.
    const sign = JSON.stringify([lang, F.customer_id, F.period, F.status, S.customers.map((c) => [c.id, c.name])])
    if (sign !== filterSign) still(() => {
      filterSign = sign
      parts.who.replaceChildren(select(F.customer_id, [['', t('sales.all_customers')], ...S.customers.map((c) => [c.id, c.name])], (v) => change({ customer_id: v ? S.customers.find((c) => String(c.id) === v).id : null }), { id: 'sale-customer', 'aria-label': t('sales.customer') }))
      parts.when.replaceChildren(select(F.period, ['all', ...PERIODS].map((p) => [p, t('period.' + p)]), (v) => {
        const was = spanOf(F.period, F.from, F.to)
        change({ period: v, ...(v === 'custom' && was) })
      }, { id: 'sale-period', 'aria-label': t('sales.period') }))
      parts.what.replaceChildren(select(F.status, [['', t('sales.all')], ['unpaid', t('sales.unpaid')], ['overdue', t('sales.overdue')], ['return', t('sales.returns')]], (v) => change({ status: v }), { id: 'sale-status', 'aria-label': t('sales.status') }))
    })
    const custom = F.period === 'custom', key = custom ? lang : ''
    if (parts.days.dataset.key !== key || (custom && !parts.days.contains(document.activeElement))) {
      parts.days.dataset.key = key
      parts.days.replaceChildren(...(custom ? [dateBox(F.from, { id: 'sale-from', 'aria-label': t('period.from'), typed: (v) => change({ from: v }) }), h('span', { 'aria-hidden': 'true' }, '~'), dateBox(F.to, { id: 'sale-to', 'aria-label': t('period.to'), typed: (v) => change({ to: v }) })] : []))
    }
    parts.days.hidden = !custom
    const item = F.item_id != null ? itemOf(F.item_id)?.name : F.item_name
    parts.more.replaceChildren(...[item && h('button', { type: 'button', class: 'chip', id: 'sale-item', 'aria-label': `${t('sales.item')}: ${item}. ${t('sales.clear_filter')}`, onclick: () => change({ item_id: null, item_name: null }) }, `${t('sales.item')}: ${item}`, svg('x', 13)),
      filtered() && btn(t('sales.clear_filter'), clear, 'quiet small', { id: 'sale-clear' })].filter(Boolean))
  }
  function clear() {
    reset()
    drawFilter()
    look()
  }

  function drawRows() {
    drawTitle()
    if (!L.count) {
      const none = filtered()
      parts.rows.replaceChildren(h('div', { class: 'empty' }, h('p', {}, t(none ? 'sales.no_match' : 'sales.empty')), h('div', { class: 'acts' }, none ? btn(t('sales.clear_filter'), clear) : btn(t('sales.new'), () => openSaleForm({})))))
      parts.filters.hidden = !none
      return
    }
    parts.filters.hidden = false
    const open = (id) => (e) => { if (!e.target.closest('input, label, button')) openSale(id) }
    parts.rows.replaceChildren(
      h('p', { class: 'hint count' }, `${t('sales.count', { n: L.count })} · ${t('sales.total')} ${money(L.total)}`),
      h('table', { class: 'list cards' },
        h('thead', {}, h('tr', {}, h('th', { class: 'tickcell' }), ...['date', 'number', 'customer', 'item'].map((k) => h('th', { scope: 'col' }, t('sales.' + k))), h('th', { scope: 'col', class: 'num' }, t('sales.total')), h('th', { scope: 'col', class: 'state' }, t('sales.paid_state')))),
        h('tbody', {}, L.rows.map((r) => h('tr', { 'data-id': r.id, 'data-open': true, onclick: open(r.id) },
          h('td', { class: 'tickcell' }, h('label', {}, h('input', { type: 'checkbox', id: 'sale-pick-' + r.id, checked: picked.has(r.id), 'aria-label': t('sales.select', { number: r.number }), onchange: (e) => { e.target.checked ? picked.add(r.id) : picked.delete(r.id); drawPicked() } }))),
          h('td', { 'data-label': t('sales.date'), class: 'day' }, dayShort(r.date)),
          h('td', { 'data-label': t('sales.number'), class: 'sub no' }, r.number),
          h('td', { class: 'head' }, h('button', { type: 'button', class: 'name', id: 'sale-row-' + r.id, 'aria-label': `${r.customer} ${r.number}`, onclick: () => openSale(r.id) }, r.customer)),
          h('td', { 'data-label': t('sales.item') }, r.more ? t('sales.and_more', { name: r.title, n: r.more }) : r.title),
          h('td', { 'data-label': t('sales.total'), class: 'num' + (r.total < 0 ? ' down' : '') }, money(r.total)),
          h('td', { 'data-label': t('sales.paid_state'), class: 'state' }, h('span', { class: 'tags' }, paidTags(r))))))),
      h('div', { class: 'after' }, L.rows.length < L.count && btn(t('act.more'), once(async () => { shown = L.rows.length + PAGE; await look() }), '', { id: 'sale-more' })),
      h('div', { class: 'pickbar', id: 'sale-picked', hidden: true }))
    drawPicked()
  }
  function drawPicked() {
    const bar = byId('sale-picked'), rows = L.rows.filter((r) => picked.has(r.id)), mixed = new Set(rows.map((r) => r.customer_id)).size > 1, many = rows.length > BUNDLE
    bar.hidden = !rows.length
    bar.replaceChildren(h('b', { role: 'status' }, t('sales.picked', { n: rows.length })), h('span', { class: 'why' }, mixed ? t('sales.bundle_mixed') : many ? t('sales.bundle_many') : ''), h('span', { class: 'gap' }),
      icoBtn('x', t('act.cancel'), () => { picked.clear(); still(drawRows) }, { id: 'sale-unpick' }), btn(t('sales.bundle'), () => openBundle(rows.map((r) => r.id)), 'accent small', { id: 'sale-bundle', disabled: mixed || many || rows.length < 2 }))
  }
  return { draw, enter, read, fill, known }
})()

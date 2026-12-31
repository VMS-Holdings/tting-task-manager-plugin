// Card statements: what the card companies' files brought in, until each line becomes an expense.
SCREENS.lines = (() => {
  const PAGE = 100
  const STATES = { open: ['open'], converted: ['converted'], canceled: ['canceled', 'orphan'] }
  const F = { state: 'open', from: '', to: '', card: '' }
  let picked = new Set()
  let unfolded = new Set()
  let sort = null
  let shown = PAGE
  let category = ''
  let person = ''
  const small = matchMedia('(max-width: 720px)')
  small.addEventListener('change', () => U.tab === 'lines' && draw())

  const value = (l, key) => ({ date: `${l.date} ${l.time}`, card: `${l.issuer} ${l.last4}`, shop: l.shop, kind: l.kind, total: l.left_total, vat: l.left_vat, receipt: l.receipt ? 1 : 0, state: l.state })[key]
  const matches = (l) => STATES[F.state].includes(l.state) && (!F.from || l.date >= F.from) && (!F.to || l.date <= F.to) && (!F.card || l.last4 === F.card)
  const amount = (l, n) => (l.currency === baseCurrency() ? money(n) : `${l.currency} ${money(n, l.currency)}`)
  /** One sum for each currency, that of the books first. */
  function sums(lines) {
    const by = new Map()
    for (const l of lines) by.set(l.currency, (by.get(l.currency) ?? 0) + l.left_total)
    if (!by.size) return money(0)
    return [...by].sort(([a], [b]) => (b === baseCurrency()) - (a === baseCurrency())).map(([currency, left_total]) => amount({ currency }, left_total)).join(', ')
  }
  const cardName = (last4) => S.cards.find((c) => c.last4 === last4)?.name || S.lines.find((l) => l.last4 === last4)?.issuer || ''
  const filter = (set) => { Object.assign(F, set); picked.clear(); shown = PAGE; draw() }

  function tools(rows) {
    const chosen = rows.filter((l) => picked.has(l.id))
    if (chosen.length) return h('div', { class: 'tools line-picked' },
      h('b', { class: 'num' }, t('line.picked', { n: chosen.length, sum: sums(chosen) })),
      link(t('line.unpick'), () => { picked.clear(); draw() }, { id: 'line-unpick' }),
      h('span', { class: 'gap' }),
      F.state === 'open' && [
        select(category, [['', t('line.any_category')], ...S.categories.filter((c) => c.on).map((c) => [String(c.id), c.full])], (v) => { category = v }, { id: 'line-category', 'aria-label': t('col.category') }),
        select(person, [['', t('line.any_person')], ...S.people.filter((p) => !p.hidden && p.inside).map((p) => [String(p.id), p.name])], (v) => { person = v }, { id: 'line-person', 'aria-label': t('col.person') }),
        btn(t('line.convert'), () => convert(chosen), 'fill', { id: 'convert' }),
      ],
      btn(t('act.delete'), () => remove(chosen), 'red', { id: 'line-delete' }))
    const cards = [...new Set(S.lines.map((l) => l.last4).filter(Boolean))].sort()
    return h('div', { class: 'tools' },
      btn([svg('table', 15), t('line.import')], () => openTable({ to: 'cards' }), 'fill', { id: 'import-lines' }),
      segment(F.state, [['open', t('state.open')], ['converted', t('line.converted')], ['canceled', t('line.canceled')]], (v) => filter({ state: v }), t('col.state')),
      h('span', { class: 'gap' }),
      h('div', { class: 'line-dates' },
        dated({ id: 'line-from', value: F.from, 'aria-label': t('line.from'), onchange: (e) => filter({ from: e.target.value }) }), '~',
        dated({ id: 'line-to', value: F.to, 'aria-label': t('line.to'), onchange: (e) => filter({ to: e.target.value }) })),
      select(F.card, [['', t('line.all_cards')], ...cards.map((n) => [n, `${cardName(n)} ${n}`.trim()])], (v) => filter({ card: v }), { id: 'line-card', 'aria-label': t('col.card'), class: 'line-card' }))
  }

  async function convert(lines) {
    const done = await run(() => call('line.convert', { ids: lines.map((l) => l.id), ...(category && { category: Number(category) }), ...(person && { person: Number(person) }) }))
    if (!done) return
    picked.clear()
    category = person = ''
    draw()
    const skipped = count(done.skipped)
    say([t('line.convert_done', { n: done.ids.length }), skipped && t('said.skipped', { n: skipped })].filter(Boolean).join(' '), { act: [t('line.see_expenses'), () => open('expenses')], ms: 6000 })
  }
  async function remove(lines) {
    if (!(await confirmAsk(t('line.delete_ask', { n: lines.length }), t('line.delete_body'), t('act.delete'), true))) return
    const done = await run(() => call('line.delete', { ids: lines.map((l) => l.id) }))
    if (!done) return
    picked.clear()
    draw()
    const skipped = count(done.skipped)
    say([t('line.delete_done', { n: done.n }), skipped && t('said.skipped', { n: skipped })].filter(Boolean).join(' '))
  }
  const count = (skipped) => (Array.isArray(skipped) ? skipped.length : skipped ?? 0)

  function press(l, rows) {
    if (l.state === 'converted' && expenseOf(l.expense)) return openExpense(l.expense, rows.map((x) => x.expense).filter((id) => id && expenseOf(id)))
    unfolded.has(l.id) ? unfolded.delete(l.id) : unfolded.add(l.id)
    draw()
  }
  const fold = (l) => h('button', { class: 'icon', type: 'button', id: `line-fold-${l.id}`, 'aria-expanded': String(unfolded.has(l.id)), 'aria-label': t('line.detail', { name: l.shop }), title: t('line.detail', { name: l.shop }), onclick: () => { unfolded.has(l.id) ? unfolded.delete(l.id) : unfolded.add(l.id); draw() } }, svg(unfolded.has(l.id) ? 'up' : 'down'))
  const box = (l) => h('input', { type: 'checkbox', id: `line-pick-${l.id}`, checked: picked.has(l.id), 'aria-label': t('act.pick_one', { name: l.shop }), onchange: (e) => { e.target.checked ? picked.add(l.id) : picked.delete(l.id); draw() } })
  const vatOf = (l) => { const n = l.state === 'canceled' ? l.vat : l.left_vat; return n == null || (!n && l.currency !== baseCurrency()) ? '' : amount(l, n) }
  const pill = (l) => statePill(l.state, t(`state.${l.state}`))
  const card = (l) => h('span', { class: 'line-paid', title: t(`method.${l.card_kind}`) }, methodArt(l.card_kind), h('span', { class: 'two' }, cardName(l.last4) || t(`method.${l.card_kind}`)), l.last4 && h('span', { class: 'num' }, l.last4))

  /** The slip of a line: what was paid and what was canceled, in order, and what the card company wrote. */
  function detail(l) {
    const facts = [['issuer', l.issuer], ['approval_no', l.approval_no], ['biz_no', l.biz_no], ['kind', l.kind], ['address', l.address], ['supply', l.supply == null ? '' : amount(l, l.supply)], ['service', l.service ? amount(l, l.service) : ''],
      ['deductible', l.deductible == null ? '' : t(l.deductible ? 'sheet.deductible' : 'sheet.not_deducted')], ['remark', l.remark], ['card_kind', t(`method.${l.card_kind}`)], ['person', personOf(l.person)?.name]].filter(([, v]) => v)
    return h('div', { class: 'slip' },
      l.cancels.length > 0 && h('ol', { class: 'slip-steps' },
        h('li', {}, h('span', { class: 'num' }, `${day(l.date)} ${l.time}`), h('span', {}, t('line.paid')), h('b', { class: 'num' }, amount(l, l.total))),
        l.cancels.map((c) => h('li', {}, h('span', { class: 'num' }, `${day(c.date)} ${c.time}`), h('span', {}, t('line.cancel')), h('b', { class: 'num over' }, amount(l, -Math.abs(c.total))))),
        h('li', { class: 'left' }, h('span'), h('span', {}, t('line.left')), h('b', { class: 'num' }, amount(l, l.left_total)))),
      h('dl', {}, facts.map(([k, v]) => h('div', {}, h('dt', {}, t(`col.${k}`)), h('dd', {}, v)))))
  }

  function table(rows) {
    const canPick = F.state !== 'converted'
    const head = (key, label, cls) => sortHead(label, key, sort, (at) => { sort = at; draw() }, cls)
    const all = canPick && rows.length > 0 && rows.every((l) => picked.has(l.id))
    return h('table', { class: 'lines' },
      h('colgroup', {}, [canPick && 'c-pick', 'c-date', 'c-card less', 'c-shop', 'c-kind less', 'c-sum', 'c-vat', 'c-receipt', 'c-state', 'c-fold'].filter(Boolean).map((c) => h('col', { class: c }))),
      h('thead', {}, h('tr', {},
        canPick && h('th', {}, h('input', { type: 'checkbox', id: 'line-pick-all', checked: all, 'aria-label': t('act.pick_all'), onchange: () => { picked = new Set(all ? [] : rows.map((l) => l.id)); draw() } })),
        head('date', t('col.date')), head('card', t('col.card'), 'less'), head('shop', t('col.shop')), head('kind', t('col.kind'), 'less'), head('total', t('col.amount'), 'r'), head('vat', t('col.vat'), 'r'), head('receipt', t('col.receipt')), head('state', t('col.state')), h('th'))),
      h('tbody', {}, rows.slice(0, shown).map((l) => [
        h('tr', { 'data-line': l.id, id: `line-${l.id}`, tabindex: 0, class: picked.has(l.id) ? 'on' : null, onclick: onRow(() => press(l, rows)), onkeydown: (e) => { if (e.target !== e.currentTarget) return; if (e.key === 'Enter') { e.preventDefault(); press(l, rows) } if (e.key === ' ' && canPick) { e.preventDefault(); picked.has(l.id) ? picked.delete(l.id) : picked.add(l.id); draw() } } },
          canPick && h('td', {}, box(l)),
          h('td', { class: 'num' }, shortDay(l.date), l.time && h('span', { class: 'hint' }, ` ${l.time}`)),
          h('td', { class: 'less' }, card(l)),
          h('td', { title: l.shop }, h('span', { class: 'line-shop' }, goBtn(`line-go-${l.id}`, h('b', { class: 'cut' }, l.shop), () => press(l, rows)), l.partial && tag(t('state.partial'), 'odd'))),
          h('td', { class: 'less hint' }, two(l.kind)),
          h('td', { class: 'r' }, l.partial && h('s', { class: 'hint num' }, amount(l, l.total)), ' ', h('span', { class: 'money' }, amount(l, l.state === 'canceled' ? l.total : l.left_total))),
          h('td', { class: 'r num' }, vatOf(l)),
          h('td', {}, l.receipt ? h('span', { class: 'line-has', title: t('line.has_receipt') }, svg('clip', 14), h('span', { class: 'cut' }, t('line.has_receipt'))) : h('span', { class: 'hint' }, t('act.none'))),
          h('td', {}, pill(l)),
          h('td', { class: 'whole' }, fold(l))),
        unfolded.has(l.id) && h('tr', { class: 'unfolded' }, h('td', { colspan: canPick ? 10 : 9 }, detail(l)))])))
  }
  /** Too narrow for columns: a card for each line, under the day it was paid. */
  function cards(rows) {
    const canPick = F.state !== 'converted'
    let last = ''
    return h('div', { class: 'line-cards' }, rows.slice(0, shown).map((l) => [
      l.date !== last && h('h3', {}, day((last = l.date))),
      h('article', { class: picked.has(l.id) ? 'on' : null, 'data-line': l.id, id: `line-${l.id}`, tabindex: 0, onclick: onRow(() => press(l, rows)), onkeydown: (e) => { if (e.key === 'Enter' && e.target === e.currentTarget) press(l, rows) } },
        canPick && box(l),
        h('div', { class: 'line-what' }, h('span', { class: 'row' }, pill(l), l.partial && tag(t('state.partial'), 'odd'), l.receipt && h('span', { class: 'line-has', title: t('line.has_receipt') }, svg('clip', 13))), goBtn(`line-go-${l.id}`, h('b', {}, l.shop), () => press(l, rows)), h('span', { class: 'hint cut' }, [l.time, `${cardName(l.last4)} ${l.last4}`.trim(), l.kind].filter(Boolean).join(', '))),
        h('span', { class: 'money' }, amount(l, l.state === 'canceled' ? l.total : l.left_total)), fold(l)),
      unfolded.has(l.id) && detail(l)]))
  }

  return {
    draw(root) {
      const there = new Set(S.lines.map((l) => l.id))
      for (const id of picked) if (!there.has(id)) picked.delete(id)
      const rows = sorted(S.lines.filter(matches), sort, value)
      for (const id of [...picked]) if (!rows.some((l) => l.id === id)) picked.delete(id)
      if (!S.lines.length) return root.append(blank(t('line.empty'), t('line.empty_hint'),
        btn([svg('file', 15), t('line.import')], () => openTable({ to: 'cards' }), 'fill', { id: 'import-lines' }),
        S.first && btn(t('sample.load'), () => run(() => call('sample.load')), 'line', { id: 'load-sample' })))
      const narrowed = F.from || F.to || F.card
      root.append(...[sampleBanner(), tools(rows),
        rows.length ? h('div', { class: 'table', 'data-scroll': 'lines', onscroll: (e) => { const b = e.target; if (shown < rows.length && b.scrollTop + b.clientHeight > b.scrollHeight - 200) { shown += PAGE; draw() } } }, small.matches ? cards(rows) : table(rows))
          : h('div', { class: 'blank line-none' }, h('h2', {}, t(narrowed ? 'line.no_match' : `line.none_${F.state}`)), narrowed && h('div', { class: 'row' }, btn(t('act.reset'), () => filter({ from: '', to: '', card: '' })))),
        h('div', { class: 'foot' }, h('span', {}, t('line.count', { n: rows.length })), h('span', {}, t('line.sum'), ' ', h('b', {}, sums(rows))))].filter(Boolean))
    },
    leave() { picked.clear(); shown = PAGE },
  }
})()

// The fourth tab: what is in stock, and how much there should be at least.
const TO_CHECK = ['negative', 'no_price', 'mismatch']
function drawStock() {
  const x = S.stock, out = x.out.negative + x.out.no_price + x.out.not_stock
  const why = [['why_negative', x.out.negative], ['why_no_price', x.out.no_price], ['why_not_stock', x.out.not_stock]].filter(([, n]) => n > 0).map(([k, n]) => t('stock.' + k, { n }))
  drawList('stock', {
    empty: t('stock.empty'),
    top: [
      stat(t('stock.total'), x.sum == null ? t('now.missing') : money(x.sum), x.as_of && t('owed.as_of', { date: dayName(x.as_of) }), h('span', { class: 'change' }, change({ ...x, show: 'diff' })), cameFrom('stock')),
      x.any_safety && wordStat(t('table.safety'), t('stock.low_n', { n: x.low_n })),
      out > 0 && wordStat(t('stock.out'), t('stock.out_n', { n: out }), why),
    ],
    tools: { add: () => openStock(), addText: t('stock.add'), filters: [['low', t('stock.only_low')], ['check', t('stock.only_check')]] },
    table: () => {
      const only = U.list.stock.only, shown = S.stock.rows.filter((r) => !r.not_stock), aside = S.stock.rows.filter((r) => r.not_stock)
      return {
        rows: shown.filter((r) => !only || r.marks.some((m) => only === 'low' ? m === 'low' : TO_CHECK.includes(m))), nobody: t('stock.nobody'),
        before: !S.stock.any_safety && h('p', { class: 'note' }, t('stock.safety_hint')),
        after: aside.length > 0 && h('div', { class: 'aside' }, h('button', { class: 'fold', type: 'button', 'data-key': 'aside', 'aria-expanded': String(U.aside), onclick: () => { U.aside = !U.aside; still(draw) } }, svg(U.aside ? 'down' : 'right'), t('stock.not_stock_n', { n: aside.length })),
          U.aside && h('ul', {}, aside.map((r) => h('li', { 'data-line': r.key }, rowBtn(r, openStock), h('span', { class: 'num' }, quantity(r.qty)), r.amount != null && h('span', { class: 'hint num' }, money(r.amount)))))),
        columns: [
          { key: 'who', label: t('table.product'), by: (r) => r.name, cell: (r) => [rowBtn(r, openStock), rowCame('stock', r.key) && h('span', { class: 'hint' }, rowCame('stock', r.key))] },
          { key: 'qty', num: true, label: t('table.qty'), by: (r) => r.qty, cell: (r) => quantity(r.qty) },
          { key: 'safety', num: true, label: t('table.safety'), by: (r) => r.safety, cell: safetyBox },
          { key: 'price', num: true, label: t('table.price'), by: (r) => r.price, cell: (r) => r.price == null ? '–' : money(r.price) },
          { key: 'amount', num: true, label: t('table.amount'), by: (r) => r.amount, cell: (r) => r.amount == null ? '–' : money(r.amount) },
          { key: 'diff', num: true, label: t('table.diff'), by: (r) => r.diff, cell: (r) => signed(r.diff, quantity) },
          { key: 'marks', label: t('table.mark'), cell: (r) => r.marks.filter((m) => m !== 'not_stock').map((m) => m === 'low' && r.short != null ? h('span', { class: 'tag strong' }, t('stock.short', { n: quantity(r.short) })) : markTag(m)) },
        ],
      }
    },
  })
}
const safetyBox = (r) => h('input', { type: 'text', inputmode: 'decimal', class: 'num', autocomplete: 'off', value: r.safety_text, 'data-safety': r.key, 'data-was': r.safety_text, 'aria-label': t('stock.safety_of', { name: r.name }),
  oninput: (e) => e.target.removeAttribute('aria-invalid'),
  onblur: () => { if (U.late) setTimeout(() => { if (U.late) draw() }) },
  onchange: async (e) => {
    const el = e.target
    try {
      const wrong = (await call('item.set', { name: r.name, safety_text: el.value })).wrong?.[0]
      if (wrong) { el.setAttribute('aria-invalid', 'true'); return say(t(wrong.key), { error: true }) }
    } catch (x) { sayError(x) }
    el.dataset.was = el.value
    await load()
  } })
function openStock(r) {
  const month = S.month, boxes = () => ({ name: r?.name ?? '', qty_text: r?.qty_text ?? '', price_text: r?.price_text ?? '', amount_text: r?.amount_text ?? '', safety_text: r?.safety_text ?? '', not_stock: !!r?.not_stock })
  openPanel(t(r ? 'stock.edit' : 'stock.add'), (s) => [
    r && history(t('stock.history'), r.bars.map((b) => ({ month: b.month, v: b.qty })), quantity),
    field('name', t('table.product'), textBox(s, 'name', { 'data-first': !r })),
    h('div', { class: 'two' }, field('qty', t('table.qty'), numBox(s, 'qty_text')), field('safety', t('table.safety'), numBox(s, 'safety_text')),
      field('price', t('table.price'), numBox(s, 'price_text')), field('amount', t('table.amount'), numBox(s, 'amount_text'))),
    h('p', { class: 'hint' }, t('stock.amount_hint')), r?.marks.includes('mismatch') && h('p', { class: 'note' }, t('stock.mismatch')),
    h('label', { class: 'check big' }, h('input', { type: 'checkbox', id: 'not-stock', checked: s.not_stock, onchange: (e) => { s.not_stock = e.target.checked } }), t('stock.not_stock')),
  ], { state: boxes(), place: r && `line-${r.id}`, now: r && rowNow('stock', month, () => r, (x) => { r = x; return boxes() }), foot: () => [r && !P.gone && deleteLine('stock.delete', month, r), gap(), keepBtn()], submit: saving('stock.save', (s, p) => ({ month, ...ofRow(r, p), ...s })) })
}

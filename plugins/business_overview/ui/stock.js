// The fourth tab: what is in stock, and how much there should be at least.
const TO_CHECK = ['negative', 'no_price', 'mismatch']
function drawStock() {
  for (const key of SAFETY.keys()) if (!S.stock.rows.some((r) => r.key === key)) SAFETY.delete(key)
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
          U.aside && h('ul', {}, aside.map((r) => h('li', { 'data-line': r.key, 'data-id': r.id }, rowBtn(r, openStock), h('span', { class: 'num' }, quantity(r.qty)), r.amount != null && h('span', { class: 'hint num' }, money(r.amount)))))),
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
/** Typed in the table and not saved, by product: it stays in its box, marked, when the table is drawn again. */
const SAFETY = new Map()
const safetyBox = (r) => h('input', { type: 'text', inputmode: 'decimal', class: 'num', autocomplete: 'off', value: SAFETY.get(r.key) ?? r.safety_text, 'aria-invalid': SAFETY.has(r.key) ? 'true' : null, 'data-safety': r.key, 'data-was': r.safety_text, 'aria-label': t('stock.safety_of', { name: r.name }),
  oninput: (e) => e.target.removeAttribute('aria-invalid'),
  onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) keepSafety(r, e.target) },
  onblur: (e) => { keepSafety(r, e.target); if (U.late) setTimeout(() => { if (U.late) draw() }) } })
async function keepSafety(r, el) {
  const text = el.value
  if (text === r.safety_text) return SAFETY.delete(r.key)
  if (text === el.dataset.was || el.dataset.sending) return
  SAFETY.set(r.key, text)
  el.dataset.sending = '1'
  try {
    const { wrong, stale } = await call('item.set', { name: r.name, safety_text: text, was_safety: r.safety_text })
    if (stale) say(t('edit.clash'), { error: true, ms: 6000 })
    else if (wrong) say(t(wrong[0].key), { error: true })
    else if (SAFETY.get(r.key) === text) SAFETY.delete(r.key)
    if (wrong) return el.setAttribute('aria-invalid', 'true')
  } catch (e) { el.setAttribute('aria-invalid', 'true'); return sayError(e) } finally { delete el.dataset.sending }
  el.dataset.was = el.value
  await load()
}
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

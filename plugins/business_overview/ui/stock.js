// The fourth tab: what is in stock, and how much there should be at least.
const TO_CHECK = ['negative', 'no_price', 'mismatch']
function drawStock() {
  for (const [key, typed] of SAFETY) {
    const r = S.stock.rows.find((x) => x.key === key)
    if (!r || typed.bad && typed.text === r.safety_text) SAFETY.delete(key)
  }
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
/** Typed in the table and not saved, by product. `bad`: refused. It stays in its box, marked, over what is kept now. */
const SAFETY = new Map()
function safetyBox(r) {
  const typed = SAFETY.get(r.key)
  return [h('input', { type: 'text', inputmode: 'decimal', class: 'num', autocomplete: 'off', value: typed?.text ?? r.safety_text, 'aria-invalid': typed?.bad ? 'true' : null, 'data-safety': r.key, 'data-was': r.safety_text, 'aria-label': t('stock.safety_of', { name: r.name }),
    oninput: (e) => { e.target.removeAttribute('aria-invalid'); if (SAFETY.get(r.key)?.bad) U.late = SAFETY.delete(r.key) },
    onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) keepSafety(r, e.target, true) },
    onblur: (e) => { keepSafety(r, e.target); if (U.late) setTimeout(() => { if (U.late) draw() }) } }),
  typed?.bad && h('span', { class: 'hint' }, `${t('card.now')} ${r.safety_text || '–'}`)]
}
/** What was refused goes again only with Enter or when it is edited: leaving the box says nothing about the value kept now. */
async function keepSafety({ key, name }, el, enter = false) {
  const typed = SAFETY.get(key)
  if (typed?.sending) { typed.text = el.value; return }
  if (typed?.bad && !enter) return
  if (el.value === el.dataset.was) return
  const mine = { text: el.value, bad: false, sending: true }
  let was = el.dataset.was
  SAFETY.set(key, mine)
  try {
    // What was typed since is sent after it.
    while (!mine.bad && mine.text !== was) {
      const text = mine.text, { wrong, stale } = await call('item.set', { name, safety_text: text, was_safety: was })
      if (!wrong && !stale) {
        was = text
        for (const r of S.stock.rows) if (r.key === key) r.safety_text = text
      } else if (stale || mine.text === text) {
        mine.bad = true
        say(t(stale ? 'edit.clash' : wrong[0].key), { error: true, ms: 6000 })
      }
    }
  } catch (e) { mine.bad = true; sayError(e) }
  mine.sending = false
  const box = document.querySelector(`[data-safety="${CSS.escape(key)}"]`), here = !!box && box === document.activeElement, more = here && box.value !== mine.text
  if ((more || !mine.bad) && SAFETY.get(key) === mine) SAFETY.delete(key)
  if (box && !more && mine.bad) box.setAttribute('aria-invalid', 'true')
  // The table is not drawn while the box one is in differs from `was`.
  if (box) box.dataset.was = here && !more ? box.value : was
  if (mine.bad) still(draw)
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
  ], { state: boxes(), place: r && `line-${r.id}`, now: r && rowNow('stock', month, () => r, (x) => { r = x; return boxes() }), foot: () => [r && !P.gone && deleteLine('stock.delete', month, r), gap(), keepBtn()], submit: saving('stock.save', (s, p) => ({ month, ...ofRow(r, p), ...s }), () => r && SAFETY.delete(r.key)) })
}

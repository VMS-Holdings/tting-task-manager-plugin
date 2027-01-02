// The second tab: the months side by side, and one month to write or correct.
const RATES = ['margin', 'labor_rate']
const hasAmounts = () => GROUPS.some((g) => S.pl.groups[g].cells.some((c) => c != null)) || S.pl.people.cells.some((c) => c != null)
const amountText = (n) => {
  if (!U.thousand) return digits(n)
  const by = 10 ** S.places * 1000, all = Math.round(Math.abs(n) / by)
  return (n < 0 && all ? '-' : '') + grouped(all)
}
function drawProfit() {
  if (!hasAmounts()) return put('body', h('section', { class: 'card blank' }, h('p', {}, t('pl.empty')), h('div', { class: 'bar' }, btn(t('top.input'), openInput, 'accent', { 'data-key': 'put' }), btn(t('first.by_hand'), () => openMonth(S.month), '', { id: 'hand-profit' }))))
  const y = document.querySelector('.scroll')?.scrollLeft
  put('body',
    h('div', { class: 'tools' },
      h('label', { class: 'pick' }, h('span', {}, t('pl.span')), select(String(U.span), [3, 6, 12].map((n) => [String(n), t('pl.span_n', { n })]), (v) => { U.span = Number(v); load() }, { id: 'span' })),
      h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'thousand', checked: U.thousand, onchange: (e) => { U.thousand = e.target.checked; still(draw) } }), t('pl.thousand')),
      gap(), btn([svg('edit', 14), t('first.by_hand')], () => openMonth(S.month), '', { id: 'hand-profit' }), copyTable('profit')),
    h('section', { class: 'card flat' }, h('p', { class: 'hint unit' }, t(U.thousand ? 'pl.in_thousand' : 'pl.unit', { unit: currencySign() }), ' · ', t('top.vat')), h('div', { class: 'scroll', tabindex: '0', role: 'region', 'aria-label': t('tab.profit') }, plTable())))
  // The newest month is at the right end.
  const wide = document.querySelector('.scroll')
  wide.scrollLeft = y ?? wide.scrollWidth
}
const copyTable = (what) => btn([svg('copy', 14), t('pl.copy')], once(() => copyText(call('table', { what, month: S.month, span: U.span }))), '', { id: 'copy-table' })

function plTable() {
  const p = S.pl
  const on = (n) => p.months[n] === S.month ? ' on' : ''
  const cell = (v, n, text, under) => h('td', { class: 'num' + on(n) }, v == null ? h('span', { class: 'none' }, t('pl.missing')) : text(v), under)
  const total = (r, text) => h('td', { class: 'num total' }, r.sum == null ? h('span', { class: 'none' }, t('pl.missing')) : text(r.sum), r.missing > 0 && h('span', { class: 'hint' }, t('pl.missing_n', { n: r.missing })))
  const group = (g) => {
    const x = p.groups[g], open = U.groups.has(g)
    const head = x.rows.length ? h('button', { class: 'fold', type: 'button', 'data-group': g, 'aria-expanded': String(open), title: t('pl.open', { name: nameOf(g) }), onclick: () => { open ? U.groups.delete(g) : U.groups.add(g); still(draw) } }, svg(open ? 'down' : 'right', 14), nameOf(g)) : h('span', { class: 'plain' }, nameOf(g))
    return [h('tr', { class: 'group', 'data-line': g }, h('th', { scope: 'row' }, head, g === 'purchase' && h('span', { class: 'hint' }, t('pl.purchase_note'))), x.cells.map((v, n) => cell(v, n, amountText)), total(x, amountText)),
      open && x.rows.map((r) => h('tr', { class: 'item', 'data-line': `${g}:${r.key}`, 'data-id': `${g}:${r.key}` }, h('th', { scope: 'row' }, r.name),
        r.cells.map((v, n) => v == null ? h('td', { class: 'num' + on(n) }, h('span', { class: 'none', 'aria-label': t('pl.missing') }, '–')) : cell(v, n, amountText, r.margin?.[n] != null && h('span', { class: 'hint' }, t('pl.margin', { rate: percent(r.margin[n]) })))),
        h('td', { class: 'num total' }, r.sum == null ? '–' : amountText(r.sum), r.margin_sum != null && h('span', { class: 'hint' }, t('pl.margin', { rate: percent(r.margin_sum) })))))]
  }
  const sum = (key) => { const rate = RATES.includes(key), text = rate ? (v) => percent(v) : amountText; return h('tr', { class: rate ? 'rate' : 'net', 'data-line': key }, h('th', { scope: 'row' }, h('span', { class: 'plain' }, t('metric.' + key))), p[key].cells.map((v, n) => cell(v, n, text)), total(p[key], text)) }
  return h('table', { class: 'pl' },
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, h('span', { class: 'plain' }, t('table.item'))), p.months.map((m, n) => h('th', { scope: 'col', class: 'num' + on(n) }, h('button', { type: 'button', 'data-edit-month': m, 'aria-label': t('pl.edit_month', { month: monthName(m) }), title: t('pl.edit_month', { month: monthName(m) }), onclick: () => openMonth(m) }, h('small', {}, n === 0 || m.endsWith('-01') ? m.slice(0, 4) : ''), h('span', {}, shortMonth(m), svg('edit', 12))))), h('th', { scope: 'col', class: 'num total' }, t('pl.total')))),
    h('tbody', {}, group('sales'), group('cogs'), sum('gross'), group('labor'), group('other'), sum('profit'), sum('margin'), sum('labor_rate')),
    h('tbody', { class: 'apart' }, group('purchase'), h('tr', { 'data-line': 'people' }, h('th', { scope: 'row' }, h('span', { class: 'plain' }, t('metric.people'))), p.people.cells.map((v, n) => cell(v, n, grouped)), h('td', { class: 'num total' }))))
}

// ---------- one month ----------
const blank = () => ({ name: '', amount_text: '' })
const isBlank = (r) => !r.name.trim() && !r.amount_text.trim()
async function openMonth(month) {
  let got
  const boxes = async () => {
    got = await call('month.get', { month })
    return { groups: Object.fromEntries(GROUPS.map((g) => {
      const { rows, none } = got.groups[g]
      return [g, { rows: rows.length ? rows.map(({ name, amount_text }) => ({ name, amount_text })) : [blank()], none }]
    })), people_text: got.people_text ?? '' }
  }
  const written = (s) => s.people_text !== '' || GROUPS.some((g) => s.groups[g].none || !s.groups[g].rows.every(isBlank))
  let state
  try { state = await boxes() } catch (e) { return sayError(e) }
  const now = async () => { const s = await boxes(); return written(s) || !written(P.base) ? s : null }
  const args = () => ({ month, groups: Object.fromEntries(GROUPS.map((g) => { const x = P.state.groups[g]; return [g, { rows: x.rows, none: x.none && x.rows.every(isBlank) }] })), people_text: P.state.people_text })
  const typed = (el) => {
    const g = el?.closest('[data-part]')
    if (g) lockNone(g, P.state.groups[g.dataset.part])
    countSoon(args)
  }
  openPanel(t('edit.title', { month: monthName(month) }), (s) => [
    h('label', { class: 'field' }, h('span', { class: 'name' }, t('edit.month')), select(month, monthOpts(month), async (v) => {
      const el = byId('edit-month')
      if (!await leaveAsk()) { el.value = month; return }
      openMonth(v)
    }, { id: 'edit-month' })),
    Object.values(got.last_names).some((x) => x.length) && btn(t('edit.last_names'), () => { bringNames(got.last_names); drawPanel(); countSoon(args) }, 'small', { id: 'last-names' }),
    h('p', { class: 'hint' }, t('top.vat')),
    GROUPS.map((g) => groupBoxes(g, s.groups[g], args)),
    field('people', t('edit.people'), numBox(s, 'people_text', { inputmode: 'numeric' })),
  ], { state, now, place: `month-${month}`, mix: mixMonth, wide: true, typed, foot: () => [
    !P.gone && (got.lines > 0 || got.receivables || got.stock) && btn(t('edit.delete'), async () => { if (await leaveAsk()) openDelete(month, got) }, 'danger', { id: 'delete' }),
    h('span', { class: 'live' }, t('edit.profit'), ' ', h('b', { id: 'live-profit' }, P.sums ? liveText(P.sums.profit) : '')), gap(), keepBtn()], submit: () => doing(async () => {
    const mine = P
    if (JSON.stringify(mine.state) === mine.was) return shutPanel()
    const r = await sendPanel('month.save', (s, p) => ({ ...args(), ...(!p.gone && { was: p.base }) }))
    if (!r) return
    if (P !== mine) return load()
    if (r.wrong) return showBad(r.wrong, (w) => w.group ? `${w.group}-${w.row}-${w.field}` : w.field)
    shutPanel()
    if (U.tab !== 'profit') U.month = month
    await load()
    say(t('edit.saved'))
  }) })
  countSoon(args, 0)
}
/** Line by line, by name. A line that was not changed here follows what it is now, one that was taken out stays out. */
function mixMonth(base, mine, now) {
  const people = mixBoxes({ p: base.people_text }, { p: mine.people_text }, { p: now.people_text })
  const state = { groups: {}, people_text: people.state.p }
  let clash = people.clash
  for (const g of GROUPS) {
    const by = (x) => new Map(x.groups[g].rows.filter((r) => !isBlank(r)).map((r) => [same(r.name), r]))
    const [was, here, there] = [base, mine, now].map(by)
    const kept = (r) => { const b = was.get(same(r.name)); return !!b && b.name === r.name && b.amount_text === r.amount_text }
    const rows = mine.groups[g].rows.flatMap((r) => {
      if (isBlank(r)) return [r]
      const b = was.get(same(r.name)), n = there.get(same(r.name))
      if (kept(r)) return n ? [n] : []
      clash ||= n?.amount_text !== b?.amount_text && n?.amount_text !== r.amount_text
      return [r]
    })
    rows.push(...[...there].filter(([k]) => !was.has(k) && !here.has(k)).map(([, r]) => r))
    const none = mixBoxes(base.groups[g], mine.groups[g], now.groups[g]).state.none
    state.groups[g] = { rows: rows.length ? rows.map((r) => ({ ...r })) : [blank()], none: none && rows.every(isBlank) }
  }
  return { state, clash }
}
const liveText = (n) => n == null ? t('now.missing') : money(n)
/** "Not this month" can be said only while nothing is written. */
function lockNone(el, x) {
  const some = !x.rows.every(isBlank), pick = el.querySelector('[data-none]')
  if (some) x.none = pick.checked = false
  pick.disabled = some
}
function groupBoxes(g, x, args) {
  const some = !x.rows.every(isBlank)
  return h('fieldset', { 'data-part': g }, h('legend', {}, h('span', { class: 'name' }, nameOf(g)), h('span', { class: 'num', 'data-sum': g }, P.sums?.sums[g] != null ? money(P.sums.sums[g]) : '')),
    x.rows.map((r, n) => {
      const cell = (key, name, box) => h('span', { class: 'cell' }, Object.assign(box, { ariaLabel: `${nameOf(g)} ${t('edit.' + key)}` }), h('span', { class: 'bad', role: 'alert', hidden: true }))
      const mark = (key) => ({ 'data-field': `${g}-${n}-${key}`, 'data-key': `${g}-${n}-${key}` })
      return h('div', { class: 'two-boxes' }, cell('name', 'name', textBox(r, 'name', { ...mark('name'), placeholder: t('edit.name') })), cell('amount', 'amount', numBox(r, 'amount_text', { ...mark('amount'), placeholder: t('edit.amount') })),
        icoBtn('x', t('edit.remove', { name: r.name }), () => { x.rows.splice(n, 1); if (!x.rows.length) x.rows.push(blank()); P.bad = {}; drawPanel(); countSoon(args) }, { 'data-key': `${g}-${n}-x` }))
    }),
    h('div', { class: 'bar' }, btn([svg('plus', 14), t('edit.add')], () => {
      x.rows.push(blank())
      drawPanel()
      byId('panel').querySelector(`[data-key="${g}-${x.rows.length - 1}-name"]`)?.focus()
    }, 'small quiet', { 'data-key': `${g}-add` }), gap(),
    h('label', { class: 'check' }, h('input', { type: 'checkbox', 'data-none': g, 'data-key': `${g}-none`, checked: x.none && !some, disabled: some, onchange: (e) => { x.none = e.target.checked; countSoon(args, 0) } }), t('edit.none'))))
}
/** Only the names that are not there yet, without amounts. */
function bringNames(names) {
  for (const g of GROUPS) {
    const x = P.state.groups[g], there = new Set(x.rows.map((r) => r.name.trim())), more = (names[g] ?? []).filter((n) => !there.has(n))
    if (more.length) Object.assign(x, { rows: [...x.rows.filter((r) => !isBlank(r)), ...more.map((name) => ({ name, amount_text: '' }))], none: false })
  }
}
/** The sums while typing. An answer to what was typed before is left out. */
let countTimer, countTurn = 0
function countSoon(args, ms = 250) {
  clearTimeout(countTimer)
  const mine = ++countTurn, panel = P
  countTimer = setTimeout(async () => {
    if (P !== panel) return
    try {
      const r = await call('month.check', args())
      if (P !== panel || mine !== countTurn) return
      P.sums = r
      for (const el of byId('panel').querySelectorAll('[data-sum]')) el.textContent = r.sums[el.dataset.sum] == null ? '' : money(r.sums[el.dataset.sum])
      byId('live-profit').textContent = liveText(r.profit)
    } catch (e) { sayError(e) }
  }, ms)
}
function openDelete(month, got) {
  const there = () => ({ amounts: got.lines > 0, receivables: !!got.receivables, stock: !!got.stock })
  let has = there()
  const said = { amounts: () => t('draft.items', { n: got.lines }), receivables: () => t('draft.customers', { n: got.receivables.n }), stock: () => t('draft.products', { n: got.stock.n }) }
  const now = async () => { got = await call('month.get', { month }); has = there(); return Object.values(has).some(Boolean) ? { ...has } : null }
  const parts = (s) => Object.keys(has).filter((k) => has[k] && s[k])
  openPanel(t('edit.delete'), (s) => [
    h('p', {}, `${monthName(month)}. ${t('edit.delete_which')}`),
    Object.keys(has).filter((k) => has[k]).map((k) => h('label', { class: 'check big' }, h('input', { type: 'checkbox', checked: s[k], 'data-key': `part-${k}`, onchange: (e) => { s[k] = e.target.checked; byId('delete').disabled = !parts(s).length } }),
      h('span', {}, t(k === 'amounts' ? 'edit.amounts' : 'metric.' + k)), h('span', { class: 'hint' }, said[k](), k !== 'amounts' && got[k].sum != null && ` · ${money(got[k].sum)}`))),
  ], { state: { ...has }, now, place: `month-${month}`, foot: (s) => [gap(), btn(t('edit.delete_one'), once(async () => {
    if (await confirmAsk(t('edit.delete_title', { month: monthName(month) }), t('edit.delete_body'), t('edit.delete_one'), true)) await deleting('month.delete', { month, parts: parts(s) }, 'edit.deleted')
  }), 'danger', { id: 'delete', disabled: !parts(s).length })] })
  // Choosing what to delete is not something to lose.
  P.free = true
}

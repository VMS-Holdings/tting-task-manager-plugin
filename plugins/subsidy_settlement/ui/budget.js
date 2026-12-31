// The approved budget: what is left of each line, the changes to it, and three ways to put it in.
const Budget = { fund: '', open: new Set(), std: null }
const lineFunds = () => (fundsOf().length ? fundsOf() : FUNDS)
const budgetStd = async () => (Budget.std ??= (await call('std')).items)
/** Paid the month after the project ends: wages, utilities and rent. */
const NEXT_MONTH = /^(110-|210-02$|210-07$)/

PAGES.budget = {
  async draw() {
    if (U.arg) { U.tab.budget = U.arg.tab ?? 'use'; if (U.arg.change_id) Budget.open.add(U.arg.change_id); U.arg = null }
    const tab = U.tab.budget ?? 'use'
    if (!fundsOf().includes(Budget.fund)) Budget.fund = ''
    const [b, changes] = await Promise.all([call('budget', { ...here(), ...(Budget.fund && { fund: Budget.fund }) }), tab === 'changes' ? call('changes', here()) : null])
    const none = !b.lines.length
    const head = h('div', { class: 'head' }, h('h1', {}, t('budget.title')),
      tabs(tab, [['use', t('budget.use'), 'tab-use'], ['changes', t('budget.changes'), 'tab-changes']], (v) => { U.tab.budget = v; drawPage(true) }, { role: 'tab', label: t('budget.title') }), gap(),
      tab === 'changes' ? !none && btn([svg('plus', 16), t('budget.change_add')], () => openChange(null), 'accent', { id: 'change-add' })
        : !none && [btn(t('budget.pick'), () => openStandard(), '', { id: 'budget-standard' }), btn(t('budget.paste'), () => openBudgetPaste(), '', { id: 'budget-paste' }), btn([svg('plus', 16), t('budget.add')], () => openLine(null), 'accent', { id: 'line-add' })])
    if (none) return [head, empty(t('budget.empty'), t('budget.empty_body'), btn(t('budget.pick'), () => openStandard(), 'accent', { id: 'budget-standard' }), btn(t('budget.paste'), () => openBudgetPaste(), '', { id: 'budget-paste' }), btn(t('budget.custom'), () => openLine(null), 'plain', { id: 'line-add' }))]
    return tab === 'changes' ? [head, budgetChanges(changes.items)] : [head, budgetUse(b)]
  },
}

// ---------- what is left ----------
function budgetUse(b) {
  const funds = fundsOf()
  const spans = spansOf(b.lines, (l) => l.category)
  const drill = (n, name, col, args) => (n ? link(comma(n), () => openDrill(`${name} · ${t(`budget.${col}`)}`, { ...args, ...(Budget.fund && { fund: Budget.fund }) }), { 'aria-label': `${name} ${t(`budget.${col}`)} ${comma(n)}. ${t('budget.drill')}` }) : '0')
  const cells = (x, name, ids) => [
    h('td', { class: 'r num second', 'data-l': t('budget.budget') }, comma(x.budget)),
    h('td', { class: 'r num second', 'data-l': t('budget.before') }, drill(x.before, name, 'before', { ...ids, states: ['draft', 'ready'] })),
    h('td', { class: 'r num second', 'data-l': t('budget.submitted') }, drill(x.submitted, name, 'submitted', { ...ids, states: ['submitted'] })),
    h('td', { class: 'r num first' + (x.left < 0 ? ' over' : ''), 'data-l': t('budget.left') }, h('b', {}, comma(x.left)))]
  const rate = (r) => h('td', { class: 'second meter-cell' }, meter(r))
  return [
    funds.length > 1 && h('div', { class: 'head' }, tabs(Budget.fund, [['', t('budget.all_funds'), 'fund-all'], ...funds.map((k) => [k, t(`fund.${k}`), `fund-${k}`])], (v) => { Budget.fund = v; drawPage() }, { label: t('col.fund') })),
    h('section', { class: 'card' }, h('div', { class: ([b.total, ...b.lines].some((x) => Math.max(x.budget, x.before, x.submitted) >= 1e10) ? 'sideways' : null) }, h('table', { class: 'table cards budget-table' },
      h('thead', {}, h('tr', {}, h('th', {}, t('budget.category')), h('th', {}, t('budget.item')), ['budget', 'before', 'submitted', 'left', 'rate'].map((k) => h('th', { class: 'r' }, t(`budget.${k}`), k === 'budget' && h('span', { class: 'unit' }, ` (${t('won')})`))), h('th', {}, h('span', { class: 'sr' }, t('ui.edit'))))),
      h('tbody', {}, b.lines.map((l, i) => h('tr', { 'data-id': l.id }, spans[i] > 0 && h('td', { class: 'head-cell', rowspan: spans[i] }, l.category),
        h('td', { class: 'wide' }, h('span', { class: 'narrow hint' }, l.category), h('span', { class: 'item-name', title: [l.item, l.basis].filter(Boolean).join('\n') }, l.item)), cells(l, l.item, { line_ids: [l.id] }), rate(l.rate),
        h('td', { class: 'edit-cell' }, icoBtn('pencil', `${l.item} ${t('ui.edit')}`, () => openLine(l), { 'data-id': `line-${l.id}` }))))),
      h('tfoot', {}, h('tr', {}, h('td', { class: 'wide', colspan: 2 }, t('budget.total')), cells(b.total, t('budget.total'), {}), rate(b.total.rate), h('td', { class: 'edit-cell' })))))),
    budgetGap(b),
  ]
}
/** The project's totals of each fund against the sum of the lines. */
function budgetGap(b) {
  const gap = Budget.fund ? b.by_fund_gap?.[Budget.fund] ?? 0 : b.gap
  const total = Budget.fund ? S.project.funds.find((f) => f.kind === Budget.fund)?.total ?? 0 : S.project.total
  const uneven = Budget.fund ? [] : Object.entries(b.by_fund_gap ?? {}).filter(([, v]) => v)
  const parts = uneven.map(([k, v]) => `${t(`fund_short.${k}`)} ${signedWon(-v)}`).join(' · ')
  if (!gap && !uneven.length) return h('p', { class: 'hint' }, t('budget.gap_none', { total }))
  return note('warn', [gap ? t(gap < 0 ? 'budget.gap_more' : 'budget.gap_less', { n: Math.abs(gap) }) : t('budget.gap_funds'), parts && (gap ? uneven.length > 1 : true) && h('span', { class: 'num parts' }, ` ${parts}`)])
}

// ---------- one line ----------
const LINE_KEYS = ['category', 'item', 'code', 'basis', 'next_month', 'base']
async function openLine(line, then = null) {
  const at = here()
  const std = await budgetStd().catch((e) => { sayError(e); return [] })
  const st = editState(line ?? { category: '', item: '', code: '', basis: '', next_month: false, base: {} }, LINE_KEYS)
  const m = () => st.mine
  const total = () => sumOf(m().base)
  const changed = line ? sumOf(line.now) - sumOf(line.base) : 0
  const save = () => panelSave(p, async () => {
    st.choose()
    const { id, rev, category, item, code, basis, next_month, base } = m()
    st.done = st.keep(await call('budget.save', { lines: [{ ...(id && { id, rev }), category: category.trim(), item: item.trim(), code: code.trim(), basis, next_month, base }], ...at }))
  }).then((ok) => { if (!ok) return; if (!st.done) return p.redraw(); p.close(true); say(t('ui.saved')); then?.() })
  const remove = async () => {
    if (!(await confirmAsk(t('budget.line_delete_title'), t('budget.line_delete_body', { name: line.item }), t('ui.delete'), true))) return
    if (await panelSave(p, () => call('budget.delete', { id: line.id, ...at }))) p.close(true)
  }
  const pick = (code) => {
    const c = std.find((x) => x.code === code || x.items.some((i) => i.code === code))
    if (c) Object.assign(m(), { category: c.name, code, item: c.items.find((i) => i.code === code)?.name ?? c.name, next_month: NEXT_MONTH.test(code) })
    else m().code = ''
    p.redraw()
  }
  const out = h('output', { class: 'calc num' })
  const show = () => { out.replaceChildren(comma(total())) }
  const saved = async () => (await call('budget', at)).lines.find((l) => l.id === line.id)
  const p = watched(openPanel({
    dirty: st.dirty,
    draw: (p) => {
      show()
      return {
        title: line ? line.item : t('budget.add'),
        body: [staleNotes(p, st, (k, v) => [t(k === 'base' ? 'col.fund' : `budget.${k}`), k === 'base' ? fundText(v) : k === 'next_month' ? t(v ? 'ui.yes' : 'ui.no') : v], async () => { const l = await saved(); if (l) openLine(l) }),
          h('section', { class: 'block' }, h('div', { class: 'fields' },
            std.length > 0 && field(t('budget.standard'), h('select', { class: 'in', id: 'line-standard', onchange: (e) => pick(e.target.value) }, h('option', { value: '', selected: !m().code }, t('budget.custom')),
              std.map((c) => h('optgroup', { label: `${c.name} ${c.code}${c.blocked ? ` · ${t('budget.blocked')}` : ''}` }, (c.items.length ? c.items : [c]).map((i) => h('option', { value: i.code, disabled: c.blocked, selected: i.code === m().code }, i.name))))), { w: 'w6', f: 'standard' }),
            field(t('budget.category'), textIn(m().category, (v) => { m().category = v }, { maxlength: 100 }), { w: 'w2', must: true, f: 'lines.0.category' }),
            field(t('budget.item'), textIn(m().item, (v) => { m().item = v }, { maxlength: 100 }), { w: 'w2', must: true, f: 'lines.0.item' }),
            field(t('budget.code'), textIn(m().code, (v) => { m().code = v }, { maxlength: 20 }), { w: 'w2', f: 'lines.0.code' }),
            field(t('budget.basis'), textIn(m().basis, (v) => { m().basis = v }, { maxlength: 200 }), { w: 'w6', f: 'lines.0.basis' }))),
          h('section', { class: 'block' }, h('header', {}, h('h2', {}, t('budget.budget')), h('span', { class: 'hint' }, t('won')), gap(), changed !== 0 && h('span', { class: 'hint num' }, t('budget.now', { n: sumOf(line.now) }))),
            h('div', { class: 'funds plain' }, lineFunds().map((k) => field(t(`fund.${k}`), moneyIn(m().base[k], (n) => { m().base = { ...m().base, [k]: n ?? 0 }; show() }), { f: `lines.0.base.${k}` })), field(t('budget.total'), out))),
          h('section', { class: 'block tight' }, check(t('budget.next_month'), m().next_month, (v) => { m().next_month = v }, { 'data-f': 'lines.0.next_month' }), h('p', { class: 'hint indent' }, t('budget.next_month_help'))),
          line?.used && h('p', { class: 'hint' }, t('error.line_used'))],
        foot: [m().id && btn(t('ui.delete'), remove, 'plain danger', { id: 'line-delete', disabled: line.used }), gap(), btn(t('ui.cancel'), () => p.close()), btn(t(st.now ? 'panel.conflict_save' : 'ui.save'), save, 'accent', { id: 'save' })],
      }
    },
  }), st, saved)
  if (!line) p.focus('standard')
}

// ---------- several lines from the standard list ----------
const takenItems = async (at) => new Set((await call('budget', at)).lines.map((l) => `${l.category}/${l.item}`))
async function openStandard(then = null) {
  const at = here()
  let std, taken
  try { [std, taken] = await Promise.all([budgetStd(), takenItems(at)]) } catch (e) { return sayError(e) }
  const picks = new Map()
  const lines = () => [...picks.values()]
  const save = () => panelSave(p, () => call('budget.save', { lines: lines(), ...at })).then((ok) => { if (ok) { p.close(true); say(t('ui.saved')); then?.() } })
  const p = openPanel({
    dirty: () => picks.size > 0,
    draw: (p) => ({
      title: t('budget.pick'),
      body: std.map((c) => {
        const items = c.items.length ? c.items : [{ code: c.code, name: c.name }]
        const mine = items.filter((i) => picks.has(i.code))
        return h('section', { class: 'block std' + (c.blocked ? ' off' : '') }, h('header', {}, h('h2', {}, c.name), h('span', { class: 'hint num' }, c.code), c.blocked && pill(t('budget.blocked'))),
          c.blocked ? h('p', { class: 'hint' }, t('budget.grant_only')) : h('div', { class: 'std-items' }, items.map((i) => {
            const there = taken.has(`${c.name}/${i.name}`)
            const on = picks.has(i.code)
            return h('button', { type: 'button', class: 'toggle', 'data-f': `std.${i.code}`, 'aria-pressed': String(on || there), disabled: there, title: there ? t('bulk.dup') : null, onclick: () => {
              if (on) picks.delete(i.code)
              else picks.set(i.code, { category: c.name, item: i.name, code: i.code, basis: '', next_month: NEXT_MONTH.test(i.code), base: {} })
              p.redraw()
            } }, (on || there) && svg('tick', 14, 2.2), i.name)
          })),
          mine.map((i) => {
            const l = picks.get(i.code)
            const at = lines().indexOf(l)
            const sum = h('output', { class: 'num' }, comma(sumOf(l.base)))
            return h('div', { class: 'line' }, h('div', { class: 'head tight' }, h('b', {}, i.name), gap(), h('span', { class: 'hint' }, t('budget.total')), sum), h('div', { class: 'funds plain' }, lineFunds().map((k) => field(t(`fund.${k}`), moneyIn(l.base[k], (n) => { l.base[k] = n ?? 0; sum.replaceChildren(comma(sumOf(l.base))) }), { f: `lines.${at}.base.${k}` }))))
          }))
      }),
      foot: [gap(), btn(t('ui.cancel'), () => p.close()), btn(t('budget.paste_save', { n: picks.size }), save, 'accent', { id: 'save', disabled: !picks.size })],
    }),
  })
  p.onoutside = async () => {
    try { taken = await takenItems(at) } catch { return }
    if (!p.el.isConnected || p.saving) return
    for (const [code, l] of picks) if (taken.has(`${l.category}/${l.item}`)) picks.delete(code)
    p.redraw()
  }
}

// ---------- a budget table in any shape ----------
async function openBudgetPaste(then = null) {
  const source = { text: '', file_id: null, name: '' }
  const job = {}
  let got = null
  let last = null
  const at = here()
  let taken = await takenItems(at).catch(() => new Set())
  const isThere = (l) => taken.has(`${l.category.trim()}/${l.item.trim()}`)
  const picked = () => got.lines.filter((l) => l.on)
  const read = async (args) => {
    last = args
    const r = await askAi(job, () => p.redraw(), 'ai.budget', { ...args, ...at })
    if (!r) return
    got = { ...r, lines: r.lines.map((l, at) => ({ ...l, at, base: { ...l.base }, on: !isThere(l) })) }
    p.redraw()
  }
  job.redraw = () => p.redraw()
  const unsure = (i, key) => (got.doubts ?? []).some((d) => (typeof d === 'string' ? d.replace(/^lines\./, '') === `${i}.${key}` : (d.line ?? d.index ?? d[0]) === i && String(d.field ?? d[1] ?? '').endsWith(key)))
  const sumLine = h('div', { class: 'draft-sum' })
  const showSum = () => {
    const found = picked().reduce((a, l) => a + sumOf(l.base), 0)
    const all = got.lines.reduce((a, l) => a + sumOf(l.base), 0)
    sumLine.replaceChildren(h('div', { class: 'total-line' }, h('b', {}, t('budget.total')), gap(), h('b', { class: 'num' }, comma(found))),
      ...(got.source_total != null && got.source_total !== all ? [note('warn', [t('budget.paste_gap', { found: all, source: got.source_total }), h('b', { class: 'num' }, ` ${signedWon(all - got.source_total)}`)])] : []))
    const go = p?.el.querySelector('#budget-put')
    if (go) { go.disabled = !picked().length; go.replaceChildren(t('budget.paste_save', { n: picked().length })) }
  }
  const row = (l, i) => {
    const sum = h('output', { class: 'calc num', 'aria-label': t('budget.total') }, comma(sumOf(l.base)))
    const gap = h('div', { class: 'draft-gap', role: 'status' })
    const showGap = () => {
      const off = l.written != null && sumOf(l.base) !== l.written
      gap.replaceChildren(...(off ? [note('warn', t('budget.row_gap', { written: l.written, found: sumOf(l.base) }))] : []))
      el.classList.toggle('apart', off)
    }
    const nth = () => picked().indexOf(l)
    const mark = (key, extra = {}) => ({ ...extra, class: `in${unsure(l.at, key) ? ' doubt' : ''}${key.startsWith('base') ? ' num' : ''}`, title: unsure(l.at, key) ? t('ui.not_found') : null })
    const el = h('div', { class: 'draft' + (l.on ? '' : ' off') },
      h('input', { type: 'checkbox', checked: l.on, 'aria-label': l.item || t('budget.item'), 'data-f': `pick.${i}`, onchange: (e) => { l.on = e.target.checked; p.redraw() } }),
      field(t('budget.category'), textIn(l.category, (v) => { l.category = v }, mark('category')), { f: l.on ? `lines.${nth()}.category` : null }),
      field(t('budget.item'), textIn(l.item, (v) => { l.item = v }, mark('item')), { f: l.on ? `lines.${nth()}.item` : null, under: isThere(l) ? t('bulk.dup') : null }),
      lineFunds().map((k) => field(t(`fund_short.${k}`), moneyIn(l.base[k], (n) => { l.base[k] = n ?? 0; sum.replaceChildren(comma(sumOf(l.base))); showGap(); showSum() }, mark(`base.${k}`)), { w: 'fund', f: l.on ? `lines.${nth()}.base.${k}` : null })),
      field(t('budget.total'), sum, { w: 'fund' }),
      icoBtn('x', `${l.item} ${t('ui.delete')}`, () => { got.lines.splice(i, 1); p.redraw() }), gap)
    showGap()
    return el
  }
  const save = () => panelSave(p, () => call('budget.save', { lines: picked().map(({ category, item, code, basis, base }) => ({ category: category.trim(), item: item.trim(), code: code ?? '', basis: basis ?? '', next_month: NEXT_MONTH.test(code ?? ''), base })), ...at }))
    .then((ok) => { if (ok) { p.close(true); say(t('ui.saved')); then?.() } })
  let p = null
  p = openPanel({
    label: t('budget.paste'), dirty: () => !!got || !!source.text.trim(),
    draw: (p) => {
      const body = !got ? [h('p', { class: 'hint' }, t('budget.paste_body')), readerBox({ source, job, busy: t('budget.paste_busy'), go: read }), job.failed && !job.busy && failedNote(() => read(last))]
        : [h('div', { class: 'block' }, madeBy(got), got.lines.length ? null : note('ask', t('budget.paste_none'))),
          h('div', { class: `drafts n${Math.min(lineFunds().length, 4)}` }, got.lines.map(row)), sumLine]
      if (got) showSum()
      return { title: t('budget.paste'), body, foot: got && [btn(t('write.again'), () => { got = null; p.redraw() }, 'plain'), gap(), btn(t('ui.cancel'), () => p.close()), btn(t('budget.paste_save', { n: picked().length }), save, 'accent', { id: 'budget-put', disabled: !picked().length })] }
    },
  })
  p.onoutside = async () => {
    try { taken = await takenItems(at) } catch { return }
    if (got && p.el.isConnected && !p.saving) p.redraw()
  }
  p.el.classList.add('wide')
  byId('text')?.focus()
}

// ---------- changes ----------
const CHANGE_TONE = { draft: '', requested: 'unsure', approved: 'fine', applied: 'brand' }
const needsText = (c) => t(`budget.needs_${c.needs}`, c.needs_vars ?? {})
const budgetChanges = (items) => (!items.length ? empty(t('budget.change_none'), t('budget.change_none_body'))
  : items.map((c) => {
    const open = Budget.open.has(c.id)
    return h('section', { class: 'card change', 'data-id': c.id },
      h('button', { type: 'button', class: 'change-head', id: `change-${c.id}`, 'aria-expanded': String(open), onclick: () => { open ? Budget.open.delete(c.id) : Budget.open.add(c.id); drawPage() } },
        svg(open ? 'down' : 'right', 14), h('span', { class: 'change-why' }, h('b', { class: 'one' }, c.reason), h('span', { class: 'hint num' }, [c.date, t('budget.moved', { n: c.moved })].filter(Boolean).join(' · '))), pill(t(`change_state.${c.state}`), CHANGE_TONE[c.state])),
      c.needs && c.state !== 'approved' && h('div', { class: 'change-note' }, note('warn', [h('b', {}, t('budget.needs')), ' ', needsText(c)])),
      open && [changeTable(c.rows), h('div', { class: 'change-foot' }, btn(t('ui.edit'), () => openChange(c), 'small', { 'data-id': `edit-${c.id}` }))])
  }))
function changeTable(rows) {
  const total = (key) => rows.reduce((a, r) => a + sumOf(r[key]), 0)
  const cells = (b, d, a, parts) => [h('td', { class: 'r num second', 'data-l': t('budget.row_before') }, comma(b)), h('td', { class: 'r num first' + signTone(d) }, h('b', {}, signedWon(d)), parts && h('span', { class: 'hint parts' }, parts)), h('td', { class: 'r num second' + (a < 0 ? ' over' : ''), 'data-l': t('budget.row_after') }, comma(a))]
  const parts = (d) => Object.entries(d).filter(([, v]) => v).map(([k, v]) => `${t(`fund_short.${k}`)} ${signedWon(v)}`).join(' · ')
  return h('table', { class: 'table cards change-table' },
    h('thead', {}, h('tr', {}, h('th', {}, t('budget.item')), h('th', { class: 'r' }, t('budget.row_before'), h('span', { class: 'unit' }, ` (${t('won')})`)), h('th', { class: 'r' }, t('budget.row_delta')), h('th', { class: 'r' }, t('budget.row_after')))),
    h('tbody', {}, rows.map((r) => h('tr', {}, h('td', { class: 'wide' }, h('span', { class: 'hint' }, r.category), ' ', r.item), cells(sumOf(r.before), sumOf(r.delta), sumOf(r.after), parts(r.delta))))),
    h('tfoot', {}, h('tr', {}, h('td', { class: 'wide' }, t('budget.total')), cells(total('before'), total('delta'), total('after')))))
}

/** Whole won with a sign: an empty field gives 0. */
function deltaIn(value, oninput, extra = {}) {
  const show = (n) => (n ? signedWon(n) : '')
  const el = h('input', { class: 'in num' + signTone(value), inputmode: 'text', autocomplete: 'off', placeholder: '0', value: show(value), ...extra })
  el.addEventListener('input', () => {
    const after = el.value.length - (el.selectionStart ?? el.value.length)
    const minus = /^\s*[-−]/.test(el.value)
    const digits = el.value.replace(/\D/g, '').slice(0, 12)
    const n = digits ? Number(digits) * (minus ? -1 : 1) : 0
    // A lone sign stays, so that a minus can be typed first. Nothing typed as a sign means more money.
    el.value = digits ? (minus ? '-' : /^\s*\+/.test(el.value) ? '+' : '') + comma(Number(digits)) : /^\s*[-−+]/.test(el.value) ? el.value.trim()[0] : ''
    const at = Math.max(0, el.value.length - after)
    el.setSelectionRange(at, at)
    el.classList.toggle('plus', n > 0)
    el.classList.toggle('over', n < 0)
    oninput(n)
  })
  el.addEventListener('blur', () => { el.value = show(Number(el.value.replace(/\D/g, '')) * (/^[-−]/.test(el.value) ? -1 : 1)) })
  return el
}
const CHANGE_KEYS = ['reason', 'state', 'date', 'rows']
async function openChange(change) {
  const home = here()
  let lines
  try { lines = (await call('budget', home)).lines } catch (e) { return sayError(e) }
  const of = (c) => ({ id: c.id, rev: c.rev, reason: c.reason, state: c.state, date: c.date, rows: c.rows.map((r) => ({ line_id: r.line_id, delta: { ...r.delta } })) })
  const st = editState(change ? of(change) : { reason: '', state: 'requested', date: '', rows: [] }, CHANGE_KEYS)
  const m = () => st.mine
  const lineOf = (id) => lines.find((l) => l.id === id) ?? { id, category: '', item: change?.rows.find((r) => r.line_id === id)?.item ?? '', now: {} }
  // A saved change is part of what the budget is now, so what was there before comes with the change.
  const before = (id) => change?.rows.find((r) => r.line_id === id)?.before ?? lineOf(id).now
  const dated = () => ['approved', 'applied'].includes(m().state)
  const said = h('div', { class: 'block tight live-note', 'aria-live': 'polite' })
  let asked = 0
  let timer = null
  const showSaid = (c) => {
    const off = m().rows.reduce((a, r) => a + sumOf(r.delta), 0)
    said.replaceChildren(...[c && (c.needs ? note('warn', [h('b', {}, t('budget.needs')), h('br'), needsText(c)]) : note('ok', t('budget.needs_not'), 'calm')), off !== 0 && note('ask', t('budget.unbalanced', { n: Math.abs(off) }), 'calm')].filter(Boolean))
  }
  const preview = () => {
    clearTimeout(timer)
    const rows = m().rows.filter((r) => sumOf(Object.fromEntries(Object.entries(r.delta).map(([k, v]) => [k, Math.abs(v)]))) > 0)
    if (!rows.length) return showSaid(null)
    timer = setTimeout(async () => {
      const mine = ++asked
      try { const c = await call('change.preview', { ...(m().id && { id: m().id }), reason: m().reason, state: m().state, date: m().date, rows, ...home }); if (mine === asked) showSaid(c) } catch (e) { if (mine === asked) console.warn(e) }
    }, 250)
  }
  const save = () => panelSave(p, async () => {
    st.choose()
    const { id, rev, reason, state, date, rows } = m()
    st.done = st.keep(await call('change.save', { ...(id && { id, rev }), reason: reason.trim(), state, date, rows, ...home }))
    if (st.now) st.now = of(st.now)
  }).then((ok) => { if (!ok) return; if (!st.done) return p.redraw(); p.close(true); say(t('ui.saved')) })
  const remove = async () => {
    if (!(await confirmAsk(t('budget.change_delete_title'), t('budget.change_delete_body'), t('ui.delete'), true))) return
    if (await panelSave(p, () => call('change.delete', { id: change.id, ...home }))) p.close(true)
  }
  const card = (r, i) => {
    const l = lineOf(r.line_id)
    const was = before(r.line_id)
    const sums = [h('output', { class: 'num' }, comma(sumOf(was))), h('output', { class: 'num' }), h('output', { class: 'num' })]
    // The funds of the project of this window, also while another one is on the screen.
    const afters = {}, funds = lineFunds()
    const show = () => {
      for (const k of funds) { const n = (was[k] ?? 0) + (r.delta[k] ?? 0); afters[k].className = 'calc num' + (n < 0 ? ' over' : ''); afters[k].replaceChildren(comma(n)) }
      const d = sumOf(r.delta)
      sums[1].className = 'num' + signTone(d)
      sums[1].replaceChildren(signedWon(d))
      sums[2].className = 'num' + (sumOf(was) + d < 0 ? ' over' : '')
      sums[2].replaceChildren(comma(sumOf(was) + d))
    }
    const el = h('div', { class: 'line move' }, h('div', { class: 'head tight' }, h('b', {}, l.item), h('span', { class: 'hint' }, l.category), gap(), icoBtn('x', `${l.item} ${t('ui.delete')}`, () => { m().rows.splice(i, 1); p.redraw(); preview() })),
      h('div', { class: 'moves' + (funds.some((k) => Math.max(was[k] ?? 0, Math.abs(r.delta[k] ?? 0)) >= 1e10) ? ' tiny' : '') }, h('span', { class: 'hint' }), ['row_before', 'row_delta', 'row_after'].map((k) => h('span', { class: 'hint r' }, t(`budget.${k}`))),
        funds.map((k) => [h('label', { for: `d${r.line_id}-${k}` }, t(`fund.${k}`)), calc(comma(was[k] ?? 0)), deltaIn(r.delta[k] ?? 0, (n) => { r.delta[k] = n; show(); preview() }, { id: `d${r.line_id}-${k}`, 'data-f': `rows.${i}.delta.${k}`, 'aria-label': `${l.item} ${t(`fund.${k}`)} ${t('budget.row_delta')}` }), (afters[k] = calc(''))]),
        h('b', {}, t('budget.total')), sums))
    show()
    return el
  }
  const saved = async () => (await call('changes', home)).items.find((x) => x.id === change.id)
  const p = watched(openPanel({
    dirty: st.dirty,
    draw: (p) => {
      const free = lines.filter((l) => !m().rows.some((r) => r.line_id === l.id)), [fund] = lineFunds()
      return {
        title: t('budget.change_title'), marks: change && pill(t(`change_state.${change.state}`), CHANGE_TONE[change.state]),
        body: [staleNotes(p, st, (k, v) => [t(k === 'state' ? 'budget.state' : k === 'date' ? dateLabel() : k === 'rows' ? 'budget.row_delta' : 'budget.reason'), !v ? '' : k === 'state' ? t(`change_state.${v}`) : k === 'rows' ? v.map((r) => `${lineOf(r.line_id).item} ${signedWon(sumOf(r.delta))}`).join(' · ') : v], async () => { const c = await saved(); if (c) openChange(c) }),
          h('section', { class: 'block' }, h('div', { class: 'fields' },
            field(t('budget.reason'), areaIn(m().reason, (v) => { m().reason = v }, { rows: 2, maxlength: 300 }), { w: 'w6', must: true, f: 'reason' }),
            field(t('budget.state'), select(m().state, Object.keys(CHANGE_TONE).map((k) => [k, t(`change_state.${k}`)]), (v) => { m().state = v; p.redraw(); preview() }), { w: 'w3', f: 'state' }),
            field(t(dateLabel()), dateIn(m().date, (v) => { m().date = v }), { w: 'w3', must: dated(), f: 'date' }))),
          h('section', { class: 'block' }, h('header', {}, h('h2', {}, t('budget.row_delta')), h('span', { class: 'hint' }, t('won'))), m().rows.map(card),
            free.length > 0 && select('', [['', t('panel.pick_line')], ...free.map((l) => [String(l.id), `${l.category} · ${l.item}`])], (v) => { m().rows.push({ line_id: Number(v), delta: {} }); p.redraw(); p.focus(`rows.${m().rows.length - 1}.delta.${fund}`) }, { id: 'change-line', 'data-f': 'rows', 'aria-label': t('budget.add') })),
          said],
        foot: [m().id && btn(t('ui.delete'), remove, 'plain danger', { id: 'change-delete' }), gap(), btn(t('ui.cancel'), () => p.close()), btn(t(st.now ? 'panel.conflict_save' : 'ui.save'), save, 'accent', { id: 'save' })],
      }
    },
  }), st, saved)
  function dateLabel() { return m().state === 'applied' ? 'budget.date_applied' : 'budget.date_approved' }
  preview()
  if (!change) p.focus('reason')
}

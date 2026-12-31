// The list of expenses: filters, the table or the cards of a narrow window, and what is done with several at once.
const NO_FILTER = { states: [], shop: '', from: '', to: '', category: '', method: '', person: '', refund: 'all', rules: 'all', trash: false }
const METHODS = ['personal_corp', 'corp', 'personal_card', 'other_card', 'cash']
const listing = U.expenses = { filter: { ...NO_FILTER, ...kept('filter', {}) }, sort: kept('sort', null), side: kept('side', true), over: false, picked: new Set(), last: null, shown: 100, picks: new Map(), asking: new Set() }
const slim = matchMedia('(max-width: 900px)')
const tiny = matchMedia('(max-width: 720px)')
for (const m of [slim, tiny]) m.addEventListener('change', () => { listing.over = false; if (U.tab === 'expenses') draw() })

// ---------- which ones ----------
const plainText = (s) => String(s ?? '').normalize('NFKC').toLowerCase().replace(/\s/g, '')
function isListed(e) {
  const f = listing.filter
  if ((e.state === 'trash') !== f.trash) return false
  if (!f.trash && f.states.length && !f.states.includes(e.state)) return false
  if (f.shop && !plainText(e.shop).includes(plainText(f.shop))) return false
  if ((f.from && e.date < f.from) || (f.to && e.date > f.to)) return false
  if (f.category === 'none' ? e.category != null : f.category && e.category !== Number(f.category) && categoryOf(e.category)?.parent !== Number(f.category)) return false
  if (f.method && e.method !== f.method) return false
  if (f.person && e.person !== Number(f.person)) return false
  if (f.refund === 'on' && !e.refund) return false
  return f.rules === 'all' || (f.rules === 'bad') === e.violations.length > 0
}
const sortValue = (e, key) => ({ shop: e.shop, amount: e.base, category: e.category_name, date: `${e.date} ${e.time}`, method: t(`method.${e.method}`) + e.last4 })[key]
const listedExpenses = () => sorted(S.expenses.filter(isListed), listing.sort, sortValue)
function setFilter(change, all = true) {
  Object.assign(listing.filter, change)
  keep('filter', listing.filter)
  listing.shown = 100
  all ? draw() : drawExpenses()
}
const clearFilter = () => setFilter({ ...NO_FILTER, states: [], trash: listing.filter.trash })
const isFiltered = () => Object.entries(NO_FILTER).some(([k, v]) => k !== 'trash' && String(listing.filter[k]) !== String(v))
/** For a select: the parents, each followed by its children. */
const categoryChoices = (which = () => true) => S.categories.filter(which).map((c) => [String(c.id), c.parent ? `\u2003${c.name}` : c.name])
const peopleNames = (e) => { const [first, ...rest] = e.attendees; const name = personOf(first?.person)?.name ?? ''; return rest.length ? t('list.with', { name, n: rest.length }) : name }

/** A field for a day or a time; it says itself when it is empty. */
const whenInput = (type, value, act, props) => h('input', { type, value, 'data-empty': !value, onchange: (e) => { e.target.toggleAttribute('data-empty', !e.target.value); act(e.target.value) }, ...props })

// ---------- filters ----------
function filterSide() {
  const f = listing.filter
  const up = (label, node) => h('label', { class: 'up' }, label, node)
  const pickState = (s) => setFilter({ states: f.states.includes(s) ? f.states.filter((x) => x !== s) : [...f.states, s], trash: false })
  return h('aside', { class: 'side', 'aria-label': t('filter.title') },
    h('header', {}, t('filter.title'), h('span', { class: 'gap' }), link(t('act.reset'), clearFilter, { id: 'reset-filter' }), icoBtn('left', t('filter.fold'), () => { if (slim.matches) listing.over = false; else keep('side', listing.side = false); draw() }, { id: 'fold-filter' })),
    h('div', { class: 'in', 'data-scroll': 'filter' },
      h('div', { class: 'states' }, ['loose', 'draft', 'review', 'approved'].map((s) => h('button', { class: 'pill', type: 'button', id: `state-${s}`, 'aria-pressed': String(f.states.includes(s)), onclick: () => pickState(s) }, h('i', { class: `dot ${s}` }), h('span', { class: 'cut' }, t(`state.${s}`))))),
      up(t('col.shop'), h('input', { type: 'search', id: 'filter-shop', value: f.shop, placeholder: t('filter.shop'), oninput: (e) => setFilter({ shop: e.target.value }, false) })),
      h('div', { class: 'two' }, up(t('filter.from'), whenInput('date', f.from, (v) => setFilter({ from: v }, false), { id: 'filter-from' })), up(t('filter.to'), whenInput('date', f.to, (v) => setFilter({ to: v }, false), { id: 'filter-to' }))),
      up(t('col.category'), select(f.category, [['', t('act.all')], ['none', t('list.no_category')], ...categoryChoices()], (v) => setFilter({ category: v }), { id: 'filter-category' })),
      up(t('col.method'), select(f.method, [['', t('act.all')], ...METHODS.map((m) => [m, t(`method.${m}`)])], (v) => setFilter({ method: v }), { id: 'filter-method' })),
      up(t('col.person'), select(f.person, [['', t('act.all')], ...S.people.filter((p) => !p.hidden || String(p.id) === f.person).map((p) => [String(p.id), p.name])], (v) => setFilter({ person: v }), { id: 'filter-person' })),
      segment(f.refund, [['all', t('act.all')], ['on', t('col.refund')]], (v) => setFilter({ refund: v }), t('col.refund')),
      segment(f.rules, [['all', t('act.all')], ['ok', t('filter.ok')], ['bad', t('filter.bad')]], (v) => setFilter({ rules: v }), t('filter.rules')),
      h('button', { class: 'pill trash', id: 'filter-trash', type: 'button', 'aria-pressed': String(f.trash), onclick: () => { listing.picked.clear(); setFilter({ trash: !f.trash, states: [] }) } }, svg('trash', 14), t('state.trash'), h('span', { class: 'gap' }), h('span', { class: 'num' }, comma(S.expenses.filter((e) => e.state === 'trash').length)))))
}
function filterChips() {
  const f = listing.filter, chips = []
  const chip = (kind, text, off) => chips.push(h('button', { class: `chip ${kind}`, type: 'button', 'aria-label': t('filter.remove', { name: text }), onclick: () => setFilter(off) }, h('span', { class: 'cut' }, text), svg('x', 12)))
  if (f.trash) chip('trash', t('state.trash'), { trash: false })
  for (const s of f.states) chip(`state ${s}`, t(`state.${s}`), { states: f.states.filter((x) => x !== s) })
  if (f.shop) chip('shop', f.shop, { shop: '' })
  if (f.from || f.to) chip('date', `${day(f.from)} ~ ${day(f.to)}`, { from: '', to: '' })
  if (f.category) chip('category', f.category === 'none' ? t('list.no_category') : categoryOf(Number(f.category))?.full ?? '', { category: '' })
  if (f.method) chip('method', t(`method.${f.method}`), { method: '' })
  if (f.person) chip('person', personOf(Number(f.person))?.name ?? '', { person: '' })
  if (f.refund !== 'all') chip('refund', t('col.refund'), { refund: 'all' })
  if (f.rules !== 'all') chip(f.rules, t(`filter.${f.rules}`), { rules: 'all' })
  return chips.length > 0 && h('div', { class: 'chips' }, chips)
}

// ---------- one row ----------
function categoryCell(e) {
  let picks = listing.picks.get(e.id)?.filter((p) => categoryOf(p.category)) ?? []
  if (picks[0]?.category === e.category) picks = []
  if (listing.asking.has(e.id)) return h('span', { class: 'pill ai' }, spin(), t('list.asking'))
  if (picks.length) {
    const box = () => h('div', {}, h('h3', {}, t('list.suggested')), h('div', { class: 'why-list' }, picks.map((p) => h('button', { type: 'button', onclick: () => { hideTip(); applyPick(e.id, p) } }, h('b', {}, categoryOf(p.category).full), h('small', {}, p.why)))))
    const node = h('button', { class: 'pill ai', type: 'button', id: `pill-${e.id}`, 'aria-label': t('list.use', { name: categoryOf(picks[0].category).full }), onclick: (ev) => { ev.stopPropagation(); hideTip(); applyPick(e.id, picks[0]) } }, svg('spark', 13), h('span', { class: 'cut' }, categoryOf(picks[0].category).full))
    node.addEventListener('mouseenter', () => tip(node, box()))
    node.addEventListener('mouseleave', laterHide)
    node.addEventListener('focus', () => tip(node, box()))
    node.addEventListener('blur', laterHide)
    return node
  }
  if (e.category == null && !['approved', 'trash'].includes(e.state)) return h('button', { class: 'pill ai', type: 'button', id: `pill-${e.id}`, onclick: (ev) => { ev.stopPropagation(); suggestCategories([e.id]) } }, svg('spark', 13), h('span', { class: 'cut' }, t('list.suggest_one')))
  return e.category_name ? two(e.category_name) : h('span', { class: 'hint' }, t('list.no_category'))
}
const NOTE_ORDER = ['card_canceled', 'ai_read', 'partial_cancel', 'split', 'edited', 'no_time', 'manual']
function noteTags(e) {
  const all = NOTE_ORDER.filter((n) => e.notes.includes(n))
  return all.length > 0 && h('span', { class: 'notes', title: all.map((n) => t(`note.${n}`)).join(', ') }, h('span', { class: `tag ${{ ai_read: 'ai', card_canceled: 'odd' }[all[0]] ?? ''}` }, h('span', { class: 'cut' }, t(`note.${all[0]}`))), all.length > 1 && h('small', {}, `+${all.length - 1}`))
}
const stateLine = (e) => e.state !== 'loose' && h('small', {}, statePill(e.state), h('span', { class: 'cut' }, reportOf(e.report)?.title ?? ''))
const amountText = (e) => [money(e.base), e.currency !== baseCurrency() && h('small', { class: 'foreign' }, `${money(e.amount, e.currency)} ${e.currency}`)]
const pickBox = (e, ids) => h('input', { type: 'checkbox', id: `pick-${e.id}`, 'data-pick': e.id, checked: listing.picked.has(e.id), 'aria-label': t('act.pick_one', { name: `${e.shop} ${money(e.base)}` }), onclick: (ev) => {
  const [a, b] = [ids.indexOf(listing.last), ids.indexOf(e.id)]
  const which = ev.shiftKey && a >= 0 ? ids.slice(Math.min(a, b), Math.max(a, b) + 1) : [e.id]
  for (const id of which) listing.picked[ev.target.checked ? 'add' : 'delete'](id)
  listing.last = e.id
  draw()
} })
/** What a row and a card share: a press or Enter opens it, Space picks it, the arrows go on. */
const rowProps = (e, ids) => ({
  tabindex: 0, id: `expense-${e.id}`, 'data-expense': e.id,
  onclick: (ev) => { if (!ev.target.closest('button, input, .pickzone')) openExpense(e.id, ids) },
  onkeydown: (ev) => {
    if (ev.target !== ev.currentTarget) return
    if (ev.key === 'Enter') { ev.preventDefault(); openExpense(e.id, ids) }
    if (ev.key === ' ') { ev.preventDefault(); byId(`pick-${e.id}`).click() }
    if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
      ev.preventDefault()
      const all = [...document.querySelectorAll('#expense-list [data-expense]')]
      all[all.indexOf(ev.currentTarget) + (ev.key === 'ArrowDown' ? 1 : -1)]?.focus()
    }
  },
})
/** The last digits stay when the card's name is cut. */
const wayCell = (e) => h('span', { class: 'waycell', title: `${t(`method.${e.method}`)} ${e.card_name} ${e.last4}`.trim() }, methodArt(e.method), h('span', { class: 'two' }, e.last4 ? e.card_name || t(`method.${e.method}`) : t(`method.${e.method}`)), e.last4 && h('span', { class: 'num' }, e.last4))
const expenseRow = (e, ids) => h('tr', { class: listing.picked.has(e.id) ? 'on' : '', ...rowProps(e, ids) },
  h('td', { class: 'pickzone' }, pickBox(e, ids)), h('td', { class: 'pic' }, receiptThumb(e.receipts[0])), h('td', { class: 'whole marks' }, e.state !== 'trash' && markOf(e, (v) => openRule(e, v))),
  h('td', { title: e.shop }, h('span', { class: 'shop' }, stateLine(e), goBtn(`go-${e.id}`, h('b', {}, e.shop), () => openExpense(e.id, ids)))),
  h('td', { class: 'r money' }, amountText(e)), h('td', { title: e.category_name || null }, categoryCell(e)), h('td', { class: 'num', title: `${day(e.date)} ${e.time}` }, shortDay(e.date)), h('td', {}, wayCell(e)),
  h('td', { class: 'less', title: e.attendees.map((a) => personOf(a.person)?.name).join(', ') }, two(peopleNames(e))), h('td', { class: 'less notecol' }, noteTags(e)))
function expenseTable(rows, ids) {
  const at = listing.sort ?? ['date', -1]
  const sortBy = (next) => {
    if (!next && !listing.sort) next = ['date', 1]
    keep('sort', listing.sort = next?.[0] === 'date' && next[1] < 0 ? null : next)
    draw()
  }
  const all = ids.length > 0 && ids.every((id) => listing.picked.has(id))
  const box = h('input', { type: 'checkbox', id: 'pick-all', checked: all, 'aria-label': t('act.pick_all'), onclick: () => { listing.picked = new Set(all ? [] : ids); draw() } })
  box.indeterminate = !all && listing.picked.size > 0
  return h('table', {}, h('colgroup', {}, [34, 40, 28, 0, 88, 118, 62, 134].map((w) => h('col', { class: w === 134 ? 'waycol' : null, style: w ? `width:${w}px` : null })), h('col', { class: 'less', style: 'width:88px' }), h('col', { class: 'less notecol', style: 'width:82px' })),
    h('thead', {}, h('tr', {}, h('th', {}, box), h('th', {}, h('span', { class: 'unseen' }, t('col.receipt'))), h('th'), sortHead(t('col.shop'), 'shop', at, sortBy), sortHead(t('col.amount'), 'amount', at, sortBy, 'r'), sortHead(t('col.category'), 'category', at, sortBy), sortHead(t('col.date'), 'date', at, sortBy), sortHead(t('col.method'), 'method', at, sortBy), h('th', { class: 'less' }, t('col.attendees')), h('th', { class: 'less notecol' }, t('col.note')))),
    h('tbody', {}, rows.map((e) => expenseRow(e, ids))))
}
const longDay = dayFormat({ year: 'numeric', month: 'short', day: 'numeric', weekday: 'short' })
function expenseCards(rows, ids) {
  const out = []
  let last
  for (const e of rows) {
    if (e.date !== last && (!listing.sort || listing.sort[0] === 'date')) out.push(h('h3', { class: 'dayhead' }, h('span', {}, longDay(last = e.date))))
    out.push(h('article', { class: 'card' + (listing.picked.has(e.id) ? ' on' : ''), ...rowProps(e, ids) },
      h('label', { class: 'pickzone' }, pickBox(e, ids)), receiptThumb(e.receipts[0]),
      h('div', { class: 'what' }, h('div', { class: 'top' }, statePill(e.state), h('span', { class: 'cut hint' }, reportOf(e.report)?.title ?? ''), h('span', { class: 'gap' }), h('span', { title: t(`method.${e.method}`) }, methodArt(e.method))),
        h('div', { class: 'low' }, markOf(e, (v) => openRule(e, v)), goBtn(`go-${e.id}`, h('b', { class: 'cut' }, e.shop), () => openExpense(e.id, ids)), h('span', { class: 'gap' }), h('span', { class: 'money' }, amountText(e))),
        h('div', { class: 'top' }, h('span', { class: 'cut hint' }, categoryCell(e)), listing.sort && listing.sort[0] !== 'date' && h('span', { class: 'hint num' }, shortDay(e.date))))))
  }
  return h('div', { class: 'cards' }, out)
}

// ---------- receipts that are being read or need the person ----------
function jobLines() {
  if (listing.filter.trash) return null
  const reading = S.jobs.filter((j) => j.state === 'reading')
  return [
    reading.length > 0 && h('button', { class: 'reading', id: 'reading', type: 'button', onclick: () => openReceipts() }, spin(), h('span', {}, t('read.reading_n', { n: reading.length })), h('span', { class: 'cut hint' }, reading.map(jobName).join(', ')), h('span', { class: 'gap' }), h('span', { class: 'link' }, t('act.open'))),
    S.jobs.filter((j) => j.state === 'failed' || j.state === 'ask').map((j) => h('div', { class: `jobline ${j.state}`, 'data-job': j.id, 'data-id': `job-${j.id}` }, receiptThumb(j.file),
      h('span', { class: 'shop' }, h('b', {}, j.state === 'ask' ? `${j.shop} ${money(j.amount, j.currency || baseCurrency())}`.trim() : jobName(j)), h('small', {}, h('span', { class: `tag ${j.state === 'ask' ? 'odd' : 'bad'}` }, t(`read.${j.state}`)), h('span', { class: 'cut' }, j.state === 'ask' ? t('read.ask_hint') : t(j.error || 'error.ai')))), h('span', { class: 'gap' }),
      j.state === 'ask' ? btn(t('read.look'), () => openAsk(j.id), 'small line') : [btn(t('read.write'), () => writeJob(j.id), 'small line'), btn(t('read.again'), () => run(() => call('receipt.again', { job: j.id })), 'small')],
      icoBtn('x', t('read.drop'), () => run(() => call('receipt.drop', { job: j.id })))))]
}

// ---------- what can be done ----------
const pickedIds = () => [...listing.picked]
const skippedText = (n) => (n > 0 ? ` ${t('said.skipped', { n })}` : '')
async function askTrash(ids) {
  const loose = ids.map(expenseOf).filter(Boolean)
  if (!(await confirmAsk(t('list.trash_ask', { n: ids.length }), t('list.trash_body', { sum: money(loose.reduce((a, e) => a + e.base, 0)) }), t('act.delete')))) return false
  const out = await run(() => call('expense.trash', { ids }))
  if (!out) return false
  for (const id of ids) listing.picked.delete(id)
  draw()
  say(t('list.trashed', { n: out.n ?? 0 }) + skippedText(out.skipped), { act: out.n > 0 && [t('act.undo'), () => run(() => call('expense.restore', { ids }))] })
  return true
}
async function restoreExpenses(ids) {
  const out = await run(() => call('expense.restore', { ids }))
  if (!out) return false
  listing.picked.clear()
  draw()
  say(t('list.restored', { n: out.n ?? 0 }) + skippedText(out.skipped))
  return true
}
async function purgeExpenses(ids) {
  if (!(await confirmAsk(t('list.purge_ask', { n: ids.length }), t('list.purge_body'), t('list.purge'), true))) return false
  const out = await run(() => call('expense.purge', { ids }))
  if (!out) return false
  listing.picked.clear()
  draw()
  say(t('list.purged', { n: out.n ?? 0 }) + skippedText(out.skipped))
  return true
}
/** Into a new report or one that is being written. */
function putMenu(anchor, ids) {
  const drafts = S.reports.filter((r) => r.state === 'draft')
  const free = ids.filter((id) => expenseOf(id)?.state === 'loose')
  if (!free.length) return say(t('list.none_loose'), { error: true })
  menu(anchor, [
    { icon: 'plus', text: t('list.new_report'), id: 'put-new', act: async () => {
      if (!(await confirmAsk(t('list.new_report_ask', { n: free.length }), t('list.new_report_body', { sum: money(free.reduce((a, id) => a + expenseOf(id).base, 0)) }), t('list.new_report_do')))) return
      const out = await run(() => call('report.create', { expenses: free }))
      if (!out) return
      listing.picked.clear()
      openReport(out.id)
    } },
    drafts.length > 0 && { sep: t('state.draft') },
    ...drafts.map((r) => ({ node: h('span', { class: 'putrow' }, h('span', { class: 'cut' }, r.title), h('span', { class: 'hint num' }, money(r.total))), act: async () => {
      const out = await run(() => call('report.put', { id: r.id, ids: free }))
      if (!out) return
      listing.picked.clear()
      draw()
      say(t('list.put_done', { n: out.n ?? 0, title: r.title }) + skippedText((out.skipped ?? 0) + ids.length - free.length), { act: [t('act.open'), () => openReport(r.id)] })
    } })),
  ])
}
/** Asks for categories; they come as pills, and go in only when they are pressed. */
async function suggestCategories(ids) {
  ids = ids.filter((id) => !['approved', 'trash'].includes(expenseOf(id)?.state))
  if (!ids.length) return say(t('error.nothing'), { error: true })
  ids.forEach((id) => listing.asking.add(id))
  draw()
  try {
    const out = await call('expense.suggest', { ids })
    const found = (out.list ?? []).filter((x) => x.picks?.length)
    for (const x of found) listing.picks.set(x.id, x.picks)
    const useful = found.filter((x) => x.picks.some((p) => p.category !== expenseOf(x.id)?.category))
    if (!useful.length) say(t(found.length ? 'list.same_already' : out.by === 'rules' ? 'error.ai' : 'list.no_picks'))
    else if (out.by === 'rules') say(t('list.by_rules'))
  } catch (e) { sayError(e) } finally {
    ids.forEach((id) => listing.asking.delete(id))
    draw()
  }
}
/** Who thought of it is kept, so that only what a person chose counts as recent. */
const pickedBy = (from) => (from === 'last' ? '' : from ?? '')
async function applyPick(id, { category, from }) {
  const e = expenseOf(id)
  const out = await run(() => call('expense.save', { id, rev: e.rev, category, category_by: pickedBy(from) }))
  if (!out) return
  if (out.conflict) return say(t('conflict.title'), { error: true })
  listing.picks.delete(id)
  draw()
  say(t('list.applied', { n: 1 }))
}
const openPicks = () => S.expenses.map((e) => [e, listing.picks.get(e.id)?.find((p) => categoryOf(p.category))]).filter(([e, p]) => p && p.category !== e.category && !['approved', 'trash'].includes(e.state))
async function applyAllPicks() {
  const by = new Map()
  for (const [e, p] of openPicks()) { const key = `${p.category}|${pickedBy(p.from)}`; by.set(key, [...(by.get(key) ?? []), e.id]) }
  let n = 0, skipped = 0
  await run(async () => { for (const [key, ids] of by) { const [category, category_by] = key.split('|'); const out = await call('expense.bulk', { ids, set: { category: Number(category), category_by } }); n += out.changed ?? 0; skipped += out.skipped ?? 0 } })
  listing.picks.clear()
  draw()
  say(t('list.applied', { n }) + skippedText(skipped))
}
function picksBar() {
  const n = openPicks().length
  return n > 0 && h('div', { class: 'banner picks-bar' }, svg('spark', 14), h('span', {}, t('list.picks_ready', { n })), h('span', { class: 'gap' }), btn(t('list.apply_all'), applyAllPicks, 'small ai', { id: 'apply-picks' }), link(t('act.cancel'), () => { listing.picks.clear(); draw() }))
}

// ---------- the screen ----------
function pickedTools(ids) {
  const sum = ids.reduce((a, id) => a + expenseOf(id).base, 0)
  const head = [h('b', { class: 'picked' }, t('list.picked', { n: ids.length, sum: money(sum) })), icoBtn('x', t('list.unpick'), () => { listing.picked.clear(); draw() }, { id: 'unpick' }), h('span', { class: 'gap' })]
  if (listing.filter.trash) return [...head, btn([svg('back', 15), t('act.undo')], () => restoreExpenses(ids), 'line', { id: 'restore' }), btn(t('list.purge'), () => purgeExpenses(ids), 'red', { id: 'purge' })]
  return [...head,
    btn(t('list.put'), (e) => putMenu(e.currentTarget, ids), 'fill', { id: 'put-report', 'aria-haspopup': 'menu' }), btn(t('list.bulk'), () => openBulk(ids), '', { id: 'bulk' }),
    btn([svg('spark', 15), t('list.suggest')], () => suggestCategories(ids), 'ai', { id: 'suggest', disabled: listing.asking.size > 0 }), btn(t('act.export'), () => openExport({ expenses: ids }), '', { id: 'export-picked' }), btn(t('act.delete'), () => askTrash(ids), 'red', { id: 'trash' })]
}
const addButtons = () => [btn([svg('plus', 15), t('act.add')], () => openExpense(null), 'fill', { id: 'add' }), btn([svg('scan', 15), t('list.read')], () => openReceipts(), 'line', { id: 'read-receipts' })]
const importButton = (key, to) => btn([svg('table', 15), t(key)], () => openTable({ to }), 'line', { id: 'import-expenses' })
function noExpenses() {
  if (listing.filter.trash) return blank(t('list.trash_empty'), null, btn(t('list.leave_trash'), () => setFilter({ trash: false })))
  if (isFiltered()) return blank(t('list.no_match'), null, btn(t('act.reset'), clearFilter, 'line'))
  return blank(t('list.start'), t('list.start_hint'), !S.sample && btn(t('sample.load'), loadSample, 'fill', { id: 'load-sample' }), btn([svg('scan', 15), t('list.read')], () => openReceipts(), 'line', { id: 'read-receipts' }), importButton('list.import_lines', 'cards'), btn([svg('plus', 15), t('list.add_one')], () => openExpense(null), '', { id: 'add' }))
}
function drawExpenses() {
  const main = byId('expense-main')
  if (!main) return
  const rows = listedExpenses(), ids = rows.map((e) => e.id)
  listing.picked = new Set(pickedIds().filter((id) => ids.includes(id)))
  const picked = pickedIds(), bare = !rows.length && !isFiltered() && !listing.filter.trash
  const sideOpen = slim.matches ? listing.over : listing.side
  const shown = rows.slice(0, listing.shown)
  const more = () => { if (listing.shown < rows.length) { listing.shown += 100; draw() } }
  main.replaceChildren(...[
    sampleBanner(), jobLines(),
    !bare && h('div', { class: 'tools' }, !sideOpen && btn([svg('filter', 15), t('filter.title')], () => { if (slim.matches) listing.over = true; else keep('side', listing.side = true); draw() }, isFiltered() ? 'line' : '', { id: 'filters' }),
      picked.length ? pickedTools(picked) : listing.filter.trash ? h('span', { class: 'hint' }, t('list.trash_hint')) : [!tiny.matches && addButtons(), importButton('list.import', 'expenses')]),
    !bare && filterChips(), picksBar(),
    rows.length ? h('div', { class: 'table', id: 'expense-list', 'data-scroll': 'expenses', onscroll: (e) => { const b = e.target; if (b.scrollTop + b.clientHeight > b.scrollHeight - 200) more() } },
      tiny.matches ? expenseCards(shown, ids) : expenseTable(shown, ids), rows.length > shown.length && h('div', { class: 'more' }, btn(t('act.more'), more, 'bare', { id: 'more' }))) : noExpenses(),
    rows.length > 0 && h('div', { class: 'foot' }, h('span', {}, t('list.count', { n: rows.length })), h('span', {}, t('list.sum'), ' ', h('b', {}, money(rows.reduce((a, e) => a + e.base, 0)))), rows.length > shown.length && h('span', {}, t('list.shown', { n: shown.length }))),
    !bare && tiny.matches && !picked.length && !listing.filter.trash && h('div', { class: 'floating' }, btn([svg('scan', 16), t('col.receipt')], () => openReceipts(), 'fill', { id: 'read-receipts' }), btn([svg('pen', 16), t('list.by_hand')], () => openExpense(null), 'fill', { id: 'add' })),
  ].flat(Infinity).filter(Boolean))
}
SCREENS.expenses = {
  draw(root) {
    const bare = !S.expenses.some((e) => e.state !== 'trash') && !isFiltered() && !listing.filter.trash && !S.expenses.length
    root.append(h('div', { class: 'screen expenses' }, !bare && (slim.matches ? listing.over : listing.side) && filterSide(), h('div', { class: 'main', id: 'expense-main', onpointerdown: () => { if (listing.over) { listing.over = false; setTimeout(draw, 200) } } })))
    drawExpenses()
  },
  leave() { listing.over = false },
}

// ---------- where a file may be dropped ----------
let dragging = 0
const dropShown = (on) => document.body.classList.toggle('dropping', on)
addEventListener('dragenter', (e) => { if (e.dataTransfer?.types.includes('Files')) { dragging++; dropShown(true) } })
addEventListener('dragleave', () => { if (--dragging <= 0) { dragging = 0; dropShown(false) } })
addEventListener('drop', () => { dragging = 0; dropShown(false) }, true)

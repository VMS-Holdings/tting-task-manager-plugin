// The list of expenses: finding, filtering, and what can be done to several at once.
const NO_FILTER = { q: '', from: '', to: '', states: [], kinds: [], line_ids: [], finding: '', fund: '', left: '', ids: [] }
const SP = { ...NO_FILTER, sort: 'date', desc: true, page: 1, picked: new Set(), open: false, project: null, lines: [], rows: [] }
const STATES = ['draft', 'ready', 'submitted']
const spendQuery = () => Object.fromEntries([...Object.keys(NO_FILTER), 'sort', 'desc', 'page'].map((k) => [k, SP[k]]))
const spendFiltered = () => Object.keys(NO_FILTER).some((k) => SP[k].length > 0)
const clearFilter = () => Object.assign(SP, structuredClone(NO_FILTER), { page: 1 })
const itemName = (lines, id) => lines.find((l) => l.id === id)?.item ?? t('report.no_line')
const itemsText = (items) => (!items.length ? '' : items.length > 1 ? t('spend.more_lines', { name: items[0], n: items.length - 1 }) : items[0])
const findingName = (v) => (v === 'need' ? t('spend.filter_need') : t(`rule.${v}.name`))
const whyText = (why) => (/^(error|bad)\./.test(why) ? errorText(new Error(why)) : why)
const skippedText = (skipped) => (skipped?.length ? ' ' + t('spend.skipped', { n: skipped.length, why: [...new Set(skipped.map((x) => whyText(x.why)))].join(' ') }) : '')
const checkPill = (row) => [row.findings > 0 && h('span', { class: 'pill need', title: t('panel.need_n', { n: row.findings }) }, svg('warn', 13, 2), h('span', { class: 'num' }, comma(row.findings))),
  row.look === 'raised' && pill('AI', 'brand', 'spark'), row.review === 'requested' && pill(t('spend.review_left'), 'unsure'), row.lacks > 0 && h('span', { class: 'hint num' }, t('spend.lacks', { n: row.lacks }))]

// ---------- changing several ----------
/** Deletes, with six seconds to take it back. True when something was deleted. */
async function deleteExpenses(ids) {
  if (ids.length > 1 && !(await confirmAsk(t('spend.delete_title'), t('spend.delete_body', { n: ids.length }), t('spend.delete'), true))) return false
  let r
  if (!(await run(async () => { r = await call('expense.delete', { ids }) }))) return false
  if (!r.n) { say(skippedText(r.skipped).trim(), { error: true, ms: 6000 }); return false }
  say(t('ui.deleted_n', { n: r.n }) + skippedText(r.skipped), { ms: 6000, act: [t('ui.undo'), () => run(async () => { await call('expense.restore', { removed: r.removed }); say(t('ui.restored')) })] })
  return true
}
/** Moves expenses to a state. Asks for the day or the reason when the state needs one. True when something moved. */
async function moveExpenses(ids, state, submitted = false) {
  const extra = state === 'submitted' ? await askMove(state, { date: S.today }) : submitted ? await askMove(state, { reason: '' }) : {}
  if (!extra) return false
  let r
  const move = (more) => run(async () => { r = await call('expense.state', { ids, state, ...extra, ...more }) })
  if (!(await move({}))) return false
  if (r.ask?.need) {
    if (!(await confirmAsk(t('spend.need_title'), t('spend.need_body', { n: r.ask.need }), t('ui.ask')))) return false
    if (!(await move({ force: true }))) return false
  }
  say(r.done.length ? t('spend.state_done', { n: r.done.length }) + skippedText(r.skipped) : skippedText(r.skipped).trim(), { error: !r.done.length, ms: 6000 })
  return r.done.length > 0
}
/** The day it was put into the portal, or why it goes back. Null when given up. */
function askMove(state, value) {
  return new Promise((done) => {
    let answer = null
    const give = () => {
      if ('reason' in value && !value.reason.trim()) return refuse(p, new Error('bad.reason@reason'))
      if ('date' in value && !value.date) return refuse(p, new Error('bad.required@date'))
      answer = value
      p.close(true)
    }
    const p = openPanel({ onclose: () => done(answer), draw: () => ({
      title: t(state === 'submitted' ? 'panel.to_submitted' : 'spend.reopen_title'),
      body: 'date' in value ? field(t('spend.submitted_on'), dateIn(value.date, (v) => { value.date = v }), { must: true, f: 'date' }) : field(t('spend.reopen_reason'), areaIn(value.reason, (v) => { value.reason = v }, { maxlength: 300 }), { must: true, f: 'reason' }),
      foot: [gap(), btn(t('ui.cancel'), () => p.close(true), 'plain'), btn(t(state === 'submitted' ? 'panel.to_submitted' : 'panel.reopen'), give, 'accent', { id: 'move' })],
    }) })
    p.focus('date' in value ? 'date' : 'reason')
  })
}
/** Asks the model which budget line each picked expense belongs to, and saves the ones the person keeps. */
async function suggestLines(ids) {
  const at = here(), job = {}
  let found = null, by = ''
  const p = openPanel({ onclose: () => job.stop?.(), draw: () => {
    const on = found?.filter((x) => x.on && x.line_id) ?? []
    return {
      title: t('spend.suggest'),
      body: job.busy ? busyLine(t('ui.loading'), job) : !found ? note('stop', t('ui.ai_off'), 'bad', btn(t('ui.retry'), ask, 'small')) : [madeBy({ by }), h('div', { class: 'choices' }, found.map((x) => h('div', { class: 'suggest-row' },
        h('input', { type: 'checkbox', checked: x.on, 'aria-label': `${t('spend.pick')} ${x.row.vendor}`, onchange: (e) => { x.on = e.target.checked; p.redraw() }, 'data-f': `on.${x.row.id}` }),
        h('div', { class: 'gap' }, h('b', { class: 'one' }, x.row.vendor || x.row.purpose), h('span', { class: 'hint' }, [x.row.purpose, itemsText(x.row.items)].filter(Boolean).join(' · ')), x.reason && h('span', { class: 'hint reason' }, svg('spark', 13), x.reason)),
        lineSelect(SP.lines, x.line_id, (v) => { x.line_id = v; x.on = !!v; p.redraw() }, { 'aria-label': `${t('f.line')} ${x.row.vendor}`, 'data-f': `line.${x.row.id}` }))))],
      foot: [gap(), btn(t('ui.close'), () => p.close(true), 'plain'), btn(`${t('panel.suggest_apply')} ${comma(on.length)}`, () => keep(on), 'accent', { disabled: !on.length || job.busy, id: 'suggest-save' })],
    }
  } })
  async function ask() {
    const rows = SP.rows.filter((r) => ids.includes(r.id))
    const r = await think(job, () => p.el.isConnected && p.redraw(), 'ai.items', { expense_ids: ids, ...at })
    if (!r) return
    by = r.by
    found = rows.map((row) => { const x = r.items.find((i) => i.expense_id === row.id); return { row, line_id: x?.line_id ?? null, reason: x?.reason ?? '', on: !!x?.line_id && itemName(SP.lines, x.line_id) !== row.items[0] } })
    p.redraw()
  }
  async function keep(on) {
    let n = 0
    const ok = await run(async () => {
      for (const x of on) {
        const { expense } = await call('expense', { id: x.row.id })
        const empty = expense.lines.filter((l) => !l.line_id)
        for (const l of empty.length ? empty : expense.lines.slice(0, 1)) l.line_id = x.line_id
        const r = await call('expense.save', { expense: expenseInput(expense) })
        if (r.conflict || r.gone) throw new Error('error.changed')
        n++
      }
    })
    if (ok) { p.close(true); say(t('ui.saved')) }
  }
  p.onoutside = async () => {
    const { rows } = await call('expenses', { ids, ...at }).catch(() => ({}))
    if (!rows || !found || !p.el.isConnected) return
    if (!rows.length) return goneAway(p)
    found = found.filter((x) => rows.some((r) => r.id === x.row.id))
    p.redraw()
  }
  ask()
}
/** Links one shared file to every picked expense. */
async function attachShared(ids) {
  const at = here()
  let items = [], label = 'etc'
  const read = async () => { items = (await call('files', { shared: true, ...at })).items }
  try { await read() } catch (e) { return sayError(e) }
  const attach = async (id, more = {}) => { if (await run(() => call('file.edit', { id, shared: true, link: ids, ...more }))) { p.close(true); say(t('ui.saved')) } }
  const p = openPanel({ draw: () => ({
    title: t('spend.attach_shared'), marks: [pill(t('ui.count', { n: ids.length }), 'brand')],
    body: [h('section', { class: 'block' }, field(t('panel.file_label'), labelSelect(label, (v) => { label = v })), dropBox(t('panel.file_drop'), null, async (files) => { for (const f of files) await attach(f.id, { label }) }, { cls: 'drop' })),
      h('section', { class: 'block' }, h('h2', {}, t('panel.shared_pick')), items.length ? items.map((f) => h('button', { class: 'choice', type: 'button', onclick: () => attach(f.id) }, svg('paper'), h('span', { class: 'one gap' }, f.name), pill(t(`label.${f.label || 'etc'}`)), h('span', { class: 'hint num' }, t('panel.file_links', { n: f.expenses.length })))) : h('p', { class: 'hint' }, t('panel.shared_none')))],
  }) })
  p.onoutside = () => read().then(() => p.el.isConnected && p.redraw(), () => {})
}

// ---------- the table ----------
const spendRow = (r, { onopen = openExpense, pick = true } = {}) => {
  const open = () => onopen(r.id)
  const name = r.vendor || r.purpose || t('spend.untitled')
  const tr = h('tr', { class: 'go' + (pick && SP.picked.has(r.id) ? ' on' : '') + (r.cancelled ? ' cancelled' : ''), 'data-id': r.id, tabindex: '0', onclick: (e) => !e.target.closest('.no-open') && open(), onkeydown: (e) => { if (e.target === tr && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); open() } } },
    pick && h('td', { class: 'c-pick no-open' }, h('label', { class: 'pick-box' }, h('input', { type: 'checkbox', checked: SP.picked.has(r.id), 'aria-label': `${t('spend.pick')} ${name}`, onchange: (e) => { SP.picked[e.target.checked ? 'add' : 'delete'](r.id); tr.classList.toggle('on', e.target.checked); drawPicked() } }))),
    h('td', { class: 'num c-date' }, day(r.date) || h('span', { class: 'hint' }, '–')), h('td', { class: 'c-vendor' }, h('b', { class: 'one' }, name)), h('td', { class: 'c-purpose' }, h('span', { class: 'one' }, r.purpose)),
    h('td', { class: 'c-line' }, h('span', { class: 'one' }, itemsText(r.items))), h('td', { class: 'c-evi' }, evidenceMark(r)), h('td', { class: 'r num c-exec' }, comma(r.exec)), h('td', { class: 'c-state' }, h('span', { class: 'pills' }, statePill(r.state, r.cancelled))), h('td', { class: 'r c-check' }, h('span', { class: 'pills' }, checkPill(r))))
  return tr
}
function spendTable(d) {
  const all = d.rows.length > 0 && d.rows.every((r) => SP.picked.has(r.id))
  const head = h('input', { type: 'checkbox', id: 'pick-all', checked: all, 'aria-label': t('spend.pick_all'), onchange: (e) => { for (const r of d.rows) SP.picked[e.target.checked ? 'add' : 'delete'](r.id); drawList(d) } })
  head.indeterminate = !all && d.rows.some((r) => SP.picked.has(r.id))
  const col = (key, text, cls = '') => h('th', { class: cls, 'aria-sort': SP.sort === key ? (SP.desc ? 'descending' : 'ascending') : null }, h('button', { class: 'sorts', type: 'button', id: `sort-${key}`, title: t('spend.sort', { name: text }), onclick: () => { SP.desc = SP.sort === key ? !SP.desc : key !== 'vendor'; SP.sort = key; SP.page = 1; readList() } }, text, h('span', { class: 'arrow' + (SP.sort === key ? ' on' : '') + (SP.sort === key && !SP.desc ? ' up' : '') }, svg('down', 12, 2.2))))
  const page = (n, icon, label) => icoBtn(icon, label, () => { SP.page = n; byId('work').scrollTop = 0; readList() }, { disabled: n < 1 || n > d.pages, id: `page-${icon}` })
  return h('section', { class: 'card' }, h('table', { class: 'table tight spend' }, h('thead', {}, h('tr', {}, h('th', { class: 'c-pick' }, h('label', { class: 'pick-box' }, head)), col('date', t('spend.col_date')), col('vendor', t('spend.col_vendor')), h('th', {}, t('spend.col_purpose')), h('th', {}, t('spend.col_line')), h('th', {}, t('spend.col_evidence')), col('exec', t('spend.col_exec'), 'r'), h('th', {}, t('spend.col_state')), h('th', { class: 'r' }, t('spend.col_check')))),
    h('tbody', {}, d.rows.map((r) => spendRow(r))),
    h('tfoot', {}, h('tr', {}, h('td', { class: 'c-pick' }), h('td', { colspan: 5, class: 'c-count num' }, t('ui.count', { n: d.count }), d.pages > 1 && h('span', { class: 'pager' }, page(d.page - 1, 'left', t('spend.prev')), t('spend.page', { page: d.page, pages: d.pages }), page(d.page + 1, 'right', t('spend.next')))), h('td', { class: 'r num c-exec' }, comma(d.exec)), h('td', { colspan: 2, class: 'c-rest' })))))
}
const pickedOn = () => SP.rows.filter((r) => SP.picked.has(r.id)).length
/** Only what can be seen stays picked, so nothing out of sight is changed. */
const keepPicked = () => { for (const id of SP.picked) if (!SP.rows.some((r) => r.id === id)) SP.picked.delete(id) }
function drawPicked() {
  const head = byId('pick-all')
  const on = pickedOn()
  if (head) { head.checked = on > 0 && on === SP.rows.length; head.indeterminate = on > 0 && on < SP.rows.length }
  byId('spend-list').classList.toggle('picking', on > 0)
  keepFocus('picked', pickedBar())
}
function pickedBar() {
  const ids = [...SP.picked]
  if (!ids.length) return null
  const done = (ok) => { if (ok) { SP.picked.clear(); drawPage() } }
  const move = select('', [['', t('spend.set_state')], ...STATES.map((s) => [s, t(`state.${s}`)])], async (v) => { move.value = ''; if (v) done(await moveExpenses(ids, v, v === 'draft' && SP.rows.some((r) => SP.picked.has(r.id) && r.state === 'submitted'))) }, { id: 'pick-state', 'aria-label': t('spend.set_state') })
  return h('div', { class: 'pickbar', role: 'toolbar', 'aria-label': t('spend.picked', { n: ids.length }) }, h('b', { class: 'num' }, t('spend.picked', { n: ids.length })), move,
    btn([svg('spark', 15), t('spend.suggest')], () => suggestLines(ids), 'small', { id: 'pick-suggest' }), btn([svg('clip', 15), t('spend.attach_shared')], () => attachShared(ids), 'small', { id: 'pick-files' }),
    btn([svg('trash', 15), t('spend.delete')], async () => done(await deleteExpenses(ids)), 'small danger', { id: 'pick-delete' }), gap(), icoBtn('x', t('ui.clear'), () => { SP.picked.clear(); drawList(SP.last) }, { id: 'pick-none' }))
}

// ---------- filters ----------
const spendChips = () => {
  const one = (name, text, clear) => h('button', { class: 'chip', type: 'button', 'aria-label': t('spend.chip_remove', { name: `${name} ${text}` }), onclick: () => { clear(); SP.page = 1; drawFilters(); readList() } }, h('span', { class: 'one' }, name ? `${name}: ${text}` : text), svg('x', 13))
  const without = (key, v) => () => { SP[key] = SP[key].filter((x) => x !== v) }
  return [
    SP.left && one(t('check.left'), t(`check.left_${SP.left}`), () => { SP.left = '' }),
    SP.ids.length > 0 && one('', t('spend.chip_picked', { n: SP.ids.length }), () => { SP.ids = [] }),
    (SP.from || SP.to) && one(t('spend.col_date'), `${SP.from} ~ ${SP.to}`, () => { SP.from = SP.to = '' }),
    SP.states.map((v) => one(t('spend.filter_state'), t(`state.${v}`), without('states', v))), SP.kinds.map((v) => one(t('spend.filter_kind'), orNone('evidence', v), without('kinds', v))),
    SP.line_ids.map((v) => one(t('spend.filter_line'), itemName(SP.lines, v), without('line_ids', v))),
    SP.finding && one(t('spend.filter_finding'), findingName(SP.finding), () => { SP.finding = '' }), SP.fund && one(t('spend.filter_fund'), t(`fund.${SP.fund}`), () => { SP.fund = '' }),
  ].flat().filter(Boolean)
}
const drawFilters = () => { byId('filter')?.setAttribute('aria-expanded', String(SP.open)); keepFocus('spend-filters', ...filterNodes()) }
function filterNodes() {
  const chips = spendChips()
  const change = (key) => (v) => { SP[key] = v; SP.page = 1; drawFilters(); readList() }
  const many = (key, values, name) => h('div', { class: 'toggles', role: 'group', 'aria-label': name }, values.map(([v, text]) => h('button', { type: 'button', class: 'toggle', 'aria-pressed': String(SP[key].includes(v)), id: `f-${key}-${v || 'none'}`, onclick: () => change(key)(SP[key].includes(v) ? SP[key].filter((x) => x !== v) : [...SP[key], v]) }, text)))
  const group = (name, inside, w) => h('div', { class: 'field ' + w }, h('span', { class: 'label' }, name), inside)
  const rules = Object.entries(CHECK_RULES).map(([g, rs]) => h('optgroup', { label: t(`group.${g}`) }, rs.map((r) => h('option', { value: r }, t(`rule.${r}.name`)))))
  const finding = h('select', { class: 'in', id: 'f-finding', onchange: (e) => change('finding')(e.target.value) }, h('option', { value: '' }, t('spend.filter_any')), h('option', { value: 'need' }, t('spend.filter_need')), rules)
  finding.value = SP.finding
  const line = lineSelect(SP.lines, SP.line_ids[0] ?? null, (v) => change('line_ids')(v ? [v] : []), { id: 'f-line' }, t('spend.filter_any'))
  return [SP.open && h('section', { class: 'card filters' }, h('div', { class: 'fields' },
    field(t('spend.filter_from'), dateIn(SP.from, change('from'), { id: 'f-from' })), field(t('spend.filter_to'), dateIn(SP.to, change('to'), { id: 'f-to' })),
    field(t('spend.filter_line'), line), field(t('spend.filter_finding'), finding), field(t('spend.filter_fund'), select(SP.fund, [['', t('spend.filter_any')], ...fundsOf().map((k) => [k, t(`fund.${k}`)])], change('fund'), { id: 'f-fund' })),
    group(t('spend.filter_state'), many('states', STATES.map((s) => [s, t(`state.${s}`)]), t('spend.filter_state')), 'few'), group(t('spend.filter_kind'), many('kinds', ['', ...KINDS].map((k) => [k, orNone('evidence', k)]), t('spend.filter_kind')), 'rest'))),
  chips.length > 0 && h('div', { class: 'chips' }, chips, link(t('spend.filter_clear'), () => { clearFilter(); byId('q').value = ''; drawFilters(); readList() }, { class: 'link hint', id: 'filter-clear' }))]
}

// ---------- the page ----------
let listTurn = 0
/** Reads the list again without touching the search field, so that typing is not disturbed. */
async function readList() {
  const mine = ++listTurn
  try {
    const d = await call('expenses', { ...spendQuery(), ...here() })
    if (mine === listTurn && U.page === 'spend' && byId('spend-list')) drawList(d)
  } catch (e) { if (mine === listTurn) sayError(e) }
}
const listNode = (d) => (d.rows.length ? spendTable(d) : empty(t('spend.no_match'), null, btn(t('spend.filter_clear'), () => { clearFilter(); byId('q').value = ''; drawFilters(); readList() })))
function drawList(d) {
  SP.last = d
  SP.rows = d.rows
  keepPicked()
  keepFocus('spend-list', listNode(d))
  drawPicked()
}
let searchTimer
PAGES.spend = {
  async draw() {
    if (SP.project !== S.project.id) { clearFilter(); SP.picked.clear(); SP.project = S.project.id }
    if (U.arg) { clearFilter(); Object.assign(SP, structuredClone(U.arg)); SP.picked.clear(); U.arg = null }
    const [d, b] = await Promise.all([call('expenses', { ...spendQuery(), ...here() }), call('budget', here())])
    listTurn++
    SP.lines = b.lines
    SP.last = d
    SP.rows = d.rows
    keepPicked()
    const writes = btn([svg('spark', 16), t('spend.write')], () => openWrite(), '', { id: 'write' })
    const adds = (cls = 'accent') => btn([svg('plus', 16), t('spend.add')], () => openExpense(null), cls, { id: 'add' })
    if (!S.project.expenses && !spendFiltered()) return [pageHead(t('spend.title')), empty(t('spend.empty'), t('spend.empty_body'), adds(), writes, btn([svg('bulk', 16), t('spend.excel')], () => go('bulk')))]
    const search = h('label', { class: 'search' }, svg('search', 18), h('input', { class: 'in', id: 'q', type: 'search', value: SP.q, placeholder: t('spend.search'), 'aria-label': t('spend.search'), oninput: (e) => { SP.q = e.target.value; SP.page = 1; clearTimeout(searchTimer); searchTimer = setTimeout(readList, 200) } }))
    const filter = btn([svg('filter', 16), t('spend.filter')], () => { SP.open = !SP.open; drawFilters() }, '', { id: 'filter', 'aria-expanded': String(SP.open) })
    return [pageHead(t('spend.title'), gap(), writes, adds()), h('div', { class: 'head finder' }, search, filter), h('div', { id: 'spend-filters' }, filterNodes()), h('div', { id: 'spend-list', class: SP.picked.size ? 'picking' : null }, listNode(d)), h('div', { id: 'picked' }, pickedBar())]
  },
}
/** The expenses behind a number, in a side window. `filter`: as in `U.arg`. */
async function openDrill(title, filter) {
  const at = here()
  let d, page = 1
  const read = async () => { d = await call('expenses', { ...structuredClone(NO_FILTER), sort: 'date', desc: true, ...filter, page, ...at }) }
  try { await read() } catch (e) { return sayError(e) }
  const turn = async (n) => { page = n; try { await read(); p.redraw() } catch (e) { sayError(e) } }
  const p = openPanel({ draw: () => ({
    title,
    marks: [pill(t('ui.count', { n: d.count }))],
    body: d.rows.length ? h('div', { class: 'card drill' }, d.rows.map((r) => h('button', { class: 'drill-row', type: 'button', 'data-f': `row.${r.id}`, onclick: () => openExpense(r.id) },
      h('span', { class: 'num hint' }, day(r.date)), h('span', { class: 'drill-name' }, h('b', { class: 'one' }, r.vendor || t('spend.untitled')), h('span', { class: 'hint one' }, [r.purpose, itemsText(r.items)].filter(Boolean).join(' · '))), h('span', { class: 'pills' }, checkPill(r), statePill(r.state, r.cancelled)), h('b', { class: 'num drill-exec' }, comma(r.exec)))),
    h('div', { class: 'drill-row total' }, h('span', { class: 'gap' }, t('panel.sum')), h('b', { class: 'num' }, comma(d.exec)))) : h('p', { class: 'hint' }, t('spend.no_match')),
    foot: [d.pages > 1 && [icoBtn('left', t('spend.prev'), () => turn(page - 1), { disabled: page < 2 }), h('span', { class: 'num hint' }, t('spend.page', { page, pages: d.pages })), icoBtn('right', t('spend.next'), () => turn(page + 1), { disabled: page >= d.pages })], gap(), btn([svg('spend', 16), t('spend.title')], async () => { await closePanels(); go('spend', filter) }, '', { id: 'drill-open' })],
  }) })
  p.onload = () => turn(page)
}

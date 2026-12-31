// The budget table: amounts are written in the cells and saved together.
const VIEWS = ['base', 'changes', 'wait', 'budget']
// `draft`: cells not saved yet, by "item-fund". `was` is what the person saw before writing, so the server can tell who changed what.
const B = { side: 'out', view: 'base', all: false, base: new Map(), draft: new Map(), scope: '', naming: null }
const cellKey = (account, fund) => `${account}-${fund}`
const baseOf = (key) => B.base.get(key) ?? 0
const bad = (v) => Number.isNaN(v) || v < 0
/** What a cell counts as now: a wrong amount counts as what was there. */
const amountOf = (key) => { const d = B.draft.get(key); return d ? (bad(d.value) ? d.was : d.value) : baseOf(key) }
const clashes = () => [...B.draft].filter(([key, d]) => d.was !== baseOf(key))

screen('budget', {
  choice: () => [[B, ['side', 'view']]],
  load: (s) => call('budget', { project: s.project, year: s.year, side: B.side, view: B.view }).then(async (d) => {
    // Cells written on the other side stay in the draft, so what is there now is read too.
    const other = [...B.draft.keys()].some((k) => accountOf(Number(k.split('-')[0]))?.side !== B.side) && B.view === 'base'
      ? await call('budget', { project: s.project, year: s.year, side: B.side === 'out' ? 'in' : 'out', view: 'base' }) : null
    return { ...d, cells: [...d.cells, ...(other?.cells ?? [])] }
  }),
  draw: drawBudget,
  after: () => {
    const body = byId('main').querySelector('tbody')
    if (body) { foldRows(body); drawFold(); addUp() }
    const name = byId('account-name')
    if (name && !B.naming.seen) { B.naming.seen = true; name.focus(); name.select(); name.scrollIntoView({ block: 'nearest' }) }
  },
})
function drawBudget(d) {
  const scope = `${S.project}/${S.year}`
  if (B.scope !== scope) { B.scope = scope; B.draft.clear(); B.all = false; B.naming = null }
  if (B.view === 'base') {
    B.base = new Map(d.cells.map((c) => [cellKey(c.account, c.fund), c.amount]))
    for (const [key, x] of B.draft) {
      const [a, f] = key.split('-').map(Number)
      if (x.value === baseOf(key) || !accountOf(a)?.leaf || !fundOf(f)) B.draft.delete(key)
    }
  }
  guardDraft()
  const rows = S.accounts.filter((a) => a.side === B.side)
  const edit = d.edit
  if (!rows.length && !B.naming) return [budgetTools(edit, true), emptyBook(t('budget.empty'), t('budget.empty_body'),
    btn(t('budget.starter'), () => commit('accounts.starter', {}, { said: t('said.saved') }), 'act', { id: 'accounts-starter' }), btn(t('budget.make'), () => nameNew(null), '', { id: 'account-make' }))]
  return [budgetTools(edit), clashBox(), budgetTable(d, rows, edit), balance(d, edit)]
}

// ---------- the tools ----------
function budgetTools(edit, empty = false) {
  const view = h('button', { class: 'pick view', id: 'view', type: 'button', 'aria-haspopup': 'listbox', 'aria-label': `${t('budget.view')}: ${t(`budget.view_${B.view}`)}`, onclick: () => openPop(view, VIEWS.map((v) => ({ label: t(`budget.view_${v}`), value: v, on: v === B.view })), (v) => { B.view = v; readAgain() }) }, one(t(`budget.view_${B.view}`)), svg('down', 13))
  return h('div', { class: 'tools tall' },
    seg(t('tab.budget'), [['out', t('budget.out'), 'side-out'], ['in', t('budget.in'), 'side-in']], B.side, (v) => { B.side = v; B.naming = null; readAgain() }), view,
    !edit && h('span', { class: 'hint' }, t(S.project ? 'budget.view_only' : 'budget.read_only')),
    h('span', { class: 'hint neg', id: 'budget-bad', role: 'status' }), h('span', { class: 'gap' }), !empty && foldButton(),
    btn([svg('plus', 13), t('budget.add_account')], () => nameNew(null), 'small quiet', { id: 'account-add' }),
    !empty && [btn(t('do.cancel'), () => { B.draft.clear(); redraw() }, 'small quiet', { id: 'budget-cancel' }), btn('', saveBudget, 'small act', { id: 'budget-save' })])
}
function clashBox() {
  const list = B.view === 'base' ? clashes() : []
  if (!list.length) return null
  const drop = (keys) => { keys.forEach((k) => B.draft.delete(k)); redraw() }
  return h('div', { class: 'clashes', id: 'clashes', role: 'alert' },
    h('div', { class: 'clash-top' }, svg('warn', 15), h('b', {}, t('budget.clash_n', { n: list.length })), h('span', { class: 'gap' }),
      btn(t('budget.take_now'), () => drop(list.map(([k]) => k)), 'small', { id: 'clash-now' }), btn(t('budget.take_mine'), () => { for (const [k, d] of list) d.was = baseOf(k); saveBudget() }, 'small act', { id: 'clash-mine' })),
    list.map(([key, d]) => {
      const [a, f] = key.split('-').map(Number)
      return h('div', { class: 'clash-line' }, one(`${accountOf(a).name} · ${fundOf(f).name}`), h('span', { class: 'hint' }, t('stop.now')), h('span', { class: 'num' }, money(baseOf(key))), h('span', { class: 'hint' }, t('stop.mine')), h('b', { class: 'num' }, bad(d.value) ? d.text : money(d.value)), list.length > 1 && link(t('budget.take_now'), () => drop([key])))
    }))
}

// ---------- the table ----------
function budgetTable(d, rows, edit) {
  const now = B.view === 'base' ? null : new Map(d.cells.map((c) => [cellKey(c.account, c.fund), c.amount]))
  B.amount = now ? (key) => now.get(key) ?? 0 : amountOf
  const mine = new Set(rows.map((a) => a.id))
  const keys = [...new Set([...(now ?? B.base).keys(), ...(now ? [] : B.draft.keys())])].filter((k) => mine.has(Number(k.split('-')[0])))
  const used = S.funds.filter((f) => keys.some((k) => Number(k.split('-')[1]) === f.id && (B.amount(k) || B.draft.has(k))))
  const few = used.length > 0 && used.length < S.funds.length
  const funds = few && !B.all ? used : S.funds
  B.rows = rows
  B.funds = funds
  const more = few ? link(B.all ? t('budget.fewer_funds') : t('budget.more_funds', { n: S.funds.length - used.length }), () => { B.all = !B.all; redraw() }, { id: 'more-funds' }) : link(t('budget.add_fund'), () => openManage(), { id: 'budget-fund-add' })
  const list = [...rows]
  if (B.naming && !B.naming.id) {
    const { parent } = B.naming, at = parent ? list.findLastIndex((a) => underOf(a.id, parent)) : list.length - 1
    list.splice(at + 1, 0, { id: 0, parent, depth: (accountOf(parent)?.depth ?? 0) + 1, leaf: true, name: '' })
  }
  const line = (a) => {
    const naming = B.naming && B.naming.id === a.id
    return h('tr', { class: `${a.leaf ? 'leaf' : 'up'} d${a.depth}`, 'data-id': `account-${a.id}`, 'data-account': a.id || null, 'data-depth': a.depth },
      treeName(a, `b${a.id}`, false, naming ? nameField(a) : one(a.name), a.id > 0 && !naming && rowMenu(a)),
      h('td', { class: 'num lift', 'data-sum': a.id }), funds.map((f) => a.leaf && a.id && edit ? editCell(a, f) : h('td', { class: 'num', 'data-sum': `${a.id}-${f.id}` })), h('td', {}))
  }
  const n = longest([d.sum_out, d.sum_in, ...keys.map(B.amount)]), k = funds.length
  return h('div', { class: 'sheet', onkeydown: walkCells, onpaste: pasteCells }, h('table', { class: 'grid', style: `--n:${n};--k:${k}` },
    h('colgroup', {}, col(share(26, 210, n, k, 324)), col(share(16, n * 7.8 + 26, n, k, 324)), funds.map(() => col()), col('104px')),
    h('thead', {}, h('tr', {}, h('th', {}, one(t('field.account'))), h('th', { class: 'lift' }, one(t('money.total'))), funds.map((f) => h('th', {}, one(f.name))), h('th', { class: 'last' }, more))),
    h('tbody', {}, list.map(line)),
    h('tfoot', {}, h('tr', {}, h('td', { class: 'name' }, t('money.total')), h('td', { class: 'num lift', 'data-sum': 'all' }), funds.map((f) => h('td', { class: 'num', 'data-sum': `all-${f.id}` })), h('td', {})))))
}
function editCell(a, f) {
  const key = cellKey(a.id, f.id), d = B.draft.get(key)
  const input = h('input', { class: 'cellin', id: `cell-${key}`, 'data-cell': key, inputmode: 'decimal', autocomplete: 'off', placeholder: '–', value: d ? d.text : plainMoney(baseOf(key)), 'aria-label': t('budget.cell_label', { account: a.name, fund: f.name }),
    oninput: (e) => { if (!e.isComposing) commas(input, e.inputType); write(input, input.value); addUp() },
    // The first press picks the whole amount, the next one puts the caret.
    onmousedown: (e) => { if (e.button === 0 && document.activeElement !== input) { e.preventDefault(); input.focus() } },
    onfocus: () => input.select(),
    onblur: () => { const v = readMoney(input.value); if (!bad(v)) { input.value = plainMoney(v); const now = B.draft.get(key); if (now) now.text = input.value } } })
  const td = h('td', { class: 'edit' }, input)
  mark(td, key)
  return td
}
function mark(td, key) {
  const d = B.draft.get(key), wrong = !!d && bad(d.value)
  td.classList.toggle('dirty', !!d)
  td.classList.toggle('bad', wrong)
  td.classList.toggle('clash', !!d && d.was !== baseOf(key))
  td.title = wrong ? t('budget.bad_number') : d && d.was !== baseOf(key) ? t('budget.clash', { now: money(baseOf(key)) }) : ''
  td.firstChild.setAttribute('aria-invalid', String(wrong))
}
/** Puts a text in a cell of the draft. A cell written back to what it was is not a change. */
function write(input, text) {
  const key = input.dataset.cell, value = readMoney(text), was = B.draft.get(key)?.was ?? baseOf(key)
  if (value === was && was === baseOf(key)) { B.draft.delete(key); TYPED.saved(input) }
  else B.draft.set(key, { text, value, was })
  mark(input.parentNode, key)
}
/** Commas while plain digits are written. The caret keeps the same digits on its right. */
function commas(input, how = '') {
  const group = comma(1111111).replace(/\d/g, '')[0] ?? ','
  if (!/\d/.test(input.value) || [...input.value].some((c) => c !== group && !/\d/.test(c))) return
  const digitsOf = (s) => s.replace(/\D/g, '')
  const right = digitsOf(input.value.slice(input.selectionEnd)).length, next = comma(Number(digitsOf(input.value).slice(0, 15)))
  if (next === input.value) return
  let at = next.length
  for (let n = 0; at > 0 && n < right; at--) if (/\d/.test(next[at - 1])) n++
  if (how.startsWith('deleteContentBackward') && next[at - 1] === group) at--
  input.value = next
  input.setSelectionRange(at, at)
}
/** Every sum on the screen, from what is written now. */
function addUp() {
  const sums = new Map(), add = (key, v) => sums.set(key, (sums.get(key) ?? 0) + v)
  for (const a of B.rows ?? []) {
    if (!a.leaf) continue
    for (const f of S.funds) {
      const v = B.amount(cellKey(a.id, f.id))
      if (!v) continue
      add('all', v); add(`all-${f.id}`, v)
      for (let up = a; up; up = accountOf(up.parent)) { add(String(up.id), v); add(cellKey(up.id, f.id), v) }
    }
  }
  for (const td of byId('main').querySelectorAll('[data-sum]')) td.replaceChildren(cash(sums.get(td.dataset.sum) ?? 0, { sign: B.view === 'changes' || B.view === 'wait' }))
  drawBalance()
  guardDraft()
  const n = B.draft.size, wrong = [...B.draft.values()].some((d) => bad(d.value))
  const save = byId('budget-save')
  save.textContent = n ? t('budget.save_n', { n }) : t('do.save')
  save.disabled = !n || wrong || B.saving
  byId('budget-cancel').disabled = !n || B.saving
  put('budget-bad', wrong && t('budget.bad_number'))
}

// ---------- the line below: what comes in against what goes out ----------
function balance(d, edit) {
  B.sums = { in: d.sum_in, out: d.sum_out }
  return h('div', { class: 'balance' }, h('span', { class: 'sums', id: 'balance' }), h('span', { class: 'gap' }),
    d.touched && edit && [h('span', { class: 'hint advice' }, one(t('budget.touched'))), btn(t('budget.to_change'), () => openAdd({ kind: 'change', way: 'write' }), 'small', { id: 'to-change' })])
}
function drawBalance() {
  const sum = { ...B.sums }
  if (B.view === 'base') for (const key of B.draft.keys()) sum[accountOf(Number(key.split('-')[0])).side] += amountOf(key) - baseOf(key)
  const gap = sum.in - sum.out
  put('balance', [['sum_in', sum.in], ['sum_out', sum.out], ['gap', gap]].map(([k, v]) => h('span', {}, t(`budget.${k}`), ' ', h('b', { class: v < 0 ? 'neg' : null }, money(v)))))
}

// ---------- moving over the cells ----------
const cellsOf = (root) => [...root.querySelectorAll('tbody tr:not([hidden])')].map((tr) => [...tr.querySelectorAll('.cellin')]).filter((r) => r.length)
function walkCells(e) {
  const el = e.target
  if (!el.matches('.cellin') || e.isComposing || e.metaKey || e.ctrlKey || e.altKey) return
  const grid = cellsOf(e.currentTarget), y = grid.findIndex((r) => r.includes(el)), x = grid[y].indexOf(el)
  const whole = el.selectionStart === 0 && el.selectionEnd === el.value.length
  let to = null
  if (e.key === 'ArrowUp' || (e.key === 'Enter' && e.shiftKey)) to = grid[y - 1]?.[x]
  else if (e.key === 'ArrowDown' || e.key === 'Enter') to = grid[y + 1]?.[x]
  else if (e.key === 'ArrowLeft' && !e.shiftKey && (whole || el.selectionEnd === 0)) to = grid[y][x - 1]
  else if (e.key === 'ArrowRight' && !e.shiftKey && (whole || el.selectionStart === el.value.length)) to = grid[y][x + 1]
  else if (e.key === 'Tab') to = grid.flat()[grid.flat().indexOf(el) + (e.shiftKey ? -1 : 1)]
  else if (e.key === 'Escape') { if (B.draft.delete(el.dataset.cell)) { e.preventDefault(); el.value = plainMoney(baseOf(el.dataset.cell)); mark(el.parentNode, el.dataset.cell); addUp(); el.select(); TYPED.saved(el) } return }
  else return
  if (!to) return e.key === 'Enter' || e.key.startsWith('ArrowU') || e.key.startsWith('ArrowD') ? e.preventDefault() : undefined
  e.preventDefault()
  to.focus()
}
/** Several cells copied from a spreadsheet go in from this cell on, over the rows and the funds that are shown. */
function pasteCells(e) {
  const el = e.target, text = (e.clipboardData?.getData('text/plain') ?? '').replace(/\r\n?/g, '\n').replace(/\n+$/, '')
  if (!el.matches('.cellin') || !/[\t\n]/.test(text)) return
  e.preventDefault()
  const grid = cellsOf(e.currentTarget), y = grid.findIndex((r) => r.includes(el)), x = grid[y].indexOf(el)
  text.split('\n').forEach((line, dy) => line.split('\t').forEach((cell, dx) => {
    const to = grid[y + dy]?.[x + dx], v = readMoney(cell.replace(/^"(.*)"$/, '$1'))
    if (!to) return
    to.value = bad(v) ? cell.trim() : plainMoney(v)
    write(to, to.value)
  }))
  addUp()
  el.select()
}

// ---------- saving ----------
const guardDraft = () => { if (B.draft.size) U.guard = askLeave; else if (U.guard === askLeave) U.guard = null }
/** The cells that were sent are saved. One that was written on meanwhile stays, and now replaces the saved amount. */
function settleDraft(cells) {
  for (const { account, fund, amount } of cells) {
    const key = cellKey(account, fund), d = B.draft.get(key)
    if (!d || d.value === amount) B.draft.delete(key)
    else d.was = amount
  }
}
async function saveBudget() {
  if (B.saving || !B.draft.size || [...B.draft.values()].some((d) => bad(d.value))) return false
  const cells = [...B.draft].map(([key, d]) => { const [account, fund] = key.split('-').map(Number); return { account, fund, amount: d.value, was: d.was } })
  B.saving = true
  if (byId('budget-save')) addUp()
  const r = await commit('budget.save', { project: S.project, year: S.year, cells }, { said: () => { settleDraft(cells); B.saving = false; return t('budget.saved', { n: cells.length }) } })
  B.saving = false
  if (r?.stop === 'clash') {
    // The cells that were not written take the new amounts, and the ones that were show both.
    await readAgain()
    for (const c of r.cells) B.base.set(cellKey(c.account, c.fund), c.now)
  }
  if (U.tab === 'budget' && byId('budget-save')) { if (r?.stop) redrawClash(); else addUp() }
  return !!r && !r.stop
}
/** `was` may differ from what the last read gave, so the cells and the box are marked again without reading. */
function redrawClash() {
  DRAWN.data = { ...DRAWN.data, cells: [...B.base].map(([key, amount]) => { const [account, fund] = key.split('-').map(Number); return { account, fund, amount } }) }
  redraw()
}
/** True lets the person go. Saving, dropping and staying are all one press. */
function askLeave() {
  return new Promise((done) => {
    let go = false
    const wrong = [...B.draft.values()].some((d) => bad(d.value))
    const w = openDialog({ title: () => t('budget.leave_title'), width: 460, closed: () => done(go), draw: () => ({
      body: h('p', {}, wrong ? t('budget.bad_number') : t('budget.leave_body')),
      foot: [btn(t('budget.leave_drop'), () => { go = true; B.draft.clear(); guardDraft(); w.close() }, 'quiet', { id: 'leave-drop' }), h('span', { class: 'gap' }), btn(t('do.cancel'), () => w.close(), '', { id: 'leave-stay' }),
        btn(t('budget.save_n', { n: B.draft.size }), async () => { go = await saveBudget(); w.close() }, 'act', { id: 'leave-save', disabled: wrong, 'data-focus': !wrong })],
    }) })
  })
}

// ---------- the items ----------
const hasDraft = (id) => [...B.draft.keys()].some((k) => k.startsWith(`${id}-`))
function rowMenu(a) {
  const same = S.accounts.filter((x) => x.side === a.side && x.parent === a.parent), at = same.findIndex((x) => x.id === a.id)
  const place = (dir) => commit('place', { kind: 'account', id: a.id, dir })
  const DO = {
    add: () => nameNew(a.id), name: () => { B.naming = { id: a.id, parent: a.parent }; redraw() }, up: () => place(-1), down: () => place(1),
    drop: async () => { if (!hasDraft(a.id) || await askLeave()) commit('delete', { kind: 'account', ids: [a.id] }, { said: t('said.deleted_name', { name: a.name }) }) },
  }
  const b = icoBtn('dots', t('budget.menu', { name: a.name }), () => openPop(b, [
    a.depth < 4 && { label: t('budget.add_under'), value: 'add' }, { label: t('budget.rename'), value: 'name' },
    { label: t('do.up'), value: 'up', disabled: at === 0 }, { label: t('do.down'), value: 'down', disabled: at === same.length - 1 },
    { label: t('budget.delete'), value: 'drop', danger: true }].filter(Boolean), (v) => DO[v]()), { class: 'icon row-menu', 'aria-haspopup': 'listbox', 'data-menu': a.id })
  return b
}
async function nameNew(parent) {
  // The amounts written on this item have to be somewhere before it gets items under it.
  if (parent && hasDraft(parent) && !await askLeave()) return
  if (parent) setShut([`b${parent}`], false)
  B.naming = { id: 0, parent }
  redraw()
}
function nameField(a) {
  let busy = false
  const end = () => { if (B.naming) { B.naming = null; redraw() } }
  const save = async (left = false) => {
    const name = input.value.trim()
    if (busy) return
    if (!name || name === a.name) return end()
    busy = true
    const args = a.id ? { id: a.id, rev: a.rev, side: a.side, parent: a.parent, name } : { side: B.side, parent: a.parent, name }
    await commit('account.save', args, { said: () => { B.naming = null; return t('said.saved') }, versus: (now) => [[t('budget.account_name'), now.name, name]], onNow: () => { B.naming = null } })
    busy = false
    if (B.naming && !left) byId('account-name')?.focus()
  }
  const input = h('input', { class: 'in name-in', id: 'account-name', value: B.naming.text ?? a.name, maxlength: 60, placeholder: t('budget.account_new'), 'aria-label': t('budget.account_name'), autocomplete: 'off',
    oninput: () => { B.naming.text = input.value },
    onkeydown: (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter') { e.preventDefault(); save() }
      if (e.key === 'Escape') { e.preventDefault(); end() }
    },
    onblur: () => setTimeout(() => { if (input.isConnected && document.hasFocus() && document.activeElement !== input && !windows.length) save(true) }, 120) })
  return input
}

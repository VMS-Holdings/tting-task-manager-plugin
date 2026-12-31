// The data tab: eight tables, finding and filtering, and the form beside them.
const KINDS = ['members', 'share_entries', 'bank_txs', 'vouchers', 'approvals', 'card_payments', 'projects', 'services']
/** These belong to no month, so a closed month does not lock them. */
const MONTHLESS = ['members', 'projects']
const kindLocked = (table) => closed() && !MONTHLESS.includes(table)

// ---------- what a table is made of ----------
const LABELS = { 'members.payer': 'payer_form', 'approvals.kind': 'approval_kind', 'share_entries.kind': 'entry_kind', 'card_payments.cancelled': 'cancelled_amount' }
const fieldLabel = (table, name) => t(`field.${LABELS[`${table}.${name}`] ?? name}`)
/** The fields of the form. `half`: two of them stand side by side. `need`: may not be empty. */
const FORMS = {
  members: [
    { name: 'no', need: true, half: true }, { name: 'name', need: true, half: true },
    { name: 'kind', options: ['person', 'resident', 'group'], half: true }, { name: 'role', half: true },
    { name: 'status', options: ['normal', 'pending', 'check'], half: true }, { name: 'joined', type: 'date', half: true },
    { name: 'payer', half: true }, { name: 'payer_relation', half: true },
    { name: 'opening', type: 'money' },
  ],
  share_entries: [
    { name: 'member', type: 'member', need: true },
    { name: 'kind', options: ['pay', 'refund', 'carry'], half: true }, { name: 'amount', type: 'money', need: true, half: true },
    { name: 'date', type: 'date', half: true }, { name: 'month', type: 'month', half: true, hint: 'edit.no_date_hint' },
  ],
  bank_txs: [
    { name: 'date', type: 'date', need: true, half: true }, { name: 'time', type: 'time', half: true },
    { name: 'payer' }, { name: 'memo' },
    { name: 'dir', options: ['in', 'out'], half: true }, { name: 'mark', options: ['', 'card', 'internal'], half: true },
    { name: 'amount', type: 'money', need: true, half: true }, { name: 'balance', type: 'money', half: true },
  ],
  vouchers: [
    { name: 'date', type: 'date', need: true, half: true }, { name: 'dir', options: ['in', 'out', 'none'], half: true },
    { name: 'summary' },
    { name: 'debit', half: true }, { name: 'credit', half: true },
    { name: 'amount', type: 'money', need: true, half: true }, { name: 'approval_no', half: true },
  ],
  approvals: [
    { name: 'no', need: true, half: true }, { name: 'kind', options: ['spend', 'contract', 'general'], half: true },
    { name: 'title' }, { name: 'note' },
    { name: 'amount', type: 'money', half: true }, { name: 'status', options: ['waiting', 'review', 'approved'], half: true },
    { name: 'decided', type: 'date', half: true }, { name: 'paid', type: 'date', half: true },
  ],
  card_payments: [
    { name: 'code', need: true, half: true }, { name: 'date', type: 'date', need: true, half: true },
    { name: 'store' },
    { name: 'amount', type: 'money', need: true, half: true }, { name: 'cancelled', type: 'money', half: true },
  ],
  allocations: [
    { name: 'code', need: true, half: true }, { name: 'project', type: 'project', need: true, half: true },
    { name: 'amount', type: 'money', need: true, half: true }, { name: 'approval_no', half: true },
    { name: 'allowed', options: ['unknown', 'yes', 'no'] }, { name: 'used_for', type: 'long' },
  ],
  projects: [
    { name: 'name', need: true, half: true }, { name: 'item', half: true },
    { name: 'plan', type: 'money', hint: 'edit.plan_hint' },
    { name: 'needs_sign', type: 'yes', start: true }, { name: 'sign_rule', type: 'long' },
  ],
  services: [
    { name: 'user_no', need: true, half: true }, { name: 'date', type: 'date', need: true, half: true },
    { name: 'minutes', type: 'whole', half: true }, { name: 'project', type: 'project', need: true, half: true },
    { name: 'signed', type: 'yes', half: true }, { name: 'cancelled', type: 'yes', half: true },
    { name: 'journal_at' }, { name: 'journal', type: 'long' },
  ],
}
/** A saved value of a row as a person reads it, also in the history of corrections, where everything is text. */
function shownValue(table, name, value) {
  const f = FORMS[table]?.find((x) => x.name === name)
  if (f?.type === 'yes') return t([true, 1, '1', 'true'].includes(value) ? 'fixed.yes' : 'fixed.no')
  if (f?.type === 'whole' && /^\d+$/.test(value)) return t('unit.minutes', { n: Number(value) })
  if (f?.type === 'money' && /^-?\d+$/.test(value)) return money(Number(value))
  if (f?.type === 'month' && value) return monthName(value)
  if (name === 'mark' && !value) return t('value.mark_none')
  return columnValue(name, value)
}
/** `1,200원`, `-30,000` and `△30,000` to a number, null when empty, NaN when it cannot be read. */
function readNumber(text) {
  const s = String(text).trim().replace(/[\s,₩]|\p{L}+$/gu, '').replace(/^[−△▲]/, '-')
  if (!String(text).trim()) return null
  return /^-?\d+$/.test(s) ? Number(s) : NaN
}
const moneyInput = (value, onchange, extra = {}) => h('input', {
  class: 'num end', inputmode: 'numeric', autocomplete: 'off', value,
  oninput: (e) => onchange(e.target.value),
  onblur: (e) => { const n = readNumber(e.target.value); if (Number.isFinite(n) && comma(n) !== e.target.value) { e.target.value = comma(n); onchange(e.target.value) } },
  ...extra,
})

// ---------- the tables ----------
const pairOf = (r, wants) => h('div', { class: 'pairs' },
  r.links.map((l) => h('span', { class: 'paired' }, svg('link', 14), h('span', { class: 'cut' }, l.other.label),
    l.other.date && l.other.date.slice(0, 7) !== S.month && h('span', { class: 'pill' }, t('data.other_month', { month: monthName(l.other.date.slice(0, 7)) })))),
  r.issue ? stateTag('look', t('data.marked')) : !r.links.length && wants && stateTag('off', t('data.unlinked')))
const issueOr = (r, rest) => (r.issue ? stateTag('look', t('data.marked')) : rest)
const two = (main, under) => [h('div', {}, main), under && h('div', { class: 'hint' }, under)]
const STATUS = { normal: 'fit', approved: 'fit', pending: 'off', waiting: 'off', review: 'off', check: 'look' }
const statusOf = (r) => stateTag(STATUS[r.status], t(`value.${r.status}`))
const leftOf = (p) => (p.left == null ? '' : p.left < 0 ? h('span', { class: 'amber strong' }, t('data.over', { amount: money(-p.left) })) : comma(p.left))
function meterOf(p) {
  if (!p.plan) return ''
  const part = (p.spent / p.plan) * 100
  return h('div', { class: 'meter' + (part > 100 ? ' over' : ''), 'aria-hidden': 'true' }, h('i', { style: `width:${Math.max(0, Math.min(part, 120))}%` }))
}
/** `[field, cell, end]`. `NARROW_ORDER` is what comes first in a narrow window. */
const COLUMNS = {
  members: [['no', (r) => r.no], ['name', (r) => r.name], ['kind', (r) => two(t(`value.${r.kind}`), r.role)], ['joined', (r) => r.joined && fullDay(r.joined)],
    ['payer', (r) => r.payer && two(r.payer, r.payer_relation)], ['opening', (r) => r.opening != null && comma(r.opening), true], ['status', statusOf]],
  share_entries: [['date', (r) => (r.date ? shortDay(r.date) : monthName(r.month))], ['member', (r) => two(r.member_name, r.member_no)], ['kind', (r) => t(`value.${r.kind}`)],
    ['amount', (r) => comma(r.amount), true], ['pair', (r) => pairOf(r, r.kind === 'pay')]],
  bank_txs: [['date', (r) => [shortDay(r.date), ' ', r.time && h('span', { class: 'hint' }, r.time)]], ['payer', (r) => r.payer], ['memo', (r) => [r.memo, ' ', r.mark && h('span', { class: 'pill' }, t(`value.${r.mark}`))]],
    ['amount', (r) => comma(r.dir === 'out' ? -r.amount : r.amount), true], ['balance', (r) => r.balance != null && comma(r.balance), true], ['pair', (r) => pairOf(r, !r.mark)]],
  vouchers: [['date', (r) => shortDay(r.date)], ['summary', (r) => r.summary], ['debit', (r) => r.debit], ['credit', (r) => r.credit], ['amount', (r) => comma(r.amount), true],
    ['approval_no', (r) => r.approval_no], ['pair', (r) => pairOf(r, r.dir !== 'none')]],
  approvals: [['no', (r) => r.no], ['title', (r) => two(r.title, r.note)], ['kind', (r) => t(`value.${r.kind}`)], ['amount', (r) => (r.amount == null ? t('unit.none') : comma(r.amount)), true], ['status', statusOf],
    ['decided', (r) => r.decided && shortDay(r.decided)], ['paid', (r) => r.paid && shortDay(r.paid)]],
  card_payments: [['code'], ['used_for'], ['approval_no'], ['allowed'], ['amount', null, true], ['diff']],
  projects: [['name', (r) => two(r.name, r.item)], ['plan', (r) => (r.plan == null ? h('span', { class: 'hint' }, t('unit.empty')) : comma(r.plan)), true], ['spent', (r) => comma(r.spent), true], ['left', leftOf, true], ['', meterOf],
    ['sign_rule', (r) => (r.needs_sign ? r.sign_rule : h('span', { class: 'hint' }, `${t('field.needs_sign')}: ${t('fixed.no')}`))]],
  services: [['user_no', (r) => r.user_no], ['date', (r) => shortDay(r.date)], ['minutes', (r) => r.minutes != null && t('unit.minutes', { n: r.minutes }), true], ['project', (r) => r.project_name],
    ['journal_at', (r) => r.journal_at], ['signed', (r) => issueOr(r, r.cancelled ? stateTag('off', t('value.cancelled')) : r.signed ? stateTag('fit', t('value.signed')) : stateTag('off', t('value.unsigned')))]],
}
const NARROW_ORDER = {
  members: ['name', 'status', 'opening', 'no'], share_entries: ['member', 'amount', 'pair'], bank_txs: ['payer', 'amount', 'pair', 'date'], vouchers: ['summary', 'amount', 'pair', 'date'],
  approvals: ['no', 'amount', 'status'], card_payments: ['code', 'amount', 'diff'], projects: ['name', 'left', '', 'spent'], services: ['user_no', 'signed', 'date'],
}
const NARROW = matchMedia('(max-width: 720px)')
NARROW.addEventListener('change', () => { if (S && D && U.tab === 'data') drawAround(drawRows) })
function columnsOf(kind) {
  const all = COLUMNS[kind]
  if (!NARROW.matches) return all
  const at = (c) => { const i = NARROW_ORDER[kind].indexOf(c[0]); return i < 0 ? 99 : i }
  return [...all].sort((a, b) => at(a) - at(b))
}

// ---------- reading ----------
/** What is looked for in the open table. `scope` says which table, organization and month it was. */
const SEARCH = { scope: '', find: '', filter: 'all', offset: 0, turn: 0 }
/** What the form shows. `was` and `now` are texts as they stand in the fields. */
let EDIT = null
/** Where a new share-out goes: the code of its payment. Null: what is new is a payment. */
let shareOf = null
/** The row that had the form, to give the focus back to it. */
let lastOpen = null

/** Payments and their share-outs are in one table, so the place says which one: 'data/card_payments/3' and '…/allocations-3'. */
const rowPlace = (table, id) => (table === 'allocations' ? `data/card_payments/allocations-${id}` : `data/${table}/${id}`)
const rowAt = (r) => (r.table === 'allocations' ? `allocations-${r.id}` : String(r.id))
const tableOfAt = (at) => (U.kind !== 'card_payments' ? U.kind : at === 'new' ? (shareOf == null ? 'card_payments' : 'allocations') : at.startsWith('allocations-') ? 'allocations' : 'card_payments')
const rowsIn = (d) => (U.kind === 'card_payments' ? d.rows.flatMap((g) => [...g.payments, ...g.shares]) : d.rows)
const findRow = (d, at) => rowsIn(d).find((r) => rowAt(r) === at)

async function readRows() {
  if (!(S.org > 0)) return null
  const scope = [U.kind, S.org, S.month].join()
  if (SEARCH.scope !== scope) Object.assign(SEARCH, { scope, find: '', filter: 'all', offset: 0 })
  const ask = { table: U.kind, find: SEARCH.find, filter: SEARCH.filter, offset: SEARCH.offset }
  const open = U.at && U.at !== 'new' && EDIT?.at !== U.at
  let d = await call('rows', ask)
  // Coming from an item or a figure: the row may be on another page or left out by the filter.
  if (open && !findRow(d, U.at)) {
    Object.assign(SEARCH, { find: '', filter: 'all' })
    const table = tableOfAt(U.at)
    d = await call('rows', { table: U.kind, at: Number(U.at.split('-').pop()), ...(table !== U.kind && { at_table: table }) })
  }
  SEARCH.offset = d.offset
  const needs = (type) => U.at && FORMS[tableOfAt(U.at)].some((f) => f.type === type)
  const [members, projects] = await Promise.all([needs('member') && call('rows', { table: 'members' }), needs('project') && call('rows', { table: 'projects' })])
  return { ...d, members, projects }
}
/** Only the rows again, while the person types what to find. The form beside them stays. */
async function lookAgain(change) {
  Object.assign(SEARCH, { offset: 0 }, change)
  const mine = ++SEARCH.turn
  const { scope } = SEARCH
  try {
    const d = await readRows()
    if (mine !== SEARCH.turn || scope !== SEARCH.scope || U.tab !== 'data') return
    D = d
    drawAround(drawRows)
    if (change.offset != null) byId('rows')?.scrollTo(0, 0)
  } catch (e) { sayError(e) }
}

// ---------- drawing ----------
/** A button that a closed month keeps from working. Pressing it says why. */
const lockable = (locked, text, onclick, cls = '', extra = {}) => btn(text, locked ? () => say(t('edit.locked')) : onclick, cls, { ...extra, ...(locked && { 'aria-disabled': true }) })
const orgChoice = (text) => h('div', { class: 'blank' }, h('p', {}, text), h('div', { class: 'chips' }, S.orgs.map((o) => btn(o.name, () => setScope({ org: o.id })))))
/** Left and right go through a row of buttons, up and down through the rows of a table. */
function arrows(e, selector, back, next) {
  if (e.key !== back && e.key !== next) return
  const all = [...e.currentTarget.querySelectorAll(selector)]
  const to = all[all.indexOf(e.target) + (e.key === next ? 1 : -1)]
  if (all.includes(e.target) && to) { e.preventDefault(); to.focus() }
}
function openRow(at) { if (at !== U.at) go(`data/${U.kind}/${at}`) }
async function openNew(code) {
  if (!await mayLeave()) return
  shareOf = code
  EDIT = null
  lastOpen = null
  go(`data/${U.kind}/new`)
}
const closeForm = () => go(`data/${U.kind}`)

function drawData(d) {
  if (S.org === 0) { put('main', orgChoice(t('data.choose_org'))); return }
  if (!d) { put('main', nothingYet()); return }
  settleForm(d)
  const had = document.activeElement?.id
  const kept = byId('rows')?.dataset.kind === U.kind ? byId('rows').scrollTop : 0
  const locked = kindLocked(U.kind)
  let timer
  put('main',
    h('div', { class: 'chips kinds', role: 'tablist', 'aria-label': t('tab.data'), onkeydown: (e) => arrows(e, '.chip', 'ArrowLeft', 'ArrowRight') },
      KINDS.map((k) => h('button', { class: 'chip', id: `kind-${k}`, type: 'button', role: 'tab', 'aria-selected': k === U.kind, onclick: () => go(`data/${k}`) }, t(`table.${k}`), h('small', {}, comma(d.counts[k] ?? 0))))),
    h('div', { class: 'tools' },
      h('div', { class: 'find' }, svg('find'), h('input', { id: 'find', type: 'search', 'aria-label': t('data.find'), placeholder: t('data.find_hint'), autocomplete: 'off', value: SEARCH.find,
        oninput: (e) => { clearTimeout(timer); const find = e.target.value; timer = setTimeout(() => lookAgain({ find }), 180) } })),
      h('div', { class: 'chips', id: 'filters' }),
      h('span', { class: 'gap' }),
      U.kind === 'members' && btn(t('data.download'), download, '', { id: 'download' }),
      lockable(locked, t('data.add'), () => openNew(null), '', { id: 'add-row' })),
    h('div', { class: 'withside' + (EDIT ? ' open' : '') }, h('div', { class: 'tablebox', id: 'tablebox' }), EDIT && h('aside', { class: 'side', id: 'side', onkeydown: (e) => { if (e.key === 'Escape' && !e.isComposing) { e.preventDefault(); closeForm() } } })))
  drawRows()
  if (EDIT) drawForm()
  byId('rows')?.scrollTo(0, kept)
  const opened = U.at !== lastOpen
  const row = (at) => at && document.querySelector(`#rows [data-id="${CSS.escape(at)}"]`)
  if (opened && U.at) {
    row(U.at)?.scrollIntoView({ block: 'nearest' })
    byId('side').querySelector('.body :is(input, select, textarea):not(:disabled)')?.focus({ preventScroll: true })
  } else if (opened) row(lastOpen)?.querySelector('button')?.focus()
  else if (had && document.activeElement === document.body) byId(had)?.focus()
  lastOpen = U.at
}
const nothingYet = () => h('div', { class: 'blank' }, h('p', {}, t(`data.empty.${U.kind}`)), btn(t('top.import'), () => openImport(), 'go'))
const filterName = (name) => t({ all: 'data.all', issue: 'data.issue', unlinked: 'data.unlinked', unsigned: 'issue.sign.diff' }[name] ?? `value.${name}`)

function drawRows() {
  const d = D
  if (!byId('tablebox') || !d) return
  put('filters', d.filters.length > 1 && d.filters.map((f) => h('button', { class: 'chip', type: 'button', id: `filter-${f.name}`, 'aria-pressed': f.name === SEARCH.filter, onclick: () => lookAgain({ filter: f.name }) }, filterName(f.name), h('small', {}, comma(f.n)))))
  if (!d.total) {
    const looked = SEARCH.find || SEARCH.filter !== 'all'
    put('tablebox', h('div', { class: 'blank' }, looked
      ? [h('p', {}, t('data.none_found')), btn(t('data.filter_off'), () => { byId('find').value = ''; lookAgain({ find: '', filter: 'all' }); byId('find').focus() })]
      : [h('p', {}, t(`data.empty.${U.kind}`)), btn(t('top.import'), () => openImport(), 'go')]))
    return
  }
  const cols = columnsOf(U.kind)
  put('tablebox',
    d.steps && h('div', { class: 'steps' }, ['waiting', 'review', 'approved', 'linked'].map((k, i) => [i > 0 && svg('right', 14), h('span', {}, t(`value.${k}`), h('b', {}, t('unit.times', { n: d.steps[k] })))])),
    h('div', { class: 'scroll wide', id: 'rows', 'data-kind': U.kind, onkeydown: (e) => arrows(e, '.rowlink', 'ArrowUp', 'ArrowDown') },
      h('table', { 'aria-label': t(`table.${U.kind}`) },
        h('thead', {}, h('tr', {}, cols.map(([name, , end]) => h('th', { class: end && 'end', scope: 'col' }, name && fieldLabel(U.kind, name))))),
        U.kind === 'card_payments' ? d.rows.map((g) => cardGroup(g, cols)) : h('tbody', {}, d.rows.map((r) => tableRow(r, cols.map(([, cell, end]) => [cell(r), end])))),
        sumRow(d, cols.length))),
    d.total > 200 && h('nav', { class: 'pages', 'aria-label': t(`table.${U.kind}`) },
      btn(t('data.prev_page'), () => lookAgain({ offset: Math.max(0, d.offset - 200) }), '', { id: 'page-prev', disabled: !d.offset }),
      h('span', { class: 'num' }, t('data.page', { from: d.offset + 1, to: d.offset + d.rows.length, total: d.total })),
      btn(t('data.next_page'), () => lookAgain({ offset: d.offset + 200 }), '', { id: 'page-next', disabled: d.offset + d.rows.length >= d.total })))
}
/** The first cell holds the button, so the keyboard gets to every row. */
function tableRow(r, cells, cls = '') {
  const at = rowAt(r)
  const filled = cells.map(([c, end]) => h('td', { class: end && 'end' }, c))
  const name = filled.slice(0, 4).map((c) => [...c.childNodes].map((n) => n.textContent).join(' ').trim()).filter(Boolean).join(', ')
  filled[0].replaceChildren(h('button', { class: 'rowlink', type: 'button', 'aria-label': name, onclick: () => openRow(at) }, [...filled[0].childNodes]))
  return h('tr', { 'data-id': at, class: [cls, r.issue && 'marked'].filter(Boolean).join(' '), 'aria-selected': U.at === at, onclick: (e) => { if (!e.target.closest('button') && !String(getSelection())) openRow(at) } }, filled)
}
function cardGroup(g, cols) {
  const kase = !g.payments.length ? 'no_card' : g.net < 0 ? 'negative' : !g.shares.length ? 'none' : g.diff > 0 ? 'over' : 'under'
  const state = g.diff ? stateTag(g.issue ? 'look' : 'off', t(`issue.spend.${kase}`, { amount: money(Math.abs(g.diff)) })) : stateTag('fit', t('state.fit'))
  const line = (cells) => cols.map(([name, , end]) => [cells[name] ?? '', end])
  const paid = (p) => ({ used_for: two(p.store, shortDay(p.date)), amount: two(comma(p.amount), p.cancelled > 0 && t('spend.cancelled', { amount: money(p.cancelled) })) })
  const one = g.payments.length === 1
  const head = { code: h('span', { class: 'strong' }, g.code), diff: state }
  return h('tbody', { class: 'cards' + (g.issue ? ' look' : '') },
    one ? tableRow(g.payments[0], line({ ...head, ...paid(g.payments[0]) }))
      : h('tr', {}, line({ ...head, used_for: t('spend.paid', { amount: money(g.net) }) }).map(([c, end]) => h('td', { class: end && 'end' }, c))),
    !one && g.payments.map((p) => tableRow(p, line({ code: t('table.card_only'), ...paid(p) }), 'part')),
    g.shares.map((a) => tableRow(a, line({ code: a.project_name, used_for: a.used_for, approval_no: a.approval_no, allowed: t(`value.${a.allowed}`), amount: comma(a.amount) }), 'part')),
    h('tr', { class: 'part add' }, line({
      code: lockable(kindLocked('allocations'), t('data.allocation_add'), () => openNew(g.code), 'quiet', { 'aria-label': `${g.code} ${t('data.allocation_add')}` }),
      ...(g.shares.length > 0 && { used_for: h('span', { class: 'hint' }, fieldLabel('card_payments', 'shared')), amount: h('span', { class: 'strong' }, comma(g.shared)) }),
    }).map(([c, end]) => h('td', { class: end && 'end' }, c))))
}
function sumRow({ sums }, wide) {
  const parts = [
    sums.in != null && t('data.sum_in', { amount: money(sums.in) }), sums.out != null && t('data.sum_out', { amount: money(sums.out) }),
    sums.amount != null && t('data.sum', { amount: money(sums.amount) }), sums.minutes != null && t('data.sum_hours', { hours: hours(sums.minutes) }),
    sums.balance != null && `${t('book.bank_balance')} ${money(sums.balance)}`,
  ].filter(Boolean)
  if (!parts.length && !sums.unlinked_in) return null
  return h('tfoot', {}, h('tr', {}, h('td', { colspan: wide }, h('div', { class: 'sums' }, parts.map((p) => h('span', {}, p)), sums.unlinked_in > 0 && h('span', { class: 'hint' }, t('data.unlinked_in', { n: sums.unlinked_in }))))))
}
async function download() {
  try {
    const { name, csv } = await call('copy.members', { find: SEARCH.find, filter: SEARCH.filter })
    // Excel reads the letters rightly only with the mark at the start.
    const url = URL.createObjectURL(new Blob([csv.startsWith('\ufeff') ? csv : `\ufeff${csv}`], { type: 'text/csv' }))
    h('a', { href: url, download: `${name}.csv` }).click()
    setTimeout(() => URL.revokeObjectURL(url), 10_000)
    say(t('said.downloaded'))
  } catch (e) { sayError(e) }
}

// ---------- the form ----------
const formChanged = () => !!EDIT && (!!EDIT.conflict || !!EDIT.reason || FORMS[EDIT.table].some((f) => EDIT.now[f.name] !== EDIT.was[f.name]))
function fieldText(f, row) {
  if (!row) return f.type === 'yes' ? !!f.start : f.options ? f.options[0] : f.type === 'month' ? S.month : f.name === 'code' ? shareOf ?? '' : ''
  const v = row[f.name]
  if (f.type === 'yes') return !!v
  if (f.type === 'money') return v == null ? '' : comma(v)
  if (f.type === 'project') return row.project_name ?? ''
  return v == null ? '' : String(v)
}
const textsOf = (table, row) => Object.fromEntries(FORMS[table].map((f) => [f.name, fieldText(f, row)]))
/** Brings the form in line with the place. What was typed stays until it is saved or let go. */
function settleForm(d) {
  // `mayLeave` and `setPlace` put another function there: what was typed has been let go.
  if (U.dirty !== formChanged) EDIT = null
  U.dirty = formChanged
  if (!U.at) { EDIT = null; return }
  const table = tableOfAt(U.at)
  const row = U.at === 'new' ? null : findRow(d, U.at)
  const same = EDIT?.at === U.at && EDIT.table === table
  if (!row && U.at !== 'new' && !same) { U.at = null; EDIT = null; say(t('error.gone')); return }
  if (!same) EDIT = { at: U.at, table, id: row?.id ?? null, rev: row?.rev, row, was: textsOf(table, row), now: textsOf(table, row), reason: '', errors: {}, conflict: null }
  else if (row) {
    const fresh = textsOf(table, row)
    EDIT.row = row
    if (!formChanged()) Object.assign(EDIT, { rev: row.rev, was: fresh, now: { ...fresh } })
    // Only its pairs have changed, and saving would find a difference where there is none.
    else if (FORMS[table].every((f) => fresh[f.name] === EDIT.was[f.name])) EDIT.rev = row.rev
  }
}
function letGo() { EDIT = null; U.at = null; U.dirty = () => false }

function drawForm() {
  const { table, id, row, conflict } = EDIT
  const locked = kindLocked(table)
  const title = id ? t(table === 'card_payments' ? 'table.card_only' : `row.${table}`) : t('edit.new', { row: t(`row.${table}`) })
  byId('side').setAttribute('aria-label', title)
  const gone = conflict && !conflict.now
  const save = btn(t('edit.save'), () => saveRow(), 'go', { id: 'row-save', disabled: !!id && !formChanged() })
  const changed = () => { save.disabled = !!id && !formChanged() }
  const fields = []
  for (const f of FORMS[table]) {
    const el = formField(f, locked, changed)
    if (f.half && fields.at(-1)?.className === 'two' && fields.at(-1).children.length < 2) fields.at(-1).append(el)
    else fields.push(f.half ? h('div', { class: 'two' }, el) : el)
  }
  put('side',
    h('header', {}, h('h2', {}, title), icoBtn('x', t('edit.close'), closeForm)),
    h('div', { class: 'body' },
      locked && h('p', { class: 'note' }, svg('lock', 14), t('edit.locked')),
      conflict && conflictBox(table, conflict.now, EDIT.now, EDIT.was, () => saveRow(true), () => { letGo(); run(async () => {}) }),
      row?.issue && h('button', { class: 'toissue', type: 'button', onclick: () => go(`check/${row.issue}`) }, stateTag('look', t('data.marked')), svg('right', 14)),
      fields,
      id && !locked && field(t('edit.why'), h('input', { value: EDIT.reason, autocomplete: 'off', oninput: (e) => { EDIT.reason = e.target.value; changed() } })),
      row?.links.length > 0 && [h('h3', {}, t('edit.links')), h('ul', { class: 'linked' }, row.links.map((l) => linkedLine(l, locked)))],
      row?.corrections.length > 0 && [h('h3', {}, t('edit.history')), h('ul', { class: 'fixes' }, row.corrections.map((c) => h('li', {},
        h('div', {}, t('edit.corrected', { field: fieldLabel(table, c.field), was: shownValue(table, c.field, c.was), now: shownValue(table, c.field, c.now) })),
        h('div', { class: 'hint' }, [c.reason, t(`by.${c.by}`), when(c.at)].filter(Boolean).join(' · ')))))]),
    !gone && h('footer', { class: 'formfoot' }, locked ? lockable(true, t('edit.save'), null, 'go', { id: 'row-save' }) : save, h('span', { class: 'gap' }),
      id && lockable(locked, t('edit.delete'), () => removeRow(table, id, letGo), 'quiet danger', { id: 'row-delete' })))
}
function linkedLine(l, locked) {
  const why = typeof raw(`why.${l.why}`) === 'string' ? t(`why.${l.why}`) : l.why
  return h('li', {},
    h('div', { class: 'cut' }, h('button', { class: 'link', type: 'button', onclick: () => go(rowPlace(l.other.table, l.other.id)) }, l.other.label),
      h('div', { class: 'hint' }, [day(l.other.date), money(l.amount), why || t(`by.${l.by}`)].join(' · '))),
    lockable(locked, t('matched.undo'), () => run(async () => { const r = await call('unlink', { link: l.id }); sayDone(t('matched.unlinked'), r.undo) }), '', { 'aria-label': `${l.other.label} ${t('matched.undo')}` }))
}
function formField(f, locked, changed) {
  const { table, now, errors } = EDIT
  const set = (v) => { now[f.name] = v; if (errors[f.name]) { delete errors[f.name]; el.removeAttribute('aria-invalid'); box.querySelector('.bad')?.remove() } changed() }
  const label = fieldLabel(table, f.name)
  const bad = errors[f.name]
  const extra = { name: f.name, autocomplete: 'off', 'aria-invalid': bad ? true : null, 'aria-required': f.need ? true : null, readOnly: locked }
  const typed = (type) => h('input', { type, value: now[f.name], ...extra, oninput: (e) => { EDIT.unread = { ...EDIT.unread, [f.name]: e.target.validity.badInput }; set(e.target.value) } })
  const choice = (options) => h('select', { ...extra, disabled: locked, onchange: (e) => set(e.target.value) }, options.map(([v, text]) => h('option', { value: v, selected: v === now[f.name] }, text)))
  let el
  let more = null
  if (f.type === 'yes') {
    el = h('input', { type: 'checkbox', checked: now[f.name], disabled: locked, onchange: (e) => set(e.target.checked) })
    return h('label', { class: 'check' }, el, label)
  }
  if (f.options) el = choice(f.options.map((o) => [o, t(o ? `value.${o}` : 'value.mark_none')]))
  else if (f.type === 'member' && D.members && D.members.total <= 200) el = choice([['', ''], ...D.members.rows.map((m) => [String(m.id), `${m.no} ${m.name}`])])
  else if (f.type === 'member' && EDIT.row) el = h('input', { value: `${EDIT.row.member_no} ${EDIT.row.member_name}`, ...extra, readOnly: true })
  else if (f.type === 'long') el = h('textarea', { rows: 3, value: now[f.name], ...extra, oninput: (e) => set(e.target.value) })
  else if (f.type === 'money') el = moneyInput(now[f.name], set, extra)
  else if (f.type === 'project') {
    el = h('input', { value: now[f.name], ...extra, list: 'project-names', oninput: (e) => set(e.target.value) })
    more = h('datalist', { id: 'project-names' }, D.projects?.rows.map((p) => h('option', { value: p.name })))
  } else el = typed(f.type === 'date' || f.type === 'time' || f.type === 'month' ? f.type : 'text')
  const box = h('label', { class: 'field' }, h('span', {}, label), el, more, bad ? h('small', { class: 'bad' }, t(bad)) : f.hint && h('small', { class: 'hint' }, t(f.hint)))
  return box
}
/** What stands there now beside what was typed, for the fields the person changed: only those would be saved. `mine` and `was` are texts of the fields. */
function conflictBox(table, now, mine, was, useMine, keepNow) {
  const fresh = now && textsOf(table, now)
  const names = FORMS[table].filter((f) => mine[f.name] !== was[f.name])
  const said = (f, v) => (f.type === 'yes' ? t(v ? 'fixed.yes' : 'fixed.no') : f.options ? t(v ? `value.${v}` : 'value.mark_none') : f.type === 'member' ? D.members?.rows.find((m) => String(m.id) === v)?.name ?? v : v || t('unit.empty'))
  if (!now) return h('div', { class: 'clash', role: 'alert' }, h('p', { class: 'strong' }, t('edit.conflict_gone')),
    btn(t('edit.copy_mine'), () => copyText(FORMS[table].map((f) => `${fieldLabel(table, f.name)}\t${said(f, mine[f.name])}`).join('\n'))))
  return clash(names.map((f) => [fieldLabel(table, f.name), said(f, fresh[f.name]), said(f, mine[f.name])]), useMine, keepNow)
}
const clash = (rows, useMine, keepNow) => h('div', { class: 'clash', role: 'alert' }, h('p', { class: 'strong' }, t('edit.conflict')),
  h('table', { class: 'mini' }, h('thead', {}, h('tr', {}, h('td', {}), h('th', { scope: 'col' }, t('edit.now')), h('th', { scope: 'col' }, t('edit.yours')))),
    h('tbody', {}, rows.map(([label, a, b]) => h('tr', {}, h('th', { scope: 'row' }, label), h('td', {}, a), h('td', { class: 'strong' }, b))))),
  h('div', { class: 'acts' }, btn(t('edit.use_mine'), useMine), btn(t('edit.keep_now'), keepNow)))

/** The changed fields as the server takes them, or null with `EDIT.errors` filled. */
function formValues() {
  const { table, id, was, now, unread = {} } = EDIT
  const values = {}
  const errors = {}
  for (const f of FORMS[table]) {
    if (id && now[f.name] === was[f.name] && !unread[f.name]) continue
    let v = typeof now[f.name] === 'string' ? now[f.name].trim() : now[f.name]
    if (unread[f.name]) errors[f.name] = f.type === 'month' ? 'error.bad_month' : 'error.bad_date'
    else if (v === '' && f.need) errors[f.name] = 'edit.needed'
    else if (f.type === 'money' || f.type === 'whole') { v = readNumber(v); if (Number.isNaN(v)) errors[f.name] = f.type === 'money' ? 'error.bad_amount' : 'import.bad.bad_minutes' }
    else if (f.type === 'member' && D.members?.total <= 200) v = Number(v)
    if (id || (v !== '' && v !== null)) values[f.name] = v
  }
  // The month follows the date. It is asked for only when there is no date.
  if (table === 'share_entries' && now.date && ('date' in values || 'month' in values)) values.month = now.date.slice(0, 7)
  EDIT.errors = errors
  return Object.keys(errors).length ? null : values
}
async function saveRow(over = false) {
  const e = EDIT
  const values = formValues()
  if (!values) {
    drawForm()
    byId('side').querySelector('[aria-invalid]')?.focus()
    return
  }
  await run(async () => {
    const r = await call('save', { table: e.table, rows: [{ ...(e.id && { id: e.id, rev: over ? e.conflict.now.rev : e.rev }), values }], reason: e.reason.trim(), ...(over && { over: true }) })
    if (r.conflict) { e.conflict = r.conflict; return }
    letGo()
    sayDone(e.id ? t('said.corrected') : t('said.added', { n: 1 }), r.undo)
  })
}
/** Asks, since a deleted row does not come back. `after` runs before the screen is read again. */
async function removeRow(table, id, after = () => {}) {
  try {
    const c = await call('delete.check', { table, ids: [id] })
    if (c.used) return say(t(typeof raw(`used.${table}`) === 'string' ? `used.${table}` : 'error.used'), { error: true, ms: 8000 })
    if (!await confirmAsk(t('ask.delete_title'), c.links ? t('ask.delete_links', { n: c.links }) : t('ask.delete_body'), t('ask.delete_yes'), true)) return
  } catch (e) { return sayError(e) }
  await run(async () => {
    const { removed } = await call('delete', { table, ids: [id] })
    after()
    say(t('said.deleted', { n: removed }))
  })
}
SCREENS.data = { read: readRows, draw: drawData }

// The report, its side, the question line, filling a gap, the file.
const WHAT = ['left', 'budget', 'spent', 'open']
const R = { short: false, on: null, shown: null }
const ASK = { text: '', busy: false, turn: 0, got: null, pick: false, scope: '', rev: 0 }

// ---------- a tree in a table (the budget uses it too) ----------
const isShut = (key, otherwise = false) => S.ui.fold?.[key] ?? otherwise
const setShut = (keys, shut) => keep({ fold: { ...S.ui.fold, ...Object.fromEntries(keys.map((k) => [k, shut])) } })
/** Hides the rows under a shut one. The rows stay in the table, so the arrow turns and nothing is read again. */
function foldRows(body, fresh = false) {
  let under = Infinity
  for (const tr of body.rows) {
    const depth = Number(tr.dataset.depth), hide = depth > under, was = tr.hidden
    tr.hidden = hide
    tr.classList.toggle('fresh', fresh && was && !hide)
    if (hide) continue
    const tw = tr.querySelector('button.tw'), shut = !!tw && isShut(tw.dataset.fold, tw.dataset.shut === 'true')
    under = shut ? depth : Infinity
    tr.classList.toggle('shut', shut)
    if (!tw) continue
    tw.setAttribute('aria-expanded', String(!shut))
    tw.setAttribute('aria-label', t(shut ? 'report.unfold_one' : 'report.fold_one', { name: tw.dataset.name }))
  }
}
/** The name of a row: a line for each level above, the arrow, then what is given. */
const treeName = ({ depth, leaf, name }, key, shut, ...parts) => h('td', { class: 'name' }, h('div', { class: 'nm' },
  Array.from({ length: Math.max(0, depth - 1) }, () => h('span', { class: 'lvl' })),
  leaf ? h('span', { class: 'tw' }) : h('button', { class: 'tw', type: 'button', 'data-fold': key, 'data-name': name, 'data-shut': String(shut), onclick: (e) => {
    const tr = e.currentTarget.closest('tr')
    setShut([key], !tr.classList.contains('shut'))
    foldRows(tr.parentNode, true)
    drawFold()
  } }, svg('down', 14)), parts))
/** One button for the whole tree: it opens when everything is shut. */
const foldButton = () => btn('', () => {
  const all = [...byId('main').querySelectorAll('button.tw')], shut = byId('fold').dataset.shut !== 'true'
  setShut(all.map((b) => b.dataset.fold), shut)
  foldRows(byId('main').querySelector('tbody'), true)
  drawFold()
}, 'small quiet', { id: 'fold' })
function drawFold() {
  const b = byId('fold'), all = [...byId('main').querySelectorAll('button.tw')]
  if (!b) return
  const shut = all.length > 0 && all.every((x) => isShut(x.dataset.fold, x.dataset.shut === 'true'))
  b.hidden = !all.length
  b.dataset.shut = String(shut)
  b.textContent = t(shut ? 'report.unfold' : 'report.fold')
}
/** How many letters the longest amount has. The columns are never narrower than that. */
const longest = (list) => Math.max(9, ...list.map((v) => money(v || 0).length))
/** A percentage that shrinks as columns are added, so the amounts keep their width and the name does not take it. */
const share = (most, px, n, k, extra) => `${Math.min(most, 100 * px / ((n * 7.8 + 26) * (k + 1) + extra)).toFixed(2)}%`
const col = (width, cls) => h('col', { style: width ? `width:${width}` : null, class: cls })

// ---------- the report ----------
const by = () => S.ui.by ?? 'account'
screen('report', {
  choice: () => [[S.ui, ['by']], [R, ['short']]],
  load: async (s) => {
    const ask = (short) => call('report', { project: s.project, year: s.year, by: s.ui.by ?? 'account', short })
    const [all, some] = await Promise.all([ask(false), R.short && ask(true)])
    if (!all.short) R.short = false
    return { all, ...(R.short ? some : all) }
  },
  draw: (d) => d.all.rows.length ? [hero(d.all), tools(), ASK.got && answer(), S.ui.spread ? spreadTable(d) : table(d)]
    : emptyBook(t('report.no_budget'), t('report.no_budget_body'), btn(t('report.add_budget'), () => go('budget'), 'act', { id: 'add-budget' })),
  after: (d) => {
    const body = byId('main').querySelector('tbody')
    if (body) { foldRows(body); drawFold() }
    countTo(d.all.total.left)
    if (ASK.got && ASK.rev !== S.rev) recheck()
  },
})
function countTo(to) {
  const el = byId('left')?.lastChild, from = R.shown
  R.shown = to
  if (!el || from == null || from === to || matchMedia('(prefers-reduced-motion: reduce)').matches) return
  const start = performance.now()
  const step = (now) => {
    const p = Math.min(1, Math.max(0, now - start) / 300)
    el.textContent = money(p < 1 ? Math.round((from + (to - from) * (1 - (1 - p) ** 3)) / 100) * 100 : to)
    if (p < 1 && el.isConnected) requestAnimationFrame(step)
  }
  requestAnimationFrame(step)
}
function hero({ total: a, short, wait }) {
  const part = (key, v, cls) => h('span', {}, cls && [h('i', {}, '−'), h('span', { class: 'key ' + cls })], t(`money.${key}`), h('b', {}, money(v)))
  return h('div', { class: 'hero' },
    h('div', {}, h('div', { class: 'lab' }, t('money.left')), h('div', { class: 'big' + (a.left < 0 ? ' neg' : ''), id: 'left' }, h('small', {}, symbol()), h('span', {}, money(a.left)))),
    h('div', { class: 'why' }, meter(a.budget, a.spent, a.open), h('div', { class: 'eq' }, part('budget', a.budget), part('spent', a.spent, 'spent'), part('open', a.open, 'open'),
      short > 0 && h('button', { class: 'chip short', id: 'short', type: 'button', 'aria-pressed': String(R.short), onclick: () => { R.short = !R.short; readAgain() } }, svg('warn', 14), t(R.short ? 'report.short_on' : 'report.short', { n: short }), R.short && h('u', {}, t('report.show_all'))),
      wait !== 0 && h('button', { class: 'chip', id: 'waiting', type: 'button', title: `${t('report.waiting')} ${signed(wait)} · ${t('report.waiting_note')}`, onclick: () => go('changes') }, tag(t('changes.wait'), 'wait'), h('b', {}, signed(wait))))))
}
function tools() {
  const what = S.ui.what ?? 'left'
  const pick = h('button', { class: 'btn small', id: 'spread-what', type: 'button', 'aria-haspopup': 'listbox', 'aria-label': `${t('report.spread_what')}: ${t(`money.${what}`)}`, onclick: () => openPop(pick, WHAT.map((k) => ({ label: t(`money.${k}`), value: k, on: k === what })), (v) => { keep({ what: v }); redraw() }) }, t(`money.${what}`), svg('down', 12))
  return h('div', { class: 'tools' },
    seg(t('report.by'), ['account', 'project', 'fund'].map((k) => [k, t(`report.by_${k}`), `by-${k}`]), by(), (v) => { keep({ by: v }); closeSide(); readAgain() }),
    btn(t('report.spread'), () => { keep({ spread: !S.ui.spread }); redraw() }, 'small quiet toggle', { id: 'spread', 'aria-pressed': String(!!S.ui.spread) }), S.ui.spread && pick,
    askForm(), h('span', { class: 'ends' }, foldButton(), btn([svg('save', 14), t('report.export')], openExport, 'small', { id: 'open-export' })))
}
const foldKey = (row) => (R.short ? 's' : '') + row.key
const openRow = (row) => openCell({ project: row.project ?? S.project, account: row.account ?? 0, fund: row.fund ?? 0, key: row.key, funds: row.funds })
function line(row, cells, over) {
  const open = () => openRow(row)
  return h('tr', { class: `${row.leaf ? 'leaf' : 'up'} d${row.depth}${over ? ' over' : ''}${sideNow?.key === row.key ? ' on' : ''}`, 'data-id': row.key, 'data-key': row.key, 'data-account': row.account, 'data-leaf': !!row.leaf, 'data-depth': row.depth, onclick: (e) => { if (!e.target.closest('.tw')) open() } },
    treeName(row, foldKey(row), !R.short && by() !== 'account' && row.depth === 1, h('button', { class: 'name-btn', type: 'button' }, one(row.name)),
      row.short > 0 && row.left >= 0 && h('span', { class: 'hides', title: t('report.short', { n: row.short }) }, svg('warn', 13))), cells)
}
/** Up and down go from name to name, left and right shut and open. */
function walkNames(e) {
  const at = e.target.closest?.('.name-btn')
  if (!at || !e.key.startsWith('Arrow')) return
  e.preventDefault()
  const all = [...e.currentTarget.querySelectorAll('tr:not([hidden]) .name-btn')], tr = at.closest('tr')
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') all[all.indexOf(at) + (e.key === 'ArrowDown' ? 1 : -1)]?.focus()
  else if (tr.classList.contains('shut') === (e.key === 'ArrowRight')) tr.querySelector('button.tw')?.click()
}
const sheet = (n, cls, cols, head, rows, foot) => h('div', { class: 'sheet', onkeydown: walkNames }, h('table', { class: cls, style: `--n:${n};--k:${cols.flat().length - 2}` }, h('colgroup', {}, cols), h('thead', {}, h('tr', {}, head)), h('tbody', {}, rows), h('tfoot', {}, h('tr', {}, foot))))
const amounts = (r) => [
  h('td', { class: 'num' }, cash(r.budget)), h('td', { class: 'num' }, cash(r.spent)), h('td', { class: 'num' }, cash(r.open)), h('td', { class: 'num lift' }, cash(r.left)),
  h('td', { class: 'c-rate' }, h('div', { class: 'rate' }, h('span', {}, rateText(r.rate)), meter(r.budget, r.spent, r.open, true)))]
const table = ({ rows, total }) => sheet(longest([...rows, total].flatMap((r) => [r.budget, r.spent, r.open, r.left])), 'ledger',
  [col('28%'), col('13%'), col('13%'), col('13%'), col('15%'), col('18%', 'c-rate')],
  [h('th', {}, one(t(`report.by_${by()}`))), ['budget', 'spent', 'open', 'left'].map((k) => h('th', { class: k === 'left' ? 'lift' : null }, one(t(`money.${k}`)))), h('th', { class: 'c-rate' }, one(t('money.rate')))],
  rows.map((r) => line(r, amounts(r), r.left < 0)), [h('td', { class: 'name' }, t('money.total')), amounts(total)])
/** One amount for each fund. Funds nothing was put in are left out. */
function spreadTable({ rows, total }) {
  const what = S.ui.what ?? 'left', funds = S.funds.filter((f) => total.funds[f.id])
  const cells = (r) => [h('td', { class: 'num lift' }, cash(r[what])), funds.map((f) => h('td', { class: 'num' }, cash(r.funds[f.id]?.[what] ?? 0)))]
  const n = longest([...rows, total].flatMap((r) => [r[what], ...Object.values(r.funds).map((f) => f[what])]))
  return sheet(n, 'spread', [col(share(26, 210, n, funds.length, 210)), col(), funds.map(() => col())],
    [h('th', {}, one(t(`report.by_${by()}`))), h('th', { class: 'lift' }, one(t('money.total'))), funds.map((f) => h('th', {}, one(f.name)))],
    rows.map((r) => line(r, cells(r), r[what] < 0)), [h('td', { class: 'name' }, t('money.total')), cells(total)])
}

// ---------- the question line ----------
const askScope = () => `${S.project}/${S.year}`
function askForm() {
  if (ASK.scope !== askScope() || (ASK.got?.project && !projectOf(ASK.got.project))) { ASK.turn++; Object.assign(ASK, { scope: askScope(), busy: false, got: null }) }
  const input = h('input', { id: 'ask', value: ASK.text, 'aria-label': t('ask.label'), placeholder: t('ask.example'), title: t('ask.placeholder'), maxlength: 500, autocomplete: 'off', oninput: () => { ASK.text = input.value; form.classList.remove('done') } })
  // Asked already: the button gives its room to the words until they change. Enter still asks again.
  const form = h('form', { class: 'ask' + (ASK.got && ASK.got.asked === ASK.text ? ' done' : ''), onsubmit: (e) => { e.preventDefault(); if (!ASK.busy) askGo() } }, svg('cart'), input,
    ASK.busy ? [spin(), h('span', { class: 'hint', role: 'status' }, t('ask.working')), btn(t('do.stop'), () => { ASK.turn++; ASK.busy = false; redraw(); byId('ask').focus() }, 'small quiet', { id: 'ask-stop' })]
      : h('button', { class: 'btn small quiet', type: 'submit', id: 'ask-go' }, t('ask.go')))
  return form
}
async function askGo() {
  const mine = ++ASK.turn, text = ASK.text.trim()
  let got = { by: 'hand' }
  if (text) {
    Object.assign(ASK, { busy: true, got: null })
    redraw()
    try { got = await call('ask', { text, project: S.project, year: S.year }) } catch (e) { console.error(e); got = { by: 'rules' } }
    if (mine !== ASK.turn) return
  }
  got = { what: text, vendor: '', ...got, asked: ASK.text, project: got.project || S.project || null }
  const known = got.project && got.account && got.fund && got.amount > 0
  Object.assign(ASK, { busy: false, got, pick: !known, rev: S.rev, fresh: true })
  if (U.tab === 'report') redraw()
  if (known && got.after == null) recheck()
}
/** Which cell it is and how it comes out. The person can change any part of what was understood. */
function answer() {
  const g = ASK.got, fresh = ASK.fresh
  ASK.fresh = false
  const set = (key) => (v) => { g[key] = v; redraw(); recheck() }
  const pick = (key, name, items, search) => pickField({ id: `ask-${key}`, text: name, empty: t(`field.pick_${key}`), label: t(`field.${key}`), items, onpick: set(key), search })
  const amount = ASK.pick && moneyInput(g.amount, (v) => { g.amount = v; clearTimeout(ASK.later); ASK.later = setTimeout(recheck, 250) }, { id: 'ask-amount', placeholder: t('field.amount'), 'aria-label': t('field.amount') })
  return h('div', { class: 'answer' + (fresh ? ' fresh' : ''), id: 'answer' },
    ASK.pick ? [h('p', { class: 'hint full' }, t(g.by === 'rules' && S.ai ? 'ask.by_rules' : 'ask.pick')),
      h('div', { class: 'ask-cells' }, pick('project', projectOf(g.project)?.name, () => projectItems(g.project), S.projects.length > 8 && t('do.find')), pick('account', accountOf(g.account)?.name, () => accountItems(g.account), t('field.search_account')), pick('fund', fundOf(g.fund)?.name, () => fundItems(g.fund)), amount)]
      : h('button', { class: 'cell-pick', type: 'button', id: 'ask-cell', title: t('ask.change_cell'), onclick: () => { ASK.pick = true; redraw(); byId('ask-account')?.focus() } }, `${cellName(g)} · ${money(g.amount)}`),
    h('div', { class: 'verdict', id: 'ask-verdict', role: 'status' }, verdict()))
}
function verdict() {
  const g = ASK.got
  if (g.after == null) return []
  const short = g.after < 0, row = { project: g.project, account: g.account, fund: g.fund, amount: g.amount, what: g.what ?? '', vendor: g.vendor ?? '' }
  return [h('strong', { class: short ? 'neg' : 'fine' }, short ? t('ask.short', { amount: money(-g.after) }) : t('ask.ok', { amount: money(g.after) })),
    h('span', { class: 'hint now' }, money(g.before), svg('right', 11), money(g.after)), h('span', { class: 'gap' }),
    short && btn(t('ask.to_fill'), () => openFill({ ...row, extra: g.amount, need: -g.after }), 'small act', { id: 'ask-fill' }),
    btn(t('ask.to_order'), () => openAdd({ kind: 'order', way: 'write', row }), 'small' + (short ? '' : ' act'), { id: 'ask-order' }),
    btn(t('ask.to_spend'), () => openAdd({ kind: 'spend', way: 'write', row }), 'small', { id: 'ask-spend' })]
}
/** Counts again without the model: the cell was changed, or the ledger was. */
async function recheck() {
  const g = ASK.got, mine = ++ASK.turn
  const show = () => ASK.got === g && byId('ask-verdict') && put('ask-verdict', verdict())
  ASK.rev = S.rev
  if (!g.project || !g.account || !g.fund || !(g.amount > 0)) { g.after = null; return show() }
  try {
    const r = await call('ask', { project: g.project, account: g.account, fund: g.fund, amount: g.amount, year: S.year })
    if (mine !== ASK.turn) return
    Object.assign(g, { before: r.before, after: r.after })
  } catch (e) { if (mine !== ASK.turn) return; g.after = null; sayError(e) }
  show()
}

// ---------- the side: how the amount comes out ----------
const underOf = (id, top) => { for (let a = accountOf(id); a; a = accountOf(a.parent)) if (a.id === top) return true; return false }
/** Every cell below zero inside a row, one for each project, item and fund. */
async function shortCells({ project, account, fund }) {
  const { rows } = await call('report', { project, year: S.year, by: 'project', short: true })
  let own = project
  return rows.flatMap((r) => {
    if (r.depth === 1) own = r.project ?? own
    if (!r.leaf || !r.account || (account && !underOf(r.account, account))) return []
    return Object.entries(r.funds).filter(([f, a]) => a.left < 0 && (!fund || Number(f) === fund)).map(([f, a]) => ({ project: r.project ?? own, account: r.account, fund: Number(f), left: a.left }))
  }).filter((c) => c.project)
}
const lessOf = (v) => v > 0 ? `− ${money(v)}` : v < 0 ? `+ ${money(-v)}` : cash(0)
function openCell({ project = S.project, account = 0, fund = 0, key = null, funds = {} }) {
  const at = { project, account, fund }, more = {}
  const mark = (on) => byId('main').querySelectorAll('tr[data-key]').forEach((tr) => tr.classList.toggle('on', on && tr.dataset.key === key))
  mark(true)
  const list = (name, lines, sign = false) => {
    const some = more[name] ? lines : lines.slice(0, 6)
    return [some.map((l) => h('button', { class: 'entry', type: 'button', 'data-id': `${l.kind}-${l.id}`, onclick: () => openEntry(l.kind, l.id) }, h('time', {}, shortDay(l.day)), h('span', { class: 'by-who' }, one(l.name), l.by && h('small', {}, one(l.by))), h('span', { class: 'num' }, cash(l.amount, { sign })))),
      lines.length > some.length && link(t('cell.more', { n: lines.length - some.length }), () => { more[name] = true; drawSide() })]
  }
  const sum = (cls, name, amount) => h('div', { class: 'sum' }, h('span', {}, cls && h('span', { class: 'key ' + cls }), name), h('span', { class: 'num' }, amount))
  return openSide({
    key, place: `cell-${key}`, closed: () => mark(false),
    load: async () => {
      if ((project && !projectOf(project)) || (account && !accountOf(account)) || (fund && !fundOf(fund))) throw new Error('error.gone')
      if (!fundOf(at.fund)) at.fund = fund
      const d = await call('cell', { ...at, year: S.year })
      const exact = at.project && at.fund && accountOf(at.account)?.leaf
      d.shorts = exact ? (d.left < 0 ? [{ ...at, left: d.left }] : []) : await shortCells(at)
      return d
    },
    draw: (d) => {
      const pick = h('button', { class: 'pick fund', id: 'side-fund', type: 'button', 'aria-haspopup': 'listbox', 'aria-label': `${t('field.fund')}: ${fundOf(at.fund)?.name ?? t('cell.all_funds')}`, onclick: () => openPop(pick, [{ label: t('cell.all_funds'), value: 0, on: !at.fund }, ...S.funds.filter((f) => funds[f.id]).map((f) => ({ label: f.name, sub: money(funds[f.id].left), value: f.id, on: f.id === at.fund }))], (v) => { at.fund = v; drawSide() }) }, one(fundOf(at.fund)?.name ?? t('cell.all_funds')), svg('down', 12))
      const row = { project: at.project || null, account: accountOf(at.account)?.leaf ? at.account : null, fund: at.fund || null }
      return {
        path: d.path.join(' › '), title: d.name,
        body: [
          !fund && Object.keys(funds).length > 1 && pick,
          d.shorts.slice(0, 5).map((c) => h('div', { class: 'note' }, h('span', {}, cellName(c), h('b', {}, ' ' + t('money.short_by', { amount: money(-c.left) }))), h('span', { class: 'gap' }), btn(t('ask.to_fill'), () => openFill({ ...c, need: -c.left }), 'small'))),
          h('div', { class: 'sum first' }, h('span', {}, t('money.base')), h('span', { class: 'num' }, cash(d.base))),
          sum(null, t('money.changes'), cash(d.changes, { sign: true })), list('changes', d.lists.changes, true),
          sum('spent', t('money.spent'), lessOf(d.spent)), list('spends', d.lists.spends),
          sum('open', t('money.open'), lessOf(d.open)), list('orders', d.lists.orders),
          h('div', { class: 'sum total' }, h('span', {}, t('money.left')), h('span', { class: 'num' }, h('span', { class: d.left < 0 ? 'neg' : null }, money(d.left)))),
          d.lists.waits.length > 0 && h('div', { class: 'waitbox' }, d.lists.waits.map((l) => h('button', { class: 'entry wait', type: 'button', 'data-id': `${l.kind}-${l.id}`, onclick: () => openEntry(l.kind, l.id) }, tag(t('changes.wait'), 'wait'), one(l.name), h('span', { class: 'num' }, cash(l.amount, { sign: true })))), h('p', { class: 'hint' }, t('cell.wait_note')))],
        foot: [btn(t('cell.add_spend'), () => openAdd({ kind: 'spend', way: 'write', row }), 'small', { id: 'side-spend' }), btn(t('cell.add_order'), () => openAdd({ kind: 'order', way: 'write', row }), 'small', { id: 'side-order' })],
      }
    },
  })
}

// ---------- filling a gap ----------
/** `need` is the gap already on the screen, for writing the change by hand when no answer came. */
function openFill({ project, account, fund, need, extra = 0 }) {
  let turn = 0, got = null, failed = null, busy = false, saving = false
  const name = cellName({ project, account, fund }), year = S.year
  const change = (lines, reason = '') => ({ project, year, kind: 'move', title: t('fill.change_title', { name: accountOf(account)?.name ?? '' }), reason, lines })
  const w = openDialog({ title: () => t('fill.title'), width: 560, still: async () => !!(projectOf(project) && accountOf(account) && fundOf(fund)), closed: () => { turn++ }, draw: (_, close) => ({ body: body(close), foot: foot(close) }) })
  async function ask() {
    const mine = ++turn
    busy = true; got = failed = null
    w.redraw()
    try { const r = await call('fill', { project, year, account, fund, extra }); if (mine !== turn) return; got = r } catch (e) { if (mine !== turn) return; failed = errorText(e) }
    busy = false
    w.redraw()
  }
  async function use(plan, close) {
    if (saving) return
    saving = true
    const sum = plan.lines.reduce((a, l) => a + l.amount, 0)
    const r = await commit('change.save', change([...plan.lines.map((l) => ({ account: l.account, fund, amount: -l.amount })), { account, fund, amount: sum }], plan.why), { said: t('fill.made') })
    saving = false
    if (r) close()
  }
  function body(close) {
    if (busy) return h('div', { class: 'working', role: 'status' }, spin(), h('div', {}, h('b', {}, t('fill.working')), h('div', { class: 'hint' }, name)), h('span', { class: 'gap' }), btn(t('do.stop'), () => { turn++; busy = false; w.redraw() }, 'small', { id: 'fill-stop' }))
    if (!got) return h('div', { class: 'note soft' }, svg('warn', 15), h('span', {}, failed ?? name))
    if (got.short <= 0) return h('p', {}, t('ask.ok', { amount: money(-got.short) }))
    return [h('p', { class: 'lead' }, t('fill.short', { cell: got.name, amount: money(got.short) })), got.by === 'rules' && S.ai && got.plans.length > 0 && h('p', { class: 'hint' }, t('fill.by_rules')),
      got.plans.length ? got.plans.map((p, i) => h('section', { class: 'plan' }, h('div', { class: 'plan-top' }, tag(t('fill.plan', { n: i + 1 })), h('p', {}, p.why || t('fill.rules_why')), btn(t('fill.use'), () => use(p, close), i ? 'small' : 'small act', { id: `fill-use-${i}`, 'data-focus': !i })),
        p.lines.map((l) => h('div', { class: 'plan-line' }, h('span', {}, t('fill.from', { name: l.name })), h('span', { class: 'hint' }, t('fill.had', { amount: money(l.left) })), h('b', { class: 'num' }, money(l.amount)))),
        p.rest > 0 && h('p', { class: 'neg rest' }, t('fill.rest', { amount: money(p.rest) }))))
        : h('div', { class: 'note soft' }, h('span', {}, t('fill.none')))]
  }
  function foot(close) {
    if (busy) return null
    const lines = [{ account, fund, amount: Math.max(0, got?.short ?? need) }], none = got && !got.plans.length
    return [!got && btn(t('do.retry'), ask, '', { id: 'fill-retry' }), h('span', { class: 'gap' }), btn(t('fill.add_change'), () => {
      close()
      // With nothing left in the same fund there is nowhere to move from: the budget has to grow.
      openAdd({ kind: 'change', way: 'write', row: { ...change(lines), kind: none ? 'adjust' : 'move' } })
    }, none ? 'act' : 'quiet', { id: 'fill-by-hand' })]
  }
  ask()
}

// ---------- the file for a report ----------
function openExport() {
  let before = '', busy = false, saving = false, rules = false, turn = 0
  const at = { project: S.project, year: S.year, by: by(), spread: S.ui.spread ? S.ui.what ?? 'left' : null }
  // The field is made once: an answer that comes while the person writes must not move the caret.
  const text = h('textarea', { class: 'in', id: 'export-text', maxlength: 2000 })
  const state = h('div', {}), rewrite = btn(t('export.rewrite'), write, 'quiet', { id: 'export-rewrite' }), keepIt = btn('', save, 'act', { id: 'export-save' })
  const w = openDialog({ title: () => t('export.title'), width: 600, closed: () => { turn++ }, dirty: () => text.value !== before, retell: () => { rewrite.textContent = t('export.rewrite'); show() }, draw: () => ({
    body: [h('label', { class: 'hint', for: 'export-text' }, t('export.text')), text, state, h('p', { class: 'hint with' }, svg('file', 14), t('export.sheets'))],
    foot: [rewrite, h('span', { class: 'gap' }), keepIt],
  }) })
  function show() {
    rewrite.disabled = busy
    keepIt.disabled = saving
    keepIt.replaceChildren(saving ? spin() : svg('save', 15), t('export.save'))
    state.replaceChildren(busy ? h('div', { class: 'working', role: 'status' }, spin(), h('b', {}, t('export.working')), h('span', { class: 'gap' }), btn(t('do.stop'), () => { turn++; busy = false; show(); text.focus() }, 'small', { id: 'export-stop' }))
      : h('p', { class: 'hint' }, rules && t('export.by_rules') + ' ', t('export.text_note')))
  }
  async function write() {
    const mine = ++turn, was = text.value
    busy = true
    show()
    try {
      const r = await call('export.text', at)
      if (mine !== turn) return
      // What the person wrote while waiting is worth more than the answer.
      if (text.value === was) { text.value = before = r.text; rules = r.by === 'rules' && S.ai }
    } catch (e) { if (mine !== turn) return; sayError(e) }
    busy = false
    show()
  }
  async function save() {
    saving = true
    show()
    try {
      const r = await call('export', { ...at, text: text.value.trim() })
      const kept = await saveFile(r.files[0])
      w.close()
      say(t('export.saved', { name: kept?.name ?? r.names[0] }), { ms: 6000 })
    } catch (e) { saving = false; show(); sayError(e) }
  }
  write()
}

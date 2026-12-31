// The balance check: the bank against the settlement, what each fund and category has left, what goes back, and what is still
// to be looked at. Also what the other tabs of this side share: a table that scrolls by itself, and a text that saves itself.
Object.assign(ICONS, {
  pencil: '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>',
  file: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/>',
})

// ---------- shared by the tabs ----------
/** Draws the screen again, never in the middle of a Korean letter. */
const repaint = async () => { await TYPED.composing; if (S) drawAround(draw) }
const longDay = (d) => new Intl.DateTimeFormat(lang, { dateStyle: 'long', timeZone: 'UTC' }).format(new Date(`${d}T00:00:00Z`))
const wide = (table, cls = '') => h('div', { class: `tbl wide ${cls}`.trim() }, table)
const th = (text, num = true) => h('th', { scope: 'col', class: num ? 'num' : null }, text)
const tdWon = (n, cls = '') => h('td', { class: `num ${cls}${n === 0 ? ' zero' : ''}`.trim() }, won(n))
const alertBox = (text, ...acts) => h('div', { class: 'alert', role: 'note' }, svg('warn'), h('span', {}, text), acts.some(Boolean) && h('div', { class: 'acts' }, acts))
const section = (id, title, sub, ...rest) => h('section', { class: 'sec', id: `sec-${id}`, 'aria-label': title }, h('header', {}, h('h3', {}, title), sub && h('span', { class: 'sub' }, sub)), rest)
const RAW = new WeakMap()
/** A money field that keeps `box[key]`, and what was typed when that is no amount. */
function cash(box, key, after = () => {}, extra = {}) {
  const bad = Number.isNaN(box[key])
  const el = money(bad ? null : box[key], (n) => { box[key] = n; RAW.set(box, { ...RAW.get(box), [key]: el.value }); after(n) }, extra)
  if (bad) { el.value = RAW.get(box)?.[key] ?? ''; el.setAttribute('aria-invalid', 'true') }
  return el
}
const working = (text) => [spin(), text]
/** A window of this side: `mine` is what its styles hang on. */
function openMine(options) {
  const d = openDialog(options)
  d.el.firstChild.classList.add('mine')
  return d
}
/** Scrolls once the screen stands again: `drawAround` would put back the place from before. */
function showSection(id) {
  setTimeout(() => {
    const at = byId(id)
    at?.scrollIntoView({ block: 'start' })
    at?.querySelector('button, input, textarea, select')?.focus({ preventScroll: true })
  })
}

/** Texts that save themselves 0.6 s after the last key. One entry for each text that is not yet what the server has. */
const PENS = new Map()
/**
 * `saved` is `{ text, rev }` as read; `send(text, rev)` gives the answer of the server, and `nowOf(now)` finds `{ text, rev }` in a
 * conflict. Gives the text to show and what a field needs.
 */
function pen(key, saved, send, nowOf) {
  let p = PENS.get(key)
  if (p && !p.dirty && !p.busy && !p.clash && !p.error && saved.rev >= p.rev) { PENS.delete(key); p = { ...p, kept: true } }
  const live = p && !p.kept ? p : null
  const begin = () => {
    let q = PENS.get(key)
    if (!q) PENS.set(key, q = { text: saved.text, base: saved.text, rev: saved.rev, dirty: false, busy: false, clash: null, error: null, saved: false })
    Object.assign(q, { send, nowOf, key })
    return q
  }
  return {
    text: live ? live.text : saved.text, clash: live?.clash, state: penState(live ?? p),
    write(text) { const q = begin(); Object.assign(q, { text, dirty: true, saved: false, error: null }); penSay(q); clearTimeout(q.timer); if (!q.clash) q.timer = setTimeout(() => penSave(q), 600) },
    leave() { const q = PENS.get(key); if (q?.dirty && !q.clash) { clearTimeout(q.timer); penSave(q) } },
    keepMine() { const q = PENS.get(key); q.rev = q.clash.rev; q.base = q.clash.text; q.clash = null; q.dirty = true; penSave(q); repaint() },
    seeNow() { PENS.delete(key); refresh() },
  }
}
const penState = (p) => (p?.error ? h('span', { class: 'bad' }, p.error, ' ', h('button', { type: 'button', class: 'link', onclick: () => penSave(p) }, t('act.retry'))) : p?.busy ? t('act.saving') : p?.saved && !p.dirty ? [svg('check', 12), t('report.reason_saved')] : '')
const penSay = (p) => { const at = byId(`${p.key}-said`); if (at) at.replaceChildren(...[penState(p)].flat().filter(Boolean)) }
async function penSave(p) {
  if (p.busy) return
  p.busy = true
  p.error = null
  await TYPED.composing
  const sent = p.text
  penSay(p)
  try {
    const r = await p.send(sent, p.rev)
    if (r.ok) {
      Object.assign(p, { rev: r.rev ?? p.rev, base: sent, dirty: p.text !== sent, saved: true })
      const field = byId(p.key)
      if (field) TYPED.saved(field, sent)
    } else if (r.conflict) {
      const now = p.nowOf(r.conflict.now)
      p.rev = now.rev
      // Something else of the same entry changed: the text itself is still the one this was written on.
      if (now.text !== p.base && now.text !== p.text) p.clash = now
    } else p.error = r.refused ? refusedText(r.refused) : t('conflict.gone')
  } catch (e) { p.error = errorText(e) }
  p.busy = false
  penSay(p)
  if (p.dirty && !p.clash && !p.error) { clearTimeout(p.timer); p.timer = setTimeout(() => penSave(p), 200) }
  if (p.clash) repaint()
  refresh()
}
/** The text field of a pen, as high as what is in it. */
const penField = (key, p, label, extra = {}) => h('div', { class: 'grow', 'data-text': p.text },
  h('textarea', { id: key, 'aria-label': label, maxlength: 1000, rows: 1, ...extra, value: p.text, oninput: (e) => { e.target.parentNode.dataset.text = e.target.value; p.write(e.target.value); extra.oninput?.(e) }, onblur: () => p.leave() }))
const penClash = (p, label) => p.clash && clash([[label, p.clash.text || '–', p.text || '–']], p.keepMine, p.seeNow)

// ---------- the tab ----------
const RV = { data: null, project: null, turn: 0, open: new Set(), cats: new Set(), all: new Set(), making: false, want: null }
const rowsShown = 50

SCREENS.review = {
  async load() {
    const mine = ++RV.turn, project = U.project
    const data = await call('review', { project })
    if (mine !== RV.turn) return
    if (RV.project !== project) for (const k of ['open', 'cats', 'all']) RV[k].clear()
    Object.assign(RV, { data, project })
  },
  go(to) { RV.want = to.section ?? null },
  draw() {
    const r = RV.data
    if (RV.want) { showSection(`sec-${RV.want}`); RV.want = null }
    return h('div', { class: 'screen', id: 'view-review' }, h('div', { class: 'stem' }, bankPart(r), fundsPart(r), categoryPart(r), returnsPart(r), backPart(r), checksPart(r)))
  },
}
const flip = (set, key) => { set.has(key) ? set.delete(key) : set.add(key); repaint() }
async function setReview(fields) { return change('review.set', { project: U.project, rev: RV.data.rev, ...fields }) }

// ---------- 1. the bank and the settlement ----------
function bankPart(r) {
  const b = r.bank, accounts = P().accounts
  const exporting = async () => { if (RV.making) return; RV.making = true; await repaint(); await download({ project: U.project, what: 'review' }); RV.making = false; repaint() }
  const typed = accounts.some((a) => a.typed)
  const seen = accounts.map((a) => a.balance_date).filter(Boolean).sort().at(-1)
  return h('section', { class: 'sec', id: 'sec-bank', 'aria-label': t('review.title') },
    h('header', {}, h('h2', {}, t('review.title')), h('span', { class: 'sub' }, t('word.unit')), h('span', { class: 'gap' }),
      btn(RV.making ? working(t('report.making')) : [svg('download', 14), t('review.export')], exporting, '', { id: 'export-review', disabled: RV.making })),
    b.missing === 'lines'
      ? h('div', { class: 'tbl blank' }, book(44), h('p', {}, t('review.missing_lines')), btn(t('review.go_bank'), () => moveTo('bank'), 'main'))
      : h('div', { class: 'tbl' },
        h('div', { class: 'eq' },
          h('button', { class: 'term', id: 'balance', type: 'button', title: t('review.edit_balance'), onclick: openBalance }, h('small', {}, t('review.bank'), svg('pencil', 12)), h('b', {}, won(b.balance)), b.balance != null && h('span', { class: 'sub' }, [t(typed ? 'review.typed' : 'review.from_line'), seen].filter(Boolean).join(' · '))),
          h('span', { class: 'op' }, '−'),
          h('div', { class: 'term' }, h('small', {}, t('review.settle')), h('b', {}, won(b.settle)), h('span', { class: 'sub' }, t('review.settle_note'))),
          h('span', { class: 'op' }, '='),
          h('div', { class: 'term diff' + (b.solved ? ' ok' : b.diff == null ? ' none' : '') }, h('small', {}, t('review.diff')), h('b', {}, won(b.diff)), b.solved && h('span', { class: 'settled' }, svg('check', 14), t(b.solved === 'even' ? 'review.even' : 'review.only_interest')))),
        b.missing ? h('div', { class: 'missing' }, alertBox(t(`review.missing_${b.missing}`), b.missing === 'balance' ? btn(t('review.edit_balance'), openBalance, 'small') : btn(t('review.go_bank'), () => moveTo('bank'), 'small')))
          : [h('div', { class: 'why' }, groupRows(b)), unexplained(r)]))
}
function groupRows(b) {
  const most = Math.max(1, ...b.groups.map((g) => Math.abs(g.amount)))
  return b.groups.map((g) => {
    const on = RV.open.has(g.key)
    return [
      h('button', { class: 'r' + (g.amount ? '' : ' zero'), id: `group-${g.key}`, type: 'button', 'aria-expanded': on, 'aria-controls': `det-${g.key}`, onclick: () => flip(RV.open, g.key) },
        svg(on ? 'down' : 'right', 14), h('span', {}, t(`review.group.${g.key}`)),
        h('span', { class: 'axis', 'aria-hidden': 'true' }, g.amount !== 0 && h('i', { class: g.amount > 0 ? 'plus' : 'minus', style: `${g.amount > 0 ? 'left' : 'right'}:50%;width:${(Math.abs(g.amount) / most) * 46}%` })),
        h('span', { class: 'num' }, won(g.amount))),
      on && groupDetail(g, b),
    ]
  })
}
function groupDetail(g, b) {
  const rows = RV.all.has(g.key) ? g.rows : g.rows.slice(0, rowsShown)
  const opened = g.key === 'other' && b.opening !== 0 && !g.rows.some((x) => x.kind === 'opening')
  return h('div', { class: 'det', id: `det-${g.key}` }, h('p', { class: 'sub' }, t(`review.group_note.${g.key}`)),
    opened && h('div', {}, h('span', { class: 'when' }), h('span', { class: 'words' }, t('review.opening')), h('span', { class: 'num' }, won(b.opening))),
    rows.map((x) => h('div', { 'data-id': x.key },
      h('span', { class: 'when' }, x.date ?? ''),
      x.key ? h('button', { type: 'button', class: 'words link', title: t('act.open', { name: x.text }), onclick: () => moveTo('bank', { open: x.key }) }, x.text || t(`kind.${x.kind}`)) : h('span', { class: 'words' }, x.text || t('review.opening')),
      raw(`kind.${x.kind}`) && h('span', { class: 'kind sub' }, t(`kind.${x.kind}`)),
      h('span', { class: 'num' }, won(x.amount)),
      x.act && btn(t(`review.${x.act}`), () => moveTo('bank', { open: x.key }), 'small'))),
    g.rows.length > rows.length ? btn(t('act.more'), () => flip(RV.all, g.key), 'small quiet') : g.more > 0 && raw('review.more_rows') && h('p', { class: 'sub' }, t('review.more_rows', { n: g.more })))
}
function unexplained(r) {
  const off = r.bank.groups.find((g) => g.key === 'unexplained')?.amount
  if (!off && !r.memo && !PENS.has('memo')) return null
  const project = U.project
  const p = pen('memo', { text: r.memo, rev: r.rev }, async (memo, rev) => {
    const a = await call('review.set', { project, rev, memo })
    return a.ok && a.rev == null ? { ...a, rev: (await call('review', { project })).rev } : a
  }, (now) => ({ text: now.memo, rev: now.rev }))
  return h('div', { class: 'unsure' },
    off !== 0 && r.bank.gap && alertBox(t('review.gap', { date: r.bank.gap.date, amount: won(Math.abs(r.bank.gap.amount)) }), btn(t('review.gap_go'), () => moveTo('bank', { open: r.bank.gap.key }), 'small', { id: 'gap-go' })),
    h('div', { class: 'field' }, h('label', { for: 'memo' }, t('review.memo'), h('span', { class: 'said-here', id: 'memo-said', role: 'status' }, p.state)), penField('memo', p, t('review.memo'), { placeholder: t('review.memo_hint') })),
    penClash(p, t('review.memo')))
}

/** What the bank says is left. With a deposit account there are two of them. */
function openBalance() {
  const read = (a) => ({ id: a.id, rev: a.rev, kind: a.kind, typed: a.typed, was: a.balance, amount: a.balance, date: a.balance_date ?? '', touched: false, clash: null, error: null })
  const list = P().accounts.map(read)
  const save = async () => {
    for (const a of list.filter((x) => x.touched)) {
      if (Number.isNaN(a.amount)) { a.error = t('error.amount'); return d.draw() }
      a.error = null
      const r = await change('account.balance', { id: a.id, rev: a.rev, balance: a.amount, date: a.date || undefined }, { conflict: (now) => { a.clash = now; a.rev = now.rev }, refused: (f) => { a.error = refusedText(f) } })
      if (!r) return d.draw()
      a.touched = false
    }
    d.shut()
    say(t('side.saved'))
  }
  const d = openMine({
    title: t('review.balance_title'), width: 460,
    draw: () => ({
      body: [h('p', { class: 'sub' }, t('review.balance_note')), list.map((a) => h('div', { 'data-id': a.id },
        a.clash && clash([[t('review.bank'), won(a.clash.balance), won(a.amount)]], () => { a.clash = null; save() }, () => { Object.assign(a, read(a.clash)); d.dirty = list.some((x) => x.touched); d.draw() }),
        h('div', { class: 'two' },
          field(list.length > 1 ? t(`account.${a.kind}`) : t('review.bank'), cash(a, 'amount', () => { a.touched = true; d.dirty = true }, { id: `balance-${a.id}`, 'aria-invalid': !!a.error }), { hint: a.was != null && t(a.typed ? 'review.typed' : 'review.from_line'), error: a.error }),
          field(t('review.balance_date'), h('input', { id: `balance-date-${a.id}`, type: 'date', value: a.date, onchange: (e) => { a.date = e.target.value; a.touched = true; d.dirty = true } })))))],
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), btn(t('act.save'), save, 'main', { id: 'dialog-ok' })],
    }),
  })
  byId(`balance-${list[0]?.id}`)?.select()
}

// ---------- 2. the funds ----------
const fundsTable = (r) => wide(h('table', {},
  h('thead', {}, h('tr', {}, th(t('fund.label'), false), th(t('review.grant')), th(t('review.grant_ratio')), th(t('review.spent')), th(t('review.spent_ratio')), th(t('review.left')))),
  h('tbody', {}, [...r.funds, r.sum].map((f, i) => h('tr', { class: i === 3 ? 'sum' : null }, h('th', { scope: 'row' }, i === 3 ? t('word.sum') : fund(i + 1)), tdWon(f.grant), h('td', { class: 'num' }, pct(f.ratio)), tdWon(f.spent), h('td', { class: 'num' }, pct(f.spent_ratio)), tdWon(f.left, f.left < 0 ? 'neg' : ''))))))
function fundsPart(r) {
  const { state, need, keys } = r.own
  return section('funds', t('review.funds'), `${t('word.unit')} ${t('review.round_note')}`, fundsTable(r),
    state === 'short' && alertBox(t('review.own_short', { amount: won(need) }),
      keys.length > 0 && btn(t('review.own_fix'), () => moveTo('bank', { to: { tab: 'bank', show: 'all', only: keys } }), 'small', { id: 'own-fix' }),
      btn(t('review.own_ratio'), async () => { if (await setReview({ method: 'ratio' })) showSection('sec-back') }, 'small', { id: 'own-ratio' })),
    state === 'rounded_same' && alertBox(t('review.own_same')),
    r.over_funds.map((n) => alertBox(t('review.fund_over', { fund: fundName(n), amount: won(Math.abs(r.funds[n - 1].left)) }))))
}

// ---------- 3. the categories ----------
function categoryPart(r) {
  const goProject = btn(t('side.make_category'), () => moveTo('project', { to: { section: 'categories' } }), '')
  if (!r.categories.length) return section('categories', t('review.categories'), null, h('div', { class: 'tbl blank' }, h('p', {}, t('review.category_empty')), goProject))
  const cells = (c, n) => [c.budget, c.spent, c.left].map((a) => { const v = n ? a[n - 1] : sum(a); return tdWon(v, v < 0 ? 'neg' : '') })
  return section('categories', t('review.categories'), t('word.unit'), wide(h('table', {},
    h('thead', {}, h('tr', {}, th(t('review.category'), false), th(t('review.budget')), th(t('review.spent')), th(t('review.left')))),
    h('tbody', { id: 'cat-rows' }, r.categories.map((c) => {
      const on = RV.cats.has(c.id)
      return [
        h('tr', { 'data-id': c.id }, h('th', { scope: 'row' }, h('button', { type: 'button', class: 'unfold', 'aria-expanded': on, title: t('review.expand', { name: c.name }), onclick: () => flip(RV.cats, c.id) }, svg(on ? 'down' : 'right', 14), h('span', {}, c.name), c.over && h('span', { class: 'tag none' }, t('bank.over')))), cells(c)),
        on && FUNDS.map((n) => h('tr', { class: 'inner' }, h('th', { scope: 'row' }, fund(n)), cells(c, n))),
      ]
    }), h('tr', { class: 'sum' }, h('th', { scope: 'row' }, t('word.sum')), cells(r.category_sum))))))
}

// ---------- 4. interest and the like ----------
const notSplit = (x) => x.amount !== 0 && !x.split
function returnsPart(r) {
  return section('returns', t('review.returns'), t('word.unit'), h('div', { class: 'tbl todo-list returns' }, r.returns.map((x) => {
    const name = t(`review.return.${x.kind}`), empty = !x.exists && !x.amount
    return h('button', { type: 'button', id: `return-${x.kind}`, title: t('review.return_edit', { name }), onclick: () => openReturn(x.kind) },
      h('b', {}, name),
      h('span', { class: 'how' }, x.negative ? h('span', { class: 'warnt' }, t('return.negative'))
        : x.stale ? h('span', { class: 'warnt' }, t('review.stale', { name, from: won(x.stale.from), to: won(x.stale.to) }))
          : notSplit(x) ? h('span', { class: 'tag none' }, t('review.return_todo'))
            : !empty && x.split && FUNDS.filter((n) => x.split[n - 1] || (n < 3 && x.kind !== 'vat')).map((n) => h('span', { class: 'share' }, fund(n), ' ', won(x.split[n - 1]))),
        x.reinvested && h('span', { class: 'tag' }, t('review.reinvested'))),
      h('span', { class: 'num' }, empty ? h('span', { class: 'sub' }, t('review.return_none')) : won(x.amount)), svg('right'))
  })))
}

/** Shares interest, income or a tax refund among the funds. A deposit account's interest stands beside that of the own account. */
function openReturn(kind) {
  const interest = kind.startsWith('interest')
  const kinds = interest ? RV.data.returns.map((x) => x.kind).filter((k) => k.startsWith('interest')).sort() : [kind]
  const name = interest && kinds.length > 1 ? t('kind.interest') : t(`review.return.${kind}`)
  const project = U.project
  const read = (x) => ({ kind: x.kind, rev: x.rev, exists: x.exists, sum: x.lines_sum, ratio: x.ratio, lines: x.exists ? x.from_lines : x.lines_sum !== 0, amount: x.amount, split: x.split ? [...x.split] : [0, 0, 0], reason: x.reason, reinvested: x.reinvested, stale: x.stale, negative: x.negative, need: !x.split && x.amount > 0, touched: false, byHand: false, clash: null, error: null, why: null, turn: 0 })
  const half = Object.fromEntries(RV.data.returns.filter((x) => kinds.includes(x.kind)).map((x) => [x.kind, read(x)]))
  const all = () => kinds.map((k) => half[k])
  const total = (a) => (a.lines ? a.sum : a.amount)
  const funds = (a) => (a.kind === 'interest_escrow' ? [1, 2] : FUNDS)
  const rest = (a) => (total(a) ?? 0) - sum(a.split)
  const broken = (a) => Number.isNaN(total(a)) || a.split.some(Number.isNaN)
  const tellRest = (a) => { const n = rest(a), at = byId(`rest-${a.kind}`); if (!at) return; at.textContent = broken(a) ? t('error.amount') : n < 0 ? t('return.exceeds', { amount: won(-n) }) : t('return.remaining', { amount: won(n) }); at.className = broken(a) || n ? 'rest bad' : 'rest sub' }
  const touch = (a) => { a.touched = true; a.error = null; d.dirty = true }
  async function byRatio(a, asked = true) {
    const amount = total(a), mine = ++a.turn
    if (!(amount > 0)) { if (!amount) a.split = [0, 0, 0]; if (asked) d.draw(); return }
    try {
      const s = await call('split', { project, amount, by: a.kind === 'interest_escrow' ? 'escrow' : 'grant' })
      if (mine !== a.turn || d.closed) return
      a.why = s.amount ? null : t('return.no_grant')
      if (s.amount) Object.assign(a, { split: s.amount, byHand: false })
      if (asked) touch(a)
    } catch (e) { sayError(e) }
    await TYPED.composing
    d.draw()
  }
  let timer
  const newAmount = (a) => { touch(a); tellRest(a); clearTimeout(timer); if (!a.byHand) timer = setTimeout(() => byRatio(a, false), 300) }
  async function save() {
    const list = all().filter((a) => a.touched || a.need || a.stale)
    for (const a of list) {
      a.error = broken(a) ? t('error.amount') : rest(a) !== 0 ? t('error.sum_split', { amount: won(Math.abs(rest(a))) }) : a.kind === 'income' && !a.reason.trim() && total(a) > 0 ? t('error.need_reason') : null
      if (a.error) { d.draw(); byId(a.kind === 'income' && !rest(a) ? 'return-reason' : `${a.kind}-f1`)?.focus(); return }
    }
    for (const a of list) {
      const r = await change('return.save', { project, kind: a.kind, rev: a.exists ? a.rev : undefined, amount: a.lines ? null : a.amount ?? 0, reason: a.reason, reinvested: a.reinvested, split: a.split.map((n) => n ?? 0) },
        { conflict: (now) => { a.clash = now }, refused: (f) => { a.error = refusedText(f) }, gone: () => { a.exists = false; a.error = t('conflict.gone') } })
      if (!r) return d.draw()
      Object.assign(half, { [a.kind]: read(RV.data.returns.find((x) => x.kind === a.kind) ?? a) })
    }
    d.shut()
    if (list.length) say(t('return.saved'))
  }
  async function drop(a) {
    const r = await change('return.delete', { project, kind: a.kind, rev: a.rev }, { conflict: (now) => { a.clash = now } })
    if (!r) return d.draw()
    d.shut()
    sayUndo(t('return.deleted'), r.undo)
  }
  const clashOf = (a) => {
    const now = a.clash
    const rows = [[t('return.amount'), won(now.amount), won(total(a))], ...funds(a).map((n) => [fundName(n), won(now.split?.[n - 1]), won(a.split[n - 1])]), [t('return.reason'), now.reason, a.reason]].filter(([, x, y]) => (x ?? '') !== (y ?? ''))
    return clash(rows, () => { a.rev = now.rev; a.exists = true; a.clash = null; a.touched = true; save() }, () => { half[a.kind] = read(RV.data.returns.find((x) => x.kind === a.kind)); d.dirty = all().some((x) => x.touched); d.draw() })
  }
  const one = (a) => h('section', { class: 'half', 'data-id': a.kind, 'aria-label': t(`review.return.${a.kind}`) },
    h('header', {}, h('h3', {}, t(`review.return.${a.kind}`)), h('span', { class: 'sub' }, t('word.unit')), h('span', { class: 'gap' }), a.exists && btn(t('act.delete'), () => drop(a), 'small quiet danger', { id: `drop-${a.kind}` })),
    a.clash && clashOf(a),
    a.stale && alertBox(t('review.stale', { name: t(`review.return.${a.kind}`), from: won(a.stale.from), to: won(a.stale.to) })),
    a.negative && a.lines && alertBox(t('return.negative')),
    h('div', { class: 'source' }, segment(t('return.amount'), [[true, t('return.from_lines', { amount: won(a.sum) })], [false, t('return.typed')]], a.lines, (v) => { a.lines = v; if (!v) a.amount ??= a.sum; newAmount(a); d.draw() }),
      !a.lines && cash(a, 'amount', () => newAmount(a), { id: `amount-${a.kind}`, 'aria-label': t('return.amount') })),
    h('div', { class: 'tbl' }, h('table', { class: 'share-table' },
      h('thead', {}, h('tr', {}, th(t('fund.label'), false), th(t('return.ratio')), th(t('word.amount')))),
      h('tbody', {}, funds(a).map((n) => h('tr', {}, h('th', { scope: 'row' }, fund(n)), h('td', { class: 'num' }, pct(a.ratio?.[n - 1])),
        h('td', { class: 'in-cell' }, cash(a.split, n - 1, () => { a.byHand = true; a.turn++; touch(a); tellRest(a) }, { id: `${a.kind}-f${n}`, 'aria-label': fundName(n) }))))))),
    h('div', { class: 'under' }, btn(t('return.by_ratio'), () => byRatio(a), 'small', { id: `ratio-${a.kind}`, disabled: !(total(a) > 0) }), h('span', { class: 'gap' }), h('span', { id: `rest-${a.kind}`, class: 'rest sub', role: 'status' })),
    a.why && h('p', { class: 'bad' }, a.why),
    a.error && h('p', { class: 'bad', role: 'alert' }, a.error))
  const d = openMine({
    title: t('return.title', { name }), width: 880,
    draw: () => {
      setTimeout(() => all().forEach(tellRest))
      const a = half[kind]
      return {
        body: [fundsTable(RV.data), h('div', { class: 'halves' }, kinds.map((k) => one(half[k])),
          kind === 'income' && h('section', { class: 'half' },
            field(t('return.reason'), h('textarea', { id: 'return-reason', class: 'need', rows: 5, maxlength: 1000, value: a.reason, oninput: (e) => { a.reason = e.target.value; touch(a) } }), { need: true }),
            h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'reinvested', checked: a.reinvested, onchange: (e) => { a.reinvested = e.target.checked; touch(a) } }), t('return.reinvested'))))],
        foot: [h('span', { class: 'gap' }), btn(t('act.close'), () => d.close()), btn(t('act.save'), save, 'main', { id: 'dialog-ok' })],
      }
    },
  })
  for (const a of all()) if (a.need) byRatio(a, false)
}

// ---------- 5. what goes back ----------
function backPart(r) {
  const b = r.back, ways = ['simple', 'ratio']
  const pick = (m) => { if (m !== b.method || !b.chosen) setReview({ method: m }) }
  const choice = (m) => {
    const other = b[ways.find((x) => x !== m)].total, less = m === b.method && b[m].total != null && other > b[m].total ? other - b[m].total : 0
    return h('button', { class: 'choice', id: `method-${m}`, type: 'button', role: 'radio', 'aria-checked': m === b.method, tabindex: m === b.method ? 0 : -1, onclick: () => pick(m) },
      h('i', { class: 'radio' }), h('span', {}, t(`review.${m}`), ' ', m === b.suggested && h('span', { class: 'tag' }, t('word.suggested'))), h('b', { class: 'num' }, won(b[m].total)),
      h('span', { class: 'sub' }, t(`review.${m}_note`), less > 0 && h('span', { class: 'warnt' }, ' ', t('review.method_less', { amount: won(less) }))))
  }
  const cell = (n) => (n == null ? h('td', { class: 'num warnt' }, t('review.undecided')) : tdWon(n))
  const plain = (label, value, cls) => h('tr', { class: cls }, h('th', { scope: 'row', colspan: 3 }, label), value)
  return section('back', t('review.back'), t('word.unit'),
    h('div', { class: 'choices', role: 'radiogroup', 'aria-label': t('review.back'), onkeydown: (e) => {
      if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(e.key)) return
      e.preventDefault()
      const m = ways.find((x) => x !== e.target.closest('.choice')?.id.slice(7))
      byId(`method-${m}`).focus()
      pick(m)
    } }, ways.map(choice)),
    h('p', { class: 'sub under-choices' }, t('review.method_note')),
    wide(h('table', {}, h('thead', {}, h('tr', {}, th(t('review.item'), false), th(fundName(1)), th(fundName(2)), th(t('word.sum')))),
      h('tbody', {}, b.rows.map((x) => h('tr', {}, h('th', { scope: 'row' }, t(`review.${x.key}`)), (x.amount ? [...x.amount, sum(x.amount)] : [null, null, null]).map(cell))),
        h('tr', { class: 'total' }, h('th', { scope: 'row' }, t('review.back')), (b.total ?? [null, null]).map(cell), cell(b.sum)),
        plain(t('review.returned'), tdWon(b.returned), 'after'),
        plain(t('review.to_return'), b.left != null && b.left < 0 ? h('td', { class: 'num warnt' }, t('review.too_much', { amount: won(-b.left) })) : cell(b.left), 'after last')))),
    h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'floor10', checked: r.floor10, onchange: async (e) => { if (!await setReview({ floor10: e.target.checked })) repaint() } }), t('review.floor10')),
    h('ul', { class: 'notes' }, [b.own_part > 0 && t('review.own_part', { amount: won(b.own_part) }), P().due && t('review.due', { date: longDay(P().due) }), b.audit && t('review.audit'), t('review.no_send')].filter(Boolean).map((x) => h('li', {}, x))))
}

// ---------- 6. before it is closed ----------
const checksPart = (r) => section('checks', t('review.checks'), null, r.checks.length
  ? h('div', { class: 'tbl todo-list' }, r.checks.map((c) => h('button', { type: 'button', 'data-id': c.key, onclick: () => goTo(c.to) }, h('span', { class: 'n' }, c.n != null ? comma(c.n) : c.amount != null ? t('word.won', { n: won(c.amount) }) : '!'), h('span', { class: 'words' }, t(c.key)), svg('right'))))
  : h('p', { class: 'all-good' }, svg('check'), t('check.none')))

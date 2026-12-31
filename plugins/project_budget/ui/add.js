// Putting things in: reading what is pasted, checking it, and writing one by hand. Also search.
const TEXT_MAX = 20000, FILE_MAX = 5 * 1024 * 1024, ONE_MAX = 999999999999 * 100
/** What was pasted outlives the window: the words stay, and what is being read goes on. `turn` drops a late answer. */
const PASTE = { kind: 'auto', text: '', file: null, sheet: null, columns: null, stage: 'text', turn: 0, note: null, res: null, rows: [], heads: [], open: -1, touched: false, later: false }
/** The open window: which way, what is being written, and what the lists of its fields offer. */
let ADD = null

function openAdd({ kind = 'auto', way = 'paste', row = null, text = null } = {}) {
  if (ADD) return
  if (row) way = 'write'
  if (way === 'write' && kind === 'auto') kind = 'spend'
  if (text != null) Object.assign(PASTE, { text, file: null, stage: 'text' })
  if (way === 'paste' && PASTE.stage !== 'text') kind = PASTE.kind
  PASTE.later = false
  const me = ADD = { kind, way, id: row?.id ?? null, v: blankEntry(kind, row), touched: false, busy: false, shown: null, wants: '', hint: null, orders: [], left: {}, bad: null }
  const win = openDialog({
    title: () => t(me.id ? `add.edit_${kind}` : 'add.title'), width: 720,
    dirty: () => me.way === 'write' ? me.touched : PASTE.stage === 'check' && PASTE.touched,
    enter: () => me.way === 'write' ? saveEntry() : PASTE.stage === 'check' ? (PASTE.open >= 0 ? openCheck(-1) : saveCheck()) : PASTE.stage !== 'reading' && readPasted(),
    closed: () => { ADD = null; if (PASTE.stage !== 'reading') PASTE.stage = 'text'; drawLater() },
    draw: (redraw, close) => { Object.assign(me, { redraw, close }); return me.way === 'write' ? drawWrite() : drawPaste() },
    still: me.id && (() => isThere(kind, me.id)),
    retell: () => { win.box.dataset.drop = t('add.drop') },
  })
  win.box.classList.add('adding')
  win.box.dataset.drop = t('add.drop')
  drawLater()
  loadOrders()
  wantEffect(0)
}

function kindSeg() {
  if (ADD.id) return null
  return seg(t('add.kind'), ['auto', 'spend', 'order', 'change', 'budget'].map((k) => [k, t(`add.${k}`), `kind-${k}`]), ADD.kind, async (kind) => {
    if (ADD.way === 'paste') {
      if (PASTE.stage === 'check' && PASTE.touched && !await confirmAsk(t('add.discard_title'), t('add.discard_body'), t('do.discard'), true) || !ADD) return
      stopReading()
    } else if (kind === 'auto') ADD.way = 'paste'
    else if (!(isEntry(kind) && isEntry(ADD.kind))) { ADD.v = blankEntry(kind, { project: ADD.v?.project }); ADD.touched = false }
    if (kind === 'order' && ADD.v) Object.assign(ADD.v, { order: null, order_what: null, refund: false })
    ADD.kind = kind
    ADD.redraw()
    wantEffect(0)
  })
}
const waySeg = () => !ADD.id && h('div', { class: 'ways' }, seg(t('add.way'), [['paste', t('add.paste'), 'way-paste'], ['write', t('add.write'), 'way-write']], ADD.way, (way) => {
  ADD.way = way
  if (way === 'write' && ADD.kind === 'auto') ADD.kind = 'spend'
  if (way === 'write') ADD.v ??= blankEntry(ADD.kind)
  ADD.redraw()
  wantEffect(0)
}))
const isEntry = (kind) => kind === 'spend' || kind === 'order'

// ---------- the fields of one spend or order: the window and the rows of the check share them ----------
function blankEntry(kind, row) {
  const project = row?.project ?? (U.project || (S.projects.length === 1 ? S.projects[0].id : null))
  if (kind === 'change') return { id: row?.id ?? null, rev: row?.rev ?? null, project, year: row?.year ?? S.year, kind: row?.kind ?? 'adjust', title: row?.title ?? '', reason: row?.reason ?? '', hint_on: row?.hint_on || null, lines: changeLines(row) }
  return { day: S.today, account: null, fund: null, amount: 0, what: '', vendor: '', refund: false, order: null, order_what: null, no: '', ...row, project }
}
function projectField(value, onpick, { id = 'f-project', disabled, bad } = {}) {
  const make = async () => { const made = await openNaming('project'); if (made) onpick(made) }
  if (!S.projects.length) return h('button', { type: 'button', class: 'in pickf none', id, onclick: make }, one(t('top.new_project')), svg('plus', 13))
  return pickField({ id, disabled, bad, label: t('field.project'), text: projectOf(value)?.name, empty: t('field.pick_project'), search: S.projects.length > 8 ? t('do.find') : null,
    items: () => [...projectItems(value), { label: t('top.new_project'), value: 'new' }], onpick: (v) => v === 'new' ? make() : onpick(v) })
}
/** `sides`: 'out', or 'both' where income can be put in too. What is left in the year of `at` stands beside each name. */
function accountField(value, onpick, { id = 'f-account', disabled, bad, sides = 'out', at, empty = t('field.pick_account') }) {
  loadLeft(at)
  const left = (a) => { const all = ADD?.left[leftKey(at)]; return !all?.done ? null : at.fund ? all[a]?.funds[at.fund]?.left ?? 0 : all[a]?.left ?? 0 }
  const list = (side) => accountItems(value, { side }).map((i) => ({ ...i, sub: i.head || side === 'in' || left(i.value) == null ? null : money(left(i.value)) }))
  return pickField({ id, disabled, bad, label: t('field.account'), text: accountOf(value)?.name, empty, search: S.accounts.length > 8 ? t('field.search_account') : null,
    items: () => !S.accounts.length ? [{ label: t('budget.starter'), value: 'starter' }] : sides === 'out' ? list('out') : [{ label: t('budget.out'), head: true }, ...list('out').map((i) => ({ ...i, indent: i.indent + 1 })), { label: t('budget.in'), head: true }, ...list('in').map((i) => ({ ...i, indent: i.indent + 1 }))],
    onpick: async (v) => { if (v !== 'starter') return onpick(v); if (await commit('accounts.starter', {})) ADD?.redraw() } })
}
const fundField = (value, onpick, { id = 'f-fund', disabled, bad } = {}) => pickField({ id, disabled, bad, label: t('field.fund'), text: fundOf(value)?.name, empty: t('field.pick_fund'), items: () => fundItems(value), onpick })
const textField = (id, value, max, type, extra = {}) => h('input', { class: 'in', id, maxlength: max, value: value ?? '', autocomplete: 'off', oninput: (e) => type(e.target.value), ...extra })
const orderChoices = (v) => ADD.orders.filter((o) => o.status === 'open' || o.id === v.order || (v.refund && o.status === 'closed'))
function orderField(v, set) {
  return pickField({ id: 'f-order', label: t('field.order'), text: v.order ? v.order_what || ADD.orders.find((o) => o.id === v.order)?.vendor || t('add.order') : null, empty: t('field.order_none'), search: ADD.orders.length > 8 ? t('do.find') : null,
    items: () => [{ label: t('field.order_none'), value: null, on: !v.order }, ...orderChoices(v).map((o) => ({ label: [o.what, o.vendor].filter(Boolean).join(' · ') || t('add.order'), sub: money(o.left), value: o.id, on: o.id === v.order }))],
    onpick: (id) => {
      const o = ADD.orders.find((x) => x.id === id)
      set(o ? { order: id, order_what: o.what, project: o.project, account: o.account, fund: o.fund, vendor: v.vendor || o.vendor, what: v.what || o.what, amount: v.amount || o.left } : { order: null, order_what: null })
    } })
}
/** `set` draws again, `type` only keeps the value: a field that is being written in is never replaced. */
function entryFields(v, kind, { set, type, bad }) {
  const follows = kind === 'spend' && !!v.order
  return [
    field(t('field.day'), h('input', { type: 'date', class: 'in', id: 'f-day', value: v.day ?? '', 'aria-invalid': bad === 'day' ? 'true' : null, oninput: (e) => { type({ day: e.target.value || null }); loadLeft(v) } })),
    field(t('field.project'), projectField(v.project, (project) => set({ project }), { disabled: follows, bad: bad === 'project' })),
    kind === 'spend' ? field(t('field.order'), orderField(v, set)) : field(t('field.order_no'), textField('f-no', v.no, 60, (no) => type({ no }), { placeholder: t('field.optional') })),
    field(t('field.account'), accountField(v.account, (account) => set({ account }), { disabled: follows, bad: bad === 'account', at: v })),
    field(t('field.fund'), fundField(v.fund, (fund) => set({ fund }), { disabled: follows, bad: bad === 'fund' })),
    field(t('field.amount'), moneyInput(v.amount || 0, (amount) => type({ amount }), { id: 'f-amount', 'aria-label': t('field.amount'), 'aria-invalid': bad === 'amount' ? 'true' : null })),
    field(t(kind === 'spend' ? 'field.what' : 'field.content'), textField('f-what', v.what, 200, (what) => type({ what })), 'w3'),
    field(t('field.vendor'), textField('f-vendor', v.vendor, 60, (vendor) => type({ vendor })), 'w3'),
  ]
}
/** The first thing that is missing, as the name of its text in `error`. */
const missing = (v) => !v.day ? 'day' : !v.project ? 'project' : !v.account ? 'account' : !v.fund ? 'fund' : !(v.amount > 0) ? 'amount' : v.amount > ONE_MAX ? 'amount_max' : null

async function loadOrders() {
  const me = ADD, year = S.year
  if (!S.projects.length) return
  const ask = (y, done) => call('orders', { project: 0, year: y, done }).then((r) => r.rows, () => [])
  const all = (await Promise.all([ask(year, false), ask(year, true), ask(year - 1, false)])).flat()
  me.orders = [...new Map(all.map((o) => [o.id, o])).values()]
}
/** The budget year a row falls in: the one of its day, or the one it was made for. */
const yearOf = ({ day, project, year }) => day ? Number(day.slice(0, 4)) - (Number(day.slice(5, 7)) < (projectOf(project)?.start ?? 1) ? 1 : 0) : year ?? S.year
const leftKey = (at) => `${at.project}/${yearOf(at)}`
async function loadLeft(at) {
  const me = ADD, key = leftKey(at)
  if (!me || !at.project || me.left[key]) return
  me.left[key] = {}
  const r = await call('report', { project: at.project, year: yearOf(at), by: 'account', short: false }).catch(() => null)
  if (r) me.left[key] = { ...Object.fromEntries(r.rows.map((x) => [x.account, x])), done: true }
  else delete me.left[key]
}

// ---------- writing one ----------
function setEntry(more) {
  Object.assign(ADD.v, more)
  ADD.touched = true
  ADD.bad = null
  ADD.redraw()
  wantEffect(0)
}
function typeEntry(more) {
  Object.assign(ADD.v, more)
  ADD.touched = true
  wantEffect(180)
  if ('vendor' in more) wantHint()
}
function drawWrite() {
  if (ADD.kind === 'budget') return { head: kindSeg(), body: [waySeg(), h('div', { class: 'empty short' }, svg('tune', 26), h('p', {}, t('add.budget_write')), btn(t('add.budget_go'), async () => { ADD.close(); await go('budget') }, 'act', { id: 'budget-go' }))] }
  if (ADD.kind === 'change') return drawChange()
  const { v, kind } = ADD
  return {
    head: kindSeg(),
    body: [waySeg(), h('div', { class: 'fields' }, entryFields(v, kind, { set: setEntry, type: typeEntry, bad: ADD.bad }), effectBox()), h('div', { class: 'below' }, h('div', { id: 'same' }, sameAsLast()), tips())],
    foot: [ADD.id && btn([svg('trash', 14), t('do.delete')], deleteEntry, 'quiet', { id: 'entry-delete' }),
      kind === 'spend' && h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'f-refund', checked: v.refund, onchange: (e) => setEntry({ refund: e.target.checked }) }), t('field.refund')),
      h('span', { class: 'gap' }), btn(t('do.cancel'), () => cancelAdd(), 'quiet'), saveBtn()],
  }
}
const cancelAdd = () => byId('dialog-close')?.click()
const isShort = () => ADD.shown?.before != null && ADD.shown.after < 0
const saveBtn = () => btn(t(isShort() ? 'do.save_short' : 'do.save'), saveEntry, isShort() ? 'warn' : 'act', { id: 'save', disabled: ADD.busy })
function effectBox() {
  const p = ADD.shown, num = (v) => h('span', { class: v < 0 ? 'neg' : null }, money(v))
  if (p?.before == null) return h('div', { class: 'effect', id: 'effect' }, h('span', {}, t('money.left')), h('span', { class: 'gap' }), h('span', { class: 'hint' }, t('ask.pick')))
  return h('div', { class: 'effect' + (p.after < 0 ? ' bad' : ''), id: 'effect' }, h('span', {}, t('money.left')), h('span', { class: 'gap' }), num(p.before), svg('right', 14), h('b', {}, num(p.after)))
}
function tips() {
  const { v, kind, shown: p } = ADD
  const old = p?.year_of_order != null && yearOf(v) !== p.year_of_order
  const list = [
    isShort() && ['bad', t('add.new_short', { amount: money(-p.after) })],
    p?.over_order > 0 && ['bad', t('orders.over', { amount: money(p.over_order) })],
    kind === 'spend' && v.order && ['', t('orders.follows')],
    p?.moves_pays > 0 && ['', t('orders.moves_pays', { n: p.moves_pays })],
    old ? ['', t('orders.year', { year: String(p.year_of_order) })] : p?.out_of_year && ['', t('add.out_of_year', { year: String(p.year) })],
    p?.future && ['', t('add.future')],
  ].filter(Boolean)
  return h('ul', { class: 'tips', id: 'tips' }, list.map(([cls, text]) => h('li', { class: cls }, text)))
}
let effectTimer, hintTimer
/** What would be left, asked again whenever something that changes it changes. */
function wantEffect(ms) {
  if (!ADD || ADD.way !== 'write' || !isEntry(ADD.kind)) return
  const me = ADD, { v, kind } = me
  const args = { kind, id: me.id, day: v.day || null, project: v.project, account: v.account, fund: v.fund, amount: v.amount > 0 && v.amount <= ONE_MAX ? v.amount : 0, refund: !!v.refund, order: kind === 'spend' ? v.order : null, seen_year: S.year }
  const key = JSON.stringify(args)
  // The question already on its way is the same one, so its timer stays.
  if (me.wants === key) return
  clearTimeout(effectTimer)
  me.wants = key
  const show = (r) => {
    if (ADD !== me || me.wants !== key) return
    me.shown = r
    byId('effect')?.replaceWith(effectBox())
    byId('tips')?.replaceWith(tips())
    if (me.way === 'write' && isEntry(me.kind)) byId('save')?.replaceWith(saveBtn())
  }
  if (!v.day || !v.project) return show(null)
  effectTimer = setTimeout(() => call('preview', args).then(show, () => show(null)), ms)
}
function wantHint() {
  clearTimeout(hintTimer)
  const me = ADD, name = me.v.vendor.trim()
  const show = (r) => { if (ADD !== me || me.v.vendor?.trim() !== name) return; me.hint = r; byId('same')?.replaceChildren(...[sameAsLast()].filter(Boolean)) }
  if (!name) return show(null)
  hintTimer = setTimeout(() => call('vendor', { name, project: me.v.project || 0 }).then(show, () => show(null)), 260)
}
function sameAsLast() {
  const { v, hint: r } = ADD
  if (!r || v.order || !accountOf(r.account) || (r.project === v.project && r.account === v.account && r.fund === v.fund)) return null
  return link(t('add.vendor_hint', { cell: cellName(r) }), () => setEntry({ project: r.project, account: r.account, fund: r.fund }), { id: 'vendor-hint' })
}
const refuse = (key) => { say(t(`error.${key}`), { error: true }); return null }
async function saveEntry() {
  if (ADD.busy || ADD.kind === 'budget') return
  if (ADD.kind === 'change') return saveChange()
  const me = ADD, { v, kind } = me, need = missing(v)
  if (need) {
    me.bad = need === 'amount_max' ? 'amount' : need
    me.redraw()
    byId(`f-${me.bad}`)?.focus()
    return refuse(need)
  }
  const args = { ...(me.id && { id: me.id, rev: v.rev }), day: v.day, project: v.project, account: v.account, fund: v.fund, amount: v.amount, what: v.what.trim(), vendor: v.vendor.trim(), over_ok: isShort() }
  Object.assign(args, kind === 'spend' ? { refund: !!v.refund, order: v.order ?? null } : { no: (v.no ?? '').trim() })
  const row = (x) => [day(x.day), cellName(x), money(x.amount), x.what, x.vendor]
  await saving(me, `${kind}.save`, args, {
    said: t(`add.saved_${kind}`),
    versus: (now) => { const a = row(now), b = row(args); return ['field.day', 'field.cell', 'field.amount', kind === 'spend' ? 'field.what' : 'field.content', 'field.vendor'].map((k, n) => [t(k), a[n], b[n]]) },
  })
}
async function saving(me, method, args, how) {
  me.busy = true
  byId('save')?.setAttribute('disabled', '')
  const r = await commit(method, args, { ...how, onNow: (now) => takeNow(me, now) })
  me.busy = false
  if (ADD !== me) return
  if (r && !r.stop) return me.close()
  me.redraw()
}
/** The person chose what is there now: it takes the place of what was written. */
async function takeNow(me, now) {
  me.v = blankEntry(me.kind, me.kind === 'change' ? now.lines ? now : await call('change', { id: now.id }) : now)
  me.touched = false
  if (ADD !== me) return
  me.redraw()
  wantEffect(0)
}
async function deleteEntry() {
  const { kind, id, v, close } = ADD
  if (kind === 'order' && v.pays) return say(t('orders.has_pays'), { error: true, ms: 6000 })
  if (sideNow?.key === `${kind}-${id}`) closeSide()
  if (await removeOne(kind, { id })) close()
}

// ---------- writing a change ----------
/** A change keeps signed lines. Moving is written as from, to and how much, so its lines are paired here and taken apart again. */
function changeLines(row) {
  if (row?.kind !== 'move') return row?.lines?.length ? row.lines.map(({ account, fund, amount }) => ({ account, fund, amount })) : [{ account: null, fund: null, amount: 0 }]
  const out = []
  for (const fund of new Set((row.lines ?? []).map((l) => l.fund))) {
    const part = (sign) => row.lines.filter((l) => l.fund === fund && l.amount * sign > 0).map((l) => ({ account: l.account, amount: Math.abs(l.amount) }))
    const from = part(-1), to = part(1)
    while (from.length || to.length) {
      const amount = Math.min(from[0]?.amount ?? Infinity, to[0]?.amount ?? Infinity)
      out.push({ account: from[0]?.account ?? null, to: to[0]?.account ?? null, fund, amount })
      for (const list of [from, to]) if (list.length && !(list[0].amount -= amount)) list.shift()
    }
  }
  return out.length ? out : [{ account: null, to: null, fund: null, amount: 0 }]
}
function signedLines(v) {
  const sums = new Map()
  const put = (account, fund, amount) => account && amount && sums.set(`${account}-${fund}`, { account, fund, amount: (sums.get(`${account}-${fund}`)?.amount ?? 0) + amount })
  for (const l of v.lines) {
    if (v.kind === 'adjust') { put(l.account, l.fund, l.amount); continue }
    put(l.account, l.fund, -l.amount)
    put(l.to, l.fund, l.amount)
  }
  return [...sums.values()].filter((l) => l.amount)
}
const byFund = (lines) => [...new Set(lines.map((l) => l.fund))].filter(Boolean).map((fund) => ({ fund, sum: lines.filter((l) => l.fund === fund).reduce((n, l) => n + (l.amount || 0), 0) }))
/** Each fund and what does not match yet, in one word a person can act on. */
const offText = ({ fund, sum }) => sum > 0 ? `${fundOf(fund)?.name} ${t('money.short_by', { amount: money(sum) })}` : t('changes.off', { fund: fundOf(fund)?.name, amount: money(-sum) })
function balanceBox() {
  const { v } = ADD, lines = signedLines(v)
  if (v.kind === 'move') {
    const funds = byFund(lines), off = funds.filter((f) => f.sum)
    return h('div', { class: 'effect stackable' + (off.length ? ' bad' : ''), id: 'effect' }, !funds.length ? h('span', { class: 'hint' }, t('changes.balance_hint')) : off.length ? off.map((f) => h('b', { class: 'neg plain' }, offText(f))) : [svg('check', 15), h('span', {}, t('changes.balance')), h('span', { class: 'gap' }), h('b', {}, money(lines.reduce((n, l) => n + Math.max(0, l.amount), 0)))])
  }
  const sum = (side) => lines.filter((l) => accountOf(l.account)?.side === side).reduce((n, l) => n + l.amount, 0)
  const into = sum('in')
  return h('div', { class: 'effect', id: 'effect' }, h('span', {}, t('money.total')), h('span', { class: 'gap' }), into !== 0 && [h('span', {}, `${t('budget.in')} `, h('b', { class: 'plain' }, cash(into, { sign: true }))), h('span', {}, t('budget.out'))], h('b', {}, cash(sum('out'), { sign: true })))
}
const canSaveChange = () => ADD.v.kind === 'adjust' || byFund(signedLines(ADD.v)).every((f) => !f.sum)
const changeSaveBtn = () => btn(t('do.save'), saveEntry, 'act', { id: 'save', disabled: ADD.busy || !canSaveChange() })
function typeChange(line, more) {
  Object.assign(line, more)
  ADD.touched = true
  byId('effect').replaceWith(balanceBox())
  byId('save').replaceWith(changeSaveBtn())
}
function drawChange() {
  const { v, bad } = ADD, move = v.kind === 'move'
  const set = (o, more) => { Object.assign(o, more); ADD.touched = true; ADD.bad = null; ADD.redraw() }
  const name = (key, n) => n ? `f-${key}-${n}` : `f-${key}`
  return {
    head: kindSeg(),
    body: [
      h('div', { class: 'ways' }, waySeg() || null, seg(t('changes.kind'), [['adjust', t('changes.adjust'), 'change-adjust'], ['move', t('changes.move'), 'change-move']], v.kind, (kind) => { const lines = signedLines(v); set(v, { kind, lines: changeLines({ kind, lines }) }) })),
      h('div', { class: 'fields' },
        field(t('field.project'), projectField(v.project, (project) => set(v, { project }), { bad: bad === 'project' })),
        field(t('field.title'), textField('f-title', v.title, 60, (title) => { v.title = title; ADD.touched = true }, { 'aria-invalid': bad === 'title' ? 'true' : null }), 'w4'),
        field(t('field.reason'), h('textarea', { class: 'in two', id: 'f-reason', maxlength: 500, value: v.reason, placeholder: t('field.optional'), oninput: (e) => { v.reason = e.target.value; ADD.touched = true } }), 'w6')),
      h('div', { class: `lines ${v.kind}` },
        h('span', { class: 'hint' }, t(move ? 'changes.from' : 'field.account')), move && h('span', { class: 'hint' }, t('changes.to')), h('span', { class: 'hint' }, t('field.fund')), h('span', { class: 'hint num' }, t('field.amount')), h('span', {}),
        v.lines.map((l, n) => [
          accountField(l.account, (account) => set(l, { account }), { id: name('account', n), sides: move ? 'out' : 'both', at: { project: v.project, year: v.year, fund: l.fund }, bad: bad === `account-${n}` }),
          move && accountField(l.to, (to) => set(l, { to }), { id: name('to', n), at: { project: v.project, year: v.year, fund: l.fund }, bad: bad === `account-${n}` }),
          fundField(l.fund, (fund) => set(l, { fund }), { id: name('fund', n), bad: bad === `fund-${n}` }),
          moneyInput(l.amount || 0, (amount) => typeChange(l, { amount }), { id: name('amount', n), 'aria-label': t('field.amount'), 'aria-invalid': bad === `amount-${n}` ? 'true' : null }),
          icoBtn('x', t('changes.line_delete'), () => set(v, { lines: v.lines.length > 1 ? v.lines.filter((x) => x !== l) : changeLines({ kind: v.kind }) }), { class: 'icon tiny' }),
        ])),
      h('div', { class: 'under' }, btn([svg('plus', 13), t('changes.line_add')], () => { set(v, { lines: [...v.lines, { account: null, to: null, fund: v.lines.at(-1)?.fund ?? null, amount: 0 }] }); byId(name('account', v.lines.length - 1))?.focus() }, 'small quiet', { id: 'line-add', disabled: v.lines.length >= 100 }), !move && h('span', { class: 'hint' }, t('changes.amount_hint'))),
      balanceBox(),
    ],
    foot: [ADD.id && btn([svg('trash', 14), t('do.delete')], deleteEntry, 'quiet', { id: 'entry-delete' }), h('span', { class: 'gap' }), btn(t('do.cancel'), () => cancelAdd(), 'quiet'), changeSaveBtn()],
  }
}
async function saveChange() {
  const me = ADD, { v } = me
  const wrong = (key, bad) => { me.bad = bad; me.redraw(); return refuse(key) }
  if (!v.project) return wrong('project', 'project')
  if (!v.title.trim()) return wrong('title', 'title')
  for (const [n, l] of v.lines.entries()) {
    if (!l.account && !l.to && !l.amount) continue
    if (!l.account && !l.to) return wrong('account', `account-${n}`)
    if (!l.fund) return wrong('fund', `fund-${n}`)
    if (!l.amount || (v.kind === 'move' && l.amount < 0)) return wrong('amount', `amount-${n}`)
    if (Math.abs(l.amount) > ONE_MAX) return wrong('amount_max', `amount-${n}`)
  }
  const lines = signedLines(v)
  if (!lines.length) return refuse('lines')
  if (!canSaveChange()) return refuse('unbalanced')
  const args = { ...(me.id && { id: me.id, rev: v.rev }), project: v.project, year: v.year, kind: v.kind, title: v.title.trim(), reason: v.reason.trim(), hint_on: v.hint_on, lines }
  await saving(me, 'change.save', args, {
    said: t('add.saved_change'),
    versus: (now) => [[t('field.title'), now.title, args.title], [t('field.reason'), now.reason, args.reason], [t('changes.up_down'), `${signed(now.up)} / ${money(now.down)}`, `${signed(lines.reduce((n, l) => n + (accountOf(l.account)?.side === 'out' ? Math.max(0, l.amount) : 0), 0))} / ${money(lines.reduce((n, l) => n + (accountOf(l.account)?.side === 'out' ? Math.min(0, l.amount) : 0), 0))}`]],
  })
}

// ---------- pasting ----------
const softNote = (text, bad = false) => h('div', { class: 'note' + (bad ? '' : ' soft') }, svg('warn', 15), h('span', {}, text))
function drawPaste() {
  const p = PASTE
  if (p.stage === 'check') return drawCheck()
  if (p.stage === 'sheet') return { head: kindSeg(), body: [h('p', { class: 'ask-line' }, t('add.sheet')), h('div', { class: 'sheets' }, p.res.sheets.map((s) => btn(one(s), () => readPasted({ sheet: s }))))], foot: [backBtn()] }
  if (p.stage === 'columns') return drawColumns()
  const reading = p.stage === 'reading'
  const file = h('input', { type: 'file', id: 'file', hidden: true, accept: '.xlsx,.xls,.csv,.tsv', onchange: () => { takeFile(file.files[0]); file.value = '' } })
  return {
    head: kindSeg(),
    body: [
      waySeg(),
      p.file ? h('div', { class: 'filecard' }, svg('file', 20), one(p.file.name), h('span', { class: 'gap' }), !reading && btn(t('add.file_drop'), () => { Object.assign(p, { file: null, note: null }); ADD.redraw() }, 'small quiet'))
        : h('textarea', { class: 'in', id: 'text', 'aria-label': t('add.text'), placeholder: t(`add.ph_${ADD.kind}`), value: p.text, readOnly: reading, 'data-focus': true,
          oninput: (e) => { p.text = e.target.value },
          onpaste: (e) => { const f = e.clipboardData?.files?.[0]; if (f && !e.clipboardData.getData('text')) { e.preventDefault(); takeFile(f) } },
          onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); readPasted() } } }),
      reading ? h('div', { class: 'working' }, spin(), h('div', { class: 'fill' }, h('b', { id: 'reading-now' }, readingText()), h('div', { class: 'hint' }, t('add.reading_bg'))), btn(t('do.stop'), () => { stopReading(); ADD.redraw() }, 'small', { id: 'read-stop' }))
        : [p.note && softNote(p.note.text(), p.note.bad), h('p', { class: 'hint', style: 'margin-top:8px' }, `${t('add.file_hint')} · ${t(S.ai ? 'add.sent' : 'add.not_sent')}`)],
      file,
    ],
    foot: [btn(t('add.file'), () => file.click(), '', { id: 'file-pick', disabled: reading }), h('span', { class: 'gap' }), btn(t('add.read'), () => readPasted(), 'act', { id: 'read', disabled: reading })],
  }
}
const backBtn = () => btn(t('do.back'), () => { PASTE.stage = 'text'; ADD.redraw() }, 'quiet', { id: 'read-back' })
const readingText = () => t(PASTE.slow && S.ai && ['auto', 'spend', 'order'].includes(PASTE.kind) ? 'add.reading_pick' : 'add.reading')
function noteText(key, bad = true) { PASTE.note = { text: () => t(key), bad }; ADD?.redraw() }
async function takeFile(file) {
  if (!file || !ADD || PASTE.stage !== 'text') return
  if (!/\.(xlsx|xls|csv|tsv)$/i.test(file.name)) return noteText('error.file_kind')
  if (file.size > FILE_MAX) return noteText('error.file_big')
  if (!file.size) return noteText('error.file_empty')
  try {
    const url = await new Promise((done, fail) => { const r = new FileReader(); r.onload = () => done(r.result); r.onerror = () => fail(r.error); r.readAsDataURL(file) })
    Object.assign(PASTE, { file: { name: file.name, b64: url.slice(url.indexOf(',') + 1) }, sheet: null, columns: null, note: null, stage: 'text' })
    ADD?.redraw()
  } catch { noteText('error.file_bad') }
}
function stopReading() {
  PASTE.turn++
  clearTimeout(PASTE.timer)
  Object.assign(PASTE, { stage: 'text', later: false, touched: false })
  drawLater()
}
/** `more`: the sheet or the columns the person picked for the same file. */
async function readPasted(more = {}) {
  const p = PASTE
  if (p.stage === 'reading') return
  if (!p.file && !p.text.trim()) return noteText('error.nothing')
  if (!p.file && p.text.length > TEXT_MAX) return noteText('error.too_long')
  if (!more.sheet && !more.columns) Object.assign(p, { sheet: null, columns: null })
  Object.assign(p, more, { kind: ADD.kind, stage: 'reading', note: null, slow: false })
  const turn = ++p.turn
  p.timer = setTimeout(() => { p.slow = true; const el = byId('reading-now'); if (el && turn === p.turn) el.textContent = readingText() }, 2500)
  ADD.redraw()
  let r = null
  try { r = await call('read', { kind: p.kind, ...(p.file ? { file: p.file, sheet: p.sheet, columns: p.columns } : { text: p.text, columns: p.columns }), project: S.project, year: S.year }) } catch (e) { if (turn === p.turn) p.note = { text: () => errorText(e), bad: true } }
  if (turn !== p.turn) return
  clearTimeout(p.timer)
  p.stage = 'text'
  if (r?.need) Object.assign(p, { stage: r.need, res: r, columns: r.need === 'columns' ? { ...r.guess } : null })
  else if (r && !r.rows?.length) p.note = { text: () => t('check.none'), bad: false }
  else if (r) Object.assign(p, { stage: 'check', res: r, rows: r.rows.map((x) => ({ ...x, check: x.check ?? [], path: x.path ?? [] })), heads: (r.heads ?? []).map((x) => ({ ...x })), open: -1, touched: false, failed: null })
  if (ADD?.way === 'paste') { ADD.kind = p.kind; ADD.redraw() } else { p.later = true; drawLater() }
}
/** The window was closed while it reads: a line at the corner says so, and brings it back. */
function drawLater() {
  byId('later')?.remove()
  const p = PASTE, reading = p.stage === 'reading'
  if (ADD?.way === 'paste' || !(reading || p.later)) return
  const open = () => openAdd({ kind: p.kind, way: 'paste' })
  byId('app').append(h('div', { class: 'later', id: 'later', role: 'status' }, reading ? spin() : svg(p.stage === 'check' ? 'check' : 'warn', 15),
    h('span', {}, reading ? t('add.reading') : p.stage === 'check' ? t('add.read_done', { n: p.rows.length }) : p.note?.text() ?? t('add.read_ask')),
    btn(t('do.open'), open, 'small', { id: 'later-open' }), reading ? btn(t('do.stop'), stopReading, 'small quiet', { id: 'later-stop' }) : icoBtn('x', t('do.close'), stopReading)))
}
const COLUMNS = { day: 'field.day', amount: 'field.amount', vendor: 'field.vendor', what: 'field.what', account: 'field.account', fund: 'field.fund', project: 'field.project', no: 'field.order_no', refund: 'spends.refund' }
const COLUMNS_OF = { budget: ['account', 'fund', 'amount', 'project'], change: ['account', 'fund', 'amount', 'project', 'what'], spend: ['day', 'amount', 'vendor', 'what', 'account', 'fund', 'project', 'refund'], order: ['day', 'amount', 'vendor', 'what', 'account', 'fund', 'project', 'no'] }
function drawColumns() {
  const { res, columns } = PASTE, names = COLUMNS_OF[res.kind] ?? Object.keys(COLUMNS)
  const width = Math.max(res.head.length, ...res.sample.map((r) => r.length))
  const pick = (n) => select(Object.keys(columns).find((k) => columns[k] === n) ?? '', [['', t('add.col_none')], ...names.map((k) => [k, t(COLUMNS[k])])], (k) => {
    for (const x of Object.keys(columns)) if (columns[x] === n || x === k) delete columns[x]
    if (k) columns[k] = n
    ADD.redraw()
  }, { class: 'in', id: `col-${n}`, 'aria-label': res.head[n] || `${n + 1}` })
  return {
    head: kindSeg(),
    body: [h('p', { class: 'ask-line' }, t('add.columns')), h('div', { class: 'wide' }, h('table', { class: 'columns', style: `width:max(100%, ${width * 132}px)` },
      h('thead', {}, h('tr', {}, Array.from({ length: width }, (_, n) => h('th', {}, pick(n)))), h('tr', {}, Array.from({ length: width }, (_, n) => h('th', {}, one(String(res.head[n] ?? '')))))),
      h('tbody', {}, res.sample.map((r) => h('tr', {}, Array.from({ length: width }, (_, n) => h('td', {}, one(String(r[n] ?? '')))))))))],
    foot: [backBtn(), h('span', { class: 'gap' }), btn(t('add.read'), () => readPasted({ columns: { ...columns } }), 'act', { id: 'read', disabled: columns.amount == null })],
  }
}

// ---------- the check ----------
/** What keeps a row from being saved, as the key of its text. */
function needOf(r) {
  const head = r.kind === 'change' ? PASTE.heads[r.head] : null
  if (!(head ? head.project : r.project)) return 'check.need_project'
  if (!r.account && !(r.kind === 'budget' && r.path.length)) return 'check.need_cell'
  if (!r.fund && !(r.kind === 'budget' && r.fund_name)) return 'error.fund'
  if (r.kind === 'budget' ? !(r.amount >= 0) : r.kind === 'change' ? !r.amount : !(r.amount > 0)) return 'error.amount'
  if (Math.abs(r.amount) > ONE_MAX) return 'error.amount_max'
  return isEntry(r.kind) && !r.day ? 'error.day' : null
}
const chosen = () => PASTE.rows.filter((r) => r.on && !needOf(r))
function drawCheck() {
  const p = PASTE, n = p.res.by_rules || 0
  const said = { rules: 'check.by_rules', off: 'check.ai_off', mixed: 'check.some_rules' }[p.res.by]
  const homeless = p.rows.some((r) => r.kind !== 'change' && !r.project)
  const can = p.rows.filter((r) => !needOf(r))
  let head = null
  return {
    head: kindSeg(),
    body: [
      said && softNote(t(said, { n })), p.res.cut > 0 && softNote(t('check.cut', { n: p.res.cut })),
      p.failed && softNote([h('b', {}, t('check.row_failed')), ' ', p.failed()], true),
      h('div', { class: 'check-top' }, h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'check-all', 'aria-label': t('check.all'), checked: can.length > 0 && can.every((r) => r.on), disabled: !can.length, onchange: (e) => { can.forEach((r) => { r.on = e.target.checked }); p.touched = true; ADD.redraw() } }), t(p.rows.some((r) => r.check.length) ? 'check.title' : 'check.title_ok', { n: p.rows.length })),
        homeless && h('span', { class: 'gap' }), homeless && h('div', { class: 'home' }, projectField(null, (project) => { p.rows.forEach((r) => { if (!r.project) { r.project = project; r.on = r.on || !r.note && !needOf(r) } }); p.touched = true; ADD.redraw() }, { id: 'check-project' }))),
      h('table', { class: 'check', id: 'check' }, cols([['32px'], ['56px'], ['17%'], ['19%'], [''], ['17%'], ['30px']]), h('tbody', {}, p.rows.map((r, i) => {
        const top = r.kind === 'change' && r.head !== head ? changeHead(head = r.head) : null
        return [top, checkRow(r, i), p.open === i && checkEdit(r, i)]
      }))),
    ],
    foot: [h('span', { class: 'hint', id: 'check-count' }, countText()), h('span', { class: 'gap' }), btn(t('check.again'), () => { stopReading(); ADD.redraw() }, 'quiet', { id: 'read-again' }), checkSaveBtn()],
  }
}
const countText = () => t('check.count', { n: chosen().length, all: PASTE.rows.length })
const checkSaveBtn = () => btn(t('check.save', { n: chosen().length }), saveCheck, 'act', { id: 'save', disabled: ADD.busy || !chosen().length })
function changeHead(n) {
  const c = PASTE.heads[n], off = c.kind === 'move' ? byFund(chosen().filter((r) => r.head === n)).filter((f) => f.sum) : []
  return h('tr', { class: 'grp', id: `head-${n}` }, h('td', { colspan: 7 }, h('div', { class: 'change-head' }, tag(t(`changes.${c.kind}`)), h('input', { class: 'in', 'aria-label': t('field.title'), maxlength: 60, value: c.title ?? '', placeholder: t('field.title'), oninput: (e) => { c.title = e.target.value; PASTE.touched = true } }),
    h('div', { class: 'home' }, projectField(c.project, (project) => { c.project = project; PASTE.rows.forEach((r) => { if (r.kind === 'change' && r.head === n && !r.note && !needOf(r)) r.on = true }); PASTE.touched = true; ADD.redraw() }, { id: `head-project-${n}` }))),
    h('p', { class: 'hint' }, [c.hint_on && t('check.always_wait'), ...off.map(offText)].filter(Boolean).join(' · ') || c.reason || t('check.always_wait'))))
}
function checkRow(r, i) {
  const need = needOf(r), entry = isEntry(r.kind), on = r.on && !need
  const mark = (key) => r.check.includes(key) ? 'guess' : ''
  const why = [need && t(need), r.note ? t(`why.${r.note}`) : r.order ? t('check.linked', { name: r.order_what || t('add.order') }) : r.why && !(need && r.why === 'none') && t(`why.${r.why}`)].filter(Boolean).join(' · ')
  const mixed = PASTE.rows.some((x) => x.kind !== r.kind)
  const account = r.account ? accountOf(r.account)?.name : r.path.at(-1), fund = fundOf(r.fund)?.name ?? r.fund_name
  const fresh = [!r.account && r.path.length > 0 && tag(t('check.new_account'), 'ok'), !r.fund && r.fund_name && tag(t('check.new_fund'), 'ok')]
  const cell = [entry && projectOf(r.project)?.name, account, entry && fund].filter(Boolean).join(' · ') || t('field.pick_account')
  return h('tr', { 'data-id': `check-${i}`, 'data-check': i, class: [on ? '' : 'off', PASTE.open === i ? 'opened' : '', need ? 'needs' : ''].filter(Boolean).join(' '), ...rowKeys(() => openCheck(PASTE.open === i ? -1 : i)) },
    h('td', { class: 'name' }, h('input', { type: 'checkbox', 'aria-label': t('check.include', { name: r.what || r.vendor || account || String(i + 1) }), checked: on, disabled: !!need, onchange: (e) => { r.on = e.target.checked; PASTE.touched = true; syncCheck(i) } })),
    entry ? [h('td', { class: 'num l' }, one(r.day ? shortDay(r.day) : '–', mark('day'))), h('td', {}, one(r.vendor || '–')), h('td', {}, one(r.what || '–')), h('td', {}, h('span', { class: 'pair' }, mixed && tag(t(`add.${r.kind}`)), one(cell, 'main ' + (mark('account') || mark('fund') || mark('project')))), one(why, 'hint why'))]
      : [h('td', { colspan: 3 }, h('span', { class: 'pair' }, mixed && tag(t(`add.${r.kind}`)), one(account || t('field.pick_account'), 'main ' + mark('account')), fresh), one((r.account ? pathOf(r.account) : r.path).slice(0, -1).join(' › ') || '–', 'hint')),
        h('td', {}, one([r.kind === 'budget' && projectOf(r.project)?.name, fund || t('field.pick_fund')].filter(Boolean).join(' · '), mark('fund') || mark('project')), one(why, 'hint why'))],
    h('td', { class: 'num amount', title: money(r.amount || 0) }, h('span', { class: mark('amount') }, cash(r.refund ? -r.amount : r.amount, { sign: r.kind === 'change' })), r.refund && h('div', { class: 'hint' }, t('spends.refund'))),
    h('td', { class: 'turn' }, svg('down', 14)))
}
function checkEdit(r, i) {
  const c = r.kind === 'change' ? PASTE.heads[r.head] : null
  const keep = (more) => {
    Object.assign(r, more)
    r.check = r.check.filter((k) => !(k in more))
    if ('account' in more && r.account) r.path = []
    PASTE.touched = true
    if (!needOf(r) && !r.note) r.on = true
  }
  const set = (more) => { keep(more); ADD.redraw() }
  const type = (more) => { keep(more); syncCheck(i) }
  const at = { project: c?.project ?? r.project, fund: r.fund }
  return h('tr', { class: 'editing' }, h('td', { colspan: 7 },
    h('div', { class: 'fields' }, isEntry(r.kind) ? entryFields(r, r.kind, { set, type }) : [
      r.kind === 'budget' && field(t('field.project'), projectField(r.project, (project) => set({ project }))),
      field(t('field.account'), accountField(r.account, (account) => set({ account }), { at, sides: 'both', empty: r.path.join(' › ') || t('field.pick_account') })),
      field(t('field.fund'), fundField(r.fund, (fund) => set({ fund }))),
      !r.account && r.path.length > 0 && field(t('check.new_account'), textField('f-path', r.path.join(' > '), 260, (v) => type({ path: v.split(/[>›]/).map((x) => x.trim()).filter(Boolean).slice(0, 4) })), 'w6'),
      field(t('field.amount'), moneyInput(r.amount || 0, (amount) => type({ amount }), { id: 'f-amount', 'aria-label': t('field.amount') })),
    ]),
    h('div', { class: 'under' }, r.kind === 'spend' && h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'f-refund', checked: r.refund, onchange: (e) => set({ refund: e.target.checked }) }), t('field.refund')), h('span', { class: 'gap' }),
      btn(t('check.drop'), () => { PASTE.rows.splice(i, 1); Object.assign(PASTE, { open: -1, touched: true }); if (!PASTE.rows.length) stopReading(); ADD.redraw() }, 'small quiet', { id: 'check-drop' }), btn(t('do.close'), () => openCheck(-1), 'small')),
    r.raw && h('details', { class: 'raw', open: PASTE.rawOpen, ontoggle: (e) => { PASTE.rawOpen = e.target.open } }, h('summary', {}, t('check.original')), h('p', {}, r.raw))))
}
function openCheck(i) {
  PASTE.open = i
  ADD.redraw()
  document.querySelector('tr.editing')?.scrollIntoView({ block: 'nearest' })
}
/** One row and the count change while a field is being written in. */
function syncCheck(i) {
  const old = document.querySelector(`tr[data-check="${i}"]`), box = old.contains(document.activeElement)
  old.replaceWith(checkRow(PASTE.rows[i], i))
  if (box) document.querySelector(`tr[data-check="${i}"] input`)?.focus()
  if (PASTE.rows[i].kind === 'change') byId(`head-${PASTE.rows[i].head}`)?.replaceWith(changeHead(PASTE.rows[i].head))
  byId('check-count').textContent = countText()
  byId('save').replaceWith(checkSaveBtn())
}
async function saveCheck() {
  const me = ADD, p = PASTE, rows = chosen()
  if (me.busy || !rows.length) return
  me.busy = true
  byId('save').setAttribute('disabled', '')
  const r = await commit('save_many', { rows, heads: p.heads, project: S.project, year: S.year }, { said: (x) => t('add.saved_n', { n: x.n }) })
  me.busy = false
  if (r && !r.stop) {
    Object.assign(p, { text: '', file: null, sheet: null, columns: null, rows: [], heads: [], res: null, note: null, stage: 'text', touched: false, failed: null })
    return ADD === me && me.close()
  }
  if (ADD !== me) return
  if (r?.stop === 'row') {
    p.failed = () => t(r.error)
    p.open = p.rows.indexOf(rows[r.row])
  }
  me.redraw()
  if (r?.stop === 'row') document.querySelector('tr.editing')?.scrollIntoView({ block: 'nearest' })
}

// ---------- files dropped anywhere ----------
const hasFile = (e) => [...(e.dataTransfer?.types ?? [])].includes('Files')
const dropping = (on) => document.querySelector('.adding')?.classList.toggle('dropping', on)
addEventListener('dragover', (e) => { if (!hasFile(e)) return; e.preventDefault(); if (ADD?.way === 'paste') dropping(true) })
addEventListener('dragleave', (e) => { if (!e.relatedTarget) dropping(false) })
addEventListener('drop', (e) => {
  if (!hasFile(e)) return
  e.preventDefault()
  dropping(false)
  if (!S || (ADD ? ADD.way !== 'paste' : windows.length)) return
  if (!ADD) openAdd({ way: 'paste' })
  takeFile(e.dataTransfer.files[0])
})

// ---------- one thing by its number ----------
const spendRead = (id) => call('spends', { id, project: 0, year: S.year, from: '', to: '', account: 0, fund: 0, vendor: '', group: 'day' }).then((d) => d.groups.flatMap((g) => g.rows).find((r) => r.id === id))
const isThere = async (kind, id) => !!await (kind === 'spend' ? spendRead(id) : call(kind, { id }))
/** A spend opens where it is changed; an order and a change open in the side of their tab. */
async function openEntry(kind, id) {
  try {
    if (kind === 'change') return await go('changes', () => openChange(id))
    if (kind === 'order') {
      LIST.done = (await call('order', { id })).shown !== 'open'
      return await go('orders', () => openOrder(id))
    }
    const row = await spendRead(id)
    row ? openAdd({ kind, way: 'write', row }) : say(t('error.gone'), { error: true })
  } catch (e) { sayError(e) }
}

// ---------- search ----------
function openFind() {
  let q = '', turn = 0, timer = null, rows = null, more = 0, at = 0
  const box = h('div', { class: 'found', id: 'found', role: 'listbox', 'aria-label': t('do.find') })
  const pick = async (r) => {
    if (!r) return
    w.close()
    await through(async () => {
      if (r.year !== S.year || (S.project && r.project !== S.project)) if (!await scope({ year: r.year, project: S.project ? r.project : 0 })) return
      await openEntry(r.kind, r.id)
    })
  }
  function show() {
    const KIND = { spend: 'tab.spends', order: 'tab.orders', change: 'tab.changes' }
    box.replaceChildren(...(!rows ? [h('p', { class: 'hint none' }, t('find.start'))] : !rows.length ? [h('p', { class: 'hint none' }, t('find.none'))] : [
      ...rows.map((r, n) => h('button', { type: 'button', role: 'option', 'data-id': `${r.kind}-${r.id}`, class: 'hit' + (n === at ? ' at' : ''), 'aria-selected': String(n === at), onclick: () => pick(r) },
        h('span', { class: 'hint' }, t(KIND[r.kind])), h('span', { class: 'hint num' }, r.day ? `${r.day.slice(0, 4)}.${shortDay(r.day)}` : '–'), h('span', { class: 'pair' }, one(r.name || r.sub || t(KIND[r.kind]), 'main'), r.sub && one(r.sub, 'hint')), h('b', { class: 'num' }, cash(r.amount)))),
      more > 0 && h('p', { class: 'hint none' }, t('find.more', { n: more }))].filter(Boolean)))
    box.querySelector('.at')?.scrollIntoView({ block: 'nearest' })
  }
  function type(text) {
    q = text.trim()
    clearTimeout(timer)
    const mine = ++turn
    if (!q) { rows = null; more = 0; return show() }
    timer = setTimeout(async () => {
      try {
        const r = await call('find', { q })
        if (mine !== turn) return
        ;({ rows, more } = r)
        at = 0
        show()
      } catch (e) { if (mine === turn) sayError(e) }
    }, 200)
  }
  const w = openDialog({ title: () => t('do.find'), width: 620, closed: () => { turn++; clearTimeout(timer) }, enter: () => pick(rows?.[at]), retell: () => { box.setAttribute('aria-label', t('do.find')); show() }, draw: () => ({
    body: [h('input', { class: 'in', id: 'find-q', value: q, placeholder: t('find.label'), 'aria-label': t('find.label'), autocomplete: 'off', 'data-focus': true, oninput: (e) => type(e.target.value), onkeydown: (e) => {
      if (e.isComposing || !rows?.length || !['ArrowDown', 'ArrowUp'].includes(e.key)) return
      e.preventDefault()
      at = (at + (e.key === 'ArrowDown' ? 1 : -1) + rows.length) % rows.length
      show()
    } }), box],
  }) })
  show()
}

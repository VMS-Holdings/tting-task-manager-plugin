// The panel beside the list: one bank line, or a spending that is only in the book. What is typed lives in a draft until it is
// saved, one for each row, so that a change from elsewhere, another tab or the way back never takes it.
const SIDE = { key: null, data: null, turn: 0, drafts: new Map(), found: null, find: null, moved: false, fresh: false, focus: null }
const NEW = 'new'
const none3 = () => [null, null, null]
const plain = (a) => a.map((n) => n || 0)
const tail = (i) => (i ? `-${i}` : '')
const categoryOf = (id) => P().categories.find((c) => c.id === id) ?? null
/** 'YYYY-MM-DD' of today, or the last day of the project once it is over. */
const usualDay = () => (P().end && P().end < S.today ? P().end : S.today)

// ---------- the draft ----------
const partOf = (s) => ({ ...s, amount: [...s.amount], denied: [...s.denied], was: { category: s.category, net: s.net }, told: null, wide: sum(s.denied) > 0 })
const blankPart = (from = {}) => ({ id: null, rev: null, date: null, text: '', party: '', pay: 'transfer', number: '', category: null, amount: none3(), denied: none3(), opinion: '', cancels: [], was: null, told: null, wide: false, ...from })
function draftFrom(data) {
  const { row: r, spendings, refunds } = data, line = isLine(r), g = r.kind === 'none' ? r.guess : null
  const parts = spendings.map(partOf)
  if (!parts.length) parts.push(blankPart({ text: g?.text || r.memo || '', party: r.party || '', category: categoryOf(g?.category)?.id ?? null }))
  return {
    key: r.key, line, row: r, rev: r.rev, date: r.date, total: line ? r.out : sum(parts[0].amount), typed: line,
    kind: !line ? 'spend' : r.kind !== 'none' ? r.kind : g ? g.kind : r.out > 0 ? 'spend' : 'none',
    guess: g, parts, note: r.note, back: refunds.map(({ cancel: c, spending: s }) => ({ id: c.id, rev: c.rev, spending: s, amount: [...c.amount], can: s.net.map((n, i) => n + c.amount[i]) })),
    dirty: false, refused: null, clash: false, auto: !!g?.category && !spendings.length, stamp: JSON.stringify(data),
  }
}
const newDraft = (from = {}) => ({ key: NEW, line: false, row: null, rev: null, date: usualDay(), total: null, typed: false, kind: 'spend', guess: null, parts: [blankPart()], note: '', back: [], dirty: false, refused: null, clash: false, auto: false, stamp: NEW, ...from })
/** Rebuilt from what is saved as long as nobody has typed in it. */
function draftNow() {
  const old = SIDE.drafts.get(U.open)
  if (U.open === NEW) { if (!old) SIDE.drafts.set(NEW, newDraft()); return SIDE.drafts.get(NEW) }
  if (SIDE.data.gone || old?.dirty || old?.stamp === JSON.stringify(SIDE.data)) return old ?? null
  const d = draftFrom(SIDE.data)
  SIDE.drafts.set(U.open, d)
  return d
}
const touch = (d) => { d.dirty = true; d.refused = null }
const sumOfParts = (list) => sum(list.map((p) => sum(plain(p.amount))))
const wrongIn = (list) => list.some((p) => [...p.amount, ...(p.denied ?? [])].some(Number.isNaN))
/** What a fund of a category still has for this part: without what this line had taken, and after its other parts. */
function roomOf(d, i, n) {
  const p = d.parts[i], c = categoryOf(p.category)
  if (!c) return null
  const mine = sum(d.parts.filter((x) => x.was?.category === c.id).map((x) => x.was.net[n]))
  const beside = sum(d.parts.filter((x, k) => k !== i && x.category === c.id).map((x) => x.amount[n] || 0))
  return { budget: c.budget[n], spent: c.spent[n] - mine + beside, left: c.left[n] + mine - beside }
}

// ---------- opening and leaving ----------
async function readSide() {
  const key = U.open, mine = ++SIDE.turn
  if (!key || key === NEW) { SIDE.key = key; SIDE.data = null; return }
  const data = await call('detail', { project: U.project, key })
  if (mine === SIDE.turn && key === U.open) Object.assign(SIDE, { key, data })
}
/** Asks before what was typed is lost. */
async function letGo() {
  const d = SIDE.drafts.get(U.open)
  if (d?.dirty && !await confirmAsk(t('project.unsaved_ask'), t('project.unsaved_body'), t('project.unsaved_ok'), true)) return false
  SIDE.drafts.delete(U.open)
  return true
}
async function showSide(key) {
  SIDE.fresh = !U.open
  if (key !== U.open) Object.assign(SIDE, { moved: true, found: null, find: null })
  U.open = key
  TYPED.field = null
  try { await readSide(); drawAround(draw) } catch (e) { sayError(e) }
}
async function openRow(key) {
  if (key === U.open) return byId('side')?.focus()
  if (!await letGo()) return
  SIDE.focus = 'side'
  await showSide(key)
}
async function closeSide() {
  const key = U.open
  if (!await letGo()) return
  await showSide(null)
  document.querySelector(`#rows [data-id="${CSS.escape(key)}"] .open`)?.focus({ preventScroll: true })
}
async function step(by) {
  const at = BANK.rows.findIndex((r) => r.key === U.open)
  if (at < 0) return
  if (at + by >= BANK.rows.length && BANK.more) await readMore()
  const to = BANK.rows[at + by]
  if (!to || !await letGo()) return
  await showSide(to.key)
}
async function openSpending(from) {
  if (U.open && U.open !== NEW && !await letGo()) return
  if (from) SIDE.drafts.set(NEW, newDraft(from))
  SIDE.focus = 'text'
  if (U.tab === 'bank') await showSide(NEW)
  else { SIDE.moved = true; await moveTo('bank', { open: NEW }) }
}
/** Runs once after each drawing, when the scroll positions are back. */
function sideDrawn() {
  const el = byId('side')
  if (SIDE.moved) {
    SIDE.moved = false
    byId('side-body')?.scrollTo(0, 0)
    document.querySelector('#rows tr.on')?.scrollIntoView({ block: 'nearest' })
  }
  if (SIDE.focus && el) byId(SIDE.focus)?.focus({ preventScroll: true })
  SIDE.focus = null
  if (el) wantMore()
}
/** What the draft needs from the server before it can be judged: the funds of a suggestion, the spendings a refund may belong to. */
function wantMore() {
  const d = SIDE.drafts.get(U.open)
  if (!d) return
  if (d.auto) { d.auto = false; byRate(d, 0, true) }
  if (d.kind === 'refund' && !SIDE.data?.refunds?.length && SIDE.found?.key !== d.key) findMatches(false)
}
function drawSide() {
  const el = byId('side')
  if (!el) return
  drawAround(() => el.replaceChildren(...sideParts()))
  wantMore()
}
addEventListener('keydown', (e) => {
  if (U.tab !== 'bank' || !U.open || DIALOGS.length || e.isComposing || e.keyCode === 229 || e.metaKey || e.ctrlKey || e.altKey) return
  const field = e.target.closest?.('input:not([type=checkbox]), select, textarea, .menu')
  if (!field && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) { e.preventDefault(); step(e.key === 'ArrowUp' ? -1 : 1) }
  if (field && e.key === 'Enter' && field.matches('#side input:not([type=search])')) { e.preventDefault(); byId('book')?.click() }
})

// ---------- small parts ----------
/** Three funds, one line each: two columns to compare with and the field for this one. */
function fundTable(heads, cells, amounts, onmoney, { ids = 'a', end = '', label, need = false, high = null, under = null } = {}) {
  return h('div', { class: 'tbl funds' }, h('table', {}, h('thead', {}, h('tr', {}, heads.map((x, i) => h('th', { scope: 'col', class: i ? 'num' : null }, x)))),
    h('tbody', {}, FUNDS.map((n) => h('tr', {}, h('th', { scope: 'row' }, fund(n), under && h('span', { class: 'sub' }, under(n - 1))), cells(n - 1).map((c) => h('td', { class: 'num' }, c)),
      h('td', { class: 'put' }, money(amounts[n - 1], (v) => onmoney(n - 1, v), { id: `${ids}${n}${end}`, class: need && amounts[n - 1] == null ? 'need' : '', placeholder: '0', 'aria-label': `${fundName(n)} ${label}`, 'aria-invalid': !!high?.(n - 1) })))))))
}
const two = (a, b) => h('div', { class: 'two' }, a, b)
const textField = (label, id, value, on, extra = {}) => field(label, h('input', { id, value, maxlength: 200, oninput: (e) => on(e.target.value), ...extra }))
/** Where the server says no: beside the field it names, else above the button. */
const refusedAt = (d, ...names) => d.refused && names.includes(d.refused.field) && h('span', { class: 'bad', role: 'alert' }, refusedText(d.refused))
const SHOWN = ['category', 'amount', 'date', 'opinion', 'denied', 'text', 'spending']
const pays = () => ['card', 'transfer', 'other'].map((p) => [p, t(`pay.${p}`)])
const tellRefused = (d, r) => { d.refused = r; drawSide(); byId({ category: 'category', amount: 'a1', date: 'spent-on', total: 'total' }[r.field])?.focus() }

// ---------- a spending ----------
function partForm(d, i) {
  const p = d.parts[i], end = tail(i), many = d.parts.length > 1, c = categoryOf(p.category)
  if (!c) p.category = null
  const set = (key) => (v) => { p[key] = v; touch(d); tally() }
  const pickCategory = P().categories.length
    ? h('div', { class: 'field' }, h('label', { for: `category${end}` }, t('side.category')),
      select([['', t('side.choose_category')], ...P().categories.map((x) => [x.id, x.name])], p.category ?? '', (v) => { p.category = Number(v) || null; p.told = null; touch(d); drawSide() }, { id: `category${end}`, class: p.category ? '' : 'need', 'aria-invalid': !p.category && d.refused?.field === 'category' }))
    : h('div', { class: 'field' }, h('span', { class: 'sub' }, t('side.no_category')), h('button', { class: 'link', type: 'button', onclick: () => moveTo('project') }, t('side.make_category')))
  const short = (d.total ?? 0) !== sumOfParts(d.parts) || !d.total
  return h('section', { class: many ? 'part' : null },
    many && h('header', {}, h('h3', {}, t('side.part', { n: i + 1 })), h('span', { class: 'gap' }), btn(t('side.drop_part'), () => { d.parts.splice(i, 1); touch(d); drawSide() }, 'small quiet')),
    !i && d.line && !many ? two(kindField(d), pickCategory) : pickCategory,
    (!i || p.category == null) && refusedAt(d, 'category'),
    fundTable([`${t('fund.label')} · ${t('side.rate')}`, h('span', { class: 'pair' }, h('span', {}, t('side.budget')), h('span', {}, t('side.spent'))), t('side.left'), t('side.this')], (n) => {
      const room = roomOf(d, i, n)
      return [room ? h('span', { class: 'pair' }, h('span', {}, won(room.budget)), h('span', {}, won(room.spent))) : '–', h('span', { class: room?.left < 0 ? 'minus' : null }, won(room?.left))]
    }, p.amount, (n, v) => { p.amount[n] = v; if (!d.typed) { d.total = sumOfParts(d.parts) || null; if (byId('total')) byId('total').value = d.total ? comma(d.total) : '' } touch(d); tally() }, { end, label: t('side.this'), need: short, under: (n) => (c?.rate ? pct(c.rate[n]) : '–') }),
    h('div', { class: 'warnbox', id: `over${end}`, role: 'status' }, overText(d, i)),
    !i && refusedAt(d, 'amount'),
    p.told && h('span', { class: 'bad', role: 'alert' }, p.told),
    h('div', { class: 'acts' }, btn(t('side.by_rate'), () => byRate(d, i), 'small', { id: `by-rate${end}` }),
      d.line && i === d.parts.length - 1 && icoText('plus', t('side.split'), () => { d.parts.push(blankPart({ text: p.text, party: p.party, pay: p.pay, number: p.number })); touch(d); drawSide(); byId(`category${tail(d.parts.length - 1)}`)?.focus() }, 'small quiet', { id: 'split-more' })),
    p.id && d.line && p.date !== d.date && field(t('side.date'), h('input', { type: 'date', id: `spent-on${end}`, value: p.date, onchange: (e) => set('date')(e.target.value) })),
    textField(t('side.text'), `text${end}`, p.text, set('text')), !i && refusedAt(d, 'text'),
    textField(t('side.party'), `party${end}`, p.party, set('party')),
    two(field(t('side.pay'), select(pays(), p.pay, set('pay'), { id: `pay${end}` })), textField(t('side.number'), `number${end}`, p.number, set('number'), { maxlength: 60 })),
    p.id && cancelList(d, p, end),
    h('details', { class: 'fold', open: p.wide, ontoggle: (e) => { p.wide = e.target.open } }, h('summary', {}, t('side.denied'), sum(plain(p.denied)) > 0 && ` ${t('word.won', { n: won(sum(plain(p.denied))) })}`),
      h('p', { class: 'sub' }, t('side.denied_note')),
      fundTable([t('fund.label'), t('side.this'), t('side.denied')], (n) => [won((p.amount[n] || 0) - (p.cancelled?.[n] ?? 0))], p.denied, (n, v) => { p.denied[n] = v; touch(d); tally() }, { ids: 'd', end, label: t('side.denied') }),
      !i && refusedAt(d, 'denied'),
      textField(t('side.opinion'), `opinion${end}`, p.opinion, set('opinion'), { maxlength: 1000 }), !i && refusedAt(d, 'opinion')))
}
function overText(d, i) {
  const more = sum([0, 1, 2].map((n) => { const room = roomOf(d, i, n); return room ? Math.max(0, (d.parts[i].amount[n] || 0) - Math.max(0, room.left)) : 0 }))
  return more > 0 ? [svg('warn', 14), h('span', {}, t('side.over', { amount: won(more) }))] : []
}
function cancelList(d, p, end) {
  return h('div', { class: 'cancels' },
    p.cancels.length > 0 && h('h3', {}, t('side.cancels')),
    p.cancels.length > 0 && h('ul', {}, p.cancels.map((c) => h('li', {}, h('span', { class: 'num' }, c.date), h('span', { class: 'num' }, `−${won(sum(c.amount))}`), h('span', { class: 'sub gap' }, t(c.line ? 'side.cancel_came' : 'side.cancel_waiting')),
      !c.line && icoBtn('trash', `${t('act.delete')}: ${c.date} ${won(sum(c.amount))}`, () => dropCancel(c))))),
    h('div', { class: 'acts' }, sum(p.net) > 0 && btn(t('side.cancel_add'), () => openCancel(p), 'small quiet', { id: `cancel${end}` }),
      d.line && btn(t('side.unlink'), () => unlink(p), 'small quiet', { id: `unlink${end}` })))
}
async function byRate(d, i, auto = false) {
  const p = d.parts[i], category = p.category
  if (!category) return tellRefused(d, { key: 'error.no_category', field: 'category' })
  const amount = (d.total ?? 0) - sumOfParts(d.parts.filter((x) => x !== p))
  if (!(amount > 0)) return tellRefused(d, { key: 'error.no_amount', field: d.line ? 'amount' : 'total' })
  try {
    const r = await call('split', { project: U.project, category, amount, by: 'budget' })
    if (!d.parts.includes(p) || p.category !== category) return
    p.told = r.amount ? null : t(r.why ?? 'error.no_rate')
    if (r.amount) { p.amount = [...r.amount]; if (!auto) touch(d) }
    TYPED.field = null
    if (SIDE.drafts.get(U.open) === d) drawSide()
  } catch (e) { sayError(e) }
}

// ---------- a refund ----------
async function findMatches(ai) {
  const key = U.open, d = SIDE.drafts.get(key)
  const found = SIDE.found = { key, items: SIDE.found?.key === key ? SIDE.found.items : [], busy: ai ? 'ai' : 'rule', failed: false, by: null }
  if (ai) drawSide()
  try {
    const r = await call('matches', { project: U.project, line: d.row.id, ai })
    Object.assign(found, { items: r.items.filter((x) => x.spendings.length === 1), failed: !!r.failed, by: r.by })
  } catch (e) { errorText(e); found.failed = true }
  found.busy = null
  if (SIDE.found === found && U.open === key) drawSide()
}
let finding
function findSpending(q) {
  clearTimeout(finding)
  finding = setTimeout(async () => {
    const f = SIDE.find, d = SIDE.drafts.get(U.open)
    if (!f || !d) return
    f.q = q
    try {
      const { items } = await call('spendings', { project: U.project, q: q.trim(), before: d.row.date })
      if (SIDE.find !== f || f.q !== q) return
      f.items = items
      if (byId('found')) put('found', f.items.map((s) => matchButton(d, s)))
      if (byId('found') && !items.length) put('found', h('p', { class: 'sub' }, t('bank.nothing')))
    } catch (e) { sayError(e) }
  }, 200)
}
function toggleBack(d, s) {
  const at = d.back.findIndex((b) => b.spending.id === s.id)
  if (at >= 0) d.back.splice(at, 1)
  else {
    const rest = d.row.in - sumOfParts(d.back)
    // All of it came back: there is only one way it can be made up.
    d.back.push({ id: null, rev: null, spending: s, amount: rest === sum(s.net) ? [...s.net] : none3(), can: [...s.net], told: null })
  }
  touch(d)
  drawSide()
  if (at < 0) byId(`a1${tail(d.back.length - 1)}`)?.closest('section').scrollIntoView({ block: 'nearest' })
}
const matchButton = (d, s, why, extra = {}) => h('button', { class: 'match', type: 'button', 'aria-pressed': d.back.some((b) => b.spending.id === s.id), onclick: () => toggleBack(d, s), ...extra },
  h('span', { class: 'what' }, h('b', {}, s.text || s.party), h('span', {}, [shortDate(s.date), s.name, s.party !== s.text && s.party].filter(Boolean).join(' · ')), why && h('span', {}, why)), h('span', { class: 'num' }, won(sum(s.net))))
function refundForm(d) {
  const f = SIDE.found, listed = new Set((f?.items ?? []).map((x) => x.spendings[0].id))
  const saved = SIDE.data?.refunds?.length > 0
  return [
    h('h3', { class: 'ask-head' }, t('side.refund_of')), refusedAt(d, 'spending'),
    !saved && h('div', { class: 'matches', id: 'matches' }, f?.items.map((x, i) => matchButton(d, x.spendings[0], x.why, { 'data-match': i })),
      f && !f.busy && !f.items.length && !f.failed && h('p', { class: 'sub' }, t('side.refund_none'))),
    f?.failed && h('p', { class: 'bad', role: 'alert' }, t('error.failed')),
    h('div', { class: 'acts' }, h('button', { class: 'btn small', type: 'button', id: 'find-other', 'aria-expanded': !!SIDE.find, onclick: () => { SIDE.find = SIDE.find ? null : { q: '', items: [] }; drawSide(); if (SIDE.find) { byId('find').focus(); findSpending('') } } }, t('side.refund_find')),
      h('button', { class: 'btn small', type: 'button', id: 'ai-match', disabled: f?.busy === 'ai', title: t('side.refund_ai_note'), onclick: () => findMatches(true) }, f?.busy === 'ai' ? spin() : svg('sparkle', 14), t('side.refund_ai'))),
    SIDE.find && h('div', { class: 'finder' }, h('input', { type: 'search', id: 'find', maxlength: 100, placeholder: t('bank.search'), 'aria-label': t('side.refund_find'), value: SIDE.find.q, oninput: (e) => findSpending(e.target.value) }), h('div', { class: 'matches', id: 'found' }, SIDE.find.items.map((s) => matchButton(d, s)))),
    d.back.map((b, i) => h('section', { class: 'part' },
      h('header', {}, h('h3', {}, b.spending.text || b.spending.party), h('span', { class: 'sub' }, shortDate(b.spending.date)), h('span', { class: 'gap' }), !listed.has(b.spending.id) && icoBtn('x', `${t('act.delete')}: ${b.spending.text}`, () => toggleBack(d, b.spending))),
      fundTable([t('fund.label'), t('side.spent'), t('side.refund_back')], (n) => [won(b.can[n])], b.amount, (n, v) => { b.amount[n] = v; touch(d); tally() }, { end: tail(i), label: t('side.refund_back'), need: !sum(plain(b.amount)), high: (n) => (b.amount[n] || 0) > b.can[n] }),
      h('span', { class: 'bad', id: `beyond${tail(i)}`, role: 'status' }, beyond(b)), !i && refusedAt(d, 'amount'), b.told && h('span', { class: 'bad', role: 'alert' }, b.told),
      h('div', { class: 'acts' }, btn(t('side.by_rate'), () => backByRate(d, b), 'small', { id: `by-rate${tail(i)}` })))),
  ]
}
const beyond = (b) => (b.amount.some((n, i) => (n || 0) > b.can[i]) ? t('side.can_cancel', { amount: won(sum(b.can)) }) : '')
async function backByRate(d, b) {
  const amount = Math.min(d.row.in - sumOfParts(d.back.filter((x) => x !== b)), sum(b.can))
  if (!(amount > 0)) return tellRefused(d, { key: 'error.no_amount', field: 'amount' })
  try {
    const r = await call('split', { project: U.project, category: b.spending.category, amount, by: 'budget' })
    if (!d.back.includes(b)) return
    b.told = r.amount ? null : t(r.why ?? 'error.no_rate')
    if (r.amount) { b.amount = [...r.amount]; touch(d) }
    TYPED.field = null
    if (SIDE.drafts.get(U.open) === d) drawSide()
  } catch (e) { sayError(e) }
}

// ---------- saving ----------
/** `where`: what the answer of the server does to this draft. The panel is read again by `change`, so it draws the new values. */
const answers = (d) => ({
  conflict: () => { d.clash = d.dirty = true; SIDE.moved = true },
  gone: () => { d.dirty = true },
  refused: (r) => tellRefused(d, r),
})
async function saved(d, r, text) {
  SIDE.drafts.delete(d.key)
  SIDE.find = null
  TYPED.field = null
  drawAround(draw)
  sayUndo(told(text, r), r.undo)
}
const wire = (p) => ({ ...(p.id ? { id: p.id, rev: p.rev } : {}), ...(p.date ? { date: p.date } : {}), text: p.text.trim(), party: p.party.trim(), pay: p.pay, number: p.number.trim(), category: p.category, amount: plain(p.amount), denied: plain(p.denied), opinion: p.opinion.trim() })
async function saveSpending(d) {
  const no = (key, field, vars) => tellRefused(d, { key, field, vars })
  const at = d.parts.findIndex((p) => !p.category)
  if (at >= 0) { no('error.no_category', 'category'); return byId(`category${tail(at)}`)?.focus() }
  if (wrongIn(d.parts) || Number.isNaN(d.total)) return no('error.amount', 'amount')
  const all = sumOfParts(d.parts)
  if (!all) return no('error.no_amount', 'amount')
  if (all !== d.total) return no('error.sum_line', 'amount', { amount: won(Math.abs(d.total - all)) })
  if (!d.line && !d.date) return no('error.date', 'date')
  if (!d.line) d.parts[0].date = d.date
  const args = { project: U.project, ...(d.line ? { line: d.row.id, line_rev: d.rev } : {}), parts: d.parts.map(wire) }
  const r = await change('spend.save', args, answers(d))
  if (!r) return
  await saved(d, r, t('side.booked'))
  if (d.key === NEW && U.open === NEW) await showSide(`e${r.ids[0]}`)
}
async function saveRefund(d) {
  if (!d.back.length && !SIDE.data.refunds.length) return d.row.kind === 'refund' ? tellRefused(d, { key: 'side.refund_of', field: 'spending' }) : saveKind(d)
  if (wrongIn(d.back)) return tellRefused(d, { key: 'error.amount', field: 'amount' })
  if (d.back.some((b) => !sum(plain(b.amount)))) return tellRefused(d, { key: 'error.no_amount', field: 'amount' })
  const over = sumOfParts(d.back) - d.row.in
  if (over > 0) return tellRefused(d, { key: 'error.over_line', field: 'amount', vars: { amount: won(over) } })
  const r = await change('refund.save', { line: d.row.id, line_rev: d.rev, parts: d.back.map((b) => ({ ...(b.id ? { id: b.id, rev: b.rev } : {}), spending: b.spending.id, amount: plain(b.amount) })) }, answers(d))
  if (r) await saved(d, r, t(d.back.length ? 'side.refunded' : 'side.saved'))
}
/** The kind and the note are two changes on the server: the second goes out with the `rev` the first one left. */
async function saveKind(d) {
  let last = null
  if (d.kind !== d.row.kind) {
    last = await change('lines.kind', { rows: [{ id: d.row.id, rev: d.rev }], kind: d.kind }, answers(d))
    if (!last) return
    if (SIDE.key === d.key && SIDE.data?.row) { d.rev = SIDE.data.row.rev; d.row = SIDE.data.row }
  }
  if (d.note !== d.row.note) {
    const r = await change('line.save', { id: d.row.id, rev: d.rev, note: d.note.trim() }, answers(d))
    if (!r) return
    last = { ...r, undo: last?.undo, unlinked: last?.unlinked }
  }
  await saved(d, last ?? {}, t('side.saved'))
}
const save = (d) => (d.kind === 'spend' ? saveSpending(d) : d.kind === 'refund' ? saveRefund(d) : saveKind(d))
/** A change of one thing under the panel, which leaves with what was typed: that is asked first. */
async function aside(method, args, text) {
  const d = SIDE.drafts.get(U.open)
  if (d?.dirty && !await letGo()) return null
  const r = await change(method, args)
  if (r) sayUndo(told(text, r), r.undo)
  return r
}
const unlink = (p) => aside('spend.unlink', { id: p.id, rev: p.rev }, t('side.unlinked'))
const dropCancel = (c) => aside('cancel.delete', ref(c), t('side.cancel_deleted'))
async function dropRow(d) {
  const key = U.open
  SIDE.drafts.delete(key)
  const r = await change(d.line ? 'lines.delete' : 'spend.delete', d.line ? { rows: [{ id: d.row.id, rev: d.row.rev }] } : { id: d.parts[0].id, rev: d.parts[0].rev })
  if (!r) return
  if (U.open === key) await showSide(null)
  sayUndo(told(d.line ? t('bank.deleted', { n: 1 }) : t('bank.deleted_spending'), r), r.undo)
}

// ---------- changed elsewhere ----------
function wordsOf(d) {
  const out = [], put3 = (name, a) => FUNDS.forEach((n) => out.push([`${name}${fundName(n)}`, won(a[n - 1] || 0)]))
  if (d.line) out.push([t('side.kind'), t(`kind.${d.kind}`)])
  if (d.kind === 'spend') d.parts.forEach((p, i) => {
    const pre = d.parts.length > 1 ? `${t('side.part', { n: i + 1 })} · ` : ''
    out.push([pre + t('side.category'), categoryOf(p.category)?.name ?? '–'])
    put3(pre, p.amount)
    out.push([pre + t('side.text'), p.text], [pre + t('side.party'), p.party], [pre + t('side.pay'), t(`pay.${p.pay}`)], [pre + t('side.number'), p.number], [pre + t('side.denied'), won(sum(plain(p.denied)))], [pre + t('side.opinion'), p.opinion])
  })
  else if (d.kind === 'refund') d.back.forEach((b) => put3(`${b.spending.text || b.spending.party} · `, b.amount))
  else out.push([t('side.note'), d.note])
  if (!d.line) out.push([t('side.date'), d.date])
  return out
}
function clashRows(d) {
  const now = new Map(wordsOf(draftFrom(SIDE.data))), mine = new Map(wordsOf(d))
  return [...new Set([...now.keys(), ...mine.keys()])].filter((k) => (now.get(k) ?? '') !== (mine.get(k) ?? '')).map((k) => [k, now.get(k) || '–', mine.get(k) || '–'])
}
/** Mine on top of what is saved now: with its `rev`, and without the ids that are gone. */
function rebase(d) {
  const now = draftFrom(SIDE.data)
  Object.assign(d, { rev: now.rev, row: now.row, clash: false, total: d.line ? now.total : d.total })
  for (const [mine, there] of [[d.parts, now.parts], [d.back, now.back]]) for (const p of mine) { const x = p.id && there.find((y) => y.id === p.id); p.id = x ? x.id : null; p.rev = x ? x.rev : null; if ('was' in p) p.was = x?.was ?? null }
}
const seeNow = () => { SIDE.drafts.delete(U.open); TYPED.field = null; drawSide() }
function goneParts(d) {
  const again = d && (d.line
    ? () => { SIDE.drafts.delete(d.key); showSide(null); openLine({ date: d.row.date, memo: d.row.memo, party: d.row.party, side: d.row.in ? 'in' : 'out', amount: d.row.in || d.row.out }) }
    : () => { SIDE.drafts.delete(d.key); d.parts.forEach((p) => Object.assign(p, { id: null, rev: null, was: null, cancels: [] })); d.dirty = false; openSpending({ date: d.date, total: d.total, parts: d.parts, dirty: true }) })
  return [h('header', {}, h('span', { class: 'gap' }), closer()),
    h('div', { class: 'body', id: 'side-body' }, h('div', { class: 'gone', role: 'alert' }, h('b', {}, t(U.open.startsWith('e') ? 'conflict.gone_spending' : 'conflict.gone_line')),
      h('div', { class: 'acts' }, again && btn(t('conflict.make_new'), again, 'main', { id: 'make-new' }), btn(t('act.close'), () => { SIDE.drafts.delete(U.open); closeSide() }, '', { id: 'gone-close' }))))]
}

// ---------- drawing ----------
const closer = () => icoBtn('x', t('act.close'), closeSide, { id: 'close-side' })
function kindField(d) {
  return field(t('side.kind'), select(['none', ...kindsOf(d.row)].map((k) => [k, t(`kind.${k}`)]), d.kind, (k) => { d.kind = k; touch(d); drawSide() }, { id: 'kind' }))
}
/** Drawn again at every key, while the fields stay. */
function tally() {
  const d = SIDE.drafts.get(U.open)
  if (!d || !byId('side-foot')) return
  put('side-foot', foot(d))
  d.parts.forEach((_, i) => { if (byId(`over${tail(i)}`)) put(`over${tail(i)}`, overText(d, i)) })
  d.back.forEach((b, i) => { if (byId(`beyond${tail(i)}`)) put(`beyond${tail(i)}`, beyond(b)) })
}
function foot(d) {
  const spend = d.kind === 'spend', back = d.kind === 'refund' && d.back.length > 0
  const all = spend ? d.total : d.row?.in, left = (all || 0) - sumOfParts(spend ? d.parts : d.back)
  const changed = d.dirty || d.key === NEW || (d.line && d.kind !== d.row.kind)
  const open = spend && d.line && !SIDE.data.spendings.length
  return [
    (spend ? all > 0 || left < 0 : back) && h('span', { class: 'left' + (left < 0 ? ' bad' : left > 0 && spend ? ' more' : ''), role: 'status', id: 'side-left' },
      left < 0 ? t('side.exceeds', { amount: won(-left) }) : t(spend ? 'side.remaining' : 'side.refund_left', { amount: won(left) })),
    h('span', { class: 'gap' }),
    (changed || open) && btn(spend ? t(d.key === NEW || open ? 'side.book' : 'side.save') : back ? t('side.refund_ok') : t('act.save'), () => save(d), 'main', { id: 'book' }),
  ].filter(Boolean)
}
function sideParts() {
  if (SIDE.key !== U.open) return [h('header', {}, h('span', { class: 'sub' }, t('import.reading')), h('span', { class: 'gap' }), closer())]
  const d = draftNow()
  if (SIDE.data?.gone) return goneParts(d)
  const r = d.row, fresh = d.key === NEW, at = BANK.rows.findIndex((x) => x.key === d.key)
  const linked = d.line && d.kind !== 'spend' && SIDE.data.spendings.length
  let clashed = null
  if (d.clash) { const rows = clashRows(d); if (rows.length) clashed = clash(rows, () => { rebase(d); save(d) }, seeNow); else rebase(d) }
  return [
    h('header', {}, fresh ? h('h2', {}, t('side.unpaid_new')) : h('span', { class: 'sub' }, `${r.date} · ${d.line ? accountName(r.account) : t('side.unpaid_title')}`), h('span', { class: 'gap' }),
      !fresh && icoBtn('trash', t('act.delete'), () => dropRow(d), { id: 'delete-row' }),
      !fresh && icoBtn('up', t('side.prev'), () => step(-1), { id: 'prev-row', disabled: at <= 0 }), !fresh && icoBtn('down', t('side.next'), () => step(1), { id: 'next-row', disabled: at < 0 || (at === BANK.rows.length - 1 && !BANK.more) }), closer()),
    h('div', { class: 'body', id: 'side-body' },
      fresh ? h('p', { class: 'sub' }, t('side.unpaid_note')) : d.line && h('div', { class: 'about' }, h('span', { class: 'amount' }, [r.out > 0 && '−', t('word.won', { n: won(r.in || r.out) })]), h('span', { class: 'memo' }, [titleOf(r), r.party !== titleOf(r) && r.party].filter(Boolean).join(' · '))),
      clashed,
      d.guess && h('div', { class: 'hint' }, h('div', {}, h('b', {}, t(d.guess.by === 'ai' ? 'side.by_ai' : 'side.by_rule')), d.guess.why && h('span', {}, t('side.why', { text: d.guess.why }))), btn(t('side.drop_guess'), () => aside('lines.drop', { rows: [{ id: r.id, rev: r.rev }] }, t('bank.changed', { n: 1 })), 'small quiet', { id: 'drop-guess' })),
      !d.line && two(
        field(t('side.date'), h('input', { type: 'date', id: 'spent-on', value: d.date ?? '', max: '2100-12-31', onchange: (e) => { d.date = e.target.value; touch(d); tally() } }), { error: d.refused?.field === 'date' ? refusedText(d.refused) : null }),
        field(t('word.amount'), money(d.total, (n) => { d.total = n; d.typed = n != null; touch(d); tally() }, { id: 'total', class: d.total ? '' : 'need' }), { error: d.refused?.field === 'total' ? refusedText(d.refused) : null })),
      d.line && (d.kind !== 'spend' || d.parts.length > 1) && kindField(d),
      linked > 0 && h('div', { class: 'warnbox' }, svg('warn', 14), h('span', {}, t('side.unlink_first', { n: linked }))),
      d.kind === 'spend' ? [d.parts.map((_, i) => partForm(d, i)), d.line && !SIDE.data.spendings.length && h('div', { class: 'acts' }, h('button', { class: 'link', type: 'button', id: 'cards', onclick: () => openCards(d) }, t('side.card')))]
        : d.kind === 'refund' ? refundForm(d)
          : field(t('side.note'), h('textarea', { id: 'note', rows: 3, maxlength: 1000, value: d.note, oninput: (e) => { d.note = e.target.value; touch(d); tally() } })),
      d.refused && ![...SHOWN, 'total'].includes(d.refused.field) && h('p', { class: 'bad', role: 'alert' }, refusedText(d.refused))),
    h('footer', { id: 'side-foot' }, foot(d)),
  ]
}
function sidePanel() {
  if (!U.open) return null
  const el = h('aside', { class: 'side' + (SIDE.fresh ? ' slide' : ''), id: 'side', tabindex: -1, 'aria-label': t('side.title') }, sideParts())
  SIDE.fresh = false
  return el
}

// ---------- windows ----------
/** One line of the bank typed by hand. */
function openLine(from = {}) {
  const v = { date: usualDay(), side: 'out', amount: null, memo: '', party: '', balance: null, account: BANK.account ?? P().accounts.at(-1).id, ...from }
  let refused = null
  const at = (...names) => (refused && names.includes(refused.field) ? refusedText(refused) : null)
  openDialog({ title: t('add_line.title'), width: 520, draw(d) {
    const set = (key) => (x) => { v[key] = x; d.dirty = true }
    const ok = async () => {
      const no = (key, field) => { refused = { key, field }; d.draw() }
      if (!v.date) return no('error.date', 'date')
      if (Number.isNaN(v.amount) || Number.isNaN(v.balance)) return no('error.amount', 'amount')
      if (!v.amount) return no('error.no_amount', 'amount')
      const r = await change('line.add', { project: U.project, account: v.account, date: v.date, memo: v.memo.trim(), party: v.party.trim(), side: v.side, amount: v.amount, ...(v.balance == null ? {} : { balance: v.balance }) }, { refused: (x) => { refused = x; d.draw() } })
      if (!r) return
      d.shut()
      sayUndo(t('bank.added'), r.undo)
      document.querySelector(`#rows [data-id="${CSS.escape(r.key)}"]`)?.scrollIntoView({ block: 'nearest' })
    }
    const enter = (e) => { if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229 && e.target.matches('input')) { e.preventDefault(); ok() } }
    return {
      body: h('div', { class: 'form', onkeydown: enter },
        manyAccounts() && field(t('account.label'), select(P().accounts.map((a) => [a.id, t(`account.${a.kind}`)]), v.account, (x) => set('account')(Number(x)), { id: 'l-account' })),
        h('div', { class: 'field' }, h('span', { class: 'label' }, t('add_line.side')), segment(t('add_line.side'), [['out', t('bank.out'), 'l-out'], ['in', t('bank.in'), 'l-in']], v.side, (x) => { set('side')(x); d.draw() })),
        two(field(t('bank.date'), h('input', { type: 'date', id: 'l-date', value: v.date, max: '2100-12-31', onchange: (e) => set('date')(e.target.value) }), { need: true, error: at('date') }),
          field(t('word.amount'), money(v.amount, set('amount'), { id: 'l-amount', class: v.amount ? '' : 'need' }), { need: true, error: at('amount') })),
        two(textField(t('bank.memo'), 'l-memo', v.memo, set('memo')), textField(t('side.party'), 'l-party', v.party, set('party'))),
        field(t('add_line.balance'), money(v.balance, set('balance'), { id: 'l-balance' }), { hint: t('add_line.optional') }),
        refused && !['date', 'amount'].includes(refused.field) && h('p', { class: 'bad', role: 'alert' }, refusedText(refused))),
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), btn(t('add_line.ok'), ok, 'main', { id: 'dialog-ok' })],
    }
  } })
  byId('l-amount')?.focus()
}
/** A cancelled payment whose money is not in the bank yet. */
function openCancel(p) {
  const v = { date: usualDay() < p.date ? p.date : usualDay(), amount: none3() }
  let refused = null
  openDialog({ title: t('side.cancel_title'), width: 520, draw(d) {
    const ok = async () => {
      if (v.amount.some(Number.isNaN)) { refused = { key: 'error.amount' }; return d.draw() }
      if (!sum(plain(v.amount))) { refused = { key: 'error.no_amount' }; return d.draw() }
      const r = await change('cancel.save', { spending: p.id, spending_rev: p.rev, date: v.date, amount: plain(v.amount) }, { refused: (x) => { refused = x; d.draw() } })
      if (!r) return
      d.shut()
      sayUndo(t('side.cancel_saved'), r.undo)
    }
    return {
      body: h('div', { class: 'form' }, h('p', {}, [p.text || p.party, p.date].filter(Boolean).join(' · ')),
        field(t('side.cancel_date'), h('input', { type: 'date', id: 'c-date', value: v.date, max: '2100-12-31', onchange: (e) => { v.date = e.target.value; d.dirty = true } })),
        fundTable([t('fund.label'), t('side.spent'), t('side.cancels')], (n) => [won(p.net[n])], v.amount, (n, x) => { v.amount[n] = x; d.dirty = true }, { ids: 'c', label: t('side.cancels') }),
        h('div', { class: 'acts' }, h('span', { class: 'sub' }, t('side.can_cancel', { amount: won(sum(p.net)) })), h('span', { class: 'gap' }), btn(t('word.all'), () => { v.amount = [...p.net]; d.dirty = true; d.draw() }, 'small', { id: 'c-all' })),
        refused && h('p', { class: 'bad', role: 'alert' }, refusedText(refused))),
      foot: [h('span', { class: 'gap' }), btn(t('act.close'), () => d.close()), btn(t('side.cancel_add'), ok, 'main', { id: 'dialog-ok' })],
    }
  } })
}
/** One payment of the card bill for several spendings that are already in the book. */
function openCards(from) {
  const out = from.row.out, picked = new Map()
  let items = null, sets = [], busy = false, failed = false, refused = null
  const d = openDialog({ title: t('side.card_title'), width: 640, draw(d) {
    const all = sum([...picked.values()].map((s) => s.total))
    const toggle = (s, on) => { on ? picked.set(s.id, s) : picked.delete(s.id); refused = null; d.draw() }
    const ok = async () => {
      const r = await change('spend.link', { line: from.row.id, line_rev: from.row.rev, spendings: [...picked.values()].map(ref) }, { refused: (x) => { refused = x; d.draw() } })
      if (!r) return
      SIDE.drafts.delete(from.key)
      d.shut()
      drawAround(draw)
      sayUndo(t('side.linked'), r.undo)
    }
    return {
      body: items === null ? h('p', { class: 'sub' }, t('import.reading')) : !items.length ? h('p', {}, t('side.card_empty')) : [
        h('div', { class: 'acts' }, sets.map((x, i) => btn(`${x.spendings.map((s) => s.text || s.party).join(', ')} · ${x.why}`, () => { picked.clear(); x.spendings.forEach((s) => picked.set(s.id, s)); d.draw() }, 'small set', { 'data-match': i })),
          h('button', { class: 'btn small', type: 'button', id: 'ai-match', disabled: busy, title: t('side.refund_ai_note'), onclick: () => look(true) }, busy ? spin() : svg('sparkle', 14), t('side.refund_ai'))),
        failed && h('p', { class: 'bad', role: 'alert' }, t('error.failed')),
        h('div', { class: 'tbl' }, h('table', { class: 'cards' }, h('thead', {}, h('tr', {}, h('th', { scope: 'col', class: 'tick' }, h('span', { class: 'unseen' }, t('act.choose'))), h('th', { scope: 'col' }, t('bank.date')), h('th', { scope: 'col' }, t('side.text')), h('th', { scope: 'col' }, t('side.category')), h('th', { scope: 'col', class: 'num' }, t('word.amount')))),
          h('tbody', {}, items.map((s) => h('tr', { 'data-id': `s${s.id}` }, h('td', { class: 'tick' }, h('label', {}, h('input', { type: 'checkbox', checked: picked.has(s.id), 'aria-label': t('act.select', { name: s.text || s.party }), onchange: (e) => toggle(s, e.target.checked) }))), h('td', { class: 'day' }, shortDate(s.date)), h('td', { class: 'what' }, h('b', {}, s.text || s.party), s.party && s.party !== s.text && h('span', {}, s.party)), h('td', {}, s.name), h('td', { class: 'num' }, won(s.total))))))),
        refused && h('p', { class: 'bad', role: 'alert' }, refusedText(refused))],
      foot: [items?.length > 0 && h('span', { class: all > out ? 'bad' : 'sub', role: 'status' }, t('side.card_sum', { sum: won(all), out: won(out) })), h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), items?.length > 0 && btn(t('side.card_ok'), ok, 'main', { id: 'dialog-ok', disabled: all !== out })],
    }
  } })
  async function look(ai) {
    busy = ai
    failed = false
    d.draw()
    try { const r = await call('matches', { project: U.project, line: from.row.id, ai }); sets = r.items.filter((x) => sum(x.spendings.map((s) => s.total)) === out); failed = !!r.failed } catch (e) { errorText(e); failed = true }
    busy = false
    d.draw()
  }
  call('unpaid', { project: U.project }).then((r) => { items = r.items; d.draw(); if (items.length) look(false) }).catch((e) => { d.shut(); sayError(e) })
}

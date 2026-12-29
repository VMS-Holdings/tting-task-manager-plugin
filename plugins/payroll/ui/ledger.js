// The ledger tab: the month, its sums, the table of everybody, and what to look at before paying.
/** What is open or chosen here. `rows` keeps what each line was drawn from, so only a changed one is made again. */
const Lg = { q: '', dept: '', empty: false, issues: false, seen: false, menu: false, hid: '', rows: new Map(), shape: '', at: '' }
const FIRST_ISSUES = 5
const asCards = matchMedia('(max-width: 760px)')
const covers = matchMedia('(max-width: 1020px)')
for (const m of [asCards, covers]) m.addEventListener('change', () => { if (S && U.tab === 'ledger') drawLedger() })

const lineOf = (staff) => S.ledger.lines.find((x) => x.staff === staff)
const itemOf = (id) => S.ledger.items.find((i) => i.id === id)
const onEnter = (work) => (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); work() } }
/** `17,964,335원 → 18,638,467원` */
const fromTo = (from, to) => [h('span', { class: 'was' }, won(from)), ' → ', h('b', {}, won(to))]

const findBox = h('input', { type: 'search', id: 'ledger-q', autocomplete: 'off', oninput: () => { Lg.q = findBox.value; drawTable() } })
function makeLedger() {
  if (byId('ledger')) return
  put('view-ledger',
    h('div', { id: 'ledger-first', class: 'first' }),
    h('div', { id: 'ledger' }, h('div', { id: 'ledger-bar', class: 'bar' }), h('div', { id: 'ledger-grid' },
      h('div', { id: 'ledger-top' }, h('div', { id: 'applied', role: 'status' }), h('dl', { id: 'ledger-sums' }), h('div', { id: 'ledger-waits' })),
      h('div', { id: 'ledger-main' }, h('div', { id: 'ledger-find' }, findBox, h('span', { id: 'ledger-dept' }), h('span', { class: 'gap' }), h('span', { id: 'ledger-empty' })), h('div', { id: 'ledger-table' }), h('div', { id: 'ledger-rest' })),
      h('div', { id: 'ledger-side' }, h('section', { id: 'issues', class: 'card' }), h('section', { id: 'review-card', class: 'card' }), h('section', { id: 'memo-card', class: 'card' })),
      makeInput())))
}
function drawLedger() {
  makeLedger()
  const l = S.ledger
  show('ledger-first', !l)
  show('ledger', !!l)
  if (l) {
    drawBar()
    drawTop()
    drawFind()
    drawTable()
    drawRest()
    drawIssues()
    drawSide()
  } else drawLedgerFirst()
  drawInput()
  for (const d of [...dialogs]) d.fresh?.()
}

// ---------- before there is a ledger ----------
function drawLedgerFirst() {
  paint('ledger-first', [S.staff, S.can_sample, S.next_month], () => S.staff ? [
    h('h1', {}, t('ledger.first_month', { month: monthText(S.next_month) })), h('p', {}, t('ledger.first_month_body', { n: S.staff })),
    h('div', { class: 'acts' }, btn(t('ledger.make', { month: monthText(S.next_month) }), () => openNew(), 'accent', { id: 'new-ledger' }))]
    : [
      h('h1', {}, t('ledger.first_title')), lang !== 'ko' && h('p', {}, t('ledger.korea')),
      h('div', { class: 'acts' }, S.can_sample && btn(t('ledger.sample'), loadSample, 'accent', { id: 'load-sample' }), btn(t('ledger.roster'), () => openRoster(), '', { id: 'open-roster' }), btn(t('ledger.add_staff'), () => openPerson(null), '', { id: 'add-staff' }))])
}

// ---------- the month ----------
function drawBar() {
  const l = S.ledger
  paint('ledger-bar', [S.months, l.month, l.pay_day, l.closed, Lg.menu, inputOpen()], () => [
    select(l.month, S.months.map((m) => [m.month, m.closed ? `${monthText(m.month)} · ${t('ledger.closed')}` : monthText(m.month)]), (m) => goLedger(m), { id: 'month', 'aria-label': t('ledger.month') }),
    btn(t('ledger.new'), () => openNew(), '', { id: 'new-ledger' }),
    h('span', { class: 'pay-day' }, t('ledger.pay_day'), ' ', l.closed ? dayText(l.pay_day) : link(dayText(l.pay_day), openPayDay, { id: 'pay-day', 'aria-label': `${t('ledger.pay_day_edit')}: ${dayText(l.pay_day)}` })),
    l.closed ? h('span', { class: 'tag good' }, svg('lock', 12), t('ledger.closed')) : tag(t('ledger.open')),
    h('span', { class: 'gap' }),
    !l.closed && btn(t('input.title'), () => openInput(), inputOpen() ? '' : 'accent', { id: 'open-input' }),
    btn(t('ledger.slip'), () => openSlip(null), '', { id: 'open-slip' }),
    btn(t('ledger.export'), exportLedger, '', { id: 'export' }),
    l.closed ? btn(t('ledger.reopen'), openReopen, '', { id: 'reopen-ledger' }) : btn(t('ledger.close'), openClose, '', { id: 'close-ledger' }),
    ledgerMenu()])
}
function ledgerMenu() {
  const l = S.ledger
  const one = (key, text, work, cls = '') => h('button', { type: 'button', role: 'menuitem', class: cls, 'data-key': 'menu-' + key, onclick: () => { openMenu(false); work() } }, text)
  return h('div', { class: 'menu-of' }, icoBtn('dots', t('ledger.more'), () => openMenu(!Lg.menu), { id: 'ledger-more', 'aria-haspopup': 'menu', 'aria-expanded': String(Lg.menu) }),
    Lg.menu && h('div', { class: 'menu', role: 'menu', 'aria-label': t('ledger.more') },
      one('memo', t(l.memo ? 'ledger.memo_edit' : 'ledger.memo_add'), openMemo),
      !l.closed && one('members', t('ledger.members'), openMembers),
      !l.closed && one('delete', t('ledger.delete'), deleteLedger, 'bad')))
}
function openMenu(on) {
  Lg.menu = on
  drawBar()
  on ? document.querySelector('#ledger-bar .menu button').focus() : byId('ledger-more')?.focus()
}
document.addEventListener('click', (e) => { if (Lg.menu && !e.target.closest('.menu-of')) { Lg.menu = false; drawBar() } })
document.addEventListener('keydown', (e) => {
  if (!Lg.menu) return
  const all = [...document.querySelectorAll('#ledger-bar .menu button')], at = all.indexOf(document.activeElement)
  if (e.key === 'Escape') { e.preventDefault(); openMenu(false) }
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all.at((at + (e.key === 'ArrowDown' ? 1 : -1)) % all.length).focus() }
})

function drawTop() {
  const l = S.ledger, a = l.applied, key = a && `${l.month}:${a.n}:${a.from}:${a.to}`
  if (show('applied', !!a && !l.closed && Lg.hid !== key)) paint('applied', a, () => [
    h('p', {}, h('b', {}, t('input.applied', { n: a.n })), h('span', { class: 'num' }, t('total.net'), ' ', fromTo(a.from, a.to))),
    btn(t('common.undo'), undoDraft, 'small', { id: 'undo' }), icoBtn('x', t('common.close'), () => { Lg.hid = key; drawTop() }, { 'data-key': 'applied-x' })])
  const p = l.prev?.totals
  paint('ledger-sums', [l.totals, p], () => ['people', 'pay', 'deduct', 'net'].map((k) => {
    const diff = p && l.totals[k] - p[k]
    return h('div', { class: k }, h('dt', {}, t('total.' + k)), h('dd', { class: 'num' }, k === 'people' ? t('ledger.people', { n: l.totals[k] }) : won(l.totals[k])),
      p && h('dd', { class: 'hint num' }, diff ? t('ledger.than', { n: signed(diff) }) : t('ledger.same')))
  }))
  const n = l.draft?.rows.length, closed = l.closed || inputOpen()
  const what = closed ? null : S.jobs.read?.busy ? t('input.busy') : n ? t('ledger.draft_waits', { n }) : l.sample_text ? t('ledger.sample_waits') : null
  if (show('ledger-waits', !!what)) paint('ledger-waits', what, () => h('div', { class: 'note' }, h('span', {}, what), btn(t('ledger.look'), () => openInput(), 'small', { 'data-key': 'waits' })))
}

// ---------- the table ----------
function drawFind() {
  const l = S.ledger, depts = [...new Set(l.lines.map((x) => x.dept).filter(Boolean))].sort()
  if (!depts.includes(Lg.dept)) Lg.dept = ''
  show('ledger-find', l.lines.length > 0)
  findBox.placeholder = t('ledger.find')
  findBox.setAttribute('aria-label', t('ledger.find'))
  paint('ledger-dept', [depts, Lg.dept], () => depts.length > 1 && select(Lg.dept, [['', t('ledger.all_depts')], ...depts.map((d) => [d, d])], (v) => { Lg.dept = v; drawTable() }, { 'aria-label': t('common.dept'), 'data-key': 'dept' }))
}
function drawTable() {
  const l = S.ledger, used = new Set(l.lines.flatMap((x) => Object.keys(x.cells)))
  const none = l.items.filter((i) => !used.has(String(i.id))).length
  const items = l.items.filter((i) => Lg.empty || used.has(String(i.id)))
  const side = (k) => [...items.filter((i) => i.side === k), { id: k, side: k, name: t('total.' + k), sum: true }]
  const cols = [...side('pay'), ...side('deduct')], cards = asCards.matches
  paint('ledger-empty', [none, Lg.empty, cards], () => !cards && none > 0 && btn(Lg.empty ? t('ledger.empty_hide') : t('ledger.empty_show', { n: none }), () => { Lg.empty = !Lg.empty; drawTable() }, 'quiet small', { id: 'empty-items', 'aria-expanded': String(Lg.empty) }))

  const shape = JSON.stringify([lang, cards, cols.map((c) => [c.id, c.name, c.kind])]), place = byId('ledger-table')
  const at = place.contains(document.activeElement) ? handle(document.activeElement) : null
  if (shape !== Lg.shape) {
    Lg.shape = shape
    Lg.rows.clear()
    put('ledger-table', cards ? h('ul', { id: 'lines' }) : h('div', { class: 'scroll' }, h('table', { class: 'table' },
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('common.name')), cols.map((c) => h('th', { scope: 'col', class: 'num' + (c.sum ? ' sum' : '') }, c.name)), h('th', { scope: 'col', class: 'num net' }, t('total.net')))),
      h('tbody', { id: 'lines' }), h('tfoot', { id: 'line-sums' }))))
  }
  const q = Lg.q.replace(/\s/g, '').toLowerCase()
  const lines = l.lines.filter((x) => (!Lg.dept || x.dept === Lg.dept) && (!q || x.name.replace(/\s/g, '').toLowerCase().includes(q)))
  const list = byId('lines')
  lines.forEach((x, i) => {
    const key = JSON.stringify(x), had = Lg.rows.get(x.staff)
    const row = had?.key === key ? had : { key, el: cards ? lineCard(x) : lineRow(x, cols) }
    if (row !== had) { had?.el.replaceWith(row.el); Lg.rows.set(x.staff, row) }
    if (list.children[i] !== row.el) list.insertBefore(row.el, list.children[i] ?? null)
  })
  while (list.children.length > lines.length) list.lastChild.remove()
  if (!lines.length) list.append(cards ? h('li', { class: 'empty' }, noLines()) : h('tr', {}, h('td', { class: 'empty', colspan: cols.length + 2 }, noLines())))
  if (!cards) {
    put('line-sums', lines.length > 0 && h('tr', {}, h('th', { scope: 'row' }, t('ledger.sum', { n: lines.length })), cols.map((c) => {
      const all = lines.map((x) => c.sum ? x[c.id] : x.cells[c.id]?.amount ?? 0), time = isTime(c) ? Math.round(lines.reduce((n, x) => n + (x.cells[c.id]?.value ?? 0) * 100, 0)) / 100 : 0
      return h('td', { class: 'num' + (c.sum ? ' sum' : '') }, money(all.reduce((a, b) => a + b, 0)), time > 0 && h('small', {}, amountOf(c.kind, time)))
    }), h('td', { class: 'num net' }, money(lines.reduce((n, x) => n + x.net, 0)))))
    setStop(list.querySelector(`[data-cell="${Lg.at}"]`) ?? list.querySelector('[data-cell]'))
  }
  if (at && !place.contains(document.activeElement)) place.querySelector(at)?.focus({ preventScroll: true })
}
const isTime = (i) => i.kind === 'hours' || i.kind === 'days'
const noLines = () => S.ledger.lines.length ? t('ledger.not_found') : t('ledger.nobody')
/** The whole table is one stop of the Tab key; the arrows go from cell to cell. */
function setStop(el) {
  byId('lines').querySelector('[data-cell][tabindex="0"]')?.setAttribute('tabindex', '-1')
  if (!el) return
  el.tabIndex = 0
  Lg.at = el.dataset.cell
}
const cellBtn = (x, id, name, face, extra = {}) => h('button', { type: 'button', 'data-cell': `${x.staff}:${id}`, 'aria-label': [x.name, name, ...face.map((f) => f.textContent ?? f)].join(' '), ...extra }, face)
const whoOf = (x) => [h('b', {}, x.name), h('small', {}, [x.dept, x.title].filter(Boolean).join(' · ')), x.new && tag(t('ledger.came'), 'new')]
const netUnder = (x) => x.diff != null && h('small', {}, x.diff ? signed(x.diff) : t('ledger.no_diff'))
const termsBtn = (x) => btn(t('ledger.add_terms'), () => openPerson(x.staff), 'small', { 'data-key': 'terms-' + x.staff })
function lineRow(x, cols) {
  if (x.no_terms) return h('tr', {}, h('th', { scope: 'row' }, whoOf(x)), h('td', { colspan: cols.length }, h('span', { class: 'acts' }, h('span', { class: 'bad' }, t('ledger.no_terms')), termsBtn(x))), h('td', { class: 'num net' }, '-'))
  return h('tr', {}, h('th', { scope: 'row' }, whoOf(x)), cols.map((c) => {
    const k = c.sum ? { amount: x[c.id] } : x.cells[c.id] ?? { amount: 0 }
    const under = [isTime(c) && k.value != null && h('small', {}, amountOf(c.kind, k.value)), k.part && !k.set && h('small', { class: 'mark' }, t('ledger.part', { n: x.days?.[0] ?? 0, of: x.days?.[1] ?? 0 })), k.set && h('small', { class: 'mark' }, t('ledger.set'))].filter(Boolean)
    return h('td', { class: 'num' + (c.sum ? ' sum' : k.set ? ' set' : k.part ? ' part' : '') }, cellBtn(x, c.id, c.name, [money(k.amount), ...under], { tabindex: '-1' }))
  }), h('td', { class: 'num net' }, cellBtn(x, 'net', t('total.net'), [money(x.net), netUnder(x)].filter(Boolean), { tabindex: '-1' })))
}
function lineCard(x) {
  const one = (k) => cellBtn(x, k, t('total.' + k), [h('span', { class: 'label' }, t('total.' + k)), ' ', h('span', { class: 'num' }, money(x[k]))])
  return h('li', { class: 'card line' }, h('div', { class: 'who' }, whoOf(x)), x.no_terms ? h('div', { class: 'acts' }, h('span', { class: 'bad' }, t('ledger.no_terms')), termsBtn(x))
    : [cellBtn(x, 'net', t('total.net'), [h('span', { class: 'label' }, t('total.net')), ' ', h('b', { class: 'num' }, won(x.net)), netUnder(x)].filter(Boolean), { class: 'net' }), h('div', { class: 'two' }, one('pay'), one('deduct'))])
}
document.addEventListener('click', (e) => {
  const cell = e.target.closest?.('#lines [data-cell]')
  if (!cell) return
  const [staff, item] = cell.dataset.cell.split(':')
  if (!asCards.matches) setStop(cell)
  cell.focus({ preventScroll: true })
  openBasis(Number(staff), Number(item) || item)
})
document.addEventListener('keydown', (e) => {
  const cell = e.target.closest?.('tbody#lines [data-cell]')
  if (!cell || e.ctrlKey || e.metaKey || e.altKey) return
  const row = cell.closest('tr'), all = [...row.querySelectorAll('[data-cell]')], at = all.indexOf(cell)
  const beside = (way) => { let r = row; do r = r[way]; while (r && !r.querySelector('[data-cell]')); return r?.querySelectorAll('[data-cell]')[at] }
  const to = { ArrowLeft: () => all[at - 1], ArrowRight: () => all[at + 1], ArrowUp: () => beside('previousElementSibling'), ArrowDown: () => beside('nextElementSibling'), Home: () => all[0], End: () => all.at(-1) }[e.key]
  if (!to) return
  e.preventDefault()
  const next = to()
  if (next) { setStop(next); next.focus() }
})

function drawRest() {
  const l = S.ledger
  const gone = l.gone.filter((x) => !l.out.some((o) => o.staff === x.staff))
  paint('ledger-rest', [l.out, gone, l.closed], () => [
    l.out.length > 0 && h('p', { class: 'hint' }, t('ledger.out'), ' ', l.out.map((x) => h('span', { class: 'one' }, x.name, !l.closed && [' ', link(t('ledger.put_back'), () => once('members', () => change('ledger.save', { month: l.month, put_back: [x.staff] })), { 'data-key': 'back-' + x.staff, 'aria-label': `${t('ledger.put_back')}: ${x.name}` })]))),
    gone.length > 0 && h('p', { class: 'hint' }, t('ledger.gone'), ' ', gone.map((x) => h('span', { class: 'one num' }, `${x.name} ${won(x.net)}`)))])
}

// ---------- what to look at ----------
const leaveSeen = (i, seen) => change('issue.see', { month: S.ledger.month, id: i.id, seen })
function issueActs(i) {
  const act = (name, text, work) => btn(text, work, 'small', { 'data-key': `${i.id}/${name}` })
  const pass = (key) => act('pass', t(key), () => once(i.id, async () => { await leaveSeen(i, true); say(t('ledger.passed'), { ms: 8000, act: [t('common.undo'), () => once(i.id, () => leaveSeen(i, false))] }) }))
  switch (i.kind) {
    case 'no_terms': return [act('do', t('ledger.add_terms'), () => openPerson(i.staff))]
    case 'negative': return [act('do', t('ledger.do_deduct'), () => openBasis(i.staff, 'deduct'))]
    case 'missing': return [act('do', t(itemOf(i.item)?.kind === 'days' ? 'ledger.do_days' : 'ledger.do_hours'), () => openBasis(i.staff, i.item)), pass('ledger.do_none')]
    case 'jump': return [act('do', t('ledger.do_diff'), () => openReview(i.staff)), pass('ledger.do_seen')]
    case 'min_wage': return [act('do', t('ledger.do_terms'), () => openPerson(i.staff)), pass('ledger.do_seen')]
    case 'child_taxed': return [act('do', t('ledger.do_terms'), () => openPerson(i.staff))]
    case 'low_times': return [act('do', t('ledger.do_item'), () => go('setup'))]
    case 'rates': return [act('do', t('ledger.do_rates'), () => go('setup'))]
    default: return i.passes ? [pass('ledger.do_seen')] : []
  }
}
function drawIssues() {
  const l = S.ledger
  if (!show('issues', !l.closed && l.lines.length > 0)) return
  const left = l.issues.filter((i) => !i.seen), seen = l.issues.filter((i) => i.seen), rest = left.length - FIRST_ISSUES
  const one = (i, acts) => h('li', { 'data-issue': i.id, class: i.blocks ? 'blocks' : '', tabindex: '-1' }, h('p', {}, i.text), h('div', { class: 'acts' }, acts))
  paint('issues', [l.issues, Lg.issues, Lg.seen, l.month], () => [
    h('header', {}, h('h2', {}, left.length ? t('ledger.issues', { n: left.length }) : t('ledger.issues_none'))),
    left.length > 0 && h('ul', {}, (Lg.issues ? left : left.slice(0, FIRST_ISSUES)).map((i) => one(i, issueActs(i)))),
    rest > 0 && btn(Lg.issues ? t('ledger.less') : t('ledger.rest', { n: rest }), () => { Lg.issues = !Lg.issues; drawIssues() }, 'quiet small', { 'data-key': 'issues-more', 'aria-expanded': String(Lg.issues) }),
    seen.length > 0 && btn([h('span', { class: 'turn' + (Lg.seen ? ' on' : '') }, svg('right', 14)), t('ledger.seen', { n: seen.length })], () => { Lg.seen = !Lg.seen; drawIssues() }, 'quiet small', { 'data-key': 'issues-seen', 'aria-expanded': String(Lg.seen) }),
    Lg.seen && h('ul', { class: 'seen' }, seen.map((i) => one(i, btn(t('ledger.see_again'), () => once(i.id, () => leaveSeen(i, false)), 'small', { 'data-key': i.id + '/again' }))))])
}
/** To one thing to look at, wherever it is in the list. */
function goIssue(id) {
  const i = S.ledger.issues.find((x) => x.id === id)
  if (!i) return
  if (i.seen) Lg.seen = true; else Lg.issues = true
  drawIssues()
  const el = document.querySelector(`[data-issue="${CSS.escape(id)}"]`)
  el?.scrollIntoView({ block: 'center' })
  el?.focus({ preventScroll: true })
}
function drawSide() {
  const l = S.ledger, r = l.review
  if (show('review-card', l.lines.length > 0)) paint('review-card', [!!r, r?.stale, S.jobs.review?.busy], () => [
    h('header', {}, h('h2', {}, t('review.title')), h('span', { class: 'gap' }), btn([S.jobs.review?.busy && spin(), t(r ? 'review.open_made' : 'review.open')], () => openReview(), 'small', { id: 'open-review', 'aria-label': `${t('review.title')} ${t(r ? 'review.open_made' : 'review.open')}` })),
    h('p', { class: 'hint' }, S.jobs.review?.busy ? t('review.busy') : r?.stale ? t('review.stale') : t('review.about'))])
  if (show('memo-card', !!l.memo)) paint('memo-card', l.memo, () => [h('header', {}, h('h2', {}, t('ledger.memo')), h('span', { class: 'gap' }), icoBtn('pencil', t('ledger.memo_edit'), openMemo, { 'data-key': 'memo-edit' })), h('p', { class: 'said-text' }, l.memo)])
}

// ---------- making, changing, closing ----------
async function openNew(month = S.next_month) {
  const had = new Set(S.months.map((m) => m.month)), last = monthPlus([month, S.next_month, S.today.slice(0, 7)].sort().at(-1), 12), free = []
  for (let m = '2026-01'; m <= last; m = monthPlus(m, 1)) if (!had.has(m)) free.push(m)
  const at = { month: had.has(month) ? S.next_month : month, hours: false, once: false, look: null, bad: null }, day = h('input', { type: 'date', id: 'new-day' })
  const look = async () => {
    const mine = at.month, seen = await call('ledger.preview', { month: mine })
    if (at.month !== mine) return
    Object.assign(at, { look: seen, bad: null })
    day.value = seen.pay_day
  }
  const make = () => once('new', async () => {
    at.bad = null
    try {
      const { month } = await change('ledger.new', { month: at.month, pay_day: day.value, hours: at.hours, once: at.once })
      d.close(true)
      await goLedger(month)
    } catch (e) { at.bad = errorText(e); d.draw() }
  })
  try { await look() } catch (e) { return sayError(e) }
  const d = openDialog({ id: 'new', title: t('ledger.new_title'), make: (close) => ({
    body: [h('div', { class: 'form' },
      field(t('ledger.month'), select(at.month, free.map((m) => [m, monthText(m)]), (m) => { at.month = m; look().then(() => d.draw(), sayError) }, { id: 'new-month', 'data-first': true })),
      field(t('ledger.pay_day'), day)),
    h('p', { class: 'dialog-line' }, at.look.people ? t('ledger.new_people', { n: at.look.people }) : t('ledger.new_nobody')),
    at.look.hours > 0 && check(t('ledger.new_hours', { month: monthText(at.look.from), n: at.look.hours }), at.hours, (on) => { at.hours = on }, { id: 'new-hours' }),
    at.look.once > 0 && check(t('ledger.new_once', { month: monthText(at.look.from), n: at.look.once }), at.once, (on) => { at.once = on }, { id: 'new-once' }),
    at.bad && h('p', { class: 'bad', role: 'alert' }, at.bad)],
    foot: [btn(t('common.cancel'), close), btn(t('ledger.create'), make, 'accent', { id: 'new-create' })] }) })
}
/** A window with one field, saved into the ledger. */
function openOne(id, title, input, body, args) {
  const was = input.value
  let bad = null
  const save = () => once(id, async () => {
    try { await change('ledger.save', { month: S.ledger.month, ...args() }); d.close(true); say(t('common.saved')) } catch (e) { bad = errorText(e); d.draw() }
  })
  if (input.tagName === 'INPUT') input.addEventListener('keydown', onEnter(save))
  const d = openDialog({ id, title, guard: () => input.value !== was, make: (close) => ({ body: [body, bad && h('p', { class: 'bad', role: 'alert' }, bad)], foot: [btn(t('common.cancel'), () => close()), btn(t('common.save'), save, 'accent', { id: id + '-save' })] }) })
}
function openPayDay() {
  const day = h('input', { type: 'date', id: 'day-value', value: S.ledger.pay_day, 'data-first': true })
  openOne('day', t('ledger.pay_day_edit'), day, field(t('ledger.pay_day'), day, { hint: t('ledger.pay_day_hint') }), () => ({ pay_day: day.value }))
}
function openMemo() {
  const memo = h('textarea', { id: 'memo-text', rows: 6, maxlength: 500, value: S.ledger.memo, 'data-first': true })
  openOne('memo', t('ledger.memo'), memo, field(t('ledger.memo'), memo, { hint: t('ledger.memo_hint') }), () => ({ memo: memo.value }))
}
function openMembers() {
  const l = S.ledger, was = new Set(l.out.map((x) => x.staff)), out = new Set(was)
  const all = [...l.lines.map((x) => [x.staff, [x.name, x.dept].filter(Boolean).join(' · ')]), ...l.out.map((x) => [x.staff, x.name])]
  const moved = () => ({ leave_out: [...out].filter((id) => !was.has(id)), put_back: [...was].filter((id) => !out.has(id)) })
  const dirty = () => Object.values(moved()).some((x) => x.length)
  const d = openDialog({ id: 'members', title: t('ledger.members'), guard: dirty, make: (close) => ({
    body: [h('p', { class: 'hint' }, t('ledger.members_hint')), h('ul', { class: 'members' }, all.map(([id, name]) => h('li', {}, check(name, !out.has(id), (on) => { on ? out.delete(id) : out.add(id) }, { 'data-key': 'member-' + id }))))],
    foot: [btn(t('common.cancel'), () => close()), btn(t('common.save'), () => once('members', async () => { if (dirty()) await change('ledger.save', { month: l.month, ...moved() }); d.close(true) }), 'accent', { id: 'members-save' })] }) })
}
async function deleteLedger() {
  const { month } = S.ledger
  if (!await confirmAsk(t('ledger.delete_title', { month: monthText(month) }), t('ledger.delete_body'), t('common.delete'), true)) return
  await once('delete', () => change('ledger.delete', { month }))
}
async function exportLedger() {
  if (await confirmAsk(t('ledger.export_title'), t('common.has_pay'), t('ledger.export_ok'))) await once('export', () => saveFiles({ what: 'ledger', month: S.ledger.month }))
}

function openClose() {
  const { month } = S.ledger, next = monthPlus(month, 1)
  let done = false
  const close = () => once('close', async () => {
    const { closed } = await change('ledger.close', { month, anyway: true })
    done = closed
    d.draw()
  })
  const d = openDialog({ id: 'close', title: t('ledger.close_title', { month: monthText(month) }), make: (shut) => {
    const l = S.ledger
    if (done) return {
      body: h('p', { role: 'status' }, t('ledger.close_done')),
      foot: [!S.months.some((m) => m.month === next) && btn(t('ledger.make_next'), () => { shut(true); openNew(next) }, '', { id: 'close-next' }), btn(t('ledger.slips'), () => { shut(true); openSlip(null) }, 'accent', { id: 'close-slip' })] }
    const left = l.issues.filter((i) => !i.seen), stop = !l.lines.length || left.some((i) => i.blocks)
    return {
      body: [
        h('p', { class: 'num' }, `${t('ledger.people', { n: l.totals.people })} · ${t('total.net')} `, h('b', {}, won(l.totals.net))),
        h('p', { class: 'hint' }, t('ledger.close_body')),
        l.draft?.rows.length > 0 && h('p', { class: 'note warn' }, t('ledger.draft_waits', { n: l.draft.rows.length })),
        !l.lines.length && h('p', { class: 'note warn' }, t('error.close_nobody')),
        left.length > 0 && [h('h3', {}, t('ledger.issues', { n: left.length })), h('ul', { class: 'left' }, left.map((i) => h('li', { class: i.blocks ? 'blocks' : '' }, i.text)))]],
      foot: [btn(t('common.cancel'), () => shut()), btn(t(left.length ? 'ledger.close_anyway' : 'ledger.close'), close, 'accent', { id: 'close-go', disabled: stop })] }
  } })
  let seen = JSON.stringify(S.ledger)
  d.fresh = () => { const now = JSON.stringify(S.ledger); if (now !== seen && !done && S.ledger) { seen = now; d.draw() } }
}
async function openReopen() {
  const { month } = S.ledger
  let r
  try { r = await call('ledger.reopen_check', { month }) } catch (e) { return sayError(e) }
  openDialog({ id: 'reopen', title: t('ledger.reopen_title', { month: monthText(month) }), make: (shut) => ({
    body: r.changes.length ? [
      h('p', {}, t('ledger.reopen_changes', { n: r.changes.length })), h('p', { class: 'num' }, t('total.net'), ' ', fromTo(r.from, r.to)),
      h('ul', { class: 'left' }, r.changes.map((c) => h('li', { class: 'num' }, h('b', {}, c.name), ' ', c.from == null ? t('why.new') : won(c.from), ' → ', c.to == null ? t('why.gone') : won(c.to))))]
      : h('p', {}, t('ledger.reopen_same')),
    foot: [btn(t('common.cancel'), () => shut()), btn(t('ledger.reopen'), () => once('reopen', async () => { await change('ledger.reopen', { month }); shut(true) }), 'accent', { id: 'reopen-go' })] }) })
}

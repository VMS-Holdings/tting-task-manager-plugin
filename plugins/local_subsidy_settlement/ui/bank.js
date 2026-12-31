// The bank tab: what is asked for, the rows, what is picked, and the suggestions. The panel beside it is side.js.
const PAGE = 200
const NO_FILTER = { show: 'all', account: null, category: null, from: '', to: '', min: null, max: null, q: '', only: null }
const BANK = { ...NO_FILTER, project: null, rows: [], total: 0, in: 0, out: 0, more: false, wide: false, picked: new Set(), last: null, ai: null, asking: null, turn: 0, reading: false }

/** A button inside of which there is a picture too. */
const icoText = (icon, text, onclick, cls = '', extra = {}) => btn([svg(icon, 14), text], onclick, cls, extra)
const isLine = (r) => r.type === 'line'
const ref = ({ id, rev }) => ({ id, rev })
const manyAccounts = () => P().accounts.length > 1
const accountName = (id) => { const a = P().accounts.find((x) => x.id === id); return a ? t(`account.${a.kind}`) : '' }
/** The year only where it is not the one of the project. */
const shortDate = (d) => (d.startsWith(`${P().year}-`) ? d.slice(5) : d)
const KINDS_IN = ['grant', 'own', 'interest', 'refund', 'vat', 'income', 'move', 'unrelated']
const KINDS_OUT = ['spend', 'interest', 'giveback', 'move', 'unrelated']
const kindsOf = (r) => (r.in > 0 ? KINDS_IN : KINDS_OUT)

// ---------- reading ----------
const asked = () => {
  const { show, account, category, from, to, min, max, q, only } = BANK
  return { project: U.project, show, ...Object.fromEntries(Object.entries({ account, category, from, to, min, max, q: q.trim(), only }).filter(([, v]) => v != null && v !== '' && !Number.isNaN(v))) }
}
/** Reads as many rows as were on the screen, so that a change elsewhere does not shorten the list. */
async function readRows() {
  const mine = ++BANK.turn
  if (BANK.project !== U.project) resetBank()
  const args = asked(), want = Math.max(PAGE, BANK.rows.length)
  let r = await call('lines', args)
  const rows = [...r.rows]
  while (r.more && rows.length < want && mine === BANK.turn) { r = { ...r, ...await call('lines', { ...args, offset: rows.length }) }; if (!r.rows.length) break; rows.push(...r.rows) }
  if (mine !== BANK.turn) return false
  Object.assign(BANK, { rows, total: r.total, in: r.in, out: r.out, more: !!r.more })
  const there = new Set(rows.map((x) => x.key))
  for (const k of BANK.picked) if (!there.has(k)) BANK.picked.delete(k)
  return true
}
async function readMore() {
  if (BANK.reading || !BANK.more) return
  BANK.reading = true
  const mine = BANK.turn
  try {
    const r = await call('lines', { ...asked(), offset: BANK.rows.length })
    if (mine !== BANK.turn) return
    const there = new Set(BANK.rows.map((x) => x.key))
    BANK.rows.push(...r.rows.filter((x) => !there.has(x.key)))
    BANK.more = !!r.more && r.rows.length > 0
    drawAround(drawList)
  } catch (e) { sayError(e) } finally { BANK.reading = false }
}
function resetBank() {
  if (BANK.ai) BANK.ai = null
  Object.assign(BANK, NO_FILTER, { project: U.project, rows: [], total: 0, in: 0, out: 0, more: false, wide: false, last: null })
  BANK.picked.clear()
  SIDE.drafts.clear()
}

// ---------- asking for less ----------
let typing
/** Only the list is drawn again: the field that is being typed in stays the same element, also in the middle of a character. */
async function askAgain() {
  clearTimeout(typing)
  try { if (await readRows() && byId('list')) drawAround(drawList) } catch (e) { sayError(e) }
}
const askSoon = () => { clearTimeout(typing); typing = setTimeout(askAgain, 250) }
/** For what is pressed and not typed: the fields change too. */
async function filterBy(change) {
  Object.assign(BANK, change)
  clearTimeout(typing)
  TYPED.field = null
  try { if (await readRows()) drawAround(draw) } catch (e) { sayError(e) }
}
const clearFilters = () => filterBy({ ...NO_FILTER, show: BANK.show })

function toolbar() {
  return h('div', { class: 'tools' },
    btn(t('bank.import'), () => openImport(), 'main', { id: 'import' }),
    btn(t('bank.add'), () => openLine(), '', { id: 'add-line' }),
    btn(t('bank.book_only'), () => openSpending(), '', { id: 'add-spending' }),
    h('button', { class: 'btn', type: 'button', id: 'ai-fill', onclick: fillWithAi, 'aria-describedby': 'ai-note' }, aiText()),
    h('span', { class: 'gap' }),
    h('input', { class: 'search', id: 'q', type: 'search', maxlength: 100, placeholder: t('bank.search'), 'aria-label': t('bank.search'), value: BANK.q, oninput: (e) => { BANK.q = e.target.value; askSoon() } }),
    icoText('filter', t('bank.filter'), () => { BANK.wide = !BANK.wide; drawAround(draw); if (BANK.wide) byId('f-category')?.focus() }, '', { id: 'filter', 'aria-expanded': BANK.wide }))
}
function filterFields() {
  if (!BANK.wide) return null
  const day = (id, key) => h('input', { type: 'date', id, value: BANK[key], max: '2100-12-31', onchange: (e) => { BANK[key] = e.target.value; askSoon() } })
  const sumOf = (id, key) => money(BANK[key], (n) => { BANK[key] = n; askSoon() }, { id })
  const one = (label, control) => h('div', { class: 'ask' }, h('label', { for: control.id }, label), control)
  return h('div', { class: 'asks', id: 'asks' },
    one(t('bank.category'), select([['', t('bank.any_category')], ...P().categories.map((c) => [c.id, c.name])], BANK.category ?? '', (v) => { BANK.category = Number(v) || null; askAgain() }, { id: 'f-category' })),
    one(t('bank.from'), day('f-from', 'from')), one(t('bank.to'), day('f-to', 'to')),
    one(t('bank.min'), sumOf('f-min', 'min')), one(t('bank.max'), sumOf('f-max', 'max')))
}
function showBar() {
  const n = S.counts
  const show = (key, count) => h('button', { type: 'button', id: `show-${key}`, 'aria-pressed': BANK.show === key && !BANK.only, onclick: () => filterBy({ show: key, only: null }) }, t(`bank.show_${key}`), count != null && ' ', count != null && (key === 'todo' && count ? h('i', {}, comma(count)) : comma(count)))
  return [
    manyAccounts() && select([['', t('account.all')], ...P().accounts.map((a) => [a.id, t(`account.${a.kind}`)])], BANK.account ?? '', (v) => filterBy({ account: Number(v) || null }), { id: 'f-account', 'aria-label': t('account.label') }),
    h('div', { class: 'seg', role: 'group', 'aria-label': t('bank.filter') }, show('all'), show('todo', n.todo), show('unpaid', n.unpaid), show('cancel', n.cancel)),
    n.guess_all > 0 && h('span', { class: 'hints' }, t('bank.guesses', { n: n.guess_all }), btn(t('bank.take_all'), takeAll, 'small', { id: 'take-all' })),
    n.todo > 0 && h('span', { class: 'sub note' + (n.guess_all > 0 || manyAccounts() ? ' under' : ''), id: 'ai-note' }, t('bank.ai_note')),
    h('span', { class: 'gap' }),
    h('span', { class: 'sub', id: 'summary', role: 'status' }, t('bank.summary', { n: BANK.total, in: won(BANK.in), out: won(BANK.out) })),
  ]
}
/** What the rows are asked by now, each of which can be let go. */
function chips() {
  const { category, from, to, min, max, q, only } = BANK
  const has = (n) => n != null && !Number.isNaN(n)
  const all = [
    only && [t('bank.selected', { n: only.length }), { only: null }],
    q.trim() && [`‘${q.trim()}’`, { q: '' }],
    category && [P().categories.find((c) => c.id === category)?.name ?? t('bank.category'), { category: null }],
    (from || to) && [`${from} ~ ${to}`.trim(), { from: '', to: '' }],
    (has(min) || has(max)) && [`${has(min) ? won(min) : ''} ~ ${has(max) ? won(max) : ''}`.trim(), { min: null, max: null }],
  ].filter(Boolean)
  if (!all.length) return null
  return h('div', { class: 'chips' }, all.map(([name, without]) => h('button', { class: 'chip', type: 'button', 'aria-label': t('bank.drop_filter', { name }), onclick: () => filterBy(without) }, h('span', {}, name), svg('x', 12))),
    h('button', { class: 'link', type: 'button', onclick: clearFilters }, t('bank.clear')))
}

// ---------- rows ----------
const needs = (r) => isLine(r) && (r.kind === 'none' || ((r.kind === 'spend' || r.kind === 'refund') && r.left > 0))
const over = (r) => r.over && h('span', { class: 'tag warn' }, t('bank.over'))
const undone = (r) => r.state !== 'none' && h('span', { class: 'tag' }, t(`bank.${r.state}`))
function kindCell(r) {
  const act = (text, on, name) => h('button', { class: 'btn small act', type: 'button', 'aria-label': `${text}: ${name}`, onclick: on }, text)
  if (r.spent.length && r.kind !== 'refund') {
    const names = [...new Set(r.spent.map((s) => s.name))].join(', ')
    return h('div', { class: 'kinds' }, h('div', { class: 'made', title: names }, h('span', {}, names), mix(FUNDS.map((n) => sum(r.spent.map((s) => s.amount[n - 1]))))),
      undone(r), over(r), !isLine(r) && h('span', { class: 'tag warn unpaid' }, t('bank.unpaid')), isLine(r) && r.left > 0 && h('span', { class: 'tag warn' }, t('bank.left', { amount: won(r.left) })))
  }
  const g = r.guess
  if (r.kind === 'none' && g) {
    const ready = g.kind === 'spend' ? !!g.category : g.kind !== 'refund'
    return h('div', { class: 'kinds' }, h('span', { class: 'tag guess' }, t('bank.guess', { kind: g.kind === 'spend' && g.category ? g.name : t(`kind.${g.kind}`) })),
      ready ? act(t('bank.yes'), () => takeOne(r), r.memo) : act(t(g.kind === 'refund' ? 'bank.pick_spending' : 'bank.pick_category'), () => openRow(r.key), r.memo))
  }
  if (r.kind === 'none') return h('span', { class: 'tag none' }, t('kind.none'))
  const open = (r.kind === 'spend' || r.kind === 'refund') && r.left > 0
  const part = open && r.left < (r.in || r.out)
  return h('div', { class: 'kinds' }, h('span', { class: 'tag' }, t(`kind.${r.kind}`)), undone(r),
    part && h('span', { class: 'tag warn' }, t('bank.left', { amount: won(r.left) })),
    open && !part && act(t(r.kind === 'refund' ? 'bank.pick_spending' : 'bank.pick_category'), () => openRow(r.key), r.memo))
}
const titleOf = (r) => r.memo || r.party || r.spent[0]?.text || r.spent[0]?.party || t(`kind.${r.kind}`)
function underOf(r) {
  const told = r.spent.map((s) => s.text).filter(Boolean).join(', ') || r.party || r.note
  return told === titleOf(r) ? r.spent[0]?.party || '' : told
}
function rowOf(r) {
  const name = titleOf(r), under = underOf(r), on = U.open === r.key
  return [
    r.gap ? h('tr', { class: 'gapped' }, h('td', { colspan: 7 }, h('span', {}, svg('warn', 14), t('bank.gap', { amount: won(Math.abs(r.gap)) })))) : null,
    h('tr', { 'data-id': r.key, class: [needs(r) && 'todo', on && 'on', BANK.picked.has(r.key) && 'picked'].filter(Boolean).join(' ') || null, 'aria-current': on ? 'true' : null, onclick: (e) => { if (!e.target.closest('button, input, label')) openRow(r.key) } },
      h('td', { class: 'tick' }, h('label', {}, h('input', { type: 'checkbox', checked: BANK.picked.has(r.key), 'aria-label': t('bank.pick_row', { name: `${shortDate(r.date)} ${name}` }), onclick: (e) => pick(r.key, e.target.checked, e.shiftKey) }))),
      h('td', { class: 'day' }, h('time', { datetime: r.date, title: [r.date, r.time].filter(Boolean).join(' ') }, shortDate(r.date))),
      h('td', { class: 'what' }, h('button', { class: under ? 'open' : 'open alone', type: 'button', title: name, 'aria-expanded': on, onclick: () => openRow(r.key) }, under ? name : h('span', {}, name)), under && h('span', { title: under }, under)),
      h('td', { class: 'num in' }, r.in ? won(r.in) : ''),
      h('td', { class: 'num' }, r.out ? won(r.out) : ''),
      h('td', { class: 'num bal' }, isLine(r) ? h('span', { class: 'sub' }, won(r.balance)) : h('span', { class: 'tag warn' }, t('bank.unpaid'))),
      h('td', { class: 'kindcol' }, kindCell(r))),
  ]
}
function table() {
  const all = BANK.rows.length > 0 && BANK.rows.every((r) => BANK.picked.has(r.key))
  const box = h('input', { type: 'checkbox', id: 'pick-all', checked: all, 'aria-label': t('bank.pick_all'), onclick: (e) => { BANK.picked = new Set(e.target.checked ? BANK.rows.map((r) => r.key) : []); drawPicked() } })
  box.indeterminate = !all && BANK.picked.size > 0
  const th = (text, cls) => h('th', { scope: 'col', class: cls }, text)
  return h('table', { class: 'rows', 'aria-label': t('tab.bank') },
    h('thead', {}, h('tr', {}, h('th', { scope: 'col', class: 'tick' }, h('label', {}, box)), th(t('bank.date'), 'day'), th(t('bank.memo')), th(t('bank.in'), 'num'), th(t('bank.out'), 'num'), th(t('bank.balance'), 'num bal'), th(t('bank.kind_fund'), 'kindcol'))),
    h('tbody', { id: 'rows' }, BANK.rows.map(rowOf)))
}
const nothing = () => h('div', { class: 'nothing' }, h('p', {}, t('bank.nothing')), btn(t('bank.clear'), () => filterBy({ ...NO_FILTER }), '', { id: 'clear-filters' }))
const listBody = () => (BANK.rows.length ? [table(), BANK.more && h('div', { class: 'moreline' }, btn(t('act.more'), readMore, 'small', { id: 'more-rows' }))] : [nothing()])
function drawList() {
  put('bank-bar', showBar())
  put('bank-chips', chips())
  put('list', listBody())
  put('bulk', bulkBar())
}

// ---------- several at once ----------
function pick(key, on, range) {
  const keys = BANK.rows.map((r) => r.key), a = keys.indexOf(BANK.last), b = keys.indexOf(key)
  for (const k of range && a >= 0 ? keys.slice(Math.min(a, b), Math.max(a, b) + 1) : [key]) on ? BANK.picked.add(k) : BANK.picked.delete(k)
  BANK.last = key
  drawPicked()
}
/** Only the marks and the bar: a list of thousands is not built again for one tick. */
function drawPicked() {
  for (const tr of byId('rows')?.querySelectorAll('tr[data-id]') ?? []) {
    const on = BANK.picked.has(tr.dataset.id)
    tr.classList.toggle('picked', on)
    tr.querySelector('input').checked = on
  }
  const box = byId('pick-all'), n = BANK.picked.size
  if (box) { box.checked = n > 0 && n === BANK.rows.length; box.indeterminate = n > 0 && n < BANK.rows.length }
  put('bulk', bulkBar())
}
const dropPicks = () => { BANK.picked.clear(); BANK.last = null; drawPicked() }
function bulkBar() {
  const rows = BANK.rows.filter((r) => BANK.picked.has(r.key)), total = rows.length
  if (!total) return []
  const lines = rows.filter(isLine), outs = lines.filter((r) => r.out > 0)
  const some = (n) => (n < total ? t('bank.only_some', { total, n }) : null)
  const kinds = [...new Set([...KINDS_IN, ...KINDS_OUT])].map((k) => [k, lines.filter((r) => kindsOf(r).includes(k))]).filter(([, can]) => can.length)
  return [h('div', { class: 'bulk', role: 'toolbar', 'aria-label': t('bank.selected', { n: total }) },
    h('b', {}, t('bank.selected', { n: total })),
    btn([t('bank.set_kind'), svg('down', 14)], (e) => menu(e.currentTarget, [...kinds.map(([k, can]) => ({ text: t(`kind.${k}`), sub: some(can.length), id: `kind-${k}`, on: () => bulkKind(can, k) })), null, { text: t('kind.none'), sub: some(lines.length), id: 'kind-none', on: () => bulkKind(lines, 'none') }]), 'small', { id: 'bulk-kind', 'aria-haspopup': 'menu', disabled: !lines.length }),
    btn([t('bank.set_category'), svg('down', 14)], (e) => menu(e.currentTarget, P().categories.length ? P().categories.map((c) => ({ text: c.name, sub: some(outs.length), on: () => bulkCategory(outs, c.id) })) : [{ text: t('side.make_category'), on: () => moveTo('project') }]), 'small', { id: 'bulk-category', 'aria-haspopup': 'menu', disabled: !outs.length }),
    btn(t('bank.delete'), () => bulkDelete(lines), 'small danger', { id: 'bulk-delete', disabled: !lines.length }),
    lines.length < total && h('span', { class: 'sub' }, t('bank.only_some', { total, n: lines.length })),
    icoBtn('x', t('bank.clear_selection'), dropPicks, { id: 'bulk-close' }))]
}
/** What came loose from the bank lines is told together with what was done. */
const told = (text, r) => [text, r.unlinked > 0 && t('bank.unlinked', { n: r.unlinked })].filter(Boolean).join('. ')
async function bulk(method, args, say) {
  const r = await change(method, args)
  if (!r) return
  dropPicks()
  sayUndo(told(say(r), r), r.undo)
}
async function bulkKind(rows, kind) {
  const loose = kind === 'spend' ? 0 : sum(rows.filter((r) => r.kind === 'spend').map((r) => r.spent.length))
  if (loose && !await confirmAsk(t('bank.set_kind'), t('side.unlink_first', { n: loose }), t('bank.set_kind'))) return
  await bulk('lines.kind', { rows: rows.map(ref), kind }, (r) => t('bank.changed', { n: r.n }))
}
const bulkCategory = (rows, category) => bulk('lines.category', { project: U.project, rows: rows.map(ref), category }, (r) => t('bank.changed', { n: r.n }))
const bulkDelete = (rows) => bulk('lines.delete', { rows: rows.map(ref) }, (r) => t('bank.deleted', { n: r.n }))

// ---------- suggestions ----------
async function takeOne(row) {
  const r = await change('lines.take', { project: U.project, rows: [ref(row)], spend: true })
  if (r) sayUndo(t('bank.taken', { n: r.n }), r.undo)
}
async function takeAll() {
  const r = await change('lines.take', { project: U.project, spend: true })
  if (r) sayUndo(t('bank.taken', { n: r.n }), r.undo)
}
const aiText = () => (BANK.ai ? [spin(), `${t('bank.ai_running', { total: BANK.ai.total, done: BANK.ai.done })} · ${t('act.stop')}`] : [svg('sparkle', 14), t('bank.ai')])
const drawAi = () => { if (byId('ai-fill')) put('ai-fill', aiText()) }
/**
 * Asks forty lines at a time and shows each answer at once. It goes past `change`, which lets one change through at a time:
 * the person goes on working meanwhile. Pressed again, it stops; what is still on its way is kept when it comes.
 */
async function fillWithAi() { return BANK.ai ? stopAi() : runAi(undefined) }
function stopAi() { BANK.ai = null; drawAi() }
async function runAi(after) {
  if (!S.counts.todo) return say(t('bank.ai_none'))
  const run = BANK.ai = { total: S.counts.todo, done: 0, got: 0, failed: 0 }
  const project = U.project
  let from = after
  drawAi()
  try {
    await BANK.asking?.catch(() => {})
    while (BANK.ai === run) {
      BANK.asking = call('suggest', { project, ...(from == null ? {} : { after: from }) })
      const r = await BANK.asking
      run.done += r.asked
      run.got += r.got
      run.failed += r.failed
      run.total = Math.max(run.done, run.done + (r.left ?? 0))
      if (BANK.ai === run) drawAi()
      await refresh()
      if (r.next == null) break
      from = r.next
    }
    if (BANK.ai !== run) return
    BANK.ai = null
    if (run.failed) say(t('bank.ai_failed', { n: run.failed }), { error: true, ms: 10000, act: [t('act.retry'), () => runAi()] })
    else say(run.done ? t('bank.ai_done', { n: run.got }) : t('bank.ai_none'))
  } catch (e) {
    if (BANK.ai !== run) return
    BANK.ai = null
    say(errorText(e), { error: true, ms: 10000, act: [t('act.retry'), () => runAi(from)] })
  } finally { drawAi() }
}

// ---------- the tab ----------
/** Nothing is there yet: one place to drop the file, and the other ways in. */
function emptyBank() {
  const file = h('input', { type: 'file', class: 'unseen', tabindex: -1, 'aria-hidden': 'true', accept: BANK_FILES, onchange: async (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) openImport(await asFile(f)) } })
  return h('div', { class: 'screen' }, h('div', { class: 'drop' }, book(56), h('h2', {}, t('bank.empty_title')), h('p', { class: 'sub' }, t('bank.empty_sub')), file,
    h('div', { class: 'ways' }, btn(t('bank.choose_file'), () => file.click(), 'main', { id: 'import' }), btn(t('bank.paste'), () => openImport(null, true), '', { id: 'paste-lines' }), btn(t('bank.add'), () => openLine(), 'quiet', { id: 'add-line' }), btn(t('bank.book_only'), () => openSpending(), 'quiet', { id: 'add-spending' }))))
}
SCREENS.bank = {
  async load() { await Promise.all([readRows(), readSide()]) },
  draw() {
    queueMicrotask(sideDrawn)
    const side = sidePanel()
    const none = !S.counts.lines && !S.counts.unpaid
    if (none) return h('div', { class: 'bank bare' }, emptyBank(), side)
    return [toolbar(), filterFields(), h('div', { class: 'filters', id: 'bank-bar' }, showBar()), h('div', { id: 'bank-chips' }, chips()),
      h('div', { class: 'bank' },
        h('div', { class: 'listbox' }, h('div', { class: 'list' + (side ? ' tight' : ''), id: 'list', onscroll: (e) => { const el = e.target; if (el.scrollHeight - el.scrollTop - el.clientHeight < 400) readMore() } }, listBody()), h('div', { id: 'bulk' }, bulkBar())),
        side)]
  },
  go(to) {
    if (BANK.project !== U.project) resetBank()
    Object.assign(BANK, NO_FILTER, { show: to.show ?? 'all', only: to.only?.length ? to.only : null, rows: [], wide: false })
  },
  reset: () => resetBank(),
  escape() { if (U.open) closeSide(); else if (BANK.picked.size) dropPicks() },
  files: (items) => openImport(items[0]),
}

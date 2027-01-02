// Many expenses at once: reading a table, fixing its rows, putting them in, and matching files to expenses.

// ---------- shared by this page and the four after it ----------
ICONS.pencil = '<path d="M4 20l1-4.500L16.500 4 20 7.500 8.500 19z"/><path d="m14 6.500 3.500 3.500"/>'
ICONS.link = '<path d="M10 14a4 4 0 0 0 5.700 0l3-3a4 4 0 0 0-5.700-5.700l-1 1"/><path d="M14 10a4 4 0 0 0-5.700 0l-3 3a4 4 0 0 0 5.700 5.700l1-1"/>'

/** A field is often left by pressing something else. Drawing the page again before the press ends would swallow it. */
let pressing = 0
const letGo = []
const lift = () => setTimeout(() => { pressing = 0; letGo.splice(0).forEach((f) => f()) })
addEventListener('pointerdown', () => { pressing = Date.now() }, true)
addEventListener('pointerup', lift, true)
addEventListener('pointercancel', lift, true)
const pressDone = () => (pressing && Date.now() - pressing < 1500 ? new Promise((r) => { letGo.push(r); setTimeout(r, 1500) }) : Promise.resolve())
/** Saves of fields that save themselves, one after another. A button that needs them waits for `saves`. */
let saves = Promise.resolve()
const saveSoon = (work) => (saves = saves.then(pressDone).then(work).catch(sayError))

/** One AI call that remembers that it failed, so the page can offer it again. */
async function askAi(job, redraw, method, args) {
  job.failed = false
  const going = think(job, redraw, method, args)
  const mine = job.turn
  const answer = await going
  if (!answer && mine === job.turn) { job.failed = true; redraw() }
  return answer
}
const failedNote = (again) => note('stop', t('ui.ai_off'), 'bad', btn(t('ui.retry'), again, 'small'))
const jobLine = (job, text, again) => (job.busy ? busyLine(text, job) : job.failed ? failedNote(again) : null)

/** Runs a save of a side window. A refusal about a field is shown at that field. True when it worked. */
async function panelSave(p, work) {
  if (p.saving) return false
  p.saving = true
  try { await work() } catch (e) {
    refuse(p, e)
    return false
  } finally { p.saving = false }
  await load()
  return true
}

const sameJson = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)
/**
 * What a side window edits: `mine` against `was`, as opened. `keys` can differ from what is saved now.
 * `keep(answer)` is true when it was saved; otherwise the window shows what to choose between.
 */
function editState(value, keys) {
  const st = { mine: structuredClone(value), was: structuredClone(value), now: null, pick: {}, gone: false }
  st.dirty = () => keys.some((k) => !sameJson(st.mine[k], st.was[k]))
  st.keep = (answer) => {
    if (answer?.gone) { st.gone = true; return false }
    if (!answer?.conflict) return true
    st.now = answer.conflict.now
    st.pick = Object.fromEntries(keys.filter((k) => !sameJson(st.now[k], st.mine[k])).map((k) => [k, sameJson(st.mine[k], st.was[k]) ? 'now' : 'mine']))
    return false
  }
  st.choose = () => {
    if (st.gone) { st.mine.id = null; st.mine.rev = null; st.gone = false }
    if (!st.now) return
    for (const [k, v] of Object.entries(st.pick)) if (v === 'now') st.mine[k] = structuredClone(st.now[k])
    st.mine.rev = st.now.rev
    st.was = structuredClone(st.now)
    st.now = null
  }
  return st
}
/** The lines on top of a window for the three ways its value can be stale. `show(key, value)` gives `[label, text]`. */
function staleNotes(p, st, show, reopen) {
  if (st.gone) return note('stop', t('error.gone'), 'bad', btn(t('panel.gone_new'), () => p.el.querySelector('#save')?.click(), 'small'), btn(t('ui.close'), () => p.close(true), 'small'))
  if (st.now) return h('section', { class: 'clash' }, note('warn', t('panel.conflict')), Object.keys(st.pick).map((k) => {
    const side = (which, value) => h('label', { class: 'check' }, h('input', { type: 'radio', name: `clash-${k}`, checked: st.pick[k] === which, onchange: () => { st.pick[k] = which } }),
      h('span', {}, h('small', { class: 'hint' }, t(which === 'now' ? 'panel.conflict_now' : 'panel.conflict_mine')), h('span', { class: 'clash-v' }, show(k, value)[1] || t('panel.empty_value'))))
    return h('div', { class: 'clash-row', role: 'radiogroup', 'aria-label': show(k, null)[0] }, h('b', {}, show(k, null)[0]), side('now', st.now[k]), side('mine', st.mine[k]))
  }))
  return st.outside ? note('warn', t('ui.changed_elsewhere'), '', btn(t('ui.reload'), async () => { await p.close(true); reopen() }, 'small')) : null
}
/** Tells an open window that its data changed or went away elsewhere, without touching what is being typed. `saved()`: what is saved now, or nothing. */
function watched(p, st, saved) {
  p.onoutside = async () => {
    if (!st.mine.id || st.now || st.gone || p.saving) return
    const now = await saved().catch(() => st.was)
    if (!p.el.isConnected || p.saving || (now && (st.outside || now.rev === st.was.rev))) return
    if (now) st.outside = true
    else if (st.dirty()) st.gone = true
    else return goneAway(p)
    p.redraw()
  }
  return p
}

/** A button that is also a file field. */
function fileBtn(label, ontaken, { id = null, multiple = false, accept = null, cls = 'small', icon = null } = {}) {
  const at = here()
  const input = h('input', { type: 'file', class: 'file-in', id, multiple, accept, 'aria-label': label, onchange: () => { const files = [...input.files]; input.value = ''; taken(files, ontaken, at) } })
  return h('span', { class: `btn file-btn ${cls}` }, icon && svg(icon, 16), label, input)
}
/** For a money field that saves itself. The field rewrites its own text while typing, and WebKit then sends no `change`. */
const leaving = (work) => ({ onblur: work, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) work() } })
const signedWon = (n) => (n > 0 ? `+${comma(n)}` : n < 0 ? comma(n) : '0')
const signTone = (n) => (n > 0 ? ' plus' : n < 0 ? ' over' : '')
/** How many rows below share this row's value, for cells drawn as one: 0 for a row that is already covered. */
const spansOf = (rows, key) => rows.map((r, i) => {
  if (i && key(rows[i - 1]) === key(r)) return 0
  const next = rows.findIndex((x, j) => j > i && key(x) !== key(r))
  return (next < 0 ? rows.length : next) - i
})

// ---------- the page ----------
const Bulk = {}
const bulkReset = () => Object.assign(Bulk, { project: S.project.id, data: null, lines: [], filter: 'all', touched: new Set(), row: null, edit: null, allCols: false, columns: null, done: null, hints: {}, hintBy: null, paste: '', items: {}, map: {}, at: [0, 0], columnJob: {}, itemJob: {} })
const BULK_MONEY = /^(amount|supply|vat|withholding|fund_.+)$/
const BULK_WIDTH = { group: 84, purpose: 170, kind: 144, number: 214, date: 104, supply: 104, vat: 92, issued: 112, paid: 112, vendor: 130, vendor_type: 110, biz_no: 124, pay_method: 130, item: 140, goods: 130, memo: 160 }
const BULK_TONE = { ok: ['fine', 'tick'], error: ['bad', 'stop'], dup: ['', 'dup'] }

PAGES.bulk = {
  async draw() {
    if (Bulk.project !== S.project.id) bulkReset()
    const [data, budget] = await Promise.all([call('import', here()), call('budget', here())])
    Bulk.data = data
    bulkKeepUp(data)
    Bulk.lines = budget.lines
    requestAnimationFrame(bulkScroll)
    return bulkView()
  },
}
/** A tool may have changed the table: a cell that was opened and not typed in shows what is saved, and one of a row that went away closes. */
function bulkKeepUp(data) {
  if (!data) Bulk.hints = {}
  const e = Bulk.edit
  if (!e) return
  const row = data?.rows.find((r) => r.n === e.n)
  if (!row) Bulk.edit = null
  else if (e.value === e.was) e.value = e.was = row.values[e.col] ?? ''
}
const bulkScroll = () => { const box = byId('bulk-grid'); if (box) [box.scrollLeft, box.scrollTop] = Bulk.at }
function bulkRedraw() {
  if (U.page !== 'bulk') return
  paint(byId('page'), bulkView())
  bulkScroll()
}
/** The answer is the whole table. It is not drawn when another project was opened meanwhile. */
const bulkTook = (at, data) => { if (S.project?.id === at.project && Bulk.project === at.project) { Bulk.data = data; bulkRedraw() } }
function bulkChange(method, args) {
  const at = here()
  return saveSoon(async () => bulkTook(at, await call(method, { ...args, ...at })))
}
function bulkRead(args) {
  const at = here()
  return saveSoon(async () => {
    const data = await call('import.read', { ...args, ...at })
    if (S.project?.id !== at.project) return
    bulkReset()
    Bulk.data = data
    await load()
  })
}
const bulkTake = ([f]) => f && bulkRead({ file_id: f.id })
async function bulkTemplate(e) {
  const b = e.currentTarget
  b.disabled = true
  try { await saveOut(await call('export', { kind: 'template', ...here() })) } catch (err) { sayError(err) } finally { b.disabled = false }
}

function bulkView() {
  const d = Bulk.data
  const head = (...rest) => h('div', { class: 'head' }, h('h1', {}, t('bulk.title')), gap(), rest)
  if (!d) return [head(), bulkDone(), h('section', { class: 'ways' },
    dropBox(t('bulk.drop'), t('bulk.drop_body'), bulkTake, { multiple: false, accept: '.xlsx,.csv,.txt', id: 'bulk-file', cls: 'drop way-file', icon: 'bulk' }),
    bulkWay('list', 'bulk.paste', 'bulk.paste_body', openBulkPaste, 'bulk-paste'),
    bulkWay('save', 'bulk.template', 'bulk.template_body', bulkTemplate, 'bulk-template'),
    bulkWay('clip', 'bulk.pair', 'bulk.pair_body', openPair, 'bulk-pair'))]
  // Rows of one group go in as one expense, so they count once.
  const on = new Set(d.rows.filter((r) => r.on && r.status !== 'error').map((r) => r.group || `#${r.n}`)).size
  return [
    head(btn(t('ui.clear'), bulkClear, 'plain', { id: 'bulk-clear' }), btn(t('bulk.save', { n: on }), bulkSave, 'accent', { id: 'bulk-save', disabled: !on })),
    bulkDone(),
    h('section', { class: 'card source' }, svg('bulk', 22), h('div', { class: 'source-name' }, h('b', { class: 'one', title: d.name }, d.name || t('bulk.paste')), h('p', { class: 'hint num' }, t('bulk.read_n', { n: d.counts.all }))), gap(),
      h('div', { class: 'acts' }, fileBtn(t('bulk.other'), bulkTake, { id: 'bulk-file', accept: '.xlsx,.csv,.txt' }), btn(t('bulk.paste'), openBulkPaste, 'small', { id: 'bulk-paste' }), btn(t('bulk.template'), bulkTemplate, 'small', { id: 'bulk-template' }), btn(t('bulk.pair'), openPair, 'small', { id: 'bulk-pair' }))),
    d.truncated > 0 && note('warn', t('bulk.truncated', { n: d.truncated })),
    bulkCounts(d), bulkHints(d), bulkGrid(d),
  ]
}
const bulkWay = (icon, title, body, go, id) => h('button', { type: 'button', class: 'way', id, onclick: go }, svg(icon, 20), h('b', {}, t(title)), h('span', { class: 'hint' }, t(body)))

function bulkDone() {
  const r = Bulk.done
  return r && h('div', { class: 'note done', role: 'status' }, svg('ok'), h('span', {}, h('b', {}, t('bulk.done', { n: r.n })), ' ', S.counts.active ? r.need > 0 && t('bulk.done_need', { n: r.need }) : t('panel.clean_unchecked')), gap(),
    btn(t('ui.undo'), bulkUndo, 'small', { id: 'bulk-undo' }), btn(t('bulk.pair'), openPair, 'small'), btn(t('bulk.see'), () => go('check'), 'small', { id: 'bulk-see' }), icoBtn('x', t('ui.close'), () => { Bulk.done = null; bulkRedraw() }))
}
async function bulkSave() {
  const at = here()
  await saves
  await run(async () => {
    let r = await call('import.save', at)
    if (r.ask) {
      Bulk.data = r.import ?? Bulk.data
      if (!(await confirmAsk(t('bulk.gone_title'), t('bulk.gone_body', { n: r.ask.gone }), t('bulk.gone_go')))) return
      r = await call('import.save', { drop_gone: true, ...at })
    }
    if (Bulk.project !== at.project) return
    Bulk.done = r
    Bulk.filter = 'all'
    Bulk.touched.clear()
    Bulk.edit = Bulk.row = null
    byId('work').scrollTop = 0
  })
}
const bulkUndo = () => run(async () => {
  const r = await call('undo', { batch: Bulk.done.batch, project: Bulk.project })
  Bulk.done = null
  say([t('bulk.undone', { n: r.n }), r.kept > 0 && t('bulk.kept', { n: r.kept })].filter(Boolean).join(' '))
})
async function bulkClear() {
  if (await confirmAsk(t('bulk.clear_title'), t('bulk.clear_body'), t('ui.clear'), true)) run(async () => { await call('import.clear', { project: Bulk.project }); bulkReset() })
}
function openBulkPaste() {
  const at = here()
  // Its own: the page starts anew when a tool opens another project.
  let text = Bulk.paste
  const p = openPanel({
    label: t('bulk.paste'), dirty: () => !!text.trim(),
    draw: (p) => ({
      title: t('bulk.paste'),
      body: h('div', { class: 'block' }, h('p', { class: 'hint' }, t('bulk.paste_body')),
        areaIn(text, (v) => { text = v; if (Bulk.project === at.project) Bulk.paste = v; byId('bulk-read').disabled = !v.trim() }, { id: 'bulk-text', rows: 16, class: 'in sheet', wrap: 'off', spellcheck: 'false', placeholder: t('write.placeholder'), 'aria-label': t('bulk.paste') })),
      foot: [gap(), btn(t('ui.cancel'), () => p.close()), btn(t('bulk.read'), () => panelSave(p, async () => {
        const data = await call('import.read', { text, ...at })
        if (S.project?.id !== at.project) return
        bulkReset()
        Bulk.data = data
      }).then((ok) => ok && p.close(true)), 'accent', { id: 'bulk-read', disabled: !text.trim() })],
    }),
  })
  byId('bulk-text').focus()
}

// ---------- the four numbers and the columns ----------
function bulkCounts(d) {
  const missing = d.cols.filter((c) => c.must && !d.columns.some((x) => x.col === c.col) && !d.rows.some((r) => r.values[c.col]))
  const open = Bulk.columns ?? missing.length > 0
  const n = (key, count, label, tone) => h('button', { type: 'button', class: `count ${count ? tone : ''}`, id: `bulk-${key}`, 'aria-pressed': String(Bulk.filter === key), onclick: () => { Bulk.filter = key; Bulk.touched.clear(); Bulk.at = [0, 0]; bulkRedraw() } }, h('b', { class: 'num' }, comma(count)), h('span', {}, label))
  return h('section', { class: 'card' }, h('div', { class: 'counts' },
    n('all', d.counts.all, t('bulk.all'), ''), n('ok', d.counts.ok, t('bulk.ok'), 'fine'), n('error', d.counts.error, t('bulk.error'), 'bad'), n('dup', d.counts.dup, t('bulk.dup'), ''),
    h('button', { type: 'button', class: 'count-more', id: 'bulk-columns', 'aria-expanded': String(open), onclick: () => { Bulk.columns = !open; bulkRedraw() } }, svg(open ? 'down' : 'right', 14), h('span', {}, h('b', {}, t('bulk.columns')), h('span', { class: 'hint' + (missing.length ? ' ask' : '') }, missing.length ? t('bulk.column_must', { names: missing.map((c) => c.title).join(', ') }) : t('bulk.columns_n', { all: d.columns.length, n: d.columns.filter((c) => c.col).length }))))),
  open && h('div', { class: 'columns' },
    h('div', { class: 'head' }, h('span', { class: 'hint' }, t('bulk.columns_body')), gap(), Bulk.columnJob.busy ? busyLine(t('bulk.columns_busy'), Bulk.columnJob) : btn([svg('spark', 14), t('bulk.columns_ai')], bulkColumnsAi, 'small', { id: 'bulk-columns-ai' })),
    Bulk.columnJob.failed && !Bulk.columnJob.busy && failedNote(bulkColumnsAi),
    h('div', { class: 'columns-grid' }, d.columns.map((c) => field(c.title || `${c.index + 1}`, select(c.col, [['', t('bulk.column_none')], ...d.cols.map((x) => [x.col, x.title + (x.must ? ' *' : '')])], (v) => {
      // One of our fields takes one column: choosing it here lets go of the other.
      const map = Object.fromEntries(d.columns.map((x) => [x.index, x.index === c.index ? v : v && x.col === v ? '' : x.col]))
      bulkChange('import.map', { map })
    }, { class: `in${c.col ? '' : ' unset'}` }), { f: `map.${c.index}` })))))
}
async function bulkColumnsAi() {
  const at = here()
  Bulk.columns = true
  await saves
  const data = await askAi(Bulk.columnJob, bulkRedraw, 'ai.columns', at)
  if (data) bulkTook(at, data)
}

// ---------- suggestions for empty budget lines ----------
const bulkBlank = (d) => d.rows.filter((r) => !r.values.item && (r.values.purpose || r.values.goods || r.values.vendor))
function bulkHints(d) {
  const blank = bulkBlank(d)
  const job = Bulk.itemJob
  if (job.busy) return busyLine(t('bulk.suggest_busy'), job)
  if (job.failed) return failedNote(bulkSuggest)
  const ready = blank.filter((r) => Bulk.hints[r.n])
  if (ready.length) return note(Bulk.hintBy === 'model' ? 'spark' : 'warn', t(Bulk.hintBy === 'model' ? 'bulk.suggest_n' : 'bulk.suggest_rules', { n: ready.length }), 'calm', btn(t('bulk.suggest_all'), () => ready.forEach((r) => bulkEdit(r.n, bulkItem(Bulk.hints[r.n].line))), 'small', { id: 'bulk-suggest-all' }))
  return blank.length > 0 && note('ask', t('bulk.blank_n', { n: blank.length }), 'calm', btn([svg('spark', 14), t('bulk.suggest')], bulkSuggest, 'small', { id: 'bulk-suggest' }))
}
async function bulkSuggest() {
  const rows = bulkBlank(Bulk.data), at = here()
  const r = await askAi(Bulk.itemJob, bulkRedraw, 'ai.items', { drafts: rows.map(({ values: v }) => ({ purpose: v.purpose ?? '', goods: v.goods ?? '', vendor: v.vendor ?? '' })), ...at })
  if (!r || Bulk.project !== at.project) return
  Bulk.hintBy = r.by
  for (const x of r.items) {
    const line = Bulk.lines.find((l) => l.id === x.line_id)
    if (line && rows[x.index]) Bulk.hints[rows[x.index].n] = { line, reason: x.reason }
  }
  if (!r.items.some((x) => x.line_id)) say(t('bulk.suggest_none'))
  bulkRedraw()
}
const bulkItem = (line) => ({ category: line.category, item: line.item })

// ---------- the rows ----------
const bulkRows = (d) => d.rows.filter((r) => Bulk.filter === 'all' || r.status === Bulk.filter || Bulk.touched.has(r.n))
/** What a row is told by stands first, so that it shows without scrolling sideways. */
const BULK_FIRST = ['purpose', 'vendor', 'date', 'supply', 'vat', 'item']
const bulkPlace = (c) => (BULK_FIRST.indexOf(c.col) + 1 || 99)
const bulkCols = (d) => [...d.cols].sort((a, b) => bulkPlace(a) - bulkPlace(b)).filter((c) => Bulk.allCols || c.must || d.columns.some((x) => x.col === c.col) || d.rows.some((r) => r.values[c.col]))
function bulkEdit(n, values) {
  const row = Bulk.data.rows.find((r) => r.n === n)
  if (!row || Object.entries(values).every(([k, v]) => (row.values[k] ?? '') === v)) return
  Object.assign(row.values, values)
  Bulk.touched.add(n)
  bulkChange('import.edit', { n, values })
}
/** Leaves the open cell, saving it, and opens another or none. */
function bulkOpen(next) {
  const e = Bulk.edit
  const was = next && (Bulk.data.rows.find((r) => r.n === next.n)?.values[next.col] ?? '')
  Bulk.edit = next && { ...next, value: was, was }
  if (next) Bulk.row = next.n
  if (e && (e.values || e.value !== e.was)) bulkEdit(e.n, e.values ?? { [e.col]: e.value.trim() })
  bulkRedraw()
  const at = next && byId('bulk-grid')?.querySelector(`[data-f="r${next.n}.${next.col}"]`)
  if (!at || document.activeElement === at) return
  at.focus()
  at.select?.()
}
function bulkCell(r, c) {
  const f = `r${r.n}.${c.col}`
  const value = r.values[c.col] ?? ''
  const money = BULK_MONEY.test(c.col)
  if (Bulk.edit?.n === r.n && Bulk.edit.col === c.col) return h('td', { class: 'editing' }, bulkEditor(r, c, f))
  const hint = c.col === 'item' && !value && Bulk.hints[r.n]
  return h('td', { role: 'gridcell', class: money ? 'r num cell' : 'cell', 'data-f': f, 'data-col': c.col, tabindex: Bulk.focus === f ? '0' : '-1', 'aria-label': `${c.title}: ${value || t('panel.empty_value')}` },
    hint ? h('button', { type: 'button', class: 'chip', title: hint.reason, onmousedown: (e) => e.stopPropagation(), onclick: () => bulkEdit(r.n, bulkItem(hint.line)) }, svg('spark', 13), h('span', {}, hint.line.item), h('b', {}, t('panel.suggest_apply'))) : h('span', { class: c.col === 'number' ? 'num' : 'one' }, value))
}
function bulkEditor(r, c, f) {
  const key = (e) => {
    if (e.isComposing) return
    const cols = bulkCols(Bulk.data)
    const rows = bulkRows(Bulk.data)
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); Bulk.edit = null; bulkRedraw() }
    if (e.key === 'Enter') { e.preventDefault(); bulkOpen(null) }
    if (e.key !== 'Tab') return
    let i = rows.findIndex((x) => x.n === r.n) * cols.length + cols.findIndex((x) => x.col === c.col) + (e.shiftKey ? -1 : 1)
    if (i < 0 || i >= rows.length * cols.length) return
    e.preventDefault()
    bulkOpen({ n: rows[Math.floor(i / cols.length)].n, col: cols[i % cols.length].col })
  }
  const options = c.col === 'item' ? Bulk.lines.map((l) => [`${l.category} · ${l.item}`, bulkItem(l)])
    : ({ kind: KINDS.map((k) => t(`evidence.${k}`)), vendor_type: ['corp', 'sole', 'person'].map((k) => t(`vendor_type.${k}`)), pay_method: ['vendor', 'grant', 'card', 'etc'].map((k) => t(`pay.${k}`)) })[c.col]?.map((x) => [x, { [c.col]: x }])
  // Drawing again takes the focus away too, so a cell counts as left only when it is still there.
  const left = (e) => { const el = e.target; setTimeout(() => el.isConnected && document.activeElement !== el && Bulk.edit && bulkOpen(null)) }
  const props = { 'data-f': f, 'data-col': c.col, 'aria-label': c.title, onkeydown: key, onblur: left }
  if (options) {
    const now = options.findIndex(([, v]) => v[c.col] === Bulk.edit.value && (!v.category || !r.values.category || v.category === r.values.category))
    return select(now < 0 ? '' : String(now), [...(now < 0 ? [['', Bulk.edit.value || t('ui.none')]] : []), ...options.map(([label], i) => [String(i), label])], (i) => { if (i !== '') { Bulk.edit.values = options[i][1]; bulkOpen(null) } }, props)
  }
  return h('input', { class: BULK_MONEY.test(c.col) ? 'in num' : 'in', value: Bulk.edit.value, autocomplete: 'off', spellcheck: 'false', oninput: (e) => { Bulk.edit.value = e.target.value }, ...props })
}
function bulkMove(e) {
  const td = e.target.closest('td.cell')
  if (!td || e.target !== td) return
  if (e.key === 'Enter' || e.key === 'F2') { e.preventDefault(); const [n, col] = td.dataset.f.slice(1).split('.'); return bulkOpen({ n: Number(n), col }) }
  const [dx, dy] = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key] ?? []
  if (dx == null) return
  e.preventDefault()
  let row = td.parentElement
  if (dy) do row = row[dy > 0 ? 'nextElementSibling' : 'previousElementSibling']; while (row && !row.dataset.n)
  const next = row?.children[td.cellIndex + dx]
  if (!next?.matches('.cell')) return
  next.focus()
  next.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}
/** Marks the row the focus is in, without drawing the table again. */
function bulkFocus(e) {
  const td = e.target.closest('td.cell')
  const tr = e.target.closest('tr[data-n]')
  if (td) {
    td.closest('tbody').querySelectorAll('td.cell[tabindex="0"]').forEach((x) => { x.tabIndex = -1 })
    td.tabIndex = 0
    Bulk.focus = td.dataset.f
  }
  if (!tr || Bulk.row === Number(tr.dataset.n)) return
  Bulk.row = Number(tr.dataset.n)
  tr.parentElement.querySelectorAll('tr.on').forEach((x) => x.classList.remove('on'))
  tr.classList.add('on')
  byId('bulk-bar').replaceWith(bulkBar(Bulk.data))
}
function bulkGrid(d) {
  const cols = bulkCols(d)
  const rows = bulkRows(d)
  if (!rows.some((r) => r.n === Bulk.row)) Bulk.row = rows[0]?.n ?? null
  if (!rows.some((r) => Bulk.focus?.startsWith(`r${r.n}.`))) Bulk.focus = rows.length ? `r${rows[0].n}.${cols[0]?.col}` : null
  const row = (r) => {
    const [tone, icon] = BULK_TONE[r.status]
    return [h('tr', { 'data-n': r.n, 'data-id': `n${r.n}`, class: [r.n === Bulk.row && 'on', r.errors.length > 0 && 'has-why'].filter(Boolean).join(' ') || null },
      h('td', { class: 'pin' }, h('span', { class: 'pin-in' }, h('input', { type: 'checkbox', checked: r.on, disabled: r.status === 'error', 'aria-label': `${t('bulk.row_on')} ${r.n}`, 'data-f': `on.${r.n}`, onchange: (e) => bulkChange('import.pick', { n: r.n, on: e.target.checked }) }), pill(t(`bulk.${r.status}`), tone, icon))),
      cols.map((c) => bulkCell(r, c))),
    r.errors.length > 0 && h('tr', { class: 'why-row' }, h('td', { class: 'why-cell', colspan: cols.length + 1 }, h('div', {}, h('span', { class: 'sr' }, t('bulk.why')), r.errors.map((x) => h('p', {}, x)))))]
  }
  return h('section', { class: 'card' },
    h('div', { class: 'grid-box', id: 'bulk-grid', onscroll: (e) => { Bulk.at = [e.target.scrollLeft, e.target.scrollTop] } },
      h('table', { class: 'table bulk-table', role: 'grid', 'aria-label': t('bulk.title') },
        h('thead', {}, h('tr', {}, h('th', { class: 'pin' }, t('bulk.status')), cols.map((c) => h('th', { class: BULK_MONEY.test(c.col) ? 'r' : null, style: `min-width:${BULK_WIDTH[c.col] ?? 112}px` }, c.title, c.must && h('span', { class: 'must' }, '*'))))),
        h('tbody', { onkeydown: bulkMove, onfocusin: bulkFocus, onmousedown: (e) => {
          const td = e.target.closest('td.cell')
          if (!td || e.button) return
          e.preventDefault()
          const [n, col] = td.dataset.f.slice(1).split('.')
          bulkOpen({ n: Number(n), col })
        } }, rows.length ? rows.map(row) : h('tr', {}, h('td', { class: 'nothing', colspan: cols.length + 1 }, t('bulk.no_rows')))))),
    bulkBar(d))
}
function bulkBar(d) {
  const r = d.rows.find((x) => x.n === Bulk.row)
  return h('div', { class: 'rowbar', id: 'bulk-bar' },
    h('div', { class: 'acts' }, btn([svg('plus', 14), t('bulk.row_add')], () => { Bulk.filter = 'all'; bulkChange('import.add', {}).then(() => { const last = Bulk.data.rows.at(-1); if (last) bulkOpen({ n: last.n, col: 'purpose' }) }) }, 'small', { id: 'bulk-add' }),
      btn(t('bulk.row_remove'), () => bulkChange('import.remove', { n: r.n }), 'small plain danger', { id: 'bulk-remove', disabled: !r }),
      check(t('bulk.cols_all'), Bulk.allCols, (v) => { Bulk.allCols = v; bulkRedraw() }, { id: 'bulk-cols-all' })),
    r && h('div', { class: 'rowbar-funds', 'aria-live': 'polite' }, h('span', { class: 'hint' }, t('bulk.funds')), h('b', { class: 'one' }, r.values.purpose || `${r.n}`),
      r.funds ? Object.entries(r.funds).map(([k, v]) => h('span', { class: 'fundbit' }, h('span', { class: 'hint' }, t(`fund_short.${k}`)), h('span', { class: 'num' }, comma(v)))) : h('span', { class: 'hint' }, '–')))
}

// ---------- files to expenses ----------
function openPair() {
  const st = { rows: null, by: null, job: {}, files: [] }, at = here()
  const ready = () => (st.rows ?? []).filter((r) => r.on && r.expense)
  const read = async (files) => {
    st.files = files
    const got = await askAi(st.job, () => p.redraw(), 'ai.pair', { file_ids: files.map((f) => f.id), ...at })
    if (!got) return
    const ids = [...new Set(got.items.map((x) => x.expense_id).filter(Boolean))]
    const known = ids.length ? (await call('expenses', { ids, ...at }).catch(() => ({ rows: [] }))).rows : []
    st.by = got.by
    st.rows = [...(st.rows ?? []), ...got.items.map((x) => { const e = known.find((k) => k.id === x.expense_id); return { ...x, label: x.label || 'etc', on: !!e, expense: e ?? null } })]
    p.redraw()
  }
  const card = (r, i) => h('div', { class: 'line pair' },
    h('div', { class: 'pair-head' }, h('input', { type: 'checkbox', checked: r.on && !!r.expense, disabled: !r.expense, 'aria-label': r.name, 'data-f': `pair.${i}.on`, onchange: (e) => { r.on = e.target.checked; p.redraw() } }), svg('paper'), h('b', { class: 'one', title: r.name }, r.name)),
    h('div', { class: 'fields' },
      field(t('fix.pick'), h('button', { type: 'button', class: 'in pick' + (r.expense ? '' : ' unset'), onclick: () => pickExpense((e) => { r.expense = e; r.on = true; p.redraw() }, at) }, h('span', { class: 'one' }, r.expense ? [r.expense.vendor || t('spend.untitled'), r.expense.purpose, day(r.expense.date)].filter(Boolean).join(' · ') : t('bulk.pair_none')), svg('search', 15)), { w: 'w4', f: `pair.${i}.expense` }),
      field(t('panel.file_label'), select(r.label, LABELS.map((k) => [k, t(`label.${k}`)]), (v) => { r.label = v }), { w: 'w2', f: `pair.${i}.label` })),
    r.reason && h('p', { class: 'hint' }, `${t('bulk.pair_reason')}: ${r.reason}`))
  const p = openPanel({
    dirty: () => ready().length > 0,
    draw: (p) => ({
      title: t('bulk.pair'),
      body: [h('div', { class: 'block' }, dropBox(t('panel.file_drop'), t('bulk.pair_body'), read, { id: 'pair-file', cls: st.rows ? 'drop slim' : 'drop' }), jobLine(st.job, t('bulk.pair_busy'), () => read(st.files))),
        st.rows && h('div', { class: 'block' }, madeBy({ by: st.by }), st.rows.map(card))],
      foot: st.rows && [gap(), btn(t('ui.cancel'), () => p.close()), btn(t('bulk.pair_save', { n: ready().length }), () => {
        const items = ready().map((r) => ({ file_id: r.file_id, expense_id: r.expense.id, label: r.label }))
        panelSave(p, () => call('ai.pair_save', { items })).then((ok) => { if (ok) { p.close(true); say(t('bulk.pair_done', { n: items.length })) } })
      }, 'accent', { id: 'pair-save', disabled: !ready().length })],
    }),
  })
}

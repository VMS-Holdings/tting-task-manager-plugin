// Bringing in many rows at once: text or a file, then every row is checked by a person before it is saved.
const COLS = { members: ['name', 'joined', 'shares', 'no', 'left', 'phone', 'aliases', 'note'], deposits: ['date', 'time', 'payer', 'in', 'memo'], refunds: ['date', 'name', 'paid', 'note'] }
const NEEDED = { members: ['name', 'joined', 'shares'], deposits: ['date', 'payer', 'in'], refunds: ['date', 'name', 'paid'] }
const NUMBERS = ['shares', 'in', 'paid']
const CHUNK = 200
/** `error` and `note` give their words, so that they follow the language. */
const freshBring = () => ({ text: '', error: null, busy: null, p: null, day: '', shown: CHUNK, cols: false, edited: false, wait: 0, checking: false, timer: null, note: null })
let B = freshBring()
let bringArgs = null
const colName = (key) => t(`cols.${key}`).split('|')[0]

SCREENS.bring = {
  load(args) {
    if (bringArgs !== args) { bringArgs = args; clearTimeout(B.timer); B = freshBring() }
    return {}
  },
  draw(_, { what }) {
    return [
      h('button', { type: 'button', class: 'link backlink', id: 'bring-back', onclick: () => go(what) }, svg('back', 16), t(`nav.${what}`)),
      titleLine(t(`import.${what}`), t(`import.${what}_lead`)),
      source(what),
      B.p && h('section', { class: 'card grid-in', id: 'preview' }, preview(what)),
    ]
  },
  leave: () => [B.text.trim() && !B.p && t('import.text'), B.p && t(`import.${B.p.what}`)].filter(Boolean),
  left() { clearTimeout(B.timer); B = freshBring(); bringArgs = null },
  /** Files the app hands over, dropped anywhere on its window. */
  files(items) { if (items?.length) take(items[0]) },
}

// ---------- where the rows come from ----------
function source(what) {
  const pick = h('input', { type: 'file', id: 'file', hidden: true, accept: '.csv,.tsv,.txt,.xlsx,.xls', 'aria-label': t('import.pick'), onchange: (e) => { const f = e.target.files[0]; if (f) take(f); e.target.value = '' } })
  const zone = h('div', { class: 'zone' }, svg('save', 22), h('span', {}, t('import.drop')), btn([B.busy === 'file' && spin(), t('import.pick')], () => pick.click(), 'small', { id: 'pick-file', disabled: !!B.busy }), pick)
  const area = h('textarea', { id: 'text', rows: B.p ? 3 : 6, 'aria-label': t('import.text'), placeholder: t(`import.${what}_ph`), spellcheck: 'false', oninput: (e) => { B.text = e.target.value; if (B.error) { B.error = null; redraw() } } })
  area.value = B.text
  if (B.error) { area.setAttribute('aria-describedby', 'bring-error') }
  const over = (on) => (e) => { if (!e.dataTransfer?.types.includes('Files')) return; e.preventDefault(); zone.classList.toggle('over', on) }
  const box = h('div', { class: 'drop', ondragover: over(true), ondragleave: over(false), ondrop: (e) => { over(false)(e); const f = e.dataTransfer?.files[0]; if (f) { e.stopPropagation(); take(f) } } }, area, zone)
  return [box,
    B.error && h('p', { class: 'wrong bring-error', id: 'bring-error', role: 'alert' }, B.error()),
    h('div', { class: 'bar' }, btn([B.busy === 'text' && spin(), t(B.busy === 'text' ? 'import.reading' : 'import.read')], () => readTable({ text: B.text }, 'text'), B.p ? 'line' : 'go', { id: 'read', disabled: !!B.busy }),
      B.busy && B.busy !== 'save' && btn(t('common.stop'), stopReading, '', { id: 'read-stop' }),
      btn(t({ members: 'members.add', deposits: 'deposits.new', refunds: 'refunds.new' }[what]), () => ({ members: openMember, deposits: openDeposit, refunds: () => openRefund({}) })[what](), '', { id: 'one' }),
      h('span', { class: 'hint grow' }, t('import.ai_hint')))]
}
/** Takes a file: one of the browser, or `{ path, name, size }` of the app. */
async function take(file) {
  if (B.busy) return
  if (file.size > 5 * 1024 * 1024) { B.error = () => t('error.too_big'); return redraw() }
  if (file.path) return readTable({ name: file.name, path: file.path }, 'file')
  const data = await new Promise((done, fail) => {
    const r = new FileReader()
    r.onload = () => done(r.result.slice(r.result.indexOf(',') + 1))
    r.onerror = () => fail(r.error)
    r.readAsDataURL(file)
  }).catch(() => null)
  if (data == null) { B.error = () => t('error.failed'); return redraw() }
  return readTable({ name: file.name, data }, 'file')
}
async function readTable(from, busy) {
  if (B.busy) return
  if (busy === 'text' && !B.text.trim()) { B.error = () => t('error.nothing'); redraw(); return byId('text').focus() }
  if (B.edited && !(await confirmAsk(t('common.discard_title'), t('common.discard_body', { fields: t(`import.${B.p.what}`) }), t('common.discard'), true))) return
  const mine = B, turn = ++B.wait
  Object.assign(B, { busy, error: null })
  redraw()
  try {
    const p = await call('import.read', { what: U.args.what, ...from })
    if (B !== mine || B.wait !== turn) return
    setPreview(p)
    B.shown = CHUNK
  } catch (e) {
    if (B !== mine || B.wait !== turn) return
    B.error = () => failText(e)
  }
  B.busy = null
  redraw()
  if (B.p && !B.error) byId('preview')?.scrollIntoView({ block: 'nearest', behavior: still.matches ? 'auto' : 'smooth' })
}
function stopReading() {
  Object.assign(B, { busy: null, wait: B.wait + 1 })
  redraw()
  call('ask.stop').catch((e) => console.error(e))
}

// ---------- the rows ----------
const toFix = (r) => r.on && (Object.keys(r.bad ?? {}).length > 0 || r.status === 'who')
const goesIn = (r) => r.on && r.status !== 'unchanged'
/** Rows to fix come first. Later the order stays, so that a row does not jump away from under the hands. */
function setPreview(p) {
  p.rows = [...p.rows.filter(toFix), ...p.rows.filter((r) => !toFix(r))]
  Object.assign(B, { p, edited: false, checking: false, note: null })
  clearTimeout(B.timer)
}
const shownCols = (p) => COLS[p.what].filter((k) => NEEDED[p.what].includes(k) || p.map?.[k] != null || p.rows.some((r) => r.cells[k] || r.bad?.[k]))

function preview(what) {
  const p = B.p, cols = shownCols(p), rows = p.rows.slice(0, B.shown)
  return [h('div', { id: 'preview-head' }, previewHead(p)),
    p.fields?.length > 0 && columns(p),
    p.what === 'members' && S.counts.members > 0 && h('div', { class: 'changeday' }, field(t('import.change_date'), dateBox(B.day || today(), (v) => { B.day = v === today() ? '' : v; checkSoon(0) }, { id: 'change-date' }), { hint: t('import.change_date_hint') })),
    !p.missing.length && rows.length > 0 && h('div', { class: 'scroll' }, h('table', { class: `rows ${what}` },
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, h('input', { type: 'checkbox', id: 'on-all', checked: p.rows.every((r) => r.on), 'aria-label': t('common.select_all'), onchange: (e) => { for (const r of p.rows) r.on = e.target.checked; B.edited = true; redraw() } })), cols.map((k) => h('th', { scope: 'col', class: NUMBERS.includes(k) ? 'n' : null }, colName(k))), h('th', { scope: 'col' }, t('import.check')))),
      h('tbody', { id: 'rows' }, rows.map((r) => rowLine(r, cols))))),
    !p.missing.length && p.rows.length > B.shown && h('div', { class: 'bar middle' }, btn(`${t('common.more')} (${comma(p.rows.length - B.shown)})`, () => { B.shown += CHUNK; redraw() }, 'small', { id: 'more' })),
    h('div', { class: 'savebar', id: 'preview-foot' }, previewFoot(p))]
}
function previewHead(p) {
  const fix = p.rows.filter(toFix).length
  const notes = [p.by === 'model' && t('import.by_model'), p.by === 'rules' && t('import.by_rules'), p.mapped_by === 'model' && t('import.mapped_by_model')].filter(Boolean)
  const left = [p.skipped.in > 0 && t('import.skipped_in', { n: p.skipped.in }), p.skipped.out > 0 && t('import.skipped_out', { n: p.skipped.out }), p.skipped.blank > 0 && t('import.skipped_blank', { n: p.skipped.blank }), p.absent > 0 && t('import.absent', { n: p.absent })].filter(Boolean)
  return [h('div', { class: 'headline' }, h('h2', {}, t('import.found', { n: p.rows.length })), fix > 0 && chip(t('import.fix', { n: fix }), 'bad')),
    notes.map((text) => h('p', { class: p.by === 'rules' ? 'by amber' : 'by' }, p.by !== 'rules' && svg('ai', 14), h('span', {}, text))),
    left.length > 0 && h('p', { class: 'hint' }, left.join(' ')),
    B.note && h('p', { class: 'wrong', role: 'alert' }, B.note())]
}
function previewFoot(p) {
  const n = p.rows.filter(goesIn).length, saving = B.busy === 'save'
  return [h('span', { class: 'gap' }), btn(t('import.discard'), dropPreview, 'quiet', { id: 'import-drop', disabled: saving }),
    btn([saving && spin(), saving ? t('common.saving') : n ? t('import.save', { n }) : t('import.nothing')], saveRows, 'go', { id: 'import-save', disabled: saving || !n || B.checking || p.missing.length > 0 || p.rows.some(toFix) })]
}
/** Which column of the table is what: one line when the names told it, boxes when a person has to look. */
const titleOf = (p, n) => { const c = p.columns.find((x) => x.n === n); return c?.title || c?.sample || `${n + 1}` }
function columns(p) {
  const ask = p.missing.length > 0 || p.mapped_by === 'model'
  const open = ask || B.cols
  const pairs = p.fields.filter(({ key }) => p.map[key] != null).map(({ key }) => { const name = colName(key), title = titleOf(p, p.map[key]); return name === title ? name : `${name} ← ${title}` })
  return h('div', { class: 'columns' },
    !ask && h('button', { type: 'button', class: 'colline', id: 'cols-open', 'aria-expanded': open ? 'true' : 'false', onclick: () => { B.cols = !B.cols; redraw() } }, h('span', {}, pairs.join(' · ')), h('span', { class: 'chev' }, svg('down', 16))),
    open && columnBoxes(p))
}
const columnBoxes = (p) => [
  p.missing.map((k) => h('p', { class: 'wrong', role: 'alert' }, t('import.missing', { field: colName(k) }))),
  h('div', { class: 'colgrid' }, p.fields.map(({ key, need }) => {
    const lost = p.missing.includes(key)
    const box = field(t('import.column', { field: colName(key) }), select(p.map[key] == null ? '' : String(p.map[key]), [['', t('import.no_column')], ...p.columns.map((c) => [String(c.n), titleOf(p, c.n)])], (v) => remap(key, v === '' ? null : Number(v)), { id: `col-${key}`, disabled: !!B.busy }), { need })
    if (lost) box.querySelector('select').setAttribute('aria-invalid', 'true')
    return box
  }))]
async function remap(key, n) {
  if (B.edited && !(await confirmAsk(t('common.discard_title'), t('common.discard_body', { fields: t(`import.${B.p.what}`) }), t('common.discard'), true))) return redraw()
  const mine = B, turn = ++B.wait, p = B.p
  p.map = { ...p.map, [key]: n }
  // One column has one meaning.
  for (const k of Object.keys(p.map)) if (k !== key && n != null && p.map[k] === n) p.map[k] = null
  try {
    const next = await call('import.map', { what: p.what, table: p.table, map: p.map, change_date: B.day || today() })
    if (B !== mine || B.wait !== turn) return
    setPreview(next)
  } catch (e) { if (B === mine) sayError(e) }
  redraw()
}

function rowLine(r, cols) {
  const bad = Object.entries(r.bad ?? {})
  const says = `says-${r.line}`
  return h('tr', { 'data-id': r.line, class: r.on ? null : 'off' },
    h('td', {}, h('input', { type: 'checkbox', id: `on-${r.line}`, checked: r.on, 'aria-label': t('import.include', { line: r.line }), onchange: (e) => { r.on = e.target.checked; B.edited = true; redrawRow(r); redrawEnds() } })),
    cols.map((k) => h('td', { class: `c-${k}` }, h('input', { id: `c-${r.line}-${k}`, class: NUMBERS.includes(k) ? 'num' : null, value: r.cells[k] ?? '', maxlength: 500, autocomplete: 'off', 'aria-label': `${colName(k)} ${r.line}`, 'aria-invalid': r.bad?.[k] && r.on ? 'true' : null, 'aria-describedby': r.bad?.[k] ? says : null, oninput: (e) => { r.cells = { ...r.cells, [k]: e.target.value }; B.edited = true; checkSoon() } }))),
    h('td', { class: 'says', id: says }, r.on && bad.map(([, key]) => h('p', { class: 'wrong' }, t(key))), whoCell(r), r.on && (r.warn ?? []).map((w) => h('p', { class: 'amber' }, t(`import.${w}`))),
      !(r.on && bad.length) && r.status !== 'who' && chip(t(`import.${r.status}`), { new: 'ok', update: 'ai', same: 'hold' }[r.status] ?? ''),
      r.change && h('p', { class: 'num' }, t('import.shares_change', { from: r.change.from, to: r.change.to, kind: t(`change.${r.change.kind}`), shares: r.change.shares }))))
}
/** Whose row it is, when the name alone does not tell. */
function whoCell(r) {
  if (r.status !== 'who' && r.pick == null) return null
  const pick = (v) => { r.pick = v; B.edited = true; checkSoon(0) }
  const choices = r.choices ?? []
  if (!choices.length && B.p.what !== 'members') return h('div', { class: 'whopick' }, memberBox(r.member, (m) => { r.member = m; pick(m?.id ?? null) }, { id: `who-${r.line}`, label: t('import.who'), invalid: r.on && r.status === 'who' }))
  const el = select(r.pick == null ? '' : String(r.pick), [['', t('import.who')], ...choices.map((m) => [String(m.id), `${m.name} · ${tellApart(m)}`]), ...(B.p.what === 'members' ? [['new', t('import.new_member')]] : [])], (v) => pick(v === '' ? null : v === 'new' ? 'new' : Number(v)), { id: `who-${r.line}`, 'aria-label': t('import.who'), 'aria-invalid': r.on && r.status === 'who' ? 'true' : null })
  return h('div', { class: 'whopick' }, el)
}
function redrawRow(r) {
  const old = document.querySelector(`#rows tr[data-id="${r.line}"]`)
  if (!old) return
  const active = old.contains(document.activeElement) ? document.activeElement : null
  const kept = active && { id: active.id, value: active.value, from: active.selectionStart, to: active.selectionEnd, box: active.type === 'checkbox' }
  const tr = rowLine(r, shownCols(B.p))
  old.replaceWith(tr)
  const again = kept?.id && byId(kept.id)
  if (!again) return
  if (again.matches('input') && !kept.box) again.value = kept.value
  focusAgain(again)
  try { if (kept.from != null) again.setSelectionRange(kept.from, kept.to) } catch { /* no text cursor here */ }
}
function redrawEnds() {
  if (!byId('preview-head')) return
  put('preview-head', previewHead(B.p))
  put('preview-foot', previewFoot(B.p))
  const all = byId('on-all')
  if (all) all.checked = B.p.rows.every((r) => r.on)
}

/** Edits are gathered: the rows are checked once when typing rests. */
function checkSoon(ms = 450) {
  clearTimeout(B.timer)
  B.checking = true
  B.wait++
  redrawEnds()
  B.timer = setTimeout(checkRows, ms)
}
async function checkRows() {
  const mine = B, turn = ++B.wait, p = B.p
  if (!p) return
  if (composing) return checkSoon()
  let rows
  try { ({ rows } = await call('import.check', { what: p.what, rows: p.rows, change_date: B.day || today() })) } catch (e) {
    if (B === mine && B.wait === turn) { B.checking = false; redrawEnds(); sayError(e) }
    return
  }
  if (B !== mine || B.p !== p || B.wait !== turn) return
  const cols = shownCols(p).join()
  const changed = []
  p.rows = p.rows.map((old, i) => {
    const now = rows[i]
    if (!now || JSON.stringify(now) === JSON.stringify(old)) return old
    changed.push(now)
    return now
  })
  B.checking = false
  if (!byId('rows') || shownCols(p).join() !== cols) return redraw()
  changed.forEach(redrawRow)
  redrawEnds()
}

async function dropPreview() {
  if (B.edited && !(await confirmAsk(t('common.discard_title'), t('common.discard_body', { fields: t(`import.${B.p.what}`) }), t('common.discard'), true))) return
  const { text } = B
  clearTimeout(B.timer)
  B = { ...freshBring(), text }
  redraw()
  byId('text')?.focus()
}
async function saveRows() {
  if (B.busy) return
  const mine = B, p = B.p
  Object.assign(B, { busy: 'save', note: null })
  redrawEnds()
  let r
  try { r = await call('import.save', { what: p.what, rows: p.rows, change_date: B.day || today() }) } catch (e) {
    if (B !== mine) return
    B.busy = null
    if (errorKey(e) !== 'error.import_changed') { B.note = () => failText(e); return redrawEnds() }
    B.note = () => t('import.changed')
    return checkSoon(0)
  }
  if (B !== mine) return
  B = freshBring()
  await go(p.what)
  sayResult({ members: () => t('import.done_members', r), deposits: () => t('import.done_deposits', r), refunds: () => t('import.done_refunds', r) }[p.what](), r)
}

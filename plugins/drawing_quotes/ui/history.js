// Past work: the list, one of them, what it really took, and bringing in old records.
const PAST = { q: '', outcome: '', no_actual: false, list: null, key: '', busy: false, failed: null, job: null, turn: 0, limit: 50 }

// ---------- the small pictures ----------
const PICTURES = new Map()
let wanted = new Set()
/** The first page of a drawing, small. It comes a moment later; without a file an empty sheet. */
function pastPicture(file) {
  if (file == null) return h('span', { class: 'picture no-time', 'aria-hidden': 'true' }, svg('file', 20))
  const img = h('img', { class: 'picture', alt: '', 'data-file': file })
  const known = PICTURES.get(file)
  if (known) img.src = known
  else if (known === undefined) {
    if (!wanted.size) later(fetchPictures)
    wanted.add(file)
  }
  return img
}
async function fetchPictures() {
  const files = [...wanted]
  wanted = new Set()
  for (let i = 0; i < files.length; i += 40) {
    const some = files.slice(i, i + 40)
    try {
      const a = await call('thumbs', { files: some })
      for (const f of some) PICTURES.set(f, a[f] ?? null)
    } catch (e) { console.error(e) }
    for (const img of document.querySelectorAll('img.picture:not([src])')) { const src = PICTURES.get(Number(img.dataset.file)); if (src) img.src = src }
  }
}
/** The pages of a past drawing, one at a time. */
function drawingDialog(job) {
  let file = job.files.find((f) => f.is_main) ?? job.files[0], n = 1, page = null, failed = null
  const show = async () => {
    const mine = [file.id, n].join()
    page = failed = null
    d.redraw()
    try { const a = await call('page.image', { file: file.id, n }); if (mine === [file.id, n].join()) page = a } catch (e) { failed = errorText(e) }
    d.redraw()
  }
  const d = dialog({
    title: nameOf(job), width: 1100, id: 'drawing-box',
    body: () => h('div', { class: 'page-view', 'aria-busy': !page && !failed }, failed ? h('p', {}, failed) : page ? h('img', { src: page.data, alt: t('history.page_alt', { file: file.name, n }) }) : spin()),
    foot: () => [job.files.length > 1 ? pick(t('history.file'), job.files.map((f) => [f.id, f.name]), file.id, (id) => { file = job.files.find((f) => f.id === Number(id)); n = 1; show() }) : h('span', { class: 'hint nm' }, file.name), h('span', { class: 'gap' }),
      file.pages > 1 && [icoBtn('prev', t('history.page_before'), () => { n--; show() }, { disabled: n < 2 }), h('span', { class: 'mono' }, t('history.page', { n, all: Math.min(file.pages, 10) })), icoBtn('next', t('history.page_after'), () => { n++; show() }, { disabled: n >= Math.min(file.pages, 10) })]],
  })
  show()
}

// ---------- one past work ----------
const twoTimes = (setup, run, op) => setup == null && run == null ? '—' : t('history.times', { setup: setup == null ? '—' : time(setup, op?.setup_unit ?? 'm'), run: run == null ? '—' : time(run, op?.run_unit ?? 'm') })
function jobPane(job, { close, acts }) {
  const facts = [[t('cost.size'), job.x == null ? null : `${len(job.x, job.unit)} × ${len(job.y, job.unit)} × ${len(job.z, job.unit)} ${job.unit}`], [t('cost.material'), job.material], [t('cost.process'), job.process], [t('similar.customer'), job.customer], [t('history.quote_number'), job.quote_number], [t(job.confirmed_at ? 'history.confirmed' : 'history.date'), when(job.confirmed_at ?? job.at)]].filter(([, v]) => v)
  const priced = job.unit_e4?.some((x) => x != null) || job.sums?.total?.some((x) => x)
  const timed = job.operations.filter((o) => o.place === 'inside'), cur = job.currency
  return h('div', { class: 'job', 'data-id': job.id },
    h('header', {}, h('div', { class: 'who' }, h('h2', { class: 'inrow' }, h('span', { class: 'mono nm' }, nameOf(job)), job.revision && h('span', { class: 'tag' }, job.revision), job.outcome !== 'unknown' && h('span', { class: `tag ${job.outcome}` }, t(`history.outcome.${job.outcome}`))), job.number && job.name && h('p', { class: 'hint nm' }, job.name)), icoBtn('x', t('history.close'), close, { id: 'job-close' })),
    job.caution && h('div', { class: 'last' }, svg('info'), h('span', {}, job.caution)),
    h('div', { class: 'go' }, acts),
    h('dl', { class: 'jobfacts' }, facts.map(([k, v]) => h('div', {}, h('dt', {}, k), h('dd', {}, v)))),
    priced && h('section', {}, h('h3', {}, t('history.cost_price')),
      h('table', { class: 'plain bars' }, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('cost.quantity')), h('th', { scope: 'col' }, t('cost.cost')), h('th', { scope: 'col' }, t('price.unit_in', { currency: cur })))),
        h('tbody', {}, job.quantities.map((n, i) => { const total = job.sums.total[i], parts = ['material', 'inside', 'outside'].map((k) => [k, job.sums[k][i] ?? 0]), say2 = parts.map(([k, v]) => t('history.bar_part', { name: t(`price.scope.${k}`), amount: money(v, cur) })).join(', '); return h('tr', {}, h('td', { class: 'mono' }, comma(n)), h('td', {}, total ? h('span', { class: 'barline', role: 'img', tabindex: '0', 'aria-label': say2, 'data-tip': say2 }, parts.map(([k, v]) => v > 0 && h('i', { class: SCOPE[k], style: `width:${v / total * 100}%` }))) : '—'), h('td', { class: 'mono' }, job.unit_e4?.[i] == null ? '—' : price(job.unit_e4[i], cur, digitsOf(cur)))) }))),
      h('p', { class: 'legend' }, ['material', 'inside', 'outside'].map((k) => scopeTag(k)))),
    timed.length > 0 && h('section', {}, h('h3', {}, t('history.time')),
      h('table', { class: 'plain times' }, h('thead', {}, h('tr', {}, [t('cost.operation'), t('history.quoted'), t('history.actual')].map((x) => h('th', { scope: 'col' }, x)))),
        h('tbody', {}, timed.map((o) => h('tr', { 'data-id': `t${o.id}` }, h('td', {}, o.name), h('td', { class: 'mono' }, twoTimes(o.setup_cs, o.run_cs, o)), h('td', { class: 'mono' }, o.actual_setup_cs == null && o.actual_run_cs == null ? h('span', { class: 'hint' }, t('history.not_written')) : h('b', {}, twoTimes(o.actual_setup_cs, o.actual_run_cs, o)))))))),
    job.note && h('section', {}, h('h3', {}, t('cost.note')), h('p', { class: 'pre' }, job.note)))
}

// ---------- the list ----------
/** The archive shows no such filters, so none works there unseen. */
const pastFilter = () => U.archive ? { outcome: '', no_actual: false } : { outcome: PAST.outcome, no_actual: PAST.no_actual }
async function readPast(more = false) {
  const mine = ++PAST.turn
  PAST.busy = true
  try {
    const args = { q: PAST.q, ...pastFilter(), archived: U.archive }
    const have = more ? PAST.list.items : []
    const a = await call('history', { ...args, offset: have.length })
    const items = [...have, ...a.items]
    // After a change the pages that were open stay open.
    while (!more && items.length < Math.min(PAST.limit, a.total)) { const b = await call('history', { ...args, offset: items.length }); if (!b.items.length) break; items.push(...b.items) }
    if (mine !== PAST.turn) return
    PAST.list = { total: a.total, items }
    PAST.limit = Math.max(50, items.length)
    PAST.failed = null
  } catch (e) { if (mine !== PAST.turn) return; PAST.failed = errorText(e) }
  PAST.busy = false
  draw()
}
async function readJob(id) {
  try {
    const { job, gone } = await call('job', { id })
    if (U.job !== id) return
    if (gone || !job) { U.job = null; say(t('error.gone'), { error: true }) } else PAST.job = job
  } catch (e) { if (U.job !== id) return; U.job = null; sayError(e) }
  draw()
}
let pastTimer
function historyPage() {
  const key = JSON.stringify([PAST.q, PAST.outcome, PAST.no_actual, U.archive, S.rev])
  if (PAST.key !== key) {
    const other = PAST.where !== U.archive
    PAST.key = key
    PAST.where = U.archive
    if (other) Object.assign(PAST, { list: null, limit: 50 })
    PAST.jobAt = null
    later(() => readPast())
  }
  if (!U.job) Object.assign(PAST, { job: null, jobAt: null })
  else if (PAST.jobAt !== `${U.job} ${S.rev}`) { PAST.jobAt = `${U.job} ${S.rev}`; if (PAST.job?.id !== U.job) PAST.job = null; const id = U.job; later(() => { if (U.job === id) readJob(id) }) }
  const l = PAST.list, only = pastFilter(), filtered = !!(PAST.q || only.outcome || only.no_actual)
  const search = h('input', { class: 'field', type: 'search', id: 'history-find', placeholder: t('history.find'), 'aria-label': t('history.find'), value: PAST.q, maxlength: '100', oninput: (e) => { clearTimeout(pastTimer); const v = e.target; pastTimer = setTimeout(() => { PAST.q = v.value.trim(); TYPED.saved(v); PAST.limit = 50; draw() }, 250) } })
  const nothing = () => filtered ? [h('h2', {}, t('history.no_match')), btn(t('history.clear'), () => { Object.assign(PAST, { q: '', outcome: '', no_actual: false }); draw() })]
    : U.archive ? [h('h2', {}, t('history.no_archive')), h('p', {}, t('history.no_archive_text'))]
      : [h('h2', {}, t('history.none')), h('p', {}, t('history.none_text')), btn(t('import.title'), () => importDialog(), 'main', { id: 'import' })]
  const empty = l && !l.items.length && !filtered && !U.archive
  return h('div', { class: `pastpage ${U.job ? 'picked' : ''}` },
    h('div', { class: 'past-list' },
      h('div', { class: 'titlebar' }, U.archive && icoBtn('back', t('history.back'), () => go('history')), h('h1', {}, t(U.archive ? 'history.archive' : 'history.title')), h('span', { class: 'gap' }),
        !U.archive && [btn(S.counts.archived ? t('history.archive_n', { n: S.counts.archived }) : t('history.archive'), () => go('archive'), 'quiet', { id: 'archive' }), !empty && btn(t('import.title'), () => importDialog(), U.job ? '' : 'main', { id: 'import' })]),
      !empty && h('div', { class: 'titlebar past-filters' }, search,
        !U.archive && pick(t('history.outcome_title'), [['', t('history.any_outcome')], ...['won', 'lost', 'unknown'].map((x) => [x, t(`history.outcome.${x}`)])], PAST.outcome, (v) => { PAST.outcome = v; draw() }),
        !U.archive && h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: PAST.no_actual, onchange: (e) => { PAST.no_actual = e.target.checked; draw() } }), t('history.only_no_actual'))),
      PAST.failed ? h('div', { class: 'blank' }, h('p', {}, PAST.failed), btn(t('cost.do.again'), () => readPast())) : !l ? h('div', { class: 'blank', 'aria-busy': true }, spin()) : !l.items.length ? h('div', { class: 'blank' }, nothing())
        : h('div', { class: 'past-scroll' }, pastTable(l), l.items.length < l.total && h('div', { class: 'more-line' }, workBtn(t('history.more'), () => readPast(true)), h('span', { class: 'hint' }, t('history.shown', { n: l.items.length, all: l.total }))))),
    U.job && h('aside', { class: 'detail', 'aria-label': t('similar.detail') }, PAST.job ? jobPane(PAST.job, { close: closeJob, acts: jobActs(PAST.job) }) : h('div', { class: 'blank', 'aria-busy': true }, spin())))
}
function closeJob() { const id = U.job; go(U.archive ? 'archive' : 'history'); U.focus = `#history-list [data-id="${id}"] button` }
function pastTable(l) {
  const open = (id) => { U.job = id; draw() }
  const size = (i) => i.x == null ? '—' : `${len(i.x, i.unit)} × ${len(i.y, i.unit)} × ${len(i.z, i.unit)} ${i.unit}`
  return h('table', { class: 'list-table', id: 'history-list' },
    h('thead', {}, h('tr', {}, [['which', 'history.part'], ['mat', 'cost.material'], ['size', 'cost.size'], ['quoted', 'history.quoted'], ['actual', 'history.actual'], ['at', 'history.date']].map(([c, k]) => h('th', { class: c, scope: 'col' }, t(k))))),
    h('tbody', {}, l.items.map((i) => h('tr', { 'data-id': i.id, 'aria-current': U.job === i.id, onclick: (e) => { if (!e.target.closest('button')) open(i.id) } },
      h('td', { class: 'which' }, h('button', { type: 'button', onclick: () => open(i.id) }, h('span', { class: 'inrow' }, h('b', { class: 'mono nm' }, nameOf(i)), i.revision && h('span', { class: 'tag' }, i.revision), i.outcome !== 'unknown' && h('span', { class: `tag ${i.outcome}` }, t(`history.outcome.${i.outcome}`)), !i.searchable && h('span', { class: 'tag warn' }, t('history.unsearchable'))), i.number && i.name && h('span', { class: 'hint nm' }, i.name))),
      h('td', { class: 'mat' }, i.material || '—'), h('td', { class: 'size mono' }, size(i)), h('td', { class: 'quoted mono' }, twoTimes(i.setup_cs, i.run_cs)), h('td', { class: 'actual mono' }, i.actual_setup_cs == null && i.actual_run_cs == null ? h('span', { class: 'hint' }, t('history.not_written')) : twoTimes(i.actual_setup_cs, i.actual_run_cs)), h('td', { class: 'at' }, when(i.at))))))
}
function jobActs(job) {
  const name = nameOf(job)
  // Left before it is read again: it is no longer in this list.
  const leave = { saved() { U.job = null } }
  const archive = async (on) => { if (!await send('part.archive', { id: job.id, on }, leave)) return; say(t(on ? 'history.archived' : 'history.restored', { name }), { act: [t('cost.do.undo'), () => send('part.archive', { id: job.id, on: !on })] }) }
  if (job.archived) return [
    workBtn(t('history.restore'), () => archive(false), 'main', { id: 'restore' }), job.files?.length > 0 && btn(t('history.drawing'), () => drawingDialog(job)),
    workBtn(t('history.delete'), async () => { if (!await confirmAsk(t('history.delete_ask', { name }), t('history.delete_text'), t('history.delete'), true)) return; if (await send('part.delete', { id: job.id }, leave)) say(t('cost.deleted', { name })) }, 'danger', { id: 'delete-work' })]
  return [btn(t('actual.write'), () => actualsDialog(job), 'main', { id: 'actuals' }),
    workBtn(t('history.as_new'), async () => { const a = await send('part.from_history', { id: job.id }); if (a?.part) { openPart(a.part.id, 'cost'); say(t('history.made', { name })) } }, '', { id: 'as-new' }),
    icoBtn('more', t('history.other'), (e) => menu(e.currentTarget, [job.files?.length > 0 && { icon: 'file', text: t('history.drawing'), act: () => drawingDialog(job) }, { icon: 'open', text: t('history.open_part'), act: () => openPart(job.id, 'cost') }, { icon: 'archive', text: t('history.to_archive'), act: () => archive(true) }].filter(Boolean)), { 'aria-haspopup': 'menu' })]
}

// ---------- what it really took ----------
async function actualsOf(id) { try { const a = await call('job', { id }); if (a.job) actualsDialog(a.job); else say(t('error.gone'), { error: true }) } catch (e) { sayError(e) } }
function actualsDialog(job) {
  const inside = job.operations.filter((o) => o.place === 'inside')
  const show = (cs, unit) => cs == null ? '' : num(cs / TIME[unit], 2)
  const now = { text: '', caution: job.caution ?? '', outcome: job.outcome, by: null, read: '', filled: new Set(), rows: inside.map((o) => ({ o, setup: show(o.actual_setup_cs, o.setup_unit), run: show(o.actual_run_cs, o.run_unit), exact: { setup: o.actual_setup_cs, run: o.actual_run_cs } })) }
  const begun = JSON.stringify([now.rows.map((r) => [r.setup, r.run]), now.caution, now.outcome])
  const dirty = () => JSON.stringify([now.rows.map((r) => [r.setup, r.run]), now.caution, now.outcome]) !== begun
  const value = (text, unit) => { if (!text.trim()) return null; const n = toCs(text, unit); return n == null || n < 0 ? NaN : n }
  // 200 minutes are shown as 3.33 hours: as long as nobody typed there, the time itself is kept.
  const exactly = (r, k) => (r[k] && r[k] === show(r.exact[k], r.o[`${k}_unit`]) ? r.exact[k] : value(r[k], r.o[`${k}_unit`]))
  const lines = () => now.rows.map((r) => ({ id: r.o.id, setup_cs: exactly(r, 'setup'), run_cs: exactly(r, 'run') }))
  const bad = () => lines().some((l) => Number.isNaN(l.setup_cs) || Number.isNaN(l.run_cs))
  const look = (d) => { const b = d.box.querySelector('#actuals-save'); if (b) b.disabled = bad() || !dirty(); for (const f of d.box.querySelectorAll('[data-unit]')) f.setAttribute('aria-invalid', String(Number.isNaN(value(f.value, f.dataset.unit)))) }
  const fill = async (d) => {
    try {
      const a = await call('actuals.read', { part: job.id, text: now.text })
      now.filled = new Set()
      for (const l of a.lines) { const r = now.rows.find((x) => x.o.id === l.id); if (!r) continue; if (l.setup_cs != null) { r.exact.setup = l.setup_cs; r.setup = show(l.setup_cs, r.o.setup_unit); now.filled.add(`${l.id}setup`) } if (l.run_cs != null) { r.exact.run = l.run_cs; r.run = show(l.run_cs, r.o.run_unit); now.filled.add(`${l.id}run`) } }
      if (a.caution && !now.caution.includes(a.caution)) now.caution = [now.caution.trim(), a.caution].filter(Boolean).join('\n')
      now.by = now.filled.size ? a.by : 'nothing'
      now.read = now.text
      d.redraw(); look(d)
    } catch (e) { sayError(e) }
  }
  const cell = (d, r, k) => { const unit = r.o[`${k}_unit`]; return h('td', {}, h('span', { class: 'with' }, h('input', { class: `field mono ${now.filled.has(r.o.id + k) ? 'by-ai' : ''}`, 'data-unit': unit, inputmode: 'decimal', maxlength: '12', autocomplete: 'off', value: r[k], 'aria-label': t(k === 'setup' ? 'actual.setup_of' : 'actual.run_of', { name: r.o.name }), oninput: (e) => { r[k] = e.target.value; now.filled.delete(r.o.id + k); look(d) } }), t(`cost.unit.${unit}`))) }
  dialog({
    title: t('actual.title', { name: nameOf(job) }), width: 680, id: 'actuals-box',
    guard: async () => !(dirty() || (now.text.trim() && now.text !== now.read)) || confirmAsk(t('cost.leave.title'), t('cost.leave.body'), t('cost.leave.yes'), true),
    body: (d) => h('div', { class: 'fields' },
      inside.length ? [labeled(t('actual.paste'), h('textarea', { class: 'field', id: 'actuals-text', rows: '3', maxlength: '4000', placeholder: t('actual.paste_example'), value: now.text, oninput: (e) => { now.text = e.target.value; d.box.querySelector('#actuals-fill').disabled = !now.text.trim() } })),
        h('div', { class: 'go' }, workBtn(t('actual.fill'), () => fill(d), '', { id: 'actuals-fill', disabled: !now.text.trim() }), h('span', { class: 'hint', role: 'status' }, now.by ? t(`actual.by.${now.by}`) : '')),
        h('table', { class: 'plain wide actual-table' }, h('thead', {}, h('tr', {}, [t('cost.operation'), t('history.quoted'), t('actual.setup'), t('actual.run')].map((x) => h('th', { scope: 'col' }, x)))),
          h('tbody', {}, now.rows.map((r) => h('tr', { 'data-id': `a${r.o.id}` }, h('td', {}, r.o.name), h('td', { class: 'mono hint' }, twoTimes(r.o.setup_cs, r.o.run_cs, r.o)), cell(d, r, 'setup'), cell(d, r, 'run')))))] : h('p', { class: 'hint' }, t('actual.no_operation')),
      labeled(t('actual.caution'), h('textarea', { class: 'field', id: 'actuals-caution', rows: '2', maxlength: '2000', value: now.caution, oninput: (e) => { now.caution = e.target.value; look(d) } })),
      h('div', { class: 'labeled' }, h('span', {}, t('history.outcome_title')), h('div', { class: 'seg', role: 'group', 'aria-label': t('history.outcome_title') }, ['won', 'lost', 'unknown'].map((x) => h('button', { type: 'button', 'aria-pressed': now.outcome === x, onclick: () => { now.outcome = x; d.redraw(); look(d) } }, t(`history.outcome.${x}`)))))),
    foot: (d) => [h('span', { class: 'gap' }), cancelBtn(d), saveBtn(d, t('cost.do.save'), () => sendFrom(d, 'actuals.save', { part: job.id, rev: job.rev, lines: lines(), caution: now.caution.trim(), outcome: now.outcome }, () => { d.close(); say(t('actual.saved')) }), { id: 'actuals-save', disabled: bad() || !dirty() })],
  })
}

// ---------- old records ----------
const IMPORT_FIELDS = ['number', 'revision', 'name', 'customer', 'quote_number', 'date', 'material', 'x', 'y', 'z', 'process', 'setup', 'run', 'quantity', 'unit_price', 'note']
const importUnits = (field) => ['setup', 'run'].includes(field) ? ['m', 'h'] : ['x', 'y', 'z'].includes(field) ? ['mm', 'in'] : null
/** The text of a table saved by a spreadsheet: UTF-8, and where that does not fit the Korean, Japanese or Western encoding. */
async function tableText(file) {
  const bytes = new Uint8Array(await file.arrayBuffer())
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return new TextDecoder('utf-16le').decode(bytes)
  for (const kind of ['utf-8', { ko: 'euc-kr', ja: 'shift_jis', 'zh-Hans': 'gb18030' }[lang]]) try { if (kind) return new TextDecoder(kind, { fatal: true }).decode(bytes) } catch { /* the next one */ }
  return new TextDecoder('windows-1252').decode(bytes)
}
function importDialog() {
  const at = { step: 'paste', text: '', read: null, columns: [], order: null, check: null, checking: false, done: null, turn: 0, timer: null }
  const args = () => ({ text: at.text, columns: at.columns.map(({ field, unit }) => ({ field, unit })), order: at.order })
  const read = async (d) => {
    try {
      const a = await call('import.read', { text: at.text })
      Object.assign(at, { step: 'match', read: a, columns: a.columns.map((c) => ({ ...c })), check: null, order: null })
      d.redraw()
      check(d)
    } catch (e) { sayError(e) }
  }
  const check = async (d) => {
    const mine = ++at.turn
    at.checking = true
    d.redraw()
    try { const a = await call('import.check', args()); if (mine !== at.turn) return; at.check = a } catch (e) { if (mine !== at.turn) return; sayError(e) }
    at.checking = false
    if (OVER.includes(d)) d.redraw()
  }
  const setField = (d, c, field) => { for (const o of at.columns) if (o !== c && field && o.field === field) Object.assign(o, { field: null, unit: null }); c.field = field || null; const units = importUnits(c.field); c.unit = units ? units.includes(c.unit) ? c.unit : units[0] : null; check(d) }
  const asks = () => (at.check?.ask_order ?? at.read?.ask_order) && !at.order
  const paste = (d) => h('div', { class: 'fields' },
    labeled(t('import.paste'), h('textarea', { class: 'field mono', id: 'import-text', rows: '10', wrap: 'off', spellcheck: 'false', placeholder: t('import.example'), value: at.text, oninput: (e) => { at.text = e.target.value; d.box.querySelector('#import-next').disabled = !at.text.trim() } })),
    h('div', { class: 'go' }, h('label', { class: 'btn file-btn' }, svg('file'), t('import.file'), h('input', { type: 'file', id: 'import-file', 'aria-label': t('import.file'), accept: '.csv,.tsv,.txt,text/csv,text/plain', onchange: async (e) => { const f = e.target.files[0]; if (!f) return; if (f.size > 5e6) return say(t('import.too_big'), { error: true }); at.text = await tableText(f); d.redraw() } })), h('span', { class: 'hint' }, t('import.hint'))))
  const match = (d) => {
    const c = at.check, has = (f) => at.columns.some((x) => x.field === f)
    return h('div', { class: 'fields' },
      h('p', { class: 'hint', role: 'status' }, at.checking && spin(), t(at.read.by === 'ai' ? 'import.by_ai' : 'import.by_rules')),
      ((at.check?.ask_order ?? at.read.ask_order) || at.order) && h('div', { class: 'note ask-order', role: 'group', 'aria-label': t('import.order') }, h('span', {}, t('import.order')), h('span', { class: 'seg' }, ['mdy', 'dmy'].map((o) => h('button', { type: 'button', 'aria-pressed': at.order === o, onclick: () => { at.order = o; check(d) } }, t(`import.order_${o}`))))),
      !(['x', 'y', 'z'].every(has) && (has('setup') || has('run'))) && h('p', { class: 'warn-line' }, t('import.need')),
      h('div', { class: 'board' }, h('table', { class: 'match-table' },
        h('thead', {}, h('tr', {}, at.columns.map((col, i) => h('th', { 'data-id': `c${i}`, scope: 'col', class: col.field ? '' : 'unused' }, h('span', { class: 'nm', title: col.name }, col.name || t('import.no_name')), pick(t('import.column_is', { name: col.name || i + 1 }), [['', t('import.skip')], ...IMPORT_FIELDS.map((f) => [f, t(`import.field.${f}`)])], col.field ?? '', (v) => setField(d, col, v)), importUnits(col.field) ? pick(t('import.unit_of', { name: col.name || i + 1 }), importUnits(col.field).map((u) => [u, ['m', 'h'].includes(u) ? t(`cost.unit.${u}`) : u]), col.unit, (v) => { col.unit = v; check(d) }) : h('span', { class: 'no-unit' }))), h('th', {}))),
        h('tbody', {}, (c?.rows ?? []).map((r, i) => h('tr', { class: r.ok ? '' : 'bad-row', 'data-id': `r${i}` }, r.cells.map((x, j) => h('td', { class: `${x.bad ? 'bad' : ''} ${at.columns[j]?.field ? '' : 'unused'}`, 'aria-invalid': x.bad ? 'true' : null }, x.v)), h('td', { class: 'state' }, !r.ok ? h('span', { class: 'bad' }, t('import.row_bad')) : !r.usable && h('span', { class: 'hint' }, t('history.unsearchable')))))))),
      c && h('p', { class: 'hint', role: 'status' }, [t('import.preview', { n: c.rows.length, all: at.read.rows }), c.skip > 0 && t('import.skips', { n: c.skip }), c.bad > 0 && t('import.bads', { n: c.bad }), c.unusable > 0 && t('import.unusables', { n: c.unusable })].filter(Boolean).join(' · ')))
  }
  const done = () => h('div', { class: 'blank' }, svg('check', 28), h('h2', {}, t('import.done', { n: at.done.added })), h('p', { class: 'hint' }, [at.done.skipped > 0 && t('import.skips', { n: at.done.skipped }), at.done.bad > 0 && t('import.bads', { n: at.done.bad })].filter(Boolean).join(' · ')))
  dialog({
    title: t('import.title'), width: 980, id: 'import-box',
    guard: async () => at.step === 'done' || !at.text.trim() || confirmAsk(t('import.leave'), t(at.step === 'match' ? 'import.leave_text' : 'import.leave_paste'), t('import.leave_yes'), true),
    body: (d) => at.step === 'paste' ? paste(d) : at.step === 'match' ? match(d) : done(),
    foot: (d) => at.step === 'paste' ? [h('span', { class: 'gap' }), cancelBtn(d), workBtn(t('import.next'), () => read(d), 'main', { id: 'import-next', disabled: !at.text.trim() })]
      : at.step === 'match' ? [btn(t('import.back'), () => { at.step = 'paste'; at.turn++; d.redraw() }), h('span', { class: 'gap' }), asks() && h('span', { class: 'hint' }, t('import.order_first')), workBtn(t('import.add', { n: at.check?.add ?? 0 }), async () => { const a = await send('import.add', args()); if (a) { Object.assign(at, { step: 'done', done: a }); d.redraw() } }, 'main', { id: 'import-add', disabled: !at.check?.add || at.checking || asks() })]
        : [h('span', { class: 'gap' }), workBtn(t('cost.do.undo'), async () => { const a = await send('import.undo', { batch: at.done.batch }); if (a) { d.close(); say(t('import.undone', { n: at.done.added })) } }, '', { id: 'import-undo' }), btn(t('import.see'), () => { d.close(); go('history') }, 'main')],
  })
}

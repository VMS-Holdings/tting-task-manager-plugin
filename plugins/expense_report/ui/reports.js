// The reports: the list, one report on its sheet of paper, and the windows that put, return and submit.
const REPORT_STATES = ['draft', 'review', 'approved']
const REPORT_FILTER = { state: '', q: '', from: '', to: '', who: '', ...kept('reports', {}) }
const REPORT = { sort: null, picked: new Set(), rows: new Set(), glow: new Set(), detail: null, asking: '', busy: '', folds: kept('folds', {}) }
const DRAFTS = new Map()
let lastSave = Promise.resolve()

// ---------- fields that save when they are left ----------
/** A field of the page that saves itself. What is typed lives in DRAFTS, so drawing the page again loses nothing. */
function liveField(id, saved, rev, commit, { kind = 'input', oneLine = kind === 'input', ...props } = {}) {
  const d = DRAFTS.get(id)
  const el = h(kind, { id, 'data-empty': props.type === 'date' && !(d?.value ?? saved), ...props, value: d?.value ?? saved, title: d?.wrong || props.title, 'aria-invalid': d?.wrong ? 'true' : null,
    oninput: () => DRAFTS.set(id, { rev: DRAFTS.get(id)?.rev ?? rev, value: el.value }),
    onclick: (e) => e.stopPropagation(),
    onblur: () => setTimeout(() => leftField(id, saved, commit)),
    onkeydown: (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter' && oneLine) { e.preventDefault(); el.blur() }
      if (e.key === 'Escape') { e.stopPropagation(); DRAFTS.delete(id); el.value = saved; el.blur() }
    } })
  return el
}
function leftField(id, saved, commit) {
  const d = DRAFTS.get(id)
  if (!d || d.saving || document.activeElement?.id === id) return
  if (d.value === saved) return DRAFTS.delete(id)
  d.saving = true
  lastSave = lastSave.then(() => commit(d.value, d.rev)).then(() => DRAFTS.delete(id), (e) => { DRAFTS.set(id, { value: d.value, rev: d.rev, wrong: errorText(e) }); sayError(e) }).then(load)
}
/** Waits for the field that was just left. False when something on the page could not be saved. */
async function fieldsSaved() {
  await new Promise((r) => setTimeout(r))
  await lastSave
  const wrong = [...DRAFTS].find(([id, d]) => d.wrong && byId(id))
  if (wrong) byId(wrong[0]).focus()
  return !wrong
}
/** Saves over `rev`; when somebody was faster the person chooses which value stays. */
async function saveOver(method, args, mine, labels) {
  const out = await call(method, { ...args, ...mine })
  if (!out?.conflict) return
  const { gone, now } = out.conflict
  if (gone === 'purged' || !now) throw new Error('error.gone')
  const picked = await askConflict(gone, Object.keys(labels).map((k) => [labels[k].label, labels[k].show(now), labels[k].mine]))
  if (picked !== 'mine') return
  if (gone === 'trash') await call('expense.restore', { ids: [args.id] })
  await call(method, { ...args, ...mine, force: true })
}
const saveReport = (id, rev, field, value, label = t(`col.${field}`)) => saveOver('report.save', { id, rev }, { [field]: value }, { [field]: { label, show: (r) => r[field], mine: value } })
const leftAsWas = (skipped) => { const n = Array.isArray(skipped) ? skipped.length : skipped ?? 0; return n ? t('said.skipped', { n }) : '' }
const sumBy = (rows, key) => rows.reduce((n, r) => n + (r[key] ?? 0), 0)

// ---------- the list ----------
function reportRows() {
  const f = REPORT_FILTER, q = f.q.trim().toLowerCase()
  const rows = S.reports.filter((r) => (!f.state || r.state === f.state) && (!q || `${r.title} ${r.submitter} ${r.approver}`.toLowerCase().includes(q))
    && (!f.who || r.submitter === f.who) && (!f.from || (r.submitted_on && r.submitted_on >= f.from)) && (!f.to || (r.submitted_on && r.submitted_on <= f.to)))
  return sorted(rows, REPORT.sort, (r, k) => (k === 'state' ? REPORT_STATES.indexOf(r.state) : r[k]))
}
function filterReports(change) { Object.assign(REPORT_FILTER, change); keep('reports', REPORT_FILTER); draw() }
const resetReports = () => filterReports({ state: '', q: '', from: '', to: '', who: '' })
function openReport(id) {
  for (const [k, d] of DRAFTS) if (d.wrong) DRAFTS.delete(k)
  REPORT.rows.clear()
  REPORT.glow.clear()
  U.report = id
  U.reviewing = false
  open('reports')
}
const reportPeriod = (r) => (r.from ? (r.from === r.to ? shortDay(r.from) : `${shortDay(r.from)} ~ ${shortDay(r.to)}`) : t('report.no_period'))

async function newReport() {
  if (!(await confirmAsk(t('report.new_ask'), t('report.new_body'), t('report.new_yes')))) return
  const out = await run(() => call('report.create', {}))
  if (out?.id) openReport(out.id)
}
async function approveMany(ids) {
  const waiting = ids.map(reportOf).filter((r) => r?.state === 'review')
  if (!waiting.length) return say(t('report.none_waiting'), { error: true })
  const bad = waiting.filter((r) => r.violations).length
  const body = [t('report.approve_body', { n: waiting.length, amount: moneyFull(sumBy(waiting, 'total')) }), bad && t('report.approve_bad', { n: bad }), ids.length > waiting.length && t('report.approve_skip', { n: ids.length - waiting.length })].filter(Boolean).join('\n')
  if (!(await confirmAsk(t('report.approve_ask', { n: waiting.length }), body, t('report.approve')))) return
  const out = await run(() => call('report.approve', { ids }))
  if (!out) return
  REPORT.picked.clear()
  draw()
  say([t('report.approved_n', { n: out.n }), leftAsWas(out.skipped)].filter(Boolean).join(' '), { act: [t('report.see_journal'), () => openJournal()] })
}
async function deleteReports(ids) {
  const mine = ids.map(reportOf).filter((r) => r?.state === 'draft')
  if (!mine.length) return say(t('error.not_draft'), { error: true })
  if (!(await confirmAsk(t('report.delete_ask', { n: mine.length }), t('report.delete_body', { n: mine.reduce((n, r) => n + r.expenses.length, 0) }), t('act.delete'), true))) return
  const out = await run(() => call('report.delete', { ids }))
  if (!out) return
  REPORT.picked.clear()
  if (ids.includes(U.report)) U.report = null
  draw()
  say([t('report.deleted', { n: out.n }), leftAsWas(out.skipped)].filter(Boolean).join(' '))
}

function drawReportList(root) {
  const f = REPORT_FILTER, rows = reportRows()
  REPORT.picked = new Set([...REPORT.picked].filter((id) => rows.some((r) => r.id === id)))
  const picked = [...REPORT.picked]
  root.append(...[sampleBanner()].filter(Boolean))
  if (!S.reports.length) {
    return root.append(blank(t('report.empty'), t('report.empty_hint'), btn(t('report.pick_expenses'), () => open('expenses'), 'fill'), btn([svg('plus', 15), t('report.new')], newReport, 'line', { id: 'new-report' })))
  }
  const box = (state) => {
    const of = S.reports.filter((r) => r.state === state)
    return h('button', { type: 'button', id: `box-${state}`, 'aria-pressed': String(f.state === state), onclick: () => filterReports({ state: f.state === state ? '' : state }) },
      h('span', { class: 'top' }, h('i', { class: `dot ${state}` }), t(`state.${state}`)), h('span', { class: 'line' }, h('b', {}, comma(of.length)), h('span', { class: 'num' }, moneyFull(sumBy(of, 'total')))))
  }
  const people = [...new Set(S.reports.map((r) => r.submitter).filter(Boolean))]
  const off = !picked.length
  const idle = off ? ' r-idle' : ''
  root.append(h('div', { class: 'main reports', 'data-scroll': 'reports-page' },
    h('div', { class: 'tally r-boxes' }, REPORT_STATES.map(box)),
    h('div', { class: 'tools' },
      btn([svg('plus', 15), t('report.new')], newReport, 'fill', { id: 'new-report' }),
      btn([svg('spark', 15), t('review.name')], () => { U.reviewing = true; startReview(null); draw() }, 'ai', { id: 'review-all', disabled: !S.reports.some((r) => r.state === 'review') }),
      h('span', { class: 'gap' }),
      !off && h('b', { class: 'r-picked num' }, t('report.picked', { n: picked.length, amount: money(sumBy(picked.map(reportOf), 'total')) })),
      btn(t('report.approve_many'), () => approveMany(picked), 'line' + idle, { id: 'approve-many', disabled: off }),
      btn([svg('save', 15), t('act.export')], () => openExport({ reports: picked }), idle, { id: 'export-reports', disabled: off }),
      btn(t('act.delete'), () => deleteReports(picked), 'red' + idle, { id: 'delete-reports', disabled: off })),
    h('div', { class: 'r-sift' },
      h('input', { id: 'report-q', type: 'search', value: f.q, placeholder: t('report.search'), 'aria-label': t('report.search'), oninput: (e) => { if (!e.isComposing) filterReports({ q: e.target.value }) }, oncompositionend: (e) => filterReports({ q: e.target.value }) }),
      h('span', { class: 'r-span' }, h('span', { class: 'hint' }, t('col.submitted_on')),
        dated({ id: 'report-from', value: f.from, 'aria-label': t('report.from'), onchange: (e) => filterReports({ from: e.target.value }) }), '~',
        dated({ id: 'report-to', value: f.to, 'aria-label': t('report.to'), onchange: (e) => filterReports({ to: e.target.value }) })),
      select(f.who, [['', t('report.anyone')], ...people.map((p) => [p, p])], (who) => filterReports({ who }), { id: 'report-who', 'aria-label': t('col.submitter') }),
      rows.length > 0 && link(t(picked.length === rows.length ? 'put.clear' : 'act.pick_all'), () => { REPORT.picked = new Set(picked.length === rows.length ? [] : rows.map((r) => r.id)); draw() }, { id: 'pick-all-cards', class: 'link r-card-only' }),
      (f.state || f.q || f.from || f.to || f.who) && link(t('act.reset'), resetReports, { id: 'report-reset' })),
    rows.length ? reportTable(rows) : blank(t('report.no_match'), '', btn(t('act.reset'), resetReports)),
    h('div', { class: 'foot' }, h('span', {}, t('report.count', { n: rows.length })), h('span', {}, t('col.total'), ' ', h('b', {}, money(sumBy(rows, 'total')))), h('span', {}, t('col.refund_amount'), ' ', h('b', {}, money(sumBy(rows, 'refund')))))))
}
function reportTable(rows) {
  const head = (key, label, cls) => sortHead(label, key, REPORT.sort, (at) => { REPORT.sort = at; draw() }, cls)
  const all = rows.every((r) => REPORT.picked.has(r.id))
  return h('div', { class: 'table', 'data-scroll': 'reports' }, h('table', { class: 'r-cards r-report-list' },
    h('colgroup', {}, [44, null, 66, 104, 100, 92, 88, 88, 104, 82].map((w, n) => h('col', { style: w && `width:${w}px`, class: [4, 7, 9].includes(n) ? 'less' : '' }))),
    h('thead', {}, h('tr', {},
      h('th', { class: 'r-c-pick' }, h('input', { type: 'checkbox', id: 'pick-all', checked: all, 'aria-label': t('act.pick_all'), onchange: () => { REPORT.picked = new Set(all ? [] : rows.map((r) => r.id)); draw() } })),
      head('title', t('col.title')), head('violations', t('report.bad'), 'r'), head('total', t('col.amount'), 'r'), head('refund', t('col.refund'), 'r less'), head('submitter', t('col.submitter')),
      head('submitted_on', t('col.submitted_on')), head('approved_on', t('col.approved_on'), 'less'), head('state', t('col.state')), head('exported_on', t('state.exported'), 'less'))),
    h('tbody', {}, rows.map((r) => {
      const on = REPORT.picked.has(r.id), go = () => openReport(r.id)
      return h('tr', { tabindex: 0, id: `report-${r.id}`, 'data-report': r.id, class: on ? 'on' : '', 'aria-label': `${r.title}, ${t(`state.${r.state}`)}, ${money(r.total)}`, onclick: onRow(go), onkeydown: (e) => { if (e.target === e.currentTarget && e.key === 'Enter') go() } },
        h('td', { class: `r-c-pick r-edge ${r.state}`, onclick: (e) => e.stopPropagation() }, h('input', { type: 'checkbox', id: `pick-${r.id}`, 'data-pick': r.id, checked: on, 'aria-label': t('act.pick_one', { name: r.title }), onchange: () => { on ? REPORT.picked.delete(r.id) : REPORT.picked.add(r.id); draw() } })),
        h('td', { class: 'r-c-title' }, h('span', { class: 'shop' }, h('small', { class: 'num' }, reportPeriod(r), r.returned_on && r.state === 'draft' && tag(t('report.returned'), 'bad')), goBtn(`report-go-${r.id}`, h('b', { title: r.title }, r.title), go))),
        h('td', { class: 'r-c-bad r' }, r.violations ? h('span', { class: 'redpill', 'aria-label': t('report.bad_n', { n: r.violations }) }, comma(r.violations)) : r.odd ? h('span', { class: 'mark odd', title: t('report.odd_n', { n: r.odd }) }, '?') : h('span', { class: 'hint r-zero' }, '0')),
        h('td', { class: 'r-c-total r money' }, money(r.total)),
        h('td', { class: 'r-c-refund r num less' }, money(r.refund)),
        h('td', { class: 'r-c-who' }, two(r.submitter)),
        h('td', { class: 'r-c-day num' }, shortDay(r.resubmitted_on || r.submitted_on)),
        h('td', { class: 'r-c-done num less' }, shortDay(r.approved_on)),
        h('td', { class: 'r-c-state' }, statePill(r.state)),
        h('td', { class: 'r-c-out num less', title: r.exported_on ? day(r.exported_on) : null }, r.exported_on ? tag(shortDay(r.exported_on), 'good') : ''))
    }))))
}

// ---------- one report ----------
/** Fields, history, comments and the review are read apart from the rest, again whenever something was saved. */
function readDetail(id) {
  const key = `${id}:${S.rev}`
  if (REPORT.asking === key || REPORT.detail?.key === key) return
  REPORT.asking = key
  call('report.get', { id }).then((d) => {
    if (REPORT.asking !== key) return
    REPORT.detail = { key, id, ...d }
    if (U.report === id && U.tab === 'reports') draw()
  }).catch((e) => { if (REPORT.asking === key) { REPORT.detail = { key, id }; sayError(e) } })
}
async function reportStep(method, args, said) {
  if (REPORT.busy || !(await fieldsSaved())) return
  REPORT.glow.clear()
  REPORT.busy = method
  try {
    const out = await run(() => call(method, args))
    if (out) say(said)
    return out
  } finally { REPORT.busy = '' }
}
async function submitReport(r) {
  if (!(await fieldsSaved())) return
  try {
    const { blocks = [], violations = [] } = await call('report.check', { id: r.id })
    if (blocks.length || violations.length) return openSubmit(r.id, blocks, violations)
  } catch (e) { return sayError(e) }
  reportStep('report.submit', { id: r.id }, t('submit.done'))
}
async function approveReport(r) {
  if (await reportStep('report.approve', { ids: [r.id] }, t('report.approved_one'))) say(t('report.approved_one'), { act: [t('report.see_journal'), () => openJournal(r.id)] })
}
async function reopenReport(r) {
  const again = r.exported_on || r.expenses.some((id) => expenseOf(id)?.exported_on)
  if (await confirmAsk(t('report.reopen_ask'), [again && t('report.reopen_exported'), t('report.reopen_body')].filter(Boolean).join('\n'), t('report.reopen'), !!again)) reportStep('report.reopen', { id: r.id }, t('report.reopened'))
}
async function takeOut(r, ids) {
  const out = await run(() => call('report.take', { id: r.id, ids }))
  if (!out) return
  for (const id of ids) REPORT.rows.delete(id)
  draw()
  say([t('report.taken', { n: out.n }), leftAsWas(out.skipped)].filter(Boolean).join(' '), { act: [t('act.undo'), () => run(() => call('report.put', { id: r.id, ids }))] })
}
/** Points at rows of the report: what broke a rule, or what a submit stumbled on. */
function pointAtRows(ids) {
  REPORT.glow = new Set(ids)
  draw()
  const row = byId(`row-${ids[0]}`)
  row?.scrollIntoView({ block: 'center' })
  row?.focus({ preventScroll: true })
}

SCREENS.reports = {
  draw(root) {
    if (U.report && !reportOf(U.report)) U.report = null
    if (U.report) return drawReport(root, reportOf(U.report))
    if (U.reviewing) return drawReviewAll(root)
    drawReportList(root)
  },
  leave() { REPORT.glow.clear() },
  files: (items) => attachFiles(U.report, items),
}

function drawReport(root, r) {
  readDetail(r.id)
  const d = REPORT.detail?.id === r.id ? REPORT.detail : {}
  let ids = reportRows().map((x) => x.id)
  if (!ids.includes(r.id)) ids = S.reports.map((x) => x.id)
  const at = ids.indexOf(r.id)
  const rows = r.expenses.map(expenseOf).filter(Boolean)
  REPORT.rows = new Set([...REPORT.rows].filter((id) => r.expenses.includes(id)))
  const steps = {
    draft: [btn(t('report.submit'), () => submitReport(r), 'fill big', { id: 'submit' })],
    review: [btn(t('report.return'), () => openReturn(r.id), 'line big', { id: 'return' }), btn(t('report.approve'), () => approveReport(r), 'fill big', { id: 'approve' })],
    approved: [btn(t('report.see_journal'), () => openJournal(r.id), 'line big', { id: 'see-journal' })],
  }[r.state]
  const small = { review: link(t('report.recall'), () => reportStep('report.recall', { id: r.id }, t('report.recalled')), { id: 'recall' }), approved: link(t('report.reopen'), () => reopenReport(r), { id: 'reopen' }) }[r.state]
  root.append(h('div', { class: 'main' },
    h('div', { class: 'steps' },
      h('div', {}, btn([svg('left', 15), t('act.back')], () => { U.report = null; draw() }, 'bare', { id: 'back' })),
      steps,
      h('div', {}, small, h('span', { class: 'gap' }), h('span', { class: 'num' }, `${at + 1} / ${ids.length}`),
        icoBtn('left', t('act.previous'), () => openReport(ids[at - 1]), { id: 'previous-report', disabled: at <= 0 }), icoBtn('right', t('act.next'), () => openReport(ids[at + 1]), { id: 'next-report', disabled: at >= ids.length - 1 }))),
    h('div', { class: 'desk', 'data-scroll': `desk-${r.id}` }, h('article', { class: 'paper', id: 'report', 'aria-label': r.title },
      h('div', { class: `band ${r.state}` }, t(`state.${r.state}`), r.exported_on && h('span', { class: 'r-sent' }, t('report.exported', { date: day(r.exported_on) })), h('span', { class: 'gap' }),
        r.state === 'draft' && icoBtn('trash', t('report.delete'), () => deleteReports([r.id]), { id: 'delete-report' }),
        REPORT.busy === 'pdf' ? h('span', { class: 'icon', role: 'status', 'aria-label': t('pdf.making') }, spin()) : icoBtn('pdf', t('pdf.save'), () => saveReportPdf(r.id), { id: 'pdf' }),
        icoBtn('save', t('act.export'), () => openExport({ reports: [r.id] }), { id: 'export-report' })),
      reportTitle(r), reportFacts(r, d.fields ?? []), reportTools(r), reportExpenses(r, rows),
      reportFolds(r, rows, d)))))
}
function reportTitle(r) {
  const id = `title-${r.id}`, writing = REPORT.naming === r.id
  const field = writing && liveField(id, r.title, r.rev, async (v, rev) => { if (!v.trim()) throw new Error('error.need_title'); await saveReport(r.id, rev, 'title', v.trim()) }, { class: 'r-name', maxlength: 100, 'aria-label': t('col.title') })
  if (field) field.addEventListener('blur', () => setTimeout(() => { if (document.activeElement?.id !== id && !DRAFTS.get(id)) { REPORT.naming = 0; draw() } else if (document.activeElement?.id !== id) REPORT.naming = 0 }))
  const wrong = DRAFTS.get(id)?.wrong
  return h('div', { class: 'title' }, field || h('h1', {}, r.title),
    !writing && r.state === 'draft' && icoBtn('pen', t('report.rename'), () => { REPORT.naming = r.id; draw(); byId(id).select() }, { id: 'rename' }),
    wrong && h('span', { class: 'wrong' }, wrong), h('span', { class: 'gap' }), h('span', { class: 'sum num' }, moneyFull(r.total)))
}
function reportFacts(r, fields) {
  const line = (label, value, cls) => value && [h('dt', {}, label), h('dd', { class: cls }, value)]
  const name = (field) => r.state === 'draft'
    ? liveField(`${field}-${r.id}`, r[field], r.rev, (v, rev) => saveReport(r.id, rev, field, v.trim()), { class: 'r-quiet', list: 'report-people', maxlength: 40, placeholder: t('report.nobody'), 'aria-label': t(`col.${field}`) })
    : r[field]
  const long = fields.filter((f) => f.kind === 'long'), short = fields.filter((f) => f.kind !== 'long')
  return [h('div', { class: 'facts' },
    h('dl', {}, line(t('col.submitter'), name('submitter')), line(t('col.approver'), name('approver')),
      line(t('col.submitted_on'), day(r.submitted_on), 'num'), line(t('col.resubmitted_on'), day(r.resubmitted_on), 'num'), line(t('col.approved_on'), day(r.approved_on), 'num'), line(t('col.returned_on'), day(r.returned_on), 'num')),
    h('dl', { class: 'sums' }, line(t('col.total'), money(r.total)), line(t('col.refund_amount'), money(r.refund)), line(t('col.over'), money(r.over), r.over ? 'over' : '')),
    h('datalist', { id: 'report-people' }, S.people.filter((p) => p.inside && !p.hidden).map((p) => h('option', { value: p.name })))),
  r.return_reason && r.state !== 'approved' && h('div', { class: 'alert r-reason', id: 'return-reason-shown' }, h('b', {}, t('give_back.reason')), h('span', {}, r.return_reason)),
  fields.length > 0 && h('div', { class: 'r-extras' }, short.map((f) => reportField(r, f)), long.map((f) => reportField(r, f)))]
}
function reportField(r, f) {
  const id = `field-${r.id}-${f.id}`, value = f.value ?? '', save = (v, rev) => saveOver('report.save', { id: r.id, rev }, { fields: { [f.id]: v } }, { [f.id]: { label: f.label, show: (now) => now.fields?.[f.id] ?? value, mine: v } })
  const props = { 'aria-label': f.label, placeholder: f.hint || null, 'aria-required': f.required ? 'true' : null }
  let node
  if (r.state !== 'draft') node = h('span', { class: 'r-given' }, (f.kind === 'date' ? day(value) : value) || t('act.none'))
  else if (f.kind === 'choice') node = select(value, [['', f.hint || t('report.choose')], ...f.options.map((o) => [o, o])], (v) => run(() => save(v, r.rev)), { id, ...props })
  else node = liveField(id, value, r.rev, save, f.kind === 'long' ? { kind: 'textarea', rows: 3, ...props } : { type: f.kind === 'date' ? 'date' : 'text', maxlength: 200, ...props })
  return h('div', { class: 'r-extra' + (f.kind === 'long' ? ' r-long' : '') }, h('label', { class: f.required ? 'need' : '', for: id }, f.label), node)
}

// ---------- the expenses of a report ----------
function reportTools(r) {
  const ids = [...REPORT.rows], n = ids.length
  return h('div', { class: 'tools r-within' },
    n ? [h('b', { class: 'num' }, t('report.picked', { n, amount: money(sumBy(ids.map(expenseOf), 'base')) })),
      r.state !== 'approved' && btn(t('report.bulk'), () => openBulk(ids), 'small', { id: 'bulk' }),
      r.state === 'draft' && btn(t('report.take'), () => takeOut(r, ids), 'small', { id: 'take' }),
      r.state === 'review' && btn(t('give_back.picked'), () => openReturn(r.id, { ids }), 'small red', { id: 'return-picked' }),
      btn(t('act.export'), () => openExport({ expenses: ids }), 'small', { id: 'export-picked' })]
      : r.state === 'draft' ? btn([svg('plus', 14), t('put.open')], () => openPut(r.id), 'line small', { id: 'put' }) : h('b', {}, t('report.expenses', { n: r.expenses.length })),
    r.expenses.length > 0 && link(t(n === r.expenses.length ? 'put.clear' : 'act.pick_all'), () => { REPORT.rows = new Set(n === r.expenses.length ? [] : r.expenses); draw() }, { id: 'row-all-cards', class: 'link r-card-only' }),
    h('span', { class: 'gap' }),
    r.state !== 'approved' && r.expenses.length > 0 && btn([svg('spark', 14), t('review.name')], () => { foldOpen('review', true); startReview(r.id); draw(); byId('fold-review')?.scrollIntoView({ block: 'nearest' }) }, 'ai small', { id: 'review', disabled: !!reviewOf(r.id)?.running }))
}
function attendeeText(e) {
  const names = e.attendees.map((a) => personOf(a.person)?.name).filter(Boolean)
  return names.length > 1 ? t('report.with', { name: names[0], n: names.length - 1 }) : names[0] ?? ''
}
async function saveCell(e, rev, field, value, label, shown) {
  await saveOver('expense.save', { id: e.id, rev }, { [field]: value }, { [field]: { label, show: (now) => (field === 'memo' ? now.memo : money(now.refund_amount)), mine: shown } })
}
function reportRefund(e, locked) {
  if (!e.refund) return h('small', { class: 'hint' }, t('report.no_refund'))
  if (locked) return h('small', { class: 'hint num' }, t('col.refund'), ' ', money(e.refund_amount))
  const save = async (v, rev) => {
    const n = v.trim() ? readMoney(v) : null
    if (v.trim() && n == null) throw new Error('error.bad_refund')
    await saveCell(e, rev, 'refund_manual', n, t('col.refund_amount'), n == null ? t('report.auto') : money(n))
  }
  return h('label', { class: 'hint r-refund', onclick: (ev) => ev.stopPropagation() }, t('col.refund'), liveField(`refund-${e.id}`, moneyText(e.refund_amount), e.rev, save, { class: 'r-quiet num', style: `width:calc(${(DRAFTS.get(`refund-${e.id}`)?.value ?? money(e.refund_amount)).length}ch + 16px)`, inputmode: 'decimal', title: t('report.refund_hint', { max: money(e.refund_max) }), 'aria-label': `${e.shop} ${t('col.refund_amount')}` }))
}
function reportExpenses(r, rows) {
  if (!rows.length) return h('div', { class: 'r-bare-table' }, h('p', { class: 'hint' }, t(r.state === 'draft' ? 'report.no_expenses' : 'error.empty_report')), r.state === 'draft' && btn([svg('plus', 15), t('put.open')], () => openPut(r.id), 'line', { id: 'put-first' }))
  const all = rows.every((e) => REPORT.rows.has(e.id)), locked = r.state === 'approved', ids = rows.map((e) => e.id)
  return h('table', { class: 'r-cards r-report-rows' },
    h('colgroup', {}, [36, 28, 28, 62, null, 122, 122, 110, 138, 92, 86, 34].map((w, n) => h('col', { style: w && `width:${w}px`, class: { 6: 'r-k-method', 7: 'r-k-category', 8: 'r-k-memo', 9: 'less', 10: 'less' }[n] }))),
    h('thead', {}, h('tr', {}, h('th', { 'aria-label': t('report.marks') }), h('th', { class: 'r-c-pick' }, h('input', { type: 'checkbox', id: 'row-all', checked: all, 'aria-label': t('act.pick_all'), onchange: () => { REPORT.rows = new Set(all ? [] : ids); draw() } })), h('th', { 'aria-label': t('report.number') }),
      h('th', {}, t('col.date')), h('th', {}, t('col.shop')), h('th', { class: 'r' }, t('col.amount')), h('th', {}, t('col.method')), h('th', {}, t('col.category')), h('th', {}, t('col.memo')), h('th', { class: 'less' }, t('col.attendees')), h('th', { class: 'less' }, t('col.note')), h('th', { 'aria-label': t('report.take') }))),
    h('tbody', {}, rows.map((e, n) => {
      const on = REPORT.rows.has(e.id), go = () => openExpense(e.id, ids)
      const notes = e.notes.map((x) => t(`note.${x}`))
      return h('tr', { tabindex: 0, id: `row-${e.id}`, 'data-expense': e.id, class: [on && 'on', REPORT.glow.has(e.id) && 'r-glow'].filter(Boolean).join(' '), 'aria-label': `${n + 1}. ${e.shop}, ${money(e.base)}`, onclick: onRow(go), onkeydown: (ev) => { if (ev.target === ev.currentTarget && ev.key === 'Enter') go() } },
        h('td', { class: 'r-c-mark whole' }, markOf(e, (v) => openRule(e, v))),
        h('td', { class: 'r-c-pick', onclick: (ev) => ev.stopPropagation() }, h('input', { type: 'checkbox', id: `pick-row-${e.id}`, 'data-pick': e.id, checked: on, 'aria-label': t('act.pick_one', { name: e.shop }), onchange: () => { on ? REPORT.rows.delete(e.id) : REPORT.rows.add(e.id); draw() } })),
        h('td', { class: 'r-c-no num' }, n + 1),
        h('td', { class: 'r-c-day num', title: [day(e.date), e.time].filter(Boolean).join(' ') }, shortDay(e.date)),
        h('td', { class: 'r-c-title' }, h('span', { class: 'shop' }, goBtn(`row-go-${e.id}`, h('b', { title: e.shop }, e.shop), go), (e.currency !== baseCurrency() || e.returned) && h('small', { class: 'num', title: e.returned?.reason }, e.returned && tag(t('report.returned'), 'bad'), e.currency !== baseCurrency() && `${e.currency} ${money(e.amount, e.currency)}`))),
        h('td', { class: 'r-c-total r whole' }, h('span', { class: 'money' }, money(e.base)), reportRefund(e, locked)),
        h('td', { class: 'r-c-method' }, methodCell(e)),
        h('td', { class: 'r-c-category', title: e.category_name }, e.category_name ? two(e.category_name) : tag(t('report.no_category'), 'odd')),
        h('td', { class: 'r-c-memo' }, locked ? h('span', { class: 'hint two', title: e.memo }, e.memo) : liveField(`memo-${e.id}`, e.memo, e.rev, (v, rev) => { const memo = v.replace(/\s+/g, ' ').trim(); return saveCell(e, rev, 'memo', memo, t('col.memo'), memo) }, { kind: 'textarea', oneLine: true, rows: wide(e.memo) > 8.5 ? 2 : 1, class: 'r-quiet', maxlength: 200, placeholder: t('col.memo'), 'aria-label': `${e.shop} ${t('col.memo')}` })),
        h('td', { class: 'r-c-who less', title: e.attendees.map((a) => personOf(a.person)?.name).join(', ') }, two(attendeeText(e))),
        h('td', { class: 'r-c-note less', title: notes.join(', ') }, notes[0] && tag(notes[0]), notes.length > 1 && h('span', { class: 'hint' }, ` +${notes.length - 1}`)),
        h('td', { class: 'r-c-take whole' }, r.state === 'draft' && icoBtn('x', t('report.take_one', { name: e.shop }), (ev) => { ev.stopPropagation(); takeOut(r, [e.id]) }, { id: `take-${e.id}` })))
    })))
}

// ---------- what folds ----------
const FOLDS_OPEN = { review: true, notes: true, rules: true }
const foldIsOpen = (key) => REPORT.folds[key] ?? FOLDS_OPEN[key] ?? false
function foldOpen(key, on) { REPORT.folds[key] = on; keep('folds', REPORT.folds) }
function reportFold(key, label, side, body) {
  const on = foldIsOpen(key)
  return h('section', { class: 'fold' }, h('button', { type: 'button', id: `fold-${key}`, 'aria-expanded': String(on), onclick: () => { foldOpen(key, !on); draw() } }, svg(on ? 'up' : 'down'), label, side), on && h('div', {}, body()))
}
/** The same sentence once, with the expenses it is about. */
function groupTexts(rows, list, text) {
  const groups = new Map()
  for (const e of rows) for (const text_ of new Set(list(e).map(text))) groups.set(text_, [...(groups.get(text_) ?? []), e.id])
  return [...groups]
}
const reportCount = (n) => n > 0 && h('span', { class: 'count' }, comma(n))
function reportFolds(r, rows, d) {
  const bad = groupTexts(rows, (e) => e.violations, ruleText), odd = groupTexts(rows, (e) => e.odd, oddText)
  const notes = groupTexts(rows, (e) => e.notes, (x) => t(`note.${x}`))
  const files = [...new Map(rows.flatMap((e) => e.receipts.map((id) => [id, e])))]
  const badRows = rows.filter((e) => e.violations.length).length
  const ruleLine = ([text, ids], cls) => h('li', { 'data-id': text }, h('button', { class: 'rule', type: 'button', onclick: () => pointAtRows(ids) }, h('span', {}, text), h('span', { class: cls }, comma(ids.length))))
  return [
    rows.length > 0 && (r.state !== 'approved' || reviewOf(r.id)?.v) && reportFold('review', t('review.name'), reviewSide(r.id), () => reviewBody(r.id)),
    notes.length > 0 && reportFold('notes', t('col.note'), null, () => h('ul', { class: 'r-notes' }, notes.map(([text, ids]) => h('li', { 'data-id': text }, h('button', { class: 'pill', type: 'button', onclick: () => pointAtRows(ids) }, text, h('b', { class: 'num' }, comma(ids.length))))))),
    reportFold('rules', t('report.rules'), badRows > 0 && h('span', { class: 'redpill' }, comma(badRows)), () => [
      h('p', { class: 'hint' }, badRows ? t('report.bad_total', { n: badRows }) : t('report.all_good')),
      h('ul', {}, bad.map((g) => ruleLine(g, 'redpill')), odd.map((g) => ruleLine(g, 'redpill odd')))]),
    reportFold('receipts', t('col.receipt'), reportCount(files.length), () => files.length ? h('div', { class: 'r-shots' }, files.map(([id, e], n) => h('button', { type: 'button', id: `shot-${id}`, 'aria-label': `${t('col.receipt')}: ${e.shop}`, onclick: () => openViewer(files.map(([f]) => f), n) }, receiptThumb(id), h('span', { class: 'cut' }, e.shop), h('span', { class: 'hint num' }, money(e.base))))) : h('p', { class: 'hint' }, t('report.no_receipts'))),
    reportFold('files', t('report.files'), reportCount(r.files.length), () => reportFiles(r)),
    reportFold('comments', t('report.comments'), reportCount(d.comments?.length ?? r.comments), () => reportComments(r, d.comments)),
    reportFold('history', t('report.history'), null, () => reportHistory(d)),
  ]
}
async function attachFiles(id, items) {
  const r = reportOf(id)
  if (!r) return
  const wrong = r.state === 'approved' ? 'report.files_locked' : r.files.length + items.length > 10 ? 'report.files_many' : items.some((f) => f.size > 25 * 1024 * 1024) ? 'report.files_big' : ''
  if (wrong) return say(t(wrong), { error: true, ms: 6000 })
  foldOpen('files', true)
  if (await run(() => call('report.attach', { id, files: items.map(({ name, b64, path }) => (path ? { name, path } : { name, b64 })) }))) say(t('report.attached', { n: items.length }))
}
async function detachFile(r, f) {
  const old = await call('file.get', { id: f.id }).catch(() => null)
  if (await run(() => call('report.detach', { id: r.id, file: f.id }))) say(t('report.detached', { name: f.name }), { act: old?.b64 ? [t('act.undo'), () => run(() => call('report.attach', { id: r.id, files: [{ name: f.name, b64: old.b64 }] }))] : null })
}
const downloadFile = async (f) => { try { const { file } = await call('file.save', { id: f.id }); await saveFile(file, f.name) } catch (e) { sayError(e) } }
const reportFiles = (r) => [
  h('ul', { class: 'r-files' }, r.files.map((f) => h('li', { 'data-id': f.id }, svg('clip', 15), h('span', { class: 'cut', title: f.name }, f.name), h('span', { class: 'hint num' }, size(f.size)), h('span', { class: 'gap' }), icoBtn('save', t('report.download', { name: f.name }), () => downloadFile(f)), r.state !== 'approved' && icoBtn('trash', t('report.detach', { name: f.name }), () => detachFile(r, f))))),
  r.state !== 'approved' && h('div', { class: 'r-attach' }, fileButton(t('report.attach'), '', (files) => attachFiles(r.id, files), { many: true, cls: 'line small', id: 'attach', icon: 'clip' }), h('span', { class: 'hint' }, t('report.files_hint'))),
]
const whoText = (who) => (raw(`report.by.${who}`) ? t(`report.by.${who}`) : who)
function reportComments(r, list) {
  const id = `comment-${r.id}`
  const add = async () => {
    const text = (DRAFTS.get(id)?.value ?? '').trim()
    if (!text) return byId(id).focus()
    if (await run(() => call('report.comment', { id: r.id, text }))) { DRAFTS.delete(id); draw() }
  }
  return [h('div', { class: 'r-say-it' },
    h('textarea', { id, rows: 2, maxlength: 1000, placeholder: t('report.comment_hint'), 'aria-label': t('report.comments'), value: DRAFTS.get(id)?.value ?? '', oninput: (e) => DRAFTS.set(id, { value: e.target.value }), onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) add() } }),
    btn(t('report.comment_add'), add, 'line', { id: 'add-comment' })),
  h('ul', { class: 'r-talk' }, (list ?? []).map((c) => h('li', {}, h('span', { class: 'hint' }, `${whoText(c.who)} · ${moment(c.at)}`), h('p', {}, c.text))))]
}
function historyValue(x, v) {
  if (v === '' || v == null) return t('act.none')
  if (['amount', 'vat'].includes(x.field) && /^-?\d+$/.test(v)) return money(Number(v), S.expenses.find((e) => e.shop === x.shop)?.currency)
  if (['base', 'refund_amount', 'refund_manual', 'total'].includes(x.field) && /^-?\d+$/.test(v)) return money(Number(v))
  if (x.field === 'refund') return t(v === '1' ? 'sheet.yes' : 'sheet.no')
  if (x.field === 'method') return t(`method.${v}`)
  return /^\d{4}-\d\d-\d\d$/.test(v) ? day(v) : v
}
function historyText(x) {
  const name = { refund_manual: 'refund_amount' }[x.field] ?? x.field
  const label = ['col', 'state', 'report'].map((g) => `${g}.${name}`).find((k) => typeof raw(k) === 'string')
  const said = [h('span', {}, x.shop && h('b', {}, `${x.shop} `), t(`report.did.${x.what}`))]
  if (x.field && (x.before || x.after)) said.push(h('span', { class: 'r-change' }, label ? t(label) : name, ': ', h('s', {}, historyValue(x, x.before)), ' → ', h('b', {}, historyValue(x, x.after))))
  else if (x.after || x.field === 'trash') said.push(h('span', { class: 'r-change' }, x.after || t(label)))
  return said
}
const reportHistory = (d) => h('ol', { class: 'r-history' }, (d.history ?? []).map((x) => h('li', {}, h('span', { class: 'hint num' }, moment(x.at)), tag(whoText(x.who), x.who === 'ai' ? 'ai' : ''), h('div', {}, historyText(x)))))

// ---------- putting expenses in ----------
function openPut(id) {
  const picked = new Set(), f = { q: '', from: '', to: '', sort: null }
  const w = openWindow({ id: 'window-put', width: 720, draw: () => {
    const loose = S.expenses.filter((e) => e.state === 'loose'), q = f.q.trim().toLowerCase()
    for (const x of picked) if (!loose.some((e) => e.id === x)) picked.delete(x)
    const rows = sorted(loose.filter((e) => (!q || e.shop.toLowerCase().includes(q)) && (!f.from || e.date >= f.from) && (!f.to || e.date <= f.to)), f.sort, (e, k) => e[k])
    const all = rows.length > 0 && rows.every((e) => picked.has(e.id))
    const flip = (x) => { picked.has(x) ? picked.delete(x) : picked.add(x); w.draw() }
    const head = (key, cls) => sortHead(t(`col.${key === 'base' ? 'amount' : key}`), key, f.sort, (at) => { f.sort = at; w.draw() }, cls)
    const set = (k) => (e) => { f[k] = e.target.value; w.draw() }
    return {
      title: t('put.title'),
      body: [h('div', { class: 'r-sift' },
        h('input', { id: 'put-q', type: 'search', 'data-first': true, value: f.q, placeholder: t('put.search'), 'aria-label': t('put.search'), oninput: (e) => { f.q = e.target.value; if (!e.isComposing) w.draw() }, oncompositionend: set('q') }),
        h('span', { class: 'r-span' }, dated({ id: 'put-from', value: f.from, 'aria-label': t('report.from'), onchange: set('from') }), '~', dated({ id: 'put-to', value: f.to, 'aria-label': t('report.to'), onchange: set('to') })),
        (f.q || f.from || f.to) && link(t('act.reset'), () => { Object.assign(f, { q: '', from: '', to: '' }); w.draw() })),
      rows.length ? h('table', { class: 'r-put-list' },
        h('colgroup', {}, [34, 44, null, 104, 130, 78].map((x, n) => h('col', { style: x && `width:${x}px`, class: n === 4 ? 'r-slim' : '' }))),
        h('thead', {}, h('tr', {}, h('th', {}, h('input', { type: 'checkbox', id: 'put-all', checked: all, 'aria-label': t('act.pick_all'), onchange: () => { for (const e of rows) all ? picked.delete(e.id) : picked.add(e.id); w.draw() } })), h('th', { 'aria-label': t('col.receipt') }), head('shop'), head('base', 'r'), h('th', { class: 'r-slim' }, t('col.category')), head('date'))),
        h('tbody', {}, rows.map((e) => h('tr', { class: picked.has(e.id) ? 'on' : '', 'data-expense': e.id, onclick: (ev) => { if (!ev.target.closest('button, input')) flip(e.id) } },
          h('td', {}, h('input', { type: 'checkbox', id: `put-${e.id}`, 'data-pick': e.id, checked: picked.has(e.id), 'aria-label': t('act.pick_one', { name: e.shop }), onchange: () => flip(e.id) })),
          h('td', { class: 'whole' }, receiptThumb(e.receipts[0])), h('td', {}, h('span', { class: 'r-putshop' }, markOf(e), h('b', { class: 'cut', title: e.shop }, e.shop))), h('td', { class: 'r money' }, money(e.base)), h('td', { class: 'r-slim' }, two(e.category_name)), h('td', { class: 'num' }, shortDay(e.date))))))
        : h('p', { class: 'r-nothing hint' }, t(loose.length ? 'put.no_match' : 'put.nothing'))],
      foot: [btn(t('put.clear'), () => { picked.clear(); w.draw() }, '', { id: 'put-clear', disabled: !picked.size }), h('span', { class: 'gap' }), picked.size > 0 && h('span', { class: 'num hint' }, money(sumBy([...picked].map(expenseOf), 'base'))), btn(t('act.cancel'), () => w.close()),
        btn(t('put.save', { n: picked.size }), async () => {
          const out = await run(() => call('report.put', { id, ids: [...picked] }))
          if (!out) return
          w.close()
          say([t('put.done', { n: out.n }), leftAsWas(out.skipped)].filter(Boolean).join(' '))
        }, 'fill', { id: 'put-save', disabled: !picked.size })],
    }
  } })
  w.saved = () => w.draw()
}

// ---------- giving it back ----------
/** The whole report, or only the expenses in `ids`. The reason starts from what the review wrote. */
function openReturn(id, { ids = [], reason = '' } = {}) {
  const first = reportOf(id), picked = new Set(ids)
  let part = ids.length > 0 && first.expenses.length > 1, text = reason, typed = !!reason, wrong = '', busy = false
  const written = () => (reviewOf(id)?.v?.items ?? []).filter((i) => i.draft && !i.fine && (part ? picked.has(i.expense) : ['policy', 'receipt'].includes(i.badge)))
    .map((i) => { const shop = expenseOf(i.expense)?.shop ?? ''; return i.draft.includes(shop) ? i.draft : `${shop} ${money(expenseOf(i.expense).amount, expenseOf(i.expense).currency)}: ${i.draft}` }).join('\n').slice(0, 500)
  const w = openWindow({ id: 'window-return', width: 560, draw: () => {
    const r = reportOf(id)
    if (!typed) text = written()
    const rows = r.expenses.map(expenseOf).filter(Boolean)
    return {
      title: t('give_back.title'),
      body: h('div', { class: 'r-stack' },
        rows.length > 1 && segment(part ? 'part' : 'whole', [['whole', t('give_back.whole')], ['part', t('give_back.part')]], (v) => { part = v === 'part'; w.draw() }, t('give_back.which')),
        part && rows.length > 1 && h('ul', { class: 'r-choose' }, rows.map((e) => h('li', {}, h('label', {}, h('input', { type: 'checkbox', id: `back-${e.id}`, checked: picked.has(e.id), onchange: () => { picked.has(e.id) ? picked.delete(e.id) : picked.add(e.id); w.draw() } }), h('span', { class: 'num hint' }, shortDay(e.date)), h('b', { class: 'cut' }, e.shop), h('span', { class: 'gap' }), h('span', { class: 'money' }, money(e.base)))))),
        h('p', { class: 'hint' }, t(part ? 'give_back.part_hint' : 'give_back.whole_hint', { title: r.title })),
        h('label', { class: 'up' }, h('span', { class: 'need' }, t('give_back.reason')), h('textarea', { id: 'return-reason', 'data-first': true, rows: 5, maxlength: 500, value: text, placeholder: t('give_back.reason_hint'), 'aria-invalid': wrong ? 'true' : null, oninput: (e) => { text = e.target.value; typed = true } })),
        !typed && text && h('p', { class: 'hint r-written' }, svg('spark', 13), t('give_back.written')),
        wrong && h('p', { class: 'wrong', role: 'alert' }, wrong)),
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.close()), btn(t('report.return'), async () => {
        if (busy) return
        wrong = part && !picked.size ? t('give_back.need_pick') : !text.trim() ? t('error.need_reason') : ''
        if (wrong) { w.draw(); return byId('return-reason').focus() }
        busy = true
        const out = await run(() => call('report.return', { id, reason: text.trim(), ...(part ? { ids: [...picked] } : {}) }))
        busy = false
        if (!out) return
        w.close()
        REPORT.rows.clear()
        REPORT.glow.clear()
        draw()
        out.moved ? say(t('give_back.moved', { n: picked.size }), { act: [t('act.open'), () => openReport(out.moved)], ms: 8000 }) : say(t('give_back.done'))
      }, 'redfill', { id: 'return-save' })],
    }
  } })
}

// ---------- before it is submitted ----------
function openSubmit(id, blocks, violations) {
  const all = [...new Set([...blocks, ...violations].flatMap((b) => b.ids ?? []))]
  const fix = () => {
    w.close()
    if (blocks.some((b) => b.kind === 'empty')) return openPut(id)
    const field = blocks.find((b) => b.kind === 'field')
    if (field) { const f = (REPORT.detail?.fields ?? []).find((x) => x.label === field.label); byId(`field-${id}-${f?.id}`)?.focus(); return }
    if (all.length) pointAtRows(all)
  }
  const names = (ids) => (ids ?? []).map((x) => expenseOf(x)).filter(Boolean)
  const line = (text, ids, cls) => h('li', { class: cls }, h('div', { class: 'r-why-not' }, h('b', {}, text), ids?.length > 0 && h('span', { class: 'redpill' }, comma(ids.length))), ids?.length > 0 && h('p', { class: 'hint' }, names(ids).slice(0, 4).map((e) => `${e.shop} ${money(e.base)}`).join(', '), ids.length > 4 && ` +${ids.length - 4}`))
  const w = openWindow({ id: 'window-submit', width: 520, draw: () => ({
    title: t(blocks.length ? 'submit.blocked' : 'submit.title'),
    body: h('div', { class: 'r-stack' },
      blocks.length > 0 && [h('p', {}, t('submit.blocked_hint')), h('ul', { class: 'r-stops' }, blocks.map((b) => line(t(`submit.block.${b.kind}`, { label: b.label ?? '' }), b.ids, 'r-stop')))],
      violations.length > 0 && [h('p', {}, t('submit.hint')), h('ul', { class: 'r-stops' }, violations.map((v) => line(ruleText(v), v.ids)))]),
    foot: [h('span', { class: 'gap' }), btn(t('submit.fix'), fix, blocks.length ? 'fill' : '', { id: 'submit-fix' }), !blocks.length && btn(t('submit.anyway'), () => { w.close(); reportStep('report.submit', { id }, t('submit.done')) }, 'fill', { id: 'submit-anyway' })],
  }) })
}

// ---------- the PDF ----------
const SHEET = { width: 1654, height: 2339, edge: 110 }
/** Lines of `text` no wider than `width`; a word that is too long is cut. */
function pdfLines(c, text, width) {
  const lines = []
  for (const part of String(text ?? '').split('\n')) {
    let line = ''
    const words = [...new Intl.Segmenter(lang, { granularity: 'word' }).segment(part)].map((s) => s.segment).flatMap((s) => (c.measureText(s).width > width ? [...s] : [s]))
    for (const s of words) {
      if (line && c.measureText(line + s.trimEnd()).width > width) { lines.push(line.trimEnd()); line = s.trimStart() } else line += s
    }
    lines.push(line.trimEnd())
  }
  return lines
}
/** Draws A4 sheets one after another; a sheet is turned into a JPEG as soon as it is full. */
function paperRoll(title) {
  const canvas = document.createElement('canvas'), c = canvas.getContext('2d'), family = getComputedStyle(document.body).fontFamily, pages = []
  canvas.width = SHEET.width
  canvas.height = SHEET.height
  const roll = {
    c, y: SHEET.edge, bottom: SHEET.height - 120, left: SHEET.edge, right: SHEET.width - SHEET.edge,
    font(px, weight = 400, color = '#1d1f23') { c.font = `${weight} ${px}px ${family}`; c.fillStyle = color; c.textBaseline = 'alphabetic'; c.textAlign = 'left' },
    text(s, x, y, align = 'left') { c.textAlign = align; c.fillText(s, x, y); c.textAlign = 'left' },
    rule(y, color = '#d5d8dd', thick = 2) { c.fillStyle = color; c.fillRect(roll.left, y, roll.right - roll.left, thick) },
    clean() { c.fillStyle = '#fff'; c.fillRect(0, 0, SHEET.width, SHEET.height); roll.y = SHEET.edge },
    finish() {
      roll.font(22, 400, '#6b7078')
      let name = title
      while (c.measureText(name).width > 1200) name = `${name.slice(0, -5)}…`
      roll.text(name, roll.left, SHEET.height - 60)
      roll.text(String(pages.length + 1), roll.right, SHEET.height - 60, 'right')
      pages.push(canvas.toDataURL('image/jpeg', .85).split(',')[1])
    },
    next() { roll.finish(); roll.clean() },
    room(height) { if (roll.y + height > roll.bottom) { roll.next(); return true } return false },
    /** Text that may run over to the next sheet. */
    flow(s, x, width, px, weight, color) { roll.font(px, weight, color); for (const l of pdfLines(c, s, width)) { if (roll.room(px * 1.5)) roll.font(px, weight, color); roll.text(l, x, roll.y + px * 1.1); roll.y += px * 1.5 } },
    heading(s) { roll.room(150); roll.y += 34; roll.font(32, 700); roll.text(s, roll.left, roll.y + 32); roll.y += 58 },
    done() { roll.finish(); return pages },
  }
  roll.clean()
  return roll
}
function pdfHead(p, r, fields) {
  const { c } = p, color = { draft: '#217acb', review: '#607b1d', approved: '#2b7566' }[r.state]
  c.fillStyle = color
  c.fillRect(p.left, p.y, p.right - p.left, 58)
  p.font(28, 700, '#fff')
  p.text(t('sheet.report'), p.left + 24, p.y + 39)
  p.text(t(`state.${r.state}`), p.right - 24, p.y + 39, 'right')
  p.y += 90
  p.font(46, 700)
  const total = moneyFull(r.total), room = p.right - p.left - c.measureText(total).width - 60, top = p.y
  p.flow(r.title, p.left, room, 46, 700)
  p.font(46, 700)
  p.text(total, p.right, top + 50, 'right')
  p.y += 16
  p.rule(p.y)
  p.y += 24
  const facts = [['submitter', r.submitter], ['approver', r.approver], ['submitted_on', day(r.submitted_on)], ['resubmitted_on', day(r.resubmitted_on)], ['returned_on', day(r.returned_on)], ['approved_on', day(r.approved_on)]].filter(([, v]) => v)
  const sums = [['total', money(r.total)], ['refund_amount', money(r.refund)], ['over', money(r.over)]]
  const start = p.y
  facts.forEach(([k, v], n) => { p.font(26, 400, '#6b7078'); p.text(t(`col.${k}`), p.left, start + 34 + n * 46); p.font(26, 500); p.text(pdfLines(c, v, 480)[0], p.left + 260, start + 34 + n * 46) })
  sums.forEach(([k, v], n) => { p.font(26, 400, '#6b7078'); p.text(t(`col.${k}`), p.left + 860, start + 34 + n * 46); p.font(28, 700, k === 'over' && r.over ? '#c4242a' : '#1d1f23'); p.text(v, p.right, start + 34 + n * 46, 'right') })
  p.y = start + 46 * Math.max(facts.length, sums.length) + 20
  const rest = [...fields.filter((f) => f.value).map((f) => [f.label, f.kind === 'date' ? day(f.value) : f.value]), ...(r.return_reason && r.state !== 'approved' ? [[t('give_back.reason'), r.return_reason]] : [])]
  for (const [label, value] of rest) {
    p.font(26, 400, '#6b7078')
    const labels = pdfLines(c, label, 240)
    p.room(labels.length * 38)
    p.font(26, 400, '#6b7078')
    labels.forEach((l, n) => p.text(l, p.left, p.y + 29 + n * 38))
    const least = p.y + labels.length * 38
    p.flow(value, p.left + 260, p.right - p.left - 260, 26, 500)
    p.y = Math.max(p.y, least > p.bottom ? 0 : p.y > least - 1 ? p.y : least) + 8
  }
}
function pdfTable(p, r, rows) {
  const { c } = p
  const cols = [['', 50, 'left', (e, n) => String(n + 1)], ['date', 150, 'left', (e) => [day(e.date), e.time].filter(Boolean).join('\n')], ['shop', 290, 'left', (e) => e.shop + (e.currency === baseCurrency() ? '' : `\n${e.currency} ${money(e.amount, e.currency)}`)], ['category', 200, 'left', (e) => e.category_name],
    ['method', 190, 'left', (e) => t(`method.${e.method}`) + (e.last4 ? `\n${e.last4}` : '')], ['memo', 254, 'left', (e) => [e.memo, attendeeText(e)].filter(Boolean).join('\n')], ['amount', 150, 'right', (e) => money(e.base)], ['refund', 150, 'right', (e) => (e.refund ? money(e.refund_amount) : '')]]
  const head = () => {
    const tops = cols.map(([k, w]) => { p.font(23, 600, '#5a5f67'); return k ? pdfLines(c, k === 'memo' ? `${t('col.memo')}, ${t('col.attendees')}` : t(`col.${k}`), w - 16) : [''] }), high = Math.max(...tops.map((l) => l.length)) * 30 + 20
    c.fillStyle = '#f1f3f6'
    c.fillRect(p.left, p.y, p.right - p.left, high)
    p.font(23, 600, '#5a5f67')
    let x = p.left
    cols.forEach(([, w, align], n) => { tops[n].forEach((l, m) => p.text(l, align === 'right' ? x + w - 8 : x + 8, p.y + 34 + m * 30, align)); x += w })
    p.y += high
  }
  p.heading(t('report.expenses', { n: rows.length }))
  head()
  rows.forEach((e, n) => {
    const bold = (k) => (k === 'amount' || k === 'shop' ? 600 : 400)
    const cells = cols.map(([k, w, , of]) => { p.font(24, bold(k)); return pdfLines(c, of(e, n), w - 16) }), high = Math.max(...cells.map((l) => l.length)) * 34 + 22
    if (p.room(high)) head()
    let x = p.left
    cols.forEach(([k, w, align], m) => {
      p.font(24, bold(k), k === '' && (e.violations.length || e.odd.length) ? (e.violations.length ? '#c4242a' : '#805a00') : '#1d1f23')
      cells[m].forEach((l, i) => p.text(l, align === 'right' ? x + w - 8 : x + 8, p.y + 36 + i * 34, align))
      x += w
    })
    p.y += high
    p.rule(p.y - 2)
  })
  p.room(60)
  p.font(26, 700)
  p.text(t('col.total'), p.left + 8, p.y + 42)
  p.text(money(r.total), p.right - 158, p.y + 42, 'right')
  p.text(money(r.refund), p.right - 8, p.y + 42, 'right')
  p.y += 60
}
function pdfRules(p, rows) {
  const lines = [...groupTexts(rows, (e) => e.violations, ruleText).map((g) => [...g, '#c4242a']), ...groupTexts(rows, (e) => e.odd, oddText).map((g) => [...g, '#805a00'])]
  if (!lines.length) return
  p.heading(t('report.rules'))
  for (const [text, ids, color] of lines) {
    p.room(110)
    p.flow(text, p.left, p.right - p.left, 26, 600, color)
    p.flow(ids.map((id) => { const n = rows.findIndex((e) => e.id === id); return `${n + 1}. ${rows[n].shop} ${money(rows[n].base)}` }).join(', '), p.left + 24, p.right - p.left - 24, 24, 400, '#5a5f67')
    p.y += 10
  }
}
async function pdfReceipts(p, rows) {
  const files = new Map()
  rows.forEach((e, n) => e.receipts.forEach((id) => files.set(id, [...(files.get(id) ?? []), `${n + 1}. ${e.shop} ${money(e.base)}`])))
  const named = []
  let at = 0
  const wide = (p.right - p.left - 40) / 2, high = (p.bottom - SHEET.edge - 100) / 2
  for (const [id, labels] of files) {
    const f = await wholeFile(id)
    const img = new Image()
    img.src = `data:${f.type};base64,${f.b64}`
    if (!f.type.startsWith('image/') || !(await img.decode().then(() => true, () => false))) { named.push([labels, f.name]); continue }
    if (at % 4 === 0) { p.next(); p.font(32, 700); p.text(t('col.receipt'), p.left, p.y + 20) }
    const x = p.left + (at % 2) * (wide + 40), y = SHEET.edge + 50 + Math.floor((at % 4) / 2) * (high + 25)
    p.font(24, 600)
    p.text(pdfLines(p.c, labels.join(', '), wide)[0], x, y + 24)
    const k = Math.min(wide / img.width, (high - 50) / img.height)
    p.c.drawImage(img, x, y + 40, img.width * k, img.height * k)
    p.c.strokeStyle = '#d5d8dd'
    p.c.strokeRect(x, y + 40, img.width * k, img.height * k)
    at++
  }
  if (!named.length) return
  if (at) p.next()
  p.heading(t('pdf.named'))
  for (const [labels, name] of named) p.flow(`${labels.join(', ')}: ${name}`, p.left, p.right - p.left, 26)
}
async function reportPages(id) {
  const { fields = [] } = await call('report.get', { id }), r = reportOf(id), rows = r.expenses.map(expenseOf).filter(Boolean), p = paperRoll(r.title)
  pdfHead(p, r, fields)
  pdfTable(p, r, rows)
  pdfRules(p, rows)
  await pdfReceipts(p, rows)
  return p.done()
}
async function saveReportPdf(id) {
  if (REPORT.busy || !(await fieldsSaved())) return
  REPORT.busy = 'pdf'
  draw()
  try {
    const { file, name } = await call('pdf.make', { report: id, pages: await reportPages(id), width: SHEET.width, height: SHEET.height })
    await saveFile(file, name)
  } catch (e) { sayError(e) } finally { REPORT.busy = ''; draw() }
}

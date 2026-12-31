// Reports: their names, one with its conditions and its table, and a customer's statement of account.
const REPORTS = { receivable: ['aging', 'aging_detail', 'invoices', 'quotes'], received: ['payments'], sales: ['by_customer', 'by_item', 'by_staff'] }
/** What each report can be narrowed by. */
const ASKS = { aging: ['at', 'by', 'show', 'steps'], aging_detail: ['at', 'by', 'customer', 'bucket'], invoices: ['period', 'customer', 'status'], quotes: ['period', 'customer', 'status'], payments: ['period', 'customer'], by_customer: ['period'], by_item: ['period'], by_staff: ['period'] }
const REPORT_STATUS = { invoices: ['sent', 'partial', 'paid', 'overdue', 'written_off', 'draft', 'void'], quotes: ['draft', 'sent', 'accepted', 'declined', 'expired', 'invoiced'] }
/** Conditions, order and the last answer of each report, kept while the plugin is open. */
const REPORT = { params: {}, sort: {}, got: null }

// ---------- a period ----------
const dayOf = (y, m, d) => new Date(Date.UTC(y, m, d)).toISOString().slice(0, 10)
const PERIODS = ['month', 'last_month', 'quarter', 'year', 'last_year']
function periodDays(name) {
  const [y, m] = S.today.split('-').map(Number)
  const q = Math.floor((m - 1) / 3) * 3
  return { month: [dayOf(y, m - 1, 1), dayOf(y, m, 0)], last_month: [dayOf(y, m - 2, 1), dayOf(y, m - 1, 0)], quarter: [dayOf(y, q, 1), dayOf(y, q + 3, 0)], year: [dayOf(y, 0, 1), dayOf(y, 12, 0)], last_year: [dayOf(y - 1, 0, 1), dayOf(y - 1, 12, 0)] }[name]
}
/** Chooses a period by its name or by its two days. `p` has `from`, `to` and `period`; `changed` runs when both days are there. */
function periodPicker(p, changed) {
  const days = (key) => h('input', { type: 'date', value: p[key], 'aria-label': t(`reports_ui.${key}`), 'data-field': key, onchange: (e) => { p[key] = e.target.value; p.period = 'own'; if (p.from && p.to) changed() } })
  return h('div', { class: 'row wrap' },
    select([...PERIODS.map((x) => [x, t(`reports_ui.period.${x}`)]), ['own', t('reports_ui.period.own')]], p.period, (x) => { p.period = x; if (x !== 'own') [p.from, p.to] = periodDays(x); changed() }, { 'aria-label': t('reports_ui.period_label'), 'data-field': 'period', class: 'short' }),
    h('span', { class: 'row days' }, days('from'), h('span', { 'aria-hidden': 'true' }, '–'), days('to')))
}
const inPeriod = (name) => { const [from, to] = periodDays(name); return { period: name, from, to } }

// ---------- a report ----------
const paramsOf = (name) => (REPORT.params[name] ??= {
  ...(ASKS[name].includes('period') && inPeriod(name === 'payments' || name.startsWith('by_') ? 'month' : 'year')),
  ...(ASKS[name].includes('at') && { at: S.today, by: 'due' }),
  ...(name === 'aging' && { show: 'amount', buckets: 4, width: 15 }),
})
/** What the server takes: `period` is only of the screen. */
const askedOf = (name) => { const { period, customer_name, ...params } = paramsOf(name); return params }
const reportAsk = (name) => ({ name, params: askedOf(name), ...REPORT.sort[name] })

function reportConditions(name, changed) {
  const p = paramsOf(name)
  const has = (x) => ASKS[name].includes(x)
  const some = (label, el) => h('label', { class: 'cond' }, h('span', { class: 'sub' }, label), el)
  const count = (key, min, max) => h('input', { type: 'number', min, max, value: p[key], class: 'num', 'data-field': key, onchange: (e) => { const n = Math.round(Number(e.target.value)); p[key] = Math.min(max, Math.max(min, Number.isFinite(n) ? n : min)); e.target.value = p[key]; changed() } })
  const customer = has('customer') && combo({
    value: p.customer_name ?? '', label: t('reports_ui.customer'), placeholder: t('reports_ui.all_customers'), extra: { 'data-field': 'customer' },
    load: (q) => call('customers.list', { q, hidden: true, offset: 0, limit: 20 }).then(({ rows }) => [{ id: null, name: t('reports_ui.all_customers') }, ...rows.map((r) => ({ id: r.id, name: r.display }))]),
    onpick: (r) => { p.customer = r.id; p.customer_name = r.id ? r.name : ''; changed() },
    ontype: (text) => { if (!text && p.customer) { p.customer = null; p.customer_name = ''; changed() } },
  })
  return h('div', { class: 'conds' },
    has('period') && periodPicker(p, changed),
    has('at') && some(t('reports_ui.at'), h('input', { type: 'date', value: p.at, 'data-field': 'at', onchange: (e) => { p.at = e.target.value || S.today; changed() } })),
    has('by') && some(t('reports_ui.by'), select([['due', t('reports_ui.by_due')], ['date', t('reports_ui.by_date')]], p.by, (x) => { p.by = x; changed() }, { 'data-field': 'by' })),
    has('steps') && [some(t('reports_ui.buckets'), count('buckets', 1, 8)), some(t('reports_ui.width'), count('width', 1, 90))],
    has('show') && seg([['amount', t('reports_ui.show_amount')], ['count', t('reports_ui.show_count')]], p.show, (x) => { p.show = x; changed() }, t('reports_ui.show')),
    customer && h('div', { class: 'cond-customer' }, customer),
    has('status') && some(t('reports_ui.status'), select([['', t('reports_ui.all_status')], ...REPORT_STATUS[name].map((x) => [x, t(`st.${x}`)])], p.status, (x) => { p.status = x || null; changed() }, { 'data-field': 'status' })),
    has('bucket') && p.bucket != null && h('span', { class: 'chip' }, h('span', {}, t('reports_ui.one_bucket')), icoBtn('x', t('reports_ui.bucket_clear'), () => { p.bucket = null; changed() })))
}
const RIGHT = ['number', 'money', 'percent']
function reportCell(kind, v) {
  if (v == null || v === '') return h('span', { class: 'sub' }, kind === 'text' || kind === 'day' ? '' : '–')
  if (kind === 'money') return v ? amount(v) : h('span', { class: 'sub' }, '0')
  if (kind === 'day') return day(v)
  if (kind === 'status') return state(v)
  if (kind === 'percent') return h('div', { class: 'rate' }, h('div', { class: 'rate-bar', 'aria-hidden': 'true' }, h('i', { style: `width:${Math.min(100, Math.max(0, Number(v)))}%` })), h('span', {}, `${shown(v)}%`))
  if (kind === 'number') return shown(v)
  return h('span', { class: 'two' }, v)
}
function reportTable(name, got, sorted) {
  const s = (REPORT.sort[name] ??= {})
  const cls = (c) => (RIGHT.includes(c.kind) ? 'num' : c.kind === 'text' ? 'words' : '')
  const named = got.columns.find((c) => c.key === 'number') ?? got.columns[0]
  const cell = (r, c) => {
    const inner = reportCell(c.kind, r.cells[c.key])
    const into = r.targets?.[c.key]
    return into && r.cells[c.key] ? h('button', { class: 'link', type: 'button', onclick: (e) => { e.stopPropagation(); openAging(into) } }, inner) : inner
  }
  return h('div', { class: 'wide', id: 'report-table' }, h('table', { class: 'sheet ledger' },
    h('thead', {}, h('tr', {}, got.columns.map((c) => h('th', { class: cls(c), scope: 'col', 'aria-sort': s.sort === c.key ? (s.desc ? 'descending' : 'ascending') : 'none' },
      h('button', { type: 'button', onclick: () => { REPORT.sort[name] = { sort: c.key, desc: s.sort === c.key ? !s.desc : RIGHT.includes(c.kind) }; sorted() } }, c.title, s.sort === c.key && h('span', { 'aria-hidden': 'true' }, s.desc ? ' ↓' : ' ↑')))))),
    h('tbody', {}, got.rows.map((r, n) => h('tr', { ...(r.target && { 'data-id': `r${n}`, onclick: (e) => { if (!e.target.closest('button')) go(r.target) } }) }, got.columns.map((c) => h('td', { class: cls(c) }, c === named && r.target ? h('button', { class: 'link name-link', type: 'button', onclick: () => go(r.target) }, cell(r, c)) : cell(r, c)))))),
    h('tfoot', {}, h('tr', {}, got.columns.map((c, i) => h('td', { class: cls(c) }, i || got.totals[c.key] != null ? got.totals[c.key] != null && reportCell(c.kind, got.totals[c.key]) : t('reports_ui.total')))))))
}
/** From an amount of the aging table to the invoices it is made of. */
function openAging(params) {
  REPORT.params.aging_detail = { ...paramsOf('aging_detail'), customer: null, customer_name: '', bucket: null, ...params }
  go('reports/aging_detail')
}
const fileMenu = (what, params) => ['xlsx', 'csv'].map((format) => ({ text: t(`exports.${format}`), do: () => work(async () => { const { files } = await call('export', { what, params: params(), format }); await saveFiles(files) }) }))

async function drawReport(name, box) {
  const mine = here()
  const out = h('div', { class: 'scroll', id: 'report' })
  const conditions = h('div', {})
  let turn = 0
  const show = () => {
    const { got } = REPORT
    const plain = askedOf(name)
    conditions.replaceChildren(reportConditions(name, again))
    out.replaceChildren(got.rows.length ? reportTable(name, got, again) : h('div', { class: 'empty' }, h('p', {}, t(plain.from ? `reports_ui.none_in.${name}` : 'reports_ui.none_late')),
      plain.from && paramsOf(name).period !== 'year' && btn(t('reports_ui.whole_year'), () => { Object.assign(paramsOf(name), inPeriod('year')); again() })))
  }
  const read = async () => { const now = ++turn; const got = await call('reports.run', reportAsk(name)); if (now === turn && mine()) { REPORT.got = got; return true } }
  const again = async () => { try { if (await read()) drawAround(show) } catch (e) { sayError(e) } }
  box.replaceChildren(
    h('div', { class: 'page-head report-head' }, icoBtn('left', t('reports_ui.all'), () => go('reports')), h('h1', { class: 'clip gap' }, t(`reports_ui.name.${name}`)),
      btn([svg('pdf'), t('reports_ui.pdf')], (e) => savePdf({ what: 'report', params: reportAsk(name) }, e.currentTarget), 'small', { 'data-key': 'pdf' }),
      btn([t('exports.open'), svg('down', 14)], (e) => openMenu(e.currentTarget, fileMenu('report', () => reportAsk(name))), 'small', { 'aria-haspopup': 'menu', 'data-key': 'export' })),
    conditions, out)
  const wait = waitingIn(out)
  try { if (await read()) show() } finally { wait() }
  REPORT.again = async () => ((await read()) ? show : undefined)
}
function drawReportNames(box) {
  box.replaceChildren(h('div', { class: 'scroll pad' }, h('h1', { style: 'margin-bottom:16px' }, t('nav.reports')), h('div', { class: 'report-groups' }, Object.entries(REPORTS).map(([group, names]) => h('section', {}, h('div', { class: 'section-head' }, h('h2', {}, t(`reports_ui.group.${group}`))),
    h('div', { class: 'todo' }, names.map((name) => h('button', { class: 'todo-row report-name', type: 'button', onclick: () => go(`reports/${name}`) }, h('span', {}, h('b', { class: 'strong' }, t(`reports_ui.name.${name}`)), h('span', { class: 'sub' }, t(`reports_ui.about.${name}`))), svg('right', 14)))))))))
}
SCREENS.reports = {
  draw([, name], box) { REPORT.again = null; return ASKS[name] ? drawReport(name, box) : drawReportNames(box) },
  reload: ([, name]) => (ASKS[name] ? REPORT.again?.() : undefined),
}

// ---------- a statement ----------
/** What a customer was invoiced and paid in a period, with what was open before and after it. */
async function drawStatement(customerId, box) {
  const p = (REPORT.statement ??= { ...inPeriod('month'), open: false })
  const asked = () => ({ customer: customerId, from: p.from, to: p.to, open: p.open })
  const conditions = h('div', {}), out = h('div', {})
  let turn = 0
  const show = (s) => {
    conditions.replaceChildren(h('div', { class: 'conds flat' }, periodPicker(p, again), seg([[false, t('reports_ui.st_all')], [true, t('reports_ui.st_open')]], p.open, (x) => { p.open = x; again() }, t('reports_ui.st_what')),
      h('span', { class: 'gap' }),
      h('div', { class: 'row' },
        btn([svg('mail'), t('reports_ui.mail')], () => openMail({ what: 'statement', id: customerId, params: asked() }), 'small', { 'data-key': 'mail' }),
        btn([svg('pdf'), t('reports_ui.pdf')], (e) => savePdf({ what: 'statement', id: customerId, params: asked() }, e.currentTarget), 'small', { 'data-key': 'pdf' }),
        btn([t('exports.open'), svg('down', 14)], (e) => openMenu(e.currentTarget, fileMenu('statement', asked)), 'small', { 'aria-haspopup': 'menu', 'data-key': 'export' }))))
    const sums = [['opening', s.opening], ['charged', s.charged], ['received', s.received], ['closing', s.closing]]
    out.replaceChildren(
      h('dl', { class: 'statement-sums' }, sums.map(([k, n]) => h('div', {}, h('dt', { class: 'sub' }, t(k === 'closing' && n < 0 ? 'reports_ui.st_ahead' : `reports_ui.st_${k}`)), h('dd', { class: 'num' + (k === 'closing' ? ' strong' : '') }, money(k === 'closing' && n < 0 ? -n : n))))),
      s.rows.length ? h('div', { class: 'wide' }, h('table', { class: 'sheet plain ledger statement-table' },
        h('thead', {}, h('tr', {}, [['date', ''], ['what', ''], ['charge', 'num'], ['paid', 'num'], ['balance', 'num']].map(([k, c]) => h('th', { class: c, scope: 'col' }, t(`reports_ui.st_${k}`))))),
        h('tbody', {}, s.rows.map((r, n) => h('tr', { ...(r.target && { 'data-id': `s${n}`, onclick: (e) => { if (!e.target.closest('button')) go(r.target) } }) }, h('td', {}, day(r.date)),
          h('td', {}, t(`reports_ui.line.${r.kind}`), ' ', r.number && (r.target ? h('button', { class: 'link', type: 'button', onclick: () => go(r.target) }, r.number) : r.number), r.detail && h('p', { class: 'sub clip' }, r.detail)),
          h('td', { class: 'num' }, r.charge ? amount(r.charge) : ''), h('td', { class: 'num' }, r.paid ? amount(r.paid) : ''), h('td', { class: 'num strong' }, amount(r.balance))))),
        h('tfoot', {}, h('tr', {}, h('td', {}, t('reports_ui.total')), h('td'), h('td', { class: 'num' }, amount(s.charged)), h('td', { class: 'num' }, amount(s.received)), h('td', { class: 'num' }, amount(s.closing))))))
        : h('div', { class: 'empty' }, h('p', {}, t('reports_ui.st_none')), p.period !== 'year' && btn(t('reports_ui.whole_year'), () => { Object.assign(p, inPeriod('year')); again() })))
  }
  const again = async () => {
    const now = ++turn
    try {
      const s = await call('reports.statement', asked())
      if (now === turn) drawAround(() => show(s))
    } catch (e) { if (now === turn) out.replaceChildren(h('p', { class: 'bad', role: 'alert' }, errorText(e)), btn(t('error.retry'), again, 'small')) }
  }
  box.replaceChildren(conditions, out)
  await again()
}

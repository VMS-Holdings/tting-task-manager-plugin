// The five settlement tables and the file they go out in.
const Report = { only: false, settle: {}, busy: '' }
const REPORTS = ['summary', 'daily', 'index', 'funds', 'back']

PAGES.report = {
  async draw() {
    const kind = REPORTS.includes(U.tab.report) ? U.tab.report : 'summary'
    if (Report.project !== S.project.id) Object.assign(Report, { project: S.project.id, settle: {} })
    const r = await call('report', { kind, only_submitted: Report.only, ...here() })
    const save = (what, label, cls, id) => btn([Report.busy === what ? spin() : svg('save', 16), label], () => reportSave(what), cls, { id, disabled: !!Report.busy })
    return [
      pageHead(t('report.title'), gap(), save(kind, t('report.export'), '', 'export'), save('all', t('report.export_all'), 'accent', 'export-all')),
      h('div', { class: 'head' }, tabs(kind, REPORTS.map((k) => [k, t(`report.${k}`), `r-${k}`]), (v) => { U.tab.report = v; drawPage(true) }, { role: 'tab', label: t('report.title') }), gap(),
        select(Report.only ? '1' : '', [['', t('report.all')], ['1', t('report.only_submitted')]], (v) => { Report.only = !!v; drawPage() }, { class: 'in fit', id: 'report-only', 'aria-label': t('report.which') })),
      REPORT[kind](r), h('p', { class: 'foot' }, t('foot')),
    ]
  },
}
async function reportSave(kind) {
  const at = here()
  await saves
  Report.busy = kind
  drawPage()
  try { await saveOut(await call('export', { kind, only_submitted: Report.only, ...at })) } catch (e) { sayError(e) } finally { Report.busy = ''; if (U.page === 'report') drawPage() }
}
const won = () => h('span', { class: 'unit' }, ` (${t('won')})`)
/** A table that scrolls in itself, so that its first column, head and total stay in view. */
const sheet = (kind, head, body, foot, cls = '') => h('section', { class: 'card' }, h('div', { class: 'scroll', tabindex: '0', role: 'region', 'aria-label': t(`report.${kind}`) }, h('table', { class: `table sheet ${kind}${cls}` }, h('thead', {}, head), h('tbody', {}, body), foot && h('tfoot', {}, foot))))
const blankRow = (n) => h('tr', {}, h('td', { class: 'nothing', colspan: n }, t('report.empty')))
const drillBy = (args) => ({ ...args, ...(Report.only && { states: ['submitted'] }) })
const reportLine = (r) => (r.line_id === null || !r.item ? t('report.no_line') : r.item)
/** `60% · 20% · 20%`: how a line's budget is shared between the funds. */
const shares = (r) => (r.budget ? r.funds.filter((f) => f.budget).map((f) => `${t(`fund_short.${f.fund}`)} ${+(f.budget / r.budget * 100).toFixed(1)}%`).join(' · ') : '–')

const REPORT = {
  summary(r) {
    const spans = spansOf(r.rows, (x) => x.category)
    return sheet('summary',
      h('tr', {}, h('th', { class: 'pin' }, t('col.category')), h('th', {}, t('col.item')), h('th', {}, t('col.fund')), h('th', { class: 'r' }, t('col.budget'), won()), h('th', { class: 'r' }, t('col.exec')), h('th', { class: 'r' }, t('col.left')), h('th', { class: 'r' }, t('col.rate'))),
      r.rows.length ? r.rows.map((x, i) => h('tr', {}, spans[i] > 0 && h('td', { class: 'head-cell pin', rowspan: spans[i] }, x.category || '–', x.code && h('span', { class: 'hint num' }, ` ${x.code.split('-')[0]}`)),
        h('td', { class: 'name' }, reportLine(x)), h('td', { class: 'hint num share' + (x.funds.length > 3 ? ' many' : ''), title: x.funds.map((f) => `${t(`fund.${f.fund}`)} ${comma(f.budget)}`).join('\n') }, shares(x)), h('td', { class: 'r num' }, comma(x.budget)),
        h('td', { class: 'r num' }, x.exec ? link(comma(x.exec), () => openDrill(`${reportLine(x)} · ${t('col.exec')}`, drillBy({ line_ids: [x.line_id] }))) : '0'), h('td', { class: 'r num' + (x.left < 0 ? ' over' : '') }, comma(x.left)), h('td', {}, meter(x.rate)))) : blankRow(7),
      h('tr', {}, h('td', { class: 'pin' }, t('col.total')), h('td'), h('td'), h('td', { class: 'r num' }, comma(r.total.budget)), h('td', { class: 'r num' }, r.total.exec ? link(comma(r.total.exec), () => openDrill(`${t('col.total')} · ${t('col.exec')}`, drillBy({}))) : '0'), h('td', { class: 'r num' + (r.total.left < 0 ? ' over' : '') }, comma(r.total.left)), h('td', {}, meter(r.total.rate))))
  },
  daily(r) {
    // The subtotal is one more row of its line, and the category cell covers the subtotals of its lines.
    const tall = r.groups.map((g, i) => (i && r.groups[i - 1].category === g.category ? 0 : r.groups.slice(i).reduce(([n, on], x) => (on && x.category === g.category ? [n + x.rows.length + 1, true] : [n, false]), [0, true])[0]))
    const body = r.groups.flatMap((g, i) => [...g.rows.map((x, j) => h('tr', { class: 'go', onclick: (e) => { if (!e.target.closest('button')) openExpense(x.expense_id, {}) } },
      j === 0 && tall[i] > 0 && h('td', { class: 'head-cell pin', rowspan: tall[i] }, h('span', { class: 'stay' }, g.category || '–')), j === 0 && h('td', { class: 'head-cell', rowspan: g.rows.length }, h('span', { class: 'stay' }, reportLine(g))),
      h('td', { class: 'num' }, x.date || '–'), h('td', { class: 'name' }, link(x.vendor || t('spend.untitled'), () => openExpense(x.expense_id, {}), { class: 'link quiet', 'data-id': x.expense_id })), h('td', { class: 'r num' }, comma(x.exec), x.refund > 0 && h('span', { class: 'hint parts' }, t('report.refund', { n: x.refund }))), h('td', { class: 'name long' }, x.purpose))),
    h('tr', { class: 'subtotal' }, !g.rows.length && tall[i] > 0 && h('td', { class: 'head-cell pin', rowspan: tall[i] }, g.category || '–'), h('td', { colspan: 3 }, `${reportLine(g)} ${t('col.subtotal')}`), h('td', { class: 'r num' }, comma(g.subtotal)), h('td'))])
    return sheet('daily', h('tr', {}, h('th', { class: 'pin' }, t('col.category')), h('th', {}, t('col.item')), h('th', {}, t('col.date')), h('th', {}, t('col.vendor')), h('th', { class: 'r' }, t('col.exec'), won()), h('th', {}, t('col.purpose'))),
      body.length ? body : blankRow(6), h('tr', {}, h('td', { class: 'pin' }, t('col.total')), h('td', { colspan: 3 }), h('td', { class: 'r num' }, comma(r.total)), h('td')))
  },
  index(r) {
    return [sheet('index', h('tr', {}, h('th', { class: 'pin' }, t('col.no')), h('th', {}, t('col.date')), h('th', {}, t('col.line')), h('th', {}, t('col.vendor')), h('th', {}, t('col.purpose')), h('th', { class: 'r' }, t('col.exec'), won()), h('th', {}, t('col.kind')), h('th', {}, t('col.number')), h('th', {}, t('col.files')), h('th', {}, t('col.missing'))),
      r.rows.length ? r.rows.map((x) => h('tr', { class: 'go', onclick: (e) => { if (!e.target.closest('button')) openExpense(x.expense_id, {}) } }, h('td', { class: 'pin num' }, link(x.no, () => openExpense(x.expense_id, {}), { class: 'link quiet', 'data-id': x.expense_id, 'aria-label': `${x.no} ${x.vendor} ${x.purpose}` })), h('td', { class: 'num' }, x.date || '–'),
        h('td', { class: 'name' }, x.item ? [x.item, h('span', { class: 'hint parts' }, x.category)] : t('report.no_line')), h('td', { class: 'name' }, x.vendor), h('td', { class: 'name long' }, x.purpose), h('td', { class: 'r num' }, comma(x.exec)),
        h('td', {}, x.kind ? t(`evidence.${x.kind}`) : pill(t('evidence.none'), 'bad')), h('td', { class: 'num' }, x.number || '–'), h('td', { class: 'name long', title: x.files.map((f) => f.name).join('\n') }, x.files.length ? x.files.map((f) => t(`label.${f.label || 'etc'}`)).join(', ') : '–'),
        h('td', { class: 'name' }, x.missing.length ? h('span', { class: 'pills' }, x.missing.map((k) => pill(t(`label.${k}`), 'need'))) : h('span', { class: 'hint' }, t('report.missing_none'))))) : blankRow(10)),
    h('p', { class: 'hint' }, t('report.numbering'))]
  },
  funds(r) {
    const sum = (k) => (r.rows.every((x) => x[k] == null) ? null : r.rows.reduce((a, x) => a + (x[k] ?? 0), 0))
    const num = (n, cls = '') => h('td', { class: `r num${n < 0 ? ' over' : ''}${cls}` }, n == null ? '–' : comma(n))
    const delta = (n) => h('td', { class: 'r num split' + (n == null ? '' : signTone(n)) }, n == null ? '–' : signedWon(n))
    return [sheet('funds', [h('tr', {}, h('th', { class: 'pin', rowspan: 2 }, t('col.fund')), h('th', { class: 'r', rowspan: 2 }, t('col.plan'), won()), h('th', { class: 'r', rowspan: 2 }, t('col.plan_rate')), h('th', { class: 'r', rowspan: 2 }, t('col.exec')), h('th', { class: 'r', rowspan: 2 }, t('col.left')), h('th', { class: 'split mid', colspan: 3 }, t('report.correct'), ' ', pill(t('report.estimate')))),
      h('tr', { class: 'under-head' }, h('th', { class: 'r split' }, t('col.delta')), h('th', { class: 'r' }, t('col.fixed')), h('th', { class: 'r' }, t('col.fixed_left')))],
    r.rows.length ? r.rows.map((x) => h('tr', {}, h('td', { class: 'pin name' }, t(`fund.${x.fund}`)), num(x.plan), h('td', { class: 'r num' }, x.plan_rate == null ? '–' : `${x.plan_rate.toFixed(1)}%`), h('td', { class: 'r num' }, x.exec ? link(comma(x.exec), () => openDrill(`${t(`fund.${x.fund}`)} · ${t('col.exec')}`, drillBy({ fund: x.fund }))) : '0'), num(x.left), delta(x.delta), num(x.fixed), num(x.fixed_left))) : blankRow(8),
    h('tr', {}, h('td', { class: 'pin' }, t('col.total')), num(r.total.plan), h('td', { class: 'r num' }, r.total.plan ? '100.0%' : '–'), num(r.total.exec), num(r.total.left), delta(sum('delta')), num(sum('fixed')), num(sum('fixed_left')))),
    h('p', { class: 'hint' }, t('report.correct_help'), ' ', t('report.estimate_help'))]
  },
  back(r) {
    const saved = (k) => Report.settle[k] ?? r.settle[k] ?? 0
    const at = here()
    // Only what was typed is sent, as it was when the field was left.
    const keep = (sent = { ...Report.settle }) => Object.keys(sent).length > 0 && saveSoon(async () => {
      if (Object.keys(sent).every((k) => !(k in Report.settle)) && Report.project === at.project) return
      await run(async () => {
        await call('settle.save', { ...sent, ...at })
        if (Report.project === at.project) for (const k of Object.keys(sent)) if (Report.settle[k] === sent[k]) delete Report.settle[k]
      })
    })
    const input = (k) => field(t(`settle.${k}`), moneyIn(saved(k) || null, (n) => { Report.settle[k] = n ?? 0 }, { placeholder: '0', ...leaving(() => keep()), id: `settle-${k}` }), { f: `settle.${k}` })
    const s = r.settle
    const step = (label, n, cls = '', sign = true) => h('div', { class: `step ${cls}` }, h('dt', {}, label), h('dd', { class: 'num' + (n < 0 && cls ? ' over' : '') }, sign ? signedWon(n) : comma(n)))
    const parts = [['grant', r.parts?.grant], ['local', r.parts?.local], ['own', r.parts?.own]]
    const used = { grant: ['national'], local: ['metro', 'local', 'edu'], own: ['school', 'own'] }
    return [r.audit && note('warn', t('settle.audit')), h('div', { class: 'back' },
      h('section', { class: 'card back-in' }, h('header', {}, h('h2', {}, t('report.settle_in')), h('span', { class: 'hint' }, t('won'))), h('div', { class: 'back-fields' }, ['interest', 'income', 'carry_in', 'carry_in_used', 'carry_out'].map(input))),
      h('section', { class: 'card back-out' }, h('header', {}, h('h2', {}, t('report.settle_out')), h('span', { class: 'hint' }, t('won')), gap(), pill(t('settle.estimate'))),
        h('dl', { class: 'steps' }, step(t('settle.planned'), r.planned, '', false), step(t('settle.exec'), -r.exec), (s.carry_in > 0 || s.carry_in_used > 0) && [step(t('settle.carry_in'), s.carry_in), step(t('settle.carry_in_used'), -s.carry_in_used)], step(t('settle.left'), r.left, 'mid', false),
          step(t('settle.interest'), s.interest), step(t('settle.income'), s.income), step(t('settle.carry_out'), -s.carry_out), step(t('settle.target'), r.target, 'end', false)),
        r.negative && note('warn', t('settle.negative')),
        h('div', { class: 'parts-row' }, parts.filter(([k]) => used[k].some((f) => fundsOf().includes(f))).map(([k, n]) => field(t('report.of', { name: t(`report.part_${k}`) }), calc(n == null ? '–' : comma(n))))),
        h('div', { class: 'disallowed' }, h('span', {}, t('settle.disallowed')), gap(), h('b', { class: 'num' }, comma(r.disallowed)))))]
  },
}

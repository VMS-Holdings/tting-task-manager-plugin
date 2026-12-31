// The list of inspections, starting one, and one that is over: its answers, problems, pictures and history.

/** Rows shown so far of a list, and a button for the next ones. */
const PAGE = 50
const moreRows = (data, state, then = reread) => data.rows.length < data.total && h('div', { class: 'bar', style: 'justify-content:center;margin-top:12px' }, sub(`${comma(data.rows.length)}/${comma(data.total)}`), btn(t('common.load_more'), () => { state.limit = (state.limit ?? PAGE) + PAGE; then() }, 'small'))
/** Which rows are ticked. Kept while the person filters; `clean` forgets the ones that are gone. */
const PICKED = { inspection: new Set(), checklist: new Set(), action: new Set() }
const tick = (kind, row) => h('input', { type: 'checkbox', checked: PICKED[kind].has(row.id), 'aria-label': t('common.select', { title: row.title }), onchange: (e) => { e.target.checked ? PICKED[kind].add(row.id) : PICKED[kind].delete(row.id); drawAround(drawPage) } })
const tickAll = (kind, rows) => h('input', { type: 'checkbox', 'aria-label': t('common.select_all'), checked: rows.length > 0 && rows.every((r) => PICKED[kind].has(r.id)), onchange: (e) => { rows.forEach((r) => e.target.checked ? PICKED[kind].add(r.id) : PICKED[kind].delete(r.id)); drawAround(drawPage) } })
/** What can be done to the ticked rows together. `nodes(ids)` are the buttons. */
function manyBar(kind, nodes) {
  const ids = [...PICKED[kind]]
  return ids.length > 0 && h('div', { class: 'many', role: 'region', 'aria-label': t('common.selected', { n: ids.length }) }, h('span', { class: 'strong' }, t('common.selected', { n: ids.length })), gap(), nodes(ids), icoBtn('x', t('common.close'), () => { PICKED[kind].clear(); drawAround(drawPage) }))
}
/** Sends one change for these rows and lets go of them. */
async function forMany(kind, method, ids, more = {}, how = {}) { const r = await change(method, { ids, ...more }, how); if (r) { ids.forEach((id) => PICKED[kind].delete(id)); drawAround(drawPage) } return r }
const ago = (days) => { const d = asDate(S.today); d.setDate(d.getDate() - days); return dayOf(d.getTime()) }
const samplePill = (r) => r.sample && pill(t('common.sample'))
const people = (list) => (list ?? []).map((p) => [p.id, p.name])
/** Set filters, and whether any is on. */
const isFiltered = (f, but = []) => Object.entries(f).some(([k, v]) => !but.includes(k) && v != null && v !== '' && v !== false)

const INSPECTIONS_FIRST = { q: '', sort: 'updated', status: '', checklist: '', place: '', inspector: '', approver: '', days: '', archived: false }
const inspectionAsk = (k) => ({ kind: 'inspection', q: k.q, sort: k.sort, f: { status: k.status, checklist: Number(k.checklist) || null, place: k.place, inspector: Number(k.inspector) || null, approver: Number(k.approver) || null, from: k.days ? ago(Number(k.days)) : null, archived: k.archived } })
SCREENS.inspections = {
  nav: 'inspections',
  async load() {
    const k = kept('inspections', INSPECTIONS_FIRST)
    const list = await call('list', { ...inspectionAsk(k), offset: 0, limit: U.limits?.inspections?.limit ?? PAGE })
    return { ...list, ready: list.counts.all ? [] : (await call('ready')).rows }
  },
  draw(d) {
    const k = kept('inspections', INSPECTIONS_FIRST); const o = d.options
    const set = (key) => (v) => { k[key] = v; keep('inspections'); reread() }
    const top = h('div', { class: 'top' }, h('h1', {}, t('nav.inspections')), gap(), btn(t('inspect.start'), () => startInspection(), 'go', { icon: 'plus', id: 'inspection-start' }))
    if (!d.counts.all && !k.archived && !isFiltered(k, ['sort', 'archived'])) return h('div', { class: 'wrap' }, top, h('div', { class: 'empty' }, svg('clipboard-check', 30), h('h2', {}, t('inspect.none')), h('p', {}, t('inspect.none_body'))),
      h('div', { class: 'picks' }, d.ready.filter((r) => ['five', 'round', 'process'].includes(r.key)).map((r) => readyPick(r, () => beginInspection({ key: r.key })))), h('div', { class: 'bar', style: 'justify-content:center;margin-top:14px' }, link(t('inspect.archived_show'), () => set('archived')(true))))
    return h('div', { class: 'wrap' }, top,
      h('div', { class: 'filters' }, searchBox(k.q, set('q'), t('inspect.search'), 'inspection-search'),
        filter(t('field.status'), k.status, ['open', 'approval', 'done'].map((s) => [s, `${t(`status.${s}`)} ${comma(d.counts[s] ?? 0)}`]), set('status')),
        filter(t('kind.checklist'), k.checklist, (o.checklists ?? []).map((c) => [c.id, c.title]), set('checklist')),
        filter(t('field.place'), k.place, (o.places ?? []).map((p) => [p, p]), set('place')),
        filter(t('field.inspector'), k.inspector, people(o.inspectors), set('inspector')),
        o.approvers?.length > 0 && filter(t('inspect.approver'), k.approver, people(o.approvers), set('approver')),
        filter(t('inspect.period'), k.days, [7, 30, 90].map((n) => [n, t('today.days', { n })]), set('days')),
        isFiltered(k, ['sort', 'archived']) && btn(t('common.clear_filters'), () => { Object.assign(k, INSPECTIONS_FIRST, { sort: k.sort, archived: k.archived }); keep('inspections'); reread() }, 'quiet small'), 
        select(k.sort, ['updated', 'title', 'score', 'started', 'finished'].map((s) => [s, t(`inspect.sort_${s}`)]), set('sort'), { class: 'filter tail', 'aria-label': t('common.sort') }),
        moreBtn(() => [[t(k.archived ? 'inspect.archived_hide' : 'inspect.archived_show'), () => set('archived')(!k.archived), { icon: 'archive' }], [t('common.csv'), () => { const { f, q, sort } = inspectionAsk(k); saveFile({ what: 'list', kind: 'inspection', f, q, sort, as: 'csv' }) }, { icon: 'download' }]])),
      k.archived && strip('', 'archive', t('inspect.archived_on'), btn(t('inspect.archived_hide'), () => set('archived')(false), 'small')),
      d.rows.length ? h('div', { class: 'tablebox' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, tickAll('inspection', d.rows)), ['inspect.col_title', 'answer.score', 'field.place', 'field.inspector', 'field.status', 'inspect.col_date'].map((x) => h('th', {}, t(x))), h('th', {}, h('span', { class: 'sr' }, t('common.more'))))),
        h('tbody', {}, d.rows.map((r) => h('tr', { 'data-id': `inspection-${r.id}`, 'aria-selected': PICKED.inspection.has(r.id) },
          h('td', {}, tick('inspection', r)),
          h('td', { class: 'main' }, link(r.title, () => open('inspection', r.id)), h('span', { class: 'sub', style: 'display:flex;gap:6px;align-items:center' }, h('span', { class: 'num' }, r.no), samplePill(r))),
          h('td', {}, h('span', { class: 'num strong' }, percent(r.score?.pct)), r.flags > 0 ? h('span', { class: 'sub bad', style: 'display:block' }, t('answer.flags', { n: r.flags })) : null),
          h('td', {}, r.place || '–'), h('td', { class: 'nowrap' }, r.inspector ? personName(r.inspector) : '–'),
          h('td', {}, statusPill('inspection', r.status), r.status === 'open' && h('span', { class: 'sub num', style: 'display:block;margin-top:2px' }, `${r.done}/${r.total}`)),
          h('td', { class: 'num nowrap' }, day(r.finished ?? r.at)), h('td', { class: 'r' }, moreBtn(() => inspectionMenu(r))))))))
        : h('div', { class: 'empty' }, h('p', {}, t('common.no_match'))),
      moreRows(d, limitsOf('inspections')),
      manyBar('inspection', (ids) => [
        btn(t(k.archived ? 'common.restore' : 'common.archive'), () => archiveInspections(ids, !k.archived), 'small', { icon: k.archived ? 'archive-restore' : 'archive' }),
        btn(t('common.csv'), () => saveFile({ what: 'list', kind: 'inspection', f: { ids, archived: k.archived }, as: 'csv' }), 'small', { icon: 'download' }),
        btn(t('common.delete'), () => deleteInspections(ids), 'small danger', { icon: 'trash-2' })]))
  },
  left() { PICKED.inspection.clear(); limitsOf('inspections').limit = PAGE },
}
/** How many rows of a list are shown. */
function limitsOf(name) { U.limits ??= {}; return U.limits[name] ??= { limit: PAGE } }

const archiveInspections = (ids, on) => forMany('inspection', 'inspection.archive', ids, { on }, { said: t(on ? 'common.archived' : 'common.restored'), undo: () => change('inspection.archive', { ids, on: !on }) })
async function deleteInspections(ids) {
  if (!await confirmAsk(t('inspect.delete_ask', { n: ids.length }), t('inspect.delete_body'), t('common.delete'), true)) return false
  return !!await forMany('inspection', 'inspection.delete', ids, {}, { said: t('common.deleted'), reload: U.at.name === 'inspections' })
}
function inspectionMenu(r) {
  const here = U.at.name === 'inspection'
  const away = async (done) => { if (await done && here) go('inspections', {}, { asked: true }) }
  return [
    [t('inspect.report_open'), () => go('inspection', { id: r.id, view: 'report' }), { icon: 'file-text' }],
    r.status !== 'open' && [t('common.edit'), () => reopen(r), { icon: 'pencil' }],
    [t('common.copy'), async () => { const got = await change('inspection.copy', { id: r.id }, { said: t('inspect.copied'), reload: false }); if (got) go('inspection', { id: got.record.id }) }, { icon: 'copy' }],
    [t(r.archived ? 'common.restore' : 'common.archive'), () => archiveInspections([r.id], !r.archived), { icon: r.archived ? 'archive-restore' : 'archive' }],
    [t('common.delete'), () => away(deleteInspections([r.id])), { icon: 'trash-2', danger: true }],
  ]
}
async function reopen(r) {
  if ((r.approval || (r.status === 'done' && r.approver)) && !await confirmAsk(t('inspect.reopen_ask'), t('inspect.reopen_body'), t('common.edit'))) return
  const got = await change('inspection.reopen', { id: r.id, rev: r.rev }, { reload: false })
  if (got) go('inspection', { id: r.id })
}

// ---------- starting ----------
const readyPick = (r, onclick, extra = {}) => h('button', { type: 'button', class: 'pick', 'data-id': `ready-${r.key}`, onclick, ...extra }, h('span', { class: 'strong' }, r.name), h('span', { class: 'sub two' }, r.about), h('span', { class: 'sub num' }, t('checklist.items', { n: r.items })))
async function beginInspection(args) {
  const r = await change('inspection.start', args, { reload: false })
  if (r) go('inspection', { id: r.record.id })
}
/** Chooses what to inspect with: the person's own checklists or the ready ones. */
async function startInspection() {
  let tab = S.checklists.length ? 'mine' : 'ready'; let q = ''; let ready = null
  const list = h('div', { class: 'picks' })
  const m = modal({ title: t('inspect.start'), size: 'wide', body: h('div', { class: 'stack' }) })
  const fill = () => {
    const mine = S.checklists.filter((c) => like(c.name, q)).map((c) => h('button', { type: 'button', class: 'pick', 'data-id': `checklist-${c.id}`, onclick: () => beginInspection({ checklist: c.id }) }, h('span', { class: 'strong' }, c.name), h('span', { class: 'sub num' }, t('checklist.items', { n: c.items }), c.approval && ` · ${t('checklist.approval_short')}`)))
    const rows = tab === 'mine' ? mine : ready === null ? [h('div', { class: 'waiting' }, spin(), t('inspect.reading'))] : ready.error ? [strip('risk', 'circle-alert', ready.error, btn(t('common.retry'), get, 'small'))] : ready.filter((r) => like(`${r.name} ${r.about}`, q)).map((r) => readyPick(r, () => beginInspection({ key: r.key })))
    list.replaceChildren(...rows.length ? rows : [h('p', { class: 'sub' }, t(tab === 'mine' && !S.checklists.length ? 'checklist.none' : 'common.no_match'))])
  }
  const get = async () => { ready = null; fill(); try { ready = (await call('ready')).rows } catch (e) { ready = { error: errorText(e) } } fill() }
  const draw = () => { m.draw(h('div', { class: 'stack' }, h('div', { class: 'bar' }, seg(tab, [['mine', t('inspect.mine')], ['ready', t('inspect.ready')]], (v) => { tab = v; draw() }, t('kind.checklist')), gap(), searchBox(q, (v) => { q = v; fill() }, t('checklist.search'))), list)); fill() }
  m.foot(btn(t('checklist.new'), () => newChecklist(), 'quiet', { icon: 'plus' }))
  draw(); get()
}

// ---------- one inspection ----------
SCREENS.inspection = {
  nav: 'inspections',
  load: ({ id }) => call('get', { kind: 'inspection', id }),
  draw(rec, args) {
    if (args.view === 'report') { ANS = null; return reportView(rec) }
    if (rec.status === 'open') { const item = args.item; delete args.item; return answerView(rec, { item }) }
    ANS = null
    return inspectionDetail(rec, args)
  },
  dirty: () => reportDirty() || answersDirty(),
  live: (rec) => !!ANS && rec.status === 'open',
  left() { SUMMARY.id = null; return ANS ? leaveAnswers() : null },
}
const fact = (name, ...value) => h('div', {}, h('dt', { class: 'sub' }, name), h('dd', {}, value))
function inspectionDetail(rec, args) {
  const tab = args.tab ?? 'answers'
  const flags = openFlags(rec); const pictures = questions(rec.form).filter((q) => rec.answers[q.item.id]?.photos?.length)
  const n = pictures.reduce((x, q) => x + rec.answers[q.item.id].photos.length, 0)
  if (args.item) { const item = args.item; delete args.item; setTimeout(() => byId(`a-${item}`)?.scrollIntoView({ block: 'center' })) }
  return h('div', { class: 'wrap' },
    h('div', { class: 'top' }, icoBtn('chevron-left', t('common.back'), () => go('inspections'), { class: 'icon back' }), h('h1', { class: 'two' }, rec.title), statusPill('inspection', rec.status), samplePill(rec), gap(),
      btn(t('common.edit'), () => reopen(rec), '', { icon: 'pencil' }), btn(t('inspect.report_open'), () => { args.view = 'report'; go('inspection', { ...args }) }, 'go', { icon: 'file-text', id: 'report-open' }), moreBtn(() => inspectionMenu(rec).filter((x) => x && x[2].icon !== 'file-text' && x[2].icon !== 'pencil'))),
    rec.status === 'approval' && approvalCard(rec),
    rec.approval && h('div', { class: 'strip good' }, svg('shield-check', 18), h('span', { class: 'gap' }, t('inspect.approved_by', { name: personName(rec.approval.by), date: day(rec.approval.date) })), rec.approval.sign && signed(rec.approval.sign, rec.approval.name)),
    flags.length > 0 && strip('', 'flag', t('inspect.undecided', { n: flags.length }), btn(t('inspect.decide'), () => decideFlags(rec, flags), 'small')),
    h('dl', { class: 'card facts' }, fact(t('answer.score'), h('span', { class: 'strong num' }, score(rec.score))), fact(t('inspect.filled'), h('span', { class: 'num' }, `${rec.done}/${rec.total}`)), fact(t('kind.checklist'), rec.checklist.title), fact(t('field.place'), rec.place || '–'), fact(t('field.inspector'), personName(rec.inspector)), fact(t('field.doc_no'), rec.doc_no || '–'), fact(t('field.at'), when(rec.at) || '–'), fact(t('inspect.started'), when(rec.started)), fact(t('inspect.updated'), when(rec.updated)), rec.finished && fact(t('inspect.finished'), when(rec.finished)), rec.control && fact(t('kind.control'), link(rec.control.title, () => open('control', rec.control.id))), rec.note && h('div', { class: 'all' }, h('dt', { class: 'sub' }, t('field.note')), h('dd', { class: 'prose' }, rec.note))),
    tabs(tab, [['answers', t('inspect.tab_answers')], ['flags', `${t('inspect.tab_flags')} ${rec.flagged.length}`], ['photos', `${t('common.photo')} ${n}`], ['history', t('common.history')]], (v) => { args.tab = v; drawPage() }),
    tab === 'answers' && answerList(rec),
    tab === 'flags' && (rec.flagged.length ? answerList(rec, (q) => rec.flagged.includes(q.item.id)) : h('div', { class: 'empty' }, svg('circle-check', 28), h('p', {}, t('answer.no_flags')))),
    tab === 'photos' && (n ? pictures.map((q) => h('section', { class: 'card', style: 'margin-bottom:8px' }, h('h3', {}, q.item.ask), h('div', { class: 'photos' }, rec.answers[q.item.id].photos.map((id) => photo(id))))) : h('div', { class: 'empty' }, svg('image', 28), h('p', {}, t('photo.none')))),
    tab === 'history' && historyList('inspection', rec.id))
}
/** The pill or the words of one answer. */
function answerWords(rec, item) {
  const a = rec.answers[item.id]; const words = shownAnswer(rec, item)
  if (item.type === 'signature' && a?.value?.file) return h('span', { class: 'bar' }, signed(a.value.file, a.value.name), h('span', {}, a.value.name, h('span', { class: 'sub', style: 'display:block' }, when(a.value.at))))
  if (item.type === 'measure' && words) return h('span', { class: 'bar' }, h('span', { class: 'num' }, words), verdictPill(verdictOf(rec, item)))
  if (!words) return sub(t('answer.unset'))
  const picked = ['choice', 'multi'].includes(item.type) ? item.options.filter((o) => item.type === 'multi' ? a.value.includes(o.id) : a.value === o.id) : null
  return picked ? h('span', { class: 'bar', style: 'gap:4px' }, picked.map((o) => pill(o.text, { red: 'risk', blue: 'run', green: 'good', yellow: 'warn' }[OPTION_TONE(o)] ?? ''))) : h('span', { class: 'prose' }, words)
}
/** Answers by part, one line each. `only(q)` leaves some out. */
function answerList(rec, only = () => true) {
  const all = questions(rec.form).filter((q) => isShown(rec, q) && only(q))
  const line = ({ item, depth }) => {
    const a = rec.answers[item.id]
    return h('div', { class: 'line answered', id: `a-${item.id}`, style: depth ? `padding-left:${depth * 18}px` : null }, h('div', { class: 'what' }, h('div', { class: rec.flagged.includes(item.id) ? 'strong bad' : 'strong' }, item.ask), a?.note && h('div', { class: 'noted' }, a.note), a?.photos?.length > 0 && h('div', { class: 'photos' }, a.photos.map((id) => photo(id))),
      (a?.actions ?? []).map((id) => { const x = rec.actions.find((y) => y.id === id); return x && h('div', { class: 'linked' }, svg('list-checks'), h('span', { class: 'gap' }, link(`${x.no} ${x.title}`, () => openAction(id))), statusPill('action', x.status)) })), h('div', { class: 'said' }, answerWords(rec, item)))
  }
  const cover = all.filter((q) => !q.page)
  return [cover.length > 0 && h('section', { class: 'card', style: 'margin-bottom:10px' }, h('header', {}, h('h2', {}, t('answer.cover'))), cover.map(line)),
    sectionsOf(rec.form).map(({ page, section }) => { const mine = all.filter((q) => q.section === section); const sum = rec.sections[section.id]; return mine.length > 0 && h('section', { class: 'card', style: 'margin-bottom:10px' }, h('header', {}, h('h2', {}, section.title || page.title || t('answer.part')), gap(), sum?.max > 0 && h('span', { class: 'sub num' }, score(sum))), mine.map(line)) })]
}
const APPROVING = { id: null, by: null, date: null }
function approvalCard(rec) {
  if (APPROVING.id !== rec.id) Object.assign(APPROVING, { id: rec.id, by: S.me, date: null })
  const date = () => APPROVING.date ?? S.today
  const bad = h('p', { class: 'badline', hidden: true }, t('inspect.approver_need'))
  const approve = async () => {
    bad.hidden = !!APPROVING.by && !!date()
    if (!bad.hidden) return
    const got = await askSign(t('inspect.approve'), APPROVING.by.name)
    if (got) await change('inspection.approve', { id: rec.id, rev: rec.rev, by: APPROVING.by, date: date(), sign: got.sign, name: got.name }, { said: t('inspect.approved') })
  }
  return h('section', { class: 'card approving' }, h('header', {}, h('h2', {}, t('inspect.approval_title'))), h('div', { class: 'fields' }, field(t('inspect.approver'), personBox(APPROVING.by, (w) => { APPROVING.by = w }, { label: t('inspect.approver') }), { must: true }), field(t('inspect.approve_date'), h('input', { type: 'date', value: date(), max: S.today, onchange: (e) => { APPROVING.date = e.target.value } }), { must: true })), bad,
    h('div', { class: 'bar', style: 'margin-top:12px' }, gap(), btn(t('inspect.send_back'), () => askWhy(t('inspect.send_back'), t('inspect.send_back_why'), t('inspect.send_back'), (why) => change('inspection.sendback', { id: rec.id, rev: rec.rev, why }, { said: t('did.sent_back') })), ''), btn(t('inspect.approve_sign'), approve, 'go', { icon: 'pen-line' })))
}

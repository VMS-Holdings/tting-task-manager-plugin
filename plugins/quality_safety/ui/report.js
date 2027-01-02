// The report of an inspection as one sheet of paper, with a summary the AI can write first.
const SUMMARY = { id: null, draft: null, ai: false, touched: false, job: null, note: null }
const SUMMARY_KEYS = ['bad', 'todo', 'next']
const reportDirty = () => SUMMARY.id !== null && SUMMARY.touched
function reportView(rec) {
  if (SUMMARY.id !== rec.id) Object.assign(SUMMARY, { id: rec.id, draft: null, ai: false, touched: false, job: null, note: null })
  const out = (as) => () => saveFile({ what: 'inspection', id: rec.id, as })
  return h('div', { class: 'wrap' },
    h('div', { class: 'top' }, icoBtn('chevron-left', t('common.back'), () => go('inspection', { id: rec.id }), { class: 'icon back' }), h('h1', { class: 'two' }, t('report.title')), gap(),
      btn(t('report.pdf'), out('pdf'), 'go', { icon: 'file-down', id: 'save-pdf', 'aria-label': t('common.pdf') }), btn(t('report.docx'), out('docx'), '', { icon: 'file-text', 'aria-label': t('common.docx') }), btn(t('report.csv'), out('csv'), '', { icon: 'table', 'aria-label': t('common.csv') })),
    h('div', { class: 'sheet' }, summaryCard(rec), paper(rec)))
}
function summaryCard(rec) {
  const redraw = () => drawAround(drawPage)
  const write = async () => {
    const job = SUMMARY.job = askAi('ai.summary', { id: rec.id }); SUMMARY.note = null; redraw()
    try {
      const got = await job.answer
      if (!got || SUMMARY.job !== job) return
      Object.assign(SUMMARY, { draft: { ...got.summary }, ai: got.by === 'model', touched: true, note: got.by === 'rules' ? t('report.rules') : null })
    } catch (e) { if (SUMMARY.job === job) SUMMARY.note = errorText(e) }
    SUMMARY.job = null
    if (SUMMARY.id === rec.id && U.at.args.view === 'report') redraw()
  }
  const byHand = () => { Object.assign(SUMMARY, { draft: { bad: '', todo: '', next: '', ...rec.summary }, ai: false, touched: false, note: null }); redraw() }
  const drop = () => { Object.assign(SUMMARY, { draft: null, ai: false, touched: false, note: null }); redraw() }
  const card = (...c) => h('section', { class: 'card', id: 'summary' }, h('header', {}, h('h2', {}, t('report.summary')), SUMMARY.ai && pill(t('common.ai'), 'ai', 'sparkles'), gap(), !SUMMARY.job && !SUMMARY.draft && [rec.summary && btn(t('common.remove'), () => change('inspection.summary', { id: rec.id, summary: null }, { undo: () => change('inspection.summary', { id: rec.id, summary: rec.summary }), said: t('report.summary_out') }), 'quiet small'), btn(t(rec.summary ? 'common.edit' : 'report.by_hand'), byHand, 'quiet small'), btn(t(rec.summary ? 'report.ai_again' : 'report.ai'), write, 'soft small', { icon: 'sparkles' })]), SUMMARY.note && h('p', { class: 'hint', style: 'margin-bottom:8px' }, SUMMARY.note), c)
  if (SUMMARY.job) return card(waitingLine(t('report.wait'), () => { SUMMARY.job.stop(); SUMMARY.job = null; redraw() }))
  if (!SUMMARY.draft) return card(!rec.summary && h('p', { class: 'sub' }, t('report.summary_none')))
  const save = async () => { const draft = SUMMARY.draft; if (await change('inspection.summary', { id: rec.id, summary: draft }, { reload: false, said: t('report.summary_in') })) { drop(); load() } }
  const ok = btn(t('report.summary_put'), save, 'go small', { disabled: !SUMMARY_KEYS.some((k) => SUMMARY.draft[k]?.trim()) })
  return card(h('div', { class: 'stack', style: 'gap:8px' }, SUMMARY_KEYS.map((k) => field(t(`report.${k}`), h('textarea', { rows: 2, maxlength: 5000, value: SUMMARY.draft[k] ?? '', oninput: (e) => { SUMMARY.draft[k] = e.target.value; SUMMARY.touched = true; ok.disabled = !SUMMARY_KEYS.some((x) => SUMMARY.draft[x]?.trim()) } }))), h('div', { class: 'bar' }, gap(), btn(t('common.cancel'), drop, 'quiet small'), ok)))
}
function paper(rec) {
  const all = questions(rec.form).filter((q) => isShown(rec, q))
  const bad = all.filter((q) => rec.flagged.includes(q.item.id))
  const pictures = all.filter((q) => rec.answers[q.item.id]?.photos?.length); const signs = all.filter((q) => q.item.type === 'signature' && rec.answers[q.item.id]?.value)
  const block = (title, ...c) => h('section', {}, h('h2', {}, title), c)
  const row = ({ item, depth }) => { const note = rec.answers[item.id]?.note; return h('tr', {}, h('td', { style: depth ? `padding-left:${depth * 16}px` : null }, item.ask, note && h('div', { class: 'sub prose' }, note)), h('td', {}, item.type === 'signature' ? shownAnswer(rec, item) || t('answer.unset') : answerWords(rec, item))) }
  const table = (list) => h('table', {}, h('tbody', {}, list.map(row)))
  return h('article', { class: 'paper', id: 'paper', 'aria-label': t('report.title') },
    h('header', {}, h('div', { class: 'bar' }, h('span', { class: 'sub num' }, rec.doc_no || rec.no), gap(), rec.status !== 'done' && h('span', { class: 'stamp' }, statusText('inspection', rec.status))), h('h1', {}, rec.title)),
    h('dl', { class: 'facts' }, fact(t('field.at'), when(rec.at) || '–'), fact(t('field.inspector'), personName(rec.inspector)), fact(t('field.place'), rec.place || '–'), fact(t('kind.checklist'), rec.checklist.title), fact(t('answer.score'), h('b', { class: 'num' }, score(rec.score))), fact(t('inspect.filled'), h('span', { class: 'num' }, `${rec.done}/${rec.total}`)), fact(t('inspect.tab_flags'), h('span', { class: 'num' }, t('answer.flags', { n: bad.length }))), rec.finished && fact(t('inspect.finished'), when(rec.finished))),
    rec.note && h('p', { class: 'prose' }, rec.note),
    rec.summary && block(t('report.summary'), h('dl', { class: 'summed' }, SUMMARY_KEYS.filter((k) => rec.summary[k]).map((k) => [h('dt', {}, t(`report.${k}`)), h('dd', { class: 'prose' }, rec.summary[k])]))),
    block(t('inspect.tab_flags'), bad.length ? table(bad) : h('p', { class: 'sub' }, t('answer.no_flags'))),
    block(t('report.all'), all.some((q) => !q.page) && [h('h3', {}, t('answer.cover')), table(all.filter((q) => !q.page))], sectionsOf(rec.form).map(({ page, section }) => { const mine = all.filter((q) => q.section === section); const sum = rec.sections[section.id]; return mine.length > 0 && [h('h3', { class: 'bar' }, section.title || page.title || t('answer.part'), gap(), sum?.max > 0 && h('span', { class: 'sub num' }, score(sum))), table(mine)] })),
    pictures.length > 0 && block(t('common.photo'), pictures.map((q) => h('figure', {}, h('figcaption', { class: 'sub' }, q.item.ask), h('div', { class: 'photos' }, rec.answers[q.item.id].photos.map((id) => photo(id)))))),
    rec.actions.length > 0 && block(t('nav.actions'), h('table', {}, h('tbody', {}, rec.actions.map((x) => h('tr', {}, h('td', {}, link(`${x.no} ${x.title}`, () => openAction(x.id)), h('div', { class: 'sub' }, [x.assignee && personName(x.assignee), x.due && day(x.due)].filter(Boolean).join(' · '))), h('td', {}, statusPill('action', x.status))))))),
    (signs.length > 0 || rec.approval) && block(t('report.signs'), h('div', { class: 'signs' }, signs.map((q) => h('div', {}, h('div', { class: 'sub' }, q.item.ask), answerWords(rec, q.item))), rec.approval && h('div', {}, h('div', { class: 'sub' }, t('inspect.approver')), rec.approval.sign && signed(rec.approval.sign, rec.approval.name), h('div', {}, personName(rec.approval.by), ' ', sub(day(rec.approval.date)))))),
    block(t('common.history'), historyList('inspection', rec.id)))
}

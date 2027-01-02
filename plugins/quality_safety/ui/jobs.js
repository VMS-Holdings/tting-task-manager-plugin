// Work of one day: the check before it, its analysis, permits, start and finish. And the meetings before it.
const JOB_STAGES = ['check', 'plan', 'permit', 'confirm', 'finish']
const jobTone = (state) => ({ next: 'now', wait: '' }[state] ?? state)
const jobKept = () => kept('jobs', { tab: 'jobs', status: '' })
const jobShow = (set) => { Object.assign(jobKept(), set); keep('jobs'); WS_PAGES.jobs = 1; load() }
const jobQuery = () => ({ f: jobKept().tab === 'jobs' ? { status: jobKept().status } : {}, q: WS_Q.jobs ?? '' })

// ---------- lists ----------
SCREENS.jobs = {
  nav: 'jobs',
  load: () => wsList(jobKept().tab === 'jobs' ? 'job' : 'meeting', jobQuery(), WS_PAGES.jobs),
  draw(list, args) {
    wsDo(args, { add: jobNew, meeting: () => go('meeting') })
    const k = jobKept()
    const jobs = k.tab === 'jobs'
    const days = new Map()
    for (const r of list.rows) { const d = jobs ? r.day ?? '' : r.at ? dayOf(r.at) : ''; days.set(d, [...(days.get(d) ?? []), r]) }
    const filtered = WS_Q.jobs || (jobs && k.status)
    return h('div', { class: 'wrap' }, h('div', { class: 'top' }, h('h1', {}, t('nav.jobs')), gap(), btn(t('meeting.add'), () => go('meeting'), jobs ? '' : 'go', { icon: 'users', id: 'meeting-add' }), btn(t('job.add'), jobNew, jobs ? 'go' : '', { icon: 'plus', id: 'job-add' })),
      tabs(k.tab, [['jobs', t('nav.jobs'), { id: 'tab-jobs' }], ['meetings', t('meeting.tab'), { id: 'tab-meetings' }]], (tab) => { WS_Q.jobs = ''; jobShow({ tab }) }),
      (list.rows.length > 0 || filtered) && h('div', { class: 'filters' }, wsSearch('jobs', t(jobs ? 'job.search' : 'meeting.search'), 'job-search'), jobs && filter(t('field.status'), k.status, ['ready', 'stopped', 'working', 'done', 'cancelled'].map((v) => [v, statusText('job', v)]), (status) => jobShow({ status })), filtered && link(t('common.clear_filters'), () => { WS_Q.jobs = ''; jobShow({ status: '' }) })),
      list.rows.length ? [...days].map(([d, rows]) => h('section', { style: 'margin-bottom:16px' }, h('h2', { class: 'daytitle' }, jobDay(d), h('span', { class: 'sub' }, ` ${jobRelative(d)}`)), h('div', { class: 'card rows' }, rows.map(jobs ? jobRow : meetingRow))))
        : filtered ? h('div', { class: 'tablebox empty' }, h('p', {}, t('common.no_match'))) : h('div', { class: 'empty' }, svg(jobs ? 'hard-hat' : 'users', 30), h('h2', {}, t(jobs ? 'job.none' : 'meeting.none')), h('p', {}, t(jobs ? 'job.none_body' : 'meeting.none_body')), h('div', { class: 'bar' }, jobs ? btn(t('job.add'), jobNew, 'go', { icon: 'plus' }) : btn(t('meeting.add'), () => go('meeting'), 'go', { icon: 'users' }))),
      wsMore('jobs', list))
  },
}
const jobDay = (d) => d ? new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', weekday: 'short', ...(sameYear(asDate(d)) ? {} : { year: 'numeric' }) }).format(asDate(d)) : t('common.date_none')
const jobRelative = (d) => d ? { 0: t('common.today'), 1: t('common.tomorrow'), '-1': t('common.yesterday') }[daysUntil(d)] ?? '' : ''
const jobHazards = (kinds) => kinds.map((k) => h('span', { class: 'pill' }, svg(WS_ICON[k], 12), t(`hazard.${k}`)))
const jobDots = (stages) => h('span', { class: 'dots', role: 'img', 'aria-label': stages.map((s) => `${t(`job.stage_${s.key}`)} ${t(`job.state_${s.state}`)}`).join(', ') }, stages.map((s) => h('i', { class: jobTone(s.state), title: `${t(`job.stage_${s.key}`)} · ${t(`job.state_${s.state}`)}` })))
const jobRow = (r) => h('div', { class: 'line', 'data-id': `job-${r.id}` }, h('span', { class: 'what' }, link(r.title, () => go('job', { id: r.id })), wsSub([r.place, r.lead?.name, r.no].filter(Boolean).join(' · '))), h('span', { class: 'bar hazards' }, jobHazards(r.hazards ?? [])), jobDots(r.stages), wsSample(r), h('span', { class: 'statuscell' }, statusPill('job', r.status)))
const meetingRow = (r) => h('div', { class: 'line', 'data-id': `meeting-${r.id}` }, h('span', { class: 'num sub' }, r.at ? clock(r.at) : ''), h('span', { class: 'what' }, link(r.topic || r.title || t('meeting.untitled'), () => go('meeting', { id: r.id })), wsSub([r.team, r.lead?.name].filter(Boolean).join(' · '))), h('span', { class: 'sub nowrap' }, t('meeting.signed', { n: r.signed ?? 0, of: Array.isArray(r.crew) ? r.crew.length : r.crew ?? 0 })), wsSample(r), h('span', { class: 'statuscell' }, statusPill('meeting', r.status)))

// ---------- a new job ----------
const jobFields = (set, words) => {
  const title = wsText(set, 'title')
  return { title, all: h('div', { class: 'fields' }, field(t('job.name'), title, { must: true, all: true }), field(t('job.day'), h('input', { type: 'date', value: set.day, onchange: (e) => { set.day = e.target.value } })), field(t('field.place'), textBox(set.place, S.places, (v) => { set.place = v }, { label: t('field.place') })), field(t('field.equipment'), textBox(set.equipment, S.equipment, (v) => { set.equipment = v }, { label: t('field.equipment') })),
    field(t('field.lead'), personBox(set.lead, (v) => { set.lead = v }, { label: t('field.lead') })), field(t('field.crew'), crewBox(set.crew, () => {}, { label: t('job.crew_add') }), { all: true }), h('div', { class: 'all field' }, h('span', {}, t('job.hazards')), wsHazards(set.hazards, null, words), h('p', { class: 'hint' }, t('job.hazards_hint'))), field(t('job.risks'), wsRiskPicks(set.risks), { all: true, hint: t('job.risks_hint') })) }
}
const jobSet = ({ risks, lessons, ...set }) => ({ ...set, title: set.title.trim(), day: set.day || S.today, risks: risks.map((r) => r.id) })
function jobNew() {
  const it = { text: '' }
  const set = { title: '', place: '', equipment: '', lead: S.me, crew: [], hazards: [], risks: [], day: S.today }
  let steps = []
  // What stands in the form without the person having touched it. Only that may be written over by an answer.
  let auto = structuredClone(set); let autoSteps = '[]'
  const own = (key) => JSON.stringify(set[key]) !== JSON.stringify(auto[key])
  const wait = h('div', { 'aria-live': 'polite' })
  const text = wsText(it, 'text', { area: true, id: 'words-text', rows: 4, placeholder: t('job.words_hint') })
  const m = modal({ title: t('job.add'), size: 'mid', body: '', dirty: () => !!(it.text.trim() || set.title.trim()) })
  const line = h('p', { class: 'badline gap', role: 'alert' })
  const read = () => {
    if (!it.text.trim()) { text.focus(); return wait.replaceChildren(h('p', { class: 'badline' }, t('error.nothing'))) }
    wsAsk(wait, async (args) => {
      const r = await call('ai.job', args)
      const risks = r.set?.risks ?? []
      return { ...r, known: risks.length ? (await wsFind('risk', { ids: risks })('')).filter((x) => risks.includes(x.id)) : [] }
    }, { text: it.text }, t('job.words_wait'), (r) => {
      const got = { ...Object.fromEntries(Object.entries(r.set ?? {}).filter(([, v]) => v != null && v !== '')), hazards: [...new Set(r.set?.hazards ?? [])], risks: r.known.map(({ id, title }) => ({ id, title })) }
      for (const [key, v] of Object.entries(got)) if (!own(key)) { set[key] = v; auto[key] = structuredClone(v) }
      if (JSON.stringify(planOut(steps)) === autoSteps) { steps = (r.steps ?? []).map((s) => ({ controls: [], permits: [], ...s })); autoSteps = JSON.stringify(planOut(steps)) }
      fill(r)
    })
  }
  const first = () => {
    m.draw(h('div', { class: 'stack' }, h('label', { for: 'words-text' }, t('job.words')), text, wsNote(t('common.sent_to_ai')), wait))
    m.foot(btn(t('job.by_hand'), () => { wsStop(wait); if (!set.title) auto.title = set.title = it.text.trim().slice(0, 200).split('\n')[0]; fill() }, 'quiet'), gap(), btn(t('job.words_go'), read, 'go', { icon: 'sparkles', id: 'modal-go' }))
    text.focus()
  }
  const fill = (r = null) => {
    const f = jobFields(set, r?.words)
    const plan = h('div', { class: 'stack' })
    const drawPlan = () => plan.replaceChildren(...(steps.length ? [h('div', { class: 'bar' }, h('h3', {}, t('plan.title')), r?.by === 'model' && pill(t('common.ai'), 'ai'), gap(), btn(t('plan.drop'), () => { steps = []; autoSteps = '[]'; drawPlan() }, 'quiet small')), planEditor(steps, drawPlan)] : []))
    drawPlan()
    m.draw(h('div', { class: 'stack' }, r?.by === 'rules' && strip('', 'circle-help', t('job.words_rules')), jobLessons(r?.lessons), f.all, plan))
    m.foot(btn(t('common.previous'), first, 'quiet'), line, btn(t('job.make'), async () => {
      line.textContent = ''
      if (!set.title.trim()) { line.textContent = wsNeed(f.title, t('error.required')); return }
      if (steps.some((s) => !s.title.trim())) { line.textContent = t('plan.need_title'); return }
      const done = await change('job.save', { set: jobSet(set) }, { reload: false })
      if (!done?.record) return
      if (steps.length) await change('job.plan', { id: done.record.id, rev: done.record.rev, steps: planOut(steps) }, { reload: false })
      m.close(true); go('job', { id: done.record.id })
    }, 'go', { id: 'modal-go' }))
  }
  first()
}
const jobLessons = (rows) => rows?.length > 0 && h('div', { class: 'memo' }, h('h3', {}, t('job.lessons')), rows.map((l) => h('div', { style: 'margin-top:6px' }, h('p', { class: 'prose' }, l.text), h('span', { class: 'sub' }, [day(l.at), l.by?.name ?? l.by, l.job?.title ?? l.job].filter(Boolean).join(' · ')))))
function jobEdit(r) {
  const set = { title: r.title, place: r.place ?? '', equipment: r.equipment ?? '', lead: r.lead, crew: r.crew.map(({ id, name }) => ({ id, name })), hazards: [...r.hazards], risks: r.risks.map(({ id, title }) => ({ id, title })), day: r.day }
  const f = jobFields(set)
  wsWindow({ title: t('job.edit'), size: 'mid', set, go: t('common.save'), body: f.all, send: () => !set.title.trim() ? wsNeed(f.title, t('error.required')) : jobSend('job.save', { id: r.id, rev: r.rev, set: jobSet(set) }, { quiet: true, said: t('common.saved'), base: r, mine: set, take: (latest) => jobEdit(latest) }) })
}

// ---------- the steps of the analysis ----------
const planOut = (steps) => steps.map((s) => ({ ...(s.id && { id: s.id }), title: s.title.trim(), hazard: s.hazard ?? '', controls: s.controls.map((c) => c.trim()).filter(Boolean), permits: s.permits, hold: !!s.hold }))
/** Fields for each step. `steps` is changed in place; `redraw` runs when one is added, moved or taken out. */
function planEditor(steps, redraw) {
  const move = (n, by) => { const [s] = steps.splice(n, 1); steps.splice(n + by, 0, s); redraw() }
  return h('div', { class: 'stack planedit' }, steps.map((s, n) => h('div', { class: 'planstep' }, h('div', { class: 'bar', style: 'flex-wrap:nowrap' }, h('span', { class: 'nth num' }, n + 1), wsText(s, 'title', { placeholder: t('plan.step'), 'aria-label': `${n + 1} ${t('plan.step')}` }), icoBtn('arrow-up', t('common.up'), () => move(n, -1), { disabled: !n }), icoBtn('arrow-down', t('common.down'), () => move(n, 1), { disabled: n === steps.length - 1 }), icoBtn('trash-2', t('common.remove'), () => { steps.splice(n, 1); redraw() })),
    h('div', { class: 'halves', style: 'margin-top:8px' }, field(t('plan.hazard'), wsText(s, 'hazard', { area: true, rows: 2 })), field(t('plan.controls'), h('textarea', { rows: 2, maxlength: 5000, value: s.controls.join('\n'), oninput: (e) => { s.controls = e.target.value.split('\n') } }), { hint: t('plan.controls_hint') })),
    h('div', { class: 'field', style: 'margin-top:8px' }, h('span', {}, t('plan.permits')), wsHazards(s.permits)), h('div', { style: 'margin-top:10px' }, checkbox(t('plan.hold'), s.hold, (v) => { s.hold = v })))),
  h('div', {}, btn(t('plan.add'), () => { steps.push(jobStepNew()); redraw() }, 'soft small', { icon: 'plus' })))
}

// ---------- one job ----------
/** What is being answered on this page: it stays while the page is drawn again. */
const JOB = { id: null, open: null, check: null, plan: null, planOf: null, planAi: false, confirm: null }
const jobForget = (id = null) => { wsStop(jobPlanWait); Object.assign(JOB, { id, open: null, check: null, plan: null, planOf: null, planAi: false, confirm: null }) }
const jobPlanEnd = () => { wsStop(jobPlanWait); Object.assign(JOB, { plan: null, planOf: null, planAi: false }) }
const jobPlanFrom = (r, steps) => Object.assign(JOB, { plan: steps, planOf: r, planAi: false })
const jobStepNew = () => ({ title: '', hazard: '', controls: [], permits: [], hold: false })
/**
 * A change of this job. What is still being answered on the page was begun with a revision and is sent with it: a change made here
 * moves it on, one from elsewhere does not.
 */
async function jobSend(method, args, how) {
  const done = await change(method, args, how)
  if (done?.record?.rev === args.rev + 1) for (const part of [JOB.check, JOB.confirm, JOB.planOf]) if (part?.rev === args.rev) part.rev = done.record.rev
  return done
}
const jobDraw = () => drawAround(drawPage)
let jobDraftTimer; let jobDraftLine = Promise.resolve()
const jobDraftSend = (id, { answers, differs, differs_note }) => jobDraftLine = jobDraftLine.then(() => call('job.draftcheck', { id, answers, differs, differs_note })).catch(sayError)
function jobKeepCheck() { clearTimeout(jobDraftTimer); if (JOB.check?.touched) return jobDraftSend(JOB.id, structuredClone(JOB.check)) }
/** The answers that were left half done. A draft that was emptied is none. */
const jobDraft = ({ draft: d }) => d && (Object.keys(d.answers ?? {}).length > 0 || d.differs != null || d.differs_note) ? d : null
/** Another check is given up: its answers are gone, or the page would open with them next time. */
async function jobDropCheck(r) {
  clearTimeout(jobDraftTimer)
  JOB.check = null; r.draft = null
  jobDraw()
  await jobDraftSend(r.id, { answers: {}, differs: null, differs_note: '' })
  if (JOB.id !== r.id || JOB.check?.touched) return
  JOB.check = null
  load()
}
SCREENS.job = {
  nav: 'jobs',
  load: ({ id }) => call('get', { kind: 'job', id }),
  dirty: () => JOB.plan ? true : JOB.check?.touched ? { title: t('job.leave'), body: t('job.leave_body'), go: t('job.leave_go') } : !!JOB.confirm?.touched,
  left() { jobKeepCheck(); jobForget() },
  draw(r, args) {
    if (JOB.id !== r.id) jobForget(r.id)
    wsDo(args, { check: () => { JOB.open = 'check'; jobDraw() }, finish: () => jobFinish(r) })
    const at = JOB.open ?? r.stages.find((s) => ['stop', 'next'].includes(s.state))?.key ?? 'finish'
    const live = ['ready', 'stopped', 'working'].includes(r.status)
    return h('div', { class: 'wrap' }, h('div', { class: 'top' }, wsBack('jobs'), h('h1', { class: 'clip', title: r.title }, r.title), statusPill('job', r.status), wsSample(r), h('span', { class: 'sub clip' }, [r.place, r.lead?.name].filter(Boolean).join(' · ')), gap(), live && btn(t('common.edit'), () => jobEdit(r), '', { icon: 'pencil' }),
      moreBtn(() => [[t('common.pdf'), () => saveFile({ what: 'job', id: r.id, as: 'pdf' }), { icon: 'file-down' }], [t('meeting.for_job'), () => go('meeting', { jobs: [{ id: r.id, title: r.title }], crew: r.crew, lead: r.lead }), { icon: 'users' }], live && [t('job.cancel'), () => riskSay(t('job.cancel'), t('job.cancel_why'), (why) => jobSend('job.go', { id: r.id, rev: r.rev, to: 'cancel', why }, { quiet: true, said: t('did.cancelled') })), { icon: 'ban' }],
        ['ready', 'cancelled'].includes(r.status) && [t('common.delete'), () => jobDelete(r), { icon: 'trash-2', danger: true }]])),
    r.halt && jobHalt(r),
    h('div', { class: 'steps', role: 'group', 'aria-label': t('job.stages') }, r.stages.map((s) => h('button', { type: 'button', class: `step ${jobTone(s.state)}${s.key === at ? ' shown' : ''}`, id: `stage-${s.key}`, 'aria-pressed': s.key === at, onclick: () => { JOB.open = s.key; jobDraw() } }, h('b', {}, t(`job.stage_${s.key}`)), h('span', { class: 'sub' }, wsStage(s.note, s.vars) || t(`job.state_${s.state}`))))),
    h('div', { class: `cols${r.lessons.length || r.status === 'done' ? '' : ' wide'}` }, h('div', { class: 'stack' }, { check: jobCheck, plan: jobPlan, permit: jobPermits, confirm: jobConfirm, finish: () => null }[at](r), jobRun(r), r.actions.length > 0 && h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('kind.action'))), wsActions(r.actions))),
      h('aside', { class: 'stack' }, jobLessons(r.lessons), h('section', { class: 'card' }, wsProps([[t('job.day'), day(r.day)], [t('field.equipment'), r.equipment], [t('field.crew'), r.crew.map((c) => c.name).join(', ')], [t('field.hazards'), r.hazards.length > 0 && h('div', { class: 'bar', style: 'gap:4px' }, jobHazards(r.hazards))], [t('job.risks'), r.risks.length > 0 && h('div', {}, r.risks.map((x) => h('div', {}, link(x.title, () => go('risk', { id: x.id })))))]].map((x) => x[1] ? x : null))), h('details', { class: 'fold' }, h('summary', {}, h('span', { class: 'ico chev' }, svg('chevron-right')), h('span', { class: 'strong' }, t('common.history'))), h('div', { class: 'in' }, historyList('job', r.id))))))
  },
}
async function jobDelete(r) {
  if (!await confirmAsk(t('job.delete'), t('job.delete_body', { title: r.title }), t('common.delete'), true)) return
  const done = await change('job.delete', { ids: [r.id] }, { reload: false })
  if (!done) return
  // A job that began meanwhile is not deleted.
  if (done.failed?.some((f) => !f.gone)) { await load(); return say(t('block.state'), { error: true, ms: 7000 }) }
  jobForget(); say(t('common.deleted')); go('jobs')
}
const jobFailed = (r) => r.controls.filter((c) => r.check?.answers?.[c.key] === false)
function jobHalt(r) {
  const failed = jobFailed(r)
  const byCheck = r.halt.why === 'block.check_failed'
  const paused = r.permits.filter((p) => ['paused', 'expired'].includes(p.status))
  return h('div', { class: 'halt', role: 'alert' }, h('h2', {}, t(r.started ? 'job.halt_running' : 'job.halt')),
    byCheck && failed.length ? h('p', {}, t('job.halt_check', { names: failed.map((c) => c.name).join(', ') }), r.check && ` · ${[r.check.by?.name, wsWhen(r.check.at)].filter(Boolean).join(', ')}`) : h('p', {}, whyText(r.halt)),
    h('div', { class: 'bar', style: 'margin-top:10px' }, byCheck && btn(t('job.recheck'), () => { JOB.open = 'check'; JOB.check = jobFresh(r, true); jobDraw(); byId('page').querySelector('.ans')?.focus() }), !byCheck && paused.map((p) => btn(t('job.see_permit', { no: p.no }), () => go('permit', { id: p.id }))),
      btn(t('job.fix'), () => newAction({ title: byCheck && failed.length ? t('job.fix_title', { name: failed[0].name }) : r.title, description: byCheck ? failed.map((c) => c.name).join('\n') : whyText(r.halt), type: 'corrective', priority: 'high', place: r.place, source: { kind: 'job', id: r.id, title: r.title } }, () => load()))))
}

// ---------- the check before work ----------
const jobFresh = (r, again_ = false) => ({ answers: {}, differs: null, differs_note: '', ...(jobDraft(r) ?? {}), by: S.me, touched: false, again: again_, rev: r.rev })
function jobCheck(r) {
  const open = ['ready', 'stopped', 'working'].includes(r.status)
  if (r.check && !JOB.check && open && jobDraft(r)) JOB.check = jobFresh(r, true)
  const editing = open && (!r.check || JOB.check)
  if (editing) JOB.check ??= jobFresh(r)
  if (editing && !JOB.check.touched) JOB.check.rev = r.rev
  const c = editing ? JOB.check : r.check
  if (!c) return h('section', { class: 'card' }, wsNote(t('job.check_never')))
  const left = r.controls.filter((x) => typeof c.answers[x.key] !== 'boolean')
  const touch = () => { c.touched = true; clearTimeout(jobDraftTimer); jobDraftTimer = setTimeout(jobKeepCheck, 700) }
  const pair = (value, options, pick) => h('span', { class: 'answers across pairs' }, options.map(([v, words, tone, id]) => h('button', { type: 'button', class: `ans ${tone}`, 'aria-pressed': value === v, 'data-option': id, onclick: () => { pick(value === v ? null : v); touch(); jobDraw() } }, words)))
  const missing = left.length ? t('job.check_left', { n: left.length, name: left[0].name }) : typeof c.differs !== 'boolean' ? t('job.differs_left') : c.differs && !c.differs_note.trim() ? t('block.differs') : ''
  const line = h('p', { class: 'badline gap', id: 'job-check-missing' }, missing)
  const send = btn(t('job.check_send'), async () => {
    clearTimeout(jobDraftTimer)
    const done = await change('job.check', { id: r.id, rev: c.rev, answers: c.answers, differs: c.differs, differs_note: c.differs ? c.differs_note.trim() : '', by: c.by }, { reload: false, said: (x) => x.record?.status === 'stopped' || x.record?.halt ? null : t('job.check_done'), onstale: (latest) => { JOB.check = { ...jobFresh({ ...latest, draft: null }, !!latest.check), differs_note: c.differs_note, by: c.by, touched: true }; jobKeepCheck(); return !!c.differs_note.trim() } })
    if (done) { JOB.check = null; JOB.open = null; await load(); byId('page').scrollTo(0, 0) }
  }, 'go', { id: 'job-check-send', disabled: !!missing, 'aria-describedby': 'job-check-missing' })
  return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('job.check')), h('span', { class: 'sub num' }, `${r.controls.length - left.length}/${r.controls.length}`), gap(), !editing && [sub([r.check.by?.name, wsWhen(r.check.at), r.check.round > 1 && t('job.round', { n: r.check.round })].filter(Boolean).join(' · ')), open && btn(t('job.recheck'), () => { JOB.check = jobFresh(r, true); jobDraw() }, 'small', { icon: 'rotate-ccw' })], editing && r.check && btn(t('common.cancel'), () => jobDropCheck(r), 'quiet small')),
    r.controls.map((x) => h('div', { class: 'line answerline', id: `q-${x.key}` }, h('span', { class: 'what strong' }, x.name, x.failed_at && h('span', { class: 'badline', style: 'display:block' }, t('job.failed_before', { date: day(x.failed_at) }))),
      editing ? pair(c.answers[x.key], [[true, t('job.in_place'), 'green', 'yes'], [false, t('job.not_in_place'), 'red', 'no']], (v) => { if (v == null) delete c.answers[x.key]; else c.answers[x.key] = v }) : c.answers[x.key] === undefined ? pill(t('job.unanswered')) : pill(t(c.answers[x.key] ? 'job.in_place' : 'job.not_in_place'), c.answers[x.key] ? 'good' : 'risk', c.answers[x.key] ? 'check' : 'x'))),
    h('div', { class: 'line answerline', id: 'q-differs' }, h('span', { class: 'what strong' }, t('job.differs')), editing ? pair(c.differs, [[true, t('common.yes'), 'yellow', 'yes'], [false, t('common.no'), 'green', 'no']], (v) => { c.differs = v }) : pill(t(c.differs ? 'common.yes' : 'common.no'), c.differs ? 'warn' : '')),
    editing && c.differs && field(t('job.differs_what'), wsText(c, 'differs_note', { area: true, rows: 2, onchange: () => { touch(); const empty = !c.differs_note.trim() && !left.length; line.textContent = left.length ? missing : empty ? t('block.differs') : ''; send.disabled = left.length > 0 || empty } }), { must: true }), !editing && c.differs && h('p', { class: 'noted' }, c.differs_note),
    editing && h('div', { class: 'bar sendbar' }, line, h('span', { style: 'width:180px' }, personBox(c.by, (v) => { c.by = v }, { label: t('job.checked_by') })), send))
}

// ---------- the analysis, its signatures and review ----------
function jobPlan(r) {
  const open = ['ready', 'stopped'].includes(r.status) && !r.started; const signs = !['done', 'cancelled'].includes(r.status)
  if (JOB.plan) return jobPlanEdit(r)
  const edit = () => { jobPlanFrom({ ...r }, r.steps.length ? structuredClone(r.steps) : [jobStepNew()]); jobDraw() }
  const needed = r.stages.find((s) => s.key === 'plan')?.state !== 'skip'
  if (!r.steps.length) return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('plan.title'))), h('p', {}, t(needed ? 'plan.none' : 'plan.not_needed')), h('div', { class: 'bar', style: 'margin-top:10px' }, open && btn(t('plan.ai'), () => { edit(); jobPlanAi(r) }, needed ? 'soft' : '', { icon: 'sparkles' }), open && btn(t('plan.by_hand'), edit, 'quiet', { icon: 'plus' })))
  const unsigned = r.crew.filter((c) => !c.sign)
  const sign = async (who, role) => { const s = await askSign(t(role === 'lead' ? 'plan.review' : 'plan.sign_for', { name: who?.name ?? '' }), who?.name ?? ''); if (s) await jobSend('job.sign', { id: r.id, rev: r.rev, who: role === 'crew' ? who.id : s.name !== who?.name ? { name: s.name } : who, sign: s.sign, role }, { said: t('did.signed') }) }
  return [h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('plan.title')), sub(t('plan.n_steps', { n: r.steps.length })), gap(), open && btn(t('common.edit'), edit, 'small', { icon: 'pencil' })),
    r.steps.map((s, n) => h('div', { class: 'planrow' }, h('span', { class: 'nth num' }, n + 1), h('div', { class: 'what' }, h('div', { class: 'bar', style: 'gap:6px' }, h('span', { class: 'strong' }, s.title), s.hold && pill(t('plan.hold_short'), 'warn', 'hand'), jobHazards(s.permits)), s.hazard && h('p', { class: 'planrisk' }, svg('triangle-alert', 14), s.hazard), h('ul', {}, s.controls.map((c) => h('li', {}, svg('shield', 14), c))))))),
  h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('plan.signs')), sub(`${r.crew.length - unsigned.length}/${r.crew.length}`)), r.crew.length ? r.crew.map((c) => h('div', { class: 'line', 'data-id': `worker-${c.id}` }, avatar(c.name), h('span', { class: 'what strong' }, c.name, c.sign && wsSub(wsWhen(c.sign.at))), c.sign ? signed(c.sign.file, c.name) : signs ? btn(t('plan.sign'), () => sign({ id: c.id, name: c.name }, 'crew'), 'soft small', { icon: 'pen-line' }) : pill(t('plan.unsigned')))) : h('div', { class: 'bar' }, h('span', { class: 'gap' }, t('plan.no_crew')), open && btn(t('job.crew_add'), () => jobEdit(r), 'small', { icon: 'user-plus' })),
    h('div', { class: 'line lead' }, svg('shield-check', 20), h('span', { class: 'what' }, h('span', { class: 'strong' }, t('plan.review')), wsSub(r.review ? [r.review.who?.name ?? r.review.who, wsWhen(r.review.at)].filter(Boolean).join(' · ') : unsigned.length ? t('plan.review_after') : t('plan.review_body'))), r.review ? signed(r.review.sign?.file ?? r.review.sign, r.review.who?.name) : signs && btn(t('plan.review_go'), () => sign(r.lead, 'lead'), 'soft small', { icon: 'pen-line', disabled: !r.crew.length || unsigned.length > 0 })))]
}
const jobPlanWait = h('div', { 'aria-live': 'polite' })
function jobPlanAi(r) {
  wsAsk(jobPlanWait, 'ai.job', { text: [r.title, r.place, r.equipment, ...r.hazards.map((k) => t(`hazard.${k}`))].filter(Boolean).join(', ') }, t('plan.ai_wait'), (a) => {
    if (!JOB.plan) return
    if (!a.steps?.length) return jobPlanWait.replaceChildren(strip('', 'circle-help', t('plan.ai_none')))
    // The field being written in belongs to a step that may move up when empty ones go.
    const box = document.activeElement?.closest('.planstep'); const all = [...document.querySelectorAll('.planedit > .planstep')]
    const step = JOB.plan[all.indexOf(box)]; const nth = box ? [...box.querySelectorAll('input, textarea, button')].indexOf(document.activeElement) : -1
    const written = JOB.plan.filter((s) => s === step || s.title.trim() || s.hazard?.trim() || s.controls.some((c) => c.trim()) || s.permits.length || s.hold)
    JOB.plan = [...written, ...a.steps.map(({ id, released, ...s }) => ({ controls: [], permits: [], ...s }))]; JOB.planAi = a.by === 'model'
    if (step) document.activeElement.blur()
    jobDraw()
    if (step) document.querySelectorAll('.planedit > .planstep')[JOB.plan.indexOf(step)]?.querySelectorAll('input, textarea, button')[nth]?.focus({ preventScroll: true })
  })
}
function jobPlanEdit(r) {
  const signs = r.crew.some((c) => c.sign) || r.review
  return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('plan.title')), JOB.planAi && pill(t('common.ai'), 'ai'), gap(), btn(t('plan.ai'), () => jobPlanAi(r), 'quiet small', { icon: 'sparkles' })), signs && strip('', 'circle-alert', t('plan.unsign')), jobPlanWait, planEditor(JOB.plan, jobDraw),
    h('div', { class: 'bar sendbar' }, gap(), btn(t('common.cancel'), async () => { if (JSON.stringify(planOut(JOB.plan)) === JSON.stringify(planOut(JOB.planOf.steps.length ? JOB.planOf.steps : [jobStepNew()])) || await confirmAsk(t('common.unsaved'), t('common.unsaved_body'), t('common.discard'), true)) { jobPlanEnd(); jobDraw() } }, 'quiet'), btn(t('plan.save'), async () => {
      const steps = planOut(JOB.plan)
      if (steps.some((s) => !s.title)) return say(t('plan.need_title'), { error: true })
      const done = await jobSend('job.plan', { id: r.id, rev: JOB.planOf.rev, steps }, { said: t('common.saved'), reload: false, base: JOB.planOf,
        take: (latest) => { jobPlanEnd(); if (['ready', 'stopped'].includes(latest.status) && !latest.started) jobPlanFrom(latest, latest.steps.length ? structuredClone(latest.steps) : [jobStepNew()]) } })
      if (done) { jobPlanEnd(); load() }
    }, 'go', { id: 'plan-save' })))
}

// ---------- permits and the last look on site ----------
function jobPermits(r) {
  const ask = (type) => go('permits', { do: 'add', set: { type, title: r.title, ...(S.zones.includes(r.place) ? { zone: r.place } : { place: r.place }), equipment: r.equipment, holder: r.lead, crew: r.crew.map(({ id, name }) => ({ id, name })), job: { id: r.id, title: r.title }, risks: r.risks.map(({ id, title }) => ({ id, title })) } })
  const live = !['done', 'cancelled'].includes(r.status)
  return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('job.stage_permit')), gap(), live && r.hazards.length > 0 && btn(t('permit.add'), () => ask(r.need_permits[0] ?? r.hazards[0]), 'small', { icon: 'plus' })),
    !r.permits.length && !r.need_permits.length && wsNote(t('job.permits_none')),
    r.permits.map((p) => h('div', { class: 'line', 'data-id': `permit-${p.id}` }, svg(WS_ICON[p.type], 18), h('span', { class: 'what' }, link(p.title, () => go('permit', { id: p.id })), wsSub([p.no, t(`hazard.${p.type}`), p.holder?.name].filter(Boolean).join(' · '))), permitLeft(p), statusPill('permit', p.status))),
    live && r.need_permits.filter((k) => !r.permits.some((p) => p.type === k && p.status === 'asked')).map((k) => h('div', { class: 'line', 'data-id': `kind-${k}` }, h('span', { style: 'color:var(--warnc-ink)' }, svg('circle-alert', 18)), h('span', { class: 'what' }, t('block.permit', { type: t(`hazard.${k}`) })), btn(t('permit.add'), () => ask(k), 'soft small', { icon: 'plus' }))))
}
function jobConfirm(r) {
  const all = r.steps.flatMap((s, n) => s.controls.map((name, i) => ({ key: `${s.id}:${i}`, name, step: `${n + 1}. ${s.title}` })))
  if (!all.length) return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('job.stage_confirm'))), wsNote(t(r.stages.find((s) => s.key === 'confirm')?.state === 'skip' ? 'job.confirm_skip' : 'job.confirm_none')))
  const open = ['ready', 'stopped'].includes(r.status) && !r.started
  const editing = open && (!r.confirm || JOB.confirm)
  if (editing) JOB.confirm ??= { done: { ...(r.confirm ?? {}) }, touched: false }
  if (editing && !JOB.confirm.touched) JOB.confirm.rev = r.rev
  const done = editing ? JOB.confirm.done : r.confirm ?? {}
  const left = all.filter((c) => typeof done[c.key] !== 'boolean').length
  return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('job.stage_confirm')), h('span', { class: 'sub num' }, `${all.length - left}/${all.length}`), gap(), open && !editing && btn(t('job.recheck'), () => { JOB.confirm = { done: {}, touched: false }; jobDraw() }, 'small', { icon: 'rotate-ccw' })), wsNote(t('job.confirm_body')),
    all.map((c, n) => [c.step !== all[n - 1]?.step && h('h3', { style: 'margin-top:10px' }, c.step), h('div', { class: 'line answerline' }, h('span', { class: 'what' }, c.name), editing ? h('span', { class: 'answers across pairs' }, [[true, t('job.in_place'), 'green'], [false, t('job.not_in_place'), 'red']].map(([v, words, tone]) => h('button', { type: 'button', class: `ans ${tone}`, 'aria-pressed': done[c.key] === v, onclick: () => { if (done[c.key] === v) delete done[c.key]; else done[c.key] = v; JOB.confirm.touched = true; jobDraw() } }, words))) : done[c.key] === undefined ? pill(t('job.unanswered')) : pill(t(done[c.key] ? 'job.in_place' : 'job.not_in_place'), done[c.key] ? 'good' : 'risk'))]),
    editing && h('div', { class: 'bar sendbar' }, h('p', { class: 'badline gap' }, left ? t('job.confirm_left', { n: left }) : ''), btn(t('job.confirm_go'), async () => { const x = await jobSend('job.confirm', { id: r.id, rev: JOB.confirm.rev, done }, { reload: false, said: t('did.checked'), onstale: () => { JOB.confirm = { done: {}, touched: false } } }); if (x) { JOB.confirm = null; JOB.open = null; load() } }, 'go', { id: 'job-confirm-send', disabled: left > 0 })))
}

// ---------- start, hold points, finish ----------
function jobRun(r) {
  if (r.status === 'cancelled') return null
  if (r.status === 'done') return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('job.finished'))), wsProps([[t('field.start'), wsWhen(r.started)], [t('field.end'), wsWhen(r.finished)], r.lesson && [t('job.lesson'), r.lesson]]))
  if (!r.started) return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('job.start')), gap(), btn(t('job.start'), () => jobStart(r), 'go', { icon: 'play', id: 'job-start', disabled: r.blocks.length > 0, 'aria-describedby': 'job-blocks' })), r.blocks.length ? h('div', { id: 'job-blocks' }, wsNote(t('job.start_after')), h('ul', {}, wsReasons(r.blocks))) : h('p', { id: 'job-blocks', class: 'sub' }, t('job.start_ready')))
  const holds = r.steps.map((s, n) => [s, n]).filter(([s]) => s.hold)
  const next = holds.find(([s]) => !s.released)?.[0]
  return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('status.working')), sub(t('job.started_at', { at: wsWhen(r.started) })), gap(), btn(t('job.finish'), () => jobFinish(r), 'go', { icon: 'flag', id: 'job-finish' })),
    holds.length > 0 && [h('h3', {}, t('plan.holds')), holds.map(([s, n]) => h('div', { class: 'line' }, h('span', { class: 'nth num' }, n + 1), h('span', { class: 'what strong' }, s.title, s.released && wsSub([s.released.by?.name ?? s.released.by, wsWhen(s.released.at)].filter(Boolean).join(' · '))), s.released ? pill(t('job.released'), 'good', 'check') : s !== next ? pill(t('job.state_wait')) : btn(t('job.release'), () => jobBy(t('job.release'), s.title, (by) => jobSend('job.go', { id: r.id, rev: r.rev, to: 'release', step: s.id, by }, { quiet: true, said: t('did.released') })), 'soft small', { icon: 'hand' })))],
    r.blocks.length > 0 && h('ul', { style: 'margin-top:8px' }, wsReasons(r.blocks)))
}
function jobBy(title, words, send) {
  const set = { by: S.me }
  const by = personBox(set.by, (v) => { set.by = v }, { label: t('job.by') })
  const m = wsWindow({ title, go: title, body: h('div', { class: 'stack' }, h('p', { class: 'strong' }, words), field(t('job.by'), by, { must: true })), send: () => set.by ? send(set.by) : wsNeed(by, t('error.required')) })
  m.main.focus()
}
const jobStart = (r) => jobBy(t('job.start'), r.title, async (by) => { const x = await jobSend('job.go', { id: r.id, rev: r.rev, to: 'start', by }, { quiet: true, said: t('did.started') }); if (x && !x.blocked) JOB.open = null; return x })
function jobFinish(r) {
  const set = wsSet(`finish:${r.id}`, { locks: false, lesson: r.lesson ?? '' }, ['lesson'])
  const isolates = r.permits.some((p) => p.issuer)
  wsWindow({ title: t('job.finish'), set, go: t('job.finish'), body: h('div', { class: 'stack' }, r.open_locks > 0 && strip('risk', 'lock', t('job.locks_on', { n: r.open_locks })), isolates && checkbox(t('job.locks_off'), false, (v) => { set.locks = v }), field(t('job.lesson'), wsText(set, 'lesson', { area: true }), { hint: t('job.lesson_hint') })),
    send: () => wsSend('job.go', { id: r.id, rev: r.rev, to: 'finish', locks_off: set.locks, lesson: set.lesson.trim() }, t('did.finished')) })
}

// ---------- the meeting before work ----------
/** `base` is the meeting as it was when the person began to write. */
const MEET = { id: undefined, base: null, set: null, touched: false, ai: false }
const meetingWait = h('div', { 'aria-live': 'polite' })
const meetingForget = () => { Object.assign(MEET, { id: undefined, base: null, set: null, touched: false, ai: false }); wsStop(meetingWait) }
const meetingFrom = (r, args) => ({ lead: r?.lead ?? args.lead ?? S.me, team: r?.team ?? '', at: typedOf(r?.at ?? Date.now()), topic: r?.topic ?? '', notes: r?.notes ?? '', agenda: ['past', 'new', 'general'].map((key) => ({ key, answer: null, note: '', ...(r?.agenda?.find((a) => a.key === key) ?? {}) })), crew: (r?.crew ?? args.crew ?? []).map((c) => c.who ? { who: c.who, sign: c.sign } : { who: { id: c.id, name: c.name }, sign: null }), jobs: (r?.jobs ?? args.jobs ?? []).map(({ id, title }) => ({ id, title })) })
SCREENS.meeting = {
  nav: 'jobs',
  load: ({ id }) => id ? call('get', { kind: 'meeting', id }) : null,
  dirty: () => MEET.touched,
  left: meetingForget,
  draw(r, args) {
    if (!MEET.set || MEET.id !== (r?.id ?? null) || !MEET.touched) Object.assign(MEET, { id: r?.id ?? null, base: r, set: MEET.touched && MEET.set ? MEET.set : meetingFrom(r, args) })
    const set = MEET.set
    const touch = () => { MEET.touched = true }
    const need = {}
    const save = async (finish) => {
      if (finish) {
        for (const [key, value] of [['lead', set.lead], ['team', set.team.trim()], ['topic', set.topic.trim()], ['notes', set.notes.trim()]]) if (!value) return say(wsNeed(need[key], t('error.required')), { error: true })
        if (set.agenda.some((a) => !a.answer)) return say(t('meeting.agenda_left'), { error: true })
        if (set.agenda.some((a) => a.answer === 'yes' && !a.note.trim())) return say(t('meeting.agenda_note'), { error: true })
        if (!set.crew.length) return say(t('meeting.crew_none'), { error: true })
        const names = set.crew.filter((c) => !c.sign).map((c) => c.who.name)
        if (names.length) return say(t('block.crew_sign', { names: names.join(', ') }), { error: true, ms: 7000 })
      }
      const out = { ...set, crew: set.crew.map((c) => ({ who: c.who, sign: c.sign ?? null })), jobs: set.jobs.map((j) => j.id) }
      const done = await change('meeting.save', { ...(r && { id: r.id, rev: MEET.base.rev }), set: out, ...(finish && { finish: true }) }, { reload: false, said: t(finish ? 'meeting.finished' : 'common.saved'),
        base: MEET.base, mine: set, take: meetingForget, onstale: meetingForget, typed: MEET.touched && t('meeting.finish_again') })
      if (!done?.record) return
      const { id } = done.record
      meetingForget()
      if (r) load(); else go('meeting', { id })
    }
    const crew = h('div', { id: 'meeting-crew' }, set.crew.map((c, n) => h('div', { class: 'line', 'data-id': `who-${c.who.id ?? c.who.name}` }, avatar(c.who.name), h('span', { class: 'what strong' }, c.who.name, c.sign?.at && wsSub(wsWhen(c.sign.at))), c.sign ? signed(c.sign.file ?? c.sign, c.who.name) : btn(t('plan.sign'), async () => { const s = await askSign(t('meeting.sign_for', { name: c.who.name }), c.who.name); if (s) { c.sign = { file: s.sign, at: Date.now() }; touch(); jobDraw() } }, 'soft small', { icon: 'pen-line' }), icoBtn('x', `${t('common.remove')}: ${c.who.name}`, () => { set.crew.splice(n, 1); touch(); jobDraw() }))),
      suggestBox({ clear: true, label: t('meeting.crew_add'), placeholder: t('meeting.crew_add'), find: async (q) => (await findPeople(q)).filter((x) => !set.crew.some((c) => c.who.name === x.value.name && c.who.id === x.value.id)), free: named, onpick: async (who, _, left) => {
        if (!set.crew.some((c) => c.who.name === who.name && (c.who.id == null || who.id == null || c.who.id === who.id))) { set.crew.push({ who, sign: null }); touch() }
        if (left) await pressing
        if (MEET.set === set) jobDraw()
      } }))
    const put_ = (a) => { const now = MEET.set; now.topic = a.topic || now.topic; now.notes = a.notes || now.notes; for (const id of a.jobs ?? []) if (!now.jobs.some((j) => j.id === id)) now.jobs.push({ id, title: a.titles[id] ?? `#${id}` }); MEET.ai = a.by === 'model'; touch(); jobDraw() }
    const ready = () => wsAsk(meetingWait, async (args) => {
      const a = await call('ai.meeting', args)
      return { ...a, titles: a.jobs?.length ? Object.fromEntries((await wsFind('job', { ids: a.jobs })('')).map((j) => [j.id, j.title])) : {} }
    }, { day: set.at.slice(0, 10) }, t('meeting.ai_wait'), (a) => {
      if (!a.topic && !a.notes) return meetingWait.replaceChildren(strip('', 'circle-help', t('meeting.ai_none')))
      if (!MEET.set.topic.trim() && !MEET.set.notes.trim()) return put_(a)
      meetingWait.replaceChildren(h('div', { class: 'memo' }, h('div', { class: 'bar' }, h('h3', { class: 'gap' }, a.topic), a.by === 'model' && pill(t('common.ai'), 'ai')), h('p', { class: 'prose' }, a.notes), h('div', { class: 'bar', style: 'margin-top:8px' }, btn(t('meeting.ai_put'), () => { meetingWait.replaceChildren(); put_(a) }, 'small'), btn(t('common.close'), () => meetingWait.replaceChildren(), 'quiet small'))))
    })
    const agenda = (a) => { const box = h('div', { class: 'agenda' }); const drawIt = () => box.replaceChildren(h('div', { class: 'line answerline', style: 'border:0' }, h('span', { class: 'what strong' }, t(`meeting.agenda_${a.key}`)), h('span', { class: 'answers across pairs three' }, [['yes', 'green'], ['no', ''], ['na', 'blue']].map(([v, tone]) => h('button', { type: 'button', class: `ans ${tone}`, 'aria-pressed': a.answer === v, onclick: () => { a.answer = a.answer === v ? null : v; touch(); drawIt() } }, t(`common.${v}`))))), ...(a.answer === 'yes' ? [wsText(a, 'note', { area: true, rows: 2, onchange: touch, placeholder: t('meeting.agenda_what'), 'aria-label': t('meeting.agenda_what') })] : [])); drawIt(); return box }
    need.lead = personBox(set.lead, (v) => { set.lead = v; touch() }, { label: t('meeting.lead') }); need.team = textBox(set.team, S.crews, (v) => { set.team = v; touch() }, { label: t('meeting.team') })
    need.topic = wsText(set, 'topic', { onchange: touch }); need.notes = wsText(set, 'notes', { area: true, rows: 6, onchange: touch })
    return h('div', { class: 'wrap' }, h('div', { class: 'top' }, wsBack('jobs'), h('h1', { class: 'clip' }, r?.topic || t(r ? 'kind.meeting' : 'meeting.add')), r && statusPill('meeting', r.status), r?.edited_after && pill(t('meeting.edited_after'), 'warn'), r && wsSample(r), gap(), r && btn(t('common.pdf'), () => saveFile({ what: 'meeting', id: r.id, as: 'pdf' }), '', { icon: 'file-down' }), btn(t('common.save'), () => save(false), r?.status === 'done' ? 'go' : '', { id: 'meeting-save' }), r?.status !== 'done' && btn(t('meeting.finish'), () => save(true), 'go', { icon: 'check', id: 'meeting-finish' }),
      r && moreBtn(() => [[t('common.delete'), async () => { if (await confirmAsk(t('meeting.delete'), t('meeting.delete_body'), t('common.delete'), true) && await change('meeting.delete', { ids: [r.id] }, { said: t('common.deleted'), reload: false })) { meetingForget(); go('jobs') } }, { icon: 'trash-2', danger: true }]])),
    h('div', { class: 'cols' }, h('div', { class: 'stack' }, h('section', { class: 'card' }, h('div', { class: 'fields' }, field(t('meeting.lead'), need.lead, { must: true }), field(t('meeting.team'), need.team, { must: true }), field(t('meeting.at'), h('input', { type: 'datetime-local', value: set.at, onchange: (e) => { set.at = e.target.value; touch() } })))),
      h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('meeting.talk')), MEET.ai && pill(t('common.ai'), 'ai'), gap(), btn(t('meeting.ai'), ready, 'soft small', { icon: 'sparkles', id: 'meeting-ai' })), meetingWait, h('div', { class: 'stack', style: 'margin-top:8px' }, field(t('field.topic'), need.topic, { must: true }), field(t('meeting.notes'), need.notes, { must: true }))),
      h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('field.agenda'))), set.agenda.map(agenda))),
    h('div', { class: 'stack' }, h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('meeting.crew')), h('span', { class: 'sub num' }, `${set.crew.filter((c) => c.sign).length}/${set.crew.length}`)), crew), h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('meeting.jobs'))), wsPicks(set.jobs, wsFind('job'), t('meeting.jobs_pick'), touch)))))
  },
}

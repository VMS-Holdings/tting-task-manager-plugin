// The list of jobs, one job at the side, and the windows that finish or move it.
SCREENS.jobs = () => {
  const f = (U.filters.jobs ??= {}), states = U.at.sub === 'active' ? ['overdue', 'soon', 'waiting'] : ['planned', 'none']
  if (f.state && !states.includes(f.state)) delete f.state
  const set = (k) => (v) => { if (v === '') delete f[k]; else f[k] = v; draw(); keepView() }
  const args = { tab: U.at.sub, ...f, ...(f.vessel && { vessel: Number(f.vessel) }), ...(f.rank && { rank: Number(f.rank) }), ...(f.dept && { dept: Number(f.dept) }) }
  const r = askPages(`jobs-${U.at.sub}`, 'jobs.list', args), n = Object.keys(f).filter((k) => k !== 'q').length
  const clear = () => { U.filters.jobs = {}; draw(); keepView() }
  return el('div', { class: 'page' }, el('div', { class: 'card wide jobs-card' },
    el('div', { class: 'bar' }, tabs('switch', SUBS.jobs.map((k) => [k, t(`sub.jobs_${k}`)]), U.at.sub, (k) => go('jobs', { sub: k })), el('span', { class: 'gap' }),
      btn([svg('filter', 14), t('filter.open'), n > 0 && count(n)], () => { U.unfolded = !U.unfolded; draw() }, 'fold-filters', { id: 'open-filters', 'aria-expanded': String(!!U.unfolded) }),
      el('div', { class: `filters${U.unfolded ? ' open' : ''}` },
        select(f.vessel, [['', t('filter.vessel')], ...S.vessels.map((v) => [v.id, vesselName(v)])], set('vessel'), { id: 'f-vessel', 'aria-label': t('col.vessel') }),
        select(f.rank, [['', t('filter.rank')], ...S.ranks.map((x) => [x.id, x.name])], set('rank'), { id: 'f-rank', 'aria-label': t('col.rank') }),
        select(f.dept, [['', t('filter.dept')], ...S.depts.map((x) => [x.id, x.name])], set('dept'), { id: 'f-dept', 'aria-label': t('filter.dept_label') }),
        select(f.state, [['', t('filter.state')], ...states.map((k) => [k, t(`state.${k}`)])], set('state'), { id: 'f-state', 'aria-label': t('filter.state_label') }),
        select(f.type, [['', t('filter.type')], ...FLAG_KEYS.map((k) => [k, t(`flag.${k}`)]), ['vendor', t('def.by_vendor')], ['once', t('filter.once')]], set('type'), { id: 'f-type', 'aria-label': t('filter.type_label') }),
        n > 0 && icoBtn('x', t('filter.clear'), clear, { id: 'f-clear', size: 14 })),
      searchBox(f.q, set('q'), t('jobs.search'), 'f-q'), icoBtn('download', t('act.excel'), () => exportFile('jobs', args), { id: 'jobs-excel', disabled: U.busy.has('export') })),
    !r ? loading() : r.rows.length ? jobRows(r) : empty(t(n || f.q ? 'jobs.no_match' : 'jobs.none'), (n > 0 || f.q) && btn(t('filter.clear'), clear)),
    pickedBar(r?.rows ?? [])))
}
/** The table of `askPages('…', 'jobs.list', …)`: the next 200 come when the end is near. */
const jobRows = (r, o) => el('div', { class: 'fill', 'data-keep': 'jobs', onscroll: (e) => { const b = e.currentTarget; if (r.more && b.scrollTop + b.clientHeight > b.scrollHeight - 600) r.more() } }, jobTable(r.rows, o), r.waiting ? el('div', { class: 'loading' }, spin(), t('act.loading')) : r.more && btn(t('act.more', { n: r.total - r.rows.length }), r.more, 'more'))
const searchBox = (value, oninput, label, id) => el('span', { class: 'search' }, svg('search', 14), el('input', { id, type: 'search', value: value ?? '', placeholder: label, 'aria-label': label, maxlength: 100, oninput: (e) => oninput(e.target.value) }))
const pickedBar = (rows) => { const on = rows.filter((j) => U.picked.has(j.id)); return on.length > 0 && el('div', { class: 'picked' }, el('b', {}, t('jobs.picked', { n: on.length })), el('span', { class: 'gap' }), btn(t('jobs.unpick'), () => { U.picked.clear(); draw() }, 'plain'), btn(t('jobs.move_picked'), () => openWindow({ kind: 'move', jobs: on }), '', { id: 'move-picked' }), btn(t('jobs.complete_picked', { n: on.length }), () => openComplete(on), 'accent', { id: 'complete-picked' })) }
const exportFile = (what, args) => run(async () => { const { file } = await call('export', { what, args }); if (!(await saveFile(file))) say(t('act.saved_file')) }, 'export')

// ---------- one job ----------
PANELS.job = (p) => {
  const j = askSide('job.get', { id: p.id })
  const back = p.back && icoBtn('left', t('nav.back'), () => { U.panel = p.back; draw() }, { id: 'panel-back', size: 18 })
  if (!j) return panel({ id: 'panel-job', title: '', head: el('div', { class: 'job-head' }, back) }, j === null ? goneNow() : loading())
  const d = j.definition_data, edit = (part) => () => openWindow({ kind: 'jobset', id: j.id, part })
  return panel({ id: 'panel-job', title: j.name, head: el('div', { class: 'job-head' }, back, rankDot(j.rank, 'big'), el('div', { class: 'main' }, el('h2', {}, j.name), el('p', { class: 'note' }, [j.vessel_name, ...j.path, j.component_name].join(' › ')))) },
    el('div', { class: 'acts' }, btn([svg('check', 15), t('act.complete')], () => openComplete([j]), 'accent', { id: 'job-complete', disabled: j.waiting }), btn([svg('calendar', 14), t('move.title')], () => openWindow({ kind: 'move', jobs: [j] }), '', { id: 'job-move', disabled: j.waiting }), el('span', { class: 'gap' }),
      el('span', { class: 'tight' }, icoBtn('print', t('job.print'), () => printJob(j.id), { id: 'job-print', disabled: U.busy.has('export') }), icoBtn('pen', t('job.edit_def'), () => openWindow({ kind: 'def', id: j.definition }), { id: 'job-edit' }), icoBtn('trash', t('job.delete'), () => dropJob(j), { id: 'job-delete' }))),
    j.returned && el('button', { class: 'told back', type: 'button', id: 'job-returned', onclick: () => openWindow({ kind: 'completion', id: j.returned.id }) }, svg('back', 14), returnedText(j.returned), svg('right', 14)),
    j.pending && el('button', { class: 'told', type: 'button', id: 'job-pending', onclick: () => openWindow({ kind: 'completion', id: j.pending }) }, svg('clock', 14), el('span', {}, t('job.pending')), svg('right', 14)),
    el('div', { class: `next ${j.band ?? ''}` }, el('div', {}, el('span', { class: 'label' }, t('job.next')), el('span', { class: 'label' }, t(`state.${j.waiting ? 'waiting' : j.state}`)), el('strong', {}, dueText(j), moveMark(j)), dueNote(j)), el('div', { class: 'why' }, j.why.length ? j.why.map((w) => el('p', {}, whyText(w))) : el('p', {}, t('why.none')), j.why.filter((w) => !w.kind.startsWith('moved')).length > 1 && el('p', {}, t('why.first_of')))),
    el('div', { class: 'pills' }, intervalPills(j.intervals), timePill(j.minutes), d.staff > 0 && el('span', { class: 'pill' }, t('unit.people', { n: d.staff })), el('span', { class: 'pill' }, t(`def.when_${d.timing}`)), flagRow(j.flags)),
    d.description && section(t('def.description'), null, el('p', { class: 'text' }, d.description)),
    d.checklist.length > 0 && section(t('def.checklist'), null, el('ol', { class: 'checks' }, d.checklist.map((x) => el('li', {}, el('span', {}, x))))),
    d.parts.length > 0 && section(t('def.parts'), null, el('ul', { class: 'needs' }, d.parts.map((x) => el('li', {}, el('span', {}, x.name), el('span', { class: 'num' }, `${comma(x.n)} ${x.unit}`))))),
    section(t('files.title'), null, fileList('definition', j.definition, j.files_list)),
    section(t('job.vendor'), icoBtn('pen', t('job.vendor'), edit('vendor'), { id: 'job-vendor', size: 14 }), j.vendor || j.visit_on ? el('div', { class: 'two' }, el('span', {}, j.vendor || '-'), el('span', { class: 'num' }, [j.visit_on && date(j.visit_on), j.visit_days > 0 && t('unit.days', { n: j.visit_days })].filter(Boolean).join(' · ')), j.visit_on && el('span', { class: j.visit_ok ? 'done' : 'note' }, t(j.visit_ok ? 'status.sure' : 'status.unsure'))) : el('p', { class: 'note' }, '-')),
    section(t('job.setup'), icoBtn('pen', t('job.setup'), edit('start'), { id: 'job-start', size: 14 }), el('dl', { class: 'fact-list' }, fact(t('job.start'), date(j.start_on)), fact(t('job.last'), date(j.last_on)), j.last_hours != null && fact(t('job.last_hours'), hours(j.last_hours)))),
    section(t('job.history'), j.history.length > 0 && link([svg('spark', 13), t('history.summary')], () => openPanel({ kind: 'summary', args: { vessel: j.vessel, component: j.component }, back: p }), { id: 'job-summary' }), j.history.length ? el('div', { class: 'past' }, j.history.slice(0, 5).map((x) => el('button', { type: 'button', key: x.id, onclick: () => openWindow({ kind: 'completion', id: x.id }) }, el('span', { class: 'num' }, date(x.done_on)), el('span', { class: 'line' }, x.memo || x.by), ['wait', 'back'].includes(x.approval) ? el('span', { class: x.approval === 'back' ? 'late' : 'done' }, t(`completion.approval_${x.approval}`)) : x.late > 0 && el('span', { class: 'late' }, t('history.late', { n: x.late }))))) : el('p', { class: 'note' }, t('job.no_history'))),
    j.move_list.length > 0 && section(t('job.moves'), null, el('ul', { class: 'moves' }, j.move_list.map((m) => el('li', { key: m.id }, el('div', { class: 'two' }, el('span', { class: 'num' }, m.to_on ? `${date(m.from_on)} → ${date(m.to_on)}` : `${hours(m.from_hours)} → ${hours(m.to_hours)}`), el('span', { class: m.state === 'wait' ? 'to' : m.state === 'ok' ? 'done' : 'note' }, t(`job.move_state_${m.state}`))), el('p', { class: 'note' }, [m.reason, m.by, m.at && moment(m.at)].filter(Boolean).join(' · ')))))),
    section(t('job.comments'), null, j.comment_list.length > 0 && el('div', { class: 'rows' }, j.comment_list.map((c) => el('div', { class: 'row', key: c.id }, el('span', { class: 'face' }, letter(c.by)), el('div', { class: 'main' }, el('div', { class: 'two' }, el('b', {}, c.by), el('span', { class: 'note' }, moment(c.at))), el('p', { class: 'text' }, c.text)), icoBtn('x', t('job.delete_comment'), () => dropComment(c.id), { size: 13 })))), commentBox(j)))
}
const returnedText = (r) => el('span', {}, t('job.returned'), el('p', {}, [r.reason, r.by].filter(Boolean).join(' · ')))
const section = (title, right, ...body) => el('section', { class: 'part-of', key: title }, el('h3', {}, el('span', {}, title), right), body)
const fact = (name, value) => el('div', {}, el('dt', {}, name), el('dd', { class: 'num' }, value || '-'))
/** When a job is due, in full. One counted only by hours may have no date yet. */
const dueText = (j) => (j.due ? dateLong(j.due) : j.due_hours != null ? hours(j.due_hours) : t('due.none'))
function whyText(w) {
  if (w.kind === 'hours' && w.left < 0) return [hours(w.to_hours), t('due.hours_over', { n: -w.left }), w.per_day != null && t('unit.per_day', { n: w.per_day })].filter(Boolean).join(' · ')
  if (w.kind === 'hours') return t(w.per_day == null ? 'why.hours_only' : 'why.hours', { to: w.to_hours, left: w.left, rate: w.per_day })
  if (w.kind === 'problem') return t(typeof raw(`why.${w.problem}`) === 'string' ? `why.${w.problem}` : `due.${w.problem}`)
  return t(`why.${w.kind}`, { ...w, from: w.kind === 'moved_hours' ? w.from : date(w.from), on: date(w.on), cycle: w.interval && intervalText(w.interval) })
}
const printJob = (id) => run(async () => { if (!(await saveFile((await call('print', { id })).file))) say(t('act.saved_file')) }, 'export')
function commentBox(j) {
  const d = (U.comment ??= {}), busy = U.busy.has('comment.add')
  const send = async () => { if (await commit('comment.add', { job: j.id, text: d[j.id].trim() }, 'comment.add')) { d[j.id] = ''; draw() } }
  return el('div', { class: 'write', key: 'write' }, el('input', { id: 'comment', value: d[j.id] ?? '', maxlength: 2000, placeholder: t('job.write_comment'), 'aria-label': t('job.write_comment'), oninput: (e) => { d[j.id] = e.target.value; draw() }, onkeydown: (e) => { if (e.key === 'Enter' && !typing(e) && d[j.id]?.trim()) send() } }), btn([busy && spin(), t('job.send')], send, 'small', { id: 'comment-send', disabled: busy || !d[j.id]?.trim() }))
}
async function dropComment(id) {
  const out = await commit('comment.delete', { id })
  if (out) sayUndo(t('job.comment_deleted'), () => commit('comment.restore', { removed: out.removed }))
}
async function dropJob(j) {
  if (!(await confirmAsk(t('job.delete'), t('job.delete_body', { name: j.name }), t('act.delete'), true))) return
  if (await commit('job.delete', { id: j.id })) say(t('act.deleted'))
}
/** What belongs to this ship's job and not to the definition: who visits, or where counting starts. */
WINDOWS.jobset = (w) => {
  const fields = { vendor: ['vendor', 'visit_on', 'visit_days', 'visit_ok'], start: ['start_on', 'last_on', 'last_hours'] }[w.part], numbers = ['visit_days', 'last_hours']
  const title = t(w.part === 'vendor' ? 'job.vendor' : 'job.setup'), now = ask('job.get', { id: w.id })
  const take = (j) => ({ rev: j.rev, ...Object.fromEntries(fields.map((k) => [k, typeof j[k] === 'boolean' ? j[k] : String(j[k] ?? '')])) })
  if (!w.draft && !now) return dialog({ id: 'jobset', title, width: 440 }, loading())
  const d = w.draft ?? openDraft(w, take(now))
  const set = (k) => (e) => { d[k] = e.target.type === 'checkbox' ? e.target.checked : e.target.value; w.dirty = true; draw() }
  const wrong = (k) => (numbers.includes(k) && (Number.isNaN(toNumber(d[k])) || toNumber(d[k]) < 0) ? t('error.number') : badOf(w, k))
  const save = async (force) => {
    if (numbers.some((k) => fields.includes(k) && Number.isNaN(toNumber(d[k])))) return
    const set = Object.fromEntries(Object.entries(changesOf(w)).map(([k, v]) => [k, numbers.includes(k) ? toNumber(v) : k.endsWith('_on') ? v || null : v]))
    if (await saveDraft(w, 'job.save', { id: w.id, set }, force === true)) { closeWindow(w); say(t('act.saved')) }
  }
  const box = (k, label, props = {}) => field(label, el('input', { id: `set-${k}`, value: d[k], oninput: set(k), ...props }), { bad: wrong(k) })
  // A job with a history counts from its last completion, which is changed there.
  const fresh = !now?.history.length
  return dialog({ id: 'jobset', title, width: 440, foot: [el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), !w.gone && btn([U.busy.has('job.save') && spin(), t('act.save')], save, 'accent', { id: 'jobset-save', disabled: !w.dirty || U.busy.has('job.save') })] },
    trouble(w, { read: async () => take(await call('job.get', { id: w.id })), save, fields }),
    now && el('p', { class: 'note' }, [now.vessel_name, now.name].join(' › ')),
    w.part === 'vendor' ? el('div', { class: 'grid2' }, el('div', { class: 'w2' }, box('vendor', t('job.vendor_name'), { maxlength: 120 })), box('visit_on', t('job.visit_on'), { type: 'date' }), box('visit_days', t('job.visit_days'), { inputmode: 'numeric', maxlength: 3 }), el('label', { class: 'tick w2' }, el('input', { type: 'checkbox', id: 'set-visit_ok', checked: !!d.visit_ok, onchange: set('visit_ok') }), t('job.visit_ok')))
      : [el('div', { class: 'grid2' }, el('div', { class: 'w2' }, box('start_on', t('job.start'), { type: 'date' })), fresh && box('last_on', t('job.last'), { type: 'date', max: S.today }), fresh && now?.needs_hours && box('last_hours', t('job.last_hours'), { inputmode: 'decimal' })), fresh && el('p', { class: 'hint' }, t('job.setup_note'))])
}

// ---------- finishing ----------
const openComplete = (jobs) => openWindow({ kind: 'complete', jobs, on: S.today, hours: Object.fromEntries(jobs.map((j) => [j.id, j.counter == null ? '' : String(j.counter)])), memo: '', condition: '', checks: {}, by: S.settings.me, cost: '', files: [] })
/** What was blocked: at the field when there is one, in a list at the top otherwise. */
const badList = (w, shown) => { const rest = w.bad?.filter((b) => !shown(b)) ?? []; return rest.length > 0 && el('ul', { class: 'trouble', role: 'alert', key: 'bad' }, rest.map((b) => { const j = w.jobs.find((x) => x.id === b.id); return el('li', {}, j && w.jobs.length > 1 && el('b', {}, `${j.name} · ${j.component_name} `), badText(b)) })) }
/** Said, not blocked: more hours than the days since the reading before can hold. */
const fastNote = (component, on, text) => component && checkHours([{ component, on, hours: toNumber(text) }]).fast.length > 0 && el('span', { class: 'late' }, t('hours.fast'))
WINDOWS.complete = (w) => {
  const one = w.jobs.length === 1, j = w.jobs[0], full = one && ask('job.get', { id: j.id }), d = full?.definition_data, busy = U.busy.has('complete') || U.busy.has('files')
  const touch = () => { w.dirty = true; w.bad = null; draw() }
  const set = (k) => (e) => { w[k] = e.target.value; touch() }
  const at = one && toNumber(w.hours[j.id])
  const next = one && w.on && !Number.isNaN(at) && askSoft(`complete-${j.id}`, 'complete.preview', { id: j.id, done_on: w.on, ...(j.needs_hours && at != null && { done_hours: at }), ...(w.condition && { condition: w.condition }) })
  const stuck = next?.problem?.startsWith('bad.'), approval = w.jobs.some((x) => x.flags.approval)
  const bad = (name, id) => { const b = w.bad?.find((x) => x.field === name && (id == null || x.id == null || x.id === id)); return b ? badText(b) : null }
  const hoursBox = (x) => el('input', { id: one ? 'done-hours' : `done-hours-${x.id}`, inputmode: 'decimal', maxlength: 12, value: w.hours[x.id], oninput: (e) => { w.hours[x.id] = e.target.value; touch() } })
  const hoursField = (x, label) => field(label, hoursBox(x), { need: true, bad: Number.isNaN(toNumber(w.hours[x.id])) ? t('error.number') : bad('done_hours', x.id), hint: fastNote(x.component, w.on, w.hours[x.id]) || (x.counter != null && t('complete.last_hours', { n: x.counter })) })
  const add = (files) => { if (filesFit(files, w.files.length)) { w.files.push(...files); touch() } }
  if (one) onDrop(add)
  return dialog({ id: 'complete', title: one ? j.name : t('complete.many', { n: w.jobs.length }), width: 480, foot: [
    el('div', { class: 'result', 'aria-live': 'polite' }, next && (stuck ? el('span', { class: 'bad' }, badText({ error: next.problem, vars: next.vars })) : [el('span', { class: 'note' }, t(next.late_entry ? 'complete.late_entry' : approval ? 'complete.next_approved' : 'complete.next')), !next.late_entry && el('strong', {}, next.ended ? t('complete.ended') : [next.due && dateLong(next.due), next.due_hours != null && hours(next.due_hours)].filter(Boolean).join(' · ') || t(next.problem ? `due.${next.problem}` : 'due.none'))])), btn(t('act.cancel'), closeTop), btn([busy && spin(), t(approval ? 'complete.ask' : 'act.complete')], () => saveComplete(w), 'accent', { id: 'complete-save', disabled: !w.on || busy || stuck })] },
    badList(w, (b) => b.field === 'done_on' || (b.field === 'done_hours' && w.jobs.some((x) => x.needs_hours && x.id === b.id))),
    one && el('p', { class: 'note' }, [j.vessel_name, j.component_name].join(' › ')),
    full?.returned && el('div', { class: 'told back', id: 'complete-returned' }, svg('back', 14), returnedText(full.returned)),
    el('div', { class: 'grid2' }, field(t('complete.on'), el('input', { type: 'date', id: 'done-on', value: w.on, max: S.today, oninput: set('on') }), { need: true, bad: bad('done_on') }), one ? j.needs_hours && hoursField(j, t('complete.hours')) : field(t('complete.by'), el('input', { id: 'done-by', value: w.by, maxlength: 60, oninput: set('by') }))),
    !one && el('ul', { class: 'lines' }, w.jobs.map((x) => el('li', { key: x.id }, rankDot(x.rank), el('div', { class: 'main' }, el('span', { class: 'line' }, x.name), el('span', { class: 'note line' }, `${x.vessel_name} › ${x.component_name}`)), x.needs_hours && hoursField(x, t('complete.hours')), el('span', { class: 'note' }, x.flags.approval && t('complete.ask'))))),
    d?.checklist.length > 0 && el('fieldset', { class: 'ticks' }, el('legend', {}, t('def.checklist'), ` ${comma(d.checklist.filter((_, i) => w.checks[i]).length)}/${comma(d.checklist.length)}`), d.checklist.map((x, i) => el('label', {}, el('input', { type: 'checkbox', checked: !!w.checks[i], onchange: (e) => { w.checks[i] = e.target.checked; touch() } }), el('span', {}, x)))),
    field(t('complete.memo'), el('textarea', { id: 'memo', rows: 3, maxlength: 4000, value: w.memo, oninput: set('memo') }), { wide: 'wide' }),
    full?.history?.some((x) => x.memo) && el('details', { class: 'past-memos' }, el('summary', {}, t('complete.past_memos')), full.history.filter((x) => x.memo).slice(0, 5).map((x) => el('button', { type: 'button', onclick: () => { w.memo = x.memo; touch(); byId('memo').focus() } }, el('span', { class: 'num note' }, date(x.done_on)), el('span', {}, x.memo)))),
    one && el('div', { class: 'grid3' }, field(t('complete.condition'), select(w.condition, [['', t('complete.same')], ...['good', 'fair', 'bad'].map((k) => [k, t(`condition.${k}`)])], (v) => { w.condition = v; touch() }, { id: 'condition' })), field(t('complete.by'), el('input', { id: 'done-by', value: w.by, maxlength: 60, oninput: set('by') })), field(t('complete.cost'), el('input', { id: 'done-cost', inputmode: 'decimal', maxlength: 15, value: w.cost, placeholder: d?.cost ? comma(d.cost) : '', oninput: set('cost') }), { bad: Number.isNaN(toNumber(w.cost)) ? t('error.number') : bad('cost') })),
    one && el('div', { class: 'files' }, w.files.map((f, i) => el('div', {}, svg('clip', 13), el('span', { class: 'line' }, f.name), el('span', { class: 'note' }, fileSize(f.size)), icoBtn('x', t('files.delete', { name: f.name }), () => { w.files.splice(i, 1); draw() }))), el('div', { class: 'files-add' }, btn([svg('clip', 13), t('files.add')], () => pickFiles(add), 'small', { id: 'complete-files' }), el('span', { class: 'hint' }, t('files.drop')))))
}
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches
async function saveComplete(w) {
  const one = w.jobs.length === 1, cost = toNumber(w.cost)
  if (Number.isNaN(cost) || w.jobs.some((j) => j.needs_hours && Number.isNaN(toNumber(w.hours[j.id])))) return showBad(w)
  const rows = w.jobs.map((j) => ({ id: j.id, done_on: w.on, memo: w.memo.trim(), by: w.by.trim(), ...(j.needs_hours && { done_hours: toNumber(w.hours[j.id]) }), ...(one && { condition: w.condition, cost, checks: Array.from({ length: j.checklist }, (_, i) => !!w.checks[i]) }) }))
  const out = await run(async () => {
    const saved = await call('complete', { rows })
    if (!saved.saved) return saved
    w.dirty = false
    closeWindow(w)
    U.leaving = new Set(saved.saved.filter((x) => x.approval === 'none' && !x.late_entry).map((x) => x.job))
    draw()
    if (U.leaving.size && !calm()) await new Promise((r) => setTimeout(r, 400))
    return saved
  }, 'complete')
  setTimeout(() => { if (U.leaving) { U.leaving = null; draw() } }, 1500)
  if (!out) return
  if (out.bad) { w.bad = out.bad; return showBad(w) }
  w.jobs.forEach((j) => U.picked.delete(j.id))
  draw()
  const [x] = out.saved
  const said = !one ? t('complete.saved_n', { n: out.saved.length }) : x.approval === 'wait' ? t('complete.asked') : x.next?.due && !x.late_entry ? t('complete.done', { on: date(x.next.due) }) : t('complete.done_plain')
  if (w.files.length && !(await addFiles('completion', x.completion, w.files))) return
  say(said)
}

// ---------- another date ----------
WINDOWS.move = (w) => {
  const one = w.jobs.length === 1, j = w.jobs[0], told = (one && ask('move.preview', { id: j.id })) || {}
  const byHours = one && (told.by_hours ?? (j.due_hours != null && j.intervals.every((i) => i.kind === 'hours')))
  const max = S.settings.max_moves, nth = told.nth ?? j.moves + 1, full = max != null && (one ? nth > max : w.jobs.some((x) => x.moves >= max))
  const stop = one && (j.move === 'wait' ? 'bad.move_waiting' : j.due == null && j.due_hours == null ? 'bad.no_due' : null)
  w.to ??= ''
  w.reason ??= ''
  const set = (k) => (e) => { w[k] = e.target.value; w.dirty = true; w.bad = null; draw() }, to = byHours ? toNumber(w.to) : w.to, busy = U.busy.has('move.ask')
  const save = async () => {
    const out = await change('move.ask', { rows: w.jobs.map((x) => ({ id: x.id, ...(byHours ? { hours: to } : { on: to }), reason: w.reason.trim() })) }, 'move.ask')
    if (!out) return
    if (out.bad) { w.bad = out.bad; return showBad(w) }
    w.dirty = false
    w.jobs.forEach((x) => U.picked.delete(x.id))
    closeWindow(w)
    say(t(out.moved?.some((m) => m.state === 'wait') ? 'move.asked' : 'move.moved'))
  }
  return dialog({ id: 'move', title: t('move.title'), width: 400, foot: [el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), btn([busy && spin(), t(S.settings.approve_moves ? 'move.ask' : 'move.save')], save, 'accent', { id: 'move-save', disabled: busy || full || !!stop || !to || !w.reason.trim() })] },
    badList(w, (b) => one && ['on', 'hours', 'reason'].includes(b.field)),
    el('div', {}, one ? [el('p', {}, j.name), el('p', { class: 'note' }, t('move.now', { on: byHours ? hours(told.from_hours ?? j.due_hours) : date(told.from_on ?? j.due) || t('due.none') }))] : el('ul', { class: 'lines' }, w.jobs.map((x) => el('li', { key: x.id }, rankDot(x.rank), el('div', { class: 'main' }, el('span', { class: 'line' }, x.name), el('span', { class: 'note line' }, `${x.vessel_name} › ${x.component_name}`)), el('span', { class: max != null && x.moves >= max ? 'bad' : 'note' }, max != null && x.moves >= max ? t('order.full') : date(x.due)))))),
    field(t(byHours ? 'move.new_hours' : 'move.new_date'), byHours ? el('input', { id: 'move-to', inputmode: 'decimal', maxlength: 12, value: w.to, oninput: set('to') }) : el('input', { type: 'date', id: 'move-to', min: S.today, value: w.to, oninput: set('to') }), { need: true, bad: Number.isNaN(to) ? t('error.number') : one ? badOf(w, byHours ? 'hours' : 'on') : null }),
    field(t('move.reason'), el('textarea', { id: 'move-reason', rows: 2, maxlength: 500, value: w.reason, oninput: set('reason') }), { need: true, wide: 'wide', bad: one ? badOf(w, 'reason') : null }),
    stop ? el('p', { class: 'bad' }, t(stop)) : full ? el('p', { class: 'bad' }, t('move.full', { max })) : one && el('p', { class: 'note' }, max == null ? t('move.nth', { n: nth }) : t('move.nth_max', { n: nth, max })))
}

// ---------- a finished job ----------
WINDOWS.completion = (w) => {
  const c = ask('completion.get', { id: w.id }), title = t('completion.title')
  if (!c && !w.draft) return dialog({ id: 'completion', title, width: 520 }, loading())
  const take = (x) => ({ rev: x.rev, done_on: x.done_on, done_hours: String(x.done_hours ?? ''), memo: x.memo, condition: x.condition, by: x.by, cost: String(x.cost ?? '') })
  const d = w.draft, now = c ?? w.last
  w.last = now
  const set = (k) => (e) => { d[k] = e.target.value; w.dirty = true; w.bad = null; draw() }
  const number = (k) => (Number.isNaN(toNumber(d[k])) ? t('error.number') : badOf(w, k))
  const save = async (force) => {
    if (['done_hours', 'cost'].some((k) => Number.isNaN(toNumber(d[k])))) return
    const set = Object.fromEntries(Object.entries(changesOf(w)).map(([k, v]) => [k, k === 'done_hours' || k === 'cost' ? toNumber(v) : v]))
    if (await saveDraft(w, 'completion.edit', { id: w.id, set }, force === true)) { w.draft = null; say(t('act.saved')); draw() }
  }
  const undo = async () => {
    if (!(await confirmAsk(t('completion.undo'), t('completion.undo_body'), t('completion.undo'), true))) return
    if (await commit('completion.undo', { id: w.id })) say(t('completion.undone'))
  }
  const foot = d ? [el('span', { class: 'gap' }), btn(t('act.cancel'), () => { Object.assign(w, { draft: null, dirty: false, bad: null, conflict: null }); draw() }), !w.gone && btn([U.busy.has('completion.edit') && spin(), t('act.save')], save, 'accent', { id: 'completion-save', disabled: !w.dirty || U.busy.has('completion.edit') })]
    : [now.latest && btn(t('completion.undo'), undo, 'danger', { id: 'completion-undo', disabled: U.busy.has(`completion.undo${w.id}`) }), el('span', { class: 'gap' }), btn([svg('pen', 13), t('act.edit')], () => { openDraft(w, take(now)); w.focused = false; draw() }, '', { id: 'completion-edit' }), btn(t('act.close'), closeTop, 'accent')]
  return dialog({ id: 'completion', title, width: 520, foot },
    d && trouble(w, { read: async () => take(await call('completion.get', { id: w.id })), save, fields: Object.keys(d) }),
    el('div', {}, el('button', { class: 'name', type: 'button', onclick: () => { if (!w.dirty) { closeWindow(w); openJob(now.job) } } }, now.name), el('p', { class: 'note' }, `${now.vessel_name} › ${now.component_name}`)),
    now.approval !== 'none' && el('div', { class: `told ${now.approval}` }, svg({ wait: 'clock', ok: 'check', back: 'back' }[now.approval], 14), el('span', {}, now.approval === 'back' ? t('completion.approval_back') : `${t('completion.approval')} · ${t(`completion.approval_${now.approval}`)}`, now.decided_by && ` · ${now.decided_by}`, now.back_reason && el('p', {}, now.back_reason))),
    d ? [el('div', { class: 'grid3' },
        field(t('col.done_on'), el('input', { type: 'date', id: 'c-on', max: S.today, value: d.done_on, disabled: !now.latest, oninput: set('done_on') }), { bad: badOf(w, 'done_on') }),
        now.done_hours != null && field(t('col.done_hours'), el('input', { id: 'c-hours', inputmode: 'decimal', maxlength: 12, value: d.done_hours, disabled: !now.latest, oninput: set('done_hours') }), { bad: number('done_hours') }),
        field(t('col.by'), el('input', { id: 'c-by', maxlength: 60, value: d.by, oninput: set('by') }), { bad: badOf(w, 'by') }),
        field(t('col.condition'), select(d.condition, [['', t('complete.same')], ...['good', 'fair', 'bad'].map((k) => [k, t(`condition.${k}`)])], (v) => { d.condition = v; w.dirty = true; draw() }, { id: 'c-condition' })),
        field(t('col.cost'), el('input', { id: 'c-cost', inputmode: 'decimal', maxlength: 15, value: d.cost, oninput: set('cost') }), { bad: number('cost') })),
      !now.latest && el('p', { class: 'hint' }, t('completion.latest_only')),
      field(t('col.memo'), el('textarea', { id: 'c-memo', rows: 4, maxlength: 4000, value: d.memo, oninput: set('memo') }), { wide: 'wide', bad: badOf(w, 'memo') })]
      : [el('dl', { class: 'fact-list three' }, fact(t('col.done_on'), dateLong(now.done_on)), fact(t('completion.due'), now.due_on && [date(now.due_on), now.late > 0 && el('span', { class: 'late' }, ` ${t('history.late', { n: now.late })}`)]), fact(t('col.by'), now.by), now.due_hours != null && fact(t('col.due_hours'), hours(now.due_hours)), now.done_hours != null && fact(t('col.done_hours'), hours(now.done_hours)), fact(t('col.condition'), now.condition && t(`condition.${now.condition}`)), fact(t('col.cost'), now.cost != null && money(now.cost))),
        now.late_entry && el('p', { class: 'hint' }, t('complete.late_entry')),
        now.memo && el('div', {}, el('h3', {}, t('col.memo')), el('p', { class: 'text' }, now.memo)),
        now.check_list?.length > 0 && el('div', {}, el('h3', {}, t('def.checklist'), el('span', { class: 'note num' }, `${comma(now.check_list.filter((x) => x.ok).length)}/${comma(now.check_list.length)}`)), el('ul', { class: 'was-checked' }, now.check_list.map((x) => el('li', { class: x.ok ? 'ok' : '' }, el('span', { class: 'box', role: 'img', 'aria-label': t(x.ok ? 'card.on' : 'card.off') }, x.ok && svg('check', 12)), el('span', {}, x.text)))))],
    el('div', {}, el('h3', {}, t('files.title')), fileList('completion', w.id, now.files_list ?? [])))
}

// The first screen, which is also "new project": the goal, and the draft the AI made of it.
const formOf = (f) => ({ goal: f?.goal ?? '', start: f?.start || S.today, due: f?.due ?? '', people: f?.people ?? '', name: f?.name ?? '' })
function setForm(key, value) { U.form[key] = value; U.typed = true }

function drawFirst() {
  put('view', S.draft ? draftView() : goalView())
}

// ---------- the goal ----------
function goalView() {
  const f = U.form, job = jobOf('plan'), busy = job?.state === 'running', failed = job?.state === 'failed'
  const box = (key, props, tag) => liveBox({ id: key === 'goal' ? 'goal' : 'goal-' + key, disabled: busy, ...props }, f[key], (v) => setForm(key, v), tag)
  const open = U.moreForm
  return h('div', { id: 'first' },
    h('h1', {}, t('plan.title')),
    h('p', { class: 'lead' }, t('plan.lead')),
    h('div', { class: 'composer' },
      box('goal', { rows: 4, maxlength: LIMITS.goal, placeholder: t('plan.goal_hint'), 'aria-label': t('plan.goal'), 'data-scroll': 'goal',
        onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !midLetter(e)) startPlan() } }, 'textarea'),
      h('div', { class: 'pair' },
        field(t('plan.due'), box('due', { type: 'date' })),
        field(t('plan.people'), box('people', { maxlength: LIMITS.people, placeholder: t('plan.people_hint') }), { cls: 'wide' })),
      h('button', { type: 'button', class: 'folder', id: 'goal-more', 'aria-expanded': String(open), onclick: () => { U.moreForm = !open; paint('view') } }, svg(open ? 'down' : 'right', 15), h('span', {}, t('plan.more'))),
      open && h('div', { class: 'pair' },
        field(t('plan.start'), box('start', { type: 'date' })),
        field(t('plan.name'), box('name', { maxlength: LIMITS.project, placeholder: t('plan.name_hint') }), { cls: 'wide' })),
      failed && h('div', { class: 'broken' }, failedLine(job), icoBtn('x', t('common.close'), () => run(() => call('job.close')), { id: 'job-close' })),
      busy ? working(t('plan.working'), t('plan.working_hint'), 'plan-stop') : h('div', { class: 'acts' },
        sentLine('plan.sent'), h('span', { class: 'gap' }),
        btn(t('plan.empty'), startEmpty, 'quiet', { id: 'plan-empty' }),
        btn([svg('ai', 15), t(failed ? 'plan.again' : 'plan.go')], startPlan, 'accent', { id: 'plan-go' }))),
    !busy && h('div', { class: 'tries', role: 'group', 'aria-label': t('plan.try') },
      h('span', { class: 'hint' }, t('plan.try')),
      S.tries.map((x) => h('button', { type: 'button', class: 'pill', id: 'try-' + x.key, onclick: () => fillTry(x) }, x.name))),
    !S.sample && !busy && h('p', { class: 'ask' }, h('span', {}, t('sample.question')), ' ', link(t('sample.load'), loadSample, { id: 'sample-load' })))
}
function fillTry(x) {
  const was = { ...U.form }, typed = was.goal.trim() && !S.tries.some((y) => y.goal === was.goal)
  U.form = formOf(x)
  U.typed = true
  paint('view')
  // What was typed is not lost to a press.
  if (typed) say(x.name, { act: [t('common.undo'), () => { U.form = was; paint('view') }], ms: 8000 })
}
function missing(id, key) {
  sayError(key)
  byId(id)?.setAttribute('aria-invalid', 'true')
  byId(id)?.focus()
}
const sentForm = () => { const f = U.form; return { goal: f.goal.trim(), start: f.start || S.today, due: f.due || null, people: f.people.trim(), name: f.name.trim() } }
function startPlan() {
  if (!U.form.goal.trim()) return missing('goal', 'error.goal_needed')
  const f = sentForm()
  return run(() => call('plan.start', f))
}
async function startEmpty() {
  const f = sentForm()
  if (!f.name && !f.goal) {
    U.moreForm = true
    paint('view')
    return whenDrawn(() => missing('goal-name', 'error.name_needed'))
  }
  const made = await run(async () => {
    const r = await call('project.add', f)
    await call('look', { tab: 'board' })
    begun()
    return r
  }, t('plan.started'))
  if (made && jobOf('plan')?.state === 'failed') inLine(() => call('job.close')).then(load, console.error)
}
/** The next project starts from an empty form. */
function begun() {
  U.fresh = false
  U.form = formOf(null)
  U.typed = true
  U.moreForm = false
}
const loadSample = () => run(async () => { const r = await call('sample.load'); U.fresh = false; return r })

// ---------- the draft ----------
let draftWant = [], draftBusy = null
const gone = () => new Error('error.gone')
const draftTask = (d, no) => { const x = d.tasks.find((y) => y.no === no); if (!x) throw gone(); return x }
/**
 * `change` is made on the draft shown here, and again on the draft as it is right before it is kept: the assistant may have changed
 * it since. What is changed while one is on its way goes with the next one, and only the last answer is shown.
 */
function changeDraft(change) {
  try { if (!S.draft) throw gone(); change(S.draft) } catch (e) { sayError(e); paint('view'); return Promise.resolve(false) }
  draftWant.push(change)
  return draftBusy ??= (async () => {
    try {
      while (draftWant.length) {
        const back = await inLine(async () => {
          const d = (await call('state')).draft
          if (!d) throw gone()
          for (const c of draftWant.splice(0)) c(d)
          return call('draft.save', { name: d.name, tasks: d.tasks.map(({ no, title, label, person, days, before, checks }) => ({ no, title, label, person, days, before, checks })) })
        })
        if (!draftWant.length) S.draft = back
      }
      draftBusy = null
      paint('view')
      return true
    } catch (e) {
      draftBusy = null
      draftWant = []
      sayError(e)
      await load()
      return false
    }
  })()
}
/** The box that was left a moment ago is kept first. */
const settled = async (work) => { document.activeElement?.leave?.(); if (draftBusy && !await draftBusy) return null; return work() }

function draftView() {
  const d = S.draft, job = jobOf('revise') ?? jobOf('plan'), busy = job?.state === 'running'
  const names = new Map(d.tasks.map((x, i) => [x.no, i + 1]))
  const labels = [...new Set(d.tasks.map((x) => x.label).filter(Boolean))]
  const to = d.finish && d.due ? latest([d.finish, d.due]) : d.finish ?? d.due ?? d.start, all = Math.max(1, between(d.start, to) + 1)
  return h('section', { id: 'draft', 'aria-labelledby': 'draft-title' },
    h('header', { class: 'drafthead' },
      h('h1', { id: 'draft-title', tabindex: '-1' }, t('draft.title')),
      h('p', { class: 'lead' }, t('draft.lead')),
      h('div', { class: 'pair' },
        field(t('draft.name'), commitBox({ id: 'draft-name', disabled: busy, maxlength: LIMITS.project }, d.name, (v) => changeDraft((now) => { now.name = v.trim() })), { cls: 'wide' }),
        h('div', { class: 'ends' }, d.finish && h('b', {}, t('draft.finish', { day: dayText(d.finish) })), d.gap != null && gapChip(d.gap)))),
    h('div', { class: 'drafts', inert: busy },
      h('div', { class: 'drow heads', 'aria-hidden': 'true' }, h('span'), ...['task', 'label', 'person', 'days', 'before', 'dates'].map((k) => h('span', {}, t('draft.' + k))), h('span')),
      d.tasks.map((x, i) => draftRow(d, x, i, names, all)),
      h('datalist', { id: 'draft-labels' }, labels.map((v) => h('option', { value: v })))),
    btn([svg('plus', 14), t('draft.add')], addDraftTask, 'quiet small', { id: 'draft-add', disabled: busy || d.tasks.length >= 200 }),
    h('div', { class: 'sayit' },
      job?.state === 'failed' && h('div', { class: 'broken' }, failedLine(job), icoBtn('x', t('common.close'), () => run(() => call('job.close')), { id: 'job-close' })),
      busy ? working(t(job.kind === 'plan' ? 'plan.working' : 'draft.fixing'), null, job.kind === 'plan' ? 'plan-stop' : 'draft-stop') : [
        field(t('draft.say'), h('div', { class: 'oneline' },
          liveBox({ id: 'draft-say', maxlength: LIMITS.say, placeholder: t('draft.say_hint'), onkeydown: (e) => { if (e.key === 'Enter' && !midLetter(e)) { e.preventDefault(); reviseDraft() } } }, U.say, (v) => { U.say = v }),
          btn(job?.state === 'failed' ? t('plan.again') : t('draft.fix'), reviseDraft, '', { id: 'draft-fix' }),
          d.canBack && btn([svg('undo', 14), t('draft.back')], () => settled(() => run(() => call('draft.back'))), 'quiet', { id: 'draft-back' }))),
        sentLine('plan.sent')]),
    h('footer', { class: 'acts' },
      btn(t('draft.discard'), discardDraft, 'quiet', { id: 'draft-discard' }), h('span', { class: 'gap' }),
      btn(t('draft.start'), startDraft, 'accent', { id: 'draft-start', disabled: busy })))
}
const gapChip = (gap) => chip(gap > 0 ? 'alert' : 'check', gapText(gap), gap > 0 ? 'late' : 'quiet')
function draftRow(d, x, i, names, all) {
  const set = (key) => (v) => changeDraft((now) => { draftTask(now, x.no)[key] = v })
  const title = x.title || t('draft.new_task'), open = !!U.checks[x.no]
  const about = (key) => `${t('draft.' + key)}, ${title}`
  const behind = x.before.map((n) => names.get(n)).filter(Boolean).sort((a, b) => a - b)
  const people = d.people.includes(x.person) || !x.person ? d.people : [...d.people, x.person]
  const left = x.start ? between(d.start, x.start) / all * 100 : 0, wide = x.start ? (between(x.start, x.due) + 1) / all * 100 : 0
  return h('div', { class: 'drow', 'data-id': x.no },
    h('span', { class: 'n num' }, i + 1),
    h('div', { class: 'dtitle' },
      growing(commitBox({ id: `d${x.no}-title`, rows: 1, maxlength: LIMITS.title, 'aria-label': about('task') }, x.title, (v) => { if (v.trim()) set('title')(v.trim()); else paint('view') }, 'textarea')),
      h('button', { type: 'button', class: 'folder small', id: `d${x.no}-checks`, 'aria-expanded': String(open), onclick: () => { U.checks[x.no] = !open; paint('view') } }, svg(open ? 'down' : 'right', 13), h('span', {}, t('draft.checks', { n: x.checks.length }))),
      open && growing(commitBox({ id: `d${x.no}-list`, rows: 2, lines: true, 'aria-label': about('task') + ', ' + t('task.checks'), placeholder: t('draft.checks_hint') }, x.checks.join('\n'), (v) => set('checks')(linesOf(v)), 'textarea'))),
    named('label', commitBox({ id: `d${x.no}-label`, maxlength: LIMITS.label, list: 'draft-labels', 'aria-label': about('label') }, x.label, (v) => set('label')(v.trim()))),
    named('person', select(x.person, [['', t('common.nobody')], ...people.map((n) => [n, n])], (v) => set('person')(v || null), { id: `d${x.no}-person`, 'aria-label': about('person') })),
    named('days', commitBox({ id: `d${x.no}-days`, type: 'number', min: 1, max: 20, class: 'num', 'aria-label': about('days') }, x.days, (v) => { const n = Math.round(Number(v)); if (n) set('days')(Math.max(1, Math.min(20, n))); else paint('view') })),
    named('before', h('button', { type: 'button', class: 'pickbox', id: `d${x.no}-before`, 'aria-haspopup': 'menu', 'aria-label': about('before'), title: behind.join(', ') || null, onclick: (e) => pickBefore(e.currentTarget, d, x) }, h('span', { class: 'num' }, behind.join(', ') || t('common.none')))),
    h('div', { class: 'dbar' }, h('span', { class: 'hint num' }, x.start ? spanText(x.start, x.due) : ''), h('span', { class: 'track', 'aria-hidden': 'true' }, h('i', { style: `left:${left}%;width:${wide}%` }))),
    icoBtn('x', t('draft.drop', { title }), () => dropDraftTask(x), { id: `d${x.no}-drop` }))
}
/** The name of a cell, seen only where the column heads are not. */
const named = (key, control) => h('div', { class: 'cell' }, h('span', { class: 'cellname', 'aria-hidden': 'true' }, t('draft.' + key)), control)
function pickBefore(anchor, d, x) {
  const items = d.tasks.map((y, i) => ({ do: y.no, text: `${i + 1}. ${y.title}`, on: x.before.includes(y.no), y })).filter((it) => it.y !== x && it.do)
  if (!items.length) return
  openMenu(anchor, t('draft.before'), items, (on) => {
    // The draft may have been read again while the menu was open.
    const now = S.draft?.tasks.find((y) => y.no === x.no)
    if (!now || JSON.stringify([...on].sort()) === JSON.stringify([...now.before].sort())) return
    changeDraft((d) => { draftTask(d, x.no).before = on })
  })
}
async function addDraftTask() {
  if (!await changeDraft((d) => { d.tasks.push({ no: 0, title: t('draft.new_task'), label: '', person: null, days: 1, before: [], checks: [] }) })) return
  whenDrawn(() => { const box = byId(`d${S.draft?.tasks.at(-1)?.no}-title`); box?.focus(); box?.select() })
}
async function dropDraftTask(x) {
  await settled(async () => {
    let was
    if (!await changeDraft((d) => { draftTask(d, x.no); was = structuredClone(d.tasks); d.tasks = d.tasks.filter((y) => y.no !== x.no) })) return
    const left = structuredClone(S.draft.tasks)
    say(t('draft.drop', { title: x.title }), { act: [t('common.undo'), () => changeDraft((d) => putBack(d, x.no, was, left))], ms: 8000 })
  })
}
/** Puts only the dropped task back: `was` are the tasks before it was dropped, `left` the ones after. The rest stays as it is now. */
function putBack(d, no, was, left) {
  // A task added since may have got its number.
  if (d.tasks.some((y) => y.no === no)) throw new Error('error.undo_gone')
  const at = was.findIndex((y) => y.no === no), prev = was.slice(0, at).reverse().find((y) => d.tasks.some((z) => z.no === y.no))
  for (const y of d.tasks) {
    const old = was.find((z) => z.no === y.no)?.before
    if (!old?.includes(no)) continue
    const untouched = JSON.stringify(y.before) === JSON.stringify(left.find((z) => z.no === y.no)?.before)
    y.before = untouched ? [...old] : [...new Set([...y.before, no])]
  }
  d.tasks.splice(prev ? d.tasks.findIndex((z) => z.no === prev.no) + 1 : 0, 0, structuredClone(was[at]))
}
function reviseDraft() {
  if (!U.say.trim()) return missing('draft-say', 'error.say_needed')
  const said = U.say.trim()
  return settled(() => run(() => call('draft.revise', { say: said })))
}
async function discardDraft() {
  if (!await confirmAsk(t('draft.discard_ask'), t('draft.discard_body'), t('draft.discard'), true)) return
  await settled(() => run(async () => { const r = await call('draft.discard'); U.checks = {}; U.say = ''; return r }))
  whenDrawn(() => byId('goal')?.focus({ preventScroll: true }))
}
function startDraft() {
  return settled(() => run(async () => {
    const r = await call('draft.start')
    begun()
    U.checks = {}
    U.say = ''
    return r
  }, t('plan.started')))
}

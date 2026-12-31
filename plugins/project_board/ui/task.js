// One task, at the side: every box is kept when it is left.
let taskFrom = null
function openTask(id) {
  if (!taskOf(id)) return
  // What was opened from inside the panel does not change the way back.
  if (U.task == null) taskFrom = clicked ?? spot(document.activeElement)
  U.task = taskOf(id).id
  U.naming = null
  paint('task', 'view')
  whenDrawn(() => { const body = byId('task-body'); if (body) body.scrollTop = 0; byId('task').focus({ preventScroll: true }) })
}
function closeTask() {
  document.activeElement?.leave?.()
  const id = U.task
  U.task = U.naming = null
  paint('task', 'view')
  whenDrawn(() => (document.querySelector(`[data-bar="${id}"]`) ?? document.querySelector(`[data-open="${id}"]`) ?? (taskFrom && document.querySelector(taskFrom)))?.focus({ preventScroll: true }))
}
painters.task = () => {
  const root = byId('task'), task = U.task != null && !inFresh() ? taskOf(U.task) : null
  root.hidden = !task
  document.body.classList.toggle('with-task', !!task)
  byId('app').inert = !!U.dialog || (!!task && narrow.matches)
  root.inert = !!U.dialog
  if (!task) return root.replaceChildren()
  root.setAttribute('role', 'dialog')
  root.setAttribute('aria-label', t('task.panel'))
  root.replaceChildren(
    h('header', {}, h('span', { class: 'hint' }, t('task.panel')), markChip(task, true), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), closeTask, { id: 'task-close' })),
    h('div', { id: 'task-body', 'data-scroll': 'task' }, taskBody(task)),
    h('footer', { class: 'acts' }, btn([svg(task.done ? 'undo' : 'check', 15), t(task.done ? 'board.reopen' : 'board.finish')], () => finishTask(task), task.done ? '' : 'accent', { id: 'task-finish' }), h('span', { class: 'gap' }),
      btn([svg('archive', 15), t('board.archive')], () => archiveTask(task), 'quiet', { id: 'task-archive' })))
}
function setTask(task, patch, said = t('task.saved')) { return run(() => call('task.set', { id: task.id, ...patch }), said) }

function taskBody(task) {
  const p = S.project, others = p.tasks.filter((k) => k.id !== task.id && !task.before.some((id) => same(id, k.id)))
  const chain = (id, more) => { const k = taskOf(id); return k && h('li', { 'data-id': id }, h('button', { type: 'button', class: 'line', 'data-chain': id, onclick: () => openTask(id) }, svg(k.done ? 'check' : 'link', 14), h('span', {}, k.title)), more?.(k)) }
  return [
    growing(commitBox({ id: 'task-title', class: 'titlebox', rows: 1, maxlength: LIMITS.title, 'aria-label': t('task.title') }, task.title, (v) => setTask(task, { title: v.replace(/\s*\n\s*/g, ' ').trim() }), 'textarea')),
    task.to && (task.to !== task.due || (task.start && task.from !== task.start)) && h('p', { class: 'hint withicon' }, svg('clock', 13), h('span', {}, t('task.expected', { start: dayText(task.from), due: dayText(task.to) }))),
    h('div', { class: 'boxes' },
      field(t('task.stage'), select(task.stage, p.stages.map((x) => [x.id, x.name]), (v) => moveTask(task, stageOf(v)), { id: 'task-stage' })),
      picker('person', task, p.people, t('common.nobody'), t('task.new_person'), LIMITS.person),
      picker('label', task, p.labels, t('common.no_label'), t('task.new_label'), LIMITS.label),
      task.done && field(t('task.done_on'), dateBox({ id: 'task-done', max: S.today }, task.doneOn, (v) => setTask(task, { doneOn: v ?? S.today }))),
      field(t('task.start'), dateBox({ id: 'task-start' }, task.start, (v) => setTask(task, { start: v }, t('time.moved')))),
      field(t('task.due'), dateBox({ id: 'task-due' }, task.due, (v) => setTask(task, v ? { due: v } : { start: null, due: null }, t('time.moved')))),
      task.due && h('p', { class: 'span whole' }, h('span', { class: 'hint' }, t('task.span')), ' ', h('b', {}, daysText(task.days)), h('span', { class: 'gap' }), link(t('task.clear_dates'), () => setTask(task, { start: null, due: null }, t('time.moved')), { id: 'task-clear-dates' }))),
    h('div', { class: 'field' }, h('label', { for: 'task-before' }, t('task.before')),
      task.before.length > 0 && h('ul', { class: 'chain' }, task.before.map((id) => chain(id, (k) => icoBtn('x', t('task.before_drop', { title: k.title }), () => setTask(task, { before: task.before.filter((b) => !same(b, id)) }), { 'data-before-drop': id })))),
      select('', [['', t('task.before_add')], ...others.map((k) => [k.id, k.title])], (v) => { const k = taskOf(v); if (k) setTask(task, { before: [...task.before, k.id] }) }, { id: 'task-before' })),
    task.after.length > 0 && h('div', { class: 'field' }, h('span', { class: 'fieldname' }, t('task.after')), h('ul', { class: 'chain' }, task.after.map((id) => chain(id)))),
    checkList(task),
    !task.done && field(t('task.blocked'), commitBox({ id: 'task-blocked', maxlength: LIMITS.blocked, placeholder: t('task.blocked_hint') }, task.blocked, (v) => setTask(task, { blocked: v.trim() || null }))),
    field(t('task.note'), growing(commitBox({ id: 'task-note', rows: 4, lines: true, maxlength: LIMITS.note }, task.note, (v) => setTask(task, { note: v }), 'textarea'))),
  ]
}
/** Choosing a person or a label. The last choice turns the list into a box for a new name. */
function picker(kind, task, list, none, fresh, max) {
  const id = 'task-' + kind, name = t('task.' + kind)
  const stop = () => { U.naming = null; paint('task') }
  if (U.naming !== kind) {
    return field(name, select(task[kind], [['', none], ...list.map((x) => [x.id, x.name]), ['new', fresh]], (v) => {
      if (v !== 'new') return setTask(task, { [kind]: find(list, v)?.id ?? null })
      U.naming = kind
      paint('task')
      whenDrawn(() => byId(id + '-new')?.focus())
    }, { id }))
  }
  const box = commitBox({ id: id + '-new', maxlength: max, placeholder: fresh }, '', (v) => {
    U.naming = null
    const text = v.trim(), there = list.find((x) => x.name === text)
    if (!text) return paint('task')
    const project = S.project.id
    run(async () => call('task.set', { id: task.id, [kind]: there?.id ?? (await call(kind + '.add', { project, name: text })).ids[0] }), t('task.saved'))
  })
  box.addEventListener('blur', () => { if (!drawing && box.isConnected && U.naming === kind && !box.value) stop() })
  box.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !midLetter(e)) { e.stopPropagation(); box.value = ''; box.kept = ''; stop() } })
  return field(fresh, box)
}
function checkList(task) {
  const all = task.checks, done = all.filter((c) => c.done).length
  const change = (method, args, said = null) => run(() => call(method, args), said)
  const add = (texts) => change('check.add', { task: task.id, texts }, t('task.saved'))
  return h('div', { class: 'field' },
    h('div', { class: 'fieldrow' }, h('label', { for: 'check-new' }, t('task.checks')), all.length > 0 && [meter(done / all.length * 100), h('span', { class: 'hint num' }, checkText(task))]),
    all.length > 0 && h('ul', { class: 'checks' }, all.map((c, i) => h('li', { class: c.done ? 'done' : '', 'data-id': c.id },
      h('input', { type: 'checkbox', id: 'check-' + c.id, checked: c.done, 'aria-label': c.text, onchange: (e) => change('check.set', { id: c.id, done: e.target.checked }) }),
      growing(commitBox({ id: 'check-text-' + c.id, rows: 1, maxlength: LIMITS.check, 'aria-label': t('task.checks') + ', ' + c.text }, c.text, (v) => (v.trim() ? change('check.set', { id: c.id, text: v.replace(/\s*\n\s*/g, ' ').trim() }, t('task.saved')) : paint('task')), 'textarea')),
      h('span', { class: 'tools' },
        icoBtn('up', t('task.check_up', { text: c.text }), () => change('check.move', { id: c.id, by: -1 }), { 'data-check-up': c.id, disabled: i === 0 }),
        icoBtn('down', t('task.check_down', { text: c.text }), () => change('check.move', { id: c.id, by: 1 }), { 'data-check-down': c.id, disabled: i === all.length - 1 }),
        icoBtn('x', t('task.check_drop', { text: c.text }), () => change('check.delete', { id: c.id }, t('task.saved')), { 'data-check-drop': c.id }))))),
    commitBox({ id: 'check-new', maxlength: LIMITS.check, placeholder: t('task.check_add'), title: t('task.check_hint'), onpaste: onLines(add) }, '', (v) => { if (v.trim()) add([v.trim()]) }),
    h('span', { class: 'hint' }, t('task.check_hint')))
}

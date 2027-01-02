// Windows over the page: adding a task, the project, people and labels, stages, days off and the archive.
const mayDrop = () => confirmAsk(t('common.leave_ask'), t('common.leave_body'), t('common.close'), true)

const DIALOGS = {
  add: { title: () => t('head.add_task'), start: () => ({ title: '', person: null, start: '', due: '' }), body: addBody, first: 'add-title', typed: (d) => !!d.v.title.trim() },
  edit: { title: () => t('project.edit'), start: () => { const p = S.project; return { name: p.name, goal: p.goal ?? '', start: p.start ?? '', due: p.due ?? '' } }, body: editBody, first: 'edit-name', typed: (d) => JSON.stringify(d.v) !== d.was },
  people: { title: () => t('head.people'), start: () => ({ name: '', role: '', label: '' }), body: peopleBody, first: 'person-new', typed: (d) => !!(d.v.name.trim() || d.v.role.trim() || d.v.label.trim()) },
  stage: { title: (d) => t(d.stage ? 'stage.rename' : 'stage.add'), start: (d) => ({ name: d.stage?.name ?? '' }), body: stageBody, first: 'stage-name', typed: (d) => JSON.stringify(d.v) !== d.was },
  'stage-delete': { title: (d) => t('stage.delete_ask', { name: d.stage.name }), start: (d) => ({ to: S.project.stages.find((x) => x.id !== d.stage.id).id }), body: stageDeleteBody, first: 'stage-to' },
  rest: { title: () => t('rest.title'), start: () => ({}), body: restBody, first: 'rest-1' },
  archive: { title: () => t('archive.title'), start: () => ({}), body: archiveBody, first: 'dialog-close' },
}
function openDialog(kind, more = {}) {
  const d = { kind, back: clicked ?? spot(document.activeElement), ...more }
  d.v = DIALOGS[kind].start(d)
  d.was = JSON.stringify(d.v)
  U.dialog = d
  paint('shade', 'task')
  whenDrawn(() => { const box = byId(DIALOGS[kind].first); (box && !box.disabled ? box : byId('dialog-close'))?.focus({ preventScroll: true }) })
}
/** `ask`: something typed and not kept is asked about first. */
async function closeDialog(ask = true) {
  const d = U.dialog
  if (!d) return
  document.activeElement?.leave?.()
  if (ask && DIALOGS[d.kind].typed?.(d) && !await mayDrop()) return
  if (U.dialog !== d) return
  U.dialog = null
  paint('shade', 'task')
  whenDrawn(() => (d.back && document.querySelector(d.back) || byId('add-task') || byId('goal'))?.focus({ preventScroll: true }))
}
painters.shade = () => {
  const d = U.dialog, root = byId('shade')
  root.hidden = !d
  if (!d) return root.replaceChildren()
  root.replaceChildren(h('div', { id: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'dialog-title' },
    h('header', {}, h('h2', { id: 'dialog-title' }, DIALOGS[d.kind].title(d)), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => closeDialog(), { id: 'dialog-close' })),
    h('div', { class: 'dialogbody', 'data-scroll': 'dialog' }, DIALOGS[d.kind].body(d))))
}
byId('shade').addEventListener('pointerdown', (e) => { if (e.target === byId('shade')) closeDialog() })
const setV = (key) => (v) => { U.dialog.v[key] = v }
/** Enter in a box that has its own button. */
const onEnter = (work) => (e) => { if (e.key === 'Enter' && !midLetter(e)) { e.preventDefault(); work() } }
const form = (work, ...children) => h('form', { class: 'form', novalidate: true, onsubmit: (e) => { e.preventDefault(); work() } }, children)
const submit = (text, id) => h('div', { class: 'acts' }, h('span', { class: 'gap' }), btn(t('common.cancel'), () => closeDialog(), 'quiet'), h('button', { type: 'submit', class: 'btn accent', id }, text))

// ---------- a task ----------
function addBody(d) {
  const p = S.project, v = d.v
  return form(() => (v.title.trim() ? addTasks([v.title.trim()]) : missing('add-title', 'error.title_needed')),
    field(t('task.title'), titleBox({ id: 'add-title' }, v.title, setV('title'), addTasks)),
    h('div', { class: 'boxes' },
      field(t('task.person'), select(v.person, [['', t('common.nobody')], ...p.people.map((x) => [x.id, x.name])], (id) => { v.person = personOf(id)?.id ?? null }, { id: 'add-person' })),
      field(t('task.start'), liveBox({ type: 'date', id: 'add-start' }, v.start, setV('start'))),
      field(t('task.due'), liveBox({ type: 'date', id: 'add-due' }, v.due, setV('due')))),
    h('div', { class: 'acts' }, h('span', { class: 'gap' }), h('button', { type: 'submit', class: 'btn accent', id: 'add-save' }, t('common.add'))))
}
/** The window stays for the next one, with the same person and days. */
async function addTasks(titles) {
  const d = U.dialog
  if (d.busy) return
  d.busy = true
  const sent = { project: S.project.id, rows: titles.map((title) => ({ title, person: d.v.person, start: d.v.start || null, due: d.v.due || null })) }
  const r = await run(() => call('task.add', sent), t('board.added', { n: titles.length }))
  d.busy = false
  if (!r || U.dialog !== d) return
  d.v.title = ''
  paint('shade')
  whenDrawn(() => { const box = byId('add-title'); if (box) { box.value = ''; box.focus() } })
}

// ---------- the project ----------
function editBody(d) {
  const v = d.v
  return form(async () => {
    if (!v.name.trim()) return missing('edit-name', 'error.name_needed')
    const sent = { id: S.project.id, name: v.name.trim(), goal: v.goal.trim(), ...(v.start && { start: v.start }), due: v.due || null }
    const r = await run(() => call('project.set', sent), t('task.saved'))
    if (r) closeDialog(false)
  },
  field(t('project.name'), liveBox({ id: 'edit-name', maxlength: LIMITS.project }, v.name, setV('name'))),
  h('div', { class: 'boxes' },
    field(t('project.start'), liveBox({ type: 'date', id: 'edit-start' }, v.start, setV('start'))),
    field(t('project.due'), liveBox({ type: 'date', id: 'edit-due' }, v.due, setV('due')))),
  field(t('project.goal'), liveBox({ id: 'edit-goal', rows: 4, maxlength: LIMITS.goal, 'data-scroll': 'edit-goal' }, v.goal, setV('goal'), 'textarea')),
  submit(t('common.save'), 'edit-save'))
}

// ---------- people and labels ----------
function peopleBody(d) {
  const p = S.project, v = d.v, colors = t('project.colors').split('|')
  const set = (method, id, key) => (text) => (text.trim() || key === 'role' ? run(() => call(method, { id, [key]: text.trim() }), t('task.saved')) : paint('shade'))
  const add = (keys, method, args, back) => async () => {
    if (!v[keys[0]].trim()) return missing(back, 'error.name_needed')
    const sent = { project: p.id, ...args() }
    const r = await run(() => call(method, sent), t('task.saved'))
    if (!r) return
    for (const k of keys) v[k] = ''
    paint('shade')
    whenDrawn(() => { const box = byId(back); if (box) { box.value = ''; box.focus() } })
  }
  const addPerson = add(['name', 'role'], 'person.add', () => ({ name: v.name.trim(), role: v.role.trim() }), 'person-new')
  const addLabel = add(['label'], 'label.add', () => ({ name: v.label.trim() }), 'label-new')
  const drop = (method, x, title, body) => async () => {
    if (await confirmAsk(title, x.count ? t(body, { n: x.count }) : '', t('common.delete'), true)) await run(() => call(method, { id: x.id }), t('task.saved'))
  }
  return [
    h('h3', {}, t('project.people')),
    h('ul', { class: 'editrows' }, p.people.map((x) => h('li', { class: 'personrow', 'data-id': x.id },
      commitBox({ id: 'person-' + x.id, maxlength: LIMITS.person, 'aria-label': t('project.person_name') }, x.name, set('person.set', x.id, 'name')),
      commitBox({ id: 'role-' + x.id, maxlength: LIMITS.role, 'aria-label': `${t('project.role')}, ${x.name}`, placeholder: t('project.role') }, x.role, set('person.set', x.id, 'role')),
      icoBtn('trash', t('project.delete_person', { name: x.name }), drop('person.delete', x, t('project.delete_person', { name: x.name }), 'project.person_body'), { 'data-drop-person': x.id }))),
    h('li', { class: 'personrow' },
      liveBox({ id: 'person-new', maxlength: LIMITS.person, 'aria-label': t('project.add_person'), placeholder: t('project.person_name'), onkeydown: onEnter(addPerson) }, v.name, setV('name')),
      liveBox({ id: 'role-new', maxlength: LIMITS.role, 'aria-label': `${t('project.add_person')}, ${t('project.role')}`, placeholder: t('project.role'), onkeydown: onEnter(addPerson) }, v.role, setV('role')),
      icoBtn('plus', t('project.add_person'), once(addPerson), { id: 'person-add', class: 'icon boxed' }))),
    h('h3', {}, t('project.labels')),
    h('ul', { class: 'editrows' }, p.labels.map((x) => h('li', { class: 'labelrow', 'data-id': x.id },
      h('span', { class: 'swatch', 'data-c': x.color, 'aria-hidden': 'true' }),
      select(x.color, colors.map((c, i) => [i, c]), (c) => run(() => call('label.set', { id: x.id, color: Number(c) }), t('task.saved')), { id: 'color-' + x.id, 'aria-label': t('project.color', { name: x.name }) }),
      commitBox({ id: 'label-' + x.id, maxlength: LIMITS.label, 'aria-label': t('project.label_name') }, x.name, set('label.set', x.id, 'name')),
      icoBtn('trash', t('project.delete_label', { name: x.name }), drop('label.delete', x, t('project.delete_label', { name: x.name }), 'project.label_body'), { 'data-drop-label': x.id }))),
    h('li', { class: 'labelrow new' },
      liveBox({ id: 'label-new', maxlength: LIMITS.label, 'aria-label': t('project.add_label'), placeholder: t('project.label_name'), onkeydown: onEnter(addLabel) }, v.label, setV('label')),
      icoBtn('plus', t('project.add_label'), once(addLabel), { id: 'label-add', class: 'icon boxed' }))),
  ]
}

// ---------- stages ----------
function stageBody(d) {
  return form(async () => {
    const name = d.v.name.trim()
    if (!name) return missing('stage-name', 'error.name_needed')
    const [method, sent] = d.stage ? ['stage.set', { id: d.stage.id, name }] : ['stage.add', { project: S.project.id, name, after: d.after.id }]
    const r = await run(() => call(method, sent), t('task.saved'))
    if (r) closeDialog(false)
  },
  field(t('stage.name'), liveBox({ id: 'stage-name', maxlength: LIMITS.stage }, d.v.name, setV('name'))),
  submit(t(d.stage ? 'common.save' : 'common.add'), 'stage-save'))
}
function stageDeleteBody(d) {
  return form(async () => {
    const sent = { id: d.stage.id, to: stageOf(d.v.to)?.id }
    const r = await run(() => call('stage.delete', sent), t('stage.deleted'))
    if (r) closeDialog(false)
  },
  field(t('stage.delete_to'), select(d.v.to, S.project.stages.filter((x) => x.id !== d.stage.id).map((x) => [x.id, x.name]), setV('to'), { id: 'stage-to' })),
  submit(t('stage.delete'), 'stage-delete-go'))
}

// ---------- days off ----------
function restBody() {
  return [h('p', { class: 'hint' }, t('rest.lead')),
    h('div', { class: 'week' }, [1, 2, 3, 4, 5, 6, 0].map((n) => h('label', {},
      h('input', { type: 'checkbox', id: 'rest-' + n, checked: S.off.includes(n), onchange: (e) => {
        const off = e.target.checked ? [...S.off, n] : S.off.filter((x) => x !== n)
        run(() => call('rest.set', { off: off.sort() }), t('task.saved'))
      } }), h('span', {}, weekdayName(n)))))]
}

// ---------- the archive ----------
function archiveBody() {
  const p = S.project, list = p.archived
  if (!list.length) return h('p', { class: 'dim' }, t('archive.empty'))
  return [
    h('ul', { class: 'archived' }, list.map((x) => h('li', { 'data-id': x.id },
      h('span', { class: 'words' }, h('span', {}, x.title), x.on && h('span', { class: 'hint' }, t('archive.on', { day: dayText(x.on) }))),
      btn(t('archive.restore'), () => run(() => call('task.restore', { ids: [x.id] }), t('archive.restored')), 'small', { 'data-restore': x.id }),
      btn(t('archive.delete'), async () => {
        if (await confirmAsk(t('archive.delete_ask', { title: x.title }), t('archive.forever'), t('archive.delete'), true)) await run(() => call('task.delete', { ids: [x.id] }), t('archive.deleted'))
      }, 'small danger', { 'data-forever': x.id })))),
    h('div', { class: 'acts' }, h('span', { class: 'gap' }), btn(t('archive.clear'), async () => {
      if (await confirmAsk(t('archive.clear_ask', { n: list.length }), t('archive.forever'), t('archive.clear'), true)) await run(() => call('archive.empty', { project: p.id }), t('archive.deleted'))
    }, 'danger', { id: 'archive-clear' }))]
}

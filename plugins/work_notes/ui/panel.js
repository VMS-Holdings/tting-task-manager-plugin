// The note that is open at the side.
/** `note` as it is saved; `edit` while the writing is being changed; `lit` the lines of the source to show. */
let N = null
const narrow = matchMedia('(max-width: 999px)')
narrow.addEventListener('change', () => drawInert())
function drawInert() {
  document.body.classList.toggle('paneled', !!N)
  byId('app').inert = !!P || (!!N && narrow.matches)
  byId('panel').inert = !!P
}

/** `gone`: the note was removed while something is still being written here. */
const panelOf = (id, note) => ({ id, note, edit: null, source: false, lit: [], hit: null, busy: 0, chain: Promise.resolve(), adding: null, theirs: null, back: null, gone: false })
async function openNote(id, at = {}) {
  if (N?.id !== id) {
    const back = document.activeElement?.dataset.id
    if (!await leavePanel()) return
    let note
    try { note = await call('note.get', { id }) } catch (e) { sayError(e); return load() }
    N = Object.assign(panelOf(id, note), { back })
  }
  pointAt(at)
  drawInert()
  drawPanel(true)
  drawMain()
  const root = byId('panel')
  if (N.hit != null || at.task) root.querySelector(at.task ? `[data-item="${at.task}"]` : '.hit')?.scrollIntoView({ block: 'center' })
  showLit(root)
  root.querySelector('.sheet').focus({ preventScroll: true })
}
/** What to show in the note: a line of it, a line by its words, a line of its source, or a task. */
function pointAt({ line, text, source: from, task }) {
  const lines = N.note.body.split('\n')
  N.hit = line >= 0 ? line : text ? lines.findIndex((x) => bare(x) === text) : null
  if (N.hit === -1) N.hit = null
  if (from && N.note.source) { N.source = true; N.lit = [N.note.source.split('\n').findIndex((x) => x.trim().replace(/\s+/g, ' ') === from) + 1] }
  if (task) freshen({ tasks: [task] })
}
async function newNote() {
  if (!await leavePanel()) return
  N = panelOf(null, { id: null, title: '', kind: 'memo', date: S.today, people: [], tags: [], summary: '', body: '', links: [], source: null, items: [], trashed_on: null })
  N.back = 'blank'
  beginEdit()
  drawInert()
  drawPanel(true)
  drawMain()
  byId('note-title').focus()
}
/** Asks before writing that is not saved is lost. False: the panel stays. */
async function leavePanel() {
  const n = N
  if (!n) return true
  if (n.asking) return false
  if (byId('panel').contains(document.activeElement)) document.activeElement.blur()
  const body = n.edit && n.edit.box.value !== n.edit.seen, task = n.adding?.text.trim()
  if (body || task) {
    n.asking = true
    const go = await confirmAsk(t('panel.leave_title'), [body && t('panel.leave_body'), task].filter(Boolean).join('\n'), t('panel.leave'), true)
    n.asking = false
    if (!go) { (body ? n.edit?.box : byId('panel-new-text'))?.focus(); return false }
  }
  await n.chain
  if (N === n) N = null
  return true
}
async function closePanel() {
  const back = N?.back
  if (!await leavePanel()) return
  shutPanel()
  if (back === 'blank') (C.blank.offsetParent ? C.blank : C.closed).focus()
  else if (back) focusKey(back)
}
function shutPanel() {
  N = null
  put('panel')
  drawInert()
  drawMain()
}

// ---------- saving ----------
/** One change after another: two at once would make a new note twice. */
function inTurn(work) {
  const n = N
  n.busy++
  n.chain = n.chain.then(() => work(n)).catch(sayError).then(() => { n.busy-- }).then(load)
  return n.chain
}
const bareNote = ({ title, kind, date, people, tags, summary, body }) => ({ title, kind, date, people, tags, summary, body })
async function create(n) {
  const r = await call('note.add', { note: bareNote(n.note) })
  n.id = n.note.id = r.id
  freshen({ notes: [r.id] })
  return r
}
function change(set, seen) {
  Object.assign(N.note, set)
  return inTurn(async (n) => {
    if (n.id) await saveFields('note.update', n.id, set, seen)
    else if (n.note.title.trim() || n.note.body.trim()) await create(n)
  })
}
function beginEdit() {
  const { el, box: text } = writer(N.note.body, { id: 'body-text', label: t('field.body'), onsave: () => saveBody() })
  N.edit = { el, box: text, seen: N.note.body, alert: h('div', { role: 'alert' }) }
  N.theirs = null
  N.hit = null
}
async function cancelEdit() {
  const n = N
  if (n.edit.box.value !== n.edit.seen && !await confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true)) return n.edit?.box.focus()
  if (N === n && n.edit) endEdit()
}
function endEdit() {
  N.edit = null
  N.theirs = null
  drawPanel(true)
  byId('edit-body')?.focus()
}
/** The body was written elsewhere while its box is open here. What the person has typed stays, and they are told at once. */
function followBody(n) {
  const { edit, note } = n
  if (!edit || n.saving) return
  if (note.body === edit.seen && !n.theirs) return
  if (note.body !== edit.seen && edit.box.value === edit.seen) edit.box.value = note.body
  if (note.body === edit.seen) n.theirs = null
  else if (edit.box.value === note.body) {
    edit.seen = edit.box.dataset.was = note.body
    n.theirs = null
    grow(edit.box)
  } else n.theirs = { body: note.body, open: !!n.theirs?.open }
  drawTheirs(n)
}
/** In a place of its own beside the box, so that it does not wait until the typing is over. */
function drawTheirs(n) {
  const { theirs } = n
  fill(n.edit.alert, theirs && h('div', { class: 'note tall' }, h('div', {}, h('b', {}, t('panel.changed_title')), h('p', {}, t('panel.changed_body'))),
    h('div', { class: 'line' }, btn(t('panel.keep_mine'), () => saveBody(true), 'small', { id: 'keep-mine' }), btn(t('panel.see_theirs'), () => { theirs.open = !theirs.open; drawTheirs(n); byId('see-theirs').focus() }, 'small', { id: 'see-theirs', 'aria-expanded': theirs.open })), theirs.open && bodyView(theirs.body)))
}
/** `over`: the person has been told of the other writing and puts theirs in its place. A still newer one is told again. */
function saveBody(over = false) {
  if (!N.edit || N.saving) return
  const { box: text } = N.edit, seen = over && N.theirs ? N.theirs.body : N.edit.seen
  N.saving = true
  return inTurn(async (n) => {
    try {
      const body = text.value
      let moved = 0
      if (!n.id) {
        const was = n.note.body
        n.note.body = body
        if (n.note.title.trim() || body.trim()) try { ({ moved } = await create(n)) } catch (e) { n.note.body = was; throw e }
      } else if (body !== seen) {
        const r = await call('note.update', { id: n.id, set: { body }, seen: { body: seen } })
        if (r.conflict) { n.theirs = { body: r.body, open: !!n.theirs?.open }; drawTheirs(n); if (N === n) byId('keep-mine')?.focus(); return }
        ({ moved } = r)
        Object.assign(n.note, r.note)
      }
      if (N === n) { if (text.value === body) endEdit(); else n.edit.seen = n.note.body }
      if (n.id) say(moved ? t('panel.moved', { n: moved }) : t('panel.saved'))
    } finally { n.saving = false }
  })
}
const trashNote = () => once('trash', async () => {
  const id = N.id
  if (!id) return closePanel()
  if (!await leavePanel()) return
  await call('note.trash', { ids: [id] })
  shutPanel()
  await load()
  undoable(t('panel.trashed'), () => run(async () => { await call('note.restore', { ids: [id] }); freshen({ notes: [id] }) }))
})

// ---------- what is seen ----------
function drawPanel(force) {
  if (!N) return put('panel')
  if (force === true) leaveLine('panel')
  const { note, edit } = N, fixed = !!note.trashed_on
  const row = (key, control) => h('div', { class: 'prop', 'data-id': 'prop-' + key }, h('span', { class: 'name' }, t('field.' + key)), h('div', { class: 'control' }, control))
  paint('panel', drawPanel, [h('aside', { class: 'sheet', tabindex: -1, role: narrow.matches ? 'dialog' : 'complementary', 'aria-label': `${t('panel.note')}: ${titleOf(note)}` },
    h('header', {}, icoBtn('x', t('panel.close'), closePanel, { id: 'panel-close' }), h('span', { class: 'gap' }),
      N.id && !fixed && [btn([svg('copy', 15), t('panel.copy')], () => once('copy', async () => { await N.chain; await toClipboard((await call('note.copy', { id: N.id })).text) }), 'small quiet', { id: 'copy-note' }), btn([svg('trash', 15), t('panel.delete')], trashNote, 'small quiet', { id: 'trash-note' })]),
    h('div', { class: 'scroll' },
      fixed && h('div', { class: 'note calm' }, h('span', {}, t('panel.in_trash')), btn(t('trash.restore'), () => restoreNotes([N.id]), 'small')),
      fixed ? h('h2', { class: 'title', id: 'note-title' }, titleOf(note))
        : lineBox(note.title, { id: 'note-title', class: 'title', label: t('field.title'), max: 60, placeholder: t('list.untitled'), onsave: (title, was) => change({ title }, { title: was }) }),
      h('div', { class: 'props' },
        row('kind', fixed ? badge('kind', note.kind) : pick('kind', note.kind, (kind, was) => change({ kind }, { kind: was }), 'p-kind')),
        row('date', fixed ? h('span', { class: 'value num' }, day(note.date, true)) : inPlace('date', note.date, { label: t('field.date'), needed: true, key: 'p-date', cls: 'num', onsave: (date, was) => change({ date }, { date: was }) })),
        (!fixed || note.people.length > 0) && row('people', fixed ? note.people.map((x) => h('span', { class: 'person' }, x)) : names('people', note.people, (people, was) => change({ people }, { people: was }), 'p-people')),
        (!fixed || note.tags.length > 0) && row('tags', fixed ? note.tags.map(tagMark) : names('tags', note.tags, (tags, was) => change({ tags }, { tags: was }), 'p-tags')),
        (!fixed || note.summary) && row('summary', fixed ? h('span', { class: 'value' }, note.summary) : lineBox(note.summary, { 'data-id': 'p-summary', class: 'summary', label: t('field.summary'), max: 100, placeholder: '-', onsave: (summary, was) => change({ summary }, { summary: was }) }))),
      h('section', {}, h('div', { class: 'line' }, h('h3', {}, t('field.body')), h('span', { class: 'gap' }), !edit && !fixed && note.body.trim() && btn([svg('edit', 14), t('panel.edit')], startEdit, 'small quiet', { id: 'edit-body' })),
        edit ? editing() : note.body.trim() ? bodyView(note.body, { links: note.links, hit: N.hit, onpick: note.source ? (n) => { N.source = true; N.lit = note.links[n]; drawPanel(true); showLit(byId('panel')) } : null })
          : h('div', { class: 'line' }, h('p', { class: 'hint' }, t('panel.no_body')), !fixed && btn(t('panel.edit'), startEdit, 'small', { id: 'edit-body' }))),
      (note.items.length > 0 || !fixed) && h('section', {}, h('div', { class: 'line' }, h('h3', {}, t('field.tasks')), note.items.length > 0 && h('span', { class: 'hint num' }, `${note.items.filter((x) => x.status === 'done').length}/${note.items.length}`)),
        note.items.map((x) => fixed ? h('div', { class: 'dotask ' + x.status }, badge('status', x.status), h('span', { class: 'what' }, x.text)) : panelTask(x)), !fixed && (N.adding ? panelAdd() : btn([svg('plus', 15), t('list.add_task')], () => { N.adding = { text: '', owner: '', due: null }; drawPanel(true); byId('panel-new-text')?.focus() }, 'small quiet', { id: 'panel-add-task' }))),
      note.source && h('section', {}, btn([t(N.source ? 'panel.hide_source' : 'panel.show_source'), svg('chevron', 14)], () => { N.source = !N.source; N.lit = []; drawPanel(true) }, 'small quiet show', { id: 'show-source', 'aria-expanded': String(N.source) }), N.source && sourceView(note.source, N.lit))))], force === true)
}
const startEdit = () => { beginEdit(); drawPanel(true); N.edit.box.focus() }
function editing() {
  return h('div', { class: 'editing' }, N.edit.el, N.edit.alert,
    h('div', { class: 'bar' }, h('span', { class: 'gap' }), N.id && btn(t('panel.cancel'), cancelEdit, 'small quiet', { id: 'body-cancel' }), btn(t('panel.save'), () => saveBody(), 'small accent', { id: 'body-save' })))
}
const panelTask = (x) => h('div', { class: `dotask ${x.status}${freshOf('t' + x.id)}`, 'data-item': x.id, 'data-id': 'row-t' + x.id },
  doneBox(x, (status, was) => setTask(x.id, { status }, { status: was }), 'pd' + x.id),
  h('button', { type: 'button', class: 'open', 'data-id': 'pt' + x.id, onclick: () => openTask({ ...x, note: null }) }, x.text),
  h('div', { class: 'of' }, pick('status', x.status, (status, was) => setTask(x.id, { status }, { status: was }), 'ps' + x.id),
    inPlace('owner', x.owner, { label: t('field.owner'), empty: t('field.owner'), key: 'po' + x.id, onsave: (v, was) => setTask(x.id, { owner: v ?? '' }, { owner: was ?? '' }) }),
    inPlace('date', x.due, { label: t('field.due'), empty: t('field.due'), key: 'pe' + x.id, cls: 'num', onsave: (v, was) => setTask(x.id, { due: v }, { due: was }) }), dueMark(x)))
function panelAdd() {
  const x = N.adding
  const shut = () => leaveTask(x, 'panel-new-text', () => { if (N?.adding !== x) return; N.adding = null; drawPanel(true); byId('panel-add-task')?.focus() })
  const save = () => {
    if (!x.text.trim()) { say(t('bad.text'), { error: true }); return byId('panel-new-text').focus() }
    const next = N.adding = { text: '', owner: '', due: null }
    const show = () => { drawPanel(true); byId('panel-new-text')?.focus() }
    show()
    inTurn(async (n) => {
      try {
        if (!n.id) await create(n)
        freshen({ tasks: (await call('task.add', { items: [{ ...x, text: x.text.trim(), note_id: n.id }] })).ids })
      } catch (e) {
        if (N === n && n.adding === next && !next.text) { n.adding = x; show() }
        throw e
      }
    })
  }
  return h('form', { class: 'add', onsubmit: (e) => { e.preventDefault(); save() }, onkeydown: (e) => { if (e.key === 'Escape' && !e.isComposing) { e.stopPropagation(); shut() } else if (e.key === 'Enter' && e.isComposing) e.preventDefault() } }, taskFields(x, 'panel-new'),
    h('button', { type: 'submit', class: 'btn accent small' }, t('panel.save')), icoBtn('x', t('panel.cancel'), shut))
}

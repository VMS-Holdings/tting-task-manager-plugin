// What was made of the writing, to look over before it is saved.
let source = null
const touched = () => { U.preview.touched = true; drawSave(); keepDraft() }
function usePreview(p) {
  source = null
  if (p && !p.notes.length && !p.loose.length) {
    U.boxError = t('made.none')
    U.open = true
    p = null
    U.preview = null
    keepDraft(0)
  }
  U.preview = p
}

/** The mark on a value that may be wrong. It says why, and goes when the person says it is right. */
function doubt(reason, settle) {
  if (!reason) return null
  const clear = () => { settle(); root.remove(); touched() }
  const why = h('span', { class: 'why', hidden: true }, t('check.' + reason), link(t('check.ok'), clear))
  const mark = h('button', { type: 'button', class: 'doubt', 'aria-expanded': 'false', onclick: (e) => { e.stopPropagation(); why.hidden = !why.hidden; mark.setAttribute('aria-expanded', String(!why.hidden)) } }, t('check.mark'))
  const root = h('span', { class: 'doubts', onclick: (e) => e.stopPropagation() }, mark, why)
  root.settle = () => { if (root.isConnected) { settle(); root.remove() } }
  return root
}

function drawPreview() {
  const p = U.preview
  byId('preview').hidden = !p && !U.reading
  if (U.reading) return put('preview', h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  if (!p) return put('preview')
  const notes = p.notes.length, tasks = p.notes.reduce((n, x) => n + x.tasks.length, p.loose.length)
  put('preview',
    h('header', {}, h('h2', { tabindex: -1 }, t(notes && tasks ? 'made.both' : notes ? 'made.notes' : 'made.tasks', { notes, tasks })), p.by === 'model' && h('p', { class: 'hint' }, t('made.check'))),
    p.by === 'rules' && h('div', { class: 'note' }, h('span', {}, t('made.no_ai')), btn(t('made.with_ai'), readAgain, 'small', { id: 'with-ai' })),
    p.same && h('div', { class: 'note calm' }, h('span', {}, t('made.same')), link(titleOf(p.same), () => openNote(p.same.id))),
    p.notes.map(madeCard),
    p.loose.length > 0 && looseCard(p),
    leftOut(p),
    h('div', { class: 'savebar' },
      btn(t('made.drop'), dropAll, 'quiet', { id: 'drop-all' }), btn(t('made.back'), backToText, 'quiet', { id: 'back' }), btn(t('made.again'), readAgain, 'quiet', { id: 'again' }),
      h('span', { class: 'gap' }), btn('', saveAll, 'accent', { id: 'save' })))
  growAll(byId('preview'))
  if (source) showSource(source.at, source.lines)
  drawSave()
}

function chosen() {
  const p = U.preview
  const task = ({ text, owner, due }) => ({ text: text.trim(), owner: owner ?? '', due: due || null })
  const real = (list) => list.map(task).filter((x) => x.text)
  const notes = p.notes.filter((n) => n.on).map(({ title, kind, date, people, tags, summary, body, links, tasks }) => ({ title, kind, date, people, tags, summary, body, links, tasks: real(tasks) }))
  const tasks = p.loose_on ? real(p.loose) : []
  return { notes, tasks, count: notes.reduce((n, x) => n + x.tasks.length, tasks.length) }
}
function drawSave() {
  const b = byId('save')
  if (!b) return
  const p = U.preview, { notes, count } = chosen()
  const all = p.notes.every((n) => n.on) && (p.loose_on || !p.loose.length)
  const say = all ? 'made.save_all' : notes.length && count ? 'made.save_both' : notes.length ? 'made.save_notes' : 'made.save_tasks'
  b.replaceChildren(...(U.saving ? [spin()] : []), t(say, { notes: notes.length, tasks: count }))
  b.disabled = U.saving || !(notes.length + count)
}

// ---------- one note ----------
function madeCard(n, at) {
  const set = (key) => (v) => { n[key] = v; touched() }
  const marks = { title: doubt(n.checks.title, () => delete n.checks.title), date: doubt(n.checks.date, () => delete n.checks.date), summary: doubt(n.checks.summary, () => delete n.checks.summary) }
  const typed = (key) => (v) => { n[key] = v; marks[key]?.settle(); touched() }
  const el = h('article', { class: 'made' + (n.on ? '' : ' off'), 'data-made': at },
    h('div', { class: 'top' },
      h('input', { type: 'checkbox', checked: n.on, 'aria-label': t('made.take'), onchange: (e) => { n.on = e.target.checked; el.classList.toggle('off', !n.on); touched() } }),
      pick('kind', n.kind, (v) => { n.kind = v; touched(); redraw('.pick select') }),
      inPlace('date', n.date, { label: t('field.date'), needed: true, onsave: typed('date') }), marks.date,
      h('span', { class: 'gap' }), sourceButton(at)),
    h('div', { class: 'in' },
      h('div', { class: 'titleline' }, lineBox(n.title, { label: t('field.title'), max: 60, class: 'title', placeholder: t('list.untitled'), ontype: typed('title') }), marks.title),
      h('div', { class: 'titleline' }, lineBox(n.summary, { label: t('field.summary'), max: 100, class: 'summary', placeholder: t('field.summary'), ontype: typed('summary') }), marks.summary),
      h('div', { class: 'who' }, h('div', { class: 'whose' }, svg('users', 15), names('people', n.people, set('people'))), h('div', { class: 'whose' }, svg('tag', 15), names('tags', n.tags, set('tags')))),
      madeBody(n, at),
      n.tasks.length > 0 && h('div', { class: 'tasks' }, h('h3', {}, t('field.tasks')), n.tasks.map((x) => madeTask(x, n.tasks, at)))))
  const redraw = (focus) => { const next = madeCard(n, at); el.replaceWith(next); growAll(next); if (source?.at === at) showSource(at, source.lines); next.querySelector(focus)?.focus() }
  return el
}
function madeBody(n, at) {
  const root = h('div', { class: 'madebody' })
  const read = () => {
    fill(root, n.body.trim() && bodyView(n.body, { links: n.links, onpick: (i) => showSource(at, n.links[i]), extra: (i) => doubt(n.checks.body[i], () => delete n.checks.body[i]) }),
      btn([svg('edit', 14), t('made.edit_body')], write, 'small quiet edit'))
  }
  const write = () => {
    const { body, links } = n, checks = n.checks.body
    const { el, box: text } = writer(body, { label: t('field.body'), onsave: () => read(), ontype: (v) => {
      const from = sameLines(body, v)
      n.body = v
      n.links = from.map((i) => links[i] ?? [])
      n.checks.body = Object.fromEntries(from.flatMap((i, now) => checks[i] ? [[now, checks[i]]] : []))
      touched()
    } })
    fill(root, el, btn(t('made.edit_done'), () => { read(); root.querySelector('.edit').focus() }, 'small'))
    grow(text)
    text.focus()
  }
  read()
  return root
}
/** A task that was found. `list` is where it is taken out of, `at` the card it stands in. */
function madeTask(x, list, at) {
  const mark = doubt(x.check, () => { x.check = null })
  const typed = (key) => (v) => { x[key] = v; mark?.settle(); touched() }
  return h('div', { class: 'maketask', onclick: (e) => { if (!e.target.closest('button') && x.lines?.length) showSource(at, x.lines) } },
    lineBox(x.text, { label: t('field.text'), max: 80, ontype: typed('text') }),
    h('span', { class: 'of' }, inPlace('owner', x.owner, { label: t('field.owner'), empty: t('field.owner'), onsave: typed('owner') }), inPlace('date', x.due, { label: t('field.due'), empty: t('field.due'), onsave: typed('due') }), mark),
    icoBtn('x', t('made.drop_task'), () => { list.splice(list.indexOf(x), 1); touched(); drawPreview() }))
}
const looseCard = (p) => {
  const el = h('article', { class: 'made' + (p.loose_on ? '' : ' off'), 'data-made': 'loose' },
    h('div', { class: 'top' }, h('input', { type: 'checkbox', checked: p.loose_on, 'aria-label': t('made.take_loose'), onchange: (e) => { p.loose_on = e.target.checked; el.classList.toggle('off', !p.loose_on); touched() } }),
      h('h3', {}, t(p.notes.length ? 'made.loose' : 'field.tasks')), h('span', { class: 'gap' }), sourceButton('loose')),
    h('div', { class: 'in' }, h('div', { class: 'tasks' }, p.loose.map((x) => madeTask(x, p.loose, 'loose')))))
  return el
}

// ---------- where it came from ----------
const sourceButton = (at) => btn(t('made.show_source'), () => source?.at === at ? hideSource() : showSource(at, []), 'small quiet show', { 'aria-expanded': 'false' })
function hideSource() {
  source = null
  const root = byId('preview')
  root.querySelector('.source')?.remove()
  root.querySelector('.made.wide')?.classList.remove('wide')
  root.querySelectorAll('.show').forEach((b) => { b.textContent = t('made.show_source'); b.setAttribute('aria-expanded', 'false') })
}
function showSource(at, lines) {
  hideSource()
  const card = byId('preview').querySelector(`[data-made="${at}"]`)
  if (!card) return
  source = { at, lines }
  card.classList.add('wide')
  card.append(sourceView(U.preview.text, lines))
  const b = card.querySelector('.show')
  b.textContent = t('made.hide_source')
  b.setAttribute('aria-expanded', 'true')
  growAll(card)
  showLit(card)
}

// ---------- what was left out ----------
function leftOut(p) {
  const text = p.text.split('\n')
  const row = (list, x, line, why) => h('li', {}, h('span', { class: 'what' }, text[line - 1]), why && h('span', { class: 'why' }, why), p.notes.length > 0 && link(t('made.put_in'), () => putIn(list, x, line)))
  const part = (title, rows) => rows.length > 0 && h('div', { class: 'left' }, h('h3', {}, title), h('ul', {}, rows))
  return [part(t('made.missed'), p.missed.map((x) => row(p.missed, x, x))), part(t('made.ignored'), p.ignored.map((x) => row(p.ignored, x, x.line, t('reason.' + x.reason))))]
}
function putIn(list, x, line) {
  const p = U.preview
  const into = (n) => {
    const lines = n.body.trim() ? n.body.replace(/\s+$/, '').split('\n') : []
    const links = lines.map((_, i) => n.links[i] ?? [])
    if (lines.length && !/^(# |- |\d+\. |> |---$)/.test(lines.at(-1))) { lines.push(''); links.push([]) }
    n.body = [...lines, p.text.split('\n')[line - 1].trim()].join('\n')
    n.links = [...links, [line]]
    list.splice(list.indexOf(x), 1)
    touched()
    drawPreview()
    say(t('made.put_done'))
  }
  if (p.notes.length === 1) return into(p.notes[0])
  openPop(t('made.put_where'), h('div', { class: 'choices' }, p.notes.map((n, i) => h('button', { type: 'button', class: 'choice', 'data-first': i === 0, onclick: () => { shutPop(); into(n) } }, badge('kind', n.kind), h('span', {}, titleOf(n))))))
}

// ---------- the end of it ----------
async function readAgain() {
  if (U.preview.touched && !await confirmAsk(t('made.again_title'), t('made.again_body'), t('made.again'))) return
  box.value = U.preview.text
  readText()
}
async function backToText() {
  if (U.preview.touched && !await confirmAsk(t('made.back_title'), t('made.again_body'), t('made.back'))) return
  if (!box.value.trim()) box.value = U.preview.text
  U.preview = null
  U.open = true
  drawWriting()
  keepDraft(0)
  box.focus()
}
async function dropAll() {
  if (!await confirmAsk(t('made.drop_title'), t('made.drop_body'), t('made.drop'), true)) return
  U.preview = null
  U.open = false
  setText('')
  drawWriting()
  keepDraft(0)
}
async function saveAll() {
  const { notes, tasks, count } = chosen()
  if (U.saving || !(notes.length + count)) return
  const kept = { text: box.value, preview: structuredClone(U.preview) }
  U.saving = true
  drawSave()
  clearTimeout(keepTimer)
  try {
    const r = await call('save', { text: U.preview.text, notes, tasks })
    U.preview = null
    U.open = false
    setText('')
    drawPreview()
    await showNew({ notes: r.note_ids, tasks: r.task_ids })
    const n = { notes: r.note_ids.length, tasks: r.task_ids.length }
    undoable(t(n.notes && n.tasks ? 'made.saved_both' : n.notes ? 'made.saved_notes' : 'made.saved_tasks', n), () => undoSave(r.batch, kept))
  } catch (e) { sayError(e) }
  U.saving = false
  drawSave()
}
async function undoSave(batch, kept) {
  if (U.reading) return
  // Something may have been written since: it stays under what comes back.
  const now = box.value.trim()
  const text = now && now !== kept.text.trim() ? `${kept.text}\n\n${now}` : kept.text
  try {
    await call('undo', { batch, draft: { text, preview: kept.preview } })
    usePreview(kept.preview)
    setText(text)
    await load()
    drawWriting()
    byId('preview').scrollIntoView({ block: 'start' })
  } catch (e) { sayError(e) }
}

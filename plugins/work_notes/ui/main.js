// What is read from the plugin, and the messages of the app.
let turn = 0
function draw() {
  drawBanner()
  drawFirst()
  drawFinder()
  drawComposer()
  drawNames()
  drawMain()
  drawPanel()
}
const showing = () => !!S && (S.sample.notes + S.sample.tasks > 0)
function drawBanner() {
  put('banner', showing() && h('div', { class: 'banner' }, h('span', {}, t('sample_on.text')), btn(t('sample_on.clear'), clearSample, 'small', { id: 'clear-sample' })))
}
const clearSample = () => once('sample', async () => {
  if (!await confirmAsk(t('sample_on.ask'), t('sample_on.ask_body'), t('sample_on.clear'), true)) return
  await call('sample.clear')
  await load()
  say(t('sample_on.cleared'))
})

/** Reads everything on the screen again and returns the function that draws it: the lists, the open note and task, the trash and what was looked for. */
async function read() {
  const mine = ++turn, n = N?.id ? N : null, pop = P?.task ? P : null
  const orGone = (e) => { if (/error\.gone/.test(e.message)) return 'gone'; throw e }
  const [s, note, bin, task] = await Promise.all([call('state'), n && call('note.get', { id: n.id }).catch(orGone), U.place === 'trash' ? call('trash.list') : null, pop && call('task.get', { id: pop.task }).catch(() => null), look()])
  // `held` keeps a box that is being typed in. Any other is drawn as it is saved, so the common code must not put its old text back.
  await TYPED.composing
  TYPED.field = null
  return async () => {
    if (mine !== turn) return
    const begin = !S
    if (U.viewing && S) s.view = S.view
    S = s
    if (bin) U.trash = bin.rows
    if (n && N === n && !n.busy) {
      if (note === 'gone') leaveGone(n)
      else { n.note = note; n.gone = false; followBody(n) }
    }
    if (pop && P === pop && task) pop.follow(task)
    if (S.empty) U.place = 'list'
    if (begin || U.reading === 'away') resume(begin)
    const task_id = begin ? await openLed() : null
    draw()
    byId('app').hidden = false
    if (!begin) return
    drawComposer()
    if (S.empty && !U.preview) box.focus()
    if (task_id && !S.empty) await goTask(task_id)
  }
}
function leaveGone(n) {
  if (!n.gone) say(t('error.gone'), { error: true, ms: 6000 })
  n.gone = true
  if (n.edit || n.adding?.text.trim() || held('panel')) return
  N = null
  drawInert()
}
/** After something the person did. What happens by itself goes through `refresh`. */
async function load() {
  const mine = turn + 1
  try { await (await read())() } catch (e) { if (!S) failed(e); else if (mine === turn) sayError(e) }
}

// ---------- where the person is, for the back and forward of the app ----------
const LISTS = ['notes', 'tasks', 'trash']
const listNow = () => U.place === 'trash' ? 'trash' : S.view.tab
/** The list, and the note at its side. `tasks/task-12`, which the widget opens, only leads to that task in the list. A new note is no place before it is saved, and what is looked for never is. */
const placeOf = () => listNow() + (N?.id ? `/note-${N.id}` : '')
let leading = 0
/** Told wherever the list is drawn, but not of what is passed on the way to where the app leads. */
function tellPlace() { if (S && !leading) markPlace(placeOf()) }
onPlace(async (at) => {
  const [first, over] = at.split('/'), [, what, id] = /^(note|task)-(\d+)$/.exec(over) ?? [], note = what === 'note' ? Number(id) : null, task = what === 'task' ? Number(id) : null
  // Without a list it is the tab of the last time, which is saved.
  const list = LISTS.includes(first) ? first : null
  if (!S) { U.place = list === 'trash' ? 'trash' : 'list'; U.led = { list, note, task }; return }
  leading++
  // A box that is being written in keeps the list from being drawn.
  if (byId('main').contains(document.activeElement)) document.activeElement.blur()
  await closePop()
  if (!P && (note && N?.id === note || await leavePanel())) {
    if (N?.id !== note) shutPanel()
    if (!at || list !== listNow()) await showList(list ?? S.view.tab)
    if (note && !S.empty) await openNote(note)
    if (task && !S.empty) await goTask(task)
  }
  leading--
  tellPlace()
})
async function showList(list) {
  U.menu = null
  clearFinder()
  if (list === 'trash') return openTrash()
  U.place = 'list'
  U.limit = 200
  await setView((v) => { v.tab = list })
}
/** The place the app gave before anything was read. Gives the task to show once the list stands there. */
async function openLed() {
  const { list, note, task } = U.led ?? {}
  U.led = null
  if (S.empty) return null
  leading++
  if (list && list !== listNow()) await setView((v) => { v.tab = list })
  if (note) await openNote(note)
  leading--
  return task ?? null
}

/** Goes on with what was being written. A reading begun before this screen opened is waited for. */
function resume(begin) {
  const d = S.draft ?? {}
  if (begin && d.text && !box.value) { box.value = d.text; U.open = true }
  const was = U.reading
  U.reading = d.reading ? 'away' : null
  if (!U.reading && d.preview) usePreview(d.preview)
  if (begin || was !== U.reading) drawPreview()
}
function failed(e) {
  U.failed = true
  byId('app').hidden = false
  put('main', h('div', { class: 'empty' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => { put('main'); load() })))
}

/** Changes made by the assistant, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S) { if (U.failed) refresh(); return }
  if (!U.active || document.hidden || peeking || U.saving) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today || U.reading === 'away') await refresh()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
const seen = () => U.active && !document.hidden ? peek() : flushDraft()
document.addEventListener('visibilitychange', seen)

addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing) return
  if (P) closePop()
  else if (U.menu) shutMenu()
  else if (N) closePanel()
  else if (isFinding()) stopFinding()
})
makeComposer()
makeFinder()
start({
  init(m) { U.active = m.active !== false; if (S) drawPreview(); placeFrom(m); load() },
  reload: read,
  route: placeFrom,
  files(m) { if (m.items?.[0]) fromApp(m.items[0]) },
  tick: peek,
  active(m) { U.active = m.active !== false; seen() },
})

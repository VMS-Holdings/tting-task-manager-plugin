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

/** Reads everything on the screen again: the lists, the open note, the trash and what was looked for. */
async function load() {
  const mine = ++turn, n = N?.id ? N : null
  let s, note, bin
  try {
    [s, note, bin] = await Promise.all([call('state'), n && call('note.get', { id: n.id }).catch((e) => /error\.gone/.test(e.message) ? 'gone' : null), U.place === 'trash' ? call('trash.list') : null, look()])
  } catch (e) { return S ? sayError(e) : failed(e) }
  if (mine !== turn) return
  const begin = !S
  if (U.viewing && S) s.view = S.view
  S = s
  if (bin) U.trash = bin.rows
  if (n && N === n && !n.busy) {
    if (note === 'gone') { if (!n.edit) { N = null; drawInert(); say(t('error.gone')) } } else if (note) n.note = note
  }
  if (S.empty) U.place = 'list'
  if (begin || U.reading === 'away') resume(begin)
  if (begin) await openLed()
  draw()
  byId('app').hidden = false
  if (!begin) return
  drawComposer()
  if (S.empty && !U.preview) box.focus()
}
// ---------- where the person is, for the back and forward of the app ----------
const LISTS = ['notes', 'tasks', 'trash']
const listNow = () => U.place === 'trash' ? 'trash' : S.view.tab
/** The list, and the note at its side. A new note is no place before it is saved, and what is looked for never is. */
const placeOf = () => listNow() + (N?.id ? `/note-${N.id}` : '')
let leading = 0
/** Told wherever the list is drawn, but not of what is passed on the way to where the app leads. */
function tellPlace() { if (S && !leading) markPlace(placeOf()) }
onPlace(async (at) => {
  const [first, over] = at.split('/'), note = Number(/^note-(\d+)$/.exec(over)?.[1]) || null
  // Without a list it is the tab of the last time, which is saved.
  const list = LISTS.includes(first) ? first : null
  if (!S) { U.place = list === 'trash' ? 'trash' : 'list'; U.led = { list, note }; return }
  leading++
  // A box that is being written in keeps the list from being drawn.
  if (byId('main').contains(document.activeElement)) document.activeElement.blur()
  await closePop()
  if (!P && (note && N?.id === note || await leavePanel())) {
    if (N?.id !== note) shutPanel()
    if (!at || list !== listNow()) await showList(list ?? S.view.tab)
    if (note && !S.empty) await openNote(note)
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
/** The place the app gave before anything was read. */
async function openLed() {
  const { list, note } = U.led ?? {}
  U.led = null
  if (S.empty) return
  leading++
  if (list && list !== listNow()) await setView((v) => { v.tab = list })
  if (note) await openNote(note)
  leading--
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
  byId('app').hidden = false
  put('main', h('div', { class: 'empty' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => { put('main'); load() })))
}

/** Changes made by the assistant, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.saving) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today || U.reading === 'away') await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

function setTheme(m) {
  document.documentElement.dataset.theme = m.theme || 'light'
  if (!m.tokens_css) return
  const style = byId('tokens') || Object.assign(document.createElement('style'), { id: 'tokens' })
  style.textContent = m.tokens_css
  document.head.prepend(style)
}
addEventListener('message', (e) => {
  if (e.source !== parent) return
  const m = e.data || {}
  if (m.kind === 'init') {
    lang = m.lang || 'en'
    messages = m.locale_messages || {}
    document.documentElement.lang = lang
    document.documentElement.dir = m.dir || 'ltr'
    document.title = t('name')
    setTheme(m)
    U.active = m.active !== false
    if (S) drawPreview()
    placeFrom(m)
    load()
  }
  if (m.kind === 'route') placeFrom(m)
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'files' && m.items?.[0]) fromApp(m.items[0])
  if (m.kind === 'tick') peek()
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
})
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing) return
  if (P) closePop()
  else if (U.menu) shutMenu()
  else if (N) closePanel()
  else if (isFinding()) stopFinding()
})
makeComposer()
makeFinder()
post({ kind: 'ready' })

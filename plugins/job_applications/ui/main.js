// What is read from the plugin, which part of the screen is shown, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. */
const U = { view: 'board', season: null, q: '', stage: 'writing', pasting: false, reading: null, preview: null, pasteError: '', lit: [], tab: 'draft', drafting: null, added: [], fresh: new Set(), freshExp: new Set(), expQ: '', tag: null, trash: null, careers: null, active: true }
let turn = 0

/** What was just added stands out for a moment. */
const freshFor = (key) => { let timer; return (ids) => { clearTimeout(timer); U[key] = new Set(ids); timer = setTimeout(() => { U[key] = new Set() }, 4000) } }
const lightCards = freshFor('fresh'), markFreshExp = freshFor('freshExp')
/** `added` stays until the filter is changed: these may be hidden by it. */
const markFresh = (ids) => { U.added = ids; lightCards(ids) }

function draw() {
  if (!S) return
  if (S.empty && U.view !== 'write') U.view = 'board'
  document.body.dataset.view = S.empty && U.view === 'board' ? 'first' : U.view
  for (const [id, on] of [['bar', U.view !== 'write' && !S.empty], ['preview', (U.preview || U.reading) && U.view === 'board'], ['board-view', U.view === 'board' && !S.empty], ['exp-view', U.view === 'exp'], ['trash', U.view === 'trash'], ['write', U.view === 'write']]) byId(id).hidden = !on
  drawBanner()
  drawBar()
  if (U.view === 'board') { drawFirst(); drawComposer(); if (!S.empty) drawBoard() } else { put('first'); byId('first').painted = null; byId('composer').hidden = true }
  if (U.view === 'exp') drawExperiences()
  if (U.view === 'trash') drawTrash()
  if (U.view === 'write' && W) { drawWrite(); drawAnswer(); drawSide() }
}
/** Goes to the board, the experiences or the trash. False: something on the writing screen was not to be lost. */
async function show(view) {
  const from = W?.id
  if (W && !await leaveWrite()) return false
  U.view = view
  await load()
  if (from) {
    scrollTo(0, U.scroll ?? 0)
    document.querySelector(`[data-k="card${from}"]`)?.focus({ preventScroll: true })
  } else {
    scrollTo(0, 0)
    byId(view === 'trash' ? 'trash-back' : 'tab-' + view)?.focus({ preventScroll: true })
  }
  return true
}

/** Reads everything on the screen again. An answer to an older question never replaces a newer one. */
async function load() {
  const mine = ++turn, writing = W?.id
  let s, bin, card
  try {
    [s, bin, card] = await Promise.all([call('state', { ...(U.season && { season: U.season }), ...(U.q && { q: U.q }) }), U.view === 'trash' ? call('trash.list') : null, writing && call('card.get', { id: writing })])
  } catch (e) { return S ? mine === turn && sayError(e) : failed(e) }
  if (mine !== turn) return
  const begin = !S, before = S
  S = s
  if (U.season && !s.seasons.some((x) => x.key === U.season)) { U.season = null; return load() }
  if (bin) U.trash = bin.cards
  if (card && W?.id === writing) syncWrite(card)
  takePaste(begin)
  draw()
  byId('app').hidden = false
  if (begin) readCareers()
  if (P?.sync) P.sync().catch(sayError)
  if (W?.at && (before?.rev !== s.rev || stable(before?.drafting) !== stable(s.drafting))) await readDraft()
}
function failed(e) {
  byId('app').hidden = false
  put('first', h('p', {}, errorText(e)), btn(t('error.retry'), load))
  byId('first').painted = null
}
/** One change, then what is saved is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

async function readCareers() {
  try { U.careers = await call('careers.read') } catch (e) { console.error(e) }
  if (U.view === 'exp') drawExperiences()
}

/** Changes made by the assistant, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.drag) return
  peeking = true
  try {
    for (const w of writers.values()) if (w.state === 'failed') saveAnswer(w, 'auto')
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today || stable(now.drafting) !== stable(S.drafting) || (U.reading === 'away' && !now.reading)) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
// The time that is left is counted by the server.
setInterval(() => { if (S && U.active && !document.hidden && !U.drag) load() }, 60000)
/** Nothing that was typed waits for a timer when the screen goes out of sight. */
function rest() {
  flushAnswers()
  W?.keep?.flush()
  K?.keep?.flush()
  if (keepTimer) keepNow()
}
function seen() {
  if (document.hidden || !U.active) rest()
  else if (S) { load(); readCareers() }
}
document.addEventListener('visibilitychange', seen)
addEventListener('pagehide', rest)
narrow.addEventListener('change', draw)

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
    if (S && U.preview) drawPreview()
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; seen() }
})
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing) return
  if (M) shutMenu()
  else if (P) closeSheet()
})
post({ kind: 'ready' })

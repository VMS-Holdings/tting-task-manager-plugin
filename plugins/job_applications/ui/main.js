// What is read from the plugin, which part of the screen is shown, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. */
const U = { view: 'board', season: null, q: '', stage: 'writing', pasting: false, reading: null, preview: null, pasteError: '', lit: [], tab: 'draft', drafting: null, added: [], fresh: new Set(), freshExp: new Set(), expQ: '', tag: null, trash: null, careers: null, active: true, to: null }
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
  marked()
}

// ---------- the place ----------
const PLACE_AT = /^(board|exp)(?:\/(trash)|\/write-(\d+)(?:\/(\d+))?(?:\/(mine|new|many))?)?(?:\/card-(\d+))?$/
/** `board/write-12/34/mine`: the screen, the card with its question, what stands beside or in place of the answer, and at last the card in the drawer. */
function placeOf() {
  const w = U.view === 'write' ? W : null
  const inside = w?.adding ? (w.adding.many ? 'many' : 'new') : w?.at && U.tab === 'mine' && 'mine'
  return [U.view === 'exp' ? 'exp' : 'board', U.view === 'trash' && 'trash', w && `write-${w.id}`, w?.at, inside, K && `card-${K.id}`].filter(Boolean).join('/')
}
/** Over 0 on the way to where the app leads or to what was just saved: what is passed there is no place. */
let leading = 0
async function led(work, over = false) {
  leading++
  try { await work() } finally { leading--; marked(over) }
}
/** The writing screen is there once its question is. `over`: the place before it is finished, and this one stands for it. */
const marked = (over = false) => { if (S && !leading && (U.view !== 'write' || !W || W.at || W.adding || !W.card.questions.length)) markPlace(placeOf(), over) }
const goTo = (at) => led(async () => {
  const [, view = 'board', trash, card, question, inside, opened] = PLACE_AT.exec(at) ?? []
  // A menu and an open drawer are left first, as with Esc.
  shutMenu()
  if (!await closeSheet()) return
  if (at.replace(/\/card-\d+$/, '') !== placeOf()) {
    if (!card) { if (!await show(trash ?? view)) return }
    else {
      U.tab = inside === 'mine' ? inside : 'draft'
      if (W?.id === Number(card) && !W.adding && W.card.questions.some((q) => q.id === Number(question))) await openQuestion(Number(question))
      else await openWrite(Number(card), Number(question))
      if (!W) { U.view = 'board'; return draw() }
      if (W.id === Number(card) && !W.adding && ['new', 'many'].includes(inside)) addHere(inside === 'many')
    }
  }
  if (opened) await openCard(Number(opened), W ? null : 'card' + opened)
})
onPlace((at) => {
  if (S) return goTo(at)
  const [, view = 'board', trash, card] = PLACE_AT.exec(at) ?? []
  Object.assign(U, { to: at, view: card ? 'write' : trash ?? view })
})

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

/** Reads everything on the screen again and gives what shows it. An answer to an older question never replaces a newer one. */
async function read() {
  const mine = ++turn, writing = W?.id
  let s, bin, card
  try {
    [s, bin, card] = await Promise.all([call('state', { ...(U.season && { season: U.season }), ...(U.q && { q: U.q }) }), U.view === 'trash' ? call('trash.list') : null, writing && call('card.get', { id: writing })])
  } catch (e) { return () => S ? mine === turn && sayError(e) : failed(e) }
  if (mine === turn && U.season && !s.seasons.some((x) => x.key === U.season)) { U.season = null; return read() }
  return () => mine === turn && take(s, bin, W?.id === writing && card)
}
async function take(s, bin, card) {
  const begin = !S, before = S
  S = s
  if (bin) U.trash = bin.cards
  if (card) syncWrite(card)
  takePaste(begin)
  const { to } = U
  U.to = null
  if (to) led(() => { draw(); return goTo(to) })
  else draw()
  byId('app').hidden = false
  if (begin) readCareers()
  if (P?.sync) P.sync().catch(sayError)
  if (W?.at && (before?.rev !== s.rev || stable(before?.drafting) !== stable(s.drafting))) await readDraft()
}
const load = async () => (await read())()
/** What the person typed and is saved is no longer theirs alone: what an assistant changed since then may take its place. */
function letGo() {
  const field = TYPED.field, w = [...writers.values()].find((x) => x.box === field)
  const f = [W?.keep, K?.keep].flatMap((k) => k?.fields ?? []).find((x) => x.box.el === field)
  if (w ? !unsaved(w) : f && !f.dirty()) TYPED.field = null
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
    if (now.rev !== S.rev || now.today !== S.today || stable(now.drafting) !== stable(S.drafting) || (U.reading === 'away' && !now.reading)) await refresh()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
// The time that is left is counted by the server.
setInterval(() => { if (S && U.active && !document.hidden && !U.drag) refresh() }, 60000)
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

addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing) return
  if (M) shutMenu()
  else if (P) closeSheet()
})

start({
  init(m) {
    U.active = m.active !== false
    if (S && U.preview) drawPreview()
    placeFrom(m)
    load()
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; seen() },
  async reload() { const shown = await read(); letGo(); return shown },
})

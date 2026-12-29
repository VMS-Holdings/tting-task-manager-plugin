// The state of the screen, taking back, and the messages of the app.
/** What the server says. */
let S = null
/** What only the screen knows. */
const U = {
  preview: null, wrong: null, sorting: null, putting: false, problem: null, finding: null, findFailed: false,
  moved: new Set(), fresh: new Set(), focus: null, justDone: false, dueAll: false, boughtAll: false, neverOpen: false, unusedOpen: false, active: true,
}
let turn = 0

function draw() {
  redraw(() => {
    drawBanner()
    drawFirst()
    drawList()
    drawDue()
    drawBought()
  })
  drawCheck()
  P?.renew?.()
}
/** Draws, and gives the focus back to what stands in the same place. `U.focus` names another place to go. */
function redraw(work) {
  const at = document.activeElement, was = spot(at)
  if (M) shutMenu()
  work()
  if (P) return void (U.focus = null)
  const lost = at && at !== document.body && !at.isConnected
  const to = U.focus && (lost || at === document.body || U.focus === '#sort') ? U.focus : lost ? was : null
  U.focus = null
  if (to) document.querySelector(to)?.focus({ preventScroll: true })
}
const PLACES = ['data-id', 'data-key', 'data-aisle', 'data-row', 'data-dish']
/** How to find an element again once the screen is drawn anew. */
function spot(el) {
  if (!el || el === document.body) return null
  if (el.id) return '#' + CSS.escape(el.id)
  const row = el.closest(PLACES.map((a) => `[${a}]`).join()), home = el.closest('[id]')
  if (!row || !home) return null
  const a = PLACES.find((x) => row.hasAttribute(x))
  return `#${home.id} [${a}="${CSS.escape(row.getAttribute(a))}"] .${el.classList[0]}`
}
/** Where to go when this row leaves the list. */
function neighbor(row, cls) {
  const home = row?.closest('[id]')
  if (!home) return null
  const all = [...home.querySelectorAll(cls)], i = all.indexOf(row.querySelector(cls))
  return spot(all[i + 1] ?? all[i - 1])
}

async function load() {
  const mine = ++turn, mark = D.mark
  let s
  try { s = await call('state') } catch (e) { return S ? sayError(e) : failed(e) }
  if (mine !== turn || ordering) return
  const begin = !S
  S = s
  takeDraft(s.draft ?? { text: '', preview: null }, mark)
  draw()
  if (!begin) return
  byId('app').hidden = false
  grow()
  drawCheck()
  if (isFirst()) box.focus()
}
function failed(e) {
  byId('app').hidden = false
  byId('composer').hidden = true
  put('list', h('div', { class: 'empty' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => { byId('composer').hidden = false; put('list'); load() }, '', { id: 'retry' })))
}
/** One change, then what is saved is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

// ---------- what was just done ----------
/** Ten seconds to take it back, and longer while the person is on it. `after` runs once it is taken back. */
function sayDone(lines, batch, after) {
  const here = () => byId('say').firstChild === el
  const hold = () => { if (here()) clearTimeout(sayTimer) }
  const wait = () => {
    if (!here() || el.matches(':hover') || el.contains(document.activeElement)) return
    clearTimeout(sayTimer)
    sayTimer = setTimeout(() => { if (here()) put('say') }, batch ? 10000 : 4000)
  }
  const el = h('div', { class: 'said', onmouseenter: hold, onmouseleave: () => wait(), onfocusin: hold, onfocusout: () => setTimeout(wait) },
    h('span', {}, lines.map((x) => h('span', { class: 'part' }, x))),
    batch && btn(t('said.undo'), () => { put('say'); undo(batch).then(after) }, 'plain', { id: 'undo' }))
  clearTimeout(sayTimer)
  put('say', el)
  wait()
}
async function undo(batch) {
  await run(async () => {
    const { n, kept } = await inLine(() => call('undo', { batch }))
    say([n > 0 && t('said.undone'), kept > 0 && t('said.kept', { n: kept })].filter(Boolean).join(' · ') || t('said.undone'))
  })
  if (document.activeElement === document.body && !P) box.focus({ preventScroll: true })
}
let freshTimer
/** The rows that were just put on the list stand out for a moment. */
function mark(r) {
  U.fresh = new Set([...r.added, ...r.raised].map((x) => x.id))
  clearTimeout(freshTimer)
  freshTimer = setTimeout(() => { U.fresh = new Set() }, 1500)
}
async function showPut(r, again = true) {
  const { added, raised, same } = r
  mark(r)
  const lines = [
    added.length === 1 ? t('said.added', { what: what(added[0]) }) : added.length && t('said.added_n', { n: added.length }),
    raised.length === 1 ? t('said.raised', raised[0]) : raised.length && t('said.raised_n', { n: raised.length }),
    !added.length && !raised.length && same.length && t('said.same', { name: same.map((x) => x.name).join(', ') }),
  ].filter(Boolean)
  if (lines.length) sayDone(lines, r.undo)
  if (again) await load()
}

/** What the assistant changes, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
/** What was typed a moment ago is kept before the screen goes away. */
function flush() {
  if (textTimer) saveText()
  if (D.edit !== D.saved) savePreview()
}
document.addEventListener('visibilitychange', () => document.hidden ? flush() : peek())
addEventListener('pagehide', flush)

// ---------- the app ----------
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
    shutPanel()
    drawComposer()
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'tick') peek()
  if (m.kind === 'active') { U.active = m.active !== false; U.active ? peek() : flush() }
})
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing) return
  if (M) shutMenu(true)
  else closePanel()
})
/** The app's window is WebKit, where a pressed button does not take the focus. Without it there is nowhere to come back to. */
addEventListener('click', (e) => {
  const at = e.target.closest?.('button')
  if (at && e.detail && document.activeElement !== at) at.focus({ preventScroll: true })
}, true)
makeComposer()
post({ kind: 'ready' })

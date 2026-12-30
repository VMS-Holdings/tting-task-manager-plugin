// Where the person is, what is read for it, and the drawing of it again when something changes. The pages add themselves to `PAGES`.
/** What every page shares: the courses, whether there is sample data, and what the screen remembers (`ui`). */
let S = null
/** The page in view: `{ page, … }`. */
let R = null
/** What was read for the page in view. */
let D = null
/** What only the screen knows about the page in view: words being typed, what is open. Emptied when the page changes. */
let U = {}
/** name → { load(route), draw(data), bar: shows the tabs, leave(), key(event) } */
const PAGES = {}
const app = { active: true, busy: false, composing: false, late: false }
let turn = 0

const course = (key) => S.courses.find((c) => c.key === key)
const remember = (key, value) => { S.ui[key] = value; call('remember', { key, value }).catch(console.error) }
const narrow = () => innerWidth <= 860

/** Opens a page. `keep` holds on to what only the screen knows. */
async function go(route, { keep = false } = {}) {
  await PAGES[R?.page]?.leave?.()
  R = route
  D = null
  if (!keep) U = {}
  over()
  await load(true)
}

async function load(fresh = false) {
  const mine = ++turn
  const route = R
  let state, data
  try { [state, data] = await Promise.all([call('state'), PAGES[route.page].load?.(route)]) } catch (e) {
    if (mine !== turn) return
    if (D && !fresh) return sayError(e)
    byId('app').hidden = false
    return put('app', h('div', { class: 'none' }, h('h2', {}, errorText(e)), h('div', { class: 'bar' }, btn(t('error.retry'), () => load(true)), btn(t('act.go_list'), () => go({ page: 'courses' }), 'plain'))))
  }
  if (mine !== turn) return
  S = state
  D = data ?? {}
  draw(fresh)
}

/** Draws the page again from `S`, `D` and `U`. The caret, the focus and the scrolled places (`data-scroll`) stay. */
function draw(fresh = false) {
  if (app.composing) { app.late = true; return }
  const root = byId('app')
  const at = document.activeElement
  const held = !fresh && at?.id && root.contains(at) ? { id: at.id, from: at.selectionStart, to: at.selectionEnd } : null
  const places = fresh ? [] : [...root.querySelectorAll('[data-scroll]')].map((e) => [e.dataset.scroll, e.scrollTop])
  root.hidden = false
  put('app', PAGES[R.page].bar && tabs(), PAGES[R.page].draw(D))
  for (const [name, top] of places) { const e = root.querySelector(`[data-scroll="${name}"]`); if (e) e.scrollTop = top }
  if (held) {
    const e = byId(held.id)
    e?.focus({ preventScroll: true })
    if (held.from != null) try { e?.setSelectionRange(held.from, held.to) } catch { /* not a text field */ }
  }
  PAGES[R.page].after?.(D, fresh)
}
addEventListener('compositionstart', () => { app.composing = true })
addEventListener('compositionend', () => { app.composing = false; if (app.late) { app.late = false; setTimeout(draw) } })

/** One change, then what is saved is read again. Gives back what the change answered, or null when it failed. */
async function run(work) {
  let out = null
  try { out = (await work()) ?? {} } catch (e) { sayError(e) }
  await load()
  return out
}
const act = (method, args) => run(() => call(method, args))

/** What lies over the page: a drawer or a window. `close` runs when the person presses outside or Escape. */
let closeOver = null
let openedFrom = null
function over(node = null, close = null) {
  if (node && !closeOver) openedFrom = document.activeElement?.id
  closeOver = node ? close ?? (() => over()) : null
  byId('app').inert = !!node
  put('over', node && [h('div', { class: 'veil', onclick: () => closeOver?.() }), node])
  if (node) (node.querySelector('[autofocus]') ?? node.querySelector('button, input, textarea'))?.focus()
  else if (openedFrom) { byId(openedFrom)?.focus({ preventScroll: true }); openedFrom = null }
}

const TABS = [['courses', 'tab.courses'], ['mine', 'tab.mine'], ['space', 'tab.space']]
const tabs = () => h('header', { class: 'tabs' }, h('b', { class: 'brand' }, drawn(helperFace(26)), t('name')), h('nav', { class: 'bar', role: 'tablist', 'aria-label': t('name') }, TABS.map(([page, key]) => h('button', { class: 'tab', type: 'button', role: 'tab', id: `tab-${page}`, 'aria-selected': String(R.page === page), onclick: () => go({ page }) }, t(key)))))
/** The line over the tabs' pages while made-up records are in. */
const sampleStrip = () => S.sample && strip(t('sample.on'), '', [btn(t('sample.clear'), async () => {
  if (await confirmAsk(t('sample.clear_ask'), t('sample.clear_body'), t('act.delete'), true)) { if (await act('sample.clear')) say(t('sample.cleared')) }
}, 'plain s', { id: 'sample-clear' })], '', 'info')
const loadSample = async () => { if (await act('sample.load')) say(t('sample.loaded')) }

/** What the model or the assistant did shows up by itself. */
let beat = 0
let peeking = false
async function peek() {
  if (!S || !app.active || document.hidden || peeking) return
  if (!app.busy && ++beat % 2) return
  peeking = true
  try {
    const { rev, busy } = await call('rev')
    app.busy = busy
    if (rev !== (D?.rev ?? S.rev)) await load()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 1000)
document.addEventListener('visibilitychange', peek)
addEventListener('keydown', (e) => {
  if (e.isComposing) return
  if (e.key === 'Escape' && closeOver) { e.preventDefault(); return closeOver() }
  if (!closeOver && !e.metaKey && !e.ctrlKey && !e.altKey && !e.target.matches?.('input, textarea, select')) PAGES[R?.page]?.key?.(e)
})

function setTheme(m) {
  document.documentElement.dataset.theme = m.theme || 'light'
  if (!m.tokens_css) return
  const style = byId('tokens') || Object.assign(document.createElement('style'), { id: 'tokens' })
  style.textContent = m.tokens_css
  document.head.prepend(style)
}
addEventListener('message', async (e) => {
  if (e.source !== parent) return
  const m = e.data || {}
  if (m.kind === 'init') {
    lang = m.lang || 'en'
    messages = m.locale_messages || {}
    document.documentElement.lang = lang
    document.documentElement.dir = m.dir || 'ltr'
    document.title = t('name')
    setTheme(m)
    app.active = m.active !== false
    if (R) return load()
    try { S = await call('state') } catch { /* the page below says it */ }
    go({ page: S?.courses.some((c) => c.enrolled) ? 'mine' : 'courses' })
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { app.active = m.active !== false; peek() }
})
// The pages come after this file: an `init` that arrived between them would find none.
addEventListener('DOMContentLoaded', () => post({ kind: 'ready' }))

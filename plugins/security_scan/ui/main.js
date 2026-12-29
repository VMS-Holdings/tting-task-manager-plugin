// The screen: four tabs over `S` (what is saved) and `U` (what only the screen knows).
let S = null
const U = { tab: 'findings', state: 'open', open: null, note: null, pick: null, log: null, choosing: false, explaining: null, checking: false, active: true }
let turn = 0
const TABS = { findings: () => drawFindings(), targets: () => drawTargets(), logs: () => drawLogs(), sources: () => drawSources() }
const when = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)

function draw() {
  const at = document.activeElement
  const spot = at?.id && 'selectionStart' in at ? [at.id, at.selectionStart, at.selectionEnd] : null
  put('banner', S.sample && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), () => run(() => call('sample.clear')), 'small', { id: 'clear-sample' })))
  put('head', h('h1', {}, t('name')), h('p', { class: 'lead' }, t('description')))
  put('setup', drawSetup())
  put('tabs', Object.keys(TABS).map((k) => h('button', { type: 'button', role: 'tab', id: 'tab-' + k, 'aria-selected': String(U.tab === k), onclick: () => { U.tab = k; draw() } }, t('tab.' + k))))
  put('body', TABS[U.tab]())
  const back = spot && byId(spot[0])
  if (back) { back.focus({ preventScroll: true }); if (back.type !== 'checkbox') back.setSelectionRange(spot[1], spot[2]) }
}

// ---------- the state ----------
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    return put('body', h('div', { class: 'card' }, h('p', {}, errorText(e)), btn(t('error.retry'), load)))
  }
  if (mine !== turn) return
  S = s
  draw()
  byId('app').hidden = false
}
/** One change, then what is saved is read again. */
async function run(work) {
  put('say')
  try { await work() } catch (e) { sayError(e) }
  await load()
}
/** What the assistant changes shows up by itself. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await load() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)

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
    load().then(() => { if (S && !S.engine) checkEngine() })
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
})
post({ kind: 'ready' })

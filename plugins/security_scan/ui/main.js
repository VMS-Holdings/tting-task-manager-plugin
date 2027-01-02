// The screen: four tabs over `S` (what is saved) and `U` (what only the screen knows).
let S = null
const U = { tab: 'findings', state: 'open', open: null, note: null, pick: null, log: null, choosing: false, explaining: null, checking: false, active: true }
let turn = 0
const TABS = { findings: () => drawFindings(), targets: () => drawTargets(), logs: () => drawLogs(), sources: () => drawSources() }
const when = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)

function draw() {
  put('banner', S.sample && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), () => run(() => call('sample.clear')), 'small', { id: 'clear-sample' })))
  put('head', h('h1', {}, t('name')), h('p', { class: 'lead' }, t('description')))
  put('setup', drawSetup())
  put('tabs', Object.keys(TABS).map((k) => h('button', { type: 'button', role: 'tab', id: 'tab-' + k, 'aria-selected': String(U.tab === k), onclick: () => { U.tab = k; draw() } }, t('tab.' + k))))
  put('body', TABS[U.tab]())
  markPlace(U.tab)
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
  drawAround(draw)
  byId('app').hidden = false
}
/** One change, then what is saved is read again. */
async function run(work) {
  put('say')
  try { await work() } catch (e) { sayError(e) }
  await load()
}
/** What ends by itself, or is changed from outside the app, shows up. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await load() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
onPlace((at) => {
  U.tab = Object.hasOwn(TABS, at) ? at : 'findings'
  if (S) draw()
})
start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    load().then(() => { if (S && !S.engine) checkEngine() })
  },
  route: placeFrom,
  async reload() {
    const mine = ++turn
    const s = await call('state')
    return () => { if (mine === turn) { S = s; draw() } }
  },
  active(m) { U.active = m.active !== false; peek() },
})

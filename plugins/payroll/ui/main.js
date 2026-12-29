// The frame: tabs, what is saved (`S`), and reading it again when something changed.
let S = null
const U = { tab: 'ledger', month: '', active: true }
let turn = 0

// ---------- the frame ----------
const TABS = ['ledger', 'staff', 'setup']
function drawFrame() {
  put('tabs', TABS.map((k) => h('button', { type: 'button', role: 'tab', id: 'tab-' + k, 'aria-selected': String(U.tab === k), 'aria-controls': 'view-' + k, onclick: () => go(k) }, t('tab.' + k))))
  put('banner', S.sample && h('div', { class: 'banner' }, h('span', {}, t('frame.sample')), btn(t('frame.sample_clear'), clearSample, 'small', { id: 'clear-sample' })))
  for (const k of TABS) show('view-' + k, U.tab === k)
}
/** To another tab. */
async function go(tab) {
  if (U.tab === tab) return
  U.tab = tab
  drawFrame()
  scrollTo(0, 0)
  await load()
}
/** To the ledger of a month. */
function goLedger(month) { U.month = month; U.tab = 'ledger'; return load() }

const loadSample = () => once('sample', () => change('sample.load'))
async function clearSample() {
  await once('sample', async () => {
    const { own } = await call('sample.clear_check')
    const body = own ? t('frame.clear_own', { n: own }) : t('frame.clear_body')
    if (await confirmAsk(t('frame.clear_title'), body, t('frame.sample_clear'), true)) await change('sample.clear')
  })
}

// ---------- the state ----------
const DRAW = { ledger: () => drawLedger(), staff: () => loadStaff(), setup: () => loadSetup() }
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state', { month: U.month }) } catch (e) {
    byId('app').hidden = false
    if (S) return sayError(e)
    return put('failed', h('p', {}, errorText(e)), btn(t('error.retry'), load))
  }
  if (mine !== turn) return
  S = s
  U.month = S.ledger?.month ?? ''
  put('failed')
  drawFrame()
  byId('app').hidden = false
  try { await DRAW[U.tab]() } catch (e) { sayError(e) }
}
/** One change, then what is saved is read again. Throws when the change is refused. */
async function change(method, args = {}) {
  const out = await call(method, args)
  await load()
  return out
}
/** What the assistant or a job in the background changes shows up by itself, behind another window too. */
let peeking = false
async function peek() {
  if (!S || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await load() } catch (e) { console.error(e) } finally { peeking = false }
}
let beats = 0
setInterval(() => { if (U.active || ++beats % 2) peek() }, 1500)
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
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
})
post({ kind: 'ready' })

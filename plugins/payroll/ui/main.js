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
  mark()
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

// ---------- where the person is, for the app's back and forward ----------
/** The box for the changes, when it covers the ledger. Beside the table it is a part of it. */
const covered = () => U.tab === 'ledger' && inputOpen() && covers.matches
/** `staff/person-5`, `ledger/amount-5-net/amount-5-12`: the tab, and the windows over it from the first opened to the last. */
const placeOf = () => [U.tab, covered() && 'input', ...dialogs.flatMap((d) => d.place?.() ?? [])].filter(Boolean).join('/')
const OPENS = {
  person: (id) => openPerson(id === 'new' ? null : Number(id)), roster: () => openRoster(),
  amount: (staff, item) => (Bas.d ? moveBasis : openBasis)(Number(staff), Number(item) || item),
  slip: (id) => { openSlip(); if (V && id) slipTurn([`slip-${id}`]) }, review: () => openReview(),
}
/** So many places the app led to are still being opened. Only where that ends is told, not what is passed on the way. */
let ahead = 0
const mark = () => { if (S && !ahead) markPlace(placeOf()) }
let known, way = new Promise((done) => { known = done })
onPlace((at) => {
  ahead++
  way = way.then(() => lead(at)).catch(sayError).then(() => { ahead--; mark() })
})
async function lead(at) {
  let [tab, ...parts] = at.split('/')
  if (!TABS.includes(tab)) tab = 'ledger'
  const input = parts[0] === 'input'
  if (input) parts.shift()
  let kept = 0
  while (tab === U.tab && dialogs[kept]?.place && dialogs[kept].place().every((p, n) => p === parts[n])) parts = parts.slice(dialogs[kept++].place().length)
  if (tab === U.tab && dialogs.length === kept + 1 && await dialogs[kept].turn?.(parts)) return
  while (dialogs.length > kept) {
    const d = dialogs.at(-1)
    await d.close()
    if (dialogs.includes(d)) return
  }
  if (covered() && (tab !== 'ledger' || !input)) closeInput()
  await go(tab)
  if (tab === 'ledger' && input && !covered()) openInput()
  for (const [name, ...of] of parts.map((p) => p.split('-'))) {
    if (!OPENS[name] || !S.ledger && ['amount', 'slip', 'review'].includes(name)) return
    await OPENS[name](...of)
  }
}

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
  known()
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
  placeFrom(m)
})
post({ kind: 'ready' })

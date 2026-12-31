// The state of the screen, and the messages of the app.
/** What the server says. */
let S = null
const TABS = ['now', 'profit', 'receivables', 'stock']
const list = () => ({ find: '', sort: null, only: null })
/** What only the screen knows. `applied`: something was put in since the screen opened. `touched`: the draft was corrected, or may have been. */
const U = { tab: 'now', month: null, span: 6, thousand: false, open: false, groups: new Set(['sales']), list: { receivables: list(), stock: list() }, aside: false, doneOpen: false, late: false, saving: false, applied: false, touched: true, active: true }
let turn = 0

function draw() {
  drawBanner()
  drawTop()
  drawInput()
  drawWhen()
  ;({ now: drawNow, profit: drawProfit, receivables: drawOwed, stock: drawStock })[U.tab]()
  mark()
}
function drawBanner() {
  put('banner',
    S.sample.on && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'sample-clear' })),
    S.undo && U.applied && h('div', { class: 'banner' }, h('span', {}, t('draft.applied', { month: monthName(S.undo.month) })), h('span', { class: 'acts' },
      S.undo.month === S.month && !S.look && S.signals.length > 0 && btn(t('look.make'), lookNow, 'small', { id: 'look-first', disabled: S.looking }), undoBtn(), icoBtn('x', t('input.close'), () => { U.applied = false; draw() }, { 'data-key': 'applied-close' }))))
}
function drawTop() {
  const at = status()
  put('top',
    h('nav', { 'aria-label': t('name') }, TABS.map((k) => h('button', { type: 'button', id: 'tab-' + k, 'aria-current': k === U.tab ? 'page' : null, onclick: () => goTab(k) }, t('tab.' + k)))),
    gap(), btn([at === 'reading' ? spin() : svg('plus', 15), t('top.input'), at === 'ready' && h('i', { class: 'dot', 'aria-hidden': 'true' })], openInput, U.open ? '' : 'accent', { id: 'open-input' }), icoBtn('settings', t('top.settings'), openSettings, { id: 'open-settings' }))
}
function drawWhen() {
  if (S.empty) return put('when')
  const months = monthOpts(S.month), first = months.at(-1)[0]
  put('when',
    icoBtn('left', t('top.before'), () => goMonth(monthShift(S.month, -1)), { id: 'month-before', disabled: S.month <= first }),
    select(S.month, months, goMonth, { id: 'month', 'aria-label': t('top.month') }),
    icoBtn('right', t('top.after'), () => goMonth(monthShift(S.month, 1)), { id: 'month-after', disabled: S.month >= S.this_month }),
    S.in_progress && h('span', { class: 'tag' }, t('top.in_progress')), gap(),
    U.tab === 'now' && btn([svg('copy', 14), t('top.copy_summary')], once(() => copyText(call('summary', { month: S.month }))), '', { id: 'copy-summary' }))
}
function goTab(tab) {
  U.tab = tab
  if (U.open && tab !== 'now') { flush(); U.open = false }
  still(draw)
}
function goMonth(month) { U.month = month; return load() }

// ---------- where the person is, for the app's back and forward ----------
/** `now/input`, `receivables/line-42`, `profit/month-2026-10`: the tab, whether the box to paste into is open, and what the panel shows. */
const placeOf = () => [U.tab, U.open && 'input', P?.place].filter(Boolean).join('/')
/** So many places the app led to are still being opened. Only where that ends is told, not what is passed on the way. */
let ahead = 0
const mark = () => { if (!ahead) markPlace(placeOf()) }
let known, way = new Promise((done) => { known = done })
onPlace((at) => {
  ahead++
  way = way.then(() => follow(at)).catch(sayError).then(() => { ahead--; mark() })
})
async function follow(at) {
  const [to, ...rest] = at.split('/'), tab = TABS.includes(to) ? to : 'now', open = rest[0] === 'input', shown = rest[open ? 1 : 0] ?? null
  if (P && (P.place !== shown || tab !== U.tab)) await closePanel()
  if (P) return
  if (tab !== U.tab || open !== U.open) {
    if (U.open && !open) flush()
    Object.assign(U, { tab, open })
    still(draw)
  }
  const [, what, id] = /^(month|line)-([\d-]+)$/.exec(shown) ?? []
  if (what === 'month') return openMonth(id)
  const row = what && S[tab]?.rows?.find((r) => r.id === Number(id))
  if (row) (tab === 'stock' ? openStock : openOwed)(row)
}

// ---------- the state ----------
async function load() {
  const mine = ++turn, at = { text: W.v, draft: D, v: D?.v }
  let s
  try { s = await call('state', { ...(U.month && { month: U.month }), span: U.span }) } catch (e) {
    if (mine !== turn) return
    return S ? sayError(e) : failed(e)
  }
  if (mine !== turn) return
  const begin = !S, was = status()
  S = s
  if (begin) U.open = ['reading', 'ready', 'failed'].includes(status())
  followDraft(at)
  still(draw)
  followPanel().catch(sayError)
  byId('app').hidden = false
  if (begin) known()
  if (O.asked !== S.month) askOthers()
  if (!begin && was === 'reading' && !U.open) {
    if (status() === 'ready') say(t('draft.title'), { ms: 10000, act: [t('top.input'), openInput] })
    if (status() === 'failed') say(t('input.failed'), { error: true, ms: 10000, act: [t('top.input'), openInput] })
  }
}
/** Takes the text and the draft of the server, unless something was written here since it was asked. */
function followDraft(at) {
  const d = S.draft
  if (!writing() && !W.sending && W.v === at.text && (d?.text ?? '') !== box.value) { box.value = d?.text ?? ''; W.csv = !!d?.csv }
  if (d?.status !== 'ready') {
    if (D) clearTimeout(D.timer)
    D = null
    return drawDraft()
  }
  if (!D) { adopt(d); return drawDraft() }
  if (editing() || D !== at.draft || D.v !== at.v) return
  if (inputsOf(d.cards) === D.echo) return merge(d)
  adopt(d)
  still(drawDraft)
}
function failed(e) {
  byId('app').hidden = false
  put('body', h('section', { class: 'card blank' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => { put('body'); load() }, '', { id: 'retry' })))
}
/** One change, then what the screen shows is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}
/** What the assistant changes, what was read and a new day show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.saving || W.sending) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await load()
    else await followPanel()
  } catch { /* the next look comes in two seconds */ } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', () => { if (document.hidden) flush(); else peek() })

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
  if (m.kind === 'active') { U.active = m.active !== false; if (U.active) { peek(); askOthers() } else flush() }
  placeFrom(m)
})
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closePanel() })
makeInput()
post({ kind: 'ready' })

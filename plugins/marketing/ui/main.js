// The state of the screen, and the messages of the app.
/** What the server says is kept. */
let S = null
/** What only the screen knows. */
const U = { tab: null, sort: 'score', active: true, reading: false, posted: false }
let turn = 0

/** Draws again and puts the focus back where it was. */
function redraw(work) {
  const el = document.activeElement, at = spot(el)
  work()
  if (at && !el.isConnected) document.querySelector(at)?.focus({ preventScroll: true })
}
const draw = () => redraw(() => {
  drawBanner()
  drawFirst()
  drawTop()
  drawNext()
  drawTabs()
  drawTab()
})
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) { return S ? sayError(e) : failed(e) }
  if (mine !== turn) return
  const begin = !S
  S = s
  if (begin) U.tab ??= startTab()
  draw()
  byId('app').hidden = false
  if (begin && S.empty) byId('aim')?.focus()
}
/** The tab the first step is on. */
const startTab = () => S.next[0]?.tab ?? 'wins'
function failed(e) {
  byId('app').hidden = false
  put('failed', h('p', {}, errorText(e)), btn(t('error.retry'), () => { put('failed'); load() }))
}
/** One change, then what is kept is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

const A = {}
function drawFirst() {
  byId('app').classList.toggle('first', S.empty)
  if (!S.empty) { A.aim = ''; return put('first') }
  if (byId('aim')) return
  const box = h('input', { type: 'text', id: 'aim', maxlength: '120', autocomplete: 'off', placeholder: t('aim.example'), 'aria-label': t('first.title'), value: A.aim ?? '', oninput: () => { A.aim = box.value; go.disabled = !box.value.trim() } })
  const go = h('button', { class: 'btn accent', type: 'submit', id: 'begin', disabled: !A.aim }, t('first.begin'))
  put('first', h('h1', {}, t('first.title')), h('p', { class: 'sub2' }, t('first.body')),
    h('form', { class: 'acts', onsubmit: (e) => { e.preventDefault(); if (box.value.trim()) run(async () => { await call('aim.set', { aim: box.value }); U.tab = 'refs' }) } }, box, go),
    h('ol', { class: 'loop' }, ['aim', 'refs', 'ideas', 'trials', 'wins'].map((k) => h('li', {}, h('b', {}, t('tab.' + k)), h('span', {}, t('first.' + k))))),
    h('div', { class: 'acts' }, btn(t('sample.load'), () => run(async () => { await call('sample.load'); U.tab = 'wins' }), '', { id: 'load-sample' })))
}

function drawBanner() {
  put('banner', S.sample > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })))
}
async function clearSample() {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true)) return
  await run(async () => { await call('sample.clear'); say(t('sample.cleared')) })
}

function drawTop() {
  if (S.empty) return put('top')
  const u = S.usual
  const stat = (label, value) => h('div', { class: 'stat' }, h('span', { class: 'name' }, label), h('span', { class: 'fig' }, value))
  put('top',
    h('div', { class: 'aim' }, h('span', { class: 'name' }, t('top.aim')), h('h1', {}, S.aim ? [S.aim, icoBtn('pen', t('aim.edit'), openAim, { id: 'edit-aim' })] : link(t('aim.set'), openAim, { id: 'edit-aim' }))),
    u.n > 0 && h('div', { class: 'stats' }, stat(t('top.views'), count(u.views)), stat(t('top.score'), count(u.score)), stat(t('num.rate'), u.rate == null ? t('num.none') : one(u.rate))))
}

const GO = {
  reconnect: () => openConnect(),
  aim: () => openAim(),
  formats: () => byId('new-format')?.focus(),
  collect: () => C.box.focus(),
  idea: (s) => { draftIdeas('ref', s.id) },
  shoot: () => byId('tab-ideas').focus(),
  trial: (s) => openVersion(S.reels.find((r) => r.id === s.id)),
  numbers: (s) => openReel(S.reels.find((r) => r.id === s.id), { at: 'views' }),
  why: (s) => { askWhy(s.id) },
}
function drawNext() {
  put('next', !S.empty && S.next.length > 0 && [h('h2', {}, t('next.title')), h('ol', { class: 'next' }, S.next.map((s) => {
    const busy = s.key === 'idea' ? drafting('ref', s.id) : s.key === 'why' && thinking(s.id)
    return h('li', {}, h('span', {}, t(`next.${s.key}`, { name: s.name, n: s.n })), btn([busy && spin(), t(`next.${s.key}_do`)], () => { setTab(s.tab); GO[s.key](s); redraw(drawNext) }, 'small', { 'data-next': s.key, disabled: busy }))
  }))])
}

const TABS = ['aim', 'refs', 'ideas', 'trials', 'wins']
const DRAW = { aim: drawAim, refs: () => { drawComposer(); drawRefs() }, ideas: drawIdeas, trials: drawTrials, wins: drawWins }
function setTab(tab) { U.tab = tab; drawTabs(); drawTab() }
function drawTabs() {
  for (const k of TABS) byId('at-' + k).hidden = S.empty || U.tab !== k
  put('tabs', !S.empty && h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('tab.label'), onkeydown: moveTab }, TABS.map((k) =>
    h('button', { class: 'tab', type: 'button', role: 'tab', id: 'tab-' + k, 'aria-controls': 'at-' + k, 'aria-selected': String(U.tab === k), tabindex: U.tab === k ? '0' : '-1', onclick: () => { setTab(k); byId('tab-' + k).focus() } }, t('tab.' + k)))))
}
function moveTab(e) {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key], at = TABS.indexOf(U.tab)
  const to = step ? (at + step + TABS.length) % TABS.length : { Home: 0, End: TABS.length - 1 }[e.key]
  if (to == null) return
  e.preventDefault()
  setTab(TABS[to])
  byId('tab-' + TABS[to]).focus()
}
function drawTab() {
  if (S.empty) return
  DRAW[U.tab]()
  markPlace(U.tab)
}
onPlace(async (at) => {
  const tab = TABS.includes(at) ? at : null
  if (!S) { U.tab = tab; return }
  // An open panel is left first, as with Esc.
  await closePanel()
  if (P) return markPlace(U.tab)
  redraw(() => setTab(tab ?? startTab()))
})

/** Changes made by the assistant, by Instagram and by the model show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || P) return
  peeking = true
  try {
    const now = await call('rev')
    if (!P && (now.rev !== S.rev || now.busy !== (S.busy.length > 0 || !!S.insta?.syncing))) await load()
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
    put('first')
    setTheme(m)
    U.active = m.active !== false
    drawPanel()
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closePanel() })
makeComposer()
post({ kind: 'ready' })

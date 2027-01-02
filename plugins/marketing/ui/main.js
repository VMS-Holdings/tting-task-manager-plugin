// The state of the screen, and the messages of the app.
/** What the server says is kept. */
let S = null
/** What only the screen knows. */
const U = { tab: null, sort: 'score', active: true, reading: false, posted: false }
let turn = 0

/** Draws again and leaves the person where they were. */
const redraw = (work) => drawAround(work)
function draw() {
  drawBanner()
  drawFirst()
  drawTop()
  drawNext()
  drawTabs()
  drawTab()
}
/** Reads everything. The function it returns draws it, or says that it could not be read. */
async function readAll() {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) { return () => { if (S) sayError(e); else failed(e) } }
  return () => { if (mine === turn) show(s) }
}
const load = async () => redraw(await readAll())
function show(s) {
  const begin = !S
  S = s
  if (begin) U.tab ??= startTab()
  put('failed')
  draw()
  followPanel()
  byId('app').hidden = false
  if (begin && S.empty) byId('aim')?.focus()
}
/** The tab the first step is on. */
const startTab = () => S.next[0]?.tab ?? 'wins'
function failed(e) {
  byId('app').hidden = false
  put('failed', h('p', {}, errorText(e)), btn(t('error.retry'), load, '', { id: 'retry' }))
}
/** One change, then what is kept is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

const A = {}
/** Leaves the first screen for `tab`. */
async function begin(work, tab) {
  A.sending = true
  try { await work(); U.tab = tab } catch (e) { sayError(e) }
  await load()
  A.sending = false
}
function drawFirst() {
  byId('app').classList.toggle('first', S.empty)
  if (!S.empty) {
    const written = A.sending ? '' : A.aim
    A.aim = ''
    put('first')
    if (written?.trim()) openAim(written)
    return
  }
  if (byId('aim') && A.lang === lang) return
  A.lang = lang
  const box = h('input', { type: 'text', id: 'aim', maxlength: '120', autocomplete: 'off', placeholder: t('aim.example'), 'aria-label': t('first.title'), value: A.aim ?? '', oninput: () => { A.aim = box.value; go.disabled = !box.value.trim() } })
  const go = h('button', { class: 'btn accent', type: 'submit', id: 'begin', disabled: !A.aim }, t('first.begin'))
  put('first', h('h1', {}, t('first.title')), h('p', { class: 'sub2' }, t('first.body')),
    h('form', { class: 'acts', onsubmit: (e) => { e.preventDefault(); if (box.value.trim()) begin(() => call('aim.set', { aim: box.value }), 'refs') } }, box, go),
    h('ol', { class: 'loop' }, ['aim', 'refs', 'ideas', 'trials', 'wins'].map((k) => h('li', {}, h('b', {}, t('tab.' + k)), h('span', {}, t('first.' + k))))),
    h('div', { class: 'acts' }, btn(t('sample.load'), () => begin(() => call('sample.load'), 'wins'), '', { id: 'load-sample' })))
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
    h('div', { class: 'aim' }, h('span', { class: 'name' }, t('top.aim')), h('h1', {}, S.aim ? [S.aim, icoBtn('pen', t('aim.edit'), () => openAim(), { id: 'edit-aim' })] : link(t('aim.set'), () => openAim(), { id: 'edit-aim' }))),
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
    return h('li', { 'data-id': `${s.key}-${s.id ?? ''}` }, h('span', {}, t(`next.${s.key}`, { name: s.name, n: s.n })), btn([busy && spin(), t(`next.${s.key}_do`)], () => { setTab(s.tab); GO[s.key](s); redraw(drawNext) }, 'small', { id: `next-${s.key}-${s.id ?? ''}`, disabled: busy }))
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
  // A hidden tab keeps nothing: the same button may stand in two of them.
  for (const k of TABS) if (k !== U.tab || S.empty) put(k === 'refs' ? 'refs' : 'at-' + k)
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

/** Changes made by Instagram and by the model show up by themselves too. */
let peeking = false
async function peek() {
  if (!U.peeks || !U.active || document.hidden || peeking || P?.busy) return
  if (!S) return refresh()
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.busy !== (S.busy.length > 0 || !!S.insta?.syncing)) await refresh()
  } catch (e) { console.error(e) } finally { peeking = false }
}
document.addEventListener('visibilitychange', peek)
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing) closePanel() })
makeComposer()
start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    drawPanel()
    if (!U.peeks) U.peeks = setInterval(peek, 2000)
    load()
  },
  reload: readAll,
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
})

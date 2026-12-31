// The frame: tabs, what is saved (`S`), and reading it again when something changed.
let S = null
/**
 * `month`: the ledger on the screen. `lost`: it was deleted elsewhere, and no other takes its place until the person picks one.
 * `behind`: why what is saved could not be read again. `own`: so many things the person is deleting here themselves.
 */
const U = { tab: 'ledger', month: '', lost: false, behind: null, own: 0, active: true }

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
function goLedger(month) { Object.assign(U, { month, lost: false, tab: 'ledger' }); return load() }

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
/** What the person deletes here is gone without a word about it. */
async function owned(work) {
  U.own++
  try { return await work() } finally { U.own-- }
}
async function clearSample() {
  await once('sample', async () => {
    const { own } = await call('sample.clear_check')
    const body = own ? t('frame.clear_own', { n: own }) : t('frame.clear_body')
    if (await confirmAsk(t('frame.clear_title'), body, t('frame.sample_clear'), true)) await owned(() => change('sample.clear'))
  })
}

// ---------- the state ----------
/** For each tab what it reads beside the state, and how it is drawn. */
const VIEWS = {
  ledger: { draw: () => drawLedger() },
  staff: { read: async () => { const p = await call('people'); return () => { P = p } }, draw: () => { if (P) drawStaff(); askHr() } },
  setup: { read: async () => { const i = await call('setup'); return () => { I = i } }, draw: () => drawSetup() },
}
let turn = 0
/** Reads what is saved and gives back the function that draws it. Only the newest reading is drawn. */
async function read() {
  const mine = ++turn, { tab, month } = U
  let draw
  try {
    const s = await call('state', { month }), keepTab = await VIEWS[tab].read?.()
    draw = () => { keepTab?.(); take(s, month) }
  } catch (e) { draw = () => missed(e) }
  return () => { if (mine === turn) draw() }
}
function take(s, month) {
  S = s
  U.behind = null
  const lost = !!month && s.ledger?.month !== month
  if (lost && !U.lost) sayGone('gone.ledger', { month: monthText(month) })
  U.lost = lost && !U.own && s.months.length > 0
  // The server answers with the latest one then.
  if (U.lost) S.ledger = null; else U.month = S.ledger?.month ?? ''
  drawAll()
  known()
}
function drawAll() {
  byId('app').hidden = false
  paint('failed', [!!S, U.behind], () => U.behind && [h('p', {}, S ? t('error.behind') : U.behind), btn(t('error.retry'), load, S ? 'small' : '', { id: 'read-again' })])
  if (!S) return
  drawFrame()
  // Closed without its own word: the one about the ledger is said already.
  for (const d of [...dialogs]) if (d.month && d.month !== S.ledger?.month) d.close(true)
  VIEWS[U.tab].draw()
  for (const d of [...dialogs]) if (dialogs.includes(d)) d.fresh?.()
}
/** What was on the screen stays, with a line that says so. */
function missed(e) {
  if (S && !U.behind && dialogs.length) say(t('error.behind'), { error: true, ms: 6000 })
  U.behind = failText(e)
  drawAll()
}
async function load() {
  const draw = await read()
  while (TYPED.composing) await TYPED.composing
  drawAround(draw, false)
}
/** One change, then what is saved is read again. Throws when the change is refused. */
let changing = 0
async function change(method, args = {}) {
  changing++
  try {
    const out = await call(method, args)
    await load()
    return out
  } finally { changing-- }
}
/** What the assistant or a job in the background changes shows up by itself, behind another window too. */
let peeking = false
async function peek() {
  if (!S || document.hidden || peeking || changing) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev || U.behind) await refresh() } catch (e) { if (!U.behind) missed(e) } finally { peeking = false }
}
let beats = 0
setInterval(() => { if (U.active || ++beats % 2) peek() }, 1500)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
start({
  init: (m) => {
    U.active = m.active !== false
    placeFrom(m)
    if (!S) return load()
    // Another language: what is here at once, and the server's own texts after it.
    drawAll()
    for (const d of dialogs) d.draw()
    refresh()
  },
  reload: read,
  active: (m) => { U.active = m.active !== false; peek() },
  route: placeFrom,
})

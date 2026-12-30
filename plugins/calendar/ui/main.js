// The state of the screen, the line on top, and the messages of the app.
/** What the server says about the days on the screen. */
let S = null
/** What only the screen knows. `date` is null while the screen follows today. */
const U = { view: null, date: null, day: null, looking: null, editing: null, refreshing: false, retrying: new Set(), fresh: new Set(), active: true }
let turn = 0

let freshTimer
/** New events stand out for a moment. */
function mark(ids) {
  clearTimeout(freshTimer)
  U.fresh = new Set(ids)
  freshTimer = setTimeout(() => U.fresh.clear(), 3000)
}

const periodText = () => S.view === 'month' ? dates({ year: 'numeric', month: 'long' }).format(dateOf(S.date)) : rangeText(S.from, S.to, { month: 'long', day: 'numeric' })
function drawBar() {
  const month = S.view === 'month', view = (v) => h('button', { type: 'button', id: 'view-' + v, 'aria-pressed': String(S.view === v), onclick: () => setView(v) }, t('top.' + v))
  paint('bar', [S.view, S.from, S.date.slice(0, 7), U.refreshing], () => [
    h('div', { class: 'move' }, btn(t('top.today'), goToday, '', { id: 'today' }),
      icoBtn('left', t(month ? 'top.prev_month' : 'top.prev_week'), () => step(-1), { id: 'prev' }), icoBtn('right', t(month ? 'top.next_month' : 'top.next_week'), () => step(1), { id: 'next' })),
    h('h1', { id: 'period', 'aria-live': 'polite' }, periodText()),
    h('div', { class: 'tools' },
      h('button', { type: 'button', class: 'icon' + (U.refreshing ? ' turning' : ''), id: 'refresh', 'aria-label': t('top.refresh'), title: t('top.refresh'), onclick: refresh }, svg('refresh')),
      h('div', { class: 'views', role: 'group', 'aria-label': t('top.view') }, view('month'), view('week')),
      h('div', { class: 'adds' }, btn([svg('text', 15), t('top.write')], openWrite, '', { id: 'open-write' }), btn([svg('plus', 15), t('top.add')], () => newEvent(), 'accent', { id: 'new-event', 'aria-label': t('top.add_long') }))),
  ])
}
function drawNotice() {
  const first = !S.own && !S.sample, off = S.lists.every((l) => !l.shown) && S.others.every((o) => !o.shown || (o.status === 'none' && !o.sample))
  paint('notice', [first, S.sample > 0, off], () => [
    S.sample > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })),
    first && h('section', { id: 'first' }, h('div', {}, h('h2', {}, t('first.title')), h('p', {}, t('first.body'))),
      h('div', { class: 'acts' }, btn(t('first.sample'), loadSample, 'accent', { id: 'load-sample' }), btn(t('top.write'), openWrite, '', { id: 'first-write' }), btn([svg('plus', 15), t('top.add')], () => newEvent(), '', { id: 'first-new', 'aria-label': t('top.add_long') }))),
    off && h('div', { class: 'banner' }, h('span', {}, t('grid.none_shown')), btn(t('grid.show_all'), () => show('all', true), 'small', { id: 'show-all' })),
  ])
}
function draw() {
  drawBar()
  drawNotice()
  drawAhead()
  drawLists()
  drawOthers()
  drawGrid()
  markPlace(placeOf())
}
/** The month and the week are places. A day, an event and the text open as dialogs over them. */
const placeOf = () => S.view
onPlace(async (at) => {
  const view = ['month', 'week'].includes(at) ? at : null
  if (!S) { U.view = view; return }
  await closePanel()
  if (P) return markPlace(placeOf())
  U.view = view ?? S.view
  begin()
})

/** An answer to an older question never replaces a newer one. */
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state', U.view ? { view: U.view, ...(U.date && { date: U.date }) } : {}) } catch (e) { return S ? mine === turn && sayError(e) : failed(e) }
  if (mine !== turn) return
  const begin = !S
  S = s
  U.view = S.view
  if (begin) { put('bar'); put('notice'); put('grid') }
  byId('side').hidden = false
  byId('app').hidden = false
  if (begin || W.reading === 'away') takeDraft(begin)
  draw()
}
function failed(e) {
  byId('app').hidden = false
  byId('side').hidden = true
  put('notice', h('div', { class: 'banner' }, h('span', {}, errorText(e)), btn(t('error.retry'), begin, 'small')))
}
async function begin() { await load(); readOthers() }
/** One change, then what the screen shows is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}

const reading = new Map()
/** Asks one place again. Two of the same question are asked once. */
function readOther(id, always = false) {
  const { from, to } = S, key = `${id} ${from} ${to}`
  if (reading.has(key) && !always) return reading.get(key)
  const work = call('others.read', { id, from, to }).then(async (r) => {
    if (r.changed || r.status !== S.others.find((o) => o.id === id)?.status) await load()
  }).catch(console.error).finally(() => reading.delete(key))
  reading.set(key, work)
  return work
}
const readOthers = () => S && Promise.all(S.others.filter((o) => o.shown).map((o) => readOther(o.id)))
const refresh = once(async () => {
  U.refreshing = true
  drawBar()
  await load()
  await readOthers()
  U.refreshing = false
  drawBar()
  if (!S.others.some((o) => o.shown && o.status === 'failed')) say(t('top.refreshed'))
})

const holds = (day) => U.view === 'month' ? day.slice(0, 7) === S.today.slice(0, 7) : weekOf(day) === weekOf(S.today)
const weekOf = (day) => plus(day, -((weekdayOf(day) - (S.week_start ? 1 : 0)) % 7))
/** Shows the period of `day`. */
async function goTo(day, pick = day) {
  U.date = holds(day) ? null : day
  U.day = pick
  await load()
  readOthers()
}
function goToday() {
  U.day = null
  U.date = null
  return begin()
}
function step(by) {
  const at = U.date ?? S.today
  if (U.view === 'week') return goTo(plus(at, by * 7), null)
  const d = dateOf(at)
  return goTo(dayOf(new Date(d.getFullYear(), d.getMonth() + by, 1)), null)
}
function setView(v) {
  if (U.view === v) return
  U.view = v
  return begin()
}

const loadSample = once(async () => {
  const byKey = document.activeElement?.id === 'load-sample'
  const { added } = await call('sample.load')
  await load()
  if (!added) return say(t('error.has_events'), { error: true })
  if (byKey) byId('look')?.focus({ preventScroll: true })
})
async function clearSample() {
  if (!await confirmAsk(t('sample.clear_ask'), t('sample.clear_body'), t('sample.clear'), true)) return
  await run(async () => { await call('sample.clear'); say(t('sample.cleared')) })
}

/** Changes made by the assistant, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    const newDay = now.today !== S.today
    if (now.rev !== S.rev || newDay || W.reading === 'away' || (S.next.running && !U.looking)) await load()
    else if (now.now !== S.now) { S.now = now.now; drawNow() }
    if (newDay) readOthers()
  } catch (e) { console.error(e) } finally { peeking = false }
}
const seen = () => U.active && !document.hidden
/** Coming back to the screen reads everything again. */
function back() {
  if (!seen()) return flushDraft()
  peek()
  readOthers()
}
setInterval(peek, 2000)
setInterval(() => { if (seen()) readOthers() }, 60000)
document.addEventListener('visibilitychange', back)

const KEYS = { t: goToday, m: () => setView('month'), w: () => setView('week'), n: () => newEvent(), ArrowLeft: () => step(-1), ArrowRight: () => step(1) }
addEventListener('keydown', (e) => {
  if (e.isComposing || e.keyCode === 229) return
  if (P) {
    if (e.key === 'Escape') { e.preventDefault(); P.escape ? P.escape() : closePanel() }
    return
  }
  if (!S || e.repeat && e.key.length === 1 || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey || e.target.closest?.('input, textarea, select, [contenteditable]')) return
  // With a Korean keyboard the letter keys give Hangul, so the place of the key counts.
  const key = /^[^a-z]$/i.test(e.key) && e.code.startsWith('Key') ? e.code.slice(3).toLowerCase() : e.key.length === 1 ? e.key.toLowerCase() : e.key
  if (!Object.hasOwn(KEYS, key)) return
  e.preventDefault()
  KEYS[key]()
})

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
    placeFrom(m)
    begin()
  }
  if (m.kind === 'route') placeFrom(m)
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; back() }
})
new ResizeObserver(() => requestAnimationFrame(() => { if (S) drawGrid() })).observe(byId('grid'))
post({ kind: 'ready' })

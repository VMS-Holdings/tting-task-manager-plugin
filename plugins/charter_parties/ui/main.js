// The frame around every screen: the tabs, the band of the sample, which screen is open, and reading again what changed.
// A screen registers itself with `screen(name, { load, leave })`:
//   load(parts, at) reads what it needs and returns the function that draws it into #screen. `parts` is the place without the name.
//   leave() is asked before another place opens; false keeps the person here (what they typed is not saved).
let S = null // the answer of `state`
const SCREENS = {}
const screen = (name, what) => { SCREENS[name] = what }
const W = { at: '', active: true, turn: 0, shown: null }

const TABS = [['due', '', 'due'], ['contracts', 'contracts', 'contracts'], ['schedule', 'schedule/laycan', 'schedule'], ['options', 'options', 'options']]
/** 'contracts/12/hires' → the screen `contract` with ['12', 'hires']. */
function find(at) {
  const [name, ...parts] = at.split('/')
  if (!name) return ['due', parts]
  if (name === 'contracts') return parts.length ? ['contract', parts] : ['list', parts]
  return SCREENS[name] ? [name, parts] : ['due', []]
}

function drawFrame() {
  const [now] = find(W.at)
  const tab = { list: 'contracts', contract: 'contracts' }[now] ?? now
  const keep = document.activeElement?.closest?.('#top, #banner') && document.activeElement.id
  put('top',
    h('nav', { class: 'tabs', 'aria-label': t('nav.main') }, TABS.map(([id, at, name]) => h('button', { type: 'button', id: `tab-${id}`, class: 'tab', 'aria-current': id === tab ? 'page' : 'false', onclick: () => go(at) },
      t(`nav.${name}`), id === 'due' && S?.badge > 0 && h('span', { class: 'count', title: t('widget.upto') }, comma(S.badge))))),
    h('span', { class: 'gap' }),
    h('button', { type: 'button', id: 'read-open', class: 'btn', title: t('nav.read'), 'aria-label': t('nav.read'), onclick: () => openRead({}) }, svg('doc'), h('span', { class: 'word' }, t('nav.read'))),
    h('button', { type: 'button', id: 'new-open', class: 'btn main', title: t('nav.new'), 'aria-label': t('nav.new'), onclick: () => openNew() }, svg('plus'), h('span', { class: 'word' }, t('nav.new'))),
    icoBtn('gear', t('act.settings'), () => openSettings(), { id: 'settings-open' }))
  put('banner', S?.sample && h('div', { class: 'sample' }, h('span', { class: 'cut' }, t('sample.on')), h('button', { type: 'button', class: 'link', id: 'clear-sample', onclick: (e) => working(e.currentTarget, clearSample) }, t('sample.clear'))))
  if (keep && document.activeElement === document.body) byId(keep)?.focus({ preventScroll: true })
}

/** Opens a place. `instead`: it takes the place of this one, so that going back does not come here. `force`: without asking to leave. */
async function go(at, { instead = false, force = false } = {}) {
  if (!force && at !== W.at && SCREENS[find(W.at)[0]]?.leave && !(await SCREENS[find(W.at)[0]].leave(at))) return false
  popClose?.()
  W.at = at
  markPlace(at, instead)
  await show()
  return true
}
/** Draws what was read, if no other place was opened meanwhile. */
function paint(name, s, draw) {
  S = s
  drawFrame()
  draw()
  if (W.shown !== name) byId('screen').scrollTop = 0
  W.shown = name
  byId('screen').removeAttribute('aria-busy')
}
/** Reads and draws the open place. What comes back after another place was opened is thrown away. */
async function show() {
  const mine = ++W.turn
  const [name, parts] = find(W.at)
  drawFrame()
  byId('app').hidden = false
  const slow = setTimeout(() => {
    if (mine !== W.turn) return
    byId('screen').setAttribute('aria-busy', 'true')
    if (!W.shown) put('screen', h('div', { class: 'blank', role: 'status' }, spin(), h('p', {}, t('act.reading'))))
  }, 250)
  try {
    const [s, draw] = await Promise.all([call('state'), SCREENS[name].load(parts, W.at)])
    if (mine === W.turn) paint(name, s, draw)
  } catch (e) {
    if (mine !== W.turn) return
    W.shown = null
    byId('screen').removeAttribute('aria-busy')
    put('screen', h('div', { class: 'blank', role: 'alert' }, h('p', {}, errorText(e)), btn(t('act.retry'), show)))
  } finally { clearTimeout(slow) }
}

const loadSample = async () => { try { await call('sample.load'); await go('', { force: true }) } catch (e) { sayError(e) } }
async function clearSample() {
  if (!(await confirmAsk(t('sample.clear'), t('sample.clear_ask'), t('act.delete'), true))) return
  try { await call('sample.clear'); await go('', { force: true }) } catch (e) { sayError(e) }
}
/** The two ways to begin, where there is nothing yet. */
const beginButtons = () => h('div', { class: 'begin' },
  h('button', { type: 'button', id: 'load-sample', class: 'btn main', onclick: (e) => working(e.currentTarget, loadSample) }, t('sample.load')),
  btn([svg('plus'), t('nav.new')], () => openNew()))

/** The app tells when its assistant changed something. An assistant outside the app has nobody to tell it, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S || !W.active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}

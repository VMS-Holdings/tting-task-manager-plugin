// The frame around the screens: the menu, moving between screens, and noticing what changed elsewhere.
const MENU = ['home', 'deposits', 'refunds', 'members', 'gaps', 'moves', 'log', 'setup']
const PARENT = { bring: () => U.args.what, member: () => 'members' }
let shown = null
let turn = 0
/** The arguments the page on the screen was drawn with: each move to a screen makes its own. */
let drawnFor = null
/** Letters still being put together (Korean, Japanese, Chinese) are lost when their field is drawn again. */
let composing = false, late = false
document.addEventListener('compositionstart', () => { composing = true })
document.addEventListener('compositionend', () => { composing = false; if (late) setTimeout(() => { if (late && !composing) redraw() }) })

function drawMenu() {
  const here = PARENT[U.screen]?.() ?? U.screen
  const badge = { deposits: ['nav.held', S.counts.held], gaps: ['nav.gap', S.counts.gaps] }
  put('menu', MENU.map((k) => {
    const [label, n] = badge[k] ?? []
    return h('button', { type: 'button', id: `go-${k}`, 'aria-current': k === here ? 'page' : null, onclick: () => go(k) }, svg(k), h('span', {}, t(`nav.${k}`)),
      n > 0 && h('span', { class: 'badge', title: t(label, { n }), 'aria-label': t(label, { n }) }, n > 99 ? '99+' : comma(n)))
  }), h('footer', {}, t(`kind.${S.setup.kind}`), h('br'), t('nav.unit', { money: money(S.setup.unit) })))
  byId('menu').setAttribute('aria-label', t('nav.label'))
}
const banner = () => S.sample && h('div', { class: 'banner', id: 'sample-on' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' }))
async function clearSample() {
  if (!(await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true))) return
  await run(async () => { await call('sample.clear'); say(t('sample.cleared')) })
}

function redraw() {
  if (!S || !shown) return
  const same = drawnFor === U.args
  if (composing && same) { late = true; return }
  late = false
  drawnFor = U.args
  const first = U.screen === 'first'
  byId('app').classList.toggle('alone', first)
  byId('menu').hidden = first
  const old = byId('app').contains(document.activeElement) && document.activeElement.id ? document.activeElement : null
  const typed = old?.matches('input:not([type=checkbox], [type=radio], [type=date], [type=time], [type=file]), textarea') ? { text: old.value, from: old.selectionStart, to: old.selectionEnd } : null
  const slid = same ? [...byId('page').querySelectorAll('.scroll')].map((e) => e.scrollLeft) : []
  if (!first) drawMenu()
  drawn.length = 0
  put('page', !first && banner(), SCREENS[U.screen].draw(shown, U.args))
  byId('page').querySelectorAll('.scroll').forEach((e, i) => { if (slid[i]) e.scrollLeft = slid[i] })
  const again = old && (same || byId('menu').contains(byId(old.id))) && byId(old.id)
  if (again) {
    // What is being typed may be newer than what the screen was drawn from.
    if (typed && again.value !== typed.text) again.value = typed.text
    focusAgain(again)
    if (typed) try { again.setSelectionRange(typed.from, typed.to) } catch { /* no text cursor here */ }
  }
  for (const work of drawn.splice(0)) work()
  tellPlace()
}

/** Opens a screen. Asks first when the screen left behind has fields not saved. */
async function go(screen, args = {}) {
  const names = SCREENS[U.screen]?.leave?.() ?? []
  if (names.length && !(await confirmAsk(t('common.discard_title'), t('common.discard_body', { fields: names.join(', ') }), t('common.discard'), true))) return
  SCREENS[U.screen]?.left?.()
  U.screen = screen
  U.args = args
  shown = null
  byId('body').scrollTop = 0
  await load()
  if (document.activeElement === document.body) byId('body').focus({ preventScroll: true })
  document.querySelector('#menu [aria-current]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}
function setDay(day) { U.at = day === today() ? '' : day; load() }

/** Reads what is saved, then the screen's own data, and draws. */
async function load() {
  const mine = ++turn
  try {
    const s = await call('state')
    if (mine !== turn) return
    S = s
    if (!S.setup) U.screen = 'first'
    else if (U.screen === 'first') U.screen = 'home'
    const data = (await SCREENS[U.screen].load?.(U.args)) ?? {}
    if (mine !== turn) return
    shown = data
    byId('app').hidden = false
    redraw()
  } catch (e) {
    if (mine !== turn) return
    byId('app').hidden = false
    // The record this screen was about is gone.
    if (errorKey(e) === 'error.gone' && PARENT[U.screen]) { say(errorText(e)); return go(PARENT[U.screen]()) }
    if (shown && S) return sayError(e)
    put('page', h('div', { class: 'card' }, h('p', {}, errorText(e)), h('div', { class: 'bar' }, btn(t('error.retry'), load))))
    tellPlace()
  }
}

// ---------- the place in the app's history ----------
/** `members/7/refunds`, `deposits/bring`, or the screen of the menu. A row that unfolds in its list is no place. */
function placeOf() {
  if (U.screen === 'member') return `members/${U.args.id}/${TABS[U.args.tab] ? U.args.tab : 'changes'}`
  return U.screen === 'bring' ? `${U.args.what}/bring` : U.screen
}
/** What a place opens. What is not there is the first screen. */
function toPlace(at) {
  const [name, id, tab] = at.split('/')
  if (id === 'bring' && COLS[name]) return { screen: 'bring', args: { what: name } }
  if (name === 'members' && Number(id)) return { screen: 'member', args: { id: Number(id), tab } }
  // With the arguments of the last time these two come back as they were left.
  if (name === 'deposits') return { screen: name, args: D.args ?? {} }
  if (name === 'log') return { screen: name, args: L.args ?? {} }
  return { screen: MENU.includes(name) ? name : 'home', args: {} }
}
/** Ways of the app still being gone, one after the other. What is drawn on the way is no place, and neither is the first question. */
let leads = 0, way = Promise.resolve()
const tellPlace = () => { if (S?.setup && !leads) markPlace(placeOf()) }
async function goPlace(at) {
  const { screen, args } = toPlace(at)
  if (screen !== 'member' || U.screen !== 'member' || args.id !== U.args.id) return go(screen, args)
  U.args.tab = args.tab
  redraw()
}
onPlace((at) => {
  // Before the first look at what is saved the place is only noted. After one that failed it is a new try.
  if (!S) { Object.assign(U, toPlace(at)); return turn && load() }
  leads++
  way = way.then(async () => {
    // An open dialog is left first, as with Esc. One with something typed asks, and may stay.
    await closeDialog()
    if (!openDialog && placeOf() !== at) await goPlace(at)
  }).catch(sayError).then(() => { leads--; tellPlace() })
})

/** One change, then everything is read again. Gives what the work gave, or `undefined` when it failed. */
async function run(work) {
  let out
  try { out = await work() } catch (e) { sayError(e) }
  await load()
  return out
}
/** Says what was done, with a way back for 8 seconds. `undo` is what the change returned. */
const sayDone = (text, undo) => say(text, { ms: 8000, act: undo ? [t('common.undo'), () => run(async () => { await call('undo', { id: undo }); say(t('common.undone')) })] : null })
/** The same, for what a change gave: also says how many automatic links came undone. */
const sayResult = (text, r) => r && sayDone(r.reheld > 0 ? `${text} · ${t('deposits.reheld', { n: r.reheld })}` : text, r.undo)
/** The whole workbook, as of the day on the screen. */
async function download(from = '') {
  say(t('common.downloading'), { ms: 60000 })
  try { const { file } = await call('export', { at: U.at, from }); await saveFile(file); say(t('common.downloaded')) } catch (e) { sayError(e) }
}

/** What the assistant changes shows up by itself. Open dialogs and what is being typed stay as they are. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { const r = await call('rev'); if (r.rev !== S.rev || r.today !== S.today) await load() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
// A file dropped beside the place for it would open in place of the plugin.
for (const kind of ['dragover', 'drop']) document.addEventListener(kind, (e) => { if (e.dataTransfer?.types.includes('Files')) e.preventDefault() })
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
    setTheme(m)
    U.active = m.active !== false
    placeFrom(m)
    // It comes again when the language changes: everything is drawn again, after the ways still being gone.
    way = way.then(load).then(() => openDialog?.again()).catch(sayError)
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  if (m.kind === 'files') SCREENS[U.screen]?.files?.(m.items)
  if (m.kind === 'route') placeFrom(m)
})
post({ kind: 'ready' })

// The frame, the clock that reads what runs, and the app's messages.
/** Points kept for the charts of now. */
const KEPT = 90
const S = {
  tab: 'processes', meta: null, live: null, past: [], failed: '', active: true,
  lost: false, mode: 'app', q: '', found: '', sort: { key: 'cpu', down: true }, open: new Set(), shut: new Set(), picked: new Set(), cursor: null, rows: [], rank: new Map(), still: false, scroll: 0, more: null,
  past_range: 'day', line: null, at: null, busy: [],
  ports: null, portFilter: { all: false, q: '' }, file: { path: '', found: null, told: '', busy: false },
}
/** Fills in what changes by itself. The frame around it stays, and with it focus, scrolling and a pressed button. */
const PAINT = new Set()
let held = false
/** Not while a button is down: a row made anew between press and release would lose the click. */
const paintAll = () => { if (!held) for (const f of PAINT) f() }
addEventListener('pointerdown', () => { held = true }, true)
for (const k of ['pointerup', 'pointercancel', 'blur']) addEventListener(k, () => { held = false }, true)
const SCREENS = { processes: viewProcesses, performance: viewPerformance, history: viewHistory, ports: viewPorts, files: viewFiles }

function redraw() {
  if (!S.meta || !S.live) return
  PAINT.clear()
  const root = byId('app'), on = document.activeElement
  const mark = root.contains(on) && on.dataset.k && !on.closest('.scrim') ? { k: on.dataset.k, start: on.selectionStart, end: on.selectionEnd } : null
  const main = root.querySelector('main'), top = main?.dataset.tab === S.tab ? main.scrollTop : 0
  const next = h('main', { 'data-tab': S.tab }, SCREENS[S.tab]())
  const nav = h('nav', { 'aria-label': t('name') }, Object.keys(SCREENS).map((k) => h('button', { type: 'button', class: S.tab === k ? 'on' : '', 'aria-current': S.tab === k ? 'page' : null, 'data-k': 'tab-' + k, onclick: () => go(k) }, t('tabs.' + k))))
  root.replaceChildren(nav, next, ...root.querySelectorAll('.scrim'))
  paintAll()
  next.scrollTop = top
  const back = mark && root.querySelector(`[data-k="${CSS.escape(mark.k)}"]`)
  back?.focus({ preventScroll: true })
  if (back && mark.start != null) try { back.setSelectionRange(mark.start, mark.end) } catch { /* not a text box */ }
  markPlace(S.tab)
}
/**
 * The app went back or forward, or opens the plugin at a place. A place is a tab: rows are chosen to act on, many at a time, and
 * go by themselves. An open window is left first, as with Esc.
 */
onPlace((at) => {
  document.querySelectorAll('.scrim header .icon').forEach((x) => x.click())
  go(Object.hasOwn(SCREENS, at) ? at : 'processes')
})
function go(tab) {
  S.tab = tab
  S.still = false
  redraw()
  if (tab === 'history') guard(readHistory())
  if (tab === 'ports') guard(readPorts())
}

let timer = 0, reading = false
/** Reads what runs, then waits. `now`: right away, after something was ended. */
async function tick(now = false) {
  clearTimeout(timer)
  if (reading) { if (now) timer = setTimeout(() => tick(true), 200); return }
  reading = true
  try {
    const first = !S.meta || !S.live
    S.meta ??= await call('base.meta')
    S.live = await call('processes.list')
    const m = S.live.machine
    if (S.past.at(-1)?.at !== S.live.at) S.past.push({ at: S.live.at, cpu: m.cpu, mem: m.mem_used, ...m.flow })
    S.past.splice(0, S.past.length - KEPT)
    S.failed = ''
    S.lost = false
    first ? redraw() : paintAll()
    // One of the chosen processes ended by itself: the panel is about something else now.
    if (S.lost) chosen()
  } catch (e) {
    const told = errorText(e)
    if (!S.live) byId('app').replaceChildren(h('main', { class: 'wait' }, h('h2', {}, told), btn(t('common.retry'), () => tick(true), 'primary')))
    else if (!S.failed) toast(told, 'error')
    S.failed = told
  }
  reading = false
  if (S.active) timer = setTimeout(tick, (S.failed ? 5 : S.meta?.refresh ?? 2) * 1000)
}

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
    S.active = m.active !== false
    byId('app').hidden = false
    // The app says `init` again when the language changes: what is open stays, in the new language.
    if (S.live) { redraw(); for (const again of WINDOWS) again() } else byId('app').replaceChildren(h('main', { class: 'wait' }, h('p', { class: 'soft' }, t('common.loading'))))
    S.meta = null
    tick(true)
  }
  if (m.kind === 'theme') { setTheme(m); paintAll() }
  if (m.kind === 'result') settle(m)
  if (m.kind === 'active') {
    S.active = m.active !== false
    // The settings may have changed while the screen was away.
    if (S.active) call('base.meta').then((v) => { S.meta = v; redraw(); tick(true) }).catch(() => tick(true))
    else clearTimeout(timer)
  }
  placeFrom(m)
})
addEventListener('resize', () => paintAll())
setInterval(() => { if (S.active && S.live && S.tab === 'history') readHistory().catch(() => {}) }, 60000)
post({ kind: 'ready' })

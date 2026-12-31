// The frame, what is read from the server, and the app's messages.
const TABS = ['inbox', 'requests', 'companies']
function go(tab, same = false) {
  if (S.tab !== tab) { S.data = {}; SEEN.main = 0 }
  if (!same) { S.open.request = null; S.open.company = null }
  S.tab = tab
  S.pop = null
  load(true)
}
let turn = 0, last = ''
/** Reads what the screen shows. Gives what draws it, or nothing when all of it is on the screen already. */
async function read(always = false) {
  const mine = ++turn, was = S.meta?.reading
  if (always) last = ''
  try {
    const meta = await call('base.meta')
    S.tab ??= meta.requests ? 'requests' : 'inbox'
    if (mine !== turn) return
    if (always && S.meta) { S.meta = meta; draw() }
    const data = await SCREENS[S.tab].load()
    if (mine !== turn) return
    const now = JSON.stringify([meta, data])
    if (now === last && !S.failed) return
    last = now
    S.meta = meta
    S.data = data
    S.failed = ''
    if (was && !meta.reading && S.tab !== 'inbox') tellEnd(was.id)
  } catch (e) {
    if (mine !== turn) return
    if (S.meta && !S.failed) toast(errorText(e), 'error')
    S.failed = errorText(e)
  }
  return () => {
    draw()
    if (!S.failed) markPlace(placeOf())
  }
}
const load = async (always = false) => { (await read(always))?.() }
/** `requests`, `requests/42`, `companies/7`, `inbox/texts`: the tab, and what is open in it. */
const placeOf = () => [S.tab, { inbox: S.inbox.show === 'waiting' ? null : S.inbox.show, requests: S.open.request, companies: S.open.company }[S.tab]].filter((x) => x != null).join('/')
/** The app went back or forward, or opens the plugin at a place. */
onPlace((at) => {
  // A box that saves when it is left is left first. An open window is closed, as with Esc.
  document.activeElement?.blur()
  const [tab, one] = at.split('/'), id = Number(one) || null
  if (TABS.includes(tab)) S.tab = tab
  else S.tab = !S.meta ? null : S.meta.requests ? 'requests' : 'inbox'
  S.inbox.show = tab === 'inbox' && ['handled', 'texts'].includes(one) ? one : 'waiting'
  S.open = { request: tab === 'requests' ? id : null, company: tab === 'companies' ? id : null }
  S.pop = null
  S.data = {}
  SEEN.main = 0
  if (S.meta) load(true)
})
async function tellEnd(id) {
  const x = (await call('inbox.texts').catch(() => [])).find((x) => x.id === id)
  if (x) toast(x.state === 'done' ? foundText(x) : t('texts.' + x.state, { done: x.done, total: x.total }), x.state === 'failed' ? 'error' : 'ok')
}
function viewApp() {
  if (!S.meta) return [h('main', { class: 'wait' }, S.failed ? empty(S.failed, '', btn(t('common.retry'), () => load(true), 'primary')) : h('p', { class: 'soft' }, t('common.loading')))]
  const m = S.meta
  return [
    viewSamples(),
    h('nav', { 'aria-label': t('name') }, TABS.map((k) => h('button', { type: 'button', class: S.tab === k ? 'on' : '', 'aria-current': S.tab === k ? 'page' : null, 'data-k': 'tab-' + k, onclick: () => go(k) }, t('tabs.' + k),
      k === 'inbox' && m.waiting ? h('i', {}, comma(m.waiting)) : null, k === 'inbox' && m.reading ? [spin(), h('small', {}, `${m.reading.done}/${m.reading.total}`)] : null))),
    h('main', { 'data-scroll': 'main' }, h('div', { class: 'page' }, SCREENS[S.tab].view())),
    viewPop(),
  ].filter(Boolean)
}

const quiet = () => { if (S.active && S.meta && !BUSY.size) refresh() }
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.isComposing && S.pop) closePop() })
setInterval(() => { if (S.meta?.reading || S.data.one?.summary_state === 'busy') quiet() }, 1500)
setInterval(quiet, 30000)
start({
  init(m) {
    S.active = m.active !== false
    byId('app').hidden = false
    placeFrom(m)
    draw()
    load(true)
  },
  reload: read,
  route: placeFrom,
  active(m) { S.active = m.active !== false; quiet() },
  tick: quiet,
})

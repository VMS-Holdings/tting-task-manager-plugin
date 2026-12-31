// The frame: the month, the organization, the three tabs, and what every change goes through. Each screen registers itself in
// `SCREENS` with `read()` (asks the server, gives back its data) and `draw(data)` (puts it into #main).
/** What is saved, from `state`. */
let S = null
/** What the open screen read. */
let D = null
/**
 * What only the screen knows. `at`: the open item, row or figure. `kind`: the table of the data tab. `dirty`: true while something
 * typed is not saved. `org` 0 is all of them, null leaves it to the server.
 */
const U = { tab: 'check', at: null, kind: 'members', org: null, month: null, filter: null, dirty: () => false, running: false, active: true }
const TABS = ['check', 'data', 'close']
let turn = 0

const closed = () => !!S?.closed
const placeNow = () => (U.tab === 'data' ? ['data', U.kind, U.at] : [U.tab, U.at]).filter((x) => x != null).join('/')
function setPlace(at) {
  const [tab, a, b] = at.split('/')
  U.tab = TABS.includes(tab) ? tab : 'check'
  if (U.tab === 'data') { U.kind = KINDS.includes(a) ? a : KINDS[0]; U.at = b ?? null } else U.at = a ?? null
  // The same place shows the same item, however the person came to it.
  if (!U.at) HERE.soft = null
  U.dirty = () => false
}
/** True when nothing typed would be lost, or the person lets it go. */
async function mayLeave() {
  if (U.dirty() && !await confirmAsk(t('ask.leave_title'), t('ask.leave_body'), t('ask.leave_yes'), true)) return false
  U.dirty = () => false
  return true
}
/** Goes to a place such as 'check/share-5' or 'data/bank_txs/12'. */
async function go(at) {
  if (!await mayLeave()) return
  const before = U.tab
  setPlace(at)
  await load(before !== U.tab)
}
async function setScope(change) {
  if (!await mayLeave()) return
  Object.assign(U, change, { at: null, filter: null })
  await load()
}

function drawTop() {
  document.title = t('name')
  const all = S.orgs.length > 1
  put('top',
    h('div', { class: 'month' },
      icoBtn('left', t('top.prev'), () => setScope({ month: moveMonth(S.month, -1) }), { id: 'month-prev' }),
      h('strong', { id: 'month-label' }, monthName(S.month)),
      icoBtn('right', t('top.next'), () => setScope({ month: moveMonth(S.month, 1) }), { id: 'month-next' })),
    S.orgs.length > 0 && h('select', { id: 'org', 'aria-label': t('top.org'), onchange: (e) => pickOrg(e.target.value) },
      all && h('option', { value: 0, selected: S.org === 0 }, t('top.all')),
      S.orgs.map((o) => h('option', { value: o.id, selected: S.org === o.id }, o.name)),
      S.org > 0 && h('option', { value: 'edit' }, t('top.edit_org')),
      h('option', { value: 'new' }, t('top.new_org'))),
    h('div', { class: 'tabs', role: 'tablist' }, TABS.map((name) => h('button', { class: 'tab', id: `tab-${name}`, type: 'button', role: 'tab', 'aria-selected': U.tab === name, onclick: () => go(name) }, t(`tab.${name}`)))),
    h('span', { class: 'gap' }),
    closed() && h('span', { class: 'pill fit' }, svg('lock', 12), t('state.closed_month')),
    btn(t('top.import'), () => openImport(), 'go', { id: 'import' }))
}
function pickOrg(value) {
  if (value !== 'new' && value !== 'edit') return setScope({ org: Number(value) })
  byId('org').value = S.org
  editOrg(value === 'edit' ? S.orgs.find((o) => o.id === S.org) : null)
}

/** `arrive`: the screen is another one, so it comes in with a short movement. */
function draw(arrive = false) {
  const at = document.activeElement
  const back = at && at !== document.body && again(at)
  drawTop()
  byId('main').className = 'main'
  SCREENS[U.tab].draw(D)
  if (arrive) byId('main').classList.add('arrive')
  byId('app').hidden = false
  // What was pressed is drawn anew: without this the keyboard would start from the top of the page after every press.
  if (back && document.activeElement === document.body) back()?.focus({ preventScroll: true })
  markPlace(placeNow())
}
async function read() {
  const s = await call('state', { org: U.org, month: U.month })
  const before = S
  S = s
  Object.assign(U, { org: s.org, month: s.month })
  try { return [s, await SCREENS[U.tab].read()] } catch (e) { S = before; throw e }
}
async function load(arrive = false) {
  const mine = ++turn
  try {
    const [s, d] = await read()
    if (mine !== turn) return
    S = s
    D = d
    draw(arrive)
  } catch (e) {
    if (mine !== turn) return
    if (S && D) return sayError(e)
    byId('app').hidden = false
    put('main', h('div', { class: 'blank' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => load(), 'go')))
  }
}
/** One change at a time, then what is saved is read again. A second press while it runs does nothing. True when it went through. */
async function run(work) {
  if (U.running) return false
  U.running = true
  document.body.setAttribute('aria-busy', 'true')
  let ok = true
  try { await work() } catch (e) { ok = false; sayError(e) }
  if (ok) await load()
  U.running = false
  document.body.removeAttribute('aria-busy')
  return ok
}

/** The app says when its assistant has changed something. An assistant outside the app has nobody to say it, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.running) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

onPlace((at) => {
  document.querySelector('dialog[open]')?.dispatchEvent(new Event('cancel', { cancelable: true }))
  if (!S) return setPlace(at)
  if (at !== placeNow()) mayLeave().then((ok) => { if (!ok) return markPlace(placeNow()); setPlace(at); load(true) })
})
start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    load()
  },
  route: placeFrom,
  files: (m) => importFiles(m.items),
  async reload() {
    const mine = ++turn
    const [s, d] = await read()
    // A form that is being filled in stays as it is: saving finds out whether its row has changed.
    return () => { if (mine !== turn) return; S = s; if (U.dirty()) return drawTop(); D = d; draw() }
  },
  active(m) { U.active = m.active !== false; peek() },
})

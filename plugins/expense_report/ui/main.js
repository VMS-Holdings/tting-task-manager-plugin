// The frame: the tabs, what is saved, and the app around it. Each screen draws itself from `S` and `U`.
const TABS = ['expenses', 'lines', 'reports', 'policy', 'journal']
const counts = { lines: () => S.lines.filter((l) => l.state === 'open').length, reports: () => S.reports.filter((r) => r.state === 'review').length }

function drawTabs() {
  put('tabs', TABS.map((k) => { const n = counts[k]?.(); return h('button', { class: 'tab', id: `tab-${k}`, type: 'button', role: 'tab', 'aria-selected': String(U.tab === k), onclick: () => open(k) }, t(`tab.${k}`), n > 0 && h('span', { class: 'count' }, comma(n))) }))
}
/** Shows a tab. What the screen should open there is set in `U` before. */
function open(tab) {
  if (U.tab !== tab) SCREENS[U.tab]?.leave?.()
  U.tab = tab
  put('over')
  draw()
}
/** Draws the tab again. The scroll of anything with an id or `data-scroll`, and the focus, stay where they were. */
function draw() {
  if (!S) return
  drawTabs()
  const view = byId('view')
  const tops = [...view.querySelectorAll('[data-scroll]')].map((e) => [e.dataset.scroll, e.scrollTop, e.scrollLeft])
  const at = view.contains(document.activeElement) ? document.activeElement : null
  const focus = at?.id
  const range = at && 'selectionStart' in at ? [at.selectionStart, at.selectionEnd] : null
  view.replaceChildren()
  SCREENS[U.tab]?.draw(view)
  for (const [name, top, left] of tops) { const e = view.querySelector(`[data-scroll="${name}"]`); if (e) { e.scrollTop = top; e.scrollLeft = left } }
  const again = focus && byId(focus)
  if (again) { again.focus({ preventScroll: true }); try { if (range?.[0] != null) again.setSelectionRange(...range) } catch { /* not a text field */ } }
  markHere()
}

// ---------- the place ----------
/** `reports/3`: the tab and what is open in it. The sheet lines are brought in with fills the screen, so it comes after it: `lines/import/cards/2`. */
const tabAt = () => [U.tab, { reports: U.report || (U.reviewing && 'review'), policy: U.policy ?? 'categories' }[U.tab]].filter(Boolean).join('/')
const placeOf = () => [tabAt(), U.sheet?.at()].filter(Boolean).join('/')
/** While the app leads, only where it ends is told, not what is closed on the way. */
const markHere = () => { if (!U.led) markPlace(placeOf()) }
/** Closes the windows over the screen, or over `sheet`, as Escape does. False when the person stays in one. */
async function closeWindows(sheet) {
  put('over')
  for (let w; (w = windows.at(-1)) && !(sheet && w.id === 'window-table');) { await w.ask(); if (windows.includes(w)) return false }
  return true
}
function openTab(at) {
  const [tab, id] = at.split('/')
  if (tab === 'policy') { SCREENS.policy.leave(); return openPolicy(id) }
  if (tab === 'reports' && id !== 'review') return openReport(Number(id) || null)
  if (tab === 'reports') Object.assign(U, { report: null, reviewing: true })
  open(TABS.includes(tab) ? tab : TABS[0])
}
async function openPlace(at) {
  const [under, sheet = ''] = at.split('/import/'), [to, step] = sheet.split('/')
  const same = under === tabAt() && to === U.sheet?.to
  if (!(await closeWindows(same))) return
  if (same) return U.sheet.go(step)
  if (under !== tabAt()) openTab(under)
  if (['cards', 'expenses'].includes(to)) openTable({ to })
}
async function leadTo(at) {
  U.led = true
  document.activeElement?.blur()
  try { await openPlace(at) } finally { U.led = false; markHere() }
}
onPlace((at) => { if (S) leadTo(at); else U.at = at })

// ---------- the state ----------
let turn = 0
async function load() {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    return put('view', h('div', { class: 'blank' }, h('h2', {}, errorText(e)), btn(t('error.retry'), load)))
  }
  if (mine !== turn) return
  S = s
  byId('app').hidden = false
  if (U.at) { const { at } = U; U.at = null; await leadTo(at) }
  draw()
  for (const w of [...windows]) w.saved?.()
}
/** One change, then what is saved is read again. Gives what the work gave, or undefined when it failed. */
async function run(work) {
  let out
  try { out = await work() } catch (e) { sayError(e) }
  await load()
  return out
}
/** What the assistant changes, and what is read in the back, shows up by itself. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await load() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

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
    byId('tabs').setAttribute('aria-label', t('tab.label'))
    setTheme(m)
    U.active = m.active !== false
    load()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  if (m.kind === 'files' && S) takeFiles(m.items)
  placeFrom(m)
})
/** Files dropped anywhere: receipts are read, tables are brought in. */
function takeFiles(items) {
  const top = windows.at(-1)
  if (top?.files) return top.files(items)
  if (U.tab === 'reports' && U.report && SCREENS.reports.files) return SCREENS.reports.files(items)
  const tables = items.filter((f) => /\.(xlsx?|csv|tsv|txt)$/i.test(f.name))
  if (tables.length) openTable({ file: tables[0], to: U.tab === 'expenses' ? 'expenses' : 'cards' })
  else openReceipts(items)
}
addEventListener('dragover', (e) => e.preventDefault())
addEventListener('drop', async (e) => { e.preventDefault(); if (!S || !e.dataTransfer.files.length) return; try { takeFiles(await Promise.all([...e.dataTransfer.files].map(readFile))) } catch (x) { sayError(x) } })
post({ kind: 'ready' })

// The frame: tabs, the band of the sample, the first time, and what the app says.
const TABS = [['reports', 'report'], ['attendance', 'calendar'], ['exams', 'pen'], ['roster', 'people']]
const SCREENS = { reports: () => Reports, attendance: () => Attendance, exams: () => Exams, roster: () => Roster }
let turn = 0

function drawFrame() {
  put('top', h('div', { class: 'top' },
    h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('tab.label') }, TABS.map(([name, icon]) =>
      h('button', { id: `tab-${name}`, class: 'tab', type: 'button', role: 'tab', 'aria-selected': String(U.tab === name), onclick: () => goTab(name) }, svg(icon), t(`tab.${name}`)))),
    h('span', { class: 'gap' }), btn(t('import.open'), () => Importer.open(), '', { id: 'open-import', icon: 'file' })))
  put('band', S.sample && h('div', { class: 'band' }, h('span', {}, t('sample.on')), link(t('sample.clear'), clearSample, { id: 'clear-sample' })))
}
function drawWelcome() {
  const art = h('div')
  art.innerHTML = WELCOME
  put('screen', h('div', { class: 'card welcome' }, art, h('h1', {}, t('welcome.title')), h('p', { class: 'hint' }, t('welcome.body')),
    h('div', { class: 'row', style: 'flex-wrap:wrap;justify-content:center' },
      btn(t('welcome.file'), () => Importer.open(), 'main big', { id: 'start-import', icon: 'file' }),
      btn(t('welcome.sample'), loadSample, 'big', { id: 'start-sample' })),
    link(t('welcome.hand'), () => goTab('roster'), { id: 'start-hand' })))
}
const welcoming = () => S.empty && !S.form && U.tab === 'reports'
async function drawScreen() {
  drawFrame()
  drawing++
  try { await (welcoming() ? drawWelcome() : SCREENS[U.tab]().draw()) } finally { drawing--; marked() }
}
function goTab(name) {
  U.tab = name
  drawScreen()
}

// ---------- the place ----------
/** `exams/12`: the tab, and what the person opened in it. What a tab opens by itself belongs to the tab. */
const placeOf = () => [U.tab, SCREENS[U.tab]().inside?.()].filter((x) => x != null).join('/')
/** Over 0 while a tab is read or the app leads somewhere: what is passed on the way there is no place. */
let drawing = 0
const marked = () => { if (!drawing) markPlace(placeOf()) }
onPlace(async (at) => {
  const [name, id] = at.split('/')
  const tab = SCREENS[name] ? name : TABS[0][0]
  const what = !id ? null : /^\d+$/.test(id) ? Number(id) : id
  if (!S) { U.tab = tab; return SCREENS[tab]().go?.(what) }
  drawing++
  try {
    document.querySelector('.menu')?.remove()
    // An open window is left first, as with Esc.
    for (let top; (top = windows.at(-1));) { await top.close(); if (windows.includes(top)) return }
    if (await SCREENS[tab]().go?.(what) === false) return
    U.tab = tab
    let read
    keeping(byId('screen'), () => { read = drawScreen() })
    await read
  } catch (e) { sayError(e) } finally { drawing--; marked() }
})

const loadSample = once(async () => { await call('sample.load'); await reload() })
const clearSample = once(async () => {
  const { extra } = await call('sample.count')
  const body = [t('sample.clear_body'), extra > 0 && t('sample.clear_extra', { n: extra })].filter(Boolean).join(' ')
  if (!(await confirmAsk(t('sample.clear_title'), body, t('common.delete'), true))) return
  await call('sample.clear')
  await reload()
  say(t('sample.cleared'))
})

// ---------- the state ----------
/** Reads what is saved again and lets the open screen follow. */
async function reload() {
  const mine = ++turn
  let s
  try { s = await call('state') } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    return put('screen', h('div', { class: 'card welcome' }, h('p', {}, errorText(e)), btn(t('common.retry'), reload)))
  }
  if (mine === turn) return follow(s)
}
async function follow(s) {
  const before = S && welcoming()
  const opening = !S
  S = s
  byId('app').hidden = false
  if (opening || before || welcoming()) return drawScreen()
  drawFrame()
  await SCREENS[U.tab]().refresh()
}
/** Changes made by an assistant outside the app, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await refresh()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
addEventListener('dragover', (e) => e.preventDefault())
addEventListener('drop', (e) => {
  e.preventDefault()
  if (S && e.dataTransfer?.files.length) Importer.open({ files: [...e.dataTransfer.files] })
})
start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    if (S) drawScreen()
    reload()
  },
  async reload() {
    const mine = ++turn
    const s = await call('state')
    // Each screen reads its own rows and puts the person back where they were itself, so it draws once the common code is done.
    return () => { if (mine === turn) queueMicrotask(() => follow(s).catch(sayError)) }
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
  files(m) { if (S && m.items?.length) Importer.open({ items: m.items }) },
})

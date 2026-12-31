// Reads what is saved and draws it. Everything on the screen is drawn from `S`, `R` and `U`.
let turn = 0

function paint() {
  if (!S) return
  // It is said on that tab only, so it holds there only.
  if (U.at !== 'finance') U.thousand = false
  put('app', U.at === 'home' || !R ? home() : frame())
  showHeld(byId('app'))
  drawEvidence()
  if (BOX?.live) redrawBox()
  markPlace(U.at === 'home' ? 'reports' : `reports/${U.id}/${U.at}`)
}
const draw = () => drawAround(paint)
/** Reads everything the screen shows and gives the function that draws it. */
async function read() {
  const mine = ++turn
  const id = U.id
  const [s, r, e] = await Promise.all([call('state'), id && call('report', { id }), id && U.evidence && call('evidence', { id, key: U.evidence.key }).catch(() => null)])
  if (id && id === U.id && AFTER[U.at]) await AFTER[U.at]()
  return () => {
    if (mine !== turn) return
    S = s
    if (id === U.id) { R = r || null; if (U.evidence) U.evidence = e }
    paint()
  }
}
async function reload() {
  try { return await read() } catch (e) {
    if (String(e?.message ?? e).includes('error.no_report')) { await lost(); return null }
    throw e
  }
}
async function first(at) {
  try {
    S = await call('state')
    if (at) await toPlace(at)
    draw()
  } catch (e) { put('app', h('div', { class: 'home' }, h('div', { class: 'note bad' }, h('span', {}, errorText(e)), btn(t('error.retry'), () => first(at), '', { id: 'retry' })))) }
}
/** `reports` or `reports/7/finance`. What is not there any more leads to the list. */
async function toPlace(at) {
  const [, id, tab] = at.split('/')
  const there = S?.reports.some((r) => r.id === Number(id))
  if (!there || !TABS[tab]) { Object.assign(U, { at: 'home', id: null }); R = null; return }
  if (U.id === Number(id) && R) { U.at = tab; await AFTER[tab]?.(); return }
  await loadReport(Number(id), tab)
}
let started = null
onPlace((at) => { if (S) toPlace(at).then(draw, sayError); else started = at })

/** The app says when its assistant has changed something. An assistant outside the app has nobody to say it, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || U.saving) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

start({
  init(m) {
    U.active = m.active !== false
    placeFrom(m)
    if (S) return void refresh()
    first(started)
  },
  route: placeFrom,
  reload,
  active(m) { U.active = m.active !== false; peek() },
})

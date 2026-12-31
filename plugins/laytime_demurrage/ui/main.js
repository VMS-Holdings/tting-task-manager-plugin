// What the screen is drawn from: `S` is what the server said last, `U` what only the screen knows. Then loading, places and the app.
const S = { list: null, view: null, paper: null, rev: null }
const U = { view: 'list', id: null, tab: 'actual', sel: null, look: 'time', pick: null, edit: null, rec: null, more: false, tiers: null, noting: null, folded: new Set(), drag: null, gone: false, terms: [], zoom: null, q: '', sort: 'updated', desc: true, shown: 100, active: true }
const chosenAt = new Map()

/** The empty places of a screen, made when it is another one than before. */
function frame(name, build) {
  const app = byId('app')
  if (app.dataset.view === name && app.dataset.lang === lang) return
  Object.assign(app.dataset, { view: name, lang })
  if (name !== 'calc') delete app.dataset.tab
  app.replaceChildren(...build())
}
function draw() {
  if (U.view === 'list') { if (S.list) drawList(); return markPlace('') }
  if (U.gone) return drawGone()
  if (!S.view) return
  if (U.view === 'paper') drawPaper()
  else drawCalc()
  chosenAt.set(U.id, U.sel)
  markPlace(`calc/${U.id}/${U.view === 'paper' ? 'paper' : U.tab}`)
}

// ---------- loading ----------
let turn = 0
async function load() {
  const mine = ++turn
  const { view, id } = U
  if (view === 'list') {
    const s = await call('list', { ...(U.q && { q: U.q }), sort: U.sort, desc: U.desc })
    await quiet()
    if (mine !== turn || U.view !== 'list') return
    S.list = s
    S.rev = s.rev
    return draw()
  }
  const { rev } = await call('rev')
  const [v, terms, paper] = await Promise.all([call('open', { id }), call('terms'), view === 'paper' ? call('paper', { id }) : null])
  await quiet()
  // An answer that was asked for before the person changed something is older than what is on the screen.
  if (mine !== turn || U.id !== id || (inLine && S.view)) return
  Object.assign(S, { view: v, rev })
  if (paper) S.paper = paper
  U.terms = terms.rows
  if (!U.sel) U.sel = chosenAt.get(id) ?? v.calc.pools[0]?.id ?? v.calc.ports[0].id
  draw()
}
async function reload() {
  try { await load() } catch (e) {
    if (U.id && isGone(e, U.id)) return
    if (U.view === 'list' ? S.list : S.view) return sayError(e)
    frame('failed', () => [h('div', { class: 'none' }, h('p', { role: 'alert' }, errorText(e)), h('div', { class: 'do' }, btn(t('do.retry'), () => { delete byId('app').dataset.view; reload() }, 'main'), U.id && btn(t('do.back'), leave)))])
  }
}
/** The calculation as it is now, for when a change was refused because the screen was behind. */
async function reopen() {
  const id = U.id
  try { const v = await call('open', { id }); await take(id, v) } catch (e) { if (!isGone(e, id)) sayError(e) }
}

// ---------- from place to place ----------
function clean(id) { Object.assign(U, { id, sel: id ? chosenAt.get(id) ?? null : null, pick: null, edit: null, rec: null, tiers: null, noting: null, gone: false, more: false }); S.view = S.paper = null; if (WIN) shutWin(); closeMenu() }
function go(id, tab = 'actual') { clean(id); Object.assign(U, { view: 'calc', tab, look: 'time' }); return reload() }
/** A calculation that was just made: its answer is all that is needed to show it. */
function opened(v) { clean(v.calc.id); Object.assign(U, { view: 'calc', tab: 'actual', look: 'time', sel: v.calc.pools[0]?.id ?? v.calc.ports[0].id }); S.view = v; draw() }
function leave() { clean(null); U.view = 'list'; if (S.list) draw(); return reload() }
function back() { if (U.view === 'paper') { U.view = 'calc'; draw(); reload() } else leave() }

function drawGone() {
  const old = S.view?.calc
  frame('gone', () => [h('div', { class: 'none' }, h('h1', {}, t('calc.gone')), h('p', {}, t('calc.gone_body')), h('div', { class: 'do' }, old && btn(t('calc.gone_new'), () => again1(old), 'main', { id: 'gone-new' }), btn(t('do.back'), leave)))])
}
/** Makes the calculation once more out of what is on the screen, with what was typed and not saved. */
const again1 = (old) => once(async () => {
  const { id, v, sample, ...set } = structuredClone(old)
  for (const [key, e] of DRAFTS) {
    if (!key.startsWith(`${id}|`)) continue
    const path = key.slice(key.indexOf('|') + 1).split('/')
    let o = path[0] === 'port' || path[0] === 'pool' ? set[`${path[0]}s`].find((x) => x.id === path[1]) : set
    for (const k of path.length > 1 ? path.slice(2, -1) : []) o = o?.[k]
    if (o && e.value !== undefined) o[path.at(-1)] = e.value
    DRAFTS.delete(key)
  }
  opened(await call('create', { set }))
})

/** The app has said `init` and what it asked for is on its way, so a place that comes now is a move of its own. */
let ready = false
onPlace((at1) => {
  const [what, id, tab] = at1.split('/')
  if (what !== 'calc' || !/^\d+$/.test(id ?? '')) { if (U.view !== 'list') leave(); return }
  const paper = tab === 'paper', next = tab === 'estimate' ? 'estimate' : 'actual'
  if (String(U.id) !== id) clean(Number(id))
  Object.assign(U, { view: paper ? 'paper' : 'calc', ...(!paper && { tab: next }) })
  if (S.view) draw()
  if (ready) reload()
})

// ---------- the keys of the whole screen ----------
addEventListener('keydown', (e) => {
  if (!(e.metaKey || e.ctrlKey) || e.altKey || e.key.toLowerCase() !== 'z' || WIN || !S.view || U.gone || U.view === 'list') return
  // In a field where the person has typed something the field takes its own back.
  if (e.target.matches?.('textarea, input:not([type="checkbox"])') && (e.target.id === 'edit' || TYPED.field === e.target)) return
  e.preventDefault()
  const way = e.shiftKey ? 'redo' : 'undo'
  if (S.view[way]) step(way)
})

// ---------- changes from elsewhere ----------
let peeking = false
async function peek() {
  if (!U.active || document.hidden || peeking || inLine || U.gone || (U.view === 'list' ? !S.list : !S.view)) return
  peeking = true
  try { const { rev } = await call('rev'); if (rev !== S.rev && !inLine) await reload() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

start({
  init(m) { U.active = m.active !== false; ready = false; placeFrom(m); ready = true; if (S.list || S.view) draw(); reload() },
  route: placeFrom,
  // `core.js` would put the text of the field in use back by its place among its neighbours; the drafts do it by name.
  async reload() { if (U.gone) return; await reload() },
  active(m) { U.active = m.active !== false; peek() },
})

// Where the person is, what is read for it, and drawing it again. Each screen is `screen(name, { load(rest), draw(data, rest) })`.
const S = { meta: null, digits: 2, utc: false, at: '', data: null, failed: null, active: true, bar: false }
const SCREENS = {}
function screen(name, one) { SCREENS[name] = one }
const TABS = ['estimates', 'voyages', 'compare', 'vessels', 'ports']
let turnNo = 0

/** `estimates/3/12` → the screen `sheet` with its ids. */
function where(at) {
  const [a, ...rest] = at.split('/')
  if (!a) return ['estimates', []]
  if (a === 'estimates' && rest.length) return [rest[2] === 'paper' ? 'paper' : 'sheet', rest]
  if (a === 'voyages' && rest.length) return [rest[1] === 'paper' ? 'paper' : rest[1] === 'terms' || rest[3] === 'terms' ? 'sheet' : 'voyage', rest]
  return [SCREENS[a] ? a : 'estimates', rest]
}
const nav = () => {
  const on = where(S.at)[0]
  return h('nav', { class: 'nav' }, TABS.map((name) => h('button', { type: 'button', id: `tab-${name}`, 'aria-current': on === name ? 'page' : null, onclick: () => go(name === 'estimates' ? '' : name) }, t(`tab.${name}`))),
    h('span', { class: 'gap' }), icoBtn('cog', t('settings.open'), () => openSettings(), { id: 'open-settings' }))
}

/** Goes to a place and reads it. `data` given: it is what the place shows, already read. */
async function go(at, { data = null, instead = false } = {}) {
  W.open?.close(true, true)
  BASE.clear()
  if (at !== S.at) CLASH.clear()
  S.at = at
  markPlace(at, instead)
  const mine = ++turnNo
  if (data) { Object.assign(S, { data, failed: null }); return redraw(true) }
  const [name, rest] = where(at)
  const slow = setTimeout(() => { if (mine === turnNo) { Object.assign(S, { data: null, failed: null }); redraw(true) } }, 250)
  try {
    const got = await SCREENS[name].load(rest)
    if (mine === turnNo) Object.assign(S, { data: got, failed: null })
  } catch (e) { if (mine === turnNo) Object.assign(S, { data: null, failed: e }) }
  clearTimeout(slow)
  if (mine === turnNo) redraw(true)
}
/** Draws what `S` holds. `fresh`: another place, so the scroll starts at the top. */
function redraw(fresh = false) {
  const paint = () => {
    const [name, rest] = where(S.at), app = byId('app')
    app.className = S.at.startsWith('voyages') ? 'voy' : ''
    app.dataset.screen = name
    if (S.failed) return app.replaceChildren(nav(), h('div', { class: 'scroll' }, h('div', { class: 'empty' }, svg('warn', 28), h('h2', {}, errorText(S.failed)), h('div', { class: 'bar' }, btn(t('act.retry'), () => go(S.at), 'main', { id: 'retry' }), S.at && btn(t('act.to_list'), () => go(S.at.startsWith('voyages') ? 'voyages' : ''))))))
    if (!S.data) return app.replaceChildren(nav(), h('div', { class: 'scroll' }, h('div', { class: 'note', role: 'status' }, spin(), h('span', {}, t('act.reading')))))
    app.replaceChildren(...[SCREENS[name].draw(S.data, rest)].flat(Infinity).filter(Boolean))
  }
  fresh ? paint() : drawAround(paint)
}
/** The rows a list asks for next, or a new search, without leaving the place. */
async function search(args) { const [name, rest] = where(S.at), mine = ++turnNo; try { const got = await SCREENS[name].load(rest, args); if (mine === turnNo) { S.data = got; redraw() } } catch (e) { sayError(e) } }

let line = Promise.resolve()
/** One change after another, in the order they were made. */
function inTurn(work) { const next = line.then(work); line = next.catch(() => {}); return next }
/**
 * Asks the server for a change of the sheet that is open and draws the answer. `method` answers with a View, or with the cells
 * somebody else changed meanwhile, which are then asked about where they are.
 */
function change(method, args = {}, { at = S.at } = {}) {
  return inTurn(async () => {
    const v = await call(method, { ...(S.data?.doc ? { doc: S.data.doc } : {}), ...args })
    if (v.conflicts) { for (const c of v.conflicts) CLASH.set(c.path, { now: c.now, mine: args.sets?.find((x) => x.path === c.path)?.new }); await refresh(); return v }
    if (S.at === at && v.body && (!S.data?.doc || S.data.doc === v.doc)) { S.data = opened(v); redraw(); told(v) }
    look()
    return v
  })
}
/** The value at a path of the body, by the ids of the rows. */
const at_ = (body, path) => path.split('/').reduce((o, k) => o == null ? null : Array.isArray(o) ? o.find((x) => x.id === k) : o[k], body) ?? null
/** Saves one cell of the open sheet. `old` is what the person saw when they began to write. */
function setCell(value, path, force = false, old = BASE.has(path) ? BASE.get(path) : at_(S.data.body, path)) {
  CLASH.delete(path)
  BASE.delete(path)
  return change('doc.set', { sets: [{ path, ...(force ? {} : { old }), new: value }] })
}
/** Takes back exactly the change that `v` is the answer to, wherever the person is by then. */
const undoOf = ({ doc, seq }) => () => inTurn(async () => { const got = await call('doc.undo', { doc, seq }); await refresh(); if (got.skipped) say(t('note.skipped', { n: got.skipped })) }).catch(sayError)
const noteText = (v) => (v.notes ?? []).map((n) => t(n.key, n.vars))
function told(v) { for (const n of v.notes ?? []) say(t(n.key, n.vars), n.undo ? { act: [t('act.undo'), undoOf(v)], ms: 10000 } : {}) }
/** A kept moment is read only until the person says that it is to be corrected. */
const opened = (v) => v.doc && TRIP.fixing === v.doc && v.voyage?.state !== 'done' ? { ...v, readonly: false } : v
const isMark = (v) => !!v.doc?.startsWith('milestone:')

/** One press at a time for what is not a cell. */
let busy = false
async function run(work) { if (busy) return; busy = true; try { return await work() } catch (e) { sayError(e) } finally { busy = false } }

async function meta() { const m = await call('state'); S.meta = m; S.digits = m.settings.digits; return m }
/** Remembers the revision after our own change, so that it is not taken for somebody else's. */
let looking = 0
async function look() { const mine = ++looking; try { const m = await call('state'); if (mine === looking) { S.meta = m; S.digits = m.settings.digits } } catch (e) { console.error(e) } }

/** Settings of the plugin itself; the AI model is in the app's own settings. */
function openSettings() {
  const s = S.meta.settings
  const keep = (key) => async (value) => { await call('settings.set', { key, value }); await meta(); me.redraw(body()) }
  const body = () => { const now = S.meta.settings; return h('div', { class: 'form' },
    h('label', {}, h('span', {}, t('settings.currency')), cell({ path: 'set-currency', kind: 'text', value: now.currency, most: 3, label: t('settings.currency'), save: keep('currency'), cls: 'boxed' })),
    h('label', {}, h('span', {}, t('settings.alert')), cell({ path: 'set-alert', value: now.alert, label: t('settings.alert'), save: keep('alert'), cls: 'boxed' })),
    h('p', { class: 'dim' }, t('settings.alert_desc'))) }
  const me = win({ title: t('settings.open'), w: 480, h: 300, body: body(), foot: [btn(t('trash.open'), openTrash, 'quiet', { id: 'open-trash' }), h('span', { class: 'gap' }), btn(t('act.close'), () => me.close())] })
  return s
}
async function openTrash() {
  const read = async () => (await call('trash.list')).rows
  const body = (rows) => rows.length ? h('div', { class: 'lines' }, rows.map((r) => h('div', { 'data-id': `${r.kind}-${r.id}` }, h('span', {}, h('b', {}, r.name), ' ', h('small', { class: 'dim' }, `${t(`trash.${r.kind}`)} · ${ago(r.at)}`)), btn(t('trash.back'), () => run(async () => { await call('trash.restore', { kind: r.kind, id: r.id }); me.redraw(body(await read())); refresh() }), 'small')))) : h('p', { class: 'dim' }, t('trash.none'))
  const rows = await read().catch((e) => { sayError(e); return [] })
  const me = win({ title: t('trash.open'), w: 560, h: 460, body: body(rows), foot: [h('span', { class: 'dim' }, t('trash.kept')), h('span', { class: 'gap' }), rows.length > 0 && btn(t('trash.empty'), () => run(async () => {
    if (!await confirmAsk(t('trash.empty_title'), t('trash.empty_body', { n: rows.length }), t('trash.empty'), true)) return
    await call('trash.empty')
    me.close(true)
    refresh()
  }), '', { id: 'empty-trash' }), btn(t('act.close'), () => me.close())] })
}

/** The app says when its assistant changed something. One outside the app has nobody to say it, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S.meta || !S.active || document.hidden || peeking) return
  peeking = true
  try { if ((await call('rev')).rev !== S.meta.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
addEventListener('keydown', (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'z' && S.data?.doc && !W.open) {
    const f = document.activeElement
    if (TYPED.field === f && f?.matches('input, textarea')) return
    e.preventDefault()
    run(async () => { const v = await change(e.shiftKey ? 'doc.redo' : 'doc.undo'); if (v.skipped) say(t('note.skipped', { n: v.skipped })) })
  }
  if (e.key === 'F9' && where(S.at)[0] === 'sheet') { e.preventDefault(); byId('fill-distance')?.click() }
})


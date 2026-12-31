// The frame: what is saved (`S`, the answer of `state`), the open part (`U.part`), where the person is, and drawing it all.
let S = null
const TABS = ['parts', 'history', 'setup']
const U = {
  tab: 'parts', id: null, view: 'drawing', part: null, // view: drawing, cost, similar
  job: null, archive: false, setup: 'processes', rule: null,
  q: '', status: '', customer: '', limit: 200, side: null, active: true, focus: null, failed: null,
}
const NARROW = 720
let turn = 0

// ---------- where the person is ----------
const placeOf = () => {
  if (U.tab === 'parts') return U.id ? `parts/${U.id}${U.view === 'drawing' ? '' : `/${U.view}`}` : 'parts'
  if (U.tab === 'history') return U.job ? `history/${U.job}` : U.archive ? 'archive' : 'history'
  return `setup/${U.setup}${U.setup === 'rules' && U.rule ? `/${U.rule}` : ''}`
}
/** Goes to a place by its name and draws it: `parts/42/cost`, `history/7`, `setup/rules`. */
function go(at) {
  const to = Number(at.split('/')[1]) || null
  if (formDirty() && (/^parts/.test(at) || !at) && to !== U.id) return dropForm().then((ok) => (ok ? go(at) : null))
  settle(at)
  for (const row of document.querySelectorAll('#part-list [data-id]')) row.setAttribute('aria-current', String(Number(row.dataset.id) === U.id))
  return load()
}
function settle(at) {
  const [tab, a, b] = at.split('/')
  if (tab === 'parts' || !tab) Object.assign(U, { tab: 'parts', id: Number(a) || null, view: ['cost', 'similar'].includes(b) ? b : 'drawing' })
  else if (tab === 'history' || tab === 'archive') Object.assign(U, { tab: 'history', archive: tab === 'archive', job: Number(a) || null })
  else if (tab === 'setup') Object.assign(U, { tab, setup: ['processes', 'materials', 'rules', 'defaults'].includes(a) ? a : 'processes', rule: Number(b) || null })
  if (U.part && U.part.id !== U.id) { U.part = null; leaveDrawing() }
}
const openPart = (id, view = 'drawing') => go(`parts/${id}${view === 'drawing' ? '' : `/${view}`}`)

// ---------- the server ----------
/**
 * Takes in what a method answered: a new `part` takes the place of the open one and is drawn, `conflict` and `gone` open a dialog.
 * `again(rev)` sends it once more, for "save mine". `mine` is what was sent, to show it beside what is there now.
 */
function take(answer, again, mine, kept) {
  const fine = takeIn(answer, again, mine, kept)
  if (fine && answer?.part?.id === U.id) draw()
  return fine
}
function takeIn(answer, again, mine = {}, kept) {
  if (answer?.gone) { goneDialog(mine); load(); return false }
  if (answer?.conflict) { conflictDialog(answer.conflict, again, mine, kept); return false }
  if (U.id && answer?.part?.id === U.id) { turn++; U.part = answer.part }
  return true
}
// Two fields left one after the other: the second was sent with the `rev` from before the first was saved. Only what this screen saved
// itself is followed here, so that a change of somebody else still counts as one.
const SAVED = new Map()
const ROWS = { part: (p) => [p], operation: (p) => p.cost.operations, material_line: (p) => p.cost.materials, price: (p) => p.cost.lines, finding: (p) => p.findings, review: (p) => p.reviews }
const revKey = (method, args, rev) => `${method === 'price.confirm' || method === 'actuals.save' ? 'part' : method.split('.')[0]} ${args.id ?? args.part} ${rev}`
let line = Promise.resolve()
const flying = new Map()
/**
 * Calls a method that changes something, takes in the answer and draws. null when it failed or was refused: the person has been told.
 * `then.saved(answer)` runs when it is saved, also when that comes later by "save mine", and `then.kept()` when the person takes the
 * value that is there now. A window that stays open uses both, to close or to take the new `rev`.
 */
function send(method, args = {}, then = {}) {
  const same = `${method} ${JSON.stringify(args)}`
  if (flying.has(same)) return flying.get(same)
  const work = line.then(() => sendNow(method, args, then)).finally(() => flying.delete(same))
  line = work
  flying.set(same, work)
  return work
}
async function sendNow(method, args, then) {
  try {
    let { rev } = args
    while (rev != null && SAVED.has(revKey(method, args, rev))) rev = SAVED.get(revKey(method, args, rev))
    const answer = await call(method, rev == null ? args : { ...args, rev })
    const fine = takeIn(answer, (now) => send(method, { ...args, rev: now }, then), args, then.kept)
    if (fine && rev != null && answer?.part?.rev) {
      const kind = revKey(method, args, rev).split(' ')[0]
      const now = ROWS[kind]?.(answer.part).find((r) => r.id === (args.id ?? args.part))
      if (now && now.rev !== rev) SAVED.set(revKey(method, args, rev), now.rev)
    }
    // A line that is put back has the `rev` it had then: what was learned since does not lead on from it.
    if (fine && /\.(undo|restore)$/.test(method)) SAVED.clear()
    if (fine) then.saved?.(answer)
    // An answer without the part, such as that of `read.start`, may still have changed it.
    await load(answer?.part?.id === U.id)
    return fine ? answer : null
  } catch (e) { sayError(e); return null }
}
/** Changes the open part. `rev` only when the change was begun with an older one. */
const change = (set, rev = U.part.rev) => send('part.change', { id: U.part.id, rev, set })

const PAGE = 200
/** The list as far as the person has opened it, 200 at a time. A part that moved on between two answers is there once. */
async function askState() {
  const ask = (offset) => call('state', { q: U.q, status: U.status, customer: U.customer, limit: PAGE, offset })
  const all = await ask(0), rows = new Map(all.parts.map((r) => [r.id, r]))
  for (let at = PAGE; all.more && at < U.limit; at += PAGE) {
    const next = await ask(at)
    for (const r of next.parts) rows.set(r.id, r)
    all.more = next.more
  }
  return { ...all, parts: [...rows.values()] }
}
/** Reads what the screen shows. `quiet`: the open part is known already. */
async function read(quiet = false) {
  const id = U.tab === 'parts' ? U.id : null
  let [s, p] = await Promise.all([askState(), id && !(quiet && U.part) ? call('part', { id }) : null])
  let first = false
  if (U.tab === 'parts' && !U.id && innerWidth > NARROW && s.parts.length) {
    first = s.parts[0].id
    p = await call('part', { id: first })
  }
  return { s, p, first, id }
}
function takeState({ s, p, first, id }) {
  S = s
  U.failed = null
  if (first && !U.id) Object.assign(U, { id: first, view: 'drawing' })
  if (p?.gone && U.id === (first || id)) {
    const typed = TYPED.field?.isConnected && TYPED.field.closest('.work') ? TYPED.field.value : ''
    Object.assign(U, { id: null, part: null })
    goneDialog(typed ? { typed } : {})
  } else if (p?.part && p.part.id === U.id) U.part = p.part
  return first
}
async function load(quiet = false) {
  const mine = ++turn
  const late = setTimeout(() => { if (S && mine === turn && U.tab === 'parts' && U.id && !U.part) draw() }, 200)
  try {
    const got = await read(quiet)
    if (mine !== turn) return
    const first = takeState(got)
    draw(!!first)
  } catch (e) {
    if (S) return sayError(e)
    U.failed = errorText(e)
    draw()
  } finally { clearTimeout(late) }
}

// ---------- somebody else changed or deleted it ----------
const nameOfField = (key) => { const k = `app.field.${key}`; return t(k) === k ? key : t(k) }
const CHOSEN = { place: 'price.scope', scope: 'price.scope', method: 'cost.method', mode: 'price.mode', outcome: 'history.outcome' }
/** A line of a cost, of a process or of actual times: its name and what is written in it. */
function rowText(o) {
  const name = o.name ?? U.part?.cost.operations.find((x) => x.id === o.id)?.name ?? o.text
  const rest = Object.entries(o).filter(([k, x]) => x != null && x !== '' && (/_(cs|e4|bp)$/.test(k) || ['bp', 'place', 'crew'].includes(k))).map(([k, x]) => (k === 'place' ? valueOf(k, x) : `${nameOfField(k)} ${valueOf(k, x)}`))
  return [name, rest.join(', ')].filter(Boolean).join(': ')
}
function valueOf(key, v) {
  if (v == null || v === '') return t('app.nothing')
  if (typeof v === 'string' && CHOSEN[key]) { const k = `${CHOSEN[key]}.${v}`; return t(k) === k ? v : t(k) }
  if (key === 'cases' && typeof casesText === 'function') return casesText(v) || t('app.nothing')
  if (key === 'answers' && typeof answerWords === 'function') return v.map(answerWords).join('\n') || t('app.nothing')
  if (key === 'value' && typeof v === 'object') return Object.entries(v).filter(([, x]) => x != null && typeof x !== 'object').map(([k, x]) => `${nameOfField(k)} ${x}`).join(', ')
  if (key === 'status') return t(`part.status.${v}`)
  if (key === 'process_id' || key === 'material_id' || key === 'process' && typeof v === 'number') return (key === 'material_id' ? S.materials : S.processes).find((x) => x.id === v)?.name ?? t('app.nothing')
  if (Array.isArray(v)) return v.map((x) => (typeof x === 'number' ? num(x) : typeof x === 'object' ? rowText(x) : x)).join(typeof v[0] === 'object' ? '\n' : ', ') || t('app.nothing')
  // By quantity: the amounts and the rates of a line.
  if (typeof v === 'object') return Object.entries(v).map(([k, x]) => `${num(Number(k))}: ${x == null ? '—' : key === 'own' ? percent(x) : num(x)}`).join('\n') || t('app.nothing')
  if (typeof v !== 'number') return String(v)
  if (key.endsWith('_cs')) return time(v)
  if (key.endsWith('bp')) return percent(v)
  if (key.endsWith('_e4')) return price(v, U.part?.currency ?? S.defaults.currency)
  if (['x', 'y', 'z'].includes(key)) return `${len(v, U.part?.unit)} ${U.part?.unit ?? 'mm'}`
  return num(v)
}
/** Both values side by side. What the person wrote is kept until they choose with a button: closing this leaves the window behind it as it is. */
function conflictDialog({ rev, now = {} }, again, mine = {}, kept) {
  if (!Object.keys(now).length) { say(t('app.conflict.look'), { error: true, ms: 6000 }); return load() }
  const sent = { ...mine, ...mine.set }
  const it = dialog({
    title: t('app.conflict.title'), width: 520, id: 'conflict',
    body: () => [h('p', { class: 'hint', style: 'margin-bottom:12px' }, t('app.conflict.body')), h('table', { class: 'prop both' },
      h('tr', {}, h('th', {}), h('th', {}, t('app.conflict.now')), h('th', {}, t('app.conflict.mine'))),
      Object.keys(now).map((k) => h('tr', {}, h('td', { class: 'hint' }, nameOfField(k)), h('td', {}, valueOf(k, now[k])), h('td', {}, valueOf(k, sent[k])))))],
    foot: () => [h('span', { class: 'gap' }), btn(t('app.conflict.keep'), () => { it.close(); kept?.() }, '', { id: 'conflict-now' }), again && btn(t('app.conflict.save'), () => { it.close(); again(rev) }, 'main', { id: 'conflict-mine' })],
  })
  load()
}
function goneDialog(mine = {}) {
  const texts = Object.entries({ ...mine, ...mine.set }).filter(([k, v]) => typeof v === 'string' && v.trim() && !['kind', 'group', 'state', 'field', 'how'].includes(k)).map(([, v]) => v)
  if (!texts.length) return say(t('error.gone'), { error: true })
  const it = dialog({
    title: t('app.gone.title'), width: 480, id: 'gone',
    body: () => [h('p', { style: 'margin-bottom:8px' }, t('app.gone.body')), h('textarea', { class: 'field area', readOnly: true, rows: 4, 'aria-label': t('app.gone.typed'), value: texts.join('\n') })],
    foot: () => [h('span', { class: 'gap' }), btn(t('app.copy'), () => copyText(texts.join('\n'))), btn(t('app.close'), () => it.close(), 'main')],
  })
}

// ---------- drawing ----------
/**
 * While a button is held down nothing is drawn anew: leaving a field saves it, and the button that was pressed for that would be gone
 * before it is let go, and with it the click. A select is left out, since the browser does not say when its list closes.
 */
let HELD = null
addEventListener('pointerdown', (e) => {
  if (e.button !== 0 || HELD || !e.target.closest?.('button, label, a, input[type=checkbox], input[type=range], [role=option]')) return
  const over = new AbortController()
  HELD = new Promise((free) => {
    const end = () => { over.abort(); clearTimeout(most); setTimeout(() => { HELD = null; free() }) }
    const most = setTimeout(end, 3000)
    for (const kind of ['pointerup', 'pointercancel', 'blur']) addEventListener(kind, (x) => { if (kind !== 'blur' || x.target === window) end() }, { capture: true, signal: over.signal })
  })
}, true)
let owed = null
/** Draws everything again. What is typed, the cursor and the scroll positions stay. */
function draw(instead = false) {
  if (HELD) {
    if (!owed) { owed = { instead }; HELD.then(() => { const { instead: as } = owed; owed = null; draw(as) }) } else owed.instead ||= instead === true
    return
  }
  drawAround(() => paint(instead), false)
  // After it: drawing puts the focus back to where it was.
  if (!U.focus || U.tab === 'parts' && U.id && !U.part) return
  const at = document.querySelector(U.focus)
  U.focus = null
  at?.focus()
}
/** A cell of the cost is found again by its key: core.js counts the buttons, and there is one more once a value has its arrow back. */
function keepCell() {
  const at = document.activeElement, key = at?.closest?.('.cost') && at.dataset.key
  if (key) queueMicrotask(() => { if (document.activeElement?.dataset?.key !== key && !OVER.length) document.querySelector(`.cost [data-key="${CSS.escape(key)}"]`)?.focus({ preventScroll: true }) })
}
function paint(instead = false) {
  keepCell()
  byId('app').hidden = false
  if (U.failed) return put('app', h('div', { class: 'blank', style: 'grid-row:1/-1' }, h('h2', {}, t('app.not_read')), h('p', { class: 'hint' }, U.failed), btn(t('app.retry'), () => load())))
  put('app', topBar(), body())
  if (!asking) markPlace(placeOf(), instead === true)
  afterPaint()
}
const PAGES = {
  history: () => (typeof historyPage === 'function' ? historyPage() : h('div')),
  setup: () => (typeof setupPage === 'function' ? setupPage() : h('div')),
  similar: () => (typeof lookupPage === 'function' ? lookupPage() : h('div')),
  cost: () => (typeof costPane === 'function' ? costPane(U.part) : h('div')),
}
const noParts = () => !['new', 'active', 'hold', 'done', 'no_quote'].some((k) => S.counts[k])
function body() {
  if (U.tab !== 'parts') return PAGES[U.tab]()
  if (U.view === 'similar' && U.part) return PAGES.similar()
  if (noParts() && !U.id) return firstPage()
  return h('div', { class: 'parts' + (U.id ? ' open' : '') }, listPane(), workPane())
}
function topBar() {
  return h('div', { class: 'top' },
    h('nav', { 'aria-label': t('app.tabs') }, TABS.map((tab) => h('button', { type: 'button', id: `tab-${tab}`, 'aria-current': U.tab === tab ? 'page' : 'false', onclick: () => go(tab) }, t(`app.tab.${tab}`)))),
    h('span', { class: 'gap' }),
    S.sample > 0 && [h('span', { class: 'tag sample' }, t('app.sample')), btn(t('app.sample_clear'), clearSample, 'quiet', { id: 'sample-clear' })])
}
async function clearSample() {
  if (!await confirmAsk(t('app.sample_ask'), t('app.sample_ask_body'), t('app.sample_clear'), true)) return
  // Left before it is read again: what was open is gone with the rest.
  await send('sample.clear', {}, { saved() { if (U.tab === 'parts' ? U.part?.sample : U.job) settle(U.tab === 'history' && U.archive ? 'archive' : U.tab) } })
}
/** Narrow, the list gives way to the part: what is being sent is then shown with the part. */
const listHidden = () => innerWidth <= NARROW && !!U.id
function workPane() {
  if (!U.id) return h('div', { class: 'work blank' }, h('p', { class: 'hint' }, t('part.pick')))
  if (!U.part) return h('div', { class: 'work blank', 'aria-busy': true }, spin())
  return h('div', { class: 'work' }, h('div', {}, partHead(U.part), listHidden() && uploadBox()), U.view === 'cost' ? PAGES.cost() : h('div', { class: 'draw' + (U.part.files.length ? '' : ' bare') }, viewerPane(U.part), sidePane(U.part)), U.view === 'drawing' && popBox(U.part), U.view === 'drawing' && formBox(U.part))
}
function afterPaint() {
  loadThumbs()
  if (U.tab === 'parts' && U.view === 'drawing' && U.part) { drawingPainted(U.part); placePop(); placeForm() }
}

// ---------- the head of a part ----------
const locked = (part) => part.confirmed_at != null
function partHead(part) {
  const rows = S.parts, at = rows.findIndex((r) => r.id === part.id)
  const beside = (n) => rows[at + n] && at >= 0 ? () => openPart(rows[at + n].id, U.view) : null
  const facts = [part.name || t('part.no_name'), part.customer, part.quote_number].filter(Boolean)
  return h('div', { class: 'head' },
    icoBtn('back', t('part.to_list'), () => go('parts'), {}, 'to-list'),
    h('div', { class: 'who' }, h('div', { class: 'no' }, h('h1', { class: part.number ? 'mono' : '', title: nameOf(part) }, nameOf(part)), part.revision && h('span', { class: 'tag rev', title: t('part.revision', { r: part.revision }) }, h('span', { class: 'word' }, t('part.revision', { r: part.revision })), h('span', { class: 'short', 'aria-hidden': 'true' }, part.revision))), h('span', { class: 'sub', title: facts.join(' · ') }, facts.join(' · '))),
    h('span', { class: 'gap' }),
    h('div', { class: 'seg', role: 'tablist', 'aria-label': t('part.views') }, ['drawing', 'cost'].map((v) => h('button', { type: 'button', role: 'tab', id: `to-${v}`, 'aria-selected': U.view === v, onclick: () => openPart(part.id, v) }, t(`part.view.${v}`)))),
    h('button', { class: `btn status s-${part.status}`, type: 'button', id: 'status', 'aria-haspopup': 'menu', 'aria-label': t('part.status_is', { s: t(`part.status.${part.status}`) }), onclick: (e) => statusMenu(e.currentTarget, part) }, h('i', { class: 'mark', 'aria-hidden': 'true' }), t(`part.status.${part.status}`), svg('down', 14)),
    h('span', { class: 'pair' }, icoBtn('prev', t('part.prev'), beside(-1), { disabled: !beside(-1) }), icoBtn('next', t('part.next'), beside(1), { disabled: !beside(1) })),
    icoBtn('more', t('app.more'), (e) => partMenu(e.currentTarget, part), { 'aria-haspopup': 'menu', id: 'part-more' }))
}
function statusMenu(at, part) {
  if (locked(part)) return menu(at, [{ icon: 'undo', text: t('part.reopen'), act: () => send('price.reopen', { part: part.id }) }])
  menu(at, ['new', 'active', 'hold', 'no_quote'].map((s) => ({ text: t(`part.status.${s}`), on: part.status === s, act: () => part.status !== s && change({ status: s }) })))
}
function partMenu(at, part) {
  menu(at, [
    { icon: 'up', text: t('part.add_file'), act: () => pickFiles(part.id) },
    { icon: 'history', text: t('list.from_history'), act: fromHistoryDialog },
    locked(part) && { icon: 'undo', text: t('part.reopen'), act: () => send('price.reopen', { part: part.id }) },
    null,
    part.archived_at ? { icon: 'undo', text: t('part.restore'), act: () => archive(part, false) } : { icon: 'archive', text: t('part.archive'), act: () => archive(part, true) },
    part.archived_at && { icon: 'bin', text: t('part.delete'), danger: true, act: () => remove(part) },
  ].filter((x) => x !== false && x !== undefined))
}
async function archive(part, on) {
  if (U.part?.id === part.id && !await dropForm()) return
  if (!await send('part.archive', { id: part.id, on })) return
  if (on) { settle('parts'); load() } else load()
  say(t(on ? 'part.archived' : 'part.restored', { name: nameOf(part) }), on ? { act: [t('app.undo'), async () => { await send('part.archive', { id: part.id, on: false }); openPart(part.id) }] } : {})
}
async function remove(part) {
  if (!await confirmAsk(t('part.delete_ask', { name: nameOf(part) }), t('part.delete_body'), t('part.delete'), true)) return
  await send('part.delete', { id: part.id }, { saved: () => settle('archive') })
}

// ---------- the app ----------
let peeking = false, quietTurns = 0
const isReading = () => !!U.part?.files.some((f) => f.state === 'reading') || S?.parts.some((r) => r.why?.key === 'reading')
/** An assistant outside the app has nobody to say what it changed, so the screen looks too: each second while a drawing is read, else every other. */
async function peek() {
  if (!S || !U.active || document.hidden || peeking || (!isReading() && quietTurns++ % 2)) return
  peeking = true
  try { if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 1000)
document.addEventListener('visibilitychange', () => { quietTurns = 0; peek() })
let wasNarrow = innerWidth <= NARROW
addEventListener('resize', () => { const now = innerWidth <= NARROW; if (now !== wasNarrow && S && !U.id) load(); wasNarrow = now })

let asking = false
/** Whether something that is written would be lost: null when nothing is, else the answer of the person. */
function mayLeave() {
  if (!OVER.some((d) => d.guard) && !formDirty()) return null
  asking = true
  return (async () => {
    while (OVER.length) { const top = OVER.at(-1); await top.ask(); if (OVER.includes(top)) return false }
    return dropForm()
  })().finally(() => { asking = false })
}
function goTo(at) {
  while (OVER.length) OVER.at(-1).close()
  closeMenu()
  // A field that is left saves itself.
  document.activeElement?.blur()
  settle(at)
  if (S) load()
}
onPlace((at) => {
  const answer = S && mayLeave()
  if (!answer) return goTo(at)
  answer.then((ok) => (ok ? goTo(at) : markPlace(placeOf())))
})
start({
  init(m) { U.active = m.active !== false; placeFrom(m); load() },
  route: placeFrom,
  async reload() {
    const mine = ++turn
    const got = await read()
    while (HELD) await HELD
    return () => { if (mine === turn) paint(!!takeState(got)) }
  },
  active(m) { U.active = m.active !== false; quietTurns = 0; peek() },
  files(m) { if (m.items?.length && S) takeAppFiles(m.items, m.x == null ? null : document.elementFromPoint(m.x, m.y)) },
})

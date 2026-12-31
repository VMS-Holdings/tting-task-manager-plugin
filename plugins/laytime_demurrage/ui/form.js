// Fields that save themselves. What a person typed stays in `DRAFTS` until the server has it, so an answer that comes meanwhile
// draws over nothing, and a refused value is still there to be put right.
const DRAFTS = new Map()
const draftKey = (at) => `${U.id}|${at}`
const draft = (at) => DRAFTS.get(draftKey(at))

/** What is saved at `vessel`, `port/p1/qty` or `pool/g1/dem`. */
function valueAt(at, calc = S.view?.calc) {
  const path = at.split('/')
  let o = calc
  if (path[0] === 'port' || path[0] === 'pool') { o = o?.[`${path[0]}s`].find((x) => x.id === path[1]); path.splice(0, 2) }
  for (const k of path) o = o?.[k]
  return o ?? null
}
const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)

// ---------- one change after the other ----------
let line = Promise.resolve()
let inLine = 0
/** Runs `work` when everything before it has been answered. */
function queue(work) {
  inLine++
  drawSaved()
  const run = line.then(work).finally(() => { inLine--; drawSaved() })
  line = run.catch(() => {})
  return run
}
/** Shows the calculation an answer brought, unless the person is in another one by now. */
async function take(id, view) {
  if (U.id !== id || !view?.calc) return
  await quiet()
  if (U.id !== id) return
  S.view = view
  draw()
}
/** Any change but a field. `args` may be a function: then it is asked when its turn has come. Gives null when it was refused. */
async function change(method, args = {}, { quietly = false } = {}) {
  const id = U.id
  try {
    return await queue(async () => {
      const view = await call(method, { id, ...(typeof args === 'function' ? args() : args) })
      await take(id, view)
      return view
    })
  } catch (e) {
    if (isGone(e, id)) return null
    if (quietly) throw e
    if (keyOf(e) === 'error.changed') await reopen()
    sayError(e)
    return null
  }
}
function isGone(e, id) {
  if (keyOf(e) !== 'error.gone') return false
  if (U.id === id) { U.gone = true; draw() }
  return true
}

/** Saves one field. The value it had when the person began goes along, so a change from elsewhere is not written over. */
async function save(at, value, { basis, now } = {}) {
  const id = U.id, key = draftKey(at)
  const was = DRAFTS.get(key)
  // One that is on its way stays what it was: this one begins where that one ends.
  const e = was?.sent ? { old: was.value } : was ?? { old: valueAt(at) }
  Object.assign(e, { value, sent: true, error: null }, now === undefined ? {} : { old: now })
  DRAFTS.set(key, e)
  setAgain()
  try {
    const answer = await queue(async () => {
      const r = await call('save', { id, set: [{ at, old: e.old, value, ...(basis && { basis }) }] })
      const view = r.view ?? r
      if (DRAFTS.get(key) === e) DRAFTS.delete(key)
      else if (DRAFTS.has(key)) DRAFTS.get(key).old = valueAt(at, view.calc)
      await take(id, view)
      return r
    })
    if (answer.conflict?.length && U.id === id) askConflict(answer.conflict.map((c) => ({ ...c, send: value, basis })))
  } catch (err) {
    if (isGone(err, id)) return
    if (DRAFTS.get(key) === e) Object.assign(e, { sent: false, error: keyOf(err) })
    else if (DRAFTS.has(key)) DRAFTS.get(key).old = e.old
    setAgain()
    sayError(err)
  }
}
/** The bound values of every region once more, without building anything. */
const setAgain = () => { for (const r of Object.values(REGIONS)) if (r.box.isConnected) r.live.forEach((set) => set()) }

/** The draft the person is typing in now. One that is on its way to the server is left alone and a new one begins. */
function typing(at) {
  const was = draft(at)
  if (was && !was.sent) { was.error = null; return was }
  const e = { old: was ? was.value : valueAt(at), parts: {} }
  DRAFTS.set(draftKey(at), e)
  return e
}
const drop = (at) => { DRAFTS.delete(draftKey(at)); setAgain() }
const mark = (node, at) => { const wrong = !!draft(at)?.error; node.toggleAttribute('aria-invalid', wrong); if (wrong) node.setAttribute('aria-invalid', 'true') }

// ---------- the kinds of fields ----------
/**
 * `shown()` is the saved value as text, `read(text)` gives { value } or { error }. `send` replaces the usual saving, such as for a
 * value that is one part of a list.
 */
function field(at, { label, shown = () => valueAt(at) ?? '', read = (s) => ({ value: s.trim() }), send = (v) => save(at, v), tag = 'input', cls = '', auto, ...props }) {
  const text = () => draft(at)?.parts?.v ?? shown()
  const node = h(tag, { class: `in ${cls}`, 'data-at': at, 'aria-label': label, autocomplete: 'off', spellcheck: 'false', ...props,
    oninput: () => { typing(at).parts.v = node.value; setAgain() },
    onblur: () => { if (!drawing) done() },
    onkeydown: (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter' && (tag === 'input' || e.metaKey || e.ctrlKey)) { e.preventDefault(); done() }
      if (e.key === 'Escape' && draft(at) && !draft(at).sent) { e.stopPropagation(); drop(at) }
    } })
  function done() {
    const e = draft(at)
    if (!e || e.sent || e.parts?.v === undefined) return
    if (e.parts.v === shown()) return drop(at)
    const { value, error } = read(e.parts.v)
    if (error) { e.error = error; return setAgain() }
    if (same(value, valueAt(at)) && !auto) return drop(at)
    send(value)
  }
  return live(node, (n) => {
    const v = text()
    if (n.value !== v) n.value = v
    if (tag === 'input') n.title = v
    if (auto) n.classList.toggle('auto', auto(n))
    mark(n, at)
  })
}
const numField = (at, o) => field(at, { shown: () => numText(valueAt(at), o.places?.() ?? 0), read: readNum, inputmode: 'decimal', ...o, cls: `num ${o.cls ?? ''}` })
/** Per day it is kept, per day or per hour it is shown and typed. */
const HOURLY = () => S.view.calc.basis === 'hour'
const perHour = (s) => (s == null ? null : String(Number((Number(s) / 24).toFixed(6))))
const rateField = (at, o) => numField(at, {
  shown: () => { const v = valueAt(at); return numText(HOURLY() ? perHour(v) : v, o.places?.() ?? 0) },
  send: (v) => save(at, v, HOURLY() && v != null ? { basis: 'hour' } : {}), ...o })

/** A date and a time of day, two fields and one value. `shown()` is what stands there when nothing was typed by hand. */
function atField(at, { label, shown = () => valueAt(at), near = () => null, auto }) {
  const now = () => { const s = shown(); return { d: s ? s.slice(0, 10) : '', t: s ? s.slice(11) : '' } }
  const text = (k) => draft(at)?.parts?.[k] ?? now()[k]
  function done(to) {
    const e = draft(at)
    if (!e || e.sent || !e.parts) return
    const [d, clock] = [text('d').trim(), text('t').trim()]
    const inside = nodes.includes(to)
    if (d === now().d && clock === now().t) return drop(at)
    if (!d && !clock) return save(at, null)
    if (inside && (!d || !clock)) return
    const day = d ? readDate(d, near() ?? undefined) : (near() ?? today()).slice(0, 10)
    const time = readClock(clock)
    if (!day || !time) { if (!inside) { e.error = 'error.date'; setAgain() } return }
    const value = joinAt(day, time)
    if (same(value, valueAt(at))) return drop(at)
    save(at, value)
  }
  const make = (k, name, width) => {
    const node = h('input', { class: `in num ${k}`, 'data-at': at, 'data-part': k, 'aria-label': name, autocomplete: 'off', inputmode: 'numeric', maxlength: width, placeholder: k === 'd' ? 'YYYY-MM-DD' : 'HH:MM',
      oninput: () => { typing(at).parts[k] = node.value; setAgain() },
      onblur: (e) => { if (!drawing) done(e.relatedTarget) },
      onkeydown: (e) => {
        if (e.isComposing) return
        if (e.key === 'Enter') { e.preventDefault(); if (k === 'd' && !text('t').trim()) nodes[1].focus(); else done() }
        if (e.key === 'Escape' && draft(at) && !draft(at).sent) { e.stopPropagation(); drop(at) }
      } })
    return live(node, (n) => {
      const v = text(k)
      if (n.value !== v) n.value = v
      if (auto) n.classList.toggle('auto', auto())
      mark(n, at)
    })
  }
  const nodes = [make('d', t('times.date', { name: label }), 12), make('t', t('times.clock', { name: label }), 8)]
  return nodes
}

/** `list()` gives [[value, label]], `of(saved)` the one that is chosen and `to(value)` what is saved for it. */
function choice(at, { label, list, of = (v) => v ?? '', to = (v) => v, send = (v) => save(at, v), cls = '', ...props }) {
  let was
  const node = h('select', { class: `sel ${cls}`, 'data-at': at, 'aria-label': label, ...props, onchange: () => send(to(node.value)) })
  return live(node, (n) => {
    const all = list(), key = JSON.stringify(all)
    if (key !== was) { was = key; n.replaceChildren(...options(all)) }
    const e = draft(at)
    const v = String(of(e?.sent ? e.value : valueAt(at)))
    if (n.value !== v) n.value = v
    n.title = n.selectedOptions[0]?.textContent ?? ''
  })
}
const tick = (at, label, props = {}) => {
  const node = h('input', { type: 'checkbox', 'data-at': at, onchange: () => save(at, node.checked), ...props })
  live(node, (n) => { const e = draft(at); n.checked = !!(e?.sent ? e.value : valueAt(at)) })
  return h('label', { class: 'check' }, node, h('span', {}, label))
}
/** What is wrong with the fields of a line, under that line. */
const wrong = (...ats) => part(() => ats.map((at) => draft(at)?.error).filter(Boolean), () => ats.map((at) => draft(at)?.error).filter(Boolean).map((key) => h('p', { class: 'bad', role: 'alert' }, t(key))), 'under')

// ---------- the same field changed in two places ----------
const NAMES = { arrived: 'times.arrived', nor: 'times.nor', nor_ok: 'times.nor_ok', start: 'times.start', end: 'times.end', begin: 'times.begin', once: 'sum.once', cap: 'sum.cap', way: 'sum.way', round: 'sum.round', minute: 'sum.minute', show: 'sum.show', uu: 'uu.title', uu_pct: 'uu.own', half: 'calc.half_long', name: 'calc.title', note: 'sum.note', agreed_note: 'sum.gap_why', tiers: 'sum.tiers_title', agreed_dem: 'sum.dem', agreed_des: 'sum.des', kind: 'calc.load', note_on: 'sum.on_paper', worked: 'est.worked', holidays: 'est.holidays', uncounted: 'est.uncounted', margin: 'est.margin', by: 'est.by', const: 'est.const' }
function nameOfField(at) {
  const path = at.split('/'), last = path.at(-1)
  const of = path[0] === 'port' && S.view.calc.ports.length > 1 ? `${portName(path[1])} · ` : ''
  return of + (path[0] === 'port' && last === 'name' ? t('port.list') : path[0] === 'pool' && last === 'name' ? t('pool.name') : t(NAMES[last] ?? `calc.${last}`))
}
/** A saved value as a person reads it. */
function said(at, v) {
  const last = at.split('/').at(-1)
  if (v === null || v === undefined || v === '') return t('clause.blank')
  if (typeof v === 'boolean') return t(v ? 'clause.yes' : 'clause.no')
  if (last === 'term') return termName(typeof v === 'string' ? { key: v } : v)
  if (last === 'way') return t(v === 'port' ? 'pool.per_port' : `pool.${v}`)
  for (const [k, set] of [['uu', 'uu'], ['begin', 'begin'], ['round', 'sum.round_'], ['minute', 'sum.minute_'], ['show', 'sum.show_']]) if (last === k) return t(set.endsWith('_') ? set + v : `${set}.${v}`)
  if (['role', 'basis', 'kind'].includes(last)) return t(`calc.${v}`)
  if (last === 'by') return t(`est.by_${v}`)
  if (/^\d{4}-\d\d-\d\d \d\d:\d\d$/.test(v)) return atText(v)
  if (/^\d{4}-\d\d-\d\d$/.test(v)) return dateText(v)
  if (['dem', 'des', 'cap', 'agreed_dem', 'agreed_des'].includes(last)) return numText(v, S.view.digits)
  if (last === 'allowed') return span(v * 100)
  return /^-?\d+(\.\d+)?$/.test(v) && !['name', 'vessel', 'voyage', 'party', 'cargo', 'unit', 'note'].includes(last) ? numText(v) : typeof v === 'object' ? t(NAMES[last] ?? `calc.${last}`) : String(v)
}
function askConflict(list) {
  const left = [...list]
  const settle = (c, mine) => {
    left.splice(left.indexOf(c), 1)
    if (mine) save(c.at, c.send, { now: c.now, basis: c.basis })
    if (left.length) drawWin()
    else shutWin()
  }
  openWin({ id: 'conflict', title: t('conflict.title'), body: () => h('div', { class: 'pick2' }, left.map((c) => h('div', { 'data-key': c.at },
    h('h3', {}, nameOfField(c.at)),
    h('button', { type: 'button', class: 'way now', onclick: () => settle(c, false) }, h('small', {}, t('conflict.now')), h('b', {}, said(c.at, c.now))),
    h('button', { type: 'button', class: 'way mine', onclick: () => settle(c, true) }, h('small', {}, t('conflict.mine')), h('b', {}, said(c.at, c.mine)))))) })
}

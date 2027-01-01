// Pieces that several screens use: days, files, drawing, buttons, reasons and changes as words, boxes with names, and choosing a
// person or an org.
/** The app puts a file of the plugin's data folder in Downloads and says so. */
const saveFile = (file) => request('save_file', { file })
/** `errorText`, and for a reason that carries a number, `error.too_big:3.4`, also that. */
function failText(e) {
  const [, key, n] = /((?:error|bad)\.[a-z_]+):([\d.]+)/.exec(String(e?.message ?? e)) ?? []
  return key && typeof raw(key) === 'string' ? t(key, { n: comma(Number(n)) }) : errorText(e)
}

// ---------- days ----------
/** `2026-02-31` is not one: a Date would turn it into March 3. */
const isDay = (v) => typeof v === 'string' && /^\d{4}-\d\d-\d\d$/.test(v) && localDay(dateOf(v)) === v
/** A date box gives half typed years such as 0202. */
const sane = (v) => isDay(v) && v >= '1900' && v < '2200'
const dateOf = (day) => { const [y, m, d = 1] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const thisYear = (day) => day.slice(0, 4) === S?.today.slice(0, 4)
/** `near`: within a month, so the year says nothing. */
const dayText = (day, near) => new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', ...(!near && !thisYear(day) && { year: 'numeric' }) }).format(dateOf(day))
const monthText = (month) => new Intl.DateTimeFormat(lang, { month: 'short', ...(!thisYear(month) && { year: 'numeric' }) }).format(dateOf(month))
const stampText = (ms) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium' }).format(ms)
const percent = (n) => new Intl.NumberFormat(lang, { style: 'percent' }).format(n / 100)
const plusDays = (day, n) => { const d = dateOf(day); d.setDate(d.getDate() + n); return localDay(d) }
const localDay = (d = new Date()) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
function tenureText(months) {
  if (!months) return ''
  const y = Math.floor(months / 12), m = months % 12
  return [y && t('tenure.years', { n: y }), m && t('tenure.months', { n: m })].filter(Boolean).join(' ')
}

// ---------- files and copying ----------
const toBase64 = (file) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve(String(r.result).split(',')[1] ?? '')
  r.onerror = () => reject(new Error('error.bad_file'))
  r.readAsDataURL(file)
})
async function toClipboard(text) {
  try { await navigator.clipboard.writeText(text); return true } catch { /* the app may not allow it: the older way */ }
  const at = document.activeElement
  const box = h('textarea', { class: 'unseen', 'aria-hidden': 'true', value: text })
  document.body.append(box)
  box.select()
  const ok = document.execCommand('copy')
  box.remove()
  at?.focus?.({ preventScroll: true })
  return ok
}

// ---------- drawing ----------
const painters = {}, dirty = new Set(), after = []
let pressed = false
/** Draws parts of the screen again. Waits while a button is held down or a Korean, Japanese or Chinese letter is being made: replacing the element then loses the click or the letter. */
function paint(...names) {
  for (const n of names) dirty.add(n)
  flush()
}
/** Runs `work` once everything asked for is on the screen. */
function whenDrawn(work) { after.push(work); flush() }
let flushing = false
function flush() {
  if (flushing || pressed) return
  if (TYPED.composing) { TYPED.composing.then(flush); return }
  if (dirty.size) {
    const names = [...dirty]
    dirty.clear()
    const draw = () => { for (const n of names) painters[n](); makeRoom(document) }
    flushing = true
    try { TYPED.drawing ? draw() : drawAround(draw) } finally { flushing = false }
    mark()
  }
  // core.js still has to put the person back where they were.
  if (TYPED.drawing) return void setTimeout(flush)
  for (const work of after.splice(0)) work()
}
/** WebKit does not focus a button that is clicked, so the way back is kept here. */
let clicked = null
addEventListener('click', (e) => { clicked = spot(e.target.closest?.('button')) }, true)
/** How to find an element again after it was made anew. */
function spot(el) {
  if (!el || el === document.body) return null
  if (el.id) return '#' + CSS.escape(el.id)
  const data = [...el.attributes].find((a) => a.name.startsWith('data-'))
  return data ? `[${data.name}="${CSS.escape(data.value)}"]` : null
}
/** What stands in the box is kept before the screen goes to something else. */
const letGo = () => { if (isTypedIn(document.activeElement)) document.activeElement.blur() }
addEventListener('pointerdown', () => { pressed = true }, true)
addEventListener('click', () => { pressed = false }, true)
addEventListener('change', () => { pressed = false }, true)
addEventListener('pointermove', (e) => { if (pressed && !e.buttons) { pressed = false; flush() } }, true)
for (const k of ['pointerup', 'pointercancel']) addEventListener(k, () => setTimeout(() => { pressed = false; flush() }), true)

// ---------- elements ----------
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  back: '<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>',
  minus: '<path d="M5 12h14"/>',
  alert: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  pen: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>',
  wide: '<path d="M15 3h6v6"/><path d="m21 3-7 7"/><path d="m3 21 7-7"/><path d="M9 21H3v-6"/>',
  narrow: '<path d="m14 10 7-7"/><path d="M20 10h-6V4"/><path d="m3 21 7-7"/><path d="M4 14h6v6"/>',
  save: '<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>',
  up: '<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>',
  sink: '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  ai: '<path d="M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** A second press does nothing until the first is done. */
const once = (work) => {
  let busy = false
  return async (e) => {
    if (busy) return
    busy = true
    try { await work(e) } finally { busy = false }
  }
}
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick: once(onclick), ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick: once(onclick), ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => { if (TYPED.field === e.target) TYPED.field = null; onchange(e.target.value) }, ...extra }, options.map(([v, label]) => h('option', { value: String(v ?? '') }, label)))
  el.value = String(value ?? '')
  return el
}
let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(failText(e), { error: true, ms: 6000 })

const ATTRS = ['org', 'lead', 'post', 'rank', 'job', 'work']
const WORKS = ['regular', 'contract', 'dispatched', 'daily', 'freelance', 'commissioned', 'executive', 'executive_unregistered']
const LEAVES = ['child', 'sick', 'family', 'military', 'study', 'other']
const KINDS = ['hire', 'change', 'leave', 'return', 'exit', 'note']
const LIMITS = { name: 40, number: 20, email: 120, phone: 40, memo: 2000, post: 40, rank: 40, job: 40, reason: 200, title: 80, body: 500 }

const person = (id) => S.people.find((p) => p.id === id)
const org = (id) => S.orgs.find((o) => o.id === id)
/** The org and everything under it. Parents come before children in `S.orgs`. */
function under(id) {
  const out = new Set([id])
  for (const o of S.orgs) if (out.has(o.parent)) out.add(o.id)
  return out
}
const joined = (...parts) => parts.flat().filter(Boolean).join(' · ')

// ---------- reasons and changes as words ----------
const shown = (v) => isDay(v) ? dayText(v) : v || '-'
function problemText(p) {
  const vars = Object.fromEntries(Object.entries(p.vars ?? {}).map(([k, v]) => [k, isDay(v) ? dayText(v) : k === 'field' ? t('field.' + v) : v]))
  return t('block.' + p.code, vars)
}
const diffLabel = (d) => d.f === 'status' ? '' : t('field.' + d.f)
/** Somebody new has nothing before. */
const onlyTo = (d) => d.f === 'status' && !d.from
const diffText = (d, label = true) => onlyTo(d) ? d.to : [label && diffLabel(d), t('common.arrow', { from: shown(d.from), to: shown(d.to) })].filter(Boolean).join(' ')
function diffNode(d) {
  if (onlyTo(d)) return h('span', { class: 'diff' }, h('b', {}, d.to))
  const [a, b, c] = t('common.arrow', { from: '\u0001', to: '\u0001' }).split('\u0001')
  return h('span', { class: 'diff' }, diffLabel(d) && h('span', { class: 'dim' }, diffLabel(d) + ' '), a, shown(d.from), h('span', { class: 'dim' }, b), h('b', {}, shown(d.to)), c)
}
const diffList = (diffs) => h('span', { class: 'diffs' }, diffs.map(diffNode))
/** What a move says, wherever it is listed. */
function moveWords(m) {
  if (m.kind === 'note') return h('span', { class: 'diffs' }, h('b', {}, m.title))
  if (m.diffs?.length) return diffList(m.diffs)
  return h('span', { class: 'dim' }, t('person.noop'))
}
const reasons = (problems) => problems?.length > 0 && h('ul', { class: 'reasons', role: 'alert' }, problems.map((p) => h('li', {}, svg('alert', 14), h('span', {}, problemText(p)))))

const tag = (text, cls = '') => h('span', { class: 'tag ' + cls }, text)
const kindTag = (kind) => tag(t('kind.' + kind), 'kind')
const STATE_CLASS = { planned: 'line', done: '', canceled: 'off' }
const stateTag = (state) => tag(t('state.' + state), STATE_CLASS[state])
const statusTag = (p) => tag(p.status_text || t('status.' + p.status), p.status === 'active' ? '' : 'line')
const marksOf = (p) => (p.marks ?? []).map((m) => tag(t('status.' + m.k, { date: dayText(m.date) }), 'warn'))
const labelTags = (labels) => (labels ?? []).map((l) => tag(l))

/** What would be different, and how many later moves would show another "before". */
function effectWords(e) {
  if (!e) return null
  return [e.later > 0 && h('p', { class: 'note' }, t('person.later', { n: e.later }))]
}

// ---------- boxes ----------
let fieldSeq = 0
/** A box with its name, a hint and what is wrong with it. */
function field(label, control, { hint, bad, whole, id = control.id } = {}) {
  const input = control.matches('input, select, textarea') ? control : control.querySelector('input, select, textarea')
  const say = [hint].flat().filter(Boolean)
  const hintId = say.length ? `hint-${++fieldSeq}` : null
  if (input && hintId) input.setAttribute('aria-describedby', hintId)
  if (input && bad?.length) input.setAttribute('aria-invalid', 'true')
  return h('div', { class: 'field' + (whole ? ' whole' : '') }, h('label', { class: 'name', for: id }, label), control,
    say.length > 0 && h('span', { class: 'hint', id: hintId }, say.join(' ')), (bad ?? []).map((b) => h('span', { class: 'bad', role: 'alert' }, b)))
}
/** A box that is kept when the person leaves it or presses Enter. `kept` lets a redraw tell what is not kept yet. */
function commitBox(props, value, keep, tagName = 'input') {
  const el = h(tagName, { autocomplete: 'off', ...(tagName === 'input' && { type: 'text' }), ...props, value: value ?? '' })
  el.kept = el.value
  const leave = () => {
    if (TYPED.drawing || !el.isConnected || el.value === el.kept) return
    if (el.type === 'date' && el.value && !sane(el.value)) return
    const text = el.kept = el.value, before = failures
    // From here on another value from outside may take its place, unless the person has typed on.
    Promise.resolve(keep(text)).then(() => { if (failures === before) TYPED.saved(el, text) })
  }
  el.addEventListener('blur', leave)
  el.addEventListener('keydown', (e) => { if (e.key === 'Enter' && tagName === 'input' && !e.isComposing) { e.preventDefault(); leave() } })
  return el
}
const liveBox = (props, value, use, tagName = 'input') => h(tagName, { autocomplete: 'off', ...(tagName === 'input' && { type: 'text' }), ...props, value: value ?? '', oninput: (e) => use(e.target.value) })
/** `commit`: kept when the box is left. Otherwise `use` hears every letter. */
const box = (commit, props, value, use, tagName) => (commit ? commitBox : liveBox)(props, value, use, tagName)
const labelsOf = (text) => [...new Set(text.split(/[,、，]/).map((s) => s.trim()).filter(Boolean))]
const folder = (id, text, open, onclick) => h('button', { class: 'folder', type: 'button', 'aria-expanded': String(!!open), id, onclick }, svg(open ? 'down' : 'right', 15), h('span', {}, text))

/** Orgs with their path, for a list to choose from. */
const orgOpts = (extra = []) => [...S.orgs.map((o) => [o.id, o.path || o.name]), ...extra]
const orgValue = (v) => v === '' ? null : /^\d+$/.test(v) ? Number(v) : v

/** The six values a move can change. `get(f)` is what to show, `undefined` for "as it is". `now(f)` is the value before, as words. */
function attrFields({ id, get, set, commit = false, many = false, now = () => null, extra = [], bad = () => [] }) {
  const keep = many ? [['_', t('hand.keep')]] : []
  const from = (v) => (s) => set(v, s === '_' ? undefined : v === 'org' ? orgValue(s) : v === 'lead' ? s === 'yes' : s)
  const hint = (f) => { const n = now(f); return n != null && t('hand.now', { value: n || t('common.none') }) }
  const one = (f, options, v) => field(t('field.' + f), select(v === undefined ? '_' : v, options, from(f), { id: `${id}-${f}` }), { hint: hint(f), whole: f === 'org', bad: bad(f) })
  const word = (f) => field(t('field.' + f), box(commit, { id: `${id}-${f}`, maxlength: LIMITS[f], list: 'words-' + f, placeholder: many ? t('hand.keep') : null }, get(f),
    (v) => set(f, many && !v.trim() ? undefined : v.trim())), { hint: hint(f) || t('help.' + f), bad: bad(f) })
  const o = get('org'), l = get('lead')
  return [
    one('org', [...keep, ['', t('hand.no_org')], ...orgOpts(extra)], o === null ? '' : o),
    one('lead', [...keep, ['no', t('common.no')], ['yes', t('common.yes')]], l === undefined ? undefined : l ? 'yes' : 'no'),
    word('post'), word('rank'), word('job'),
    one('work', [...keep, ...WORKS.map((w) => [w, t('work.' + w)])], get('work')),
  ]
}
/** An attribute as the server writes it in `diffs`. */
function attrText(f, v, extra = []) {
  if (f === 'org') return v == null ? '' : typeof v === 'number' ? org(v)?.name ?? '' : extra.find(([k]) => k === v)?.[1] ?? v
  if (f === 'lead') return t(v ? 'common.yes' : 'common.no')
  if (f === 'work') return v ? t('work.' + v) : ''
  return v ?? ''
}
const SAME = { org: null, lead: false, post: '', rank: '', job: '', work: 'regular' }

// ---------- choosing a person ----------
const asked = new Map()
/** `prefer`: ids to show first. `has(id)`: already chosen. */
function picker(id, { label, pick, has = () => false, prefer = [], many = false }) {
  const list = h('ul', { class: 'found' })
  const first = new Set(prefer)
  const fill = () => {
    const q = (asked.get(id) ?? '').trim().toLowerCase()
    const hit = (p) => q ? [p.name, p.number, p.email].some((x) => x?.toLowerCase().includes(q)) : p.status !== 'left'
    const rows = S.people.filter(hit).sort((a, b) => first.has(b.id) - first.has(a.id)).slice(0, 40)
    list.replaceChildren(...(rows.length ? rows.map((p) => h('li', { 'data-id': p.id }, h('button', { type: 'button', class: 'pickone', 'data-pick': p.id, 'aria-pressed': many ? String(has(p.id)) : null, onclick: () => { asked.delete(id); pick(p.id) } },
      many && h('span', { class: 'box', 'aria-hidden': 'true' }, has(p.id) && svg('check', 13)),
      h('span', {}, h('b', {}, p.name), ' ', h('span', { class: 'sub' }, joined(p.org_path || t('hand.no_org'), p.rank, p.number, p.status !== 'active' && p.status_text)))))) : [h('li', { class: 'sub' }, t('hand.none'))]))
  }
  const find = h('input', { id, type: 'text', autocomplete: 'off', placeholder: t('hand.find'), value: asked.get(id) ?? '', oninput: (e) => { asked.set(id, e.target.value); fill() },
    onkeydown: (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter') { e.preventDefault(); if (asked.get(id)?.trim()) list.querySelector('button')?.click() }
      if (e.key === 'ArrowDown') { e.preventDefault(); list.querySelector('button')?.focus() }
    } })
  list.addEventListener('keydown', (e) => {
    const step = { ArrowDown: 'nextElementSibling', ArrowUp: 'previousElementSibling' }[e.key]
    if (!step) return
    e.preventDefault()
    ;(e.target.closest('li')[step]?.querySelector('button') ?? find).focus()
  })
  fill()
  return h('div', { class: 'field whole' }, h('label', { class: 'name', for: id }, label), find, list)
}

/** Bars of the last six months: how many, who came and who left. */
function monthList(months) {
  const top = Math.max(1, ...months.map((m) => m.total))
  const names = (key, list) => list.length > 0 && h('span', {}, t(key, { n: list.length }), ' ', h('span', { class: 'dim' }, list.slice(0, 3).join(', ') + (list.length > 3 ? ' ' + t('chart.more', { n: list.length - 3 }) : '')))
  return h('ul', { class: 'months' }, months.map((m) => h('li', {},
    h('span', { class: 'mon' }, monthText(m.month)),
    h('span', { class: 'track', 'aria-hidden': 'true' }, h('i', { style: `width:${m.total / top * 100}%` })),
    h('span', { class: 'n' }, t('common.people', { n: m.total })),
    (m.came.length > 0 || m.left.length > 0) && h('span', { class: 'who' }, names('side.came', m.came), names('side.left', m.left)))))
}

/** Gives a box the whole line when what it holds would be cut in half a line. */
const pen = document.createElement('canvas').getContext('2d')
function makeRoom(root) {
  const tight = [...root.querySelectorAll('.fields > .field:not(.whole) > :is(select, input:not([type=date]))')].filter((el) => {
    const s = getComputedStyle(el), text = el.matches('select') ? el.selectedOptions[0]?.textContent : el.value || el.placeholder
    pen.font = `${s.fontWeight} ${s.fontSize} ${s.fontFamily}`
    return text && pen.measureText(text).width > el.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight)
  })
  for (const el of tight) el.parentNode.classList.add('whole')
}

// Pieces that several screens use: reasons and changes as words, boxes with names, and choosing a person or an org.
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
    if (drawing || !el.isConnected || el.value === el.kept) return
    if (el.type === 'date' && el.value && !sane(el.value)) return
    el.kept = el.value
    keep(el.value)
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
  const list = h('ul', { class: 'found', 'data-scroll': id })
  const first = new Set(prefer)
  const fill = () => {
    const q = (asked.get(id) ?? '').trim().toLowerCase()
    const hit = (p) => q ? [p.name, p.number, p.email].some((x) => x?.toLowerCase().includes(q)) : p.status !== 'left'
    const rows = S.people.filter(hit).sort((a, b) => first.has(b.id) - first.has(a.id)).slice(0, 40)
    list.replaceChildren(...(rows.length ? rows.map((p) => h('li', {}, h('button', { type: 'button', class: 'pickone', 'data-pick': p.id, 'aria-pressed': many ? String(has(p.id)) : null, onclick: () => { asked.delete(id); pick(p.id) } },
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

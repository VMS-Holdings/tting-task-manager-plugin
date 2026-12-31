// Boxes with a name above and what is wrong below. Each is made once and then only changed, so typing is never cut off.

// ---------- reading an amount ----------
/** For an input: the digits as they are written here, without the currency. */
const typed = (minor) => minor == null ? '' : digits(minor)
const TOP = 1e12
const BIG = { 조: 1e12, 兆: 1e12, 억: 1e8, 億: 1e8, 亿: 1e8, 만: 1e4, 万: 1e4, 萬: 1e4 }
const SMALL = { 천: 1e3, 千: 1e3, 백: 100, 百: 100, 십: 10, 十: 10 }
/** Digits in the notation of the screen's language. Null when they could mean two things. */
function readDigits(s) {
  const parts = new Intl.NumberFormat(lang).formatToParts(1234567.8)
  const dot = parts.find((p) => p.type === 'decimal').value, group = parts.find((p) => p.type === 'group').value
  const other = dot === ',' ? '.' : ','
  if (group !== other) s = s.replaceAll(other, dot)
  if (!/^[\d.,]*\d[.,]?$/.test(s)) return null
  const pieces = s.split(dot)
  let whole = s, part = ''
  if (pieces.length > 2 && !/^\d{1,3}$/.test(pieces[0])) return null
  if (pieces.length > 2 && pieces.slice(1).some((x) => x.length !== 3)) return null
  if (pieces.length === 2 && !(/^[1-9]\d{0,2}$/.test(pieces[0]) && /^\d{3}$/.test(pieces[1]))) [whole, part] = pieces
  if (part.includes(other)) return null
  if (S.places && !part && /^\d+[.,]\d{1,2}$/.test(whole)) return null
  return Number(`${whole.replace(/[.,]/g, '') || 0}.${part || 0}`)
}
/** `3만5천`, `1억 2천만`, `30万` */
function readUnits(s) {
  let total = 0, section = 0, num = '', after = false
  for (const c of s) {
    if (/[\d.,]/.test(c)) { num += c; continue }
    const unit = BIG[c] ?? SMALL[c]
    const n = num ? readDigits(num) : null
    if (!unit || (num && n == null)) return null
    num = ''
    if (SMALL[c]) section += (n ?? 1) * unit
    else { total += (section + (n ?? (section ? 0 : 1))) * unit; section = 0 }
    after = true
  }
  if (!num) return total + section
  const n = readDigits(num)
  return n == null || (after && num.length < 2) ? null : total + section + n
}
/** What was typed, as `{ value, bad }`. Nothing typed is no value and no error. */
function readMoney(text, zero) {
  let s = text.normalize('NFKC').replace(/[\s'’]/g, '').replace(/원|円|元|[₩¥€]|R?\$|KRW|JPY|USD|EUR|CNY|BRL|CN(?=\d)/gi, '')
  if (!text.trim()) return { value: null, bad: null }
  let times = 1
  if (/\d(k|mil)$/i.test(s)) { times = 1000; s = s.replace(/(k|mil)$/i, '') }
  const n = /^[\d.,]+$/.test(s) ? readDigits(s) : s ? readUnits(s) : null
  const minor = n == null ? NaN : n * times * 10 ** S.places, value = Math.round(minor)
  if (!(Math.abs(minor - value) < 1e-3) || value < 0 || (!value && !zero)) return { value: null, bad: 'bad.amount' }
  return value > TOP ? { value: null, bad: 'bad.amount_top' } : { value, bad: null }
}

// ---------- the boxes ----------
let fieldSeq = 0
function fieldOf({ id, label, control, group, cls = '' }) {
  const n = ++fieldSeq
  const bad = h('span', { class: 'bad', id: `bad-${n}`, role: 'alert' }), note = h('span', { class: 'hint', id: `note-${n}`, 'aria-live': 'polite' }), marks = h('span', { class: 'marks' })
  const boxes = group ? [...control.querySelectorAll('select')] : [control]
  if (id) control.id = id
  else if (!group) control.id = `box-${n}`
  for (const x of boxes) x.setAttribute('aria-describedby', `note-${n} bad-${n}`)
  if (group) { control.setAttribute('role', 'group'); control.setAttribute('aria-label', label) }
  return {
    control, boxes, marks, error: null, value: null,
    wrap: h('div', { class: 'field ' + cls }, h(group ? 'span' : 'label', { class: 'name', for: group ? null : control.id }, label), control, marks, note, bad),
    fail(text) {
      bad.textContent = text ?? ''
      for (const x of boxes) text ? x.setAttribute('aria-invalid', 'true') : x.removeAttribute('aria-invalid')
    },
    get failed() { return !!bad.textContent },
    note(text) { note.textContent = text ?? '' },
    focus() { boxes[0].focus(); boxes[0].select?.() },
  }
}

/** `value` is in the smallest unit. It is read while it is typed and written out in order when the person leaves the box. */
function amountBox({ id, label, value = null, zero = false, change = () => {}, cls }) {
  const el = h('input', { type: 'text', inputmode: 'decimal', autocomplete: 'off', class: 'num', value: typed(value) })
  const box = fieldOf({ id, label, control: el, cls })
  Object.assign(box, {
    value,
    show(v) { box.value = v; box.error = null; el.value = typed(v); box.fail(null) },
    check() { if (box.error) box.fail(t(box.error)); return !box.error },
  })
  el.addEventListener('input', () => {
    const { value: v, bad } = readMoney(el.value, zero)
    box.value = v
    box.error = bad
    box.fail(null)
    change(v)
  })
  el.addEventListener('blur', () => { if (box.check() && box.value != null) el.value = typed(box.value) })
  return box
}

function textBox({ id, label, value = '', max, change = () => {}, cls }) {
  const el = h('input', { type: 'text', autocomplete: 'off', maxlength: max, value: value ?? '' })
  const box = fieldOf({ id, label, control: el, cls })
  Object.assign(box, { value: value ?? '', show(v) { box.value = v ?? ''; el.value = box.value; box.fail(null) } })
  el.addEventListener('input', () => { box.value = el.value; box.fail(null); change(box.value) })
  return box
}

function choiceBox({ id, label, value, options, change = () => {}, cls }) {
  const el = select(value, options, (v) => { box.value = v; box.fail(null); change(v) })
  const box = fieldOf({ id, label, control: el, cls })
  Object.assign(box, {
    value,
    show(v) { box.value = v; el.value = v },
    options(list) { el.replaceChildren(...list.map(([v, text]) => h('option', { value: v }, text))); el.value = box.value },
  })
  return box
}

const yearOf = (month) => Number(month.slice(0, 4))
const monthOf = (y, m) => `${y}-${String(m).padStart(2, '0')}`
/** A month, or none. `ask`: nothing is chosen yet, and the person has to. `must`: none is not offered. */
function monthBox({ id, label, value = null, ask = false, must = false, change = () => {}, cls }) {
  const year = h('select', { 'aria-label': t('goal.year') }), month = h('select', { 'aria-label': t('goal.month') })
  const box = fieldOf({ id, label, control: h('div', { class: 'pair' }, year, month), group: true, cls })
  const draw = () => {
    const now = yearOf(S.month), last = yearOf(S.max_due), own = box.value ? yearOf(box.value) : null
    const years = Array.from({ length: last - now + 1 }, (_, i) => now + i)
    if (own && !years.includes(own)) years.unshift(own)
    year.replaceChildren(...[box.asking && ['ask', t('goal.due_pick')], !must && ['', t('goal.due_none')], ...years.map((y) => [String(y), dateText(`${y}-01`, { year: 'numeric' })])]
      .filter(Boolean).map(([v, text]) => h('option', { value: v }, text)))
    year.value = box.asking ? 'ask' : own ? String(own) : ''
    month.hidden = !own
    if (!own) return
    const past = own < now
    const months = Array.from({ length: 12 }, (_, i) => monthOf(own, i + 1)).filter((m) => past || m === box.value || (m >= S.month && m <= S.max_due))
    month.replaceChildren(...months.map((m) => h('option', { value: m }, dateText(m, { month: 'long' }))))
    month.value = box.value
  }
  const pick = (v) => { box.value = v; box.asking = false; box.fail(null); draw(); change(v) }
  year.addEventListener('change', () => {
    const y = year.value
    if (y === 'ask') return
    const m = box.value ? Number(box.value.slice(5)) : Number(S.month.slice(5))
    pick(y ? [monthOf(y, m), S.month, S.max_due].sort()[1] : null)
  })
  month.addEventListener('change', () => pick(month.value))
  Object.assign(box, { value, asking: ask, show(v) { box.value = v; box.asking = false; box.fail(null); draw() } })
  draw()
  return box
}

/** The boxes of one goal, for the panel (`goal.*` texts) and for a row that is checked before it is saved (`check.*`). */
function goalFields(from, v, change, { ids = false, ask = false } = {}) {
  const id = (k) => ids ? `goal-${k}` : undefined, label = (k) => t(`${from}.${k}`)
  const on = (k) => (x) => { if (k === 'due') showMonthly(); change(k, x) }
  const f = {
    name: textBox({ id: id('name'), label: label('name'), value: v.name, max: 40, change: on('name'), cls: 'f-name' }),
    kind: choiceBox({ id: id('kind'), label: label('kind'), value: v.kind, options: kindOpts(), change: on('kind'), cls: 'f-kind' }),
    target: amountBox({ id: id('target'), label: label('target'), value: v.target, change: on('target'), cls: 'f-target' }),
    due: monthBox({ id: id('due'), label: label('due'), value: v.due, ask, change: on('due'), cls: 'f-due' }),
    monthly: amountBox({ id: id('monthly'), label: label('monthly'), value: v.monthly, change: on('monthly'), cls: 'f-monthly' }),
    start: amountBox({ id: id('start'), label: label('start'), value: v.start, zero: true, change: on('start'), cls: 'f-start' }),
  }
  const showMonthly = () => { f.monthly.wrap.hidden = !!f.due.value || !!f.due.asking }
  showMonthly()
  return Object.assign(f, { showMonthly })
}
const BOXES = ['name', 'kind', 'target', 'due', 'monthly', 'start']
/** Marks what cannot be saved and gives the first such box. */
function badField(f) {
  let first = null
  const fail = (k, key) => { f[k].fail(t(key)); first ??= f[k] }
  if (!f.name.value.trim()) fail('name', 'bad.name')
  if (f.target.error || f.target.value == null) fail('target', f.target.error ?? 'bad.target')
  if (f.due.asking) fail('due', 'bad.due')
  if (!f.monthly.wrap.hidden && f.monthly.error) fail('monthly', f.monthly.error)
  if (f.start.error) fail('start', f.start.error)
  return first
}
const goalValues = (f) => ({
  name: f.name.value.trim(), kind: f.kind.value, target: f.target.value, due: f.due.value,
  monthly: f.due.value ? null : f.monthly.value, start: f.start.value ?? 0,
})

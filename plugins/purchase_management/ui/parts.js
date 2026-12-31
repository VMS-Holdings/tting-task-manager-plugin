// What every screen of this plugin is put together from: pictures, buttons, numbers and days as a person writes them, fields that
// save by themselves, dialogs and menus. `S` is the state the server gave, `U` what only the screen knows.
let S = null
/** Every screen by the shape of its place: `orders`, `orders.one`, `orders.one.catalog`. See main.js. */
const SCREENS = {}
const U = { at: 'orders', data: null, active: true, notes: new Map(), busy: new Set() }

// lucide (ISC), and a few of our own
const ICONS = {
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>', plus: '<path d="M5 12h14"/><path d="M12 5v14"/>', minus: '<path d="M5 12h14"/>', search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>',
  star: '<path d="m12 3 2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 16.8l-5.4 2.9 1.1-6.1L3.2 9.4l6.1-.8z"/>', half: '<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 0 1 0 16z" fill="currentColor"/>',
  check: '<path d="m5 13 4 4L19 7"/>', clock: '<circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/>', alert: '<circle cx="12" cy="12" r="9"/><path d="M12 7v6M12 16.5v.5"/>', ring: '<circle cx="12" cy="12" r="8"/>',
  list: '<path d="M4 6h16M4 12h16M4 18h16"/>', grid: '<path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z"/>', calendar: '<path d="M4 6h16v14H4zM4 10h16M8 3v4M16 3v4"/>',
  gear: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>', read: '<path d="M4 5h16M4 10h9M4 15h6M17 12l1.300 2.700L21 16l-2.700 1.300L17 20l-1.300-2.700L13 16l2.700-1.300z"/>',
  grip: '<path d="M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01" stroke-width="3"/>', trash: '<path d="M5 7h14M10 11v6M14 11v6M7 7l1 13h8l1-13M9 7V4h6v3"/>', down: '<path d="m6 9 6 6 6-6"/>', up: '<path d="m6 15 6-6 6 6"/>',
  right: '<path d="m9 6 6 6-6 6"/>', left: '<path d="m15 6-6 6 6 6"/>', info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8v.01"/>', undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>', lock: '<path d="M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3"/>',
  copy: '<path d="M9 9h11v11H9zM5 15H4V4h11v1"/>', file: '<path d="M14 3H6v18h12V7zM14 3v4h4"/>', link: '<path d="M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1"/>', repeat: '<path d="M4 11V9a3 3 0 0 1 3-3h12l-3-3M20 13v2a3 3 0 0 1-3 3H5l3 3"/>', more: '<path d="M5 12h.01M12 12h.01M19 12h.01" stroke-width="3"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** Classes: fill · quiet · small · danger. One filled button on a screen. */
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const starBtn = (on, onclick) => icoBtn('star', t('star'), onclick, { class: 'icon star', 'aria-pressed': !!on })

const MARKS = { go: 'half', done: 'check', wait: 'clock', late: 'alert', none: 'ring', read: 'read' }
const pill = (look, text) => h('span', { class: `pill ${look}` }, svg(MARKS[look], 12), h('span', { class: 'clip' }, text))
/** The states of an order as pills: where it stands, and once confirmed what has come and what is billed. */
function orderPills(o) {
  const look = { draft: 'none', sent: 'go', approval: 'wait', order: o.received === 'all' || o.received === 'closed' ? 'done' : 'go', cancelled: 'none' }[o.state]
  const came = { none: 'none', part: 'wait', all: 'done', closed: 'done' }[o.received]
  return [pill(look, t(`order_state.${o.state}`)),
    o.late ? pill('late', t('received.late')) : o.state === 'order' && o.received ? pill(came, t(`received.${o.received}`)) : null,
    o.state === 'order' && o.billed === 'waiting' ? pill('wait', t('billed.waiting')) : null]
}
const billPill = (b) => b.state !== 'posted' ? pill('none', t(`bill_state.${b.state}`)) : pill(b.pay === 'paid' ? 'done' : b.days_late > 0 ? 'late' : b.pay === 'part' ? 'wait' : 'go', t(`pay.${b.pay}`))

// ---------- numbers and days ----------
const number = (n, most = 0, least = 0) => new Intl.NumberFormat(lang, { maximumFractionDigits: most, minimumFractionDigits: least }).format(n)
const fmt = {
  qty: (n) => (n == null ? '-' : number(n / 1000, 3)),
  /** With its unit. */
  many: (n, unit) => `${fmt.qty(n)}${unit ? ` ${unit}` : ''}`,
  price: (n) => (n == null ? '' : number(n / 10000, 4, n % 10000 ? Math.min(S?.digits ?? 0, 2) : S?.digits ?? 0)),
  amount: (n) => (n == null ? '-' : number(n / 10 ** S.digits, S.digits, S.digits)),
  money: (n) => (n == null ? '-' : new Intl.NumberFormat(lang, { style: 'currency', currency: S.currency, currencyDisplay: 'narrowSymbol', minimumFractionDigits: S.digits, maximumFractionDigits: S.digits }).format(n / 10 ** S.digits)),
  moneyPrice: (n) => (n == null ? '-' : new Intl.NumberFormat(lang, { style: 'currency', currency: S.currency, currencyDisplay: 'narrowSymbol', minimumFractionDigits: S.digits, maximumFractionDigits: 4 }).format(n / 10000)),
  rate: (n) => (n == null ? '-' : `${number(n / 100, 2)}%`),
  /** 2026. 12. 31. without the year when it is this one. */
  day(d) {
    if (!d) return '-'
    const date = dayOf(d)
    return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', year: d.slice(0, 4) === S?.today?.slice(0, 4) ? undefined : 'numeric', timeZone: 'UTC' }).format(date)
  },
  /** Today, tomorrow and yesterday in words, others as a day. */
  near(d) {
    const n = daysTo(d)
    if (!d) return '-'
    return Math.abs(n) <= 1 ? t(n === 0 ? 'day.today' : n > 0 ? 'day.tomorrow' : 'day.yesterday') : fmt.day(d)
  },
  time: (ms) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', year: new Date(ms).getFullYear() === new Date().getFullYear() ? undefined : 'numeric' }).format(ms),
  terms(v) { const [kind, n] = (v || 'none').split(':'); return t(`terms.${kind}`, { n: Number(n ?? 0) }) },
}
const dayOf = (d) => new Date(`${d}T00:00:00Z`)
/** Days from today, below 0 for what is over. */
const daysTo = (d) => (d ? Math.round((dayOf(d) - dayOf(S.today)) / 86400000) : 0)
const addDays = (d, n) => new Date(dayOf(d).getTime() + n * 86400000).toISOString().slice(0, 10)

const POINT = () => new Intl.NumberFormat(lang).formatToParts(1.5).find((p) => p.type === 'decimal').value
/**
 * What a person typed as a whole number of the smallest part. Null: empty. NaN: not a number. A mark that groups thousands in this
 * language is read so only with three digits after each: `1.5` typed in French is one and a half.
 */
function parseNumber(text, scale) {
  let s = String(text).normalize('NFKC').replace(/[\s'’%]/g, '').replace(/^[^\d.,+-]+|[^\d.,]+$/g, '')
  if (!s) return String(text).trim() ? NaN : null
  const marks = s.match(/[.,]/g) ?? [], kinds = new Set(marks), last = marks.at(-1)
  const point = kinds.size === 2 ? last : marks.length !== 1 ? null : last === POINT() || !/^[+-]?[1-9]\d{0,2}[.,]\d{3}$/.test(s) ? last : null
  const [whole, rest = ''] = point ? [s.slice(0, s.lastIndexOf(point)), s.slice(s.lastIndexOf(point) + 1)] : [s]
  if (/[.,]/.test(whole) && !/^[+-]?\d{1,3}([.,])\d{3}(\1\d{3})*$/.test(whole)) return NaN
  s = `${whole.replace(/[.,]/g, '')}${point ? `.${rest}` : ''}`
  if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(s)) return NaN
  const n = Math.round(Number(s) * scale)
  return Number.isSafeInteger(n) ? n : NaN
}
/** How each kind of field is written and read. */
const KINDS = {
  text: { write: (v) => v ?? '', read: (v) => v.trim() },
  qty: { write: (v) => (v == null ? '' : fmt.qty(v)), read: (v) => parseNumber(v, 1000), number: true },
  price: { write: (v) => fmt.price(v), read: (v) => parseNumber(v, 10000), number: true },
  amount: { write: (v) => (v == null ? '' : fmt.amount(v)), read: (v) => parseNumber(v, 10 ** S.digits), number: true },
  rate: { write: (v) => (v == null ? '' : number(v / 100, 2)), read: (v) => parseNumber(v, 100), number: true },
  int: { write: (v) => (v == null ? '' : number(v)), read: (v) => parseNumber(v, 1), number: true },
  day: { write: (v) => v ?? '', read: (v) => v },
}

// ---------- fields that save by themselves ----------
/**
 * `saver('orders.set', id, 'deadline', o.deadline)` gives what `cell` needs: it saves when the person leaves the field, says under it
 * why it was not saved, and when somebody else changed it meanwhile it shows both values and lets the person choose.
 */
const saver = (method, id, field, value, more = {}) => ({ key: `${method}:${id}:${field}`, value, save: (now, force, was = value) => call(method, { id, field, value: now, was, force, ...more }) })
/** What stood in a field when the person began to type. The screen may have been drawn anew with another value since then. */
const BEGAN = new Map()
const began = (at) => ({ oninput: () => { if (!BEGAN.has(at.key)) BEGAN.set(at.key, at.value) }, onblur: () => BEGAN.delete(at.key) })
const noteKey = (at) => `note-${at.key.replace(/\W+/g, '-')}`
/**
 * An input. `at` is from `saver`; `kind` is one of KINDS; `props` go on the element. Put `noteOf(at, kind)` under it.
 * An emptied number is 0, with `empties` it is null.
 * `after(answer)` runs when it is saved, before the screen is read again.
 */
function cell(at, kind, label, { empties = false, ...props } = {}, after) {
  const k = KINDS[kind], note = U.notes.get(at.key)
  const node = h('input', {
    class: k.number ? 'num' : '', type: kind === 'day' ? 'date' : 'text', inputmode: k.number ? 'decimal' : null, autocomplete: 'off', 'aria-label': label,
    value: note?.typed ?? k.write(at.value), 'aria-invalid': note ? true : null, 'aria-describedby': note ? noteKey(at) : null,
    onkeydown: (e) => {
      if (e.key === 'Escape' && node.value !== k.write(at.value)) { e.stopPropagation(); node.value = k.write(at.value); BEGAN.delete(at.key); TYPED.saved(node); if (U.notes.delete(at.key)) drawAround(show) }
    },
    onchange: () => {
      const now = k.read(node.value)
      if (Number.isNaN(now)) return noteAt(at, { typed: node.value, why: t('error.number') })
      if (now === at.value || (now === null && k.number && at.value === 0)) { node.value = k.write(at.value); if (U.notes.delete(at.key)) showSoon(); return }
      saveAt(at, now === null && k.number && !empties ? 0 : now, false, node, after)
    }, ...began(at), ...props,
  })
  return node
}
/** Once the focus has moved on: a field left with Tab must not lose the one the person goes to. */
const showSoon = () => setTimeout(() => drawAround(show))
function noteAt(at, note) { U.notes.set(at.key, note); showSoon() }
async function saveAt(at, now, force, node, after) {
  const typed = node?.value, was = BEGAN.get(at.key)
  BEGAN.delete(at.key)
  try {
    const answer = await at.save(now, force, was)
    if (answer?.clash) return noteAt(at, { typed, mine: now, now: answer.clash.now, after })
    U.notes.delete(at.key)
    if (node) TYPED.saved(node, typed)
    if ((await after?.(answer)) === false) return
    await reload()
  } catch (e) { noteAt(at, { typed, why: errorText(e) }) }
}
/** What went wrong with a field, or nothing. */
function noteOf(at, kind = 'text', write = KINDS[kind].write) {
  const note = U.notes.get(at.key)
  if (!note) return null
  if (note.why) return h('p', { class: 'why', id: noteKey(at) }, note.why)
  return h('p', { class: 'clash', id: noteKey(at) }, t('clash.changed', { value: write(note.now) || '-' }),
    btn(t('clash.mine', { value: write(note.mine) || '-' }), () => saveAt(at, note.mine, true, null, note.after), 'small'), btn(t('clash.keep'), () => { U.notes.delete(at.key); reload() }, 'small quiet'))
}
/** `options`: [[value, text]]. Saves at once. */
function pick(at, options, label, props = {}, after) {
  return h('select', { 'aria-label': label, onchange: (e) => saveAt(at, e.target.value, false, null, after), ...props }, options.map(([v, text]) => h('option', { value: v, selected: v === at.value }, text)))
}
/** One line of a form: the name on the left, the field on the right, what is wrong under it. */
function kv(label, field, ...under) {
  const id = field.id || `f-${Math.random().toString(36).slice(2, 8)}`
  const own = field.matches?.('input, select, textarea')
  if (own) field.id = id
  return h('div', { class: 'kv' }, own ? h('label', { for: id }, label) : h('span', { class: 'k' }, label), own ? field : h('span', { class: 'v' }, field), under)
}
/** A named field of a dialog. */
const labelled = (label, field, ...under) => h('label', { class: 'field' }, h('span', {}, label), field, under)

const TERMS = ['', 'now', 'days:7', 'days:15', 'days:30', 'days:45', 'days:60', 'month_end', 'next_month_end', 'next_month_day:10', 'next_month_day:15', 'next_month_day:25']
const termOptions = (now) => [...new Set([...TERMS, now ?? ''])].map((v) => [v, fmt.terms(v)])

// ---------- doing something ----------
let sayTimer
/** A line at the bottom of the screen, with one thing to do about it: `act: [text, run]` or `undo: token`. */
function say(text, { error = false, act = null, undo = null, ms = 6000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  if (undo) act = [t('undo'), () => run(async () => { await call('undo', { token: undo }); say(t('undone')) })]
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, '', { id: undo ? 'undo' : 'say-act' })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true })
let running = false
/** One change at a time, then the screen reads again. A second press while it runs does nothing. The pressed button shows that it works. */
async function run(work, button = null) {
  if (running) return
  running = true
  const wait = button?.isConnected && setTimeout(() => { button.disabled = true; button.prepend(spin()) }, 250)
  try { return await work() } catch (e) { sayError(e) } finally {
    clearTimeout(wait)
    running = false
    await reload()
  }
}
/** What a list action answered: how many were done, and what was refused with the reason. */
function sayDone(answer, text) {
  const no = answer.refused ?? []
  if (!no.length) return say(text, { undo: answer.undo })
  say([answer.done.length ? text : null, ...no.slice(0, 3).map((r) => `${r.number}: ${t(r.error)}`), no.length > 3 ? t('more_n', { n: no.length - 3 }) : null].filter(Boolean).join(' · '), { error: !answer.done.length, undo: answer.undo, ms: 10000 })
}
/** Files the server has made go into the downloads folder. The app says so, with a button that opens the folder. */
async function saveFiles(args, button) {
  const made = await run(() => call('file.save', args), button)
  for (const file of made?.files ?? []) {
    try {
      const kept = await Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(() => r(null), 8000))])
      say(t(kept ? 'file.saved' : 'file.made', { name: kept?.name ?? file.split('/').pop() }))
    } catch (e) { sayError(e) }
  }
}

// ---------- what floats ----------
let closeOver = null
/**
 * `dialog({ title, body, foot, big, onclose })`. Escape and a press beside it close it, and the focus goes back. The answer has `close`.
 * With `asks`, a function that says whether something typed would be lost, closing asks first.
 */
function dialog({ title, body, foot = [], big = false, onclose, asks }) {
  closeOver?.()
  const back = document.activeElement
  const close = () => { if (closeOver !== close) return; closeOver = null; put('over'); back?.isConnected && back.focus(); onclose?.() }
  const leave = async () => { if (!asks?.() || await confirmAsk(t('leave.title'), t('leave.body'), t('leave.ok'), true)) close() }
  const box = h('div', { class: 'dialog' + (big ? ' big' : ''), id: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
    h('header', {}, h('h2', {}, title), icoBtn('x', t('close'), leave, { id: 'dialog-close' })), h('div', { class: 'in' }, body), foot.length > 0 && h('footer', {}, foot))
  put('over', h('div', {
    class: 'veil', onmousedown: (e) => { if (e.target === e.currentTarget) leave() },
    onkeydown: (e) => {
      if (e.key === 'Escape') { e.preventDefault(); leave() }
      if (e.key !== 'Tab') return
      const all = [...box.querySelectorAll('button, input, select, textarea, a[href]')].filter((x) => !x.disabled && x.offsetParent)
      const [first, last] = [all[0], all.at(-1)]
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus() } else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus() }
    },
  }, box))
  closeOver = close
  ;(box.querySelector('.in input, .in select, .in textarea') ?? box.querySelector('footer .fill') ?? box.querySelector('button')).focus()
  return { close, box }
}
/** `items`: { text, run, icon, danger, why, id, on }. With `why` it cannot be pressed now, and says so. */
function menu(button, items) {
  const close = () => { list.remove(); removeEventListener('mousedown', away, true); removeEventListener('resize', close); button.setAttribute('aria-expanded', 'false') }
  const away = (e) => { if (!list.contains(e.target)) close() }
  const list = h('div', { class: 'menu', role: 'menu', onkeydown: (e) => {
    const all = [...list.querySelectorAll('button:not(:disabled)')], at = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.stopPropagation(); close(); button.focus() }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all[(at + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length]?.focus() }
  } }, items.filter(Boolean).map((x) => x instanceof Node ? x : h('button', { type: 'button', role: x.on == null ? 'menuitem' : 'menuitemcheckbox', 'aria-checked': x.on, id: x.id, disabled: !!x.why, title: x.why, class: x.danger ? 'bad' : '', onclick: () => { close(); x.run() } },
    x.icon && svg(x.icon), h('span', {}, x.text, x.why && h('span', { class: 'hint', style: 'display:block' }, x.why)), x.on && [h('span', { class: 'gap' }), svg('check')])))
  document.body.append(list)
  place(list, button)
  button.setAttribute('aria-expanded', 'true')
  addEventListener('mousedown', away, true)
  addEventListener('resize', close)
  list.querySelector('button:not(:disabled), input')?.focus()
}
function place(list, by) {
  const at = by.getBoundingClientRect(), { width, height } = list.getBoundingClientRect()
  list.style.left = `${Math.max(8, Math.min(at.left, innerWidth - width - 8))}px`
  list.style.top = `${at.bottom + 4 + height > innerHeight && at.top > height + 8 ? at.top - height - 4 : Math.min(at.bottom + 4, innerHeight - Math.min(height, innerHeight - 16) - 8)}px`
}
/**
 * A field that finds something by a few letters. `find(text)` gives rows, `text(row)` their words ([name, hint]), `choose(row)` takes one.
 * `make(text)`, when given, offers to make what is not there, with the words `t(makeKey, {name})`.
 */
function finder({ label, value = '', placeholder = '', find, text, choose, make, makeKey, id, cls = '' }) {
  let rows = [], at = -1, list = null, turn = 0, timer
  const shut = () => { clearTimeout(timer); turn++; list?.remove(); list = null; input.setAttribute('aria-expanded', 'false'); input.removeAttribute('aria-activedescendant') }
  const take = (n) => { const q = input.value.trim(); shut(); n < rows.length ? choose(rows[n]) : make?.(q) }
  const mark = (n) => { at = n; list?.querySelectorAll('[role=option]').forEach((b, i) => { b.classList.toggle('at', i === n); b.setAttribute('aria-selected', String(i === n)); if (i === n) { b.scrollIntoView({ block: 'nearest' }); input.setAttribute('aria-activedescendant', b.id) } }) }
  const look = async () => {
    const mine = ++turn, q = input.value.trim()
    let got
    try { got = await find(q) } catch (e) { return sayError(e) }
    if (mine !== turn || !input.isConnected || document.activeElement !== input) return
    rows = got
    const canMake = make && q && !rows.some((r) => text(r)[0].toLowerCase() === q.toLowerCase())
    list?.remove()
    list = h('div', { class: 'menu', role: 'listbox', 'aria-label': label }, rows.map((r, n) => { const [name, hint] = text(r); return h('button', { type: 'button', role: 'option', id: `opt-${n}`, tabindex: -1, 'aria-selected': 'false', onmousedown: (e) => e.preventDefault(), onclick: () => take(n) }, h('span', { class: 'two' }, name), hint && [h('span', { class: 'gap' }), h('span', { class: 'hint' }, hint)]) }),
      canMake && h('button', { type: 'button', role: 'option', id: `opt-${rows.length}`, tabindex: -1, 'aria-selected': 'false', onmousedown: (e) => e.preventDefault(), onclick: () => take(rows.length) }, svg('plus'), t(makeKey, { name: q })),
      !rows.length && !canMake && h('p', { class: 'hint', style: 'padding:8px' }, t('nothing_found')))
    list.owner = input
    document.body.append(list)
    list.style.minWidth = `${Math.max(220, input.offsetWidth)}px`
    place(list, input)
    input.setAttribute('aria-expanded', 'true')
    mark(q && (rows.length || canMake) ? 0 : -1)
  }
  const input = h('input', {
    type: 'text', id, class: cls, value, placeholder, role: 'combobox', autocomplete: 'off', 'aria-label': label, 'aria-expanded': 'false', 'aria-autocomplete': 'list',
    onfocus: () => { input.select(); look() }, onblur: () => setTimeout(() => { if (document.activeElement !== input) { shut(); if (input.isConnected) input.value = value } }, 120),
    oninput: () => { clearTimeout(timer); timer = setTimeout(look, 120) },
    onkeydown: (e) => {
      if (e.isComposing) return
      const n = list ? list.querySelectorAll('[role=option]').length : 0
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); if (n) mark((at + (e.key === 'ArrowDown' ? 1 : -1) + n) % n); else look() }
      if (e.key === 'Enter' && list && at >= 0) { e.preventDefault(); take(at) }
      if (e.key === 'Escape' && list) { e.stopPropagation(); shut(); input.value = value }
    },
  })
  return input
}
const findVendors = async (q) => (await call('vendors.list', { q, limit: 12 })).rows
const findItems = (vendor_id) => async (q) => (await call('items.list', { q, vendor_id, limit: 12 })).rows

// ---------- parts of pages ----------
const narrow = () => innerWidth < 600
const seg = (items, now, choose, label) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, items.map(([v, text, more = {}]) => h('button', { type: 'button', 'aria-pressed': v === now, onclick: () => choose(v), ...more }, text)))
/** `acts`: buttons, the first one filled. */
const emptyState = (title, body, acts = [], picture = null) => h('div', { class: 'empty' }, picture, h('h2', {}, title), body && h('p', {}, body), acts.length > 0 && h('div', { class: 'acts' }, acts))
function truck() {
  const span = h('span', { 'aria-hidden': 'true' })
  span.innerHTML = '<svg class="pic" viewBox="0 0 132 84" fill="none" stroke-width="2" stroke-linejoin="round"><path d="M6 72h120" stroke="var(--input)"/><path d="M12 26h62v40H12z" fill="var(--panel)" stroke="var(--ink2)"/><path d="M74 38h22l14 14v14H74z" fill="var(--pm-soft)" stroke="var(--pm)"/><circle cx="32" cy="68" r="8" fill="var(--bg)" stroke="var(--ink2)"/><circle cx="92" cy="68" r="8" fill="var(--bg)" stroke="var(--ink2)"/><path d="M24 38h22M24 46h34" stroke="var(--pm)"/></svg>'
  return span
}
const loadSample = (button) => run(async () => { await call('sample.load'); say(t('sample.loaded')) }, button)
const sampleMark = (x) => x.sample && !S.mixed ? null : x.sample ? pill('none', t('sample.mark')) : null
/** `steps`: [[text, 'past' | 'now' | '']] */
const stepsBar = (steps) => h('ol', { class: 'steps' }, steps.map(([text, is]) => h('li', { class: is === 'past' ? 'past' : '', 'aria-current': is === 'now' ? 'step' : null }, is === 'past' && svg('check', 12), text)))

/** How a value of the history is written, by the name of its field. */
function historyValue(doc, field, v) {
  const f = field.replace(/^line:/, '')
  if (v === '' || v === 'null') return t('log.nothing')
  if (['qty', 'received'].includes(f)) return fmt.qty(Number(v))
  if (f === 'price') return fmt.moneyPrice(Number(v))
  if (['net', 'total', 'payment', 'tax_own'].includes(f)) return fmt.money(Number(v))
  if (['discount', 'tax'].includes(f)) return fmt.rate(Number(v))
  if (['deadline', 'arrival', 'due', 'day', 'ack_day', 'done_day'].includes(f)) return fmt.day(v)
  if (f === 'terms') return fmt.terms(v)
  if (f === 'sent_at') return fmt.time(Number(v))
  if (f === 'state') return t(`${doc}_state.${v}`)
  if (['star', 'locked', 'own_due', 'closed'].includes(f)) return t(v === '1' || v === 'true' ? 'on' : 'off')
  return v
}
/** What happened to a document, and a place to write a note. `doc`: order · receipt · bill. */
function logSide(doc, x) {
  const box = h('textarea', { id: 'note', rows: 1, maxlength: 2000, placeholder: t('log.write'), 'aria-label': t('log.write') })
  const add = (e) => { const text = box.value.trim(); if (!text) return box.focus(); run(async () => { await call('note.add', { doc, id: x.id, text }); box.value = ''; TYPED.field = null }, e.currentTarget) }
  return h('aside', { class: 'log' }, h('div', { class: 'say' }, box, btn(t('log.add'), add)),
    h('ul', { class: 'log' }, x.history.map((r) => h('li', { 'data-id': `h${r.id}` }, h('span', { class: 'by' }, `${r.who === 'me' ? S.me || t('log.me') : t(`log.${r.who}`)} · ${fmt.time(r.at)}`),
      /^line_(added|deleted)$/.test(r.field) ? h('span', {}, `${t(`fields.${r.field}`)} `, h('b', {}, r.now || r.was)) : r.kind === 'changed' ? h('span', {}, r.body && `${r.body} · `, `${t(`fields.${doc === 'receipt' && r.field === 'due' ? 'arrival' : r.field.replace(/^line:/, '')}`)} `, `${historyValue(doc, r.field, r.was)} → `, h('b', {}, historyValue(doc, r.field, r.now))) : r.kind === 'made' ? t('log.made') : r.kind === 'undone' ? t('undone') : h('span', { style: 'white-space:pre-wrap' }, r.body)))))
}

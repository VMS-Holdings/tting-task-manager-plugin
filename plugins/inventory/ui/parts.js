// Pieces that more than one page uses. `S` is what is saved, as `state` gives it.
let S = null
/** Pages by name: { fixed, draw(root, args), refresh(root, args)?, typed()?, guard()? }. `typed`: something is not saved yet. See main.js. */
const PAGES = {}

// ---------- items ----------
const itemOf = (id) => S.byId.get(id) ?? null
const attrOf = (id) => S.attrs.find((a) => a.id === id) ?? null
const partnerOf = (id) => S.partners.find((p) => p.id === id) ?? null
const words = (text) => String(text ?? '').toLowerCase().trim().split(/\s+/).filter(Boolean)
/** Every word is somewhere in the name, the codes, the attribute values or the prices. */
function matches(item, query) {
  const all = words(query)
  if (!all.length) return true
  item.hay ??= [item.name, item.sku, item.barcode, String(item.buy), String(item.sell), ...S.attrs.map((a) => textOf(a, item.values[a.id]))].join('\n').toLowerCase()
  return all.every((w) => item.hay.includes(/^\d{1,3}(,\d{3})+$/.test(w) ? w.replaceAll(',', '') : w))
}
/** The value of an attribute as it is read. */
function textOf(attr, value) {
  if (value == null || value === '') return ''
  if (attr.kind === 'file') return value.name ?? ''
  return attr.kind === 'number' ? amount(Number(value)) : String(value)
}
const byName = (a, b) => a.name.localeCompare(b.name, lang, { numeric: true }) || a.id - b.id
/** Values used before in a text attribute, the most used first. */
function usedValues(attr, typed = '', most = 8) {
  const n = new Map()
  for (const i of S.items) { const v = i.values[attr.id]; if (typeof v === 'string' && v) n.set(v, (n.get(v) ?? 0) + 1) }
  const low = typed.trim().toLowerCase()
  return [...n].filter(([v]) => v.toLowerCase().includes(low) && v !== typed).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0], lang)).slice(0, most).map(([v]) => v)
}
/** Photo, name and the line of values under it. Takes an item of the state or of a record ({ name, line, photo, gone }). */
const thing = (item, size = 40) => [photo(item, size), h('span', { class: 'who' },
  h('span', { class: 'cut' + (item.gone || item.deleted_at ? ' gone' : ''), title: item.name }, item.name), item.line && h('span', { class: 'sub cut', title: item.line }, item.line))]
const stockOf = (n, cls = 'stock') => h('span', { class: `${cls} num${n < 0 ? ' minus' : ''}` }, amount(n).replace('-', '−'))
/** low, soon, over or nothing. `status` of an item: low, soon, over, ok or null when it has no safety stock. */
const statusPill = (item) => (['low', 'soon', 'over'].includes(item.status) ? h('span', { class: `pill ${item.status}` }, t(`status.${item.status}`), ' ', signed(minus(item.stock, item.safety))) : null)

/** An input that opens a list of items under it. Typing filters; arrows and Enter choose. */
function itemPicker({ id, label, hint, taken = () => false, onpick, onadd, icon = 'plus', clear = true }) {
  let shown = [], at = 0
  const input = h('input', { id, placeholder: hint ?? t('pick.hint'), 'aria-label': label ?? t('pick.hint'), autocomplete: 'off', role: 'combobox', 'aria-expanded': 'false' })
  const wrap = h('div', { class: 'find' }, svg(icon, 17), input)
  const opts = h('div', { class: 'opts', role: 'listbox' })
  const box = h('div', { class: 'menu pick' }, opts, onadd && h('button', { class: 'foot', type: 'button', onclick: () => { const typed = input.value; closePop(); onadd(typed) } }, svg('plus', 16), t('item.add')))
  const choose = (item) => { closePop(); if (clear) input.value = ''; onpick(item) }
  function draw() {
    const typed = words(input.value), named = (i) => (typed.every((w) => i.name.toLowerCase().includes(w)) ? 0 : 1)
    shown = S.items.filter((i) => matches(i, input.value)).sort((a, b) => named(a) - named(b) || byName(a, b)).slice(0, 200)
    at = Math.min(at, Math.max(0, shown.length - 1))
    refill(opts, shown.length ? shown.map((i, n) => h('button', { class: `r${n === at ? ' at' : ''}${taken(i) ? ' have' : ''}`, type: 'button', role: 'option', 'aria-selected': n === at, tabindex: '-1', 'data-item': i.id, onclick: () => choose(i) },
      thing(i, 34), taken(i) && h('span', { class: 'sub' }, t('pick.taken')), stockOf(i.stock))) : h('p', { class: 'empty', style: 'padding:18px' }, t(S.items.length ? 'find.none' : 'pick.no_items')))
  }
  const open = () => { if (popped?.box === box) return; at = 0; draw(); pop(wrap, box, { width: 'same', end: () => input.setAttribute('aria-expanded', 'false') }); input.setAttribute('aria-expanded', 'true') }
  input.addEventListener('focus', open)
  input.addEventListener('click', open)
  input.addEventListener('input', () => { at = 0; if (popped?.box === box) { draw(); popped.place() } else open() })
  input.addEventListener('keydown', (e) => {
    if (e.isComposing) return
    if (e.key === 'Tab') return closePop()
    if (['ArrowDown', 'ArrowUp'].includes(e.key)) { e.preventDefault(); if (popped?.box !== box) return open(); at = Math.max(0, Math.min(shown.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1))); draw(); opts.children[at]?.scrollIntoView({ block: 'nearest' }) }
    if (e.key === 'Enter') { e.preventDefault(); if (popped?.box !== box) open(); else if (shown[at]) choose(shown[at]) }
  })
  wrap.input = input
  return wrap
}

/** Chooses a partner of `kind` (supplier, customer). `onchange(id or null)`. `onadd(typed, done)` opens the window for a new one. */
function partnerPicker({ id, kind, value, onchange, onadd }) {
  const input = h('input', { id, placeholder: t('partner.choose'), 'aria-label': t('field.partner'), autocomplete: 'off' })
  const cross = icoBtn('x', t('act.clear'), () => { value = null; show(); onchange(null) }, { size: 14 })
  const arrow = icoBtn('down', t('partner.choose'), () => input.focus(), { size: 15, tabindex: '-1' })
  const wrap = h('div', { class: 'combo' }, input, cross, arrow)
  const show = () => { input.value = value ? partnerOf(value)?.name ?? '' : ''; cross.hidden = !value; arrow.hidden = !!value }
  let typing = false, at = -1
  const box = h('div', { class: 'menu pick' })
  const pick = (id) => { value = id; typing = false; closePop(); show(); onchange(id) }
  const draw = () => {
    const low = typing ? input.value.trim().toLowerCase() : ''
    const list = S.partners.filter((p) => p.kind === kind && !p.deleted_at && p.name.toLowerCase().includes(low)).sort(byName)
    box.list = list
    refill(box, h('div', { class: 'opts', role: 'listbox', style: 'padding:5px' }, list.length ? list.map((p, n) => h('button', { type: 'button', role: 'option', 'aria-selected': n === at, tabindex: '-1', class: `r${n === at ? ' at' : ''}`, style: 'min-height:36px;border-radius:6px', 'data-partner': p.id, onclick: () => pick(p.id) }, h('span', { class: 'cut' }, p.name))) : h('p', { class: 'sub', style: 'padding:8px 10px' }, t('partner.none'))),
      h('button', { class: 'foot', type: 'button', onclick: () => { const typed = typing ? input.value.trim() : ''; closePop(); onadd(typed, pick) } }, svg('plus', 16), t('partner.add')))
  }
  const open = () => { if (popped?.box === box) return; typing = false; at = -1; draw(); pop(wrap, box, { width: Math.max(215, wrap.offsetWidth), end: () => { typing = false; show() } }); input.select() }
  input.addEventListener('focus', open)
  input.addEventListener('click', open)
  input.addEventListener('input', () => { if (popped?.box !== box) open(); typing = true; at = 0; draw(); popped.place() })
  input.addEventListener('keydown', (e) => {
    if (e.isComposing) return
    if (e.key === 'Tab') return closePop()
    if (['ArrowDown', 'ArrowUp'].includes(e.key)) { e.preventDefault(); if (popped?.box !== box) return open(); at = Math.max(0, Math.min(box.list.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1))); draw() }
    if (e.key === 'Enter') { e.preventDefault(); if (popped?.box === box && box.list[at]) pick(box.list[at].id) }
  })
  show()
  wrap.input = input
  return wrap
}

// ---------- dates ----------
const monthName = (at) => new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(at)
/** One month to choose days in. `from`, `to`: day starts that are chosen. `max`: the last day that may be chosen. */
function calendar({ month, from = null, to = null, max = Infinity, onpick, onmonth }) {
  const first = new Date(month); first.setDate(1); first.setHours(0, 0, 0, 0)
  const lead = first.getDay(), days = new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate()
  const move = (n) => onmonth(new Date(first.getFullYear(), first.getMonth() + n, 1).getTime())
  const today = dayStart(Date.now())
  const name = new Intl.DateTimeFormat(lang, { weekday: 'narrow' })
  return h('div', {},
    h('div', { style: 'display:flex;align-items:center;justify-content:space-between;margin-bottom:6px' }, icoBtn('left', t('date.before'), () => move(-1)), h('b', { style: 'font-weight:600' }, monthName(first)), icoBtn('right', t('date.after'), () => move(1))),
    h('div', { class: 'cal' }, Array.from({ length: 7 }, (_, i) => h('span', { class: 'sub' }, name.format(new Date(2023, 0, 1 + i)))), Array.from({ length: lead }, () => h('span')),
      Array.from({ length: days }, (_, i) => {
        const at = new Date(first.getFullYear(), first.getMonth(), i + 1).getTime()
        const on = at === from || at === to, mid = from != null && to != null && at > from && at < to
        return h('button', { type: 'button', class: `num${on ? ' on' : mid ? ' mid' : ''}${at === today ? ' today' : ''}`, disabled: at > max, 'data-day': ymd(at), 'aria-label': ymd(at), 'aria-pressed': on, onclick: () => onpick(at) }, i + 1)
      })))
}
const PRESETS = ['all', 'today', 'd7', 'd30', 'month', 'last_week', 'last_month']
/** { preset, from, to }: day starts, both ends counted. Both are null for `all`. */
function periodOf(preset) {
  const today = dayStart(Date.now()), d = new Date(today)
  if (preset === 'today') return { preset, from: today, to: today }
  if (preset === 'd7') return { preset, from: addDays(today, -6), to: today }
  if (preset === 'd30') return { preset, from: addDays(today, -29), to: today }
  if (preset === 'month') return { preset, from: new Date(d.getFullYear(), d.getMonth(), 1).getTime(), to: today }
  if (preset === 'last_week') { const monday = addDays(today, -((d.getDay() + 6) % 7) - 7); return { preset, from: monday, to: addDays(monday, 6) } }
  if (preset === 'last_month') return { preset, from: new Date(d.getFullYear(), d.getMonth() - 1, 1).getTime(), to: new Date(d.getFullYear(), d.getMonth(), 0).getTime() }
  return { preset: 'all', from: null, to: null }
}
/** What the methods take: from the first moment of the first day up to the first moment after the last. */
const spanOf = (p) => ({ from: p.from, to: p.to == null ? null : addDays(p.to, 1) })
const periodText = (p) => (p.preset && PRESETS.includes(p.preset) ? t(`date.${p.preset}`) : p.from === p.to ? ymd(p.from) : `${ymd(p.from)} ~ ${ymd(p.to)}`)
/** The period before or after: whole months stay whole months, else the same number of days. */
function shiftPeriod(p, n) {
  const a = new Date(p.from), b = new Date(p.to)
  const whole = a.getDate() === 1 && addDays(p.to, 1) === new Date(b.getFullYear(), b.getMonth() + 1, 1).getTime() && a.getMonth() === b.getMonth() && a.getFullYear() === b.getFullYear()
  if (whole) return { from: new Date(a.getFullYear(), a.getMonth() + n, 1).getTime(), to: new Date(a.getFullYear(), a.getMonth() + n + 1, 0).getTime() }
  const days = Math.round((p.to - p.from) / DAY) + 1
  return { from: addDays(p.from, n * days), to: addDays(p.to, n * days) }
}
/** The button that opens the calendar, with arrows to the period before and after. */
function periodPicker({ value, onchange, all = true }) {
  const button = btn([h('span', {}, periodText(value)), svg('down', 14)], () => {
    if (popped?.anchor === button) return closePop()
    let month = value.to ?? Date.now(), first = null
    const box = h('div', { class: 'menu', style: 'display:flex;gap:12px;max-width:none;max-height:none;padding:12px' })
    const done = (v) => { closePop(); onchange(v) }
    const draw = () => refill(box, h('div', { style: 'width:240px' }, calendar({ month, from: first ?? value.from, to: first ?? value.to, onmonth: (m) => { month = m; draw() },
      onpick: (at) => { if (first == null) { first = at; draw() } else done({ preset: null, from: Math.min(first, at), to: Math.max(first, at) }) } }), h('p', { class: 'sub', style: 'margin-top:8px' }, t(first == null ? 'date.pick_first' : 'date.pick_last'))),
      h('div', { style: 'display:flex;flex-direction:column;gap:4px' }, PRESETS.filter((x) => all || x !== 'all').map((x) => btn(t(`date.${x}`), () => done(periodOf(x)), { cls: `small${value.preset === x ? ' main' : ''}`, 'aria-pressed': value.preset === x, 'data-preset': x }))))
    draw()
    pop(button, box)
  }, { icon: 'calendar', id: 'period' })
  return h('span', { style: 'display:inline-flex;align-items:center;gap:2px' }, value.from != null && icoBtn('left', t('date.earlier'), () => onchange({ preset: null, ...shiftPeriod(value, -1) }), { id: 'period-earlier' }), button,
    value.from != null && icoBtn('right', t('date.later'), () => onchange({ preset: null, ...shiftPeriod(value, 1) }), { disabled: value.to >= dayStart(Date.now()), id: 'period-later' }))
}

// ---------- notes and tags ----------
/** A note with its #tags to press. The last `.`, `,` and `)` are not part of a tag. */
function memoView(text, ontag) {
  const out = []
  let last = 0
  for (const m of String(text).matchAll(/#([^\s#]+)/g)) {
    const word = m[1].replace(/[.,)]+$/, '')
    if (!word) continue
    out.push(text.slice(last, m.index), h('button', { class: 'tag', type: 'button', onclick: (e) => { e.stopPropagation(); ontag(word) } }, `#${word}`))
    last = m.index + 1 + word.length
  }
  out.push(text.slice(last))
  return h('span', { style: 'white-space:pre-wrap;overflow-wrap:anywhere' }, out)
}

// ---------- small things ----------
const SHELF = '<svg viewBox="0 0 132 104" fill="none"><path d="M12 96V22M120 96V22" stroke="var(--ink2)" stroke-width="4" stroke-linecap="round"/><path d="M8 54h116M8 92h116" stroke="var(--ink2)" stroke-width="5" stroke-linecap="round"/><rect x="22" y="26" width="30" height="25" rx="3" fill="var(--soon-line)"/><path d="M33 26h8v9h-8z" fill="var(--soon-soft)"/><rect x="56" y="33" width="22" height="18" rx="3" fill="var(--in)"/><path d="M64 33h6v6h-6z" fill="var(--in-soft)"/><rect x="26" y="66" width="24" height="23" rx="3" fill="var(--adj)"/><path d="M35 66h6v8h-6z" fill="var(--adj-soft)"/><rect x="83" y="24" width="28" height="27" rx="3" stroke="var(--pri)" stroke-width="2" stroke-dasharray="4 4"/><path d="M97 32v11M91.500 37.500h11" stroke="var(--pri)" stroke-width="2.500" stroke-linecap="round"/><rect x="58" y="70" width="34" height="19" rx="3" fill="var(--over)"/><path d="M71 70h8v7h-8z" fill="var(--over-soft)"/></svg>'
const shelf = () => { const s = h('span', { class: 'art', 'aria-hidden': 'true' }); s.innerHTML = SHELF; return s }
/** Nothing to show: a picture, what goes here and what to do. */
const emptyView = (title, body, acts = [], { art = true } = {}) => h('div', { class: 'empty' }, art && shelf(), title && h('h2', {}, title), body && h('p', {}, body), acts.length > 0 && h('div', { class: 'tools' }, acts))
const heading = (title, ...acts) => h('div', { class: 'top' }, h('h1', {}, title), h('span', { class: 'busy' }), h('span', { class: 'gap' }), acts)
/** A search box. `oninput(text)` comes after a short rest. */
function finder({ id = 'find', value = '', oninput, hint = t('find.hint') }) {
  let timer
  const input = h('input', { id, value, placeholder: hint, 'aria-label': hint, autocomplete: 'off' })
  const cross = icoBtn('x', t('find.clear'), () => { input.value = ''; cross.hidden = true; input.focus(); oninput('') }, { size: 14, hidden: !value })
  input.addEventListener('input', () => { cross.hidden = !input.value; clearTimeout(timer); timer = setTimeout(() => oninput(input.value), 120) })
  return h('div', { class: 'find' }, svg('search', 17), input, cross)
}
/** Shows a turning mark beside the title when `work` takes longer than 0.2 s. */
async function busy(work) {
  const mark = () => document.querySelector('.top .busy')
  const timer = setTimeout(() => mark()?.replaceChildren(spin()), 200)
  try { return await work() } finally { clearTimeout(timer); mark()?.replaceChildren() }
}
/** Someone else changed what is open: 'theirs', 'mine' or null. */
const askConflict = () => choose({ title: t('conflict.title'), body: t('conflict.body'), answers: [{ text: t('conflict.theirs'), value: 'theirs' }, { text: t('conflict.mine'), value: 'mine', cls: 'main' }] })

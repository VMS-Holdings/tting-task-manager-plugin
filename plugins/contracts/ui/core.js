// What every part of the screen stands on: the app's messages, texts and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
const byId = (id) => document.getElementById(id)
/** What `state` answered last: folders, types, fields, counts. */
let S = null
/** The screens by name: { nav, full, load(args), draw(data, args), leave() }. See main.js. */
const SCREENS = {}

// ---------- the app ----------
const post = (msg) => parent.postMessage(msg, '*')
function request(kind, body) {
  return new Promise((resolve, reject) => {
    waiting.set(++seq, { resolve, reject })
    post({ kind, seq, ...body })
  })
}
const call = (method, args = {}) => request('call', { method, args })
const confirmAsk = (title, body, confirm, danger = false) => request('confirm', { title, body, confirm, danger }).catch(() => false)
function settle(m) {
  const w = waiting.get(m.seq)
  if (!w) return
  waiting.delete(m.seq)
  if (m.kind === 'confirm_result') w.resolve(!!m.ok)
  else m.ok !== false ? w.resolve(m.value) : w.reject(new Error(m.error?.message ?? m.error))
}

// ---------- texts ----------
const raw = (key) => messages[key] ?? key.split('.').reduce((o, k) => o?.[k], messages)
const comma = (n) => new Intl.NumberFormat(lang).format(n)
/** ICU messages with `{name}` and `{n, plural, …}`. */
function format(msg, vars) {
  let out = ''
  for (let i = 0; i < msg.length; i++) {
    if (msg[i] !== '{') { out += msg[i]; continue }
    let depth = 1, j = i + 1
    while (j < msg.length && depth) { if (msg[j] === '{') depth++; if (msg[j] === '}') depth--; j++ }
    const body = msg.slice(i + 1, j - 1)
    const [name, type] = body.split(',', 2).map((s) => s.trim())
    const value = vars[name]
    if (type === 'plural') {
      const options = {}
      const rest = body.slice(body.indexOf(',', body.indexOf(',') + 1) + 1)
      const re = /\s*(=?\w+)\s*\{/g
      let m
      while ((m = re.exec(rest))) {
        let d = 1, k = re.lastIndex
        while (k < rest.length && d) { if (rest[k] === '{') d++; if (rest[k] === '}') d--; k++ }
        options[m[1]] = rest.slice(re.lastIndex, k - 1)
        re.lastIndex = k
      }
      const n = Number(value) || 0
      out += format((options['=' + n] ?? options[new Intl.PluralRules(lang).select(n)] ?? options.other ?? '').replace(/#/g, comma(n)), vars)
    } else out += typeof value === 'number' ? comma(value) : value ?? ''
    i = j - 1
  }
  return out
}
function t(key, vars = {}) { const m = raw(key); return typeof m === 'string' ? format(m, vars) : key }
function errorText(e) {
  const key = /[a-z0-9_]+(?:\.[a-z0-9_]+)+/.exec(String(e?.message ?? e))?.[0]
  if (key && typeof raw(key) === 'string') return t(key)
  console.error(e)
  return t('error.failed')
}

// ---------- elements ----------
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k === 'value') node.value = v
    else if (k === 'checked' || k === 'disabled' || k === 'readOnly' || k === 'indeterminate') node[k] = !!v
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c instanceof Node ? c : String(c))
  return node
}
// Line pictures in the manner of lucide (ISC), with a few of our own.
const ICONS = {
  home: '<path d="m3 10 9-7 9 7v10a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1Z"/>',
  doc: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6"/><path d="M8 13h8M8 17h5"/>',
  check: '<path d="M9 12.500l2 2 4-4.500"/><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/>',
  renew: '<path d="M3 12a9 9 0 0 1 15-6.700L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-15 6.700L3 16"/><path d="M3 21v-5h5"/>',
  box: '<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M4 12h16M10 7.500h4M10 16.500h4"/>',
  cal: '<rect x="3" y="4" width="18" height="18" rx="2"/><path d="M16 2v4M8 2v4M3 10h18"/>',
  bell: '<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.300 21a2 2 0 0 0 3.400 0"/>',
  people: '<circle cx="9" cy="8" r="4"/><path d="M2 21a7 7 0 0 1 14 0"/><path d="M17 4.500a4 4 0 0 1 0 7M22 21a7 7 0 0 0-4-6.300"/>',
  scale: '<path d="M12 3v18M7 21h10M5 7h14"/><path d="m5 7-3 7a3.500 3.500 0 0 0 6 0Zm14 0-3 7a3.500 3.500 0 0 0 6 0Z"/>',
  pen: '<path d="M12 20h9"/><path d="M16.500 3.500a2.100 2.100 0 0 1 3 3L7 19l-4 1 1-4Z"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.900 4.900 7 7M17 17l2.100 2.100M2 12h3M19 12h3M4.900 19.100 7 17M17 7l2.100-2.100"/>',
  plus: '<path d="M5 12h14M12 5v14"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>',
  side: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  filter: '<path d="M3 6h18M7 12h10M10 18h4"/>',
  cols: '<path d="M5 4v16M12 4v16M19 4v16"/>',
  sort: '<path d="M7 4v16l-3-3M17 20V4l3 3"/>',
  spark: '<path d="M12 3l1.900 5.600a2 2 0 0 0 1.300 1.300L21 12l-5.800 1.900a2 2 0 0 0-1.300 1.300L12 21l-1.900-5.800a2 2 0 0 0-1.300-1.300L3 12l5.800-2.100a2 2 0 0 0 1.300-1.300Z"/>',
  text: '<path d="M5 6V4h14v2M12 4v16M9 20h6"/>',
  hash: '<path d="M4 9h16M4 15h16M10 3 8 21M16 3l-2 18"/>',
  tick: '<path d="m5 12 5 5L20 7"/>',
  tickbox: '<rect x="3" y="3" width="18" height="18" rx="3"/><path d="m8 12 3 3 5-6"/>',
  pick: '<rect x="3" y="3" width="18" height="18" rx="3"/><path d="m8 10 4 4 4-4"/>',
  more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
  up: '<path d="M12 19V5M6 11l6-6 6 6"/>',
  eye: '<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3"/>',
  x: '<path d="M18 6 6 18M6 6l12 12"/>',
  in: '<path d="M12 3v12M7 10l5 5 5-5"/><path d="M4 21h16"/>',
  history: '<path d="M3 12a9 9 0 1 0 3-6.700L3 8"/><path d="M3 3v5h5M12 7v5l3 2"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14"/>', folder: '<path d="M3 6a1 1 0 0 1 1-1h5l2 3h9a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1Z"/>', image: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="m4 18 5-4 3 2 4-4 5 5"/>', copy: '<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M5 16H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h11a1 1 0 0 1 1 1v1"/>', pin: '<path d="M9 3h6l-1 7 3 3H7l3-3ZM12 13v8"/>', drag: '<circle cx="9" cy="6" r="1"/><circle cx="15" cy="6" r="1"/><circle cx="9" cy="12" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="9" cy="18" r="1"/><circle cx="15" cy="18" r="1"/>', warn: '<path d="M12 4 2.500 20h19Z"/><path d="M12 10v4M12 17v.5"/>', chat: '<path d="M4 5h16v11H9l-5 4Z"/>', arrow: '<path d="M5 12h14M13 6l6 6-6 6"/>', minus: '<path d="M5 12h14"/>', list: '<path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01"/>', numbers: '<path d="M10 6h10M10 12h10M10 18h10M4 4h1v4M4 8h2M4 14h2l-2 3h2"/>', table: '<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M3 10h18M3 15h18M10 4v16"/>', undo: '<path d="M8 5 4 9l4 4"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>', redo: '<path d="m16 5 4 4-4 4"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>', alignl: '<path d="M4 6h16M4 12h10M4 18h13"/>', alignc: '<path d="M4 6h16M7 12h10M6 18h12"/>', alignr: '<path d="M4 6h16M10 12h10M7 18h13"/>', alignj: '<path d="M4 6h16M4 12h16M4 18h16"/>', indent: '<path d="M4 5h16M11 10h9M11 15h9M4 20h16M4 9.500l3 3-3 3"/>', outdent: '<path d="M4 5h16M11 10h9M11 15h9M4 20h16M7 9.500l-3 3 3 3"/>', bold: '<path d="M7 5h6a3.500 3.500 0 0 1 0 7H7ZM7 12h7a3.500 3.500 0 0 1 0 7H7Z"/>', italic: '<path d="M11 5h6M7 19h6M14 5l-4 14"/>', under: '<path d="M7 4v7a5 5 0 0 0 10 0V4M5 20h14"/>', link: '<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>', refresh: '<path d="M20 11a8 8 0 1 0-2 6"/><path d="M20 5v6h-6"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
/** The plugin's own picture: a sheet with a folded corner and the mark of a seal. */
function seal(size = 26) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 32 32"><path d="M6 2.500h13l7 7v20H6z" fill="var(--panel)" stroke="var(--navy)" stroke-width="2" stroke-linejoin="round"/><path d="M19 2.500v7h7" fill="var(--navy-soft)" stroke="var(--navy)" stroke-width="2" stroke-linejoin="round"/><path d="M10 13h9M10 17h5" stroke="var(--navy)" stroke-width="2" stroke-linecap="round"/><circle cx="20.500" cy="22" r="5" fill="none" stroke="var(--seal)" stroke-width="2"/><path d="m18.300 22.100 1.600 1.600 2.800-3.200" fill="none" stroke="var(--seal)" stroke-width="1.700" stroke-linecap="round" stroke-linejoin="round"/></svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** btn(text, onclick, 'main s', { id, icon: 'plus' }) */
const btn = (text, onclick, cls = '', { icon, ...extra } = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, icon && svg(icon, cls.includes(' s') || cls === 's' ? 14 : 15), text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, cls = '', extra = {}) => h('button', { class: 'icon ' + cls, type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon, cls.includes('s') && !cls.includes('line ') ? 14 : 16))
/** A word button of the row under the title: tool('filter', text, fn, { on, down }) */
const tool = (icon, text, onclick, { on = false, down = true, ...extra } = {}) => h('button', { class: 'tool' + (on ? ' on' : ''), type: 'button', onclick, ...extra }, icon && svg(icon, 15), on && h('span', { class: 'dot' }), text, down && svg('down', 13))
const pill = (text, cls = '', extra = {}) => h('span', { class: 'pill ' + cls, ...extra }, text)
const clip = (text, extra = {}) => h('span', { ...extra, class: 'clip ' + (extra.class ?? ''), title: text }, text)
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange?.(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v ?? '' }, label)))
  el.value = value ?? ''
  return el
}
const toggle = (on, label, onchange, extra = {}) => h('button', { class: 'switch', type: 'button', role: 'switch', 'aria-checked': String(!!on), 'aria-label': label, onclick: (e) => { const b = e.currentTarget, v = b.getAttribute('aria-checked') !== 'true'; b.setAttribute('aria-checked', String(v)); onchange(v, b) }, ...extra })
/** A named field: field(label, input, { hint, bad }) */
let fieldN = 0
function field(label, input, { hint, bad, ...extra } = {}) {
  const target = input instanceof Element && input.matches('input, select, textarea') ? input : input?.querySelector?.('input, select, textarea')
  if (target && !target.id) target.id = 'in-' + ++fieldN
  return h('div', { class: 'field', ...extra }, h('label', target ? { for: target.id } : {}, label), input, hint && h('p', { class: 'tiny' }, hint), bad && h('p', { class: 'bad' }, bad))
}
const nodes = (...c) => c.flat(Infinity).filter((x) => x != null && x !== false)
const put = (at, ...children) => (typeof at === 'string' ? byId(at) : at).replaceChildren(...nodes(children))
/** Enter that ends the writing of a Korean, Japanese or Chinese letter is not an answer. */
const entered = (e) => e.key === 'Enter' && !e.isComposing && e.keyCode !== 229
const empty = (title, text, ...buttons) => h('div', { class: 'empty' }, seal(56), h('h2', {}, title), text && h('p', {}, text), buttons.length > 0 && h('div', { class: 'row' }, buttons))
const wait = (text) => h('p', { class: 'row sub', role: 'status' }, spin(), text)

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it: say(text, { act: [label, fn] }) */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** Runs one change; what goes wrong is told. Gives undefined then. */
async function act(work) { try { return await work() } catch (e) { sayError(e) } }

// ---------- dates, money, sizes ----------
/** Opens the questions from a bar, where the floating button would cover the page. */
const askHere = () => !S.first && h('button', { type: 'button', class: 'btn s askhere', 'aria-label': t('menu.ask'), title: t('menu.ask'), onclick: () => byId('ask-open')?.click() }, svg('spark', 14), h('span', { class: 'lbl' }, t('menu.ask')))
const day = (s) => { const [y, m, d] = s.split('-').map(Number); return new Date(y, m - 1, d) }
const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
const plusDays = (s, n) => { const d = day(s); d.setDate(d.getDate() + n); return iso(d) }
const daysTo = (s) => Math.round((day(s) - day(S.today)) / 864e5)
const longDay = (s) => new Intl.DateTimeFormat(lang, { dateStyle: 'long' }).format(day(s))
const monthName = (y, m) => new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(new Date(y, m - 1, 1))
const when = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)
const clock = (hm) => { const [a, b] = hm.split(':').map(Number); return new Intl.DateTimeFormat(lang, { hour: 'numeric', minute: b || ['es', 'pt-BR', 'fr'].includes(lang) ? '2-digit' : undefined }).format(new Date(2026, 0, 1, a, b)) }
const dtext = (n) => (n == null ? t('common.no_end') : n === 0 ? 'D-day' : n > 0 ? 'D-' + n : 'D+' + -n)
const dday = (n) => h('span', { class: 'dday' + (n < 0 ? ' past' : n <= 7 ? ' now' : n <= 30 ? ' near' : '') }, dtext(n))
/** The whole amount with its currency. */
function money(value, cur = S.currency) {
  const n = Number(value)
  if (value === '' || value == null || !Number.isFinite(n)) return ''
  try { return new Intl.NumberFormat(lang, { style: 'currency', currency: cur, currencyDisplay: 'narrowSymbol', minimumFractionDigits: 0, maximumFractionDigits: 2 }).format(n) } catch { return comma(n) + ' ' + cur }
}
/** A big amount cut short: 4.2억 */
const short = (value, cur = S.currency) => new Intl.NumberFormat(lang, { style: 'currency', currency: cur, currencyDisplay: 'narrowSymbol', notation: 'compact', maximumFractionDigits: 1 }).format(Number(value))
const size = (n) => (n > 1048576 ? comma(Math.round(n / 104857.6) / 10) + ' MB' : comma(Math.max(1, Math.round(n / 1024))) + ' KB')
/** A box for a number that shows commas while it is written. Gives the plain number as text. */
function numberBox(value, oninput, extra = {}) {
  const show = (v) => { const [a, b] = String(v).split('.'); return a === '' && b == null ? '' : (a ? comma(Number(a)) : '0') + (b != null ? '.' + b : '') }
  const plain = (v) => { const c = v.normalize('NFKC').replace(/[^\d.]/g, ''); const i = c.indexOf('.'); return (i < 0 ? c : c.slice(0, i + 1) + c.slice(i + 1).replace(/\./g, '').slice(0, 2)).slice(0, 18) }
  return h('input', { inputmode: 'decimal', autocomplete: 'off', ...extra, value: show(value ?? ''), oninput: (e) => {
    const el = e.target, after = el.value.length - el.selectionEnd, p = plain(el.value)
    el.value = show(p)
    const at = Math.max(0, el.value.length - after)
    el.setSelectionRange(at, at)
    oninput?.(p)
  } })
}
/** The words of a value, as a person reads it. `f` is a Field. */
function valText(f, v) {
  if (!v || v.value === '') return ''
  if (f.key === 'amount') return money(v.value, v.cur)
  if (f.kind === 'number') return comma(Number(v.value))
  if (f.kind === 'check') return t(v.value === '1' ? 'common.yes' : 'common.no')
  return v.value
}
const KIND_ICON = { text: 'text', number: 'hash', date: 'cal', choice: 'pick', check: 'tickbox' }

// ---------- windows over the screen ----------
let popFrom = null
function closePop(back = true) {
  const from = popFrom
  if (!from) return
  popFrom = null
  put('pop')
  from.setAttribute?.('aria-expanded', 'false')
  if (back) from.focus?.()
}
/** A small box under `anchor`. `fill` gets a close function and gives what is inside. */
function pop(anchor, fill, { width, cls = '', right = false } = {}) {
  if (popFrom === anchor) return closePop()
  closePop(false)
  popFrom = anchor
  anchor.setAttribute?.('aria-expanded', 'true')
  const box = h('div', { class: 'popbox ' + cls, style: width ? `width:${width}px` : null })
  put(box, fill(closePop))
  put('pop', box)
  const place = () => {
    const r = anchor.getBoundingClientRect(), b = box.getBoundingClientRect()
    box.style.left = Math.max(8, Math.min(right ? r.right - b.width : r.left, innerWidth - b.width - 8)) + 'px'
    const under = r.bottom + 4
    box.style.top = (under + b.height > innerHeight - 8 ? Math.max(8, r.top - b.height - 4 >= 8 ? r.top - b.height - 4 : innerHeight - b.height - 8) : under) + 'px'
  }
  place()
  box.place = place
  box.querySelector('[autofocus], input, button, select')?.focus({ preventScroll: true })
  return box
}
/** menu(anchor, [{ icon, text, on, run, danger, off, id }, null for a line]) */
const menu = (anchor, items, opt = {}) => pop(anchor, (close) => h('div', { role: 'menu', class: 'menubox' }, items.filter((x) => x !== undefined && x !== false).map((it) => it === null ? h('hr') : h('button', { type: 'button', role: 'menuitem', class: 'mi' + (it.danger ? ' bad' : ''), disabled: it.off, id: it.id, onclick: () => { close(); it.run() } }, it.icon && svg(it.icon, 15), h('span', {}, it.text), it.on && svg('tick', 15)))), opt)
addEventListener('pointerdown', (e) => { if (popFrom && !byId('pop').contains(e.target) && !popFrom.contains?.(e.target)) closePop(false) }, true)
addEventListener('keydown', (e) => {
  if (e.isComposing) return
  if (e.key === 'Escape' && popFrom) { e.stopImmediatePropagation(); return closePop() }
  const list = e.target.closest?.('.menubox')
  if (list && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
    e.preventDefault()
    const all = [...list.querySelectorAll('button:not(:disabled)')], i = all.indexOf(document.activeElement)
    all[(i + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length]?.focus()
  }
}, true)
/** A window in the middle: dialog(title, (close) => nodes, { footer: (close) => buttons, width, before: async () => may it close }) */
function dialog(title, fill, { footer, width = 460, before, cls = '' } = {}) {
  const from = document.activeElement
  const box = h('dialog', { class: 'win ' + cls, style: `width:${width}px`, 'aria-label': title })
  const close = async (sure = true) => { if (!sure && before && !(await before())) return; box.close(); box.remove(); from?.focus?.() }
  put(box, h('header', {}, h('h2', {}, title), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => close(false))), h('div', { class: 'in' }, fill(close)), footer && h('footer', {}, footer(close)))
  box.shut = close
  box.addEventListener('cancel', (e) => { e.preventDefault(); close(false) })
  document.body.append(box)
  box.showModal()
  box.querySelector('[autofocus]')?.focus()
  return { box, close }
}
/** One line to write: resolves to the words, or null. */
const askName = (title, value = '', { max = 40, ok = t('common.save'), label = t('common.name') } = {}) => new Promise((done) => {
  let out = null
  const input = h('input', { value, maxlength: max, autofocus: true, 'aria-label': label })
  const w = dialog(title, () => field(label, input), { footer: (close) => [btn(t('common.cancel'), () => close()), btn(ok, () => { out = input.value.trim(); if (!out) return input.focus(); close() }, 'main', { id: 'name-ok' })] })
  input.addEventListener('keydown', (e) => { if (entered(e)) { e.preventDefault(); w.box.querySelector('#name-ok').click() } })
  input.select()
  w.box.addEventListener('close', () => done(out))
})
/** Something else changed the same thing meanwhile: resolves to true when mine should win. */
const clash = (now, mine) => new Promise((done) => {
  let keep = false
  const w = dialog(t('common.clash'), () => [h('p', { class: 'sub' }, t('common.clash_text')), field(t('common.clash_now'), h('p', { class: 'sum' }, now || t('common.none'))), field(t('common.clash_mine'), h('p', { class: 'sum' }, mine || t('common.none')))],
    { footer: (close) => [btn(t('common.clash_take_now'), () => close()), btn(t('common.clash_take_mine'), () => { keep = true; close() }, 'main')] })
  w.box.addEventListener('close', () => done(keep))
})
/** A panel from the right side of the page: drawer(title, fill, { footer, before }). Gives { box, close, redraw }. */
function drawer(title, fill, { footer, before, cls = '' } = {}) {
  document.querySelector('.drawer')?.shut?.(true)
  const from = document.activeElement
  const box = h('aside', { class: 'drawer ' + cls, role: 'dialog', 'aria-label': title })
  const close = async (sure = true) => { if (!sure && before && !(await before())) return false; box.remove(); removeEventListener('keydown', key); from?.focus?.(); return true }
  const key = (e) => { if (e.key === 'Escape' && !e.isComposing && !popFrom && !document.querySelector('dialog[open]')) close(false) }
  const redraw = () => put(box, h('header', {}, h('h2', { class: 'clip', title }, title), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => close(false))), h('div', { class: 'in' }, fill(close, redraw)), footer && h('footer', {}, footer(close, redraw)))
  box.shut = close
  redraw()
  document.querySelector('.page').append(box)
  addEventListener('keydown', key)
  box.querySelector('[autofocus], input, button')?.focus({ preventScroll: true })
  return { box, close, redraw }
}

// ---------- long work ----------
/** Waits for work behind the screen. Resolves to the finished Job; throws an `error.…` when it failed or was stopped. */
async function job(id, onStep) {
  for (let last = -1; ; await new Promise((r) => setTimeout(r, 500))) {
    const j = await call('jobs.get', { id })
    if (j.step !== last) { last = j.step; onStep?.(j) }
    if (j.state === 'ok') return j
    if (j.state !== 'run') throw new Error(j.error || (j.state === 'stop' ? 'error.stopped' : 'error.lost'))
  }
}

// ---------- files ----------
const PART = 3 * 1024 * 1024
const base64 = (blob) => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(String(r.result).split(',')[1] ?? ''); r.onerror = () => no(new Error('error.file_read')); r.readAsDataURL(blob) })
/** Hands one File to the plugin in parts. */
async function upload(file) {
  const { up } = await call('up.start', { name: file.name, size: file.size })
  if (file.size <= 50 * 1024 * 1024) for (let at = 0; at < file.size; at += PART) await call('up.part', { up, data: await base64(file.slice(at, at + PART)) })
  return call('up.done', { up })
}
const pickFiles = (many = true) => new Promise((ok) => {
  const input = h('input', { type: 'file', accept: '.pdf,.png,.jpg,.jpeg,.bmp,.docx,.txt,.md', multiple: many, hidden: true, id: 'file', onchange: () => { ok([...input.files]); input.remove() }, oncancel: () => { ok([]); input.remove() } })
  document.body.append(input)
  input.click()
})
/** Files the plugin made go into the person's downloads. */
async function keep(files) {
  for (const file of files) {
    const kept = await Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 8000))])
    if (kept) say(t('common.kept', { name: kept.name }), { ms: 7000 })
    else return say(t('error.keep'), { error: true, ms: 8000 })
  }
}
async function copyText(text, said = t('common.copied')) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { value: text, style: 'position:fixed;opacity:0' })
    document.body.append(box); box.select(); document.execCommand('copy'); box.remove()
  }
  say(said)
}
/** Dragging changes an order: rows are the children of `list` with `data-key`. Up and down buttons are the caller's. */
function sortable(list, done) {
  let row = null
  list.addEventListener('dragstart', (e) => { row = e.target.closest('[data-key]'); e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', row.dataset.key); row.classList.add('moving') })
  list.addEventListener('dragover', (e) => { if (!row) return; e.preventDefault(); const over = e.target.closest('[data-key]'); if (!over || over === row || over.parentNode !== row.parentNode) return; const r = over.getBoundingClientRect(); over.parentNode.insertBefore(row, e.clientY > r.top + r.height / 2 ? over.nextSibling : over) })
  list.addEventListener('dragend', () => { if (!row) return; row.classList.remove('moving'); row = null; done([...list.querySelectorAll('[data-key]')].map((x) => x.dataset.key)) })
}

// ---------- words with a look ----------
/** `**bold**` and lines that start with `- `. */
function rich(text) {
  const line = (s) => s.split(/(\*\*[^*]+\*\*)/).map((p) => (p.startsWith('**') && p.length > 4 ? h('b', {}, p.slice(2, -2)) : p))
  const out = []
  for (const raw of text.split('\n')) {
    const m = /^(\s*)[-•]\s+(.*)/.exec(raw)
    if (m) { if (out.at(-1)?.tagName !== 'UL') out.push(h('ul', { class: 'dots' })); out.at(-1).append(h('li', { style: m[1].length > 1 ? 'margin-left:14px' : null }, line(m[2]))) } else if (raw.trim()) out.push(h('p', {}, line(raw.replace(/^#+\s*/, ''))))
  }
  return out
}
const diffView = (diff) => diff.map((d) => (d.op === 'same' ? d.x : h(d.op === 'add' ? 'ins' : 'del', {}, d.x)))
const RISK = { high: 'high', mid: 'mid', low: 'low', ask: 'ask' }

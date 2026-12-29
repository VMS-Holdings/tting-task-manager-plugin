// What every part of the screen stands on: the app's messages, texts, money, days and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
const byId = (id) => document.getElementById(id)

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
  else m.ok ? w.resolve(m.value) : w.reject(new Error(m.error?.message ?? m.error))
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
  const key = /(error|bad)\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
  if (key && typeof raw(key) === 'string') return t(key)
  console.error(e)
  return t('error.failed')
}

// ---------- money and days ----------
/** Minor units of a currency. The base currency has its short sign, others the one that tells them apart. */
function money(minor, { cur = S.base, sign = false, compact = 0 } = {}) {
  const places = S.places[cur] ?? 2, n = minor / 10 ** places
  const how = { signDisplay: sign ? 'exceptZero' : 'auto', ...(compact ? { notation: 'compact', maximumFractionDigits: compact } : { minimumFractionDigits: places, maximumFractionDigits: places }) }
  if (lang === 'ko' && cur === 'KRW') return `${new Intl.NumberFormat(lang, how).format(n)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency: cur, currencyDisplay: cur === S.base ? 'narrowSymbol' : 'symbol', ...how }).format(n)
}
/** An average can have six decimals: two are enough to read, unless it is below one. */
function brief(text) {
  const point = new Intl.NumberFormat(lang).formatToParts(1.5).find((p) => p.type === 'decimal').value
  const at = text.lastIndexOf(point), digits = (s) => s.replace(/\D/g, '')
  if (at < 0 || text.length - at <= 3 || !Number(digits(text.slice(0, at)))) return text
  return new Intl.NumberFormat(lang, { maximumFractionDigits: 2 }).format(Number(`${digits(text.slice(0, at))}.${digits(text.slice(at))}`))
}
/** A price the server wrote for this language, with the sign of a foreign currency. */
function priced(box, cur) {
  const text = box && brief(box)
  if (!text || cur === S.base) return text
  let put = false
  return new Intl.NumberFormat(lang, { style: 'currency', currency: cur, currencyDisplay: 'symbol' }).formatToParts(1)
    .map((p) => p.type === 'currency' || p.type === 'literal' ? p.value : put ? '' : (put = true, text)).join('')
}
const HIDDEN = '•••'
/** What the person may want to keep from the eyes of others: amounts, quantities and prices, never percentages. */
const veil = (text, sign = '') => S.hide ? sign + HIDDEN : text
const shown = (minor, how) => veil(money(minor, how), how?.sign && minor ? minor > 0 ? '+' : '-' : '')
const percent = (n, digits = 1, sign = false) => new Intl.NumberFormat(lang, { style: 'percent', minimumFractionDigits: digits, maximumFractionDigits: digits, signDisplay: sign ? 'exceptZero' : 'auto' }).format(n / 100)
const upDown = (n) => n > 0 ? 'up' : n < 0 ? 'down' : ''
/** What a rate is written in. */
const baseUnit = () => lang === 'ko' && S.base === 'KRW' ? '원' : S.base
const currencyName = (cur) => { try { return `${new Intl.DisplayNames(lang, { type: 'currency' }).of(cur)} (${cur})` } catch { return cur } }

const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
/** The year only when it is not this one. */
const dayText = (day) => new Intl.DateTimeFormat(lang, { ...(day.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }), month: 'short', day: 'numeric' }).format(dateOf(day))

// ---------- kinds ----------
const KINDS = ['cash', 'invest', 'other', 'loan']
const MODES = ['units', 'total']
const kindOpts = () => KINDS.map((k) => [k, t('kind.' + k)])
const modeOpts = () => MODES.map((m) => [m, t('mode.' + m)])
const valueBoxes = (kind, mode) => kind === 'invest' ? mode === 'total' ? ['cost', 'value'] : ['qty', 'avg', 'price'] : ['amount']
const boxName = (box, kind) => t('field.' + (kind === 'loan' && box === 'amount' ? 'left' : kind === 'loan' && box === 'end_date' ? 'end_loan' : box))
const placed = (x) => [x.name, x.place].filter(Boolean).join(' · ')

// ---------- elements ----------
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k === 'value') node.value = v
    else if (k === 'checked' || k === 'disabled' || k === 'readOnly') node[k] = !!v
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c instanceof Node ? c : String(c))
  return node
}
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  open: '<path d="m9 18 6-6-6-6"/>',
  eye: '<path d="M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0"/><circle cx="12" cy="12" r="3"/>',
  shut: '<path d="M10.73 5.08a10.74 10.74 0 0 1 11.2 6.57 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-1.44 2.49"/><path d="M14.08 14.16a3 3 0 0 1-4.24-4.24"/><path d="M17.48 17.5a10.75 10.75 0 0 1-15.42-5.15 1 1 0 0 1 0-.7 10.75 10.75 0 0 1 4.45-5.14"/><path d="m2 2 20 20"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
const put = (id, ...children) => byId(id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))
const tabset = (label, value, options, onpick, id) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.map(([v, text]) =>
  h('button', { type: 'button', id: id(v), 'aria-pressed': String(v === value), onclick: () => onpick(v) }, text)))

/** Safari does not focus a button that is clicked, so what was clicked is kept to go back to. */
let clicked = null
addEventListener('click', (e) => { clicked = e.target.closest?.('button') ?? null }, true)
const keyOf = (el) => el?.id ? '#' + CSS.escape(el.id) : el?.dataset?.key ? `[data-key="${CSS.escape(el.dataset.key)}"]` : null
/** Draws again without moving the focus or the page. */
function still(draw) {
  const at = document.activeElement, key = keyOf(at), y = scrollY
  draw()
  if (key && !at.isConnected) document.querySelector(key)?.focus({ preventScroll: true })
  if (scrollY !== y) scrollTo(0, y)
}
/** Scrolls only when the place is not in sight. */
function reveal(el, block = 'start') {
  if (!el) return
  const { top, bottom } = el.getBoundingClientRect()
  if (top < 0 || (block === 'start' ? top > innerHeight * 0.4 : bottom > innerHeight)) el.scrollIntoView({ block, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })
}

let sayTimer
/** A line at the bottom of the screen, with what can be done about it: `[text, run, id]`. */
function say(text, { error = false, acts = [], ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), h('div', { class: 'acts' }, acts.filter(Boolean).map(([label, act, id]) => btn(label, () => { close(); act() }, 'plain', { id })))))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** The line after a change that can be taken back. */
function saySaved(text, { undo, compare, trade }) {
  say(trade ? `${text} · ${t('check.other_account')}` : text, { ms: 10000, acts: [
    compare && [t('look.go'), lookNow, 'say-look'],
    undo != null && [t('check.undo'), () => takeBack(undo), 'say-undo'],
  ] })
}
/** The work, but not a second time while the first is still going: a double press asks once. */
function once(work) {
  let busy = false
  return async (...args) => {
    if (busy) return
    busy = true
    try { await work(...args) } catch (e) { sayError(e) } finally { busy = false }
  }
}

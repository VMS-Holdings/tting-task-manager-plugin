// What every part of the screen stands on: the app's messages, texts, money, days, elements and what is said at the bottom.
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
/** Sentences in a row: a full stop of full width already holds the space. */
const inRow = (...parts) => parts.filter(Boolean).join(' ').replaceAll('。 ', '。')
function errorText(e) {
  const key = /(error|bad)\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
  if (key && typeof raw(key) === 'string') return t(key)
  console.error(e)
  return t('error.failed')
}

// ---------- money, numbers and days ----------
const NBSP = /[\s\u00a0\u202f]/g
const placesOf = () => S?.places ?? 0
/** An amount in the smallest unit, with the currency: `71,500원`. `cur`: another currency than the ledger's. */
function money(minor, { sign = false, bare = false, fine = 0 } = {}) {
  const places = placesOf(), n = (minor || 0) / 10 ** (places + fine)
  const how = { signDisplay: sign ? 'exceptZero' : 'auto', minimumFractionDigits: places, maximumFractionDigits: places + fine }
  if (bare) return new Intl.NumberFormat(lang, how).format(n)
  if (lang === 'ko' && S.currency === 'KRW') return `${new Intl.NumberFormat(lang, how).format(n)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency: S.currency, currencyDisplay: 'narrowSymbol', ...how }).format(n)
}
const priceText = (n) => money(n, { fine: 6 })
/** Thousandths as a quantity: `1.5`. */
const qtyText = (milli) => new Intl.NumberFormat(lang, { maximumFractionDigits: 3 }).format(milli / 1000)
/** Tenths of a percent: `−14.5%`. */
const percent = (tenths, sign = false) => new Intl.NumberFormat(lang, { style: 'percent', minimumFractionDigits: 1, maximumFractionDigits: 1, signDisplay: sign ? 'exceptZero' : 'auto' }).format(tenths / 1000)
/** Hundredths of a percent as they are typed: `7.5`. */
const rateText = (bp) => bp == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: 2, useGrouping: false }).format(bp / 100)
/** What stands in a box: no currency, the marks of the language. Empty for nothing. */
const inBox = (n, places) => n == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: places }).format(n / 10 ** places)
/** What a person typed as a whole number of `10^-places`: null when empty, NaN when it is no such number or could be two. */
function readNum(text, places = 0, most = 1e12) {
  const [group, point] = ['group', 'decimal'].map((type) => new Intl.NumberFormat(lang, { useGrouping: true }).formatToParts(12345.6).find((p) => p.type === type)?.value ?? (type === 'group' ? ',' : '.'))
  const mark = group.normalize('NFKC').trim() || ' '
  let s = String(text ?? '').normalize('NFKC').replace(NBSP, '').replace(/^[−–]/, '-')
  if (!s) return null
  // `12.50` where the point parts thousands: 12.5 was meant, not 1250. Without cents `10,00` is only `10,000` being changed.
  if ((mark === '.' || placesOf() > 0) && /^\d{1,2}$/.test(s.split(mark).slice(1).at(-1) ?? '')) return NaN
  s = s.split(mark).join('').replace(point, '.')
  const m = /^(-?)(\d*)(?:\.(\d*))?$/.exec(s)
  if (!m || !(m[2] || m[3]) || (m[3] ?? '').replace(/0+$/, '').length > places) return NaN
  const n = Number(m[1] + (m[2] || '0') + (m[3] ?? '').slice(0, places).padEnd(places, '0'))
  return Math.abs(n) > most ? NaN : n || 0
}
/** The price of one unit is kept in millionths of the smallest unit, so its decimals stay as typed. */
const PRICE = 1e6
const pricePlaces = () => placesOf() + 6
/** A box for a number. `onnum` gets the whole number, null or NaN on every key. Commas are put in when the box is left, not while typing. */
function numBox(n, places, onnum, { most, ...extra } = {}) {
  const el = h('input', { type: 'text', inputmode: 'decimal', autocomplete: 'off', ...extra, class: 'num ' + (extra.class ?? ''), value: typeof n === 'number' && !Number.isNaN(n) ? inBox(n, places) : '', oninput: () => onnum(readNum(el.value, places, most)) })
  el.addEventListener('blur', () => { const v = readNum(el.value, places, most); if (typeof v === 'number' && !Number.isNaN(v)) el.value = inBox(v, places) })
  return el
}
const moneyBox = (n, onnum, extra) => numBox(n, placesOf(), onnum, extra)
const priceBox = (n, onnum, extra) => numBox(n, pricePlaces(), onnum, { most: 1e12 * PRICE, ...extra })

const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const isoOf = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
/** The year only when it is not this one. */
const dayText = (day) => new Intl.DateTimeFormat(lang, { ...(day.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }), month: 'short', day: 'numeric' }).format(dateOf(day))
/** `12/26` */
const dayShort = (day) => new Intl.DateTimeFormat(lang, { ...(day.slice(0, 4) !== S.today.slice(0, 4) && { year: '2-digit' }), month: 'numeric', day: 'numeric' }).format(dateOf(day))
const monthText = (month) => new Intl.DateTimeFormat(lang, month.slice(0, 4) === S.today.slice(0, 4) ? { month: 'short' } : { year: '2-digit', month: 'short' }).format(dateOf(month + '-01'))
const PERIODS = ['this_month', 'last_month', 'three_months', 'year', 'custom']
/** The first and the last day of a period, both '' for all of time. */
function spanOf(period, from = '', to = '') {
  const now = dateOf(S.today), y = now.getFullYear(), m = now.getMonth()
  const of = (a, b) => ({ from: isoOf(a), to: isoOf(b) })
  if (period === 'this_month') return of(new Date(y, m, 1), now)
  if (period === 'last_month') return of(new Date(y, m - 1, 1), new Date(y, m, 0))
  if (period === 'three_months') return of(new Date(y, m - 2, 1), now)
  if (period === 'year') return of(new Date(y, 0, 1), now)
  return period === 'custom' ? { from, to } : { from: '', to: '' }
}

// ---------- the ledger ----------
const customerOf = (id) => S.customers.find((c) => c.id === id)
const itemOf = (id) => S.items.find((i) => i.id === id)
/** Names are the same when only spaces, marks and the kind of company differ: `customers::key` on the server. */
const sameKey = (s) => String(s ?? '').replace(/\(주\)|（주）|㈜|주식회사/g, '').replace(/[^\p{Alphabetic}\p{N}+]/gu, '').toLowerCase() || String(s ?? '').trim().toLowerCase()
/** `items::key`: 1.5L is not 15L. */
const itemKey = (s) => sameKey(String(s ?? '').replace(/(?<=[0-9])\.(?=[0-9])/g, '+'))
/** Finds by any part of the name. */
const fits = (name, words, key = sameKey) => !words || String(name).toLowerCase().includes(words.trim().toLowerCase()) || (key(words) !== '' && key(name).includes(key(words)))

/** Where a price came from, in words. `from`: { kind, date, rate }. */
const priceWhy = (from) => from?.kind === 'last' ? t('form.price_last', { date: from.date ? dayShort(from.date) : '' })
  : from?.kind === 'base' ? (from.rate ? t('form.price_discount', { rate: rateText(from.rate) }) : t('form.price_base'))
  : from?.kind === 'hand' ? t('form.price_hand') : from?.kind === 'text' ? t('form.price_text') : ''
/** Whether a sale is paid, as tags. */
const paidTags = ({ paid, total, overdue_days: late }) => [
  h('span', { class: 'tag paid-' + paid.state }, paid.state === 'part' ? t('paid.part_of', { got: money(paid.got, { bare: true }), total: money(total, { bare: true }) }) : t('paid.' + paid.state)),
  late > 0 && h('span', { class: 'tag late' }, t('paid.late', { n: late }))]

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
  back: '<path d="m15 18-6-6 6-6"/>',
  search: '<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>',
  gear: '<path d="M20 7h-9"/><path d="M14 17H5"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/>',
  calendar: '<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/>',
  alert: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  download: '<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>',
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
/** Draws again without moving the focus or the page. `still.back` tells a box that it only got its focus back. */
function still(draw) {
  const at = document.activeElement, key = keyOf(at), y = scrollY
  draw()
  still.back = true
  if (key && !at.isConnected) document.querySelector(key)?.focus({ preventScroll: true })
  still.back = false
  if (scrollY !== y) scrollTo(0, y)
}
/** Moves the focus without opening the list of a box that finds: it would cover what is said under it. */
function focusOn(el, options) {
  still.back = true
  el?.focus(options)
  still.back = false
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
/** The work, but not a second time while the first is still going: a double press asks once. */
function once(work) {
  let busy = false
  return async (...args) => {
    if (busy) return
    busy = true
    try { await work(...args) } catch (e) { sayError(e) } finally { busy = false }
  }
}

// ---------- files and copies ----------
/** Puts a file the server made into the downloads. `made`: { file, name, text }. */
async function saveMade(made, hint = '') {
  const alone = new Promise((done) => setTimeout(done, 2500, null))
  const kept = await Promise.race([request('save_file', { file: made.file }), alone])
  if (!kept) {
    // No app around the page answers: the browser keeps the file itself.
    const url = URL.createObjectURL(new Blob([made.text], { type: 'application/octet-stream' }))
    h('a', { href: url, download: made.name }).click()
    setTimeout(() => URL.revokeObjectURL(url), 10000)
  }
  say([t('sale.saved', { name: kept?.name ?? made.name }), hint].filter(Boolean).join(/^(ja|zh)/.test(lang) ? '。' : '. '), { ms: 8000 })
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text); return say(t('act.copied')) } catch { /* the app may not allow it: the older way */ }
  const at = document.activeElement, box = h('textarea', { class: 'unseen', value: text })
  document.body.append(box)
  box.select()
  const ok = document.execCommand('copy')
  box.remove()
  at?.focus?.({ preventScroll: true })
  say(t(ok ? 'act.copied' : 'act.copy_failed'), { error: !ok })
}

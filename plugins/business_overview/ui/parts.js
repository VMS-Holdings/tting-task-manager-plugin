// What the parts of this screen share: money and months in its own writing, buttons, and the line at the bottom.

// ---------- money, rates and quantities ----------
/** The marks between digits, the same as in what the server writes. */
const marks = () => ({ group: { es: '.', 'pt-BR': '.', fr: '\u202f' }[lang] ?? ',', point: ['es', 'fr', 'pt-BR'].includes(lang) ? ',' : '.' })
/** Amounts are grouped from a thousand on in every language, as in the summary of the server. */
const grouped = (n) => (n < 0 ? '-' : '') + String(Math.abs(Math.round(n))).replace(/\B(?=(\d{3})+$)/g, marks().group)
const SIGNS = { KRW: '₩', JPY: '¥', CNY: '¥', USD: '$', MXN: '$', EUR: '€', BRL: 'R$', GBP: '£' }
const plus = (n, sign) => n < 0 ? '-' : sign && n > 0 ? '+' : ''
const currencySign = () => lang === 'ko' && S.currency === 'KRW' ? '원' : lang === 'ja' && S.currency === 'JPY' ? '円' : SIGNS[S.currency] ?? S.currency
/** An amount without the currency. `S.places` decimals, only when they are not zero. */
function digits(minor, sign = false) {
  const unit = 10 ** S.places, all = Math.abs(minor), rest = all % unit
  return plus(minor, sign) + grouped(Math.floor(all / unit)) + (rest ? marks().point + String(rest).padStart(S.places, '0') : '')
}
function money(minor, sign = false) {
  const text = digits(Math.abs(minor)), cur = currencySign(), front = plus(minor, sign)
  if (cur === '원' || cur === '円') return front + text + cur
  if (lang === 'es' || lang === 'fr') return `${front}${text}\u00a0${cur}`
  return front + cur + (lang === 'pt-BR' ? '\u00a0' : '') + text
}
/** 98 is 9.8: rates and months behind come in tenths. */
const tenths = (n) => grouped(Math.floor(Math.abs(n) / 10)) + marks().point + Math.abs(n) % 10
const percent = (n, sign = false) => plus(n, sign) + tenths(n) + (lang === 'es' || lang === 'fr' ? '\u00a0%' : '%')
/** 14000 is 14. */
function quantity(n, sign = false) {
  const all = Math.abs(n), rest = String(all % 1000).padStart(3, '0').replace(/0+$/, '')
  return plus(n, sign) + grouped(Math.floor(all / 1000)) + (rest && marks().point + rest)
}
const currencyName = (cur) => { try { return `${new Intl.DisplayNames(lang, { type: 'currency' }).of(cur)} (${cur})` } catch { return cur } }
const arrow = (n) => n > 0 ? '↑' : n < 0 ? '↓' : ''

// ---------- months and days ----------
const shortMonth = (month) => t('date.months').split('|')[Number(month.slice(5, 7)) - 1]
const monthName = (month) => month ? t('date.month', { year: month.slice(0, 4), month: shortMonth(month) }) : ''
/** The year only when it is not the one being looked at. */
function dayName(day) {
  if (!day) return ''
  if (day.slice(0, 4) === S.month.slice(0, 4)) return t('date.day', { month: shortMonth(day), day: String(Number(day.slice(8, 10))) })
  const [y, m, d] = day.split('-').map(Number)
  return new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long', day: 'numeric' }).format(new Date(y, m - 1, d))
}
function monthShift(month, by) {
  const at = Number(month.slice(0, 4)) * 12 + Number(month.slice(5, 7)) - 1 + by
  return `${String(Math.floor(at / 12)).padStart(4, '0')}-${String(at % 12 + 1).padStart(2, '0')}`
}
/** The newest first, and any month of the data even when it is older. WebKit has no box for a month. */
function monthOpts(also, years = 5) {
  const out = Array.from({ length: years * 12 }, (_, n) => monthShift(S.this_month, -n))
  for (const m of [...S.months, also]) if (m && !out.includes(m)) out.push(m)
  return out.sort().reverse().map((m) => [m, monthName(m)])
}

// ---------- elements ----------
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  edit: '<path d="M21.17 6.81a1 1 0 0 0-3.99-3.99L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  alert: '<circle cx="12" cy="12" r="10"/><path d="M12 8v4"/><path d="M12 16h.01"/>',
  settings: '<path d="M20 7h-9"/><path d="M14 17H5"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/>',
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

/** Safari does not focus a button that is clicked, so what was clicked is kept to go back to. */
let clicked = null
addEventListener('click', (e) => { clicked = e.target.closest?.('button') ?? null }, true)
const KEYS = ['id', 'data-key', 'data-row', 'data-safety', 'data-card', 'data-signal', 'data-group', 'data-edit-month', 'data-keep']
const keyOf = (el) => { const k = KEYS.find((x) => el?.getAttribute?.(x)); return k ? `[${k}="${CSS.escape(el.getAttribute(k))}"]` : null }
/** Draws again without moving the focus, the cursor or the page. */
function still(draw) {
  const at = document.activeElement, key = keyOf(at), y = scrollY
  const cursor = at?.matches?.('input[type=text], textarea') ? [at.selectionStart, at.selectionEnd] : null
  draw()
  if (key && !at.isConnected) {
    const next = document.querySelector(key)
    next?.focus({ preventScroll: true })
    if (cursor) next?.setSelectionRange?.(...cursor)
  }
  if (scrollY !== y) scrollTo(0, y)
}
/** Goes to a place and marks it for a moment. */
function reveal(el) {
  if (!el) return
  const { top, bottom } = el.getBoundingClientRect()
  if (top < 0 || bottom > innerHeight) el.scrollIntoView({ block: 'center' })
  el.classList.add('fresh')
  setTimeout(() => el.classList.remove('fresh'), 2500)
}

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** The work, but not a second time while the first is still going. */
function once(work) {
  let busy = false
  return async (...args) => {
    if (busy) return
    busy = true
    try { return await work(...args) } catch (e) { sayError(e) } finally { busy = false }
  }
}
/** WebKit copies only during the click, so it is given a promise. Where the app does not allow it: the older way. */
async function copyText(answer) {
  const text = answer.then((r) => r.text)
  text.catch(() => {})
  try {
    await navigator.clipboard.write([new ClipboardItem({ 'text/plain': text.then((x) => new Blob([x], { type: 'text/plain' })) })])
    return say(t('top.copied'))
  } catch { /* not here */ }
  const ready = await text
  try { await navigator.clipboard.writeText(ready); return say(t('top.copied')) } catch { /* not here either */ }
  const back = document.activeElement, box = h('textarea', { class: 'away', value: ready, 'aria-hidden': 'true' })
  document.body.append(box)
  box.select()
  const ok = document.execCommand('copy')
  box.remove()
  back?.focus?.({ preventScroll: true })
  say(t(ok ? 'top.copied' : 'top.copy_failed'), { error: !ok })
}

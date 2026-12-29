// What every part of the screen stands on: the app's messages, texts, money, months and elements.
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
/** The marks between digits, the same as in what the server writes. */
const marks = () => ({ group: { es: '.', 'pt-BR': '.', fr: '\u202f' }[lang] ?? ',', point: ['es', 'fr', 'pt-BR'].includes(lang) ? ',' : '.' })
const comma = (n) => (n < 0 ? '-' : '') + String(Math.abs(Math.round(n))).replace(/\B(?=(\d{3})+$)/g, marks().group)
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

// ---------- money, rates and quantities ----------
const SIGNS = { KRW: '₩', JPY: '¥', CNY: '¥', USD: '$', MXN: '$', EUR: '€', BRL: 'R$', GBP: '£' }
const plus = (n, sign) => n < 0 ? '-' : sign && n > 0 ? '+' : ''
const currencySign = () => lang === 'ko' && S.currency === 'KRW' ? '원' : lang === 'ja' && S.currency === 'JPY' ? '円' : SIGNS[S.currency] ?? S.currency
/** An amount without the currency. `S.places` decimals, only when they are not zero. */
function digits(minor, sign = false) {
  const unit = 10 ** S.places, all = Math.abs(minor), rest = all % unit
  return plus(minor, sign) + comma(Math.floor(all / unit)) + (rest ? marks().point + String(rest).padStart(S.places, '0') : '')
}
function money(minor, sign = false) {
  const text = digits(Math.abs(minor)), cur = currencySign(), front = plus(minor, sign)
  if (cur === '원' || cur === '円') return front + text + cur
  if (lang === 'es' || lang === 'fr') return `${front}${text}\u00a0${cur}`
  return front + cur + (lang === 'pt-BR' ? '\u00a0' : '') + text
}
/** 98 is 9.8: rates and months behind come in tenths. */
const tenths = (n) => comma(Math.floor(Math.abs(n) / 10)) + marks().point + Math.abs(n) % 10
const percent = (n, sign = false) => plus(n, sign) + tenths(n) + (lang === 'es' || lang === 'fr' ? '\u00a0%' : '%')
/** 14000 is 14. */
function quantity(n, sign = false) {
  const all = Math.abs(n), rest = String(all % 1000).padStart(3, '0').replace(/0+$/, '')
  return plus(n, sign) + comma(Math.floor(all / 1000)) + (rest && marks().point + rest)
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
const put = (id, ...children) => byId(id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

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

/** What a mark of a chart stands for. It is also in the name of the chart. */
const tipOf = (e) => e.target.closest?.('[data-tip]')
addEventListener('pointerover', (e) => {
  const at = tipOf(e), tip = byId('tip')
  tip.hidden = !at
  if (!at) return
  tip.textContent = at.dataset.tip
  const r = at.getBoundingClientRect(), w = tip.offsetWidth
  tip.style.left = `${Math.max(8, Math.min(innerWidth - w - 8, r.left + r.width / 2 - w / 2))}px`
  tip.style.top = `${r.top > tip.offsetHeight + 12 ? r.top - tip.offsetHeight - 6 : r.bottom + 6}px`
})
document.documentElement.addEventListener('pointerleave', () => { byId('tip').hidden = true })
addEventListener('scroll', () => { byId('tip').hidden = true }, { passive: true, capture: true })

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

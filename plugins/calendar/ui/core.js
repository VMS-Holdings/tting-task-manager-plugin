// What every part of the screen stands on: the app's messages, texts, days, money and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
const byId = (id) => document.getElementById(id)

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

const DAY = 86400000
const isDay = (s) => /^[1-9]\d{3}-\d\d-\d\d$/.test(s ?? '')
const isTime = (s) => /^\d\d:\d\d$/.test(s ?? '')
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const two = (n) => String(n).padStart(2, '0')
const dayOf = (d) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`
const plus = (day, n) => { const d = dateOf(day); d.setDate(d.getDate() + n); return dayOf(d) }
const daysTo = (from, to) => Math.round((Date.parse(to) - Date.parse(from)) / DAY)
/** 1 is Monday, 7 is Sunday. */
const weekdayOf = (day) => dateOf(day).getDay() || 7
const minutesOf = (time) => { const [h, m] = time.split(':').map(Number); return h * 60 + m }
/** The day and time `minutes` after the start of `day`. */
const momentOf = (day, minutes) => ({ day: plus(day, Math.floor(minutes / 1440)), time: `${two(Math.floor((((minutes % 1440) + 1440) % 1440) / 60))}:${two(((minutes % 60) + 60) % 60)}` })

const shapes = new Map()
function dates(how) {
  const key = lang + JSON.stringify(how)
  if (!shapes.has(key)) shapes.set(key, new Intl.DateTimeFormat(lang, how))
  return shapes.get(key)
}
/** The year is said only when it could be taken for another one. */
const withYear = (day) => day.slice(0, 4) !== S.today.slice(0, 4) && Math.abs(daysTo(S.today, day)) > 180 && { year: 'numeric' }
const dayText = (day) => dates({ month: 'long', day: 'numeric', weekday: 'short', ...withYear(day) }).format(dateOf(day))
const shortDay = (day, weekday = 'short') => dates({ month: 'short', day: 'numeric', ...(weekday && { weekday }) }).format(dateOf(day))
// `formatRange` writes both years when they differ, even the ones nobody could mistake.
function rangeText(from, to, how) {
  const f = dates({ ...how, ...(withYear(from) && withYear(to)) }), a = dateOf(from), b = dateOf(to)
  return a.getFullYear() === b.getFullYear() ? f.formatRange(a, b) : t('when.range', { from: f.format(a), to: f.format(b) })
}
const daysText = (from, to) => from === to ? dayText(from) : rangeText(from, to, { month: 'long', day: 'numeric', weekday: 'short' })
const weekdayName = (n, weekday = 'short') => dates({ weekday }).format(new Date(2024, 0, n))
const clock = (time) => dates({ hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(new Date(2024, 0, 1, ...time.split(':').map(Number)))
const clocks = (from, to) => t('when.range', { from: clock(from), to: clock(to) })
const minutesText = (n) => n < 60 ? t('when.minutes', { n }) : n % 60 ? t('when.hours_minutes', { h: Math.floor(n / 60), m: n % 60 }) : t('when.hours', { n: n / 60 })
function farText(n) { return n === 0 ? t('when.today') : n === 1 ? t('when.tomorrow') : n > 1 ? t('when.in_days', { n }) : t('when.ago', { n: -n }) }
const nearDay = (day) => { const n = daysTo(S.today, day); return n === 0 || n === 1 ? farText(n) : shortDay(day) }
function weekdaysText(days) {
  const list = [...days].sort((a, b) => a - b)
  if (lang === 'ko') return `${list.map((n) => weekdayName(n)).join(', ')}요일`
  if (lang === 'ja') return `${list.map((n) => weekdayName(n)).join('・')}曜日`
  return new Intl.ListFormat(lang, { type: 'conjunction' }).format(list.map((n) => weekdayName(n, 'long')))
}
/** `minor` is in the smallest unit of the currency. */
function money(minor, currency) {
  const places = ['KRW', 'JPY', 'VND', 'CLP'].includes(currency) ? 0 : 2
  const how = { minimumFractionDigits: places, maximumFractionDigits: places }
  const n = minor / 10 ** places
  if (lang === 'ko' && currency === 'KRW') return `${new Intl.NumberFormat(lang, how).format(n)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency, currencyDisplay: 'narrowSymbol', ...how }).format(n)
}

function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k === 'value') node.value = v
    else if (k === 'style') node.style.cssText = v
    else if (k === 'checked' || k === 'disabled' || k === 'readOnly' || k === 'hidden') node[k] = !!v
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c instanceof Node ? c : String(c))
  return node
}
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  refresh: '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
  text: '<path d="M21 6H3"/><path d="M15 12H3"/><path d="M17 18H3"/>',
  sparkle: '<path d="M9.94 15.5A2 2 0 0 0 8.5 14.06l-6.14-1.58a.5.5 0 0 1 0-.96L8.5 9.94A2 2 0 0 0 9.94 8.5l1.58-6.14a.5.5 0 0 1 .96 0l1.58 6.14a2 2 0 0 0 1.44 1.44l6.14 1.58a.5.5 0 0 1 0 .96l-6.14 1.58a2 2 0 0 0-1.44 1.44l-1.58 6.14a.5.5 0 0 1-.96 0z"/>',
  pencil: '<path d="M21.17 6.81a1 1 0 0 0-3.98-3.98L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z"/><path d="m15 5 4 4"/>',
  repeat: '<path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/>',
  overlap: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2"/>',
  prepare: '<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>',
  busy: '<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/>',
  tasks: '<path d="M21.8 10A10 10 0 1 1 17 3.34"/><path d="m9 11 3 3L22 4"/>',
  subscriptions: '<rect width="20" height="14" x="2" y="5" rx="2"/><path d="M2 10h20"/>',
  work_notes: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M16 13H8"/><path d="M16 17H8"/>',
  class_timetable: '<path d="M12 3v18"/><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/><path d="M3 15h18"/>',
  job_applications: '<path d="M16 20V4a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16"/><rect width="20" height="14" x="2" y="6" rx="2"/>',
  quotes_invoices: '<rect width="20" height="12" x="2" y="6" rx="2"/><circle cx="12" cy="12" r="2"/><path d="M6 12h.01"/><path d="M18 12h.01"/>',
  content_calendar: '<path d="m3 11 18-5v12L3 14v-3z"/><path d="M11.6 16.8a3 3 0 1 1-5.8-1.6"/>',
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
/** For the eyes of a screen reader only. */
const unseen = (text) => h('span', { class: 'unseen' }, text)
const put = (id, ...children) => byId(id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

// Drawn again only when what it shows is different, so what a person holds, hovers or has scrolled stays.
let painted = {}
const FOCUS = ['id', 'data-f', 'data-key', 'data-day']
function handle(el) {
  for (const k of FOCUS) { const v = el?.getAttribute?.(k); if (v) return `[${k}="${CSS.escape(v)}"]` }
  return null
}
function paint(id, shown, make) {
  const now = JSON.stringify([lang, shown])
  if (painted[id] === now) return false
  painted[id] = now
  const at = byId(id).contains(document.activeElement) ? handle(document.activeElement) : null
  put(id, make())
  if (at) byId(id).querySelector(at)?.focus({ preventScroll: true })
  return true
}

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** Pressing twice does it once. */
function once(work) {
  let busy = false
  return async (...args) => {
    if (busy) return
    busy = true
    try { await work(...args) } catch (e) { sayError(e) } finally { busy = false }
  }
}

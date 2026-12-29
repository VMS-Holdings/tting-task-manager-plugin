// What every part of the screen stands on: the app's messages, texts, days and elements.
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
/** The app saves the file and says so. A preview has nobody to answer, so waiting ends by itself. */
const saveFile = (file) => Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 6000))])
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

/** A reason from the server. The days in it are written in the language of the app. */
const sayText = (s) => s ? t(s.key, Object.fromEntries(Object.entries(s.vars ?? {}).map(([k, v]) => [k, isDay(v) ? dayText(v) : v]))) : ''

// ---------- days and times ----------
const isDay = (s) => typeof s === 'string' && /^[1-9]\d{3}-\d\d-\d\d$/.test(s)
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const two = (n) => String(n).padStart(2, '0')
const dayOf = (d) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`
const plus = (day, n) => { const d = dateOf(day); d.setDate(d.getDate() + n); return dayOf(d) }
/** One year on, less one day: the last day of a year that begins on `day`. */
const yearFrom = (day) => { const [y, m, d] = day.split('-').map(Number); const last = new Date(y + 1, m, 0).getDate(); return plus(`${y + 1}-${two(m)}-${two(Math.min(d, last))}`, -1) }
const monthPlus = (month, n) => { const [y, m] = month.split('-').map(Number); return dayOf(new Date(y, m - 1 + n, 1)).slice(0, 7) }

const shapes = new Map()
function dates(how) {
  const key = lang + JSON.stringify(how)
  if (!shapes.has(key)) shapes.set(key, new Intl.DateTimeFormat(lang, how))
  return shapes.get(key)
}
/** The year is said only when it could be taken for another one. */
const withYear = (day) => Math.abs(dateOf(S.today) - dateOf(day)) > 180 * 86400000 && { year: 'numeric' }
const dayText = (day) => dates({ month: 'short', day: 'numeric', weekday: 'short', ...withYear(day) }).format(dateOf(day))
const fullDay = (day) => dates({ dateStyle: 'medium' }).format(dateOf(day))
const plainDay = (day) => dates({ month: 'long', day: 'numeric', ...withYear(day) }).format(dateOf(day))
const monthText = (month) => dates({ year: 'numeric', month: 'long' }).format(dateOf(month + '-01'))
const daysText = (from, to) => !isDay(from) ? t('common.none') : !isDay(to) || from === to ? dayText(from) : t('common.to', { from: dayText(from), to: dayText(to) })
/** 1 is Monday. */
const weekdayName = (n, weekday = 'short') => dates({ weekday }).format(new Date(2024, 0, n))
/** Days one after another are said as a range. */
function weekdaysText(list) {
  const days = [...list].sort((a, b) => a - b)
  if (days.length > 2 && days.at(-1) - days[0] === days.length - 1) return t('common.to', { from: weekdayName(days[0]), to: weekdayName(days.at(-1)) })
  return new Intl.ListFormat(lang, { type: 'unit', style: 'short' }).format(days.map((n) => weekdayName(n)))
}
/** 8757 minutes are `145:57`. */
const hours = (n) => `${Math.floor(Math.abs(n) / 60)}:${two(Math.abs(n) % 60)}`
const clock = () => { const d = new Date(); return `${two(d.getHours())}:${two(d.getMinutes())}` }
const minutesOf = (time) => { const [h, m] = time.split(':').map(Number); return h * 60 + m }
/** `905`, `9:05` and `25:10` (ten past one on the next day), as a person writes them. Null: not a time. */
function readTime(text) {
  const s = text.trim().replace(/[.;\uff1a]/g, ':')
  const m = /^(\d{1,2})(?::(\d{1,2}))?$/.exec(s) ?? /^(\d{1,2})(\d\d)$/.exec(s)
  if (!m || +m[1] > 29 || +(m[2] ?? 0) > 59) return null
  return { time: `${two(m[1] % 24)}:${two(+(m[2] ?? 0))}`, next: +m[1] > 23 }
}
const kindText = (l) => l.kind === 'other' && l.label ? l.label : t('kind.' + l.kind)
const signed = (names) => new Intl.ListFormat(lang, { type: 'unit' }).format(names)

// ---------- elements ----------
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
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  save: '<path d="M12 15V3"/><path d="m7 10 5 5 5-5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  pencil: '<path d="M21.17 6.81a1 1 0 0 0-3.98-3.98L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z"/><path d="m15 5 4 4"/>',
  back: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>',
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
const painted = {}
const FOCUS = ['id', 'data-key', 'data-cell', 'data-day']
function handle(el) {
  for (const k of FOCUS) { const v = el?.getAttribute?.(k); if (v) return `[${k}="${CSS.escape(v)}"]` }
  return null
}
function paint(id, shown, make) {
  const now = JSON.stringify([lang, shown]), place = byId(id)
  if (painted[id] === now) return false
  painted[id] = now
  const held = place.contains(document.activeElement) && document.activeElement !== place
  const at = held ? handle(document.activeElement) : null
  put(id, make())
  if (held) {
    place.tabIndex = -1
    const next = at && place.querySelector(at)
    ;(next && !next.disabled ? next : place).focus({ preventScroll: true })
  }
  return true
}
const clear = (id) => { put(id); delete painted[id] }
/** An empty place takes no room. */
const show = (id, on) => { byId(id).hidden = !on; return on }

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** Pressing twice does it once, even when the button was drawn again in between. */
const running = new Set()
async function once(key, work) {
  if (running.has(key)) return
  running.add(key)
  try { return await work() } catch (e) { sayError(e) } finally { running.delete(key) }
}
async function copy(text) {
  try { await navigator.clipboard.writeText(text); return say(t('common.copied')) } catch { /* the app may not allow it: the older way */ }
  const at = document.activeElement, box = h('textarea', { class: 'unseen', 'aria-hidden': 'true', value: text })
  document.body.append(box)
  box.select()
  const ok = document.execCommand('copy')
  box.remove()
  at?.focus?.({ preventScroll: true })
  ok ? say(t('common.copied')) : say(t('error.failed'), { error: true, ms: 6000 })
}
const tag = (text, cls = '') => h('span', { class: 'tag ' + cls }, text)
const num = (text) => h('td', { class: 'num' }, text)
/** A number nobody has to look at. */
const orNone = (n, text) => n ? text : h('span', { class: 'none' }, '–')
const moreBtn = (n, onclick, key) => btn(t('common.more', { n }), onclick, 'quiet small', { 'data-key': key })

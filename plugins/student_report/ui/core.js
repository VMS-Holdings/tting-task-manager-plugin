// What every part of the screen stands on: the app's messages, texts and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
/** What is saved, as `state` told it. */
let S = null
/** What only the screen knows. */
const U = { tab: 'reports', active: true }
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
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  down: '<path d="M12 15V3"/><path d="m7 10 5 5 5-5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
  report: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z"/><path d="M8 18v-3M12 18v-6M16 18v-4"/>',
  calendar: '<rect x="3" y="4" width="18" height="18" rx="2"/><path d="M16 2v4M8 2v4M3 10h18m-12 6 2 2 4-4"/>',
  pen: '<path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4z"/>',
  people: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/>',
  eye: '<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12"/><circle cx="12" cy="12" r="3"/>',
  clip: '<path d="m21 11-8.6 8.6a5.5 5.5 0 0 1-7.8-7.8l8.6-8.6a3.7 3.7 0 0 1 5.2 5.2l-8.6 8.6a1.8 1.8 0 0 1-2.6-2.6l7.9-7.9"/>',
  spark: '<path d="m12 3 1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9z"/><path d="M19 15v4M21 17h-4"/>',
  more: '<circle cx="12" cy="5" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="12" cy="19" r="1"/>',
  lock: '<rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
  trash: '<path d="M3 6h18M8 6V4h8v2M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `extra.icon` puts a picture before the words. */
const btn = (text, onclick, cls = '', { icon, ...extra } = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, icon && svg(icon), text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { class: 'field low', onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
const put = (id, ...children) => byId(id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- days and numbers ----------
const pad = (n) => String(n).padStart(2, '0')
const dayOf = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
const dateOf = (day) => new Date(`${day}T00:00:00`)
const addDays = (day, n) => { const d = dateOf(day); d.setDate(d.getDate() + n); return dayOf(d) }
/** 2026.12.30 */
const dots = (day) => day.replaceAll('-', '.')
/** 26.12.30 */
const shortDots = (day) => dots(day).slice(2)
const isDay = (v) => /^\d{4}-\d\d-\d\d$/.test(v) && !Number.isNaN(+dateOf(v)) && dayOf(dateOf(v)) === v
const monthName = (day) => t(`month.${+day.slice(5, 7)}`)
/** For buttons. */
const shortMonth = (day) => /^(ko|ja|zh)/.test(lang) ? monthName(day) : new Intl.DateTimeFormat(lang, { month: 'short' }).format(dateOf(day))
const weekday = (day) => new Intl.DateTimeFormat(lang, { weekday: 'short' }).format(dateOf(day))
const longDay = (day) => `${new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long', day: 'numeric' }).format(dateOf(day))} (${weekday(day)})`
const monthDay = (day) => new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric' }).format(dateOf(day))
/** The month before the one of `day`, first to last day. */
const lastMonth = (day) => { const d = dateOf(day); return [dayOf(new Date(d.getFullYear(), d.getMonth() - 1, 1)), dayOf(new Date(d.getFullYear(), d.getMonth(), 0))] }
const thisMonth = (day) => [`${day.slice(0, 8)}01`, day]
/** A score or an average without zeros at its end. */
const score = (n) => String(Math.round(n * 100) / 100)
const inUnit = (n, unit) => t(unit === 'count' ? 'unit.counts' : 'unit.points', { n: typeof n === 'number' ? score(n) : n })
const size = (bytes) => bytes < 1024 ? `${bytes}B` : bytes < 1048576 ? `${Math.round(bytes / 1024)}KB` : `${(bytes / 1048576).toFixed(1)}MB`
const first = (name) => [...name.trim()][0] ?? ''
const LOOK = { present: 'here', early: 'early', absent: 'absent', late: 'late', makeup: 'makeup' }
const KINDS = ['achievement', 'monthly', 'weekly', 'quiz', 'other']

// ---------- windows over the page ----------
const windows = []
/** Puts a window over the page. `close` is asked on Escape and on a press outside; the caller calls `shut()` to take it away. */
function cover(content, close) {
  const back = document.activeElement
  const veil = h('div', { class: 'veil', onmousedown: (e) => { if (e.target === veil) close() } }, content)
  const mine = { close, veil }
  windows.push(mine)
  byId('over').append(veil)
  byId('app').inert = true
  const target = content.querySelector('[autofocus]') ?? content
  if (target === content) content.tabIndex = -1
  target.focus({ preventScroll: true })
  return () => {
    const at = windows.indexOf(mine)
    if (at < 0) return
    windows.splice(at, 1)
    veil.remove()
    byId('app').inert = windows.length > 0
    if (back?.isConnected) back.focus({ preventScroll: true })
  }
}
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing) return
  const menu = document.querySelector('.menu')
  if (menu) {
    menu.remove()
    return menu.from?.focus()
  }
  windows.at(-1)?.close()
})

/** A menu under `anchor`. `items`: [text, work, { disabled, danger }]. */
function openMenu(anchor, items) {
  document.querySelector('.menu')?.remove()
  const at = anchor.getBoundingClientRect()
  const menu = h('div', { class: 'menu', role: 'menu' }, items.map(([text, work, o = {}]) => h('button', { type: 'button', role: 'menuitem', disabled: o.disabled, class: o.danger ? 't-absent' : '', onclick: () => { menu.remove(); work() } }, text)))
  menu.from = anchor
  menu.addEventListener('keydown', (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!step) return
    e.preventDefault()
    const all = [...menu.querySelectorAll('button:not(:disabled)')]
    all.at((all.indexOf(document.activeElement) + step) % all.length)?.focus()
  })
  place(menu, at)
  menu.querySelector('button:not(:disabled)')?.focus()
}
function place(box, at) {
  box.style.position = 'fixed'
  document.body.append(box)
  const own = box.getBoundingClientRect()
  box.style.left = `${Math.max(8, Math.min(at.right - own.width, innerWidth - own.width - 8))}px`
  box.style.top = `${at.bottom + own.height + 6 > innerHeight ? Math.max(8, at.top - own.height - 4) : at.bottom + 4}px`
  const away = (e) => { if (!box.contains(e.target)) { box.remove(); removeEventListener('mousedown', away, true) } }
  setTimeout(() => addEventListener('mousedown', away, true))
}

// ---------- files ----------
const PART = 2 * 1024 * 1024
const base64 = (blob) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve(r.result.slice(r.result.indexOf(',') + 1))
  r.onerror = () => reject(r.error)
  r.readAsDataURL(blob)
})
/** Hands a file to the server piece by piece: { id, name, size }. */
async function upload(blob, name) {
  const key = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 10)}`
  for (let at = 0; ; at += PART) {
    const last = at + PART >= blob.size
    const made = await call('file.part', { key, name, data: await base64(blob.slice(at, at + PART)), last })
    if (last) return made
  }
}
/** Files the person picks from the disk. */
const pickFiles = (accept, multiple) => new Promise((resolve) => {
  const el = h('input', { type: 'file', class: 'unseen', accept, multiple, tabindex: -1, 'aria-hidden': 'true' })
  el.addEventListener('cancel', () => { el.remove(); resolve([]) })
  el.addEventListener('change', () => { const files = [...el.files]; el.remove(); resolve(files) })
  document.body.append(el)
  el.click()
})
/** Asks the app to put a file of the data folder into the downloads. The app tells where it went; outside the app nobody answers. */
async function saveFile(file) {
  const told = await Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 4000))])
  if (!told) say(t('report.saved_file'))
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { class: 'unseen', value: text })
    document.body.append(box)
    box.select()
    document.execCommand('copy')
    box.remove()
  }
  say(t('report.copied'))
}
/** Runs `work` once at a time, and tells what went wrong. */
function once(work) {
  let busy = false
  return async (...args) => {
    if (busy) return
    busy = true
    try { return await work(...args) } catch (e) { sayError(e) } finally { busy = false }
  }
}
const later = (work, ms) => { let timer; const run = (...args) => { clearTimeout(timer); timer = setTimeout(work, ms, ...args) }; run.stop = () => clearTimeout(timer); return run }

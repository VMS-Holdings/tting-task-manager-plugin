// What every part of the screen stands on: the app's messages, texts, numbers and elements.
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
  // `error.close_no_terms|{"names":"…"}`
  const [, key, vars] = /((?:error|bad)\.[a-z_]+)(?:\|(\{.*\}))?/s.exec(String(e?.message ?? e)) ?? []
  if (key && typeof raw(key) === 'string') return t(key, vars ? JSON.parse(vars) : {})
  console.error(e)
  return t('error.failed')
}

// ---------- days and numbers ----------
const isDay = (s) => typeof s === 'string' && /^[1-9]\d{3}-\d\d-\d\d$/.test(s)
const isMonth = (s) => typeof s === 'string' && /^[1-9]\d{3}-(0[1-9]|1[0-2])$/.test(s)
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d || 1) }
const two = (n) => String(n).padStart(2, '0')
const monthPlus = (month, n) => { const [y, m] = month.split('-').map(Number); const d = new Date(y, m - 1 + n, 1); return `${d.getFullYear()}-${two(d.getMonth() + 1)}` }
const shapes = new Map()
function dates(how) {
  const key = lang + JSON.stringify(how)
  if (!shapes.has(key)) shapes.set(key, new Intl.DateTimeFormat(lang, how))
  return shapes.get(key)
}
const dayText = (day) => isDay(day) ? dates({ year: 'numeric', month: 'short', day: 'numeric' }).format(dateOf(day)) : ''
const monthText = (month) => dates({ year: 'numeric', month: 'long' }).format(dateOf(month))
/** Money in a table: 0 is `-`. */
const money = (n) => n ? comma(n) : '-'
/** Money in a sentence. */
const won = (n) => t('common.won', { n: comma(n) })
/** `+1,234` and `−1,234`: the sign is always written. */
const signed = (n) => n > 0 ? '+' + comma(n) : n < 0 ? '−' + comma(-n) : '0'
/** The sign stands before the mark of the money. */
const signedWon = (n) => (n > 0 ? '+' : n < 0 ? '−' : '') + won(Math.abs(n))
/** Japanese and Chinese have no space between sentences. */
const sentences = (...all) => all.filter(Boolean).join(/^(ja|zh)/.test(lang) ? '' : ' ')
/** Hours or days with their unit. */
const amountOf = (kind, n) => kind === 'hours' ? t('common.hours', { n: decimal(n) }) : kind === 'days' ? t('common.days', { n: decimal(n) }) : won(n)
/** As a string, so that a message with a plural in it still gets a number of its own. */
const decimal = (n) => new Intl.NumberFormat(lang, { maximumFractionDigits: 4 }).format(n)
/** What a person typed as money: `3,500,000원` and `3.500.000` are 3500000. Null: nothing. NaN: not a number. */
function readMoney(text) {
  const s = String(text).replace(/[\s,원₩]/g, '').replace(/^−/, '-').replace(/^(-?\d{1,3})((?:\.\d{3})+)$/, (_, a, b) => a + b.replaceAll('.', ''))
  return s === '' ? null : /^-?\d+$/.test(s) ? Number(s) : NaN
}
/** `7.5`, `7,5`, `7:30` and `7시간 30분` are 7.5. Null: nothing. NaN: not a number. */
function readHours(text) {
  const s = String(text).trim()
  if (!s) return null
  const m = /^(\d+)\s*(?::|시간)\s*(\d{1,2})\s*분?$/.exec(s)
  if (m) return +m[2] < 60 ? Math.round((+m[1] + m[2] / 60) * 100) / 100 : NaN
  const n = s.replace(/\s*(시간|일|h)$/, '').replace(',', '.')
  return /^\d+(\.\d+)?$/.test(n) ? Number(n) : NaN
}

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
  lock: '<rect width="18" height="11" x="3" y="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
  up: '<path d="m18 15-6-6-6 6"/>',
  dots: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
  spark: '<path d="M12 3l1.9 5.8a2 2 0 0 0 1.3 1.3L21 12l-5.800 1.900a2 2 0 0 0-1.300 1.300L12 21l-1.900-5.800a2 2 0 0 0-1.300-1.300L3 12l5.800-1.900a2 2 0 0 0 1.300-1.300z"/>',
  alert: '<circle cx="12" cy="12" r="10"/><path d="M12 8v4"/><path d="M12 16h.01"/>',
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

// ---------- a window over the screen ----------
const dialogs = []
/**
 * `make(close)` gives `{ body, foot }`. `side`: at the right edge, the whole screen when it is narrow. `guard()`: true while
 * something typed would be lost, and then closing asks first. Gives back `{ close, draw }`; `draw` makes the inside again.
 * `place()`: its parts of `placeOf`, for a window that is a screen of its own. `turn(parts)`: goes to others in the same window,
 * false when it cannot.
 */
function openDialog({ id, title, make, side = false, wide = false, guard = null, onclose = null, place = null, turn = null }) {
  dialogs.find((d) => d.id === id)?.close(true)
  const from = document.activeElement
  const inside = h('div', { class: 'dialog-in' }), foot = h('footer', { class: 'dialog-foot' })
  const box = h('section', { class: `dialog${side ? ' side' : ''}${wide ? ' wide' : ''}`, id, role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': id + '-title', tabindex: '-1' },
    h('header', {}, h('h2', { id: id + '-title' }, title), icoBtn('x', t('common.close'), () => close(), { id: id + '-close' })), inside, foot)
  const back = h('div', { class: `back${side ? ' side' : ''}`, onmousedown: (e) => { if (e.target === back) close() } }, box)
  const me = { id, close, draw, box, place, turn }
  let asking = false
  async function close(force = false) {
    if (force !== true && guard?.()) {
      if (asking) return
      asking = true
      const ok = await confirmAsk(t('leave.title'), t('leave.body'), t('leave.ok'), true)
      asking = false
      if (!ok) return
    }
    const at = dialogs.indexOf(me)
    if (at < 0) return
    dialogs.splice(at, 1)
    back.remove()
    document.body.classList.toggle('held', dialogs.length > 0)
    onclose?.()
    mark()
    from?.isConnected && from.focus({ preventScroll: true })
  }
  function draw() {
    const at = box.contains(document.activeElement) ? handle(document.activeElement) : null
    const top = inside.scrollTop
    const { body, foot: end } = make(close)
    inside.replaceChildren(...[body].flat(Infinity).filter(Boolean))
    foot.replaceChildren(...[end].flat(Infinity).filter(Boolean))
    foot.hidden = !foot.childNodes.length
    inside.scrollTop = top
    if (at) box.querySelector(at)?.focus({ preventScroll: true })
  }
  dialogs.push(me)
  document.body.append(back)
  document.body.classList.add('held')
  draw()
  ;(inside.querySelector('[data-first]') ?? box).focus({ preventScroll: true })
  mark()
  return me
}
addEventListener('keydown', (e) => {
  const top = dialogs.at(-1)
  if (!top || e.isComposing) return
  if (e.key === 'Escape') { e.preventDefault(); return top.close() }
  if (e.key !== 'Tab') return
  const all = [...top.box.querySelectorAll('button, input, select, textarea, a[href], [tabindex="0"]')].filter((x) => !x.disabled && x.getClientRects().length)
  const first = all[0], last = all.at(-1)
  if (!first) return
  if (e.shiftKey && (document.activeElement === first || document.activeElement === top.box)) { e.preventDefault(); last.focus() }
  else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus() }
})

/** A label over a field, with a reason under it when it cannot be taken. */
const field = (label, input, { hint = null, bad = null, wide = false } = {}) => h('label', { class: 'field' + (wide ? ' wide' : '') }, h('span', { class: 'label' }, label), input, bad ? h('span', { class: 'bad' }, bad) : hint && h('span', { class: 'hint' }, hint))
const check = (label, on, onchange, extra = {}) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: on, onchange: (e) => onchange(e.target.checked), ...extra }), h('span', {}, label))

/** Asks for a file and reads it. Null: none was chosen. */
const readFile = (file) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve({ name: file.name, data: String(r.result).split(',')[1] ?? '' })
  r.onerror = () => reject(r.error)
  r.readAsDataURL(file)
})
const filePicker = (id, onfile) => h('input', { type: 'file', id, accept: '.csv,.txt,.tsv,text/csv,text/plain', class: 'unseen', tabindex: '-1', 'aria-hidden': 'true', onchange: (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) onfile(f) } })
/** Writes the files of `export` and has the app put them in the downloads. */
async function saveFiles(args) {
  const { files } = await call('export', args)
  for (const f of files) await saveFile(f)
  return files.length
}

// What every part of the screen stands on: the app's messages, texts and elements.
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
/** The app copies a file of the data folder into the downloads and says so. Outside the app nobody answers. */
const saveFile = (file) => Promise.race([request('save_file', { file }).then(() => true), new Promise((r) => setTimeout(() => r(false), 1500))])
function settle(m) {
  const w = waiting.get(m.seq)
  if (!w) return
  waiting.delete(m.seq)
  if (m.kind === 'confirm_result') w.resolve(!!m.ok)
  else m.ok ? w.resolve(m.value) : w.reject(new Error(m.error?.message ?? m.error))
}

// ---------- texts ----------
const raw = (key) => messages[key] ?? key.split('.').reduce((o, k) => o?.[k], messages)
/** What a person typed as a number: null when empty, NaN when it is not one. */
function toNumber(text) {
  const s = String(text ?? '').normalize('NFKC').replace(/[\s'’]/g, '')
  if (!s) return null
  const part = (type) => new Intl.NumberFormat(lang).formatToParts(12345.6).find((x) => x.type === type)?.value
  const plain = part('decimal') === ',' && !/^-?\d+\.\d{1,2}$/.test(s) ? s.replaceAll('.', '').replace(',', '.') : s.replaceAll(',', '')
  return /^-?(\d+\.?\d*|\.\d+)$/.test(plain) ? Number(plain) : NaN
}
const comma = (n) => new Intl.NumberFormat(lang, { maximumFractionDigits: 1 }).format(n)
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
/** `key` keeps an element the same one when the order changes. Handlers and values are kept apart so that `morph` can move them. */
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  node._on = {}
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k === 'key') node._key = v
    else if (k === 'value') node._v = String(v)
    else if (k === 'checked' || k === 'disabled' || k === 'readOnly' || k === 'indeterminate' || k === 'inert') node[k] = !!v
    else if (k.startsWith('on')) { node._on[k] = v; node[k] = v }
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false && c !== '') node.append(c instanceof Node ? c : String(c))
  if (node._v != null) node.value = node._v
  return node
}
const FLAGS = ['checked', 'disabled', 'readOnly', 'indeterminate', 'inert']
/** Turns what is on the screen into `b`, touching only what differs: focus, scrolling and half-written letters stay. */
function morph(a, b) {
  if (a.nodeType === 3) { if (a.data !== b.data) a.data = b.data; return }
  if (b.classList.contains('ico')) { if (a.innerHTML !== b.innerHTML) a.innerHTML = b.innerHTML }
  for (const { name } of [...a.attributes]) if (!b.hasAttribute(name) && !(name === 'open' && a.nodeName === 'DETAILS')) a.removeAttribute(name)
  for (const { name, value } of b.attributes) if (a.getAttribute(name) !== value) a.setAttribute(name, value)
  for (const k of Object.keys(a._on ?? {})) if (!b._on?.[k]) a[k] = null
  for (const [k, v] of Object.entries(b._on ?? {})) a[k] = v
  a._on = b._on
  a._key = b._key
  for (const p of FLAGS) if (p in b && a[p] !== b[p]) a[p] = b[p]
  if (!b.classList.contains('ico')) kids(a, [...b.childNodes])
  if (b._v != null && a.value !== b._v) a.value = b._v
  a._v = b._v
}
const firstClass = (n) => (n.nodeType === 1 && !n.matches('input, select, textarea') ? n.classList[0] : null)
const alike = (a, b) => a._key == null && a.nodeName === b.nodeName && a.id === b.id && firstClass(a) === firstClass(b)
function kids(parent, next) {
  const old = [...parent.childNodes]
  const taken = next.map((n) => {
    const i = old.findIndex((o) => (n._key != null ? o._key === n._key && o.nodeName === n.nodeName : alike(o, n)))
    return i < 0 ? null : old.splice(i, 1)[0]
  })
  old.forEach((n) => n.remove())
  let at = parent.firstChild
  next.forEach((n, i) => {
    const hit = taken[i]
    if (hit && hit !== at) {
      // Moving the element that holds the focus would take the focus away, so the others move around it.
      if (hit.contains(document.activeElement)) while (at !== hit) { const on = at.nextSibling; parent.append(at); at = on }
      else parent.insertBefore(hit, at)
    }
    if (hit && hit === at) at = at.nextSibling
    if (hit) morph(hit, n)
    else parent.insertBefore(n, at)
  })
}
const put = (id, ...children) => kids(byId(id), children.flat(Infinity).filter((c) => c != null && c !== false && c !== '').map((c) => (c instanceof Node ? c : document.createTextNode(String(c)))))

// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  up_arrow: '<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>',
  down_arrow: '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  download: '<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>',
  clock: '<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>',
  search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
  filter: '<path d="M3 6h18"/><path d="M7 12h10"/><path d="M10 18h4"/>',
  more: '<circle cx="12" cy="12" r="1"/><circle cx="12" cy="5" r="1"/><circle cx="12" cy="19" r="1"/>',
  gear: '<path d="M20 7h-9"/><path d="M14 17H5"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/>',
  pen: '<path d="M12 20h9"/><path d="M16.4 3.6a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/>',
  trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  clip: '<path d="m21.4 11-9.2 9.2a6 6 0 0 1-8.5-8.5l8.6-8.5a4 4 0 1 1 5.6 5.6l-8.5 8.6a2 2 0 0 1-2.8-2.8l7.8-7.8"/>',
  talk: '<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>',
  list: '<path d="m3 17 2 2 4-4"/><path d="m3 7 2 2 4-4"/><path d="M13 6h8"/><path d="M13 12h8"/><path d="M13 18h8"/>',
  spark: '<path d="M12 3l1.9 5.8a2 2 0 0 0 1.3 1.3L21 12l-5.8 1.9a2 2 0 0 0-1.3 1.3L12 21l-1.9-5.8a2 2 0 0 0-1.3-1.3L3 12l5.8-1.9a2 2 0 0 0 1.3-1.3Z"/>',
  book: '<path d="M4 19.5V5a2 2 0 0 1 2-2h14v18H6a2 2 0 0 1 0-4h14"/><path d="M9 8h7"/>',
  gauge: '<path d="m12 14 4-4"/><path d="M3.3 19a10 10 0 1 1 17.4 0"/>',
  calendar: '<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/>',
  print: '<path d="M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2"/><path d="M6 9V2h12v7"/><path d="M6 14h12v8H6z"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2"/>',
  back: '<circle cx="12" cy="12" r="10"/><path d="M16 12H8"/><path d="m12 8-4 4 4 4"/>',
  ship: '<path d="M12 10.2V14"/><path d="M12 2v3"/><path d="M19 13V7a2 2 0 0 0-2-2H7a2 2 0 0 0-2 2v6"/><path d="M19.4 20A11.6 11.6 0 0 0 21 14l-8.2-3.6a2 2 0 0 0-1.6 0L3 14a11.6 11.6 0 0 0 2.8 7.8"/><path d="M2 21c.6.5 1.2 1 2.5 1 2.5 0 2.5-2 5-2 1.3 0 1.9.5 2.5 1s1.2 1 2.5 1c2.5 0 2.5-2 5-2 1.3 0 1.9.5 2.5 1"/>',
  wrench: '<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.8-3.8a6 6 0 0 1-7.9 7.9l-6.9 6.9a2.1 2.1 0 0 1-3-3l6.9-6.9a6 6 0 0 1 7.9-7.9z"/>',
  history: '<path d="M3 12a9 9 0 1 0 9-9 9.7 9.7 0 0 0-6.7 2.7L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>',
  anchor: '<path d="M12 22V8"/><path d="M5 12H2a10 10 0 0 0 20 0h-3"/><circle cx="12" cy="5" r="3"/>',
}
const picture = (inside, size, box = 24, cls = '') => {
  const span = h('span', { class: `ico ${cls}`.trim(), 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 ${box} ${box}">${inside}</svg>`
  return span
}
const svg = (name, size = 16) => picture(`<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</g>`, size)
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: ('btn ' + cls).trim(), type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
/** Copies text. The app may not allow the new way, so there is the old one. */
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = document.body.appendChild(h('textarea', { value: text, class: 'only-read' })), was = document.activeElement
    box.select()
    document.execCommand('copy')
    box.remove()
    was?.focus()
  }
  say(t('act.copied'))
}
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon, extra.size ?? 16))
const select = (value, options, onchange, extra = {}) =>
  h('select', { onchange: (e) => onchange(e.target.value), value: value ?? '', ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : ''), role: error ? 'alert' : null }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** What was done, with six seconds to take it back. */
const sayUndo = (text, undo) => say(text, { act: [t('act.undo'), undo], ms: 6000 })

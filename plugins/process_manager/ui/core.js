// What every screen stands on: the app's messages, texts, numbers and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
const byId = (id) => document.getElementById(id)

// ---------- the app ----------
const post = (msg) => parent.postMessage(msg, '*')
const request = (kind, body) => new Promise((resolve, reject) => {
  waiting.set(++seq, { resolve, reject })
  post({ kind, seq, ...body })
})
const call = (method, args = {}) => request('call', { method, args })
/** One of the app's own methods. What a person presses here goes straight to the app: the app lets it through only from the screen. */
const host = (method, args = {}) => request('host', { method, args })
const toast = (text, level = 'ok') => post({ kind: 'toast', text, level })
function settle(m) {
  const w = waiting.get(m.seq)
  if (!w) return
  waiting.delete(m.seq)
  m.ok ? w.resolve(m.value) : w.reject(new Error(m.error?.message ?? m.error))
}

// ---------- texts ----------
const raw = (key) => key.split('.').reduce((o, k) => o?.[k], messages)
/** `{name}`, `{name, plural, one {…} other {…}}` with `#`. */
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
  const key = /error\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
  if (key && typeof raw(key) === 'string') return t(key)
  console.error(e)
  return t(/turned off/.test(String(e?.message)) ? 'error.no_permission' : 'error.failed')
}

// ---------- numbers and days ----------
const comma = (n) => new Intl.NumberFormat(lang).format(n)
const num = (n, d = 1) => new Intl.NumberFormat(lang, { maximumFractionDigits: d }).format(n)
const percent = (v) => v == null ? '-' : `${num(v, v >= 99.95 ? 0 : 1)}%`
const UNITS = ['B', 'KB', 'MB', 'GB', 'TB']
/** Disks are sold, and shown by macOS and Linux, in units of 1,000; memory and what programs use in 1,024. */
function size(v, step = 1024) {
  if (v == null) return '-'
  let i = 0
  while (v >= 1000 && i < UNITS.length - 1) { v /= step; i++ }
  return `${num(v, i > 1 && v < 100 ? 1 : 0)} ${UNITS[i]}`
}
/** Bytes a second. Next to nothing is a dash, so the busy ones stand out. */
const speed = (v) => v == null || v < 1024 ? '-' : `${size(v)}/s`
const clock = (at) => new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(at)
const moment = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)

// ---------- elements ----------
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k === 'value') node.value = v
    else if (k === 'checked' || k === 'disabled') node[k] = !!v
    else if (k === 'html') node.innerHTML = v
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c instanceof Node ? c : String(c))
  return node
}
const svg = (name, size = 16) => h('span', { class: 'ico', 'aria-hidden': 'true', html: `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>` })
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const input = (k, value, oninput, extra = {}) => h('input', { value: value ?? '', 'data-k': k, autocomplete: 'off', oninput: (e) => oninput(e.target.value), ...extra })
const segments = (label, value, options, onpick) => h('div', { class: 'segments', role: 'group', 'aria-label': label },
  options.map(([v, text]) => h('button', { type: 'button', 'aria-pressed': String(v === value), onclick: () => onpick(v) }, text)))

// ---------- a window over the screen ----------
/** What draws each open window anew. */
const WINDOWS = new Set()
/** Shows `view()` in a window under `title()`. `again()` draws it anew, `shut()` closes it. */
function popup(title, view, foot, w = 460) {
  const from = document.activeElement
  const head = h('header'), body = h('div', { class: 'popbody' }), feet = h('footer')
  const shut = () => { scrim.remove(); WINDOWS.delete(again); removeEventListener('keydown', key, true); from?.isConnected && from.focus({ preventScroll: true }) }
  const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); shut() } }
  const again = () => {
    box.setAttribute('aria-label', title())
    head.replaceChildren(h('h2', {}, title()), icoBtn('x', t('common.close'), shut))
    body.replaceChildren(...[view()].flat().filter(Boolean))
    feet.replaceChildren(...foot())
  }
  const box = h('div', { class: 'pop', role: 'dialog', 'aria-modal': 'true', style: `max-width:${w}px` }, head, body, feet)
  const scrim = h('div', { class: 'scrim', onpointerdown: (e) => { if (e.target === e.currentTarget) shut() } }, box)
  addEventListener('keydown', key, true)
  again()
  WINDOWS.add(again)
  byId('app').append(scrim)
  feet.querySelector('button')?.focus()
  return { again, shut }
}

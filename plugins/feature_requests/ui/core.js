// What every screen stands on: the app's messages, texts, numbers, elements and drawing.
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
const toast = (text, level = 'ok') => post({ kind: 'toast', text, level })
const confirmAsk = (title, body, confirm, danger = true) => request('confirm', { title, body, confirm, danger }).catch(() => false)
function settle(m) {
  const w = waiting.get(m.seq)
  if (!w) return
  waiting.delete(m.seq)
  if (m.kind === 'confirm_result') w.resolve(!!m.ok)
  else m.ok ? w.resolve(m.value) : w.reject(new Error(m.error?.message ?? m.error))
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
  return t('error.failed')
}

// ---------- numbers and days ----------
const comma = (n) => new Intl.NumberFormat(lang).format(n)
/** Amounts come in hundredths. */
function money(v) {
  const cur = S.meta.currency, d = v % 100 ? 2 : 0
  if (lang === 'ko' && cur === 'KRW') return `${new Intl.NumberFormat(lang, { minimumFractionDigits: d }).format(v / 100)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency: cur, minimumFractionDigits: d, maximumFractionDigits: d }).format(v / 100)
}
/** For an input: a point for the decimals, which the server reads in every language. */
const typedMoney = (v) => v == null ? '' : v % 100 ? (v / 100).toFixed(2) : String(v / 100)
const day = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium' }).format(at)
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
/** A button that waits while `key` runs. */
const workBtn = (key, text, onclick, cls = '', extra = {}) => btn(BUSY.has(key) ? [spin(), text] : text, onclick, cls, { ...extra, disabled: extra.disabled || BUSY.has(key) })
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const badge = (text, cls = '') => h('span', { class: 'badge ' + cls }, text)
const field = (label, control, cls = '') => h('label', { class: 'field ' + cls }, h('span', {}, label), control)
const input = (k, value, oninput, extra = {}) => h('input', { value: value ?? '', 'data-k': k, autocomplete: 'off', oninput: (e) => oninput(e.target.value), ...extra })
const area = (k, value, oninput, extra = {}) => h('textarea', { value: value ?? '', 'data-k': k, oninput: (e) => oninput(e.target.value), ...extra })
const select = (k, value, options, onchange, extra = {}) => h('select', { 'data-k': k, onchange: (e) => onchange(e.target.value), ...extra },
  options.map(([v, label]) => h('option', { value: v, selected: String(v) === String(value ?? '') }, label)))
const segments = (label, value, options, onpick) => h('div', { class: 'segments', role: 'group', 'aria-label': label },
  options.map(([v, text]) => h('button', { type: 'button', 'aria-pressed': String(v === value), onclick: () => onpick(v) }, text)))

/** What is typed in a box that saves when it is left. It outlives a redraw. After a failed save it stays, marked, until the saved value changes. */
const DRAFT = new Map()
/** The saved value each failed box had. */
const FAILED = new Map()
let saving = null
function keep(k, value, save, extra = {}, tag = 'input') {
  const was = String(value ?? '')
  if (FAILED.has(k) && FAILED.get(k) !== was) { FAILED.delete(k); DRAFT.delete(k) }
  const failed = FAILED.has(k)
  const leave = async (e) => {
    if (HOLD.draw) return
    if (!DRAFT.has(k)) { e.target.value = was; if (FAILED.delete(k)) draw(); return }
    const now = e.target.value
    if (now !== was && await (saving = save(now)) === null) FAILED.set(k, was)
    else { FAILED.delete(k); DRAFT.delete(k) }
    draw()
  }
  const box = h(tag, {
    value: DRAFT.get(k) ?? was, 'data-k': k, autocomplete: 'off', 'aria-invalid': failed ? 'true' : null, oninput: (e) => DRAFT.set(k, e.target.value), onblur: leave,
    onkeydown: (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter' && tag === 'input') e.target.blur()
      if (e.key === 'Escape' && DRAFT.has(k)) { e.stopPropagation(); DRAFT.delete(k); e.target.value = was; e.target.blur() }
    }, ...extra,
  })
  return failed ? h('div', { class: 'kept' }, box, h('small', {}, t('common.not_saved'))) : box
}

// ---------- doing things ----------
const BUSY = new Set()
/** Does one thing and reads the screen's data again. Null when it failed, which is told. */
async function act(key, fn) {
  if (BUSY.has(key)) return null
  BUSY.add(key)
  draw()
  let r = null
  // A click that leaves a box saves it first.
  await saving
  try { r = await fn() ?? {} } catch (e) { toast(errorText(e), 'error') }
  BUSY.delete(key)
  await load(true)
  return r
}
const send = (method, args, key = method) => act(key, () => call(method, args))

// ---------- drawing ----------
/** While a letter is being composed or a button is held down the screen waits, so neither is lost. */
const HOLD = { compose: false, press: false, wait: false, draw: false, menu: 0 }
const release = () => setTimeout(() => { if (HOLD.wait && !HOLD.compose && !HOLD.press) draw() })
document.addEventListener('compositionstart', () => { HOLD.compose = true })
document.addEventListener('compositionend', () => { HOLD.compose = false; release() })
document.addEventListener('pointerdown', (e) => { HOLD.press = !!e.target.closest?.('button, label, summary'); HOLD.menu = e.target.tagName === 'SELECT' ? Date.now() : 0 }, true)
for (const k of ['change', 'focusout']) document.addEventListener(k, () => { HOLD.menu = 0 }, true)
for (const k of ['pointerup', 'pointercancel']) document.addEventListener(k, () => { HOLD.press = false; release() }, true)
addEventListener('blur', () => { HOLD.press = false; release() })

const SEEN = {}
function draw() {
  if (HOLD.compose || HOLD.press) { HOLD.wait = true; return }
  HOLD.wait = false
  const root = byId('app'), on = document.activeElement
  const mark = root.contains(on) && on.dataset.k ? { k: on.dataset.k, start: on.selectionStart, end: on.selectionEnd } : null
  root.querySelectorAll('[data-scroll]').forEach((n) => { SEEN[n.dataset.scroll] = n.scrollTop })
  const next = viewApp()
  HOLD.draw = true
  root.replaceChildren(...next)
  HOLD.draw = false
  root.querySelectorAll('[data-scroll]').forEach((n) => { n.scrollTop = SEEN[n.dataset.scroll] ?? 0 })
  if (!mark) return
  const back = root.querySelector(`[data-k="${CSS.escape(mark.k)}"]`)
  back?.focus({ preventScroll: true })
  if (back && mark.start != null) try { back.setSelectionRange(mark.start, mark.end) } catch { /* not a text box */ }
}
const focusOn = (k) => { const el = document.querySelector(`[data-k="${CSS.escape(k)}"]`); el?.focus(); el?.select?.() }

// ---------- a window over the screen ----------
/** Each window scrolls on its own, so a new one starts at its top. */
let pops = 0
function popup(title, view, { w = 520, foot } = {}) {
  S.pop = { n: ++pops, title, view, w, foot, from: document.activeElement?.dataset?.k }
  draw()
  const box = document.querySelector('.pop')
  ;(box.querySelector('.popbody input, .popbody textarea, .popbody select') ?? box.querySelector('button'))?.focus()
}
function closePop() {
  const from = S.pop?.from
  S.pop = null
  draw()
  if (from) document.querySelector(`[data-k="${CSS.escape(from)}"]`)?.focus()
}
function viewPop() {
  const p = S.pop
  if (!p) return null
  return h('div', { class: 'scrim', onpointerdown: (e) => { if (e.target === e.currentTarget) closePop() } },
    h('div', { class: 'pop', role: 'dialog', 'aria-modal': 'true', 'aria-label': p.title, style: `max-width:${p.w}px` },
      h('header', {}, h('h2', {}, p.title), icoBtn('x', t('common.close'), closePop)),
      h('div', { class: 'popbody', 'data-scroll': 'pop' + p.n }, p.view()),
      p.foot ? h('footer', {}, p.foot()) : null))
}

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
  down: '<path d="m6 9 6 6 6-6"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  play: '<path d="M7 4.5v15L19.5 12z" fill="currentColor"/>',
  stop: '<rect width="13" height="13" x="5.5" y="5.5" rx="2" fill="currentColor"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  pen: '<path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4z"/>',
  text: '<path d="M4 6h16"/><path d="M4 12h16"/><path d="M4 18h9"/>',
  trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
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

let sayTimer, sayTag = null
const unsay = () => { clearTimeout(sayTimer); sayTag = null; put('say') }
/** A line at the bottom of the screen, with one thing to do about it. `tag` lets it be taken away early. */
function say(text, { error = false, act = null, ms = 4000, tag = null } = {}) {
  unsay()
  sayTag = tag
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { unsay(); act[1]() }, 'plain')))
  sayTimer = setTimeout(unsay, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
const undoable = (work, tag) => ({ ms: 10000, tag, act: [t('common.undo'), work] })

// ---------- time, days and colors ----------
function dur(secs) {
  const hours = Math.floor(secs / 3600), mins = Math.floor(secs / 60) % 60
  return hours ? t(mins ? 'dur.hm' : 'dur.h', { h: hours, m: mins }) : mins ? t('dur.m', { m: mins }) : t('dur.s', { s: Math.max(0, Math.floor(secs)) })
}
const percent = (n) => new Intl.NumberFormat(lang, { style: 'percent' }).format(n / 100)
// Days are names, not moments: UTC keeps them from moving with the time zone.
const utc = (day) => new Date(day + 'T00:00:00Z')
const dayText = (day, options) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', ...(day.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }), ...options }).format(utc(day))
function shiftDay(day, n) { const d = utc(day); d.setUTCDate(d.getUTCDate() + n); return d.toISOString().slice(0, 10) }
const dayName = (day) => day === S.today ? t('common.today') : day === shiftDay(S.today, -1) ? t('common.yesterday') : dayText(day, { month: 'long', day: 'numeric', weekday: 'short' })
const shortDay = (day) => dayText(day, { month: 'short', day: 'numeric' })
const hours = (e) => t('common.range', { from: e.from, to: e.to })

const COLORS = ['--app-blue', '--app-coral', '--app-green', '--app-amber', '--ansi-magenta', '--app-teal', '--app-rose', '--app-slate']
const tint = (color) => `--c: var(${COLORS[color] ?? '--ink3'})`
const dot = (color) => h('i', { class: 'dot', style: tint(color), 'aria-hidden': 'true' })
const nameOf = (x) => x?.name || t('common.no_subject')

// ---------- boxes and buttons ----------
/** Whether a key belongs to the letters being composed. WebKit sends the Enter that picks them after composing is over, as key 229. */
const composing = (e) => e.isComposing || e.keyCode === 229
const setClass = (el, name, on) => el.classList[on ? 'add' : 'remove'](name)
const clean = (s) => s.trim().replace(/\s+/g, ' ')
/** Shows a saved value, unless it has not changed or the person is writing over it. */
function fill(input, value) {
  if (clean(value) === clean(input.was ?? '')) return
  if (input === document.activeElement && clean(input.value) !== clean(input.was ?? '')) return
  input.value = input.was = value
}
function setBox(input, value) { input.value = input.was = value; return input }
/** 7, 730 and 19:5 are times too. What cannot be read goes on as it is written. */
function tidyTime(text) {
  const [, hour, mins = '0'] = /^(\d{1,2})(?:[:：.]?(\d{2}))?$/.exec(text.trim().replace(/([:：.])(\d)$/, '$10$2')) ?? []
  return !hour || hour > 23 || mins > 59 ? text.trim() : `${hour.padStart(2, '0')}:${mins.padStart(2, '0')}`
}
const timeBox = (props) => h('input', { type: 'text', inputmode: 'numeric', class: 'time', autocomplete: 'off', maxlength: 5, ...props })
/** The second press of a double click lands on whatever took the button's place. */
const single = (work) => (e) => { if (!(e?.detail > 1)) work(e) }
function once(work) {
  let busy = false
  return async (...args) => {
    if (busy) return
    busy = true
    try { await work(...args) } catch (e) { sayError(e) } finally { busy = false }
  }
}
const KEYS = ['id', 'data-subject', 'data-stat', 'data-next', 'data-k']
const keyOf = (el) => { const k = KEYS.find((name) => el?.getAttribute?.(name)); return k ? `[${k}="${CSS.escape(el.getAttribute(k))}"]` : null }
/** Puts `kids` in `el` without moving those already there: a box taken out and put back loses the cursor and the letters being composed. */
function refill(el, kids) {
  for (const old of [...el.children]) if (!kids.includes(old)) old.remove()
  let at = el.firstElementChild
  for (const kid of kids) kid === at ? at = at.nextElementSibling : el.insertBefore(kid, at)
}
function keepFocus(work) {
  const at = document.activeElement, key = keyOf(at)
  work()
  if (key && !at.isConnected) document.querySelector(key)?.focus({ preventScroll: true })
}
/** A named box with room for what is wrong with it. `tag` is `div` when the box is not one input. */
function field(label, control, { tag = 'label', more = null, cls = '' } = {}) {
  const note = h('span', { class: 'bad', role: 'alert', hidden: true })
  const el = h(tag, { class: 'field ' + cls }, h('span', { class: 'name' }, label), control, more, note)
  const bad = (key) => {
    note.hidden = !key
    note.textContent = key ? t(key) : ''
    const box = control.matches('input, select, textarea') ? control : control.querySelector('button, input')
    key ? box.setAttribute('aria-invalid', 'true') : box.removeAttribute('aria-invalid')
  }
  return { el, bad }
}
/** Marks the boxes of `fields` that `wrong` names and goes to the first. */
function showWrong(fields, wrong = [], focus = true) {
  for (const [name, f] of Object.entries(fields)) f.bad(wrong.find((w) => w.field === name)?.key)
  if (focus) Object.entries(fields).find(([name]) => wrong.some((w) => w.field === name))?.[1].el.querySelector('[aria-invalid]')?.focus()
}

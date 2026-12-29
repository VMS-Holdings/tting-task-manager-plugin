// What every part of the screen stands on: the app's messages, texts, money, days and elements.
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
const openUrl = (url) => post({ kind: 'open', url })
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

const catName = (id) => t('cat.' + id)

// ---------- money and days ----------
const placesOf = (cur) => cur === 'KRW' || cur === 'JPY' ? 0 : 2
const digits = (minor, cur, how) => new Intl.NumberFormat(lang, { minimumFractionDigits: placesOf(cur), maximumFractionDigits: placesOf(cur), ...how }).format(minor / 10 ** placesOf(cur))
/** An amount in the smallest unit of its currency. */
const money = (minor, cur = S.currency) => lang === 'ko' && cur === 'KRW' ? `${digits(minor, cur)}원` : digits(minor, cur, { style: 'currency', currency: cur })
/** For an input: the digits as they are written here, without the currency. */
const typed = (minor, cur) => minor == null ? '' : digits(minor, cur)
const currencyName = (cur) => { try { return new Intl.DisplayNames(lang, { type: 'currency' }).of(cur) } catch { return cur } }
const currencyOpts = () => S.currencies.map((c) => [c, `${currencyName(c)} (${c})`])
const percent = (n) => new Intl.NumberFormat(lang, { style: 'percent' }).format(n / 100)

const dateOf = (day) => { const [y, m, d = 1] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const dateText = (day, how) => new Intl.DateTimeFormat(lang, how).format(dateOf(day))
/** The year is written only when the day could be taken for one of another year. */
function dayText(day, weekday) {
  const far = Math.abs(dateOf(day) - dateOf(S.today)) > 330 * 864e5
  return dateText(day, { month: 'long', day: 'numeric', ...(far && { year: 'numeric' }), ...(weekday && { weekday: 'short' }) })
}
const inDays = (n) => n === 0 ? t('when.today') : t('when.in_days', { n })
const cycleText = (every, unit) => t('cycle.' + unit, { n: Number(every) })

/** Runs `work` a moment after the last ask, and drops an answer that comes too late. */
function later(work, use, ms = 150) {
  let timer, turn = 0
  return () => {
    clearTimeout(timer)
    const mine = ++turn
    timer = setTimeout(async () => {
      try { const r = await work(); if (mine === turn) use(r) } catch (e) { console.error(e) }
    }, ms)
  }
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
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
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
const tag = (text, cls = '') => h('span', { class: 'tag ' + cls }, text)
/** A line that opens and closes what is under it. */
const folder = (id, text, open, onclick) => h('button', { class: 'folder', type: 'button', id, 'aria-expanded': String(open), onclick }, svg(open ? 'down' : 'right', 15), text)
const put = (id, ...children) => byId(id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
/** What was just done, with ten seconds to take it back. */
const sayUndo = (text, undo) => say(text, { ms: 10000, act: [t('check.undo'), undo] })
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

/** How to find an element again once the screen is drawn anew. */
function spot(el) {
  if (!el || el === document.body) return null
  if (el.id) return '#' + CSS.escape(el.id)
  const data = [...el.attributes].filter((a) => a.name.startsWith('data-'))
  return data.length ? `.${el.classList[0]}${data.map((a) => `[${a.name}="${CSS.escape(a.value)}"]`).join('')}` : null
}

// The elements the parts of the screen share, the line at the bottom, and where the focus goes.

// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  up: '<path d="m18 15-6-6-6 6"/>',
  travel: '<path d="M17.8 19.2 16 11l3.5-3.5C21 6 21.5 4 21 3c-1-.5-3 0-4.5 1.5L13 8 4.8 6.2c-.5-.1-.9.1-1.1.5l-.3.5c-.2.5-.1 1 .3 1.3L9 12l-2 3H4l-1 1 3 2 2 3 1-1v-3l3-2 3.5 5.3c.3.4.8.5 1.3.3l.5-.2c.4-.3.6-.7.5-1.2z"/>',
  home: '<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  car: '<path d="M19 17h2c.6 0 1-.4 1-1v-3c0-.9-.7-1.7-1.5-1.9C18.7 10.6 16 10 16 10s-1.3-1.4-2.2-2.3c-.5-.4-1.1-.7-1.8-.7H5c-.6 0-1.1.4-1.4.9l-1.4 2.9A3.7 3.7 0 0 0 2 12v4c0 .6.4 1 1 1h2"/><circle cx="7" cy="17" r="2"/><path d="M9 17h6"/><circle cx="17" cy="17" r="2"/>',
  emergency: '<path d="M12 13v7a2 2 0 0 0 4 0"/><path d="M12 2v2"/><path d="M20.992 13a1 1 0 0 0 .97-1.274 10.284 10.284 0 0 0-19.923 0A1 1 0 0 0 3 13z"/>',
  event: '<path d="M12 7v14"/><path d="M20 11v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8"/><path d="M7.5 7a1 1 0 0 1 0-5A4.8 8 0 0 1 12 7a4.8 8 0 0 1 4.5-5 1 1 0 0 1 0 5"/><rect x="3" y="7" width="18" height="4" rx="1"/>',
  bill: '<path d="M13 16H8"/><path d="M14 8H8"/><path d="M16 12H8"/><path d="M4 3a1 1 0 0 1 1-1 1.3 1.3 0 0 1 .7.2l.933.6a1.3 1.3 0 0 0 1.4 0l.934-.6a1.3 1.3 0 0 1 1.4 0l.933.6a1.3 1.3 0 0 0 1.4 0l.933-.6a1.3 1.3 0 0 1 1.4 0l.934.6a1.3 1.3 0 0 0 1.4 0l.933-.6A1.3 1.3 0 0 1 19 2a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1 1.3 1.3 0 0 1-.7-.2l-.933-.6a1.3 1.3 0 0 0-1.4 0l-.934.6a1.3 1.3 0 0 1-1.4 0l-.933-.6a1.3 1.3 0 0 0-1.4 0l-.933.6a1.3 1.3 0 0 1-1.4 0l-.934-.6a1.3 1.3 0 0 0-1.4 0l-.933.6a1.3 1.3 0 0 1-.7.2 1 1 0 0 1-1-1z"/>',
  gadget: '<path d="M18 5a2 2 0 0 1 2 2v8.526a2 2 0 0 0 .212.897l1.068 2.127a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45l1.068-2.127A2 2 0 0 0 4 15.526V7a2 2 0 0 1 2-2z"/><path d="M20.054 15.987H3.946"/>',
  study: '<path d="M21.42 10.922a1 1 0 0 0-.019-1.838L12.83 5.18a2 2 0 0 0-1.66 0L2.6 9.08a1 1 0 0 0 0 1.832l8.57 3.908a2 2 0 0 0 1.66 0z"/><path d="M22 10v6"/><path d="M6 12.5V16a6 3 0 0 0 12 0v-3.5"/>',
  other: '<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="6"/><circle cx="12" cy="12" r="2"/>',
}
const KINDS = ['travel', 'home', 'car', 'emergency', 'event', 'bill', 'gadget', 'study', 'other']
const kindOpts = () => KINDS.map((k) => [k, t('kind.' + k)])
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

/** Runs `work` a moment after the last ask, and drops an answer that comes too late. */
function later(work, use, ms = 150) {
  let timer, turn = 0
  const ask = () => {
    clearTimeout(timer)
    const mine = ++turn
    timer = setTimeout(async () => {
      try { const r = await work(); if (mine === turn && r) use(r) } catch (e) { console.error(e) }
    }, ms)
  }
  ask.drop = () => { clearTimeout(timer); turn++ }
  return ask
}

/** `error.<key>`, with the amounts it speaks of behind it as JSON. */
function faultText(e) {
  const [, key, json] = /((?:error|bad)\.[a-z_]+)\s*(\{.*\})/s.exec(String(e?.message ?? e)) ?? []
  if (!key || typeof raw(key) !== 'string') return errorText(e)
  const vars = JSON.parse(json)
  for (const k of ['amount', 'held']) if (typeof vars[k] === 'number') vars[k] = money(vars[k])
  return t(key, vars)
}

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
/** What was just done, with ten seconds to take it back. */
const sayUndo = (text, { undo }) => say(text, { ms: 10000, act: [t('undo.do'), () => run(async () => { await call('undo', { token: undo }); say(t('undo.done')) })] })
const sayError = (e) => say(faultText(e), { error: true, ms: 6000 })

/** How to find an element again once the screen is drawn anew. */
function spot(el) {
  if (!el || el === document.body) return null
  if (el.id) return '#' + CSS.escape(el.id)
  const data = [...el.attributes].filter((a) => a.name.startsWith('data-'))
  return data.length ? `.${el.classList[0]}${data.map((a) => `[${a.name}="${CSS.escape(a.value)}"]`).join('')}` : null
}

const busy = new Set()
/** One thing at a time: a second press while the first is still being kept does nothing. */
async function once(key, work) {
  if (busy.has(key)) return
  busy.add(key)
  try { await work() } catch (e) { sayError(e) } finally { busy.delete(key) }
}

const shown = new Map()
/** How full a goal is. Drawn again with more in it, the ring fills up from where it was. */
function ring(key, full, size, inside) {
  const r = 20, round = 2 * Math.PI * r, from = shown.get(key) ?? full
  shown.set(key, full)
  const at = (p) => String(round * (1 - Math.min(p, 100) / 100))
  const el = h('span', { class: 'ring', 'aria-hidden': 'true', style: `width:${size}px;height:${size}px` })
  el.innerHTML = `<svg viewBox="0 0 46 46" width="${size}" height="${size}"><circle class="rail" cx="23" cy="23" r="${r}"/><circle class="run" cx="23" cy="23" r="${r}" stroke-dasharray="${round}" stroke-dashoffset="${at(from)}"/></svg>`
  const run = el.querySelector('.run')
  run.classList.toggle('none', !full && !from)
  if (from !== full) requestAnimationFrame(() => requestAnimationFrame(() => run.setAttribute('stroke-dashoffset', at(full))))
  el.append(inside)
  return el
}

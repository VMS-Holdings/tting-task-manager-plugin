// The pieces the screens are made of: buttons, notices, windows over the page and files.
/** What is saved, as `state` told it. */
let S = null
/** What only the screen knows. */
const U = { tab: 'reports', active: true }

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

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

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

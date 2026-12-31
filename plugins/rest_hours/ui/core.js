// What every part of the screen stands on: the app's messages, texts, elements, and the windows over the page.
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
/** The app saves the file and says so itself. A preview has nobody to answer, so waiting ends by itself. */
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
// Drawn for this plugin on a 24 grid.
const ICONS = {
  plus: '<path d="M4.5 12h15M12 4.5v15"/>',
  x: '<path d="m6 6 12 12M18 6 6 18"/>',
  left: '<path d="M14.5 5.5 8 12l6.5 6.5"/>',
  right: '<path d="M9.5 5.5 16 12l-6.5 6.5"/>',
  down: '<path d="M5.5 9.5 12 16l6.5-6.5"/>',
  up: '<path d="M5.5 14.5 12 8l6.5 6.5"/>',
  check: '<path d="m4.5 12.5 5 5 10-11"/>',
  undo: '<path d="M4 9.5h10.5a5 5 0 0 1 0 10H8"/><path d="M8 5 3.5 9.5 8 14"/>',
  empty: '<rect x="4" y="5" width="16" height="15" rx="2"/><path d="M4 9.5h16M9.5 13l5 4.5m0-4.5-5 4.5"/>',
  file: '<path d="M12 15.5V4M7.5 8 12 3.5 16.5 8"/><path d="M4 15v4.5h16V15"/>',
  save: '<path d="M12 3.5V15M7.5 10.5 12 15l4.5-4.5"/><path d="M4 16v4h16v-4"/>',
  pen: '<path d="m4 20 1-4.5L16.5 4 20 7.5 8.5 19 4 20Z"/><path d="m14 6.5 3.5 3.5"/>',
  spark: '<path d="M11 3.5c.8 4.6 2.4 6.2 7 7-4.6.8-6.2 2.4-7 7-.8-4.6-2.4-6.2-7-7 4.6-.8 6.2-2.4 7-7Z"/><path d="M18.5 16v4.5M16.3 18.2h4.4"/>',
  play: '<path d="M8 5.5v13l10.5-6.5L8 5.5Z" fill="currentColor"/>',
  stop: '<rect x="7" y="7" width="10" height="10" rx="1.5" fill="currentColor"/>',
  redo: '<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3"/><path d="M19.5 3.5v4.7h-4.7"/>',
  trash: '<path d="M4.5 7h15M9 7V4.5h6V7M6.5 7l1 12.5h9l1-12.5M10.3 10.5v5.5m3.4-5.5v5.5"/>',
  find: '<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5"/>',
  warn: '<path d="M12 4 21 19.5H3L12 4Z"/><path d="M12 10v4.5m0 2.3v.2"/>',
  book: '<path d="M5 4.5h14v15H5z"/><path d="M5 9h14M9.5 9v10.5"/>',
  copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2"/><path d="M15.5 8.5v-4h-11v11h4"/>',
  clock: '<circle cx="12" cy="12" r="8"/><path d="M12 7.5V12l3 2"/>',
  people: '<circle cx="9" cy="8.5" r="3.2"/><path d="M3 19c.4-3.6 2.6-5.4 6-5.4s5.6 1.8 6 5.4M15.5 5.6a3.2 3.2 0 0 1 0 5.8M17.4 14.2c2 .7 3.200 2.300 3.600 4.800"/>',
  anchor: '<circle cx="12" cy="5" r="2.2"/><path d="M12 7.200V20.500M8 10.500h8M4 13.500c.4 4.500 3.400 7 8 7s7.600-2.500 8-7M4 13.500l-1.500 2.500M4 13.500l2.700 1.500M20 13.500l1.500 2.500M20 13.500 17.300 15"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label, group]) => group ? h('optgroup', { label: v }, group.map(([v, label]) => h('option', { value: v }, label))) : h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
// ---------- drawing again ----------
// A redraw replaces what is there. Focus, typed text and scrolling stay where they are, and nothing is replaced
// under a hand that is painting or in the middle of a composed letter: the newest drawing waits until it is done.
const FOCUSABLE = 'button, input, select, textarea, [tabindex]'
const waitingDraws = new Map()
let composing = false
// `typing`: text in a field that no change event has told yet.
document.addEventListener('input', (e) => { e.target.typing = true }, true)
document.addEventListener('change', (e) => { e.target.typing = false }, true)
document.addEventListener('compositionstart', () => { composing = true })
document.addEventListener('compositionend', () => { composing = false; setTimeout(flushDraws) })
const painting = (node = document) => [...node.querySelectorAll('.bar')].some((b) => b.busy?.())
const inHand = (node) => painting(node) || (composing && node.contains(document.activeElement))
const flushDraws = () => { for (const [node, kids] of [...waitingDraws]) if (!inHand(node)) swap(node, ...kids) }
/** The same control in the next drawing: by id, by `data-key`, or by its label and place among its like. */
function nameOf(el) {
  if (el.id) return `#${el.id}`
  const group = el.closest('[data-crew], [data-date], [data-rule], [data-row]')
  const where = group && group !== el ? Object.values(group.dataset).join('|') : ''
  return `${where}/${el.tagName}/${el.dataset.key ?? el.dataset.date ?? el.getAttribute('aria-label') ?? el.textContent}`
}
function swap(node, ...children) {
  const kids = children.flat(Infinity).filter((c) => c != null && c !== false)
  waitingDraws.delete(node)
  if (inHand(node)) return waitingDraws.set(node, kids)
  const old = document.activeElement !== node && node.contains(document.activeElement) ? document.activeElement : null
  const name = old && nameOf(old)
  const nth = old && [...node.querySelectorAll(FOCUSABLE)].filter((x) => nameOf(x) === name).indexOf(old)
  const scrolled = [...node.querySelectorAll('[data-scroll]')].map((x) => [x.dataset.scroll, x.scrollLeft, x.scrollTop])
  const caret = old && /^(text|)$/.test(old.type ?? '-') ? [old.selectionStart, old.selectionEnd] : null
  if (old) old.gone = true
  node.replaceChildren(...kids)
  for (const [key, x, y] of scrolled) { const el = node.querySelector(`[data-scroll="${key}"]`); if (el) { el.scrollLeft = x; el.scrollTop = y } }
  if (!old) return
  const next = old.isConnected ? old : [...node.querySelectorAll(FOCUSABLE)].filter((x) => nameOf(x) === name)[nth]
  if (!next || next.disabled) return
  if (next !== old && old.typing && next.matches('input:not([type=checkbox], [type=radio], [type=file]), textarea')) keepTyping(old, next)
  next.gone = false
  next.focus({ preventScroll: true })
  if (caret && caret[0] != null && next.setSelectionRange) next.setSelectionRange(...caret)
}
/** Text typed and not yet told by a change event moves to the new field, which tells it when it is left. */
function keepTyping(old, next) {
  next.value = old.value
  next.typing = true
  next.addEventListener('blur', () => { if (next.typing && !next.gone) next.dispatchEvent(new Event('change', { bubbles: true })) }, { once: true })
}
const put = (id, ...children) => swap(byId(id), ...children)

/** Arrows, Home and End move along any row of tabs. */
document.addEventListener('keydown', (e) => {
  const tab = e.target.closest?.('[role=tab]')
  if (!tab || e.defaultPrevented || e.altKey || e.metaKey || e.ctrlKey) return
  const all = [...tab.closest('[role=tablist]').querySelectorAll('[role=tab]')]
  const i = all.indexOf(tab)
  const to = { ArrowLeft: i - 1, ArrowRight: i + 1, Home: 0, End: all.length - 1 }[e.key]
  if (to == null) return
  e.preventDefault()
  const next = all[(to + all.length) % all.length]
  next.focus()
  next.click()
})

// ---------- a list of ticks behind a button ----------
let openMenu = null
/**
 * Several of a list. { id, label(the button's words), title, options: [[value, words]], chosen: [value], onchange(chosen) }
 * It stays open while the page is drawn again after each tick.
 */
function menuPick({ id, label, title, options, chosen, onchange }) {
  const open = openMenu === id
  const show = (on) => { openMenu = on ? id : null; list.hidden = !on; button.setAttribute('aria-expanded', String(on)); if (on) list.querySelector('input')?.focus() }
  const button = h('button', { class: 'btn', type: 'button', id, 'aria-haspopup': 'true', 'aria-expanded': String(open), 'aria-label': `${title}: ${label}`, onclick: () => show(openMenu !== id) }, label, svg('down', 13))
  const list = h('div', { class: 'menu-list', role: 'group', 'aria-label': title, 'data-scroll': `menu-${id}` }, options.map(([value, words]) => h('label', { class: 'tick' },
    h('input', { type: 'checkbox', checked: chosen.includes(value), 'data-key': `${id}-${value}`, onchange: (e) => onchange(e.target.checked ? [...chosen, value] : chosen.filter((x) => x !== value)) }), words)))
  list.hidden = !open
  return h('div', { class: 'menu', 'data-menu': id, onkeydown: (e) => {
    if (openMenu !== id) return
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); show(false); return button.focus() }
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!step) return
    e.preventDefault()
    const boxes = [...list.querySelectorAll('input')]
    boxes[(boxes.indexOf(document.activeElement) + step + boxes.length) % boxes.length].focus()
  } }, button, list)
}
document.addEventListener('pointerdown', (e) => {
  if (!openMenu || e.target.closest?.(`[data-menu="${openMenu}"]`)) return
  const box = document.querySelector(`[data-menu="${openMenu}"]`)
  openMenu = null
  if (!box) return
  box.querySelector('.menu-list').hidden = true
  box.querySelector('button').setAttribute('aria-expanded', 'false')
})

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- over the page ----------
const layers = []
/**
 * One layer over the page. `leave()` false keeps it open. Focus goes in, stays in, and comes back.
 * When the language changes, `title`, `body` and `foot` that are functions are asked again, and then `again` is called.
 */
function openLayer(kind, { id, title, body, foot, leave, again, wide = false }) {
  const said = (x) => typeof x === 'function' ? x() : x
  const back = document.activeElement === document.body ? null : document.activeElement
  const backName = back && nameOf(back)
  const head = h('h2', { id: `${id}-title` }, said(title)), shut = icoBtn('x', t('common.close'), () => layer.close(), { class: 'icon layer-x' })
  const box = h('section', { class: `${kind}${wide ? ' wide' : ''}`, id, role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': `${id}-title`, tabindex: '-1' },
    h('header', {}, head, h('span', { class: 'gap' }), shut),
    h('div', { class: 'layer-body' }, said(body)), foot && h('footer', {}, said(foot)))
  const shade = h('div', { class: `shade ${kind}-shade`, onpointerdown: (e) => { if (e.target === shade) layer.close() } }, box)
  const layer = {
    id, box,
    body: (...x) => swap(box.querySelector('.layer-body'), ...x),
    foot: (...x) => { let f = box.querySelector(':scope > footer'); if (!f) box.append(f = h('footer')); swap(f, ...x) },
    title: (x) => { head.textContent = x },
    again() {
      for (const a of ['title', 'aria-label']) shut.setAttribute(a, t('common.close'))
      if (typeof title === 'function') layer.title(title())
      if (typeof body === 'function') layer.body(body())
      if (typeof foot === 'function') layer.foot(foot())
      again?.()
    },
    get open() { return layers.includes(layer) },
    /** Closes without asking. */
    drop() { const i = layers.indexOf(layer); if (i < 0) return; layers.splice(i, 1); shade.remove(); const to = back?.isConnected ? back : back && [...document.querySelectorAll(FOCUSABLE)].find((x) => nameOf(x) === backName); to?.focus({ preventScroll: true }) },
    async close() { if (layer.asking) return; layer.asking = true; try { if (!leave || await leave()) layer.drop() } finally { layer.asking = false } },
  }
  layers.push(layer)
  document.body.append(shade)
  box.focus()
  return layer
}
/** A window in the middle: { id, title, body, foot, leave, wide } */
const openModal = (o) => openLayer('modal', o)
/** A column from the right. */
const openDrawer = (o) => openLayer('drawer', o)
document.addEventListener('keydown', (e) => {
  const top = layers.at(-1)
  if (!top || e.defaultPrevented) return
  if (e.key === 'Escape' && !e.isComposing) { e.preventDefault(); top.close() }
  if (e.key !== 'Tab') return
  const all = [...top.box.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.tabIndex >= 0 && x.offsetParent)
  if (!all.length) return
  const edge = e.shiftKey ? all[0] : all.at(-1)
  if (document.activeElement === edge || !top.box.contains(document.activeElement)) { e.preventDefault(); (e.shiftKey ? all.at(-1) : all[0]).focus() }
})

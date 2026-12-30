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
/** The app puts a file of the plugin's data folder in Downloads. A preview has nobody to answer, so waiting ends by itself. */
const saveFile = (file) => Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(() => r({ name: file.split('/').pop() }), 6000))])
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
const comma = (n) => new Intl.NumberFormat(lang, { maximumFractionDigits: 4 }).format(n)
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
  const key = /\b(error|bad)\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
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
    else if (k === 'checked' || k === 'disabled' || k === 'readOnly' || k === 'indeterminate') node[k] = !!v
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c instanceof Node ? c : String(c))
  return node
}
// ---------- numbers and times ----------
// Languages that write 1.234,5 rather than 1,234.5.
const commaDecimal = () => /^(es|fr|pt)/.test(lang)
/** A quantity or a price as text for an input: no grouping, the decimal mark of the language. */
const plain = (n) => (n == null ? '' : commaDecimal() ? String(n).replace('.', ',') : String(n))
/** What a person typed as a number, or null. `digits` after the decimal mark at most. */
function parseNum(text, { digits = 4, max = 999999999, minus = false } = {}) {
  let s = String(text ?? '').replace(/[\s\u00a0\u202f]/g, '')
  const [group, mark] = commaDecimal() ? ['.', ','] : [',', '.']
  if (new RegExp(`^-?\\d{1,3}(\\${group}\\d{3})+(\\${mark}\\d+)?$`).test(s)) s = s.replaceAll(group, '')
  if (mark === ',') s = s.replace(',', '.')
  if (!/^-?\d+(\.\d+)?$/.test(s)) return null
  const n = Number(s)
  if ((s.split('.')[1] ?? '').length > digits || Math.abs(n) > max || (n < 0 && !minus)) return null
  return n
}
/** The key of what is wrong with a number that was refused: too large, or else `key`. */
const numFault = (text, key) => (parseNum(text, { digits: 99, max: Infinity }) > 999999999 ? 'bad.too_big' : key)
/** Adds quantities without the errors of floating point. */
const sum = (list) => list.reduce((a, n) => a + Math.round((n || 0) * 10000), 0) / 10000
const minus = (a, b) => sum([a, -(b || 0)])
/** +5, −3, 0 */
const signed = (n) => (n > 0 ? '+' : n < 0 ? '−' : '') + comma(Math.abs(n))
const DAY = 86400000
const two = (n) => String(n).padStart(2, '0')
const ymd = (at) => { const d = new Date(at); return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}` }
const hm = (at) => { const d = new Date(at); return `${two(d.getHours())}:${two(d.getMinutes())}` }
const stamp = (at) => `${ymd(at)} ${hm(at)}`
const dayStart = (at) => new Date(at).setHours(0, 0, 0, 0)
const addDays = (at, n) => { const d = new Date(at); d.setDate(d.getDate() + n); return d.getTime() }

// ---------- icons: drawn for this plugin on a 24 grid ----------
const ICONS = {
  box: '<path d="M4 9h16v10a1.500 1.500 0 0 1-1.500 1.500h-13A1.500 1.500 0 0 1 4 19z"/><path d="M4 9l2-5h12l2 5M9.500 13h5"/>',
  in: '<path d="M12 4v11M7.500 10.500 12 15l4.500-4.500M4.500 19.500h15"/>',
  out: '<path d="M12 15V4M7.500 8.500 12 4l4.500 4.500M4.500 19.500h15"/>',
  adjust: '<path d="M8 19V5M4.500 8.500 8 5l3.500 3.500M16 5v14M12.500 15.500 16 19l3.500-3.500"/>',
  history: '<path d="M4.500 12a7.500 7.500 0 1 0 2.300-5.400L4.500 9M4.500 4.500V9H9M12 8v4.500l3 1.700"/>',
  bell: '<path d="M6.500 16.500V11a5.500 5.500 0 0 1 11 0v5.500l1.500 1.500H5zM10 20.500h4"/>',
  chart: '<path d="M4.500 4.500v15h15M9 16v-5M13 16V8M17 16v-3"/>',
  data: '<rect x="4.500" y="4" width="15" height="16" rx="2"/><path d="M4.500 9.300h15M4.500 14.700h15M8 6.700h.01M8 12h.01M8 17.300h.01"/>',
  plus: '<path d="M12 5v14M5 12h14"/>', minus: '<path d="M5 12h14"/>',
  x: '<path d="M6.500 6.500l11 11M17.500 6.500l-11 11"/>',
  check: '<path d="M5 12.500l4.500 4.500L19 7.500"/>',
  left: '<path d="M14.500 6l-6 6 6 6"/>', right: '<path d="M9.500 6l6 6-6 6"/>',
  down: '<path d="M6 9.500l6 6 6-6"/>', up: '<path d="M6 14.500l6-6 6 6"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="M15.500 15.500 20 20"/>',
  sort: '<path d="M8 5v14M4.500 15.500 8 19l3.500-3.500M14 7h6M14 12h4.500M14 17h3"/>',
  more: '<path d="M6 12h.01M12 12h.01M18 12h.01" stroke-width="2.800"/>',
  edit: '<path d="M5 19l1-4L16 5l3 3L9 18zM14 7l3 3"/>',
  trash: '<path d="M5 7h14M9.500 7V4.500h5V7M7 7l.8 12.500h8.400L17 7M10.300 11v5M13.700 11v5"/>',
  calendar: '<rect x="4.500" y="6" width="15" height="13.500" rx="2"/><path d="M4.500 10.500h15M8.500 3.500V7M15.500 3.500V7"/>',
  list: '<path d="M9 6.500h10.500M9 12h10.500M9 17.500h10.500M4.800 6.500h.01M4.800 12h.01M4.800 17.500h.01" />',
  sheet: '<rect x="4.500" y="4.500" width="15" height="15" rx="2"/><path d="M4.500 9.500h15M4.500 14.500h15M10 9.500v10"/>',
  scan: '<path d="M4 8V5.500A1.500 1.500 0 0 1 5.500 4H8M16 4h2.500A1.500 1.500 0 0 1 20 5.500V8M20 16v2.500a1.500 1.500 0 0 1-1.500 1.500H16M8 20H5.500A1.500 1.500 0 0 1 4 18.500V16M8 9v6M11 9v6M13.500 9v6M16 9v6"/>',
  spark: '<path d="M11 4.500c.7 4.300 2.200 5.800 6.500 6.500-4.300.7-5.800 2.200-6.500 6.500-.7-4.300-2.200-5.800-6.500-6.500 4.300-.7 5.800-2.200 6.500-6.500zM18.500 15.500c.3 1.700.8 2.200 2.500 2.500-1.700.3-2.200.8-2.500 2.500-.3-1.700-.8-2.200-2.500-2.500 1.700-.3 2.200-.8 2.500-2.500z"/>',
  clip: '<path d="M18.500 11.500l-6.700 6.700a4 4 0 0 1-5.700-5.700l7-7a2.700 2.700 0 0 1 3.800 3.800l-6.900 6.900a1.300 1.300 0 0 1-1.900-1.900l6.200-6.200"/>',
  info: '<circle cx="12" cy="12" r="8"/><path d="M12 11v5M12 8h.01"/>',
  level: '<path d="M4.500 12h15M12 3.500v5M9.500 6 12 8.500 14.500 6M12 20.500v-5M9.500 18l2.500-2.500 2.500 2.500"/>',
  download: '<path d="M12 4v11M7.500 10.500 12 15l4.500-4.500M4.500 16v3.500h15V16"/>',
  upload: '<path d="M12 15V4M7.500 8.500 12 4l4.500 4.500M4.500 16v3.500h15V16"/>',
  grip: '<path d="M9 6h.01M9 12h.01M9 18h.01M15 6h.01M15 12h.01M15 18h.01" stroke-width="2.500"/>',
  filter: '<path d="M4.500 6h15M7.500 12h9M10.500 18h3"/>',
  columns: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M9.300 5v14M14.700 5v14"/>',
  user: '<circle cx="12" cy="8.500" r="3.500"/><path d="M5 19.500c.7-4 3.300-5.500 7-5.500s6.300 1.500 7 5.500"/>',
  tag: '<path d="M4.500 12.500v-8h8l7 7-8 8zM8.500 8.500h.01"/>',
  ask: '<path d="M8.500 9a3.500 3.500 0 1 1 5 3.200c-1 .5-1.500 1.100-1.500 2.300M12 18h.01" stroke-width="2.300"/>',
  risk: '<path d="M12 6.500v7M12 17.500h.01" stroke-width="2.500"/>',
  undo: '<path d="M8.500 5 4.500 9l4 4M4.500 9H14a5 5 0 0 1 0 10h-4"/>',
  photo: '<rect x="4" y="5" width="16" height="14" rx="2"/><circle cx="9" cy="10" r="1.500"/><path d="M4.500 17l5-4.500 3 2.500 3-3 4 4"/>',
}
/** Kinds of a record: which icon stands for it. The color comes from the class of the same name. */
const KINDS = ['in', 'out', 'adjust']
function svg(name, size = 18, weight = 1.7) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${weight}" stroke-linecap="round" stroke-linejoin="round">${ICONS[name] ?? ''}</svg>`
  return span
}
const kindIcon = (kind, off = false) => h('span', { class: `kind ${off ? 'off' : kind}` }, svg(kind, 18, 2))
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `icon` before the words; `cls`: main, risk, text, small, ai. */
const btn = (text, onclick, { icon, cls = '', ...extra } = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, icon && svg(icon, 17), text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, { cls = '', size = 18, ...extra } = {}) => h('button', { class: 'icon ' + cls, type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon, size))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
const checkbox = (label, checked, onchange, extra = {}) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked, onchange: (e) => onchange(e.target.checked), ...extra }), label)
const put = (id, ...children) => (typeof id === 'string' ? byId(id) : id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- menus: one at a time, above everything ----------
let popped = null
function closePop() { popped?.end?.(); popped?.box.remove(); popped = null }
/** Puts `box` under `anchor`, or above it when there is no room below. */
function pop(anchor, box, { width, end, right = false } = {}) {
  closePop()
  document.body.append(box)
  const a = anchor.getBoundingClientRect()
  if (width) box.style.width = `${width === 'same' ? a.width : width}px`
  const place = () => {
    const at = anchor.getBoundingClientRect()
    box.style.maxHeight = ''
    const b = box.getBoundingClientRect()
    const under = innerHeight - at.bottom - 12, over = at.top - 12
    const down = b.height <= under || under >= over
    if (b.height > (down ? under : over)) box.style.maxHeight = `${down ? under : over}px`
    const tall = Math.min(b.height, down ? under : over)
    const left = right ? at.right - b.width : at.left
    box.style.left = `${Math.max(8, Math.min(left, innerWidth - b.width - 8))}px`
    box.style.top = `${down ? at.bottom + 4 : at.top - 4 - tall}px`
  }
  place()
  popped = { box, anchor, end, place }
  return box
}
addEventListener('pointerdown', (e) => { if (popped && !popped.box.contains(e.target) && !popped.anchor.contains(e.target)) closePop() }, true)
addEventListener('resize', closePop)
/** Up, down and Enter move through the buttons of a list. */
function arrows(e, list) {
  const all = [...list.querySelectorAll('button:not(:disabled), input[type=checkbox]')]
  if (!all.length || !['ArrowDown', 'ArrowUp'].includes(e.key)) return false
  e.preventDefault()
  const at = all.indexOf(document.activeElement)
  all[(at + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length].focus()
  return true
}
/** items: [{ text, icon, run, risk, off, on }], '-' for a line. */
function menu(anchor, items, { right = false } = {}) {
  if (popped?.anchor === anchor) return closePop()
  const box = h('div', { class: 'menu', role: 'menu', onkeydown: (e) => arrows(e, box) }, items.filter(Boolean).map((m) => (m === '-' ? h('hr')
    : h('button', { type: 'button', role: 'menuitem', class: m.risk ? 'risk' : '', disabled: m.off, onclick: () => { closePop(); m.run() } }, m.icon && svg(m.icon, 17), h('span', { class: 'gap' }, m.text), m.on && svg('check', 16)))))
  pop(anchor, box, { right, end: () => anchor.setAttribute('aria-expanded', 'false') })
  anchor.setAttribute('aria-expanded', 'true')
  box.querySelector('button:not(:disabled)')?.focus({ preventScroll: true })
}

// ---------- windows on top ----------
const dialogs = []
/**
 * Opens a window. `body` and `foot` are elements or lists. `cls`: '' 470, mid 640, big2 870, max 940, ask for a question.
 * `keep()` is asked before Esc, × or the veil close it: false keeps it open. Gives { box, body, foot, close, draw }.
 */
function dialog({ title, cls = '', body = [], foot = null, keep = null, onclose = null, focus = null }) {
  closePop()
  const back = document.activeElement
  const inside = h('div', { class: 'in' }), below = h('footer')
  const box = h('section', { class: 'dlg ' + cls, role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: '-1' },
    title && cls !== 'ask' && h('header', {}, h('h2', {}, title), icoBtn('x', t('act.close'), () => d.leave())), inside, below)
  const veil = h('div', { class: 'veil' }, box)
  veil.addEventListener('pointerdown', (e) => { if (e.target === veil) { e.preventDefault(); d.leave() } })
  const d = {
    box, body: inside, foot: below, back,
    draw(b, f) { put(inside, b); if (f !== undefined) { put(below, f ?? []); below.hidden = !f } },
    async leave() { if (d.asking) return; d.asking = true; try { if (!keep || (await keep()) !== false) d.close() } finally { d.asking = false } },
    close() {
      const at = dialogs.indexOf(d)
      if (at < 0) return
      dialogs.splice(at, 1)
      closePop()
      veil.remove()
      onclose?.()
      if (back?.isConnected) back.focus?.({ preventScroll: true })
    },
  }
  d.draw(body, foot)
  document.body.append(veil)
  dialogs.push(d)
  ;(focus && box.querySelector(focus) || box.querySelector('.in input:not([type=file]):not(:disabled), .in textarea, footer .main') || box).focus({ preventScroll: true })
  return d
}
/**
 * A window with one question and up to three answers: [{ text, value, cls }]. `mark`: risk, ask, or check for what is done.
 * Gives the value, or null when it is closed. */
function choose({ title, body = null, answers, mark = 'risk' }) {
  return new Promise((done) => {
    let value = null
    const d = dialog({ title, cls: 'ask', onclose: () => done(value),
      body: [h('span', { class: `badge ${mark}` }, svg(mark, 26, 2)), h('h2', {}, title), body && h('p', {}, body)],
      foot: answers.map((a) => btn(a.text, () => { value = a.value; d.close() }, { cls: a.cls ?? '' })) })
  })
}
addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !e.isComposing) {
    if (popped) { const { anchor } = popped; closePop(); anchor.focus?.({ preventScroll: true }); e.stopPropagation() } else if (dialogs.length) { e.stopPropagation(); dialogs.at(-1).leave() }
  }
  if (e.key !== 'Tab' || !dialogs.length || popped) return
  const all = [...dialogs.at(-1).box.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
  const first = all[0], last = all.at(-1)
  if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus() } else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus() }
})

// ---------- files ----------
/** Has the plugin make a file (`make` answers { file, name }), puts it in Downloads and says so. */
async function keepFile(make) {
  say(t('file.saving'), { ms: 20000 })
  try { const { file } = await make(); say(t('file.saved', { name: (await saveFile(file)).name }), { ms: 6000 }) } catch (e) { sayError(e) }
}
const readFile = (f) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve({ name: f.name, mime: f.type, size: f.size, b64: String(r.result).split(',')[1] ?? '' })
  r.onerror = () => reject(new Error('error.file_read'))
  r.readAsDataURL(f)
})
/** Lets a person pick files. */
function pickFiles(use, { accept = '', many = false } = {}) {
  const input = h('input', { type: 'file', accept, multiple: many, hidden: true, onchange: () => { const all = [...input.files]; input.remove(); if (all.length) use(all) } })
  document.body.append(input)
  input.click()
}
/** Makes `node` take files dropped on it. */
function dropFiles(node, use) {
  const over = (on) => (e) => { if (![...(e.dataTransfer?.types ?? [])].includes('Files')) return; e.preventDefault(); node.classList.toggle('drop', on) }
  node.addEventListener('dragover', over(true))
  node.addEventListener('dragleave', over(false))
  node.addEventListener('drop', (e) => { over(false)(e); if (e.dataTransfer.files.length) use([...e.dataTransfer.files]) })
  return node
}
/** A picture made small enough to keep: a JPEG at most 480 pixels wide or high. */
async function shrink(file) {
  if (!file.type.startsWith('image/')) throw new Error('bad.photo_kind')
  if (file.size > 3 * 1024 * 1024) throw new Error('bad.photo_size')
  const url = URL.createObjectURL(file)
  try {
    const img = await new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => no(new Error('bad.photo_kind')); i.src = url })
    const k = Math.min(1, 480 / Math.max(img.naturalWidth, img.naturalHeight))
    const c = h('canvas', { width: Math.max(1, Math.round(img.naturalWidth * k)), height: Math.max(1, Math.round(img.naturalHeight * k)) })
    const pen = c.getContext('2d')
    pen.fillStyle = '#fff'
    pen.fillRect(0, 0, c.width, c.height)
    pen.drawImage(img, 0, 0, c.width, c.height)
    return c.toDataURL('image/jpeg', 0.85)
  } finally { URL.revokeObjectURL(url) }
}

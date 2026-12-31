// The pieces every page is put together from: buttons and fields, menus, windows and files.
/** Replaces what is inside an element, given itself or by its id. */
const refill = (to, ...children) => (typeof to === 'string' ? byId(to) : to).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))
/** Marks a tick box that stands for some of its rows. */
const partly = (box, on) => Object.assign(box, { indeterminate: on })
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

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => refill('say')
  refill('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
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
    : h('button', { type: 'button', role: m.on == null ? 'menuitem' : 'menuitemradio', 'aria-checked': m.on, class: m.risk ? 'risk' : '', disabled: m.off, onclick: () => { closePop(); m.run() } }, m.icon && svg(m.icon, 17), h('span', { class: 'gap' }, m.text), m.on && svg('check', 16)))))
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
    draw(b, f) { refill(inside, b); if (f !== undefined) { refill(below, f ?? []); below.hidden = !f } },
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
/** The app puts a file of the plugin's data folder in Downloads. A preview has nobody to answer, so waiting ends by itself. */
const saveFile = (file) => Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(() => r({ name: file.split('/').pop() }), 6000))])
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

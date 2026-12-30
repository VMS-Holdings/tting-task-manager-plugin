// What every part of the screen stands on: the app's messages, texts and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
const byId = (id) => document.getElementById(id)
Map.groupBy ??= (list, key) => list.reduce((m, x) => { const k = key(x); m.has(k) ? m.get(k).push(x) : m.set(k, [x]); return m }, new Map())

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
const late = (ms, value) => new Promise((resolve) => setTimeout(resolve, ms, value))
/** The file is in the plugin's data folder. The app puts it in the person's downloads; outside the app nobody answers. */
const saveFile = (file) => Promise.race([request('save_file', { file }), late(6000, null)])
const base64 = (file) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve(String(r.result).split(',')[1] ?? '')
  r.onerror = () => reject(new Error('error.file'))
  r.readAsDataURL(file)
})
/** Copies picked files into the plugin's data folder: `[{ path, name, size }]`. Without the app's answer the plugin takes the bytes itself. */
async function takeFiles(files) {
  const list = [...files].slice(0, 20)
  if (list.some((f) => f.size > 25 * 1024 * 1024)) throw new Error('bad.file_big')
  const kept = await Promise.race([request('import_files', { files: list }), late(list.reduce((n, f) => n + f.size, 0) / 5000 + 2500, null)])
  if (kept) return kept.items ?? []
  const out = []
  for (const f of list) out.push(await call('files.put', { name: f.name, data: await base64(f) }))
  return out
}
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
    else if (k === 'value') { node.value = v; node.drawn = node.value }
    else if (k === 'checked' || k === 'disabled' || k === 'readOnly' || k === 'indeterminate') node[k] = !!v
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
  up: '<path d="m18 15-6-6-6 6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  more: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
  file: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>',
  upload: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  download: '<path d="M12 15V3"/><path d="m7 10 5 5 5-5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
  bell: '<path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/>',
  gear: '<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>',
  scan: '<path d="M3 7V5a2 2 0 0 1 2-2h2"/><path d="M17 3h2a2 2 0 0 1 2 2v2"/><path d="M21 17v2a2 2 0 0 1-2 2h-2"/><path d="M7 21H5a2 2 0 0 1-2-2v-2"/><path d="M7 8h10"/><path d="M7 12h10"/><path d="M7 16h6"/>',
  anchor: '<path d="M12 22V8"/><path d="M5 12H2a10 10 0 0 0 20 0h-3"/><circle cx="12" cy="5" r="3"/>',
  turn: '<path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><path d="M16 16h5v5"/>',
  building: '<path d="M6 22V4a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v18Z"/><path d="M6 12H4a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h2"/><path d="M18 9h2a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-2"/><path d="M10 6h4"/><path d="M10 10h4"/><path d="M10 14h4"/><path d="M10 18h4"/>',
  calendar: '<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  pen: '<path d="M21.17 6.81a1 1 0 0 0-3.98-3.98L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z"/>',
  trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  warn: '<path d="M12 9v4"/><path d="M12 17h.01"/><circle cx="12" cy="12" r="10"/>',
  link: '<path d="M9 17H7A5 5 0 0 1 7 7h2"/><path d="M15 7h2a5 5 0 1 1 0 10h-2"/><path d="M8 12h8"/>',
  spark: '<path d="M12 3l1.9 5.8a2 2 0 0 0 1.3 1.3L21 12l-5.8 1.9a2 2 0 0 0-1.3 1.3L12 21l-1.9-5.8a2 2 0 0 0-1.3-1.3L3 12l5.8-1.9a2 2 0 0 0 1.3-1.3Z"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { type: 'button', 'aria-label': label, title: label, onclick, ...extra, class: `icon ${extra.class ?? ''}` }, svg(icon))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}

// ---------- drawing again ----------
/** The key that ends a Korean or Japanese word is not for us. */
const composing = (e) => e.isComposing || e.keyCode === 229
const CONTROLS = 'input, textarea, select, button, summary, [tabindex="0"]'
const nameOf = (x) => x.dataset.key ?? (x.id || `${x.tagName} ${x.getAttribute('aria-label') ?? x.getAttribute('placeholder') ?? x.textContent}`)
/** Where a control stands, in words that still find it after its part of the screen is drawn again. */
function placeOf(root, el) {
  const name = nameOf(el)
  return { name, nth: [...root.querySelectorAll(CONTROLS)].filter((x) => nameOf(x) === name).indexOf(el) }
}
const atPlace = (root, { name, nth }) => { const all = [...root.querySelectorAll(CONTROLS)].filter((x) => nameOf(x) === name); return all[nth] ?? all[0] }

// A button drawn again between press and release never gets its click, so drawing waits for the release.
let pressed = null, lastPressed = null
const waitingDraws = new Map()
const released = () => setTimeout(() => { pressed = null; for (const [root, kids] of [...waitingDraws]) redraw(root, ...kids) })
addEventListener('pointerdown', (e) => { pressed = e.target; lastPressed = e.target.closest?.(CONTROLS) }, true)
addEventListener('click', () => { pressed = null }, true)
for (const k of ['pointerup', 'pointercancel', 'blur']) addEventListener(k, (e) => { if (k !== 'blur' || e.target === window) released() }, true)

/** Puts new children into `root`. The box being written in stays the same element, with its caret and the letters typed so far. */
function redraw(root, ...children) {
  const kids = children.flat(Infinity).filter((c) => c != null && c !== false)
  if (pressed && root.contains(pressed)) return void waitingDraws.set(root, kids)
  waitingDraws.delete(root)
  const held = root !== document.activeElement && root.contains(document.activeElement) ? document.activeElement : null
  const where = held && placeOf(root, held)
  const top = root.scrollTop, inner = root.querySelector('.panel-body')?.scrollTop
  const opened = [...root.querySelectorAll('details[open][id]')].map((d) => d.id)
  const box = h('div', {}, kids)
  for (const d of box.querySelectorAll('details[id]')) if (opened.includes(d.id)) d.open = true
  if (!byId('tip').hidden) tip()
  const twin = where && atPlace(box, where)
  const kept = twin && held.matches('input:not([type=checkbox], [type=radio]), textarea, select') && graft(root, box, held.closest('.daybox') ?? held, twin.closest('.daybox') ?? twin)
  if (!kept) {
    root.replaceChildren(...box.childNodes)
    if (twin) twin.focus({ preventScroll: true })
    else if (held) (root.closest('[tabindex="-1"]') ?? root).focus({ preventScroll: true })
  }
  root.scrollTop = top
  if (inner) root.querySelector('.panel-body').scrollTop = inner
}
/** Changes everything around `stay` and what holds it, and leaves `stay` where it is. False when the two trees differ too much. */
function graft(root, box, stay, twin) {
  const down = (x, end) => { const a = []; for (; x !== end; x = x.parentNode) a.unshift(x); return a }
  const olds = down(stay, root), news = down(twin, box)
  if (olds.length !== news.length || olds.some((x, i) => x.tagName !== news[i].tagName)) return false
  let into = root, from = box
  olds.forEach((old, i) => {
    const kids = [...from.childNodes], at = kids.indexOf(news[i])
    for (const c of [...into.childNodes]) if (c !== old) c.remove()
    old.before(...kids.slice(0, at))
    old.after(...kids.slice(at + 1))
    wear(old, news[i])
    into = old
    from = news[i]
  })
  const old = stay.matches('.daybox') ? stay.querySelector('input') : stay, now = twin.matches('.daybox') ? twin.querySelector('input') : twin
  if (old !== stay) wear(old, now)
  if (old.matches('select')) { if (old.innerHTML !== now.innerHTML) old.replaceChildren(...now.childNodes); old.value = now.value }
  else if (old.value !== now.value && old.value === old.drawn) old.value = now.value
  old.drawn = now.value
  return true
}
function wear(old, now) {
  for (const a of [...old.attributes]) if (!now.hasAttribute(a.name)) old.removeAttribute(a.name)
  for (const a of now.attributes) if (old.getAttribute(a.name) !== a.value) old.setAttribute(a.name, a.value)
}
const put = (id, ...children) => redraw(byId(id), ...children)

let sayTimer
/** Where the line does not lie on what can be pressed: beside the open panel or over its buttons, else in the empty part of the top. */
function placeSay() {
  const box = byId('say'), at = (style) => { box.style.cssText = style }
  if (!box.firstChild) return
  const p = panels.at(-1)?.el
  if (p) {
    const foot = p.querySelector(':scope > footer')
    return at(innerWidth - p.offsetWidth >= 320 ? `right:${p.offsetWidth}px` : foot ? `bottom:${foot.offsetHeight + 8}px` : '')
  }
  const from = byId('top').querySelector('.tabs').getBoundingClientRect().right + 12, to = byId('top').querySelector('.tools').getBoundingClientRect().left - 12
  if (to - from >= 260) {
    at(`left:${from}px;right:${innerWidth - to}px;top:0;bottom:auto;height:56px;align-items:center`)
    if (box.firstChild.offsetHeight <= 52) return
  }
  const bar = byId('view').querySelector('.picked')
  at(bar ? `bottom:${innerHeight - bar.getBoundingClientRect().top + 8}px` : '')
}
addEventListener('resize', placeSay)
/** One line on the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  placeSay()
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

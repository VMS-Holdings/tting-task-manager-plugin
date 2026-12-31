// What every plugin's screen does the same way: messages with the app, texts and elements. A copy of kit/ui/core.js, which
// `npm run harness -- check` compares: change it there, and put what is only yours in a file of your own.
let lang = 'en'
let messages = {}
const byId = (id) => document.getElementById(id)

// ---------- the app ----------
// WebKit can name the wrong window as the sender of a message, so the app gives each screen a port of its own.
const LINK = { port: null, heard: false, handlers: null }
function post(msg) {
  if (LINK.port) LINK.port.postMessage(msg)
  else parent.postMessage(msg, '*')
}
let seq = 0
const waiting = new Map()
function request(kind, body) {
  return new Promise((resolve, reject) => {
    waiting.set(++seq, { resolve, reject })
    post({ kind, seq, ...body })
  })
}
/** A method of the plugin's own server. */
const call = (method, args = {}) => request('call', { method, args })
/** A method of the app, named in `permissions.app`. */
const hostCall = (method, args = {}) => request('host', { method, args })
/** The app's own question. True when the person agrees. */
const confirmAsk = (title, body, confirm, danger = false) => request('confirm', { title, body, confirm, danger }).catch(() => false)
/** The app opens the address in the person's browser. */
const openUrl = (url) => post({ kind: 'open', url })

function setTheme(m) {
  document.documentElement.dataset.theme = m.theme || 'light'
  if (!m.tokens_css) return
  const style = byId('tokens') || Object.assign(document.createElement('style'), { id: 'tokens' })
  style.textContent = m.tokens_css
  document.head.prepend(style)
}
function receive(m) {
  const on = LINK.handlers
  if (m.kind === 'result' || m.kind === 'confirm_result') {
    const w = waiting.get(m.seq)
    waiting.delete(m.seq)
    if (m.kind === 'confirm_result') w?.resolve(!!m.ok)
    else if (m.ok) w?.resolve(m.value)
    else w?.reject(new Error(m.error?.message ?? m.error))
    return
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'init') {
    LINK.heard = true
    lang = m.lang || 'en'
    messages = m.locale_messages || {}
    document.documentElement.lang = lang
    document.documentElement.dir = m.dir || 'ltr'
    document.title = t('name')
    setTheme(m)
  }
  if (m.kind === 'event' && m.event?.kind === 'changed' && String(m.event.data?.scope).startsWith('plugin:')) refresh()
  on[m.kind]?.(m)
}
/**
 * Called once, when the last script has run. `on.init` draws the screen; it runs again when the language changes.
 * `on.reload` reads the data again and returns the function that draws it. It runs when a tool has changed something.
 * The others are optional: `active` · `route` · `theme` · `tick` · `context` · `event` · `command` · `files` · `tour`.
 */
function start(on) {
  LINK.handlers = on
  addEventListener('message', (e) => {
    if (e.source !== parent) return
    const m = e.data ?? {}
    if (m.kind === 'connect' && e.ports[0]) {
      LINK.port?.close()
      LINK.port = e.ports[0]
      LINK.port.onmessage = (ev) => receive(ev.data ?? {})
      post({ kind: 'ready' })
    } else if (!LINK.port) receive(m)
  })
  const nonce = Math.random().toString(36).slice(2)
  let left = 40
  const ask = () => {
    if (LINK.port || LINK.heard || left-- <= 0) return
    parent.postMessage({ kind: 'ready', port: true, nonce }, '*')
    setTimeout(ask, 250)
  }
  ask()
}

// ---------- changes from outside ----------
/** The field the person has typed in since they entered it, and whether they are in the middle of a character (Korean, Japanese, Chinese). */
const TYPED = { field: null, composing: null }
addEventListener('input', (e) => { if (e.isTrusted) TYPED.field = e.target }, true)
addEventListener('focusout', (e) => { if (e.target.isConnected) TYPED.field = null }, true)
addEventListener('compositionstart', () => { TYPED.composing = new Promise((r) => addEventListener('compositionend', () => { TYPED.composing = null; setTimeout(r) }, { once: true, capture: true })) }, true)

/** Finds an element again after it was drawn anew: by its place in the nearest element with `data-id` or `id`. */
function again(el) {
  const row = el.closest('[data-id]')
  const box = (row ?? el).closest('[id]')
  const at = [box && `#${CSS.escape(box.id)}`, row && row !== box && `[data-id="${CSS.escape(row.dataset.id)}"]`].filter(Boolean).join(' ') || 'html'
  const near = document.querySelector(at)
  const n = near === el ? -1 : [...near.querySelectorAll(el.tagName)].indexOf(el)
  return () => { if (el.isConnected) return el; const now = document.querySelector(at); return n < 0 ? now : now?.querySelectorAll(el.tagName)[n] }
}
/** Draws and leaves the person where they were: what they typed, the cursor and every scroll position. */
function drawAround(draw) {
  const field = document.activeElement
  const inField = field && field !== document.body
  const find = inField && again(field)
  const text = inField && TYPED.field === field && 'value' in field ? field.value : null
  let range = null
  try { range = inField && field.selectionStart != null ? [field.selectionStart, field.selectionEnd] : null } catch { /* a field without a cursor */ }
  const scrolled = [...document.querySelectorAll('*')].filter((e) => e.scrollTop || e.scrollLeft).map((e) => [again(e), e.scrollLeft, e.scrollTop])
  draw()
  const now = find && find()
  if (now && now !== document.activeElement) now.focus({ preventScroll: true })
  if (now && text !== null && now.value !== text) {
    now.value = text
    now.dispatchEvent(new Event('input', { bubbles: true }))
  }
  if (now && text !== null) TYPED.field = now
  if (now && range) try { now.setSelectionRange(...range) } catch { /* the same */ }
  for (const [el, x, y] of scrolled) el()?.scrollTo({ left: x, top: y, behavior: 'instant' })
}
let refreshing = false
let more = false
/** Reads the data again without disturbing the person. Changes that come meanwhile are read once more at the end. */
async function refresh() {
  const { reload } = LINK.handlers
  if (!reload) return
  more = true
  if (refreshing) return
  refreshing = true
  try {
    while (more) {
      more = false
      const draw = await reload()
      await TYPED.composing
      if (typeof draw === 'function') drawAround(draw)
    }
  } catch (e) { console.error(e) } finally { refreshing = false }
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
/** The server answers with a locale key such as `error.nothing`. Anything else is not for people: it goes to the console. */
function errorText(e) {
  const key = /(error|bad)\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
  if (key && typeof raw(key) === 'string') return t(key)
  console.error(e)
  return t('error.failed')
}

// ---------- elements ----------
/** `h('button', { class: 'x', 'aria-pressed': on, onclick }, …children)`. `aria-*` keeps false: the assistant reads it. */
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null) continue
    if (k.startsWith('aria-')) node.setAttribute(k, String(v))
    else if (v === false) continue
    else if (k === 'class') node.className = v
    else if (k === 'value') node.value = v
    else if (k === 'checked' || k === 'disabled' || k === 'readOnly') node[k] = !!v
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c instanceof Node ? c : String(c))
  return node
}
/** Replaces what is inside the element with this id. */
const put = (id, ...children) => byId(id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

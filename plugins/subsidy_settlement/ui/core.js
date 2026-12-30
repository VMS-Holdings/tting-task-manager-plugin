// What every part of the screen stands on: the app's messages, texts and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
const byId = (id) => document.getElementById(id)

/** True while a letter is being composed (Korean, Japanese, Chinese): drawing over the field then would break it. */
let composing = false
addEventListener('compositionstart', () => { composing = true }, true)
addEventListener('compositionend', () => { composing = false }, true)
const settled = (work) => (composing ? addEventListener('compositionend', () => setTimeout(work), { once: true }) : work())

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
  const key = /\b(error|bad)\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
  if (key && typeof raw(key) === 'string') return t(key)
  console.error(e)
  return t('error.failed')
}

/** The field a refusal is about: `bad.date@evidence.date`. */
const errorField = (e) => /@([\w.]+)/.exec(String(e?.message ?? e))?.[1] ?? ''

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
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon, 16))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { class: 'in', onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
const put = (id, ...children) => byId(id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  // The bar of picked rows wraps to any height, and its buttons must stay in reach.
  const bar = !document.querySelector('.panel') && document.querySelector('.pickbar')
  byId('say').style.bottom = bar ? `${innerHeight - bar.getBoundingClientRect().top + 8}px` : ''
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- files in and out ----------
/** The app copies files into the plugin's folder and out to Downloads. Outside it nothing answers, so the screen does both itself. */
let inApp = null
const answers = () => (inApp ??= Promise.race([request('import_files', { files: [] }).then(() => true, () => true), new Promise((r) => setTimeout(r, 1200, false))]))
const PIECE = 3 * 256 * 1024
const base64 = (bytes) => { let s = ''; for (let i = 0; i < bytes.length; i += 8192) s += String.fromCharCode(...bytes.subarray(i, i + 8192)); return btoa(s) }
async function putFile(file) {
  if (file.size > 50 * 1024 * 1024) throw new Error('error.file_big')
  let upload
  for (let at = 0; ; at += PIECE) {
    const done = at + PIECE >= file.size
    const r = await call('file.put', { name: file.name, data: base64(new Uint8Array(await file.slice(at, at + PIECE).arrayBuffer())), upload, done })
    if (done) return r.file
    upload = r.upload
  }
}
/** `File[]` to `[{id, name, size, twin}]`, kept in the plugin's folder and not linked to an expense yet. */
async function takeFiles(files) {
  if (!files.length) return []
  if (await answers()) return (await call('file.take', { items: (await request('import_files', { files: [...files] })).items })).files
  const out = []
  for (const f of files) out.push(await putFile(f))
  return out
}
/** Saves a file the plugin made (`{file, name}`) to the person's Downloads folder. */
async function saveOut({ file, name }) {
  if (await answers()) await request('save_file', { file })
  else {
    const { data } = await call('file.data', { file })
    const a = h('a', { href: URL.createObjectURL(new Blob([Uint8Array.from(atob(data), (c) => c.charCodeAt(0))])), download: name })
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 10000)
  }
  say(t('ui.downloaded', { name }))
}

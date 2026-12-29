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
/** The process says `error.name` or `error.name {"n":"1"}`. Money in the variables comes with `currency`. */
function errorText(e) {
  const found = /((?:error|bad)\.[a-z_]+)(?:\s+(\{.*\}))?/s.exec(String(e?.message ?? e))
  if (found && typeof raw(found[1]) === 'string') {
    let vars = {}
    try { vars = JSON.parse(found[2] ?? '{}') } catch { /* the text without its numbers still helps */ }
    return say_(found[1], vars)
  }
  console.error(e)
  return t('error.failed')
}
/** A text whose variables came from the process: money and dates are written out in the person's language. */
function say_(key, vars = {}) {
  const out = {}
  for (const [k, v] of Object.entries(vars ?? {})) {
    out[k] = typeof v !== 'string' ? v : /^\d{4}-\d\d-\d\d$/.test(v) ? day(v) : vars.currency && /^(n|amount|total|balance|rest|room)$/.test(k) && /^-?[\d.]+$/.test(v) ? money(v, vars.currency) : v
  }
  return t(key, out)
}

// ---------- numbers and dates ----------
const decimals = (cur) => (['KRW', 'JPY', 'VND', 'CLP'].includes(cur) ? 0 : 2)
/** Decimal text to the digits of a currency, without its sign. */
const num = (v, cur) => (v === '' || v == null ? '' : new Intl.NumberFormat(lang, { minimumFractionDigits: decimals(cur), maximumFractionDigits: decimals(cur) }).format(v))
/** A quantity or a rate: as many digits as were written. */
const plain = (v) => (v === '' || v == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: 3 }).format(v))
function money(v, cur) {
  if (v === '' || v == null) return ''
  if (lang === 'ko' && cur === 'KRW') return `${num(v, cur)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency: cur, currencyDisplay: 'narrowSymbol', minimumFractionDigits: decimals(cur), maximumFractionDigits: decimals(cur) }).format(v)
}
const asDate = (d) => new Date(`${d}T12:00:00`)
const day = (d) => (d ? new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'numeric', day: 'numeric' }).format(asDate(d)) : '')
const dayLong = (d) => (d ? new Intl.DateTimeFormat(lang, { dateStyle: 'long' }).format(asDate(d)) : '')
/** Without the year when it is this year. */
const dayShort = (d) => (!d ? '' : d.slice(0, 4) === (S?.today ?? '').slice(0, 4) ? new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric' }).format(asDate(d)) : day(d))
const when = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)
const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
function addDays(d, n) { const x = asDate(d); x.setDate(x.getDate() + n); return iso(x) }
/** What a person typed, as decimal text: "1,200,000" or "1.2,50" by the language; null when it is not a number. */
function parseNum(text) {
  const s = String(text ?? '').trim().replace(/[\s\u00a0\u202f₩$€¥원円元]|R\$/g, '')
  if (!s) return ''
  const dot = new Intl.NumberFormat(lang).format(1.5).replace(/\d/g, '')
  const clean = dot === ',' ? s.replace(/\.(?=\d{3}(\D|$))/g, '').replace(',', '.') : s.replace(/,/g, '')
  return /^-?(\d+(\.\d*)?|\.\d+)$/.test(clean) ? clean.replace(/\.$/, '') : null
}
const stateOf = (r) => (r.state === 'overdue' ? t('state.overdue', { n: r.days }) : r.state === 'sent' && r.kind !== 'quote' ? t('state.sent_invoice') : t(`state.${r.state}`))
const TONE = { draft: 'gray', expired: 'gray', void: 'gray', written_off: 'gray', sent: 'blue', due_today: 'amber', accepted: 'green', invoiced: 'green', partial: 'green', paid: 'green', overdue: 'late', declined: 'late' }
const stateTag = (r) => h('span', { class: `st ${TONE[r.state]}` }, stateOf(r))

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
  home: '<path d="m3 10 9-7 9 7v10a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1z"/>',
  user: '<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4 3.5-6 8-6s8 2 8 6"/>',
  box: '<path d="M4 8h16l-1.5 11a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2z"/><path d="m8 8 2.5-5M16 8l-2.5-5"/>',
  quote: '<path d="M6 2h12a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1zM5 8h14M9 13h2M13 13h2M9 17h2M13 17h2"/>',
  invoice: '<path d="M14 2H6a1 1 0 0 0-1 1v18a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V7z"/><path d="M14 2v5h5M9 13h6M9 17h4"/>',
  pay: '<circle cx="12" cy="12" r="9.5"/><path d="M12 7v8M8.5 12l3.5 3.5 3.5-3.5"/>',
  aging: '<path d="M4 20V11M10 20V4M16 20v-6M21 20H3"/>',
  gear: '<path d="M10.3 3h3.4l.5 2.6 1.9 1.1 2.5-.9 1.7 3-2 1.7v2.2l2 1.7-1.7 3-2.5-.9-1.9 1.1-.5 2.600h-3.400l-.5-2.6-1.9-1.1-2.5.9-1.7-3 2-1.700v-2.200l-2-1.7 1.7-3 2.5.9 1.9-1.100z"/><circle cx="12" cy="11.6" r="2.8"/>',
  plus: '<path d="M12 5v14M5 12h14"/>', x: '<path d="M18 6 6 18M6 6l12 12"/>', check: '<path d="m5 12.5 4.5 4.500L19 7.5"/>',
  find: '<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4.5 4.5"/>',
  down: '<path d="m6 9 6 6 6-6"/>', up: '<path d="m6 15 6-6 6 6"/>', left: '<path d="m15 6-6 6 6 6"/>', right: '<path d="m9 6 6 6-6 6"/>',
  more: '<circle cx="12" cy="5" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="12" cy="19" r="1"/>',
  spark: '<path d="M12 3c.6 5 3 7.4 8 8-5 .6-7.4 3-8 8-.6-5-3-7.4-8-8 5-.6 7.4-3 8-8zM19 3v4M21 5h-4"/>',
  pen: '<path d="M4 20l1-4L16 5l3 3L8 19z"/>', mail: '<path d="M3 5h18v14H3z"/><path d="m3 7 9 6 9-6"/>',
  bell: '<path d="M6 16v-6a6 6 0 0 1 12 0v6l2 2H4zM10 21h4"/>', pdf: '<path d="M14 2H6v20h12V6z"/><path d="M12 9v7M9 13l3 3 3-3"/>',
  note: '<path d="M4 4h16v12H9l-5 4z"/>', help: '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.500a2.5 2.5 0 1 1 3.5 2.300c-.7.4-1 .9-1 1.700M12 17h.01"/>',
  grip: '<path d="M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01" stroke-width="3"/>',
  arrow: '<path d="M17 7 7 17M7 9v8h8"/>', day: '<path d="M4 5h16v16H4zM4 10h16M8 3v4M16 3v4"/>', clip: '<path d="m19 11-8 8a5 5 0 0 1-7-7l8.5-8.500a3.3 3.3 0 0 1 4.7 4.700L9 16.500a1.6 1.6 0 0 1-2.3-2.300L14 7"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>', undo: '<path d="M4 9h10a5 5 0 0 1 0 10H8M4 9l4-4M4 9l4 4"/>',
  copy: '<path d="M9 9h11v11H9z"/><path d="M5 15H4V4h11v1"/>', bank: '<path d="M3 9.5 12 4l9 5.500zM5 10v8M10 10v8M14 10v8M19 10v8M3 20h18"/>', refresh: '<path d="M20 11a8 8 0 1 0-2 6M20 5v6h-6"/>',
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

/** A list that opens under `at`. Items: { label, icon?, on?, danger?, disabled?, run } or null for a line. */
let openMenu = null
function menu(at, items, { right = false } = {}) {
  if (openMenu?.at === at) return closeMenu()
  closeMenu()
  const box = h('div', { class: 'menu', role: 'menu' }, items.map((it) => (it === null ? h('hr') : it && h('button', { type: 'button', role: 'menuitem', class: (it.on ? 'on ' : '') + (it.danger ? 'danger' : ''), disabled: it.disabled, 'data-act': it.act, onclick: () => { closeMenu(); it.run() } }, it.icon && svg(it.icon, 15), h('span', {}, it.label), it.on && svg('check', 14)))))
  document.body.append(box)
  const r = at.getBoundingClientRect(), w = box.offsetWidth, tall = box.offsetHeight
  box.style.left = `${Math.max(6, Math.min(right ? r.right - w : r.left, innerWidth - w - 6))}px`
  box.style.top = `${r.bottom + 4 + tall > innerHeight ? Math.max(6, r.top - tall - 4) : r.bottom + 4}px`
  openMenu = { box, at }
  at.setAttribute('aria-expanded', 'true')
  box.querySelector('button:not(:disabled)')?.focus({ preventScroll: true })
  return box
}
function closeMenu() {
  if (!openMenu) return false
  openMenu.box.remove()
  openMenu.at.removeAttribute('aria-expanded')
  openMenu.at.focus?.({ preventScroll: true })
  openMenu = null
  return true
}
addEventListener('mousedown', (e) => { if (openMenu && !openMenu.box.contains(e.target) && !openMenu.at.contains(e.target)) closeMenu() })
addEventListener('keydown', (e) => {
  if (!openMenu || !['ArrowDown', 'ArrowUp'].includes(e.key)) return
  const all = [...openMenu.box.querySelectorAll('button:not(:disabled)')]
  e.preventDefault()
  all[(all.indexOf(document.activeElement) + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length]?.focus()
})

/** A window over the screen. `body(close)` gives its content. `buttons`: [{ label, cls, id, run }]; run returning false keeps it open. Resolves with what `close(value)` got. */
const dialogs = []
function dialog({ title, body, buttons = [], width = 600, guard = null }) {
  return new Promise((resolve) => {
    const back = document.activeElement
    const close = (value) => { veil.remove(); dialogs.splice(dialogs.indexOf(mine), 1); back?.focus?.({ preventScroll: true }); resolve(value) }
    const ask = async () => { if (!guard || (await guard())) close(undefined) }
    const veil = h('div', { class: 'veil', onmousedown: (e) => { if (e.target === veil) ask() } })
    const box = h('div', { class: 'dialog', id: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': title, style: `width:min(${width}px, calc(100vw - 32px))` },
      h('header', {}, h('h2', {}, title), icoBtn('x', t('act.close'), ask)),
      h('div', { class: 'in-dialog' }, typeof body === 'function' ? body(close) : body),
      buttons.length > 0 && h('footer', {}, buttons.map((b, i) => btn(b.label, async (e) => {
        const el = e.currentTarget
        el.disabled = true
        const out = b.run ? await b.run(close) : undefined
        el.disabled = false
        if (out !== false && veil.isConnected) close(out)
      }, b.cls ?? (i ? '' : 'pri'), { id: b.id ?? (i ? null : 'dialog-ok') }))))
    veil.append(box)
    const mine = { ask, box }
    dialogs.push(mine)
    document.body.append(veil)
    ;(box.querySelector('[autofocus], .in-dialog input, .in-dialog textarea, .in-dialog select') ?? box.querySelector('footer button'))?.focus()
  })
}
/** Keeps Tab inside the top window. */
addEventListener('keydown', (e) => {
  if (e.key !== 'Tab' || !dialogs.length) return
  const all = [...dialogs.at(-1).box.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
  const first = all[0], last = all.at(-1)
  if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus() } else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus() }
})

/** Puts a file the process made in its folder into the person's Downloads. The preview does not answer, so it does not wait long. */
const saveFile = (file) => Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(() => r({ name: file.split('/').pop() }), 1500))])
const openUrl = (url) => post({ kind: 'open', url })
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const area = h('textarea', { value: text, style: 'position:fixed;opacity:0' })
    document.body.append(area)
    area.select()
    document.execCommand('copy')
    area.remove()
  }
}
/** Lets the person pick files; gives [{ name, size, b64 }]. */
const readFile = (f) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve({ name: f.name, size: f.size, type: f.type, b64: String(r.result).split(',')[1] ?? '' })
  r.onerror = () => reject(r.error)
  r.readAsDataURL(f)
})

let sayTimer
/** A line at the top of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' bad' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'sm')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

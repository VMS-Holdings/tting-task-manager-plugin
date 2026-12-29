// What every part of the screen stands on: the app's messages, texts and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
const byId = (id) => document.getElementById(id)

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
/** Korean picks the ending by the sound before it: 6잔으로, 3회로. */
const endings = (text) => text.replace(/(.)\(으\)로/gu, (_, c) => {
  const code = c.charCodeAt(0) - 0xac00
  const closed = code >= 0 && code < 11172 ? code % 28 && code % 28 !== 8 : '036'.includes(c)
  return c + (closed ? '으로' : '로')
})
function t(key, vars = {}) { const m = raw(key); return typeof m === 'string' ? endings(format(m, vars)) : key }
function errorText(e) {
  const key = /(error|bad)\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
  if (key && typeof raw(key) === 'string') return t(key)
  console.error(e)
  return t('error.failed')
}

/** One listener for each kind of event: drawing again only changes what it does. */
function listen(node, type, work) {
  node.work ??= {}
  if (!(type in node.work)) node.addEventListener(type, (e) => node.work[type]?.(e))
  node.work[type] = work
}
/** Nodes that stay themselves through every drawing. */
const KEPT = new Set()
/** Holds the place of one while a drawing is made: taking the node itself out of the page would lose its cursor. */
const standIn = (node) => Object.assign(document.createComment(''), { real: node })
function seat(node) {
  const walk = document.createTreeWalker(node, NodeFilter.SHOW_COMMENT), found = []
  while (walk.nextNode()) found.push(walk.currentNode)
  for (const c of found) c.replaceWith(c.real)
  return node
}
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  const { value, checked, ...rest } = props ?? {}
  // WebKit on a Mac passes over buttons, lists and check boxes with Tab unless they ask for it.
  if (['button', 'select', 'input'].includes(tag)) node.tabIndex = 0
  for (const [k, v] of Object.entries(rest)) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k.startsWith('on')) listen(node, k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(KEPT.has(c) ? standIn(c) : c instanceof Node ? c : String(c))
  if (checked != null) node.checked = !!checked
  if (value !== undefined) node.value = node.was = value ?? ''
  return node
}
const KEYS = ['id', 'data-k', 'data-habit', 'data-cell', 'data-found', 'data-loose', 'data-card', 'data-day']
const keyOf = (el) => { const k = KEYS.find((name) => el?.getAttribute?.(name)); return k ? `[${k}="${CSS.escape(el.getAttribute(k))}"]` : '' }
const same = (a, b) => a.nodeName === b.nodeName && keyOf(a) === keyOf(b)
function morph(old, next) {
  if (old.nodeType === Node.TEXT_NODE) { if (old.data !== next.data) old.data = next.data; return old }
  // A textarea is stretched by hand and by `grow`.
  const own = (name) => name === 'style' && old.nodeName === 'TEXTAREA'
  for (const { name } of [...old.attributes]) if (!next.hasAttribute(name) && !own(name)) old.removeAttribute(name)
  for (const { name, value } of next.attributes) if (old.getAttribute(name) !== value) old.setAttribute(name, value)
  for (const type of Object.keys(old.work ?? {})) if (!next.work?.[type]) old.work[type] = null
  for (const [type, work] of Object.entries(next.work ?? {})) listen(old, type, work)
  if (old.nodeName !== 'TEXTAREA') fill(old, [...next.childNodes])
  if ('checked' in next && old.checked !== next.checked) old.checked = next.checked
  if (next.was !== undefined) {
    if (old.value !== next.was && (next.was !== old.was || old !== document.activeElement)) old.value = next.was
    old.was = next.was
  }
  return old
}
/** Draws `kids` in `el` by changing what is there. A press, a cursor and letters being composed live through it. */
function fill(el, kids) {
  const olds = [...el.childNodes], used = new Set()
  const now = kids.map((kid) => kid.real ?? kid).map((kid) => {
    const old = KEPT.has(kid) ? kid : olds.find((o) => !used.has(o) && !KEPT.has(o) && same(o, kid))
    if (!old) return seat(kid)
    used.add(old)
    return old === kid ? kid : morph(old, kid)
  })
  for (const old of olds) if (!used.has(old)) old.remove()
  let at = el.firstChild
  for (const node of now) node === at ? at = at.nextSibling : el.insertBefore(node, at)
}
const put = (id, ...children) => fill(byId(id), children.flat(Infinity).filter((c) => c != null && c !== false).map((c) => c instanceof Node ? c : document.createTextNode(c)))
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  minus: '<path d="M5 12h14"/>',
  more: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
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
const select = (value, options, onpick, extra = {}) => h('select', { value: value ?? '', onchange: (e) => onpick(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
/** A list whose chosen name wraps instead of being cut. */
const wrapSelect = (value, options, onpick, extra = {}) => h('span', { class: 'cover' + (extra.class ? ' ' + extra.class : '') },
  h('span', { 'aria-hidden': 'true' }, options.find(([v]) => String(v) === String(value))?.[1] ?? ''), select(value, options, onpick, { ...extra, class: null }))
/** One of a few, all in sight. */
const choice = (name, label, value, options, onpick, { disabled = false } = {}) => h('div', { class: 'seg', role: 'radiogroup', 'aria-label': label }, options.map(([v, text]) =>
  h('label', { 'data-k': `${name}-${v}` }, h('input', { type: 'radio', name, value: v, checked: v === value, disabled, onchange: () => onpick(v) }), h('span', {}, text))))

/** Whether a key belongs to the letters being composed. WebKit sends the Enter that picks them after composing is over, as key 229. */
const composing = (e) => e.isComposing || e.keyCode === 229
/** The second press of a double click lands on whatever took the button's place. */
const single = (work) => (e) => { if (!(e?.detail > 1)) work(e) }
const letters = (s) => [...s].length
function grow(box, most = 200) { box.style.height = 'auto'; box.style.height = `${Math.min(box.scrollHeight + box.offsetHeight - box.clientHeight, most)}px` }

/** A named box with what is wrong with it below. `group` when the box is more than one input. */
const field = (label, control, { bad, tags = null, notes = [], group = false, cls = '' } = {}) =>
  h(group ? 'div' : 'label', { class: 'field ' + cls, role: group ? 'group' : null, 'aria-label': group ? label : null },
    h('span', { class: 'name' }, label, tags), control, notes.filter(Boolean).map((x) => h('span', { class: 'hint' }, x)), bad && h('span', { class: 'bad', role: 'alert' }, t(bad)))
const invalid = (bad) => ({ 'aria-invalid': bad ? 'true' : null })
/** Goes to the first box marked as wrong. */
const toWrong = (root) => root?.querySelector('[aria-invalid]')?.focus()

let sayTimer
const unsay = () => { clearTimeout(sayTimer); put('say') }
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  unsay()
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { unsay(); act[1]() }, 'plain')))
  sayTimer = setTimeout(unsay, ms)
}
/** Two sentences one after the other. */
const andThen = (a, b) => a + (['ja', 'zh-Hans'].includes(lang) ? '。' : '. ') + b
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

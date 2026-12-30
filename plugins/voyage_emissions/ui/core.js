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
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  arrow: '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  save: '<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>',
  edit: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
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
/** Redraws without losing the place: what had focus (by id, else by name) and how far each `[data-scroll]` was scrolled. */
function keeping(draw) {
  const at = document.activeElement, id = at?.id, name = at?.getAttribute?.('name'), caret = at?.selectionStart
  const scrolled = [...document.querySelectorAll('[data-scroll]')].map((x) => [x.dataset.scroll, x.scrollTop])
  draw()
  for (const [key, top] of scrolled) { const x = document.querySelector(`[data-scroll="${key}"]`); if (x) x.scrollTop = top }
  if (at?.isConnected) return
  const next = (id && byId(id)) || (name && document.querySelector(`[name="${CSS.escape(name)}"]`))
  next?.focus({ preventScroll: true })
  if (caret != null && next?.setSelectionRange) try { next.setSelectionRange(caret, caret) } catch { /* not a text field */ }
}
const put = (id, ...children) => byId(id).replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const root = document.documentElement.style
  const close = () => { put('say'); root.removeProperty('--said') }
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  // The screen ends above the line, so that no button is under it.
  root.setProperty('--said', byId('say').offsetHeight + 'px')
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- numbers and days (always UTC) ----------
// 1346.6174999999998 is 1346.6175 to the person, and rounds up like it.
const nudged = (x) => x * (1 + 1e-12)
const num = (x, digits = 0) => x == null ? '' : new Intl.NumberFormat(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(Math.abs(x) < 0.5 * 10 ** -digits ? 0 : nudged(x))
const signed = (x, digits = 0) => x == null ? '' : new Intl.NumberFormat(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits, signDisplay: 'exceptZero' }).format(nudged(x))
const money = (x, currency) => x == null ? '' : new Intl.NumberFormat(lang, { style: 'currency', currency }).format(nudged(x))
const decimalComma = () => new Intl.NumberFormat(lang).format(1.5).includes(',')
/** What the person typed as a number: null when empty, NaN when it is none. Takes 1,234.5 and 1.234,5. */
function readNum(text) {
  let s = String(text ?? '').trim().replace(/[\s\u00a0\u202f']/g, '').replace(/\u2212/g, '-')
  if (!s) return null
  const c = s.lastIndexOf(','), d = s.lastIndexOf('.')
  if (c >= 0 && d >= 0) s = c > d ? s.replace(/\./g, '').replace(',', '.') : s.replace(/,/g, '')
  else if (c >= 0) s = /^-?\d{1,3}(,\d{3})+$/.test(s) && !decimalComma() ? s.replace(/,/g, '') : s.replace(',', '.')
  return /^[-+]?(\d+\.?\d*|\.\d+)$/.test(s) ? Number(s) : NaN
}
/** A number as it goes into a field: no thousands marks, nothing rounded away. */
const inField = (x) => x == null || Number.isNaN(x) ? '' : new Intl.NumberFormat(lang, { useGrouping: false, maximumFractionDigits: 6 }).format(x)
const MIN = 60000
const fmt = (at, opts) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', ...opts }).format(at * MIN)
const day = (at) => fmt(at, { year: 'numeric', month: 'short', day: 'numeric' })
const dayShort = (at) => fmt(at, { month: 'short', day: 'numeric' })
const clock = (at) => fmt(at, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })
const dayTime = (at) => `${dayShort(at)} ${clock(at)}`
const span = (a, b) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', month: 'short', day: 'numeric' }).formatRange(a * MIN, b * MIN)
const yearOf = (at) => new Date(at * MIN).getUTCFullYear()
/** For `<input type=date>` and `<input type=time>`, in a zone `shift` minutes east of UTC. */
const toParts = (at, shift = 0) => { const s = new Date((at + shift) * MIN).toISOString(); return { date: s.slice(0, 10), time: s.slice(11, 16) } }
const fromParts = (date, time = '00:00', shift = 0) => { const x = Date.parse(`${date}T${time || '00:00'}Z`); return Number.isNaN(x) || x < 0 ? null : x / MIN - shift }

// ---------- fields ----------
let fieldNo = 0
/** A labelled field. `name` goes on the input; the server names wrong fields by it. */
function field(label, input, { name, hint, error } = {}) {
  const id = input.id || (input.id = 'f' + ++fieldNo)
  if (name) input.setAttribute('name', name)
  return h('div', { class: 'f', 'data-field': input.getAttribute('name') }, h('label', { for: id }, label), input, hint && h('p', { class: 'hint' }, hint), error && h('p', { class: 'bad' }, error))
}
/** Marks the wrong fields of a form and moves to the first. `errors`: [{ field, key, vars }]. Pass `move` false while the person types. */
function showErrors(box, errors, move = true) {
  for (const x of box.querySelectorAll('[aria-invalid]')) x.removeAttribute('aria-invalid')
  for (const x of box.querySelectorAll('.bad[data-auto]')) x.remove()
  let first
  for (const e of errors ?? []) {
    const input = box.querySelector(`[name="${CSS.escape(e.field)}"]`)
    const line = h('p', { class: 'bad', 'data-auto': true, id: 'bad-' + e.field.replace(/\W/g, '-') }, t('bad.' + e.key, e.vars))
    if (!input) { box.prepend(line); continue }
    input.setAttribute('aria-invalid', 'true')
    input.setAttribute('aria-describedby', line.id)
    ;(input.closest('[data-field]') ?? input.parentElement).append(line)
    first ??= input
  }
  if (move) first?.focus()
}

// ---------- the pane at the side ----------
let SIDE = null
/** Opens the pane. `body` and `foot` draw it; `dirty` says whether something typed would be lost. Do not redraw while the person types. */
function openSide({ id = '', title, body, foot = () => [], dirty = () => false, wide = false, onclose }) {
  const back = SIDE ? SIDE.back : document.activeElement
  const mine = { dirty, onclose, back }
  SIDE = mine
  mine.draw = () => {
    if (SIDE !== mine) return
    keeping(() => put('side', h('div', { class: 'scrim', onclick: () => closeSide() }), h('aside', { class: 'side' + (wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'side-title', 'data-side': id },
      h('header', {}, h('h2', { id: 'side-title' }, title), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => closeSide(), { id: 'side-close' })),
      h('div', { class: 'body', 'data-scroll': 'side' }, body()), h('footer', {}, foot()))))
  }
  mine.close = () => SIDE === mine && shut()
  mine.draw()
  ;(byId('side').querySelector('.body :is(input, select, textarea, button):not(:disabled)') ?? byId('side-close'))?.focus()
  return mine
}
function shut() {
  const { onclose, back } = SIDE
  SIDE = null
  put('side')
  onclose?.()
  if (back?.isConnected) back.focus({ preventScroll: true })
}
/** Asks first when something typed would be lost. */
async function closeSide() {
  const mine = SIDE
  if (!mine || (mine.dirty() && !(await confirmAsk(t('common.unsaved'), t('common.unsaved_body'), t('common.discard'), true)))) return
  mine.close()
}
document.addEventListener('keydown', (e) => {
  if (!SIDE || e.isComposing) return
  if (e.key === 'Escape' && !e.defaultPrevented) { e.preventDefault(); closeSide() }
  if (e.key !== 'Tab') return
  const all = [...byId('side').querySelectorAll('aside :is(button, input, select, textarea, a, summary):not(:disabled)')].filter((x) => x.offsetParent)
  const [first, last] = [all[0], all.at(-1)]
  if (!all.includes(document.activeElement) || document.activeElement === (e.shiftKey ? first : last)) { e.preventDefault(); (e.shiftKey ? last : first)?.focus() }
})

// ---------- changes ----------
/** One change. When it went through, the screen is read again and `said` offers to undo it for ten seconds. Any other answer comes back as it is; null when it failed. `kept` runs before the screen is read again. */
async function mutate(method, args, { said = null, undo = true, kept = null } = {}) {
  let r
  try { r = await call(method, args) } catch (e) { sayError(e); return null }
  if (!r.ok && !r.undo) return r
  kept?.(r)
  await reload()
  if (said) say(typeof said === 'function' ? said(r) : said, { ms: 10000, act: undo && r.undo ? [t('common.undo'), () => undoThis(r.undo)] : null })
  return r
}
async function undoThis(token) {
  try {
    const { ok } = await call('undo', { undo: token })
    await reload()
    say(t(ok ? 'common.undone' : 'error.undo'), { error: !ok })
  } catch (e) { sayError(e) }
}
/** The bar over a form whose row changed or went away meanwhile. `diff`: [[label, value now]]. */
function conflictBar(answer, { diff = [], show, mine, add }) {
  return h('div', { class: 'err', role: 'alert' }, h('div', {}, h('b', {}, t(answer.gone ? 'report.gone' : 'report.conflict')), !answer.gone && diff.map(([label, now]) => h('p', { class: 'hint' }, t('report.conflict_diff', { field: label, now })))),
    h('span', { class: 'gap' }), answer.gone ? add && btn(t('report.gone_add'), add, 'small') : [btn(t('report.conflict_show'), show, 'small'), btn(t('report.conflict_mine'), mine, 'small')])
}

// ---------- files and copies ----------
/** Has the server write a file and the app keep it with the downloads. */
async function saveFile(args) {
  try {
    const made = await call('export', args)
    const kept = await Promise.race([request('save_file', { file: made.save }), new Promise((done) => setTimeout(done, 2500, null))])
    say(t('common.saved_file', { name: kept?.name ?? made.name }))
  } catch (e) { sayError(e) }
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const at = document.activeElement, box = h('textarea', { class: 'unseen', value: text })
    document.body.append(box)
    box.select()
    document.execCommand('copy')
    box.remove()
    at?.focus?.({ preventScroll: true })
  }
  say(t('common.copied'))
}

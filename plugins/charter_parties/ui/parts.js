// What every screen of this plugin is made of: buttons, pictures, menus, dialogs, and how numbers and dates are written and read.
const ICONS = {
  hire: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7v10M14.700 9.500c-.6-.9-1.500-1.300-2.700-1.300-1.500 0-2.600.7-2.600 1.900 0 2.700 5.400 1.100 5.400 3.800 0 1.200-1.200 1.900-2.800 1.900-1.200 0-2.200-.4-2.800-1.300"/>',
  notice: '<rect x="3.500" y="5.500" width="17" height="13" rx="2"/><path d="m4 7 8 6 8-6"/>',
  option: '<path d="M6 21V4M6 5h11l-2.500 3.500L17 12H6"/>',
  nomination: '<path d="M4 15.500 12 13l8 2.500-1.800 4H5.800zM12 13V4M7.500 14.200V9h9v5.200"/>',
  laycan: '<rect x="3.500" y="5" width="17" height="15" rx="2"/><path d="M3.500 10h17M8 3v4M16 3v4M8 14.500h8"/>',
  task: '<path d="m5 12.500 4.500 4.500L19 7.500"/>',
  ship: '<path d="M4 15.500 12 13l8 2.500-1.800 4H5.800zM12 13V4M7.500 14.200V9h9v5.200"/>',
  doc: '<path d="M7 3.500h7l4 4v13H7zM14 3.500v4h4M10 12h5M10 15.500h5"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  x: '<path d="M18 6 6 18M6 6l12 12"/>',
  lock: '<rect x="5.500" y="11" width="13" height="9" rx="2"/><path d="M8.500 11V8a3.500 3.500 0 0 1 7 0v3"/>',
  unlock: '<rect x="5.500" y="11" width="13" height="9" rx="2"/><path d="M8.500 11V8a3.500 3.500 0 0 1 6.800-1"/>',
  more: '<path d="M6 12h.01M12 12h.01M18 12h.01" stroke-width="2.800"/>',
  left: '<path d="m14.500 6-6 6 6 6"/>',
  right: '<path d="m9.500 6 6 6-6 6"/>',
  down: '<path d="m6.500 9.500 5.500 5.500 5.500-5.500"/>',
  find: '<circle cx="11" cy="11" r="6"/><path d="m15.500 15.500 4.500 4.500"/>',
  filter: '<path d="M4 6h16M7 12h10M10.500 18h3"/>',
  columns: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M9.500 5v14M14.500 5v14"/>',
  gear: '<path d="M5 7h8M17 7h2M5 17h2M11 17h8"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
  save: '<path d="M12 4v10M8 10.500l4 4 4-4M5 19h14"/>',
  clip: '<path d="m18 11-6.500 6.500a3.900 3.900 0 0 1-5.500-5.500L13 5a2.600 2.600 0 0 1 3.700 3.700l-6.900 6.900a1.300 1.300 0 0 1-1.900-1.900L14 7.700"/>',
  link: '<path d="M10 14a3.500 3.500 0 0 0 5 0l3-3a3.500 3.500 0 0 0-5-5l-1 1M14 10a3.500 3.500 0 0 0-5 0l-3 3a3.500 3.500 0 0 0 5 5l1-1"/>',
  minus: '<path d="M5 12h14"/>',
  up: '<path d="m6.500 14.500 5.500-5.500 5.500 5.500"/>',
  sort: '<path d="M8 5v14M8 19l-3-3M8 19l3-3M16 19V5M16 5l-3 3M16 5l3 3"/>',
  group: '<path d="M4 6h16M8 12h12M8 18h12M4 12h.01M4 18h.01"/>',
  flag: '<path d="M6 21V4M6 5h11l-2.500 3.500L17 12H6" fill="currentColor" fill-opacity=".25"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.700" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: `btn ${cls}`, type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it: `act: [text, run]`. */
function say(text, { error = false, act = null, ms = act ? 6000 : 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'small')))
  sayTimer = setTimeout(close, ms)
}
/** Runs what a button does. Until it is over the button turns and a second press does nothing. A failure is said, and gives undefined. */
async function working(button, run) {
  if (!button || button.dataset.busy) return
  const was = [...button.childNodes]
  const wide = button.offsetWidth
  button.dataset.busy = '1'
  button.setAttribute('aria-busy', 'true')
  const timer = setTimeout(() => { button.style.minWidth = `${wide}px`; button.replaceChildren(spin(), ...(button.classList.contains('icon') ? [] : was)) }, 150)
  try { return await run() } catch (e) { sayError(e) } finally {
    clearTimeout(timer)
    delete button.dataset.busy
    button.removeAttribute('aria-busy')
    button.style.minWidth = ''
    button.replaceChildren(...was)
  }
}
const sayError = (e) => say(errorText(e), { error: true, ms: 7000 })
/** What was saved at once can be taken back: the server gives the call that does it. */
const sayUndo = (text, undo, after) => say(text, { act: undo && [t('act.undo'), async () => { try { await call(undo.method, undo.args); await after?.() } catch (e) { sayError(e) } }] })

// ---------- floating ----------
let popClose = null
/** Puts `box` beside `by` and closes it on Escape, a press elsewhere or a scroll. */
function pop(by, box, { right = false } = {}) {
  popClose?.()
  box.classList.add('pop')
  document.body.append(box)
  const at = by.getBoundingClientRect()
  const { offsetWidth: w, offsetHeight: tall } = box
  box.style.left = `${Math.max(8, Math.min(right ? at.right - w : at.left, innerWidth - w - 8))}px`
  box.style.top = `${at.bottom + 4 + tall > innerHeight - 8 && at.top - tall - 4 > 8 ? at.top - tall - 4 : Math.min(at.bottom + 4, Math.max(8, innerHeight - tall - 8))}px`
  const away = (e) => { if (!box.contains(e.target) && !by.contains(e.target)) close() }
  const slid = (e) => { if (by.isConnected && !box.contains(e.target) && Math.abs(by.getBoundingClientRect().top - at.top) + Math.abs(by.getBoundingClientRect().left - at.left) > 4) close() }
  const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); (by.isConnected ? by : byId(by.id))?.focus() } }
  const close = () => { box.remove(); if (popClose === close) popClose = null; removeEventListener('pointerdown', away, true); removeEventListener('keydown', key, true); removeEventListener('scroll', slid, true); by.setAttribute('aria-expanded', 'false') }
  addEventListener('pointerdown', away, true)
  addEventListener('scroll', slid, true)
  addEventListener('keydown', key, true)
  by.setAttribute('aria-expanded', 'true')
  popClose = close
  return close
}
/** `items`: { text, sub?, icon?, run, danger?, disabled?, on? }, or null for nothing. */
function menu(by, items, opts) {
  const rows = items.filter(Boolean).map((x) => h('button', { type: 'button', role: x.on === undefined ? 'menuitem' : 'menuitemradio', 'aria-checked': x.on, class: x.danger && 'danger', disabled: x.disabled, title: x.sub, onclick: () => { close(); by.focus?.(); x.run() } }, x.icon && svg(x.icon), h('span', {}, x.text, x.sub && h('small', {}, x.sub)), x.on && [h('span', { class: 'gap' }), svg('task')]))
  const box = h('div', { role: 'menu', onkeydown: (e) => {
    const go = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!go) return
    e.preventDefault()
    const live = rows.filter((r) => !r.disabled)
    live[(live.indexOf(document.activeElement) + go + live.length) % live.length]?.focus()
  } }, rows)
  const close = pop(by, box, opts)
  rows.find((r) => !r.disabled)?.focus()
  return close
}

const dialogs = []
/** The button pressed last. WebKit does not give the focus to a button that is clicked, so a dialog could not give it back. */
let pressed = null
addEventListener('pointerdown', (e) => { pressed = e.target.closest?.('button') ?? null }, true)
/**
 * `body` and `foot` are lists of elements. `leave` is asked before it closes and may say no. Gives { box, close, body, foot }.
 * Escape closes it and the focus goes back to where it was.
 */
function dialog({ title, width = 560, body = [], foot = [], leave = null, head = [], id = 'dlg' }) {
  popClose?.()
  const from = document.activeElement === document.body ? pressed : document.activeElement
  const back = from?.isConnected ? again(from) : null
  const main = h('div', { class: 'dlg-body' }, body)
  const footer = h('footer', {}, foot)
  const close = async (force) => {
    if (force !== true && leave && !(await leave())) return false
    const n = dialogs.findIndex((d) => d.scrim === scrim)
    if (n >= 0) dialogs.splice(n, 1)
    scrim.remove()
    back?.()?.focus()
    return true
  }
  const box = h('div', { class: 'dlg', id, role: 'dialog', 'aria-modal': 'true', 'aria-label': title, style: `width:min(${width}px, calc(100% - 32px))` },
    h('header', {}, h('h2', {}, title), head, h('span', { class: 'gap' }), icoBtn('x', t('act.close'), () => close())), main, footer)
  const scrim = h('div', { class: 'scrim' }, box)
  document.body.append(scrim)
  const me = { scrim, box, close, body: main, foot: footer }
  dialogs.push(me)
  ;(box.querySelector('[autofocus]') ?? main.querySelector('input, textarea, select, button') ?? box.querySelector('button')).focus()
  return me
}
addEventListener('keydown', (e) => {
  const top = dialogs.at(-1)
  if (!top) return
  if (e.key === 'Escape' && !e.isComposing) { e.preventDefault(); return top.close() }
  if (e.key !== 'Tab') return
  const all = [...top.box.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
  if (e.shiftKey && document.activeElement === all[0]) { e.preventDefault(); all.at(-1).focus() } else if (!e.shiftKey && document.activeElement === all.at(-1)) { e.preventDefault(); all[0]?.focus() }
})

// ---------- numbers and dates ----------
const digitsOf = (currency) => { try { return new Intl.NumberFormat('en', { style: 'currency', currency }).resolvedOptions().maximumFractionDigits } catch { return 2 } }
/** "178875.00" as a person reads it. The decimals stay as they came. */
function num(text) {
  if (text == null || text === '') return ''
  const [, sign, whole, part] = /^(-?)(\d+)(?:\.(\d+))?$/.exec(String(text)) ?? []
  if (whole === undefined) return String(text)
  const dot = new Intl.NumberFormat(lang).formatToParts(1.5).find((p) => p.type === 'decimal').value
  return (sign ? '−' : '') + new Intl.NumberFormat(lang, { useGrouping: 'always' }).format(BigInt(whole)) + (part ? dot + part : '')
}
/**
 * What a person typed as a number, for the server: "12,500" → "12500" and, where the comma is the mark, "28,50" → "28.50".
 * null when it is empty, undefined when it is none: also when a comma parts no thousands, for that may have been meant as the mark.
 */
function readNum(text) {
  const parts = new Intl.NumberFormat(lang, { useGrouping: 'always' }).formatToParts(12345.6)
  const dot = parts.find((p) => p.type === 'decimal').value
  const group = parts.find((p) => p.type === 'group')?.value
  let s = String(text).trim().replace(/[\s'’_]/g, '').replace(/^[−–]/, '-')
  if (!s) return null
  if (dot === ',') {
    if (group === '.' && (s.includes(',') || /^-?\d{1,3}(\.\d{3})+$/.test(s))) s = s.replaceAll('.', '')
    s = s.replace(',', '.')
  } else if (s.includes(',')) {
    if (!/^-?\d{1,3}(,\d{3})*(\.\d*)?$/.test(s)) return undefined
    s = s.replaceAll(',', '')
  }
  return /^-?(\d+(\.\d*)?|\.\d+)$/.test(s) ? s.replace(/\.$/, '').replace(/^(-?)\./, '$10.') : undefined
}
const asDate = (s) => new Date(`${s.slice(0, 10)}T${s.slice(11, 16) || '00:00'}:00Z`)
const dateFmt = (o) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', ...o })
/** A name from the server ends in a quantity written as 45,000: here it is written the way of the language. */
const named = (s) => (s ?? '').replace(/ (\d{1,3}(?:,\d{3})+(?:\.\d+)?)$/, (_, n) => ` ${num(n.replaceAll(',', ''))}`)
/** "1월 2일", with the year when it is not `today`'s or next to it. */
const dayText = (s, year = false) => (s ? dateFmt({ month: 'short', day: 'numeric', ...(year ? { year: 'numeric' } : {}) }).format(asDate(s)) : '')
const monthText = (s) => dateFmt({ year: 'numeric', month: 'long' }).format(asDate(s))
/** Fields and tables write times the same way in every language, as the server does. */
const stamp = (s) => s ?? ''
/** "2027-01-15 0600", "2027.1.15 6:00", "20270115" → "2027-01-15 06:00". null when empty, undefined when it is none. */
function readStamp(text, end = false) {
  const s = String(text).trim()
  if (!s) return null
  const m = /^(\d{4})[-./\s]?(\d{1,2})[-./\s]?(\d{1,2})(?:[\sT]+(\d{1,2}):?(\d{2}))?$/.exec(s)
  if (!m) return undefined
  const [y, mo, d, hh, mm] = m.slice(1).map((x) => (x === undefined ? null : Number(x)))
  const at = new Date(Date.UTC(y, mo - 1, d))
  if (at.getUTCMonth() !== mo - 1 || at.getUTCDate() !== d || (hh ?? 0) > 23 || (mm ?? 0) > 59) return undefined
  const two = (n) => String(n).padStart(2, '0')
  return `${y}-${two(mo)}-${two(d)} ${hh === null ? (end ? '23:59' : '00:00') : `${two(hh)}:${two(mm)}`}`
}
const readDate = (text) => { const s = readStamp(text); return s ? s.slice(0, 10) : s }
/** How far a day is: "오늘", "3일 남음", "3일 지남". */
const leftText = (n) => (n === 0 ? t('act.today') : t(n < 0 ? 'left.past' : 'left.ahead', { n: Math.abs(n) }))

/** The day with its year when that is not the year of today or the one next to it. */
const dayNear = (s) => dayText(s, !!s && Math.abs(Number(s.slice(0, 4)) - Number((S?.today ?? s).slice(0, 4))) > 1)
/** What has to be done, from `what` and `vars` of a Due: "4회차 용선료 내기", "반선 30일 전 통지 보내기". */
function dueName({ what, vars = {} }) {
  const days = Number(vars.days ?? 0)
  const name = vars.name || (what.startsWith('notice') && vars.at ? t(`notice_name.${vars.at}${days ? '' : '_day'}`, { days }) : '')
  return t(`due.${what}`, { ...vars, name })
}
/** The same in a word or two, for a narrow column. */
const dueWord = (d) => (d.what === 'own' ? d.vars?.name ?? '' : ['laycan_end', 'last_redelivery'].includes(d.what) ? t(`due.${d.what}`) : t(`due_kind.${{ hire_in: 'hire', hire_out: 'hire', notice_send: 'notice', notice_get: 'notice' }[d.what] ?? 'option'}`))
/** A rate with what it is for: "12,500/일". What is not agreed yet says so. */
const rateText = (rate, unit) => (rate == null ? (unit ? t('turn.rate_open') : '') : t(`rate.${['day', 'month', 'ton', 'lump'].includes(unit) ? unit : 'none'}`, { v: num(rate) }))
/** The words of a side: a time charter is hired in or out, cargo is carried or shipped. */
const kindText = ({ kind, side, coa }) => `${t(coa ? 'kind.lifting' : kind === 'coa' ? 'kind.coa' : `kind.${kind}_short`)} · ${t(`side.${kind}_${side}`)}`

// ---------- pieces ----------
const STATUS_COLOR = { subjects: 'plain', pending: 'plain', opportunity: 'opportunity', target: 'target', enquiry: 'enquiry', offer: 'offer', confirmed: 'confirmed', delivered: 'confirmed', fixed: 'fixed', scheduled: 'scheduled', cancelled: 'cancelled', redelivered: 'cancelled', closed: 'cancelled', withdrawn: 'withdrawn' }
const pill = (status) => h('span', { class: 'pill', style: `--c:var(--s-${STATUS_COLOR[status]})` }, t(`status.${status}`))
const field = (label, ...inner) => h('label', { class: 'field' }, h('span', {}, label), inner)
const select = (value, options, onchange, extra = {}) => h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, text]) => h('option', { value: v, selected: v === value }, text)))
const segment = (value, options, onpick, label) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.map(([v, text, extra]) => h('button', { type: 'button', 'aria-pressed': v === value, onclick: () => onpick(v), ...extra }, text)))

/** A text field that offers what was written before and what other plugins know. `kind` is a field of `suggest`, or a function from what is typed to `{ rows: [{ name, sub? }] }`. */
function suggests(input, kind, onpick) {
  let turn = 0
  let close = null
  const look = async () => {
    const mine = ++turn
    const { rows } = await (typeof kind === 'function' ? kind(input.value) : call('suggest', { field: kind, q: input.value })).catch(() => ({ rows: [] }))
    if (mine !== turn || document.activeElement !== input) return
    close?.()
    close = null
    const some = rows.filter((r) => r.name !== input.value)
    if (!some.length) return
    const box = h('div', { role: 'listbox' }, some.map((r) => h('button', { type: 'button', role: 'option', tabindex: -1, 'aria-selected': false, onpointerdown: (e) => e.preventDefault(), onclick: () => pick(r) }, h('span', {}, r.name, r.from && h('small', {}, t(`from.${r.from}`)), r.sub && h('small', {}, r.sub)))))
    close = pop(input, box)
  }
  const pick = (r) => { input.value = r.name; close?.(); close = null; onpick(r.name, r) }
  input.setAttribute('autocomplete', 'off')
  let timer
  input.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(look, 180) })
  input.addEventListener('focus', look)
  input.addEventListener('blur', () => { turn++; close?.(); close = null })
  input.addEventListener('keydown', (e) => {
    if (!close || !document.querySelector('.pop')) return
    const all = [...document.querySelectorAll('.pop [role=option]')]
    const now = all.findIndex((b) => b.getAttribute('aria-selected') === 'true')
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      const next = (now + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length
      all.forEach((b, n) => b.setAttribute('aria-selected', n === next))
    } else if (e.key === 'Enter' && now >= 0) { e.preventDefault(); all[now].click() }
  })
  return input
}

// ---------- files ----------
/** The app copies a file of the data folder to the person's downloads. The preview does not answer, so it does not wait long. */
const saveFile = (file) => Promise.race([request('save_file', { file }), new Promise((done) => setTimeout(done, 5000))])
const CHUNK = 600 * 1024
/** Sends one file in pieces with `file.put` and gives its token. */
async function sendFile(file) {
  if (file.size > 20 * 1024 * 1024) throw new Error('error.file_big')
  if (file.path) return (await call('file.put', { path: file.path, name: file.name })).token
  const bytes = new Uint8Array(await file.arrayBuffer())
  let token = null
  for (let at = 0; at === 0 || at < bytes.length; at += CHUNK) {
    const part = bytes.subarray(at, at + CHUNK)
    let text = ''
    for (let i = 0; i < part.length; i += 8192) text += String.fromCharCode(...part.subarray(i, i + 8192))
    token = (await call('file.put', { token, name: file.name, data: btoa(text), last: at + CHUNK >= bytes.length })).token
  }
  return token
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const area = h('textarea', { value: text, style: 'position:fixed;opacity:0' })
    ;(dialogs.at(-1)?.box ?? document.body).append(area)
    area.select()
    document.execCommand('copy')
    area.remove()
  }
  say(t('act.copied'))
}

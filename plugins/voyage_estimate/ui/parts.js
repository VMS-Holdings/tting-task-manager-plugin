// What every screen here is built from: icons, buttons, numbers, times, the window over the sheet, menus and the cell that saves itself.
// Drawn after lucide (ISC); the ship is ours.
const ICONS = {
  back: '<path d="m15 18-6-6 6-6"/>', undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>', redo: '<path d="m15 14 5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>',
  down: '<path d="m6 9 6 6 6-6"/>', up: '<path d="m6 15 6-6 6 6"/>', right: '<path d="m9 6 6 6-6 6"/>', plus: '<path d="M12 5v14M5 12h14"/>', minus: '<path d="M5 12h14"/>',
  ship: '<path d="M3 17l2 4h14l2-4-9-3z"/><path d="M6 15V9h12v6M10 9V5h4v4"/>', swap: '<path d="M7 7h12l-3-3M17 17H5l3 3"/>', clock: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7v5l3.5 2"/>',
  lock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>', unlock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 7.5-2"/>',
  more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>', search: '<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4 4"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>', check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>', warn: '<path d="M12 4 3 19h18z"/><path d="M12 10v4M12 16.8v.2"/>',
  map: '<path d="M9 4 3 6.5v13L9 17l6 2.5 6-2.5v-13L15 6.5z"/><path d="M9 4v13M15 6.5v13"/>', mail: '<rect x="3.5" y="5.5" width="17" height="13" rx="2"/><path d="m4 7 8 6 8-6"/>',
  grip: '<path d="M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01"/>', anchor: '<circle cx="12" cy="5" r="2"/><path d="M12 7v13M5 13a7 7 0 0 0 14 0M9 10h6"/>',
  link: '<path d="M10 14a4 4 0 0 0 6 .5l3-3a4 4 0 0 0-6-6l-1.2 1.2"/><path d="M14 10a4 4 0 0 0-6-.5l-3 3a4 4 0 0 0 6 6l1.2-1.2"/>', file: '<path d="M7 3h7l5 5v13H7z"/><path d="M14 3v5h5"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6.5 7l1 13h9l1-13"/>', pencil: '<path d="M4 20l1-4L16 5l3 3L8 19z"/>', cog: '<circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1"/>',
}
const KIND_ICON = { voyage: 'ship', relet: 'swap', tc: 'clock' }
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name] ?? ''}</svg>`
  return span
}
/** An SVG element, or a whole tree of them: `draw('path', { d }, …children)`. */
function draw(tag, props = {}, ...children) {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag)
  for (const [k, v] of Object.entries(props)) if (v != null && v !== false) k.startsWith('on') ? node.addEventListener(k.slice(2), v) : node.setAttribute(k, v)
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c)
  return node
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: `btn ${cls}`, type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))

// ---------- numbers and times ----------
const NF = new Map()
/** A number with exactly `d` decimals, half away from zero. What is not known is a dash. */
function num(x, d = S.digits) {
  if (x == null || !Number.isFinite(x)) return '—'
  const key = `${lang}${d}`
  if (!NF.has(key)) NF.set(key, new Intl.NumberFormat(lang, { minimumFractionDigits: d, maximumFractionDigits: d }))
  const m = 10 ** d, r = Math.sign(x) * Math.round(Math.abs(x) * m * (1 + Number.EPSILON)) / m
  return NF.get(key).format(r === 0 ? 0 : r).replace('-', '−')
}
/** As many decimals as were written, for what the person typed. */
/** A number that the server wrote for people, in the way of the screen's language. */
const local = (s) => /^-?[\d,]+(\.\d+)?%?$/.test(s) ? new Intl.NumberFormat(lang, { minimumFractionDigits: (/\.(\d+)/.exec(s)?.[1] ?? '').length }).format(Number(s.replace(/[,%]/g, ''))) + (s.endsWith('%') ? '%' : '') : s
const plain = (x, most = 6) => x == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: most }).format(x)
const signed = (x, d) => x == null ? '—' : (Number(x) > 0 && !/^0([.,]0*)?$/.test(num(x, d)) ? '+' : '') + num(x, d)
const pct = (x, d = 1) => x == null ? '—' : `${num(x, d)}%`
/** Reads what a person writes as a number: `55,000`, `3.75%`, `1 200`. NaN when it is none. */
function readNum(text) {
  const s = String(text).trim()
  if (!s) return null
  const dec = new Intl.NumberFormat(lang).formatToParts(1.5).find((p) => p.type === 'decimal').value
  const clean = s.replace(/[%\s\u00a0\u202f']/g, '').replace('−', '-')
  const std = dec === ',' ? clean.replace(/\./g, '').replace(',', '.') : clean.replace(/,/g, '')
  return /^-?(\d+\.?\d*|\.\d+)$/.test(std) ? Number(std) : NaN
}
/** Whether the screen shows port time or UTC. */
const zoneOf = (tz) => S.utc || !tz ? 'UTC' : tz
function parts(at, tz) {
  const o = {}
  for (const p of new Intl.DateTimeFormat('en-CA', { timeZone: zoneOf(tz), year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).formatToParts(at)) o[p.type] = p.value
  return o
}
/** `01-10 13:06`, with the year when it is not `year`. */
function stamp(at, tz, year = new Date().getFullYear()) {
  if (at == null) return '—'
  const p = parts(at, tz)
  return `${Number(p.year) === year ? '' : `${p.year}-`}${p.month}-${p.day} ${p.hour}:${p.minute}${!tz && !S.utc ? ' UTC' : ''}`
}
/** What an `<input type="datetime-local">` takes, and what the server takes back (`Z` when the screen shows UTC). */
const toField = (at, tz) => { if (at == null) return ''; const p = parts(at, tz); return `${p.year}-${p.month}-${p.day}T${p.hour}:${p.minute}` }
const fromField = (v) => !v ? null : S.utc ? `${v}Z` : v
const day = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium' }).format(at)
const ago = (at) => { const a = new Date(at), n = new Date(); return a.toDateString() === n.toDateString() ? t('when.today') : new Date(n - 864e5).toDateString() === a.toDateString() ? t('when.yesterday') : new Intl.DateTimeFormat(lang, a.getFullYear() === n.getFullYear() ? { month: 'short', day: 'numeric' } : { dateStyle: 'medium' }).format(at) }
/** Good is green, bad is red, and nothing is plain. */
const tone = (x) => x == null || Math.abs(x) < 0.005 ? '' : x > 0 ? 'good' : 'poor'

// ---------- a line at the bottom ----------
let sayTimer
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: `said${error ? ' error' : ''}` }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'small')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** Something went to the trash: ten seconds to take it back. */
const sayGone = (text, back) => say(text, { act: [t('act.undo'), back], ms: 10000 })

// ---------- the window over the sheet ----------
const W = { open: null, was: null }
/**
 * One window at a time. `body` and `foot` are nodes; `dirty()` true asks before closing. Answers `{ redraw(body, foot), close(force) }`.
 */
function win({ title, w = 820, h: high = 460, body, foot, dirty = () => false, closed = () => {}, cls = '' }) {
  W.open?.close(true, true)
  W.was = document.activeElement
  const box = h('div', { class: 'body' }), bar = h('footer')
  /** `gone`: another window or place takes over, so there is nothing to go back to. */
  const close = async (force = false, gone = false) => {
    if (force !== true && dirty() && !await confirmAsk(t('win.drop_title'), t('win.drop_body'), t('win.drop'), true)) return
    if (W.open !== me) return
    W.open = null
    put('window')
    const back = W.was?.isConnected ? W.was : W.was?.id && byId(W.was.id)
    back && back.focus({ preventScroll: true })
    closed(gone)
  }
  const me = { close, redraw(b, f) { drawAround(() => { if (b) box.replaceChildren(...[b].flat(Infinity).filter(Boolean)); if (f) bar.replaceChildren(...[f].flat(Infinity).filter(Boolean)) }) } }
  const pane = h('div', { class: `win ${cls}`, id: 'win', role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: -1, style: `width:${w}px;height:${high}px` },
    h('header', {}, h('h2', {}, title), h('span', { class: 'gap' }), icoBtn('x', t('act.close'), () => close(), { id: 'win-close' })), box, bar)
  pane.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !e.isComposing && !M.open) { e.stopPropagation(); close() }
    if (e.key !== 'Tab') return
    const all = [...pane.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
    const end = e.shiftKey ? all[0] : all.at(-1)
    if (document.activeElement === end || document.activeElement === pane && e.shiftKey) { e.preventDefault(); (e.shiftKey ? all.at(-1) : all[0])?.focus() }
  })
  W.open = me
  put('window', h('div', { class: 'veil', onmousedown: (e) => { if (e.target === e.currentTarget) close() } }, pane))
  me.redraw(body ?? [], foot ?? [])
  ;(box.querySelector('input:not([readonly]), textarea, select') ?? pane).focus({ preventScroll: true })
  return me
}

// ---------- menus ----------
const M = { open: null }
/** `items`: `[label, run, { icon, id, danger, on, off }]`, `null` for a line, or a node. Opens under `anchor`. */
function menu(anchor, items) {
  M.open?.()
  const close = (back) => { M.open = null; box.remove(); removeEventListener('mousedown', away, true); anchor.setAttribute('aria-expanded', 'false'); if (back) anchor.focus() }
  const away = (e) => { if (!box.contains(e.target) && !anchor.contains(e.target)) close() }
  const box = h('div', { class: 'menu', role: 'menu' }, items.map((it) => !it ? h('hr') : it instanceof Node ? it
    : h('button', { type: 'button', role: it[2]?.on != null ? 'menuitemradio' : 'menuitem', 'aria-checked': it[2]?.on, id: it[2]?.id, class: it[2]?.danger ? 'poor' : '', disabled: it[2]?.off, onclick: () => { close(); it[1]() } },
      it[2]?.icon && svg(it[2].icon, 15), h('span', {}, it[0]), it[2]?.on && svg('check', 14))))
  box.addEventListener('keydown', (e) => {
    const all = [...box.querySelectorAll('button:not(:disabled)')], n = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.stopPropagation(); close(true) }
    const to = { ArrowDown: n + 1, ArrowUp: n - 1, Home: 0, End: all.length - 1 }[e.key]
    if (to != null) { e.preventDefault(); all.at(to % all.length)?.focus() }
  })
  document.body.append(box)
  const r = anchor.getBoundingClientRect(), b = box.getBoundingClientRect()
  box.style.left = `${Math.max(8, Math.min(r.left, innerWidth - b.width - 8))}px`
  box.style.top = `${r.bottom + b.height + 8 > innerHeight && r.top > b.height + 8 ? r.top - b.height - 4 : r.bottom + 4}px`
  anchor.setAttribute('aria-expanded', 'true')
  M.open = close
  setTimeout(() => addEventListener('mousedown', away, true))
  box.querySelector('button:not(:disabled)')?.focus()
}
const menuBtn = (text, items, cls = '', extra = {}) => h('button', { class: `btn ${cls}`, type: 'button', 'aria-haspopup': 'menu', 'aria-expanded': false, onclick: (e) => menu(e.currentTarget, items()), ...extra }, text, svg('down', 14))

// ---------- a cell ----------
/** What somebody else wrote where the person was writing: path -> { now, mine }. */
const CLASH = new Map()
/** What the body held when the person began to write in a cell: a redraw meanwhile must not hide that somebody else changed it. */
const BASE = new Map()
/** Keeps a field when the person leaves it. The browser tells no change of a text that a redraw moved into a new field. */
function leaving(field, path, keep) {
  field.addEventListener('input', () => { if (!BASE.has(path)) BASE.set(path, at_(S.data?.body, path)) })
  field.addEventListener('change', () => keep(field.value))
  field.addEventListener('blur', () => {
    if (!field.isConnected || document.activeElement === field) return
    if (!field.validity.badInput) keep(field.value)
    BASE.delete(path)
  })
}
/**
 * A cell of a sheet. It saves when the person leaves it or presses Enter.
 * `kind`: num · pct · text · time · select · check. `save(value, path)` returns a promise; `ro` shows it as worked out.
 */
function cell({ path, value, kind = 'num', label, ph = '', save, ro = false, tz = '', options = [], most = 80, digits, min = 0, list = null, cls = '' }) {
  const right = ['num', 'pct', 'time'].includes(kind)
  const show = (v) => v == null ? '' : kind === 'num' ? (digits == null ? plain(v) : num(v, digits)) : kind === 'pct' ? `${plain(v)}%` : kind === 'time' ? (typeof v === 'string' ? v.replace(/Z$/, '') : toField(v, tz)) : String(v)
  const told_ = (v) => (kind !== 'time' || v == null ? show(v) : typeof v === 'string' ? show(v).replace('T', ' ') : stamp(v, tz)) || t('clash.empty')
  if (ro) return h('span', { class: `calc ${right ? 'r num' : ''} ${cls}`, 'aria-label': label && `${label}, ${t('cell.worked_out')}` }, kind === 'time' ? stamp(value, tz) : show(value) || '—')
  let held = value
  const keep = async (raw) => {
    let v = raw
    if (kind === 'num' || kind === 'pct') {
      v = readNum(raw)
      if (Number.isNaN(v) || (v != null && min != null && v < min)) { field.value = show(held); return say(t(Number.isNaN(v) ? 'bad.number' : 'bad.range'), { error: true }) }
    }
    if (kind === 'time') v = fromField(raw)
    if (kind === 'text') v = raw.trim()
    if (v === held || (v === '' && held == null) || (right && raw === show(held))) return
    const was = held
    held = v
    try { await save(v, path) } catch (e) { held = was; sayError(e); if (field.isConnected) field.focus() }
  }
  let field
  if (kind === 'select') field = h('select', { class: 'in', 'aria-label': label, onchange: (e) => keep(e.target.value || null) }, options.map(([v, text]) => h('option', { value: v ?? '', selected: v === value }, text)))
  else if (kind === 'check') field = h('input', { type: 'checkbox', checked: value, 'aria-label': label, onchange: (e) => keep(e.target.checked) })
  else {
    field = h('input', { class: 'in', type: kind === 'time' ? 'datetime-local' : 'text', value: show(value), placeholder: ph, 'aria-label': label, maxlength: kind === 'text' ? most : null, inputmode: right && kind !== 'time' ? 'decimal' : null, autocomplete: 'off', spellcheck: 'false' })
    field.addEventListener('focus', () => { if (kind !== 'time') field.select() })
    leaving(field, path, keep)
    field.addEventListener('keydown', (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter') { e.preventDefault(); step(field, 1) }
      if (kind !== 'time' && !list && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); same(field, e.key === 'ArrowDown' ? 1 : -1) }
      if (e.key === 'Escape' && field.value !== show(held)) { e.stopPropagation(); field.value = show(held) }
    })
    list?.(field, keep)
  }
  const clash = CLASH.get(path)
  return h('div', { class: `cell ${right ? 'r num' : ''} ${cls}`, 'data-id': path }, field, clash && h('div', { class: 'clash', role: 'alert' },
    h('span', {}, t('clash.now', { now: told_(clash.now) })),
    btn(t('clash.theirs', { now: told_(clash.now) }), () => { CLASH.delete(path); redraw() }, 'small'),
    btn(t('clash.mine', { mine: told_(clash.mine) }), async () => { CLASH.delete(path); try { await save(clash.mine, path, true) } catch (e) { sayError(e) } }, 'small main')))
}
const fields = (root) => [...root.querySelectorAll('.in')].filter((x) => x.offsetParent && !x.disabled)
/** Enter goes to the next cell, as Tab does. */
function step(field, by) { const all = fields(field.closest('#win') ?? byId('app')); const to = all[all.indexOf(field) + by]; to ? to.focus() : field.blur() }
/** Up and down stay in the column. */
function same(field, by) {
  const td = field.closest('td'), row = td?.closest('tr')
  for (let r = by > 0 ? row?.nextElementSibling : row?.previousElementSibling; r; r = by > 0 ? r.nextElementSibling : r.previousElementSibling) {
    const to = r.children[td.cellIndex]?.querySelector('.in')
    if (to) return to.focus()
  }
}

/** Offers names from the server under a text cell: `list: suggest((q) => rows, (row) => [name, small])`. */
function suggest(find, look, picked = (row) => look(row)[0]) {
  return (field, keep) => {
    let box = null, rows = [], at = -1, turn = 0
    const close = () => { box?.remove(); box = null; at = -1 }
    const take = (n) => { const v = picked(rows[n]); close(); field.value = v; keep(v) }
    const show = async () => {
      const mine = ++turn
      const got = await find(field.value.trim()).catch(() => [])
      if (mine !== turn || document.activeElement !== field) return
      rows = got.slice(0, 8)
      box?.remove()
      box = null
      if (!rows.length) return
      box = h('div', { class: 'menu', role: 'listbox' }, rows.map((r, n) => { const [a, b] = look(r); return h('button', { type: 'button', role: 'option', tabindex: -1, 'aria-selected': n === at, onmousedown: (e) => { e.preventDefault(); take(n) } }, h('span', {}, a), b && h('small', { class: 'dim' }, b)) }))
      document.body.append(box)
      const r = field.getBoundingClientRect(), high = box.offsetHeight
      Object.assign(box.style, { left: `${Math.min(r.left, innerWidth - box.offsetWidth - 8)}px`, top: `${r.bottom + high > innerHeight ? r.top - high - 2 : r.bottom + 2}px`, minWidth: `${r.width}px` })
    }
    field.addEventListener('input', () => { at = -1; show() })
    field.addEventListener('blur', () => { turn++; close() })
    field.addEventListener('keydown', (e) => {
      if (!box || e.isComposing) return
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); at = (at + (e.key === 'ArrowDown' ? 1 : -1) + rows.length) % rows.length; [...box.children].forEach((x, n) => x.setAttribute('aria-selected', n === at)) }
      if (e.key === 'Escape') { e.stopImmediatePropagation(); close() }
      if (e.key === 'Enter' && at >= 0) { e.preventDefault(); e.stopImmediatePropagation(); take(at); step(field, 1) }
    }, true)
  }
}
const ports = suggest(async (q) => (await call('ports.list', { q, limit: 8 })).rows, (p) => [p.name, p.country])

/** Makes the children of `box` that match `sel` change places by dragging `grip`. `moved(id, to)` gets the new index. */
function sortable(box, sel, grip, moved) {
  let row = null
  box.addEventListener('pointerdown', (e) => {
    if (!e.target.closest(grip) || e.button) return
    row = e.target.closest(sel)
    if (!row) return
    const from = [...box.querySelectorAll(sel)].indexOf(row), sx = e.clientX, sy = e.clientY
    let on = false, to = from
    const move = (m) => {
      if (!on && Math.hypot(m.clientX - sx, m.clientY - sy) < 5) return
      on = true
      row.classList.add('lifted')
      const all = [...box.querySelectorAll(sel)], over = all.findIndex((x) => { const r = x.getBoundingClientRect(); return m.clientX >= r.left && m.clientX <= r.right && m.clientY >= r.top && m.clientY <= r.bottom })
      if (over >= 0) { to = over; all.forEach((x, n) => { x.classList.toggle('drop-before', n === to && to < from); x.classList.toggle('drop-after', n === to && to > from) }) }
    }
    const up = () => {
      removeEventListener('pointermove', move)
      removeEventListener('pointerup', up)
      row?.classList.remove('lifted')
      box.querySelectorAll('.drop-before, .drop-after').forEach((x) => x.classList.remove('drop-before', 'drop-after'))
      if (on) { const eat = (c) => { c.stopPropagation(); c.preventDefault() }; addEventListener('click', eat, true); setTimeout(() => removeEventListener('click', eat, true)); if (to !== from) moved(row.dataset.id, to) }
      row = null
    }
    addEventListener('pointermove', move)
    addEventListener('pointerup', up)
  })
}
/** The app copies a file the server made into the person's downloads. The preview has nobody to answer. */
async function saveFile(file) {
  const answer = await Promise.race([request('save_file', { file }).then(() => 'saved', (e) => { throw e }), new Promise((r) => setTimeout(() => r('silent'), 8000))])
  if (answer === 'saved') say(t('paper.saved'))
}
const tabbar = (tabs, on, pick, cls = 'seg') => h('div', { class: cls, role: 'tablist' }, tabs.map(([key, text, extra]) => h('button', { type: 'button', role: 'tab', 'aria-selected': key === on, onclick: () => pick(key), ...extra }, text)))

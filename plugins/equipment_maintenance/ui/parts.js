// What every screen of this plugin draws with: buttons, marks, windows, forms, menus and charts. `S` is what the server keeps.
let S = null
const VIEWS = {}
const FORMS = {}

// ---------- buttons ----------
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const linkBtn = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const gap = () => h('span', { class: 'gap' })
/** Turns a button into a waiting one while `work` runs. */
async function busy(button, work) {
  if (button.disabled) return
  const wide = button.offsetWidth, kept = [...button.childNodes]
  button.disabled = true
  button.style.minWidth = wide + 'px'
  button.replaceChildren(spin())
  try { return await work() } catch (e) { sayError(e) } finally { button.disabled = false; button.style.minWidth = ''; button.replaceChildren(...kept) }
}

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, act ? 8000 : ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- finding ----------
const byIdIn = (list, id) => list?.find((x) => x.id === id) ?? null
const nameOf = (list, id) => byIdIn(S.names[list], id)?.name ?? ''
const assetOf = (id) => byIdIn(S.assets, id)
const partOf = (id) => byIdIn(S.parts, id)
const workOf = (id) => byIdIn(S.works, id)
/** Whether every word is in one of the texts. */
function has(words, ...texts) {
  const all = texts.flat().filter(Boolean).join('\n').toLowerCase()
  return words.toLowerCase().split(/\s+/).filter(Boolean).every((w) => all.includes(w))
}

// ---------- writing numbers and times ----------
const money = (n) => n == null ? '–' : new Intl.NumberFormat(lang, { style: 'currency', currency: S.prefs.currency, currencyDisplay: 'narrowSymbol', minimumFractionDigits: 0, maximumFractionDigits: Math.max(S.prefs.digits, n % 1 ? 2 : 0) }).format(n)
const num = (n, most = 4) => n == null ? '–' : new Intl.NumberFormat(lang, { maximumFractionDigits: most }).format(n)
const qty = (n, unit) => n == null ? '–' : `${num(n, 2)}${unit ? (lang === 'ko' || lang === 'ja' || lang === 'zh-Hans' ? '' : ' ') + unit : ''}`
const dateOf = (ymd) => { const [y, m, d] = ymd.split('-').map(Number); return new Date(y, m - 1, d) }
const ymd = (d) => { d = new Date(d); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }
const sameYear = (d) => d.getFullYear() === new Date().getFullYear()
/** A day as text: Jan 9, with the year when it is not this one. */
const dayText = (v) => { if (v == null) return '–'; const d = typeof v === 'string' ? dateOf(v) : new Date(v); return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(sameYear(d) ? {} : { year: 'numeric' }) }).format(d) }
const timeText = (ms) => new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(ms)
const daysFrom = (v) => Math.round((dateOf(typeof v === 'string' ? v : ymd(v)) - dateOf(ymd(Date.now()))) / 864e5)
const relative = (n, unit) => new Intl.RelativeTimeFormat(lang, { numeric: 'auto' }).format(n, unit)
/** A moment as text: today 08:12, yesterday 17:00, Jan 2 09:30. */
const when = (ms) => { if (ms == null) return '–'; const n = daysFrom(ms); return `${Math.abs(n) <= 1 ? relative(n, 'day') : dayText(ms)} ${timeText(ms)}` }
/** How long ago: 12 minutes ago. */
function ago(ms) {
  const min = Math.round((ms - Date.now()) / 6e4)
  if (min >= 0) return relative(0, 'second')
  if (min > -60) return relative(min, 'minute')
  if (Math.abs(min) < 1440) return relative(Math.round(min / 60), 'hour')
  return Math.abs(min) < 43200 ? relative(Math.round(min / 1440), 'day') : dayText(ms)
}
const unitText = (n, unit) => new Intl.NumberFormat(lang, { style: 'unit', unit, unitDisplay: lang === 'ko' || lang === 'ja' || lang === 'zh-Hans' ? 'long' : 'short', maximumFractionDigits: 1 }).format(n)
/** A length of time: 3 days 4 hr, 50 min. */
function lasting(ms) {
  if (ms == null) return '–'
  const min = Math.round(ms / 6e4)
  if (min < 60) return unitText(min, 'minute')
  if (min < 2880) { const m = min % 60; return unitText(Math.floor(min / 60), 'hour') + (m ? ' ' + unitText(m, 'minute') : '') }
  const hours = Math.round(min / 60) % 24
  return unitText(Math.floor(Math.round(min / 60) / 24), 'day') + (hours ? ' ' + unitText(hours, 'hour') : '')
}
const hours = (n) => n == null ? '–' : unitText(n, 'hour')

// ---------- marks ----------
const pill = (text, color = '', icon = null) => h('span', { class: 'pill ' + color }, icon && svg(icon, 12), text)
const dot = (color) => h('span', { class: 'dot ' + color, 'aria-hidden': 'true' })
const REQUEST_LOOK = { pending: ['amber', 'pending'], approved: ['blue', 'done'], rejected: ['', 'x'], done: ['green', 'done'], cancelled: ['', 'x'] }
const WORK_LOOK = { open: ['', 'open'], hold: ['amber', 'hold'], doing: ['blue', 'doing'], done: ['green', 'done'], cancelled: ['', 'x'] }
const ORDER_LOOK = { waiting: ['amber', 'pending'], approved: ['blue', 'done'], rejected: ['', 'x'], partial: ['sky', 'in'], received: ['violet', 'in'], done: ['green', 'done'], cancelled: ['', 'x'] }
const ALERT_LOOK = { review: ['red', 'eye'], needed: ['amber', 'warn'], open: ['blue', 'work'], watching: ['sky', 'eye'], checking: ['violet', 'clock'], solved: ['green', 'done'], dismissed: ['', 'x'] }
const RISK_LOOK = { none: '', low: 'green', medium: 'amber', high: 'red', top: 'red' }
const requestPill = (s) => pill(t('request_status.' + s), ...REQUEST_LOOK[s])
const workPill = (s) => pill(t('work_status.' + s), ...WORK_LOOK[s])
const orderPill = (s) => pill(t('order_status.' + s), ...ORDER_LOOK[s])
const alertPill = (s) => pill(t('alert_status.' + s), ...ALERT_LOOK[s])
const riskPill = (r) => pill(t('risk.' + r), RISK_LOOK[r], r === 'high' || r === 'top' ? 'warn' : null)
/** The state of an asset, or of one line of its record. */
function stateLook(a) { return a.state === 'up' ? ['green', t('state.up')] : a.state === 'off' ? ['', t('state.off')] : [a.planned ? 'sky' : 'red', t(a.planned ? 'state.planned' : 'state.unplanned')] }
const statePill = (a, reason = true) => { const [color, text] = stateLook(a); return h('span', { class: 'pill ' + color }, dot(color || 'none'), h('span', { class: 'cut' }, text + (reason && a.reason ? `: ${a.reason}` : ''))) }
const PRIO = { high: 'red', medium: 'amber', low: 'green', none: 'none' }
const prio = (p) => h('span', { class: 'prio' }, dot(PRIO[p]), t('priority.' + p))
const sampled = (x) => x.sample && h('span', { class: 'sampled' }, t('common.sample'))
const face = (name) => h('span', { class: 'face', title: name, 'aria-label': name, role: 'img' }, [...name.trim()][0]?.toUpperCase() ?? '?')
const faces = (ids) => h('span', { class: 'faces' }, ids.slice(0, 3).map((id) => face(nameOf('people', id))), ids.length > 3 && h('span', { class: 'face' }, '+' + (ids.length - 3)))
/** The photo of a record or its drawing. `shape`: round for a request, soft for a part. */
const picture = (x, shape = '') => x.thumb ? h('span', { class: 'art ' + shape }, h('img', { src: x.thumb, alt: '' })) : art(x.art, shape)
/** One pair of a `dl.kv`. */
const kv = (label, ...value) => h('div', {}, h('dt', {}, label), h('dd', {}, value.flat().some((v) => v != null && v !== false && v !== '') ? value : '–'))
const goneAsset = (id) => { const a = id != null && S.trash.assets.find((x) => x.id === id); return a ? t('common.deleted_named', { name: a.name }) : null }
const assetLink = (id) => { const a = assetOf(id); return a ? linkBtn(a.name, () => go('assets', id)) : goneAsset(id) }

// ---------- menus ----------
let menuOpen = null
function closeMenu() { menuOpen?.node.remove(); const from = menuOpen?.from; menuOpen = null; from?.setAttribute('aria-expanded', 'false'); return from }
/**
 * items: [{ text, icon, on(chosen), act, danger, cap }]. `search` adds a field, `create(text)` a line to make what is not there,
 * `multi` keeps the menu open and shows what is chosen.
 */
function openMenu(from, items, { search = false, create = null, multi = false, empty = null } = {}) {
  if (menuOpen?.from === from) return closeMenu()
  closeMenu()
  const list = h('div', { role: 'listbox', 'aria-multiselectable': multi })
  const field = search && h('input', { class: 'input', type: 'text', 'aria-label': t('common.search'), placeholder: t('common.search'), oninput: () => fill() })
  const node = h('div', { class: 'menu', onkeydown: keys }, field, list)
  function fill() {
    const words = field ? field.value.trim() : ''
    const shown = items.filter((i) => !words || (!i.cap && has(words, i.text, i.more))).slice(0, 200)
    const exact = items.some((i) => i.text?.toLowerCase() === words.toLowerCase())
    list.replaceChildren(...shown.map((i) => i.cap ? h('div', { class: 'cap' }, i.cap) : h('button', { type: 'button', role: 'option', 'aria-selected': !!i.on, class: i.danger ? 'redtext' : '', onclick: () => press(i) },
      multi || i.on != null ? h('span', { style: 'width:14px;display:inline-flex' }, i.on && svg('done', 14)) : null, i.icon && (typeof i.icon === 'string' ? svg(i.icon, 15) : i.icon.cloneNode(true)), h('span', { class: 'cut' }, i.text), i.more && h('span', { class: 'tiny cut' }, i.more))),
    ...(create && words && !exact ? [h('button', { type: 'button', role: 'option', 'aria-selected': false, onclick: async () => { closeMenu(); try { await create(words) } catch (e) { sayError(e) } } }, svg('plus', 14), h('span', { class: 'cut' }, t('common.make_named', { name: words })))] : []),
    ...(!shown.length && !(create && words) ? [h('div', { class: 'cap' }, empty ?? t('common.nothing_found'))] : []))
  }
  function press(i) {
    if (multi) { i.on = !i.on; i.act?.(i.on); fill(); return }
    closeMenu()?.focus?.()
    i.act?.()
  }
  function keys(e) {
    const all = [...node.querySelectorAll('input, button')]
    const at = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.stopPropagation(); closeMenu()?.focus?.() }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all.at((at + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length)?.focus() }
    if (e.key === 'Enter' && e.target === field && !e.isComposing) { e.preventDefault(); list.querySelector('button')?.click() }
  }
  fill()
  document.body.append(node)
  from.setAttribute('aria-expanded', 'true')
  menuOpen = { node, from }
  const r = from.getBoundingClientRect(), m = node.getBoundingClientRect()
  node.style.left = Math.max(8, Math.min(r.left, innerWidth - m.width - 8)) + 'px'
  node.style.top = (r.bottom + m.height + 8 > innerHeight && r.top > m.height + 8 ? r.top - m.height - 4 : Math.min(r.bottom + 4, innerHeight - m.height - 8)) + 'px'
  ;(field || node.querySelector('button'))?.focus()
}
addEventListener('pointerdown', (e) => { if (menuOpen && !menuOpen.node.contains(e.target) && !menuOpen.from.contains(e.target)) closeMenu() }, true)
addEventListener('resize', closeMenu)
const moreBtn = (items, extra = {}) => icoBtn('more', t('common.more'), (e) => openMenu(e.currentTarget, items.filter(Boolean)), { 'aria-haspopup': 'menu', ...extra })

/** A filter: `chosen` is an array the screen keeps. `options`: [{ id, text, icon, more }]. */
function filterChip(label, icon, options, chosen, change) {
  const names = options.filter((o) => chosen.includes(o.id)).map((o) => o.text)
  return h('button', { class: 'chip', type: 'button', 'aria-pressed': !!names.length, 'aria-haspopup': 'listbox', onclick: (e) => openMenu(e.currentTarget, options.map((o) => ({ ...o, on: chosen.includes(o.id), act: (on) => { on ? chosen.push(o.id) : chosen.splice(chosen.indexOf(o.id), 1); change() } })), { multi: true, search: options.length > 8 }) },
    svg(icon, 14), names.length ? h('span', { class: 'cut' }, names.length > 1 ? t('common.and_more', { name: names[0], n: names.length - 1 }) : names[0]) : label)
}
const optionsOf = (list) => S.names[list].map((x) => ({ id: x.id, text: x.name }))
const assetOptions = () => S.assets.map((a) => ({ id: a.id, text: a.name, more: a.code }))
const enumOptions = (space, values) => values.map((v) => ({ id: v, text: t(`${space}.${v}`) }))
/** Two or three views of the same list. */
const segment = (options, now, change) => h('div', { class: 'seg', role: 'group' }, options.map(([id, icon, text]) => h('button', { type: 'button', id: 'view-' + id, 'aria-pressed': id === now, onclick: () => change(id) }, icon && svg(icon, 14), text)))
const tabs = (options, now, change) => h('div', { class: 'tabs', role: 'tablist' }, options.map(([id, text]) => h('button', { type: 'button', role: 'tab', id: 'tab-' + id, 'aria-selected': id === now, onclick: () => change(id) }, text)))

// ---------- windows ----------
const WINDOWS = []
/**
 * Opens a window over the screen. `body` and `foot` give nodes and are drawn again by `win.draw()`.
 * kind: sheet (from the right, 560 wide) or dialog. size: '' | 'wide' | 'widest'. `dirty()` true asks before it is closed.
 */
function openWindow({ title, kind = 'sheet', size = '', body, foot = null, dirty = () => false, submit = null, closed = null, marks = null }) {
  const before = document.activeElement
  const at = h('div', { class: 'wbody' }), below = h('div', { class: 'wfoot' }), name = h('h2', { id: 'wt' + (WINDOWS.length + 1) }, title), extra = h('span', { class: 'who' })
  const box = h('section', { class: `${kind} ${size}`, role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': name.id }, h('header', { class: 'whead' }, name, extra, icoBtn('x', t('common.close'), () => win.close(), { id: 'close' })), at, foot && below)
  const veil = h('div', { class: 'veil', onpointerdown: (e) => { if (e.target === veil) win.close() } }, box)
  const flat = (x) => [x].flat(Infinity).filter((n) => n != null && n !== false)
  const win = {
    box, submit,
    draw() { if (TYPED.composing) return TYPED.composing.then(() => { if (WINDOWS.includes(win)) win.draw() }); drawAround(() => { extra.replaceChildren(...flat(marks?.())); at.replaceChildren(...flat(body(win))); if (foot) below.replaceChildren(...flat(foot(win))) }) },
    title(text) { name.textContent = text },
    async close(sure = false) {
      if (!sure && dirty() && !(await confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave'), true))) return false
      const i = WINDOWS.indexOf(win)
      if (i < 0) return true
      WINDOWS.splice(i, 1)
      veil.remove()
      marksTop()
      if (before?.isConnected) before.focus({ preventScroll: true })
      closed?.()
      return true
    },
  }
  WINDOWS.push(win)
  byId('windows').append(veil)
  marksTop()
  win.draw()
  ;(at.querySelector('[data-first]') ?? at.querySelector('input:not([type=file]), textarea, select, button') ?? below.querySelector('button'))?.focus({ preventScroll: true })
  return win
}
/** Only the window on top can be pressed, and only it holds the ids `close` and `save`. */
function marksTop() {
  const veils = [...byId('windows').children]
  veils.forEach((v, i) => { v.inert = i < veils.length - 1; for (const b of v.querySelectorAll('#close, #save, [data-was]')) { const id = b.dataset.was ?? b.id; b.dataset.was = id; if (i < veils.length - 1) b.removeAttribute('id'); else b.id = id } })
  byId('app').inert = veils.length > 0
}
addEventListener('keydown', (e) => {
  const win = WINDOWS.at(-1)
  if (!win || e.isComposing) return
  if (e.key === 'Escape' && !e.defaultPrevented) { e.preventDefault(); win.close() }
  if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); win.submit?.() }
})

// ---------- forms ----------
let fieldNo = 0
/** A field with its label. `wrong` is the text of a mistake. */
const field = (label, control, { need = false, wrong = null, hint = null, extra = null, key = null } = {}) => {
  if (!control.id) control.id = 'f' + ++fieldNo
  return h('div', { class: 'field' + (wrong ? ' wrong' : ''), 'data-key': key }, h('label', { class: 'lab', for: control.id }, label, need && h('span', { class: 'req', 'aria-hidden': 'true' }, '*'), extra), control, hint && h('span', { class: 'tiny' }, hint), wrong && h('span', { class: 'err', role: 'alert' }, wrong))
}
/**
 * A form in a window. `v` holds the values and the fields write into it.
 * fields(f) draws them with f.text, f.area, f.number, f.pick, f.many, f.day, f.moment, f.choose, f.toggle, f.files; `key` is the name in `v`.
 * save(v, force) sends it and gives the server's answer. A conflict and what is wrong are shown here. Gives the window.
 */
function openForm({ title, v, need = [], fields, save, done = null, kind = 'sheet', size = '', word = null, before = null }) {
  // A new record does not begin with a machine that was deleted meanwhile.
  if (v.id == null && v.asset != null && !assetOf(v.asset)) v.asset = null
  const first = JSON.stringify(v), wrong = {}, ai = new Set(), touched = new Set()
  let clash = null, saving = false
  const set = (key, value, redraw = true) => { v[key] = value; ai.delete(key); touched.add(key); if (wrong[key]) delete wrong[key]; else if (!redraw) return; win.draw() }
  const look = (key, label, control, o = {}) => { if (ai.has(key)) control.classList.add('byai'); return field(label, control, { key, need: need.includes(key), wrong: wrong[key], ...o, extra: [ai.has(key) && pill(t('common.by_ai'), 'violet', 'ai'), o.extra] }) }
  const input = (key, label, type, o) => look(key, label, h('input', { class: 'input', type: 'text', id: o.id, maxlength: o.max ?? 255, placeholder: o.placeholder, 'data-first': o.first, value: v[key] ?? '', ...type, oninput: (e) => { set(key, type.read ? type.read(e.target.value) : e.target.value, false); o.change?.() } }), o)
  const f = {
    v, set, ai, touched, wrong,
    text: (key, label, o = {}) => input(key, label, {}, o),
    area: (key, label, o = {}) => look(key, label, h('textarea', { class: 'input', id: o.id, rows: o.rows ?? 3, maxlength: o.max ?? 4000, placeholder: o.placeholder, 'data-first': o.first, value: v[key] ?? '', oninput: (e) => set(key, e.target.value, false) }), o),
    number: (key, label, o = {}) => input(key, label, { type: 'number', step: o.step ?? 'any', min: o.min, inputmode: 'decimal', read: (s) => s === '' ? null : Number(s) }, o),
    day: (key, label, o = {}) => look(key, label, h('input', { class: 'input', type: 'date', value: v[key] ?? '', max: o.max, onchange: (e) => set(key, e.target.value || null, false) }), o),
    /** Milliseconds. */
    moment: (key, label, o = {}) => look(key, label, h('input', { class: 'input', type: 'datetime-local', value: v[key] ? `${ymd(v[key])}T${new Date(v[key]).toTimeString().slice(0, 5)}` : '', onchange: (e) => set(key, e.target.value ? new Date(e.target.value).getTime() : null, false) }), o),
    /** One of a few, as buttons. options: [[value, text]] */
    choose: (key, label, options, o = {}) => look(key, label, h('div', { class: 'seg', role: 'group', 'aria-label': label, style: 'align-self:flex-start;flex-wrap:wrap' }, options.map(([id, text]) => h('button', { type: 'button', 'aria-pressed': v[key] === id, onclick: () => { set(key, id); o.change?.() } }, text))), o),
    toggle: (key, label, o = {}) => h('label', { class: 'who' }, h('input', { type: 'checkbox', checked: !!v[key], onchange: (e) => { set(key, e.target.checked); o.change?.() } }), label),
    /** One of many. options: () => [{ id, text, more }]; make(name) gives a new id. */
    pick: (key, label, options, o = {}) => {
      const now = options().find((x) => x.id === v[key]) ?? (key === 'asset' && goneAsset(v.asset) ? { text: goneAsset(v.asset) } : null)
      const b = h('button', { class: 'input who', type: 'button', id: o.id, 'aria-haspopup': 'listbox', onclick: (e) => openMenu(e.currentTarget, [...(v[key] != null && !need.includes(key) ? [{ text: t('common.none'), icon: 'x', act: () => { set(key, null); o.change?.() } }] : []), ...options().map((x) => ({ ...x, on: x.id === v[key], act: x.act ?? (async () => { try { set(key, x.take ? await x.take() : x.id); o.change?.() } catch (e) { sayError(e) } }) }))], { search: true, create: o.make && (async (name) => { set(key, await o.make(name)); o.change?.() }) }) }, h('span', { class: 'cut gap' + (now ? '' : ' sub') }, now?.text ?? o.placeholder ?? t('common.choose')), svg('down', 14))
      return look(key, label, b, o)
    },
    many: (key, label, options, o = {}) => {
      const all = options(), names = v[key].map((id) => all.find((x) => x.id === id)?.text).filter(Boolean)
      const flip = (id, on) => set(key, on ? [...v[key], id] : v[key].filter((x) => x !== id))
      return look(key, label, h('button', { class: 'input who', type: 'button', 'aria-haspopup': 'listbox', onclick: (e) => { const from = e.currentTarget; openMenu(from, options().map((x) => ({ ...x, on: v[key].includes(x.id), act: async (on) => { try { flip(x.take ? await x.take() : x.id, on) } catch (e) { sayError(e) } } })), { search: true, multi: true, create: o.make && (async (name) => flip(await o.make(name), true)) }) } }, h('span', { class: 'cut gap' + (names.length ? '' : ' sub') }, names.join(', ') || o.placeholder || t('common.choose')), svg('down', 14)), o)
    },
    /** `v[key]` is an array of `F`. */
    files: (key, label, o = {}) => look(key, label, filesField(v[key], (list) => set(key, list)), o),
    /** Values of a draft: only into fields the person has not written in. `by`: the ones the model gave are marked. */
    suggest(values, by = 'model') { for (const [k, x] of Object.entries(values)) if (!touched.has(k) && x != null && x !== '') { v[k] = x; if (by === 'model') ai.add(k); else ai.delete(k); delete wrong[k] } win.draw() },
  }
  async function send(force = false) {
    if (saving) return
    // A mistake may have been put right in another field, so everything is looked at anew.
    for (const k of Object.keys(wrong)) delete wrong[k]
    for (const k of need) if (v[k] == null || v[k] === '' || (Array.isArray(v[k]) && !v[k].length)) wrong[k] = t('common.needed')
    if (Object.keys(wrong).length) { win.draw(); win.box.querySelector('.field.wrong .input')?.focus(); return }
    saving = true; win.draw()
    try {
      const out = await save(v, force)
      if (out?.conflict || out?.gone) { clash = out; return }
      if (out === false) return
      await win.close(true)
      await load()
      done?.(out, v)
    } catch (e) {
      const key = /bad\.([a-z_]+)/.exec(String(e?.message ?? e))?.[1]
      if (key && key in v) wrong[key] = t('bad.' + key); else sayError(e)
    } finally { saving = false; if (WINDOWS.includes(win)) win.draw() }
  }
  function clashed() {
    if (!clash) return null
    if (clash.gone) return h('div', { class: 'note red' }, svg('warn'), h('span', { class: 'gap' }, t('common.gone_meanwhile')), 'id' in v && btn(t('common.make_new'), () => { delete v.id; delete v.version; clash = null; send() }, 'small'))
    const was = JSON.parse(first), theirs = Object.keys(v).filter((k) => k in clash.now && !['version', 'files', 'id'].includes(k) && JSON.stringify(clash.now[k]) !== JSON.stringify(was[k]))
    return h('div', { class: 'note amber' }, svg('warn'), h('div', { class: 'gap' }, h('b', {}, t('common.changed_meanwhile')), h('div', {}, theirs.map((k) => win.box.querySelector(`[data-key="${k}"] .lab`)?.firstChild?.textContent).filter(Boolean).join(', '))),
      btn(t('common.take_theirs'), () => { for (const k of theirs) if (!touched.has(k)) v[k] = clash.now[k]; v.version = clash.now.version; clash = null; win.draw() }, 'small'), btn(t('common.save_mine'), () => { clash = null; send(true) }, 'small'))
  }
  const win = openWindow({ title, kind, size, submit: () => send(), dirty: () => JSON.stringify(v) !== first, body: () => [clashed(), before?.(f), fields(f)],
    foot: () => [gap(), btn(t('common.cancel'), () => win.close(), 'tall'), h('button', { class: 'btn main tall', id: 'save', type: 'button', disabled: saving, onclick: () => send() }, saving ? spin() : word ?? t('common.save'))] })
  f.win = win
  win.f = f
  win.send = send
  return win
}
/** Makes a name in one of the lists of `S.names` and gives its id. */
async function makeName(list, name) { const { id } = await call('name.save', { list, name }); await load(); return id }
const namePick = (list) => ({ make: (name) => makeName(list, name) })

// ---------- files ----------
const CHUNK = 2 * 1024 * 1024 / 4 * 3
const base64 = (blob) => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(String(r.result).split(',')[1] ?? ''); r.onerror = no; r.readAsDataURL(blob) })
async function smallPicture(file) {
  if (!/^image\/(png|jpeg|webp)$/.test(file.type)) return null
  try {
    const img = await createImageBitmap(file), k = Math.min(1, 320 / Math.max(img.width, img.height))
    const c = Object.assign(document.createElement('canvas'), { width: Math.round(img.width * k) || 1, height: Math.round(img.height * k) || 1 })
    c.getContext('2d').drawImage(img, 0, 0, c.width, c.height)
    return c.toDataURL('image/jpeg', 0.8)
  } catch { return null }
}
/** Sends a file in pieces and gives its `F`. */
async function sendFile(file) {
  if (file.size > 20 * 1024 * 1024) throw new Error('error.file_big')
  let up, at = 0
  for (;;) {
    const data = await base64(file.slice(at, at + CHUNK))
    at += CHUNK
    const done = at >= file.size
    const out = await call('file.put', { up, name: file.name, mime: file.type, data, done, thumb: done ? await smallPicture(file) : null })
    if (done) return out.file
    up = out.up
  }
}
/** A button that asks for files. */
function fileBtn(label, take, { accept = null, multiple = true, cls = 'small', id = null } = {}) {
  const input = h('input', { type: 'file', hidden: true, accept, multiple, 'aria-label': typeof label === 'string' ? label : t('common.add_file'), onchange: async () => { const list = [...input.files]; input.value = ''; if (list.length) await busy(b, () => take(list)) } })
  const b = btn([svg('clip', 14), label], () => input.click(), cls, { id })
  return h('span', {}, input, b)
}
function filesField(files, change) {
  return h('div', { class: 'who', style: 'flex-wrap:wrap' }, fileTiles(files, (gone) => change(files.filter((x) => x !== gone))), files.length < 20 && fileBtn(t('common.add_file'), async (list) => { const all = [...files]; for (const one of list.slice(0, 20 - files.length)) all.push(await sendFile(one)); change(all) }))
}
const fileTiles = (files, remove = null) => files.map((x) => h('span', { class: 'who', 'data-id': 'file' + x.id }, h('button', { type: 'button', class: x.thumb ? 'art big soft' : 'chip', 'aria-label': x.name, title: x.name, onclick: () => showFile(x) }, x.thumb ? h('img', { src: x.thumb, alt: '' }) : [svg('file', 14), h('span', { class: 'cut' }, x.name)]), x.mime === 'application/pdf' && x.readable === false && h('span', { class: 'tiny' }, t('common.unreadable')), remove && icoBtn('x', t('common.remove_named', { name: x.name }), () => remove(x), { class: 'icon small' })))
async function showFile(x) {
  if (!x.thumb) { try { await saveOut(await call('file.get', { id: x.id, save: true })) } catch (e) { sayError(e) } return }
  let src = x.thumb
  const win = openWindow({ title: x.name, kind: 'dialog', size: 'wide', body: () => h('img', { src, alt: x.name, style: 'display:block;max-width:100%;max-height:70vh;margin:auto' }) })
  try {
    let from = 0, bytes = []
    while (from != null) { const p = await call('file.get', { id: x.id, from }); bytes.push(Uint8Array.from(atob(p.data), (c) => c.charCodeAt(0))); from = p.next }
    src = URL.createObjectURL(new Blob(bytes, { type: x.mime }))
    win.draw()
  } catch (e) { sayError(e) }
}
/** Puts files the server made into the Downloads folder. */
async function saveOut({ files }) {
  for (const file of files) await Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 8000))])
  say(t('common.saved_to_downloads', { n: files.length }))
}

// ---------- charts ----------
const NS = 'http://www.w3.org/2000/svg'
function s(tag, props = {}, ...children) {
  const node = document.createElementNS(NS, tag)
  for (const [k, v] of Object.entries(props)) if (v != null && v !== false) k.startsWith('on') ? node.addEventListener(k.slice(2), v) : node.setAttribute(k, v)
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c instanceof Node ? c : String(c))
  return node
}
/** Round steps for an axis: [0, 200, 400]. */
function steps(lo, hi, about = 4) {
  if (hi <= lo) hi = lo + 1
  const raw = (hi - lo) / about, p = 10 ** Math.floor(Math.log10(raw)), step = [1, 2, 2.5, 5, 10].map((k) => k * p).find((k) => k >= raw)
  const out = []
  for (let v = Math.floor(lo / step + 1e-9) * step; ; v += step) { out.push(Number(v.toFixed(10))); if (v >= hi - step * 1e-6) return out }
}
/** Charts that have been drawn once: only the first time they move. */
const DRAWN = new Set()
/**
 * A chart drawn at the width it really has, again when that changes. `draw({ w, h, left, right, top, bottom, first })` gives SVG nodes.
 * `label` says in words what it shows. `chart.tip(x, y, ...nodes)` shows a note at a place, `chart.tip()` takes it away.
 */
function plot({ height, label, draw, left = 40, right = 12, top = 12, bottom = 24 }) {
  const box = h('div', { class: 'chart', style: `height:${height}px` })
  let wide = 0, first = !DRAWN.has(label), tip = null
  box.tip = (x, y, ...nodes) => { tip?.remove(); tip = null; if (x == null) return; tip = h('div', { class: 'tip' }, nodes); box.append(tip); const r = tip.getBoundingClientRect(); tip.style.left = Math.max(0, Math.min(x + 12, wide - r.width)) + 'px'; tip.style.top = Math.max(0, y - r.height - 8) + 'px' }
  box.redraw = () => { if (!wide) return; box.tip(); box.replaceChildren(s('svg', { width: wide, height, viewBox: `0 0 ${wide} ${height}`, role: 'img', 'aria-label': label }, draw({ box, w: wide, h: height, left, right: wide - right, top, bottom: height - bottom, first }))); first = false; DRAWN.add(label) }
  new ResizeObserver(([e]) => { const now = Math.floor(e.contentRect.width); if (now && now !== wide) { wide = now; box.redraw() } }).observe(box)
  return box
}
/** The lines and numbers of a vertical axis. Gives the nodes and `y(value)`. */
function axisY(g, values, format = num) {
  const lo = values[0], hi = values.at(-1), y = (v) => g.bottom - (g.bottom - g.top) * (v - lo) / (hi - lo)
  return { y, nodes: values.map((v) => [s('path', { d: `M${g.left} ${y(v)}H${g.right}`, stroke: 'var(--line)' }), s('text', { x: g.left - 6, y: y(v) + 4, 'text-anchor': 'end' }, format(v))]) }
}
/** A line through [x, y] points; null breaks it. */
const linePath = (points) => { let pen = 'M'; return points.map((p) => { if (!p) { pen = 'M'; return '' } const d = `${pen}${p[0].toFixed(1)} ${p[1].toFixed(1)}`; pen = 'L'; return d }).join('') }
/** A small line without axes. */
function spark(values, { w = 72, height = 24, color = 'var(--blue)' } = {}) {
  if (values.length < 2) return h('span', { style: `width:${w}px` })
  const lo = Math.min(...values), hi = Math.max(...values), k = hi - lo || 1
  return s('svg', { width: w, height, viewBox: `0 0 ${w} ${height}`, 'aria-hidden': 'true' }, s('path', { d: linePath(values.map((v, i) => [2 + (w - 4) * i / (values.length - 1), height - 3 - (height - 6) * (v - lo) / k])), fill: 'none', stroke: color, 'stroke-width': 1.5 }))
}

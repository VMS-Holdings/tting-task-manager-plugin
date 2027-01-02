// What every screen here is put together from: pictures, texts of values, windows, lists, tables and the page of a document.
let F = null // `frame` of the server: ships, suppliers, counts, settings
const U = { tab: 'home', id: null, sub: null, ship: null, active: true, running: false }
/** One entry for each screen: `load(at)` reads its data, `draw(data, at)` gives the nodes of `#main`. */
const SCREENS = {}

// ---------- pictures ----------
const ICONS = {
  home: '<rect x="3" y="3" width="7" height="9" rx="1"/><rect x="14" y="3" width="7" height="5" rx="1"/><rect x="14" y="12" width="7" height="9" rx="1"/><rect x="3" y="16" width="7" height="5" rx="1"/>',
  stock: '<path d="M12 3 4 7v10l8 4 8-4V7z"/><path d="m4 7 8 4 8-4M12 11v10"/>',
  requests: '<path d="M9 4H6a1 1 0 0 0-1 1v15a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V5a1 1 0 0 0-1-1h-3"/><rect x="9" y="2.5" width="6" height="3.5" rx="1"/><path d="M9 11h6M9 15h4"/>',
  quotes: '<path d="M12 4v16M8 20h8M5 7h14M5 7l-3 7a3.500 3.500 0 0 0 6 0zM19 7l-3 7a3.500 3.500 0 0 0 6 0z"/>',
  orders: '<path d="M14 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8z"/><path d="M14 3v5h5M9 13h6M9 17h6"/>',
  deliveries: '<path d="M2 6h12v11H2zM14 10h4l4 4v3h-8z"/><circle cx="6.500" cy="18" r="2"/><circle cx="17.500" cy="18" r="2"/>',
  suppliers: '<path d="M4 10v10h16V10M3 10l2-6h14l2 6zM9 20v-6h6v6"/>',
  settings: '<path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/>',
  ship: '<path d="M3 14h18l-2.500 6h-13zM6 14V9h9l3 5M9 9V5h3v4"/>',
  find: '<circle cx="11" cy="11" r="6.500"/><path d="m20 20-4.400-4.400"/>',
  plus: '<path d="M12 5v14M5 12h14"/>', x: '<path d="M18 6 6 18M6 6l12 12"/>', check: '<path d="m5 12.500 4.500 4.500L19 7.500"/>',
  more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
  spark: '<path d="m12 3 2 6.500 6.500 2.500-6.500 2.500L12 21l-2-6.500L3.500 12 10 9.500z"/>',
  hide: '<path d="m4 4 16 16M9.500 5.500A10 10 0 0 1 21.500 12a13 13 0 0 1-2.500 3.300M6 7.500A13 13 0 0 0 2.500 12 10 10 0 0 0 15 18.300"/>',
  history: '<path d="M4 12a8 8 0 1 0 2.500-5.800L4 8.500M4 4v4.500h4.500M12 8v4.500l3 2"/>',
  clip: '<path d="m20 11-8.500 8.500a5 5 0 0 1-7-7L13 4a3.300 3.300 0 0 1 4.700 4.700L9.500 17a1.700 1.700 0 0 1-2.400-2.400L14.500 7"/>',
  columns: '<rect x="3" y="4" width="18" height="16" rx="1.500"/><path d="M9 4v16M15 4v16"/>',
  download: '<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>', upload: '<path d="M12 16V5M7 9l5-5 5 5M5 20h14"/>',
  back: '<path d="m14 6-6 6 6 6"/>', open: '<path d="m10 6 6 6-6 6"/>', down: '<path d="m6 10 6 6 6-6"/>', up: '<path d="m6 14 6-6 6 6"/>',
  copy: '<rect x="8" y="8" width="12" height="12" rx="1.500"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/>',
  mail: '<rect x="3" y="5" width="18" height="14" rx="1.500"/><path d="m4 7 8 6 8-6"/>', trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>',
  pen: '<path d="m4 20 1-4L16 5l3 3L8 19z"/>', refresh: '<path d="M20 11a8 8 0 0 0-14-4L4 9M4 4v5h5M4 13a8 8 0 0 0 14 4l2-2M20 20v-5h-5"/>',
  star: '<path d="m12 4 2.500 5.200 5.700.8-4.100 4 1 5.700-5.100-2.700-5.100 2.700 1-5.700-4.100-4 5.700-.8z" fill="currentColor"/>', hazard: '<path d="M12 4 3 20h18zM12 10v5M12 17.500v.1"/>',
}
/** `body` is one of ours, never a text a person wrote. */
function picture(w, height, body, cls = '') {
  const span = h('span', { class: 'ico ' + cls, 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${w}" height="${height}" viewBox="0 0 ${w} ${height}" fill="none">${body}</svg>`
  return span
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })

// ---------- controls ----------
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
/** A name above one control. `bad` is what is wrong with it. */
const field = (label, control, { wide = false, bad = null } = {}) => {
  if (bad) control.setAttribute('aria-invalid', 'true')
  return h('label', { class: 'field' + (wide ? ' wide' : '') }, h('span', {}, label), control, bad && h('span', { class: 'bad' }, bad))
}
/** `options`: [[value, text]]. */
const pick = (value, options, onchange, extra = {}) => {
  const node = h('select', { onchange: (e) => onchange?.(e.target.value), ...extra }, options.map(([v, text]) => h('option', { value: v }, text)))
  node.value = value ?? ''
  return node
}
/** The options of a set of codes, with an empty one first when `none` is a text. */
const codes = (set, list, none) => [...(none == null ? [] : [['', none]]), ...list.map((c) => [c, t(`enum.${set}.${c}`)])]
const CODES = {
  number_kind: ['own', 'vendor', 'impa', 'issa', 'maker', 'barcode'], weight: ['normal', 'essential', 'critical'], urgency: ['high', 'normal', 'low'],
  request_kind: ['general', 'repair', 'provisions', 'onsite'], class: ['equipment', 'spare', 'consumable', 'service'],
  decline: ['no_stock', 'not_sold', 'other_line', 'unclear_spec', 'not_in_area', 'discontinued', 'other'],
  quality: ['genuine', 'oem', 'compatible', 'brand_asked', 'brand_other', 'mixed', 'unknown'],
  terms: ['EXW', 'CIP', 'FCA', 'CPT', 'DPU', 'DAP', 'DDP', 'FAS', 'FOB', 'CFR', 'CIF'],
  answers: ['shipped', 'ready', 'on_schedule', 'logistics_delay', 'making_delay', 'partner_delay', 'other'],
  file_kind: ['md', 'sdoc', 'cert', 'msds', 'drawing', 'photo', 'scope', 'service', 'delivery_note', 'other'],
}
const input = (value, oninput, extra = {}) => h('input', { value: value ?? '', oninput: (e) => oninput(e.target.value, e), ...extra })
/** Takes `1,234.5` and gives `1234.5`; null when empty. What is no number, `1,5` too, goes to the server as it is, which says so. */
const typed = (text) => { const v = String(text ?? '').replace(/\s/g, ''); return v === '' ? null : /^-?\d{1,3}(,\d{3})+(\.\d*)?$/.test(v) ? v.replace(/,/g, '') : v }
/** A number as `typed` takes it back: in a field the marks are the same in every language. */
const written = (v) => plain(v, 'en')
const numInput = (value, oninput, extra = {}) => input(value == null ? '' : written(value), (v) => oninput(typed(v)), { class: 'num', inputmode: 'decimal', autocomplete: 'off', ...extra })
const dateInput = (value, oninput, extra = {}) => input(value, (v) => oninput(v || null), { type: 'date', ...extra })
/** A search field that waits for the end of the typing. */
function finder(value, label, onfind, extra = {}) {
  let timer
  return h('span', { class: 'find' }, svg('find', 15), h('input', { value, placeholder: label, 'aria-label': label, maxlength: 100, ...extra,
    oninput: (e) => { clearTimeout(timer); const v = e.target.value; timer = setTimeout(() => onfind(v), 200) } }))
}

// ---------- texts of values ----------
const digitsOf = (currency) => F?.currencies.find((c) => c.code === currency)?.digits ?? 2
/** A decimal text with separators and its own decimals. */
const plain = (v, as = lang) => {
  if (v == null || v === '' || Number.isNaN(Number(v))) return v ?? ''
  const at = String(v).indexOf('.')
  return new Intl.NumberFormat(as, { minimumFractionDigits: 0, maximumFractionDigits: at < 0 ? 0 : String(v).length - at - 1 }).format(Number(v))
}
/** `1,912,000원` for the currency of the settings where the language writes it so, else `USD 1,427.00`. */
function money(v, currency) {
  if (v == null || v === '') return ''
  const digits = digitsOf(currency), n = new Intl.NumberFormat(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(Number(v))
  return currency === 'KRW' && lang === 'ko' ? `${n}원` : `${currency} ${n}`
}
/** A price can have more decimals than its currency. */
const price = (v, currency) => (v == null ? '' : `${currency && !(currency === 'KRW' && lang === 'ko') ? currency + ' ' : ''}${Number(v) % 1 ? new Intl.NumberFormat(lang, { minimumFractionDigits: digitsOf(currency), maximumFractionDigits: 4 }).format(Number(v)) : new Intl.NumberFormat(lang, { minimumFractionDigits: digitsOf(currency) }).format(Number(v))}`)
const qty = (v, unit) => (v == null ? '' : `${new Intl.NumberFormat(lang, { maximumFractionDigits: 3 }).format(v)}${unit ? ' ' + unit : ''}`)
const dayOf = (iso) => new Date(iso + 'T12:00:00')
/** The year only when it is another one. */
const date = (iso) => (iso ? new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', ...(iso.slice(0, 4) !== F?.today.slice(0, 4) && { year: 'numeric' }) }).format(dayOf(iso)) : '')
const shortDate = (iso) => (iso ? new Intl.DateTimeFormat(lang, { month: 'numeric', day: 'numeric', ...(iso.slice(0, 4) !== F?.today.slice(0, 4) && { year: '2-digit' }) }).format(dayOf(iso)) : '')
const code = (set, v) => (v ? t(`enum.${set}.${v}`) : '')
/** What the server says with values: `{ key, vars }`. */
const says = (x) => t(x.key, x.vars ?? {})
function errText(e) {
  const [, key, vars] = /((?:error|bad)\.[a-z_]+)(?:\|(\{.*\}))?/s.exec(String(e?.message ?? e)) ?? []
  if (key && typeof raw(key) === 'string') return t(key, vars ? JSON.parse(vars) : {})
  console.error(e)
  return t('error.failed')
}

// ---------- states ----------
const TONE = {
  draft: '', waiting: 'wait', approved: 'go', returned: 'late', sent: 'wait', done: 'go', none: '', seen: 'sea', quoted: 'go', declined: 'late', lost: '',
  confirmed: 'go', changed: 'late', cancelled: '', replaced: '', arrived: 'wait', partly: 'wait', all: 'go', no_date: '',
  urgent: 'late', reply_late: 'late', to_pick: 'sea', needs_approval: 'wait', answer_late: 'late', delivery_late: 'late', record: '',
}
const state = (text, tone = '') => h('span', { class: 'state ' + tone }, text)
const stateOf = (set, v) => state(code(set, v), TONE[v] ?? '')
const sampleTag = () => h('span', { class: 'sample' }, t('common.sample'))
const stepText = (s) => `${code('step', s.step)} ${code('step_says', s.says)}`
/** The five steps of a case, small, for a list. */
const stepsBar = (steps) => h('span', { class: 'steps', role: 'img', 'aria-label': steps.map((s, i) => `${code('step', ['request', 'quote', 'order', 'delivery', 'close'][i])} ${t('step.' + s)}`).join(', ') }, steps.map((s) => h('i', { class: s })))
/** The same with their names, for a page. */
const course = (c) => h('ol', { class: 'course' }, c.steps.map((s) => h('li', { class: s.state, title: stepText(s) }, h('b', {}, code('step', s.step)), h('span', { class: 'clip', style: 'display:block' }, code('step_says', s.says)))))

// ---------- the line at the bottom ----------
let sayTimer
/** Something happened, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, act ? 10000 : ms)
}
const sayError = (e) => say(errText(e), { error: true, ms: 7000 })
/** After something was deleted: `r` is the answer of the server. */
const sayUndo = (text, r) => say(text, { act: [t('common.undo'), () => act(async () => { const { place } = await call('undo', { token: r.undo }); if (place) go(place) })] })

// ---------- what floats ----------
const WINS = []
/**
 * A window, or with `side` a drawer on the right. `title` is a function, `body(win)` and `foot(win)` give nodes and run again with
 * `win.draw()`. While `dirty()` is true, closing asks first. Gives `{ close(sure), draw, box }`.
 */
function openWin({ title, tags, w = 560, side = false, flat = false, body, foot, dirty = () => false, onclose, id }) {
  const from = document.activeElement
  const box = h(side ? 'aside' : 'div', { class: (side ? 'drawer' : 'window') + (flat ? ' flat' : ''), role: 'dialog', 'aria-modal': 'true', tabindex: -1, id: id ?? `win-${WINS.length}`, style: side ? null : `--w:${w}px` })
  const shade = h('div', { class: 'shade', onpointerdown: (e) => { if (e.target === shade) win.close() } }, box)
  const win = {
    box, dirty,
    draw() {
      const name = title()
      box.setAttribute('aria-label', name)
      const under = foot?.(win)
      const fill = () => box.replaceChildren(...[h('header', {}, h('h2', { class: 'clip' }, name), tags?.(), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => win.close())), h('div', { class: 'body' }, body(win)), under && h('footer', {}, under)].filter(Boolean))
      if (box.isConnected) drawAround(fill, false); else fill()
    },
    async close(sure = false) {
      if (!WINS.includes(win)) return true
      if (!sure && dirty() && !(await confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave'), true))) return false
      WINS.splice(WINS.indexOf(win), 1)
      shade.remove()
      onclose?.()
      if (from?.isConnected) from.focus({ preventScroll: true })
      return true
    },
  }
  win.draw()
  closePop()
  WINS.push(win)
  byId('wins').append(shade)
  ;(box.querySelector('[data-first]') ?? box).focus({ preventScroll: true })
  return win
}
/** Closes every window. False when the person stays in one with something not saved. */
async function closeWins() {
  while (WINS.length) if (!(await WINS.at(-1).close())) return false
  return true
}
let popFrom = null
function closePop() {
  put('pop')
  popFrom?.setAttribute?.('aria-expanded', 'false')
  popFrom = null
}
/** Something small beside `anchor`: a menu or a note. A second press closes it. */
function pop(anchor, node) {
  const same = popFrom === anchor
  closePop()
  if (same) return
  popFrom = anchor
  anchor.setAttribute('aria-expanded', 'true')
  put('pop', node)
  const a = anchor.getBoundingClientRect(), b = node.getBoundingClientRect()
  node.style.left = Math.max(8, Math.min(a.right - b.width < 8 ? a.left : a.right - b.width, innerWidth - b.width - 8)) + 'px'
  node.style.top = (a.bottom + 4 + b.height > innerHeight - 8 ? Math.max(8, a.top - b.height - 4) : a.bottom + 4) + 'px'
  node.querySelector('button, input')?.focus({ preventScroll: true })
}
/** `items`: [text, onclick, { danger, icon, id }], null for a line between, false for nothing. */
const menu = (anchor, items) => pop(anchor, h('div', { class: 'menu' }, items.filter((x) => x !== false && x !== undefined).map((x) => (x === null ? h('hr') : h('button', { type: 'button', class: x[2]?.danger ? 'danger' : null, id: x[2]?.id, onclick: () => { closePop(); x[1]() } }, x[2]?.icon && svg(x[2].icon), x[0])))))
const moreBtn = (items, extra = {}) => { const b = icoBtn('more', t('common.more'), () => menu(b, items()), { 'aria-expanded': false, ...extra }); return b }
/** The mark on a value the supplier changed. `was`: [{ field, from, on }]. */
function wasMark(was, name) {
  const mine = (was ?? []).filter((w) => w.field === name)
  if (!mine.length) return null
  const b = h('button', { class: 'was', type: 'button', 'aria-label': t('was.changed'), title: t('was.changed'), 'aria-expanded': false, onclick: (e) => {
    e.stopPropagation()
    pop(b, h('div', { class: 'note' }, mine.map((w) => h('div', {}, h('span', { class: 'sub' }, t('was.before')), ' ', h('span', { class: 'old num' }, w.from || t('was.empty')), h('div', { class: 'sub' }, t('was.on', { date: date(w.on) }))))))
  } })
  return b
}
addEventListener('pointerdown', (e) => { if (popFrom && !byId('pop').contains(e.target) && !popFrom.contains(e.target)) closePop() }, true)
addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !e.isComposing) {
    if (popFrom) { const back = popFrom; closePop(); back.focus() } else WINS.at(-1)?.close()
    return e.preventDefault()
  }
  const box = WINS.at(-1)?.box
  if (e.key !== 'Tab' || !box || popFrom) return
  const all = [...box.querySelectorAll('button, input, select, textarea, a[href]')].filter((x) => !x.disabled && x.offsetParent)
  const [first, last] = [all[0], all.at(-1)]
  if (!first) return
  if (e.shiftKey && (document.activeElement === first || document.activeElement === box)) { last.focus(); e.preventDefault() } else if (!e.shiftKey && document.activeElement === last) { first.focus(); e.preventDefault() }
})

// ---------- changes ----------
/** One change at a time, then the screen is read again. Errors are said. Gives what `work` gave, null when it failed. */
async function act(work) {
  if (U.running) return null
  U.running = true
  document.body.setAttribute('aria-busy', 'true')
  let out = null
  try { out = (await work()) ?? true } catch (e) { sayError(e) }
  U.running = false
  document.body.removeAttribute('aria-busy')
  await refresh()
  return out
}
/**
 * After a save: `r` is the answer, `again(ver)` saves the same once more over what is there now. Gives the saved document, or null
 * when the person has to choose: then a window shows both values and what was typed stays where it is.
 */
function saved(r, again, { look } = {}) {
  if (r?.gone) { say(t('conflict.gone'), { error: true, act: again && [t('conflict.make_new'), () => again(null)] }); return null }
  if (r?.locked) { say(t('conflict.locked'), { error: true, ms: 7000 }); return null }
  if (!r?.conflict) return r
  const win = openWin({
    title: () => t('conflict.title'), w: 560,
    body: () => [h('p', { class: 'sub', style: 'margin-bottom:10px' }, t('conflict.body')), h('div', { class: 'table' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('conflict.field')), h('th', {}, t('conflict.now')), h('th', {}, t('conflict.mine')))),
      h('tbody', {}, r.conflict.rows.map((x) => h('tr', {}, h('td', {}, t(x.label)), h('td', {}, x.now || t('common.none')), h('td', { class: 'strong' }, x.mine || t('common.none')))))))],
    foot: () => [h('span', { class: 'gap' }), btn(t('conflict.look'), () => { win.close(true); look?.() }), btn(t('conflict.keep_mine'), () => { win.close(true); again(r.conflict.ver) }, 'main')],
  })
  return null
}

// ---------- files ----------
const CHUNK = 600 * 1024
const FILE_TOP = 20 * 1024 * 1024
/** Sends one file to the plugin in pieces and gives its token. */
async function sendFile(file) {
  if (file.size > FILE_TOP) throw new Error('error.too_big')
  const bytes = new Uint8Array(await file.arrayBuffer())
  let token = null
  for (let at = 0; at === 0 || at < bytes.length; at += CHUNK) {
    let text = ''
    const part = bytes.subarray(at, at + CHUNK)
    for (let i = 0; i < part.length; i += 8192) text += String.fromCharCode(...part.subarray(i, i + 8192))
    token = (await call('upload', { token, name: file.name, data: btoa(text), last: at + CHUNK >= bytes.length })).token
  }
  return token
}
/** Puts a file of the plugin's folder into the downloads. The previews outside the app do not answer. */
async function saveFile(r) {
  await Promise.race([request('save_file', { file: r.file }), new Promise((done) => setTimeout(done, 5000))])
  say(t('common.downloaded', { name: r.name }))
}
const exportFile = (args) => act(async () => { await saveFile(await call('export', args)) })
/** A place to press for a file or to drop one on. `accept` as in HTML. */
function dropZone(text, onfile, { accept = '', id } = {}) {
  const file = h('input', { type: 'file', accept, hidden: true, 'aria-label': text, onchange: () => { if (file.files[0]) onfile(file.files[0]); file.value = '' } })
  const zone = h('span', { class: 'dropzone', ondragover: (e) => { e.preventDefault(); zone.classList.add('over') }, ondragleave: () => zone.classList.remove('over'), ondrop: (e) => { e.preventDefault(); zone.classList.remove('over'); if (e.dataTransfer.files[0]) onfile(e.dataTransfer.files[0]) } },
    btn([svg('upload', 15), text], () => file.click(), '', { id }), file)
  return zone
}

// ---------- tables of lines ----------
/**
 * The lines of a document, under a band for each machine. `cols`: [{ key, head, num, cell(row), text(row), fixed, tip }]. `name` is
 * the key its columns are kept under: the person shows, hides and drags them. A press marks a row, with Shift and Ctrl or ⌘ several,
 * Ctrl or ⌘ + A all, and copying gives them with tabs between. `more` are buttons for the bar above.
 */
const MARKED = {}
function itemTable(name, rows, cols, { title = '', more = [], tight = false } = {}) {
  const kept = F.columns[name] ?? []
  const order = [...kept.map((k) => k.key).filter((k) => cols.some((c) => c.key === k)), ...cols.map((c) => c.key).filter((k) => !kept.some((x) => x.key === k))]
  const list = order.map((k) => cols.find((c) => c.key === k))
  const isOn = (c) => c.fixed || (kept.find((k) => k.key === c.key)?.on ?? c.on !== false)
  const shown = list.filter(isOn)
  const keep = (columns) => { F.columns[name] = columns; draw(); call('columns.save', { table: name, columns }).catch(sayError) }
  const now = () => list.map((c) => ({ key: c.key, on: isOn(c) }))
  const move = (key, to) => { const a = now(), i = a.findIndex((c) => c.key === key); const [one] = a.splice(i, 1); a.splice(Math.max(0, Math.min(a.length, to)), 0, one); keep(a) }
  const marks = (MARKED[name] ??= new Set())
  for (const id of marks) if (!rows.some((r) => String(r.id) === id)) marks.delete(id)
  let last = null
  const paint = () => { for (const tr of table.querySelectorAll('tr[data-id]')) { const on = String(marks.has(tr.dataset.id)); tr.setAttribute('aria-selected', on); tr.querySelector('button[aria-pressed]')?.setAttribute('aria-pressed', on) } }
  const press = (e, row) => {
    const id = String(row.id), at = rows.indexOf(row)
    if (e.shiftKey && last != null) { marks.clear(); for (let i = Math.min(at, last); i <= Math.max(at, last); i++) marks.add(String(rows[i].id)) } else {
      if (!(e.ctrlKey || e.metaKey)) { const only = marks.size === 1 && marks.has(id); marks.clear(); if (!only) marks.add(id) } else if (!marks.delete(id)) marks.add(id)
      last = at
    }
    paint()
  }
  const textOf = (c, r) => String((c.text ? c.text(r) : r[c.key]) ?? '').replace(/[\t\n]/g, ' ')
  const heads = shown.map((c, i) => {
    const th = h('th', { class: c.num ? 'num' : null, title: c.tip, draggable: true, 'data-id': c.key,
      ondragstart: (e) => { e.dataTransfer.setData('text/plain', c.key); e.dataTransfer.effectAllowed = 'move'; table.dataset.moving = c.key; th.classList.add('moving') },
      ondragend: () => { delete table.dataset.moving; for (const x of table.querySelectorAll('.moving, .drop')) x.classList.remove('moving', 'drop') },
      ondragover: (e) => { if (!table.dataset.moving) return; e.preventDefault(); th.classList.add('drop') }, ondragleave: () => th.classList.remove('drop'),
      ondrop: (e) => { e.preventDefault(); const k = table.dataset.moving; if (k && k !== c.key) move(k, list.indexOf(c)) } },
    h('button', { class: 'sort', type: 'button', 'aria-expanded': false, onclick: (e) => menu(e.currentTarget, [i > 0 && [t('columns.left'), () => move(c.key, list.indexOf(shown[i - 1]))], i < shown.length - 1 && [t('columns.right'), () => move(c.key, list.indexOf(shown[i + 1]))], !c.fixed && [t('columns.hide'), () => keep(now().map((x) => (x.key === c.key ? { ...x, on: false } : x)))]]) }, c.head))
    return th
  })
  let gear = null
  const bands = rows.flatMap((r) => {
    const g = [r.gear, r.maker, r.model, r.serial].join('\n')
    const band = r.gear && g !== gear ? h('tr', { class: 'gear' }, h('td', { colspan: shown.length }, h('b', {}, r.gear), [r.maker, r.model, r.serial && t('lines.serial', { serial: r.serial })].filter(Boolean).join(', '))) : null
    gear = g
    return [band, h('tr', { 'data-id': r.id, 'aria-selected': marks.has(String(r.id)), onclick: (e) => { if (!e.target.closest('button, input, select, a')) press(e, r) } }, shown.map((c) => h('td', { class: c.num ? 'num' : null }, c.key === 'no' ? h('button', { class: 'open num', type: 'button', 'aria-label': t('lines.mark', { n: r.no }), 'aria-pressed': marks.has(String(r.id)), onclick: (e) => press(e, r) }, r.no) : c.cell ? c.cell(r) : r[c.key])))]
  })
  const table = h('div', { class: 'table items' + (tight ? ' tight' : ''), id: `items-${name}`, tabindex: 0, role: 'region', 'aria-label': title,
    onkeydown: (e) => { if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a' && !e.target.closest('input, textarea')) { e.preventDefault(); rows.forEach((r) => marks.add(String(r.id))); paint(); say(t('lines.marked', { n: rows.length })) } },
    oncopy: (e) => { if (!marks.size || e.target.closest('input, textarea')) return; e.preventDefault(); e.clipboardData.setData('text/plain', rows.filter((r) => marks.has(String(r.id))).map((r) => shown.map((c) => textOf(c, r)).join('\t')).join('\n')); say(t('lines.copied', { n: marks.size })) } },
  h('table', {}, h('thead', {}, h('tr', {}, heads)), h('tbody', {}, bands)))
  const chooser = btn([svg('columns'), t('columns.choose')], () => pop(chooser, h('div', { class: 'menu' }, list.map((c) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: isOn(c), disabled: c.fixed, onchange: (e) => { closePop(); keep(now().map((x) => (x.key === c.key ? { ...x, on: e.target.checked } : x))) } }), c.head)))), 'quiet', { 'aria-expanded': false })
  return [h('div', { class: 'bar' }, h('h2', {}, title), h('span', { class: 'gap' }), chooser, more), table]
}

// ---------- a list beside a page ----------
/** What a list is filtered by, kept while the plugin is open. `closed`: closed cases too. */
const FILTERS = {}
const filterOf = (name) => (FILTERS[name] ??= { text: '', state: '', flag: '', from: null, to: null, sort: 'date', dir: 'desc', closed: false, n: 50 })
/** All rows the person has asked for so far: the server gives 50 at a time. */
async function listOf(method, name) {
  const f = filterOf(name), args = { ship: U.ship, text: f.text, state: f.state || null, flag: f.flag || null, from: f.from, to: f.to, sort: f.sort, dir: f.dir, closed: f.closed }
  const asked = [...chosenOf(name)]
  const first = await call(method, { ...args, offset: 0, chosen: asked })
  for (const id of asked) if (!first.chosen.includes(id)) chosenOf(name).delete(id)
  while (first.more && first.rows.length < f.n) { const next = await call(method, { ...args, offset: first.rows.length }); first.rows.push(...next.rows); first.more = next.more }
  return first
}
/** The fields above a list. `set` is the set of codes of its states, `sorts` the ways to sort. */
function listTools(name, data, { set, sorts = ['date', 'number', 'ship', 'title', 'state'], flags = [] }) {
  const f = filterOf(name), change = (x) => { Object.assign(f, x, { n: 50 }); reread() }
  const extra = [f.from, f.to].filter(Boolean).length + (f.closed ? 1 : 0)
  const filters = btn([t('list.filter'), extra > 0 && h('span', { class: 'num' }, extra)], () => pop(filters, h('div', { class: 'menu', style: 'padding:12px;gap:10px' },
    field(t('list.from'), dateInput(f.from, (v) => change({ from: v }))), field(t('list.to'), dateInput(f.to, (v) => change({ to: v }))),
    h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: f.closed, onchange: (e) => change({ closed: e.target.checked }) }), t('list.closed')))), '', { 'aria-expanded': false, 'aria-pressed': extra > 0 })
  const n = (m, k) => (m?.[k] ? ` ${m[k]}` : '')
  return h('div', { class: 'tools', id: `tools-${name}` },
    finder(f.text, t('list.find'), (text) => change({ text }), { id: `find-${name}` }),
    pick(f.flag ? 'flag:' + f.flag : f.state, [['', t('list.any_state')], ...Object.keys(data.states ?? {}).map((s) => [s, code(set, s) + n(data.states, s)]), ...flags.map((x) => ['flag:' + x, code('flag', x) + n(data.flags, x)])], (v) => change(v.startsWith('flag:') ? { flag: v.slice(5), state: '' } : { state: v, flag: '' }), { 'aria-label': t('list.state') }),
    pick(`${f.sort}:${f.dir}`, sorts.flatMap((s) => [`${s}:desc`, `${s}:asc`]).map((v) => [v, t('list.sort.' + v.replace(':', '_'))]), (v) => { const [sort, dir] = v.split(':'); change({ sort, dir }) }, { 'aria-label': t('list.sort_by') }), filters)
}
/** The marked rows of a list, by its name: for approving and exporting several. */
const CHOSEN = {}
const chosenOf = (name) => (CHOSEN[name] ??= new Set())
/** One document in a list. `tags` are its states, `under` its second line. */
function docRow(name, r, { on, place, tags, under, end, number = r.number, choose = true }) {
  const chosen = chosenOf(name)
  return h('li', { class: 'doc' + (r.urgent ? ' urgent' : '') + (on ? ' on' : ''), 'data-id': r.id },
    choose ? h('label', {}, h('input', { type: 'checkbox', checked: chosen.has(r.id), 'aria-label': t('list.choose', { number }), onchange: (e) => { if (e.target.checked) chosen.add(r.id); else chosen.delete(r.id); draw() } })) : h('span', { style: 'width:10px' }),
    h('button', { type: 'button', 'aria-current': on ? 'true' : null, onclick: () => go(place) },
      h('span', { class: 'l1' }, tags, h('b', { class: 'clip num' }, number), r.urgent && h('span', { class: 'late strong sub' }, code('flag', 'urgent'))), h('span', { class: 'r num' }, end ?? shortDate(r.date)),
      h('span', { class: 'l2' }, r.sample && sampleTag(), h('span', { class: 'clip' }, under ?? [r.ship?.name, r.title].filter(Boolean).join(', '))), h('span', { class: 'r' }, stepsBar(r.steps))))
}
/** The list on the left and the page on the right. `rows` are nodes; without a page `blank` says what to do. */
const split = (name, { tools, rows, more, page, open }) => h('div', { class: 'split' + (open ? ' open' : '') },
  h('div', { class: 'list' }, tools, h('ul', { class: 'rows', id: `rows-${name}` }, rows, more && h('li', { class: 'more' }, btn(t('list.more'), () => { filterOf(name).n += 50; reread() })))), page)
/** The page of a document. `sum` is the band at its bottom. */
const docPage = ({ back, tags, meta, title, sub, act: main, more, kase, cards, body, sum }) => h('div', { class: 'page', id: 'page' }, h('div', { class: 'body' },
  h('div', { class: 'head' }, h('span', { class: 'back' }, icoBtn('back', t('common.back'), () => go(back))),
    h('div', { class: 'who' }, h('div', { style: 'display:flex;flex-wrap:wrap;gap:4px 8px;align-items:center' }, tags, h('span', { class: 'sub num' }, meta)), h('h1', {}, title), sub && h('span', { class: 'sub' }, sub)), main, more && moreBtn(more, { id: 'page-more' })),
  kase && course(kase), cards && h('div', { class: 'cards' }, cards), body), sum && h('div', { class: 'sum' }, sum))
const card = (icon, title, lines, action) => h('div', { class: 'card' }, h('h3', {}, svg(icon, 18), title), lines, action)
/** Pairs of a name and a value; empty ones are left out. */
const facts = (pairs) => { const has = pairs.filter(([, v]) => v != null && v !== ''); return has.length > 0 && h('dl', { class: 'facts' }, has.map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)])) }
const emptyBox = (text, acts = [], art = null) => h('div', { class: 'empty' }, art, h('h2', {}, text), acts.length > 0 && h('div', { class: 'acts' }, acts))
/** The page beside a list when nothing is open. */
const blankPage = (text, acts = []) => h('div', { class: 'page' }, emptyBox(text, acts))
const topBar = (title, ...rest) => h('div', { class: 'top' }, h('h1', {}, title), rest)

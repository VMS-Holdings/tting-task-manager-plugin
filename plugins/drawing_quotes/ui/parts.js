// What every screen here shares: icons, buttons, dialogs, the line at the bottom, and how numbers are written and read.
// lucide (ISC)
const ICONS = {
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>', check: '<path d="M20 6 9 17l-5-5"/>', plus: '<path d="M5 12h14"/><path d="M12 5v14"/>', minus: '<path d="M5 12h14"/>',
  up: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>', down: '<path d="m6 9 6 6 6-6"/>', prev: '<path d="m15 18-6-6 6-6"/>', next: '<path d="m9 18 6-6-6-6"/>',
  fit: '<path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/>',
  hand: '<path d="M18 11V6a2 2 0 0 0-4 0"/><path d="M14 10V4a2 2 0 0 0-4 0v2"/><path d="M10 10.500V6a2 2 0 0 0-4 0v8"/><path d="M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.800 0-4.500-.860-5.990-2.340l-3.600-3.600a2 2 0 0 1 2.830-2.820L7 15"/>',
  zoombox: '<path d="M5 3a2 2 0 0 0-2 2"/><path d="M19 3a2 2 0 0 1 2 2"/><path d="M5 21a2 2 0 0 1-2-2"/><path d="M9 3h1"/><path d="M14 3h1"/><path d="M9 21h1"/><path d="M3 9v1"/><path d="M21 9v1"/><path d="M3 14v1"/><circle cx="16" cy="16" r="3"/><path d="m21 21-2.500-2.500"/>',
  search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.300-4.300"/>', pen: '<path d="M21.170 6.810a1 1 0 0 0-3.990-3.980L3.840 16.170a2 2 0 0 0-.5.830l-1.320 4.350a.5.5 0 0 0 .62.620l4.350-1.320a2 2 0 0 0 .83-.5z"/><path d="m15 5 4 4"/>',
  more: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>', info: '<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.010"/>', no: '<circle cx="12" cy="12" r="10"/><path d="m4.900 4.900 14.200 14.200"/>',
  wrench: '<path d="M14.700 6.300a1 1 0 0 0 0 1.400l1.600 1.600a1 1 0 0 0 1.400 0l3.770-3.770a6 6 0 0 1-7.940 7.940l-6.910 6.910a2.120 2.120 0 0 1-3-3l6.910-6.910a6 6 0 0 1 7.940-7.940z"/>', user: '<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>',
  grip: '<circle cx="9" cy="12" r="1"/><circle cx="9" cy="5" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="19" r="1"/>', open: '<path d="M15 3h6v6"/><path d="m21 3-7 7"/><path d="m3 21 7-7"/><path d="M9 21H3v-6"/>',
  bin: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>', undo: '<path d="M3 7v6h6"/><path d="M21 17a9 9 0 0 0-15-6.700L3 13"/>', file: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>',
  archive: '<rect width="20" height="5" x="2" y="3" rx="1"/><path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8"/><path d="M10 12h4"/>', copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.100 0-2-.9-2-2V4c0-1.100.9-2 2-2h10c1.100 0 2 .9 2 2"/>', lock: '<rect width="18" height="11" x="3" y="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
  spark: '<path d="M9.940 15.500A2 2 0 0 0 8.500 14.060l-6.140-1.580a.5.5 0 0 1 0-.96L8.500 9.940A2 2 0 0 0 9.940 8.500l1.580-6.140a.5.5 0 0 1 .96 0l1.580 6.140A2 2 0 0 0 15.500 9.940l6.140 1.580a.5.5 0 0 1 0 .96L15.500 14.060a2 2 0 0 0-1.440 1.440l-1.580 6.140a.5.5 0 0 1-.96 0z"/>',
  arrow: '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>', back: '<path d="M19 12H5"/><path d="m12 19-7-7 7-7"/>', stop: '<rect width="14" height="14" x="5" y="5" rx="2"/>', history: '<path d="M3 12a9 9 0 1 0 9-9 9.750 9.750 0 0 0-6.740 2.740L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>',
  refresh: '<path d="M3 12a9 9 0 0 1 9-9 9.750 9.750 0 0 1 6.740 2.740L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.750 9.750 0 0 1-6.740-2.740L3 16"/><path d="M8 16H3v5"/>', star: '<path d="M12 3l2.700 5.700 6.300.8-4.600 4.300 1.200 6.200L12 17l-5.600 3 1.200-6.200L3 9.500l6.300-.8z"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.750" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `cls`: main (filled, one on a screen), quiet, danger, wide. */
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. `cls` 's': the small one. */
const icoBtn = (icon, label, onclick, extra = {}, cls = '') => h('button', { class: 'icon ' + cls, type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
/** `options`: [value, words]. */
const pick = (label, options, value, onchange, extra = {}) => h('select', { class: 'field', 'aria-label': label, onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, words]) => h('option', { value: v, selected: String(v) === String(value ?? '') }, words)))
const toggle = (label, on, onchange, extra = {}) => h('button', { class: 'switch', type: 'button', role: 'switch', 'aria-checked': !!on, 'aria-label': label, onclick: () => onchange(!on), ...extra })
/** A label over its field. */
const labeled = (words, field, hint) => h('label', { class: 'labeled' }, h('span', {}, words), field, hint && h('small', {}, hint))

// ---------- the line at the bottom ----------
let sayTimer
/** One line, with one thing to do about it: `act: [words, work]`. What can be undone stays for 8 seconds. */
function say(text, { error = false, act = null, ms = act ? 8000 : 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'quiet')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- what opens over the screen ----------
const OVER = []
/**
 * Opens a dialog and gives back { box, close, draw }. `body()` is called for each drawing. `foot()` gives the buttons.
 * Escape and the ✕ close it, unless `guard()` answers false. The focus goes back to what opened it.
 */
function dialog({ title, body, foot, width = 680, side = false, guard = null, onclose = null, id = null }) {
  const from = document.activeElement
  const box = h('div', { class: side ? 'drawer' : 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: '-1', id, style: `width:min(${width}px, 100%)` })
  const shade = h('div', { class: 'shade' + (side ? ' right' : '') }, box)
  const it = {
    box, guard,
    draw() {
      const old = box.querySelector(':scope > .in')?.scrollTop ?? 0
      box.replaceChildren(h('header', {}, h('h2', {}, title), h('span', { class: 'gap' }), icoBtn('x', t('app.close'), () => it.ask())), h('div', { class: 'in' }, body(it)), foot ? h('footer', {}, foot(it)) : '')
      box.querySelector(':scope > .in').scrollTop = old
    },
    redraw() { drawAround(() => it.draw(), false) },
    async ask() { if (!guard || await guard()) it.close() },
    close() { if (!OVER.includes(it)) return; OVER.splice(OVER.indexOf(it), 1); shade.remove(); if (from?.isConnected) from.focus(); onclose?.() },
  }
  OVER.push(it)
  it.draw()
  byId('over').append(shade)
  ;(box.querySelector('[autofocus]') ?? box.querySelector('.in input, .in textarea, .in select') ?? box.querySelector('footer .btn') ?? box).focus()
  return it
}
/** A small menu under `anchor`. `items`: { icon, text, act, danger, off, on, id } or null for a line. */
function menu(anchor, items) {
  closeMenu()
  const at = anchor.getBoundingClientRect()
  const list = h('div', { class: 'menu', role: 'menu', id: 'menu' }, items.map((i) => i ? h('button', { type: 'button', role: 'menuitem', id: i.id ?? null, 'aria-current': i.on ? 'true' : null, class: i.danger ? 'danger' : '', disabled: !!i.off, title: i.off || null, onclick: () => { closeMenu(); i.act() } }, i.icon && svg(i.icon), h('span', {}, i.text), i.on && svg('check', 14)) : h('hr')))
  byId('over').append(list)
  const { width, height } = list.getBoundingClientRect()
  list.style.left = `${Math.max(8, Math.min(at.left, innerWidth - width - 8))}px`
  list.style.top = `${at.bottom + height + 8 > innerHeight ? Math.max(8, at.top - height - 4) : at.bottom + 4}px`
  MENU = { list, anchor }
  list.querySelector('button:not(:disabled)')?.focus()
}
let MENU = null
function closeMenu(back = false) { if (!MENU) return; const { list, anchor } = MENU; MENU = null; list.remove(); if (back && anchor.isConnected) anchor.focus() }
addEventListener('pointerdown', (e) => { if (MENU && !MENU.list.contains(e.target)) closeMenu() }, true)
addEventListener('keydown', (e) => {
  if (e.isComposing) return
  if (MENU) {
    const all = [...MENU.list.querySelectorAll('button:not(:disabled)')], n = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeMenu(true) }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all.at((n + (e.key === 'ArrowDown' ? 1 : -1)) % all.length)?.focus() }
    return
  }
  const last = OVER.at(-1)
  if (!last) return
  if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); last.ask() }
  if (e.key === 'Tab') {
    const all = [...last.box.querySelectorAll('button, input, select, textarea, a[href]')].filter((x) => !x.disabled && x.offsetParent)
    const edge = e.shiftKey ? all[0] : all.at(-1)
    if (!last.box.contains(document.activeElement) || document.activeElement === edge) { e.preventDefault(); (e.shiftKey ? all.at(-1) : all[0])?.focus() }
  }
}, true)

// ---------- a text field with candidates ----------
/**
 * A field that offers candidates while the person types, and takes any other text too.
 * `find(q)` gives [{ text, hint, …}] or a promise of it. `onpick(item)` runs once when the text has changed: with the candidate that was
 * chosen, or { text } for what was typed. `onbegin` and `onend`: the person entered and left it. `extra` goes to the input (id, placeholder, maxlength, onkeydown).
 */
function suggestField({ label, value = '', find, onpick, onbegin = null, onend = null, extra = {} }) {
  let list = null, items = [], at = -1, asked = 0, told = value
  const close = () => { list?.remove(); list = null; at = -1; input.setAttribute('aria-expanded', 'false'); input.removeAttribute('aria-activedescendant') }
  const commit = (item) => { close(); if (item.text === told && !item.id) return; told = item.text; input.value = item.text; onpick(item) }
  const mark = (n) => {
    at = n
    ;[...list.children].forEach((o, i) => o.setAttribute('aria-selected', String(i === n)))
    list.children[n]?.scrollIntoView({ block: 'nearest' })
    if (n >= 0) input.setAttribute('aria-activedescendant', `candidate-${n}`)
  }
  const show = async () => {
    const mine = ++asked
    const found = (await Promise.resolve(find(input.value.trim())).catch(() => [])) ?? []
    if (mine !== asked || document.activeElement !== input) return
    close()
    items = found.filter((i) => i.text !== input.value).slice(0, 12)
    if (!items.length) return
    // Not a click: the field would lose the focus and close the list first.
    list = h('div', { class: 'menu candidates', role: 'listbox', id: 'candidates', 'aria-label': label }, items.map((i, n) => h('button', { type: 'button', role: 'option', tabindex: '-1', id: `candidate-${n}`, 'aria-selected': false, onpointerdown: (e) => { e.preventDefault(); commit(i) } }, h('span', {}, i.text), i.hint && h('small', {}, i.hint))))
    const box = input.getBoundingClientRect()
    byId('over').append(list)
    const below = box.bottom + list.offsetHeight + 8 < innerHeight
    Object.assign(list.style, { left: `${box.left}px`, width: `${Math.max(box.width, 180)}px`, top: `${below ? box.bottom + 4 : Math.max(8, box.top - list.offsetHeight - 4)}px` })
    input.setAttribute('aria-expanded', 'true')
  }
  const { onkeydown, ...rest } = extra
  const input = h('input', { class: 'field', type: 'text', role: 'combobox', autocomplete: 'off', spellcheck: 'false', 'aria-label': label, 'aria-expanded': false, 'aria-controls': 'candidates', 'aria-autocomplete': 'list', value,
    oninput: () => { onbegin?.(); show() }, onfocus: () => { onbegin?.(); show() }, onblur: () => { asked++; close(); onend?.() }, onchange: () => commit({ text: input.value.trim() }),
    onkeydown: (e) => {
      if (e.isComposing) return
      if (list && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); return mark((at + (e.key === 'ArrowDown' ? 1 : at < 0 ? 0 : -1) + items.length) % items.length) }
      if (list && e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); return close() }
      if (list && e.key === 'Enter' && at >= 0) { e.preventDefault(); return commit(items[at]) }
      onkeydown?.(e)
    }, ...rest })
  // Drawn anew while the list is open: the new field opens its own.
  new MutationObserver((_, o) => { if (!input.isConnected && list) { close(); o.disconnect() } }).observe(byId('app'), { childList: true })
  return input
}
/** What `find` of a suggestField usually is: the names that hold what was typed. */
const holding = (names, q) => { const k = q.toLocaleLowerCase(lang); return names.filter((n) => n && n.toLocaleLowerCase(lang).includes(k)) }
/** A button that shows it is working, and cannot be pressed twice, until `work` is over. */
async function pressed(e, work) {
  const b = e.currentTarget
  if (b.getAttribute('aria-busy') === 'true') return
  b.setAttribute('aria-busy', 'true')
  const late = setTimeout(() => b.prepend(spin()), 200)
  try { await work() } catch (err) { sayError(err) } finally { clearTimeout(late); b.removeAttribute('aria-busy'); b.querySelector(':scope > .spin')?.remove() }
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { value: text, style: 'position:fixed;opacity:0' }), from = document.activeElement
    document.body.append(box); box.select(); document.execCommand('copy'); box.remove(); from?.focus()
  }
  say(t('app.copied'))
}

// ---------- numbers ----------
/** Reads what a person types: `1,234.5`, `1.234,5` in a language with a decimal comma, full-width digits. null when it is no number. */
function readNumber(text) {
  const s = String(text ?? '').normalize('NFKC').replace(/[\s'’]/g, '').replace(/[^\d.,+-]/g, '')
  if (!/\d/.test(s)) return null
  const comma = new Intl.NumberFormat(lang).format(1.5)[1] === ','
  let plain
  if (s.includes(',') && s.includes('.')) plain = s.lastIndexOf(',') > s.lastIndexOf('.') ? s.replace(/\./g, '').replace(',', '.') : s.replace(/,/g, '')
  else if (comma) plain = /^[+-]?\d{1,3}(\.\d{3})+$/.test(s) ? s.replace(/\./g, '') : s.replace(',', '.')
  else plain = /^[+-]?\d{1,3}(,\d{3})+(\.|$)/.test(s) ? s.replace(/,/g, '') : s.replace(',', '.')
  const n = Number(plain)
  return Number.isFinite(n) ? n : null
}
const num = (n, most = 4, least = 0) => n == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: most, minimumFractionDigits: least }).format(n)
const digitsOf = (currency) => S?.currencies.find((c) => c.code === currency)?.digits ?? 2
/** An amount in the smallest unit, with the sign of the currency only when `sign`. */
function money(minor, currency, sign = false) {
  if (minor == null) return ''
  const d = digitsOf(currency)
  return new Intl.NumberFormat(lang, { ...(sign ? { style: 'currency', currency, currencyDisplay: 'narrowSymbol' } : {}), minimumFractionDigits: d, maximumFractionDigits: d }).format(minor / 10 ** d)
}
/** What the line costs for one piece, cut off like every amount here. */
const each = (minor, quantity) => Math.floor(minor / quantity)
/** A price a person wrote (_e4). `least`: decimals that are always shown. */
const price = (e4, currency, least = 0, sign = false) => e4 == null ? '' : new Intl.NumberFormat(lang, { ...(sign ? { style: 'currency', currency, currencyDisplay: 'narrowSymbol' } : {}), minimumFractionDigits: Math.max(least, e4 % 10000 ? Math.min(digitsOf(currency), 4) : 0), maximumFractionDigits: 4 }).format(e4 / 10000)
const toE4 = (text) => { const n = readNumber(text); return n == null ? null : Math.round(n * 10000) }
const percent = (bp, most = 2, least = 0) => bp == null ? '—' : `${num(bp / 100, most, least)}%`
const toBp = (text) => { const n = readNumber(text); return n == null ? null : Math.round(n * 100) }
const TIME = { h: 360000, m: 6000, s: 100 }
/** `1.45시간`. `unit`: h, m or s. */
const time = (cs, unit = 'm') => cs == null ? '—' : t(`app.time.${unit}`, { n: num(cs / TIME[unit], 2) })
const toCs = (text, unit) => { const n = readNumber(text); return n == null ? null : Math.round(n * TIME[unit]) }
const INCH = 25.4
/** A length in mm as a number in `unit`, without the unit. */
const len = (mm, unit = 'mm') => mm == null ? '' : num(unit === 'in' ? mm / INCH : mm, unit === 'in' ? 5 : 4)
const toMm = (text, unit) => { const n = readNumber(text); return n == null ? null : unit === 'in' ? n * INCH : n }
/** Today the time, this year the day, else with the year. */
function when(ms) {
  if (ms == null) return ''
  const d = new Date(ms), n = new Date(), same = d.toDateString() === n.toDateString()
  return new Intl.DateTimeFormat(lang, same ? { timeStyle: 'short' } : d.getFullYear() === n.getFullYear() ? { month: 'long', day: 'numeric' } : { dateStyle: 'medium' }).format(d)
}
const nameOf = (part) => part.number || part.name || part.file_name || part.files?.find((f) => f.is_main)?.name || t('app.unnamed')

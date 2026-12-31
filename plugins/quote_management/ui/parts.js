// The pieces every screen here is made of: icons, buttons, fields, lists to choose from, and what opens over the screen.
const ICONS = {
  home: '<path d="M3 10.5 12 3l9 7.5"/><path d="M5 9v11h14V9"/><path d="M10 20v-6h4v6"/>',
  quote: '<path d="M14 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8z"/><path d="M14 3v5h5"/><path d="M9 13h6M9 17h4"/>',
  delivery: '<path d="M14 17V6H2v11h2"/><path d="M14 9h4l4 4v4h-2"/><circle cx="7" cy="17.5" r="2"/><circle cx="17" cy="17.5" r="2"/><path d="M9 17.5h6"/>',
  invoice: '<path d="M5 3v18l2.3-1.5L9.7 21l2.3-1.5 2.3 1.5 2.4-1.5L19 21V3l-2.3 1.5L14.3 3 12 4.5 9.7 3 7.3 4.5z"/><path d="M9 9h6M9 13h6"/>',
  repeat: '<path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/>',
  payment: '<path d="M12 3v11"/><path d="m8 10 4 4 4-4"/><path d="M3 14v5a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-5"/>',
  customer: '<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4 3.6-6.5 8-6.5s8 2.5 8 6.5"/>',
  item: '<path d="m12 3 8.5 4.7v8.6L12 21l-8.5-4.7V7.7z"/><path d="m3.5 7.7 8.5 4.8 8.5-4.8"/><path d="M12 12.5V21"/>',
  report: '<path d="M4 20V11M10 20V4M16 20v-6M21 20H3"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m20.5 20.5-4.5-4.5"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  x: '<path d="M18 6 6 18M6 6l12 12"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  right: '<path d="m9 6 6 6-6 6"/>',
  left: '<path d="m15 6-6 6 6 6"/>',
  more: '<circle cx="12" cy="5" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="12" cy="19" r="1"/>',
  grip: '<circle cx="9" cy="6" r="1"/><circle cx="15" cy="6" r="1"/><circle cx="9" cy="12" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="9" cy="18" r="1"/><circle cx="15" cy="18" r="1"/>',
  pen: '<path d="M4 20h4L19.5 8.5a2.1 2.1 0 0 0-3-3L5 17z"/><path d="m14.5 7.5 3 3"/>',
  mail: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3.5 7 8.5 6 8.5-6"/>',
  pdf: '<path d="M14 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8z"/><path d="M14 3v5h5"/><path d="M12 11v6"/><path d="m9.5 14.5 2.5 2.5 2.5-2.5"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/><path d="M10 11v5M14 11v5"/>',
  copy: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>',
  clip: '<path d="m20 11.5-8.3 8.3a5.2 5.2 0 0 1-7.4-7.4l8.6-8.5a3.5 3.5 0 0 1 4.9 4.9l-8.5 8.5a1.7 1.7 0 0 1-2.5-2.5l7.8-7.7"/>',
  chat: '<path d="M4 4h16v12H9l-5 4z"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>',
  alarm: '<circle cx="12" cy="13" r="7.5"/><path d="M12 9v4l2.5 1.5M4 5l3-2.5M20 5l-3-2.5"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  star: '<path d="m12 3.5 2.6 5.4 5.9.8-4.3 4.1 1 5.9-5.2-2.8-5.2 2.8 1-5.9L3.5 9.7l5.9-.8z"/>',
  text: '<path d="M4 6h16M4 11h10M4 16h7"/><path d="m18 13 1 2.5 2.5 1-2.5 1-1 2.5-1-2.5-2.5-1 2.5-1z"/>',
  file: '<path d="M14 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8z"/><path d="M14 3v5h5"/>',
  up: '<path d="M12 20V9"/><path d="m8 13 4-4 4 4"/><path d="M4 4h16"/>',
  menu: '<path d="M4 6h16M4 12h16M4 18h16"/>',
  slim: '<path d="m11 6-6 6 6 6M19 6l-6 6 6 6"/>',
  filter: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
  calc: '<rect x="5" y="3" width="14" height="18" rx="2"/><path d="M8.5 7h7M8.5 12h.01M12 12h.01M15.5 12h.01M8.5 16.5h.01M12 16.5h.01M15.5 16.5h.01"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',
  undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `btn('Save', save, 'fill', { id: 'save' })`. Classes: fill · quiet · small · danger. */
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { type: 'button', 'aria-label': label, title: label, onclick, ...extra, class: 'icon ' + (extra.class ?? '') }, svg(icon))
/** A button with a second, narrow one beside it that opens `items` (see `openMenu`). */
const split = (text, onclick, label, items, cls = '', extra = {}) => h('span', { class: 'split' }, btn(text, onclick, cls, extra),
  h('button', { class: 'btn ' + cls, type: 'button', 'aria-label': label, title: label, 'aria-haspopup': 'menu', onclick: (e) => openMenu(e.currentTarget, typeof items === 'function' ? items() : items) }, svg('down', 14)))
const toggle = (text, on, onclick, extra = {}) => h('button', { class: 'switch', type: 'button', role: 'switch', 'aria-checked': !!on, onclick, ...extra }, text)
/** `options`: [[value, text], …] */
const seg = (options, value, onpick, label) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.map(([v, text]) => h('button', { type: 'button', 'aria-pressed': v === value, onclick: () => onpick(v) }, text)))
const tabs = (options, value, onpick) => h('div', { class: 'tabs', role: 'tablist' }, options.map(([v, text]) => h('button', { type: 'button', role: 'tab', 'aria-selected': v === value, 'data-tab': v, onclick: () => onpick(v) }, text)))
const select = (options, value, onchange, extra = {}) => {
  const el = h('select', { ...extra, onchange: (e) => onchange(e.target.value) }, options.map(([v, text]) => h('option', { value: v }, text)))
  el.value = value ?? ''
  return el
}
const state = (st) => h('span', { class: 'st', 'data-st': st }, t(`st.${st}`))

// ---------- amounts and dates ----------
/** The company's currency: `code` and how many `digits` its smallest unit has. The server fills it in. */
let CUR = { code: 'KRW', digits: 0 }
/** An amount in the smallest unit, without the currency. */
const amount = (n) => new Intl.NumberFormat(lang, { minimumFractionDigits: CUR.digits, maximumFractionDigits: CUR.digits }).format((n ?? 0) / 10 ** CUR.digits)
/** The same with its currency. */
const money = (n) => (CUR.code === 'KRW' && lang === 'ko' ? `${amount(n)}원` : new Intl.NumberFormat(lang, { style: 'currency', currency: CUR.code, minimumFractionDigits: CUR.digits, maximumFractionDigits: CUR.digits }).format((n ?? 0) / 10 ** CUR.digits))
/** An amount in the smallest unit as the text the server takes and gives for what a person types: '1200.50'. */
const plain = (n) => { const s = String(Math.abs(n)).padStart(CUR.digits + 1, '0'); return (n < 0 ? '-' : '') + (CUR.digits ? `${s.slice(0, -CUR.digits)}.${s.slice(-CUR.digits)}` : s) }
const DECIMAL = () => (1.5).toLocaleString(lang).includes(',') ? ',' : '.'
/** What a person typed, as '1200.5' or a sum such as '4500*0.9'. */
const typed = (text) => { const s = String(text).replace(/[\s\u00a0\u202f'원₩$€¥]/g, ''); return DECIMAL() === ',' ? s.replaceAll('.', '').replaceAll(',', '.') : s.replaceAll(',', '') }
/** '1200.5' as a person reads it. */
const shown = (s) => { const m = /^(-?)(\d+)(?:\.(\d+))?$/.exec(String(s ?? '')); return m ? m[1] + new Intl.NumberFormat(lang, { useGrouping: 'always' }).format(BigInt(m[2])) + (m[3] ? DECIMAL() + m[3] : '') : String(s ?? '') }
/** A field for a number. `onnumber` gets what was typed, ready for the server; the field shows it grouped when it is left. */
const number = (value, onnumber, extra = {}) => h('input', { inputmode: 'decimal', autocomplete: 'off', ...extra, class: 'num ' + (extra.class ?? ''), value: shown(value),
  oninput: (e) => { onnumber(typed(e.target.value)); extra.oninput?.(e) }, onfocus: (e) => { e.target.select(); e.target.dataset.fresh = '1' },
  // The release of the press that entered the field would take the selection away.
  onmouseup: (e) => { if (e.target.dataset.fresh) e.preventDefault(); delete e.target.dataset.fresh },
  onchange: (e) => { const s = typed(e.target.value); e.target.value = shown(s); extra.onchange?.(e) } })
/** Where the short form still spells the month out, the day is written in numbers: it has to fit a column. */
const DAY_STYLE = () => (['es', 'fr', 'pt-BR'].includes(lang) ? { day: '2-digit', month: '2-digit', year: 'numeric' } : { dateStyle: 'medium' })
const day = (s) => (s ? new Intl.DateTimeFormat(lang, { ...DAY_STYLE(), timeZone: 'UTC' }).format(new Date(`${s}T00:00:00Z`)) : '')
const shortDay = (s) => (s ? new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', timeZone: 'UTC' }).format(new Date(`${s}T00:00:00Z`)) : '')
const moment = (ms) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(ms)
const size = (bytes) => (bytes < 1e6 ? `${comma(Math.max(1, Math.round(bytes / 1000)))} KB` : `${new Intl.NumberFormat(lang, { maximumFractionDigits: 1 }).format(bytes / 1e6)} MB`)

// ---------- fields ----------
let fieldSeq = 0
/** A name and its field on one line. `o`: need · hint · error · long · after. */
function field(label, control, o = {}) {
  const input = control.matches?.('input, select, textarea') ? control : control.querySelector?.('input, select, textarea')
  if (input && !input.id) input.id = `f${++fieldSeq}`
  if (input && o.name) input.dataset.field = o.name
  if (input && o.error) input.setAttribute('aria-invalid', 'true')
  return h('div', { class: 'field ' + (o.long ? 'long ' : '') + (o.class ?? '') },
    h('label', { class: o.need ? 'need' : '', for: input?.id }, label),
    h('div', {}, control, o.hint && h('p', { class: 'sub' }, o.hint), o.error && h('p', { class: 'bad', role: 'alert' }, o.error)), o.after)
}
/**
 * A field with a list under it. `load(q)` gives rows, at once or later: { id, name, sub, right, group, onpick }.
 * `onpick(row)` when one is chosen, `ontype(text)` for what is typed. `foot`: rows that are always last, such as "New customer".
 */
function combo({ value = '', label, placeholder, load, onpick, ontype, foot = [], extra = {}, multiline = false }) {
  const list = h('div', { class: 'drop', role: 'listbox', hidden: true, id: `drop${++fieldSeq}` })
  let rows = [], at = -1, turn = 0
  const box = h(multiline ? 'textarea' : 'input', { ...(multiline && { rows: 1 }), autocomplete: 'off', role: 'combobox', 'aria-expanded': 'false', 'aria-controls': list.id, 'aria-label': label, placeholder, ...extra, value })
  // What is still being looked for would open the list again.
  const close = () => { turn++; list.hidden = true; at = -1; box.setAttribute('aria-expanded', 'false') }
  const take = (r) => { close(); if (r.onpick) r.onpick(box.value); else { box.value = r.name; onpick?.(r) } }
  const paint = () => {
    let group = null
    list.replaceChildren(...rows.flatMap((r, n) => {
      const el = h('button', { class: 'pick', type: 'button', role: 'option', tabindex: -1, 'aria-selected': n === at, onmousedown: (e) => e.preventDefault(), onclick: () => take(r) },
        r.icon && svg(r.icon, 14), h('span', { class: 'gap clip' }, r.name, r.sub && h('span', { class: 'sub' }, ' ' + r.sub)), r.right && h('span', { class: 'num' }, r.right))
      const title = r.group && r.group !== group ? [h('p', { class: 'menu-title' }, r.group)] : []
      group = r.group
      return [...title, el]
    }))
    list.hidden = !rows.length
    box.setAttribute('aria-expanded', String(!list.hidden))
    list.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
  }
  const ask = async (q) => {
    const mine = ++turn
    const parts = [].concat(load(q))
    const got = parts.map(() => [])
    const show = () => { if (mine !== turn || document.activeElement !== box) return; rows = [...got.flat(), ...foot]; at = Math.min(at, rows.length - 1); paint() }
    await Promise.all(parts.map(async (p, n) => { try { got[n] = await p; show() } catch (e) { console.error(e) } }))
  }
  box.addEventListener('focus', () => ask(extra.askAll ? '' : box.value))
  box.addEventListener('click', () => { if (list.hidden) ask(box.value) })
  box.addEventListener('input', () => { ontype?.(box.value); at = -1; ask(box.value) })
  box.addEventListener('blur', close)
  box.addEventListener('keydown', (e) => {
    if (e.isComposing) return
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (list.hidden) return ask(box.value)
      const n = rows.length || 1
      at = e.key === 'ArrowDown' ? (at + 1) % n : (Math.max(at, 0) - 1 + n) % n
      paint()
    } else if (e.key === 'Enter' && at >= 0) { e.preventDefault(); take(rows[at]) } else if (e.key === 'Escape' && !list.hidden) { e.stopPropagation(); close() }
  })
  const el = h('div', { class: 'combo' }, box, list)
  el.box = box
  return el
}

// ---------- over the screen ----------
const OVER = []
/** Every kind of thing that opens over the screen closes with Escape, the last one first, and gives the focus back. */
function over(el, { onclose, holds } = {}) {
  const back = document.activeElement
  const o = { el, holds, close: () => { const n = OVER.indexOf(o); if (n < 0) return; OVER.splice(n, 1); el.remove(); if (back?.isConnected) back.focus({ preventScroll: true }); onclose?.() } }
  OVER.push(o)
  document.body.append(el)
  return o
}
/** Asks before what was typed is lost. */
const mayLose = async (o) => !o.holds?.() || (await confirmAsk(t('leave.title'), t('leave.body'), t('leave.go'), true))
addEventListener('keydown', async (e) => {
  if (e.key !== 'Escape' || e.isComposing || !OVER.length) return
  e.preventDefault()
  e.stopPropagation()
  const o = OVER.at(-1)
  if (await mayLose(o)) o.close()
})
/** Tab stays inside. */
const inside = (e) => {
  if (e.key !== 'Tab') return
  const all = [...e.currentTarget.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.tabIndex >= 0 && x.offsetParent)
  const [first, last] = [all[0], all.at(-1)]
  if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus() } else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus() }
}
function sheetOf(cls, title, body, foot, o) {
  const head = h('div', { class: 'over-head' }, h('h2', { class: 'gap clip' }, title), icoBtn('x', t('close'), async () => { if (await mayLose(me)) me.close() }))
  const box = h('div', { class: cls, role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: -1, onkeydown: inside, ...(o.width && { style: `--w:${o.width}px` }), id: o.id }, head, h('div', { class: 'over-body' }, body), foot && h('div', { class: 'over-foot' }, foot))
  const veil = h('div', { class: 'veil', onmousedown: (e) => { if (e.target === veil && !o.holds?.()) me.close() } }, box)
  const me = over(veil, o)
  me.box = box
  me.body = box.querySelector('.over-body')
  me.foot = box.querySelector('.over-foot')
  ;(box.querySelector('.over-body [autofocus], .over-body input, .over-body select, .over-body textarea') ?? box).focus({ preventScroll: true })
  return me
}
/** `openDialog(title, body, foot, { width, id, holds, onclose })` gives { close, body, foot }. `holds()`: something typed would be lost. */
const openDialog = (title, body, foot, o = {}) => sheetOf('dialog', title, body, foot, o)
const openPanel = (title, body, foot, o = {}) => sheetOf('panel', title, body, foot, o)
/** `items`: { text, icon, do, danger, disabled, why, on } · 'line' · { title }. `at`: the button it opens from. */
function openMenu(at, items) {
  at.setAttribute('aria-expanded', 'true')
  const pick = (i) => h('button', { class: 'pick ' + (i.danger ? 'danger' : ''), type: 'button', role: i.on == null ? 'menuitem' : 'menuitemcheckbox', 'aria-checked': i.on ?? null, disabled: i.disabled, title: i.why, onclick: () => { me.close(); i.do() } },
    i.icon && svg(i.icon), h('span', { class: 'gap' }, i.text, i.why && h('span', { class: 'sub' }, ' ' + i.why)), i.on && svg('check', 14))
  const box = h('div', { class: 'menu', role: 'menu', onkeydown: (e) => {
    const all = [...box.querySelectorAll('button:not(:disabled), input')], n = all.indexOf(document.activeElement)
    if (e.key === 'ArrowDown') { e.preventDefault(); all[(n + 1) % all.length].focus() }
    if (e.key === 'ArrowUp') { e.preventDefault(); all[(n - 1 + all.length) % all.length].focus() }
    if (e.key === 'Tab') me.close()
  } }, items.filter(Boolean).map((i) => (i === 'line' ? h('hr') : i instanceof Node ? i : i.title ? h('p', { class: 'menu-title' }, i.title) : pick(i))))
  const veil = h('div', { style: 'position:fixed;inset:0;z-index:60', onmousedown: (e) => { if (e.target === veil) { e.preventDefault(); me.close() } } }, box)
  const me = over(veil, { onclose: () => at.setAttribute('aria-expanded', 'false') })
  const r = at.getBoundingClientRect(), b = box.getBoundingClientRect()
  box.style.left = `${Math.max(8, Math.min(r.left, innerWidth - b.width - 8))}px`
  box.style.top = `${r.bottom + 4 + b.height > innerHeight - 8 ? Math.max(8, r.top - b.height - 4) : r.bottom + 4}px`
  box.querySelector('input, button:not(:disabled)')?.focus({ preventScroll: true })
  return me
}

/** The screens by the first part of their place. Each file adds its own: see main.js. */
const SCREENS = {}
/** What the server last said about everything that is not a list: `state` in contract. */
let S = null

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = act ? 8000 : 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : ''), role: error ? 'alert' : null }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 7000 })
/** Says what was done, with a button that takes it back when the server gave an `undo`. */
const sayDone = (text, undo) => say(text, undo ? { act: [t('undo'), async () => { try { await call('undo', { token: undo }); await refresh(); say(t('undone')) } catch (e) { sayError(e) } }] } : {})

/** A title that opens and closes what is under it. */
function fold(title, count, body, open = false) {
  const inner = h('div', { hidden: !open }, open ? body() : null)
  return h('div', { class: 'fold' }, h('button', { type: 'button', 'aria-expanded': open, onclick: (e) => { const on = inner.hidden; if (on) inner.replaceChildren(...[body()].flat().filter(Boolean)); inner.hidden = !on; e.currentTarget.setAttribute('aria-expanded', String(on)) } },
    svg('right', 14), title, count != null && h('span', { class: 'sub' }, comma(count))), inner)
}

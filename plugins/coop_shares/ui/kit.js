// Pieces every screen is made of: money, dates, fields, the member picker and the dialog.

// ---------- money and dates ----------
/** Amounts travel as whole numbers of the currency's smallest unit. */
let asked = null
const DIGITS = { KRW: 0, JPY: 0, USD: 2, CNY: 2, EUR: 2, BRL: 2 }
const digits = () => (asked ? DIGITS[asked] : S?.digits) ?? 0
const currencyNow = () => asked ?? S?.setup?.currency ?? S?.currency ?? 'KRW'
/** Reads and writes money in another currency than the saved one, while `work` runs. */
function inCurrency(code, work) { const was = asked; asked = code; try { return work() } finally { asked = was } }
const MINUS = '−'
const plain = (n) => new Intl.NumberFormat(lang, { minimumFractionDigits: digits(), maximumFractionDigits: digits() }).format(Math.abs(n) / 10 ** digits())
/** The bare number with a minus, but no plus: `−10,000`. */
const signedPlain = (n) => (n < 0 ? MINUS : '') + plain(n)
/** `100,000원` or `$1,000.00` */
function money(n) {
  const sign = n < 0 ? MINUS : ''
  const currency = currencyNow()
  if (lang === 'ko' && currency === 'KRW') return `${sign}${plain(n)}원`
  return sign + new Intl.NumberFormat(lang, { style: 'currency', currency, currencyDisplay: 'narrowSymbol', minimumFractionDigits: digits(), maximumFractionDigits: digits() }).format(Math.abs(n) / 10 ** digits())
}
/** The number and its unit apart, for the big figures. */
const moneyParts = (n) => (lang === 'ko' && currencyNow() === 'KRW' ? [(n < 0 ? MINUS : '') + plain(n), '원'] : [money(n), ''])
/** With its sign: `+30,000`, `−50,000`, `0`. */
const signed = (n, show = plain) => (n === 0 ? show(0) : (n > 0 ? '+' : MINUS) + show(Math.abs(n)))
const count = (n) => (n < 0 ? MINUS : '') + comma(Math.abs(n))
const signedCount = (n) => signed(n, comma)
const gapClass = (n) => (n < 0 ? 'minus' : n > 0 ? 'plus' : 'cut')
/** What a person typed, in the smallest unit. `null` when it is no amount. The last mark counts as decimal only before one or two digits. */
function readMoney(text) {
  const clean = String(text ?? '').replace(/[\s,₩￦$¥€원]|R\$/g, (c) => (c === ',' ? ',' : ''))
  const m = /^(\d+|\d{1,3}(?:[.,]\d{3})+)(?:[.,](\d{1,2}))?$/.exec(clean)
  if (!m || (m[2] && !digits())) return null
  const n = Number(m[1].replace(/[.,]/g, '')) * 10 ** digits() + Number((m[2] ?? '').padEnd(digits(), '0') || 0)
  return Number.isSafeInteger(n) ? n : null
}
const readCount = (text) => { const c = String(text ?? '').replace(/[\s,]/g, ''); return /^\d{1,9}$/.test(c) ? Number(c) : null }
/** Days are written `2026-12-30` in every language, as in the register. */
const today = () => S?.today ?? ''
const dayOf = (y, m, d) => `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`

// ---------- fields ----------
let fieldSeq = 0
/** `box` is the control. A `hint` or an error sits under it. */
function field(label, box, { need = false, hint = null, error = null, cls = '' } = {}) {
  const input = box.matches('input, select, textarea') ? box : box.querySelector('input, select, textarea')
  const id = input.id || (input.id = `f${++fieldSeq}`)
  const under = error || hint
  if (under) input.setAttribute('aria-describedby', `${id}-h`)
  if (error) input.setAttribute('aria-invalid', 'true')
  return h('div', { class: 'field ' + cls }, h('label', { for: id }, label, need && h('em', { 'aria-hidden': 'true' }, ' *')), box, under && h('p', { id: `${id}-h`, class: error ? 'wrong' : 'hint' }, under))
}
/** A date. An empty one says `blank` instead of the browser's grey day. */
function dateBox(value, onchange, { label = null, blank = t('common.blank_date'), max = today(), ...extra } = {}) {
  const input = h('input', { type: 'date', value: value || '', max: max || null, 'aria-label': label, ...extra })
  const box = h('span', { class: 'date' + (value ? '' : ' blank'), 'data-blank': blank }, input)
  // Typing a year passes through 0002 and 0020, and a month through January: wait until the typing rests.
  let timer, typed = false, told = input.value
  const tell = () => {
    clearTimeout(timer)
    typed = false
    // Left with the year half typed.
    if (input.value && input.value < '1900') { input.value = told; box.classList.toggle('blank', !told) }
    if (input.value !== told) { told = input.value; onchange(told) }
  }
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter') tell(); else if (e.key !== 'Tab') typed = true })
  input.addEventListener('pointerdown', () => { typed = false })
  input.addEventListener('change', () => {
    box.classList.toggle('blank', !input.value)
    clearTimeout(timer)
    if (typed) timer = setTimeout(() => { if (!input.value || input.value >= '1900') tell() }, 900)
    else tell()
  })
  input.addEventListener('blur', tell)
  return box
}
/** Keeps commas in while typing. `onvalue` gets the smallest unit, or `null`, and the text. Text given as `value` is shown as it is. */
function moneyBox(value, onvalue, extra = {}) {
  const code = asked
  const input = h('input', { class: 'num', inputmode: 'decimal', autocomplete: 'off', maxlength: 24, value: typeof value === 'string' ? value : value == null ? '' : plain(value), ...extra })
  input.addEventListener('input', () => inCurrency(code, () => {
    const right = input.value.length - input.selectionStart
    const mark = new Intl.NumberFormat(lang).formatToParts(1.5).find((p) => p.type === 'decimal').value
    const cut = digits() ? input.value.indexOf(mark) : -1
    const whole = (cut < 0 ? input.value : input.value.slice(0, cut)).replace(/[.,\s]/g, '')
    if (/^\d{1,15}$/.test(whole)) {
      input.value = comma(Number(whole)) + (cut < 0 ? '' : input.value.slice(cut))
      const at = Math.max(0, input.value.length - right)
      input.setSelectionRange(at, at)
    }
    onvalue(input.value.trim() ? readMoney(input.value) : null, input.value)
  }))
  return input
}
const seg = (value, options, onpick, { cls = '', label = null, id = null } = {}) => h('div', { class: 'seg ' + cls, role: 'group', 'aria-label': label, id },
  options.map(([v, text]) => h('button', { type: 'button', id: id && `${id}-${v}`, 'data-v': v, 'aria-pressed': v === value ? 'true' : 'false', onclick: () => v !== value && onpick(v) }, text)))
/** How wide words are in a font: `measureWith('14px system-ui')(text)`. */
const pen = document.createElement('canvas').getContext('2d')
const measureWith = (font) => (text) => { pen.font = font; return pen.measureText(text).width }
/** Looks while typing stops, not at every key. */
function searchBox(value, onfind, placeholder, extra = {}) {
  let timer
  const input = h('input', { type: 'text', value, placeholder, 'aria-label': placeholder, maxlength: 60, ...extra })
  input.addEventListener('input', (e) => { clearTimeout(timer); if (!e.isComposing) timer = setTimeout(() => onfind(input.value.trim()), 250) })
  input.addEventListener('compositionend', () => { clearTimeout(timer); timer = setTimeout(() => onfind(input.value.trim()), 250) })
  // Never narrower than the words that say what it looks for.
  const wide = Math.ceil(measureWith(`14px ${getComputedStyle(document.body).fontFamily}`)(placeholder)) + 48
  return h('div', { class: 'search', style: `min-width:min(${wide}px, 100%)` }, svg('find', 16), input)
}

// ---------- people ----------
/** What tells two members of one name apart. */
const tellApart = (m) => [t('common.no', { no: m.no }), m.phone4 && t('common.phone', { phone: m.phone4 })].filter(Boolean).join(' · ')
/** The name, and which one when another member has it too. */
const nameApart = (m) => (m.same_name ? `${m.name} (${tellApart(m)})` : m.name)
/** Saves a record written by hand. One that is there already goes in again only when a person says so, else gives `null`. */
async function saveOnce(method, args) {
  try { return await call(method, args) } catch (e) {
    const title = { 'error.same_deposit': 'deposits.again', 'error.same_refund': 'refunds.again' }[errorKey(e)]
    if (!title) throw e
    return (await confirmAsk(t(title), failText(e), t('common.add_anyway'))) ? call(method, { ...args, again: true }) : null
  }
}
const who = (m, extra = null) => h('div', { class: 'who' }, h('b', {}, m.name), h('span', {}, tellApart(m), extra))
/** On while a redraw gives the focus back: nobody asked for the list of members to open. */
let refocusing = false
const focusAgain = (el) => { refocusing = true; el.focus({ preventScroll: true }); refocusing = false }
/** Type to find a member and pick one. `onpick` gets `{ id, no, name, phone4 }` or `null`. */
function memberBox(picked, onpick, { id = null, label = t('common.pick_member'), invalid = false } = {}) {
  let found = [], at = -1, turn = 0
  const show = (m) => (m ? `${m.name} · ${tellApart(m)}` : '')
  const listId = `m${++fieldSeq}`
  const input = h('input', { id, value: show(picked), placeholder: t('common.find_member'), 'aria-label': label, 'aria-invalid': invalid ? 'true' : null, role: 'combobox', 'aria-expanded': 'false', 'aria-controls': listId, autocomplete: 'off', maxlength: 60 })
  const list = h('ul', { id: listId, role: 'listbox', class: 'found', hidden: true })
  const box = h('div', { class: 'pickone' }, input, list)
  const shut = () => { list.hidden = true; at = -1; input.setAttribute('aria-expanded', 'false') }
  const pick = (m) => { picked = m; input.value = show(m); shut(); onpick(m) }
  const draw = () => {
    fill(list, found.length ? found.map((m, n) => h('li', { role: 'option', id: `${listId}-${n}`, 'aria-selected': n === at ? 'true' : 'false', onmousedown: (e) => { e.preventDefault(); pick(m) } }, h('b', {}, m.name), h('span', { class: 'hint' }, tellApart(m), m.status === 'out' && ` · ${t('common.left_member')}`))) : h('li', { class: 'hint' }, t('common.nobody')))
    list.hidden = false
    input.setAttribute('aria-expanded', 'true')
    at >= 0 ? input.setAttribute('aria-activedescendant', `${listId}-${at}`) : input.removeAttribute('aria-activedescendant')
    // Below the field, over everything, also inside a dialog that scrolls.
    const r = input.getBoundingClientRect(), under = innerHeight - r.bottom
    Object.assign(list.style, { left: `${r.left}px`, width: `${r.width}px`, top: under > 220 ? `${r.bottom + 4}px` : 'auto', bottom: under > 220 ? 'auto' : `${innerHeight - r.top + 4}px` })
  }
  const find = async () => {
    const mine = ++turn
    try { const { rows } = await call('members.find', { q: input.value === show(picked) ? '' : input.value.trim() }); if (mine === turn && document.activeElement === input) { found = rows; at = -1; draw() } } catch (e) { sayError(e) }
  }
  input.addEventListener('focus', () => { if (refocusing && picked) return; input.select(); find() })
  input.addEventListener('input', () => { if (picked) { picked = null; onpick(null) } find() })
  input.addEventListener('blur', () => { turn++; shut(); if (!picked) input.value = '' })
  input.addEventListener('keydown', (e) => {
    if (e.isComposing || list.hidden) return
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); at = Math.max(0, Math.min(found.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1))); draw() }
    if (e.key === 'Enter' && found.length) { e.preventDefault(); e.stopPropagation(); pick(found[Math.max(0, at)]) }
    if (e.key === 'Escape') { e.stopPropagation(); shut() }
  })
  return box
}

// ---------- dialog ----------
let openDialog = null
/**
 * One dialog over the screen. `title()` gives its name. `body(redraw)` gives its fields and is called again by `redraw()`.
 * `save` is `[the key of its text, async work]`: the button locks while the work runs and the dialog closes when it gives anything but `false`.
 * `dirty()` lists the names of fields changed and not saved: closing asks about them first.
 * `again()` says in the new language what `body` only puts in its place.
 */
function dialog({ title, body, save = null, dirty = () => [], wide = false, danger = false, extra = null, onclose = () => {}, again = () => {} }) {
  closeDialog(true)
  const back = document.activeElement
  const head = h('header'), top = h('div', { class: 'top' }), content = h('div', { class: 'fields' }), foot = h('footer')
  const box = h('div', { class: 'dialog' + (wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true' }, head, top, content, foot), shade = h('div', { class: 'shade' }, box)
  let busy = false, note = null
  /** `make` gives what is wrong, and is asked again in another language. */
  const warn = (make) => { note = make; const node = make?.(); fill(top, node); return node }
  const d = { warn, redraw, shut, save: go, el: shade, again: () => { again(); name(); warn(note); redraw() } }
  function name() {
    box.setAttribute('aria-label', title())
    fill(head, h('h2', {}, title()), icoBtn('x', t('common.close'), () => shut()))
  }
  function redraw() {
    const focus = shade.contains(document.activeElement) ? document.activeElement.id : null
    const from = focus && byId(focus)?.selectionStart, typed = focus && byId(focus).matches('input.num') ? byId(focus).value : null
    fill(content, body(redraw))
    if (typed && byId(focus) && !byId(focus).value) byId(focus).value = typed
    if (focus && byId(focus)) { focusAgain(byId(focus)); try { if (from != null) byId(focus).setSelectionRange(from, from) } catch { /* no text cursor here */ } }
    feet()
  }
  function feet() {
    fill(foot, extra, h('span', { class: 'gap' }), btn(t('common.cancel'), () => shut(), '', { disabled: busy }), save && btn([busy && spin(), busy ? t('common.saving') : t(save[0])], go, danger ? 'bad' : 'go', { id: 'dialog-save', disabled: busy }))
  }
  async function go() {
    if (busy) return
    busy = true
    warn(null)
    feet()
    try { if ((await save[1](d)) !== false && openDialog === d) shut(true) } catch (e) { warn(() => h('p', { class: 'wrong', role: 'alert' }, failText(e))) }
    busy = false
    if (openDialog === d) feet()
  }
  async function shut(force = false) {
    if (busy && !force) return
    const names = force ? [] : dirty()
    if (names.length && !(await confirmAsk(t('common.discard_title'), t('common.discard_body', { fields: names.join(', ') }), t('common.discard'), true))) return
    if (openDialog !== d) return
    openDialog = null
    document.removeEventListener('keydown', keys)
    put('over')
    onclose()
    const from = back?.isConnected ? back : back?.id && byId(back.id)
    from?.focus?.({ preventScroll: true })
  }
  // On the document: the notice under the dialog can take the focus out of it.
  const keys = (e) => {
    if (e.isComposing) return
    if (e.key === 'Escape') { e.stopPropagation(); shut() }
    if (e.key === 'Enter' && shade.contains(e.target) && e.target.matches('input') && save) { e.preventDefault(); go() }
    if (e.key !== 'Tab') return
    const all = [...shade.querySelectorAll('button, input, select, textarea')].filter((x) => !x.disabled && x.offsetParent)
    const edge = e.shiftKey ? all[0] : all.at(-1)
    if (document.activeElement === edge || !shade.contains(document.activeElement)) { e.preventDefault(); (e.shiftKey ? all.at(-1) : all[0])?.focus() }
  }
  document.addEventListener('keydown', keys)
  openDialog = d
  name()
  redraw()
  put('over', shade)
  ;(content.querySelector('input:not([type=checkbox]), select, textarea') ?? byId('dialog-save'))?.focus()
  return d
}
const closeDialog = (force = false) => openDialog?.shut(force)

/**
 * A record changed elsewhere while its dialog was open: shows each differing field, now and mine.
 * `rows` are `[label, theirs, mine]` as text. `mine()` saves again over the new version, `theirs()` takes what is saved now.
 */
const staleNote = (rows, mine, theirs) => h('div', { class: 'stale', role: 'alert' }, h('b', {}, t('stale.title')), h('p', {}, t('stale.body')),
  h('table', {}, h('thead', {}, h('tr', {}, h('th'), h('th', {}, t('stale.theirs')), h('th', {}, t('stale.mine')))), h('tbody', {}, rows.map(([label, now, own]) => h('tr', {}, h('th', {}, label), h('td', {}, now || '-'), h('td', {}, own || '-'))))),
  h('div', { class: 'bar' }, btn(t('stale.use_theirs'), theirs, 'small'), btn(t('stale.use_mine'), mine, 'small go')))
const goneNote = (add) => h('div', { class: 'stale', role: 'alert' }, h('b', {}, t('stale.gone')), h('div', { class: 'bar' }, add && btn(t('stale.add_new'), add, 'small go'), btn(t('common.close'), () => closeDialog(true), 'small')))

// ---------- pieces of a screen ----------
const titleLine = (title, lead, acts = []) => h('div', { class: 'title' }, h('div', {}, h('h1', {}, title), lead && h('p', {}, lead)), h('div', { class: 'acts' }, acts))
const chip = (text, cls = '') => h('span', { class: 'chip ' + cls }, text)
const STATE_CLASS = { ok: 'ok', pending: '', over: 'bad', paying: '', less: 'bad', more: 'hold' }
const stateChip = (state) => chip(t(`state.${state}`), STATE_CLASS[state])
const empty = (picture, title, hint, act = null) => h('div', { class: 'empty' }, picture, h('b', {}, title), hint && h('p', {}, hint), act)
/** The day the register, the differences and the statement share. */
const dayField = () => h('div', { class: 'day' }, h('label', { class: 'hint', for: 'at' }, t('common.at')), dateBox(U.at || today(), (v) => setDay(v), { id: 'at' }), U.at && U.at !== today() && btn(t('common.today'), () => setDay(''), 'small'))

/** Text pictures drawn for this plugin. */
function picture(html) { const s = h('span', { class: 'picture', 'aria-hidden': 'true' }); s.innerHTML = html; return s }
/** Bank lines and register lines, joined but for one. */
const artFirst = () => picture('<svg class="art" viewBox="0 0 340 150" fill="none"><rect x="8" y="8" width="118" height="134" rx="8" fill="var(--menu)" stroke="var(--line)"/><rect x="214" y="8" width="118" height="134" rx="8" fill="var(--menu)" stroke="var(--line)"/><path d="M8 28h118M214 28h118" stroke="var(--line)"/><circle cx="20" cy="18" r="3" fill="var(--grey-bar)"/><rect x="28" y="15.5" width="34" height="5" rx="2.5" fill="var(--grey-bar)"/><circle cx="226" cy="18" r="3" fill="var(--grey-bar)"/><rect x="234" y="15.5" width="34" height="5" rx="2.5" fill="var(--grey-bar)"/><rect x="20" y="41" width="38" height="6" rx="3" fill="var(--ink2)" opacity=".55"/><rect x="84" y="41" width="30" height="6" rx="3" fill="var(--green)"/><circle cx="230" cy="44" r="6" fill="var(--green-soft)" stroke="var(--green)" stroke-width="1.5" /><rect x="243" y="41" width="36" height="6" rx="3" fill="var(--ink2)" opacity=".55"/><rect x="298" y="41" width="22" height="6" rx="3" fill="var(--grey-bar)"/><rect x="20" y="67" width="30" height="6" rx="3" fill="var(--ink2)" opacity=".55"/><rect x="90" y="67" width="24" height="6" rx="3" fill="var(--green)"/><circle cx="230" cy="70" r="6" fill="var(--green-soft)" stroke="var(--green)" stroke-width="1.5" /><rect x="243" y="67" width="44" height="6" rx="3" fill="var(--ink2)" opacity=".55"/><rect x="298" y="67" width="22" height="6" rx="3" fill="var(--grey-bar)"/><rect x="20" y="93" width="42" height="6" rx="3" fill="var(--ink2)" opacity=".55"/><rect x="80" y="93" width="34" height="6" rx="3" fill="var(--amber-bar)"/><circle cx="230" cy="96" r="6" fill="none" stroke="var(--amber-bar)" stroke-width="1.5" stroke-dasharray="3 2.5"/><rect x="243" y="93" width="32" height="6" rx="3" fill="var(--ink2)" opacity=".55"/><rect x="298" y="93" width="22" height="6" rx="3" fill="var(--grey-bar)"/><rect x="20" y="119" width="34" height="6" rx="3" fill="var(--ink2)" opacity=".55"/><rect x="88" y="119" width="26" height="6" rx="3" fill="var(--green)"/><circle cx="230" cy="122" r="6" fill="var(--green-soft)" stroke="var(--green)" stroke-width="1.5" /><rect x="243" y="119" width="40" height="6" rx="3" fill="var(--ink2)" opacity=".55"/><rect x="298" y="119" width="22" height="6" rx="3" fill="var(--grey-bar)"/><path d="M126 44C166 44 176 70 214 70" stroke="var(--green)" stroke-width="2"/><path d="M126 70C166 70 176 44 214 44" stroke="var(--green)" stroke-width="2"/><path d="M126 122h88" stroke="var(--green)" stroke-width="2"/><path d="M126 96h30M184 96h30" stroke="var(--amber-bar)" stroke-width="2" stroke-dasharray="5 4"/><circle cx="170" cy="96" r="11" fill="var(--amber-soft)" stroke="var(--amber-bar)" stroke-width="1.5"/><path d="M167.5 93.5a2.7 2.7 0 1 1 3.6 2.6c-.8.3-1.1.8-1.1 1.7" stroke="var(--amber)" stroke-width="1.7" stroke-linecap="round"/><circle cx="170" cy="101" r="1.1" fill="var(--amber)"/></svg>')
const artDone = () => picture('<svg width="120" height="72" viewBox="0 0 120 72" fill="none"><rect x="6" y="10" width="42" height="52" rx="6" fill="var(--menu)" stroke="var(--line)"/><rect x="72" y="10" width="42" height="52" rx="6" fill="var(--menu)" stroke="var(--line)"/><rect x="14" y="22" width="26" height="4" rx="2" fill="var(--grey-bar)"/><rect x="80" y="22" width="26" height="4" rx="2" fill="var(--grey-bar)"/><path d="M48 24h24" stroke="var(--green)" stroke-width="2"/><rect x="14" y="34" width="26" height="4" rx="2" fill="var(--grey-bar)"/><rect x="80" y="34" width="26" height="4" rx="2" fill="var(--grey-bar)"/><path d="M48 36h24" stroke="var(--green)" stroke-width="2"/><rect x="14" y="46" width="26" height="4" rx="2" fill="var(--grey-bar)"/><rect x="80" y="46" width="26" height="4" rx="2" fill="var(--grey-bar)"/><path d="M48 48h24" stroke="var(--green)" stroke-width="2"/><circle cx="60" cy="36" r="13" fill="var(--green)"/><path d="m54 36 4.5 4.5 8-8.5" stroke="var(--on-green)" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg>')

// ---------- screens ----------
/**
 * Each screen file adds itself: `SCREENS.home = { load: async (args) => data, draw: (data, args) => nodes, leave: () => names }`.
 * `load` asks the server; it runs again when anything saved changed. `draw` gives the nodes of the page and runs after each `load` and on `redraw()`.
 * `leave` (optional) lists the names of fields not saved yet. `left` (optional) runs when the screen is really left, to forget them. What a screen remembers between draws is kept in its own file.
 */
const SCREENS = {}
/** What is saved (`state`), and what only the screen knows. `at` is the day chosen by a person; '' follows today. */
let S = null
const U = { screen: 'home', args: {}, at: '', active: true }

// ---------- motion ----------
const still = matchMedia('(prefers-reduced-motion: reduce)')
/** Unfolds a box that was just drawn, or folds it away. The way it looks at the end is up to the caller. */
function fold(el, { open = true, ms = 160 } = {}) {
  if (!el || still.matches || document.hidden) return Promise.resolve()
  const s = getComputedStyle(el)
  const full = { height: `${el.offsetHeight}px`, paddingTop: s.paddingTop, paddingBottom: s.paddingBottom, marginTop: s.marginTop, marginBottom: s.marginBottom, opacity: 1 }
  const none = { height: '0px', paddingTop: '0px', paddingBottom: '0px', marginTop: '0px', marginBottom: '0px', opacity: 0 }
  el.style.overflow = 'hidden'
  const run = el.animate(open ? [none, full] : [full, none], { duration: ms, easing: 'ease-out', fill: open ? 'none' : 'forwards' })
  return run.finished.catch(() => {}).then(() => { if (open) el.style.overflow = '' })
}
/** Work for when the nodes of this draw are on the page: measuring, moving. */
const afterDraw = (work) => { drawn.push(work) }
const drawn = []

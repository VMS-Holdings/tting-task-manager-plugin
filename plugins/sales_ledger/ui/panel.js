// Sheets over the page. One can open another; closing it goes back to the one under it.
const SHEETS = []
const topSheet = () => SHEETS.at(-1)
/**
 * `make(s)` gives the content, `foot(s)` the buttons under it, both from `state`. `submit` runs on Enter and on a submit button.
 * `wide`: room for a table. `guard`: asks before what was typed is dropped (default: when there is a `submit`).
 * `renew` runs when the sheet over it was closed: what it shows may have changed there.
 * `place`: its part of the place the app keeps for back and forward. A small box to write something new in has none.
 * Typing must not call `redraw`: change the spots that depend on it instead, or a letter being composed is lost.
 */
function openSheet({ id, title, make, foot = () => null, state = {}, submit = null, wide = false, guard = !!submit, onclose = null, renew = null, place = null }) {
  const sheet = { id, place, title, make, foot, state, wide, guard, onclose, renew, bad: {}, submit: submit && once(submit), was: JSON.stringify(state), back: keyOf(document.activeElement) ?? keyOf(clicked) }
  SHEETS.push(sheet)
  drawSheets()
  const first = byId('panel').querySelector('[data-first]') ?? byId('panel').querySelector('form input:not([type=checkbox])') ?? byId('sheet-close')
  focusOn(first, { preventScroll: true })
  return sheet
}
/** Draws the top sheet again, and puts the focus and the place back. */
function drawSheets() {
  const p = topSheet()
  mark()
  byId('app').inert = !!p
  if (!p) return put('panel')
  const same = byId('panel').firstChild?.sheet === p
  const at = same ? keyOf(document.activeElement) : null, y = same ? byId('panel').querySelector('.fields')?.scrollTop ?? 0 : p.y ?? 0
  const scrim = h('div', { class: 'scrim', onclick: closeSheet })
  scrim.sheet = p
  put('panel', scrim, h('div', { class: 'sheet' + (p.wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-label': p.title, id: 'sheet-' + p.id },
    h('header', {}, h('h2', {}, p.title), icoBtn('x', t('act.close'), closeSheet, { id: 'sheet-close' })),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); p.submit?.() }, onkeydown: noHalfWord },
      h('div', { class: 'fields', onscroll: (e) => { p.y = e.target.scrollTop } }, p.make(p.state)), h('footer', {}, p.foot(p.state)))))
  byId('panel').querySelector('.fields').scrollTop = y
  noteBad()
  if (at) byId('panel').querySelector(at)?.focus({ preventScroll: true })
}
/** Some systems send the form with the Enter that ends a composed letter. */
const noHalfWord = (e) => { if (e.key === 'Enter' && (e.isComposing || e.keyCode === 229) && e.target.tagName === 'INPUT') e.preventDefault() }
async function closeSheet() {
  const p = topSheet()
  if (!p || p.asking) return
  if (p.guard && JSON.stringify(p.state) !== p.was) {
    p.asking = true
    const go = await confirmAsk(t('act.leave_title'), t('act.leave_body'), t('act.leave'), true)
    p.asking = false
    if (!go || topSheet() !== p) return
  }
  shutSheet()
}
/** Closes without asking. `all`: the ones under it too. */
function shutSheet({ all = false } = {}) {
  const gone = all ? SHEETS.splice(0) : SHEETS.splice(-1)
  drawSheets()
  for (const p of gone.reverse()) p.onclose?.()
  const back = gone.at(-1)?.back
  if (back) document.querySelector(back)?.focus({ preventScroll: true })
  if (!all) topSheet()?.renew?.()
}
/** A named box with a place for what is wrong with it. `name`: the key of `wrong` the server answers with. */
function field(name, label, control, ...more) {
  const el = control.matches('input, select, textarea') ? control : control.querySelector('input, select, textarea') ?? control
  el.id ||= 'f-' + name
  el.dataset.field = name
  el.addEventListener('input', () => { const p = topSheet(); if (p?.bad[name]) { delete p.bad[name]; noteBad() } })
  return h('div', { class: 'field' }, h('label', { class: 'name', for: el.id }, label), control, h('span', { class: 'bad', role: 'alert', hidden: true }), more)
}
function noteBad() {
  const p = topSheet()
  for (const el of byId('panel').querySelectorAll('[data-field]')) {
    const bad = p?.bad[el.dataset.field], place = el.closest('.field')?.querySelector('.bad')
    bad ? el.setAttribute('aria-invalid', 'true') : el.removeAttribute('aria-invalid')
    if (place) { place.textContent = bad ? badText(bad) : ''; place.hidden = !bad }
  }
}
/** Texts for `{ key, vars }` the server answers with. Days in it are written for people. */
const badText = ({ key, vars = {} }) => t(key, { ...vars, ...(vars.date && { date: dayText(vars.date) }) })
/** Shows what is wrong in the top sheet: `{ field: { key, vars } }`. What has no box of its own is said at the bottom. */
function showBad(wrong) {
  const p = topSheet()
  p.bad = wrong
  noteBad()
  const el = byId('panel').querySelector('[aria-invalid]'), lost = Object.entries(wrong).find(([name]) => !byId('panel').querySelector(`[data-field="${CSS.escape(name)}"]`))
  focusOn(el)
  if (lost) say(badText(lost[1]), { error: true, ms: 6000 })
}
const textBox = (state, key, extra = {}) => h('input', { type: 'text', autocomplete: 'off', ...extra, value: state[key] ?? '', oninput: (e) => { state[key] = e.target.value; extra.oninput?.(e) } })
const tick = (on, label, onpick, extra = {}) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: on, ...extra, onchange: (e) => onpick(e.target.checked) }), h('span', {}, label))

/**
 * A box that finds in a list while typing. `list(words)` gives `[{ key, label, hint, pick }]`, at most what should be shown.
 * `ontype` hears the words themselves. The list opens under the box and the arrows move in it.
 * `eager`: typing points at the first row, so Enter or Tab takes it. `pick` gets the box and whether it was Tab.
 */
function findBox({ value = '', list, ontype = () => {}, eager = false, ...extra }) {
  let at = -1, rows = [], typed = false
  const id = 'find-' + ++seq
  const drop = h('ul', { class: 'drop', role: 'listbox', id, hidden: true })
  const shut = () => { drop.hidden = true; el.setAttribute('aria-expanded', 'false'); at = -1 }
  const choose = (r, tab = false) => { shut(); typed = false; r.pick(el, tab) }
  const draw = () => {
    rows = list(el.value)
    at = eager && typed && at < 0 && el.value.trim() ? 0 : at
    at = Math.min(at, rows.length - 1)
    drop.replaceChildren(...rows.map((r, n) => h('li', { role: 'option', id: `${id}-${n}`, 'aria-selected': String(n === at), 'data-pick': r.key, onpointerdown: (e) => e.preventDefault(), onclick: () => choose(r) }, h('span', {}, r.label), r.hint && h('span', { class: 'hint' }, r.hint))))
    drop.hidden = !rows.length
    el.setAttribute('aria-expanded', String(!drop.hidden))
    at < 0 ? el.removeAttribute('aria-activedescendant') : el.setAttribute('aria-activedescendant', `${id}-${at}`)
    drop.children[at]?.scrollIntoView({ block: 'nearest' })
  }
  const el = h('input', { type: 'text', autocomplete: 'off', role: 'combobox', 'aria-expanded': 'false', 'aria-controls': id, 'aria-autocomplete': 'list', ...extra, value,
    onfocus: () => { typed = false; still.back || draw() }, onclick: () => drop.hidden && draw(), oninput: () => { at = -1; typed = true; ontype(el.value); draw() }, onblur: shut,
    onkeydown: (e) => {
      if (e.isComposing || e.keyCode === 229) return
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); at = drop.hidden ? 0 : (at + (e.key === 'ArrowDown' ? 1 : -1) + rows.length) % (rows.length || 1); draw() }
      else if (e.key === 'Enter' && !drop.hidden) { const r = rows[at] ?? (rows.length === 1 ? rows[0] : null); if (r || !eager) e.preventDefault(); r ? choose(r) : shut() }
      else if (e.key === 'Tab' && eager && typed && !drop.hidden && rows[at]) choose(rows[at], true)
      else if (e.key === 'Escape' && !drop.hidden) { e.stopPropagation(); shut() }
    } })
  return h('span', { class: 'find' }, el, drop)
}

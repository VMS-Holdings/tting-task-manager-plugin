// Sheets over the page. One can open another; closing it goes back to the one under it.
const SHEETS = []
const topSheet = () => SHEETS.at(-1)
/**
 * `make(s)` gives the content, `foot(s)` the buttons under it, both from `state`. `submit` runs on Enter and on a submit button.
 * `wide`: room for a table. `guard`: asks before what was typed is dropped (default: when there is a `submit`).
 * `title`: a function, since the language can change under it.
 * `renew` runs when what is saved is another one, and when the sheet over it was closed. It reads what the sheet needs and gives the
 * function that shows it. What the person typed stays: see `merge`. `error.gone` closes the sheet, and `gone` says why.
 * `place`: its part of the place the app keeps for back and forward. A small box to write something new in has none.
 * Typing must not call `redraw`: change the spots that depend on it instead, or a letter being composed is lost.
 */
function openSheet({ id, title, make, foot = () => null, state = {}, submit = null, wide = false, guard = !!submit, onclose = null, renew = null, gone = null, place = null }) {
  // `base`: what the boxes were made from.
  const sheet = { id, place, title, make, foot, state, base: structuredClone(state), wide, guard, onclose, renew, gone, bad: {}, submit: submit && once(submit), back: keyOf(document.activeElement) ?? keyOf(clicked) }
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
  const shown = byId('panel').firstChild?.sheet === p
  const at = shown ? keyOf(document.activeElement) : null, y = shown ? byId('panel').querySelector('.fields')?.scrollTop ?? 0 : p.y ?? 0
  // The state has no text for what is no number yet, and a change from outside must not take it away.
  const odd = shown && TYPED.outside ? [...byId('panel').querySelectorAll('input')].filter((el) => el.noNumber && el.id).map((el) => [el.id, el.value]) : []
  const scrim = h('div', { class: 'scrim', onclick: closeSheet })
  scrim.sheet = p
  put('panel', scrim, h('div', { class: 'sheet' + (p.wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-label': p.title(), id: 'sheet-' + p.id },
    h('header', {}, h('h2', {}, p.title()), icoBtn('x', t('act.close'), closeSheet, { id: 'sheet-close' })),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); p.submit?.() }, onkeydown: noHalfWord },
      h('div', { class: 'fields', onscroll: (e) => { p.y = e.target.scrollTop } }, p.make(p.state)), h('footer', {}, p.foot(p.state)))))
  for (const [id, value] of odd) if (byId(id)) Object.assign(byId(id), { value, noNumber: true })
  byId('panel').querySelector('.fields').scrollTop = y
  noteBad()
  if (at) byId('panel').querySelector(at)?.focus({ preventScroll: true })
}
/** Some systems send the form with the Enter that ends a composed letter. */
const noHalfWord = (e) => { if (e.key === 'Enter' && (e.isComposing || e.keyCode === 229) && e.target.tagName === 'INPUT') e.preventDefault() }
async function closeSheet() {
  const p = topSheet()
  if (!p || p.asking) return
  if (p.guard && !same(p.state, p.base)) {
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
  if (!all) renewSheet()
}

const same = (a, b) => Object.is(a, b) || (!Number.isNaN(a) && !Number.isNaN(b) && JSON.stringify(a) === JSON.stringify(b))
/** What is different from before, so that a change made elsewhere meanwhile is not written over. */
const newIn = (now, was) => Object.fromEntries(Object.entries(now).filter(([k, x]) => !same(x, was[k])))
/**
 * What the person left alone goes with what is saved now, what they typed stays. `was` is what the boxes were made from. True when
 * something they typed was changed elsewhere as well.
 */
function merge(typed, was, now) {
  let both = false
  for (const [k, v] of Object.entries(now)) {
    if (v && typeof v === 'object' && !Array.isArray(v) && typed[k] && was[k]) { both = merge(typed[k], was[k], v) || both; continue }
    if (same(typed[k], was[k])) typed[k] = structuredClone(v)
    else both ||= !same(was[k], v) && !same(typed[k], v)
    was[k] = structuredClone(v)
  }
  return both
}
/** Saving puts in what was typed, so the other change is told before that. */
const sayBoth = () => say(t('gone.both'), { error: true, ms: 8000 })
/** Brings the top sheet up to what is saved now. True when it is not the same sheet any more or the person has something to look at first. */
async function renewSheet() {
  const p = topSheet()
  return p?.renew ? p.reading = bringUp(p) : false
}
async function bringUp(p) {
  const mine = p.turn = (p.turn ?? 0) + 1, here = () => topSheet() === p && p.turn === mine
  // Only the newest reading is drawn, so an older one has its answer.
  const passed = () => topSheet() !== p || p.reading
  try {
    const show = await p.renew()
    while (TYPED.composing) await TYPED.composing
    if (!here()) return passed()
    p.late = p.said = false
    let look = false
    drawAround(() => { look = show() === true }, true)
    return look
  } catch (e) {
    if (!here()) return passed()
    if (isGone(e)) {
      // The deletion of the person closes it by itself.
      if (U.own) return true
      shutSheet()
      sayGone(p.gone)
      return true
    }
    console.error(e)
    if (!p.said) say(t('error.behind'), { error: true, ms: 6000 })
    p.late = p.said = true
    return false
  }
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
    onfocus: () => { typed = false; quiet || TYPED.drawing || draw() }, onclick: () => drop.hidden && draw(), oninput: () => { at = -1; typed = true; ontype(el.value); draw() }, onblur: shut,
    onkeydown: (e) => {
      if (e.isComposing || e.keyCode === 229) return
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); at = drop.hidden ? 0 : (at + (e.key === 'ArrowDown' ? 1 : -1) + rows.length) % (rows.length || 1); draw() }
      else if (e.key === 'Enter' && !drop.hidden) { const r = rows[at] ?? (rows.length === 1 ? rows[0] : null); if (r || !eager) e.preventDefault(); r ? choose(r) : shut() }
      else if (e.key === 'Tab' && eager && typed && !drop.hidden && rows[at]) choose(rows[at], true)
      else if (e.key === 'Escape' && !drop.hidden) { e.stopPropagation(); shut() }
    } })
  return h('span', { class: 'find' }, el, drop)
}

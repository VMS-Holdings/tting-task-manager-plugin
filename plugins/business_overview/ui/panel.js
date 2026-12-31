// The panel at the side: one line, one month, a date or the settings. What is written in it is only in `P` until it is saved.
let P = null
/** `now` gives the boxes as they are kept now, null when they were deleted. `mix` puts what was typed over them. `place`: what of `placeOf` is open in it, for one that shows a thing of its own. */
function openPanel(title, make, { state, foot, submit, wide = false, typed, now, mix = mixBoxes, place = null }) {
  const back = P?.back ?? keyOf(document.activeElement) ?? keyOf(clicked)
  P = { title, make, foot, state, wide, typed, now, mix, place, back, base: structuredClone(state), was: JSON.stringify(state), note: null, gone: false, seen: S.rev, bad: {}, submit: once(submit ?? (async () => {})) }
  byId('app').inert = true
  // What was said about the last thing would lie over the buttons of this one.
  byId('say').replaceChildren()
  drawPanel()
  const first = byId('panel').querySelector('[data-first]') ?? byId('panel').querySelector('.fields input, .fields select') ?? byId('close')
  first?.focus()
}
/** Drawn again only when a line is added or taken away, never while typing. */
function drawPanel() {
  mark()
  if (!P) return put('panel')
  const el = document.activeElement, at = keyOf(el), cursor = el?.matches?.('input[type=text], textarea') ? [el.selectionStart, el.selectionEnd] : null, y = byId('panel').querySelector('.fields')?.scrollTop ?? 0
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet' + (P.wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-label': P.title },
    h('header', {}, h('h2', {}, P.title), icoBtn('x', t('edit.close'), closePanel, { id: 'close' })),
    P.note && h('p', { class: 'note', role: 'status' }, t(P.note)),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); P?.submit() }, onkeydown: noHalfWord }, h('div', { class: 'fields' }, P.make(P.state)), h('footer', {}, P.foot(P.state)))))
  byId('panel').querySelector('.fields').scrollTop = y
  noteBad()
  if (!at) return
  const next = byId('panel').querySelector(at)
  next?.focus({ preventScroll: true })
  if (cursor) next?.setSelectionRange?.(...cursor)
}
const untouched = () => JSON.stringify(P.state) === P.was
/** Boxes that were not changed take the new value. `clash`: one that was changed here was changed there too. */
function mixBoxes(base, mine, now) {
  const state = {}
  let clash = false
  for (const k of Object.keys(mine)) {
    const kept = mine[k] === base[k]
    state[k] = kept ? now[k] : mine[k]
    clash ||= !kept && now[k] !== base[k] && now[k] !== mine[k]
  }
  return { state, clash }
}
/** A letter that is still being composed, or half a date, would be lost by drawing. */
const midWord = () => !!TYPED.composing || !!document.activeElement?.validity?.badInput
/** Brings an open panel up to what was changed elsewhere. True when a box that was typed in was changed too. */
async function followPanel(forced = false) {
  const mine = P, rev = S.rev
  if (!mine?.now || mine.gone || !forced && (mine.seen === rev || ownWork || midWord())) return false
  const now = await mine.now()
  if (P !== mine || !forced && (ownWork || midWord())) return false
  mine.seen = rev
  if (!now) {
    if (mine.free || untouched()) { shutPanel(); say(t('edit.gone_closed')); return false }
    Object.assign(mine, { gone: true, note: 'edit.gone' })
    drawPanel()
    return false
  }
  const text = JSON.stringify(now)
  if (text === mine.was) return false
  const { state, clash } = mine.mix(mine.base, mine.state, now)
  Object.assign(mine, { state, base: structuredClone(now), was: text, note: mine.free || JSON.stringify(state) === text ? null : 'edit.changed', bad: {} })
  drawPanel()
  mine.typed?.()
  return clash
}
/** Some systems send the form with the Enter that ends a composed letter. */
const noHalfWord = (e) => { if (e.key === 'Enter' && (e.isComposing || e.keyCode === 229)) e.preventDefault() }
async function leaveAsk() {
  if (P.free || JSON.stringify(P.state) === P.was) return true
  if (P.asking) return false
  const mine = P
  mine.asking = true
  const go = await confirmAsk(t('edit.leave_title'), t('edit.leave_body'), t('edit.leave'), true)
  mine.asking = false
  return go && P === mine
}
async function closePanel() { if (P && await leaveAsk()) shutPanel() }
function shutPanel() {
  const back = P?.back
  P = null
  byId('app').inert = false
  drawPanel()
  if (back) document.querySelector(back)?.focus({ preventScroll: true })
}

// ---------- boxes ----------
/** `name` is what the server calls the box when something is wrong with it. */
function field(name, label, control, ...more) {
  control.dataset.field = name
  control.dataset.key ||= 'f-' + name
  return h('label', { class: 'field' }, h('span', { class: 'name' }, label), control, h('span', { class: 'bad', role: 'alert', hidden: true }), more)
}
const textBox = (state, key, extra = {}) => h('input', { type: 'text', autocomplete: 'off', spellcheck: 'false', ...extra, value: state[key], oninput: (e) => {
  state[key] = e.target.value
  const name = e.target.dataset.field
  if (P?.bad[name]) { delete P.bad[name]; noteBad() }
  P?.typed?.(e.target)
} })
const numBox = (state, key, extra = {}) => textBox(state, key, { inputmode: 'decimal', class: 'num', ...extra })
const dayBox = (state, key, extra = {}) => textBox(state, key, { type: 'date', ...extra })
function noteBad() {
  for (const el of byId('panel').querySelectorAll('[data-field]')) {
    const key = P.bad[el.dataset.field], place = el.parentElement.querySelector('.bad')
    key ? el.setAttribute('aria-invalid', 'true') : el.removeAttribute('aria-invalid')
    if (!place) continue
    place.textContent = key ? t(key) : ''
    place.hidden = !key
  }
}
/** Says what is wrong at each box. What has no box is said at the bottom. */
function showBad(wrong, nameOf = (w) => w.field) {
  P.bad = Object.fromEntries(wrong.map((w) => [nameOf(w), w.key]))
  noteBad()
  const first = byId('panel').querySelector('[aria-invalid]')
  first?.focus()
  first?.scrollIntoView({ block: 'nearest' })
  if (!first && wrong[0]) say(t(wrong[0].key), { error: true })
}
const keepBtn = () => h('button', { class: 'btn accent', type: 'submit', id: 'keep' }, t('edit.save'))
const gap = () => h('span', { class: 'gap' })
/** Saves, closes and reads the screen again. */
const saving = (method, args, saved = () => {}) => () => doing(async () => {
  const mine = P, r = await sendPanel(method, args)
  if (!r) return
  if (!r.wrong) saved()
  if (P !== mine) return load()
  if (r.wrong) return showBad(r.wrong)
  shutPanel()
  await load()
  say(t('edit.saved'))
})
/** Deletes what the panel shows, once the person has agreed. */
const deleting = (method, args, said) => doing(async () => {
  await call(method, args)
  shutPanel()
  await load()
  say(t(said))
})
/** When something changed since the panel was read, it is brought in first. Nothing comes back when a person has to look. */
async function sendPanel(method, args) {
  const mine = P
  // It may be changed again while it is read.
  for (let n = 0; n < 3; n++) {
    const r = await call(method, args(mine.state, mine))
    if (!r.stale) return r
    await load()
    const clash = await followPanel(true)
    if (clash) say(t('edit.clash'), { error: true, ms: 6000 })
    if (clash || P !== mine || mine.gone) return null
  }
  say(t('error.failed'), { error: true })
  return null
}
/** Six months one under the other, every value written. */
function history(title, bars, text) {
  const top = Math.max(...bars.map((b) => Math.abs(b.v ?? 0)), 1)
  return bars.some((b) => b.v != null) && h('section', { class: 'history' }, h('h3', {}, title), h('dl', {}, bars.map((b) => h('div', { class: b.month === S.month ? 'on' : '' },
    h('dt', {}, shortMonth(b.month)), h('dd', {}, h('i', { style: `width:${Math.round(Math.abs(b.v ?? 0) / top * 100)}%` })), h('dd', { class: 'num' }, b.v == null ? t('now.missing') : text(b.v))))))
}

// ---------- the settings ----------
function openSettings() {
  const state = { currency: S.currency, old_days_text: String(S.old_days) }
  openPanel(t('set.title'), (s) => [
    h('label', { class: 'field' }, h('span', { class: 'name' }, t('set.currency')),
      select(s.currency, S.currencies.map((c) => [c, currencyName(c)]), (v) => { s.currency = v }, { id: 'currency', disabled: S.currency_fixed }), S.currency_fixed && h('span', { class: 'hint' }, t('set.currency_fixed'))),
    field('old_days', t('set.old_days'), numBox(s, 'old_days_text'), h('span', { class: 'hint' }, t('set.old_days_hint'))),
    h('p', { class: 'hint' }, t('set.model')),
  ], { state, now: () => ({ currency: S.currency, old_days_text: String(S.old_days) }), foot: () => [gap(), keepBtn()], submit: () => doing(async () => {
    const mine = P, s = mine.state, changed = (k) => s[k] !== mine.base[k] && { [k]: s[k] }
    const r = await call('settings.save', { ...(!S.currency_fixed && changed('currency')), ...changed('old_days_text') })
    if (P !== mine) return load()
    if (r?.wrong) return showBad(r.wrong)
    shutPanel()
    await load()
    say(t('set.saved'))
  }) })
}
/** The day a list was counted. */
function openAsOf(what) {
  const month = S.month
  openPanel(t('owed.change_as_of'), (s) => field('as_of', t('draft.as_of'), dayBox(s, 'date', { min: `${S.month}-01`, max: S.today })),
    { state: { date: S[what].as_of ?? '' }, now: () => S.month === month && S[what].as_of ? { date: S[what].as_of } : P.base, foot: () => [gap(), keepBtn()], submit: () => untouched() ? shutPanel() : saving('as_of.set', (s) => ({ what, month, date: s.date }))() })
}

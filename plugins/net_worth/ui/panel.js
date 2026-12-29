// The panel at the side, and the one for currencies and exchange rates.
let P = null
function openPanel(title, make, { state, foot, submit }) {
  P = { title, make, foot, state, submit: once(submit), was: JSON.stringify(state), back: keyOf(document.activeElement) ?? keyOf(clicked), bad: {}, clash: {} }
  byId('app').inert = true
  drawPanel()
  const first = byId('panel').querySelector('[data-first]') ?? byId('panel').querySelector('form input, form select, #close')
  first?.focus()
}
/** The boxes are made again, so the focus and the place in the panel are put back. */
function drawPanel() {
  if (!P) return put('panel')
  const at = keyOf(document.activeElement), y = byId('panel').querySelector('form')?.scrollTop ?? 0
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet', role: 'dialog', 'aria-modal': 'true', 'aria-label': P.title },
    h('header', {}, h('h2', {}, P.title), icoBtn('x', t('panel.close'), closePanel, { id: 'close' })),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); P?.submit() }, onkeydown: noHalfWord }, h('div', { class: 'fields' }, P.make(P.state)), h('footer', {}, P.foot(P.state)))))
  byId('panel').querySelector('form').scrollTop = y
  noteBad()
  if (at) byId('panel').querySelector(at)?.focus({ preventScroll: true })
}
/** Some systems send the form with the Enter that ends a composed letter. */
const noHalfWord = (e) => { if (e.key === 'Enter' && (e.isComposing || e.keyCode === 229) && e.target.tagName === 'INPUT') e.preventDefault() }
const dirty = () => JSON.stringify(P.state) !== P.was
async function leaveAsk() {
  if (!dirty()) return true
  if (P.asking) return false
  P.asking = true
  const go = await confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true)
  if (P) P.asking = false
  return go
}
async function closePanel() {
  const mine = P
  if (mine && await leaveAsk() && P === mine) shutPanel()
}
function shutPanel() {
  const back = P?.back
  P = null
  byId('app').inert = false
  drawPanel()
  if (back) document.querySelector(back)?.focus({ preventScroll: true })
}
/** Boxes by name. `more`: what stands under the box. `control.frame`: what the box stands in. */
function field(name, label, control, ...more) {
  control.id ||= 'f-' + name
  control.dataset.field = name
  // The reason goes away as soon as the box is corrected.
  control.addEventListener('input', () => { if (P?.bad[name] || P?.clash[name] != null) { delete P.bad[name]; delete P.clash[name]; noteBad() } })
  return h('label', { class: 'field' }, h('span', { class: 'name' }, label), control.frame ?? control, h('span', { class: 'bad', role: 'alert', hidden: true }), h('span', { class: 'clash', role: 'alert', hidden: true }), more)
}
function noteBad() {
  for (const el of byId('panel').querySelectorAll('[data-field]')) {
    const bad = P.bad[el.dataset.field], place = el.closest('.field').querySelector('.bad')
    bad ? el.setAttribute('aria-invalid', 'true') : el.removeAttribute('aria-invalid')
    place.textContent = bad ? t(bad.key, bad.vars) : ''
    place.hidden = !bad
    noteClash(el.closest('.field').querySelector('.clash'), P.clash[el.dataset.field], el.type === 'date')
  }
  const all = byId('panel').querySelector('#clash-mode')
  if (all) { all.hidden = P.clash.mode == null; all.textContent = all.hidden ? '' : t('panel.changed') }
}
/** What someone else put in the box meanwhile. */
function noteClash(place, now, isDay) {
  place.hidden = now == null
  const text = now == null ? '' : t('panel.clash', { now: !now ? t('check.empty_before') : isDay ? dayText(now) : now })
  if (place.textContent !== text) place.textContent = text
}
/** Puts new text in a box without making it again, so a word being composed is not broken. */
function refill(name, text) {
  const el = byId('panel').querySelector(`[data-field="${name}"]`)
  if (el && el.value !== text) el.value = text
}
/** The box of a rate between the two sides of its equation. */
function rateBox(state, key, currency, extra) {
  const el = numBox(state, key, extra)
  el.frame = h('span', { class: 'equation' }, h('span', {}, t('rates.one', { currency })), el, h('span', {}, baseUnit()))
  return el
}
const textBox = (state, key, extra = {}) => h('input', { type: 'text', autocomplete: 'off', ...extra, value: state[key], oninput: (e) => { state[key] = e.target.value; P.typed?.() } })
const numBox = (state, key, extra = {}) => textBox(state, key, { inputmode: 'decimal', class: 'num', ...extra })
function showBad(bad) {
  P.bad = bad
  drawPanel()
  const el = byId('panel').querySelector('[aria-invalid]'), [first] = Object.values(bad)
  el ? el.focus() : say(t(first.key, first.vars), { error: true, ms: 6000 })
}
function showClash() {
  noteBad()
  const [first] = Object.keys(P.clash)
  byId('panel').querySelector(`[data-field="${first}"]`)?.focus()
  say(t('panel.changed'), { error: true, ms: 6000 })
}
/** The item of the panel is not there any more. */
function leaveGone(id) {
  shutPanel()
  say(t(S.closed.some((i) => i.id === id) ? 'panel.closed_meanwhile' : 'panel.deleted_meanwhile'), { error: true, ms: 6000 })
}
/** Work on an item that may be gone: then what is saved is read again, and the panel goes away with it. */
const onItem = (work) => async () => {
  try { await work() } catch (e) {
    if (!String(e?.message ?? e).includes('error.gone')) throw e
    await load()
    if (P) sayError(e)
  }
}

// ---------- currencies and rates ----------
function openRates() {
  const saved = () => Object.fromEntries(S.fx.map((f) => [f.currency, f.value]))
  const state = saved()
  const make = (r) => [
    h('div', { class: 'field' }, h('span', { class: 'name' }, t('currency.label')), S.empty ? currencySelect('f-base') : [h('b', {}, currencyName(S.base)), h('span', { class: 'hint' }, t('currency.fixed'))]),
    S.fx.map((f) => field(f.currency, currencyName(f.currency), rateBox(r, f.currency, f.currency, { id: 'f-rate-' + f.currency }), h('span', { class: 'hint' }, f.on ? t('rates.on', { date: dayText(f.on) }) : t('rates.never')))),
    h('p', { class: 'hint' }, t(S.fx.length ? 'rates.manual' : 'rates.none')),
  ]
  openPanel(t('rates.title'), make, {
    state,
    foot: () => S.fx.length > 0 && [h('span', { class: 'gap' }), h('button', { class: 'btn accent', type: 'submit', id: 'keep' }, t('panel.save'))],
    submit: async () => {
      const seen = JSON.stringify(P.clash)
      await load()
      if (JSON.stringify(P.clash) !== seen) return showClash()
      const was = JSON.parse(P.was), rates = Object.fromEntries(Object.entries(P.state).filter(([k, v]) => v !== was[k]))
      const r = await call('rates.save', { rates })
      if (r.wrong) return showBad(r.wrong)
      shutPanel()
      await load()
      say(t('rates.saved'))
    },
  })
  /** The rates the person did not touch follow what the assistant sets. */
  P.follow = () => {
    const was = JSON.parse(P.was), now = saved()
    if (JSON.stringify(now) === P.was) return
    for (const [k, v] of Object.entries(now)) {
      if (state[k] === was[k] || state[k] == null) { state[k] = v; refill(k, v) } else if (v !== was[k] && v !== state[k]) P.clash[k] = v
    }
    for (const k of Object.keys(state)) if (!(k in now)) delete state[k]
    P.was = JSON.stringify(now)
    if (Object.keys(now).join() !== Object.keys(was).join()) drawPanel()
    noteBad()
  }
}

// The panel at the side: one record to write in or correct, my own answers, or a to-do.
let P = null
const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)
const pickOf = (kind, body) => Object.fromEntries(FIELDS[kind].map((f) => [f, body[f] ?? null]))
const ofMe = (kind) => kind === 'me' || kind === 'side_answers'
const NEW = {
  job: () => ({ name: '', from: 1, to: 12, pay_kind: 'annual', held_kind: 'month', sme: 'none' }),
  side: () => ({ name: '', month: Number(S.today.slice(5, 7)) }),
  family: () => ({ name: '', disabled: false, low_income: 'unknown', claimed: 'unknown', born: 'no' }),
  spend: () => ({ title: '', refunded: 0, from: 1, to: 12, person: 0, stage: 'school', cap: 600 }),
  todo: () => ({ text: '' }),
}
const LISTS = { job: 'jobs', side: 'sides', family: 'family', spend: 'spends', todo: 'todos' }
const recordOf = (kind, id) => ofMe(kind) ? S.me : S[LISTS[kind]].find((r) => r.id === id)
/** The first box that is still to be filled in gets the focus. */
const ASKED = { job: ['name', 'pay'], side: ['name', 'gross'], family: ['relation', 'birth_year', 'low_income', 'claimed'], spend: ['category', 'amount'], todo: ['text'] }

function openRecord(kind, { id = null, preset = {}, find = null } = {}) {
  const rec = id != null || ofMe(kind) ? recordOf(kind, id) : null
  if (id != null && !rec) return say(t('error.gone'), { error: true })
  const base = pickOf(kind, rec ?? NEW[kind]())
  const state = { ...base }
  for (const [f, v] of Object.entries(preset ?? {})) if ((v != null || f === 'person') && f in state) state[f] = v
  if (kind === 'spend' && !rec) tidySpend(state)
  P = { kind, id, find, rec: !!rec, v: rec?.v, base, state, was: JSON.stringify(state), back: keyOf(document.activeElement) ?? keyOf(clicked), bad: {}, clash: [], gone: false, look: null, paint: [] }
  byId('app').inert = true
  drawPanel()
  const empty = rec ? null : ASKED[kind].find((f) => state[f] == null || state[f] === '' || state[f] === 'unknown')
  ;(byId('panel').querySelector(`[data-field="${empty}"]`) ?? byId('panel').querySelector('.fields input, .fields select, .fields button:not(.q)') ?? byId('close')).focus()
  lookPanel(0)
}
const touched = (f) => !same(P.state[f], P.base[f])
const changedBody = () => P.rec ? Object.fromEntries(FIELDS[P.kind].filter(touched).map((f) => [f, P.state[f]])) : { ...P.state }

function drawPanel() {
  if (!P) return put('panel')
  const at = keyOf(document.activeElement), y = byId('panel').querySelector('.fields')?.scrollTop ?? 0
  const title = t(ofMe(P.kind) ? 'panel.' + P.kind : `panel.${P.kind}_${P.rec ? 'edit' : 'new'}`)
  P.paint = []
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet', role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
    h('header', {}, h('h2', {}, title), icoBtn('x', t('common.close'), closePanel, { id: 'close' })),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); savePanel() }, onkeydown: noHalfWord },
      h('div', { class: 'fields' }, P.gone ? goneBlock() : [P.clash.length > 0 && clashBlock(), MAKE[P.kind](P.state)]),
      !P.gone && h('footer', {}, h('div', { id: 'look', 'aria-live': 'polite' }), h('div', { class: 'bar' },
        P.rec && !ofMe(P.kind) && btn(t('panel.delete'), deleteRecord, 'danger', { id: 'delete' }), h('span', { class: 'gap' }), h('button', { class: 'btn accent', type: 'submit', id: 'keep' }, t('common.save')))))))
  byId('panel').querySelector('.fields').scrollTop = y
  noteBad()
  paintLook()
  if (at && byId('panel').querySelector(at)) byId('panel').querySelector(at).focus({ preventScroll: true })
}
/** Some systems send the form with the Enter that ends a composed letter. */
const noHalfWord = (e) => { if (e.key === 'Enter' && (e.isComposing || e.keyCode === 229) && e.target.tagName === 'INPUT') e.preventDefault() }

/** A new value. `again`: other boxes come or go with it. */
function write(field, value, again = false) {
  P.state[field] = value
  delete P.bad[field]
  if (again) drawPanel()
  else noteBad()
  lookPanel()
}

// ---------- the boxes ----------
function field(name, control, { hint, help, optional, label = labelOf(P.kind, name) } = {}) {
  const group = control.classList.contains('types')
  if (!group) { control.id = 'f-' + name; control.dataset.field = name }
  const title = [label, optional && h('span', { class: 'opt' }, t('common.optional'))]
  return h('div', { class: 'field', ...(group && { role: 'radiogroup', 'aria-label': label }) }, h('div', { class: 'name' }, group ? h('span', {}, title) : h('label', { for: control.id }, title), help && q(help, label, name)),
    control.frame ?? control, h('p', { class: 'bad', role: 'alert', hidden: true, 'data-bad': name }), hint)
}
const line = (text) => h('p', { class: 'hint' }, text)
const words = (name, max, opts = {}, extra = {}) => field(name, h('input', { type: 'text', autocomplete: 'off', maxlength: max, value: P.state[name], ...extra, oninput: (e) => write(name, e.target.value) }), opts)
const money = (name, opts = {}) => field(name, moneyBox(P.state[name], (n) => write(name, name === 'refunded' ? n ?? 0 : n)), opts)
const drop = (name, options, opts = {}) => field(name, select(P.state[name], options, (v) => write(name, /^\d+$/.test(v) ? Number(v) : v)), opts)
/** One of a few, all in sight. The first carries the id of the box. */
const radios = (name, options, opts = {}, again = false) => field(name, h('div', { class: 'types' }, options.map(([v, label], i) => h('label', {},
  h('input', { type: 'radio', name: 'r-' + name, id: i ? `f-${name}-${v}` : 'f-' + name, 'data-field': name, value: v, checked: String(P.state[name]) === v, onchange: () => write(name, v === 'true' ? true : v === 'false' ? false : v, again) }), h('span', {}, label)))), opts)
const months = () => h('div', { class: 'two' }, drop('from', monthOpts()), drop('to', monthOpts()))
const year = (opts, again) => field('birth_year', h('input', { type: 'text', inputmode: 'numeric', maxlength: '4', autocomplete: 'off', value: P.state.birth_year, oninput: (e) => {
  const text = e.target.value.trim(), was = P.state.birth_year === 2026, now = /^\d+$/.test(text) ? Number(text) : null
  write('birth_year', now, again && was !== (now === 2026))
} }), opts)
/** A line that follows the numbers of `panel.look`. */
function live(paint, cls = 'hint') {
  const el = h('p', { class: cls, hidden: true })
  P.paint.push(() => { const text = P.look && paint(P.look); el.textContent = text || ''; el.hidden = !text })
  return el
}
const guessed = (f, empty) => live((l) => P.state[f] == null && (l.guess?.[f] != null ? t('panel.guess', { name: t('field.' + f), amount: won(l.guess[f]) }) : empty))

/** Changes that follow from who and what the money was for. */
function tidySpend(s) {
  if (ONLY_ME.has(s.category)) s.person = 0
  if (s.category === 'tuition') s.stage = s.person === 0 ? 'me' : s.stage === 'me' ? 'school' : s.stage
}
const MAKE = {
  job: (s) => [
    words('name', 40), months(),
    radios('pay_kind', optsOf('pay_kind'), {}, true),
    h('div', { class: 'two' }, money('pay', { help: t('help.pay') }), s.pay_kind !== 'total' && money('bonus', { optional: true })),
    h('div', { class: 'part' }, radios('held_kind', optsOf('held_kind'), {}, true), line(t('help.held')), line(t('help.empty_guess'))),
    h('div', { class: 'two' }, ['pension', 'health', 'employment'].map((f) => money(f, { hint: guessed(f) })),
      money('income_tax', { hint: line(t('help.income_tax')) }), money('local_tax', { hint: guessed('local_tax', t('help.local_tax')) }), s.held_kind === 'month' && money('bonus_tax', { optional: true })),
    radios('sme', optsOf('sme'), { help: t('help.sme') }),
  ],
  side: () => [words('name', 40), drop('month', monthOpts()), money('gross')],
  family: (s) => [
    radios('relation', relOpts(true), {}, true),
    h('div', { class: 'two' }, words('name', 20, { optional: true }), year({ optional: s.relation === 'spouse' }, true)),
    s.relation === 'child' && s.birth_year === 2026 && radios('born', optsOf('born')),
    radios('low_income', triOpts(), { hint: line(t('help.low_income')) }),
    radios('claimed', triOpts(), { hint: line(t('help.claimed')) }),
    radios('disabled', yesNo(), { help: t('claim.disabled.mean') }),
    s.relation === 'child' && s.birth_year !== 2026 && radios('born', optsOf('born')),
  ],
  spend: (s) => [
    field('category', catSelect(s.category, (c) => { s.category = c; tidySpend(s); write('category', c, true) }, t('bad.choose')), { hint: CARDS.has(s.category) && line(t('help.card')) }),
    words('title', 60, { optional: true, hint: line(t('help.title_empty')) }, { placeholder: s.category ? t('cat.' + s.category) : null }),
    h('div', { class: 'two' }, money('amount', { help: t('help.amount') }), money('refunded', { help: t('help.refunded') })),
    MEDICAL.has(s.category) && !s.refunded && line(t('help.medical_refund')),
    months(),
    !ONLY_ME.has(s.category) && field('person', personSelect(s.person, (id) => { s.person = id; tidySpend(s); write('person', id, s.category === 'tuition') })),
    s.category === 'tuition' && radios('stage', optsOf('stage')),
    s.category === 'mortgage' && drop('cap', optsOf('cap')),
  ],
  todo: (s) => [
    words('text', 80),
    h('div', { class: 'two' }, field('due', h('input', { type: 'date', value: s.due, oninput: (e) => write('due', e.target.value || null) }), { optional: true }), money('amount', { optional: true })),
    field('category', catSelect(s.category, (c) => write('category', c), t('opt.sme.none')), { optional: true }),
  ],
  me: () => [
    year(), radios('no_home', triOpts()), radios('householder', triOpts()), radios('rent_home_ok', triOpts(), { help: t('help.rent_home') }),
    (S.spends.some((r) => r.category === 'mortgage') || P.state.mortgage_home_ok !== 'unknown') && radios('mortgage_home_ok', triOpts()),
    radios('married', optsOf('married')), radios('disabled', triOpts(), { help: t('claim.disabled.mean') }),
    radios('single_parent', triOpts(), { help: t('help.single_parent') }), radios('woman', triOpts(), { help: t('help.woman') }),
  ],
  side_answers: (s) => [
    radios('side_big', triOpts()), money('side_expense', { optional: true, hint: line(t('help.side_expense')) }),
    field('side_rate', h('input', { type: 'text', inputmode: 'decimal', autocomplete: 'off', class: 'num', value: s.side_rate == null ? '' : s.side_rate / 10, oninput: (e) => {
      const n = Number(e.target.value.trim().replace(',', '.'))
      // In tenths; one digit too many stays a fraction, for the server to refuse.
      write('side_rate', e.target.value.trim() && !Number.isNaN(n) ? Math.round(n * 1000) / 100 : null)
    } }), { hint: line(t('help.side_rate')) }),
  ],
}

// ---------- what it comes to ----------
let panelTurn = 0, panelTimer
function lookPanel(ms = 300) {
  clearTimeout(panelTimer)
  const mine = ++panelTurn
  if (P.kind === 'todo') return
  panelTimer = setTimeout(async () => {
    try {
      const r = await call('panel.look', { kind: ofMe(P.kind) ? 'me' : P.kind, ...(P.id != null && { id: P.id }), body: changedBody() })
      if (mine !== panelTurn || !P) return
      P.look = r
      paintLook()
    } catch (e) { if (P && mine === panelTurn) console.error(e) }
  }, ms)
}
function paintLook() {
  if (!P || !byId('look')) return
  for (const paint of P.paint) paint()
  const l = P.look, changed = JSON.stringify(P.state) !== P.was || !P.rec
  if (!l) return put('look')
  const sums = [
    l.gross != null && P.kind === 'job' && t('panel.gross', { amount: won(l.gross) }),
    l.held != null && t(P.kind === 'side' ? 'panel.side_held' : 'panel.held_sum', { amount: won(l.held) }),
    l.counted != null && t('panel.counted', { amount: won(l.counted) }),
  ].filter(Boolean)
  put('look', sums.length > 0 && h('p', { class: 'sums-line' }, sums.map((x) => h('span', {}, x))),
    l.notes?.map((n) => h('p', { class: 'hint' }, noteText(n, true))),
    changed && l.change != null && h('p', { class: 'change' }, l.change ? t(l.change > 0 ? 'panel.more' : 'panel.less', { amount: won(Math.abs(l.change)) }) : t('panel.same')))
}

// ---------- closing, saving, deleting ----------
const dirty = () => JSON.stringify(P.state) !== P.was
async function closePanel() {
  const mine = P
  if (!mine || mine.asking) return
  if (dirty() && !mine.gone) {
    mine.asking = true
    const go = await confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true)
    mine.asking = false
    if (!go || P !== mine) return
  }
  shutPanel()
}
function shutPanel() {
  const back = P?.back
  P = null
  panelTurn++
  hideTip()
  byId('app').inert = false
  drawPanel()
  if (back) document.querySelector(back)?.focus({ preventScroll: true })
}
const savePanel = once(async () => {
  const mine = P
  if (!mine || mine.gone) return
  if (mine.clash.length) return byId('use-mine')?.focus()
  if (mine.rec && !Object.keys(changedBody()).length) return shutPanel()
  // Once more when only boxes nobody touched here had changed meanwhile.
  for (let tries = 0; tries < 3; tries++) {
    const body = changedBody(), find = mine.find ? { find: mine.find } : {}
    const r = ofMe(mine.kind) ? await call('me.save', { v: mine.v, body, ...find })
      : await call('record.save', { kind: mine.kind, ...(mine.rec && { id: mine.id, v: mine.v }), body, ...find })
    if (P !== mine) return load()
    if (r.wrong) return showBad(r.wrong)
    if (r.gone) { mine.gone = true; drawPanel(); byId('make-new')?.focus(); return load() }
    if (r.conflict) {
      meet(r.conflict)
      if (!mine.clash.length) continue
      drawPanel()
      byId('use-mine').focus()
      return load()
    }
    shutPanel()
    await loadFresh()
    return saySaved(t('panel.saved'), r.undo)
  }
})
const deleteRecord = once(async () => {
  const { kind, id } = P, rec = recordOf(kind, id), mine = P
  const n = kind === 'family' ? S.spends.filter((r) => r.person === id).length : 0
  const body = kind === 'family' ? t('panel.delete_family', { n }) : rec?.label ?? rec?.name ?? rec?.text ?? ''
  if (!await confirmAsk(t('panel.delete_title'), body, t('panel.delete'), true) || P !== mine) return
  const r = await call('record.delete', { ids: [id] })
  shutPanel()
  await load()
  saySaved(t('panel.deleted'), r.undo)
})
function showBad(bad) {
  P.bad = bad
  noteBad()
  const [first, why] = Object.entries(bad)[0], el = byId('panel').querySelector(`[data-field="${first}"]`)
  el ? el.focus() : say(t(why), { error: true, ms: 6000 })
}
function noteBad() {
  for (const place of byId('panel').querySelectorAll('[data-bad]')) {
    const name = place.dataset.bad, bad = P.bad[name], text = bad ? t(bad) : ''
    if (place.textContent !== text) place.textContent = text
    place.hidden = !bad
    for (const el of byId('panel').querySelectorAll(`[data-field="${name}"]`)) bad ? el.setAttribute('aria-invalid', 'true') : el.removeAttribute('aria-invalid')
  }
}

// ---------- the same record changed elsewhere ----------
/** Boxes nobody touched here take what is saved now; the others wait for the person to choose. */
function meet(rec) {
  const now = pickOf(P.kind, rec), before = JSON.stringify(P.state), clash = []
  for (const f of FIELDS[P.kind]) {
    if (!touched(f)) P.state[f] = now[f]
    else if (!same(now[f], P.base[f]) && !same(now[f], P.state[f])) clash.push(f)
  }
  P.clash = [...new Set([...P.clash.filter((f) => !same(now[f], P.state[f])), ...clash])]
  Object.assign(P, { base: now, v: rec.v, was: JSON.stringify(now) })
  return P.clash.length > 0 || before !== JSON.stringify(P.state)
}
function clashBlock() {
  const useNow = () => {
    for (const f of P.clash) P.state[f] = P.base[f]
    P.clash = []
    if (!dirty()) return shutPanel()
    drawPanel()
    lookPanel(0)
  }
  return h('div', { class: 'clash', role: 'alert', id: 'clash' }, h('b', {}, t('panel.changed')),
    P.clash.map((f) => h('div', {}, h('span', { class: 'sub' }, labelOf(P.kind, f)), h('p', {}, t('panel.now', { value: valueText(f, P.base[f]) })), h('p', {}, t('panel.mine', { value: valueText(f, P.state[f]) })))),
    h('div', { class: 'acts' }, btn(t('panel.use_mine'), () => { P.clash = []; savePanel() }, 'small', { id: 'use-mine' }), btn(t('panel.use_now'), useNow, 'small', { id: 'use-now' })))
}
function goneBlock() {
  const again = () => {
    Object.assign(P, { gone: false, rec: false, id: null, find: null, bad: {} })
    if (P.kind === 'spend' && !(P.state.person in S.people)) P.state.person = 0
    drawPanel()
    savePanel()
  }
  return h('div', { class: 'clash', role: 'alert' }, h('b', {}, t('panel.gone')), h('div', { class: 'acts' }, btn(t('panel.make_new'), again, 'small', { id: 'make-new' }), btn(t('common.cancel'), shutPanel, 'small', { id: 'leave-gone' })))
}
let composing = false
addEventListener('compositionstart', () => { composing = true })
addEventListener('compositionend', () => { composing = false; if (P?.later) followPanel() })
/** After the state was read again: the open record may have changed or gone. */
function followPanel() {
  if (!P?.rec || P.gone) return
  // Making the boxes again would break a letter that is being composed.
  P.later = composing
  if (composing) return
  const rec = recordOf(P.kind, P.id)
  if (!rec) { P.gone = true; return drawPanel() }
  if (rec.v !== P.v && meet(rec)) { drawPanel(); lookPanel(0) }
}
addEventListener('keydown', (e) => {
  if (!P || e.isComposing) return
  if (e.key === 'Escape') return tipOf ? hideTip() : closePanel()
  if (e.key !== 'Tab') return
  const all = [...byId('panel').querySelectorAll('button, input, select, textarea')].filter((x) => !x.disabled && x.offsetParent && (x.type !== 'radio' || x.checked || !byId('panel').querySelector(`[name="${x.name}"]:checked`)))
  // Safari passes over buttons and leaves the panel, so the next box is chosen here. The parts of a date are its own.
  if (document.activeElement.type === 'date') return
  const at = all.indexOf(document.activeElement)
  e.preventDefault()
  all.at(at < 0 ? 0 : (at + (e.shiftKey ? -1 : 1)) % all.length)?.focus()
})

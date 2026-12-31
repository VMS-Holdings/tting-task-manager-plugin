// The rows that were read, to check and correct before they are saved.
const GROUPS = [['income', ['job', 'side']], ['family', ['family']], ['spending', ['spend']]]
/** What is on the screen, by row: only the notes around a box are drawn again while it is being written in. */
const K = new Map()
const chosen = () => U.preview.items.filter((r) => r.on)
const toCheck = (r) => r.on ? new Set([...r.check, ...Object.keys(r.bad ?? {})]).size : 0

function usePreview(p) {
  U.preview = p ?? null
  lookTurn++
}

// ---------- the numbers, while the rows are corrected ----------
let lookTurn = 0, lookTimer
/** An answer that comes after another change is thrown away. */
function lookSoon(ms = 300) {
  clearTimeout(lookTimer)
  const mine = ++lookTurn
  lookTimer = setTimeout(async () => {
    try {
      const r = await call('preview.look', { items: U.preview.items })
      if (mine === lookTurn && U.preview && !U.saving) takeLook(r)
    } catch (e) { if (mine === lookTurn) sayError(e) }
  }, ms)
}
function takeLook({ items, ...sums }) {
  Object.assign(U.preview, sums)
  for (const { value, on, ...rest } of items) {
    const r = U.preview.items.find((x) => x.key === rest.key)
    if (!r) continue
    Object.assign(r, rest)
    for (const k of Object.keys(value)) if (JSON.stringify(r.value[k]) !== JSON.stringify(value[k])) { r.value[k] = value[k]; K.get(r.key)?.refill(k) }
  }
  noteAll()
  keepDraft()
}
const edited = () => { drawNet(); lookSoon(); keepDraft() }
function noteAll() {
  drawNet()
  for (const row of K.values()) row.note()
}

// ---------- the whole of it ----------
function drawCheck() {
  const p = U.preview
  byId('preview').hidden = !p && !U.reading
  K.clear()
  if (U.reading) return put('preview', h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  if (!p) return put('preview')
  const none = !p.items.length
  put('preview',
    h('header', {}, none ? h('h2', {}, t('write.nothing')) : [h('h2', { id: 'after', 'aria-live': 'polite' }), btn('', nextToCheck, 'small warn', { id: 'to-check' })]),
    !none && h('p', { class: 'sub' }, t('check.title', { n: p.items.length })),
    p.by === 'rules' && h('div', { class: 'note' }, h('span', {}, t('check.by_rules')), btn(t('check.again'), readText, 'small', { id: 'again' })),
    GROUPS.map(([name, types]) => {
      const rows = p.items.filter((r) => types.includes(r.type))
      return rows.length > 0 && h('section', { class: 'group ' + name }, h('h3', {}, t('check.' + name)),
        name === 'spending' && h('div', { class: 'row spend heads', 'aria-hidden': 'true' }, h('span'), h('div', { class: 'cells' }, ['category', 'title', 'amount', 'from', 'to', 'person'].map((f) => h('span', { class: 'cell ' + f }, f === 'person' ? '' : t('field.' + f)))), h('span')),
        rows.map(rowOf))
    }),
    leftOut(p),
    h('footer', {}, btn(t('check.discard'), discard, 'quiet', { id: 'discard' }), !none && btn('', savePreview, 'accent', { id: 'save' })))
  noteAll()
}
/** What saving does to the big number. */
function netText({ before, after }) {
  const flat = (s) => !s || ['no_income', 'tax_only'].includes(s.kind) ? null : s.kind === 'owe' ? -s.amount : s.amount
  const a = flat(before), b = flat(after)
  if (b == null) return t('check.need_income')
  if (a == null) return t(b < 0 ? 'check.saving_first_owe' : 'check.saving_first_refund', { after: won(Math.abs(b)) })
  if (a === b) return t('check.saving_same')
  if (a * b < 0) return t('check.saving_turn', { before: signedText(a), after: signedText(b) })
  return t(a < 0 || b < 0 ? 'check.saving_owe' : 'check.saving_refund', { before: won(Math.abs(a)), after: won(Math.abs(b)) })
}
const signedText = (n) => t(n < 0 ? 'sum.pays' : 'sum.gets', { amount: won(Math.abs(n)) })
function drawNet() {
  if (!byId('after')) return
  const n = chosen().length, checks = U.preview.items.reduce((sum, r) => sum + toCheck(r), 0), text = netText(U.preview)
  if (byId('after').textContent !== text) byId('after').textContent = text
  byId('save').textContent = t('check.save', { n })
  byId('save').disabled = !n || !!U.saving
  byId('to-check').textContent = t('check.to_check', { n: checks })
  byId('to-check').hidden = !checks
}

let lastAt = null
/** The next box to look at, after the one it went to before. */
function nextToCheck() {
  const all = GROUPS.flatMap(([, types]) => U.preview.items.filter((r) => types.includes(r.type) && toCheck(r))).flatMap((r) => [...new Set([...r.check, ...Object.keys(r.bad ?? {})])].map((f) => [r.key, f]))
  if (!all.length) return
  const next = all[(all.findIndex((x) => x.join() === lastAt) + 1) % all.length]
  lastAt = next.join()
  goBox(...next)
}
function goBox(key, name) {
  const el = document.querySelector(`#preview .row[data-id="${CSS.escape(key)}"]`)
  const at = el?.querySelector(`[data-box="${name}"]`) ?? el?.querySelector('[data-box]')
  el?.scrollIntoView({ block: 'center' })
  at?.focus({ preventScroll: true })
}

// ---------- one row ----------
/** Notes that only say how much of it counts, not that nothing does. */
const COUNTS_ANYWAY = new Set(['why.part_months', 'why.capped', 'why.medical_refund'])
const nameOf = (r) => {
  const v = r.value
  return r.type === 'spend' ? v.title || (v.category ? t('cat.' + v.category) : r.source) : v.name || (r.type === 'family' && v.relation ? t('rel.' + v.relation) : r.source)
}
/** The people who are in this preview only. */
const newPeople = () => U.preview.items.filter((r) => r.type === 'family' && !r.match).map((r) => [r.key, r.value.name || [r.value.relation && t('rel.' + r.value.relation), r.value.birth_year && t('common.born_in', { year: String(r.value.birth_year) })].filter(Boolean).join(' ')])

function rowOf(r) {
  const v = r.value, cells = {}
  /** What a person wrote is no longer a guess. */
  const write = (field, value, again) => {
    v[field] = value
    for (const list of ['guessed', 'check', 'computed']) r[list] = r[list].filter((x) => x !== field)
    if (r.bad) delete r.bad[field]
    if (again) {
      const next = rowOf(r)
      el.replaceWith(next)
      K.get(r.key).note()
      next.querySelector(`[data-box="${field}"]`)?.focus({ preventScroll: true })
    } else note()
    edited()
  }
  const cell = (field, control, label = labelOf(r.type, field)) => {
    const under = h('span', { class: 'under' })
    control.id = `p-${r.key}-${field}`
    control.dataset.box = field
    control.addEventListener('blur', () => note())
    cells[field] = { control, under }
    return h('div', { class: 'cell ' + field }, h('label', { class: 'name', for: control.id }, label), control.frame ?? control, under)
  }
  const text = (field, extra) => cell(field, h('input', { type: 'text', autocomplete: 'off', maxlength: '40', ...extra, value: v[field], oninput: (e) => write(field, e.target.value) }))
  const money = (field) => cell(field, moneyBox(v[field], (n) => write(field, field === 'refunded' ? n ?? 0 : n)))
  const pick = (field, options, read = (x) => x, again = false) => cell(field, select(v[field] ?? '', options, (x) => write(field, read(x), again)))
  const year = () => cell('birth_year', h('input', { type: 'text', inputmode: 'numeric', maxlength: '4', autocomplete: 'off', value: v.birth_year, oninput: (e) => write('birth_year', /^\d+$/.test(e.target.value.trim()) ? Number(e.target.value) : null) }))
  const months = () => [pick('from', monthOpts(), Number), pick('to', monthOpts(), Number)]
  const choose = (value, options) => value == null ? [['', t('bad.choose')], ...options] : options

  const boxes = {
    job: () => [text('name'), months(), pick('pay_kind', optsOf('pay_kind'), undefined, true), money('pay'), v.pay_kind !== 'total' && money('bonus'), pick('held_kind', optsOf('held_kind')), HELD.map(money)],
    side: () => [text('name'), pick('month', monthOpts(), Number), money('gross')],
    family: () => [pick('relation', choose(v.relation, relOpts()), undefined, true), text('name', { maxlength: '20' }), year(), pick('disabled', yesNo(), (x) => x === 'true'), pick('low_income', triOpts()), pick('claimed', triOpts()), v.relation === 'child' && pick('born', optsOf('born'))],
    spend: () => [
      cell('category', catSelect(v.category, (c) => { if (ONLY_ME.has(c)) v.person = 0; if (c === 'tuition') v.stage = v.person === 0 ? 'me' : v.stage === 'me' ? 'school' : v.stage; write('category', c, true) }, t('bad.choose'))),
      text('title', { maxlength: '60', placeholder: v.category ? t('cat.' + v.category) : null }), money('amount'), months(),
      ONLY_ME.has(v.category) ? h('div', { class: 'cell person' }, h('span', { class: 'name' }), h('span', { class: 'fixed' }, S.people[0] ?? t('common.me')))
        : cell('person', personSelect(v.person, (id) => { if (v.category === 'tuition') v.stage = id === 0 ? 'me' : v.stage === 'me' ? 'school' : v.stage; write('person', id, true) }, newPeople()))],
  }
  const extras = r.type === 'spend' && [
    (MEDICAL.has(v.category) || v.refunded > 0) && money('refunded'),
    v.category === 'tuition' && pick('stage', optsOf('stage')),
    v.category === 'mortgage' && pick('cap', optsOf('cap'), Number),
  ].filter(Boolean)
  const marks = h('div', { class: 'marks' })
  const el = h('div', { class: 'row ' + r.type, 'data-id': r.key },
    h('input', { type: 'checkbox', id: `p-${r.key}-on`, checked: r.on, 'aria-label': t('check.include', { name: nameOf(r) }), onchange: (e) => { r.on = e.target.checked; note(); edited() } }),
    h('div', { class: 'cells' }, boxes[r.type]()),
    icoBtn('x', t('check.leave_out', { name: nameOf(r) }), () => { U.preview.items.splice(U.preview.items.indexOf(r), 1); still(drawCheck); edited() }),
    extras.length > 0 && h('div', { class: 'cells extras' }, extras),
    h('div', { class: 'foot' }, r.source && h('p', { class: 'source' }, h('span', { class: 'unseen' }, t('check.source') + ': '), r.source), marks))

  function note() {
    el.classList.toggle('off', !r.on)
    for (const [field, { control, under }] of Object.entries(cells)) {
      const bad = r.on && document.activeElement !== control && r.bad?.[field], guess = r.guessed.includes(field)
      const was = r.match?.changed?.includes(field) && r.match.before
      control.classList.toggle('guess', guess)
      bad ? control.setAttribute('aria-invalid', 'true') : control.removeAttribute('aria-invalid')
      under.replaceChildren(...kids([
        r.check.includes(field) && h('em', { class: 'warn' }, t('check.check')), guess && h('em', {}, t('check.guess')), r.computed.includes(field) && h('em', {}, t('check.computed')),
        bad && h('span', { class: 'bad' }, t(bad)),
        was && h('span', {}, was[field] == null || was[field] === '' ? t('check.was_empty') : t('check.was', { value: valueText(field, was[field]) })),
      ]))
    }
    const lost = r.notes.some((n) => !COUNTS_ANYWAY.has(n.key))
    marks.replaceChildren(...kids([
      r.same && h('span', { class: 'warn' }, r.alike ? t('check.alike', { name: r.alike }) : t('check.same')),
      r.job_gone && h('span', { class: 'warn' }, t('check.job_gone')),
      r.match && h('span', {}, t('check.updates', { name: r.match.before.name || nameOf(r) })),
      lost && h('span', { class: 'warn' }, t('check.not_counted')),
      r.notes.map((n) => h('span', {}, noteText(n, true))),
    ]))
  }
  /** Another value from the server, in a box nobody is writing in. */
  function refill(field) {
    const control = cells[field]?.control
    if (!control || control === document.activeElement) return
    control.refill ? control.refill(v[field]) : control.value = v[field] ?? ''
  }
  K.set(r.key, { note, refill })
  return el
}

// ---------- what is not among the rows ----------
function leftOut(p) {
  const add = once(async (x) => {
    const item = await call('read.line', { line: x.line, text: x.text })
    if (U.preview !== p) return
    p.left.splice(p.left.indexOf(x), 1)
    p.items.push(item)
    still(drawCheck)
    edited()
    goBox(item.key, item.value.category ? 'amount' : 'category')
  })
  return [
    p.left.length > 0 && h('section', { class: 'left' }, h('h3', {}, t('check.left')), h('ul', {}, p.left.map((x) => h('li', { 'data-id': `line-${x.line}` }, h('span', { class: 'text' }, x.text), h('span', { class: 'sub' }, t('check.' + x.reason)), link(t('check.add_line'), () => add(x), { 'data-key': 'line-' + x.line }))))),
    p.unread.length > 0 && h('section', { class: 'left' }, h('h3', {}, t('check.unread')), h('ul', {}, p.unread.map((x) => h('li', {}, h('span', { class: 'text' }, x.text), x.refund && h('span', { class: 'sub' }, t('check.refund_line')))))),
  ]
}
const discard = once(async () => {
  if (U.preview.items.length && !await confirmAsk(t('check.discard_title'), t('check.discard_body'), t('check.discard'), true)) return
  usePreview(null)
  U.open = true
  drawCheck()
  drawComposer()
  sendDraft()
  box.focus()
})

// ---------- saving ----------
async function savePreview() {
  if (U.saving || !chosen().length) return
  U.saving = true
  drawNet()
  clearTimeout(keepTimer)
  clearTimeout(lookTimer)
  lookTurn++
  try {
    const r = await call('preview.save', { items: U.preview.items, text: box.value })
    if (r.wrong) return showWrong(r.wrong)
    usePreview(null)
    U.open = false
    U.boxError = null
    drawCheck()
    setText('')
    const first = !S.finds
    await loadFresh()
    if (byId('app').contains(document.activeElement) || document.activeElement === document.body) byId('open-composer').focus({ preventScroll: true })
    scrollTo({ top: 0, behavior: smooth() })
    saySaved(t('check.saved', { n: r.n }), r.undo, first && S.can_find && [t('find.run'), () => { goTab('check'); reveal(byId('finds')); runFind() }, 'say-find'])
  } catch (e) {
    sayError(e)
    keepDraft()
  } finally {
    U.saving = false
    if (U.preview) drawNet()
  }
}
function showWrong(wrong) {
  for (const r of U.preview.items) r.bad = wrong.find((w) => w.key === r.key)?.bad ?? {}
  document.activeElement?.blur()
  noteAll()
  const first = GROUPS.flatMap(([, types]) => U.preview.items.filter((r) => types.includes(r.type))).find((r) => Object.keys(r.bad).length)
  if (!first) return
  const [field, why] = Object.entries(first.bad)[0]
  goBox(first.key, field)
  say(`${labelOf(first.type, field)}: ${t(why)}`, { error: true, ms: 6000 })
}
/** Takes one change back. A saved preview opens again, unless something new is being written. */
const takeBack = once(async (token) => {
  const back = await call('undo', { token })
  if (back?.draft?.preview && !U.preview && !U.reading && !box.value.trim()) {
    U.open = true
    usePreview(back.draft.preview)
    setText(back.draft.text ?? '')
    drawCheck()
    await load()
    reveal(byId('preview'))
    return say(t('check.undone'))
  }
  await load()
})

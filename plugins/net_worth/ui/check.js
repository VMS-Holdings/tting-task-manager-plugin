// The rows that were read, to check and correct before they are saved.
const GROUPS = ['changed', 'new', 'same']
/** What is on the screen, by row: only the notes around a box are drawn again while it is being written in. */
const K = { rows: new Map(), group: new Map() }
const chosen = () => U.preview.rows.filter((r) => r.on)
const needsLook = (r) => r.on && (r.check.length > 0 || r.marks.length > 0)

function usePreview(p) {
  U.preview = p ?? null
  U.sameOpen = false
  calcTurn++
  regroup()
  if (p?.rows.some((r) => !r.calc)) calcSoon(0)
}
function regroup() { K.group = new Map((U.preview?.rows ?? []).map((r) => [r.id, r.calc?.group ?? 'new'])) }

// ---------- the numbers, while the rows are corrected ----------
let calcTurn = 0, calcTimer
/** A rate left empty is not sent: the one that is saved counts then. */
const sent = () => ({ ...U.preview, rates: U.preview.rates.filter((r) => r.value.trim()) })
/** An answer that comes after another change is thrown away. */
function calcSoon(ms = 150) {
  clearTimeout(calcTimer)
  const mine = ++calcTurn
  calcTimer = setTimeout(async () => {
    try {
      const r = await call('preview.calc', { preview: sent() })
      if (mine === calcTurn && U.preview) takeCalc(r)
    } catch (e) { if (mine === calcTurn) sayError(e) }
  }, ms)
}
function takeCalc({ net, rows }) {
  U.preview.net = net
  for (const r of U.preview.rows) if (rows[r.id]) r.calc = rows[r.id]
  noteAll()
}
function noteAll() {
  drawNet()
  drawRates()
  for (const r of U.preview.rows) K.rows.get(r.id)?.()
}
const edited = () => { drawNet(); calcSoon(); keepDraft() }

// ---------- the whole of it ----------
function drawCheck() {
  const p = U.preview
  byId('preview').hidden = !p && !U.reading
  K.rows.clear()
  if (U.reading) return put('preview', h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  if (!p) return put('preview')
  const none = !p.rows.length
  const by = Object.fromEntries(GROUPS.map((g) => [g, p.rows.filter((r) => K.group.get(r.id) === g)]))
  put('preview',
    h('header', {}, none ? h('h2', {}, t('check.none')) : [h('h2', { id: 'net-after', 'aria-live': 'polite' }), btn('', nextToCheck, 'small warn', { id: 'to-check' })]),
    !none && h('p', { class: 'hint' }, t('check.title', { n: p.rows.length })),
    h('div', { id: 'read-rates' }),
    p.by === 'rules' && h('div', { class: 'note' }, h('span', {}, t('check.no_model')), btn(t('check.again'), readText, 'small', { id: 'again' })),
    by.changed.length > 0 && h('section', { class: 'group' }, groupHead('changed', by.changed), by.changed.map(rowOf)),
    by.new.length > 0 && h('section', { class: 'group' }, groupHead('new', by.new), by.new.map(rowOf)),
    by.same.length > 0 && h('section', { class: 'group' },
      h('h3', {}, h('button', { class: 'unfold', type: 'button', id: 'same', 'aria-expanded': String(!!U.sameOpen), onclick: () => openSame(!U.sameOpen) }, svg('open', 14), t('check.same'), h('span', { class: 'count' }, comma(by.same.length))), h('span', { class: 'hint' }, t('check.same_hint'))),
      U.sameOpen && by.same.map(rowOf)),
    leftOut(p),
    h('footer', {}, btn(t('check.drop_all'), dropAll, 'quiet', { id: 'drop' }), !none && btn('', savePreview, 'accent', { id: 'save' })))
  noteAll()
}
const groupHead = (g, rows) => h('h3', {}, t('check.' + g), h('span', { class: 'count' }, comma(rows.length)))
function openSame(on) { U.sameOpen = on; still(drawCheck) }

function drawNet() {
  const head = byId('net-after')
  if (!head) return
  const { from, to } = U.preview.net, n = chosen().length, look = U.preview.rows.filter(needsLook).length
  head.textContent = from == null ? t('check.net_first', { to: money(to) }) : t('check.net', { from: money(from), to: money(to) })
  byId('save').textContent = t('check.save', { n })
  byId('save').disabled = !n || !!U.saving
  byId('to-check').textContent = t('check.to_check', { n: look })
  byId('to-check').hidden = !look
}
/** The rates that were read, and an empty one for a currency that has none. */
function drawRates() {
  const p = U.preview, place = byId('read-rates')
  if (!place) return
  for (const r of p.rows) if (r.on && r.calc?.fx_missing && !p.rates.some((x) => x.currency === r.currency)) p.rates.push({ currency: r.currency, value: '' })
  const have = [...place.querySelectorAll('input')].map((x) => x.dataset.rate).join()
  if (have === p.rates.map((r) => r.currency).join()) return
  place.replaceChildren(...p.rates.map((r) => h('label', { class: 'rateline', 'data-id': r.currency }, h('span', {}, t('check.rate', { currency: r.currency })),
    h('input', { type: 'text', inputmode: 'decimal', class: 'num', autocomplete: 'off', 'data-rate': r.currency, 'data-key': 'rate-' + r.currency, value: r.value, oninput: (e) => { r.value = e.target.value; edited() } }),
    h('span', {}, baseUnit()), h('span', { class: 'hint' }, t('check.rate_hint')))))
}

let lastLook = null
/** The next row to look at, after the one it went to before. */
function nextToCheck() {
  const rows = GROUPS.flatMap((g) => U.preview.rows.filter((r) => K.group.get(r.id) === g && needsLook(r)))
  if (!rows.length) return
  const r = rows[(rows.findIndex((x) => x.id === lastLook) + 1) % rows.length]
  lastLook = r.id
  goRow(r, r.check[0])
}
function goRow(r, name) {
  if (K.group.get(r.id) === 'same' && !U.sameOpen) openSame(true)
  const el = document.querySelector(`.row[data-id="${CSS.escape(r.id)}"]`)
  const at = (name && el?.querySelector(`[data-box="${name}"]`)) || el?.querySelector('[data-box]')
  el?.scrollIntoView({ block: 'center' })
  at?.focus({ preventScroll: true })
}

// ---------- one row ----------
function rowOf(r) {
  const cells = {}
  /** What a person wrote is no longer a guess. */
  const known = (name) => {
    for (const list of ['guessed', 'computed', 'check']) r[list] = r[list].filter((x) => x !== name)
    if (r.calc?.bad) delete r.calc.bad[name]
  }
  const cell = (name, control, label = boxName(name, r.kind)) => {
    const badges = h('span', { class: 'badges' }), under = h('span', { class: 'under' })
    control.dataset.box = name
    control.dataset.key = `${r.id}-${name}`
    control.addEventListener('blur', () => note())
    cells[name] = { control, badges, under }
    return h('label', { class: 'cell ' + name }, h('span', { class: 'name' }, label, badges), control, under)
  }
  const input = (name, get, set, extra) => cell(name, h('input', { type: 'text', autocomplete: 'off', ...extra, value: get(), oninput: (e) => { set(e.target.value); known(name); note(); edited() } }))
  const valueCell = (name) => input(name, () => r.boxes[name], (v) => { r.boxes[name] = v }, name === 'end_date' ? { type: 'date' } : { inputmode: 'decimal', class: 'num' })
  /** Another kind, currency or way of counting is another item, so the row lets go of the one it was tied to. */
  const pick = (name, options, set) => cell(name, select(r[name], options, (v) => {
    set(v)
    r.to = null
    known(name)
    const next = rowOf(r)
    el.replaceWith(next)
    K.rows.get(r.id)()
    next.querySelector(`[data-box="${name}"]`)?.focus()
    edited()
  }))
  const amountOf = () => r.kind === 'invest' ? r.boxes.value || r.boxes.cost : r.boxes.amount
  const toKind = (v) => {
    const amount = amountOf()
    r.kind = v
    r.mode = v === 'invest' ? 'total' : null
    r.boxes = { ...r.boxes, amount: '', qty: '', avg: '', price: '', cost: '', value: '', [v === 'invest' ? 'value' : 'amount']: amount }
  }

  const places = () => S.items.filter((i) => i.kind === r.kind && i.currency === r.currency)
  const toOpts = () => [['', t(r.pick && !r.to ? 'check.to_pick' : 'check.to_new')], ...places().map((i, _, all) => [i.id, all.some((x) => x !== i && x.name === i.name) ? placed(i) : i.name])]
  const boxes = [...valueBoxes(r.kind, r.mode), ...(r.kind === 'cash' || r.kind === 'loan' ? ['rate', 'end_date'] : r.kind === 'invest' && r.boxes.end_date ? ['end_date'] : [])]
  const worth = h('p', { class: 'worth' }), marks = h('div', { class: 'marks' })
  const el = h('div', { class: 'row', 'data-id': r.id },
    h('input', { type: 'checkbox', checked: r.on, 'data-key': r.id + '-on', 'aria-label': t('check.pick', { name: r.name }), onchange: (e) => { r.on = e.target.checked; note(); edited() } }),
    h('div', { class: 'what' },
      input('name', () => r.name, (v) => { r.name = v }, { maxlength: '40' }),
      input('place', () => r.place ?? '', (v) => { r.place = v }, { maxlength: '30' }),
      pick('kind', kindOpts(), toKind),
      (!r.to || r.currency !== S.base) && pick('currency', S.currencies.map((c) => [c, c]), (v) => { r.currency = v }),
      (places().length > 0 || r.pick) && cell('to', select(r.to, toOpts(), (v) => moveRow(r, v)))),
    h('div', { class: 'vals' }, r.kind === 'invest' && pick('mode', modeOpts(), (v) => { r.mode = v }), boxes.map(valueCell)),
    icoBtn('x', `${t('check.remove')}: ${r.name}`, () => { U.preview.rows.splice(U.preview.rows.indexOf(r), 1); still(drawCheck); edited() }, { title: t('check.remove') }),
    h('div', { class: 'foot' },
      h('div', { class: 'why' }, marks,
        r.source.length > 0 && h('p', { class: 'source' }, h('span', { class: 'unseen' }, t('check.source') + ': '), r.source.map((s) => h('q', {}, s))),
        !r.to && S.records.length > 0 && h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: r.existing, 'data-key': r.id + '-existing', onchange: (e) => { r.existing = e.target.checked; edited() } }),
          h('span', {}, t('check.existing'), h('span', { class: 'hint' }, t('check.existing_hint'))))),
      worth))

  function note() {
    const c = r.calc ?? {}
    el.classList.toggle('off', !r.on)
    for (const [name, { control, badges, under }] of Object.entries(cells)) {
      const look = r.check.includes(name), guess = r.guessed.includes(name)
      const bad = r.on && document.activeElement !== control && c.bad?.[name]
      const changed = c.changed?.includes(name) && c.before
      const say = (v) => !v ? t('check.empty_before') : name === 'end_date' ? dayText(v) : v
      control.classList.toggle('guess', guess)
      bad ? control.setAttribute('aria-invalid', 'true') : control.removeAttribute('aria-invalid')
      badges.replaceChildren(...[look && h('em', { class: 'warn' }, t('check.look')), guess && h('em', {}, t('check.guessed')), r.computed.includes(name) && h('em', {}, t('check.computed'))].filter(Boolean))
      under.replaceChildren(...(bad ? [h('span', { class: 'bad' }, t(bad.key, bad.vars))]
        : changed ? [t('check.was', { before: say(name in c.before.boxes ? c.before.boxes[name] : c.before[name]) }), ' → ', h('b', {}, say(control.value))] : []))
    }
    marks.replaceChildren(...[...r.marks.map((m) => h('span', { class: 'warn' }, t(m.key, m.vars))), c.closes && h('span', {}, t('check.closes'))].filter(Boolean))
    const own = r.kind === 'invest' && r.mode === 'units' && c.own != null, abroad = r.currency !== S.base
    worth.replaceChildren(...[
      own && h('span', {}, t('check.worth', { value: money(c.own, { cur: r.currency }) })),
      c.gain && h('span', { class: upDown(c.gain.own) }, `${money(c.gain.own, { cur: r.currency, sign: true })}${c.gain.pct == null ? '' : ` (${percent(c.gain.pct, 2, true)})`}`),
      abroad && c.base != null && h('span', { class: 'sub' }, t('panel.worth_base', { value: money(c.base) })),
      c.fx_missing && h('span', { class: 'warn' }, t('list.no_rate')),
    ].filter(Boolean))
  }
  K.rows.set(r.id, note)
  return el
}
async function moveRow(r, to) {
  const at = calcTurn
  try {
    const got = await call('preview.move', { preview: sent(), row: r.id, to: to === '' ? null : S.items.find((i) => String(i.id) === to)?.id ?? null })
    const i = U.preview?.rows.indexOf(r) ?? -1
    if (i < 0) return
    U.preview.rows[i] = got.row
    if (got.rows[got.row.id]) got.row.calc = got.rows[got.row.id]
    if (at === calcTurn) { U.preview.net = got.net; for (const x of U.preview.rows) x.calc = got.rows[x.id] ?? x.calc }
    else calcSoon(0)
    regroup()
  } catch (e) { sayError(e) }
  if (K.group.get(r.id) === 'same') U.sameOpen = true
  still(drawCheck)
  keepDraft()
}

// ---------- what is not among the rows ----------
function leftOut(p) {
  const line = (list, x, text, why) => h('li', {}, h('span', { class: 'text' }, text), why && h('span', { class: 'hint' }, why),
    link(t('check.add_one'), () => openItem(null, { name: text.trim().slice(0, 40), done: () => {
      if (U.preview !== p) return
      list.splice(list.indexOf(x), 1)
      drawCheck()
      keepDraft()
    } })))
  return [
    p.dropped.length > 0 && h('div', { class: 'left' }, h('h3', {}, t('check.left_out')), h('ul', {}, p.dropped.map((x) => line(p.dropped, x, x.text, t('reason.' + x.reason))))),
    p.unread.length > 0 && h('div', { class: 'left' }, h('h3', {}, t('check.unread')), h('ul', {}, p.unread.map((x) => line(p.unread, x, x)))),
  ]
}
function endCheck() {
  U.preview = null
  U.boxError = null
  calcTurn++
  setText('')
  drawCheck()
}
async function dropAll() {
  endCheck()
  keepDraft(0)
  U.open = true
  drawComposer()
  box.focus()
}

// ---------- saving ----------
async function savePreview() {
  if (U.saving || !chosen().length) return
  U.saving = true
  drawNet()
  clearTimeout(keepTimer)
  clearTimeout(calcTimer)
  const mine = ++calcTurn
  try {
    // Taking it back opens the draft again, so the server has to hold the last of it.
    await call('draft.save', { text: box.value, preview: U.preview })
    const r = await call('preview.save', { preview: sent() })
    if (r.wrong) return showWrong(r.wrong, mine)
    endCheck()
    U.open = false
    U.a = U.b = null
    U.only = null
    if (!bulkChanged().length) U.bulk = null
    await showFresh(r.ids)
    saySaved(t('check.saved', { n: r.n }), r)
  } catch (e) {
    sayError(e)
    keepDraft()
  } finally {
    U.saving = false
    if (U.preview) drawNet()
  }
}
function showWrong(wrong, turn) {
  if (turn !== calcTurn) calcSoon(0)
  const rows = U.preview.rows.filter((r) => wrong[r.id])
  for (const r of rows) r.calc = { ...r.calc, bad: wrong[r.id] }
  document.activeElement?.blur()
  noteAll()
  const first = GROUPS.flatMap((g) => rows.filter((r) => K.group.get(r.id) === g))[0]
  if (first) goRow(first, Object.keys(wrong[first.id])[0])
  const rate = U.preview.rates.find((x) => wrong[x.currency])
  if (rate) {
    const at = document.querySelector(`#preview [data-rate="${rate.currency}"]`)
    at?.setAttribute('aria-invalid', 'true')
    at?.addEventListener('input', () => at.removeAttribute('aria-invalid'), { once: true })
    at?.scrollIntoView({ block: 'center' })
    at?.focus({ preventScroll: true })
    const { key, vars } = wrong[rate.currency].fx
    return say(t(key, vars), { error: true, ms: 6000 })
  }
  say(t('check.fill'), { error: true, ms: 6000 })
}
/** What was saved stands out for a moment. */
async function showFresh(ids) {
  U.fresh = new Set(ids)
  await load()
  setTimeout(() => { U.fresh = new Set() }, 3000)
}
/** Takes one change back. A saved preview opens again, unless something new is being written. */
const takeBack = once(async (undo) => {
  try {
    const { draft } = await call('undo', { undo })
    U.a = U.b = null
    if (draft && !U.preview && !U.reading && !box.value.trim()) {
      U.open = true
      usePreview(draft.preview)
      setText(draft.text)
      await load()
      drawCheck()
      grow()
      reveal(byId('preview'))
    } else await load()
    say(t('check.undone'))
  } catch (e) { sayError(e) }
})

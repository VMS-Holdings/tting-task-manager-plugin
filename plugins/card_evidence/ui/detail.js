// One card use, over the screen it was opened from.
/** `id`: the open card or null. `card`: as it is saved. `base`: its lines when the writing began. `lines`: what stands in the fields. */
const DETAIL = { id: null }
const NOTHING_OPEN = { id: null, card: null, base: null, lines: null, ids: [], shut: null, people: null, count: null, conflict: null, bad: {}, gone: false, originals: null, place: null, fresh: false }
let detailTurn = 0, lineKey = 0

// ---------- opening and closing ----------
/** Opens a card. `ids`: the list its neighbors come from. */
async function openCard(id, { ids, led = false } = {}) {
  if (DETAIL.id === id) return
  if (DETAIL.card && !await mayLeave()) return markPlace(`cards/${DETAIL.id}`)
  const mine = ++detailTurn, first = !DETAIL.card
  if (first) DETAIL.id = id
  let card
  try { card = await call('card', { id }) } catch (e) {
    if (mine !== detailTurn) return
    if (first) DETAIL.id = null
    sayError(e)
    if (led) redraw()
    return
  }
  if (mine !== detailTurn) return
  const known = ids ?? (U.data?.ids?.includes(id) ? U.data.ids : [])
  Object.assign(DETAIL, NOTHING_OPEN, { id, ids: known, bad: {}, shut: new Set(), fresh: first, place: PLACE_OF[U.screen] ?? 'list' })
  putCard(card)
  shutOthers()
  redraw()
  byId('detail')?.focus()
  if (card.amount < 0 && !card.original_card) findOriginals()
}
/** Everything as it is saved; what was written goes. */
function putCard(card) {
  Object.assign(DETAIL, { card, base: card.splits, lines: card.splits.map((s) => ({ ...s, k: ++lineKey })), people: null, count: null, conflict: null, bad: {} })
}
/** Of several lines only the first is open, so that all of them are seen. */
const shutOthers = () => { DETAIL.shut = new Set(DETAIL.lines.slice(1).map((l) => l.k)) }
/** False when the person stays because something is not saved. `led`: the app's back button leads, and marks the place itself. */
async function closeCard(led = false) {
  if (!DETAIL.id) return true
  if (!await mayLeave()) return false
  const from = DETAIL.id
  shutDetail()
  led ? drawAround(drawDetail) : redraw()
  if (U.screen in PLACE_OF) focusRow(from)
  return true
}
function shutDetail() {
  detailTurn++
  if (DROP.on === dropOnDetail) DROP.on = DETAIL.under
  Object.assign(DETAIL, NOTHING_OPEN, { under: null })
}
async function mayLeave() {
  if (DETAIL.gone || !isWritten()) return true
  const answer = await askLeave()
  return answer === 'save' ? saveCard() : answer === 'drop'
}
/** Answers `save`, `drop`, or null for going on writing. */
const askLeave = () => new Promise((resolve) => {
  let answer = null
  const with_ = (what) => () => { answer = what; win.close() }
  const win = dialog('leave', { title: t('detail.leave_title'), width: 420, body: () => h('p', {}, t('detail.leave_body')), onclose: () => resolve(answer),
    foot: () => [btn(t('detail.keep_writing'), () => win.close(), 'bare', { id: 'leave-stay' }), h('span', { class: 'grow' }), btn(t('detail.discard'), with_('drop'), '', { id: 'leave-drop', style: 'min-height:36px' }), btn(t('act.save'), with_('save'), 'main', { id: 'leave-save' })] })
})
async function stepCard(by) {
  const id = DETAIL.ids[DETAIL.ids.indexOf(DETAIL.id) + by]
  if (DETAIL.ids.includes(DETAIL.id) && id) { LIST.at = id; await openCard(id, { ids: DETAIL.ids }) }
}

// ---------- what is written ----------
const written = (s) => [s.id ?? null, s.purpose ?? null, s.project ?? null, s.user ?? '', s.user_ref ?? '', s.posted ?? null, s.note ?? '', !!s.nondeduct, s.claim_own ? s.claim : null]
const sameLines = (a, b, amounts = true) => JSON.stringify(a.map((s) => [written(s), amounts && s.amount])) === JSON.stringify(b.map((s) => [written(s), amounts && s.amount]))
const isWritten = () => !!DETAIL.card && (!sameLines(DETAIL.lines, DETAIL.base) || !!DETAIL.people)
/** Something of the card is settled: its amount, its proofs and how it is split stay as they are. */
const isFrozen = () => DETAIL.card.locked || DETAIL.card.splits.some((s) => s.state === 'settled')
const isClosed = () => DETAIL.card.splits.length > 0 && DETAIL.card.splits.every((s) => s.state !== 'open')

/** Reads the open card again: answers what puts it in place, or null. */
async function readDetail() {
  const { id } = DETAIL
  if (!DETAIL.card) return null
  let card = null
  try { card = await call('card', { id }) } catch (e) { if (!String(e.message).includes('error.gone')) throw e }
  return () => {
    if (DETAIL.id !== id) return
    if (!card) {
      if (isWritten()) DETAIL.gone = true
      else { shutDetail(); say(t('error.gone')) }
      return
    }
    if (!isWritten()) return freshCard(card)
    // A card that is not split follows its amount by itself: a refund that was linked meanwhile is no conflict.
    if (card.splits.length === 1 && DETAIL.base.length === 1 && sameLines(card.splits, DETAIL.base, false)) {
      if (DETAIL.lines.length === 1) DETAIL.lines[0].amount = card.splits[0].amount
      DETAIL.base = card.splits
    }
    DETAIL.card = card
  }
}
/** Puts what is saved in place, and leaves open the lines that were. */
function freshCard(card) {
  const keys = DETAIL.lines.map((l) => l.k)
  putCard(card)
  DETAIL.lines.forEach((l, i) => { l.k = keys[i] ?? l.k })
}

// ---------- drawing ----------
function drawDetail() {
  const { card } = DETAIL
  if (!DETAIL.id || !card || !S) return put('detail-place')
  if (DROP.on !== dropOnDetail) { DETAIL.under = DROP.on; DROP.on = dropOnDetail }
  const refund = card.amount < 0, closed = isClosed()
  const part = card.part && t('state.part_done', card.part)
  const panel = h('section', { class: 'panel' + (DETAIL.fresh ? ' opening' : ''), id: 'detail', role: 'dialog', 'aria-modal': 'true', 'aria-label': `${t('detail.title')}: ${card.shop}`, tabindex: '-1', onkeydown: (e) => keepIn(panel, e) },
    h('header', { class: `is-${card.state}` }, stateTag(card.state), h('span', { class: 'why grow', id: 'detail-why' }, [card.answered && t('state.answered'), part, ...card.whys.filter((w) => !closed || !['done', 'excluded'].includes(w.code)).map((w) => whyText(w, card.currency))].filter(Boolean).join(' · ')), iconBtn('x', t('act.close'), () => closeCard(), { id: 'detail-close' })),
    h('div', { class: 'cols' },
      h('div', { id: 'detail-write' }, notices(closed), refund ? refundPane(card) : linesPane(card)),
      dropOn(h('div', { class: 'facts', id: 'detail-facts' }, slip(card), proofsPane(card)), (files) => addProofs(missingKind(), (to) => takeFiles(files, to)))),
    detailFoot(card, closed || refund))
  put('detail-place', h('div', { class: 'veil', onclick: () => closeCard() }), panel)
  DETAIL.fresh = false
}
const drawDetailNow = () => drawAround(drawDetail)

function notices(closed) {
  const { conflict } = DETAIL
  const open = DETAIL.card.splits.filter((s) => s.state !== 'open').map((s) => s.id)
  return [
    DETAIL.gone && h('div', { class: 'box notice is-check', role: 'alert' }, h('p', {}, t('detail.gone')), btn([icon('copy'), t('act.copy')], () => copyText(linesText(DETAIL.lines)), '', { id: 'detail-copy' })),
    closed && h('div', { class: 'box notice is-done' }, h('p', {}, t(DETAIL.card.splits.some((s) => s.state === 'settled') ? 'detail.locked' : 'why.excluded')), btn(t('detail.unlock'), () => reopenLines(open), '', { id: 'detail-unlock' })),
    conflict && conflictBox(conflict, (key, v) => valueText(key, v, DETAIL.card.currency), { keep: () => saveCard({ force: true }), take: takeTheirs }),
  ]
}
async function reopenLines(splits) {
  const out = await run(() => call('lines.reopen', { splits }))
  if (out) sayDone(t('projects.reopened_n', { n: out.n }), out)
}
async function takeTheirs() {
  try { putCard(await call('card', { id: DETAIL.id })); drawDetailNow() } catch (e) { sayError(e) }
}

function detailFoot(card, readOnly) {
  const n = DETAIL.ids.indexOf(DETAIL.id), off = DETAIL.gone
  return h('footer', {},
    !readOnly && [btn(t('act.save'), () => saveCard(), 'main', { id: 'detail-save', disabled: off, title: off ? t('error.gone') : null }), n >= 0 && n < DETAIL.ids.length - 1 && btn(t('detail.save_next'), saveAndNext, '', { id: 'detail-save-next', disabled: off, style: 'min-height:36px' })],
    btn(t('cards.ask'), () => openRequest([card.id]), 'bare', { id: 'detail-ask', disabled: off || card.state === 'done', title: card.state === 'done' ? t('detail.locked') : null }),
    h('button', { class: 'btn bare icon', type: 'button', id: 'detail-more', disabled: off, 'aria-label': t('act.more'), title: t('act.more'), 'aria-haspopup': 'true', 'aria-expanded': false, onclick: (e) => detailMenu(e.currentTarget) }, icon('dots')),
    h('span', { class: 'grow' }),
    n >= 0 && [iconBtn('left', t('detail.prev'), () => stepCard(-1), { id: 'detail-prev', disabled: n === 0 }), h('span', { class: 'num dim' }, t('detail.at', { n: n + 1, all: DETAIL.ids.length })), iconBtn('right', t('detail.next'), () => stepCard(1), { id: 'detail-next', disabled: n === DETAIL.ids.length - 1 })])
}
function detailMenu(anchor) {
  const { card } = DETAIL, place = card.place ?? DETAIL.place, row = { ...card, pair: card.pair ?? null }
  menu(anchor, [
    ...Object.keys(MOVES).filter((p) => p !== place).map((p) => ({ text: t(MOVES[p]), icon: 'right', off: isFrozen(), act: async () => { if (await mayLeave()) { shutDetail(); redraw(); moveCards([row], p) } }, props: { id: 'detail-move-' + p } })),
    card.amount < 0 && !card.original_card && { text: t('detail.link_original'), icon: 'link', act: () => byId('original-find')?.focus(), props: { id: 'detail-link' } },
    card.original_card && { text: t('detail.unlink_original'), icon: 'link', act: () => linkOriginal(null), props: { id: 'detail-unlink' } },
    { text: t('act.delete'), icon: 'trash', off: isFrozen(), act: removeCard, props: { id: 'detail-delete' } },
  ], { id: 'detail-menu' })
}
async function removeCard() {
  const { id } = DETAIL
  const out = await deleteCards([DETAIL.card])
  if (out?.n && DETAIL.id === id) { shutDetail(); redraw() }
}

// ---------- the lines ----------
const purposeOf = (line) => S.purposes.find((p) => p.id === line.purpose)
const FIELDS = ['project', 'user', 'posted', 'note', 'claim', 'nondeduct']
/** Without a purpose everything can be written, and nothing but the purpose is needed. */
const fieldsOf = (line) => (purposeOf(line)?.fields ?? FIELDS.map((key) => ({ key, show: 'shown' }))).filter((f) => f.show !== 'off')

function linesPane(card) {
  const { lines, people } = DETAIL, many = lines.length > 1, frozen = isFrozen()
  if (people) return peoplePane(card)
  if (!many) return [
    lines[0] && lineFields(lines[0], 0),
    lines[0]?.state === 'open' && h('div', { class: 'acts' },
      !frozen && h('button', { class: 'btn', type: 'button', id: 'detail-split', 'aria-haspopup': 'true', 'aria-expanded': false, onclick: (e) => menu(e.currentTarget, [{ text: t('detail.split_lines'), icon: 'split', act: splitInTwo, props: { id: 'split-lines' } }, { text: t('detail.split_people'), icon: 'plus', act: splitByPeople, props: { id: 'split-people' } }], { id: 'split-menu' }) }, icon('split'), t('detail.split')),
      lastButton(lines[0])),
  ]
  return [
    lines.map((line, i) => lineBox(line, i, frozen)),
    !frozen && h('div', { class: 'acts' }, lines.length < 20 && btn([icon('plus', 12), t('detail.add_line')], addLine, 'small', { id: 'line-add' }), btn(t('detail.join'), joinLines, 'small bare', { id: 'line-join' })),
    h('div', { class: 'tally', id: 'tally', role: 'status' }, tally()),
  ]
}
const lastButton = (line) => btn(t('detail.last'), () => fillLast(line), '', { id: line === DETAIL.lines[0] ? 'detail-last' : `detail-last-${DETAIL.lines.indexOf(line) + 1}` })
function lineBox(line, i, frozen) {
  const project = S.projects.find((p) => p.id === line.project)
  return h('details', { class: 'line', 'data-id': 'line-' + line.k, open: !DETAIL.shut.has(line.k), ontoggle: (e) => { e.target.open ? DETAIL.shut.delete(line.k) : DETAIL.shut.add(line.k) } },
    h('summary', {}, project && dot(project.color), h('b', { class: 'cut grow' }, project?.name ?? t('detail.line', { n: i + 1 })), h('span', { class: 'dim cut' }, purposeOf(line)?.name), h('b', { class: 'num', 'data-sum': line.k }, moneyText(line.amount || 0, DETAIL.card.currency)), icon('down', 12)),
    h('div', { class: 'in' }, lineFields(line, i, true),
      line.state === 'open' && h('div', { class: 'acts' }, lastButton(line), !frozen && btn([icon('trash'), t('detail.drop_line')], () => { DETAIL.lines.splice(i, 1); if (DETAIL.lines.length === 1) return joinLines(); countLines(); drawDetailNow() }, 'bare', { id: `line-drop-${i + 1}` }))))
}
function lineFields(line, i, many = false) {
  const { card, bad } = DETAIL, { currency } = card, id = (key) => 'f-' + key + (i ? '-' + (i + 1) : '')
  if (line.state !== 'open') return h('dl', { class: 'read' }, [['purpose', line.purpose], many && ['amount', line.amount], ...fieldsOf(line).map((f) => [f.key, line[f.key]])].filter((x) => x && x[1] != null && x[1] !== '' && x[1] !== false).map(([key, v]) => [h('dt', {}, t('field.' + (key === 'amount' ? 'money' : key))), h('dd', {}, valueText(key, v, currency))]))
  const wrong = (key) => bad[i + '.' + key] ?? null
  const set = (change, again = true) => { Object.assign(line, change); for (const key of Object.keys(change)) delete bad[i + '.' + key]; if (again) drawDetailNow() }
  const project = S.projects.find((p) => p.id === line.project), out = project && ((project.start && project.start > card.day) || (project.end && project.end < card.day))
  const s = i === 0 && card.suggestion, why = s && (s.why || (s.by === 'past' ? t('detail.suggest_past') : ''))
  const offer = (key) => s && s[key] && !line[key] && h('button', { class: 'chip offer', type: 'button', id: 'offer-' + key, title: why || null, onclick: () => set({ [key]: s[key].id }) }, key === 'project' && dot(s[key].color), h('span', { class: 'cut' }, [t('detail.suggest', { name: s[key].name }), why].filter(Boolean).join(' · ')))
  const draw = {
    project: (f) => h('div', {}, field(t('field.project'), select(line.project, [['', t('field.choose')], ...projectOptions(line.project)], (v) => set({ project: v ? Number(v) : null }), { id: id('project') }), { required: f.show === 'required', bad: wrong('project'), hint: out && t('detail.outside_project') }), offer('project')),
    user: (f) => field(t('field.user'), personInput(line.user, ({ name, ref }) => set({ user: name, user_ref: ref }, false), { day: card.day, id: id('user') }), { required: f.show === 'required', bad: wrong('user') }),
    posted: (f) => field(t('field.posted'), dateInput(line.posted, (v) => set({ posted: v }, false), { id: id('posted') }), { required: f.show === 'required', bad: wrong('posted') }),
    note: (f) => field(t('field.note'), h('textarea', { id: id('note'), maxlength: 300, rows: 2, value: line.note ?? '', oninput: (e) => set({ note: e.target.value }, false) }), { wide: true, required: f.show === 'required', bad: wrong('note') }),
    claim: (f) => field(t('field.claim'), amountInput(line.claim_own ? line.claim : line.amount, currency, (n) => { set({ claim: n ?? line.amount, claim_own: n !== null && n !== line.amount }, false); countLines() }, { id: id('claim') }), { required: f.show === 'required', bad: wrong('claim') }),
    nondeduct: () => h('label', { class: 'tick end' }, h('input', { type: 'checkbox', id: id('nondeduct'), checked: line.nondeduct, onchange: (e) => { set({ nondeduct: e.target.checked }, false); countLines() } }), t('field.nondeduct')),
  }
  // The amount stands beside its tax, after the first field, so that purpose and project make the first row.
  const [head, ...rest] = fieldsOf(line).map((f) => draw[f.key](f))
  return h('div', { class: 'fields' },
    h('div', {}, field(t('field.purpose'), select(line.purpose, [['', t('field.choose')], ...purposeOptions()], (v) => set({ purpose: v ? Number(v) : null }), { id: id('purpose') }), { required: true, bad: wrong('purpose') }), offer('purpose')),
    head,
    many && field(t('field.money'), amountInput(line.amount, currency, (n) => { set({ amount: n }, false); countLines() }, { id: id('amount'), disabled: isFrozen() }), { required: true, bad: wrong('amount') }),
    many && h('div', { class: 'field' }, h('span', {}, t('field.vat')), h('p', { class: 'fixed num', 'data-vat': line.k }, line.vat == null ? t('field.none') : moneyText(line.vat, currency))),
    rest)
}
/** A field for an amount. `on` gets a whole number, null when it is empty, NaN when it is no amount. */
const amountInput = (value, currency, on, props) => h('input', { class: 'num', inputmode: 'decimal', autocomplete: 'off', value: value == null || Number.isNaN(value) ? '' : moneyNumber(value, currency), oninput: (e) => on(amountOf(e.target.value, currency)), onblur: (e) => { const n = amountOf(e.target.value, currency); if (n) e.target.value = moneyNumber(n, currency) }, ...props })

/** The sums come from the server. They are put in place without drawing the fields the person is in. */
let countTimer
function countLines() {
  clearTimeout(countTimer)
  if (DETAIL.lines.length < 2) return
  const { id, lines } = DETAIL
  countTimer = setTimeout(async () => {
    try {
      const count = await call('card.count', { id, splits: lines.map((l) => ({ amount: l.amount || 0, nondeduct: !!l.nondeduct, claim: l.claim_own ? l.claim || 0 : l.amount || 0 })) })
      if (DETAIL.id !== id || DETAIL.lines !== lines || count.splits.length !== lines.length) return
      DETAIL.count = count
      const { currency } = DETAIL.card
      lines.forEach((l, i) => {
        l.vat = count.splits[i].vat
        const show = (what, text) => { const el = document.querySelector(`#detail [data-${what}="${l.k}"]`); if (el) el.textContent = text }
        show('sum', moneyText(l.amount || 0, currency))
        show('vat', l.vat == null ? t('field.none') : moneyText(l.vat, currency))
        const claim = byId('f-claim' + (i ? '-' + (i + 1) : ''))
        if (claim && !l.claim_own && claim !== document.activeElement) claim.value = l.amount ? moneyNumber(l.amount, currency) : ''
      })
      if (byId('tally')) put('tally', tally())
    } catch (e) { console.error(e) }
  }, 150)
}
function tally() {
  const { card, count } = DETAIL, { sum, left, diff } = count ?? { sum: card.sum, left: card.left, diff: card.diff }
  const [name, value] = diff ? ['off', moneyText(diff, card.currency)] : ['fit', t('detail.fits')]
  return [h('span', {}, t('detail.sum')), h('b', {}, moneyText(sum, card.currency)), h('span', { class: 'dim' }, t('detail.left')), h('span', {}, moneyText(left, card.currency)), h('span', { class: name }, t('detail.diff')), h('span', { class: name, id: 'diff' }, value)]
}
const newLine = (like, change) => ({ ...like, id: undefined, k: ++lineKey, state: 'open', claim: null, claim_own: false, supply: null, vat: null, ...change })
function putLines(lines) {
  DETAIL.lines = lines
  DETAIL.people = null
  countLines()
  drawDetailNow()
}
/** The first line keeps what is left over, as the server does with people. */
function splitInTwo() {
  const [line] = DETAIL.lines, { left } = DETAIL.card, half = Math.floor(left / 2)
  if (left < 2) return say(t('bad.too_small'))
  putLines([{ ...line, amount: left - half, claim: null, claim_own: false }, newLine(line, { amount: half, project: null, note: '' })])
}
function addLine() {
  const rest = DETAIL.card.left - DETAIL.lines.reduce((n, l) => n + (l.amount || 0), 0)
  putLines([...DETAIL.lines, newLine(DETAIL.lines[0], { amount: rest > 0 ? rest : null, project: null, note: '' })])
}
const joinLines = () => putLines([{ ...DETAIL.lines[0], amount: DETAIL.card.left, claim: null, claim_own: false }])
async function fillLast(line) {
  if (!line.purpose) { byId('f-purpose' + (line === DETAIL.lines[0] ? '' : '-' + (DETAIL.lines.indexOf(line) + 1)))?.focus(); return say(t('why.no_purpose')) }
  try {
    const { found } = await call('card.last', { id: DETAIL.id, purpose: line.purpose })
    if (!found) return say(t('detail.last_none'))
    const open = S.projects.some((p) => p.id === found.project && p.open)
    Object.assign(line, { user: found.user, user_ref: found.user_ref, note: found.note, ...(open && { project: found.project }) })
    drawDetailNow()
  } catch (e) { sayError(e) }
}

// ---------- by people ----------
function splitByPeople() {
  const { user, user_ref } = DETAIL.lines[0]
  DETAIL.people = { names: [{ k: ++lineKey, name: user ?? '', ref: user_ref ?? '' }, { k: ++lineKey, name: '', ref: '' }], count: null, bad: null }
  countPeople()
  drawDetailNow()
  byId('person-2')?.focus()
}
function peoplePane(card) {
  const { people } = DETAIL, { names, count, bad } = people
  const change = (work) => { work(); countPeople(); drawDetailNow() }
  return h('div', { class: 'people', id: 'people' }, h('h3', {}, t('detail.split_people')),
    names.map((p, i) => h('div', { class: 'person-line', 'data-id': 'person-' + p.k },
      personInput(p.name, ({ name, ref }) => Object.assign(p, { name, ref }), { day: card.day, id: 'person-' + (i + 1) }), h('b', { class: 'num' }, count?.splits[i] ? moneyText(count.splits[i].amount, card.currency) : ''),
      iconBtn('x', `${t('detail.drop_line')} ${i + 1}`, () => change(() => names.splice(i, 1)), { disabled: names.length <= 2, title: names.length <= 2 ? t('bad.lines') : t('detail.drop_line') }))),
    bad && h('p', { class: 'hint bad', role: 'alert' }, t(bad)),
    h('div', { class: 'acts' }, names.length < 20 && btn([icon('plus', 12), t('detail.add_person')], () => { change(() => names.push({ k: ++lineKey, name: '', ref: '' })); byId('person-' + names.length)?.focus() }, 'small', { id: 'person-add' })),
    h('div', { class: 'acts' }, btn(t('act.apply'), applyPeople, 'main', { id: 'people-apply', disabled: !count }), btn(t('act.cancel'), () => { DETAIL.people = null; drawDetailNow() }, '', { id: 'people-cancel', style: 'min-height:36px' })))
}
async function countPeople() {
  const { id, people } = DETAIL, n = people.names.length
  people.count = null
  try {
    const count = await call('card.count', { id, people: people.names.map((p) => p.name) })
    if (n !== people.names.length) return
    Object.assign(people, { count, bad: null })
  } catch (e) { people.bad = badKey(e) === 'too_small' ? 'detail.too_small' : null; if (!people.bad) sayError(e) }
  if (DETAIL.people === people) drawDetailNow()
}
function applyPeople() {
  const { names, count } = DETAIL.people, [line] = DETAIL.lines
  putLines(names.map((p, i) => ({ ...(i ? newLine(line) : line), user: p.name.trim(), user_ref: p.ref, amount: count.splits[i].amount, supply: count.splits[i].supply, vat: count.splits[i].vat, claim: null, claim_own: false })))
  shutOthers()
  drawDetailNow()
}

// ---------- saving ----------
const badKey = (e) => /bad\.([a-z_]+)/.exec(String(e?.message ?? e))?.[1]
const BAD_IN_LINE = { claim: 'claim', line_amount: 'amount', note: 'note', project_closed: 'project', day: 'posted' }
function checkLines() {
  const bad = {}
  DETAIL.lines.forEach((l, i) => {
    if (l.state !== 'open') return
    if (DETAIL.lines.length > 1 && !(l.amount >= 1)) bad[i + '.amount'] = 'bad.line_amount'
    else if (l.claim_own && !(l.claim >= 0)) bad[i + '.claim'] = 'bad.amount'
    else if (l.claim_own && l.claim > l.amount) bad[i + '.claim'] = 'bad.claim'
  })
  return bad
}
function showBad(bad) {
  DETAIL.bad = bad
  for (const at of Object.keys(bad)) DETAIL.shut.delete(DETAIL.lines[parseInt(at)].k)
  drawDetailNow()
  document.querySelector('#detail [aria-invalid="true"]')?.focus()
}
/** Sends only the lines, since they are all this side of the card holds. True when they are saved. */
async function saveCard({ force = false } = {}) {
  if (DETAIL.gone || U.running) return false
  if (DETAIL.people) { say(t('detail.people_first')); return false }
  if (!isWritten()) { say(t('error.nothing')); return true }
  const bad = checkLines()
  if (Object.keys(bad).length) { showBad(bad); return false }
  const { id, base } = DETAIL
  const splits = DETAIL.lines.map(({ k, supply, vat, state, ...l }) => ({ ...l, claim: l.claim_own ? l.claim : l.amount }))
  let wrong = null
  const out = await run(async () => {
    try {
      const got = await call('card.save', { id, base: { splits: base }, set: { splits }, force })
      if (got.conflict) DETAIL.conflict = oneByOne(got.conflict)
      else freshCard(got.card)
      return got
    } catch (e) {
      wrong = badKey(e)
      if (!BAD_IN_LINE[wrong] || DETAIL.lines.length > 1) throw e
    }
  })
  if (BAD_IN_LINE[wrong] && DETAIL.lines.length === 1) showBad({ ['0.' + BAD_IN_LINE[wrong]]: 'bad.' + wrong })
  if (!out || out.conflict) { byId('detail-write')?.scrollTo(0, 0); return false }
  say(t(out.lowered ? 'detail.claim_lowered' : 'act.saved'), { act: undoAct(out.undo) })
  return true
}
/** The neighbor is known before saving: a saved card may leave the list it came from. */
async function saveAndNext() {
  if (!isWritten() || await saveCard()) stepCard(1)
}
/** Lines are saved as one thing. When there is one line, the person is told which of its fields is another now. */
function oneByOne(conflict) {
  return conflict.flatMap((c) => {
    if (c.field !== 'splits' || c.was?.length !== 1 || c.now?.length !== 1) return [c]
    const [was, now] = [c.was[0], c.now[0]], other = ['purpose', 'amount', ...FIELDS].filter((k) => JSON.stringify(was[k] ?? null) !== JSON.stringify(now[k] ?? null))
    return other.length ? other.map((field) => ({ field, was: was[field], now: now[field] })) : [c]
  })
}
const linesText = (lines) => lines.map((l) => ['purpose', 'project', 'user', 'posted', 'note', 'amount'].filter((k) => l[k]).map((k) => valueText(k, l[k], DETAIL.card.currency)).join(' · ')).join('\n')
/** A value of a card or a line as a person writes it. */
function valueText(key, v, currency) {
  if (key === 'splits') return linesText(v ?? []).replaceAll('\n', ', ')
  if (key === 'nondeduct') return t(v ? 'field.nondeduct' : 'field.deduct')
  if (key === 'abroad') return t(v ? 'field.away' : 'field.home')
  if (v == null || v === '') return t('field.none')
  if (key === 'purpose') return S.purposes.find((p) => p.id === v)?.name ?? t('field.none')
  if (key === 'project') return S.projects.find((p) => p.id === v)?.name ?? t('field.none')
  if (['amount', 'claim', 'supply', 'vat'].includes(key)) return moneyText(v, currency)
  if (['day', 'posted'].includes(key)) return dayText(v)
  if (['kind', 'status'].includes(key)) return t(`${key}.${v}`)
  return String(v)
}

// ---------- a refund and its first payment ----------
function refundPane(card) {
  const o = card.original_card
  return h('div', { class: 'refund' }, h('p', { class: 'dim' }, t('detail.refund_locked')),
    o ? [h('h3', {}, t('field.original')), h('ul', { class: 'rows' }, h('li', {}, originalLine(o), btn(t('act.open_card'), () => openCard(o.id), 'small', { id: 'original-open' }), btn(t('detail.unlink_original'), () => linkOriginal(null), 'small', { id: 'original-unlink' })))]
      : [h('h3', {}, t('detail.link_original')), h('span', { class: 'find' }, icon('find'), h('input', { type: 'search', id: 'original-find', placeholder: t('cards.find'), 'aria-label': t('cards.find'), value: DETAIL.originals?.text ?? '', oninput: (e) => findOriginals(e.target.value) })), h('div', { id: 'originals' }, originalRows())])
}
const originalLine = (o) => h('span', { class: 'grow' }, h('b', { class: 'cut' }, o.shop), h('span', { class: 'dim num' }, [dayTime(o.day, o.time, 'full'), moneyText(o.amount, o.currency ?? DETAIL.card.currency), o.left !== o.amount && `${t('field.left')} ${moneyText(o.left, o.currency ?? DETAIL.card.currency)}`].filter(Boolean).join(' · ')))
function originalRows() {
  const cards = DETAIL.originals?.cards
  if (!cards) return spin()
  if (!cards.length) return h('p', { class: 'hint' }, t(DETAIL.originals.text ? 'cards.no_match' : 'detail.original_none'))
  return h('ul', { class: 'rows' }, cards.map((o) => h('li', { 'data-id': o.id }, originalLine(o), btn(t('inbox.link'), () => linkOriginal(o.id), 'small', { 'aria-label': `${t('inbox.link')}: ${o.shop} ${moneyText(o.amount, o.currency)}` }))))
}
let originalTimer
function findOriginals(text = '') {
  const { id } = DETAIL
  DETAIL.originals = { text, cards: DETAIL.originals?.cards ?? null }
  clearTimeout(originalTimer)
  originalTimer = setTimeout(async () => {
    try {
      const { cards } = await call('originals', { id, text: text.trim() || undefined })
      if (DETAIL.id !== id || DETAIL.originals?.text !== text) return
      DETAIL.originals.cards = cards
      if (byId('originals')) put('originals', originalRows())
    } catch (e) { sayError(e) }
  }, text ? 200 : 0)
}
async function linkOriginal(original) {
  const out = await run(() => call('card.link', { id: DETAIL.id, original }))
  if (!out) return
  if (!original) findOriginals()
  say(out.moved ? t('cards.moved', { n: 2 }) : t('act.saved'), { act: undoAct(out.undo) })
}

// ---------- the card's own values ----------
function slip(card) {
  const c = card.currency, line = (name, value, cls) => value != null && value !== '' && [h('dt', { class: cls }, name), h('dd', { class: cls }, value)]
  return h('div', { class: 'slip', id: 'slip' },
    h('div', { class: 'slip-top' }, h('span', { class: 'dim num grow' }, dayTime(card.day, card.time ?? t('field.no_time'), 'long')), !isFrozen() && !DETAIL.gone && h('button', { class: 'link', type: 'button', id: 'facts-edit', 'aria-label': t('detail.edit_facts'), onclick: editFacts }, t('act.edit'))),
    h('div', { class: 'shopname' }, card.shop), h('div', { class: 'big' + (card.amount < 0 ? ' minus' : '') }, moneyText(card.amount, c)),
    h('dl', {}, line(t('field.card'), [card.issuer, card.last].filter(Boolean).join(' ')), card.kind !== 'corp' && line(t('field.kind'), t('kind.' + card.kind)), line(t('field.approval'), card.approval),
      card.status === 'canceled' && line(t('field.status'), t('status.canceled')), card.abroad && line(t('field.abroad'), t('field.away')),
      line(t('field.supply'), card.supply != null && moneyText(card.supply, c)), line(t('field.vat'), card.vat != null && moneyText(card.vat, c)),
      line(t('field.biz_number'), card.biz_number), line(t('field.tax_type'), card.tax_type), line(t('field.trade'), card.trade),
      card.refunds.map((r) => line(h('button', { class: 'link', type: 'button', title: t('act.open_card'), onclick: () => openCard(r.id) }, `${t('field.refund')} ${dayText(r.day, 'short')}`), moneyText(r.amount, c), 'minus')),
      card.refunds.length > 0 && line(t('field.left'), moneyText(card.left, c), 'left')))
}
const usualCurrency = () => S.filters.currencies[0] ?? { ko: 'KRW', ja: 'JPY', 'zh-Hans': 'CNY', 'pt-BR': 'BRL', en: 'USD' }[lang] ?? 'EUR'
const FACTS = ['kind', 'day', 'time', 'shop', 'issuer', 'number', 'approval', 'amount', 'currency', 'supply', 'vat', 'status', 'abroad', 'biz_number', 'tax_type', 'trade']
const MONEY_FACTS = ['amount', 'supply', 'vat']
const newFacts = () => ({ kind: 'corp', day: S.today, time: '', shop: '', issuer: '', number: '', approval: '', amount: '', currency: usualCurrency(), supply: '', vat: '', status: 'approved', abroad: false, biz_number: '', tax_type: '', trade: '' })
/** What the fields hold: texts, as the person sees them. */
const factsOf = (card) => Object.fromEntries(FACTS.map((k) => [k, MONEY_FACTS.includes(k) ? (card[k] == null ? '' : moneyNumber(card[k], card.currency)) : card[k] ?? '']))
function readFacts(v) {
  const values = {}, bad = {}
  for (const k of FACTS) {
    values[k] = typeof v[k] === 'string' ? v[k].trim() : v[k]
    if (MONEY_FACTS.includes(k)) { values[k] = amountOf(v[k], v.currency); if (Number.isNaN(values[k])) bad[k] = 'bad.amount' }
  }
  values.time ||= null
  if (!values.shop) bad.shop = 'bad.shop'
  if (!values.day) bad.day = 'bad.day'
  if (!values.amount) bad.amount = 'bad.amount'
  return { values, bad }
}
const BAD_FACT = { shop: 'shop', day: 'day', future: 'day', time: 'time', amount: 'amount', currency: 'currency', sum: 'vat' }
function factsForm(v, bad) {
  const text = (key, props = {}) => h('input', { id: 'fact-' + key, value: v[key] ?? '', maxlength: 100, autocomplete: 'off', oninput: (e) => { v[key] = e.target.value }, ...props })
  const pickIt = (key, options, read = (x) => x) => select(v[key], options, (x) => { v[key] = read(x) }, { id: 'fact-' + key })
  const one = (key, control, more = {}) => field(t('field.' + key), control, { bad: bad[key], ...more })
  const currencies = [...new Set([v.currency, ...S.filters.currencies, 'KRW', 'USD', 'JPY', 'EUR', 'CNY', 'GBP', 'BRL', 'TWD', 'HKD', 'SGD', 'THB', 'VND', 'AUD', 'CAD'])].map((c) => [c, c])
  return h('div', { class: 'fields three' },
    one('day', dateInput(v.day, (x) => { v.day = x ?? '' }, { id: 'fact-day', max: S.today }), { required: true }), one('time', text('time', { type: 'time' })), one('kind', pickIt('kind', ['corp', 'personal', 'other'].map((k) => [k, t('kind.' + k)]))),
    one('shop', text('shop'), { required: true, wide: true }),
    one('amount', text('amount', { inputmode: 'decimal', class: 'num' }), { required: true }), one('currency', pickIt('currency', currencies)), one('approval', text('approval', { maxlength: 30, class: 'num' })),
    one('supply', text('supply', { inputmode: 'decimal', class: 'num' })), one('vat', text('vat', { inputmode: 'decimal', class: 'num' })), one('status', pickIt('status', ['approved', 'purchased', 'canceled'].map((k) => [k, t('status.' + k)]))),
    one('issuer', text('issuer', { maxlength: 30 })), one('number', text('number', { maxlength: 30, class: 'num' })), one('abroad', pickIt('abroad', [['false', t('field.home')], ['true', t('field.away')]], (x) => x === 'true')),
    one('biz_number', text('biz_number', { maxlength: 30 })), one('tax_type', text('tax_type', { maxlength: 30 })), one('trade', text('trade', { maxlength: 60 })))
}
function editFacts() {
  const card = DETAIL.card, old = factsOf(card), v = { ...old }
  let bad = {}, conflict = null
  const changed = () => FACTS.filter((k) => v[k] !== old[k] || (k === 'currency' ? false : MONEY_FACTS.includes(k) && v.currency !== old.currency && v[k] !== ''))
  const win = dialog('facts', { title: t('detail.edit_facts'), width: 640,
    body: () => [conflict && conflictBox(conflict, (key, x) => valueText(key, x, card.currency), { keep: () => save(true), take: () => win.close(true) }), factsForm(v, bad)],
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close(), '', { style: 'min-height:36px' }), btn(t('act.save'), () => save(), 'main', { id: 'facts-save' })],
    canClose: async () => {
      if (!changed().length) return true
      const answer = await askLeave()
      if (answer === 'save') save()
      return answer === 'drop'
    } })
  async function save(force = false) {
    const keys = changed(), read = readFacts(v)
    bad = read.bad
    if (Object.keys(bad).length) return showWrong()
    if (!keys.length) return win.close(true)
    const out = await run(async () => {
      try { return await call('card.save', { id: card.id, base: Object.fromEntries(keys.map((k) => [k, card[k] ?? null])), set: Object.fromEntries(keys.map((k) => [k, read.values[k]])), force }) } catch (e) {
        const key = badKey(e)
        if (!BAD_FACT[key]) throw e
        bad = { [BAD_FACT[key]]: 'bad.' + key }
      }
    })
    if (Object.keys(bad).length) return showWrong()
    if (!out) return
    if (out.conflict) { ({ conflict } = out); return win.draw() }
    win.close(true)
    say(t(out.lowered ? 'detail.claim_lowered' : 'act.saved'), { act: undoAct(out.undo) })
  }
  function showWrong() { win.draw(); win.box.querySelector('[aria-invalid="true"]')?.focus() }
}

// ---------- the proofs ----------
const missingKind = () => DETAIL.card.needs.find((k) => !DETAIL.card.files.some((f) => f.kind === k)) ?? DETAIL.card.needs[0]
function proofsPane(card) {
  const locked = isFrozen() || DETAIL.gone, files = PROOFS.flatMap((k) => card.files.filter((f) => f.kind === k))
  const kinds = PROOFS.filter((k) => card.needs.includes(k) || files.some((f) => f.kind === k))
  const slot = (kind, text, cls) => h('button', { class: 'slot ' + cls, type: 'button', id: 'proof-' + (kind ?? 'more'), 'aria-haspopup': 'true', 'aria-expanded': false, onclick: (e) => kind ? proofMenu(e.currentTarget, kind) : kindMenu(e.currentTarget) }, text)
  return h('div', { class: 'kinds', id: 'proofs-of-card' }, kinds.map((kind) => {
    const mine = files.filter((f) => f.kind === kind)
    const box = h('div', { 'data-kind': kind }, h('h3', {}, icon(kind, 14), t('proof.' + kind), mine.length === 0 && h('span', { class: 'req' }, t('field.required'))),
      mine.length ? h('div', { class: 'shots' }, mine.map((f) => shot(f, files))) : locked ? h('p', { class: 'hint' }, t('proof.need', { proof: t('proof.' + kind) })) : slot(kind, [icon('plus'), t('detail.put', { proof: t('proof.' + kind) })], 'need'))
    return locked ? box : dropOn(box, (list) => addProofs(kind, (to) => takeFiles(list, to)))
  }), !locked && slot(null, t('detail.put_other'), 'low'))
}
function shot(f, files) {
  const name = f.name || f.doc_number, busy = f.reading === 'waiting' || f.reading === 'reading'
  return h('button', { class: 'shot', type: 'button', 'data-id': 'file-' + f.id, 'aria-label': `${t('viewer.title')}: ${name}`, title: name, onclick: () => viewer(files, files.indexOf(f), { unlink: isFrozen() ? null : unlinkFile }) }, picture(f), busy && h('span', { class: 'busy' }, spin(), t('inbox.' + f.reading)))
}
const kindMenu = (anchor) => menu(anchor, PROOFS.map((kind) => ({ text: t('detail.put', { proof: t('proof.' + kind) }), icon: kind, act: () => proofMenu(anchor, kind), props: { id: 'put-' + kind } })), { id: 'kind-menu' })
const proofMenu = (anchor, kind) => menu(anchor, [
  { text: t('detail.by_file'), icon: 'plus', act: () => pickFiles(PROOF_FILES, (files) => addProofs(kind, (to) => takeFiles(files, to))), props: { id: 'put-file' } },
  { text: t('detail.by_number'), icon: 'edit', act: () => putNumber(kind), props: { id: 'put-number' } },
  { text: t('detail.from_inbox'), icon: 'tray', act: () => pickFromInbox(kind), props: { id: 'put-inbox' } },
], { id: 'proof-menu' })
/** What is added is read at once, so the person hears first what goes out. */
async function addProofs(kind, take) {
  const { id: card } = DETAIL
  if (isFrozen()) return say(t('error.locked'))
  if (S.reader !== 'missing' && !await tellOnce()) return
  const out = await run(() => take({ card, kind }))
  if (out) say(t('act.saved'), { act: undoAct(out.undo) })
}
function dropOnDetail(items, m) {
  const kind = m?.x == null ? null : document.elementFromPoint(m.x, m.y)?.closest('[data-kind]')?.dataset.kind
  addProofs(kind ?? missingKind(), (to) => call('files.take', { items, ...to }))
}
async function unlinkFile(f) {
  const { id: card } = DETAIL
  const out = await run(() => call('file.unlink', { file: f.id, card }))
  if (out) say(t('viewer.unlinked'), { act: undoAct(out.undo) })
}
function putNumber(kind) {
  const { id: card } = DETAIL
  let number = '', state = 'waiting', bad = null
  const win = dialog('doc', { title: t('detail.put', { proof: t('proof.' + kind) }), width: 420,
    body: () => h('div', { class: 'fields' }, field(t('doc.number'), h('input', { id: 'doc-number', maxlength: 60, value: number, oninput: (e) => { number = e.target.value } }), { required: true, bad }), field(t('doc.state'), select(state, ['waiting', 'going', 'done'].map((s) => [s, t('doc.' + s)]), (v) => { state = v }, { id: 'doc-state' }))),
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close(), '', { style: 'min-height:36px' }), btn(t('act.save'), save, 'main', { id: 'doc-save' })] })
  async function save() {
    if (!number.trim()) { bad = 'bad.doc_number'; win.draw(); return byId('doc-number').focus() }
    const out = await run(() => call('file.doc', { card, kind, doc_number: number.trim(), doc_state: state }))
    if (!out) return
    win.close()
    say(out.there && out.kept !== state ? t('doc.kept', { state: t(out.kept ? 'doc.' + out.kept : 'field.none') }) : t('act.saved'), { act: undoAct(out.undo) })
  }
}
async function pickFromInbox(kind) {
  const { id: card } = DETAIL
  let files
  try { ({ files } = await call('inbox')) } catch (e) { return sayError(e) }
  const about = (f) => [f.shop, dayText(f.day), f.amount != null && moneyText(f.amount, f.currency ?? DETAIL.card.currency)].filter(Boolean).join(' · ')
  const thumbOf = (f) => picture(f, { cls: 'thumb' })
  const win = dialog('from-inbox', { title: t('detail.from_inbox'), width: 480, body: () => files.length
    ? h('div', { class: 'rows' }, files.map((f) => h('button', { type: 'button', 'data-id': f.id, onclick: () => link(f) }, thumbOf(f), h('span', { class: 'grow' }, h('b', { class: 'cut' }, f.name || f.doc_number), h('span', { class: 'dim num' }, about(f) || t('inbox.not_read'))))))
    : nothing(t('detail.inbox_empty')) })
  async function link(f) {
    win.close()
    const out = await run(async () => {
      if (f.kind !== kind) await call('file.save', { id: f.id, base: { kind: f.kind }, set: { kind } })
      return call('files.link', { links: [{ file: f.id, card }] })
    })
    if (out) sayDone(t('inbox.linked', { n: out.n }), out)
  }
}

// ---------- the keyboard ----------
function detailKey(e) {
  if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') { e.preventDefault(); if (!isClosed()) saveCard() }
  else if (e.key === 'Escape') { e.preventDefault(); closeCard() }
  else if (e.altKey && !isTypedIn(e.target) && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); stepCard(e.key === 'ArrowLeft' ? -1 : 1) }
}

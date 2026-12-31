// Where one amount comes from, and changing its hours or its amount in the same place.
/** `at` what is shown, `trail` what was shown before it. The fields stay the same ones while the window is drawn again. */
const Bas = { d: null, month: '', at: null, data: null, trail: [], turn: 0, value: null, amount: null, why: null, own: false, bad: null }
const SUMS = ['net', 'pay', 'deduct', 'taxable']

async function openBasis(staff, item) {
  Object.assign(Bas, { trail: [], month: S.ledger.month })
  if (!await aimBasis(staff, item) || S.ledger?.month !== Bas.month) return
  Bas.d = openDialog({ id: 'basis', title: () => `${Bas.data.who} · ${Bas.data.name}`, month: Bas.month, side: true, make: makeBasis, guard: basisDirty, place: basisPlace, turn: basisTurn, onclose: () => { Bas.d = null; Bas.turn++ } })
  follow(Bas.d, freshBasis)
  basisFirst()
}
/** Every amount gone through to this one, so its own way back is the app's as well. */
const basisPlace = () => [...Bas.trail, Bas.at].map((x) => `amount-${x.staff}-${x.item}`)
async function basisTurn(parts) {
  const to = Bas.trail.at(-1)
  if (!to || parts.join() !== basisPlace().slice(0, -1).join()) return false
  await moveBasis(to.staff, to.item, true)
  return true
}
const askBasis = (at) => call('basis', { month: Bas.month, staff: at.staff, item: at.item })
async function aimBasis(staff, item) {
  const mine = ++Bas.turn, at = { staff, item }
  try {
    const data = await askBasis(at)
    if (mine !== Bas.turn) return false
    Object.assign(Bas, { at, data, bad: null, own: !!data.set })
    basisFields()
    return true
  } catch (e) { sayError(e); return false }
}
const basisFirst = () => (byId('basis').querySelector('[data-first]') ?? byId('basis')).focus({ preventScroll: true })
/** To another amount in the same window. */
async function moveBasis(staff, item, back = false) {
  if (basisDirty() && !await confirmAsk(t('leave.title'), t('leave.body'), t('leave.ok'), true)) return
  const from = Bas.at
  if (!await aimBasis(staff, item)) return
  back ? Bas.trail.pop() : Bas.trail.push(from)
  mark()
  Bas.d.draw()
  basisFirst()
}
async function freshBasis() {
  const mine = ++Bas.turn, { who, name, closed } = Bas.data
  if (!lineOf(Bas.at.staff)) return overFor(Bas.d, 'gone.person', { name: who })
  let data
  try { data = await askBasis(Bas.at) } catch (e) {
    if (mine !== Bas.turn || !Bas.d) return
    return isGone(e) ? overFor(Bas.d, 'gone.item', { name }) : say(t('error.behind'), { error: true, ms: 6000 })
  }
  if (mine !== Bas.turn || !Bas.d) return
  if (data.closed && !closed && basisDirty()) sayGone('gone.closed', { month: monthText(Bas.month) })
  Bas.data = data
  if (basisFields(true)) sayBoth()
  if (data.set) Bas.own = true
  Bas.d.draw(true)
}

const enteredKind = (b) => ['hours', 'days', 'once'].includes(b.kind)
const shownValue = (b) => b.value == null ? '' : b.kind === 'once' ? comma(b.value) : decimal(b.value)
/** `keep`: what was typed stays, and the rest goes with what is saved now. True when both changed the same one. */
function basisFields(keep = false) {
  let both = false
  const b = Bas.data, key = JSON.stringify([Bas.at, b.closed])
  if (Bas.key !== key) {
    const box = (id, first, save, cls = 'num') => h('input', { type: 'text', id, autocomplete: 'off', class: cls, inputmode: cls ? 'decimal' : null, 'data-first': first, onkeydown: onEnter(save) })
    Object.assign(Bas, { key, value: box('basis-value', enteredKind(b), saveValue), amount: box('basis-amount', !enteredKind(b), saveAmount), why: box('basis-why', false, saveAmount, '') })
    Bas.why.maxLength = 100
  }
  for (const [el, v] of [[Bas.value, shownValue(b)], [Bas.amount, b.set ? comma(b.set.amount) : ''], [Bas.why, b.set?.why ?? '']]) {
    const typed = keep && el.value.trim() !== el.defaultValue
    if (typed) both ||= el.defaultValue !== v && el.value.trim() !== v
    if (el.defaultValue !== v) el.defaultValue = v
    if (typed) continue
    if (el.value !== v) el.value = v
    el.removeAttribute('aria-invalid')
  }
  return both
}
const basisDirty = () => !!Bas.d && [Bas.value, Bas.amount, Bas.why].some((el) => el?.isConnected && el.value.trim() !== el.defaultValue)

/** Saves what is in `els`, and the window stays with the new amount in it. */
function saveBasis(method, args, ...els) {
  return once('basis', async () => {
    const { month, at: { staff, item } } = Bas, netNow = () => S.ledger?.month === month ? lineOf(staff)?.net : null, was = netNow()
    try {
      await call(method, { month, staff, item, ...args })
      for (const x of els) x.defaultValue = x.value.trim()
      Bas.bad = null
      await load()
      const now = netNow()
      if (was !== now && now != null) say(t('basis.saved', { from: won(was), to: won(now) }))
    } catch (e) { basisBad(els[0], failText(e)) }
  })
}
function basisBad(el, text) {
  Bas.bad = { id: el.id, text }
  Bas.d?.draw()
  el.setAttribute('aria-invalid', 'true')
  el.focus()
}
function saveValue() {
  const b = Bas.data, n = b.kind === 'once' ? readMoney(Bas.value.value) : readHours(Bas.value.value)
  return Number.isNaN(n) ? basisBad(Bas.value, t('bad.number_only')) : saveBasis('record.set', { value: n }, Bas.value)
}
function saveAmount() {
  const n = readMoney(Bas.amount.value)
  return n == null || Number.isNaN(n) ? basisBad(Bas.amount, t('bad.number_only')) : saveBasis('amount.set', { amount: n, why: Bas.why.value }, Bas.amount, Bas.why)
}

function makeBasis() {
  const b = Bas.data, x = lineOf(Bas.at.staff), sum = SUMS.includes(Bas.at.item), part = !sum && x?.cells[Bas.at.item]?.part && !b.set
  const bad = (el) => Bas.bad?.id === el.id ? Bas.bad.text : null
  const last = b.prev && (b.prev.amount == null ? t('basis.prev_none', { month: monthText(b.prev.month) }) : t('basis.prev', { month: monthText(b.prev.month), won: won(b.prev.amount) }))
  const diff = b.prev?.amount != null ? b.amount - b.prev.amount : 0
  return { body: [
    Bas.trail.length > 0 && btn([svg('left', 15), t('basis.back')], () => { const to = Bas.trail.at(-1); moveBasis(to.staff, to.item, true) }, 'quiet small', { 'data-key': 'basis-back' }),
    h('p', { class: 'big num' }, won(b.amount), b.set && tag(t('ledger.set'), 'warn'), part && tag(t('ledger.part', { n: x.days?.[0] ?? 0, of: x.days?.[1] ?? 0 }))),
    last && h('p', { class: 'hint num' }, last, diff ? ` (${signed(diff)})` : ''),
    b.set && h('p', { class: 'set-line' }, h('span', { class: 'num' }, t('basis.calc', { won: won(b.calc) })), b.set.why && h('span', { class: 'said-text' }, b.set.why), !b.closed && btn(t('basis.reset'), () => { Bas.amount.value = Bas.why.value = ''; Bas.own = false; saveBasis('amount.set', { amount: null }, Bas.amount, Bas.why) }, 'small', { id: 'basis-reset' })),
    (b.formula || b.steps?.length > 0) && h('section', {}, h('h3', {}, t('basis.how')), b.formula && h('p', { class: 'formula num' }, b.formula), b.steps?.map((s) => h('p', { class: 'hint num' }, s)), b.free && h('p', { class: 'hint' }, b.free)),
    !b.formula && !sum && b.amount === 0 && !enteredKind(b) && h('p', { class: 'hint' }, t('basis.nothing')),
    b.from && h('section', {}, h('h3', {}, t('basis.from')), h('p', {}, b.from), b.quotes?.length > 0 && h('p', { class: 'quote' }, b.quotes.map((q) => h('q', {}, q))),
      !b.closed && !b.set && itemOf(Bas.at.item)?.in_terms && link(t('basis.terms'), () => openPerson(Bas.at.staff), { 'data-key': 'basis-terms' })),
    sum && x && basisParts(x),
    !sum && !b.closed && enteredKind(b) && h('section', {}, h('div', { class: 'edit' }, field(t('basis.edit_' + b.kind), Bas.value, { bad: bad(Bas.value) }), btn(t('common.save'), saveValue, 'accent', { id: 'basis-save' })),
      b.kind === 'once' && b.side === 'pay' && h('p', { class: 'hint' }, t('basis.bonus')), b.set && h('p', { class: 'hint' }, t('basis.set_stays'))),
    !sum && !b.closed && b.kind !== 'once' && (enteredKind(b) && !Bas.own
      ? btn(t('basis.own'), () => { Bas.own = true; Bas.d.draw(); Bas.amount.focus() }, 'quiet small', { id: 'basis-own' })
      : h('section', {}, h('h3', {}, t('basis.own')), h('p', { class: 'hint' }, t('basis.own_hint')), field(t('basis.amount'), Bas.amount, { bad: bad(Bas.amount) }), field(t('basis.why'), Bas.why), btn(t('common.save'), saveAmount, enteredKind(b) ? '' : 'accent', { id: 'basis-amount-save' }))),
    b.closed && h('p', { class: 'note' }, t('basis.closed')),
  ] }
}
/** What a sum is made of. */
function basisParts(x) {
  const of = (side) => S.ledger.items.filter((i) => i.side === side && x.cells[i.id]?.amount)
  const one = (id, name, amount, cls = '') => h('li', { class: cls, 'data-id': id }, h('button', { type: 'button', 'data-key': 'part-' + id, onclick: () => moveBasis(x.staff, id) }, h('span', {}, name), h('span', { class: 'num' }, money(amount))))
  const sides = Bas.at.item === 'net' ? ['pay', 'deduct'] : [Bas.at.item === 'deduct' ? 'deduct' : 'pay']
  return sides.map((k) => h('section', {}, h('h3', {}, t('total.' + k)), h('ul', { class: 'parts' }, of(k).map((i) => one(i.id, i.name, x.cells[i.id].amount)), sides.length > 1 && h('li', { class: 'sum' }, h('span', {}, t('total.' + k)), h('span', { class: 'num' }, money(x[k]))))))
}

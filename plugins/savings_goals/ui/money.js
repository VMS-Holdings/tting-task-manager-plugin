// Panels that move money: splitting it over the goals, moving, spending, and taking it out.

/** How full a goal is now and how full it becomes. */
const twoTone = (before, after) => h('span', { class: 'track', 'aria-hidden': 'true' }, h('i', { class: 'next', style: `width:${Math.min(after, 100)}%` }), h('i', { style: `width:${Math.min(before, after, 100)}%` }))
const goalName = (g) => h('span', { class: 'who' }, svg(g.kind, 17), g.name)

/** `incoming`: begin at the money that came in. */
async function openSplit(incoming = false) {
  if (!await mayLeave()) return
  let plan = null, touchedFresh = false, waiting = false
  const rows = new Map(), list = h('div', { class: 'split' }), sums = h('dl', { class: 'sums' }), foot = h('p', { class: 'foot num', 'aria-live': 'polite' }), notice = h('p', { class: 'tell', role: 'status' })
  const hint = h('p', { class: 'hint' }, t('split.hint'))
  const fresh = amountBox({ id: 'fresh', label: t('split.fresh'), zero: true, change: () => { touchedFresh = true; notice.textContent = ''; ask() } })
  const hand = () => [...rows].filter(([, r]) => r.hand).map(([id, r]) => ({ id, amount: r.box.value ?? 0 }))
  const wrong = () => !!fresh.error || [...rows.values()].some((r) => r.box.error)
  const plain = () => call('split.plan', { fresh: fresh.value ?? 0, hand: hand() })
  const planLater = later(() => wrong() ? null : plain(), (p) => use(p))
  const ask = () => { waiting = true; planLater(); me.paint() }
  const rowOf = (g) => {
    const r = { hand: false, goal: g, pct: h('span', { class: 'sub num' }), track: h('span'), tell: h('span', { class: 'hint num' }) }
    r.box = amountBox({ label: t('split.amount_for', { name: g.name }), zero: true, change: () => { r.hand = true; notice.textContent = ''; ask() } })
    r.box.wrap.classList.add('bare')
    r.name = h('div', { class: 'what' })
    r.el = h('div', { class: 'srow', 'data-row': g.id, 'data-id': g.id }, r.name, r.box.wrap, h('div', { class: 'fill' }, r.track, r.pct), r.tell)
    return r
  }
  const use = (p) => {
    plan = p
    waiting = false
    for (const id of rows.keys()) if (!p.rows.some((x) => x.id === id)) { rows.get(id).el.remove(); rows.delete(id) }
    p.rows.forEach((x, n) => {
      if (!rows.has(x.id)) rows.set(x.id, rowOf(x))
      const r = rows.get(x.id)
      if (list.children[n] !== r.el) list.insertBefore(r.el, list.children[n] ?? null)
      r.name.replaceChildren(goalName(x))
      if (!r.hand && r.box.value !== x.amount) r.box.show(x.amount)
      if (!r.hand && r.box.control.value === '') r.box.show(x.amount)
      r.track.replaceChildren(twoTone(x.before, x.after))
      r.pct.textContent = t('split.percent', { before: percent(x.before), after: percent(x.after) })
      r.tell.textContent = x.over > 0 ? t('state.over', { amount: money(x.over) }) : x.missing > 0 ? t('split.missing', { amount: money(x.missing) }) : ''
    })
    hint.textContent = p.rows.length ? t('split.hint') : t('split.no_goals')
    refill.hidden = !p.rows.length
    sums.replaceChildren(stat('split.pool', money(p.pool)), stat('split.total', money(p.total), 'main'))
    foot.className = 'foot num' + (p.over > 0 ? ' bad' : '')
    foot.textContent = p.over > 0 ? t('split.over', { amount: money(p.over) }) : !p.total ? t('split.empty') : t('split.sum', { n: p.count, sum: money(p.sum), rest: money(p.rest) })
    me.label(t(!p.sum && p.fresh > 0 ? 'split.save_pool' : 'split.save'))
    me.paint()
  }
  const again = async (told) => {
    planLater.drop()
    const p = await plain()
    if (P !== me) return
    use(p)
    if (told) notice.textContent = t('split.recalc')
  }
  const refill = btn(t('split.refill'), () => { for (const r of rows.values()) { r.hand = false; r.box.fail(null); r.box.error = null } again().catch(sayError) }, 'quiet', { id: 'split-refill' })
  const me = openPanel({
    title: t('split.title'), body: [h('div', { class: 'two' }, fresh.wrap, sums), notice, hint, list, h('div', { class: 'grow' })], foot: [foot, refill], save: { id: 'split-save', text: 'split.save' },
    dirty: () => touchedFresh && fresh.control.value !== '' || [...rows.values()].some((r) => r.hand), leave: planLater.drop,
    ready: () => !!plan && !waiting && !wrong() && !plan.over && (plan.sum > 0 || plan.fresh > 0),
    refresh() { if (!wrong()) again(true).catch(sayError) },
    async submit() {
      const { token, sum, count } = plan, came = fresh.value ?? 0
      const r = await call('split.save', { token, fresh: came, rows: plan.rows.map(({ id, amount }) => ({ id, amount })) })
      if (r.stale) return again(true)
      U.next = false
      await savedPanel(sum ? t('split.saved', { n: r.count ?? count, sum: money(r.sum ?? sum) }) : t('split.saved_pool', { sum: money(came) }), r)
    },
  })
  try { await again() } catch (e) { sayError(e) }
  if (P === me && (incoming || !plan?.total)) fresh.focus()
}

async function openOut() {
  if (!await mayLeave()) return
  const amount = amountBox({ id: 'out-amount', label: t('out.amount'), change: () => me.paint() })
  const memo = textBox({ id: 'out-memo', label: t('out.memo'), max: 60 })
  const hint = h('p', { class: 'hint num' })
  const draw = () => { hint.textContent = t('out.hint', { amount: money(S.pool) }) }
  draw()
  const me = openPanel({
    title: t('out.title'), body: [hint, amount.wrap, memo.wrap], save: { id: 'out-save', text: 'out.save' }, first: amount, enter: true,
    dirty: () => !!(amount.control.value || memo.value), ready: () => !!amount.value, refresh: draw, refused: (e) => { amount.fail(faultText(e)); amount.focus(); load() },
    async submit() { await savedPanel(t('out.saved', { amount: money(amount.value) }), await call('money.out', { amount: amount.value, memo: memo.value.trim() })) },
  })
}

function openMove(g) {
  const place = (v) => v === 'pool' ? v : Number(v)
  const froms = () => [...(S.pool > 0 ? [['pool', t('move.pool')]] : []), ...S.goals.filter((x) => x.held > 0).map((x) => [String(x.id), x.name])]
  const tos = () => [['pool', t('move.pool')], ...S.goals.map((x) => [String(x.id), x.name])]
  const nameOf = (v) => v === 'pool' ? t('move.pool') : goalOf(Number(v))?.name ?? ''
  const start = { from: g.held > 0 ? String(g.id) : 'pool', to: g.held > 0 ? String(S.goals.find((x) => x.id !== g.id)?.id ?? 'pool') : String(g.id) }
  const sides = h('div', { class: 'two sides', 'aria-live': 'polite' })
  const redo = () => { to.fail(from.value === to.value ? t('error.same_place') : null); if (!amount.error) amount.fail(null); ask(); me.paint() }
  const from = choiceBox({ id: 'move-from', label: t('move.from'), value: start.from, options: froms(), change: redo })
  const to = choiceBox({ id: 'move-to', label: t('move.to'), value: start.to, options: tos(), change: redo })
  const amount = amountBox({ id: 'move-amount', label: t('move.amount'), change: redo })
  const ask = later(() => {
    if (from.value !== to.value && amount.value) return call('move.preview', { from: place(from.value), to: place(to.value), amount: amount.value })
    sides.replaceChildren()
    return null
  }, (r) => {
    if (r.bad) amount.fail(faultText({ message: r.bad }))
    const pair = (label, v) => v && h('div', { class: 'stat' }, h('dt', {}, t(label)), h('dd', { class: 'num' }, t('move.change', { before: money(v[0]), after: money(v[1]) })))
    const side = (v, s) => h('div', { class: 'side' }, h('h3', {}, nameOf(v)), h('dl', {}, pair('move.held', s.held), pair('move.need', s.need), pair('move.more', s.more)))
    sides.replaceChildren(...(r.bad ? [] : [side(from.value, r.from), side(to.value, r.to)]))
  })
  const me = openPanel({
    title: t('move.title'), body: [from.wrap, to.wrap, amount.wrap, sides], save: { id: 'move-save', text: 'move.save' }, first: amount, enter: true, leave: ask.drop,
    dirty: () => !!amount.control.value || from.value !== start.from || to.value !== start.to, ready: () => !!amount.value && from.value !== to.value && !!from.value && !!to.value,
    refresh() {
      from.options(froms())
      to.options(tos())
      for (const x of [from, to]) x.value = x.control.value
      redo()
    },
    refused: (e) => { amount.fail(faultText(e)); amount.focus(); load() },
    async submit() { await savedPanel(t('move.saved', { to: nameOf(to.value), amount: money(amount.value) }), await call('money.move', { from: place(from.value), to: place(to.value), amount: amount.value })) },
  })
}

function openSpend(goal) {
  const id = goal.id
  let g = goal, then = 'end', touched = false, dueTyped = false
  const line = h('p', { class: 'tell num', 'aria-live': 'polite' }), next = h('div', { class: 'grow' })
  const amount = amountBox({ id: 'spend-amount', label: t('spend.amount'), value: g.held || null, change: () => { touched = true; ask(); me.paint() } })
  const memo = textBox({ id: 'spend-memo', label: t('spend.memo'), max: 60, change: () => { touched = true } })
  const due = monthBox({ id: 'spend-due', label: t('spend.due'), value: S.month, must: true, change: () => { dueTyped = touched = true } })
  const held = h('p', { class: 'hint num' })
  const done = () => g.state === 'done'
  const radio = (v) => h('label', { class: 'check tall' }, h('input', { type: 'radio', name: 'then', id: 'then-' + v, checked: then === v, onchange: () => { then = v; touched = true; draw(); ask() } }), h('span', {}, t('spend.' + v), h('span', { class: 'hint' }, t(`spend.${v}_hint`))))
  const choice = h('fieldset', { class: 'then' }, h('legend', {}, t('spend.then')), ['end', 'again', 'stay'].map(radio))
  const draw = () => {
    held.textContent = `${t('goal.held')} ${money(g.held)}`
    choice.hidden = !done()
    due.wrap.hidden = !done() || then !== 'again'
    line.hidden = done() && then !== 'stay'
  }
  const ask = later(() => amount.value ? call('spend.preview', { id, amount: amount.value }) : (line.textContent = '', null), (r) => {
    amount.fail(r.bad ? faultText({ message: r.bad }) : null)
    if (r.again_due && !dueTyped) due.show(r.again_due)
    line.textContent = r.bad ? '' : t('spend.after', { amount: money(r.need) })
  })
  const me = openPanel({
    title: t('spend.title'), name: g.name, body: [amount.wrap, held, memo.wrap, choice, due.wrap, line, next], save: { id: 'spend-save', text: 'spend.save' }, first: amount, enter: true, leave: ask.drop,
    dirty: () => touched, ready: () => !!amount.value,
    refresh() { g = goalOf(id) ?? g; if (!touched) amount.show(g.held || null); draw(); ask(); me.paint() },
    refused: (e) => { amount.fail(faultText(e)); amount.focus(); load() },
    async submit() {
      const how = done() ? then : 'stay'
      const r = await call('money.spend', { id, amount: amount.value, memo: memo.value.trim(), then: how, ...(how === 'again' && { due: due.value }) })
      await savedPanel(t('spend.saved', { name: g.name, amount: money(amount.value) }), r)
    },
  })
  draw()
  ask()
}

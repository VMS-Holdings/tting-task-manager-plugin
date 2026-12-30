// The sums on top, the goals below them, and what was moved.
function drawBanner() {
  const { goals, records } = S.sample
  put('banner', goals + records > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), () => once('sample', async () => {
    if (!await confirmAsk(t('sample.clear_title'), goals ? t('sample.clear_ask', { n: goals }) : t('sample.clear_ask_money'), t('sample.clear'), true)) return
    await call('sample.clear')
    await load()
    say(t('sample.cleared'))
  }), 'small', { id: 'clear-sample' })))
}

// ---------- the sums ----------
function drawSum() {
  byId('sum').hidden = S.empty
  if (S.empty) return
  put('pool',
    h('div', { class: 'big' }, h('span', { class: 'name' }, t('sum.pool')), h('strong', { class: 'num' }, money(S.pool))),
    h('div', { class: 'acts' }, btn(t('sum.split'), () => openSplit(), 'accent', { id: 'open-split' }), btn(t('sum.put_in'), () => openSplit(true), '', { id: 'open-in' }), btn(t('sum.take_out'), openOut, 'quiet', { id: 'open-out', disabled: !S.pool })),
    h('p', { class: 'saved num' }, t('sum.saved'), ' ', h('b', {}, money(S.saved))))
  const has = S.capacity != null, short = has && S.short > 0
  put('need',
    h('p', { class: 'needed num' }, t('sum.needed', { amount: money(S.needed) })),
    (S.needed > 0 || has) && bar(),
    h('div', { class: 'capline' },
      has && h('span', { class: 'cap num' }, t('sum.capacity', { amount: money(S.capacity) })),
      link(t(has ? 'sum.capacity_edit' : 'sum.capacity_set'), editCapacity, { id: 'edit-capacity', 'aria-label': has ? `${t('sum.capacity_label')}: ${t('sum.capacity_edit')}` : null, 'aria-expanded': String(!byId('cap-form').hidden) })),
    fromBudget(),
    has && h('div', { class: 'verdict' },
      h('span', { class: short ? 'short num' : 'fits' }, short ? t('sum.short', { amount: money(S.short) }) : t('sum.fits')),
      (short || !S.late) && replanBtn(short)),
    S.late > 0 && h('div', { class: 'verdict' }, h('span', { class: 'warned' }, t('sum.late', { n: S.late })), !short && replanBtn(true)))
}
/** What was left last month in the Household budget plugin, to take over with one press. */
function fromBudget() {
  const b = U.budget
  if (!b || b.amount === S.capacity) return null
  return h('div', { class: 'budget' },
    h('p', { class: 'num' }, t('sum.budget', { month: monthText(b.month), income: money(b.income), expense: money(b.expense), amount: money(b.amount) }), b.read_on && ` ${t('sum.budget_read', { date: dayText(b.read_on) })}`),
    btn(t('sum.budget_use'), () => once('capacity', async () => {
      const r = await call('capacity.set', { amount: b.amount })
      if (!byId('cap-form').hidden) closeCapacity()
      await load()
      sayUndo(t('goal.saved'), r)
    }), 'small', { id: 'budget-use' }))
}
const replanBtn = (loud) => S.goals.length > 0 && btn(t('sum.replan'), () => openReplan(), loud ? 'small' : 'small quiet', { id: 'open-replan' })
/** One piece for each goal, against the money there is for a month. */
function bar() {
  const all = Math.max(S.needed, S.capacity ?? 0) || 1, cap = S.capacity == null ? null : S.capacity / all * 100
  return h('div', { class: 'bar', role: 'img', 'aria-label': S.capacity == null ? t('sum.needed', { amount: money(S.needed) }) : t('sum.bar', { needed: money(S.needed), capacity: money(S.capacity) }) },
    h('div', { class: 'pieces', style: `width:${S.needed / all * 100}%` }, S.goals.filter((g) => g.need > 0).map((g) => h('i', { style: `flex-grow:${g.need}` }, g.need / all > .045 && svg(g.kind, 14)))),
    cap != null && S.short > 0 && h('div', { class: 'beyond', style: `left:${cap}%` }),
    cap != null && h('div', { class: 'edge', style: `left:${cap}%` }))
}
/** Kept out of the drawing above, so that a change from elsewhere does not disturb the typing. */
function editCapacity() {
  const form = byId('cap-form')
  if (!form.hidden) return closeCapacity()
  const cap = amountBox({ id: 'capacity', label: t('sum.capacity_label'), value: S.capacity, zero: true })
  const set = (amount) => once('capacity', async () => {
    const r = await call('capacity.set', { amount })
    closeCapacity()
    await load()
    sayUndo(t('goal.saved'), r)
  })
  form.onsubmit = (e) => { e.preventDefault(); if (cap.check()) set(cap.value) }
  form.replaceChildren(cap.wrap, h('div', { class: 'acts' }, h('button', { class: 'btn accent small', type: 'submit', id: 'capacity-save' }, t('goal.save')),
    btn(t('goal.cancel'), closeCapacity, 'small quiet'), ...(S.capacity == null ? [] : [btn(t('sum.capacity_clear'), () => set(null), 'small quiet', { id: 'capacity-clear' })])))
  form.hidden = false
  byId('edit-capacity').setAttribute('aria-expanded', 'true')
  cap.focus()
}
function closeCapacity() {
  byId('cap-form').hidden = true
  byId('cap-form').replaceChildren()
  byId('edit-capacity')?.setAttribute('aria-expanded', 'false')
  byId('edit-capacity')?.focus()
}
/** After the months were set anew, the money at hand can be split by them. */
function drawNext() {
  if (!S.pool || !S.goals.length) U.next = false
  put('next', U.next && h('div', { class: 'banner' }, h('span', {}, t('replan.split_next', { amount: money(S.pool) })), btn(t('sum.split'), () => openSplit(), 'small', { id: 'split-next' }), icoBtn('x', t('goal.close'), () => { U.next = false; drawNext() })))
}

// ---------- the goals ----------
const stateText = (g) => t('state.' + g.state, { amount: money(g.state === 'late' ? g.left : g.more) })
const dueText = (g) => !g.due ? t('list.no_due') : [t('list.due', { month: monthText(g.due) }), g.months_left === 1 ? t('list.this_month') : g.months_left > 1 && t('list.months_left', { n: g.months_left })].filter(Boolean).join(' · ')
const goalOf = (id) => S.goals.find((g) => g.id === id)
function drawList() {
  const groups = ['look', 'more', 'ok', 'done'].map((k) => [k, S.goals.filter((g) => g.group === k)]).filter(([, list]) => list.length)
  put('list',
    groups.map(([k, list]) => h('section', { class: 'group' }, h('h2', {}, t('list.' + k), ' ', h('span', { class: 'count num' }, comma(list.length))), list.map(goalLine))),
    S.ended.length > 0 && h('section', { class: 'group' },
      folder('ended', t('list.ended', { n: S.ended.length }), U.ended, () => { U.ended = !U.ended; draw() }),
      U.ended && S.ended.map((g) => h('div', { class: 'gone' }, svg(g.kind, 18), h('div', { class: 'what' }, h('span', { class: 'who' }, g.name), h('span', { class: 'sub num' }, t('list.ended_on', { date: dayText(g.ended_on), amount: money(g.ended_held) }))),
        btn(t('list.reopen'), () => change('reopen' + g.id, () => call('goal.reopen', { id: g.id }), () => t('list.reopened', { name: g.name })), 'small', { 'data-reopen': g.id })))))
}
function goalLine(g) {
  const act = g.state === 'done' ? btn(t('list.spent'), () => openSpend(g), 'small', { 'data-spend': g.id, 'aria-label': `${g.name}: ${t('list.spent')}` })
    : g.state === 'late' ? btn(t('list.set_due'), () => openGoal(g.id, 'due'), 'small', { 'data-due': g.id, 'aria-label': `${g.name}: ${t('list.set_due')}` })
      : g.state === 'more' && btn(t('list.fill'), () => fill(g), 'small', { 'data-fill': g.id, 'aria-label': t('list.fill_name', { name: g.name }) })
  const fresh = U.fresh.delete(g.id)
  return h('div', { class: 'goal' + (fresh ? ' fresh' : ''), 'data-id': g.id },
    ring('list' + g.id, g.percent, 46, svg(g.kind, 19)),
    h('div', { class: 'what' }, h('button', { class: 'who', type: 'button', 'data-open': g.id, onclick: () => openGoal(g.id) }, g.name), h('span', { class: 'sub num' }, dueText(g))),
    h('div', { class: 'held num' }, h('b', {}, percent(g.percent)), h('span', { class: 'sub' }, t('list.held_of', { held: money(g.held), target: money(g.target) }))),
    h('div', { class: 'state num ' + g.state }, stateText(g), g.over > 0 && h('span', { class: 'sub' }, t('state.over', { amount: money(g.over) }))),
    h('div', { class: 'act' }, act))
}
const fill = (g) => once('fill' + g.id, async () => {
  if (!S.pool) return openSplit(true)
  const amount = Math.min(g.more, S.pool)
  if (amount < g.more && !await confirmAsk(t('list.fill_part_title'), t('list.fill_part', { amount: money(amount) }), t('list.fill_part_yes', { amount: money(amount) }))) return
  const r = await call('money.move', { from: 'pool', to: g.id, amount })
  await load()
  sayUndo(t('list.filled', { name: g.name, amount: money(amount) }), r)
})

// ---------- what was moved ----------
const placeName = (e) => e.at === 'goal' ? e.name : t('records.' + e.at)
const routeOf = (m) => t('records.route', { from: placeName(m.from), to: placeName(m.to) })
const moveLine = (m) => h('div', { class: 'move' }, h('span', { class: 'what' }, routeOf(m), ' ', tag(t('records.kind.' + m.kind)), m.memo && h('span', { class: 'sub' }, m.memo)), h('span', { class: 'much num' }, money(m.amount)))
/** `open` keeps which batches are unfolded. */
function recordList(data, open, redrawIt, more) {
  if (!data) return h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'))
  if (!data.groups.length) return h('p', { class: 'empty' }, t('records.empty'))
  return h('div', { class: 'records' }, data.groups.map((b) => {
    const one = b.moves.length === 1, on = open.has(b.batch)
    return h('div', { class: 'batch' },
      h('span', { class: 'day num' }, dayText(b.day)),
      h('div', { class: 'moves' }, !one && h('button', { class: 'folder', type: 'button', 'data-batch': b.batch, 'aria-expanded': String(on), onclick: () => { on ? open.delete(b.batch) : open.add(b.batch); redraw(redrawIt) } }, svg(on ? 'down' : 'right', 15), t('records.group', { n: b.moves.length, sum: money(b.sum) })),
        (one || on) && b.moves.map(moveLine)),
      b.cancel && btn(t('records.cancel'), () => once('cancel' + b.batch, async () => {
        if (!await confirmAsk(t('records.cancel_title'), t('records.cancel_ask'), t('records.cancel'), true)) return
        await call('record.cancel', { batch: b.batch })
        await load()
        say(t('records.cancelled'))
      }), 'small quiet', { 'data-cancel': b.batch, 'aria-label': `${dayText(b.day)}: ${t('records.cancel')}` }))
  }), data.total > data.groups.length && btn(t('records.more'), more, 'small', { class: 'btn small more' }))
}
const R = { open: false, limit: 50, data: null, unfolded: new Set() }
function drawRecords() {
  put('history', !S.empty && [folder('records', t('records.title'), R.open, () => { R.open = !R.open; redraw(drawRecords); loadRecords() }),
    R.open && recordList(R.data, R.unfolded, drawRecords, () => { R.limit += 50; loadRecords() })])
}
let recordTurn = 0
async function loadRecords() {
  if (!R.open || S.empty) return
  const mine = ++recordTurn
  try {
    const data = await call('records', { limit: R.limit })
    if (mine !== recordTurn) return
    R.data = data
    redraw(drawRecords)
  } catch (e) { sayError(e) }
}

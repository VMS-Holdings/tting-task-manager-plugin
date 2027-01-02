// The rotation plan the model drafts: who follows whom and when, checked by a person before it is kept.
const seatKey = (x) => `${x.vessel_id}-${x.rank}-${x.seat}`

function openPlan() {
  const Q = { vessel: null, days: 60, plan: null, busy: false, touched: false, changed: false, saving: false }
  let turn = 0
  const items = () => Q.plan?.groups.flatMap((g) => g.items) ?? []
  const chosen = () => items().filter((x) => x.pick && x.person_id && x.on)
  const ask = () => ({ vessels: Q.vessel ? [Q.vessel] : null, days: Q.days })
  const ticked = (p) => ({ ...p, groups: p.groups.map((g) => ({ ...g, items: g.items.map((x) => ({ ...x, pick: !!x.person_id })) })) })
  /** Where a row stands is unfilledCount when the plan arrives: it does not jump while someone chooses. */
  const settle = (p) => { for (const x of p.groups.flatMap((g) => g.items)) x.open = !x.person_id; Q.fold = p.groups.some((g) => g.items.some((x) => !x.open)); return p }
  const make = async () => {
    if (Q.touched && !await leave()) return
    const mine = ++turn
    const before = Q.plan
    Object.assign(Q, { busy: true, touched: false, changed: false, back: before })
    win.draw()
    try {
      const seats = ticked(await call('plan.seats', ask()))
      if (mine !== turn) return
      Q.plan = seats
      win.draw()
      const plan = ticked(await call('plan.make', ask()))
      if (mine !== turn) return
      Q.plan = settle(plan)
    } catch (e) { if (mine !== turn) return; sayError(e) }
    Q.busy = false
    win.draw()
  }
  const stop = () => { turn++; Q.busy = false; Q.plan = Q.back; win.draw() }
  /** The footer and who is still free follow every change, without drawing the row someone is typing in. */
  const touch = () => {
    Q.touched = true
    for (const x of items()) x.fill()
    const go = byId('plan-save')
    go.textContent = t('plan.save', { n: chosen().length })
    go.disabled = !ready()
  }
  const ready = () => chosen().length > 0 && !Q.busy && !Q.saving && !items().some((x) => x.checking)
  const save = async () => {
    Q.saving = true
    win.draw()
    let r = {}
    try { r = await call('plan.save', { items: chosen().map(({ stint_id, rev, vessel_id, rank, seat, person_id, on, due }) => ({ stint_id, rev, vessel_id, rank, seat, person_id, on, due })) }) } catch (e) { sayError(e) }
    Q.saving = false
    if (r.ok) {
      const n = r.n ?? chosen().length
      win.close(true)
      savedLine(t('plan.saved', { n }), r.undo)
      return reread()
    }
    for (const x of items()) { x.wrong = r.bad?.[seatKey(x)] ?? null; x.changed = !!r.changed?.includes(seatKey(x)) }
    Q.changed = !!r.changed
    if (r.changed) await catchUp()
    if (items().some((x) => x.open && (x.wrong || x.changed))) Q.fold = false
    win.draw()
    win.box.querySelector('.plan.marked')?.scrollIntoView({ block: 'center' })
  }
  /** The marked rows take what is stored now, so that saving again is a decision and not a surprise. */
  const catchUp = async () => {
    try {
      const now = new Map((await call('plan.seats', ask())).groups.flatMap((g) => g.items).map((x) => [seatKey(x), x]))
      for (const x of items().filter((y) => y.changed)) {
        const fresh = now.get(seatKey(x))
        if (fresh) for (const k of ['stint_id', 'rev', 'off_name', 'off_on', 'off_due']) x[k] = fresh[k]
        else x.pick = false
      }
    } catch (e) { sayError(e) }
  }
  const groups = (open) => Q.plan.groups.map((g) => ({ ...g, items: g.items.filter((x) => !!x.open === open) })).filter((g) => g.items.length)
    .map((g) => h('section', {}, h('div', { class: 'when' }, svg('ship', 16), g.vessel, h('span', { class: 'num' }, d(g.on)), h('span', { class: 'hint' }, t('common.people', { n: g.items.length }))), g.items.map((x) => planRow(x, Q, items, touch))))
  const unfilledCount = () => items().filter((x) => x.open).length
  const unfilled = () => { const n = unfilledCount(); return n > 0 && h('details', { class: 'unfilled', id: 'plan-open-seats', open: !Q.fold, ontoggle: (e) => { Q.fold = !e.target.open } }, h('summary', {}, t('plan.open_seats', { n })), groups(true)) }
  const note = () => (Q.changed ? [t('plan.changed'), 'red'] : !Q.busy && Q.plan?.by === 'rules' ? [t('plan.by_rules'), 'amber'] : null)
  const win = openWin({
    title: () => t('plan.title'), w: 880, flat: true, cls: 'planner', dirty: () => !!Q.plan && !Q.busy, onclose: () => { turn++ },
    make: () => ({
      bar: [select(Q.vessel ?? '', [['', t('filter.vessel_all')], ...S.vessels.map((v) => [v.id, v.name])], (v) => { Q.vessel = v ? Number(v) : null }, { id: 'plan-vessel', 'aria-label': t('filter.vessel'), disabled: Q.busy }),
        select(Q.days, [30, 60, 90].map((x) => [x, t('plan.days', { n: x })]), (v) => { Q.days = Number(v) }, { id: 'plan-days', 'aria-label': t('plan.span'), disabled: Q.busy }),
        Q.busy ? btn([spin(), t('plan.stop')], stop, '', { id: 'plan-stop' }) : btn([svg('spark', 14), t(Q.plan ? 'plan.again' : 'plan.make')], make, Q.plan ? '' : 'accent', { id: 'plan-make' }),
        h('span', { class: 'hint', role: 'status' }, t(Q.busy ? 'plan.thinking' : 'plan.sent'))],
      body: [note() && h('p', { class: 'warned ' + note()[1], role: 'alert' }, svg('alert', 14), note()[0]),
        !Q.plan ? h('div', { class: 'first', style: 'min-height:260px' }, seaPicture(), h('p', {}, t('plan.about'))) : !items().length ? h('p', { class: 'none' }, t('plan.nobody'))
          : [groups(false), unfilled()]],
      foot: Q.plan && [h('span', { class: 'hint wraps' }, t('plan.check'), unfilledCount() > 0 && h('span', { class: 'amber strong' }, ' ' + t('plan.open_seats', { n: unfilledCount() }))), h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn([Q.saving && spin(), t('plan.save', { n: chosen().length })], save, 'accent', { id: 'plan-save', disabled: !ready() })],
    }),
  })
}

/** Whole months since a day. */
const monthsSince = (on) => { const [a, b] = [on, S.today].map((x) => x.split('-').map(Number)); return Math.max(0, (b[0] - a[0]) * 12 + b[1] - a[1] - (b[2] < a[2] ? 1 : 0)) }
function planRow(x, Q, items, touch) {
  const tick = h('span'), who = h('span'), papers = h('span'), why = h('div', { class: 'why' })
  const off = Q.busy || Q.saving
  const soon = later(() => recheck(x, touch), 300)
  const change = (o) => { Object.assign(x, { wrong: null, changed: false, checking: true }, o); touch() }
  const day = dateBox(x.on, (v) => { change({ on: v }); soon() }, { disabled: off, 'aria-label': t('col.next_on') })
  const row = h('div', { class: 'plan', 'data-plan': seatKey(x), 'data-id': seatKey(x) }, tick,
    h('span', { class: 'strong cut', title: rankFull(x.rank) }, rankName(x)),
    h('span', { class: x.off_due ? 'cut' : '' }, !x.off_name ? h('span', { class: 'tag amber' }, t('board.vacant')) : x.off_due ? [x.off_name, ' ', h('span', { class: 'hint num' }, d(x.off_due))] : [x.off_name, h('br'), h('span', { class: 'hint num' }, t('plan.no_due', { n: monthsSince(x.off_on) }))]),
    day, who, papers, why)
  const people = () => {
    const taken = new Set(items().filter((y) => y !== x && y.person_id).map((y) => y.person_id))
    const known = !x.person_id || x.options.some((o) => o.person_id === x.person_id)
    const el = select(x.person_id ?? '', [['', t('plan.nobody_fits')], ...(known ? [] : [[x.person_id, x.name]]), ...x.options.map((o) => [o.person_id, o.level === 'bad' ? t('plan.lacking', { name: o.name }) : o.name])], (v) => {
      const o = x.options.find((y) => y.person_id === Number(v))
      change({ person_id: o?.person_id ?? null, name: o?.name ?? null, pick: !!o, reason: '', why: null, flag: false })
      recheck(x, touch)
    }, { disabled: off, 'aria-label': t('col.next') })
    for (const o of el.options) o.disabled = taken.has(Number(o.value))
    return el
  }
  const nobody = () => {
    const short = x.options.filter((o) => o.level === 'bad')
    return short.length && short.length === x.options.length ? t('plan.lacks', { n: short.length, types: [...new Set(short.flatMap((o) => o.lacks))].join(', ') }) : t('plan.nobody_long')
  }
  x.fill = () => keepFocus(row, () => {
    row.className = 'plan' + (x.pick || Q.busy ? '' : ' off') + (x.wrong || x.changed ? ' marked' : '')
    tick.replaceChildren(h('input', { type: 'checkbox', checked: x.pick, disabled: off || !x.person_id, 'aria-label': t('plan.include', { rank: rankName(x) }), onchange: (e) => { x.pick = e.target.checked; touch() } }))
    who.replaceChildren(Q.busy ? h('div', { class: 'blink' }) : people())
    papers.replaceChildren(...(Q.busy ? [] : [x.checking ? spin() : checkTag(x.check)]).filter(Boolean))
    if (Q.busy) return
    const reason = x.reason || (x.why ? told(x.why) : '')
    why.replaceChildren(...[
      x.changed && h('p', { class: 'red strong' }, t('conflict.title')),
      x.wrong ? errorLine(x.wrong) : x.person_id ? (x.flag || reason) && h('p', {}, x.flag && h('span', { class: 'amber strong' }, t('common.look') + ' '), reason) : h('p', {}, nobody()),
    ].filter(Boolean))
  })
  x.fill()
  return row
}
/** Another day or another person: who fits, and how their papers stand, is asked again. */
async function recheck(x, touch) {
  const mine = x.turn = (x.turn ?? 0) + 1
  try {
    if (x.on) {
      const c = await call('candidates', { vessel_id: x.vessel_id, rank: x.rank, seat: x.seat, on: x.on, due: null, any_rank: true, except: null })
      if (mine !== x.turn) return
      const now = c.rows.find((y) => y.person_id === x.person_id)
      x.options = c.rows.filter((y) => y === now || y.rank === x.rank).map((y) => ({ ...y, level: y.check.level, lacks: y.check.items.filter((i) => i.state === 'none' || i.state === 'before').map((i) => i.type) }))
      if (x.person_id && !now) Object.assign(x, { person_id: null, name: null, pick: false, reason: '', why: null })
      x.check = now?.check ?? null
      x.due = now?.contract_end ?? c.end
    }
  } catch (e) { if (mine !== x.turn) return; sayError(e) }
  x.checking = false
  if (byId('plan-save')) touch()
}

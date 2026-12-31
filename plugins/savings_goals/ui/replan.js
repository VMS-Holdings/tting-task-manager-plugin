// Setting the months anew when the money for a month is not enough.
async function openReplan() {
  if (!await mayLeave()) return
  let running = null, plan = null, by = null, order = null, waiting = false, open = false
  /** What the person set by hand: `edit`, or `keep` for a goal that goes back to how it was. */
  const touched = new Map(), rows = new Map()
  const out = h('div', { class: 'result' }), head = h('div', { class: 'result', 'aria-live': 'polite' }), list = h('div', { class: 'plans' }), rest = h('div'), notice = h('p', { class: 'tell', role: 'status' }), idle = h('p', { class: 'tell' }), wait = h('div', { class: 'wait', 'aria-hidden': 'true', hidden: true }, h('i'), h('i'), h('i'))
  const capacity = amountBox({ id: 'replan-capacity', label: t('replan.capacity'), value: S.capacity, zero: true, change: () => { paint(); if (plan) ask(handOf(touched)) } })
  const words = h('textarea', { rows: '2', maxlength: '300', spellcheck: 'false', oninput: () => paint() })
  const text = fieldOf({ id: 'replan-text', label: t('replan.text'), control: words })
  const sample = S.sample.goals > 0 && h('button', { class: 'try', type: 'button', id: 'replan-try', onclick: () => { words.value = t('replan.try'); paint(); go.focus() } }, t('replan.try'))
  const run = async () => {
    if (running || go.disabled) return
    if (!capacity.check() || capacity.value == null) { capacity.fail(t('error.capacity')); return capacity.focus() }
    const mine = running = {}
    calc.drop()
    plan = null
    waiting = false
    touched.clear()
    rows.clear()
    list.replaceChildren()
    notice.textContent = ''
    paint()
    stop.focus()
    try {
      const r = await call('replan.run', { capacity: capacity.value, text: words.value.trim() })
      if (running !== mine || P !== me) return
      by = r.by
      order = r.order
      running = null
      use(r.plan)
      out.scrollIntoView({ block: 'nearest' })
      go.focus({ preventScroll: true })
    } catch (e) {
      if (running && running !== mine) return
      sayError(e)
    }
    running = null
    if (P === me) paint()
  }
  const halt = () => { running = null; paint(); go.focus() }
  const go = btn('', run, '', { id: 'replan-run' }), stop = btn(t('write.stop'), halt, '', { id: 'replan-stop' })

  const valueOf = (r) => {
    const x = rows.get(r.id)
    if (!r.due) return { id: r.id, due: null, monthly: (x?.monthly ? x.monthly.value : r.monthly[1]) || null }
    const due = x?.due ? x.due.value : r.due[1]
    return { id: r.id, due, monthly: due ? null : r.monthly[0] }
  }
  const handOf = (ids) => plan.rows.filter((r) => ids.has(r.id)).map(valueOf)
  const everyRow = () => plan.rows.map(valueOf)
  const wrong = () => !!capacity.error || [...rows.values()].some((r) => r.monthly?.error)
  let hand = []
  const calc = later(() => wrong() || capacity.value == null ? null : call('replan.calc', { capacity: capacity.value, order, hand }), (p) => use(p))
  const ask = (x) => { hand = x; waiting = true; calc(); me.paint() }

  const rowOf = (r) => {
    const x = { el: null, need: h('p', { class: 'num' }), why: h('p', { class: 'hint' }), name: h('div', { class: 'what' }) }
    const edited = () => { touched.set(r.id, 'edit'); notice.textContent = ''; ask(everyRow()) }
    let boxed
    if (r.due) boxed = x.due = monthBox({ label: t('replan.due_for', { name: r.name }), value: r.due[1], must: true, change: edited })
    else boxed = x.monthly = amountBox({ label: t('replan.monthly_for', { name: r.name }), value: r.monthly[1], zero: true, change: edited })
    boxed.wrap.classList.add('bare')
    x.was = h('span', { class: 'was num' })
    x.el = h('div', { class: 'plan', 'data-plan': r.id, 'data-id': r.id }, x.name, h('div', { class: 'swap' }, x.was, h('span', { class: 'arrow', 'aria-hidden': 'true' }, t('replan.to')), boxed.wrap), x.need, x.why,
      btn(t('replan.keep'), () => {
        const now = plan.rows.find((y) => y.id === r.id)
        touched.set(r.id, 'keep')
        if (x.due) x.due.show(now.due[0]); else x.monthly.show(now.monthly[0])
        ask(everyRow())
        capacity.boxes[0].focus({ preventScroll: true })
      }, 'small quiet', { 'data-keep': r.id, 'aria-label': `${r.name}: ${t('replan.keep')}` }))
    return x
  }
  const use = (p) => {
    plan = p
    waiting = false
    const seen = p.rows.filter((r) => touched.get(r.id) === 'edit' || (r.changed && touched.get(r.id) !== 'keep'))
    for (const [id, x] of rows) if (!seen.some((r) => r.id === id)) { x.el.remove(); rows.delete(id) }
    seen.forEach((r, n) => {
      if (!rows.has(r.id)) rows.set(r.id, rowOf(r))
      const x = rows.get(r.id)
      if (list.children[n] !== x.el) list.insertBefore(x.el, list.children[n] ?? null)
      x.name.replaceChildren(goalName(r))
      x.was.textContent = r.due ? r.due[0] ? monthText(r.due[0]) : t('list.no_due') : money(r.monthly[0] ?? 0)
      if (x.due && x.due.value !== r.due[1]) x.due.show(r.due[1])
      if (x.monthly && !x.monthly.error && x.monthly.value !== r.monthly[1] && !(x.monthly.value == null && !r.monthly[1])) x.monthly.show(r.monthly[1])
      x.need.textContent = r.due ? t('replan.a_month', { before: money(r.need[0]), after: money(r.need[1]) }) : ''
      x.why.textContent = r.reason ?? ''
    })
    paint()
  }
  const verdict = () => {
    if (plan.result === 'all_kept') return t('replan.all_kept')
    if (plan.short > 0) return t(touched.size || !plan.changed ? 'replan.still_short' : 'replan.too_short', { amount: money(plan.short) })
    return t('replan.fits')
  }
  const paint = () => {
    const calm = capacity.value != null && S.needed <= capacity.value && !S.late
    go.replaceChildren(...(running ? [spin(), t('replan.running')] : [t('replan.run')]))
    go.className = 'btn' + (plan ? '' : ' accent')
    go.disabled = !!running || capacity.value == null || (calm && !words.value.trim())
    stop.hidden = !running
    words.readOnly = capacity.control.readOnly = !!running
    if (sample) sample.disabled = !!running
    idle.textContent = !running && !plan && calm ? t('replan.nothing') : ''
    wait.hidden = !running
    out.hidden = !plan
    me.button.hidden = drop.hidden = !plan
    me.paint()
    if (!plan) return
    const kept = plan.rows.filter((r) => !rows.has(r.id))
    const some = plan.changed > 0
    redraw(() => {
      head.replaceChildren(...[
        by === 'rules' && h('div', { class: 'note' }, h('span', {}, t('replan.by_rules')), btn(t('check.again'), run, 'small', { id: 'replan-again' })),
        !some && h('p', { class: 'lead' }, t(plan.result === 'nothing' && plan.short <= 0 ? 'replan.nothing' : 'replan.no_change')),
        some && plan.summary && !touched.size && h('p', { class: 'lead' }, plan.summary),
        h('div', { class: 'total' }, h('b', { class: 'num' }, t('replan.total', { before: money(plan.before), after: money(plan.after) })), (some || plan.short > 0) && h('span', { class: plan.short > 0 ? 'short' : 'fits' }, verdict())),
        plan.late && h('p', { class: 'hint' }, t('replan.late'))].filter(Boolean))
      rest.replaceChildren(...(kept.length ? [folder('replan-kept', t('replan.kept', { n: kept.length }), open, () => { open = !open; paint() }),
        open && h('ul', { class: 'kept' }, kept.map((r) => h('li', {}, goalName(r), h('span', { class: 'sub num' }, r.due ? monthText(r.due[1]) : t('list.no_due'), ' · ', t('check.a_month', { amount: money(r.need[1]) })), r.reason && h('span', { class: 'hint' }, r.reason))))].filter(Boolean) : []))
    })
  }
  const drop = btn(t('replan.discard'), () => {
    calc.drop()
    plan = null
    waiting = false
    touched.clear()
    rows.clear()
    list.replaceChildren()
    notice.textContent = ''
    paint()
    capacity.boxes[0].focus()
  }, 'quiet', { id: 'replan-discard' })
  out.append(head, list, rest)
  const again = async () => {
    calc.drop()
    const p = await call('replan.calc', { capacity: capacity.value, order, hand: handOf(touched) })
    if (P !== me || !plan) return
    use(p)
    notice.textContent = t('replan.recalc')
  }
  const me = openPanel({
    title: t('replan.title'), body: [capacity.wrap, h('div', { class: 'field' }, text.wrap, sample), h('div', { class: 'acts' }, go, stop, h('span', { class: 'hint' }, t('replan.sent'))), idle, wait, notice, out, h('div', { class: 'grow' })],
    foot: [drop], save: { id: 'replan-save', text: 'replan.save' }, first: S.capacity == null ? capacity : text,
    dirty: () => !!(plan?.changed || touched.size || words.value.trim() || capacity.error || capacity.value !== S.capacity || running),
    ready: () => !!plan && !running && !waiting && !wrong() && capacity.value != null && (plan.changed > 0 || capacity.value !== S.capacity),
    leave() { running = null; calc.drop() },
    refresh() { if (plan && !wrong()) again().catch(sayError); else paint() },
    async submit() {
      const r = await call('replan.save', { token: plan.token, capacity: capacity.value, rows: everyRow() })
      if (r.stale) return again()
      U.next = true
      await savedPanel(t('replan.saved', { n: r.count }), r)
    },
  })
  paint()
}

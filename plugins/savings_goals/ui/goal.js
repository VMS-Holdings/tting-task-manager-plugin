// The panel of one goal, and the same boxes for a new one.
const stat = (label, value, cls = '') => h('div', { class: 'stat ' + cls }, h('dt', {}, t(label)), h('dd', { class: 'num' }, value))
const reachText = (r) => !r ? t('goal.reach_none') : r.far ? t('goal.reach_far') : t('goal.reach', { month: monthText(r.month) })
const SAVED = [...BOXES, 'memo']

function memoField(id, value, change) { return textBox({ id, label: t('goal.memo'), value, max: 60, change }) }
/** Says what the plan becomes with what is in the boxes now. */
function goalPreview(id, f, line, dueTouched) {
  return later(() => {
    if (['target', 'monthly', 'start'].some((k) => f[k].error)) { line.replaceChildren(); return null }
    const { kind, ...v } = goalValues(f)
    return call('goal.preview', { id, ...v })
  }, (r) => {
    const bad = r.bad ?? {}
    if (bad.start) f.start.fail(t(bad.start))
    if (bad.due && dueTouched()) f.due.fail(t(bad.due))
    line.replaceChildren(...[
      f.target.value != null && h('b', { class: 'num' }, t('goal.preview', { amount: money(r.need) })),
      f.target.value != null && !f.due.value && h('span', { class: 'hint' }, reachText(r.reach)),
      r.exists && tag(t('check.exists'), 'warn')].filter(Boolean))
  })
}
const goalBoxes = (f, memo, line) => [f.name.wrap, h('div', { class: 'two' }, f.kind.wrap, f.target.wrap), h('div', { class: 'two' }, f.due.wrap, f.monthly.wrap), h('div', { class: 'two' }, f.start.wrap, memo.wrap), line]
const planLine = () => h('div', { class: 'tell', id: 'goal-preview', 'aria-live': 'polite' })

/** A goal typed in by hand. `done` runs once it is kept. */
function openNew(name = '', done) {
  const line = planLine(), empty = { name: [...name].slice(0, 40).join(''), kind: 'other', target: null, due: null, monthly: null, start: 0 }
  let touched = false
  const f = goalFields('goal', empty, () => { touched = true; ask() }, { ids: true })
  const memo = memoField('goal-memo', '', () => { touched = true })
  const ask = goalPreview(null, f, line, () => true)
  openPanel({
    title: t('goal.new'), body: goalBoxes(f, memo, line), save: { id: 'goal-save', text: 'goal.save' }, first: f.name, enter: true,
    dirty: () => touched, leave: ask.drop,
    async submit() {
      const wrong = badField(f)
      if (wrong) return wrong.focus()
      const item = { ...goalValues(f), memo: memo.value.trim() }
      const r = await call('goals.add', { items: [item], keep_draft: true })
      for (const id of r.ids ?? []) U.fresh.add(id)
      done?.()
      await savedPanel(t('goal.added', { name: item.name }), r)
    },
  })
  ask()
}

/** `at`: the box to begin in. */
async function openGoal(id, at) {
  let g = goalOf(id)
  if (!g || !await mayLeave()) return
  const line = planLine(), top = h('div', { class: 'top' }), giving = h('div', { class: 'assign' }), pausing = h('p', { class: 'hint', 'aria-live': 'polite' }), acts = h('div', { class: 'acts' }), order = h('div', { class: 'order' })
  const ending = h('div', { class: 'ending' }), lost = h('div', { class: 'note', role: 'alert', hidden: true }, h('span', {}, t('goal.gone')))
  /** What is kept, as far as this panel knows. */
  const base = Object.fromEntries(SAVED.map((k) => [k, g[k]]))
  const dueTouched = () => f.due.value !== base.due
  const f = goalFields('goal', g, () => ask(), { ids: true })
  f.memo = memoField('goal-memo', g.memo, () => {})
  const ask = goalPreview(id, f, line, dueTouched)
  const mine = (k) => k === 'start' ? f.start.value ?? 0 : ['name', 'memo'].includes(k) ? f[k].value.trim() : f[k].value
  const touched = (k) => (k === 'monthly' && f.due.value ? false : !!f[k].error || mine(k) !== (base[k] ?? (k === 'memo' ? '' : null)))
  const told = (k, v) => v == null || v === '' ? t('goal.changed_empty') : ['target', 'monthly', 'start'].includes(k) ? t('goal.changed_to', { value: money(v) }) : t('goal.changed_value', { value: k === 'due' ? monthText(v) : k === 'kind' ? t('kind.' + v) : v })
  /** Takes a value that was kept elsewhere. A box the person has changed keeps their value and says so. */
  const merge = (k, v) => {
    if (v === base[k]) return
    const keep = touched(k)
    base[k] = v
    if (!keep) f[k].show(v)
    f[k].note(keep && touched(k) ? told(k, v) : null)
    if (k === 'due') f.showMonthly()
  }

  let assignTyped = false
  const assign = amountBox({ id: 'assign-amount', label: '', value: null })
  assign.control.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); e.stopPropagation(); give() } })
  const give = () => {
    if (!S.pool) return openSplit(true)
    if (!assign.check() || !assign.value) { assign.fail(t('bad.amount')); return assign.focus() }
    const amount = assign.value
    return once('assign', async () => {
      try {
        const r = await call('money.move', { from: 'pool', to: id, amount })
        assignTyped = false
        await load()
        sayUndo(t('list.filled', { name: g.name, amount: money(amount) }), r)
      } catch (e) { assign.fail(errorText(e)) }
    })
  }
  assign.control.addEventListener('input', () => { assignTyped = true })
  const openFrom = async (open) => { if (await mayLeave()) open() }
  giving.append(assign.wrap, btn(t('goal.assign'), give, '', { id: 'goal-assign' }))

  let asked = false, keepMoney = true
  const drawEnding = () => redraw(() => ending.replaceChildren(...[
    asked && g.held > 0 && h('fieldset', { class: 'then' }, h('legend', {}, t('goal.delete_title', { name: g.name })), [[true, 'goal.delete_keep'], [false, 'goal.delete_with']].map(([v, key]) =>
      h('label', { class: 'check' }, h('input', { type: 'radio', name: 'keep', id: v ? 'delete-keep' : 'delete-with', checked: keepMoney === v, onchange: () => { keepMoney = v } }), h('span', {}, t(key, { amount: money(g.held) }))))),
    h('div', { class: 'acts' }, btn(t('goal.end'), end, 'quiet', { id: 'goal-end' }), btn(t('goal.delete'), remove, 'quiet danger', { id: 'goal-delete' }))].filter(Boolean)))
  const end = () => once('end', async () => {
    if (!await confirmAsk(t('goal.end_title', { name: g.name }), g.held ? t('goal.end_ask', { amount: money(g.held) }) : t('goal.end_ask_empty'), t('goal.end'))) return
    await savedPanel(t('goal.ended', { name: g.name }), await call('goal.end', { id }))
  })
  const remove = () => once('delete', async () => {
    if (g.held > 0 && !asked) { asked = true; drawEnding(); byId('delete-keep').focus(); byId('goal-delete').scrollIntoView({ block: 'nearest' }); return }
    if (!await confirmAsk(t('goal.delete_title', { name: g.name }), t('goal.delete_ask'), t('goal.delete'), true)) return
    await call('goal.delete', { id, keep: keepMoney })
    shutPanel()
    await load()
    say(t('goal.deleted', { name: g.name }))
  })

  const rec = { open: false, limit: 20, data: null, unfolded: new Set() }, recBox = h('div')
  const drawRec = () => redraw(() => recBox.replaceChildren(folder('goal-records', t('goal.records'), rec.open, () => { rec.open = !rec.open; drawRec(); loadRec() }),
    ...(rec.open ? [recordList(rec.data, rec.unfolded, drawRec, () => { rec.limit += 20; loadRec() })] : [])))
  const loadRec = async () => {
    if (!rec.open) return
    try { rec.data = await call('goal.records', { id, limit: rec.limit }); if (P === me) drawRec() } catch (e) { console.error(e) }
  }

  const draw = () => {
    top.replaceChildren(ring('panel' + id, g.percent, 92, h('b', { class: 'num' }, percent(g.percent))), h('div', { class: 'what' },
      h('p', { class: 'state num ' + g.state }, stateText(g)), g.over > 0 && h('p', { class: 'hint' }, t('state.over', { amount: money(g.over) })),
      h('dl', {}, stat('goal.held', money(g.held)), stat('goal.left', money(g.left)), stat('goal.need', money(g.need)), stat('goal.put', money(g.put))),
      !g.due && g.state !== 'done' && h('p', { class: 'hint' }, reachText(g.reach))))
    assign.wrap.querySelector('.name').textContent = t('goal.assign_label', { pool: money(S.pool) })
    assign.wrap.hidden = !S.pool
    if (!assignTyped && document.activeElement !== assign.control) assign.show(Math.min(g.more, S.pool) || null)
    redraw(() => {
      acts.replaceChildren(...[
        btn(t('goal.move'), () => openFrom(() => openMove(g)), 'small', { id: 'goal-move' }),
        btn(t('list.spent'), () => openFrom(() => openSpend(g)), 'small', { id: 'goal-spend', disabled: !g.held }),
        (g.can_pause || g.paused) && btn(t(g.paused ? 'goal.unpause' : 'goal.pause'), () => change('pause', () => call('goal.pause', { id, on: !g.paused }), () => g.paused ? pauseText() : t('goal.saved')), 'small', { id: 'goal-pause', 'aria-pressed': String(g.paused) })].filter(Boolean))
      order.replaceChildren(...(g.can_up || g.can_down ? [
        icoBtn('up', t('goal.up'), () => shift(-1), { id: 'goal-up', disabled: !g.can_up }), icoBtn('down', t('goal.down'), () => shift(1), { id: 'goal-down', disabled: !g.can_down }), h('span', { class: 'hint' }, t('goal.order_hint'))] : []))
    })
    pausing.textContent = g.paused ? pauseText() : ''
  }
  const pauseText = () => !g.due ? t('goal.paused_plain') : g.after_pause == null ? t('goal.paused_late') : t('goal.paused', { amount: money(g.after_pause) })
  const shift = (by) => change('shift', () => call('goal.shift', { id, by }), () => t('goal.saved'))

  let gone = false
  const me = openPanel({
    title: g.name, goal: id,
    body: [lost, top, giving, acts, pausing, h('hr'), goalBoxes(f, f.memo, line), order, recBox, ending], save: { id: 'goal-save', text: 'goal.save' }, enter: true,
    first: at && f[at], dirty: () => SAVED.some(touched), ready: () => !gone, leave: ask.drop,
    refresh() {
      const now = goalOf(id)
      if (!now) {
        gone = true
        lost.hidden = false
        for (const x of [giving, acts, order, ending]) x.inert = true
        return me.paint()
      }
      g = now
      for (const k of SAVED) merge(k, g[k])
      draw()
      drawEnding()
      ask()
      loadRec()
    },
    refused(e) {
      if (/error\.gone/.test(e.message)) { gone = true; lost.hidden = false; return me.paint() }
      sayError(e)
    },
    async submit() {
      const wrong = badField(f)
      if (wrong) return wrong.focus()
      const changed = SAVED.filter(touched)
      if (!changed.length) return shutPanel()
      const fields = Object.fromEntries(changed.map((k) => [k, mine(k)])), seen = Object.fromEntries(changed.map((k) => [k, base[k]]))
      const r = await call('goal.save', { id, fields, seen })
      if (r.conflict) {
        for (const [k, v] of Object.entries(r.conflict)) merge(k, v)
        const first = Object.keys(r.conflict).find((k) => f[k])
        if (first) f[first].wrap.scrollIntoView({ block: 'center' })
        return
      }
      await savedPanel(t('goal.saved'), r)
    },
  })
  draw()
  drawEnding()
  drawRec()
  ask()
  if (at) f[at].wrap.scrollIntoView({ block: 'center' })
}

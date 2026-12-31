// The panel at the side: one entry, or the budgets.
let P = null
/** `fresh` gives the boxes as the server has them now, or null when it is not there any more. */
function openPanel(title, make, { state, foot, fresh }) {
  P = { title, make, foot, state, base: { ...state }, fresh, back: document.activeElement, bad: {} }
  byId('app').inert = true
  drawPanel()
  const first = byId('panel').querySelector('[data-first]') ?? byId('panel').querySelector('input, select')
  first?.focus()
  first?.select?.()
}
function drawPanel() {
  if (!P) return put('panel')
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet', role: 'dialog', 'aria-modal': 'true', 'aria-label': P.title },
    h('header', {}, h('h2', {}, P.title), icoBtn('x', t('panel.close'), closePanel, { id: 'close' })), h('form', { onsubmit: (e) => { e.preventDefault(); P.submit?.() } }, P.make(P.state), h('footer', {}, P.foot(P.state)))))
}
/** Takes over what changed elsewhere meanwhile. A box the person has changed stays as it is. */
function followPanel() {
  const moved = Object.entries(P?.fresh?.() ?? {}).filter(([k, v]) => v !== P.base[k])
  if (!moved.length) return
  for (const [k, v] of moved) {
    if (P.state[k] === P.base[k]) P.state[k] = v
    P.base[k] = v
  }
  drawAround(drawPanel)
}
async function closePanel() {
  if (!P || P.asking) return
  if (Object.keys(P.state).some((k) => P.state[k] !== P.base[k])) {
    P.asking = true
    const go = await confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true)
    if (!P) return
    P.asking = false
    if (!go) return
  }
  shutPanel()
}
function shutPanel() {
  const back = P?.back
  P = null
  byId('app').inert = false
  drawPanel()
  if (back?.isConnected) back.focus()
}
const field = (name, control, hint) => {
  const bad = P?.bad[name]
  if (bad) control.setAttribute('aria-invalid', 'true')
  return h('label', { class: 'field' }, h('span', { class: 'name' }, t('field.' + name)), control, hint, bad && h('span', { class: 'bad', role: 'alert' }, t(bad)))
}

/** `from`: an entry to correct, or what is known of a new one. `done` runs once it is saved. */
function openEntry(from = {}, done) {
  const id = from?.id
  const boxes = (e) => ({ type: e.type ?? 'expense', text: e.text ?? typed(e.amount), date: e.date ?? S.today, time: e.time ?? '', category: e.category ?? otherOf(e.type), method: e.method ?? '', memo: e.memo ?? '' })
  const state = boxes(from)
  const saved = () => id && S.entries.find((e) => e.id === id)
  const make = (s) => {
    if (!catOpts(s.type).some(([c]) => c === s.category)) s.category = otherOf(s.type)
    return [
      h('fieldset', { class: 'types' }, h('legend', { class: 'name' }, t('field.type')), TYPES.map((v) => h('label', { class: s.type === v ? 'on' : '' }, h('input', { type: 'radio', name: 'type', value: v, checked: s.type === v, onchange: () => {
        if (sideOf(v) !== sideOf(s.type)) s.category = otherOf(v)
        s.type = v
        drawPanel()
        byId('panel').querySelector(`input[value="${v}"]`)?.focus()
      } }), t('type.' + v)))),
      field('amount', h('input', { type: 'text', inputmode: 'decimal', class: 'num', 'data-first': true, id: 'amount', autocomplete: 'off', value: s.text, oninput: (e) => { s.text = e.target.value } }), h('span', { class: 'hint' }, s.type === 'refund' ? t('panel.refund_hint') : currencyName(S.currency))),
      h('div', { class: 'two' },
        field('date', h('input', { type: 'date', id: 'date', value: s.date, oninput: (e) => { s.date = e.target.value } })),
        field('time', h('input', { type: 'time', id: 'time', value: s.time, oninput: (e) => { s.time = e.target.value } }))),
      h('div', { class: 'two' },
        field('category', select(s.category, catOpts(s.type), (v) => { s.category = v }, { id: 'category' })),
        field('method', select(s.method, methodOpts(), (v) => { s.method = v }, { id: 'method' }))),
      field('memo', h('input', { type: 'text', maxlength: '60', id: 'memo', autocomplete: 'off', value: s.memo, oninput: (e) => { s.memo = e.target.value } })),
    ]
  }
  const foot = () => [
    id && btn(t('panel.delete'), async () => {
      if (!await confirmAsk(t('panel.delete_title'), `${state.memo || catName(state.category)} · ${money((saved() || from).amount)}`, t('panel.delete'), true)) return
      try {
        const { removed } = await call('entries.delete', { ids: [id] })
        shutPanel()
        await load()
        say(t('panel.deleted'), { ms: 10000, act: [t('check.undo'), () => restore(removed)] })
      } catch (e) { sayError(e) }
    }, 'danger', { id: 'delete' }),
    h('span', { class: 'gap' }), h('button', { class: 'btn accent', type: 'submit', id: 'keep' }, t('panel.save')),
  ]
  openPanel(t(id ? 'panel.edit' : from.from ? 'offers.panel' : 'panel.new'), make, { state, foot, fresh: () => saved() && boxes(saved()) })
  P.submit = once(async () => {
    const s = P.state
    const item = { type: s.type, amount: s.text, date: s.date, time: s.time || null, category: s.category, method: s.method || null, memo: s.memo, from: from.from, learn: from.learn }
    const r = id ? await call('entries.update', { id, item }) : await call('entries.add', { items: [item] })
    if (r.wrong) return showBad(Object.fromEntries(r.wrong[0].bad.map((b) => [b.field, b.key])))
    shutPanel()
    done?.()
    await showSaved(r)
    say(t('panel.saved'), from.from ? { ms: 10000, act: [t('check.undo'), () => run(() => call('entries.undo', { batch: r.batch }))] } : {})
  })
}

async function restore(removed) {
  try {
    const { ids } = await call('entries.restore', { removed })
    await showSaved({ ids, months: removed.entries.map((e) => e.date.slice(0, 7)) })
    say(t('panel.restored'))
  } catch (e) { sayError(e) }
}

/** `preset`: amounts to begin with, by target. */
async function openBudgets(preset = {}) {
  let last
  try { last = await call('last_month') } catch (e) { return sayError(e) }
  const targets = ['total', ...S.expense]
  const boxes = (of) => Object.fromEntries(of.map((k) => [k, typed(preset[k] ?? S.month.bars.find((b) => b.target === k)?.budget)]))
  const state = boxes(targets)
  const lastTotal = Object.values(last).reduce((a, b) => a + b, 0)
  const make = (s) => [
    h('p', { class: 'hint' }, t('budget.how')),
    h('div', { class: 'cur' }, h('span', { class: 'name' }, t('currency.label')), S.empty ? currencySelect() : h('span', {}, currencyName(S.currency)), !S.empty && h('span', { class: 'hint' }, t('currency.fixed'))),
    targets.map((k) => {
      const was = k === 'total' ? lastTotal : last[k] ?? 0, bad = P?.bad[k]
      return h('label', { class: 'budgetrow' + (k === 'total' ? ' total' : ''), 'data-id': k }, h('span', { class: 'who' }, targetName(k)), h('span', { class: 'hint' }, was > 0 ? t('budget.last', { amount: money(was) }) : ''),
        h('input', { type: 'text', inputmode: 'decimal', class: 'num', autocomplete: 'off', value: s[k], 'data-target': k, 'data-first': k in preset || null, 'aria-invalid': bad ? 'true' : null, oninput: (e) => { s[k] = e.target.value } }), bad && h('span', { class: 'bad', role: 'alert' }, t(bad)))
    }),
  ]
  const foot = () => [h('span', { class: 'gap' }), h('button', { class: 'btn accent', type: 'submit', id: 'keep' }, t('panel.save'))]
  openPanel(t('budget.edit'), make, { state, foot, fresh: () => boxes(targets.filter((k) => !(k in preset))) })
  P.submit = once(async () => {
    const r = await call('budgets.save', { items: P.state })
    if (r.wrong) return showBad(Object.fromEntries(r.wrong.map((w) => [w.target, w.key])))
    shutPanel()
    await load()
    say(t('budget.saved'))
  })
}
function showBad(bad) {
  P.bad = bad
  drawPanel()
  byId('panel').querySelector('[aria-invalid]')?.focus()
}
function once(work) {
  let busy = false
  return async () => {
    if (busy) return
    busy = true
    try { await work() } catch (e) { sayError(e) } finally { busy = false }
  }
}

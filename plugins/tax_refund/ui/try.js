// Trying out: what more money in each place would change, the to-dos made of it, and the papers to have ready.
const SIMS = ['pension_saving', 'irp', 'housing_sub', 'hometown', 'card_debit', 'card_credit', 'rent', 'person']
const simName = (key) => t(key === 'rent' || key === 'person' ? 'try.' + key : 'cat.' + key)
/** What stands under the last box of a pair. */
const SIM_HINTS = { irp: 'try.locked', hometown: 'try.give', card_credit: 'claims.card_dont' }
/** The parts of each box that change with an answer. */
const T = { rows: {}, sim: null }

function tryFrame() {
  T.rows = {}
  const sims = h('section', { class: 'sims' }, h('p', { class: 'sub' }, t('try.lead')), h('p', { class: 'warn', id: 'sim-over' }),
    h('div', { class: 'sim-grid' }, h('div', { class: 'sim-rows' }, SIMS.map(simRow)), h('aside', { id: 'sim-result', 'aria-live': 'polite' })))
  const lists = h('div', { class: 'lists' }, h('section', { id: 'todos' }), h('section', { id: 'docs' }))
  return S.phase === 'year' ? [sims, lists] : [h('div', { class: 'lists late' }, h('section', { id: 'docs' }), h('section', { id: 'todos' })), sims]
}
function simRow(key) {
  const set = (n) => { U.sim[key] = n; runSim() }
  const alone = h('p', { class: 'alone' }), state = h('p', { class: 'sub' })
  const box = key === 'person' ? h('input', { type: 'checkbox', checked: !!U.sim.person, onchange: (e) => set(e.target.checked ? 1 : null) }) : moneyBox(U.sim[key], set)
  box.id = 'sim-' + key
  const need = key !== 'person' && !key.startsWith('card') && btn(t('try.need'), () => { const n = T.sim?.fields.find((f) => f.key === key)?.need; if (n != null) { box.refill(n); set(n) } }, 'small', { id: 'need-' + key })
  const row = h('div', { class: 'sim' + (key === 'person' ? ' tick' : '') }, h('label', { for: box.id }, simName(key)), box.frame ?? box, need || h('span'), state, alone, SIM_HINTS[key] && h('p', { class: 'hint' }, t(SIM_HINTS[key])))
  T.rows[key] = { row, box, need, alone, state }
  return row
}

let simTurn = 0, simTimer
const simAdd = () => Object.fromEntries(Object.entries(U.sim).filter(([key, n]) => n > 0 && !T.sim?.fields.find((f) => f.key === key)?.off))
/** An answer to older amounts never covers a newer one. */
function runSim(ms = 250) {
  clearTimeout(simTimer)
  const mine = ++simTurn
  simTimer = setTimeout(async () => {
    try {
      const r = await call('simulate', { add: simAdd() })
      if (mine !== simTurn) return
      T.sim = r
      if (U.tab === 'try') paintSim()
    } catch (e) { if (mine === simTurn) sayError(e) }
  }, ms)
  paintKeep()
}
const shortText = (s) => s.kind === 'zero' ? t('sum.zero') : s.kind === 'no_income' ? t('sum.need_income') : t('try.' + (s.kind === 'tax_only' ? 'tax' : s.kind), { amount: shown(s.amount) })
function paintSim() {
  const sim = T.sim
  if (!sim || !byId('sim-result')) return
  for (const f of sim.fields) {
    const { row, box, need, alone, state } = T.rows[f.key], n = U.sim[f.key]
    row.classList.toggle('off', !!f.off)
    box.disabled = !!f.off
    if (need) need.hidden = !!f.off || !(f.need > 0)
    state.textContent = f.off?.key === 'why.year_over' ? '' : f.off ? noteText(f.off) : f.room != null ? t('try.room', { amount: shown(f.room) }) : ''
    alone.textContent = f.off || !(n > 0) ? '' : f.gain > 0 ? t('try.alone', { amount: shown(f.gain) }) : t('try.alone_none')
  }
  const line = (key, s) => h('div', { class: key }, h('span', { class: 'sub' }, t('try.' + key)), h('b', { class: 'num' }, shortText(s)))
  put('sim-result', line('now', sim.before), line('then', sim.after), h('p', { class: 'more', id: 'sim-more' }, sim.more > 0 ? t('try.more', { amount: shown(sim.more) }) : t('try.same')),
    h('div', { class: 'acts' }, btn(t('try.keep'), keepTodos, 'accent', { id: 'keep-todos' }), btn(t('try.clear'), clearSim, 'quiet', { id: 'sim-clear' })))
  paintKeep()
}
function paintKeep() {
  const add = simAdd()
  if (byId('keep-todos')) byId('keep-todos').disabled = S.phase !== 'year' || !Object.keys(add).some((k) => k !== 'person')
  if (byId('sim-clear')) byId('sim-clear').hidden = !Object.keys(U.sim).some((k) => U.sim[k] != null)
}
function clearSim() {
  U.sim = {}
  for (const [key, { box }] of Object.entries(T.rows)) key === 'person' ? box.checked = false : box.refill(null)
  T.rows.pension_saving.box.focus()
  runSim(0)
}
const keepTodos = once(async () => {
  const { person, ...add } = simAdd()
  const r = await call('todos.keep', { add })
  await load()
  saySaved(t('try.kept', { n: r.n }), r.undo)
})
function goSim(key) {
  goTab('try')
  T.rows[key]?.box.focus({ preventScroll: true })
  T.rows[key]?.row.scrollIntoView({ block: 'center', behavior: smooth() })
}

function drawTry() {
  byId('sim-over').textContent = S.phase === 'year' ? '' : t('why.year_over')
  byId('sim-over').hidden = S.phase === 'year'
  paintSim()
  runSim(0)
  drawTodos()
  drawDocs()
}

// ---------- to-dos ----------
function drawTodos() {
  put('todos', head(t('todo.title'), [t('todo.add'), () => openRecord('todo'), 'add-todo']),
    !S.todos.length && h('p', { class: 'empty' }, t('todo.empty')),
    S.todos.map((r) => h('div', { class: 'todo' + (r.done ? ' done' : ''), 'data-todo': r.id },
      h('input', { type: 'checkbox', checked: r.done, 'data-key': 'done-' + r.id, 'aria-label': `${t('field.done')}: ${veil(r.text)}`, onchange: (e) => setDone(r, e.target.checked) }),
      h('button', { type: 'button', class: 'what', 'data-key': 'todo-' + r.id, onclick: () => openRecord('todo', { id: r.id }) }, h('b', {}, veil(r.text)),
        h('span', { class: 'sub' }, r.due && h('span', {}, t('todo.due', { date: dateText(r.due) })), r.late && h('span', { class: 'warn' }, t('todo.late')), r.saves > 0 && h('span', {}, t('todo.saves', { amount: shown(r.saves) })))))))
}
const setDone = once(async (todo, on) => {
  try {
    const record = on && !!todo.category && todo.amount > 0 && todo.spend == null && await confirmAsk(t('todo.record_title'), t('todo.record_body', { name: t('cat.' + todo.category), amount: shown(todo.amount) }), t('todo.record'))
    const r = await call('todo.done', { id: todo.id, on, record })
    saySaved(t(record ? 'todo.recorded' : !on && todo.spend != null ? 'todo.stays' : 'panel.saved'), r?.undo)
  } finally { await load() }
})

// ---------- papers ----------
function drawDocs() {
  put('docs', h('header', {}, h('h2', {}, t('docs.title'))),
    !S.docs.length && h('p', { class: 'empty' }, t('docs.empty')),
    S.docs.map((d) => {
      const name = nameText(d.name), key = `${d.rec}-${d.doc}`
      return h('label', { class: 'doc' + (d.on ? ' done' : ''), 'data-doc': key }, h('input', { type: 'checkbox', checked: d.on, 'data-key': 'doc-' + key, 'aria-label': t('docs.check', { name: `${name}, ${t('doc.' + d.doc)}` }), onchange: async (e) => {
        try { await call('doc.set', { rec: d.rec, doc: d.doc, on: e.target.checked }) } catch (x) { sayError(x) }
        await load()
      } }), h('span', { class: 'what' }, h('b', {}, t('doc.' + d.doc)), h('span', { class: 'sub' }, name)))
    }))
}

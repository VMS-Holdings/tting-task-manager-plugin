// The first tab: the five numbers, the profit, what to look at, the AI's look at the month and the things to do.
const GROUPS = ['sales', 'purchase', 'cogs', 'labor', 'other']
const nameOf = (id) => t((GROUPS.includes(id) ? 'group.' : 'metric.') + id)
const listOf = (items) => new Intl.ListFormat(lang).format(items)
const putBtn = (extra) => btn(t('now.put'), openInput, 'small', extra)

function drawNow() {
  if (S.empty) return put('body', othersCard(), drawFirst())
  put('body',
    h('div', { class: 'five' }, S.cards.map(metricCard)), othersCard(), bandCard(),
    h('div', { class: 'pair' }, signalCard(), h('div', { class: 'stack' }, lookCard(), todoCard())))
}
const drawFirst = () => h('section', { class: 'first' },
  h('h1', {}, t('first.title')), h('p', { class: 'lead' }, t('first.body')),
  h('div', { class: 'starts' }, btn(t('sample.load'), loadSample, 'accent', { id: 'sample-load' }), btn(t('first.input'), openInput, '', { id: 'first-input' }), btn(t('first.by_hand'), () => openMonth(S.month), '', { id: 'first-hand' })),
  h('ul', { class: 'kinds', 'aria-hidden': 'true' }, ['sales', 'purchase', 'receivables', 'stock', 'labor'].map((id) => h('li', {}, h('span', {}, nameOf(id)), h('i')))))

const loadSample = once(async () => {
  if ((box.value.trim() || D) && !await confirmAsk(t('sample.replace_title'), t('sample.replace_body'), t('sample.replace'), true)) return
  if (D) leaveDraft()
  await dropText()
  U.month = null
  // The text to read is part of trying it, so it is shown above the numbers.
  U.open = true
  await run(() => call('sample.load'))
  scrollTo(0, 0)
})
const clearSample = once(async () => {
  const { own } = S.sample
  if (!await confirmAsk(t('sample.clear_title'), own ? t('sample.clear_own', { n: own }) : t('sample.clear_body'), t('sample.clear'), true)) return
  await run(async () => {
    await call('sample.clear')
    Object.assign(U, { month: null, open: false, applied: false })
    say(t('sample.cleared'))
  })
})

// ---------- the five numbers ----------
/** What changed since the month before: an arrow and numbers, no judgement in colour. */
function change(x) {
  if (x.show === 'last' && x.last != null) return h('span', { class: 'hint' }, t('now.last_total', { amount: money(x.last) }))
  if (x.show !== 'diff' || x.diff == null) return h('span', { class: 'hint' }, t('now.no_last'))
  if (!x.diff) return h('span', { class: 'hint' }, t('now.same'))
  return [h('span', { class: 'hint' }, t('now.vs')), ' ', h('b', {}, arrow(x.diff), ' ', x.rate == null ? money(x.diff, true) : percent(x.rate, true)), ' ', x.rate != null && h('span', { class: 'hint by' }, money(x.diff, true))]
}
const basis = (x) => x.as_of ? t('now.as_of', { date: dayName(x.as_of) }) : t('now.for_month', { month: shortMonth(S.month) })
function barsOf(name, bars) {
  const top = Math.max(...bars.map((b) => b.amount ?? 0), 1)
  const said = (b) => b.amount == null ? t('now.bar_none', { month: monthName(b.month) }) : t('now.bar', { month: monthName(b.month), amount: money(b.amount) })
  return h('span', { class: 'bars', role: 'img', 'aria-label': `${name}, ${t('now.six')}: ${bars.map(said).join(', ')}` }, bars.map((b) =>
    h('span', { class: b.month === S.month ? 'on' : '', 'data-tip': said(b) }, h('i', { class: b.amount == null ? 'none' : '', style: `height:${b.amount > 0 ? Math.max(6, Math.round(b.amount / top * 100)) : 0}%` }), h('em', {}, Number(b.month.slice(5, 7))))))
}
function metricCard(c) {
  const name = nameOf(c.id)
  const about = [
    c.labor_rate != null && t('now.labor_rate', { rate: percent(c.labor_rate) }),
    c.people != null && t('now.people', { n: c.people }),
    c.left_out > 0 && t('now.left_out', { n: c.left_out }),
    cameFrom(c.id),
  ].filter(Boolean).join(' · ')
  if (c.amount == null) return h('div', { class: 'metric', 'data-card': c.id }, h('span', { class: 'what' }, name), h('strong', { class: 'none' }, t('now.missing')), about && h('span', { class: 'hint' }, about), putBtn({ 'data-key': `put-${c.id}` }), barsOf(name, c.bars))
  const text = money(c.amount)
  return h('button', { class: 'metric', type: 'button', 'data-card': c.id, onclick: () => goTo(GROUPS.includes(c.id) ? { tab: 'profit', group: c.id } : { tab: c.id }) },
    h('span', { class: 'what' }, name, svg('right', 14)), h('strong', { class: text.length > 15 ? 'tiny' : text.length > 12 ? 'less' : '' }, text), h('span', { class: 'hint' }, basis(c)),
    h('span', { class: 'change' }, change(c)), about && h('span', { class: 'about' }, about), barsOf(name, c.bars))
}

/** What a mark of a chart stands for. It is also in the name of the chart. */
const tipOf = (e) => e.target.closest?.('[data-tip]')
addEventListener('pointerover', (e) => {
  const at = tipOf(e), tip = byId('tip')
  tip.hidden = !at
  if (!at) return
  tip.textContent = at.dataset.tip
  const r = at.getBoundingClientRect(), w = tip.offsetWidth
  tip.style.left = `${Math.max(8, Math.min(innerWidth - w - 8, r.left + r.width / 2 - w / 2))}px`
  tip.style.top = `${r.top > tip.offsetHeight + 12 ? r.top - tip.offsetHeight - 6 : r.bottom + 6}px`
})
document.documentElement.addEventListener('pointerleave', () => { byId('tip').hidden = true })
addEventListener('scroll', () => { byId('tip').hidden = true }, { passive: true, capture: true })

// ---------- the profit ----------
const COSTS = ['cogs', 'labor', 'other']
function bandCard() {
  const p = S.profit
  const missing = p.missing.length > 0
  return h('section', { class: 'card band', id: 'profit-band' },
    h('div', { class: 'result' }, h('h2', {}, t('profit.title')),
      p.value == null ? h('strong', { class: 'none' }, t('now.missing')) : h('strong', { class: money(p.value).length > 14 ? 'less' : '' }, money(p.value), p.value < 0 && h('span', { class: 'tag strong' }, t('profit.loss'))),
      p.margin != null && h('span', {}, t('profit.margin', { rate: percent(p.margin) })), p.value != null && h('span', { class: 'change' }, change(p))),
    h('div', { class: 'parts' },
      missing && h('div', { class: 'gone' }, h('p', {}, t('profit.missing', { names: listOf(p.missing.map(nameOf)) })), h('div', { class: 'bar' }, putBtn({ 'data-key': 'put-profit' }), p.missing.map((g) => btn(t('profit.none_of', { name: nameOf(g) }), () => setNone(g), 'small', { 'data-key': `none-${g}` })))),
      !missing && p.sales > 0 && bandOf(p),
      h('dl', { class: 'sum' + (money(p.sales ?? 0).length > 14 ? ' long' : '') }, ['sales', ...COSTS].map((g) => h('div', {}, h('dt', {}, h('i', { class: g }), nameOf(g)), h('dd', {}, p[g] == null ? t('now.missing') : (g === 'sales' ? '' : '− ') + money(p[g])))),
        h('div', {}, h('dt', {}, h('i', { class: 'left' }), t('profit.title')), h('dd', {}, p.value == null ? t('now.missing') : `= ${money(p.value)}`))),
      h('p', { class: 'hint' }, t('profit.how'), ' ', t('top.vat'))))
}
/** Sales as one bar, cut into the costs and what is left. With a loss the costs are longer than the sales. */
function bandOf(p) {
  const all = [...COSTS.map((g) => [g, nameOf(g), Math.max(0, p[g])]), ['left', t('profit.title'), Math.max(0, p.value)]].filter(([, , v]) => v > 0)
  return h('div', { class: 'cut', 'aria-hidden': 'true' }, all.map(([g, name, v]) => h('i', { class: g, style: `flex-grow:${v}`, 'data-tip': `${name} ${money(v)} (${percent(Math.round(v / p.sales * 1000))})` })))
}
const setNone = once((group) => run(() => call('none.set', { month: S.month, group, on: true })))

// ---------- what to look at ----------
const signalText = (s) => s.text + (s.more > 0 ? ` ${t('sig.more', { n: s.more })}` : '')
const signalCard = () => h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('signals.title')), S.signals.length > 0 && h('span', { class: 'count num' }, S.signals.length)),
  S.signals.length ? h('ul', { class: 'signals' }, S.signals.map((s) => h('li', { 'data-id': s.id }, h('button', { type: 'button', 'data-signal': s.id, onclick: () => goTo(s.to) }, h('span', {}, signalText(s)), svg('right', 14)))))
    : h('p', { class: 'empty' }, t('signals.empty')))
/** Opens the place a number or a line is about. */
function goTo({ tab, group, key }) {
  U.tab = tab
  if (group) U.groups.add(group)
  if (tab === 'receivables' || tab === 'stock') Object.assign(U.list[tab], { find: '', only: null })
  draw()
  byId('tab-' + tab)?.focus({ preventScroll: true })
  scrollTo(0, 0)
  const at = !group ? `[data-line="${CSS.escape(key ?? '')}"]` : key ? `[data-line="${CSS.escape(`${group}:${key}`)}"]` : `[data-line="${group}"]`
  if (group || key) reveal(document.querySelector(at) ?? document.querySelector(`[data-line="${group}"]`))
}

// ---------- the AI's look at the month ----------
const lookNow = once(async () => {
  if (!S.signals.length) return say(t('signals.empty'))
  await run(() => call('look', { month: S.month }))
})
function lookCard() {
  const l = S.look, busy = S.looking
  const go = (key, cls = '') => btn(busy ? [spin(), t('look.making')] : t(key), lookNow, cls, { id: 'look', disabled: busy })
  const failed = S.look_failed && !busy
  return h('section', { class: 'card look' }, h('header', {}, h('h2', {}, t('look.title'))),
    failed && h('p', { class: 'note', role: 'alert' }, t('look.failed')),
    !l && [h('p', { class: 'empty' }, t('look.lead')), h('div', { class: 'bar' }, go(failed ? 'look.retry' : 'look.make', 'accent'))],
    l && [
      l.old && h('p', { class: 'note' }, t('look.old')),
      h('div', { class: 'said-of' + (l.old ? ' old' : '') }, h('p', { class: 'summary' }, l.summary), h('ol', { class: 'acts' }, l.acts.map((a, n) => h('li', { 'data-act': n, 'data-id': n },
        h('h3', {}, a.title), h('p', {}, a.why), h('p', { class: 'do' }, h('span', { class: 'hint' }, t('look.do')), ' ', a.do),
        h('div', { class: 'from' }, h('span', { class: 'hint' }, t('look.from')), a.signals.map((s) => link(signalText(s), () => goTo(s.to)))),
        btn(a.kept ? [svg('check', 14), t('look.kept')] : [svg('plus', 14), t('look.keep')], () => run(() => call('look.keep', { month: S.month, n })), 'small', { 'data-keep': n, disabled: a.kept }))))),
      h('div', { class: 'bar' }, go(failed ? 'look.retry' : 'look.again', l.old || failed ? 'accent' : ''))],
    h('p', { class: 'hint' }, t('look.sent')))
}

// ---------- the things to do ----------
function todoCard() {
  const left = S.todos.filter((x) => !x.done), done = S.todos.filter((x) => x.done)
  const line = (x) => h('li', { class: x.done ? 'done' : '', 'data-id': x.id },
    h('input', { type: 'checkbox', checked: x.done, 'aria-label': t('todo.finish', { title: x.title }), 'data-key': `todo-${x.id}`, onchange: (e) => run(() => call('todo.update', { id: x.id, done: e.target.checked })) }),
    h('div', {}, h('p', {}, x.title), x.body && h('p', { class: 'hint' }, x.body)), icoBtn('edit', `${t('todo.edit')}: ${x.title}`, () => openTodo(x), { 'data-key': `edit-${x.id}` }))
  return h('section', { class: 'card', id: 'todos' }, h('header', {}, h('h2', {}, t('todo.title')), btn([svg('plus', 14), t('todo.add')], () => openTodo(), 'small', { id: 'todo-add' })),
    left.length ? h('ul', {}, left.map(line)) : h('p', { class: 'empty' }, t('todo.empty')),
    done.length > 0 && [h('button', { class: 'fold', type: 'button', 'data-key': 'todo-done', 'aria-expanded': String(U.doneOpen), onclick: () => { U.doneOpen = !U.doneOpen; still(draw) } }, svg(U.doneOpen ? 'down' : 'right'), t('todo.done', { n: done.length })), U.doneOpen && h('ul', {}, done.map(line))])
}
function openTodo(x) {
  const boxes = () => ({ title: x?.title ?? '', body: x?.body ?? '' })
  openPanel(t(x ? 'todo.edit' : 'todo.new'), (s) => [
    field('title', t('todo.field_title'), textBox(s, 'title', { maxlength: 80 })),
    field('body', t('todo.field_body'), h('textarea', { rows: 5, 'data-key': 'f-body', maxlength: 300, value: s.body, oninput: (e) => { s.body = e.target.value } })),
  ], { state: boxes(), now: x && (() => { const found = S.todos.find((y) => y.id === x.id); x = found ?? x; return found ? boxes() : null }), foot: () => [x && !P.gone && btn(t('todo.delete'), once(async () => {
    if (await confirmAsk(t('todo.delete_title'), x.title, t('todo.delete'), true)) await deleting('todo.delete', { ids: [x.id] }, 'todo.deleted')
  }), 'danger', { id: 'delete' }), gap(), keepBtn()], submit: () => saving(x && !P.gone ? 'todo.update' : 'todo.add', (s, p) => ({ ...s, ...(ofRow(x, p) || { month: S.month }) }))() })
}

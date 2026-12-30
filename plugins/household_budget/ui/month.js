// One month: the sums, the budgets, the categories, the look at the month and the entries by day.
function drawBanner() {
  const on = S.sample.entries + S.sample.budgets > 0
  put('banner', on && h('div', { class: 'banner' }, h('span', {}, t('sample.banner')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear' })))
}
async function clearSample() {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body', { n: S.sample.entries }), t('sample.clear'), true)) return
  await run(() => call('sample.clear'))
}

function drawFirst() {
  const first = S.empty
  byId('app').classList.toggle('first', first)
  put('hero', first && [h('h1', {}, t('first.title')), h('p', { class: 'lead' }, t('first.body'))])
  put('below', first && [
    h('div', { class: 'tries' }, ['a', 'b', 'c'].map((k) => h('button', { class: 'try', type: 'button', disabled: !!U.reading, onclick: () => { setText(t('first.try_' + k)); keepDraft(); box.focus() } }, t('first.try_' + k)))),
    offersCard(),
    h('div', { class: 'start' },
      h('div', {}, btn(t('first.sample'), () => run(() => call('sample.load')), '', { id: 'sample' }), h('p', { class: 'hint' }, t('first.sample_hint'))),
      h('label', { class: 'currency' }, t('currency.label'), currencySelect(async (v) => { await run(() => call('currency.set', { currency: v })); if (U.preview) { U.preview = null; drawPreview() } }))),
  ])
}
const CURRENCIES = ['KRW', 'JPY', 'USD', 'EUR', 'CNY', 'BRL']
const currencySelect = (onpick) => select(S.currency, CURRENCIES.map((c) => [c, currencyName(c)]), onpick, { id: 'currency' })

function drawMonth() {
  if (S.empty) return put('month')
  const m = S.month
  put('month',
    h('nav', { class: 'when' },
      icoBtn('left', t('month.before'), () => goMonth(-1), { id: 'before' }), h('h2', {}, monthName(m.month)), icoBtn('right', t('month.after'), () => goMonth(1), { id: 'after' }),
      m.month !== S.this_month && btn(t('month.this'), () => { U.month = null; U.filter = null; load() }, 'small', { id: 'this' })),
    sums(m),
    h('div', { class: 'cols' }, h('div', { class: 'col' }, budgetCard(m), catCard(m)), h('div', { class: 'col' }, offersCard(), lookCard(), entryList())))
}
function goMonth(by) { U.month = monthShift(S.month.month, by); U.filter = null; U.allOffers = false; load() }

function sums(m) {
  const c = m.compare
  const than = !c ? t('compare.none')
    : c.diff === 0 ? t('compare.same')
    : t(`compare.${c.same_days ? 'days' : 'month'}_${c.diff > 0 ? 'more' : 'less'}`, { amount: money(Math.abs(c.diff)) }) + (c.percent == null ? '' : ` (${c.diff > 0 ? '+' : '-'}${percent(c.percent)})`)
  return h('section', { class: 'sums' },
    h('div', { class: 'spend' }, h('span', { class: 'name' }, t('sum.spend')), h('strong', { id: 'spend' }, money(m.spend)), h('span', { class: 'sub' }, than)),
    h('dl', {},
      h('div', {}, h('dt', {}, t('sum.income')), h('dd', {}, money(m.income))),
      h('div', {}, h('dt', {}, t('sum.net')), h('dd', {}, money(m.net))),
      m.forecast != null && h('div', {}, h('dt', {}, t('sum.forecast')), h('dd', {}, money(m.forecast)))))
}

function budgetCard(m) {
  const edit = btn(t('budget.edit'), () => openBudgets(), 'small', { id: 'budgets' })
  if (!m.bars.length) return h('section', { class: 'card' }, h('header', {}, h('h3', {}, t('budget.title'))), h('p', { class: 'empty' }, t('budget.empty')), edit, plannedLine())
  const alone = !m.bars.some((b) => b.target === 'total')
  return h('section', { class: 'card' }, h('header', {}, h('h3', {}, t('budget.title')), edit), alone && plannedLine(), m.bars.map((b) => {
    const name = b.target === 'total' ? t('budget.total') : catName(b.target)
    const state = b.over ? t('budget.over', { amount: money(-b.left) }) : t('budget.left', { amount: money(b.left) })
    return h('div', { class: 'budget' + (b.over ? ' over' : '') + (b.target === 'total' ? ' total' : '') },
      h('div', { class: 'line' }, h('span', { class: 'who' }, name), h('span', { class: 'pct' }, percent(b.percent)), h('span', { class: 'state' }, state)),
      h('div', { class: 'track' }, h('div', { class: 'fill', style: `width:${Math.min(100, b.percent)}%` }), m.now && h('i', { class: 'today', style: `left:${m.now.percent}%`, title: t('budget.today') }, b.target === 'total' && h('em', {}, t('budget.today')))),
      h('div', { class: 'line sub' }, h('span', {}, t('budget.of', { spent: money(b.spent), budget: money(b.budget) })), b.target === 'total' && m.a_day != null && h('span', {}, t('budget.a_day', { amount: money(m.a_day) }))),
      b.target === 'total' && plannedLine())
  }))
}

const filtered = (f) => S.entries.filter((e) => f.category ? e.type !== 'income' && e.category === f.category : e.type !== 'income' && sameMemo(e.memo) === sameMemo(f.memo))
const sameMemo = (x) => x.toLowerCase().split(/\s+/).filter(Boolean).join(' ')
function setFilter(f) { U.filter = f; drawMonth() }
function catCard(m) {
  if (!m.cats.length) return null
  const top = Math.max(...m.cats.map((c) => c.amount), 1)
  return h('section', { class: 'card' }, h('header', {}, h('h3', {}, t('cats.title'))), m.cats.map((c) => {
    const on = U.filter?.category === c.id
    return h('button', { class: 'cat', type: 'button', 'aria-pressed': String(on), 'data-cat': c.id, onclick: () => setFilter(on ? null : { category: c.id }) },
      h('span', { class: 'line' }, h('span', { class: 'who' }, catName(c.id)), h('span', { class: 'state' }, money(c.amount)), h('span', { class: 'pct' }, c.percent == null ? '-' : percent(c.percent))),
      c.percent != null && h('span', { class: 'track' }, h('span', { class: 'fill', style: `width:${Math.max(1, Math.round(c.amount / top * 100))}%` })))
  }))
}

// ---------- the look at the month ----------
function lookCard() {
  const look = S.look, busy = U.looking || S.looking
  const now = S.month.month === S.this_month
  const go = (text, cls = 'small') => btn(text, askLook, cls, { id: 'look' })
  const head = (...more) => h('header', {}, h('h3', {}, t(now ? 'look.title' : 'look.title_past')), more)
  const card = (...x) => h('section', { class: 'card look', 'aria-busy': busy ? 'true' : null }, x)
  if (busy) return card(head(h('span', { class: 'sub row1' }, spin(), t('look.busy'))), h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  if (!S.enough) return card(head(), h('p', { class: 'empty' }, t('look.few', { n: S.enough_at })))
  if (!look) return card(head(), h('p', { class: 'empty' }, t('look.body')), go(t(now ? 'look.go' : 'look.go_past'), 'accent'))
  const redo = look.changed ? go(t('look.again')) : look.by === 'facts' && look.cards.length ? go(t('look.retry')) : null
  const why = look.changed ? t('look.changed') : look.by === 'facts' && look.cards.length ? t('look.no_model') : ''
  return card(head(), (why || redo) && h('div', { class: 'note' }, h('span', {}, why), redo),
    look.cards.length ? h('ol', { class: 'facts' + (look.changed ? ' old' : '') }, look.cards.map((c) => factCard(c, now))) : h('p', { class: 'empty' }, t('look.nothing')))
}
const COUNTS = ['percent', 'gone', 'count']
function factCard(c, now) {
  const vars = { category: c.category && catName(c.category), memo: c.memo ?? '' }
  for (const [k, v] of Object.entries(c.nums)) vars[k] = k === 'percent' || k === 'gone' ? percent(v) : COUNTS.includes(k) ? v : v == null ? '' : money(v)
  const nums = [t(`fact.${c.kind}.${c.kind === 'category_rise' && !now ? 'past' : 'nums'}`, vars), c.kind === 'pace_over' && c.nums.a_day != null && t('budget.a_day', { amount: vars.a_day })].filter(Boolean)
  const act = c.action === 'budget' ? btn(t('look.set_budget'), () => openBudgets({ [c.category]: c.nums.suggest }), 'small')
    : c.action === 'entries' ? btn(t(c.kind === 'pace_over' ? 'look.all' : 'look.entries'), () => { setFilter(c.memo ? { memo: c.memo } : c.category ? { category: c.category } : null); byId('entries')?.scrollIntoView({ behavior: 'smooth', block: 'start' }) }, 'small') : null
  return h('li', {}, h('p', { class: 'why' }, c.sentence ?? t(`fact.${c.kind}.text`, vars)), h('p', { class: 'nums' }, nums.join(' · ')),
    c.group && h('p', { class: 'nums' }, t('look.group', { label: c.group.label, n: c.group.count, amount: money(c.group.sum) })), act)
}
async function askLook() {
  const month = S.month.month
  U.looking = true
  drawMonth()
  try { await call('look', { month }) } catch (e) { sayError(e) }
  U.looking = false
  await load()
}

// ---------- the entries ----------
function entryList() {
  const f = U.filter, rows = f ? filtered(f) : S.entries
  const days = Map.groupBy ? Map.groupBy(rows, (e) => e.date) : rows.reduce((m, e) => m.set(e.date, [...(m.get(e.date) ?? []), e]), new Map())
  const sum = (list, side) => list.filter((e) => sideOf(e.type) === side).reduce((n, e) => n + (e.type === 'refund' ? -e.amount : e.amount), 0)
  return h('section', { class: 'card entries', id: 'entries' },
    h('header', {}, h('h3', {}, f ? t('list.only', { name: f.category ? catName(f.category) : f.memo }) : t('list.title')), f && btn(t('list.all'), () => setFilter(null), 'small', { id: 'all' })),
    !rows.length && h('p', { class: 'empty' }, t(f ? 'list.none_here' : 'list.none')),
    [...days].map(([day, list]) => h('div', { class: 'day' },
      h('div', { class: 'dayhead' }, h('b', {}, dayName(day)), h('span', {}, [
        list.some((e) => e.type !== 'income') && `${t('sum.spend')} ${money(sum(list, 'expense'))}`,
        list.some((e) => e.type === 'income') && `${t('sum.income')} ${money(sum(list, 'income'))}`].filter(Boolean).join(' · '))),
      list.map((e) => h('button', { class: 'entry' + (U.fresh.has(e.id) ? ' fresh' : ''), type: 'button', 'data-id': e.id, onclick: () => openEntry(e) },
        h('span', { class: 'memo' }, e.memo || catName(e.category), e.type === 'refund' && h('span', { class: 'tag' }, t('type.refund'))),
        h('span', { class: 'sub' }, [catName(e.category), e.method && t('method.' + e.method), e.time].filter(Boolean).join(' · ')),
        h('span', { class: 'num ' + e.type }, money(e.type === 'expense' ? -e.amount : e.amount, true)))))))
}

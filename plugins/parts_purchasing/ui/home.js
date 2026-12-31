// The first screen: how much stands at each step, what to do now, what is short and how it went lately.
const TODO_TONE = { delivery_late: 'late', reply_late: 'late', waiting: 'wait', to_pick: 'sea', to_count: 'wait', to_send: '' }

/** Whether the person asked for all there is to do. */
const ALL_TODO = { on: false }

/** Opens a list with only what the number counted. */
function goFiltered(tab, filter = {}) {
  Object.assign(filterOf(tab), { text: '', state: '', flag: '', from: null, to: null, closed: false, n: 50, ...filter })
  go(tab)
}
function stageBox(tab, name, n, parts) {
  const hot = parts.some((p) => p.bad && p.n > 0)
  return h('div', { class: 'stage' + (hot ? ' hot' : ''), 'data-id': tab },
    h('button', { class: 'big', type: 'button', onclick: () => goFiltered(tab) }, h('b', {}, comma(n)), h('span', {}, name)),
    h('div', { class: 'parts-of' }, parts.map((p) => h('button', { type: 'button', class: p.n > 0 ? (p.bad ? 'bad' : null) : 'none', onclick: () => goFiltered(tab, p.filter) }, h('span', {}, p.name), h('b', {}, comma(p.n))))))
}
function todoRow(x) {
  const end = x.kind === 'to_pick' ? t('home.n_quotes', { n: x.n }) : ['delivery_late', 'reply_late'].includes(x.kind) ? t('home.days_late', { n: x.days }) : x.kind === 'waiting' ? (x.days > 0 ? t('home.days_waiting', { n: x.days }) : t('home.today')) : ''
  return h('li', { 'data-id': x.place }, h('button', { class: 'todo', type: 'button', 'data-todo': x.kind, onclick: () => go(x.place) },
    state(t('home.todo.' + x.kind), TODO_TONE[x.kind]), h('span', { class: 'duo' }, h('span', { class: 'strong clip' }, `${x.number} ${x.ship.name}`), h('span', { class: 'sub clip' }, x.title)),
    h('span', { class: 'sub num' + (TODO_TONE[x.kind] === 'late' ? ' late strong' : '') }, end)))
}
const lowRow = (x) => h('li', { 'data-id': `${x.part_id}-${x.ship.id}` }, h('button', { class: 'todo', type: 'button', onclick: () => goPart(x.part_id, x.ship.id) },
  h('span', { class: 'mark', 'aria-hidden': 'true' }), h('span', { class: 'duo' }, h('span', { class: 'strong clip' }, x.name), h('span', { class: 'sub clip' }, x.weight === 'normal' ? x.ship.name : `${x.ship.name}, ${code('weight', x.weight)}`)),
  h('span', { class: 'num' }, t('home.now'), ' ', h('b', { class: 'late' }, qty(x.qty)), ' ', h('span', { class: 'sub' }, t('home.least', { n: qty(x.min, x.unit) })))))

function halfYear(rows) {
  const top = Math.max(1, ...rows.flatMap((r) => [r.requests, r.orders]))
  const month = (m) => new Intl.DateTimeFormat(lang, { month: 'short' }).format(dayOf(m + '-01'))
  const bar = (n) => h('i', { style: `height:${Math.round((n / top) * 34)}px` })
  return h('section', {}, h('div', { class: 'bars-head' }, h('h2', {}, t('home.half_year')), h('span', { class: 'gap' }), h('span', { class: 'key' }, t('home.requests')), h('span', { class: 'key two' }, t('home.orders'))),
    h('ul', { class: 'bars' }, rows.map((r) => { const says = t('home.month_says', { month: month(r.month), requests: r.requests, orders: r.orders }); return h('li', { title: says }, h('span', { class: 'pair', role: 'img', 'aria-label': says }, bar(r.requests), bar(r.orders)), h('span', { 'aria-hidden': 'true' }, month(r.month))) })))
}
function monthMeter({ due, done }) {
  return h('section', {}, h('h2', {}, t('home.month')), due > 0 && h('div', { class: 'meter' }, h('i', { style: `width:${(done / due) * 100}%` })),
    h('span', { class: 'sub' }, due > 0 ? t('home.month_done', { due, done }) : t('home.month_none')))
}

/** The way of a part from the shelf that lacks it to the ship that gets it. */
function wayArt() {
  const at = [60, 170, 280, 390, 500], names = ['low', 'request', 'quote', 'order', 'delivery'].map((k) => (k === 'low' ? t('home.low_step') : code('step', k)))
  const art = picture(560, 128, `<path d="M20 118h520" stroke="var(--sea-line)" stroke-width="2" stroke-dasharray="2 7" stroke-linecap="round"/>
${at.map((x, i) => `<circle cx="${x}" cy="118" r="7" fill="var(${i < 4 ? '--sea' : '--go-fill'})"/>`).join('')}
<g stroke="var(--sea)" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round"><path d="M34 44h52v48H34z" fill="var(--sea-soft)"/><path d="M34 68h52"/><path d="M41 54h9v14h-9zM55 58h9v10h-9z" fill="var(--panel)"/><path d="M41 80h9v12h-9z" fill="var(--panel)"/><path d="M58 92V80h9v12M73 92V80h7" stroke-dasharray="2 4"/><circle cx="86" cy="44" r="8" fill="var(--late-fill)" stroke="var(--bg)"/>
<path d="M150 36h34l8 8v48h-42z" fill="var(--panel)"/><path d="M158 56h22M158 66h22M158 76h12"/>
<path d="M280 38v50M264 90h32M254 50h52"/><path d="m254 50-9 20a10 10 0 0 0 18 0zM306 50l-9 20a10 10 0 0 0 18 0z" fill="var(--sea-soft)"/>
<path d="M368 40h36l8 8v44h-44z" fill="var(--panel)"/><path d="m378 70 8 8 16-18" stroke="var(--go-fill)"/>
<path d="M456 76h88l-12 20h-64z" fill="var(--sea)"/><path d="M470 76V60h32l12 16" fill="var(--sea-soft)"/><path d="M484 60V44h10v16" fill="var(--panel)"/><path d="M516 60h14v16h-14z" fill="var(--wait-fill)" stroke="none"/></g>`)
  return h('div', { class: 'way' }, art, h('ol', {}, names.map((n) => h('li', {}, n))))
}

const loadSample = () => act(async () => { await call('sample.load') })
async function clearSample() {
  let n
  try { n = await call('sample.count') } catch (e) { return sayError(e) }
  const body = [t('home.clear_body', { n: n.documents }), n.moves > 0 && t('home.clear_moves', { n: n.moves })].filter(Boolean).join(' ')
  if (await confirmAsk(t('home.clear_title'), body, t('home.clear_sample'), true) && await act(() => call('sample.clear'))) say(t('home.cleared'))
}

SCREENS.home = {
  load: () => call('home', { ship: U.ship, all: ALL_TODO.on }),
  draw(d) {
    if (F.empty) return [topBar(t('nav.home')), h('div', { class: 'scroll whole' }, emptyBox(t('home.empty'), [btn(t('home.load_sample'), loadSample, 'main', { id: 'load-sample' }), btn(t('home.add_ship'), () => shipWin({ done: () => go('stock') }), 'tall')], wayArt()))]
    const { request: r, quote: q, order: o, delivery: v } = d
    const today = new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', weekday: 'long' }).format(dayOf(F.today))
    return [
      topBar(t('nav.home'), h('span', { class: 'sub' }, today), h('span', { class: 'gap' }),
        btn([svg('spark'), t('home.paste_request')], () => pasteRequest(), '', { id: 'paste-request' }), btn([svg('plus'), t('home.new_request')], () => requestWin(), '', { id: 'new-request' })),
      F.sample > 0 && h('div', { class: 'strip' }, h('span', {}, t('home.sample')), h('span', { class: 'gap' }), btn(t('home.clear_sample'), clearSample, '', { id: 'clear-sample' })),
      h('div', { class: 'scroll' }, h('div', { class: 'board' },
        h('div', { class: 'stages' },
          stageBox('requests', t('home.stage.request'), r.n, [{ name: t('home.part.urgent'), n: r.urgent, filter: { flag: 'urgent' } }, { name: t('home.part.waiting'), n: r.waiting, filter: { state: 'waiting' } }, { name: t('home.part.to_close'), n: r.to_close, filter: { flag: 'to_close' } }]),
          stageBox('quotes', t('home.stage.quote'), q.n, [{ name: t('home.part.to_send'), n: q.to_send, filter: { state: 'draft' } }, { name: t('home.part.reply_late'), n: q.reply_late, bad: true, filter: { flag: 'reply_late' } }, { name: t('home.part.to_pick'), n: q.to_pick, filter: { flag: 'to_pick' } }]),
          stageBox('orders', t('home.stage.order'), o.n, [{ name: t('home.part.needs_approval'), n: o.needs_approval, filter: { flag: 'needs_approval' } }, { name: t('home.part.to_send'), n: o.to_send, filter: { flag: 'to_send' } }, { name: t('home.part.answer_late'), n: o.answer_late, bad: true, filter: { flag: 'answer_late' } }]),
          stageBox('deliveries', t('home.stage.delivery'), v.n, [{ name: t('home.part.late'), n: v.late, bad: true, filter: { flag: 'delivery_late' } }, { name: t('home.part.to_count'), n: v.to_count, filter: { state: 'arrived' } }])),
        h('div', {},
          h('section', { class: 'pane' }, h('header', {}, h('h2', {}, t('home.now_do'))), d.todo.length ? h('ul', { class: 'lines', id: 'todo' }, d.todo.map(todoRow)) : h('p', { class: 'nothing' }, t('home.todo_none')),
            d.todo_more > 0 && h('p', { class: 'after' }, link(t('home.todo_more', { n: d.todo_more }), () => { ALL_TODO.on = true; reread() }, { id: 'todo-more' }))),
          h('section', { class: 'pane' }, h('header', {}, h('h2', {}, t('home.low')), d.low_n > 0 && h('span', { class: 'sub num' }, t('home.low_n', { n: d.low_n })), h('span', { class: 'gap' }), d.low_n > 0 && btn(t('home.fill'), () => needsWin(U.ship), '', { id: 'needs' })),
            d.low.length ? h('ul', { class: 'lines', id: 'low' }, d.low.map(lowRow)) : h('p', { class: 'nothing' }, t('home.low_none')),
            d.low_n > d.low.length && h('p', { class: 'after' }, link(t('home.low_all'), () => { Object.assign(STOCK, { text: '', low: true, weight: '', place: '', gear: '' }); go('stock') }))))),
      h('div', { class: 'month' }, monthMeter(d.month), halfYear(d.half_year))),
    ]
  },
}

// The stock reports: the table of a market, the stock that is open beside it, the quant models and the watchlist.
const SIGNALS = ['technical', 'fundamental', 'quant', 'flows', 'news', 'rs']
const UV_INSTALL = 'https://docs.astral.sh/uv/getting-started/installation/'
let status = null
let market = null
let date = ''
let report = null
let filter = 'all'
let selected = null
let first = null // the stock that opens by itself
let stock = null
let paper = null
let openModel = null
let unread = ''
let watchError = '' // said in the detail, which is drawn anew

function drawStatic() {
  setEast()
  for (const node of document.querySelectorAll('[data-t]')) node.textContent = t(node.dataset.t)
  for (const node of document.querySelectorAll('[data-label]')) node.setAttribute('aria-label', t(node.dataset.label))
  for (const [id, key] of [['w-ticker', 'ui.ticker_placeholder'], ['w-note', 'ui.note_placeholder'], ['m-deps', 'ui.deps_placeholder']]) byId(id).placeholder = t(key)
}

function drawAll() {
  say('unread', unread)
  drawFilters()
  if (status) drawStatus()
  drawTable()
  drawDetail()
  desk.render()
}

const drawFilters = () => put('filters', ['all', 'bull', 'bear', 'watch'].map((f) =>
  el('button', { type: 'button', class: f === filter ? 'on' : '', 'aria-pressed': f === filter, 'data-id': f, text: t('ui.filter_' + f), onclick: () => { filter = f; drawFilters(); drawTable() } })))

const running = () => status?.job ?? null
const marketsOf = (s) => Object.entries(s.schedule).filter(([, v]) => v.selected).map(([m]) => m)

function drawStatus() {
  const s = status
  const markets = marketsOf(s)
  put('markets', markets.map((m) =>
    el('button', { type: 'button', class: m === market ? 'on' : '', 'aria-pressed': m === market, 'data-id': m, text: t('market.' + m), onclick: () => { market = m; date = ''; selected = null; stock = null; drawStatus(); loadReport() } })))
  byId('markets').hidden = markets.length < 2
  const job = running()
  const runBtn = byId('run')
  runBtn.disabled = !!job
  runBtn.textContent = job ? t('ui.running', { market: t('market.' + job.market), stage: t('stage.' + job.stage, { done: job.done, total: job.total }) }) : t('ui.run_now')
  const dates = s.reports.filter((r) => r.market === market).map((r) => r.date)
  put('date', dates.map((d) => el('option', { value: d, text: day(d), selected: d === (date || dates[0]) })))
  const next = s.schedule[market]?.next
  byId('sub').textContent = next && !job ? t('ui.next_run', { market: t('market.' + market), time: when(next) }) : ''
  const last = s.last?.[market]
  say('failed', last && !last.ok ? t('ui.last_failed', { market: t('market.' + market), error: reason(last.error) }) : '')
  const lacking = s.tools && (!s.tools.git || !s.tools.uv)
  const [before, after] = lacking ? t('ui.no_tools', { command: '\u0000' }).split('\u0000') : []
  put('banner', lacking ? [before, el('code', { text: UV_INSTALL }), after] : [])
  byId('banner').hidden = !lacking
  drawWatch()
  drawModels()
}

function rows() {
  const watch = new Set((status?.watchlist ?? []).map((w) => w.ticker))
  let items = report?.items ?? []
  if (filter === 'bull') items = items.filter((r) => r.composite >= 2).sort((a, b) => b.composite - a.composite)
  if (filter === 'bear') items = items.filter((r) => r.composite <= -2).sort((a, b) => a.composite - b.composite)
  if (filter === 'watch') items = items.filter((r) => watch.has(r.ticker))
  return { items, watch }
}

function drawTable() {
  marked()
  const has = !!report && report.market === market
  byId('report').hidden = !has
  byId('no-report').hidden = has || !status || !!unread
  if (!has) {
    byId('no-report').textContent = t('ui.no_report', { market: t('market.' + market), count: status?.universe_size ?? 100 })
    return
  }
  byId('table').tHead.replaceChildren(el('tr', {},
    el('th', { text: '#' }), el('th', { class: 'l', text: t('report.stock') }), el('th', { text: t('report.price') }), el('th', { text: t('report.change') }),
    ...SIGNALS.map((k) => el('th', { class: 'c', title: t('signal.' + k), text: t('short.' + k) })),
    el('th', { class: 'l', text: t('report.total') })))
  const { items, watch } = rows()
  byId('table').tBodies[0].replaceChildren(...items.map((r) => el('tr', { class: r.ticker === selected ? 'sel' : '', 'data-id': r.ticker, onclick: (e) => { if (!e.target.closest('button')) select(r.ticker) } },
    el('td', { class: 'muted', text: String(r.rank) }),
    el('td', { class: 'l' }, el('div', { class: 'name' },
      el('button', { type: 'button', title: r.name, 'aria-current': r.ticker === selected, onclick: () => select(r.ticker) }, watch.has(r.ticker) ? el('span', { class: 'star', text: '★' }) : null, r.name), el('small', { text: r.ticker }))),
    el('td', { text: money(r.price, r.currency) }),
    el('td', { class: dir(r.change_pct), text: pct(r.change_pct) }),
    ...SIGNALS.map((k) => el('td', { class: 'c' }, sigEl(r.signals?.[k]))),
    el('td', { class: 'l' }, el('span', { class: 'total' }, sigEl(r.composite), el('span', { class: 'muted', text: t('label.' + (r.label || 'neutral')) }))))))
  byId('no-rows').hidden = items.length > 0
  const ix = report.index ?? {}
  byId('rep-meta').textContent = [
    t('report.index', { symbol: ix.symbol ?? '', close: nf(ix.close, 2), d20: pct(ix.ret_20d), d60: pct(ix.ret_60d), data_date: day(report.data_date) }),
    report.errors?.length ? t('ui.errors', { count: report.errors.length }) : '',
    report.vault_file ? t('ui.saved_to', { path: report.vault_file }) : '',
  ].filter(Boolean).join(' · ')
}

const readStock = (ticker) => call('stock', { ticker }).catch((e) => ({ error: errorText(e) }))

async function select(ticker) {
  selected = ticker
  watchError = ''
  drawTable()
  const now = await readStock(ticker)
  if (selected !== ticker) return
  stock = now
  drawDetail()
}

function drawDetail() {
  if (!stock) { put('detail', el('p', { class: 'muted', text: t('ui.select_stock') })); return }
  if (stock.error) { put('detail', el('p', { class: 'error', text: stock.error })); return }
  const s = stock.stock
  const cur = s.currency
  const watching = (status?.watchlist ?? []).some((w) => w.ticker === s.ticker)
  const te = s.technical ?? {}, f = s.fundamental ?? {}, fl = s.flows ?? {}, rs = s.rs ?? {}
  const closes = s.closes ?? []
  const section = (key, ...body) => [el('h3', {}, t('signal.' + key), sigEl(s.signals?.[key])), ...body.filter(Boolean)]
  const kr = stock.meta?.market === 'kr'
  const quantModels = Object.entries(s.quant?.models ?? {})
  put('detail',
    el('div', { class: 'dhead' },
      el('div', {}, el('h2', { text: s.name }), el('p', { class: 'meta', text: `${s.ticker} · ${s.exchange ?? ''} · ${day(stock.meta?.date)}` })),
      el('button', { class: watching ? 'outline sm' : 'sm', 'aria-pressed': watching, text: watching ? '★ ' + t('ui.unwatch') : t('ui.watch'), onclick: () => toggleWatch(s, watching) })),
    watchError ? el('p', { class: 'error', role: 'alert', text: watchError }) : null,
    el('div', { class: 'price' }, money(s.price, cur), ' ', el('span', { class: dir(s.change_pct), style: 'font-size: 14px', text: pct(s.change_pct) })),
    el('p', { class: 'meta' }, `${t('ui.market_cap')} ${cap(s.market_cap, cur)} · `, el('span', { class: 'total' }, sigEl(s.composite), t('label.' + (s.label || 'neutral')))),
    spark(closes, closes.length > 1 && closes[closes.length - 1] >= closes[0]),
    ...section('technical', el('dl', {},
      ...pair(t('ui.rsi'), nf(te.rsi14, 1)), ...pair(t('ui.macd'), nf(te.macd_hist, 2)),
      ...pair(t('ui.sma'), `${nf(te.sma20, decimals(cur))} / ${nf(te.sma60, decimals(cur))} / ${nf(te.sma120, decimals(cur))}`),
      ...pair(t('ui.pos_52w'), te.pos_52w == null ? '-' : nf(te.pos_52w) + '%'),
      ...pair(t('ui.returns'), `${pct(te.ret_5d, 1)} / ${pct(te.ret_20d, 1)} / ${pct(te.ret_60d, 1)}`),
      ...pair(t('ui.vol_ratio'), te.vol_ratio_20 == null ? '-' : nf(te.vol_ratio_20, 2) + '×'))),
    ...section('fundamental', el('dl', {},
      ...pair(t('ui.per'), nf(f.per, 2)), ...pair(t('ui.pbr'), nf(f.pbr, 2)), ...pair(t('ui.roe'), f.roe == null ? '-' : nf(f.roe, 1) + '%'),
      ...pair(t('ui.dividend'), f.dividend_yield == null ? '-' : nf(f.dividend_yield, 2) + '%'),
      ...(f.sector ? pair(t('ui.sector'), f.sector) : []))),
    ...section('quant', quantModels.length
      ? el('dl', {}, ...quantModels.flatMap(([id, v]) => pair(id, t('ui.percentile', { score: nf(v.score, 3), pct: nf(v.pct) }))))
      : el('p', { class: 'muted', text: t('ui.quant_none') })),
    ...section('flows', kr
      ? el('dl', {}, el('dt', { class: 'wide', text: t('ui.flows_days', { days: fl.days ?? 0 }) }), el('dd'),
        ...pair(t('ui.foreign'), el('span', { class: dir(fl.foreign_net), text: nf(fl.foreign_net) })),
        ...pair(t('ui.organ'), el('span', { class: dir(fl.organ_net), text: nf(fl.organ_net) })),
        ...pair(t('ui.individual'), el('span', { class: dir(fl.individual_net), text: nf(fl.individual_net) })),
        ...pair(t('ui.foreign_hold'), fl.foreign_hold_ratio == null ? '-' : nf(fl.foreign_hold_ratio, 2) + '%'))
      : el('dl', {},
        ...pair(t('ui.short_interest'), fl.short_pct_float == null ? '-' : nf(fl.short_pct_float, 2) + '%'),
        ...pair(t('ui.inst_hold'), fl.inst_pct == null ? '-' : nf(fl.inst_pct, 1) + '%'))),
    ...section('rs', el('dl', {},
      ...pair(t('ui.vs_index_20'), el('span', { class: dir(rs.vs_index_20d), text: pct(rs.vs_index_20d) })),
      ...pair(t('ui.vs_index_60'), el('span', { class: dir(rs.vs_index_60d), text: pct(rs.vs_index_60d) })),
      ...pair(t('ui.rs_rank'), nf(rs.pct_rank)))),
    ...section('news',
      s.news_summary ? el('p', { class: 'summary', text: s.news_summary }) : null,
      (s.news ?? []).length
        ? el('ul', { class: 'news' }, ...s.news.map((n) => el('li', {},
          el('button', { type: 'button', class: 'link', onclick: () => openWeb(n.url), text: n.title_tr || n.title }),
          el('small', { text: [n.title_tr ? n.title : '', n.publisher, when(n.time)].filter(Boolean).join(' · ') }))))
        : el('p', { class: 'muted', text: t('ui.news_none') })),
  )
}

/** Runs what a button changes. What went wrong is said at `where`. */
async function change(where, run) {
  say(where, '')
  try { await run() } catch (e) { say(where, errorText(e)) }
  await refresh()
}

// Without a note: the one that is there stays.
async function toggleWatch(s, watching) {
  watchError = ''
  try {
    if (watching) await call('watch_remove', { ticker: s.ticker })
    else await call('watch_add', { ticker: s.ticker, market: stock?.meta?.market })
  } catch (e) { watchError = errorText(e) }
  refresh()
  drawDetail()
}

function drawWatch() {
  const list = status?.watchlist ?? []
  byId('no-watch').hidden = list.length > 0
  put('watch', list.map((w) => el('li', { 'data-id': w.ticker },
    el('span', { class: 'badge', text: t('market.' + w.market) }),
    el('div', { class: 'grow ellipsis' }, el('b', { text: w.name }), ' ', el('span', { class: 'muted', text: w.ticker }), w.note ? el('span', { class: 'muted', text: ' · ' + w.note }) : null),
    el('button', { type: 'button', class: 'ghost', text: t('ui.remove'), onclick: () => change('w-error', () => call('watch_remove', { ticker: w.ticker })) }))))
}

const statusBadge = (st) => el('span', { class: st === 'active' ? 'badge accent' : 'badge', text: t('status.' + st) })

function drawModels() {
  if (!status) return
  const rot = status.rotation ?? {}
  byId('rotation').textContent = rot.next
    ? t('ui.rotation', { days: rot.every_days, drop: rot.drop_bottom, date: day(rot.next) })
    : t('ui.rotation_first', { days: rot.every_days ?? 14, drop: rot.drop_bottom ?? 2 })
  byId('models').tHead.replaceChildren(el('tr', {},
    el('th', { class: 'l', text: t('ui.col_model') }), el('th', { class: 'l', text: t('ui.col_status') }),
    el('th', { text: t('ui.col_ret') }), el('th', { text: t('ui.col_open') }), el('th')))
  const body = []
  for (const m of status.quant ?? []) {
    const github = m.kind === 'github', opened = openModel === m.id
    const desc = github ? [m.description, `${(m.repo ?? '').replace(/^https:\/\//, '')} @ ${(m.commit ?? '').slice(0, 7)}`].filter(Boolean).join(' · ') : t('builtin.' + m.id)
    const flip = () => { openModel = openModel === m.id ? null : m.id; loadPaper() }
    body.push(el('tr', { class: 'click', style: 'cursor: pointer', 'data-id': m.id, onclick: (e) => { if (!e.target.closest('button')) flip() } },
      el('td', { class: 'l' }, el('b', {}, el('button', { type: 'button', 'aria-expanded': opened, text: m.id, onclick: flip })), ' ', el('span', { class: 'badge', text: t(github ? 'ui.kind_github' : 'ui.kind_builtin') }),
        el('span', { class: 'desc', text: desc }), m.error ? el('span', { class: 'err', text: t('ui.model_error', { error: reason(m.error) }) }) : null),
      el('td', { class: 'l' }, statusBadge(m.status)),
      el('td', { class: dir(m.ret_2w), text: pct(m.ret_2w) }),
      el('td', { text: String(m.open ?? 0) }),
      el('td', {}, el('div', { class: 'row', style: 'justify-content: flex-end' },
        el('button', { type: 'button', class: 'outline sm', text: t(m.enabled ? 'ui.turn_off' : 'ui.turn_on'), onclick: () => change('models-error', () => call('quant_toggle', { id: m.id, enabled: !m.enabled })) }),
        github ? el('button', { type: 'button', class: 'danger sm', text: t('ui.remove'), onclick: () => removeModel(m.id) }) : null))))
    if (opened) body.push(el('tr', { class: 'picks' }, el('td', { colspan: '5' }, portfolioView(m.id))))
  }
  byId('models').tBodies[0].replaceChildren(...body)
}

function portfolioView(id) {
  const model = paper?.models?.find((m) => m.id === id)
  const p = model?.portfolios?.find((x) => x.market === market) ?? model?.portfolios?.[0]
  if (!p) return el('p', { class: 'muted', text: t('ui.no_portfolio') })
  return el('div', {},
    el('h3', {}, t('ui.portfolio', { date: `${t('market.' + p.market)} ${day(p.date)}` }), el('span', { class: dir(p.last_ret), text: pct(p.last_ret) })),
    el('table', {}, el('thead', {}, el('tr', {}, el('th', { class: 'l', text: t('report.stock') }), el('th', { text: t('ui.entry') }), el('th', { text: t('ui.now') }), el('th', { text: t('ui.ret') }))),
      el('tbody', {}, ...p.picks.map((k) => el('tr', {},
        el('td', { class: 'l' }, `${k.name ?? k.ticker} `, el('span', { class: 'muted', text: k.ticker })),
        el('td', { text: money(k.entry, k.currency) }), el('td', { text: money(k.now, k.currency) }),
        el('td', { class: dir(k.ret), text: pct(k.ret) }))))))
}

async function removeModel(id) {
  if (await confirmAsk(t('card.remove'), `${id}\n${t('card.remove_note')}`, t('ui.remove'), true)) change('models-error', () => call('quant_remove', { id }))
}

async function loadPaper() {
  drawModels()
  paper = await call('paper').catch(() => null)
  drawModels()
}

/** Reads the report of this market and day and the stock that is open in it. The answer shows them, unless the person has gone elsewhere since. */
async function readReport() {
  const at = { market, date, selected }
  const now = await call('report', { market, date: date || undefined }).catch((e) => { if (e.message !== 'error.no_report') throw e })
  const has = now?.items?.some((r) => r.ticker === selected)
  const top = !has && now?.items?.length ? [...now.items].sort((a, b) => b.composite - a.composite)[0].ticker : null
  const ticker = has ? at.selected : top
  const opened = ticker && await readStock(ticker)
  return () => {
    if (at.market !== market || at.date !== date) return
    report = now ?? null
    if (at.selected !== selected) return
    if (top) first = top
    selected = ticker
    stock = opened
  }
}

async function loadReport() {
  const at = `${market} ${date}`
  let show
  try { show = await readReport() } catch (e) {
    const text = errorText(e)
    show = () => { unread = text }
  }
  if (at !== `${market} ${date}`) return
  unread = ''
  show()
  say('unread', unread)
  drawTable()
  drawDetail()
}

/** Everything that shows. When it cannot be read, what was there stays and the reason is said. */
async function read() {
  try {
    const now = await call('status')
    const markets = marketsOf(now)
    if (!markets.includes(market)) market = markets[0] ?? 'kr'
    const [show, books, tab] = await Promise.all([readReport(), call('paper'), desk.read()])
    return () => {
      status = now
      paper = books
      unread = ''
      show()
      tab()
      drawAll()
    }
  } catch (e) {
    const text = errorText(e)
    return () => { unread = text; drawAll() }
  }
}

/** `report/us/AAPL`, `investors/1067983`: the tab, and what is open in it. What opens by itself belongs to the place above it. */
const placeOf = () => (desk.place() ?? ['report', market, selected !== first && selected]).filter(Boolean).join('/')
/** Over 0 while the app leads somewhere: what is passed on the way there is no place. */
let leading = 0
const marked = () => { if (!leading) markPlace(placeOf()) }
onPlace(async (at) => {
  const [tab, ...inside] = at.split('/')
  const [m, ticker] = inside, reports = !tab || tab === 'report'
  leading++
  try {
    if (reports) {
      if (m !== market) date = ''
      market = m ?? null
      selected = ticker ?? null
      first = stock = null
    }
    await desk.lead(tab, ...inside)
    if (reports && status) {
      const markets = marketsOf(status)
      if (!markets.includes(market)) market = markets[0] ?? 'kr'
      drawStatus()
      await loadReport()
    }
  } finally {
    leading--
    marked()
  }
})

byId('run').addEventListener('click', () => change('run-error', () => call('run_now', { market })))
byId('date').addEventListener('change', () => { TYPED.field = null; date = byId('date').value; loadReport() })

/** Empties the fields that still have what was sent. */
function sent(fields, values) {
  fields.forEach((id, i) => { if (byId(id).value === values[i]) byId(id).value = '' })
}
byId('watch-form').addEventListener('submit', (e) => {
  e.preventDefault()
  const fields = ['w-ticker', 'w-note'], values = fields.map((id) => byId(id).value)
  change('w-error', async () => { await call('watch_add', { ticker: values[0], note: values[1] }); sent(fields, values) })
})
byId('model-form').addEventListener('submit', async (e) => {
  e.preventDefault()
  const button = byId('m-add')
  const fields = ['m-repo', 'm-commit', 'm-entry', 'm-deps', 'm-desc'], values = fields.map((id) => byId(id).value)
  const [repo, commit, entry, deps, description] = values
  button.disabled = true
  await change('m-error', async () => { await call('quant_add', { repo, commit, entry: entry || 'predict.py', deps, description }); sent(fields, values) })
  button.disabled = false
})

/** While a report is being made only its stage is asked for. Everything is read again once it is there. */
async function follow() {
  if (!running()) return
  const now = await call('status').catch(() => null)
  if (!now) return
  if (!now.job) return refresh()
  status = now
  drawAround(drawStatus)
}
setInterval(follow, 2000)

start({
  async init(m) {
    leading++
    try {
      placeFrom(m)
      drawStatic()
      drawAll()
      await refresh()
      document.querySelector('main').hidden = false
    } finally {
      leading--
      marked()
    }
  },
  reload: read,
  route: placeFrom,
  tick: refresh,
})

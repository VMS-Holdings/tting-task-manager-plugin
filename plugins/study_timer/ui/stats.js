// The second screen: a stretch of days, its bars, its subjects and the look back at it.
const PERIODS = ['today', 'last7', 'week', 'last_week', 'month', 'custom']
const V = { period: 'last7', offset: 0, from: '', to: '', subjects: new Set(), stat: null, evidence: null, rows: [], bar: null }
/** What the server said about the stretch on the screen. */
let ST = null
let statTurn = 0
const B = {}

function buildStats() {
  B.period = select(V.period, PERIODS.map((p) => [p, t('stats.' + p)]), (p) => {
    if (p === 'custom') { V.from = ST?.from ?? S.today; V.to = ST?.to ?? S.today; setBox(B.from, V.from); setBox(B.to, V.to) }
    turnTo({ period: p, offset: 0 })
  }, { id: 'period', 'aria-label': t('stats.period') })
  B.before = icoBtn('left', t('stats.before'), () => turnTo({ offset: V.offset - 1 }), { id: 'before' })
  B.after = icoBtn('right', t('stats.after'), () => turnTo({ offset: V.offset + 1 }), { id: 'after' })
  B.range = h('h2', { id: 'range' })
  const day = (name) => h('input', { type: 'date', id: `stats-${name}`, max: S.today, 'aria-label': t('stats.' + name), onchange: (e) => { if (e.target.value) turnTo({ [name]: e.target.value }) } })
  B.from = day('from')
  B.to = day('to')
  B.wrong = h('p', { class: 'bad', role: 'alert' })
  B.custom = h('div', { class: 'custom' }, B.from, h('span', { 'aria-hidden': 'true' }, '~'), B.to)
  B.filter = h('button', { type: 'button', class: 'pick', id: 'filter' })
  const filter = popover(B.filter, (pop) => {
    const draw = () => {
      const rows = [...S.subjects.filter((s) => !s.archived || s.entries || V.subjects.has(s.id)), { id: 0, color: null }]
      pop.replaceChildren(h('div', { class: 'options', role: 'group', 'aria-label': t('stats.filter') }, rows.map((s) => h('label', { class: 'option' },
        h('input', { type: 'checkbox', checked: V.subjects.has(s.id), onchange: (e) => { e.target.checked ? V.subjects.add(s.id) : V.subjects.delete(s.id); turnTo({}) } }), dot(s.color), h('span', { class: 'what' }, nameOf(s))))))
    }
    draw()
    pop.querySelector('input').focus({ preventScroll: true })
  })
  put('stats-bar', h('div', { class: 'turn' }, h('div', { class: 'period' }, B.period), B.before, B.range, B.after, B.custom), filter, B.wrong)
}
function drawStatsBar() {
  const custom = V.period === 'custom'
  B.period.value = V.period
  B.before.hidden = B.after.hidden = B.range.hidden = custom
  B.custom.hidden = !custom
  B.after.disabled = !ST?.can_next
  B.range.textContent = !ST ? '' : ST.from === ST.to ? dayName(ST.from) : t('common.range', { from: shortDay(ST.from), to: shortDay(ST.to) })
  const picked = S.subjects.filter((s) => V.subjects.has(s.id)).map((s) => s.name)
  if (V.subjects.has(0)) picked.push(t('common.no_subject'))
  B.filter.replaceChildren(h('span', { class: 'what' }, picked.join(', ') || t('stats.all_subjects')), svg('down', 14))
  B.filter.setAttribute('aria-label', `${t('stats.filter')}: ${picked.join(', ') || t('stats.all_subjects')}`)
}
/** Moves to another stretch or filter. What was opened in the old one is closed. */
function turnTo(set) {
  if ('period' in set || 'offset' in set || 'from' in set || 'to' in set) Object.assign(V, { bar: null, evidence: null, stat: null })
  Object.assign(V, set)
  drawStatsBar()
  return loadStats().catch(sayError)
}
async function loadStats() {
  const mine = ++statTurn
  const known = new Set([0, ...S.subjects.map((s) => s.id)])
  for (const id of V.subjects) if (!known.has(id)) V.subjects.delete(id)
  const r = await call('stats', { period: V.period, offset: V.offset, ...(V.period === 'custom' && { from: V.from, to: V.to }), subjects: [...V.subjects] })
  if (mine !== statTurn) return
  B.wrong.textContent = r.wrong ? t(r.wrong[0].key) : ''
  if (r.wrong) return
  const rows = await opened(r)
  if (mine !== statTurn) return
  ST = r
  V.rows = rows
  drawStats()
}
/** The entries under the open subject or the open evidence. */
async function opened(st) {
  const ids = V.evidence == null ? null : st.review?.did[V.evidence]?.entries
  const [stat, evidence] = await Promise.all([
    V.stat == null ? null : call('entries.list', { from: st.from, to: st.to, subjects: [V.stat], limit: 500 }),
    ids?.length ? call('entries.list', { ids }) : null,
  ])
  return { stat, evidence }
}
async function unfold(key, value) {
  V[key] = V[key] === value ? null : value
  const mine = statTurn
  try {
    const rows = await opened(ST)
    if (mine === statTurn) { V.rows = rows; drawStats() }
  } catch (e) { sayError(e) }
}

function drawStats() {
  if (!ST || U.tab !== 'stats') return
  drawStatsBar()
  keepFocus(() => {
    if (!ST.any) return put('stats-body', h('div', { class: 'first' }, h('p', {}, t('stats.none')), ST.running != null && runningNote(), h('div', { class: 'bar' }, btn(t('stats.to_timer'), () => showTab('timer'), '', { id: 'to-timer' }), S.empty && sampleBtn('accent'))))
    put('stats-body', h('dl', { class: 'nums' }, h('div', {}, h('dt', {}, t('stats.total')), h('dd', { id: 'total' }, dur(ST.total))), h('div', {}, h('dt', {}, t('stats.average')), h('dd', {}, dur(ST.average))), h('div', {}, h('dt', {}, t('stats.studied')), h('dd', { class: 'small' }, t('stats.studied_of', { n: ST.studied, of: ST.of })))),
      ST.running != null && runningNote(),
      !ST.subjects.length && !ST.total ? h('div', { class: 'card' }, h('p', {}, t('stats.none_filtered')), h('div', { class: 'bar' }, btn(t('stats.clear_filter'), () => { V.subjects.clear(); turnTo({}) }, '', { id: 'clear-filter' })))
        : ST.unit ? chart() : h('section', { class: 'card' }, h('h3', {}, t('stats.entries')), ST.entries.map((e) => line(e))),
      h('div', { class: 'cols' }, ST.subjects.length > 0 && subjectTable(), reviewCard()))
  })
}
const runningNote = () => h('p', { class: 'hint' }, t('stats.running', { time: dur(ST.running) }))

// ---------- the bars ----------
const STEPS = [900, 1800, 3600, 7200, 10800, 14400, 21600, 28800, 43200, 86400, 172800, 360000]
function chart() {
  // The same order in every bar: the one of the table below.
  const place = (x) => ST.subjects.findIndex((s) => s.subject_id === x.subject_id)
  const bars = ST.bars.map((b) => ({ ...b, by: [...b.by].sort((x, y) => place(x) - place(y)) })), few = bars.length <= 8, most = Math.max(...bars.map((b) => b.secs), 1)
  const step = STEPS.find((s) => most / s <= 4) ?? STEPS.at(-1), top = Math.ceil(most / step) * step
  const subject = (id) => ST.subjects.find((s) => (s.subject_id ?? 0) === (id ?? 0))
  const nameBar = (b) => b.from === b.to ? dayText(b.from, { month: 'long', day: 'numeric', weekday: 'short' }) : t('common.range', { from: shortDay(b.from), to: shortDay(b.to) })
  const words = (b) => [nameBar(b), b.secs ? dur(b.secs) : t('stats.no_study'), ...b.by.map((x) => `${nameOf(subject(x.subject_id))} ${dur(x.secs)}`)].join(', ')
  const detail = h('div', { class: 'detail', id: 'bar-detail' })
  const show = (n) => {
    const b = bars[n]
    detail.replaceChildren(h('b', {}, nameBar(b)), h('span', {}, b.secs ? dur(b.secs) : t('stats.no_study')), ...(b.by.length ? [h('ul', { class: 'keys' }, b.by.map((x) => h('li', {}, dot(subject(x.subject_id)?.color), h('span', { class: 'what' }, nameOf(subject(x.subject_id))), h('b', {}, dur(x.secs)))))] : []))
    all.forEach((el, i) => setClass(el, 'on', i === n))
  }
  const picked = () => V.bar ?? Math.max(0, bars.findLastIndex((b) => b.secs))
  const all = bars.map((b, n) => h('button', { type: 'button', class: 'barbtn', 'data-k': `bar-${n}`, 'aria-label': words(b), 'aria-pressed': String(V.bar === n),
    onpointerenter: () => show(n), onpointerleave: () => show(picked()), onfocus: () => show(n), onclick: () => { V.bar = n; all.forEach((el, i) => el.setAttribute('aria-pressed', String(i === n))); show(n) } },
  few && b.secs > 0 && h('span', { class: 'top' }, dur(b.secs)), h('span', { class: 'stack', style: `height:${b.secs / top * 100}%` }, b.by.map((x) => h('i', { style: `${tint(subject(x.subject_id)?.color)};flex-grow:${x.secs}` })))))
  const every = few ? 1 : ST.unit === 'week' ? Math.ceil(bars.length / 6) : bars.length > 16 ? 5 : 2
  const label = (b, n) => few && ST.unit === 'day' ? [h('span', {}, dayText(b.from, { weekday: 'short' })), h('span', {}, String(utc(b.from).getUTCDate()))]
    : (bars.length - 1 - n) % every === 0 ? h('span', {}, ST.unit === 'day' ? String(utc(b.from).getUTCDate()) : dayText(b.from, { month: 'numeric', day: 'numeric' })) : null
  const el = h('section', { class: 'card' }, h('h3', {}, t(ST.unit === 'week' ? 'stats.by_week' : 'stats.by_day')),
    h('div', { class: 'chart' + (few ? ' few' : '') },
      h('div', { class: 'scale', 'aria-hidden': 'true' }, Array.from({ length: Math.round(top / step) + 1 }, (_, i) => h('span', { style: `bottom:${i * step / top * 100}%` }, i ? dur(i * step) : '0'))),
      h('div', { class: 'plot' }, Array.from({ length: Math.round(top / step) + 1 }, (_, i) => h('i', { class: 'grid', style: `bottom:${i * step / top * 100}%` })), all),
      h('div', { class: 'under', 'aria-hidden': 'true' }, bars.map((b, n) => h('div', { class: b.from <= S.today && S.today <= b.to ? 'today' : '' }, label(b, n))))),
    detail)
  show(picked())
  return el
}

// ---------- the subjects ----------
function subjectTable() {
  return h('section', { class: 'card' }, h('h3', {}, t('stats.by_subject')), ST.subjects.map((s) => {
    const id = s.subject_id ?? 0, open = V.stat === id, g = s.goal, rows = open && V.rows.stat
    return [h('button', { class: 'stat', type: 'button', 'data-stat': id, 'aria-expanded': String(open), onclick: () => unfold('stat', id) },
      dot(s.color), h('span', { class: 'what' }, nameOf(s), s.archived && h('span', { class: 'tag' }, t('subject.archived'))), h('b', { class: 'num' }, dur(s.secs)), h('span', { class: 'pct' }, s.under_one ? t('stats.under_one') : percent(s.percent)),
      g && h('span', { class: 'goal' }, h('span', { class: 'track' }, h('i', { style: `${tint(s.color)};width:${Math.min(100, g.percent)}%` })),
        h('span', { class: 'sub' }, t('stats.goal_of', { goal: dur(g.min * 60), percent: percent(g.percent) }), h('span', {}, g.done ? t('stats.goal_done') : t(g.past ? 'stats.goal_short' : 'stats.goal_left', { time: dur(g.left) }))))),
    rows && entryRows(rows)]
  }))
}
const entryRows = (rows) => h('div', { class: 'inner' }, rows.entries.length ? rows.entries.map((e) => line(e, true)) : h('p', { class: 'hint' }, t('stats.none')), rows.count > rows.entries.length && h('p', { class: 'hint' }, t('card.more', { n: rows.count - rows.entries.length })))

// ---------- the look back ----------
function reviewCard() {
  const r = ST.review, mine = S.reviewing && S.reviewing.from === ST.from && S.reviewing.to === ST.to, other = S.reviewing && !mine
  const go = (text, cls) => btn(text, single(() => run('review', () => call('review.write', { from: ST.from, to: ST.to }))), cls, { id: 'review-go', disabled: !!other || ST.review_can !== 'ok' })
  const card = (state, ...x) => h('section', { class: 'card review', id: 'review', 'data-state': state, 'aria-busy': state === 'busy' ? 'true' : null }, h('h3', {}, t('review.title')), x)
  if (mine) return card('busy', h('div', { class: 'bar' }, h('span', { class: 'busy', role: 'status' }, spin(), t('review.busy')), h('span', { class: 'gap' }), btn(t('review.stop'), () => run('review', () => call('review.stop')), 'small', { id: 'review-stop' })), h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  const block = other ? 'review.other_busy' : ST.review_can === 'too_long' ? 'review.too_long' : null
  if (!r) return card('none', ST.review_can === 'none' ? h('p', { class: 'hint' }, t('review.none')) : [h('p', { class: 'hint' }, t('review.body')), h('div', { class: 'bar' }, go(t('review.go'), 'accent'), block && h('span', { class: 'hint' }, t(block)))], nextList(ST.next))
  const why = r.failed ? 'review.failed' : r.changed ? 'review.changed' : null
  const at = `${dayName(r.at_day)} ${r.at_time}`
  return card('ready', why && h('p', { class: 'warn', role: 'status' }, t(why)), r.line && h('p', { class: 'said-line' }, r.line),
    r.did.length > 0 && [h('h4', {}, t('review.did')), h('ul', { class: 'did' }, r.did.map((d, n) => h('li', {}, dot(d.color), h('div', { class: 'what' }, h('b', {}, nameOf(d)), h('p', {}, d.text),
      d.entries.length > 0 && link(t('review.evidence', { n: d.entries.length }), () => unfold('evidence', n), { 'data-k': `evidence-${n}`, 'aria-expanded': String(V.evidence === n) }),
      V.evidence === n && V.rows.evidence && entryRows(V.rows.evidence)))))],
    nextList(r.next),
    h('div', { class: 'bar' }, h('span', { class: 'hint' }, block ? t(block) : t('review.at', { time: at })), h('span', { class: 'gap' }), go(t('review.again'), 'small')))
}
const nextList = (next) => next?.length > 0 && [h('h4', {}, t('review.next')), h('ul', { class: 'next' }, next.map((x, n) => h('li', {}, dot(x.color),
  h('div', { class: 'what' }, h('b', {}, nameOf(x)), h('p', {}, x.what, h('span', { class: 'hint' }, ' ' + t('review.minutes', { time: dur(x.minutes * 60) }))), x.why && h('p', { class: 'hint' }, x.why)),
  btn([svg('play', 12), t('review.start')], single(() => begin(x.subject_id, x.what, () => showTab('timer'))), 'small', { 'data-next': n, 'aria-label': t('review.start_label', { name: nameOf(x), what: x.what }) }))))]

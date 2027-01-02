// Three sources beside each other. A line joins the values that are the same and breaks where they differ, with the difference in the gap.
const COLUMNS = ['approved', 'book', 'result']
/** The roster stands with the books, `only` in the first column. */
const columnOf = (side) => (side === 'roster' ? 'book' : side === 'only' ? 'approved' : side)
/** Whether two values say the same in the coarser of their units. It only draws the line: the state of a row comes from the server. */
const near = (a, b) => a.value === b.value || Math.abs(a.value - b.value) < Math.max(a.unit || 1, b.unit || 1)
const OPEN_STATES = new Set(['diff', 'stale'])
const isUndecided = (it) => OPEN_STATES.has(it.status)
const isWaiting = (it) => it.status === 'derived' && it.waits.length > 0
const isToCheck = (it) => it.status === 'check'
const pairOpen = (p) => p.state !== 'same' && p.state !== 'waived'
const comparedGroups = () => F.order.filter((g) => g.group !== 'staff')

const FILTERS = { decide: (it) => isUndecided(it) || isWaiting(it), all: () => true, check: isToCheck }
function rowsOf(filter) {
  const groups = comparedGroups().map(({ group, items }) => ({ group, items: items.filter((k) => F.items[k] && (FILTERS[filter](F.items[k]) || U.kept.has(k) || U.open === k)) }))
  return groups.filter((g) => g.items.length)
}
const isEmpty = () => !F.meetings.length && !Object.values(F.items).some((it) => Object.values(it.sides).some((x) => x.ver != null))

function drawCompare() {
  U.filter ??= F.counts.decide ? 'decide' : 'all'
  if (isEmpty() && !U.meeting) return emptyCompare()
  const groups = rowsOf(U.filter)
  const pairs = F.pairs.filter((p) => U.filter === 'all' || (U.filter === 'decide' && pairOpen(p)) || (U.meeting && [p.minutes, p.activity].includes(U.meeting.id)))
  const showMeetings = U.filter !== 'check' && (pairs.length || U.filter === 'all' || U.meeting)
  const sections = groups.map(({ group, items }) => ({ group, node: h('section', { class: 'group', 'data-group': group }, groupHead(t(`ui.group.${group}`), groupNotes(group)), items.map(compareRow)) }))
  const meetings = showMeetings && h('section', { class: 'group', 'data-group': 'meetings' }, groupHead(t('ui.group.meetings')), pairs.map(pairRow), meetingAdd())
  // The meetings stand between the people and the businesses.
  const at = sections.findIndex((s) => s.group === 'business')
  const all = sections.map((s) => s.node)
  if (meetings) all.splice(at < 0 ? all.length : at, 0, meetings)
  const lone = loneSide()
  return [
    h('div', { class: 'cmp-top' }, segments(t('ui.compare.filter'), [['decide', [t('ui.count.decide'), h('b', { class: 'num' }, F.counts.decide)], { id: 'filter-decide' }], ['all', t('ui.compare.all'), { id: 'filter-all' }], ['check', [t('ui.count.check'), h('b', { class: 'num' }, F.counts.check)], { id: 'filter-check' }]], U.filter, (v) => { U.filter = v; U.kept.clear(); redraw() }),
      h('span', { class: 'gap' }), h('ul', { class: 'legend' }, ['same', 'diff', 'ask', 'empty', 'pin'].map((k) => h('li', { class: `k-${k}` }, svg(k, 15), t(`ui.legend.${k}`))))),
    lone && h('p', { class: 'strip' }, h('span', {}, t('ui.compare.lone', { side: t(`side.${lone}`) })), btn(t('ui.compare.bring', { side: t(`side.${lone}`) }), () => bring(lone), 'small')),
    h('div', { class: 'cmp-table' }, h('div', { class: 'cmp-head' }, h('span', {}, t('ui.compare.item')), COLUMNS.map((c) => h('span', { class: `col-${c}` }, h('b', {}, t(`side.${c}`)), h('small', {}, t(`ui.papers.${c}`)))), h('span', { class: 'col-use' }, h('b', {}, t('ui.compare.use')))),
      all.length ? all : h('p', { class: 'nothing' }, svg('same', 18), t(U.filter === 'check' ? 'ui.compare.none_check' : 'ui.compare.none_decide'))),
  ]
}
/** The source that is still needed when only one was given. */
function loneSide() {
  const has = (side) => Object.values(F.items).some((it) => it.sides[side]?.ver != null)
  const a = has('approved'), b = has('book')
  return a && !b ? 'book' : b && !a ? 'approved' : null
}
const emptyCompare = () => h('section', { class: 'cmp-empty' }, h('div', { class: 'cmp-empty-cols' }, COLUMNS.map((c, i) => h('div', {}, i > 0 && h('i', { class: 'joint' }), h('h2', {}, t(`side.${c}`)), h('p', {}, t(`ui.papers_long.${c}`)), F.locked ? null : btn(t('ui.compare.bring', { side: t(`side.${c}`) }), () => bring(c), '', { 'data-side': c })))))

// ---------- a group ----------
const groupHead = (title, notes) => [h('h2', { class: 'group-title' }, title), notes]
function groupNotes(group) {
  const people = (item) => item.startsWith('members')
  const wrong = F.inner.filter((x) => x.side !== 'only' && (group === 'people' ? people(x.item) : group === 'closing' && !people(x.item)))
  return [
    wrong.map((x) => h('button', { type: 'button', class: 'inner', 'data-id': `inner-${x.side}-${x.item}`, onclick: () => goTo(`compare/${x.item}`) }, svg('diff', 16), h('span', {}, t('ui.compare.inner', { side: t(`side.${x.side}`), what: itemName(x.item), printed: amount(x.printed), sum: amount(x.sum), diff: comma(Math.abs(x.diff)) })))),
    group === 'closing' && reserveStrip(),
  ]
}
const percent = (rate) => (rate > 1 ? rate : Math.round(rate * 100))
/** The smallest reserve the law asks for, against the one that was put aside. */
function reserveStrip() {
  const r = F.reserve
  if (!r || r.min == null) return null
  const part = r.min > 0 ? Math.min(1, (r.put ?? 0) / r.min) : 1
  const state = r.put == null ? 'none' : r.short > 0 ? (r.advice ? 'advice' : 'short') : 'fine'
  return h('details', { class: `reserve ${state}`, id: 'reserve' },
    h('summary', {}, svg({ none: 'empty', short: 'diff', advice: 'ask', fine: 'check' }[state], 16),
      h('span', { class: 'reserve-name' }, t('item.reserve_put')), h('b', { class: 'num' }, r.put == null ? t('ui.empty_value') : amount(r.put)),
      h('span', { class: 'gauge', 'aria-hidden': 'true' }, h('i', { style: `width:${part * 100}%` })),
      h('span', { class: 'num' }, t('ui.reserve.min', { n: amount(r.min) })),
      h('b', { class: 'num reserve-says' }, r.put == null ? '' : r.short > 0 ? t(r.advice ? 'ui.reserve.advice' : 'ui.reserve.short', { n: comma(r.short) }) : t('ui.reserve.fine')), svg('down', 15)),
    h('div', { class: 'reserve-how' },
      h('p', { class: 'num' }, r.retained > 0 ? t('ui.reserve.how', { retained: amount(r.retained), rate: percent(r.rate), n: amount(Math.ceil((r.retained * percent(r.rate)) / 100)) }) : t('ui.reserve.how_loss', { retained: amount(r.retained ?? 0) })),
      r.no_cap ? h('p', {}, t('ui.reserve.no_cap')) : r.capital != null && r.reserve != null && h('p', { class: 'num' }, t('ui.reserve.cap', { capital: amount(r.capital), reserve: amount(r.reserve), n: amount(Math.max(0, r.capital * 3 - r.reserve)) })),
      r.approved_basis && h('p', {}, t('ui.reserve.approved_basis')),
      goBtn(t('ui.compare.see_items'), 'items/2')))
}

// ---------- a row ----------
/** The present sides of an item with how each joins the first of them. */
function joints(it) {
  const present = it.allowed.filter((s) => it.sides[s])
  const first = it.sides[present[0]]
  return new Map(present.map((side, i) => { const d = it.sides[side].value - first.value; return [side, { d, link: i === 0 ? 'start' : near(first, it.sides[side]) ? 'same' : it.check ? 'check' : 'diff' }] }))
}
const wire = (kind) => h('i', { class: `w ${kind}`, 'aria-hidden': 'true' })
function sourceCell(key, it, column, links) {
  const sides = it.allowed.filter((s) => columnOf(s) === column)
  const i = COLUMNS.indexOf(column)
  const later = COLUMNS.slice(i + 1).flatMap((c) => it.allowed.filter((s) => columnOf(s) === c)).find((s) => links.has(s))
  const before = COLUMNS.slice(0, i).some((c) => it.allowed.some((s) => columnOf(s) === c && links.has(s)))
  const onward = later ? links.get(later).link : it.use != null ? 'same' : 'open'
  if (!sides.length) return h('div', { class: `cell c-${column} pass` }, before ? wire(onward) : null)
  return h('div', { class: `cell c-${column}` }, sides.map((side, n) => {
    const x = it.sides[side], join = links.get(side)
    const name = h('span', { class: side === 'roster' || side === 'only' ? 'side always' : 'side' }, t(`side.${side}`))
    const tail = n === 0 && (x || before)
    if (!x) return h('div', { class: `line missing${n ? ' fork' : ''}` }, name, before ? wire(onward === 'same' ? 'same' : 'open') : h('i', { class: 'w none' }), h('span', { class: 'blank' }, t('ui.empty_value')), tail && wire(onward))
    const apart = join.link === 'diff' || join.link === 'check'
    const long = apart && amount(x.value).length + comma(Math.abs(join.d)).length > (n ? 15 : 17)
    return h('div', { class: `line${n ? ' fork' : ''}${long ? ' long' : ''}` }, name,
      join.link === 'start' ? h('i', { class: 'w none' }) : apart ? [wire(join.link), h('span', { class: `gap-tag ${join.link} num`, title: comma(Math.abs(join.d)) }, comma(Math.abs(join.d))), wire(`${join.link} after`)] : wire('same'),
      h('span', { class: `val num${it.decision?.side === side ? ' chosen' : ''}` }, amount(x.value)),
      tail && wire(onward),
      h('button', { type: 'button', class: 'src', title: x.around || null, onclick: () => toggleRow(key) }, x.calc ? t('ui.compare.calculated') : [sourceOf(x) || t('ui.compare.no_spot'), !x.spot && x.doc ? ` · ${t('ui.compare.no_spot')}` : '']))
  }))
}
function useCell(key, it) {
  const undo = () => act(`undecide ${key}`, () => call('value.undecide', { id: F.id, item: key }))
  const says = {
    same: () => t('ui.state.same'), single: () => t('ui.state.single'), decided: () => [`${t(`side.${it.decision.side}`)} · ${it.decision.reason}`], checked: () => t('ui.state.checked'), check: () => t('ui.state.check'),
    derived: () => t('ui.state.calculated'), empty: () => '', diff: () => '', stale: () => t('ui.state.stale'),
  }[it.status]?.() ?? ''
  const mark = { same: 'same', single: 'one', decided: 'pin', checked: 'check', check: 'ask', derived: 'follow' }[it.status]
  if (isWaiting(it)) return h('div', { class: 'use waits' }, svg('follow', 15), h('button', { type: 'button', class: 'link', onclick: () => goTo(`compare/${it.waits[0]}`) }, t('ui.compare.waits', { what: it.waits.slice(0, 2).map(itemName).join(', '), more: Math.max(0, it.waits.length - 2) })))
  if (it.use == null) return h('div', { class: `use open ${it.status}` }, h('span', { class: 'todo-box' }, svg(isUndecided(it) ? 'diff' : 'empty', 15), t(it.status === 'stale' ? 'ui.state.stale' : isUndecided(it) ? 'ui.count.decide' : it.need ? 'ui.count.write' : 'ui.empty_value')))
  return h('div', { class: `use ${it.status}` }, h('div', { class: 'use-line' }, svg(mark, 16), h('b', { class: 'num' }, amount(it.use))),
    h('div', { class: 'use-says' }, h('span', { title: it.decision?.reason ?? null }, says), it.status === 'decided' && !F.locked && btn(t('ui.undo'), undo, 'link', { 'data-act': 'undecide' })))
}
function compareRow(key) {
  const it = F.items[key], links = joints(it), open = U.open === key
  return h('div', { class: `cmp s-${it.status}${isWaiting(it) ? ' waiting' : ''}${open ? ' is-open' : ''}${U.fresh.has(key) ? ' fresh' : ''}`, 'data-id': key },
    h('div', { class: 'cmp-row' },
      h('button', { type: 'button', class: 'cmp-name', 'aria-expanded': open, onclick: () => toggleRow(key) }, h('span', {}, itemName(key)), it.fixed && tag(t('ui.fixed')), svg('down', 14)),
      COLUMNS.map((c) => sourceCell(key, it, c, links)), useCell(key, it)),
    open && detail(key, it))
}
/** A place too, so the app's way back closes the row. */
const toggleRow = (key) => goTo(U.open === key ? 'compare' : `compare/${key}`)

// ---------- what opens under a row ----------
function pickOf(key) {
  const it = F.items[key]
  if (U.pick?.item !== key) U.pick = { item: key, side: null, other: '', reason: it.status === 'stale' ? it.past.at(-1)?.reason ?? '' : '', first: '', draft: '', odd: [], busy: false, turn: 0 }
  return U.pick
}
function detail(key, it) {
  const decides = isUndecided(it) && !F.locked
  return h('div', { class: 'detail' }, h('div', { class: 'detail-main' },
    decides ? decideForm(key, it)
      : isToCheck(it) && !F.locked ? [h('p', {}, t('ui.compare.check_says', { n: comma(Math.abs(it.diff ?? 0)) })), h('div', { class: 'row-actions' }, btn(t('ui.compare.ack'), () => { U.kept.add(key); return act(`ack ${key}`, () => call('value.ack', { id: F.id, item: key, stamp: it.stamp })) }, 'fill', { id: 'ack' }))]
        : isWaiting(it) ? [h('p', {}, t('ui.compare.follows')), it.waits.map((w) => goBtn(itemName(w), `compare/${w}`))]
          : it.decision ? [h('p', {}, svg('pin', 15), ' ', h('b', {}, t(`side.${it.decision.side}`)), ' · ', dated(it.decision.day)), h('p', { class: 'quote' }, it.decision.reason)] : h('p', { class: 'sub' }, t(`ui.state_long.${it.status}`)),
    it.past.length > 0 && h('div', { class: 'past' }, h('h3', {}, t('ui.compare.past')), it.past.map((p) => h('p', { class: 'sub' }, `${dated(p.day)} · ${t(`side.${p.side}`)} ${p.value == null ? '' : amount(p.value)} · ${p.reason}`)))),
  h('div', { class: 'detail-side' }, h('h3', {}, t('ui.compare.sources')), it.allowed.map((side) => sourceEditor(key, it, side))))
}
function sourceEditor(key, it, side) {
  const x = it.sides[side], own = x && x.ver != null
  return h('div', { class: 'source' }, h('span', { class: 'source-name' }, t(`side.${side}`)),
    F.locked ? h('span', { class: 'num' }, x ? amount(x.value) : t('ui.empty_value')) : h('div', { class: 'source-fields' }, valueField(key, side, { ph: x?.calc ? amount(x.value) : null }), own && sourceField(key, side, 'doc'), own && sourceField(key, side, 'spot')),
    F.locked && x && h('span', { class: 'sub' }, sourceOf(x)),
    x?.around && h('p', { class: 'around' }, marked(x.around, x.value, x.unit)))
}
/** The line a value was read from, with its number marked. */
function marked(line, value, unit = 1) {
  // The papers are Korean: their digits are grouped with commas whatever the language of the screen is.
  const paper = (n) => new Intl.NumberFormat('en').format(n)
  const plain = String(Math.abs(value) / (unit > 1 && value % unit === 0 ? unit : 1))
  const at = [paper(Math.abs(value)), paper(Number(plain)), plain].map((x) => [line.indexOf(x), x]).find(([i]) => i >= 0)
  return at ? [line.slice(0, at[0]), h('mark', {}, at[1]), line.slice(at[0] + at[1].length)] : line
}

/** What stands in the way of deciding, or '' when nothing does. */
function decideWhy(p) {
  if (!p.side) return t('ui.compare.pick_first')
  if (p.side === 'other') { const r = readNumber(p.other); if (r.error) return r.error; if (r.n === null) return t('ui.compare.other_first') }
  if (!p.reason.trim()) return t('error.reason')
  if (p.odd.some((s) => p.reason.includes(s))) return t('ui.odd_left')
  return ''
}
function decideForm(key, it) {
  const p = pickOf(key), id = F.id
  const hint = (x) => (x.how === 'same_diff' ? t('ui.compare.hint_diff', { what: itemName(x.item) }) : t('ui.compare.hint_value', { side: x.side ? t(`side.${x.side}`) : '', what: itemName(x.item) }))
  const why = h('span', { class: 'sub', id: 'decide-why' })
  const go = btn([svg('pin', 15), t('ui.compare.decide')], async () => {
    if (decideWhy(p)) return
    await act(`decide ${key}`, async () => {
      const r = await call('value.decide', { id, item: key, side: p.side, ...(p.side === 'other' && { value: readNumber(p.other).n }), reason: p.reason.trim(), stamp: it.stamp })
      if (r?.conflict) return say(t('ui.compare.changed'), { ms: 7000 })
      U.kept.add(key)
      U.pick = null
      if (U.open === key) U.open = null
    })
  }, 'fill', { id: 'decide', 'aria-describedby': 'decide-why' })
  const odd = h('ul', { class: 'odd' })
  const sync = () => {
    why.textContent = decideWhy(p)
    go.disabled = !!decideWhy(p)
    reason.rows = Math.min(6, Math.max(2, Math.ceil(p.reason.length / 32)))
    odd.replaceChildren(...p.odd.filter((s) => p.reason.includes(s)).map((s) => h('li', {}, tag(t('ui.odd'), 'orange'), h('span', {}, s))))
  }
  const reason = h('textarea', { id: 'reason', class: 'field', maxlength: 500, 'aria-label': t('ui.compare.reason'), placeholder: t('ui.compare.reason'), oninput: (e) => { p.reason = e.target.value; sync() } })
  reason.value = p.reason
  const other = h('input', { id: 'other-value', class: 'field num right', 'aria-label': t('side.other'), value: p.other, autocomplete: 'off', oninput: (e) => { p.other = e.target.value; sync() } })
  const pickBtn = (side, value) => h('button', { type: 'button', class: 'pick', id: `pick-${side}`, 'aria-pressed': p.side === side, onclick: () => { p.side = side; redraw(); if (side === 'other') byId('other-value')?.focus() } }, h('span', {}, t(`side.${side}`)), value)
  const present = it.allowed.filter((s) => it.sides[s])
  sync()
  return [
    h('p', { class: 'apart' }, h('b', {}, t(`ui.apart.${it.kind ?? (it.money ? 'amount' : 'count')}`, { n: comma(Math.abs(it.diff ?? 0)) })), it.hints.slice(0, 3).map((x) => h('button', { type: 'button', class: 'link', onclick: () => goTo(`compare/${x.item}`) }, hint(x)))),
    h('div', { class: 'picks', role: 'group', 'aria-label': t('ui.compare.use') }, present.map((s) => pickBtn(s, h('b', { class: 'num' }, amount(it.sides[s].value)))), pickBtn('other', null)),
    p.side === 'other' && h('div', { class: 'other' }, other),
    p.side && p.side !== 'approved' && it.sides.approved && (p.side === 'other' || !near(it.sides[p.side], it.sides.approved)) && h('p', { class: 'note warn' }, svg('ask', 15), h('span', {}, t('ui.compare.not_approved'))),
    p.first && h('p', { class: 'note' }, svg('file', 15), h('span', {}, p.first)),
    reason,
    p.draft && h('div', { class: 'draft-line' }, h('p', {}, p.draft), btn(t('ui.compare.use_draft'), () => { p.reason = p.draft; p.draft = ''; redraw() }, 'small')),
    odd,
    h('div', { class: 'row-actions' }, go, p.busy ? btn([spin(), t('ui.stop')], () => { p.turn++; p.busy = false; redraw() }, '', { id: 'reason-stop' }) : btn([svg('spark', 15), t('ui.compare.reason_ai')], () => { askReason(p, key) }, '', { id: 'reason-ai' }), why),
  ]
}
/** An answer that comes after the person has stopped it or gone to another row is dropped. */
async function askReason(p, key) {
  const mine = ++p.turn
  p.busy = true
  redraw()
  try {
    const r = await call('reason', { id: F.id, item: key })
    if (mine !== p.turn) return
    p.first = r.first ?? ''
    p.odd = r.odd ?? []
    if (r.reason && !p.reason.trim()) p.reason = r.reason
    else p.draft = r.reason ?? ''
    if (r.by !== 'ai') say(t('ui.compare.no_ai'))
  } catch (e) { if (mine !== p.turn) return; sayError(e) }
  p.busy = false
  if (U.pick === p) redraw()
}

// ---------- meetings ----------
function meetingCell(m, column, state, fields) {
  if (!m) return h('div', { class: `cell c-${column}` }, h('div', { class: 'line missing' }, h('span', { class: 'side' }, t(`side.${column === 'approved' ? 'minutes' : 'activity'}`)), column === 'result' ? wire('open') : h('i', { class: 'w none' }), h('span', { class: 'blank' }, t(column === 'approved' ? 'ui.pair.no_minutes' : 'ui.pair.no_activity')), column === 'approved' && wire('open')))
  const off = (f) => fields?.includes(f)
  return h('div', { class: `cell c-${column}` }, h('div', { class: 'line' }, h('span', { class: 'side' }, t(`side.${column === 'approved' ? 'minutes' : 'activity'}`)),
    column === 'result' ? (state === 'same' ? wire('same') : state === 'day' || state === 'content' ? [wire('diff'), h('span', { class: 'gap-tag', 'aria-hidden': 'true' }, '≠'), wire('diff after')] : wire('open')) : h('i', { class: 'w none' }),
    h('span', { class: `val num${off('total') || off('present') ? ' off' : ''}` }, peopleOf(m) || shortDate(m.day)), column === 'approved' ? wire(state === 'same' ? 'same' : state === 'no_activity' || state === 'waived' ? 'open' : 'diff') : wire(state === 'same' ? 'same' : 'open'),
    h('span', { class: `src plain${off('place') ? ' off' : ''}` }, [state === 'day' ? dated(m.day) : null, m.place].filter(Boolean).join(' · ') || sourceOf(m) || ' ')))
}
function pairRow(p) {
  const a = meetingBy(p.minutes), b = meetingBy(p.activity), m = a ?? b, key = `pair-${p.minutes ?? ''}-${p.activity ?? ''}`
  const open = isOpen(a) || isOpen(b) || U.open === key
  const show = isOpen(a) ? a : isOpen(b) ? b : m
  const edit = (x) => { U.meeting = { id: x.id }; redraw() }
  const outside = m.outside || b?.outside
  return h('div', { class: `cmp pair s-${pairOpen(p) ? 'diff' : 'same'}${open ? ' is-open' : ''}`, 'data-id': key },
    h('div', { class: 'cmp-row' },
      h('button', { type: 'button', class: 'cmp-name', 'aria-expanded': open, onclick: () => { U.meeting = open ? null : { id: m.id }; U.open = null; redraw() } }, h('span', {}, t(`meeting.${p.kind}`), h('small', { class: 'num' }, dated(m.day))), svg('down', 14)),
      meetingCell(a, 'approved', p.state, p.fields), h('div', { class: 'cell c-book pass' }, a && b ? wire(p.state === 'same' ? 'same' : 'diff') : wire('open')), meetingCell(b, 'result', p.state, p.fields),
      h('div', { class: `use ${pairOpen(p) ? 'open diff' : p.state}` }, pairOpen(p) ? h('span', { class: 'todo-box' }, svg('diff', 15), t(`ui.pair.${p.state}`)) : h('div', { class: 'use-line' }, svg(p.state === 'waived' ? 'pin' : 'same', 16), h('span', {}, t(p.state === 'waived' ? 'ui.pair.waived' : 'ui.state.same'))),
        outside && h('div', { class: 'use-says warnish' }, t('ui.meeting.outside')), p.state === 'waived' && h('div', { class: 'use-says' }, h('span', {}, b?.waived || a?.waived)))),
    open && h('div', { class: 'detail one' },
      a && b && h('div', { class: 'row-actions' }, segments(t('ui.meeting.which'), [[a.id, t('side.minutes')], [b.id, t('side.activity')]], show.id, (v) => edit(meetingBy(v)))),
      F.locked ? h('p', {}, show.decided) : [meetingForm(show), !a || !b ? waiveForm(p, a, b) : null]))
}
/** Minutes that cannot be had any more: the reason is kept instead. A meeting that only the minutes have is copied over. */
function waiveForm(p, a, b) {
  const id = F.id
  if (!b) return h('div', { class: 'row-actions' }, btn(t('ui.meeting.copy_to_activity'), () => act('meeting.copy', async () => { const { ver, id: _, waived, outside, ...row } = a; await call('meeting.put', { id, row: { ...row, side: 'activity', by: 'person' } }) }), '', { id: 'pair-copy' }))
  if (b.waived) return h('div', { class: 'row-actions' }, btn(t('ui.meeting.unwaive'), () => act('waive', () => call('meeting.waive', { id, row: b.id, reason: '' })), ''))
  const text = h('input', { id: 'waive-reason', class: 'field', maxlength: 500, placeholder: t('ui.meeting.waive_reason'), 'aria-label': t('ui.meeting.waive_reason') })
  return h('div', { class: 'waive' }, btn([svg('plus', 15), t('ui.meeting.add_minutes')], () => startMeeting('minutes', b.kind, { day: b.day, time: b.time, place: b.place, total: b.total }), '', { id: 'pair-minutes' }), h('span', { class: 'sub' }, t('ui.guide.or')), text,
    btn(t('ui.meeting.waive'), () => { if (!text.value.trim()) return text.focus(); return act('waive', () => call('meeting.waive', { id, row: b.id, reason: text.value.trim() })) }, '', { id: 'waive' }))
}
function meetingAdd() {
  if (F.locked) return null
  if (U.meeting && !U.meeting.id) return h('div', { class: 'detail one new' }, h('div', { class: 'row-actions' }, segments(t('ui.meeting.which'), [['minutes', t('side.minutes')], ['activity', t('side.activity')]], U.meeting.side, (v) => { U.meeting.side = U.meeting.draft.side = v; redraw() }), select({ id: 'mnew-kind', value: U.meeting.kind, label: t('ui.meeting.kind'), options: MEETING_KINDS.map((k) => [k, t(`meeting.${k}`)]), onchange: (v) => { U.meeting.kind = U.meeting.draft.kind = v; U.meeting.draft.note = ''; redraw() } })), meetingForm(null, U.meeting.draft))
  return h('div', { class: 'group-add' }, btn([svg('plus', 15), t('ui.meeting.add')], () => startMeeting('minutes', 'general'), 'quiet', { id: 'minutes-add' }))
}

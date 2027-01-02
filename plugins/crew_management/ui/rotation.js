// Rotation: who is aboard and who follows (list), the same as bars over two years, and what is behind.
const R = { mode: 'list', vessel: null, rank: null, year: null, all: false, q: '' }
VIEWS.rotation = {
  load: () => (R.mode === 'list' ? call('board', { vessel: R.vessel, rank: R.rank })
    : R.mode === 'chart' ? call('chart', { vessel: R.vessel ?? S.vessels[0]?.id, year: chartYear(), all: R.all })
      : call('past', { vessel: R.vessel, rank: R.rank, year: R.year, q: R.q })),
  draw: (X) => [rotationBar(), R.mode === 'list' ? boardTable(X) : R.mode === 'chart' ? yearChart(X) : pastTable(X)],
  set: (o) => Object.assign(R, o),
  at: () => [R.mode],
  to: ([name]) => { const mode = ['chart', 'past'].includes(name) ? name : 'list'; return { mode, ...(mode !== R.mode && { year: null }) } },
}
/** From July on, the bars open one year further, so that today is near the middle and the coming changes are in sight. */
const chartYear = () => R.year ?? Number(S.today.slice(0, 4)) + (S.today.slice(5) >= '07' ? 1 : 0)
async function turnTo(o) {
  const was = { ...R }
  Object.assign(R, o)
  if (await reread() === false) { Object.assign(R, was); draw() }
}
const years = () => { const y = Number(S.today.slice(0, 4)); return [y + 1, y, y - 1, y - 2, y - 3].map((x) => [x, String(x)]) }
function rotationBar() {
  const seg = h('div', { class: 'seg', role: 'group' }, ['list', 'chart', 'past'].map((m) => h('button', { type: 'button', id: 'mode-' + m, 'aria-pressed': String(R.mode === m), onclick: () => turnTo({ mode: m, year: null }) }, t('rotation.' + m))))
  const first = R.mode === 'chart' ? [] : [['', t('filter.vessel')]]
  return h('div', { class: 'bar turns' }, seg,
    select(R.mode === 'chart' ? R.vessel ?? S.vessels[0]?.id : R.vessel ?? '', [...first, ...S.vessels.map((v) => [v.id, v.name])], (v) => turnTo({ vessel: v ? Number(v) : null }), { id: 'pick-vessel', 'aria-label': t('filter.vessel'), class: R.vessel ? 'set' : null }),
    R.mode !== 'chart' && select(R.rank ?? '', [['', t('filter.rank')], ...S.ranks.map((r) => [r.id, rankFull(r.id)])], (v) => turnTo({ rank: v || null }), { id: 'pick-rank', 'aria-label': t('filter.rank'), class: R.rank ? 'set' : null }),
    R.mode !== 'list' && select(R.mode === 'chart' ? chartYear() : R.year ?? '', R.mode === 'chart' ? years().map(([y]) => [y, `${y - 1}–${y}`]) : [['', t('filter.year')], ...years()], (v) => turnTo({ year: v ? Number(v) : null }), { id: 'pick-year', 'aria-label': t('filter.year') }),
    R.mode === 'chart' && h('label', {}, h('input', { type: 'checkbox', id: 'all-seats', checked: R.all, onchange: (e) => turnTo({ all: e.target.checked }) }), t('chart.all')),
    R.mode === 'past' && h('input', { type: 'search', id: 'past-q', value: R.q, placeholder: t('filter.name'), 'aria-label': t('filter.name'), oninput: later((e) => turnTo({ q: e.target.value })) }),
    h('div', { class: 'ends' }, btn([svg('spark', 15), t('plan.open')], () => openPlan(), 'accent', { id: 'plan-open' }),
      btn([svg('doc', 15), t('doc.menu')], (e) => popMenu(e.currentTarget, [[t('doc.plan'), () => openDoc('plan'), { id: 'doc-plan' }], [t('doc.notice'), () => openDoc('notice'), { id: 'doc-notice' }]]), '', { id: 'doc-open', 'aria-haspopup': 'menu' }),
      R.mode === 'list' && icoBtn('sheet', t('common.excel'), () => exportSheet('board', { vessel: R.vessel, rank: R.rank }), { id: 'board-excel' })))
}

// ---------- the list ----------
function boardTable({ rows }) {
  if (!rows.length) return noCrew()
  const cols = [
    { w: 46, label: t('col.no'), cls: 'mid stick1' }, { w: 112, label: t('col.vessel') }, { w: CJK() ? 104 : 72, label: t('col.rank') }, { label: t('col.name'), cls: 'stick2' }, { w: 96, label: t('col.agency'), cls: 'narrow-no' }, { w: 94, label: t('col.on') },
    { w: CJK() ? 104 : 114, label: t('col.due'), cls: 'edge' }, { w: 106, label: t('col.next_on') }, { label: t('col.next') }, { w: 100, label: t('col.next_agency'), cls: 'narrow-no' },
  ]
  let last = null
  return sheet(cols, rows.flatMap((r) => {
    const s = r.stint, n = r.next
    const group = !R.vessel && r.vessel_id !== last && last !== null
    last = r.vessel_id
    const row = h('tr', { class: 'go' + (s ? '' : ' vacant') + (s && U.side?.key === 'stint' + s.id ? ' on' : ''), tabindex: 0, 'data-seat': `${r.vessel_id}-${r.rank}-${r.seat}`, 'data-id': `${r.vessel_id}-${r.rank}-${r.seat}`, onclick: (e) => { mark(e.currentTarget); s ? openStint(s.id) : openPick(r) } },
      td('mid num stick1', String(r.no)), cutTd('', r.vessel), h('td', { title: rankFull(r.rank) }, rankName(r)),
      s ? cutTd('stick2 strong', s.name) : td('stick2', h('span', { class: 'tag amber' }, t('board.vacant'))),
      cutTd('narrow-no', s?.agency), td('date', d(s?.on)),
      s ? dueCell(s) : td('edge'),
      h('td', { class: 'edit date' }, h('button', { type: 'button', class: n ? '' : 'none', 'aria-label': t('board.set_next', { rank: rankName(r) }), onclick: (e) => { e.stopPropagation(); openPick(r) } }, n ? [d(n.on), n.gap > 0 && h('span', { class: 'amber', title: t('board.gap', { n: n.gap }) }, svg('alert', 13))] : '＋')),
      h('td', { class: 'edit' }, h('button', { type: 'button', class: n || s?.alone ? '' : 'none', 'aria-label': t('board.set_next', { rank: rankName(r) }), onclick: (e) => { e.stopPropagation(); openPick(r) } }, n ? [h('span', { class: 'cut' }, n.name), n.warn && h('span', { class: 'amber', title: t('board.papers') }, svg('alert', 13))] : s?.alone ? h('span', { class: 'tag amber' }, t('chart.no_next')) : '＋')),
      cutTd('narrow-no', n?.agency))
    return group ? [h('tr', { class: 'group' }, h('td', { colspan: 8 }, h('span', {}, r.vessel)), td('narrow-no'), td('narrow-no')), row] : [row]
  }), { wide: true, cls: 'turning' })
}
function noCrew() {
  const seats = S.vessels.some((v) => v.total > 0 && (!R.vessel || v.id === R.vessel))
  return h('div', { class: 'first' }, seaPicture(), h('p', {}, t(seats ? 'board.empty' : S.vessels.length ? 'ships.no_seats' : 'vessels.none')),
    h('div', { class: 'set' }, seats ? btn(t('board.add'), () => openBoarding(null, R.vessel), 'accent', { id: 'board-add' }) : btn(t('ships.edit'), () => openVessels(), 'accent'),
      R.rank && btn(t('filter.reset'), () => turnTo({ rank: null, vessel: null }))))
}
function mark(row) {
  for (const x of document.querySelectorAll('tr.on')) x.classList.remove('on')
  row.classList.add('on')
}
/** Click, choose a day, and it is kept. A day that cannot be kept stays in the cell with the reason under it. */
function dueCell(s) {
  const cell = h('td', { class: 'edit edge date' })
  let note = null
  const show = (focus) => {
    U.editing = false
    note?.remove()
    cell.replaceChildren(h('button', { type: 'button', class: s.due ? (s.late ? 'red strong' : '') : 'none', 'data-due': s.id, 'aria-label': t('board.set_due', { name: s.name }) + (s.due ? ` ${d(s.due)}` : ''), title: s.late ? t('board.late', { n: s.late }) : null, onclick: (e) => { e.stopPropagation(); edit() } }, s.due ? d(s.due) : '＋'))
    if (focus) cell.firstChild.focus()
  }
  const edit = () => {
    let refused, busy = false
    const keep = async (focus) => {
      const due = box.value || null
      if (busy) return
      if (due === s.due || due === refused) return show(focus)
      busy = true
      const wrong = await saveDue(s, due)
      busy = false
      if (!wrong || !box.isConnected) return show(focus)
      refused = due
      box.setAttribute('aria-invalid', 'true')
      note?.remove()
      note = noteUnder(box, told(wrong))
      box.focus()
    }
    const box = h('input', { type: 'date', value: s.due ?? '', 'aria-label': t('col.due'), onclick: (e) => e.stopPropagation(), onblur: () => keep(false),
      onkeydown: (e) => { e.stopPropagation(); if (e.key === 'Enter') keep(true); if (e.key === 'Escape') { busy = true; show(true) } } })
    U.editing = true
    cell.replaceChildren(box)
    box.focus()
  }
  show()
  return cell
}
/** A cell cuts off what does not fit, so the reason hangs over the page. */
function noteUnder(node, text) {
  const r = node.getBoundingClientRect()
  const note = h('p', { class: 'under', role: 'alert' }, text)
  document.body.append(note)
  note.style.left = Math.min(r.left, innerWidth - note.offsetWidth - 8) + 'px'
  note.style.top = r.bottom + 3 + 'px'
  return note
}
/** Gives the reason when the day cannot be kept. */
async function saveDue(s, due, move = false) {
  let r
  try { r = await call('due.set', { id: s.id, rev: s.rev, due, ...(move && { move_next: true }) }) } catch (e) { return void sayError(e) }
  if (r.errors) return Object.values(r.errors)[0]
  if (r.ask) {
    if (await confirmAsk(t('board.move_next'), t('board.move_next_body', { date: d(r.ask.next_on) }), t('board.move_next_yes'))) return saveDue(s, due, true)
    return
  }
  if (r.conflict) say(t(r.conflict.gone ? 'error.gone' : 'board.changed'), { error: true, ms: 6000 })
  else savedLine(t('board.due_saved'), r.undo)
  await reread()
}

// ---------- the bars ----------
const pen = document.createElement('canvas').getContext('2d')
function yearChart(C) {
  if (!C.vessel_id) return firstScreen()
  const room = byId('view').clientWidth
  const day = Math.max((room - 64) / 546, 1.6)
  const x = (n) => (64 + n * day).toFixed(1) + 'px'
  const at = (node, left, width) => { node.style.left = left; if (width != null) node.style.width = Math.max(width * day, 3).toFixed(1) + 'px'; return node }
  pen.font = '12px ' + getComputedStyle(document.body).fontFamily
  const months = []
  for (let y = C.year - 1, n = 0; y <= C.year; y++) for (let m = 0; m < 12; m++) { const len = new Date(Date.UTC(y, m + 1, 0)).getUTCDate(); months.push({ y, m, left: n, len }); n += len }
  const head = h('div', { class: 'head' }, h('div', { class: 'corner' }, t('col.rank')),
    [C.year - 1, C.year].map((y) => { const mine = months.filter((m) => m.y === y); return at(h('div', { class: 'year' }, h('span', {}, String(y))), x(mine[0].left), mine.reduce((a, m) => a + m.len, 0)) }),
    months.map((m) => { const node = at(h('div', {}, String(m.m + 1)), x(m.left), m.len); node.style.top = '22px'; return node }))
  const lanes = C.rows.map((r) => {
    const seat = { vessel_id: C.vessel_id, vessel: C.vessel, rank: r.rank, seat: r.seat, seats: r.seats }
    return h('div', { class: 'lane' },
      h('div', { class: 'rank', title: rankFull(r.rank) }, C.all || R.all ? rankShort(r) : [rankOf(r.rank).short, r.seats > 1 && h('small', {}, '×' + r.seats)]),
      r.gaps.filter((g) => g.days > 0).map((g) => {
        const text = g.length == null ? t('chart.no_next') : t('chart.gap', { n: g.length })
        // Nobody can be planned into days that are over, so those only tell how long they were.
        if (g.to && g.to <= C.today) return at(h('span', { class: 'hole over' }, text), x(g.left), g.days)
        const node = h('button', { type: 'button', class: 'hole' + (g.length == null || C.today >= g.from ? ' now' : ''), 'data-hole': `${r.rank}-${r.seat}-${g.from}`, 'data-id': `${r.rank}-${r.seat}-${g.from}`, 'aria-label': `${rankShort(r)}, ${text}, ${d(g.from)}`, onclick: () => openHole(seat, r.bars, g.from) }, text)
        return at(node, x(g.left), g.days)
      }),
      r.bars.map((b) => {
        const wide = b.days * day - 8 >= pen.measureText(b.name).width
        const label = `${rankShort(r)}, ${b.name}, ${b.end ? t('chart.span', { from: d(b.on), to: d(b.end) }) : t('chart.open', { from: d(b.on) })}`
        const node = at(h('button', { type: 'button', class: `stay ${b.status === 'planned' ? 'planned' : ''} ${b.late ? 'late' : ''}`, 'data-stint': b.stint_id, 'data-id': b.stint_id, 'aria-label': label, onclick: () => openStint(b.stint_id) }, wide && h('span', {}, b.name)), x(b.left), b.days)
        node.style.backgroundColor = `var(--b${b.color})`
        return tip(node, () => [`${b.name} · ${rankFull(r.rank)}`, b.end ? t('chart.span', { from: d(b.on), to: d(b.end) }) : t('chart.open', { from: d(b.on) }), b.late ? t('board.late', { n: b.late }) : b.end ? t('common.days', { n: Math.round((ms(b.end) - ms(b.on)) / 864e5) }) : null].filter(Boolean))
      }))
  })
  const grid = h('div', { class: 'grid' }, head, months.slice(1).map((m) => at(h('i', { class: 'month' }), x(m.left))), lanes, C.today_left >= 0 && C.today_left < C.days && at(h('i', { class: 'now-line' }), x(C.today_left)))
  grid.style.width = 64 + C.days * day + 'px'
  const box = h('div', { class: 'years', tabindex: 0, 'aria-label': t('rotation.chart') }, grid)
  const key = `${C.vessel_id}-${C.year}`
  box.onscroll = () => { U.years = { key, left: box.scrollLeft, top: box.scrollTop } }
  requestAnimationFrame(() => { const kept = U.years?.key === key ? U.years : { left: 64 + C.today_left * day - room / 2, top: 0 }; box.scrollTo(Math.max(0, kept.left), kept.top) })
  return box
}

/** The window that fills an empty stretch, with who is before and after it as they are now. */
async function openHole(seat, bars, from) {
  const open = bars.filter((b) => b.status !== 'done')
  const before = open.findLast((b) => b.on <= from), after = open.find((b) => b.on > from)
  try {
    const stint = before ? await call('stint', { id: before.stint_id }) : null
    const next = stint ? stint.next : after ? await call('stint', { id: after.stint_id }) : null
    openPick({ ...seat, stint, next, from: from > S.today ? from : S.today })
  } catch (e) { sayError(e) }
}

// ---------- what is behind ----------
function pastTable({ rows, last }) {
  if (!rows.length) return h('div', { class: 'first' }, seaPicture(), h('p', {}, t('past.empty')), (R.vessel || R.rank || R.year || R.q) && btn(t('filter.reset'), () => turnTo({ vessel: null, rank: null, year: null, q: '' })))
  return [last && h('div', { class: 'banner' }, h('span', { class: 'cut' }, t('past.last', { date: d(last.date), vessel: last.vessel, n: last.n })), h('span', { class: 'gap' }), btn(t('common.undo'), () => undo(last.token), 'small', { id: 'past-undo' })),
    sheet([{ w: 15, label: t('col.vessel') }, { w: 11, label: t('col.rank') }, { w: 20, label: t('col.name') }, { w: 13, label: t('col.on') }, { w: 13, label: t('col.off') }, { w: 10, label: t('col.days'), cls: 'end' }, { w: 18, label: t('col.follower') }],
      rows.map((r) => h('tr', { class: 'go' + (U.side?.key === 'stint' + r.stint_id ? ' on' : ''), tabindex: 0, 'data-past': r.stint_id, 'data-id': r.stint_id, onclick: (e) => { mark(e.currentTarget); openStint(r.stint_id) } }, cutTd('', r.vessel), h('td', { title: rankFull(r.rank) }, rankName(r)), cutTd('strong', r.name, rowBtn(r.name)), td('date', d(r.on)), td('date', d(r.off)), td('end num', comma(r.days)), cutTd('', r.next_name))), { cls: 'behind' })]
}

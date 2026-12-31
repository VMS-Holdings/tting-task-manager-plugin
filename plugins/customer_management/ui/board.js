// The board of deals: a lane for each stage, and moving cards between them.
const MORE = 50
/** Moves the server has not answered yet, already shown: `{ ids, stage, before }`. */
const MOVES = []
/** The cards in the hand: `{ ids, from, ghost, dx, dy, x, y, over, before }`. */
let DRAG = null
const byHand = () => boardSort(shapeOf('deal')).key === 'pos'
const stillOnly = () => matchMedia('(prefers-reduced-motion: reduce)').matches

// ---------- moving ----------
const probIn = (rec, s) => ({ won: 100, lost: 0 })[s.kind] ?? rec.v.prob ?? s.prob
const weightIn = (rec, s) => (rec.v.amount == null ? 0 : Math.round((rec.v.amount * probIn(rec, s)) / 100))
/** The lanes as they will be once the open moves are saved. The same when they already are. */
function lanesAfter(lanes) {
  if (!MOVES.length) return lanes
  const out = lanes.map((l) => ({ ...l, cards: [...l.cards] }))
  const shift = (lane, rec, way) => {
    lane.count += way
    lane.total += way * (rec.v.amount ?? 0)
    lane.weighted += way * weightIn(rec, stageOf(lane.stage))
  }
  for (const { ids, stage, before } of MOVES) {
    const target = out.find((l) => l.stage === stage)
    if (!target) continue
    const taken = []
    for (const lane of out) for (const rec of lane.cards.filter((r) => ids.includes(r.id))) { shift(lane, rec, -1); taken.push(rec); lane.cards.splice(lane.cards.indexOf(rec), 1) }
    const at = before === undefined ? 0 : target.cards.findIndex((r) => r.id === before)
    target.cards.splice(at < 0 ? target.cards.length : at, 0, ...taken)
    for (const rec of taken) shift(target, rec, 1)
  }
  return out
}
/**
 * Moves deals to a stage: shown at once, put back when it fails or the person does not give what the stage asks for.
 * `before`: the card to stand in front of, null for the end, left out for the top. `was`: the stage a single deal was seen in.
 */
async function moveDeals(ids, stage, { before, was } = {}) {
  const move = { ids, stage, before }
  const redraw = () => { if (G.page === 'deal') drawAround(draw) }
  const from = shown.page?.lanes?.flatMap((l) => l.cards).find((r) => r.id === ids[0]) ?? shown.page?.rec ?? { id: ids[0], kind: 'deal', name: '', v: {}, calc: {} }
  const send = (fill) => run(() => call('deal.move', { ids, stage, ...(before !== undefined && { before }), ...(ids.length === 1 && was && { was }), ...(fill && { fill }) }))
  MOVES.push(move)
  redraw()
  let answer = await send()
  const tieAll = async (lites) => {
    for (const id of ids) if (!answerOk(await run(() => call('link', { a: id, b: lites.map((x) => x.id), on: true })) ?? { gone: 'purged' })) return false
    return true
  }
  while (answer?.missing) {
    const fill = await askMissing(answer, from, tieAll)
    answer = fill ? await send(fill) : null
  }
  MOVES.splice(MOVES.indexOf(move), 1)
  redraw()
  if (!answer) return false
  if (!answerOk(answer, { again: ({ now }) => moveDeals(ids, stage, { before, was: now }), restore: async () => { await run(() => call('rec.restore', { ids })); moveDeals(ids, stage, { before }) } })) return false
  listOf('deal').picked = new Set()
  redrawList('deal')
  undoable(ids.length === 1 && was === stage ? t('board.reordered') : t('board.moved', { n: ids.length, stage: stageOf(stage)?.name ?? '' }), answer.batch)
  return true
}
/** All that are chosen when the card is one of them. */
const handful = (id) => { const { picked } = listOf('deal'); return picked.has(id) ? shown.page.ids.filter((x) => picked.has(x)) : [id] }
function moveMenu(anchor, rec) {
  const ids = handful(rec.id)
  const lane = shown.page.lanes.find((l) => l.stage === rec.v.stage)
  const cards = lane?.cards ?? []
  const at = cards.findIndex((r) => r.id === rec.id)
  const was = rec.v.stage
  const step = (before) => moveDeals([rec.id], was, { before, was })
  menu(anchor, [{ label: t('board.move_to') }, ...S.stages.map((s) => ({ text: s.name, on: s.id === was && ids.length === 1, disabled: s.id === was && ids.length === 1, work: () => moveDeals(ids, s.id, { was }) })),
    ...(byHand() && ids.length === 1 ? [null, { text: t('board.up'), icon: 'up', disabled: at < 1, work: () => step(cards[at - 1].id) }, { text: t('board.down'), icon: 'down', disabled: at < 0 || at === cards.length - 1, work: () => step(afterCard(lane, at + 1)) }] : [])])
}
/** The id of the deal that follows the card at `i`, also when it is not loaded yet. Null when it is the last of its stage. */
function afterCard(lane, i) {
  if (lane.cards[i + 1]) return lane.cards[i + 1].id
  if (lane.count <= lane.cards.length) return null
  const ids = shown.page.ids.filter((id) => !DRAG?.ids.includes(id))
  return ids[ids.indexOf(lane.cards[i].id) + 1] ?? null
}

// ---------- drawing ----------
let WIDTH = null
function boardView(data) {
  const lanes = lanesAfter(data.lanes)
  const board = h('div', { class: 'board', id: 'board', onpointerdown: press }, lanes.filter((l) => stageOf(l.stage)).map(laneView))
  board.addEventListener('click', pressCard)
  const wrap = h('div', { class: 'board-wrap' }, board)
  const fade = () => wrap.classList.toggle('more', board.scrollLeft + board.clientWidth < board.scrollWidth - 4)
  board.addEventListener('scroll', fade, { passive: true })
  WIDTH?.disconnect()
  WIDTH = new ResizeObserver(() => requestAnimationFrame(fade))
  WIDTH.observe(board)
  if (DRAG) requestAnimationFrame(aim)
  return wrap
}
function laneView(lane) {
  const s = stageOf(lane.stage)
  const label = t('board.lane', { name: s.name, n: lane.count })
  if (s.folded) return h('section', { class: 'lane folded', id: `lane-${s.id}`, 'data-stage': s.id, 'aria-label': label }, h('header', {}, icoBtn('right', t('board.unfold', { name: s.name }), () => fold(s, false), { class: 'small', id: `fold-${s.id}`, 'aria-expanded': false }), h('span', { class: 'stand' }, s.name), h('span', { class: 'count num' }, comma(lane.count))))
  const left = lane.count - lane.cards.length
  const more = () => { listOf('deal').show[s.id] = lane.cards.length + MORE; reload() }
  const list = h('ol', { onscroll: (e) => { const box = e.currentTarget; if (left > 0 && !DRAG && !box.asked && box.scrollTop + box.clientHeight > box.scrollHeight - 200) { box.asked = true; more() } } }, lane.cards.map(cardView),
    left > 0 && h('li', {}, btn(t('board.more', { n: Math.min(left, MORE) }), more, 'quiet small')),
    h('li', {}, h('button', { class: 'add', type: 'button', 'aria-label': t('board.add_to', { name: s.name }), onclick: () => openCreate('deal', { v: { stage: s.id } }) }, t('board.add'))))
  const under = s.kind === 'open' ? [h('span', {}, t('field.weighted')), h('b', {}, money(lane.weighted))] : [h('span', {}, t(`${s.kind}.percent`))]
  return h('section', { class: 'lane', id: `lane-${s.id}`, 'data-stage': s.id, 'aria-label': label },
    h('header', {}, h('span', { class: `pill ${stageCls(s)}`, title: s.name }, h('span', { class: 'cut' }, s.name)), h('span', { class: 'count num' }, comma(lane.count)), h('span', { class: 'gap' }), icoBtn('left', t('board.fold', { name: s.name }), () => fold(s, true), { class: 'small', id: `fold-${s.id}`, 'aria-expanded': true })),
    list, h('footer', {}, h('div', {}, h('span', {}, t('board.total')), h('b', {}, money(lane.total))), h('div', {}, under)))
}
function cardView(rec) {
  const { amount, close } = rec.v
  const { quiet_days: quiet, last_activity: last, next, late_tasks: late, stuck, close_late } = rec.calc
  const cls = ['card', listOf('deal').picked.has(rec.id) && 'picked', DRAG?.ids.includes(rec.id) && 'dragged', SIDE?.name === 'preview' && SIDE.id === rec.id && 'shown']
  const plan = late ? h('span', { class: 'late' }, t('board.late_tasks', { n: late })) : next ? h('span', {}, `${plain('deal', 'next_activity', next)} · ${t(`kind.${next.type}`)}`) : h('span', { class: 'none' }, t('board.nothing_next'))
  return h('li', { class: cls.filter(Boolean).join(' '), 'data-id': rec.id }, pickBox('deal', rec),
    h('button', { class: 'link name', type: 'button', onclick: (e) => { if (!e.metaKey && !e.ctrlKey) openRecord(rec.id, shown.page.ids) } }, rec.name, stuck && h('span', { class: 'stuck', role: 'img', 'aria-label': t('board.stuck', { n: rec.calc.stage_days ?? 0 }), title: t('board.stuck', { n: rec.calc.stage_days ?? 0 }) }, svg('glass', 14))),
    h('div', { class: 'money' + (amount == null ? ' none' : '') }, amount == null ? t('board.no_amount') : money(amount)),
    h('div', { class: 'fact' + (close_late ? ' late' : '') }, svg('cal', 13), close ? dayText(close) + (close_late ? ` · ${t('when.late')}` : '') : t('board.no_close')),
    rec.primary && h('div', { class: 'fact' }, svg(rec.primary.kind === 'contact' ? 'person' : 'build', 13), h('span', { class: 'cut', title: rec.primary.name }, rec.primary.name)),
    icoBtn('steps', t('board.move_menu', { name: rec.name }), (e) => moveMenu(e.currentTarget, rec), { class: 'small move', 'aria-haspopup': 'menu' }),
    h('div', { class: 'foot' }, h('div', { class: 'quiet-days' }, h('div', {}, last == null && !quiet ? t('board.never') : quiet ? t('board.quiet', { n: quiet }) : t('board.active_today')), plan),
      icoBtn('note', t('board.write', { name: rec.name, what: t('kind.note') }), () => openComposer('note', [rec.id]), { class: 'small' }), icoBtn('task', t('board.write', { name: rec.name, what: t('kind.task') }), () => openComposer('task', [rec.id]), { class: 'small' }), icoBtn('peek', t('board.write', { name: rec.name, what: t('do.preview') }), () => openPreview(rec.id), { class: 'small' })))
}
/** A press on the card itself. Its buttons do their own work, except when the person is choosing several. */
function pressCard(e) {
  const card = e.target.closest('.card')
  const button = e.target.closest('button, input')
  if (!card) return
  const id = Number(card.dataset.id)
  if ((e.metaKey || e.ctrlKey) && (!button || button.matches('.name'))) togglePick('deal', id)
  else if (!button) openPreview(id)
}
async function fold(s, on) {
  const width = () => byId(`lane-${s.id}`)?.getBoundingClientRect().width
  const from = width()
  s.folded = on
  drawAround(draw)
  byId(`fold-${s.id}`)?.focus()
  if (!stillOnly()) byId(`lane-${s.id}`).animate([{ flexBasis: `${from}px` }, { flexBasis: `${width()}px` }], { duration: 150, easing: 'ease-out' })
  run(() => call('stage.fold', { id: s.id, on }))
}

// ---------- dragging ----------
function press(e) {
  const card = e.target.closest('.card')
  if (!card || e.button || e.metaKey || e.ctrlKey || e.pointerType === 'touch' || DRAG || e.target.closest('input, .icon')) return
  const start = { x: e.clientX, y: e.clientY }
  const id = Number(card.dataset.id)
  const move = (ev) => {
    if (!DRAG) {
      if (Math.hypot(ev.clientX - start.x, ev.clientY - start.y) < 5) return
      if (!card.isConnected) return stop()
      lift(card, id, start)
    }
    Object.assign(DRAG, { x: ev.clientX, y: ev.clientY })
    follow()
    aim()
  }
  const stop = () => {
    removeEventListener('pointermove', move)
    removeEventListener('pointerup', up)
    removeEventListener('pointercancel', cancel)
    removeEventListener('blur', cancel)
    removeEventListener('keydown', key, true)
  }
  const up = () => { stop(); if (DRAG) { swallowClick(); drop() } }
  const cancel = () => { stop(); if (DRAG) letGo() }
  const key = (ev) => { if (ev.key === 'Escape' && DRAG) { ev.preventDefault(); ev.stopImmediatePropagation(); cancel() } }
  addEventListener('pointermove', move)
  addEventListener('pointerup', up)
  addEventListener('pointercancel', cancel)
  addEventListener('blur', cancel)
  addEventListener('keydown', key, true)
}
const cardOf = (id) => byId('board')?.querySelector(`.card[data-id="${id}"]`)
function lift(card, id, { x, y }) {
  const r = card.getBoundingClientRect()
  const ids = handful(id)
  const ghost = card.cloneNode(true)
  ghost.removeAttribute('data-id')
  ghost.className = 'card ghost' + (ids.length > 1 ? ' several' : '')
  ghost.inert = true
  ghost.style.width = `${r.width}px`
  if (ids.length > 1) ghost.append(h('span', { class: 'badge' }, comma(ids.length)))
  document.body.append(ghost)
  DRAG = { id, ids, ghost, from: Number(card.closest('.lane').dataset.stage), dx: x - r.left, dy: y - r.top, x, y, over: null, before: undefined }
  document.body.classList.add('dragging')
  for (const one of ids) cardOf(one)?.classList.add('dragged')
  requestAnimationFrame(glide)
}
function follow() {
  DRAG.ghost.style.left = `${DRAG.x - DRAG.dx}px`
  DRAG.ghost.style.top = `${DRAG.y - DRAG.dy}px`
}
/** Finds the lane and the place under the pointer and shows them. Cards have a place only while they stand in the order set by hand. */
function aim() {
  const board = byId('board')
  if (!DRAG || !board) return
  const lane = [...board.querySelectorAll('.lane')].find((l) => { const r = l.getBoundingClientRect(); return DRAG.x >= r.left - 4 && DRAG.x < r.right + 4 && DRAG.y >= r.top && DRAG.y <= r.bottom })
  const line = board.querySelector('.drop-line') ?? h('li', { class: 'drop-line', 'aria-hidden': 'true' })
  for (const other of board.querySelectorAll('.lane.over')) if (other !== lane) other.classList.remove('over')
  Object.assign(DRAG, { over: lane ? Number(lane.dataset.stage) : null, before: undefined })
  const list = lane?.querySelector('ol')
  if (lane && (byHand() || DRAG.over !== DRAG.from || DRAG.ids.length > 1)) lane.classList.add('over')
  if (!list || !byHand()) return line.remove()
  const cards = [...list.querySelectorAll('.card')].filter((c) => !DRAG.ids.includes(Number(c.dataset.id)))
  const next = cards.find((c) => { const r = c.getBoundingClientRect(); return DRAG.y < r.top + r.height / 2 })
  const data = shown.page.lanes.find((l) => l.stage === DRAG.over)
  const last = data.cards.findLastIndex((r) => !DRAG.ids.includes(r.id))
  DRAG.before = next ? Number(next.dataset.id) : last < 0 ? null : afterCard(data, last)
  const spot = next ?? [...list.children].find((c) => !c.matches('.card, .drop-line'))
  if (line.nextElementSibling !== spot || line.parentElement !== list) list.insertBefore(line, spot)
}
/** Near an edge the board slides along, and the lane under the pointer scrolls. */
function glide() {
  if (!DRAG) return
  const board = byId('board')
  if (board) {
    const push = (at, from, to) => (at < from + 56 ? -1 : at > to - 56 ? 1 : 0) * 12
    const r = board.getBoundingClientRect()
    const x = push(DRAG.x, r.left, r.right)
    const list = board.querySelector(`#lane-${DRAG.over} ol`)
    const box = list?.getBoundingClientRect()
    const y = list && DRAG.y > box.top - 40 && DRAG.y < box.bottom + 40 ? push(DRAG.y, box.top, box.bottom) : 0
    if (x) board.scrollLeft += x
    if (y) list.scrollTop += y
    if (x || y) aim()
  }
  requestAnimationFrame(glide)
}
function clearDrag() {
  const drag = DRAG
  DRAG = null
  document.body.classList.remove('dragging')
  byId('board')?.querySelector('.drop-line')?.remove()
  for (const node of document.querySelectorAll('.lane.over, .card.dragged')) node.classList.remove('over', 'dragged')
  return drag
}
function drop() {
  const { id, ids, ghost, from, over, before } = clearDrag()
  const cards = shown.page.lanes?.find((l) => l.stage === from)?.cards ?? []
  const at = cards.findIndex((r) => r.id === id)
  const same = ids.length === 1 && over === from
  if (over === null || (same && byHand() && at >= 0 && before === (cards[at + 1]?.id ?? null))) return settle(ghost, id)
  if (same && !byHand()) {
    settle(ghost, id)
    return say(t('board.not_by_hand'), { acts: [[t('board.by_hand'), () => change('deal', { sort: [] })]] })
  }
  moveDeals(ids, over, { ...(before !== undefined && { before }), was: ids.length === 1 ? from : undefined })
  settle(ghost, id)
}
const letGo = () => { const { ghost, id } = clearDrag(); settle(ghost, id) }
/** The card in the hand goes to its place in the board. */
async function settle(ghost, id) {
  const card = cardOf(id)
  if (card && !stillOnly()) {
    const r = card.getBoundingClientRect()
    card.style.visibility = 'hidden'
    await ghost.animate([{ left: ghost.style.left, top: ghost.style.top }, { left: `${r.left}px`, top: `${r.top}px` }], { duration: 150, easing: 'ease-out', fill: 'forwards' }).finished.catch(() => {})
    card.style.visibility = ''
  }
  ghost.remove()
}

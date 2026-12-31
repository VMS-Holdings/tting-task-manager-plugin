// The board: what to take care of, the rates, and the cards in their columns.
const filtered = () => !!(U.season || U.q)
const cardsNow = () => S.columns.flatMap((c) => c.cards)

function drawBar() {
  paint('bar', [U.view, S.empty, S.experiences.length, S.trash, U.pasting], () => S.empty ? [] : [
    h('div', { class: 'tabs', role: 'tablist' }, [['board', t('tab.board')], ['exp', t('tab.experiences', { n: S.experiences.length })]].map(([key, text]) =>
      h('button', { type: 'button', role: 'tab', id: 'tab-' + key, 'aria-selected': String(U.view === key), onclick: () => show(key) }, text))),
    h('div', { class: 'tools' },
      btn([svg('trash', 15), t('trash.open'), S.trash > 0 && h('span', { class: 'num' }, comma(S.trash))], () => show('trash'), 'quiet', { id: 'open-trash', 'aria-current': U.view === 'trash' ? 'page' : null }),
      btn([svg('plus', 15), t('paste.direct')], newCard, '', { id: 'add-card' }),
      btn([svg('text', 15), t('paste.open')], togglePaste, 'accent', { id: 'open-paste', 'aria-expanded': String(!!U.pasting && U.view === 'board') })),
  ])
}
function drawBanner() {
  const { cards, experiences } = S.sample
  paint('banner', [cards + experiences > 0, U.view === 'write'], () => cards + experiences > 0 && U.view !== 'write' && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })))
}
const clearSample = () => once('sample', async () => {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true)) return
  await call('sample.clear')
  await load()
  say(t('sample.cleared'))
})

function drawBoard() {
  drawTodo()
  drawFilters()
  const hidden = filtered() && U.added.some((id) => !cardsNow().some((c) => c.id === id))
  paint('board-note', [hidden], () => hidden && notice(t('preview.hidden'), [[t('preview.show_all'), clearFilter, 'show-all']], { tone: 'calm' }))
  const none = !S.total ? ['board.empty', t('paste.open'), openPaste] : !S.shown ? ['board.no_match', t('board.clear_filter'), clearFilter] : null
  byId('stages').hidden = !narrow.matches || !!none
  paint('stages', [U.stage, S.columns.map((c) => c.cards.length)], () => S.columns.map((c) => h('button', { type: 'button', 'data-stage': c.key, 'aria-pressed': String(U.stage === c.key), onclick: () => { U.stage = c.key; drawBoard() } }, t('stage.' + c.key), h('span', { class: 'num' }, comma(c.cards.length)))))
  const shown = narrow.matches ? S.columns.filter((c) => c.key === U.stage) : S.columns
  if (!U.drag) paint('board', [none?.[0], shown, S.mine > 0, [...U.fresh], S.today], () => none ? h('div', { class: 'none' }, h('p', {}, t(none[0])), btn(none[1], none[2])) : shown.map(column))
}

// ---------- what to take care of ----------
function drawTodo() {
  byId('todo').hidden = !S.total
  paint('todo', [S.todo, U.allTodo], () => {
    const more = S.todo.length - 3
    return [
      h('header', {}, h('h2', {}, t('todo.title')), more > 0 && link(U.allTodo ? t('todo.fold') : t('todo.more', { n: more }), () => { U.allTodo = !U.allTodo; drawTodo() }, { id: 'todo-more', 'aria-expanded': String(!!U.allTodo) })),
      S.todo.length ? h('ul', {}, (U.allTodo ? S.todo : S.todo.slice(0, 3)).map(todoLine)) : h('p', { class: 'hint' }, t('todo.none')),
    ]
  })
}
function todoLine(x) {
  const what = x.type === 'event' ? x.title : x.type === 'late' ? t('todo.late') : !x.total ? '' : x.left ? t('todo.left', { n: x.left }) : t('todo.done')
  const open = () => x.type !== 'event' && x.question_id ? openWrite(x.card_id, x.question_id) : openCard(x.card_id)
  return h('li', { 'data-id': `${x.type}-${x.event_id ?? x.card_id}`, 'data-todo': x.card_id },
    h('button', { type: 'button', class: 'go', 'data-k': `todo-${x.type}-${x.event_id ?? x.card_id}`, onclick: open }, h('b', {}, x.company), h('span', { class: 'line' }, dueMark(x.due, x.type === 'event'), what && h('span', {}, what))),
    x.type === 'late' && h('span', { class: 'acts' }, btn(t('todo.submitted'), () => moveCard({ id: x.card_id, stage: 'writing' }, 'submitted'), 'small'), btn(t('todo.missed'), () => moveCard({ id: x.card_id, stage: 'writing' }, 'missed'), 'small')))
}

// ---------- filters and rates ----------
const search = h('input', { id: 'search', type: 'search', autocomplete: 'off', spellcheck: 'false' })
let searchTimer
const look = () => { clearTimeout(searchTimer); searchTimer = setTimeout(() => { const q = search.value.trim(); if (q !== U.q) { U.q = q; U.added = []; load() } }, 200) }
search.addEventListener('input', (e) => { if (!e.isComposing) look() })
search.addEventListener('compositionend', look)
const seasonSlot = h('div', {}), rateSlot = h('dl', { id: 'rates' })
const seasonText = (s) => t(s.half === 1 ? 'board.first_half' : 'board.second_half', { year: String(s.year) })
function drawFilters() {
  const bar = byId('filters')
  bar.hidden = !S.total
  if (!search.isConnected) into(bar, seasonSlot, search, rateSlot)
  search.placeholder = t('board.search')
  search.setAttribute('aria-label', t('board.search'))
  paint(seasonSlot, [S.seasons, U.season], () => select(U.season ?? '', [['', t('board.all_seasons')], ...S.seasons.map((s) => [s.key, `${seasonText(s)} (${comma(s.n)})`])], (v) => { U.season = v || null; U.added = []; load() }, { id: 'season', 'aria-label': t('board.season') }))
  paint(rateSlot, S.rates, () => [h('dt', { class: 'title' }, t('rate.title')), S.rates.map((r) => h('div', {}, h('dt', {}, t('rate.' + r.key)), h('dd', {}, r.percent == null ? '-' : t('rate.value', r))))])
}
function clearFilter() {
  U.season = null
  U.q = search.value = ''
  U.added = []
  return load()
}

// ---------- columns and cards ----------
const column = (c) => h('section', { class: 'column', 'data-column': c.key, 'aria-label': t('stage.' + c.key) },
  !narrow.matches && h('header', {}, h('h3', {}, t('stage.' + c.key)), h('span', { class: 'num' }, comma(c.cards.length))),
  c.cards.length ? c.cards.map(cardView) : h('p', { class: 'hint' }, t(narrow.matches ? 'board.none_here' : 'board.drop')))
function cardView(c) {
  const stopped = c.column === 'stopped'
  const foot = [
    c.due && dueMark(c.due),
    c.stage === 'writing' && c.progress && h('span', { class: 'progress num', title: t('board.progress', c.progress), 'aria-label': t('board.progress', c.progress) }, `${c.progress.done}/${c.progress.total}`),
    c.stage !== 'writing' && c.next && h('span', { class: 'next' }, h('span', {}, c.next.title), dueMark(c.next.due, true)),
    stopped && stageBtn(c),
  ].filter(Boolean)
  return h('article', { class: 'card' + (U.fresh.has(c.id) ? ' fresh' : ''), 'data-id': c.id, 'data-card': c.id, onpointerdown: (e) => grab(e, c), onclick: (e) => { if (!e.target.closest('.stage') && !U.dragged) openCard(c.id, 'card' + c.id) } },
    h('div', { class: 'top' }, h('button', { type: 'button', class: 'open', 'data-k': 'card' + c.id }, c.company),
      !stopped && h('button', { type: 'button', class: 'icon stage', 'data-k': 'stage' + c.id, 'aria-haspopup': 'menu', 'aria-label': t('board.change_stage', { company: c.company }), title: t('board.change_stage', { company: c.company }), onclick: (e) => stageMenu(e.currentTarget, c) }, svg('chevron', 14))),
    (c.role || (c.sample && S.mine > 0)) && h('p', { class: 'role' }, c.role, c.sample && S.mine > 0 && h('span', { class: 'tag' }, t('board.sample_card'))),
    foot.length > 0 && h('div', { class: 'foot' }, foot))
}
/** The stage in words. Pressed, it gives all eleven to choose from. */
const stageBtn = (c, extra = {}) => h('button', { type: 'button', class: 'stage', 'data-k': 'stage' + c.id, 'aria-haspopup': 'menu', title: t('board.change_stage', { company: c.company }), onclick: (e) => stageMenu(e.currentTarget, c), ...extra }, h('span', {}, t('stage.' + c.stage)), svg('chevron', 12))
const stageMenu = (anchor, c) => openMenu(anchor, t('board.change_stage', { company: c.company }), STAGES.map((s) => ({ text: t('stage.' + s), value: s, checked: s === c.stage, run: () => s !== c.stage && moveCard(c, s) })))

/** `to` is a stage, or `stopped` for the one that follows from where the card was. */
const moveCard = (c, to) => once('move', async () => {
  const r = await call('card.stage', { id: c.id, from: c.stage, to })
  await load()
  if (r.gone) return say(t(r.gone === 'trash' ? 'clash.in_trash' : 'clash.gone'), { error: true })
  if (r.moved) return say(t('board.already', { stage: t('stage.' + columnOf(r.moved)) }), { error: true, ms: 6000 })
  const stage = t('stage.' + columnOf(r.stage)), left = r.was.stage === 'writing' && r.stage === 'submitted' ? r.left : 0
  undoable(left ? t('board.moved_left', { stage, n: left }) : t('board.moved', { stage }), () => call('card.unstage', { id: c.id, stage: r.stage, was: r.was }))
})

// ---------- dragging ----------
function grab(e, c) {
  if (e.button || e.pointerType === 'touch' || narrow.matches || e.target.closest('.stage')) return
  const el = e.currentTarget, from = { x: e.clientX, y: e.clientY }, r = el.getBoundingClientRect()
  let ghost = null, over = null, last = from, scroller = 0
  U.dragged = false
  const aim = () => {
    ghost.style.transform = `translate(${last.x - from.x}px, ${last.y - from.y}px)`
    const now = document.elementFromPoint(last.x, last.y)?.closest('[data-column]')
    if (now === over) return
    over?.classList.remove('aimed')
    over = now
    if (over && over.dataset.column !== c.column) over.classList.add('aimed')
  }
  const move = (m) => {
    last = { x: m.clientX, y: m.clientY }
    if (!ghost) {
      if (Math.hypot(last.x - from.x, last.y - from.y) <= 5) return
      U.drag = U.dragged = true
      el.setPointerCapture(e.pointerId)
      getSelection().removeAllRanges()
      ghost = el.cloneNode(true)
      ghost.className = 'card ghost'
      ghost.setAttribute('aria-hidden', 'true')
      Object.assign(ghost.style, { left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px` })
      document.body.append(ghost)
      document.body.classList.add('dragging')
      el.classList.add('held')
      scroller = setInterval(() => {
        const by = last.y < 48 ? -12 : last.y > innerHeight - 48 ? 12 : 0
        if (by) { scrollBy(0, by); aim() }
      }, 16)
    }
    aim()
  }
  const end = (go) => {
    removeEventListener('pointermove', move)
    removeEventListener('pointerup', up)
    removeEventListener('pointercancel', cancel)
    removeEventListener('keydown', escape, true)
    clearInterval(scroller)
    if (!ghost) return
    ghost.remove()
    document.body.classList.remove('dragging')
    el.classList.remove('held')
    over?.classList.remove('aimed')
    U.drag = false
    // The click that ends a drag comes right after this.
    setTimeout(() => { U.dragged = false }, 50)
    if (go && over && over.dataset.column !== c.column) moveCard(c, over.dataset.column)
    else drawBoard()
  }
  const up = () => end(true), cancel = () => end(false)
  const escape = (k) => { if (k.key === 'Escape' && ghost) { k.stopPropagation(); cancel() } }
  addEventListener('pointermove', move)
  addEventListener('pointerup', up)
  addEventListener('pointercancel', cancel)
  addEventListener('keydown', escape, true)
}

// The board: a column for each stage, cards that are dragged or moved from their menu.
function drawBoard() {
  const p = S.project, seen = p.tasks.filter(fits)
  if (narrow.matches && !stageOf(U.stage)) U.stage = firstStage().id
  const columns = narrow.matches ? [stageOf(U.stage)] : p.stages
  put('view',
    filtering() && !seen.length && nothingFits(),
    narrow.matches && stageTabs(p, seen),
    h('div', { id: 'board', 'data-scroll': 'board' }, columns.map((stage) => column(stage, seen.filter((k) => same(k.stage, stage.id))))))
}
function stageTabs(p, seen) {
  return h('div', { class: 'stagetabs', role: 'tablist', 'data-scroll': 'stagetabs', onkeydown: (e) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
    if (!step) return
    e.preventDefault()
    const at = p.stages.findIndex((x) => same(x.id, U.stage)), next = p.stages[(at + step + p.stages.length) % p.stages.length]
    U.stage = next.id
    paint('view')
    whenDrawn(() => document.querySelector(`[data-stage-tab="${next.id}"]`)?.focus())
  } }, p.stages.map((x) => h('button', { type: 'button', role: 'tab', class: 'pill', 'data-stage-tab': x.id, 'aria-selected': String(same(x.id, U.stage)), tabindex: same(x.id, U.stage) ? '0' : '-1', onclick: () => { U.stage = x.id; paint('view') } },
    x.name, h('span', { class: 'count num' }, comma(seen.filter((k) => same(k.stage, x.id)).length)))))
}
const setFold = (stage, folded) => run(() => call('stage.set', { id: stage.id, folded }))
function column(stage, tasks) {
  const count = filtering() ? `${comma(tasks.length)}/${comma(stage.count)}` : comma(stage.count)
  if (stage.folded && !narrow.matches) {
    return h('button', { type: 'button', class: 'column folded', 'data-stage': stage.id, 'aria-label': `${t('stage.unfold', { name: stage.name })}, ${t('unit.tasks', { n: stage.count })}`, 'aria-expanded': 'false', onclick: () => setFold(stage, false) },
      h('span', { class: 'count num' }, count), h('span', { class: 'upright' }, stage.name))
  }
  const empty = !S.project.tasks.length && stage.kind === 'first'
  return h('section', { class: 'column', 'data-id': stage.id, 'data-stage': stage.id, 'aria-label': stage.name },
    h('header', {},
      stage.kind === 'last' && svg('check', 14),
      h('h2', { class: 'one', title: stage.name }, stage.name), h('span', { class: 'count num' }, count), h('span', { class: 'gap' }),
      !narrow.matches && icoBtn('fold', t('stage.fold', { name: stage.name }), () => setFold(stage, true), { id: `fold-${stage.id}`, 'aria-expanded': 'true' }),
      menuBtn('more', t('stage.menu', { name: stage.name }), () => stageItems(stage), { id: `stage-menu-${stage.id}` })),
    h('div', { class: 'cards', 'data-scroll': 'stage-' + stage.id },
      empty && h('p', { class: 'hint first' }, t('board.first')),
      tasks.map(card),
      same(U.adding?.stage, stage.id) || (empty && !U.adding)
        ? titleBox({ id: 'new-in-' + stage.id, class: 'newcard', onblur: (e) => { if (!drawing && !e.target.value.trim() && U.adding) { U.adding = null; paint('view') } } }, U.adding?.text, (v) => { U.adding = { stage: stage.id, text: v } }, (titles) => addCards(stage, titles), stopAdding)
        : h('button', { type: 'button', class: 'addcard', id: 'add-in-' + stage.id, onclick: () => startAdding(stage.id) }, svg('plus', 14), h('span', {}, t('board.add')))))
}

// ---------- adding ----------
async function startAdding(id) {
  if (U.adding?.text?.trim() && !same(U.adding.stage, id) && !await mayDrop()) return
  U.adding = { stage: id, text: '' }
  paint('view')
  whenDrawn(() => { const box = byId('new-in-' + id); box?.focus({ preventScroll: true }); box?.scrollIntoView({ block: 'nearest' }) })
}
async function stopAdding() {
  const id = U.adding?.stage
  if (U.adding?.text?.trim() && !await mayDrop()) return
  U.adding = null
  paint('view')
  whenDrawn(() => byId('add-in-' + id)?.focus({ preventScroll: true }))
}
/** The box stays for the next title. What could not be added comes back into it. */
async function addCards(stage, titles) {
  U.adding = { stage: stage.id, text: '' }
  const box = byId('new-in-' + stage.id)
  if (box) box.value = ''
  const project = S.project.id
  const r = await run(() => call('task.add', { project, rows: titles.map((title) => ({ title, stage: stage.id })) }), t('board.added', { n: titles.length }))
  if (!r && titles.length === 1 && U.adding && !U.adding.text) { U.adding.text = titles[0]; paint('view') }
  whenDrawn(() => { const now = byId('new-in-' + stage.id); now?.focus({ preventScroll: true }); now?.scrollIntoView({ block: 'nearest' }) })
}

// ---------- a card ----------
function card(task) {
  const label = labelOf(task.label), who = personOf(task.person)
  const title = h('button', { type: 'button', class: 'cardtitle', 'data-open': task.id }, task.title)
  return h('article', { class: 'card' + (task.done ? ' done' : ''), 'data-id': task.id, 'data-task': task.id, onpointerdown: (e) => { if (!narrow.matches && !e.target.closest('.icon')) dragCard(e, task) }, onclick: (e) => { if (!e.target.closest('.icon')) openTask(task.id) } },
    h('div', { class: 'cardtop' }, label ? labelChip(label) : title, h('span', { class: 'gap' }),
      menuBtn('more', t('board.card_menu', { title: task.title }), () => cardItems(task), { id: `card-menu-${task.id}` })),
    label && title,
    h('div', { class: 'facts' },
      task.due && h('span', { class: 'fact num' }, svg('calendar', 13), h('span', {}, task.done && task.doneOn ? dayText(task.doneOn) : spanText(task.start, task.due))),
      markChip(task),
      task.blocked && chip('ban', t('board.blocked'), 'late', { title: task.blocked }),
      !task.done && task.waits > 0 && chip('link', t('board.waits', { n: task.waits }), 'quiet'),
      task.checks.length > 0 && h('span', { class: 'fact num', 'aria-label': checkText(task) }, svg('list', 13), h('span', {}, `${task.checks.filter((c) => c.done).length}/${task.checks.length}`)),
      who && h('span', { class: 'fact who' }, svg('user', 13), h('span', {}, who.name))))
}
function moveTask(task, stage, more = {}) {
  const was = stageOf(task.stage), to = stage ?? was
  const said = same(was.id, to.id) ? t('task.saved') : to.kind === 'last' ? t('board.finished') : was.kind === 'last' ? t('board.reopened', { stage: to.name }) : t('board.moved', { stage: to.name })
  return run(() => call('task.move', { ids: [task.id], ...(stage && { stage: stage.id }), ...more }), said)
}
const finishTask = (task) => moveTask(task, task.done ? firstStage() : lastStage())
const archiveTask = (task) => run(() => call('task.archive', { ids: [task.id] }), t('board.archived'))
function cardItems(task) {
  const mates = S.project.tasks.filter((k) => same(k.stage, task.stage)), i = mates.findIndex((k) => k.id === task.id)
  return [
    { head: t('board.move_to') },
    ...S.project.stages.map((x) => ({ do: 'stage-' + x.id, text: x.name, on: same(x.id, task.stage), go: () => { if (!same(x.id, task.stage)) moveTask(task, x) } })),
    { line: true },
    { do: 'up', text: t('board.up'), icon: 'up', disabled: task.done || i <= 0, go: () => moveTask(task, null, { by: -1 }) },
    { do: 'down', text: t('board.down'), icon: 'down', disabled: task.done || i >= mates.length - 1, go: () => moveTask(task, null, { by: 1 }) },
    { do: 'finish', text: t(task.done ? 'board.reopen' : 'board.finish'), icon: task.done ? 'undo' : 'check', go: () => finishTask(task) },
    { do: 'archive-task', text: t('board.archive'), icon: 'archive', go: () => archiveTask(task) }]
}

// ---------- dragging a card ----------
function dragCard(e, task) {
  const el = e.currentTarget, r = el.getBoundingClientRect(), gx = e.clientX - r.left, gy = e.clientY - r.top
  const line = h('div', { class: 'dropline' })
  let ghost, over = null, above = null
  follow(e, {
    scroll: (ev, dx, dy) => {
      const sideways = edgeScroll(byId('board'), ev, dx, 0), down = edgeScroll(over?.querySelector('.cards'), ev, 0, dy)
      return sideways || down
    },
    begin() {
      ghost = el.cloneNode(true)
      ghost.removeAttribute('data-id')
      ghost.removeAttribute('data-task')
      ghost.classList.add('ghost')
      ghost.style.width = r.width + 'px'
      document.body.append(ghost)
      el.classList.add('lifted')
    },
    move(ev) {
      ghost.style.transform = `translate(${ev.clientX - gx}px, ${ev.clientY - gy}px)`
      const now = document.elementFromPoint(ev.clientX, ev.clientY)?.closest?.('[data-stage]') ?? null
      if (now !== over) { over?.classList.remove('over'); now?.classList.add('over'); over = now }
      above = null
      const cards = over?.querySelector('.cards')
      if (!cards) return line.remove()
      const last = stageOf(over.dataset.stage).kind === 'last'
      const next = last ? null : [...cards.querySelectorAll('.card:not(.lifted)')].find((c) => { const b = c.getBoundingClientRect(); return ev.clientY < b.top + b.height / 2 })
      above = next ? taskOf(next.dataset.task) : null
      const at = next ?? cards.querySelector('.addcard, .newcard')
      // The end is kept in the order of the day a task was done, so there is no place to show.
      if (last) line.remove()
      else if (line.nextSibling !== at || line.parentNode !== cards) cards.insertBefore(line, at)
    },
    end(ok) {
      ghost.remove()
      line.remove()
      over?.classList.remove('over')
      el.classList.remove('lifted')
      const stage = ok && over && stageOf(over.dataset.stage)
      if (!stage) return
      if (same(stage.id, task.stage)) {
        if (stage.kind === 'last') return
        const mates = S.project.tasks.filter((k) => same(k.stage, stage.id) && fits(k)), i = mates.findIndex((k) => k.id === task.id)
        if ((mates[i + 1]?.id ?? null) === (above?.id ?? null)) return
      }
      // It stays where it was dropped until the answer comes.
      const cards = over.querySelector('.cards')
      if (cards) cards.insertBefore(el, above ? cards.querySelector(`[data-task="${above.id}"]`) : stage.kind === 'last' ? cards.firstChild : cards.querySelector('.addcard, .newcard'))
      moveTask(task, stage, { above: above?.id ?? null })
    },
  })
}

// ---------- the stage menu ----------
function stageItems(stage) {
  const all = S.project.stages, i = all.findIndex((x) => x.id === stage.id), mid = stage.kind === 'mid'
  return [
    { do: 'rename', text: t('stage.rename'), icon: 'pen', go: () => openDialog('stage', { stage }) },
    { do: 'left', text: t('stage.left'), icon: 'left', disabled: !mid || i <= 1, go: () => moveStage(stage, -1) },
    { do: 'right', text: t('stage.right'), icon: 'right', disabled: !mid || i >= all.length - 2, go: () => moveStage(stage, 1) },
    { do: 'add', text: t('stage.add'), icon: 'plus', disabled: all.length >= 8, go: () => openDialog('stage', { after: stage }) },
    { do: 'delete', text: t('stage.delete'), icon: 'trash', danger: true, disabled: !mid || all.length <= 2, go: () => deleteStage(stage) }]
}
const moveStage = (stage, by) => run(() => call('stage.move', { id: stage.id, by }), t('task.saved'))
async function deleteStage(stage) {
  if (stage.count) return openDialog('stage-delete', { stage })
  if (await confirmAsk(t('stage.delete_ask', { name: stage.name }), '', t('stage.delete'), true)) await run(() => call('stage.delete', { id: stage.id }), t('stage.deleted'))
}

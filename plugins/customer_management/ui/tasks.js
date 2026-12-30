// To-dos of every record in one list.
const TASK_TABS = ['all', 'today', 'late', 'coming', 'done']
const TODO = { tab: 'all', q: '', limit: 100, picked: new Set() }
let todoTurn = 0
const loadTasks = () => call('tasks', { tab: TODO.tab, q: TODO.q.trim() || undefined, limit: TODO.limit })
const findTasks = later(async () => {
  const mine = ++todoTurn
  try {
    const data = await loadTasks()
    if (mine !== todoTurn || G.page !== 'tasks' || !byId('todo-list')) return
    shown.page = data
    put('todo-list', taskList(data))
  } catch (e) { sayError(e) }
})

PAGES.tasks = {
  load: loadTasks,
  draw(g, data) {
    markPainted()
    const input = h('input', { type: 'search', id: 'q', value: TODO.q, placeholder: t('tasks.find'), 'aria-label': t('tasks.find'), oninput: () => { TODO.q = input.value; findTasks() } })
    return [
      h('div', { class: 'views' }, h('div', { role: 'tablist', 'aria-label': t('nav.tasks') }, TASK_TABS.map((tab) => h('button', { type: 'button', role: 'tab', id: `tasks-${tab}`, 'aria-selected': TODO.tab === tab, onclick: () => { Object.assign(TODO, { tab, limit: 100 }); TODO.picked.clear(); reload() } }, t(`tasks.tab.${tab}`), ' ', h('span', { class: 'num' }, comma(data.counts[tab]))))),
        h('span', { class: 'gap' }), btn([svg('plus', 15), t('tasks.add')], () => openComposer('task', []), 'accent small', { id: 'add' })),
      h('div', { class: 'tools' }, h('div', { class: 'search' }, svg('search', 15), input)),
      h('div', { id: 'todo-list', class: 'todo-page' }, taskList(data)),
    ]
  },
}
function taskList({ rows, counts }) {
  const ids = new Set(rows.map((a) => a.id))
  TODO.picked.forEach((id) => ids.has(id) || TODO.picked.delete(id))
  if (!rows.length) return TODO.q.trim() ? nothing(t('tasks.no_match'), null, btn(t('do.clear'), () => { TODO.q = ''; reload() })) : nothing([svg(TODO.tab === 'done' ? 'task' : 'check', 32), h('span', {}, t(`tasks.none.${TODO.tab}`))], t(`tasks.none_body.${TODO.tab}`), TODO.tab !== 'done' && btn([svg('plus', 15), t('tasks.add')], () => openComposer('task', [])))
  const picked = rows.filter((a) => TODO.picked.has(a.id))
  return [
    picked.length > 0 && h('div', { class: 'picked-bar' }, h('span', {}, t('tasks.picked', { n: picked.length })), picked.length < rows.length && btn(t('tasks.pick_all', { n: rows.length }), () => { rows.forEach((a) => TODO.picked.add(a.id)); repaint() }),
      btn([svg('check', 14), t(TODO.tab === 'done' ? 'tasks.undone' : 'do.done')], () => finishTasks(picked, TODO.tab !== 'done')), btn([svg('trash', 14), t('do.delete')], () => trashActs(picked)), h('span', { class: 'gap' }), icoBtn('x', t('tasks.unpick'), () => { TODO.picked.clear(); repaint() })),
    h('ul', { class: 'todos' }, rows.map(taskRow)),
    !TODO.q.trim() && counts[TODO.tab] > rows.length && h('div', { class: 'more-row' }, btn(t('stream.more', { n: counts[TODO.tab] - rows.length }), () => { TODO.limit += 200; reload() })),
  ]
}
function taskRow(a) {
  const pick = (e) => { if (e.target.checked) TODO.picked.add(a.id); else TODO.picked.delete(a.id); repaint() }
  const edit = () => openComposer('task', [], { act: a })
  const type = a.task_type === 'call' ? 'call' : a.task_type === 'email' ? 'mail' : 'task'
  return h('li', { class: 'todo', 'data-id': a.id }, h('input', { type: 'checkbox', checked: TODO.picked.has(a.id), 'aria-label': t('tasks.pick', { name: a.title }), onchange: pick }), tickBtn(a),
    h('span', { class: `kind ${{ call: 'call', mail: 'message', task: 'task' }[type]}`, title: t(`opt.task_type.${a.task_type ?? 'todo'}`), role: 'img', 'aria-label': t(`opt.task_type.${a.task_type ?? 'todo'}`) }, svg(type, 13)),
    h('div', { class: 'gap' }, h('button', { class: `link name todo-name ${a.done_at ? 'done-text' : ''}`, type: 'button', onclick: edit }, a.title),
      a.links.length > 0 && h('div', { class: 'todo-links' }, a.links.slice(0, 3).map((l) => h('button', { class: 'link', type: 'button', onclick: () => openRecord(l.id) }, l.name || t('none'))), a.links.length > 3 && h('span', {}, t('tasks.more_links', { n: a.links.length - 3 })))),
    a.repeat && h('span', { class: 'hint', title: t(`composer.repeat.${a.repeat.unit}`, { n: a.repeat.every }) }, svg('repeat', 14)), a.priority && levelMark(a.priority),
    h('span', { class: `num todo-due ${a.late ? 'late' : 'hint'}` }, a.late ? `${actWhen(a)} · ${t('when.late')}` : actWhen(a)),
    icoBtn('dots', t('stream.menu', { name: a.title }), (e) => menu(e.currentTarget, [{ text: t('do.edit'), icon: 'pen', work: edit }, { text: t('tasks.follow'), icon: 'plus', work: () => followTask(a) }, null, { text: t('do.delete'), icon: 'trash', danger: true, work: () => trashActs([a]) }]), { class: 'small', 'aria-haspopup': 'menu' }))
}
/** The round mark in front of a to-do, in this list and on the cards of a record. */
const tickBtn = (a) => h('button', { class: 'tick' + (a.late ? ' late' : ''), type: 'button', role: 'checkbox', 'aria-checked': !!a.done_at, 'aria-label': t('tasks.tick', { name: a.title }), title: t(a.done_at ? 'tasks.undone' : 'do.done'), onclick: () => finishTasks([a], !a.done_at) }, svg('check', 12))
const followTask = (a) => openComposer('task', a.links.map((l) => l.id), { title: t('composer.follow_title', { name: a.links[0]?.name ?? '' }).trim(), due: plusDays(S.today, 7) })
async function finishTasks(tasks, done) {
  const answer = await run(() => call('act.done', { ids: tasks.map((a) => a.id), done }))
  if (!answer || !answerOk(answer)) return
  TODO.picked.clear()
  repaint()
  undoable(done ? t('tasks.finished', { n: tasks.length }) : t('tasks.back'), answer.batch, done && tasks.length === 1 ? [[t('tasks.follow'), () => followTask(tasks[0])]] : [])
}

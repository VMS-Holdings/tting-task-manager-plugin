// How it is going: progress, what is late, fitting it again, what is left for whom, and copying it out.
function drawStatus() {
  const p = S.project, s = p.status
  if (!s.total) return put('view', h('div', { id: 'status' }, h('div', { class: 'empty' }, svg('list', 26), h('p', {}, t('status.empty')), btn([svg('plus', 14), t('head.add_task')], () => openDialog('add'), '', { id: 'status-add' }))))
  readCopies()
  const fact = (name, value, more) => h('div', {}, h('dt', {}, name), h('dd', {}, value, more))
  put('view', h('div', { id: 'status' },
    h('section', { class: 'part', 'aria-label': t('status.progress') },
      h('div', { class: 'progress' },
        h('b', { class: 'percent num' }, new Intl.NumberFormat(lang, { style: 'percent' }).format(s.percent / 100)),
        h('div', {}, meter(s.percent, 'tall'), h('p', {}, t('status.done_of', { done: s.done, total: s.total })), s.should.total > 0 && h('p', { class: 'hint' }, t('status.should', { n: s.should.total, done: s.should.done })))),
      h('dl', { class: 'keyfacts' },
        fact(t('status.due'), p.due ? h('b', {}, dayText(p.due)) : h('span', { class: 'dim' }, t('status.no_due'))),
        s.allDone ? fact(t('status.all_done'), h('span', {}, s.lastDone ? t('status.last_done', { day: dayText(s.lastDone) }) : ''))
          : fact(t('status.finish'), s.finish ? h('b', {}, dayText(s.finish)) : h('span', { class: 'dim' }, t('status.no_finish')), s.gap != null && gapChip(s.gap)))),
    h('section', { class: 'part' }, h('h2', {}, t('status.spots')),
      s.spots.length ? h('ul', { class: 'spots' }, s.spots.map((x, i) => h('li', {}, spotLine(x, i)))) : h('p', { class: 'calm' }, svg('check', 15), h('span', {}, t('status.no_spots')))),
    !s.allDone && fixPart(),
    h('section', { class: 'part' }, h('h2', {}, t('status.people')), peopleRows(s.people)),
    h('section', { class: 'part' }, h('h2', {}, t('status.stages')), stageRows(s.stages)),
    h('div', { class: 'acts' },
      btn([svg('copy', 14), t('status.copy')], () => copyOut('status', 'status.copied'), '', { id: 'copy-status' }),
      btn([svg('copy', 14), t('status.copy_table')], () => copyOut('table', 'status.copied_table'), '', { id: 'copy-table' }))))
}

const SPOT_ICONS = { late: 'alert', not_started: 'clock', blocked: 'ban', overlap: 'users', nobody: 'nobody', no_date: 'calendar' }
function spotLine(x, i) {
  if (x.kind === 'more') return h('p', { class: 'hint more' }, x.text)
  const go = x.task != null ? () => openTask(x.task) : x.person != null ? () => showPerson(x.person) : x.kind === 'no_date' ? () => { clearFilters(); U.byDue = 'none'; showTab('board') } : null
  const inside = [svg(SPOT_ICONS[x.kind] ?? 'alert', 16), h('span', {}, x.text)]
  return go ? h('button', { type: 'button', class: 'line', 'data-spot': i, onclick: go }, inside, svg('right', 14)) : h('p', { class: 'line' }, inside)
}
/** The timeline with only this person's tasks. */
function showPerson(id) {
  Object.assign(U, { find: '', byLabel: '', byDue: '', byPerson: id == null ? 'none' : String(id) })
  showTab('timeline')
}
function peopleRows(people) {
  if (!people.length) return h('p', { class: 'dim' }, t('common.none'))
  const top = Math.max(1, ...people.map((x) => x.days))
  return h('ul', { class: 'loadrows' }, people.map((x) => h('li', { 'data-id': x.id ?? 'none' }, h('button', { type: 'button', class: 'line', 'data-person': x.id ?? 'none', onclick: () => showPerson(x.id) },
    h('span', { class: 'who' + (x.id == null ? ' dim' : '') }, x.id == null ? t('common.nobody') : x.name),
    meter(x.days / top * 100),
    h('span', { class: 'words' }, x.open ? [
      h('span', {}, t('status.days_left', { n: x.days })), h('span', { class: 'hint' }, t('status.left', { n: x.open })),
      x.late > 0 && chip('alert', t('status.late', { n: x.late }), 'late'), x.overlap > 0 && chip('users', t('status.overlap', { n: x.overlap }), 'quiet')] : h('span', { class: 'hint' }, t('status.free')))))))
}
function stageRows(stages) {
  const top = Math.max(1, ...stages.map((x) => x.count))
  return h('ul', { class: 'loadrows' }, stages.map((x) => h('li', { 'data-id': x.id }, h('button', { type: 'button', class: 'line', 'data-stage-row': x.id, onclick: () => { U.stage = x.id; showTab('board') } },
    h('span', { class: 'who' }, x.name), meter(x.count / top * 100), h('span', { class: 'words' }, t('unit.tasks', { n: x.count }))))))
}

// ---------- copying ----------
// The texts are read ahead: WebKit lets a press copy only at once, not after waiting for an answer.
let copies = null
function readCopies() {
  const key = [S.project.id, S.rev, S.today].join(), project = S.project.id
  if (copies?.key === key) return
  const mine = copies = { key }
  for (const what of ['status', 'table']) inLine(() => call('copy.' + what, { project })).then((r) => { mine[what] = r.text }, console.error)
}
async function copyOut(what, said) {
  try {
    const text = copies?.[what] ?? (await inLine(() => call('copy.' + what, { project: S.project.id }))).text
    if (await toClipboard(text)) return say(t(said))
    say(t('status.copy_failed'), { error: true })
  } catch (e) { sayError(e) }
}

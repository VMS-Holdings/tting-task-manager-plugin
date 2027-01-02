// What was just saved, what to look at, and the tidying of the month by the AI.
const FIRST = 5

// ---------- after saving a table ----------
/** Stays until the person goes on. Taking it back stays as long as the server can. */
function drawApplied() {
  const a = U.applied
  if (!show('applied', !!a || (S.undo && !U.noUndo))) return
  paint('applied', [a, S.undo], () => [
    h('p', {}, h('b', {}, a ? t('draft.applied', { n: a.n }) : t('draft.can_undo')), a?.changed.filter((c) => c.from !== c.to).map((c) => h('span', { class: 'moved' }, t('draft.what_' + c.what, c)))),
    S.undo && btn(t('common.undo'), undoDraft, 'small', { id: 'undo' }),
    icoBtn('x', t('common.close'), () => { U.applied = null; U.noUndo = true; drawApplied() }, { 'data-id': 'applied-x' })])
}
const undoDraft = () => once('undo', async () => {
  if (!await mayReplace()) return
  const { undone, kept } = await doing(async () => {
    const out = await call('undo')
    U.applied = null
    U.input = null
    await load()
    return out
  })
  say(kept ? t('draft.undone_kept', { n: undone, kept }) : t('draft.undone', { n: undone }), { ms: 6000 })
})

// ---------- things to look at ----------
const leaveDays = (l) => `${kindText(l)} · ${daysText(l.from, l.to)}`
function issueText(i) {
  if (i.kind === 'absent') return t(i.days === .5 ? 'issue.absent_half' : 'issue.absent')
  if (i.kind === 'pending') return t('issue.pending', { kind: kindText(i.leave) })
  if (i.kind === 'leave_work') return t('issue.leave_work', { kind: kindText(i.leave) })
  if (i.kind === 'week') return t('issue.week', { worked: hours(i.worked), limit: i.limit })
  return t('issue.' + i.kind, { n: i.n ?? i.days })
}
const issueWhen = (i) => i.kind === 'pending' ? daysText(i.leave.from, i.leave.to) : i.kind === 'week' ? daysText(i.from, i.to) : i.day ? dayText(i.day) : ''
function issueActs(i) {
  const act = (name, label, work, cls = '') => btn(label, () => once(i.id, work), 'small ' + cls, { 'data-act': name, 'data-id': `${i.id}/${name}` })
  const time = () => act('time', t('issue.do_time'), () => openDay(i.staff, i.day))
  const seen = (name, label) => act(name, label, () => hideIssue(i.id))
  switch (i.kind) {
    case 'no_in': case 'no_out': return [time()]
    case 'absent': return [act('leave', t('issue.do_leave'), () => openAbsence(i)), time(), seen('right', t('issue.do_right'))]
    case 'pending': return [act('approve', t('issue.do_approve'), () => decide([leaveOf(i.leave.id)], 'approved')), act('reject', t('issue.do_reject'), () => openReject(leaveOf(i.leave.id)))]
    case 'leave_work': return [act('cancel', t('issue.do_cancel_leave'), () => cancelLeave(leaveOf(i.leave.id))), seen('seen', t('issue.do_seen'))]
    case 'holiday': return [act('holiday', t('issue.do_holiday'), () => openHoliday(i.day)), seen('right', t('issue.do_right_all'))]
    case 'short': return [act('open', t('issue.do_open'), () => openBalance(i.staff))]
    default: return [seen('seen', t('issue.do_seen'))]
  }
}
const hideIssue = (id) => doing(async () => {
  await call('seen', { id, on: true })
  await load()
  say(t('issue.hidden'), { ms: 8000, act: [t('common.undo'), () => run(() => call('seen', { id, on: false }))] })
})
function drawIssues() {
  if (!show('issues', S.staff.length > 0)) return
  const list = U.allIssues ? S.issues : S.issues.slice(0, FIRST), rest = S.issues.length - FIRST
  const stuck = (i) => i.kind === 'pending' ? U.stuck[i.leave.id] : null
  paint('issues', [S.issues, U.allIssues, list.map(stuck), S.reviewing, !!S.review], () => [
    h('header', {}, h('h2', {}, t('issue.title')), h('span', { class: 'count num' }, comma(S.issues.length))),
    list.length ? h('ul', {}, list.map((i) => h('li', { class: 'issue', 'data-id': 'issue/' + i.id, tabindex: -1 },
      h('div', { class: 'about' }, h('p', {}, h('b', {}, i.staff ? i.name : t('issue.everyone')), h('span', { class: 'when' }, issueWhen(i))),
        h('p', { class: 'why' }, issueText(i), i.kind === 'pending' && i.absent && ` · ${t('issue.pending_absent')}`),
        stuck(i) && h('p', { class: 'bad', role: 'alert' }, sayText(stuck(i)))),
      h('div', { class: 'acts' }, issueActs(i))))) : h('p', { class: 'empty' }, t('issue.none')),
    rest > 0 && btn(U.allIssues ? t('common.less') : t('common.more', { n: rest }), () => { U.allIssues = !U.allIssues; drawIssues() }, 'quiet small', { 'data-id': 'issues-more', 'aria-expanded': String(!!U.allIssues) }),
    !S.reviewing && !S.review && h('footer', {}, runReview(t('review.run')), h('span', { class: 'hint' }, t('input.to_ai'))),
  ])
}
/** Goes to one thing to look at, wherever it is in the list. */
function goIssue(id) {
  if (S.issues.findIndex((i) => i.id === id) >= FIRST) { U.allIssues = true; drawIssues() }
  const el = document.querySelector(`[data-id="${CSS.escape('issue/' + id)}"]`)
  el?.scrollIntoView({ block: 'center' })
  el?.querySelector('button')?.focus({ preventScroll: true })
  el?.classList.add('flash')
  setTimeout(() => el?.classList.remove('flash'), 2000)
}

// ---------- the month, tidied by the AI ----------
const runReview = (label) => btn(label, () => run(() => call('review', { month: S.month })), 'small', { id: 'run-review' })
function drawReview() {
  const r = S.review
  if (!show('review', S.staff.length > 0 && !!(r || S.reviewing))) return
  const there = new Set(S.issues.map((i) => i.id))
  paint('review', [r, S.reviewing, [...there]], () => [
    h('header', {}, h('h2', {}, t('review.title')), gap(), h('span', { class: 'hint' }, t('input.to_ai')), S.reviewing !== 'running' && runReview(t(S.reviewing === 'failed' ? 'review.retry' : r ? 'review.again' : 'review.run'))),
    S.reviewing === 'running' && h('p', { class: 'state', role: 'status' }, spin(), t('review.running')),
    S.reviewing === 'failed' && h('p', { class: 'state failed', role: 'status' }, t('review.failed')),
    r && h('div', { 'data-review': S.reviewing ? 'old' : 'done' },
      r.stale && !S.reviewing && h('p', { class: 'note' }, t('review.stale')),
      r.hidden ? h('p', { class: 'hint' }, t('review.hidden')) : h('p', { class: 'summary' }, r.summary),
      h('div', { class: 'two' },
        h('div', {}, h('h3', {}, t('review.todos')), r.todos.length ? h('ol', {}, r.todos.map((x, n) => { const to = x.issues.find((id) => there.has(id)); return h('li', { 'data-id': 'to-do' + n, class: to ? '' : 'gone' }, to ? link(x.text, () => goIssue(to), { 'data-id': 'todo' + n }) : x.text) })) : h('p', { class: 'empty' }, t('review.nothing'))),
        r.messages.length > 0 && h('div', {}, h('h3', {}, t('review.messages')), h('p', { class: 'hint' }, t('review.messages_hint')),
          h('ul', {}, r.messages.map((m) => h('li', { class: 'message', 'data-id': 'message' + m.staff }, h('div', {}, h('b', {}, m.name), h('p', {}, m.text)), btn(t('common.copy'), () => copy(m.text), 'small', { 'data-id': 'copy' + m.staff, 'aria-label': `${t('common.copy')}: ${m.name}` }))))))),
  ])
}

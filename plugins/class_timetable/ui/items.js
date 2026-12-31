// The second tab: every task, exam and preparation. Its panel is the form itself, with the preparation planned under it.
const GROUPS = ['overdue', 'this_week', 'next_week', 'later', 'undated', 'ended']
const KINDS = ['task', 'exam', 'prep']
const whenOf = (i) => i.date ? [dayText(i.date), i.time && span(i.time, i.kind === 'task' ? null : i.end_time)].filter(Boolean).join(' ') : ''

/** `course` and `of`: whether to say its course and what it prepares for, where that is not already on the screen. */
function itemLine(i, { course: whole = true, of: linked = true } = {}) {
  const course = courseOf(i.course), of = linked && i.prep_of && itemOf(i.prep_of)
  const facts = [of && t('item.prep_of', { title: of.title }), i.kind === 'exam' && i.place, i.weight != null && t('item.weight_is', { n: i.weight })].filter(Boolean)
  return el('li', { class: 'item' + (i.done || i.group === 'ended' ? ' off' : ''), 'data-id': i.id, 'data-kind': i.kind, 'data-k': 'i' + i.id }, doneBtn(i),
    el('button', { class: 'line', type: 'button', 'data-k': 'open', onclick: () => openItem(i.id) },
      el('span', { class: 'kind is-' + i.kind }, t('kind.' + i.kind)),
      el('span', { class: 'what' }, el('b', {}, i.title), (whole && course || facts.length > 0) && el('span', { class: 'sub' }, whole && course && el('span', { class: 'of' }, dot(course), course.name), facts.map((f) => el('span', {}, f)))),
      el('span', { class: 'when num' }, whenOf(i)), el('span', { class: 'days' }, daysLeft(i))))
}
function drawItems() {
  if (!S.semester) return paint('items')
  const shown = S.items.filter((i) => (!U.course || String(i.course) === U.course) && (!U.kind || i.kind === U.kind))
  const group = (g) => {
    const list = shown.filter((i) => i.group === g)
    if (!list.length) return null
    const head = [el('h2', {}, t('group.' + g)), el('span', { class: 'hint num' }, comma(list.length))], rows = el('ul', { class: 'list' }, list.map((i) => itemLine(i)))
    return g === 'ended' ? el('details', { class: 'group', 'data-k': g }, el('summary', {}, svg('right', 14), head), rows) : el('section', { class: 'group ' + g, 'data-k': g }, el('header', {}, head), rows)
  }
  paint('items', el('div', { class: 'narrow' },
    el('div', { class: 'weekbar' },
      S.items.length > 0 && [
        select(U.course, [['', t('item.all_courses')], ...S.courses.map((c) => [String(c.id), brief(c.name)])], (v) => { U.course = v; drawItems() }, { id: 'filter-course', 'aria-label': t('item.filter_course') }),
        select(U.kind, [['', t('item.all_kinds')], ...KINDS.map((k) => [k, t('kind.' + k)])], (v) => { U.kind = v; drawItems() }, { id: 'filter-kind', 'aria-label': t('item.filter_kind') })],
      el('span', { class: 'gap' }), btn([svg('plus', 14), t('item.add')], () => openItem(null, { course: Number(U.course) || null, ...(U.kind && { kind: U.kind }) }), 'accent', { id: 'item-add' })),
    shown.length ? GROUPS.map(group)
      : S.items.length ? el('div', { class: 'nothing' }, el('p', { class: 'empty' }, t('item.none')), btn(t('item.clear_filter'), () => { U.course = U.kind = ''; drawItems() }, 'small', { id: 'clear-filter' }))
        : el('div', { class: 'nothing' }, el('p', { class: 'empty' }, t('item.empty')), btn(t('week.read'), () => goTab('read')))))
}

// ---------- the panel ----------
/** `from`: what is known of a new one. */
function openItem(id = null, from = {}) {
  const i = id ? itemOf(id) : { kind: 'task', title: '', course: null, date: S.today, time: null, end_time: null, place: '', scope: '', weight: null, memo: '', prep_of: null, ...from }
  if (!i) return
  // A preparation put into free time belongs where the exam does.
  const home = from.prep_of && P && { semester: P.semester, data: P.data, other: P.other }
  openPanel({
    ...home,
    title: () => t(id ? 'item.edit' : 'item.new'),
    folded: ['weight', 'memo'],
    more: i.weight != null || !!i.memo,
    state: itemState(i),
    form: { of: 'item', id, find: (s) => itemIn(s, id), stateOf: itemState, argsOf: itemArgs },
    plan: null,
    dirty: () => P.plan?.rows?.length > 0,
    body: () => [itemFields(i.prep_of), id && planPart(id)],
    foot: () => [id && deleteBtn(t('item.delete'), () => deleteItem(id)), el('span', { class: 'gap' }), saveBtn(id ? undefined : t('item.add'))],
    submit: async () => {
      const fresh = !id || P.gone, r = await saveItem(i.prep_of)
      if (!r) return
      // The planned preparations are saved by their own button, so they stay on the screen until then.
      const planned = P.plan?.rows?.length > 0
      if (!planned) shutPanel()
      await load()
      if (planned) byId('plan-save')?.scrollIntoView({ block: 'nearest' })
      sayOverlaps(r, t(fresh ? 'item.added' : 'common.saved'))
    },
  })
}
function itemState(i) {
  const text = (n) => (n == null ? '' : String(n)), task = i.kind === 'task'
  return { kind: i.kind, title: i.title, course: text(i.course), due: !!i.date, date: i.date ?? S.today, all_day: !(task && i.time), time: (task && i.time) || '', start: (!task && i.time) || '', end: i.end_time ?? '', place: i.place, scope: i.scope, weight: text(i.weight), memo: i.memo }
}
function itemArgs(s) {
  const task = s.kind === 'task', exam = s.kind === 'exam'
  return { kind: s.kind, title: s.title, course: Number(s.course) || null, date: task && !s.due ? null : s.date || null,
    time: (task ? s.due && !s.all_day && s.time : s.start) || null, end_time: (!task && s.end) || null, place: exam ? s.place : '', scope: exam ? s.scope : '', weight: number(s.weight), memo: s.memo }
}
const sayOverlaps = (r, otherwise) => say(r.overlaps?.length ? t('item.overlaps', { name: r.overlaps[0].name }) : otherwise)
function itemFields(prepOf) {
  const s = P.state, bad = P.bad, of = prepOf && itemIn(P.data, prepOf), task = s.kind === 'task'
  // A course that was deleted has a line of its own, or the box would already say "no course" and that could not be chosen.
  const gone = s.course && !courseIn(P.data, Number(s.course)) && [[s.course, '–']]
  const date = () => field(t('item.date'), when('date', s.date, { typed: (v) => typed('date', v), id: 'item-date' }), { bad: bad.date })
  return [
    of && el('p', { class: 'sub' }, t('item.prep_of', { title: of.title })),
    field(t('item.title'), area(s.title, (v) => typed('title', v), { id: 'item-title', maxlength: 120, 'data-first': true }), { bad: bad.title }),
    el('div', { class: 'two' },
      field(t('item.kind'), select(s.kind, KINDS.map((k) => [k, t('kind.' + k)]), (v) => typed('kind', v, true), { id: 'item-kind' }), { bad: bad.kind }),
      field(t('item.course'), select(s.course, [['', t('item.no_course')], ...P.data.courses.map((c) => [String(c.id), brief(c.name, 20)]), ...gone || []], (v) => typed('course', v), { id: 'item-course', title: courseIn(P.data, Number(s.course))?.name }), { bad: bad.course })),
    task && el('label', { class: 'check' }, tick(s.due, (v) => typed('due', v, true), { id: 'item-due' }), t('item.due')),
    task && s.due && el('div', { class: 'two' }, date(),
      el('div', { class: 'field' }, el('label', { class: 'check' }, tick(s.all_day, (v) => { if (!v) P.state.time ||= '23:59'; typed('all_day', v, true) }, { id: 'item-all-day' }), t('item.all_day')),
        !s.all_day && field(t('item.due_time'), when('time', s.time, { typed: (v) => typed('time', v), id: 'item-time' }), { bad: bad.time }))),
    !task && [date(), el('div', { class: 'two' },
      field(t('item.start'), when('time', s.start, { typed: (v) => typed('start', v), id: 'item-time' }), { bad: bad.time }),
      field(t('item.end'), when('time', s.end, { typed: (v) => typed('end', v), id: 'item-end' }), { bad: bad.end_time }))],
    s.kind === 'exam' && [
      field(t('item.place'), area(s.place, (v) => typed('place', v), { id: 'item-place', maxlength: 40 }), { bad: bad.place }),
      field(t('item.scope'), area(s.scope, (v) => typed('scope', v), { id: 'item-scope', maxlength: 1000, lines: true }), { bad: bad.scope })],
    el('div', {}, moreBtn('item-more')),
    P.more && el('div', { class: 'fold' },
      field(t('item.weight'), input('text', s.weight, (v) => typed('weight', v), { id: 'item-weight', inputmode: 'decimal', maxlength: 5 }), { bad: bad.weight }),
      field(t('item.memo'), area(s.memo, (v) => typed('memo', v), { id: 'item-memo', maxlength: 2000, lines: true }), { bad: bad.memo })),
  ]
}
/** What was saved, or null with the reasons on the screen. */
async function saveItem(prepOf) {
  const s = P.state, task = s.kind === 'task'
  if (number(s.weight) === undefined) return showWrong([{ field: 'weight', key: 'bad.weight' }]), null
  if (task && s.due && !s.date) return showWrong([{ field: 'date', key: 'bad.date' }]), null
  if (task && s.due && !s.all_day && !s.time) return showWrong([{ field: 'time', key: 'bad.time' }]), null
  const of = s.kind === 'prep' && prepOf && itemIn(P.data, prepOf) && { prep_of: prepOf }
  return sendForm({ create: 'item.create', update: 'item.update', wrap: ({ semester, ...item }) => ({ semester, items: [{ ...item, ...of }] }) })
}
const deleteItem = (id) => mine('panel', async () => {
  const i = itemIn(P.data, id)
  if (!i) throw new Error('error.gone')
  if (!await confirmAsk(t('item.delete_title', { title: i.title }), t('item.delete_body', { n: i.preps }), t('item.delete'), true)) return
  await call('item.delete', { ids: [id] })
  shutPanel()
  await load()
  say(t('item.deleted'))
})

// ---------- planning the preparation ----------
function planPart(id) {
  const i = itemIn(P.data, id)
  if (!i || i.kind === 'prep') return null
  const preps = P.data.items.filter((x) => x.prep_of === id), ahead = ['this_week', 'next_week', 'later'].includes(i.group)
  return el('section', { class: 'plan', 'data-k': 'plan' },
    preps.length > 0 && el('div', { class: 'fact' }, el('span', { class: 'name' }, t('item.preps')), el('ul', { class: 'list' }, preps.map((x) => itemLine(x, { course: false, of: false })))),
    i.group === 'undated' ? el('p', { class: 'hint' }, t('error.undated'))
      : ahead && [
        el('button', { class: 'btn', type: 'button', id: 'plan', 'aria-expanded': String(!!P.plan), onclick: () => { P.plan = P.plan ? null : { hours: i.kind === 'exam' ? 6 : 3 }; drawPanel() } }, svg('prep', 15), t('plan.open')),
        P.plan && planBox(i, preps.length)])
}
/** Enter ends the typing: sending the form would save the item and not the plan. */
function planTitle(r) {
  const box = area(r.title, (v) => { r.title = v; if (r.bad) { r.bad = null; drawPanel() } }, { maxlength: 120, 'aria-label': t('plan.what'), 'aria-invalid': r.bad && 'true' })
  box.firstChild.onkeydown = (e) => { if (e.key === 'Enter' && !composing(e)) { e.preventDefault(); e.target.blur() } }
  return box
}
function planBox(i, preps) {
  const p = P.plan, on = p.rows?.filter((r) => r.on).length
  const hours = [
    el('p', { class: 'hint' }, t('plan.why')), preps > 0 && el('p', { class: 'hint' }, t('plan.existing', { n: preps })),
    el('div', { class: 'bar' }, el('label', { class: 'inline' }, t('plan.hours'), select(p.hours, Array.from({ length: 20 }, (_, n) => [n + 1, t('plan.hours_n', { n: n + 1 })]), (v) => { p.hours = Number(v) }, { id: 'plan-hours', disabled: p.working })),
      btn(p.working ? [spin(), t('plan.working')] : t('plan.go'), () => planGo(i.id), 'accent', { id: 'plan-go', disabled: p.working }))]
  if (p.rows?.length) return el('div', { class: 'planned', 'data-k': 'rows' }, el('h3', {}, t('plan.title', { n: p.rows.length })),
    p.rows.map((r, n) => el('div', { class: 'plan-row' + (r.on ? '' : ' off'), 'data-k': 'row' + n, 'data-id': 'row' + n }, tick(r.on, (v) => { r.on = v; drawPanel() }, { 'aria-label': t('plan.include', { title: r.title }) }),
      el('span', { class: 'num sub' }, `${dayText(r.date)} ${span(r.start, r.end)}`), planTitle(r), r.bad && el('span', { class: 'bad', role: 'alert' }, words(r.bad)))),
    el('div', { class: 'bar' }, btn(t('plan.again'), () => { p.rows = null; drawPanel() }, 'quiet'), el('span', { class: 'gap' }), btn(t('plan.save', { n: on }), () => planSave(i), 'accent', { id: 'plan-save', disabled: !on })))
  return el('div', { class: 'planned', 'data-k': 'ask' }, hours,
    p.failed && el('p', { class: 'note', role: 'alert' }, svg('warn'), t('plan.failed')),
    p.slots && !p.slots.length && el('p', { class: 'note', role: 'alert' }, t('plan.no_free')),
    p.failed && p.slots?.length > 0 && [el('div', {}, el('h3', {}, t('plan.free')), el('p', { class: 'hint' }, t('plan.free_why'))),
      el('div', { class: 'slots' }, p.slots.map((x) => el('button', { class: 'slot num', type: 'button', 'data-k': 'slot' + x.n, onclick: () => openItem(null, { kind: 'prep', course: i.course, date: x.date, time: x.start, end_time: clock(Math.min(mins(x.start) + 60, mins(x.end))), prep_of: i.id }) }, svg('plus', 13), `${dayText(x.date)} ${span(x.start, x.end)}`)))])
}
// Locked for each panel: the answer for one that was closed must not hold up the next.
const planGo = (id) => solo('plan' + P.k, async () => {
  const panel = P
  // The plan is made from what is saved, so what was typed goes first.
  if (!same(P.state, P.base) && !await own(async () => await saveItem() && (await load(), true))) return
  if (P !== panel || !P.plan) return
  P.plan = { hours: P.plan.hours, working: true }
  drawPanel()
  const p = P.plan
  try {
    const r = await call('plan', { id, minutes: p.hours * 60 })
    Object.assign(p, { failed: r.failed, slots: r.slots, rows: r.failed ? null : r.rows.map((x) => ({ ...x, on: true })) })
    // An answer without one thing to do is a failure to the person.
    if (r.slots.length && !r.rows.length) p.failed = true
  } catch (e) {
    p.failed = true
    if (P === panel) sayError(e)
  }
  p.working = false
  if (P !== panel) return
  drawPanel()
  byId('panel').querySelector(p.rows?.length ? '#plan-save' : '.planned > .note')?.scrollIntoView({ block: p.rows?.length ? 'nearest' : 'center' })
})
const planSave = (i) => mine('plan' + P.k, async () => {
  const panel = P, rows = P.plan.rows.filter((r) => r.on)
  const r = await call('item.create', { semester: panel.semester, items: rows.map((x) => ({ kind: 'prep', title: x.title, course: i.course, date: x.date, time: x.start, end_time: x.end, prep_of: i.id })) })
  if (r.wrong) {
    for (const w of r.wrong) if (rows[w.index]) rows[w.index].bad = w
    return drawPanel()
  }
  panel.plan = null
  await load()
  sayOverlaps(r, t('plan.saved', { n: rows.length }))
})

// The first screen: everything with a date, finished on the spot. And the window for a task of the person's own.
const DUE = { kind: '', q: '', limit: 200, busy: new Set(), changed: null, timer: null }
const DUE_KINDS = ['hire', 'notice', 'option', 'nomination', 'laycan', 'task']
const DUE_GROUPS = [['late', (n) => n < 0], ['today', (n) => n === 0], ['week', (n) => n > 0 && n <= 7], ['later', (n) => n > 7]]

screen('due', {
  async load() {
    const data = await call('due', { kind: DUE.kind, q: DUE.q, limit: DUE.limit })
    return () => dueDraw(data)
  },
})

function dueLook(change) {
  Object.assign(DUE, { limit: 200 }, change)
  return refresh()
}

function dueDraw(data) {
  if (!data.count && !data.counts.all && !DUE.q) return put('screen', dueFirst())
  const rows = data.rows ?? []
  const search = h('input', { type: 'search', class: 'find', id: 'due-find', value: DUE.q, 'aria-label': t('due_find'), placeholder: t('due_find'), oninput: (e) => { clearTimeout(DUE.timer); const q = e.target.value; DUE.timer = setTimeout(() => dueLook({ q }), 200) } })
  put('screen', h('div', { class: 'due' },
    h('div', { class: 'bar' },
      h('div', { class: 'chips', role: 'group', 'aria-label': t('due_kinds') }, ['', ...DUE_KINDS].map((k) => h('button', { type: 'button', class: 'chip', 'aria-pressed': k === DUE.kind, onclick: () => dueLook({ kind: k }) }, t(`due_kind.${k || 'all'}`), h('span', { class: 'n' }, comma(data.counts[k || 'all'] ?? 0))))),
      h('span', { class: 'gap' }),
      search,
      h('button', { type: 'button', class: 'btn', id: 'task-add', onclick: () => openTask({}) }, svg('plus'), t('task.add'))),
    rows.length ? DUE_GROUPS.map(([name, fits]) => {
      const mine = rows.filter((d) => fits(d.left))
      return mine.length > 0 && h('section', { class: `group ${name}` }, h('header', {}, h('h2', {}, t(`due.${name}`)), h('span', { class: 'sub' }, comma(mine.length))), h('div', { class: 'lines' }, mine.map(dueLine)))
    }) : h('div', { class: 'blank' }, h('p', {}, t(DUE.q || DUE.kind ? 'due_none.found' : 'due_none.ahead')), (DUE.q || DUE.kind) && btn(t('act.clear_filter'), () => dueLook({ kind: '', q: '' }))),
    data.more && h('div', { class: 'moreof' }, h('button', { type: 'button', class: 'btn', onclick: (e) => working(e.currentTarget, () => dueLook({ limit: Math.min(1000, DUE.limit + 200) })) }, t('act.more')))))
}

/** Nothing is kept yet: where installments, notices and deadlines will stand, and the ways to begin. */
function dueFirst() {
  const art = h('div', { class: 'art', 'aria-hidden': 'true' })
  art.innerHTML = `<svg viewBox="0 0 460 150" width="460" height="150" fill="none">
    <path d="M20 118.500h420" stroke="var(--line)"/><path d="M20 113v11M125 113v11M230 113v11M335 113v11M440 113v11" stroke="var(--input)"/>
    <rect x="21" y="76" width="103" height="26" rx="5" fill="var(--b-paid)" opacity=".55"/><rect x="126" y="76" width="103" height="26" rx="5" fill="var(--b-soon)" opacity=".75"/>
    <rect x="231" y="76" width="103" height="26" rx="5" fill="var(--b-plan)" opacity=".5"/><rect x="336" y="76" width="103" height="26" rx="5" fill="var(--b-plan)" opacity=".3"/>
    <path d="M160 20v110" stroke="var(--late)" stroke-width="2"/><circle cx="160" cy="18" r="4" fill="var(--late)"/>
    <g stroke="var(--due)" stroke-width="1.700" stroke-linejoin="round" stroke-linecap="round"><path d="M231 70V34M231 36h20l-4.500 6.500 4.500 6.500h-20" fill="var(--due-soft)"/></g>
    <g stroke="var(--sea)" stroke-width="1.700" stroke-linejoin="round"><rect x="320" y="36" width="30" height="21" rx="3" fill="var(--sea-soft)"/><path d="m321 38.500 14 10 14-10M335 58v12"/></g>
    <g stroke="var(--ink2)" stroke-width="1.700" stroke-linejoin="round" stroke-linecap="round" opacity=".7"><path d="M44 58l22-6 22 6-5 10H49zM66 52V28M54 55V41h24v14"/></g></svg>`
  return h('div', { class: 'blank first' }, art, h('p', {}, t('due_none.first')), beginButtons())
}

const dueYes = (d) => ({ paid: d.side === 'out' ? 'got' : 'paid', sent: d.what === 'notice_get' ? 'received' : 'sent' }[d.act] ?? d.act)
/** The day as it is written, with the clock it is meant in. */
const dueMoment = (d) => [d.date, d.time, d.time && t(d.base === 'port' ? 'clock.port' : d.base === 'utc' ? 'clock.gmt' : 'clock.here')].filter(Boolean).join(' ')

function dueLine(d) {
  const open = d.act === 'paid' && d.amount == null
  const act = open ? 'open' : d.act
  const urgent = d.left <= 0
  const ext = d.what === 'ext_deadline' && d.vars?.n != null
  const who = [named(d.vessel), d.party, ext && t(`span.${d.vars.unit === 'day' ? 'day' : 'month'}`, { n: num(d.vars.n) })].filter(Boolean).join(' · ')
  const back = d.amount?.startsWith('-')
  const id = `due-${d.key}`
  return h('div', { class: 'line', 'data-id': d.key },
    h('div', { class: 'when', title: dueMoment(d) }, h('b', {}, dayNear(d.date)), h('span', {}, d.left === 0 && d.time ? dueMoment({ ...d, date: null }) : leftText(d.left))),
    h('span', { class: `kind ${d.kind}` }, svg(d.kind in ICONS ? d.kind : 'task')),
    h('button', { type: 'button', class: 'what', onclick: () => dueOpen(d) },
      h('b', { class: 'cut', id, title: dueName(d) }, d.important && h('span', { class: 'flagged', title: t('task.important') }, svg('flag', 14), h('span', { class: 'only' }, t('task.important'))), dueName(d)),
      h('span', { class: 'sub cut' }, who || t('task.no_contract'))),
    h('div', { class: 'amount num' },
      open ? h('span', { class: 'badge open' }, t('turn.rate_open'))
        : d.amount != null && [h('b', {}, num(d.amount)), h('span', {}, DUE.changed === d.key ? h('em', { class: 'badge due' }, t('due_say.new')) : [d.currency, back && ` · ${t(d.side === 'out' ? 'turn.refund_out' : 'turn.refund_in')}`])]),
    h('button', { type: 'button', class: `btn small ${urgent && !open ? 'main' : ''}`, 'aria-describedby': id, disabled: DUE.busy.has(d.key), onclick: (e) => dueFinish(d, act, e.currentTarget) }, t(`due_act.${open ? 'open' : dueYes(d)}`)))
}

function dueOpen(d) {
  if (d.kind === 'task') return dueTask(d.row)
  return go(d.place || '')
}
/** A task as it is kept. The list has only its name and day, and a save without changes gives the whole of it. */
async function dueTask(id) {
  try {
    const { task } = await call('task.save', { task: id })
    if (task) openTask({ task })
  } catch (e) { sayError(e); refresh() }
}

const DUE_CALLS = {
  paid: (d) => ['turn.mark', { id: d.contract, n: d.row, state: 'paid', seen: d.amount }],
  sent: (d) => ['notice.sent', { id: d.contract, notice: d.row, on: true }],
  ok: (d) => ['laycan.ok', { id: d.contract, on: true }],
  done: (d) => ['task.state', { task: d.row, state: 'done' }],
}
/** Finishes what is due where it stands. The line fades, and the next one has the focus. */
async function dueFinish(d, act, button) {
  const how = DUE_CALLS[act]
  if (!how) return go(d.place || '')
  if (DUE.busy.has(d.key)) return
  DUE.busy.add(d.key)
  let done = null
  await working(button, async () => {
    const answer = await call(...how(d))
    if (answer.changed !== undefined) {
      DUE.changed = d.key
      say(t('due_say.changed', { was: num(d.amount), now: num(answer.changed) }), { ms: 8000 })
    } else if (answer.bad?.length) say(t(`bad.${answer.bad[0].key}`), { error: true })
    else done = answer
  })
  const line = button.closest('.line')
  const next = line?.nextElementSibling ?? line?.previousElementSibling ?? line?.closest('.group')?.nextElementSibling?.querySelector('.line')
  const follow = next?.dataset.id
  const held = line?.contains(document.activeElement)
  if (done) {
    if (DUE.changed === d.key) DUE.changed = null
    if (line) { line.style.pointerEvents = 'none'; line.classList.add('gone') }
    await new Promise((r) => setTimeout(r, matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 200))
  }
  DUE.busy.delete(d.key)
  await refresh()
  if (!done) return
  if (held && follow && document.activeElement === document.body) document.querySelector(`#screen [data-id="${CSS.escape(follow)}"] > .btn`)?.focus()
  sayUndo(t('due_say.done', { what: dueName(d), act: t(`due_act.${dueYes(d)}`) }), done.undo, refresh)
}

// ---------- the window of a task ----------
/** True when what was typed may go. */
const askDrop = () => confirmAsk(t('leave.title'), t('leave.body'), t('act.discard'), true)

/** Contracts by number, ship, cargo or party, for a field that picks one. */
async function findContracts(q) {
  const { rows } = await call('list', { q, limit: 8 })
  return { rows: rows.map((r) => ({ name: [r.no, named(r.title) || r.vessel].filter(Boolean).join(' '), sub: [r.party, t(`kind.${r.kind}`)].filter(Boolean).join(' · '), id: r.id, kind: r.kind })) }
}

/** Adds a task, or changes `task`. `contract` is the id of the charter it is for. */
async function openTask({ task = null, contract = null } = {}) {
  let holder = null
  const about = task?.contract ?? contract
  if (about != null) {
    try { const v = await call('open', { id: about }); holder = { id: v.id, kind: v.kind, name: [v.no, named(v.title)].filter(Boolean).join(' ') } } catch (e) { return sayError(e) }
  }
  const was = { name: '', base: 'none', days: null, start_days: null, date: null, start: null, state: 'todo', important: false, coordinator: '', note: '', ...task }
  const now = { ...was }
  const field_ = {}
  let touched = false
  const change = (key, value) => { now[key] = value; touched = true; wrong(key, null) }
  const wrong = (key, text) => {
    const box = field_[key]
    if (!box) return
    box.querySelector('.wrong')?.remove()
    const input = box.querySelector('input, select')
    if (text) { input?.setAttribute('aria-invalid', 'true'); box.append(h('span', { class: 'wrong', role: 'alert' }, text)) } else input?.removeAttribute('aria-invalid')
  }
  const line = (key, label, ...inner) => (field_[key] = h('div', { class: 'field' }, h('span', { id: `tk-${key}` }, label), inner))
  const text = (key, label, extra = {}) => h('input', { type: 'text', value: now[key] ?? '', 'aria-label': label, maxlength: 120, oninput: (e) => change(key, e.target.value), ...extra })
  /** "20 days before": a number and the side of the base it is on. */
  const offset = (key, label) => {
    const n = h('input', { type: 'text', inputmode: 'numeric', class: 'num', maxlength: 5, value: now[key] == null ? '' : Math.abs(now[key]), 'aria-label': label, oninput: () => put_() })
    const side = select((now[key] ?? -1) > 0 ? 'after' : 'before', [['before', t('task.before')], ['after', t('task.after')]], () => put_(), { 'aria-label': `${label} ${t('task.side')}` })
    const put_ = () => { const v = readNum(n.value); change(key, v == null ? v : (side.value === 'before' ? -1 : 1) * Math.abs(Number(v))) }
    return h('div', { class: 'offset' }, n, side)
  }
  const day = (key, label) => h('input', { type: 'text', value: now[key] ?? '', 'aria-label': label, placeholder: '2027-01-15', maxlength: 20, oninput: (e) => change(key, readDate(e.target.value)) })
  const dates = h('div', { class: 'thirds' })
  const bases = () => ['none', ...({ tc: ['laycan', 'delivery', 'redelivery'], voyage: ['laycan'] }[holder?.kind] ?? [])]
  const drawDates = () => {
    if (!bases().includes(now.base)) now.base = 'none'
    const own = now.base === 'none'
    const due = t('task.due'), start = t('task.start')
    dates.replaceChildren(
      line('base', t('task.base'), select(now.base, bases().map((b) => [b, t(b === 'none' ? 'task.on_day' : `task.${b}`)]), (v) => { change('base', v); drawDates(); dates.querySelector('select')?.focus() }, { 'aria-label': t('task.base') })),
      line(own ? 'date' : 'days', due, own ? day('date', due) : offset('days', due)),
      line(own ? 'start' : 'start_days', start, own ? day('start', start) : offset('start_days', start)))
  }
  const pick = h('input', { type: 'text', value: holder?.name ?? '', 'aria-label': t('task.contract'), placeholder: t('task.no_contract'), maxlength: 120, oninput: () => { holder = null; touched = true; wrong('contract', null); if (!pick.value) drawDates() } })
  suggests(pick, findContracts, (name, r) => { holder = { id: r.id, kind: r.kind, name }; touched = true; wrong('contract', null); drawDates() })
  const staff = suggests(text('coordinator', t('f.coordinator')), 'staff', (v) => change('coordinator', v))
  const states = h('div')
  const drawStates = () => states.replaceChildren(segment(now.state, ['todo', 'doing', 'done'].map((s) => [s, t(`task.${s}`)]), (v) => { change('state', v); drawStates(); states.querySelector('[aria-pressed="true"]')?.focus() }, t('f.status')))
  const save = btn(t('act.save'), () => working(save, async () => {
    if (!now.name.trim()) { wrong('name', t('error.name')); return field_.name.querySelector('input').focus() }
    if (pick.value.trim() && !holder) { wrong('contract', t('bad.need_contract')); return pick.focus() }
    const own = now.base === 'none'
    const odd = (own ? ['date', 'start'] : ['days', 'start_days']).find((k) => now[k] === undefined || Number.isNaN(now[k]))
    if (odd) { wrong(odd, t(own ? 'bad.date' : 'bad.number')); return field_[odd].querySelector('input').focus() }
    const answer = await call('task.save', { task: task?.id, contract: holder?.id ?? null, name: now.name.trim(), base: now.base, days: own ? null : now.days, start_days: own ? null : now.start_days, date: own ? now.date : null, start: own ? now.start : null,
      state: now.state, important: now.important, coordinator: now.coordinator, note: now.note })
    if (answer.bad?.length) {
      for (const b of answer.bad) wrong(b.at === 'start' && !own ? 'start_days' : b.at, t(`bad.${b.key}`))
      return dlg.box.querySelector('[aria-invalid="true"]')?.focus()
    }
    dlg.close(true)
    await refresh()
    sayUndo(t(task ? 'task.changed' : 'task.added', { name: now.name.trim() }), answer.undo, refresh)
  }), 'main', { id: 'task-save' })
  const drop = task && btn(t('act.delete'), () => working(drop, async () => {
    const { undo } = await call('task.delete', { task: task.id })
    dlg.close(true)
    await refresh()
    sayUndo(t('task.gone', { name: was.name }), undo, refresh)
  }), 'quiet danger')
  drawDates()
  drawStates()
  const dlg = dialog({
    title: t(task ? 'task.edit' : 'task.add'),
    width: 560,
    leave: () => !touched || askDrop(),
    body: [
      line('name', t('task.name'), text('name', t('task.name'), { autofocus: true, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) save.click() } })),
      line('contract', t('task.contract'), h('div', { class: 'with' }, pick, task?.contract != null && btn(t('task.to_contract'), async () => { if (await dlg.close()) go(`contracts/${task.contract}`) }, 'small'))),
      dates,
      h('div', { class: 'halves' }, line('state', t('f.status'), states), line('coordinator', t('f.coordinator'), staff)),
      h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: now.important, onchange: (e) => change('important', e.target.checked) }), t('task.important')),
      line('note', t('task.note'), h('textarea', { rows: 3, maxlength: 8000, value: now.note, 'aria-label': t('task.note'), oninput: (e) => change('note', e.target.value) })),
    ],
    foot: [drop, h('span', { class: 'gap' }), btn(t('act.cancel'), () => dlg.close()), save],
  })
}

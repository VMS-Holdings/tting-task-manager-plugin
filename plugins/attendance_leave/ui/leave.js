// Leave: who has how much, what was asked for, and asking.
const KINDS = ['annual', 'am', 'pm', 'other']
const STATES = ['pending', 'approved', 'rejected', 'cancelled']
const stateTag = (s) => tag(t('status.' + s), s)

function drawLeaveBar() {
  if (!show('leave-bar', S.staff.length > 0)) return clear('leave-bar')
  paint('leave-bar', [S.as_of, S.today, U.saving], () => [
    h('h1', {}, t('tab.leave')),
    h('label', { class: 'base' }, h('span', {}, t('leave.as_of')), h('input', { type: 'date', id: 'as-of', value: S.as_of, onchange: (e) => { U.as_of = isDay(e.target.value) && e.target.value !== S.today ? e.target.value : null; load() } })),
    S.as_of !== S.today && btn(t('month.today'), () => { U.as_of = null; load() }, 'small', { 'data-id': 'as-of-today' }),
    gap(), btn([U.saving ? spin() : svg('save', 15), t('common.export')], () => exportFile('leaves'), '', { id: 'export-leaves', disabled: !!U.saving }),
    btn([svg('plus', 15), t('leave.new')], () => openLeave(), 'accent', { id: 'new-leave' })])
}

// ---------- balances ----------
const daysNum = (n) => orNone(n, comma(n))
const tenureText = (b) => b.joined > S.as_of ? t('leave.not_yet') : t('leave.tenure_value', { y: b.years, m: b.months }).trim()
const nextText = (b) => t('leave.next_value', { n: comma(b.next.days), day: fullDay(b.next.until) })
const shortText = (b) => b.short > 0 && h('span', { class: 'bad' }, t('leave.short', { n: b.short }))
function drawBalances() {
  if (!S.staff.length) return paint('balances', ['none'], () => h('div', { class: 'first' }, h('h1', {}, t('leave.empty_title')), h('div', { class: 'acts' }, sampleBtn(), btn(t('month.add_staff'), () => openStaff(), '', { 'data-id': 'leave-staff' }))))
  const head = [['joined', 'wide'], ['tenure', 'wide'], ['granted', 'num'], ['used', 'num'], ['pending', 'num'], ['left', 'num'], ['next', '']]
  paint('balances', [S.balances, S.as_of, S.settings.basis], () => [
    h('h2', {}, t('leave.balances')),
    h('div', { class: 'scroll' }, h('table', { class: 'table press' }, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('leave.staff')), head.map(([k, c]) => h('th', { scope: 'col', class: c }, t('leave.' + k))))),
      h('tbody', {}, S.balances.map((b) => h('tr', { 'data-id': 'balance-row' + b.staff, onclick: () => openBalance(b.staff) }, h('th', { scope: 'row' }, h('button', { type: 'button', class: 'name', 'data-id': 'balance' + b.staff }, b.name)),
        h('td', { class: 'wide' }, fullDay(b.joined)), h('td', { class: 'wide' }, tenureText(b)), num(comma(b.granted)), num(daysNum(b.used)), num(daysNum(b.pending)), num([h('b', { class: 'left' }, comma(b.left)), shortText(b)]),
        h('td', {}, b.next && h('span', { class: b.soon ? 'soon' : '' }, nextText(b)))))))),
    h('p', { class: 'hint' }, [S.settings.basis !== 'none' && t('leave.law'), t('leave.note')].filter(Boolean).join(' · '))])
}

const balanceOf = (staff) => S.balances.find((x) => x.staff === staff)
function openBalance(staff, adding = false, typed = null) {
  const b = balanceOf(staff)
  if (!b) return
  const facts = [['granted', b.granted], ['used', b.used], ['pending', b.pending], ['left', b.left]]
  const grants = h('div', { class: 'scroll' }, h('table', { class: 'table' }, h('thead', {}, h('tr', {}, [['kind', ''], ['from', ''], ['until', ''], ['days', 'num'], ['used', 'num'], ['left', 'num'], ['state', '']].map(([k, c]) => h('th', { scope: 'col', class: c }, t('grant.' + k))))),
    h('tbody', {}, b.grants.map((g) => h('tr', { 'data-id': `grant${g.kind}-${g.from}`, class: g.state === 'granted' ? '' : 'dim' }, h('td', {}, t('grant.' + g.kind)), h('td', {}, fullDay(g.from)), h('td', {}, g.until && fullDay(g.until)), num(comma(g.days)), num(daysNum(g.used)), num(comma(g.left)), h('td', {}, tag(t('grant.' + g.state), g.state)))))))
  const kept = { sign: 'add', days: '', day: S.today, until: yearFrom(S.today), note: '' }, state = typed ?? { ...kept }
  let ownUntil = !isDay(state.day) || state.until !== yearFrom(state.day)
  const until = input(state, 'until', 'date', { oninput: () => { ownUntil = true } }), untilField = field('until', t('adjust.until'), until)
  const form = adding && h('div', { class: 'adding' }, h('h3', {}, t('adjust.add')),
    choices('sign', t('adjust.sign'), state, [['add', t('adjust.sign_add')], ['used', t('adjust.sign_used')]], () => { untilField.hidden = state.sign === 'used' }),
    h('div', { class: 'pair' }, field('days', t('adjust.days'), input(state, 'days', 'number', { min: .01, max: 365, step: .01, inputmode: 'decimal' })),
      field('day', t('adjust.day'), input(state, 'day', 'date', { oninput: () => { if (!ownUntil && isDay(state.day)) state.until = until.value = yearFrom(state.day) } }))),
    untilField, field('note', optional(t('adjust.note')), input(state, 'note', 'text', { maxlength: 200 })))
  untilField.hidden = state.sign === 'used'
  const submit = () => savePanel((s) => ['adjust.save', { staff, sign: s.sign, days: Number(s.days), day: s.day || null, ...(s.sign === 'add' && { until: s.until || null }), note: s.note.trim() }])
  const remove = (a) => once('panel', async () => {
    const { removed } = await doing(async () => { const out = await call('adjust.delete', { id: a.id }); await load(); return out })
    say(t('common.deleted'), { ms: 10000, act: [t('common.undo'), () => run(() => call('adjust.restore', { removed }))] })
  })
  openPanel(b.name, [
    h('p', { class: 'hint' }, `${t('leave.joined')} ${fullDay(b.joined)} · ${tenureText(b)}`),
    h('dl', { class: 'numbers' }, facts.map(([k, n]) => h('div', {}, h('dt', {}, t('leave.' + k)), h('dd', {}, comma(n))))), shortText(b),
    h('h3', {}, t('grant.title')), b.grants.length ? grants : h('p', { class: 'empty' }, t('grant.none')),
    h('h3', {}, t('adjust.title')), b.adjustments.length ? h('ul', { class: 'lines' }, b.adjustments.map((a) => h('li', { 'data-id': 'adjusted' + a.id }, h('b', { class: 'num' }, (a.sign === 'add' ? '+' : '−') + comma(a.days)), h('div', {}, h('p', {}, a.note || t('adjust.sign_' + a.sign)), h('p', { class: 'hint' }, a.until ? t('common.to', { from: fullDay(a.day), to: fullDay(a.until) }) : fullDay(a.day))),
      icoBtn('trash', t('adjust.delete'), () => remove(a), { 'data-id': 'adjust' + a.id })))) : !adding && h('p', { class: 'empty' }, t('adjust.none')),
    form || btn([svg('plus', 14), t('adjust.add')], () => openBalance(staff, true), 'small', { id: 'new-adjust' }),
  ], { place: `balance-${staff}${adding ? '/add' : ''}`, wide: true, now: () => balanceOf(staff) ? { shown: [balanceOf(staff), S.as_of] } : GONE, redo: (typed) => openBalance(staff, adding, typed), ...(adding && { state, kept, submit, first: 'days', back: () => openBalance(staff), foot: [gap(), btn(t('common.cancel'), closePanel, 'quiet'), saveBtn()] }) })
}
/** A choice out of a few, all of them in sight. */
function choices(name, label, state, options, changed = () => {}) {
  return h('fieldset', { class: 'field' }, h('legend', { class: 'name' }, label), h('div', { class: 'choices' }, options.map(([v, text]) => h('label', {}, h('input', { type: 'radio', name, value: v, checked: state[name] === v, 'data-field': name, onchange: () => { state[name] = v; changed() } }), h('span', {}, text)))), reason(name))
}

// ---------- asking for leave ----------
/** The kind, and the name of another kind. Shared with an absence that turns out to be leave. */
const kindFields = (state, changed) => {
  const label = field('label', t('leave.label'), input(state, 'label', 'text', { maxlength: 40, placeholder: t('leave.label_hint'), oninput: changed }))
  label.hidden = state.kind !== 'other'
  return [choices('kind', t('leave.kind'), state, KINDS.map((k) => [k, t('kind.' + k)]), () => { label.hidden = state.kind !== 'other'; changed() }), label]
}
const sentLeave = (s, id) => { const half = s.kind === 'am' || s.kind === 'pm'; return { ...(id && { id }), staff: Number(s.staff) || null, kind: s.kind, label: s.kind === 'other' ? s.label.trim() : '', from: s.from || null, to: (half ? s.from : s.to) || null } }
/** What it takes and what is left, while the person chooses. */
function costLine(state, id) {
  const el = h('p', { class: 'cost', role: 'status' })
  let mine = 0, timer
  const ask = () => {
    clearTimeout(timer)
    timer = setTimeout(async () => {
      const n = ++mine, l = sentLeave(state, id)
      if (!l.staff || !l.from || !l.to) return el.replaceChildren()
      try {
        const r = await call('leave.check', l)
        if (n !== mine) return
        // An empty name of a leave is told when it is sent, not while it is being chosen.
        const bad = r.bad && Object.entries(r.bad).filter(([k]) => k !== 'label').map(([, v]) => sayText(v))
        el.classList.toggle('bad', !!bad?.length)
        el.replaceChildren(...(r.bad ? bad : l.kind === 'other' ? [t('leave.no_charge')] : [h('b', {}, t('leave.days_value', { n: r.days })), h('span', {}, t('leave.after', { before: r.before, after: r.after, day: plainDay(r.as_of) }))]))
      } catch (e) { console.error(e) }
    }, 200)
  }
  ask()
  return { el, ask }
}
const saveLeave = (approve, id) => savePanel((s) => [approve ? 'leave.approve' : 'leave.save', { ...sentLeave(s, id), reason: s.reason.trim() }],
  { said: ((who) => () => approve ? approvedText(who) : t(id ? 'common.saved' : 'leave.submitted'))(Number(P.state.staff)) })
const approvedText = (staff) => { const b = balanceOf(staff); return b ? t('issue.approved', { name: b.name, n: b.left }) : t('common.saved') }
const leaveOf = (id) => S.leaves.find((x) => x.id === id)
/** What a request still waits for: null when somebody has decided on it. */
const waitingLeave = (id) => { const x = leaveOf(id); return !x ? GONE : x.state !== 'pending' ? DECIDED : null }
const leaveFields = (l) => ({ staff: l?.staff ?? '', kind: l?.kind ?? 'annual', label: l?.label ?? '', from: l?.from ?? S.today, to: l?.to ?? S.today, reason: l?.reason ?? '' })
function openLeave(l = null, typed = null) {
  const people = S.staff.filter((s) => !s.gone || s.id === l?.staff), known = (id) => people.some((s) => s.id === id)
  const kept = leaveFields(l), state = typed ?? { ...kept }
  // Nobody else is put in the place of a person who was deleted.
  if (!known(state.staff)) state.staff = ''
  const cost = costLine(state, l?.id)
  const to = input(state, 'to', 'date', { oninput: cost.ask }), toField = field('to', t('leave.to'), to), name = h('span', {})
  const from = input(state, 'from', 'date', { oninput: () => { if (isDay(state.from) && (!isDay(state.to) || state.to < state.from)) state.to = to.value = state.from; cost.ask() } })
  const fit = () => { const half = state.kind === 'am' || state.kind === 'pm'; toField.hidden = half; name.textContent = t(half ? 'leave.day' : 'leave.from') }
  fit()
  const now = () => {
    const names = S.staff.map((s) => [s.id, s.name, s.gone]), x = l && leaveOf(l.id)
    return (l && waitingLeave(l.id)) ?? { shown: [names, x], fields: l && leaveFields(x), note: state.staff && !staffOf(state.staff) ? 'edit.staff_gone' : null }
  }
  openPanel(t(l ? 'leave.edit' : 'leave.new'), [
    field('staff', t('leave.staff'), select(state.staff, [...(state.staff ? [] : [['', t('draft.link_pick')]]), ...people.map((s) => [s.id, s.name])], (v) => { state.staff = Number(v) || ''; cost.ask() })),
    kindFields(state, () => { fit(); cost.ask() }),
    h('div', { class: 'pair' }, field('from', name, from), toField),
    cost.el,
    field('reason', optional(t('leave.reason')), input(state, 'reason', 'text', { maxlength: 200 })),
  ], { place: 'leave-' + (l?.id ?? 'new'), state, kept, now, redo: (typed) => openLeave(l && (leaveOf(l.id) ?? l), typed), first: 'staff', submit: () => saveLeave(false, l?.id), foot: [gap(), btn(t('leave.approve_now'), () => once('panel', () => saveLeave(true, l?.id)), '', { id: 'save-approve' }), saveBtn(l ? t('common.save') : t('leave.submit'))] })
}
/** An absence that was a leave: the day and the person are known. In another month it is not known whether it is settled. */
function openAbsence(i, typed = null) {
  const kept = { staff: i.staff, kind: i.days === .5 ? 'am' : 'annual', label: '', from: i.day, to: i.day, reason: '' }, state = typed ?? { ...kept }, still = () => S.issues.find((x) => x.id === i.id)
  const cost = costLine(state)
  openPanel(t('issue.leave_title'), [h('p', { class: 'facts' }, h('b', {}, i.name), h('span', {}, dayText(i.day))), kindFields(state, cost.ask), cost.el, reason('from'), reason('staff')],
    { state, kept, now: () => still() ? { shown: still() } : i.day.startsWith(S.month) ? SETTLED : null, redo: (typed) => openAbsence(still() ?? i, typed), submit: () => saveLeave(true), foot: [gap(), saveBtn(t('issue.leave_go'))] })
}

// ---------- deciding ----------
/** One by one, by date. What could not be done stays, with the reason under it. False: they are not what the person saw any more. */
const decide = (leaves, to, why) => doing(async () => {
  const same = () => leaves.every((l) => JSON.stringify(leaveOf(l.id)) === JSON.stringify(l)) || lookAgain()
  const r = same() && await sendSure(() => call('leave.decide', { ids: leaves.map((l) => l.id), to, ...(why && { why }), rev: S.rev }), same)
  if (!r) return false
  const { done, failed } = r
  U.stuck = Object.fromEntries(failed.map((f) => [f.id, f.say]))
  U.picked.clear()
  await load()
  if (!done.length) { say(leaves.length > 1 ? t('leave.blocked', { n: failed.length }) : sayText(failed[0]?.say), { error: true, ms: 6000 }); return true }
  const one = done.length === 1 && leaves.find((l) => l.id === done[0])
  const text = to === 'approved' ? one ? approvedText(one.staff) : t('leave.approved_many', { n: done.length }) : to === 'rejected' ? t('leave.rejected') : t(leaves[0].state === 'approved' ? 'leave.cancelled' : 'leave.withdrawn')
  say([text, failed.length > 0 && t('leave.blocked', { n: failed.length })].filter(Boolean).join(' · '), { ms: 6000 })
  return true
})
async function cancelLeave(l) {
  if (await confirmAsk(t('leave.cancel_ask'), `${l.name} · ${leaveDays(l)}\n${t('leave.cancel_body')}`, t(l.state === 'approved' ? 'leave.cancel_approved' : 'leave.cancel'), true)) await decide([l], 'cancelled')
}
function openReject(l, typed = null) {
  const state = typed ?? { why: '' }
  openPanel(t('leave.reject_title'), [h('p', { class: 'facts' }, h('b', {}, l.name), h('span', {}, leaveDays(l))), l.reason && h('p', { class: 'hint' }, l.reason), field('why', optional(t('leave.why')), input(state, 'why', 'text', { maxlength: 200 }))],
    { state, kept: { why: '' }, now: () => waitingLeave(l.id) ?? { shown: leaveOf(l.id), note: 'edit.changed' }, redo: (typed) => openReject(leaveOf(l.id) ?? l, typed), first: 'why',
      submit: () => doing(async () => { if (await decide([l], 'rejected', state.why.trim())) shutPanel() }), foot: [gap(), saveBtn(t('leave.reject'))] })
}

// ---------- the list of requests ----------
/** A ticked request that reads differently by now is no longer the one the person ticked. */
function followPicked() {
  for (const [id, was] of U.picked) if (JSON.stringify(leaveOf(id)) !== was) {
    U.picked.delete(id)
    if (leaveOf(id)?.state === 'pending') lookAgain()
  }
  if (U.filter.staff && !staffOf(U.filter.staff) && !U.filter.told) { U.filter.told = true; say(t('edit.staff_gone'), { ms: 6000 }) }
}
function drawRequests() {
  if (!show('requests', S.staff.length > 0)) return
  const f = U.filter, all = S.leaves.filter((l) => (!f.staff || l.staff === f.staff) && (!f.state || l.state === f.state)), list = all.slice(0, U.requests)
  for (const id of U.picked.keys()) if (!all.some((l) => l.id === id && l.state === 'pending')) U.picked.delete(id)
  const act = (l, name, label, work, cls = '') => btn(label, () => once('leave' + l.id, work), 'small ' + cls, { 'data-act': name, 'data-id': `leave${l.id}/${name}` })
  const acts = (l) => l.state === 'pending' ? [act(l, 'approve', t('leave.approve'), () => decide([l], 'approved')), act(l, 'reject', t('leave.reject'), () => openReject(l)), act(l, 'edit', t('common.edit'), () => openLeave(l), 'quiet'), act(l, 'cancel', t('leave.cancel'), () => cancelLeave(l), 'quiet')]
    : l.state === 'approved' ? act(l, 'cancel', t('leave.cancel_approved'), () => cancelLeave(l), 'quiet') : null
  paint('requests', [S.leaves, f, U.requests, [...U.picked.keys()], U.stuck, S.staff.map((s) => [s.id, s.name])], () => [
    h('header', {}, h('h2', {}, t('leave.requests')), U.picked.size > 0 && btn(t('leave.approve_picked', { n: U.picked.size }), () => once('picked', () => decide(S.leaves.filter((l) => U.picked.has(l.id)).sort((a, b) => a.from < b.from ? -1 : 1), 'approved')), 'accent small', { id: 'approve-picked' }), gap(),
      S.leaves.length > 0 && [select(f.staff ?? '', [...(f.staff && !staffOf(f.staff) ? [[f.staff, t('draft.link_pick')]] : []), ['', t('leave.all_staff')], ...S.staff.map((s) => [s.id, s.name])], (v) => { Object.assign(f, { staff: Number(v) || null, told: false }); drawRequests() }, { 'aria-label': t('leave.staff'), 'data-id': 'filter-staff' }),
        select(f.state ?? '', [['', t('leave.all_states')], ...STATES.map((s) => [s, t('status.' + s)])], (v) => { f.state = v || null; drawRequests() }, { 'aria-label': t('leave.state'), 'data-id': 'filter-state' })]),
    !list.length ? h('p', { class: 'empty' }, t(S.leaves.length ? 'leave.none_match' : 'leave.none')) : h('ul', { class: 'requests' }, list.map((l) => h('li', { 'data-id': 'leave' + l.id },
      l.state === 'pending' ? h('input', { type: 'checkbox', checked: U.picked.has(l.id), 'aria-label': t('leave.pick', { name: l.name }), 'data-id': 'pick' + l.id, onchange: (e) => { e.target.checked ? U.picked.set(l.id, JSON.stringify(l)) : U.picked.delete(l.id); drawRequests() } }) : h('span'),
      h('div', { class: 'about' }, h('p', {}, h('b', {}, l.name), h('span', {}, leaveDays(l)), h('span', { class: 'hint' }, l.kind === 'other' ? t('unit.days', { n: l.workdays }) : t('leave.days_value', { n: l.days }))),
        (l.reason || l.why) && h('p', { class: 'why' }, [l.reason, l.why && `${t('status.rejected')}: ${l.why}`].filter(Boolean).join(' · ')),
        U.stuck[l.id] && h('p', { class: 'bad', role: 'alert' }, sayText(U.stuck[l.id]))),
      stateTag(l.state), h('div', { class: 'acts' }, acts(l))))),
    all.length > list.length && moreBtn(all.length - list.length, () => { U.requests += 100; drawRequests() }, 'requests-more')])
}
function drawLeave() {
  drawLeaveBar()
  drawBalances()
  drawRequests()
}

// The panel of subjects: adding, correcting, putting away and deleting them.
let G = null
function openSubjects(adding = false) {
  const name = h('input', { type: 'text', id: 'new-subject', autocomplete: 'off', placeholder: t('subject.new_name'), 'aria-label': t('subject.new_name') })
  const adder = field(t('subject.new_name'), h('div', { class: 'add' }, name, h('button', { class: 'btn accent', type: 'submit', id: 'add' }, t('subject.add'))))
  G = { list: h('div', { id: 'subject-list' }), edit: null, remove: null, away: false }
  openPanel({
    title: t('subject.title'), body: [adder.el, G.list], first: adding || !S.subjects.length ? name : null, onclose: () => { G = null },
    dirty: () => !!clean(name.value) || !!G?.edit?.dirty(),
    submit: once(async () => {
      const r = await saveSubject({ name: name.value })
      adder.bad(r?.wrong?.[0].key)
      if (r?.subject) { name.value = ''; name.focus() }
    }),
  })
  drawSubjects()
}
/** Saves, asks about one put away under the same name, and says what happened. */
async function saveSubject(set) {
  const r = await call('subject.save', set)
  if (r.wrong) return r
  if (r.archived) {
    if (!await confirmAsk(t('subject.is_archived_title'), t('subject.is_archived_body', { name: r.archived.name }), t('subject.restore'))) return null
    return archive(r.archived, false)
  }
  await load()
  say(t('subject.saved', { name: r.subject.name }))
  return r
}
async function archive({ id, name }, on) {
  const r = await call('subject.archive', { id, on })
  await load()
  say(t(on ? 'subject.archived_done' : 'subject.restored', { name }))
  return r
}
function drawSubjects() {
  if (!G) return
  const now = S.subjects.filter((s) => !s.archived), away = S.subjects.filter((s) => s.archived)
  for (const k of ['edit', 'remove']) if (G[k] && !S.subjects.some((s) => s.id === G[k].id)) G[k] = null
  keepFocus(() => G.list.replaceChildren(...[
    !now.length && h('p', { class: 'empty' }, t('subject.none')),
    ...now.map((s) => G.edit?.id === s.id ? G.edit.el : G.remove?.id === s.id ? G.remove.el : h('div', { class: 'subj' }, dot(s.color),
      h('div', { class: 'what' }, h('b', {}, s.name), h('p', { class: 'hint' }, [s.goal_min ? t('subject.goal_show', { time: dur(s.goal_min * 60) }) : t('subject.no_goal'), t('subject.last7', { time: dur(s.last7) })].join(' · '))),
      btn(t('subject.edit'), () => editSubject(s), 'small', { 'data-k': `edit-${s.id}`, 'aria-label': t('subject.edit_label', { name: s.name }) }))),
    away.length > 0 && h('button', { class: 'fold', type: 'button', id: 'archived', 'aria-expanded': String(G.away), onclick: () => { G.away = !G.away; drawSubjects() } }, svg(G.away ? 'down' : 'right', 14), t('subject.archived'), h('span', { class: 'hint' }, comma(away.length))),
    ...(G.away ? away.map((s) => G.remove?.id === s.id ? G.remove.el : h('div', { class: 'subj' }, dot(s.color), h('div', { class: 'what' }, h('b', {}, s.name), h('p', { class: 'hint' }, t('subject.last7', { time: dur(s.last7) }))),
      btn(t('subject.restore'), once(() => archive(s, false)), 'small', { 'data-k': `back-${s.id}` }), btn(t('common.delete'), () => askRemove(s), 'small danger', { 'data-k': `drop-${s.id}` }))) : []),
  ].filter(Boolean)))
}
async function leaveEdit() {
  if (G.edit?.dirty() && !await confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave'), true)) return false
  if (!G) return false
  G.edit = G.remove = null
  return true
}
async function editSubject(s) {
  if (!await leaveEdit()) return
  const name = h('input', { type: 'text', id: 'subject-name', autocomplete: 'off', value: s.name })
  const num = (id, value, label) => h('label', { class: 'unit' }, h('input', { type: 'text', inputmode: 'numeric', class: 'num', id, autocomplete: 'off', value }), h('span', {}, label))
  const hoursBox = num('goal-hours', s.goal_min ? String(Math.floor(s.goal_min / 60)) : '', t('subject.hours')), minsBox = num('goal-minutes', s.goal_min ? String(s.goal_min % 60) : '', t('subject.minutes'))
  const goal = () => [hoursBox, minsBox].map((x) => x.firstChild.value.trim())
  let color = s.color
  const colors = h('div', { class: 'colors', role: 'radiogroup', 'aria-label': t('subject.color') }, COLORS.map((_, n) => h('label', { class: 'color', style: tint(n) },
    h('input', { type: 'radio', name: 'color', value: n, checked: n === color, 'aria-label': t('subject.color_n', { n: n + 1 }), onchange: () => { color = n } }), h('i', {}, svg('check', 14)))))
  const fields = { name: field(t('subject.name'), name), goal: field(t('subject.goal'), h('div', { class: 'units' }, hoursBox, minsBox), { tag: 'div', more: h('span', { class: 'hint' }, t('subject.goal_hint')) }) }
  const now = () => JSON.stringify([name.value, color, ...goal()]), was = now()
  const save = once(async () => {
    const parts = goal()
    if (parts.some((x) => !/^\d*$/.test(x))) return showWrong(fields, [{ field: 'goal', key: 'bad.goal' }])
    const r = await saveSubject({ id: s.id, name: name.value, color, goal_min: parts.some(Boolean) ? parts[0] * 60 + +parts[1] : null })
    if (r?.wrong) return showWrong(fields, r.wrong)
    if (r && G) shutEdit(s.id)
  })
  const el = h('div', { class: 'subj editing', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.matches('input')) { e.preventDefault(); save() } } },
    fields.name.el, field(t('subject.color'), colors, { tag: 'div' }).el, fields.goal.el,
    h('div', { class: 'bar' }, btn(t('subject.archive'), once(async () => { G.edit = null; await archive(s, true) }), 'small', { id: 'archive' }), btn(t('common.delete'), () => askRemove(s), 'small danger', { id: 'delete-subject' }), h('span', { class: 'gap' }),
      btn(t('common.cancel'), () => shutEdit(s.id), 'small'), btn(t('common.save'), save, 'accent small', { id: 'keep' })))
  G.edit = { id: s.id, el, dirty: () => now() !== was }
  drawSubjects()
  name.focus()
}
function shutEdit(id) {
  G.edit = G.remove = null
  drawSubjects()
  G.list.querySelector(`[data-k="edit-${id}"], [data-k="drop-${id}"]`)?.focus()
}
/** Its entries are kept unless the person says otherwise. */
async function askRemove(s) {
  const drop = async (with_entries) => {
    await call('subject.delete', { id: s.id, with_entries })
    if (G) G.edit = G.remove = null
    await load()
    say(t('subject.deleted', { name: s.name }))
  }
  if (!s.entries && !s.running) {
    if (await confirmAsk(t('subject.delete_title', { name: s.name }), t('subject.delete_body'), t('common.delete'), true)) await drop(false).catch(sayError)
    return
  }
  if (!await leaveEdit()) return
  let all = false
  const option = (value, label, ...hints) => h('label', { class: 'choice' }, h('input', { type: 'radio', name: 'with', value: String(value), checked: value === all, onchange: () => { all = value } }), h('span', { class: 'what' }, label, hints.filter(Boolean).map((x) => h('span', { class: 'hint' }, x))))
  const el = h('div', { class: 'subj editing', role: 'group', 'aria-label': t('subject.delete_title', { name: s.name }) }, h('b', {}, t('subject.delete_title', { name: s.name })),
    option(false, t('subject.delete_keep', { n: s.entries }), t('subject.delete_keep_hint'), s.running && t('subject.running_keep')), option(true, t('subject.delete_all'), s.running && t('subject.running_all')),
    h('p', { class: 'bad' }, t('subject.delete_body')), h('div', { class: 'bar' }, h('span', { class: 'gap' }), btn(t('common.cancel'), () => shutEdit(s.id), 'small'), btn(t('common.delete'), once(() => drop(all)), 'small danger', { id: 'delete-now' })))
  G.remove = { id: s.id, el }
  drawSubjects()
  el.querySelector('input').focus()
}

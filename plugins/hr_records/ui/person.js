// One person: what is known, what is planned and what happened. The panel is `{ kind: 'person', id }`.
/** `v`: boxes the server did not take yet, `bad`: why. */
let seen = null, I = { v: {}, bad: {}, ask: false }

async function openPerson(id, first) {
  if ((E || W.hand && U.panel?.kind !== 'write') && !await mayLeave()) return
  if (seen?.person.id !== id) seen = null
  I = { v: {}, bad: {}, ask: false }
  E = null
  openPanel({ kind: 'person', id }, { first, over: U.panel?.kind === 'write' })
  await loadPerson(first)
}
async function loadPerson(first, how = {}) {
  const id = U.panel?.kind === 'person' && U.panel.id, asked = turn
  if (!id) return
  try {
    const v = await call('person.view', { id })
    if (U.panel?.id !== id) return
    seen = v
    if (E?.inPanel) followEdit([...v.history, ...v.planned].find((m) => m.id === E.m.id), how)
    paint('panel')
    if (first) whenDrawn(() => { const el = document.querySelector(first); el?.focus({ preventScroll: true }); el?.scrollIntoView({ block: 'center' }) })
  } catch (e) {
    if (/error\.gone/.test(String(e?.message))) {
      // Being deleted here at this moment: what was begun here ends it, and says so.
      while (ownWork) await new Promise((r) => setTimeout(r, 50))
      if (turn !== asked || U.panel?.kind !== 'person' || U.panel.id !== id) return
      dropPanel()
      if (how.gone === false) return
    }
    sayError(e)
  }
}

const INFO = [['name'], ['number'], ['email'], ['phone'], ['joined', 'date'], ['probation', 'date'], ['contract', 'date'], ['memo', 'area']]
function personBody() {
  const v = seen
  if (!v || v.person.id !== U.panel.id) return h('p', { class: 'dim', role: 'status' }, spin(), ' ', t('common.loading'))
  const p = v.person, now = v.now ?? {}, at = person(p.id)
  const path = now.org ? org(now.org)?.path : t('hand.no_org')
  return h('div', { 'data-id': 'person' + p.id }, h('div', { id: 'person' },
    h('div', { class: 'whois' }, h('h3', {}, p.name), statusTag({ status: v.status, status_text: v.status_text }), at && S.date === S.today && marksOf(at),
      h('p', {}, joined(path, now.lead && t('field.lead'), now.post, now.rank, now.job)),
      h('p', { class: 'sub num', title: t('help.tenure') }, joined(v.tenure && `${t('field.tenure')} ${tenureText(v.tenure)}`, v.exit && `${t('field.exit')} ${dayText(v.exit)}`)),
      p.same?.map((s) => h('p', { class: 'note' }, t('person.same_name', { org: s.org || t('hand.no_org') })))),
    v.planned.length > 0 && part(t('person.planned'), h('ul', { class: 'things' }, v.planned.map((m) => h('li', { class: 'planned', 'data-id': 'plan' + (m.id ?? m.from_move) }, h('div', {}, h('b', { class: 'num' }, dayText(m.date)), ' ', kindTag(m.kind), ' ', moveWords(m)),
      m.id && h('div', { class: 'links' }, link(t('common.edit'), () => startEdit(m, { inPanel: true, scroll: true }), { 'data-plan-edit': m.id }), link(t('moves.cancel'), () => cancelMoves({ ids: [m.id] }, m), { 'data-plan-cancel': m.id })))))),
    part(t('person.info'), h('div', { class: 'fields' }, INFO.map(([k, type]) => field(t('field.' + k),
      commitBox({ id: 'info-' + k, maxlength: LIMITS[k], ...(type === 'date' && { type: 'date' }), ...(type === 'area' && { rows: 3 }) }, I.v[k] ?? p[k], (x) => keepInfo(k, x.trim()), type === 'area' ? 'textarea' : 'input'),
      { bad: I.bad[k], whole: type === 'area' })))),
    part(t('person.history'), h('ol', { class: 'history' }, v.history.map((m) => moveRow(m, { date: true, batch: true })))),
    I.ask && h('div', { class: 'note', role: 'alert', id: 'delete-ask' }, h('p', {}, t('person.delete_hint')), h('div', { class: 'acts' },
      !v.exit && btn(t('person.exit_instead'), () => openHand({ kind: 'exit', people: [p.id] }), 'small', { id: 'exit-instead' }),
      btn(t('person.delete_do'), deletePerson, 'small danger', { id: 'delete-do' })))))
}
function personFoot() {
  if (!seen || seen.person.id !== U.panel.id) return []
  const id = U.panel.id, hand = (kind) => () => openHand({ kind, people: [id] })
  return [
    btn(t('person.write'), hand('change'), 'accent', { id: 'person-write' }),
    btn(t('person.leave'), hand('leave'), '', { id: 'person-leave' }),
    btn(t('person.exit'), hand('exit'), '', { id: 'person-exit' }),
    h('span', { class: 'gap' }),
    btn(t('person.delete'), () => { I.ask = !I.ask; paint('panel'); whenDrawn(() => byId('delete-ask')?.scrollIntoView({ block: 'nearest' })) }, 'quiet danger', { id: 'person-delete', 'aria-expanded': String(I.ask) })]
}
async function keepInfo(k, value) {
  const { id } = seen.person, mine = I
  mine.v[k] = value
  await guard(async () => {
    try {
      const r = await call('person.edit', { id, patch: { [k]: value || null } })
      if (I !== mine) return
      if (!r.ok) { mine.bad[k] = r.problems.map(problemText); return paint('panel') }
    } catch (e) {
      mine.bad[k] = [failText(e)]
      paint('panel')
      throw e
    }
    delete mine.v[k]
    delete mine.bad[k]
    if (seen?.person.id === id) seen.person[k] = value || null
    await load()
    say(t('common.saved'))
  })
}
async function deletePerson() {
  const { id, name } = seen.person
  if (!await confirmAsk(t('person.delete_title', { name }), t('person.delete_body', { n: seen.moves }), t('person.delete_do'), true)) return
  await guard(async () => {
    const r = await call('person.delete', { id })
    if (!r.ok) return say(r.problems.map(problemText).join(' '), { error: true, ms: 8000 })
    seen = null
    if (E?.inPanel) E = null
    U.panel = U.panel?.prev ?? null
    await load({ gone: false })
    say(t('person.deleted'))
  })
}

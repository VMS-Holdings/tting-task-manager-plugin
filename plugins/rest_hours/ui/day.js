// What the timesheet and the crew side by side both show under a day: what is wrong, and why it happened.

/** What broke the rules on a day, one line each. `only` is the Issue shown alone, `onpick(issue | null)` changes it. */
function issueList(day, only, onpick) {
  if (!day.issues.length) return h('p', { class: 'fine t-good' }, svg('check', 16), t('issue.none'))
  return h('ul', { class: 'issues' }, day.issues.map((i) => {
    const on = !!only && only.kind === i.kind && only.from === i.from
    return h('li', {}, h('button', { type: 'button', class: `issue ${i.level}${on ? ' on' : ''}`, 'aria-pressed': String(on), title: t(on ? 'issue.show_all' : 'issue.show'), onclick: () => onpick(on ? null : i) },
      h('i'), h('span', {}, h('b', {}, issueText(i)), h('span', { class: 'num' }, issueWhen(i)))))
  }))
}

// What was chosen of a cause and not saved yet, by crew and date: a redraw or a look at another day does not lose it.
// Only what differs from the saved one, so that saving leaves alone what the assistant changed meanwhile.
const causeDrafts = new Map()
const causeAsking = new Set()
const causeDraws = new Map()

/**
 * Why a day broke the rules and what was done. Null when nothing is red on the day.
 * Both chosen: saved at once, then `onsaved()`. What the AI or a mate's cause filled in waits for the save button.
 * `ids: false` where several days are on one page, so that #activity and #action stay unique.
 */
function causeBox(crew_id, day, { onsaved, ids = true } = {}) {
  if (!day.red.length) return null
  const key = `${crew_id}:${day.date}`
  const box = h('div', { class: 'why', role: 'group', 'aria-label': t('sheet.cause'), 'data-cause': key })
  let saved = day.cause ?? {}
  const whole = (c) => !!(c.activity && c.action)
  const said = (c) => JSON.stringify([c.activity ?? null, c.action ?? null, c.remark ?? ''])
  // The assistant finished it meanwhile: what was begun here is over.
  if (whole(saved) && (causeDrafts.get(key)?.from ?? said(saved)) !== said(saved)) causeDrafts.delete(key)
  const shown = () => ({ ...saved, ...causeDrafts.get(key) })
  const actions = (id) => BOOT.activities.find((a) => a.id === id)?.actions ?? []

  function set(patch) {
    const c = { from: said(saved), ...causeDrafts.get(key), ...patch }
    // An action goes with its activity, so the two are kept together.
    if ('activity' in patch || 'action' in patch) {
      const now = { ...saved, ...c }, can = actions(now.activity)
      Object.assign(c, { activity: now.activity, action: can.includes(now.action) ? now.action : can.length === 1 ? can[0] : null })
    }
    causeDrafts.set(key, c)
    draw()
    if (whole(shown()) && !c.wait) save()
  }
  async function save() {
    const c = causeDrafts.get(key)
    if (!c) return
    try {
      const now = { ...(await call('sheet', { crew_id, date: day.date })).day.cause, ...c }
      const next = { activity: now.activity, action: now.action, remark: (now.remark ?? '').trim() }
      await call('cause.save', { crew_id, date: day.date, ...next })
      saved = next
      const later = causeDrafts.get(key)
      if (later === c) causeDrafts.delete(key)
      else if (later) later.from = said(saved)
      causeDraws.get(key)?.()
      say(t('cause.saved'))
      onsaved?.()
    } catch (e) {
      const now = causeDrafts.get(key)
      if (now) causeDrafts.set(key, { ...now, wait: true })
      causeDraws.get(key)?.()
      sayError(e)
    }
  }
  async function fill() {
    if (causeAsking.has(key)) return
    causeAsking.add(key)
    draw()
    const before = causeDrafts.get(key)
    try {
      await Saver.flush()
      const { by, rows } = await call('causes.fill', { crew_id, date: day.date })
      const r = rows[0]
      // Chosen by hand while the AI was reading: the person's choice stays.
      if (causeDrafts.get(key) === before) {
        const got = r?.activity
        causeDrafts.set(key, { from: said(saved), ...before, ...(got && { activity: r.activity, action: r.action ?? null, remark: r.remark ?? '' }), wait: !!got, ai: !!got, basis: got ? r.basis : [], near: r?.near ?? [], none: got ? null : by === 'rules' ? 'issues.fill_rules' : 'sheet.cause_none' })
      }
    } catch (e) { sayError(e) }
    causeAsking.delete(key)
    causeDraws.get(key)?.()
  }

  function draw() {
    const c = shown()
    const asking = causeAsking.has(key)
    const can = actions(c.activity)
    const half = !!c.activity !== !!c.action
    swap(box, h('div', { class: 'row' }, h('h3', {}, t('sheet.cause')), day.missing && !saved.action && h('span', { class: 'pill red' }, t('sheet.c_missing')), h('span', { class: 'gap' }),
      btn(asking ? [spin(), t('sheet.ai_cause_busy')] : [svg('spark', 14), t('sheet.ai_cause')], fill, 'small quiet', { disabled: asking, 'data-key': 'ai-cause' })),
    h('div', { class: 'why-fields' },
      select(c.activity, activityOptions(), (v) => set({ activity: v || null }), { id: ids && 'activity', 'aria-label': t('sheet.activity') }),
      select(c.action, [['', t('sheet.action')], ...can.map((a) => [a, t(`action.${a}`)])], (v) => set({ action: v || null }), { id: ids && 'action', 'aria-label': t('sheet.action'), disabled: !can.length }),
      h('input', { value: c.remark ?? '', maxlength: 200, placeholder: t('sheet.remark'), 'aria-label': t('sheet.remark'), onchange: (e) => set({ remark: e.target.value }) })),
    half && h('p', { class: 'hint' }, t('cause.both')),
    c.none && h('p', { class: 'hint' }, t(c.none)),
    c.near?.length > 0 && h('div', { class: 'near' }, h('span', { class: 'hint' }, t('sheet.near_hint')), c.near.map((n) => btn(t('sheet.near', { name: n.name, activity: t(`activity.${n.activity}`) }), () => set({ activity: n.activity, action: n.action, remark: n.remark ?? '', wait: true, ai: false, none: null }), 'small'))),
    c.wait && h('div', { class: 'row' }, h('span', { class: 'hint' }, c.ai ? t('common.by_ai') : null, c.basis?.length > 0 && [' ', t('issues.fill_basis', { text: c.basis.join(', ') })]), h('span', { class: 'gap' }),
      btn(t('common.cancel'), () => { causeDrafts.delete(key); draw() }, 'small quiet'), btn(t('common.save'), save, 'small accent', { disabled: !c.activity || !c.action, 'data-key': 'save-cause' })))
  }
  causeDraws.set(key, draw)
  draw()
  return box
}

// The week that fills the days by itself: seven bars, looked at first and changed after a button.

/** The week in force on a day. `next` holds what is still to come. */
const scheduleOn = (s, day) => [...(s.past ?? []), s.current, ...(s.next ?? [])].filter((x) => x && x.from <= day && (!x.to || day <= x.to)).at(-1) ?? null
const EMPTY_WEEK = () => [...Array(7)].map(() => [])

/** The tab as one element. It has `refresh()` and `leave()`: may it be left. */
function scheduleTab(crewId) {
  const el = h('div', { class: 'schedule' })
  let s = null, on = (asDate(BOOT.today).getDay() + 6) % 7, only = null, turn = 0
  /** While changing: { from, week, watch, may_vary, checks, start(what it began as), clash } */
  let edit = null, saving = false
  const what = (e) => JSON.stringify([e.week, e.watch, e.may_vary])
  const dirty = () => !!edit && what(edit) !== edit.start

  async function read() {
    const got = await call('schedule', { crew_id: crewId })
    s = got
    draw()
  }
  /** The first day a new week may begin on, and the last. */
  const first = () => s.assignment.start > BOOT.today ? s.assignment.start : BOOT.today
  const last = () => s.assignment.end ?? plusDays(BOOT.today, 365)
  const over = () => !!s.assignment.end && s.assignment.end < BOOT.today
  const never = () => !s.current && !s.next.length && !s.past.length

  function begin(from) {
    const base = scheduleOn(s, from)?.week ?? EMPTY_WEEK()
    edit = { from, week: structuredClone(base), watch: s.assignment.watch, may_vary: s.assignment.may_vary, checks: null, clash: false, nights: Array(7).fill(null) }
    edit.start = what(edit)
    only = null
    draw()
    check()
  }
  /** The first week needs no question: nothing is there to be changed. */
  function ask() {
    if (never()) { on = 0; return begin(s.assignment.start) }
    let from = first(), asked = 0
    const words = h('div', { class: 'ask-lines' })
    async function look() {
      const mine = ++asked
      const lines = (kept) => words.replaceChildren(...[t('schedule.ask_body', { date: dayFull(from) }), from === BOOT.today && t('schedule.ask_today'), kept > 0 && t('schedule.ask_kept', { n: kept })].filter(Boolean).map((x) => h('p', {}, x)))
      lines(0)
      try { const got = await call('schedule.check', { crew_id: crewId, from, week: scheduleOn(s, from)?.week ?? EMPTY_WEEK() }); if (mine === asked) lines(got.kept) } catch (e) { if (mine === asked) sayError(e) }
    }
    let ok
    const layer = openModal({ id: 'schedule-ask', title: () => t('schedule.ask_title'), again: () => look(), gone: () => !crewOf(crewId), body: () => [
      h('label', { class: 'field' }, h('span', {}, t('schedule.from')), h('input', { type: 'date', id: 'schedule-from', value: from, min: first(), max: last(), onchange: (e) => {
        const v = e.target.value
        const bad = !v || v < first() || v > last()
        e.target.toggleAttribute('aria-invalid', bad)
        ok.disabled = bad
        if (!bad) { from = v; look() }
      } })), words], foot: () => [btn(t('common.cancel'), () => layer.close()), ok = btn(t('schedule.ask_yes'), () => { layer.drop(); begin(from) }, 'accent', { id: 'schedule-start' })] })
    look()
    byId('schedule-from').focus()
  }
  /** What the week breaks. Saving waits for the answer. */
  async function check() {
    const mine = ++turn, e = edit
    e.checking = true
    try {
      const got = await call('schedule.check', { crew_id: crewId, from: e.from, week: e.week })
      if (mine !== turn || e !== edit) return
      e.checks = got.checks
      e.checking = false
      only = only && (e.checks[on].issues.find((i) => i.kind === only.kind && i.from === only.from) ?? null)
    } catch (x) { if (mine === turn) sayError(x) }
    draw()
  }
  function paint(spans) {
    edit.week[on] = spans
    edit.nights[(on + 6) % 7] = null
    changed()
  }
  /** Typed: what runs past midnight goes into the next day, Sunday's into Monday. */
  function setSpans(spans) {
    const [day, tail] = overMidnight(spans), next = (on + 1) % 7
    edit.week[on] = day;
    [edit.week[next], edit.nights[on]] = carry(edit.week[next], edit.nights[on], tail)
    if (tail.length) say(t('bar.over_midnight', { time: clock(tail.at(-1)[1]) }))
    changed()
  }
  const into = (week, i) => { const x = week[(i + 1) % 7][0]; return x?.[0] === 0 ? x[1] : 0 }
  function changed() {
    edit.checks &&= edit.checks.map((c, i) => i === on ? { ...c, issues: [] } : c)
    only = null
    check()
    draw()
  }
  /** Monday with its whole night, on every day. Hours that would go are asked about first. */
  async function copy() {
    const e = edit, night = asTyped(e.week[0], into(e.week, 0), e.nights[0]) === e.week[0] ? null : e.nights[0]
    const day = night ? union(e.week[0], [[0, night.to]]) : e.week[0]
    const lost = e.week.flatMap((d, i) => i && minus(d, day).length ? [weekdays()[i]] : [])
    if (lost.length && !await confirmAsk(t('schedule.copy_title'), t('schedule.copy_body', { days: lost.join(', ') }), t('schedule.copy_yes'), true)) return
    if (e !== edit) return
    e.nights = e.nights.map(() => night && { to: night.to, added: minus([[0, night.to]], e.week[0]) })
    e.week = e.week.map(() => structuredClone(day))
    changed()
  }
  const save = () => doing(async () => {
    saving = true
    draw()
    const e = edit
    try {
      await call('schedule.save', { crew_id: crewId, from: e.from, week: e.week, watch: e.watch, may_vary: e.may_vary, rev: s.rev })
      edit = null
      say(t('schedule.saved'))
      await reload()
    } catch (x) {
      if (String(x?.message).includes('error.changed')) e.clash = true
      else sayError(x)
    } finally { saving = false; if (el.isConnected) draw() }
  })
  /** Saves over what another window saved, after reading what is there now. */
  async function mine() {
    try { s = await call('schedule', { crew_id: crewId }); edit.clash = false; await save() } catch (e) { sayError(e) }
  }
  async function leave() {
    if (dirty() && !await confirmAsk(t('schedule.leave_title'), t('schedule.leave_body'), t('schedule.leave_yes'), true)) return false
    edit = null
    return true
  }
  async function cancel() { if (await leave()) draw() }

  const period = (x) => x.to ? t('schedule.applies_to', { from: dayFull(x.from), to: dayFull(x.to) }) : t('schedule.applies', { from: dayFull(x.from) })
  const weekList = (week) => h('ul', { class: 'week-list' }, week.map((d, i) => h('li', {}, h('b', {}, weekdays()[i]), h('span', { class: 'num' }, d.length ? d.map(spanText).join(', ') : t('common.rest')))))
  function head(shown) {
    return h('div', { class: 'row schedule-head' }, edit ? h('span', { class: 'pill amber' }, t('schedule.editing')) : null,
      h('b', {}, edit ? t('schedule.applies', { from: dayFull(edit.from) }) : shown ? period(shown) : t('schedule.none')),
      h('span', { class: 'hint num' }, t('schedule.week_total', { time: long((edit?.week ?? shown?.week ?? []).reduce((n, d) => n + sum(d), 0)) })), h('span', { class: 'gap' }),
      edit ? btn([svg('copy', 14), t('schedule.copy')], copy, 'small', { id: 'schedule-copy' }) : [over() && h('span', { class: 'hint' }, t('schedule.over')), btn([svg('pen', 14), t(never() ? 'sheet.to_schedule' : 'schedule.edit')], ask, 'accent', { id: 'schedule-edit', disabled: over() })])
  }
  function draw() {
    if (!s?.assignment) return
    const shown = s.current ?? s.next[0] ?? null
    const week = edit?.week ?? shown?.week ?? EMPTY_WEEK()
    const checks = (edit ? edit.checks : s.checks) ?? []
    const spans = week[on], issues = checks[on]?.issues ?? []
    const watch = edit?.watch ?? s.assignment.watch, vary = edit?.may_vary ?? s.assignment.may_vary
    const n = checks.reduce((a, c) => a + (c?.n ?? 0), 0)
    const tab = (i) => h('button', { type: 'button', role: 'tab', 'data-weekday': i, 'data-key': `weekday-${i}`, 'aria-selected': String(on === i), tabindex: on === i ? null : '-1', onclick: () => { on = i; only = null; draw() } },
      h('span', {}, weekdays()[i], checks[i]?.n > 0 && h('b', { class: 't-bad num' }, ` (${checks[i].n})`)), h('span', { class: 'hint num' }, total(sum(week[i]))))
    const day = { spans, watch: watch ? spans : [], work: sum(spans), rest: CELLS - sum(spans), red: overMidnight(issues.map((i) => [i.from, i.to]))[0], amber: [], issues }
    const box = (key, value) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: `schedule-${key}`, checked: value, disabled: !edit, onchange: (e) => { edit[key] = e.target.checked; draw() } }), t(`schedule.${key}`))
    const blocked = edit && n > 0
    keepStop(el, () => swap(el, edit?.clash && h('div', { class: 'banner warn', role: 'alert' }, svg('warn', 16), h('span', {}, t('save.changed')), h('span', { class: 'gap' }), btn(t('save.changed_see'), () => { edit = null; read().catch(sayError) }, 'small', { id: 'schedule-see' }), btn(t('save.changed_mine'), mine, 'small', { id: 'schedule-mine' })),
      !edit && s.current && s.next.map((x) => h('details', { class: 'banner next-week' }, h('summary', {}, t('schedule.next', { date: dayFull(x.from) })), weekList(x.week))),
      h('section', { class: 'panel week' }, head(shown),
        h('div', { class: 'week-tabs', role: 'tablist', 'aria-label': t('sheet.sub_schedule') }, [...Array(7)].map((_, i) => tab(i))),
        h('div', { class: 'week-two' },
          h('div', { class: 'week-bar' }, h('div', { class: 'row' }, h('h3', {}, weekdays('long')[on]), h('span', { class: 'num' }, t('bar.totals', { work: total(day.work), rest: total(day.rest) })), legend('work', ...(watch ? ['watch'] : []), 'bad')),
            dayBar(day, { label: t('bar.label', { name: crewOf(crewId)?.name ?? '', date: weekdays('long')[on] }), locked: edit ? null : t('schedule.press_edit'), only: only && { ...only, level: 'red' }, onpaint: paint, onlocked: () => say(t(over() ? 'schedule.over' : 'schedule.press_edit')) }),
            spanList(asTyped(spans, into(week, on), edit?.nights[on]), { onset: (x) => { const e = edit, i = on; setTimeout(() => { if (e === edit && i === on) setSpans(x) }) }, locked: !edit })),
          h('div', { class: 'week-side' }, issues.length ? issueList(day, only, (i) => { only = i; draw() }) : h('p', { class: 'fine t-good' }, svg('check', 16), t('schedule.no_issue')),
            h('div', { class: 'week-ticks' }, box('watch', watch), box('may_vary', vary)))),
        edit && h('div', { class: 'row week-foot' }, h('span', { class: 'bad', role: 'status', id: 'schedule-why' }, blocked ? t('schedule.blocked') : ''), h('span', { class: 'gap' }), btn(t('schedule.cancel'), cancel, '', { id: 'schedule-cancel' }),
          btn(saving ? [spin(), t('save.saving')] : t('schedule.save'), save, 'accent', { id: 'schedule-save', disabled: saving || edit.checking || !edit.checks || blocked || edit.clash }))),
      s.past.length > 0 && h('details', { class: 'panel past' }, h('summary', { 'data-key': 'past' }, t('schedule.past', { n: s.past.length })), [...s.past].reverse().map((x) => h('div', { class: 'past-week' }, h('b', {}, period(x)), weekList(x.week))))))
  }
  el.refresh = () => { if (!edit) read().catch(sayError) }
  /** The language changed. What is being changed is not read again, and only said again. */
  el.again = () => { if (edit) draw() }
  el.leave = leave
  read().catch((e) => el.replaceChildren(h('section', { class: 'panel nothing' }, h('p', {}, errorText(e)))))
  return el
}

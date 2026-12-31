// The same day of up to fifteen people, one bar under another. Each person is saved on their own.
SCREENS.team = (() => {
  const LIMIT = 15
  let d = null, date = null, turn = 0
  /** Whose violations are unfolded, and the one line shown alone: crew_id → Issue | null */
  const unfolded = new Map()

  async function open(args = {}) {
    date = args.date ?? date ?? BOOT.today
    if (BOOT.crew.length) await read()
    else { d = null; draw() }
  }
  async function read() {
    const mine = ++turn
    const got = await call('team', { date, drafts: Saver.drafts() })
    if (mine !== turn || !isOn('team')) return
    d = got
    date = d.date
    draw()
  }
  /** The strip slides from the day it was on to this one. */
  let from = null
  function move(to) {
    if (to === date) return
    from = date
    date = to
    unfolded.clear()
    Saver.flush()
    read().catch((e) => { date = d.date; sayError(e) })
  }

  // ---------- the days above ----------
  function strips() {
    const cell = (s) => {
      const on = s.date === date
      const state = s.bad ? 'bad' : s.any ? 'good' : 'off'
      return h('button', { type: 'button', class: `date ${state}${s.date === BOOT.today ? ' today' : ''}`, 'data-date': s.date, 'data-key': on ? 'date-on' : `date-${s.date}`, tabindex: on ? '0' : '-1', 'aria-pressed': String(on),
        'aria-label': [dayLong(s.date), t(s.bad ? 'team.day_bad' : s.any ? 'team.day_ok' : 'bar.locked_off')].join(', '), onclick: () => move(s.date) },
      h('span', {}, weekday(s.date)), h('b', { class: 'num' }, Number(s.date.slice(8))), h('i'))
    }
    return h('div', { class: 'dates', id: 'dates', role: 'group', 'aria-label': t('team.dates'), 'data-scroll': 'dates', onkeydown: (e) => {
      const to = { ArrowLeft: -1, ArrowRight: 1, PageUp: -7, PageDown: 7 }[e.key]
      if (!to) return
      e.preventDefault()
      move(plusDays(date, to))
    } }, d.strip.map(cell))
  }
  const weekday = (x) => new Intl.DateTimeFormat(lang, { weekday: 'short' }).format(asDate(x))
  let sliding = 0
  function slide() {
    const row = byId('dates')
    const center = (x) => { const el = row.querySelector(`[data-date="${x}"]`); return el && el.offsetLeft + el.offsetWidth / 2 - row.clientWidth / 2 }
    const to = center(date)
    cancelAnimationFrame(sliding)
    const start = from && center(from)
    from = null
    if (start == null || matchMedia('(prefers-reduced-motion: reduce)').matches) { row.scrollLeft = to; return }
    const began = performance.now()
    row.scrollLeft = start
    const step = (at) => {
      const p = Math.min(1, (at - began) / 300)
      row.scrollLeft = start + (to - start) * (1 - (1 - p) ** 3)
      if (p < 1) sliding = requestAnimationFrame(step)
    }
    sliding = requestAnimationFrame(step)
  }
  function head() {
    return h('section', { class: 'panel team-head' },
      h('div', { class: 'row' }, icoBtn('left', t('team.earlier'), () => move(plusDays(date, -1))), h('h1', {}, dayLong(date)), icoBtn('right', t('team.later'), () => move(plusDays(date, 1))),
        date !== BOOT.today && btn(t('common.today'), () => move(BOOT.today), 'small', { id: 'team-today' }),
        h('input', { type: 'date', class: 'jump', value: date, max: BOOT.far, 'aria-label': t('common.date'), min: '1990-01-01', onchange: (e) => { if (e.target.value && e.target.validity.valid) move(e.target.value) } }),
        h('span', { class: 'gap' }), Saver.badge('all'), btn([svg('people', 15), t('team.picked', { n: d.crew.length })], pick, '', { id: 'team-pick', title: t('team.pick') })),
      strips())
  }

  // ---------- who ----------
  function pick() {
    const first = new Set(d.crew), chosen = new Set(d.crew)
    let typed = '', find = '', at = BOOT.rev
    const count = h('span', { class: 'hint num', role: 'status' })
    const list = h('ul', { class: 'pick-list' })
    const plain = (x) => x.toLowerCase().replace(/\s/g, '')
    const layer = openModal({ id: 'team-crew', title: () => t('team.pick'), again: draw, live: () => { for (const id of [...chosen]) if (!crewOf(id)) chosen.delete(id); if (at !== BOOT.rev) { at = BOOT.rev; draw() } },
      body: () => [h('input', { type: 'search', value: typed, placeholder: t('crew.find'), 'aria-label': t('crew.find'), oninput: (e) => { typed = e.target.value; find = plain(typed); draw() } }), list],
      foot: () => [count, h('span', { class: 'gap' }), btn(t('common.cancel'), () => layer.close()), btn(t('team.done'), done, 'accent', { id: 'team-done' })] })
    function draw() {
      const rows = [...BOOT.crew].sort((a, b) => a.past - b.past).filter((c) => plain(c.name + rankName(c.rank)).includes(find))
      swap(list, rows.length ? rows.map((c) => h('li', {}, h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: chosen.has(c.id), 'data-key': `pick-${c.id}`, onchange: (e) => {
        if (e.target.checked && chosen.size >= LIMIT) { e.target.checked = false; return say(t('team.limit')) }
        e.target.checked ? chosen.add(c.id) : chosen.delete(c.id)
        draw()
      } }), h('span', {}, c.name), h('span', { class: 'hint' }, rankName(c.rank)), c.past && h('span', { class: 'pill plain' }, t('team.past'))))) : h('li', { class: 'hint' }, t('common.nothing_found')))
      count.textContent = t('team.picked', { n: chosen.size })
      byId('team-done').disabled = !chosen.size
    }
    async function done() {
      await doing(async () => {
        try {
          // The assistant may have changed the list since: only what was ticked here changes.
          const now = (await call('team', { date })).crew
          const next = [...now.filter((id) => chosen.has(id) || !first.has(id)), ...[...chosen].filter((id) => !first.has(id) && !now.includes(id))]
          if (next.length > LIMIT) return say(t('team.limit'))
          await call('team.pick', { crew: next })
          layer.drop()
          await read()
        } catch (e) { sayError(e) }
      })
    }
    draw()
  }

  // ---------- one person ----------
  async function typed(r, spans) {
    try { const got = await Nights.typed(r.crew_id, r.day, spans); got ? paint(r, got.spans, got.into) : draw() } catch (e) { sayError(e); draw() }
  }
  function paint(r, spans, into = r.day.into) {
    Saver.put(r.crew_id, r.day.date, spans, r.day.rev)
    r.day = { ...r.day, spans, into, work: sum(spans), rest: CELLS - sum(spans), edited: true, issues: [], red: [], amber: [], red_q: 0 }
    if (unfolded.has(r.crew_id)) unfolded.set(r.crew_id, null)
    read().catch(sayError)
  }
  async function revert(r) {
    const out = await run(() => call('days.revert', { crew_id: r.crew_id, dates: [r.day.date] }))
    if (out) sayUndo(t('bar.reverted'), out.batch)
  }
  function person(r) {
    const day = r.day
    const locked = day.state === 'far' ? t('bar.locked_far') : day.state === 'off' ? t('bar.locked_off') : null
    const open = unfolded.has(r.crew_id)
    const only = unfolded.get(r.crew_id) ?? null
    const toggle = () => { open ? unfolded.delete(r.crew_id) : unfolded.set(r.crew_id, null); draw() }
    return h('section', { class: 'panel team-row', 'data-crew': r.crew_id, 'aria-label': r.name },
      h('div', { class: 'row' }, h('button', { class: `link who-link${day.red_q ? ' t-bad' : ''}`, type: 'button', 'data-key': 'who', onclick: () => go('sheet', { crew_id: r.crew_id, date, tab: 'day' }) }, r.name),
        h('span', {}, rankName(r.rank)), h('span', { class: 'num' }, t('bar.totals', { work: total(day.work), rest: total(day.rest) })), h('span', { class: 'hint' }, ruleName(ruleOf(r.rule_id))),
        day.issues.length > 0 && h('button', { type: 'button', class: `pill ${day.red_q ? 'red' : 'amber'} nc num`, 'data-key': 'nc', 'aria-expanded': String(open), 'aria-label': `${t('team.expand', { name: r.name })}, ${t('issue.count', { n: day.issues.length })}`, onclick: toggle }, t('issue.count', { n: day.issues.length }), svg(open ? 'up' : 'down', 12)),
        day.missing && h('span', { class: 'hint' }, t('sheet.c_missing')),
        h('span', { class: 'gap' }), Saver.badge(r.crew_id, { quiet: true }),
        btn([svg('undo', 14), t('bar.revert')], () => revert(r), 'small quiet', { 'data-key': 'revert', 'aria-label': `${r.name} ${t('bar.revert')}`, disabled: !!locked || !day.edited })),
      dayBar(day, { label: t('bar.label', { name: r.name, date: dayWeek(day.date) }), height: 80, now: day.date === BOOT.today ? BOOT.cell : null, locked, only, onpaint: (spans) => { Nights.painted(r.crew_id, day.date); paint(r, spans) }, onlocked: () => say(locked) }),
      open && day.issues.length > 0 && h('div', { class: 'team-why' }, issueList(day, only, (i) => { unfolded.set(r.crew_id, i); draw() }), causeBox(r.crew_id, day, { ids: false, onsaved: reload })),
      !locked && spanList(Nights.shown(r.crew_id, day), { onset: (spans) => typed(r, spans) }))
  }

  function draw() {
    if (!BOOT.crew.length) return redraw('page', h('section', { class: 'panel nothing' }, h('h1', {}, t('crew.empty')), h('p', {}, t('crew.empty_body')), h('div', { class: 'row' }, btn([svg('plus', 14), t('crew.add')], () => go('crew', { add: true }), 'accent'), btn(t('sample.load'), loadSample))))
    if (!d) return
    redraw('page', head(), d.rows.length ? [h('div', { class: 'row' }, legend('work', ...(d.rows.some((r) => r.watch) ? ['watch'] : []), 'bad', ...(d.rows.some((r) => r.day.amber.length) ? ['ex'] : [])), h('span', { class: 'gap' }), h('span', { class: 'hint wide-only' }, t('bar.help'))), d.rows.map(person)]
      : h('section', { class: 'panel nothing' }, h('p', {}, t('team.empty')), btn(t('team.pick'), pick)))
    slideNow()
  }
  /** Only the first drawing and a move put the chosen day in the middle; otherwise the strip stays where it was pushed. */
  let centered = null
  function slideNow() { if (centered === date && byId('dates').scrollLeft) return; centered = date; slide() }

  return { open, draw, leave: async () => true }
})()

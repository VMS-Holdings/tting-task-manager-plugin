// Who may go on working now, and who has to rest. The worst come first.
SCREENS.now = (() => {
  let data = null
  const view = { filter: 'all', ranks: [], picked: new Set() }
  const STATUS = { ok: ['check', 'green'], bad_work: ['warn', 'red'], bad_rest: ['warn', 'amber'] }

  function summary() {
    const c = data.counts
    const box = (kind, n) => h('div', { class: `sum ${n ? kind : 'zero'}` }, h('b', { class: 'num' }, n), h('span', {}, svg(STATUS[kind][0], 14), t(`now.${kind}`)))
    return h('section', { class: 'panel summary' }, box('ok', c.ok), box('bad_work', c.bad_work), box('bad_rest', c.bad_rest),
      h('div', { class: 'sum next' }, h('b', { class: 'num' }, data.next_bad ? pointText(data.next_bad, data.today) : t('common.none')), h('span', {}, svg('clock', 14), t('now.next_bad'))),
      h('span', { class: 'gap' }), h('span', { class: 'hint num' }, t('now.as_of', { time: clockOf(data.at) })), icoBtn('redo', t('now.recalc'), () => reload(), { id: 'recalc' }))
  }
  const bad = (r) => r.status !== 'ok'
  const shown = () => data.rows.filter((r) => (view.filter === 'all' || (view.filter === 'bad') === bad(r)) && (!view.ranks.length || view.ranks.includes(r.rank)))
  const fresh = (r) => h('span', { class: `fresh ${r.fresh}`, title: r.edited_at ? t('now.fresh_ago', { time: longMinutes(Math.round((data.at - r.edited_at) / 6e4)) }) : t('now.fresh_never') }, h('i'), h('i'), h('i'), h('span', { class: 'unseen' }, t(`now.fresh_${r.fresh}`)))

  function row(r) {
    const name = r.name
    return h('div', { class: `now-row ${r.status}`, 'data-crew': r.crew_id, role: 'row' },
      h('span', { role: 'cell', class: 'c-pick' }, h('input', { type: 'checkbox', checked: view.picked.has(r.crew_id), 'aria-label': t('now.pick', { name }), onchange: (e) => pick(r.crew_id, e.target.checked, e.target) })),
      h('span', { role: 'cell', class: 'c-name' }, h('span', { class: 'row' }, h('button', { class: 'link who-link', type: 'button', onclick: () => go('sheet', { crew_id: r.crew_id, date: data.today }) }, name), r.day.red_q > 0 && h('span', { class: 'pill red num' }, t('now.today_bad', { time: long(r.day.red_q) }))),
        h('span', { class: 'hint under' }, h('span', { class: 'rule-name' }, ruleName(ruleOf(r.rule_id))), r.rank_rule && h('span', { class: 'pill plain' }, t('now.rank_rule')), fresh(r))),
      h('span', { role: 'cell', class: 'c-rank' }, rankName(r.rank)),
      h('span', { role: 'cell', class: 'c-state' }, h('b', { class: r.status === 'ok' ? '' : r.status === 'bad_work' ? 't-bad' : 't-ex' }, t(r.state === 'work' ? 'now.working' : 'now.resting')), h('span', { class: 'hint num' }, r.since ? longMinutes(Math.floor((data.at - r.since) / 6e4)) : t('time.over_week'))),
      h('span', { role: 'cell', class: 'c-until' }, r.status === 'ok' ? [h('b', { class: 'num t-good' }, r.work_until ? pointText(r.work_until, data.today) : t('time.never')), h('span', { class: 'hint' }, r.exception ? t('now.exception') : t('now.col_work_until'))]
        : [h('b', { class: 'num t-bad' }, pointText(r.rest_until, data.today)), h('span', { class: 'hint' }, t('now.col_rest_until'))]),
      h('span', { role: 'cell', class: 'c-left num' }, r.work_until || r.rest_until ? longMinutes(r.left) : ''),
      h('span', { role: 'cell', class: 'c-day' }, strip(r.day, { now: data.cell, scale: false })),
      h('span', { role: 'cell', class: 'c-go' }, h('button', { class: `round${r.state === 'work' ? ' on' : ''}`, type: 'button', 'aria-pressed': String(r.state === 'work'), 'aria-label': t(r.state === 'work' ? 'now.stop' : 'now.start', { name }), title: t(r.state === 'work' ? 'clock.stop' : 'clock.start'), 'data-key': 'punch', onclick: () => punch(r) }, svg(r.state === 'work' ? 'stop' : 'play', 16))))
  }
  function pick(id, on, box) {
    if (on && view.picked.size >= 15) { box.checked = false; return say(t('now.too_many')) }
    on ? view.picked.add(id) : view.picked.delete(id)
    draw()
  }
  function pickAll(on) {
    if (!on) view.picked.clear()
    else for (const r of shown()) { if (view.picked.size >= 15) { say(t('now.too_many')); break } view.picked.add(r.crew_id) }
    draw()
  }

  function table() {
    const rows = shown()
    const scale = h('span', { role: 'columnheader', class: 'c-day strip-scale', 'aria-label': t('now.col_day') }, [0, 6, 12, 18, 24].map((x) => h('span', { style: `left:${(x / 24) * 100}%` }, String(x))))
    return h('section', { class: 'panel now-table', role: 'table' },
      h('div', { class: 'now-row head', role: 'row' }, h('span', { role: 'columnheader', class: 'c-pick' }, rows.length > 0 && h('input', { type: 'checkbox', id: 'pick-all', checked: rows.every((r) => view.picked.has(r.crew_id)), 'aria-label': t('now.pick_all'), onchange: (e) => pickAll(e.target.checked) })), h('span', { role: 'columnheader', class: 'c-name' }, t('now.col_name')), h('span', { role: 'columnheader', class: 'c-rank' }, t('now.col_rank')), h('span', { role: 'columnheader', class: 'c-state' }, t('now.col_state')), h('span', { role: 'columnheader', class: 'c-until' }, t('now.col_work_until')), h('span', { role: 'columnheader', class: 'c-left' }, t('now.col_left')), scale, h('span', { role: 'columnheader', class: 'c-go' })),
      rows.length ? rows.map(row) : h('div', { class: 'nothing' }, h('p', {}, t(data.rows.length ? 'now.nobody' : 'now.nobody_on')), !data.rows.length && btn(t('tab.crew'), () => go('crew'))))
  }
  function ranks() {
    const options = [...new Set(data.rows.map((r) => r.rank))]
    if (options.length < 2) return null
    view.ranks = view.ranks.filter((x) => options.includes(x))
    return menuPick({ id: 'ranks', title: t('now.ranks'), label: view.ranks.length ? t('now.ranks_n', { n: view.ranks.length }) : t('now.ranks'), options: options.map((x) => [x, rankName(x)]), chosen: view.ranks, onchange: (x) => { view.ranks = x; draw() } })
  }
  function tools() {
    const seg = (id) => h('button', { type: 'button', 'aria-pressed': String(view.filter === id), onclick: () => { view.filter = id; draw() } }, t(`now.${id}`))
    return h('div', { class: 'row' }, h('div', { class: 'seg', role: 'group', 'aria-label': t('now.filter') }, seg('all'), seg('bad'), seg('good')), ranks(), legend('work', 'watch', 'bad'), h('span', { class: 'gap' }),
      !view.picked.size && h('span', { class: 'hint' }, t('now.try_hint')),
      btn(view.picked.size ? t('now.try_n', { n: view.picked.size }) : t('now.try'), () => openTry([...view.picked]), view.picked.size ? 'accent' : '', { id: 'try-open', disabled: !view.picked.size }))
  }
  function empty() {
    return h('section', { class: 'panel nothing first' }, h('div', { class: 'first-day', 'aria-hidden': 'true' }, strip({ spans: [[24, 48], [52, 76], [80, 92]], watch: [], red: [[84, 92]], work: 0, rest: 0 }, { now: 60 })),
      h('h1', {}, t('now.empty_title')), h('p', {}, t('now.empty_body')),
      h('div', { class: 'row' }, btn(t('sample.load'), () => loadSample(), 'accent', { id: 'sample-load' }), btn([svg('plus', 14), t('now.add_crew')], () => go('crew', { add: true }))))
  }
  function draw() {
    if (!data) return
    redraw('page', BOOT.sample && sampleBanner(), !BOOT.crew.length ? empty() : [summary(), data.rows.length > 0 && tools(), table()])
  }
  async function open() {
    const got = await call('now')
    if (!isOn('now')) return
    data = got
    BOOT.today = got.today
    BOOT.cell = got.cell
    for (const id of [...view.picked]) if (!got.rows.some((r) => r.crew_id === id)) view.picked.delete(id)
    draw()
  }
  return { open, draw, leave: async () => true }
})()

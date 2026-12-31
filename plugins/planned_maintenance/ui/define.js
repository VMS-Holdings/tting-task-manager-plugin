// The window that says what is done to a part, how often and by whom.
const DEF_TABS = ['main', 'cycle', 'files', 'parts', 'jobs', 'apply']
const CYCLES = ['every', 'hours', 'yearly', 'weekday', 'condition', 'once', 'call']
const TIMINGS = ['any', 'sea', 'port', 'dock']
const DEF_FIELDS = ['name', 'component', 'rank', 'by', 'timing', 'start_on', 'warn_n', 'warn_unit', 'code', 'staff', 'minutes', 'cost', 'description', 'checklist', 'parts', 'intervals', 'flags']
const defForm = (d) => ({ ...Object.fromEntries(DEF_FIELDS.map((k) => [k, d[k]])), rev: d.rev })
const newDef = (component) => ({ name: '', component: component ?? null, rank: null, by: 'crew', timing: 'any', start_on: null, warn_n: 7, warn_unit: 'day', code: '', staff: null, minutes: 0, cost: null, description: '', checklist: [], parts: [], intervals: [], flags: Object.fromEntries(FLAG_KEYS.map((k) => [k, false])) })
const newCycle = (kind) => ({ kind, ...{ every: { n: 1, unit: 'month', base: 'done' }, hours: { n: 500 }, yearly: { dates: [S.today.slice(5)] }, weekday: { days: [1] }, condition: { at: 'fair', n: 7 }, once: { on: S.today } }[kind] })
const whole = (n) => Number.isInteger(n)
const inside = (n, low, high) => Number.isFinite(n) && n >= low && n <= high
function cycleBad(c) {
  if (c.kind === 'every') return whole(c.n) && inside(c.n, 1, 1000) ? null : 'error.number'
  if (c.kind === 'hours') return inside(c.n, 0.1, 1e6) ? null : 'error.number'
  if (c.kind === 'condition') return whole(c.n) && inside(c.n, 0, 1000) ? null : 'error.number'
  if (c.kind === 'yearly') return c.dates.length ? null : 'error.date'
  if (c.kind === 'weekday') return c.days.length ? null : 'window.required'
  return c.kind === 'once' && !c.on ? 'error.date' : null
}
/** What stops saving, in the order of the tabs: [tab, id of the field, why]. */
const defFaults = (d) => [
  !d.name.trim() && ['main', 'd-name', 'window.required'], !d.component && ['main', 'd-component', 'window.required'], !d.rank && ['main', 'd-rank', 'window.required'],
  d.warn_n == null ? ['main', 'd-warn_n', 'window.required'] : !inside(d.warn_n, 0, 1e5) && ['main', 'd-warn_n', 'error.number'],
  d.staff != null && !(whole(d.staff) && d.staff <= 999) && ['main', 'd-staff', 'error.number'], !whole(d.minutes) && ['main', 'd-time', 'error.number'], Number.isNaN(d.cost) && ['main', 'd-cost', 'error.number'],
  ...d.intervals.map((c, i) => cycleBad(c) && ['cycle', `cycle-${i}`, cycleBad(c)]),
  ...d.parts.flatMap((p, i) => [!p.name.trim() && ['parts', `need-${i}`, 'window.required'], !(p.n > 0) && ['parts', `need-n-${i}`, 'error.number']]),
].filter(Boolean)

WINDOWS.def = (w) => {
  const got = w.id ? (w.got = ask('def.get', { id: w.id }) ?? w.got) : null, fleet = ask('parts.tree', { fleet: true })?.rows
  if ((w.id && !got) || !fleet) return dialog({ id: 'def', class: 'tabbed', title: t(w.id ? 'def.edit' : 'def.add'), width: 720, side: el('nav', { class: 'side' }) }, loading())
  const d = openDraft(w, got ? defForm(got) : newDef(w.component))
  w.shared ??= got ? got.fleet : w.component ? fleet.some((r) => r.id === w.component) : U.at.tab !== 'vessel'
  w.vessel ??= w.shared ? null : got ? ask('part.get', { id: got.component })?.vessel : U.at.id
  const trees = w.shared ? fleet : (w.vessel && ask('parts.tree', { vessel: w.vessel })?.rows) || []
  const ships = w.shared ? shipsOf(w, got, fleet.find((r) => r.id === d.component)) : [], on = ships.filter((s) => s.on), shipsMoved = w.shared && !same(vesselsOf(w), w.shipsWas)
  w.dirty = Object.keys(changesOf(w)).length > 0 || shipsMoved || !!w.files?.length
  const list = DEF_TABS.filter((k) => k !== 'apply' || w.shared), tab = list.includes(w.tab) ? w.tab : 'main', faults = defFaults(d)
  const x = { w, d, got, trees, ships, set: (k, v) => { d[k] = v; w.bad = null; draw() }, touch: () => { w.bad = null; draw() },
    // An empty field is said only after an attempt to save, a wrong number at once.
    bad: (id) => { const f = faults.find((y) => y[1] === id); return f && (w.show || f[2] === 'error.number') ? t(f[2]) : badOf(w, id.replace('d-', '')) } }
  const n = { cycle: d.intervals.length, files: got?.files_list.length ?? w.files?.length, parts: d.parts.length, jobs: got?.job_list.length, apply: on.length }
  const save = async (force) => {
    if (faults.length) { w.show = true; w.tab = faults[0][0]; draw(); return requestAnimationFrame(() => byId(faults[0][1])?.focus()) }
    const set = w.id ? changesOf(w) : { ...d }, vessels = w.shared && (shipsMoved || !w.id) ? vesselsOf(w) : null
    if (w.shared && (on.length > 1 || shipsMoved)) {
      const p = await run(() => call('apply.preview', previewArgs(w)), 'def.save')
      if (!p) return
      const lines = [on.length > 1 && t('def.affects', { vessels: on.length, jobs: (got?.jobs ?? 0) + p.jobs - p.removed }), p.removed > 0 && t('def.unapply', { n: p.removed })].filter(Boolean)
      if (lines.length && !(await confirmAsk(t('def.affects_title'), lines.join('\n'), t('act.save'), p.removed > 0))) return
    }
    const r = await saveDraft(w, 'def.save', { ...(w.id && { id: w.id }), set, ...(vessels && { vessels }) }, force === true)
    if (!r) { if (w.bad) { w.tab = { intervals: 'cycle', parts: 'parts', vessels: 'apply' }[w.bad[0].field] ?? 'main'; draw() } return }
    closeWindow(w)
    say([t('def.saved'), r.skipped > 0 && t('def.apply_skip', { n: r.skipped })].filter(Boolean).join(' '))
    if (w.files?.length) addFiles('definition', r.id, w.files)
  }
  return dialog({ id: 'def', class: 'tabbed', title: t(w.id ? 'def.edit' : 'def.add'), width: 720, head: w.id && icoBtn('trash', t('def.delete'), () => dropDef(w), { id: 'def-delete' }),
    side: el('nav', { class: 'side', 'aria-label': t(w.id ? 'def.edit' : 'def.add') }, list.map((k) => el('button', { type: 'button', id: `def-${k}`, 'aria-current': k === tab ? 'true' : null, onclick: () => { w.tab = k; draw() } }, el('span', {}, t(`def.tab_${k}`)), w.show && faults.some((f) => f[0] === k) ? el('b', { class: 'need', title: t('window.required') }, '*') : n[k] > 0 && el('span', { class: 'sq zero' }, comma(n[k]))))),
    foot: [btn(t('def.previous'), () => { w.tab = list[list.indexOf(tab) - 1]; draw() }, '', { id: 'def-previous', disabled: tab === 'main' }), el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), saveBtn(w, 'def.save', save, 'def-save')] },
  trouble(w, { read: async () => { const now = await call('def.get', { id: w.id }); w.ships = w.time = null; return defForm(now) }, save, fields: DEF_FIELDS.filter((k) => !['intervals', 'parts', 'checklist', 'flags'].includes(k)) }), DEF_PAGES[tab](x))
}
const dropDef = (w) => run(async () => {
  const n = await call('delete.preview', { what: 'def', id: w.id })
  if (!(await confirmAsk(t('def.delete'), `${w.was.name}\n${t('def.delete_body', { jobs: n.jobs, history: n.history })}`, t('act.delete'), true))) return
  await send('def.delete', { id: w.id })
  say(t('act.deleted'))
}, 'def.save')

const DEF_PAGES = {
  main: ({ w, d, set, touch, bad, trees }) => {
    const text = (k, max, extra) => el('input', { id: `d-${k}`, maxlength: max, value: d[k], oninput: (e) => set(k, e.target.value), ...extra }), pick = (k, keys, group) => select(d[k], keys.map((v) => [v, t(`def.${group}_${v}`)]), (v) => set(k, v), { id: `d-${k}` })
    const time = (w.time ??= { h: Math.floor(d.minutes / 60), m: d.minutes % 60 }), timed = () => { d.minutes = (time.h ?? 0) * 60 + (time.m ?? 0); touch() }, settle = () => { if (time.m >= 60) { w.time = null; draw() } }
    return el('div', { class: 'grid4', key: 'main' },
      field(t('def.name'), text('name', 120, { autofocus: !w.id }), { need: true, wide: 'w2', bad: bad('d-name') }),
      field(t('def.part'), select(d.component, [...(d.component ? [] : [['', '']]), ...partChoices(trees)], (v) => set('component', v ? Number(v) : null), { id: 'd-component' }), { need: true, wide: 'w2', bad: bad('d-component') }),
      field(t('def.rank'), el('span', { class: 'with-dot' }, rankDot(d.rank), select(d.rank, [...(d.rank ? [] : [['', '']]), ...S.ranks.map((r) => [r.id, r.name])], (v) => set('rank', v ? Number(v) : null), { id: 'd-rank' })), { need: true, wide: 'w2', bad: bad('d-rank') }),
      field(t('def.by'), pick('by', ['crew', 'vendor'], 'by'), { need: true }), field(t('def.when'), pick('timing', TIMINGS, 'when'), { need: true }),
      field(t('def.start'), el('input', { type: 'date', id: 'd-start_on', value: d.start_on ?? '', oninput: (e) => set('start_on', e.target.value || null) }), { wide: 'w2', bad: bad('d-start_on') }),
      field(t('def.warn'), numInput(d, 'warn_n', touch, { id: 'd-warn_n' }), { need: true, bad: bad('d-warn_n') }), field(t('def.warn_unit'), select(d.warn_unit, ['day', 'week', 'month', 'hour'].map((k) => [k, t(`unit.${k}`)]), (v) => set('warn_unit', v), { id: 'd-warn_unit' }), { need: true }),
      field(t('def.code'), text('code', 40)), field(t('def.staff'), numInput(d, 'staff', touch, { id: 'd-staff' }), { bad: bad('d-staff') }),
      field(t('def.time'), el('span', { class: 'time' }, numInput(time, 'h', timed, { id: 'd-time', 'aria-label': t('unit.h', { n: '' }).trim(), onblur: settle }), el('span', { class: 'colon' }, ':'), numInput(time, 'm', timed, { id: 'd-minute', 'aria-label': t('unit.minute'), onblur: settle })), { bad: bad('d-time') }),
      field(t('def.cost'), numInput(d, 'cost', touch, { id: 'd-cost', maxlength: 15 }), { bad: bad('d-cost') }),
      field(t('def.description'), el('textarea', { id: 'd-description', maxlength: 4000, value: d.description, oninput: (e) => set('description', e.target.value) }), { wide: 'w4 tall' }),
      el('div', { class: 'w2' }, checklist(w, d, set)),
      el('div', { class: 'w2' }, el('h3', {}, t('col.flags')), el('div', { class: 'toggles one' }, FLAG_KEYS.map((k) => el('label', { key: k }, el('input', { type: 'checkbox', id: `d-${k}`, checked: d.flags[k], onchange: (e) => set('flags', { ...d.flags, [k]: e.target.checked }) }), flagPic(k), el('span', { 'aria-hidden': 'true' }, t(`flag.${k}`)))))))
  },
  cycle: ({ w, d, set, touch, bad }) => {
    const list = d.intervals, ready = list.length > 0 && !list.some(cycleBad)
    const next = ready && askSoft('due', 'due.preview', { intervals: list, ...(d.start_on && { start_on: d.start_on }), ...(d.component && { component: d.component }), ...(w.id && { id: w.id }) })
    return el('div', { class: 'cycles', key: 'cycle' }, list.map((c, i) => el('div', { class: 'cycle', key: i }, el('div', { class: 'cycle-row' },
      field(t('def.cycle_kind'), select(c.kind, CYCLES.map((k) => [k, t(`def.cycle_${k}`)]), (v) => set('intervals', list.with(i, newCycle(v))), { id: `cycle-kind-${i}` })), cycleFields(c, i, touch), icoBtn('trash', t('act.delete'), () => set('intervals', list.toSpliced(i, 1)))), bad(`cycle-${i}`) && el('p', { class: 'bad' }, bad(`cycle-${i}`)))),
    !list.length && el('p', { class: 'note' }, t('def.no_cycle')),
    el('div', {}, btn([svg('plus', 14), t('def.add_cycle')], () => set('intervals', [...list, newCycle(list.length ? 'hours' : 'every')]), 'small', { id: 'add-cycle', disabled: list.length >= 4 })),
    ready && next && el('div', { class: 'next-days', role: 'status' }, next.next.length > 0 ? el('p', {}, t('def.next_three', { dates: next.next.map(date).join(', ') })) : next.problem && !w.shared && el('p', {}, t(`due.${next.problem}`)), list.length > 1 && el('p', { class: 'note' }, t('def.first_wins'))))
  },
  files: ({ w, got }) => {
    if (got) return fileList('definition', w.id, got.files_list)
    const files = (w.files ??= []), add = (more) => { if (filesFit([...more], files.length)) { files.push(...more); draw() } }
    onDrop(add)
    return el('div', { class: 'files' }, files.map((f, i) => { const name = f.name ?? f.path.split('/').at(-1); return el('div', { key: `${i}${name}` }, svg('clip', 13), el('span', { class: 'line' }, name), f.size != null && el('span', { class: 'note' }, fileSize(f.size)), icoBtn('x', t('files.delete', { name }), () => { files.splice(i, 1); draw() })) }), el('div', { class: 'files-add' }, btn([svg('plus', 13), t('files.add')], () => pickFiles(add), 'small'), el('span', { class: 'hint' }, t('files.drop'))))
  },
  parts: ({ d, set, touch, bad }) => {
    const add = () => { set('parts', [...d.parts, { name: '', n: 1, unit: '' }]); requestAnimationFrame(() => byId(`need-${d.parts.length - 1}`)?.focus()) }
    return el('div', { class: 'needs-edit', key: 'parts' }, d.parts.length ? el('div', { class: 'need-row head', 'aria-hidden': 'true' }, ['need_name', 'need_n', 'need_unit'].map((k) => el('span', { class: 'label' }, t(`def.${k}`)))) : el('p', { class: 'note' }, t('def.no_needs')),
      d.parts.map((p, i) => { const text = (k, max, id) => el('input', { id, maxlength: max, value: p[k], 'aria-label': t(`def.need_${k}`), 'aria-invalid': bad(id) ? 'true' : null, oninput: (e) => { p[k] = e.target.value; touch() } }), why = bad(`need-${i}`) ?? bad(`need-n-${i}`)
        return el('div', { class: 'need-row', key: i }, text('name', 120, `need-${i}`), numInput(p, 'n', touch, { id: `need-n-${i}`, 'aria-label': t('def.need_n'), 'aria-invalid': bad(`need-n-${i}`) ? 'true' : null }), text('unit', 20, `need-unit-${i}`), icoBtn('trash', `${p.name} ${t('act.delete')}`.trim(), () => set('parts', d.parts.toSpliced(i, 1))), why && el('span', { class: 'bad' }, why)) }),
      el('div', {}, btn([svg('plus', 14), t('def.add_need')], add, 'small', { id: 'add-need', disabled: d.parts.length >= 50 })))
  },
  jobs: ({ w, got }) => {
    if (!got) return empty(t('def.need_save'))
    if (!got.job_list.length) return empty(t('def.no_jobs'), w.shared && btn(t('def.tab_apply'), () => { w.tab = 'apply'; draw() }))
    const open = async (j) => { await closeTop(); if (!U.windows.includes(w)) openJob(j.id) }
    return el('table', { class: 'rows-table flat', key: 'jobs' }, el('thead', {}, el('tr', {}, ['vessel', 'part', 'next', 'condition'].map((k) => el('th', {}, t(`col.${k}`))))), el('tbody', {}, got.job_list.map((j) => el('tr', { key: j.id, 'data-made': j.id, onclick: () => open(j) }, el('td', {}, nameBtn(j.vessel_name)), el('td', {}, el('span', { class: 'line block', title: [...j.path, j.component_name].join(' › ') }, j.component_name)), el('td', { class: 'num nowrap' }, j.due ? date(j.due) : t('due.none'), el('span', { class: 'block' }, dueNote(j))), el('td', { class: 'nowrap' }, el('span', { class: `tag ${j.band ?? ''}` }, t(`state.${j.state}`)))))))
  },
  apply: ({ w, ships, touch }) => {
    if (!w.draft.component) return empty(`${t('def.part')}: ${t('window.required')}`)
    if (!S.vessels.length) return empty(t('def.no_jobs'))
    const p = !defFaults(w.draft).length && ships.some((s) => s.matches) && (w.id ? w.dirty : ships.some((s) => s.on)) && askSoft('apply', 'apply.preview', previewArgs(w))
    const can = ships.filter((s) => s.matches?.length), all = can.length > 0 && can.every((s) => s.on)
    return el('div', { class: 'ships', key: 'apply' }, el('label', { class: 'tick all' }, el('input', { type: 'checkbox', id: 'apply-all', checked: all, indeterminate: !all && can.some((s) => s.on), disabled: !can.length, onchange: (e) => { can.forEach((s) => { s.on = e.target.checked }); touch() } }), t('copy.all')),
      ships.map((s) => { const v = vesselOf(s.vessel), none = s.matches && !s.matches.length
        return el('div', { class: `ship-row${s.on ? ' on' : ''}`, key: s.vessel }, el('label', { class: 'tick' }, el('input', { type: 'checkbox', id: `apply-${s.vessel}`, checked: s.on, disabled: !s.matches || (none && !s.on), onchange: (e) => { s.on = e.target.checked; if (none) s.make = false; touch() } }), el('span', { class: 'main' }, el('span', { class: 'line block', title: vesselName(v) }, vesselName(v)), el('span', { class: 'note line block' }, !s.matches ? t('act.loading') : none ? t('def.no_match') : s.matches.map((m) => m.name).join(', ')))),
          none ? el('label', { class: 'tick' }, el('input', { type: 'checkbox', id: `make-${s.vessel}`, checked: s.make, onchange: (e) => { s.make = s.on = e.target.checked; touch() } }), t('def.make_part')) : w.draft.intervals.some((c) => c.kind === 'hours') && s.matches && !s.matches.some((m) => m.counter) ? el('span', { class: 'note late' }, t('def.no_counter')) : el('span'),
          el('input', { type: 'date', 'aria-label': `${vesselName(v)} ${t('def.start')}`, disabled: !s.on, value: s.start_on ?? '', oninput: (e) => { s.start_on = e.target.value || null; touch() } })) }),
      p && el('p', { class: 'result', role: 'status' }, [t('def.apply_result', { n: p.jobs }), p.skipped > 0 && t('def.apply_skip', { n: p.skipped }), p.made > 0 && `${t('def.make_part')}: ${t('card.also_parts', { n: p.made })}`].filter(Boolean).join(' · '), p.removed > 0 && el('span', { class: 'late block' }, t('def.unapply', { n: p.removed }))))
  },
}
function cycleFields(c, i, touch) {
  const set = (k, v) => { c[k] = v; touch() }, n = (label, extra) => field(label, numInput(c, 'n', touch, { id: `cycle-${i}`, ...extra }))
  if (c.kind === 'every') return [n(t('def.cycle_n')), field(t('def.warn_unit'), select(c.unit, ['day', 'week', 'month', 'year'].map((k) => [k, t(`unit.${k}`)]), (v) => set('unit', v))), field(t('def.base'), select(c.base, ['done', 'fixed'].map((k) => [k, t(`def.base_${k}`)]), (v) => set('base', v)))]
  if (c.kind === 'hours') return n(t('unit.hour'))
  if (c.kind === 'condition') return [field(t('def.at'), select(c.at, ['fair', 'bad'].map((k) => [k, t(`condition.${k}`)]), (v) => set('at', v))), n(t('def.within'))]
  if (c.kind === 'once') return field(t('hours.date'), el('input', { type: 'date', id: `cycle-${i}`, value: c.on ?? '', oninput: (e) => set('on', e.target.value || null) }))
  if (c.kind === 'weekday') return el('div', { class: 'week', role: 'group', 'aria-label': t('def.cycle_weekday') }, [1, 2, 3, 4, 5, 6, 7].map((k) => el('button', { type: 'button', id: k === 1 ? `cycle-${i}` : null, 'aria-pressed': String(c.days.includes(k)), 'aria-label': weekdayName(k, 'long'), onclick: () => set('days', c.days.includes(k) ? c.days.filter((x) => x !== k) : [...c.days, k].sort()) }, weekdayName(k))))
  if (c.kind === 'yearly') return el('div', { class: 'dates' }, c.dates.map((md, k) => {
    // 2028 has a 29 February.
    const [m, day] = md.split('-').map(Number), last = (x) => new Date(2028, x, 0).getDate(), put = (a, b) => set('dates', c.dates.with(k, `${String(a).padStart(2, '0')}-${String(Math.min(b, last(a))).padStart(2, '0')}`))
    return el('span', { class: 'one-date', key: k }, select(m, Array.from({ length: 12 }, (_, x) => [x + 1, monthName(x)]), (v) => put(Number(v), day), { id: k === 0 ? `cycle-${i}` : null, 'aria-label': t('unit.month') }), select(day, Array.from({ length: last(m) }, (_, x) => [x + 1, comma(x + 1)]), (v) => put(m, Number(v)), { 'aria-label': t('unit.day') }), c.dates.length > 1 && icoBtn('x', t('act.delete'), () => set('dates', c.dates.toSpliced(k, 1)), { size: 13 }))
  }), c.dates.length < 12 && link(t('def.add_date'), () => set('dates', [...c.dates, '01-01'])))
}

// ---------- the checklist ----------
function checklist(w, d, set) {
  const list = d.checklist, full = list.length >= 50
  const add = () => { const x = w.line?.trim(); if (!x || full) return; w.line = ''; set('checklist', [...list, x]); requestAnimationFrame(() => byId('add-check')?.scrollIntoView({ block: 'nearest' })) }
  const shift = (from, to) => { if (to < 0 || to >= list.length || from === to) return; set('checklist', list.toSpliced(from, 1).toSpliced(to, 0, list[from])); requestAnimationFrame(() => byId(`check-${to}`)?.focus()) }
  const drop = (i) => { const x = list[i]; set('checklist', list.toSpliced(i, 1)); sayUndo(t('act.deleted'), () => { if (U.windows.includes(w)) { d.checklist = d.checklist.toSpliced(i, 0, x); draw() } }) }
  const done = (keep) => { const e = w.line_edit; if (!e) return; w.line_edit = null; if (keep && e.text.trim()) d.checklist = list.with(e.i, e.text.trim()); draw() }
  const drag = (e, i) => { const rows = [...e.currentTarget.closest('ol').children]; follow(e, { start: () => { w.lift = { i, to: i }; draw() }, move: (m) => { const mids = rows.filter((_, k) => k !== i).map((r) => { const b = r.getBoundingClientRect(); return b.top + b.height / 2 }); w.lift.to = mids.filter((y) => y < m.clientY).length; draw() }, end: (ok) => { const { to } = w.lift; w.lift = null; draw(); if (ok) shift(i, to) } }) }
  const mark = (i) => { const l = w.lift; return !l || l.to === l.i ? '' : l.to < l.i ? (i === l.to ? 'drop-before' : '') : i === l.to ? 'drop-after' : '' }
  return [el('div', { class: 'two' }, el('h3', {}, t('def.checklist')), w.making ? el('span', { class: 'making' }, spin(), t('ai.reading'), link(t('ai.stop'), () => { w.making = null; draw() }, { id: 'stop-checklist' })) : link([svg('spark', 13), t('def.make_checklist')], () => makeChecklist(w), { id: 'make-checklist', title: t('ai.sent'), disabled: !d.description.trim() || full })),
    list.length > 0 && el('ol', { class: 'checks edit' }, list.map((x, i) => el('li', { key: `${x}#${list.slice(0, i).filter((y) => y === x).length}`, class: `${mark(i)}${w.lift?.i === i ? ' dragged' : ''}`.trim() || null }, el('span', { class: 'grab', 'aria-hidden': 'true', onpointerdown: (e) => { e.preventDefault(); drag(e, i) } }, svg('grab', 13)),
      w.line_edit?.i === i ? el('input', { id: 'edit-check', maxlength: 200, 'aria-label': t('def.add_check'), value: w.line_edit.text, oninput: (e) => { w.line_edit.text = e.target.value; draw() }, onblur: () => done(true), onkeydown: (e) => { if (e.isComposing) return; if (e.key === 'Enter' || e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); done(e.key === 'Enter') } } })
        : el('button', { class: 'check-text', type: 'button', id: `check-${i}`, title: x, onclick: () => { w.line_edit = { i, text: x }; draw(); requestAnimationFrame(() => byId('edit-check')?.focus()) }, onkeydown: (e) => { const by = e.altKey && { ArrowUp: -1, ArrowDown: 1 }[e.key]; if (by) { e.preventDefault(); shift(i, i + by) } } }, x),
      icoBtn('x', `${x} ${t('act.delete')}`, () => drop(i), { size: 13 })))),
    el('span', { class: 'time add-line' }, el('input', { id: 'add-check', maxlength: 200, value: w.line ?? '', placeholder: t('def.add_check'), 'aria-label': t('def.add_check'), disabled: full, oninput: (e) => { w.line = e.target.value; draw() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && w.line?.trim()) { e.preventDefault(); add() } } }), btn(t('act.add'), add, 'small', { disabled: !w.line?.trim() || full })), el('p', { class: 'hint' }, t('ai.sent'))]
}
/** An answer that comes after the button was pressed again, or after the window was closed, is dropped. */
async function makeChecklist(w) {
  const mine = (w.making = {}), d = w.draft
  draw()
  let r
  try { r = await call('read.checklist', { text: d.description }) } catch (e) { if (w.making === mine) sayError(e) }
  if (w.making !== mine) return
  w.making = null
  if (r && U.windows.includes(w) && w.draft === d) {
    const more = r.lines.filter((x) => x.trim() && !d.checklist.includes(x)).slice(0, 50 - d.checklist.length)
    d.checklist = [...d.checklist, ...more]
    if (more.length) requestAnimationFrame(() => byId('add-check')?.scrollIntoView({ block: 'nearest' }))
    say(more.length ? [t('def.made_checklist', { n: more.length }), r.by === 'rules' && t('ai.by_rules')].filter(Boolean).join('. ') : t('ai.nothing'))
  }
  draw()
}

// ---------- the ships it applies to ----------
/** The parts of a ship that go with a shared part: the linked ones, or else those with the same name. */
function matchesOf(vessel, part) {
  const rows = ask('parts.tree', { vessel })?.rows, name = (x) => x.name.trim().toLowerCase()
  if (!rows || !part) return null
  const linked = rows.filter((r) => r.fleet_id === part.id)
  return (linked.length ? linked : rows.filter((r) => name(r) === name(part))).map((r) => ({ id: r.id, name: r.name, counter: r.counter || parentsOf(rows, r.id).some((x) => x.counter) }))
}
/** One row for each ship. What was chosen is kept in `w.ships`; the parts that match are worked out here while the part is not the saved one. */
function shipsOf(w, got, part) {
  if (!w.ships) {
    w.ships = Object.fromEntries(S.vessels.map((v) => { const a = got?.apply?.find((x) => x.vessel === v.id); return [v.id, { vessel: v.id, on: !!a?.applied, make: false, start_on: a?.start_on ?? null }] }))
    w.shipsWas = vesselsOf(w)
  }
  const saved = got && part?.id === got.component
  return S.vessels.map((v) => Object.assign((w.ships[v.id] ??= { vessel: v.id, on: false, make: false, start_on: null }), { matches: saved ? got.apply?.find((x) => x.vessel === v.id)?.matches ?? [] : w.tab === 'apply' || w.ships[v.id]?.on ? matchesOf(v.id, part) : null }))
}
const vesselsOf = (w) => Object.values(w.ships).filter((s) => s.on).map((s) => ({ vessel: s.vessel, ...(s.make && { make: true }), ...(s.start_on && { start_on: s.start_on }) }))
const previewArgs = (w) => ({ ...(w.id ? { id: w.id, ...(Object.keys(changesOf(w)).length > 0 && { set: changesOf(w) }) } : { set: w.draft }), vessels: vesselsOf(w) })

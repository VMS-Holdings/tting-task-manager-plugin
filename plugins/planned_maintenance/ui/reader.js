// Where the assistant reads for the person: a work log into completions, a maintenance sheet into jobs, an order for today, a summary.
/** `readAI(w, 'read.log', args, (out) => { w.rows = out.rows })`: `w.reading` is set while waiting. `stopAI(w)` or closing the window throws the answer away. */
async function readAI(w, method, args, take, shown) {
  const mine = (w.reading = {})
  draw()
  try {
    const out = await call(method, args)
    if (w.reading === mine) take(out)
  } catch (e) { if (w.reading === mine) sayError(e) }
  if (w.reading === mine) w.reading = null
  draw()
  if (shown) requestAnimationFrame(shown)
}
const stopAI = (w) => { w.reading = null; draw() }
/** The button that starts reading. While it reads, it turns and a button to stop stands next to it. */
const aiButton = (w, label, start, extra = {}) => [w.reading && btn(t('ai.stop'), () => stopAI(w), 'plain', { class: 'btn plain stop-ai' }), btn([w.reading ? spin() : svg('spark', 14), w.reading ? t('ai.reading') : label], start, extra.cls ?? 'accent', { ...extra, cls: null, disabled: !!w.reading || !!extra.disabled })]
const byRules = (text) => el('p', { class: 'told', role: 'status' }, svg('list', 14), el('span', {}, text))

/** A field that finds one of many by typing. `w` keeps what is typed under `key`; `options`: [value, label, note]. */
function finder(w, key, value, options, onpick, extra = {}) {
  const open = w.finding?.key === key, q = open ? w.finding.q.trim().toLowerCase() : '', now = options.find((o) => o[0] === value)
  const hits = open ? options.filter((o) => !q || `${o[1]} ${o[2] ?? ''}`.toLowerCase().includes(q)).slice(0, 60) : []
  const at = open ? Math.min(w.finding.at, hits.length - 1) : -1
  const close = () => { w.finding = null; draw() }, pick = (o) => { w.finding = null; onpick(o[0]) }
  const start = () => { if (!open) { w.finding = { key, q: '', at: 0 }; draw() } }
  const onkeydown = (e) => {
    if (typing(e)) return
    if (!open) return e.key === 'ArrowDown' && start()
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step) { w.finding.at = Math.max(0, Math.min(at + step, hits.length - 1)); draw() }
    else if (e.key === 'Enter' && hits[at]) pick(hits[at])
    else if (e.key === 'Escape') close()
    else return
    e.preventDefault()
  }
  return el('span', { class: 'finder' },
    el('input', { ...extra, role: 'combobox', autocomplete: 'off', 'aria-expanded': String(open), value: open ? w.finding.q : now ? [now[1], now[2]].filter(Boolean).join(' · ') : '', placeholder: now ? [now[1], now[2]].filter(Boolean).join(' · ') : t('log.choose'), onfocus: start, onclick: start, onblur: () => open && close(), oninput: (e) => { w.finding = { key, q: e.target.value, at: 0 }; draw() }, onkeydown }),
    open && el('span', { class: 'hits-list', role: 'listbox' }, hits.length ? hits.map((o, i) => el('button', { type: 'button', role: 'option', key: o[0], tabindex: '-1', 'aria-selected': String(i === at), onmousedown: (e) => { e.preventDefault(); pick(o) } }, el('span', { class: 'line' }, o[1]), el('span', { class: 'note line' }, o[2]))) : el('span', { class: 'note' }, t('jobs.no_match'))))
}

// ---------- a work log ----------
/** The example fits the sample ships: days up to today, and a reading that is not below the last one. */
async function exampleLog(w) {
  const read = await call('hours.list', { vessel: w.vessel }).catch(() => null), back = (n) => dateFmt(isoOf(new Date(day(S.today) - n * 864e5)), { month: 'numeric', day: 'numeric' })
  w.text = t('log.example_text', { first: back(2), second: back(1), third: back(0), hours: comma(read?.rows[1]?.hours ?? 8460) })
  w.dirty = true
  draw()
}
WINDOWS.log = (w) => {
  if (w.vessel === undefined) w.vessel = U.at.tab === 'vessel' ? U.at.id : S.vessels[0]?.id
  if (w.vessel === undefined) return dialog({ id: 'log', title: t('log.title'), width: 640 }, empty(t('welcome.body'), btn(t('vessel.add'), () => { closeWindow(w); openWindow({ kind: 'vessel' }) }, 'accent')))
  const on = w.rows?.filter((r) => r.on) ?? [], busy = U.busy.has('log.save')
  const read = () => readAI(w, 'read.log', { vessel: w.vessel, text: w.text }, (out) => Object.assign(w, { by: out.by, choices: out.choices, bad: null, dirty: true, rows: out.rows.map((r) => ({ ...r, on: true, done_hours: String(r.done_hours ?? '') })) }))
  const problem = (r) => (!r.on ? null : r.kind === 'done' && !r.job ? 'bad.job' : Number.isNaN(toNumber(r.done_hours)) ? 'error.number' : null)
  const save = async () => {
    w.tried = true
    if (on.some(problem)) return showBad(w)
    const out = await change('log.save', { vessel: w.vessel, rows: on.map((r) => ({ kind: r.kind, ...(r.kind === 'done' ? { job: r.job, condition: r.condition, memo: r.memo } : { component: r.component }), done_on: r.done_on, done_hours: toNumber(r.done_hours) })) }, 'log.save')
    if (!out) return
    if (out.bad) { w.bad = out.bad.map((b) => ({ ...b, row: on[b.i] })); return showBad(w) }
    w.dirty = false
    closeWindow(w)
    say(t('log.saved', { n: out.completions + out.readings }))
  }
  return dialog({ id: 'log', title: t('log.title'), width: 640, foot: w.rows?.length > 0 && [el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), btn([busy && spin(), t('log.save', { n: on.length })], save, 'accent', { id: 'log-save', disabled: busy || !on.length || !!w.reading })] },
    field(t('col.vessel'), select(w.vessel, [...(w.vessel ? [] : [['', '-']]), ...S.vessels.map((v) => [v.id, vesselName(v)])], (v) => { stopAI(w); Object.assign(w, { vessel: Number(v), rows: null }); draw() }, { id: 'log-vessel' }), { bad: !w.vessel && t('window.gone') }),
    el('textarea', { id: 'log-text', class: w.rows ? 'big less' : 'big', maxlength: 12000, value: w.text ?? '', placeholder: t('log.placeholder'), 'aria-label': t('log.label'), oninput: (e) => { w.text = e.target.value; w.dirty = !!w.text.trim(); draw() } }),
    el('div', { class: 'bar' }, el('span', { class: 'hint' }, t('ai.sent')), el('span', { class: 'gap' }), !w.reading && w.vessel && btn(t('log.example'), () => exampleLog(w), 'plain', { id: 'log-example' }), aiButton(w, t('ai.read'), read, { id: 'log-read', cls: w.rows ? '' : 'accent', disabled: !w.vessel || !w.text?.trim() })),
    w.rows && (w.rows.length ? [w.by === 'rules' && byRules(t('ai.by_rules')), w.rows.some((r) => r.on && r.check.length) && el('p', { class: 'hint' }, t('ai.check')), w.bad?.some((b) => !b.row) && el('p', { class: 'bad', role: 'alert' }, badText(w.bad.find((b) => !b.row)))] : empty(t('ai.nothing'))),
    w.rows?.map((r, i) => logRow(w, r, i, problem(r))))
}
function logRow(w, r, i, problem) {
  // What was not in the text stays yellow until the person has looked at it.
  const set = (k) => (v) => { r[k] = v; r.check = r.check.filter((x) => x !== k); w.bad = null; draw() }
  const bad = (k) => { const b = w.bad?.find((x) => x.row === r && x.field === k); return b ? badText(b) : null }
  const look = (k, wide = '') => `${wide}${r.check.includes(k) ? ' check' : ''}`.trim()
  const picked = w.choices.find((c) => c.id === r.job), rest = w.bad?.filter((b) => b.row === r && !['job', 'component', 'done_on', 'done_hours'].includes(b.field)) ?? []
  return el('article', { class: `draft${r.on ? '' : ' off'}`, key: i }, el('input', { type: 'checkbox', checked: r.on, 'aria-label': t('log.include'), onchange: (e) => { r.on = e.target.checked; draw() } }),
    el('div', { class: 'main' },
      el('p', { class: 'source' }, el('b', {}, t(r.kind === 'done' ? 'log.done' : 'log.hours_only')), r.source && el('q', { title: t('log.source') }, r.source)),
      el('div', { class: 'grid3' },
        r.kind === 'done' ? field(t('col.job'), finder(w, `job${i}`, r.job, w.choices.map((c) => [c.id, c.name, c.component_name]), set('job'), { id: `log-job-${i}`, 'aria-label': t('col.job') }), { wide: look('job', 'w3'), need: true, bad: (w.tried && problem === 'bad.job' && t(problem)) || bad('job') })
          : field(t('col.part'), finder(w, `part${i}`, r.component, (ask('hours.list', { vessel: w.vessel })?.rows ?? []).map((c) => [c.component, c.name, c.hours == null ? '' : hours(c.hours)]), set('component'), { id: `log-part-${i}`, 'aria-label': t('col.part') }), { wide: look('component', 'w3'), need: true, bad: bad('component') }),
        field(t(r.kind === 'done' ? 'complete.on' : 'hours.date'), el('input', { type: 'date', value: r.done_on ?? '', max: S.today, oninput: (e) => set('done_on')(e.target.value) }), { wide: look('done_on'), need: true, bad: bad('done_on') }),
        field(t(r.kind === 'done' ? 'complete.hours' : 'hours.value'), el('input', { inputmode: 'decimal', maxlength: 12, value: r.done_hours, oninput: (e) => set('done_hours')(e.target.value) }), { wide: look('done_hours'), need: r.kind === 'hours' || !!picked?.needs_hours, bad: problem === 'error.number' ? t(problem) : bad('done_hours'), hint: fastNote(r.kind === 'done' ? picked?.component : r.component, r.done_on, r.done_hours) }),
        r.kind === 'done' && field(t('complete.condition'), select(r.condition, [['', t('complete.same')], ...['good', 'fair', 'bad'].map((k) => [k, t(`condition.${k}`)])], set('condition')), { wide: look('condition') }),
        r.kind === 'done' && field(t('complete.memo'), el('input', { maxlength: 4000, value: r.memo ?? '', oninput: (e) => set('memo')(e.target.value) }), { wide: look('memo', 'w3') })),
      rest.map((b) => el('p', { class: 'bad', role: 'alert' }, badText(b)))))
}

// ---------- a maintenance sheet ----------
const COLUMNS = { path: 'sheet.path', job: 'sheet.job', interval: 'col.interval', rank: 'col.rank', minutes: 'change.minutes', last_on: 'sheet.last_on', description: 'def.description', code: 'col.code' }
/** `openWindow({ kind: 'sheet', to })`: `to` is a ship's id or 'fleet'. */
WINDOWS.sheet = (w) => {
  if (w.to === undefined) w.to = U.at.tab === 'vessel' ? U.at.id : U.at.tab === 'fleet' || !S.vessels.length ? 'fleet' : S.vessels[0].id
  const on = w.rows?.filter((r) => r.on) ?? [], blank = on.filter((r) => !r.name.trim() || !r.route.trim()).length, busy = U.busy.has('sheet.save')
  const read = (map) => readAI(w, 'read.sheet', { to: w.to, ...(w.file ? { file: w.file } : { text: w.text }), ...(map && { map }) }, (out) => Object.assign(w, { by: out.by, heads: out.heads, map: out.map, more: out.more, bad: null, dirty: true, rows: out.rows.map((r) => ({ ...r, on: !r.exists, route: r.path.join(' > ') })) }), () => byId('sheet-rows')?.scrollIntoView({ block: 'nearest' }))
  const take = async ([f]) => {
    if (!f || !filesFit([f])) return
    try { w.file = f.path ? { name: f.name, path: f.path } : { name: f.name, data: await base64(f) } } catch (e) { return sayError(e) }
    Object.assign(w, { rows: null, heads: null, dirty: true })
    if (w.to) read()
    else draw()
  }
  onDrop(take)
  const save = async () => {
    const out = await change('sheet.save', { to: w.to, rows: on.map(({ on: _, route, exists, check, ...r }) => ({ ...r, path: route.split('>').map((x) => x.trim()).filter(Boolean) })) }, 'sheet.save')
    if (!out) return
    if (out.bad) { w.bad = out.bad.map((b) => ({ ...b, row: on[b.i] })); return showBad(w) }
    w.dirty = false
    closeWindow(w)
    sayUndo(t('sheet.saved', { parts: out.parts, jobs: out.jobs }), async () => { if (await commit('sheet.undo', { batch: out.batch })) say(t('act.deleted')) })
  }
  const target = (v) => { stopAI(w); Object.assign(w, { to: v === 'fleet' ? v : Number(v), rows: null }); draw() }
  return dialog({ id: 'sheet', title: t('sheet.title'), width: w.rows?.length ? 1160 : 640, foot: w.rows?.length > 0 && [el('span', { class: 'note', id: 'sheet-why', role: 'status' }, !on.length ? t('sheet.need_pick') : blank > 0 && t('sheet.need_name', { n: blank })), el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), btn([busy && spin(), t('sheet.save', { n: on.length })], save, 'accent', { id: 'sheet-save', disabled: busy || !on.length || !!w.reading || blank > 0 })] },
    el('div', { class: 'grid2' }, field(t('sheet.target'), select(w.to, [...(w.to ? [] : [['', '-']]), ['fleet', t('sheet.to_fleet')], ...S.vessels.map((v) => [v.id, vesselName(v)])], target, { id: 'sheet-to' }), { bad: !w.to && t('window.gone') }),
      el('div', { class: 'field low' }, el('div', { class: 'acts' }, w.file ? [svg('file', 14), el('span', { class: 'line' }, w.file.name), icoBtn('x', t('files.delete', { name: w.file.name }), () => { stopAI(w); Object.assign(w, { file: null, rows: null, heads: null }); draw() }, { size: 13 })] : btn([svg('file', 14), t('sheet.file')], () => pickFiles(take, { accept: '.csv,.tsv,.txt,.xlsx', many: false }), '', { id: 'sheet-file' })))),
    !w.file && el('textarea', { id: 'sheet-text', class: w.rows ? 'big less' : 'big', maxlength: 12000, value: w.text ?? '', placeholder: t('sheet.placeholder'), 'aria-label': t('sheet.label'), oninput: (e) => { w.text = e.target.value; w.dirty = !!w.text.trim(); draw() } }),
    !w.file && el('p', { class: 'hint' }, t('sheet.file_hint')),
    el('div', { class: 'bar' }, el('span', { class: 'hint' }, t('ai.sent')), el('span', { class: 'gap' }), !w.reading && !w.file && btn(t('sheet.example'), () => { w.text = t('sheet.example_text'); draw() }, 'plain', { id: 'sheet-example' }), aiButton(w, t('ai.read'), () => read(), { id: 'sheet-read', cls: w.rows ? '' : 'accent', disabled: !w.to || (!w.file && !w.text?.trim()) })),
    w.heads && el('fieldset', { class: 'columns' }, el('legend', {}, t('sheet.columns')), el('p', { class: 'hint' }, t('sheet.columns_hint')),
      el('div', { class: 'grid4' }, Object.entries(COLUMNS).map(([k, label]) => field(t(label), select(w.map?.[k], [['', t('sheet.skip_column')], ...w.heads.map((x, i) => [i, x || String(i + 1)])], (v) => { w.map = { ...w.map, [k]: v === '' ? null : Number(v) }; draw() }, { id: `column-${k}` })))),
      btn(t('sheet.apply_columns'), () => read(w.map), 'small', { id: 'sheet-columns', disabled: !!w.reading || !w.to })),
    w.rows && !w.rows.length && empty(t('ai.nothing')),
    w.rows?.length > 0 && [w.by === 'rules' && !w.heads && byRules(t('ai.by_rules')), w.more > 0 && byRules(t('error.sheet_many')), w.rows.some((r) => r.on && r.check.length) && el('p', { class: 'hint' }, t('ai.check')),
      w.bad?.length > 0 && el('ul', { class: 'trouble', role: 'alert' }, w.bad.map((b) => el('li', {}, b.row && el('b', {}, `${b.row.name} `), badText(b)))), sheetTable(w)])
}
function sheetTable(w) {
  // `field-of` stays first: a cell whose first class changes is drawn anew and loses the cursor.
  const cell = (r, k, control) => el('td', { class: `field-of${r.check.includes(k) ? ' check' : ''}` }, control), missing = (r, k) => (r.on && !r[k].trim() ? 'true' : null)
  const set = (r, k, v) => { r[k] = v; r.check = r.check.filter((x) => x !== k && !(x === 'path' && k === 'route')); w.bad = null; draw() }
  const all = w.rows.every((r) => r.on || r.exists)
  return el('div', { class: 'sheet-rows', id: 'sheet-rows' }, el('table', {}, el('thead', {}, el('tr', {}, el('th', {}, el('input', { type: 'checkbox', checked: all, 'aria-label': t('jobs.pick_all'), onchange: (e) => { w.rows.forEach((r) => { r.on = e.target.checked && !r.exists }); draw() } })), ['sheet.path', 'sheet.job', 'col.interval', 'col.rank', 'col.flags', 'sheet.last_on'].map((k) => el('th', {}, t(k))))),
    el('tbody', {}, w.rows.map((r, i) => el('tr', { key: i, class: r.on ? '' : 'off' },
      el('td', {}, el('input', { type: 'checkbox', checked: r.on, 'aria-label': t('jobs.pick', { name: r.name }), onchange: (e) => { r.on = e.target.checked; draw() } })),
      cell(r, 'path', el('input', { value: r.route, maxlength: 400, title: r.route, 'aria-invalid': missing(r, 'route'), 'aria-label': t('sheet.path'), oninput: (e) => set(r, 'route', e.target.value) })),
      cell(r, 'name', [el('input', { value: r.name, maxlength: 120, title: r.name, 'aria-invalid': missing(r, 'name'), 'aria-label': t('sheet.job'), oninput: (e) => set(r, 'name', e.target.value) }), r.exists && el('span', { class: 'note' }, t('sheet.exists'))]),
      cell(r, 'intervals', cycleBox(r, (v) => set(r, 'intervals', v))),
      cell(r, 'rank', select(r.rank, [['', '-'], ...S.ranks.map((x) => [x.id, x.name])], (v) => set(r, 'rank', v ? Number(v) : null), { 'aria-label': t('col.rank') })),
      el('td', {}, el('span', { class: 'flags' }, ['critical', 'class'].map((k) => el('button', { type: 'button', class: `flag-btn${r[k] ? ' on' : ''}`, 'aria-pressed': String(!!r[k]), onclick: () => set(r, k, !r[k]) }, flagPic(k))))),
      cell(r, 'last_on', el('input', { type: 'date', max: S.today, value: r.last_on ?? '', 'aria-label': t('sheet.last_on'), oninput: (e) => set(r, 'last_on', e.target.value || null) })))))))
}
/** One simple cycle can be changed here. Others are shown as they were read and changed later in the definition. */
function cycleBox(r, set) {
  const [i] = r.intervals, plain = r.intervals.length < 2 && (!i || i.kind === 'hours' || i.kind === 'every')
  if (!plain) return el('span', { class: 'pills' }, intervalPills(r.intervals))
  const unit = !i ? '' : i.kind === 'hours' ? 'hour' : i.unit
  const make = (n, u) => (!u ? [] : u === 'hour' ? [{ kind: 'hours', n }] : [{ kind: 'every', n, unit: u, base: i?.base ?? 'done' }])
  return el('span', { class: 'cycle-box' }, i && el('input', { inputmode: 'numeric', maxlength: 6, value: String(i.n || ''), 'aria-label': t('def.cycle_n'), oninput: (e) => set(make(Math.round(toNumber(e.target.value)) || 0, unit)) }),
    select(unit, [['', t('interval.none')], ...['day', 'week', 'month', 'year', 'hour'].map((k) => [k, t(`unit.${k}`)])], (u) => set(make(i?.n || 1, u)), { 'aria-label': t('col.interval') }))
}

// ---------- the order for today ----------
PANELS.order = (p) => {
  const read = () => { p.rows = null; readAI(p, 'read.order', p.vessel ? { vessel: p.vessel } : {}, (out) => Object.assign(p, { by: out.by, rows: out.rows.map((r) => ({ ...r, on: false })) })) }
  if (!p.asked) { p.asked = true; queueMicrotask(read) }
  const known = ask('jobs.list', { tab: 'active', limit: 500 }), jobOf = (id) => known?.rows.find((j) => j.id === id) ?? ask('job.get', { id })
  const on = p.rows?.filter((r) => r.on) ?? [], busy = U.busy.has('move.ask')
  const send = async () => {
    const out = await change('move.ask', { rows: on.map((r) => ({ id: r.job, ...(r.to_on ? { on: r.to_on } : { hours: r.to_hours }), reason: t('order.reason') })) }, 'move.ask')
    if (!out) return
    p.bad = out.bad ?? null
    if (!out.bad) { on.forEach((r) => Object.assign(r, { on: false, to_on: null, to_hours: null })); say(t(out.moved?.some((m) => m.state === 'wait') ? 'move.asked' : 'move.moved')) }
    draw()
  }
  return panel({ id: 'panel-order', title: t('order.title'), foot: p.rows?.some((r) => r.to_on || r.to_hours) && btn([busy && spin(), t('order.ask', { n: on.length })], send, 'accent', { id: 'order-ask', disabled: busy || !on.length }) },
    el('div', { class: 'acts' }, select(p.vessel, [['', t('filter.vessel')], ...S.vessels.map((v) => [v.id, vesselName(v)])], (v) => { p.vessel = v ? Number(v) : null; read() }, { id: 'order-vessel', 'aria-label': t('order.pick_vessel') }), el('span', { class: 'gap' }), aiButton(p, t('order.again'), read, { id: 'order-again', cls: 'small' })),
    p.reading ? el('div', { class: 'loading', role: 'status' }, spin(), t('ai.reading')) : p.rows && (p.rows.length ? (p.by === 'rules' ? byRules(t('order.by_rules')) : el('p', { class: 'hint' }, t('order.note'))) : empty(t('order.none'))),
    p.bad?.length > 0 && el('ul', { class: 'trouble', role: 'alert' }, p.bad.map((b) => el('li', {}, el('b', {}, `${jobOf(b.id)?.name ?? ''} `), badText(b)))),
    p.rows?.length > 0 && el('ol', { class: 'order' }, p.rows.map((r, i) => {
      const j = jobOf(r.job), to = r.to_on ? date(r.to_on) : r.to_hours ? hours(r.to_hours) : null
      return j && el('li', { key: r.job }, el('span', { class: `sq ${j.band === 'red' ? 'critical' : j.band ? 'overdue' : 'zero'}` }, comma(i + 1)), el('div', { class: 'main' }, el('button', { class: 'name', type: 'button', onclick: () => openPanel({ kind: 'job', id: r.job, back: p }) }, j.name), el('p', { class: 'note' }, `${j.vessel_name} › ${j.component_name}`), el('p', {}, r.reason.startsWith('order.') ? t(r.reason) : r.reason),
        to && !r.full && el('label', { class: 'tick' }, el('input', { type: 'checkbox', checked: r.on, onchange: (e) => { r.on = e.target.checked; draw() } }), t(r.to_on ? 'order.move_to' : 'order.move_to_hours', { on: to })), r.full && el('p', { class: 'note' }, t('order.full'))),
        el('div', { class: 'end' }, el('span', { class: 'num' }, date(j.due)), dueNote(j)))
    })))
}

// ---------- a summary of the history ----------
/** `openPanel({ kind: 'summary', args: { vessel?, component?, from?, to? } })` */
PANELS.summary = (p) => {
  const read = () => readAI(p, 'read.summary', p.args ?? {}, (out) => { p.out = out })
  if (!p.asked) { p.asked = true; queueMicrotask(read) }
  const o = p.out, nth = (id) => o.refs.findIndex((r) => r.id === id) + 1, see = (id) => openWindow({ kind: 'completion', id })
  const left = o ? ['wait', 'back'].filter((k) => o.counts[k] > 0).map((k) => `${t(`completion.approval_${k}`)} ${comma(o.counts[k])}`) : []
  const copy = () => copyText([...o.lines.map((l) => l.text), ...o.worse.map((x) => `${x.name}: ${t(`condition.${x.from}`)} → ${t(`condition.${x.to}`)} (${date(x.on)})`)].join('\n'))
  return panel({ id: 'panel-summary', title: t('summary.title'), head: el('div', { class: 'job-head' }, p.back && icoBtn('left', t('nav.back'), () => { U.panel = p.back; draw() }, { size: 18 }), el('div', { class: 'main' }, el('h2', {}, t('summary.title')), p.args?.vessel && el('p', { class: 'note' }, vesselName(vesselOf(p.args.vessel))))) },
    el('div', { class: 'acts' }, o && !p.reading && (o.lines.length > 0 || o.worse.length > 0) && btn([svg('copy', 13), t('act.copy')], copy, 'small', { id: 'summary-copy' }), el('span', { class: 'gap' }), aiButton(p, t('error.retry'), read, { id: 'summary-again', cls: 'small' })),
    p.reading && el('div', { class: 'loading', role: 'status' }, spin(), t('ai.reading')),
    o && !p.reading && left.length > 0 && el('p', { class: 'hint', id: 'summary-left' }, t('summary.not_counted', { list: left.join(' · ') })),
    o && !p.reading && (o.counts.done === 0 ? empty(t('summary.none')) : [
      o.by === 'rules' && byRules(t('summary.by_rules')),
      el('dl', { class: 'totals' }, [['summary.n_done', o.counts.done], ['summary.n_late', o.counts.late], ['summary.n_worse', o.worse.length]].map(([k, n]) => el('div', {}, el('dd', { class: 'num' }, comma(n)), el('dt', {}, t(k))))),
      o.lines.length > 0 && el('ul', { class: 'said-lines' }, o.lines.map((l) => el('li', {}, el('span', {}, l.text), l.refs.map((id) => nth(id) > 0 && el('button', { class: 'ref', type: 'button', 'aria-label': t('summary.source', { n: nth(id) }), title: t('summary.source', { n: nth(id) }), onclick: () => see(id) }, comma(nth(id))))))),
      o.worse.length > 0 && section(t('summary.n_worse'), null, el('ul', { class: 'needs' }, o.worse.map((x) => el('li', {}, el('span', {}, x.name), el('span', { class: `state ${x.to}` }, `${t(`condition.${x.from}`)} → ${t(`condition.${x.to}`)}`), el('span', { class: 'note' }, date(x.on)))))),
      o.refs.length > 0 && section(t('job.history'), null, el('div', { class: 'past' }, o.refs.map((r, i) => el('button', { type: 'button', key: r.id, onclick: () => see(r.id) }, el('span', { class: 'num' }, `${i + 1}. ${date(r.done_on)}`), el('span', { class: 'main' }, el('span', { class: 'line block' }, r.name), el('span', { class: 'note line block' }, [!p.args?.vessel && r.vessel_name, r.component_name, r.memo].filter(Boolean).join(' · ')))))))]))
}

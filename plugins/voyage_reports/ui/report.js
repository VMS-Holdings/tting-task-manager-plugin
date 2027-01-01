// Writing a report. `REP` is one opening of it: what the server last said (`r`), what is typed and not saved, and what is unfolded.
const STATUS = { draft: 'pen', sent: 'ok', changed: 'redo', got: 'inbox' }
const CALC = {
  dep: ['port_hours', 'sb_hours'],
  noon: ['speed', 'rpm', 'slip', 'hours', 'engine_speed', 'engine_dist'],
  arr: ['speed', 'avg_speed', 'run_dist', 'run_hours', 'sb_hours', 'rpm', 'slip', 'engine_speed', 'zone'],
}
const CALC_UNIT = { speed: 'kn', avg_speed: 'kn', engine_speed: 'kn', slip: '%', run_dist: 'nm', engine_dist: 'nm' }
const LENGTHS = ['hours', 'run_hours', 'sb_hours', 'port_hours', 'zone']

/** A report that was left with values that were not taken. The way back to it brings them along. */
let LEFT = null
const newRep = (args, r) => ({ args, r, kind: r.kind, typed: new Map(), errors: {}, clash: {}, sides: {}, open: {}, why: {}, saves: 0, line: Promise.resolve(), at: null, looking: null, tried: false, low: false, group: 'head', adding: [], remark: null, reading: null })

SCREENS.report = {
  async load(args) {
    const s = REP?.args === args ? REP : null
    const saves = s?.saves
    const [spec, r] = await Promise.all([SPEC ?? call('fields'), args.id ? call('report.open', { id: args.id }) : s?.r ?? call('report.new', { ship: args.ship, kind: args.kind })])
    SPEC = spec
    return { r, saves }
  },
  draw({ r, saves }, args) {
    if (REP?.args !== args) {
      REP = newRep(args, r)
      if (LEFT && LEFT.args.ship === args.ship && LEFT.kind === r.kind && LEFT.r.id === r.id) for (const k of ['typed', 'errors', 'clash', 'sides']) REP[k] = LEFT[k]
      LEFT = null
    }
    // What a save has answered since is newer than this.
    else if (REP.saves === saves && !REP.saving) {
      if (REP.r.edits !== r.edits) forgetWhy(REP)
      REP.r = r
    }
    return [h('div', { class: 'rep', id: 'rep', ondragover: dragOver, ondragleave: dragOut, ondrop: dropped },
      bar(), strips(), h('div', { class: 'body' }, toc(), h('div', { class: 'sheet', id: 'sheet', onscroll: spy }, h('div', {}, SPEC.groups.map(group))), checksPane()), lowLine())]
  },
  leave() {
    const s = REP
    if (!s) return
    clearTimeout(s.timer)
    for (const key of [...s.typed.keys()]) settle(key)
    stopJobs(s)
    closePorts()
    closePane()
    const left = flush(s)
    REP = null
    // It stays on the screen until the next one is read, and must not answer any more.
    const old = byId('rep')
    for (const type of ['click', 'input', 'change', 'keydown', 'focus', 'blur', 'focusout', 'scroll', 'dragover', 'dragleave', 'drop']) old?.addEventListener(type, (e) => e.stopPropagation(), true)
    left.then(() => { sayLeft(s); if (s.saves) refresh() })
  },
  keys(e, args) {
    if (e.key === 'Escape') { e.preventDefault(); if (PANE) closePane(); else go(`ship/${args.ship}`) }
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); send() }
  },
}
document.addEventListener('visibilitychange', () => { if (document.hidden && REP) { for (const key of [...REP.typed.keys()]) settle(key); flush(REP) } })

// ---------- saving ----------
/** Tells of the values that were not taken after the person has left, and leads back to them. */
function sayLeft(s) {
  const keys = [...s.typed.keys()].filter((key) => key in s.errors || key in s.clash)
  if (!keys.length || s.failed || s.r.deleted) return
  s.typed = new Map(keys.map((key) => [key, s.typed.get(key)]))
  const back = () => { LEFT = s; go(`ship/${s.args.ship}/report/${s.r.id ?? `new-${s.kind}`}`) }
  say(t('report.left', { fields: keys.map((key) => labelOf(key, s.kind)).join(', ') }), { error: true, ms: 15000, act: [t('report.left_go'), back] })
}
/** One request at a time, in order. */
const inLine = (s, job) => (s.line = s.line.catch(() => {}).then(job))
/** Sends what is ready. `create`: the report has to exist afterwards, also when nothing is typed. */
function flush(s, create = false) { return inLine(s, () => sendReady(s, create)) }
async function sendReady(s, create) {
  s.failed = null
  for (;;) {
    const keys = [...s.typed].filter(([, e]) => e.ready).map(([key]) => key)
    if (s.r.deleted || !(keys.length || (create && !s.r.id))) return
    // The way of reading a field needs the report it is in, also after the person has left it.
    const here = REP
    REP = s
    const changes = keys.map((key) => {
      const e = s.typed.get(key)
      Object.assign(e, { sent: valueOf(key, e), ready: false })
      return { key, from: fieldOf(key).type === 'port' ? portOnly(e.base) : e.base, to: e.sent }
    })
    REP = here
    s.saving = true
    paint()
    try {
      const { report, errors, conflicts } = await call('report.save', { id: s.r.id, ship: s.args.ship, kind: s.kind, changes })
      const now = REP
      REP = s
      took(s, keys, report, errors, conflicts)
      REP = now
    } catch (err) {
      for (const key of keys) { const e = s.typed.get(key); if (e) Object.assign(e, { sent: undefined, ready: true }) }
      s.failed = err
      if (/error\.(gone|received)/.test(err?.message) && s.r.id) await call('report.open', { id: s.r.id }).then((r) => { s.r = r }, () => { s.gone = true })
      if (REP !== s && !s.gone) say(t('report.not_saved'), { error: true, ms: 15000, act: [t('c.try_again'), () => flush(s).then(refresh)] })
      return
    } finally { s.saving = false; paint() }
  }
}
function took(s, keys, report, errors, conflicts) {
  const isNew = !s.r.id
  s.r = report
  s.saves++
  forgetWhy(s)
  for (const key of keys) {
    const e = s.typed.get(key)
    if (!e) continue
    const { sent } = e
    e.sent = undefined
    const still = same(key, valueOf(key, e) ?? '', sent)
    if (errors[key]) { if (still) { s.errors[key] = errors[key]; e.refused = JSON.stringify(sent) } }
    else if (key in conflicts) s.clash[key] = conflicts[key]
    else {
      e.base = saved(key)
      delete s.sides[key]
      // What the person is in the middle of stays as they typed it.
      if (still && s.at !== key && !(fieldOf(key).type === 'anchorages' && e.value.some((x) => 'downDay' in x && !anchorHas(x)))) s.typed.delete(key)
    }
  }
  // Nothing but refused values makes no report.
  if (!isNew || !report.id) return
  s.args.id = report.id
  if (NOW.args !== s.args) return
  NOW.path = `ship/${s.args.ship}/report/${report.id}`
  markPlace(NOW.path, true)
}
/** Puts values in at once, such as a correction or what was read from a text, and offers the way back. */
async function fill(rows, said = null) {
  const s = REP
  await flush(s)
  if (REP !== s) return 0
  const back = rows.map(({ key }) => ({ key, to: saved(key) }))
  for (const { key, to } of rows) {
    delete s.errors[key]
    delete s.clash[key]
    s.typed.set(key, { base: saved(key), value: to, ready: !same(key, to, saved(key)) })
    if (!s.typed.get(key).ready) s.typed.delete(key)
  }
  await flush(s)
  if (REP !== s) return 0
  const n = s.failed ? 0 : rows.filter(({ key }) => !(key in s.errors) && !(key in s.clash)).length
  paintNow()
  for (const { key } of rows) flash(key)
  if (said !== false && n) say(said ?? t('read.saved', { n }), { act: [t('c.undo'), () => { if (REP === s) fill(back, false) }], ms: 10000 })
  return n
}

// ---------- drawing again ----------
/** A press that is still down, or a character in the making, would be lost with the element under it. */
const HAND = { down: false }
addEventListener('pointerdown', () => { HAND.down = true }, true)
for (const up of ['pointerup', 'pointercancel', 'dragend', 'blur']) addEventListener(up, (e) => { if (up !== 'blur' || e.target === window) HAND.down = false }, true)
let painting = false
async function paint() {
  if (painting) return
  painting = true
  do { await new Promise((r) => setTimeout(r)); await TYPED.composing } while (HAND.down)
  painting = false
  paintNow()
}
const looks = (el) => el.outerHTML + [...el.querySelectorAll('input, select, textarea')].map((x) => x.type === 'checkbox' ? x.checked : x.value).join('\n')
/** Draws the parts that have changed. The others keep their elements. */
function paintNow() {
  if (!REP || !byId('rep')) return
  const parts = [bar, strips, toc, checksPane, lowLine, ...SPEC.groups.map((g) => () => group(g))].map((make) => make()).filter((el) => looks(el) !== looks(byId(el.id)))
  if (parts.length) drawAround(() => { for (const el of parts) byId(el.id).replaceWith(el) })
}
function flash(key) {
  const el = inputOf(key)?.closest('.in, .three, .check')
  if (!el) return
  el.classList.add('flash')
  setTimeout(() => el.classList.remove('flash'), 250)
}
/** Shows the field, wherever it is folded away. */
function goTo(key, g = key && groupOf(key)) {
  const f = key && fieldOf(key)
  if (g) Object.assign(REP, { group: g, open: { ...REP.open, [g]: true } })
  paintNow()
  const el = f && (inputOf(key) ?? inputOf(key.split('.')[0]))
  const to = el ?? byId(`g-${g}`)
  if (!to) return
  skip = performance.now() + 300
  to.scrollIntoView({ block: el ? 'center' : 'start' })
  const inside = to.matches('input, select, textarea') ? to : to.querySelector('[aria-checked=true], input:not([type=hidden]), select, textarea, button')
  inside?.focus({ preventScroll: true })
  if (el) flash(key)
}
const groupOf = (key) => fieldOf(key)?.group ?? REP.r.checks.find((c) => c.key === key)?.group ?? 'head'

// ---------- the bar ----------
function savedLine() {
  const { r, saving, failed, typed } = REP
  if (failed && !r.deleted) return h('span', { class: 'saved stop', role: 'alert' }, t('report.not_saved'), btn(t('c.try_again'), () => flush(REP), { cls: 'mini' }))
  const waits = saving || [...typed.values()].some((e) => e.ready)
  return h('span', { class: 'saved', id: 'saved' }, waits ? t('report.saving') : r.saved_at ? t('report.saved', { time: clockOf(r.saved_at) }) : r.editable ? t('report.new') : '')
}
function bar() {
  const { r, kind, args } = REP
  const free = r.editable && !r.deleted
  const wide = (icon, text, act, props) => btn(h('span', { class: 'word' }, text), act, { icon, 'aria-label': text, title: text, ...props })
  return h('div', { class: 'bar', id: 'rep-bar' },
    icoBtn('back', t('c.back'), () => go(`ship/${args.ship}`), { id: 'back' }),
    h('h1', {}, svg(kind), t(`report_of.${kind}`)),
    h('span', { class: 'num', title: r.id ? r.number : null }, r.ship.name, r.id && h('span', { class: 'no' }, ` · ${shortNo(r.number)}`)),
    r.id && h('span', { class: `st ${r.status}`, title: t(`status_long.${r.status}`) }, svg(STATUS[r.status], 14), t(`status.${r.status}`)),
    h('span', { class: 'gap' }), savedLine(),
    free && wide('text', t('report.fill'), openRead, { id: 'fill' }),
    wide('out', t('report.export'), async () => { const s = REP; await flush(s, r.editable); if (REP === s && s.r.id) openExport({ what: 'reports', ids: [s.r.id], ship: args.ship, first: s.r.voyage }) }, { id: 'export' }),
    free && btn(t('report.send'), send, { icon: 'send', cls: 'main', id: 'send' }))
}
/** What there is to say about the whole report. */
function strips() {
  const { r } = REP
  return h('div', { id: 'rep-top' },
    r.deleted && h('div', { class: 'strip-line look' }, svg('trash'), h('span', {}, t('report.deleted')), btn(t('c.restore'), restore, { cls: 'mini' })),
    r.status === 'got' && h('div', { class: 'strip-line' }, svg('inbox'), h('span', {}, t('report.read_only', { when: r.received_at ? dayOf(r.received_at) : '' }))),
    readingLine())
}
async function restore() {
  const s = REP
  try {
    await call('report.restore', { ids: [s.r.id] })
    s.r = await call('report.open', { id: s.r.id })
    s.saves++
    s.failed = null
    if (REP === s) for (const key of [...s.typed.keys()]) settle(key)
    paint()
    await flush(s)
  } catch (e) { sayError(e) }
}

// ---------- the groups on the left ----------
const openChecks = (level) => REP.r.checks.filter((c) => c.level === level && !c.accepted)
function toc() {
  const { r } = REP
  return h('nav', { class: 'toc', id: 'toc' }, SPEC.groups.filter((g) => groupHas(g)).map((g) => {
    const missing = r.missing.filter((key) => groupOf(key) === g).length
    const count = (level) => openChecks(level).filter((c) => (c.group ?? groupOf(c.key)) === g).length
    const [stops, eyes] = [count('stop') + Object.keys(REP.errors).filter((key) => groupOf(key) === g).length, count('look')]
    const signs = [stops && ['stop', stops, t('report.stops')], eyes && ['look', eyes, t('report.looks')], missing && r.editable && [REP.tried ? 'stop' : 'todo', missing, t('check.missing_n', { n: missing })]].filter(Boolean)
    return h('button', { type: 'button', 'data-id': g, 'aria-current': REP.group === g, onclick: () => { REP.group = g; skip = performance.now() + 300; byId(`g-${g}`).scrollIntoView({ block: 'start' }); mark() } }, h('span', {}, t(`group.${g}`)),
      signs.length > 0 && h('span', { class: 'signs' }, signs.map(([cls, n, name]) => h('span', { class: `cnt ${cls}`, title: name, role: 'img', 'aria-label': `${name} ${n}` }, n))))
  }))
}
let skip = 0
let readAt = 0
/** The group that is being read. After a press on a name it is that one, also when the end of the sheet keeps it from the top. */
function spy() {
  const sheet = byId('sheet')
  if (!REP || !sheet || performance.now() < skip || Math.abs(sheet.scrollTop - readAt) < 4) { readAt = sheet?.scrollTop ?? 0; return }
  readAt = sheet.scrollTop
  const all = [...sheet.querySelectorAll('.g:not([hidden])')]
  const end = sheet.scrollTop + sheet.clientHeight >= sheet.scrollHeight - 2
  const at = end && sheet.scrollTop > 0 ? all.at(-1) : all.filter((g) => g.offsetTop - sheet.offsetTop <= sheet.scrollTop + 80).at(-1) ?? all[0]
  if (at) REP.group = at.id.slice(2)
  mark()
}
function mark() {
  const nav = byId('toc')
  for (const b of nav.children) b.setAttribute('aria-current', b.dataset.id === REP.group)
  const now = nav.querySelector('[aria-current=true]')
  if (now && nav.scrollWidth > nav.clientWidth) nav.scrollLeft = now.offsetLeft - nav.offsetLeft - 40
}

// ---------- the groups ----------
const inPort = () => REP.kind === 'noon' && known('place') === 'port'
const shows = (f) => f.on.includes(REP.kind) && (REP.kind !== 'noon' || f.place === 'both' || f.place === (inPort() ? 'port' : 'sea'))
/** A position is asked for at sea. In port it is one of the things that can be added. */
const folds = (f) => f.fold_on.includes(REP.kind) || (inPort() && f.need === 'sea')
const PART_OF = { eta_offset: 'eta', cargo_unit: 'cargo' }
const fieldsOf = (g) => SPEC.fields.filter((f) => f.group === g && shows(f) && !PART_OF[f.key])
const groupHas = (g) => g === 'fuel' || g === 'end' || fieldsOf(g).length > 0
const SPECIAL = { times: stem, run: runCells, fuel: fuelTable, anchor: () => anchorages(fieldOf('anchorages')), end: endCells }
function group(g) {
  if (!groupHas(g)) return h('section', { class: 'g', id: `g-${g}`, hidden: true })
  const all = fieldsOf(g)
  const [extra, plain] = [all.filter(folds), all.filter((f) => !folds(f))]
  const used = extra.some((f) => !isEmpty(known(f.key)) || REP.typed.has(f.key) || notes(f.key).lines.length)
  const open = used || !!REP.open[g]
  const { r } = REP
  // A group that only has more to add has its button beside its name.
  const unfold = extra.length > 0 && !used && (r.editable || open) && h('button', { type: 'button', class: 'unfold', 'aria-expanded': open, onclick: () => { REP.open[g] = !open; paint() } }, svg('down', 14), t('report.more_fields'))
  const bare = !plain.length && (!SPECIAL[g] || g === 'run')
  const right = bare ? unfold : g === 'fuel' ? h('span', { class: 'right' }, t('report.fuel_title'), r.last && [' · ', h('button', { type: 'button', class: 'link', onclick: () => go(`ship/${REP.args.ship}/report/${r.last.id}`) }, t('report.last_at', { when: whenShort(r.last.when) }))])
    : g === 'run' && all.some((f) => f.key === 'manual') ? h('label', { class: 'right check' }, h('input', { type: 'checkbox', id: idOf('manual'), 'data-key': 'manual', disabled: !canEdit('manual'), checked: known('manual') === 'yes', onchange: (e) => { edit('manual', { text: e.target.checked ? 'yes' : '' }, true); paint() } }), labelOf('manual')) : null
  const body = SPECIAL[g] ? SPECIAL[g](plain) : plain.length > 0 && h('div', { class: `cells ${g === 'ports' ? `of-${REP.kind}` : ''}`.trim() }, plain.map(cell))
  return h('section', { class: 'g', id: `g-${g}`, 'aria-labelledby': `h-${g}` }, h('h2', {}, h('span', { id: `h-${g}` }, t(`group.${g}`)), right), body,
    !bare && unfold,
    open && extra.length > 0 && h('div', { class: 'cells more-cells' }, extra.map(cell)))
}

const lasts = (min) => {
  const unit = (n, u) => new Intl.NumberFormat(lang, { style: 'unit', unit: u, unitDisplay: 'short' }).format(n)
  const [hours, rest] = [Math.trunc(min / 60), Math.abs(min % 60)]
  return [hours && unit(hours, 'hour'), (rest || !hours) && unit(hours ? rest : min, 'minute')].filter(Boolean).join(' ')
}
/** The times in the order they happen, on one line from top to bottom. */
function stem(all) {
  const { r } = REP
  return h('div', { class: 'stem' }, all.map((f) => {
    const { key } = f
    const locked = r.locked.includes(key)
    const value = locked ? r.dep_values[key] ?? saved(key) : null
    const gap = r.gaps[key]
    return h('div', { class: `t ${isEmpty(locked ? value : known(key)) ? '' : 'on'}`.trim() },
      h('label', { for: idOf(key) }, labelOf(key), needed(f) && canEdit(key) && ' *', isAuto(key) && h('i', {}, t('c.auto')), locked && h('small', {}, t('report.from_dep'))),
      locked ? [value.slice(0, 10), value.slice(11)].map((x, i) => h('div', { class: `in locked ${i ? 'clock' : 'day'}` }, h('input', { id: i ? idOf(key) : `${idOf(key)}-day`, 'data-key': i ? key : null, type: 'text', readOnly: true, value: x, 'aria-label': `${labelOf(key)} ${t(i ? 'report.time' : 'report.date')}` }))) : moment(key),
      h('em', { title: gap == null ? null : t('report.since', { gap: lasts(gap) }) }, gap == null ? '' : lasts(gap)), message(key))
  }))
}

const calcText = (key) => {
  const v = REP.r.calc[key]
  return v == null ? t('c.none') : key === 'zone' ? v : LENGTHS.includes(key) ? span(v) : num(v)
}
const whyNot = (key) => { const k = REP.r.calc.why?.[key]; return k ? (typeof raw(k) === 'string' ? t(k) : k) : null }
/** Speed, revolutions and slip are worked out. With 「manual」 the person's own stand in their place, and the others beside them. */
function runCells(plain) {
  const own = { own_speed: 'speed', own_rpm: 'rpm', own_slip: 'slip' }
  const manual = known('manual') === 'yes'
  const cells = plain.filter((f) => f.key !== 'manual').map((f) => {
    const calc = own[f.key]
    if (!calc) return cell(f)
    const reason = whyNot(calc)
    if (manual) return cellOf(f, box(f.key, 'num', typedInput(f.key), unitOf(f) && h('u', {}, unitOf(f))), { under: REP.r.calc[calc] != null && h('p', {}, t('report.expect', { n: calcText(calc) })) })
    return cellOf(f, h('div', { class: 'in num calc' }, h('input', { id: idOf(f.key), type: 'text', readOnly: true, tabindex: '-1', value: calcText(calc) }), unitOf(f) && h('u', {}, unitOf(f))), { under: reason && h('p', {}, reason) })
  })
  return cells.length > 0 && h('div', { class: 'cells' }, cells)
}

// ---------- fuel ----------
function fuelTable() {
  const { r, kind } = REP
  const parts = SPEC.fuel_parts[kind].filter((p) => !(inPort() && p.endsWith('_me')))
  const stages = ['port', 'sea', 'sb'].filter((s) => parts.some((p) => p.startsWith(`${s}_`)))
  const makers = ['me', 'ge', 'bl'].filter((m) => parts.some((p) => p.endsWith(`_${m}`)))
  const two = stages.length > 1
  const keyOf = (fuel, part) => `fuel.${fuel}.${part}`
  const entry = (fuel, part) => h('td', {}, box(keyOf(fuel, part), 'num', typedInput(keyOf(fuel, part), { 'aria-label': labelOf(keyOf(fuel, part)), 'data-col': part.split('_').at(-1), onkeydown: upDown })), part === 'rob' && expected(fuel))
  const sum = (fuel, stage) => h('td', { class: 'sum' }, r.sums[fuel]?.[stage] == null ? '' : num(r.sums[fuel][stage]))
  const lead = (fuel, rows) => [h('th', { class: 'name', scope: 'row', rowspan: rows }, fuel), h('td', { class: 'o', rowspan: rows }, r.last ? num(r.last.rob?.[fuel]) : t('c.none'))]
  const uses = (fuel, stage) => makers.map((m) => parts.includes(`${stage}_${m}`) ? entry(fuel, `${stage}_${m}`) : h('td'))
  const stageName = (s) => h('th', { class: 'stage', scope: 'row' }, t(`fuel.${s}`))
  const rows = r.ship.fuels.map((fuel) => two
    ? [h('tr', { class: 'first' }, lead(fuel, 2), entry(fuel, 'in'), stageName(stages[0]), uses(fuel, stages[0]), sum(fuel, stages[0]), h('td')),
      h('tr', { class: 'second' }, h('td'), stageName(stages[1]), uses(fuel, stages[1]), sum(fuel, stages[1]), entry(fuel, 'rob'))]
    : h('tr', {}, lead(fuel, 1), entry(fuel, 'in'), uses(fuel, stages[0]), sum(fuel, stages[0]), entry(fuel, 'rob')))
  const wrong = r.ship.fuels.flatMap((fuel) => SPEC.fuel_parts[kind].map((p) => keyOf(fuel, p))).filter((key) => key in REP.errors || key in REP.clash || (REP.tried && r.missing.includes(key)))
  const reasons = [...new Set(r.ship.fuels.map((f) => r.expect[f]?.why).filter(Boolean))].map((why) => {
    const only = r.ship.fuels.filter((f) => r.expect[f]?.why === why)
    return h('p', { class: 'reason' }, only.length < r.ship.fuels.length && `${only.join(', ')}: `, typeof raw(why) === 'string' ? t(why) : why)
  })
  return [h('div', { class: 'fuel-box', id: 'fuel-box' }, h('table', { class: ['fuel', two && 'two', r.ship.fuels.some((f) => f.length > 5) && 'long-names'].filter(Boolean).join(' ') },
    h('colgroup', {}, ['name', 'last', 'in', two && 'stage', ...makers, 'sum', 'rob'].filter(Boolean).map((c) => h('col', { class: `c-${c}` }))),
    h('thead', {}, h('tr', {}, h('td'), h('th', { scope: 'col' }, t('fuel.last')), h('th', { scope: 'col' }, t('fuel.in')), two && h('td'), makers.map((m) => h('th', { scope: 'col' }, t(`fuel.${m}`))), h('th', { scope: 'col' }, t('fuel.sum')), h('th', { scope: 'col' }, `${t('fuel.rob')} *`))),
    h('tbody', {}, rows))),
  wrong.map((key) => message(key, labelOf(key))), reasons,
  r.checks.filter((c) => c.key?.startsWith('fuel.') && !c.accepted).map(fuelCheck)]
}
/** What should be left, from the report before. An empty field takes it with one press. */
function expected(fuel) {
  const key = `fuel.${fuel}.rob`
  const { value, auto } = REP.r.expect[fuel] ?? {}
  if (value == null) return null
  const now = known(key)
  if (isEmpty(now)) return canEdit(key) ? h('button', { type: 'button', class: 'hint', onclick: () => fill([{ key, to: auto ?? value }]) }, t('report.expect', { n: num(value) })) : null
  return Number(now) === Number(value) || notes(key).lines.length ? null : h('p', { class: 'hint-text' }, t('report.expect', { n: num(value) }))
}
function fuelCheck(c) {
  const fuel = c.key.slice(5, c.key.lastIndexOf('.'))
  const want = REP.r.expect[fuel]?.value
  return h('div', { class: `why ${c.level}`, id: `m-${idOf(c.key)}` }, h('div', { class: 'what' }, h('b', {}, c.text), c.more && h('p', {}, c.more), want != null && c.level === 'stop' && !c.fixes.some((x) => x.key === c.key) && h('p', {}, t('report.expect', { n: num(want) }))), checkActs(c), whyList(c))
}
/** Up and down stay in the column. */
function upDown(e) {
  const by = { ArrowUp: -1, ArrowDown: 1 }[e.key]
  if (!by) return onward(e)
  e.preventDefault()
  const all = [...byId('fuel-box').querySelectorAll(`[data-col="${e.target.dataset.col}"]`)]
  const to = all[all.indexOf(e.target) + by]
  to?.focus()
  to?.select()
}

// ---------- the end ----------
function endCells(plain) {
  const of = (key) => plain.find((f) => f.key === key)
  const names = plain.filter((f) => f.type !== 'long')
  const later = of('log_remarks')
  return [longCell(of('remarks')), remarkHelp(), later && (known('last_port') === 'yes' || !isEmpty(known('log_remarks'))) && longCell(later), attachments(), h('div', { class: 'cells' }, names.map(cell)), sentList()]
}
const linesOf = (text) => Math.min(12, Math.max(3, text.split('\n').reduce((n, l) => n + 1 + Math.floor(l.length / 90), 0)))
function longCell(f) {
  const { text } = shown(f.key)
  return cellOf(f, box(f.key, 'long', h('textarea', { ...common(f.key), rows: linesOf(text), maxlength: f.max_len, value: text, oninput: (e) => { e.target.rows = linesOf(e.target.value); if (e.target.value !== shown(f.key).text) edit(f.key, { text: e.target.value }) } })), { wide: 'full' })
}
/** A few words of the person and the numbers of the report become sentences. They go in only when the person takes them. */
function remarkHelp() {
  if (!canEdit('remarks')) return null
  const m = REP.remark ?? {}
  if (m.job) return h('div', { class: 'help' }, wait(t('report.remark_making'), () => { call('job.cancel', { job: m.job }).catch(() => {}); REP.remark = { hint: m.hint }; paint() }))
  if (m.text) return h('div', { class: 'proposal' }, h('p', { class: 'proposal-text' }, m.text), h('div', { class: 'row' }, m.by === 'rules' && h('small', {}, t('report.remark_rules')), h('span', { class: 'gap' }), btn(t('c.close'), () => { REP.remark = null; paint() }, { cls: 'bare small' }), btn(t('report.remark_use'), async () => { const text = m.text; REP.remark = null; const now = known('remarks').trim(); await fill([{ key: 'remarks', to: now ? `${now}\n${text}` : text }]) }, { icon: 'ok', cls: 'small', id: 'remark-use' })))
  return h('div', { class: 'help' }, h('div', { class: 'in' }, h('input', { type: 'text', id: 'remark-hint', 'aria-label': t('report.remark_hint'), placeholder: t('report.remark_hint'), maxlength: 300, value: m.hint ?? '', oninput: (e) => { REP.remark = { hint: e.target.value } }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && !e.metaKey && !e.ctrlKey) { e.preventDefault(); makeRemark() } } })),
    btn(t('report.remark_make'), makeRemark, { icon: 'pen', id: 'remark-make' }), h('small', {}, t('report.ai_note')))
}
async function makeRemark() {
  const s = REP
  const hint = s.remark?.hint ?? ''
  const job = newJob()
  s.remark = { hint, job }
  paint()
  try {
    await flush(s, true)
    if (s.failed) throw s.failed
    const out = await call('remark', { id: s.r.id, hint, job })
    if (s.remark?.job === job) s.remark = { hint, ...out }
  } catch (e) {
    if (s.remark?.job !== job) return
    s.remark = { hint }
    if (REP === s) sayError(e)
  }
  paint()
}
function sentList() {
  const { sent } = REP.r
  return sent.length > 0 && h('ul', { class: 'sent-log' }, sent.slice(-5).reverse().map((x) => h('li', {}, svg('ok', 14), t('report.sent_at', { when: dayOf(x.at) }))))
}

// ---------- files ----------
const FILE_TYPES = 'image/png,image/jpeg,application/pdf'
const isFile = (f) => FILE_TYPES.split(',').includes(f.type) || /\.(png|jpe?g|pdf)$/i.test(f.name)
const sizeText = (n) => new Intl.NumberFormat(lang, { style: 'unit', unit: n < 1e6 ? 'kilobyte' : 'megabyte', maximumFractionDigits: n < 1e6 ? 0 : 1 }).format(n < 1e6 ? Math.max(1, n / 1000) : n / 1e6).replace('kB', 'KB')
function attachments() {
  const { r, adding } = REP
  const free = r.editable && !r.deleted
  if (!free && !r.files.length) return null
  const pick = h('input', { type: 'file', hidden: true, multiple: true, accept: FILE_TYPES, 'aria-label': t('report.attach'), onchange: (e) => { addFiles([...e.target.files]); e.target.value = '' } })
  return h('div', { class: 'files', id: 'files' },
    r.files.map((f) => h('div', { class: 'file' }, h('button', { type: 'button', class: 'open', 'aria-label': t('report.open_file', { name: f.name }), onclick: () => showFile(f) }, svg('clip', 14), h('span', {}, f.name), h('small', {}, sizeText(f.size))), free && icoBtn('x', t('report.remove_file', { name: f.name }), () => dropFile(f)))),
    adding.map((name) => h('div', { class: 'file' }, h('span', { class: 'open' }, spin(), h('span', {}, name)))),
    free && r.files.length + adding.length < 10 && h('div', { class: 'attach' }, pick, btn(t('report.attach'), () => pick.click(), { icon: 'clip', id: 'attach' }), h('small', {}, t('report.attach_hint'))))
}
async function addFiles(all) {
  const s = REP
  if (!s || !s.r.editable || s.r.deleted || !all.length) return
  if (s.r.files.length + s.adding.length + all.length > 10) return sayError(new Error('error.attach_many'))
  if (!all.every(isFile)) return sayError(new Error('error.file_kind'))
  for (const file of all) keepAttached(file.name, () => upload(file, 5 * 1024 * 1024, 'error.attach_big'))
}
/** `send` gives the token of the file. */
async function keepAttached(name, send) {
  const s = REP
  if (!s?.r.editable || s.r.deleted) return
  s.adding.push(name)
  paint()
  try {
    await flush(s, true)
    if (s.failed) throw s.failed
    const token = await send()
    await inLine(s, async () => { s.r = await call('file.add', { report: s.r.id, token }); s.saves++ })
  } catch (e) { sayError(e) }
  s.adding.splice(s.adding.indexOf(name), 1)
  paint()
}
async function dropFile(f) {
  const s = REP
  if (!(await confirmAsk(t('report.remove_file', { name: f.name }), '', t('c.remove'), true))) return
  try { await inLine(s, async () => { s.r = await call('file.remove', { report: s.r.id, file: f.id }); s.saves++ }) } catch (e) { sayError(e) }
  paint()
}
async function showFile(f) {
  try {
    const { name, mime, data } = await call('file.open', { id: f.id })
    openPane({ name, mime, url: URL.createObjectURL(new Blob([Uint8Array.from(atob(data), (c) => c.charCodeAt(0))], { type: mime })) })
  } catch (e) { sayError(e) }
}
const hasFiles = (e) => [...(e.dataTransfer?.types ?? [])].includes('Files')
function dragOver(e) {
  if (!hasFiles(e) || !REP?.r.editable) return
  e.preventDefault()
  byId('files')?.classList.add('over')
}
const dragOut = (e) => { if (!byId('rep')?.contains(e.relatedTarget)) byId('files')?.classList.remove('over') }
function dropped(e) {
  if (!hasFiles(e)) return
  e.preventDefault()
  byId('files')?.classList.remove('over')
  addFiles([...e.dataTransfer.files])
}
SCREENS.report.files = (m) => { for (const f of m.items) keepAttached(f.name, () => takeDropped(f, 5 * 1024 * 1024, 'error.attach_big')) }
// A file let go beside a field would open in place of the plugin.
for (const kind of ['dragover', 'drop']) addEventListener(kind, (e) => { if (REP && hasFiles(e)) e.preventDefault() })

/** A small window over the report, so a picture can be read while its values are typed. */
let PANE = null
function closePane() {
  if (!PANE) return
  URL.revokeObjectURL(PANE.url)
  PANE.el.remove()
  PANE = null
}
function openPane({ name, mime, url }) {
  closePane()
  let size = 100
  const picture = mime === 'application/pdf' ? h('iframe', { src: url, title: name }) : h('img', { src: url, alt: name })
  const zoom = (by) => { size = Math.min(400, Math.max(50, size + by)); picture.style.width = `${size}%` }
  const el = h('section', { class: 'pane', id: 'pane', 'aria-label': name }, h('header', { onpointerdown: (e) => {
    if (e.target.closest('button')) return
    const box = el.getBoundingClientRect()
    const [dx, dy] = [e.clientX - box.left, e.clientY - box.top]
    const move = (m) => Object.assign(el.style, { left: `${Math.max(0, Math.min(innerWidth - 80, m.clientX - dx))}px`, top: `${Math.max(0, Math.min(innerHeight - 40, m.clientY - dy))}px`, right: 'auto', bottom: 'auto' })
    const end = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', end) }
    addEventListener('pointermove', move)
    addEventListener('pointerup', end)
  } }, h('b', {}, name), mime !== 'application/pdf' && [h('button', { type: 'button', class: 'icon', 'aria-label': t('voyage.zoom_out'), title: t('voyage.zoom_out'), onclick: () => zoom(-25) }, '−'), h('button', { type: 'button', class: 'icon', 'aria-label': t('voyage.zoom_in'), title: t('voyage.zoom_in'), onclick: () => zoom(25) }, '+')], icoBtn('x', t('c.close'), closePane)),
  h('div', { class: 'pane-in', tabindex: '0' }, picture))
  PANE = { el, url }
  document.body.append(el)
}

// ---------- checks ----------
async function accept(c, on) {
  const s = REP
  try {
    // A new report has checks before anything is typed, and is kept only now.
    await flush(s, true)
    if (s.failed) throw s.failed
    if (s.r.checks.some((x) => x.id === c.id)) await inLine(s, async () => { s.r = await call('report.accept', { id: s.r.id, check: c.id, on }); s.saves++ })
  } catch (e) { sayError(e) }
  paint()
}
/** The ways out of a check: its corrections, 「that is right」, and looking for the reason. */
function checkActs(c) {
  if (!REP.r.editable || REP.r.deleted) return null
  const looking = REP.why[c.id]
  const acts = [
    c.fixes.map((x) => btn(`${x.key === c.key ? '' : `${labelOf(x.key)}: `}${t('report.fix_to', { value: pretty(x.key, x.to) })}`, () => fill([x]), { cls: 'small fix' })),
    c.level === 'look' && btn(t('report.right'), () => accept(c, true), { cls: 'small' }),
    c.why && !looking && btn(t('report.why'), () => findWhy(c), { cls: 'small bare', title: t('report.ai_note') }),
  ].flat().filter(Boolean)
  return acts.length > 0 && h('div', { class: 'ways' }, acts)
}
function whyList(c) {
  const w = REP.why[c.id]
  if (!w) return null
  if (w.job) return wait(t('report.looking'), () => { call('job.cancel', { job: w.job }).catch(() => {}); delete REP.why[c.id]; paint() })
  if (!w.rows.length) return h('p', { class: 'whys' }, t('report.no_why'))
  return h('ul', { class: 'whys' }, w.rows.map((x) => h('li', {}, h('span', {}, h('b', {}, x.label), ` ${x.why}`), x.to != null && btn(t('report.fix_to', { value: pretty(x.key, x.to) }), () => fill([x]), { cls: 'small' }))))
}
/** The reasons were found in the numbers of before. A question that waits for its save stays. */
function forgetWhy(s) {
  for (const [id, w] of Object.entries(s.why)) {
    if (w.job && !w.asked) continue
    if (w.job) call('job.cancel', { job: w.job }).catch(() => {})
    delete s.why[id]
  }
}
async function findWhy(c) {
  const s = REP
  const job = newJob()
  s.why[c.id] = { job }
  paint()
  try {
    await flush(s, true)
    if (s.failed) throw s.failed
    if (s.why[c.id]?.job !== job) return
    if (!s.r.checks.some((x) => x.id === c.id)) { delete s.why[c.id]; return paint() }
    s.why[c.id].asked = true
    const { rows } = await call('why', { id: s.r.id, check: c.id, job })
    if (s.why[c.id]?.job === job) s.why[c.id] = { rows }
  } catch (e) {
    if (s.why[c.id]?.job !== job) return
    delete s.why[c.id]
    if (REP === s) sayError(e)
  }
  paint()
}
function stopJobs(s) {
  for (const job of [s.remark?.job, s.reading?.job, ...Object.values(s.why).map((w) => w.job)]) if (job) call('job.cancel', { job }).catch(() => {})
}
function checksPane() {
  const { r } = REP
  const [stops, eyes] = [openChecks('stop'), openChecks('look')]
  const done = r.checks.filter((c) => c.accepted)
  const line = (c) => h('div', { class: 'check-line' }, h('button', { type: 'button', class: `point ${c.level}`, onclick: () => goTo(c.key, c.group) }, svg(c.level), h('span', {}, c.text, c.more && h('small', {}, c.more))), !c.key?.startsWith('fuel.') && [checkActs(c), whyList(c)], c.key?.startsWith('fuel.') && c.level === 'look' && checkActs({ ...c, fixes: [], why: false }))
  const missing = r.editable ? r.missing : []
  const calc = CALC[REP.kind].filter((k) => r.calc[k] != null || whyNot(k))
  return h('aside', { class: 'side', id: 'checks', 'aria-label': t('report.looks'), 'data-open': REP.low ? 'true' : null },
    stops.length > 0 && h('section', {}, h('h2', {}, t('report.stops'), h('b', {}, stops.length)), stops.map(line)),
    missing.length > 0 && h('section', { class: REP.tried ? 'stop' : '' }, h('h2', {}, t('check.missing_n', { n: missing.length })), h('div', { class: 'todo' }, missing.map((key) => h('button', { type: 'button', onclick: () => goTo(key) }, labelOf(key))))),
    eyes.length > 0 && h('section', {}, h('h2', {}, t('report.looks'), h('b', {}, eyes.length)), eyes.map(line)),
    !stops.length && !eyes.length && !missing.length && h('p', { class: 'fine' }, svg('ok'), t('report.fine')),
    calc.length > 0 && h('section', {}, h('h2', {}, t('report.calc')), h('dl', {}, calc.map((k, i) => [h('dt', {}, t(`calc.${k}`)), h('dd', { class: !i && k === 'speed' ? 'big' : null }, calcText(k), r.calc[k] != null && CALC_UNIT[k] && h('u', {}, ` ${t(`unit.${CALC_UNIT[k]}`)}`)), whyNot(k) && r.calc[k] == null && h('dd', { class: 'reason' }, whyNot(k))]))),
    done.length > 0 && h('section', {}, done.map((c) => h('div', { class: 'accepted' }, svg('ok', 14), h('span', {}, c.text), r.editable && btn(t('report.again'), () => accept(c, false), { cls: 'mini' })))))
}
/** In a narrow window the pane on the right is one line at the bottom, and opens from there. */
function lowLine() {
  const { r } = REP
  const [stops, eyes, missing] = [openChecks('stop').length, openChecks('look').length, r.editable ? r.missing.length : 0]
  return h('button', { type: 'button', class: 'low', id: 'low', 'aria-expanded': REP.low, 'aria-controls': 'checks', onclick: () => { REP.low = !REP.low; paint() } },
    stops > 0 && h('span', { class: 'stop' }, svg('stop'), `${t('report.stops')} ${stops}`), eyes > 0 && h('span', { class: 'look' }, svg('look'), `${t('report.looks')} ${eyes}`), missing > 0 && h('span', { class: REP.tried ? 'stop' : '' }, t('check.missing_n', { n: missing })),
    !stops && !eyes && !missing && h('span', {}, svg('ok'), t('report.fine')), h('span', { class: 'gap' }), r.calc.speed != null && h('span', { class: 'sum-up' }, `${t('calc.speed')} `, h('b', {}, num(r.calc.speed)), ` ${t('unit.kn')}`), svg('down'))
}

// ---------- sending ----------
/** Where the fields stand on the sheet, to find the first one that keeps the report from going out. */
function inOrder(keys) {
  const all = SPEC.fields.filter((f) => f.on.includes(REP.kind)).map((f) => f.key)
  const at = (key) => SPEC.groups.indexOf(groupOf(key)) * 1000 + (key.startsWith('fuel.') ? REP.r.ship.fuels.findIndex((f) => key.startsWith(`fuel.${f}.`)) * 20 + SPEC.fuel_parts[REP.kind].indexOf(key.split('.').at(-1)) : all.indexOf(key))
  return keys.sort((a, b) => at(a) - at(b))
}
async function send() {
  const s = REP
  if (!s || DLG || !s.r.editable || s.r.deleted) return
  s.tried = true
  for (const key of [...s.typed.keys()]) settle(key)
  await flush(s)
  if (REP !== s) return
  if (s.failed) { paint(); return sayError(s.failed) }
  const stops = openChecks('stop')
  const keys = inOrder([...Object.keys(s.errors), ...Object.keys(s.clash), ...s.r.missing, ...stops.filter((c) => c.key).map((c) => c.key)])
  if (!keys.length && !stops.length) return openSend({ ids: [s.r.id], ship: s.args.ship, kind: s.kind })
  s.low = true
  goTo(keys[0] ?? null, keys[0] ? undefined : stops[0].group)
  const first = byId('checks').querySelector('.point, .todo button')
  first?.classList.add('flash')
  setTimeout(() => first?.classList.remove('flash'), 250)
}

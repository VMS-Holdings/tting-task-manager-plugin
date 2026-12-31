// What goes onto the disclosure site, in its four steps and in the order of its fields.
const NEEDED = new Set(['name', 'founded', 'trade_kind', 'trade_type', 'bizno', 'permit', 'address', 'phone'])
const TARGETS = ['low_income', 'senior', 'disabled', 'youth', 'defector', 'single_parent', 'long_jobless', 'homeless', 'breadwinner', 'foreign_worker', 'bullied', 'career_break', 'marriage_migrant', 'minor', 'other']
/** The site asks for these two as a profit or a loss with an amount that has no sign. */
const UNSIGNED = new Set(['gross', 'pretax'])
/** The site uses them for its sums and does not keep them. */
const NOT_KEPT = new Set(['gross', 'sga', 'pretax', 'tax'])

// ---------- the four rounds ----------
function rounds() {
  return h('nav', { class: 'rounds', 'aria-label': t('ui.items.steps') }, F.steps.map((s) => {
    const on = s.step === U.step, part = s.need ? Math.min(1, s.filled / s.need) : 0, r = 47
    const ring = h('span', { class: 'ring', 'aria-hidden': 'true' })
    if (s.need) ring.innerHTML = `<svg viewBox="0 0 100 100"><circle cx="50" cy="50" r="${r}" class="ring-bed"/><circle cx="50" cy="50" r="${r}" class="ring-part" stroke-dasharray="${(2 * Math.PI * r * part).toFixed(1)} 999" transform="rotate(-90 50 50)"/></svg>`
    return h('button', { type: 'button', id: `step-${s.step}`, class: `round pale-${s.step}`, 'aria-current': on ? 'step' : null, onclick: () => goTo(`items/${s.step}`) },
      h('span', { class: 'disc' }, ring, h('b', { class: 'num' }, s.step), h('i', {}), h('span', { class: 'round-name' }, t(`ui.items.step${s.step}`))),
      h('span', { class: 'round-count num' }, t('ui.items.filled', { n: s.filled, need: s.need })))
  }))
}
function missingList() {
  const { missing } = F.steps.find((s) => s.step === U.step)
  if (!missing.length || F.locked) return null
  const to = (m) => {
    if (m.what === 'item' && isUndecided(F.items[m.key] ?? {})) return goTo(`compare/${m.key}`)
    const el = m.what === 'item' ? document.querySelector(`[id^="v-${m.key.replaceAll('.', '_')}-"]:not(select)`) : m.what === 'text' ? document.querySelector(`#t-${m.key}, [data-text="${m.key}"] input, [data-text="${m.key}"] select`) : byId({ officers: 'officer-add', staff: 'v-staff_total-only', meeting: 'activity-add-general' }[m.what])
    el?.scrollIntoView({ block: 'center' })
    el?.focus({ preventScroll: true })
  }
  return h('div', { class: 'missing-list' }, h('h3', {}, svg('empty', 15), t('ui.items.missing', { n: missing.length })), h('div', {}, missing.slice(0, 6).map((m) => btn(needName(m), () => to(m), 'small'))), missing.length > 6 && h('span', { class: 'sub' }, t('ui.items.more', { n: missing.length - 6 })))
}

// ---------- tables of names and values ----------
/** `{ label, need, value, long, fixed, says }`. Short ones stand two in a line; one that would stand alone takes the whole line. */
function form(rows, id = null) {
  const out = []
  let left = null
  for (const r of rows.filter(Boolean)) {
    if (r.long) { if (left) left.long = true; left = null } else left = left ? null : r
    out.push(r)
  }
  if (left) left.long = true
  return h('div', { class: 'form', id }, out.map((r) => [
    h('div', { class: `fl${r.long ? ' long' : ''}` }, h('span', {}, r.label, r.need && need()), r.fixed && tag(t('ui.fixed')), r.says && h('small', {}, r.says)),
    h('div', { class: `fv${r.long ? ' long' : ''}`, 'data-text': r.key ?? null }, r.value)]))
}
const need = () => h('span', { class: 'need' }, h('span', { 'aria-hidden': 'true' }, '*'), h('span', { class: 'away' }, t('ui.required')))
const isFixed = (key) => F.fixed.includes(key)
const saveText = async (key, change, ver) => { const now = F.texts[key]; const r = await store('text.put', (v) => ({ id: F.id, key, value: now?.value ?? '', doc: now?.doc ?? '', spot: now?.spot ?? '', ...change, ver: v }), { ver, mine: change.value ?? '' }); if (r?.ver === null) forget(`t-${key}`); return r }
const setText = (key, value) => act(`text ${key} ${value}`, async () => { const at = latest(`t-${key}`, F.texts[key]?.ver ?? 0); const r = await saveText(key, { value }, at); saved(`t-${key}`, at, verOf(r)) })
/** Where a text was found. Pressing it opens the two fields. */
function textSource(key) {
  const x = F.texts[key]
  if (!x?.value) return null
  if (U.source !== key || F.locked) return F.locked ? h('span', { class: 'src plain' }, sourceOf(x) || t('ui.compare.no_spot')) : h('button', { type: 'button', class: 'src', 'aria-label': t('ui.items.source_of', { what: t(`text.${key}`), now: sourceOf(x) || t('ui.compare.no_spot') }), onclick: () => { U.source = key; redraw(); byId(`t-${key}-doc`)?.focus() } }, sourceOf(x) || t('ui.compare.no_spot'))
  const part = (p) => field({ id: `t-${key}-${p}`, value: x[p], ver: x.ver, scope: `t-${key}`, max: 80, ph: t(`ui.compare.${p}`), label: `${t(`text.${key}`)}, ${t(`ui.compare.${p}`)}`, save: (v, ver) => saveText(key, { [p]: v }, ver) })
  return h('span', { class: 'src-fields' }, part('doc'), part('spot'), icoBtn('check', t('ui.fold'), () => { U.source = null; redraw() }))
}
function textRow(key, { long = false, kind = 'text', area = 0, max = 200, extra = null, clean = (v) => v, says = null, needed = NEEDED.has(key), count = false } = {}) {
  const x = F.texts[key], label = t(`text.${key}`)
  return {
    key, label, long: long || area > 0, need: needed, fixed: isFixed(`text.${key}`), says,
    value: [h('div', { class: 'fv-line' }, F.locked ? h('span', { class: 'fixed-text' }, kind === 'date' ? dated(x?.value) : x?.value || t('ui.empty_value')) : field({ id: `t-${key}`, label, value: x?.value ?? '', ver: x?.ver ?? 0, kind, area, max, need: needed, count, save: (v, ver) => saveText(key, { value: clean(v) }, ver) }), x?.value ? copyBtn(x.value, label) : null), extra, textSource(key)],
  }
}
/** Several words of a fixed list, kept as one text with commas. */
function wordsRow(key, words, name, more = null) {
  const x = F.texts[key], on = new Set((x?.value ?? '').split(',').filter(Boolean))
  const names = () => words.filter((w) => on.has(w)).map(name).join(', ')
  return {
    key, label: t(`text.${key}`), long: true, fixed: isFixed(`text.${key}`),
    value: [F.locked ? h('div', { class: 'fv-line' }, h('span', { class: 'fixed-text' }, names() || t('ui.empty_value'))) : h('div', { class: 'words' }, words.map((w) => check(`${key}-${w}`, name(w), on.has(w), (v) => { if (v) on.add(w); else on.delete(w); setText(key, words.filter((k) => on.has(k)).join(',')) })), on.size > 0 && copyBtn(names(), t(`text.${key}`))), more],
  }
}

/** Rows with a number of several sources: what is written on the site, the field of the chosen source, and its place in the paper. */
function valueTable(keys, side, { formula = {}, notes = {} } = {}) {
  return keys.filter((k) => F.items[k]).map((key) => {
    const it = F.items[key], at = it.allowed.includes(side) ? side : it.allowed[0], x = it.sides[at], name = itemName(key)
    const loss = UNSIGNED.has(key) && it.use < 0
    return h('div', { class: `vt-row${it.calc ? ' calc' : ''}`, 'data-id': key },
      h('div', { class: 'fl' }, h('span', {}, name, it.need && need()), it.fixed && tag(t('ui.fixed')), notes[key] && h('small', {}, notes[key]), NOT_KEPT.has(key) && h('small', {}, t('ui.items.not_kept'))),
      h('div', { class: 'vt-use' }, it.use != null ? [UNSIGNED.has(key) && tag(t(loss ? 'sheet.loss' : 'sheet.profit'), loss ? 'orange' : ''), h('b', { class: 'num' }, UNSIGNED.has(key) ? comma(Math.abs(it.use)) : amount(it.use)), copyBtn(String(UNSIGNED.has(key) ? Math.abs(it.use) : it.use), name)]
        : isUndecided(it) || isWaiting(it) ? btn([svg(isWaiting(it) ? 'follow' : 'diff', 14), t('ui.items.to_decide')], () => goTo(`compare/${isWaiting(it) ? it.waits[0] : key}`), 'link orange') : h('span', { class: 'sub' }, t('ui.empty_value'))),
      h('div', { class: 'vt-field' }, it.calc && formula[key] ? h('span', { class: 'sub' }, formula[key]) : F.locked ? h('span', { class: 'num' }, x ? amount(x.value) : '') : valueField(key, at, { need: it.need, ph: key === 'cogs' || key === 'dividend' ? t('ui.items.zero') : null })),
      h('div', { class: 'vt-src' }, x && x.ver != null ? h('button', { type: 'button', class: 'src', title: x.around || null, onclick: () => goTo(`compare/${key}`) }, sourceOf(x) || t('ui.compare.no_spot')) : null),
      offersOf(key).map((o) => offerLine(o, key)))
  })
}
const tableHead = (id, sides, side, title) => h('div', { class: 'vt-head' }, h('h2', {}, title), h('span', {}, t('ui.compare.use')), sides.length > 1 && !F.locked ? segments(t('ui.items.edit_side'), sides.map((s) => [s, t(`side.${s}`), { id: `${id}-${s}` }]), side, (s) => { U.side[id] = s; redraw() }) : h('span', {}, t(`side.${side}`)), h('span', {}, t('ui.compare.spot')))

// ---------- what other plugins say ----------
const offersOf = (key) => (F.locked ? [] : (U.offers?.id === F.id ? U.offers.list : F.offers)?.filter((o) => o.item === key) ?? [])
function offerLine(o, key) {
  const it = F.items[key], side = it?.allowed.includes('book') ? 'book' : it?.allowed.at(-1) ?? 'only'
  if (it?.sides[side]?.value === o.value) return null
  return h('div', { class: 'offer' }, h('span', {}, t(`ui.offer.${key === 'staff_total' ? 'staff' : key === 'sales' ? 'sales' : 'any'}`, { from: o.plugin_name, n: comma(o.value), date: o.day ? dated(o.day) : '' }), o.more ? ` ${typeof o.more === 'number' ? t('ui.offer.more', { n: o.more }) : o.more}` : ''),
    btn(t('ui.offer.use'), () => act(`offer ${key}`, () => store('value.put', (ver) => ({ id: F.id, rows: [{ item: key, side, value: o.value, unit: 1, doc: o.plugin_name, spot: o.day ? dated(o.day) : '', by: 'plugin', ver }] }), { ver: it?.sides[side]?.ver ?? 0, mine: comma(o.value), now: (x) => amount(x.value) })), 'small'))
}

// ---------- rows that come and go ----------
/** `cols`: `[key, label, options of the field]`. The last line is the one being written, once it was asked for. */
function rowsTable({ id, method, rows, cols, name, blank, limit = Infinity, shape, more = null }) {
  const draft = U.drafts[id]
  const put = (row, change, ver) => { const { ver: _, ...now } = rows().find((x) => x.id === row.id) ?? row; return store(`${method}.put`, (v, anew) => ({ id: F.id, row: { ...now, ...change, id: anew ? null : row.id, ver: v } }), { ver, mine: String(Object.values(change)[0] ?? ''), now: (x) => name(x) }) }
  const cell = (row, [key, label, o = {}]) => {
    const at = `${id}-${row.id ?? 'new'}-${key}`, scope = `${id}-${row.id}`
    const save = (v) => (row.id ? act(`${at} ${v}`, async () => { const from = latest(scope, row.ver); saved(scope, from, verOf(await put(row, { [key]: v }, from))) }) : (draft[key] = v))
    if (F.locked) return h('span', {}, o.options ? o.options.find(([v]) => v === row[key])?.[1] : o.mark ? (row[key] ? label : '') : o.kind === 'date' ? dated(row[key]) : row[key])
    if (o.options) return select({ id: at, value: row[key], label, options: o.options, onchange: save })
    if (o.mark) return check(at, label, row[key], save)
    if (!row.id) return draftField({ id: at, label, value: row[key], ...o }, key, draft)
    return field({ id: at, label, value: row[key], ver: row.ver, scope, ...o, save: (v, ver) => put(row, { [key]: v }, ver) })
  }
  const add = () => act(`${id}.add`, async () => { await call(`${method}.put`, { id: F.id, row: draft }); delete U.drafts[id] })
  const all = rows()
  return h('div', { class: `rows ${shape}`, id: `${id}-rows` },
    all.length || draft ? h('div', { class: 'rows-head' }, cols.map(([, label, o = {}]) => h('span', {}, o.mark ? '' : label)), h('span', {})) : h('p', { class: 'sub' }, blank),
    [...all, ...(draft ? [draft] : [])].map((row) => h('div', { class: 'rows-line', 'data-id': row.id ? `${id}-${row.id}` : `${id}-new` }, cols.map((c) => cell(row, c)),
      F.locked ? null : row.id ? icoBtn('trash', t('ui.delete_what', { what: name(row) }), () => removeRow(method, row.id, name(row))) : h('span', { class: 'rows-new' }, btn(t('ui.add'), add, 'small fill', { id: `${id}-save` }), icoBtn('x', t('ui.cancel'), () => { delete U.drafts[id]; redraw() })))),
    !F.locked && h('div', { class: 'row-actions' }, !draft && all.length < limit && btn([svg('plus', 15), t('ui.add')], () => { U.drafts[id] = { ...BLANK[id] }; redraw(); byId(`${id}-rows`)?.querySelector('[data-id$="-new"] input, [data-id$="-new"] select')?.focus() }, 'small', { id: `${id}-add` }), more))
}
const BLANK = { history: { kind: 'history', day: '', body: '' }, community: { kind: 'community', day: '', body: '' }, oversight: { kind: 'oversight', day: '', body: '' }, officer: { post: 'director', name: '', career: '', employee: false } }
const recordTable = (kind, max, limit, area, more) => rowsTable({
  id: kind, more, method: 'record', limit, blank: t(`ui.items.no_${kind}`), shape: 'two', rows: () => F.records.filter((r) => r.kind === kind), name: (r) => (r.day ? dated(r.day) : t(`record.${kind}`)),
  cols: [['day', t('ui.meeting.day'), { kind: 'date' }], ['body', t('ui.items.body'), { max, area }]],
})
const recordRow = (kind, max, limit, area = 0) => ({ label: t(`record.${kind}`), long: true, fixed: isFixed(`record.${kind}`), value: recordTable(kind, max, limit, area) })

// ---------- step 1 ----------
function stepOne() {
  const tx = F.texts, side = U.side.members ?? 'approved'
  const sides = F.items.members_total?.allowed.filter((s) => s !== 'only') ?? []
  const none = tx.bizno?.value === 'none'
  const bizno = none ? { key: 'bizno', label: t('text.bizno'), need: true, fixed: isFixed('text.bizno'), value: h('div', { class: 'fv-line' }, h('span', { class: 'fixed-text' }, t('text.none')), copyBtn(t('text.none'), t('text.bizno'))) } : textRow('bizno', { max: 14, clean: (v) => v.replace(/[\s-]/g, '') })
  if (!F.locked) {
    const tick = check('bizno-none', t('text.none'), none, (on) => setText('bizno', on ? 'none' : ''))
    bizno.value = none ? h('div', { class: 'fv-line' }, tick, copyBtn(t('text.none'), t('text.bizno'))) : [bizno.value, tick]
  }
  const board = (F.can_no_board || F.no_board) && check('no-board', t('ui.items.no_board'), F.no_board, (on) => act('no_board', () => store('filing.edit', (ver) => ({ id: F.id, ver, no_board: on }), { ver: F.ver, now: () => '' })), { disabled: F.locked })
  const posts = ['chair', 'director', 'auditor'].map((p) => [p, postName(p)])
  const members = ['members_producer', 'members_consumer', 'members_staff', 'members_volunteer', 'members_backer', 'members_total', 'members_all']
  return [
    form([
      { label: t('sheet.year'), value: h('div', { class: 'fv-line' }, h('span', { class: 'fixed-text num' }, String(F.year)), copyBtn(String(F.year), t('sheet.year'))) },
      { label: t('sheet.period'), value: h('div', { class: 'fv-line' }, h('span', { class: 'fixed-text num' }, `${dated(F.start)} – ${dated(F.end)}`), copyBtn(`${F.start} ~ ${F.end}`, t('sheet.period'))) },
      textRow('name', { max: 100 }), textRow('founded', { kind: 'date' }), textRow('trade_kind'), textRow('trade_type'), textRow('permit'), bizno,
      wordsRow('targets', TARGETS, (w) => t(`target.${w}`), (tx.targets?.value ?? '').split(',').includes('other') && h('div', {}, textRow('targets_other').value)),
      textRow('address', { long: true }), textRow('branch1'), textRow('branch2'), textRow('phone', { max: 40 }), textRow('web'),
      textRow('purpose', { area: 2, max: 1000 }), wordsRow('organs', ['general', 'delegates', 'board'], (w) => t(`organ.${w}`), board),
      recordRow('history', 200, 5),
      { label: t('ui.items.officers'), need: true, long: true, fixed: isFixed('officer'), value: rowsTable({ id: 'officer', method: 'officer', blank: t('ui.items.no_officers'), shape: 'four', rows: () => F.officers, name: (o) => (o.name ? `${postName(o.post)} ${o.name}` : postName(o.post)), cols: [['post', t('ui.items.post'), { options: posts }], ['name', t('ui.items.name'), { max: 60 }], ['career', t('ui.items.career'), { max: 200 }], ['employee', t('ui.items.employee'), { mark: true }]] }) },
    ], 'form-basics'),
    h('section', { class: 'vt', id: 'members' }, tableHead('members', sides, side, t('ui.items.members')), valueTable(members, side, { formula: { members_total: t('ui.formula.members_total') } }),
      F.inner.filter((x) => x.item.startsWith('members')).map((x) => h('p', { class: 'note warn' }, svg('diff', 15), h('span', {}, t('ui.compare.inner', { side: t(`side.${x.side}`), what: itemName(x.item), printed: amount(x.printed), sum: amount(x.sum), diff: comma(Math.abs(x.diff)) }))))),
    staffTable(),
    F.items.dividend && h('section', { class: 'vt' }, tableHead('dividend', ['approved', 'book'], U.side.dividend ?? 'approved', t('item.dividend')), valueTable(['dividend'], U.side.dividend ?? 'approved')),
  ]
}
/** Every employee counted three times: each pair has to come to the same number. */
function staffTable() {
  const pairs = [['staff_male', 'staff_female', 'staff_sex'], ['staff_regular', 'staff_temp', 'staff_contract'], ['staff_vulnerable', 'staff_other', 'staff_group']]
  const value = (k) => F.items[k]?.sides.only?.value ?? null
  const cell = (k) => h('div', { class: 'staff-cell', 'data-id': k }, h('span', {}, itemName(k), need()), F.locked ? h('span', { class: 'num' }, value(k) == null ? '' : amount(value(k))) : valueField(k, 'only', { need: true }))
  if (!F.items.staff_total) return null
  return h('section', { class: 'staff', id: 'staff' }, h('h2', {}, t('ui.items.staff'), h('span', { class: 'sub' }, t('ui.items.staff_who'))),
    h('div', { class: 'staff-total' }, cell('staff_total'), offersOf('staff_total').map((o) => offerLine(o, 'staff_total'))),
    h('div', { class: 'staff-pairs' }, pairs.map(([a, b, sum]) => {
      const wrong = F.inner.find((x) => x.item === sum), both = value(a) != null && value(b) != null
      return h('div', { class: `staff-pair${wrong ? ' wrong' : ''}` }, cell(a), cell(b), h('div', { class: 'staff-sum' }, h('span', {}, t(`item.${sum}`)), both ? h('b', { class: 'num' }, svg(wrong ? 'diff' : 'check', 14), comma(value(a) + value(b))) : h('span', { class: 'sub' }, t('ui.count.write'))), wrong && h('p', { class: 'warnish' }, t('ui.items.staff_off', { n: comma(Math.abs(wrong.diff)) })))
    })))
}

// ---------- step 2 ----------
function stepTwo() {
  const side = U.side.money ?? 'approved'
  const formula = Object.fromEntries(['assets', 'gross', 'operating', 'pretax', 'net', 'retained'].map((k) => [k, t(`ui.formula.${k}`)]))
  const part = (name, keys, first, notes) => h('section', { class: 'vt' }, first ? tableHead('money', ['approved', 'book'], side, t(`ui.items.${name}`)) : h('div', { class: 'vt-head' }, h('h2', {}, t(`ui.items.${name}`))), valueTable(keys, side, { formula, notes }))
  return [
    part('balance', ['assets', 'debt', 'equity', 'capital', 'reserve'], true, { equity: t('ui.items.equity_note') }),
    part('income', ['sales', 'gross', 'sga', 'operating', 'nonop_income', 'pretax', 'tax', 'net'], false),
    part('disposal', ['reserve_put'], false), reserveStrip(),
    part('off_site', ['cogs', 'nonop_cost', 'carried', 'retained'], false),
  ]
}

// ---------- step 3 ----------
function stepThree() {
  const mine = (kind) => F.meetings.filter((m) => m.side === 'activity' && m.kind === kind)
  const on = (kind) => U.kinds[kind] ?? (kind === 'general' || mine(kind).length > 0)
  return [
    h('div', { class: 'words kinds', role: 'group', 'aria-label': t('ui.items.activity') }, MEETING_KINDS.map((k) => check(`kind-${k}`, t(`meeting.${k}`), on(k), (v) => { U.kinds[k] = v; redraw() }))),
    MEETING_KINDS.filter(on).map((kind) => h('section', { class: 'meet', 'data-kind': kind }, h('header', {}, h('h2', {}, t(`meeting.${kind}`), kind === 'general' && need()), isFixed(`meeting.${kind}`) && tag(t('ui.fixed')), h('span', { class: 'gap' }), !F.locked && btn([svg('plus', 15), t('ui.add')], () => startMeeting('activity', kind), 'small', { id: `activity-add-${kind}` })),
      mine(kind).length ? h('div', { class: 'meet-head' }, ['day', 'place', 'total', 'present', 'decided', 'note'].map((k) => h('span', { class: `mc-${k}` }, t(k === 'total' ? `ui.meeting.total_${kind}` : `ui.meeting.${k}`)))) : !U.meeting?.draft && h('p', { class: 'nothing' }, t('ui.meeting.none')),
      mine(kind).map(meetingLine),
      U.meeting?.draft && U.meeting.kind === kind && U.meeting.side === 'activity' && meetingForm(null, U.meeting.draft))),
    h('p', { class: 'approvals' }, ['plan', 'closing'].map((k) => h('span', { class: F.approvals[k] ? 'ok' : 'warnish' }, svg(F.approvals[k] ? 'check' : 'empty', 15), t(`ui.meeting.${k}_ok`), need()))),
  ]
}
function meetingLine(m) {
  const open = isOpen(m)
  const note = hasNote(m.kind) ? (m.note ? t(`note.${m.note}`) : '') : m.note
  const line = [h('span', { class: 'mc-day num' }, `${dated(m.day)} ${m.time}`), h('span', { class: 'mc-place' }, m.place), h('span', { class: 'mc-total num' }, m.total == null ? '' : comma(m.total)), h('span', { class: 'mc-present num' }, m.present == null ? '' : comma(m.present)), h('span', { class: 'mc-decided' }, m.decided), h('span', { class: 'mc-note' }, note, m.plan_ok && tag(t('ui.meeting.plan_short'), 'teal'), m.closing_ok && tag(t('ui.meeting.closing_short'), 'teal'), m.outside && tag(t('ui.meeting.outside'), 'orange'))]
  return h('div', { class: `meet-item${open ? ' is-open' : ''}`, 'data-id': `meeting-${m.id}` },
    h('div', { class: 'meet-bar' }, F.locked ? h('div', { class: 'meet-line' }, line) : h('button', { type: 'button', class: 'meet-line', 'aria-expanded': open, onclick: () => { U.meeting = open ? null : { id: m.id }; redraw() } }, line), copyBtn([`${m.day} ${m.time}`.trim(), m.place, m.total, m.present, m.decided, note].filter((x) => x != null && x !== '').join('\t'), meetingTitle(m))),
    open && !F.locked && meetingForm(m))
}

// ---------- the page ----------
function drawItems() {
  const steps = [stepOne, stepTwo, stepThree, stepFour]
  prepareSheet()
  return [
    F.locked && h('p', { class: 'strip' }, svg('lock', 16), h('span', {}, t('ui.items.locked')), goBtn(t('ui.files.revise'), 'files', 'small')),
    h('div', { class: 'rounds-row' }, rounds(), missingList()),
    h('div', { class: 'step', 'data-step': U.step }, steps[U.step - 1]()),
    h('div', { class: 'step-foot' }, btn([svg('copy', 15), t('ui.items.copy_all')], copyStep, '', { id: 'copy-all' }), h('span', { class: 'gap' }), btn(t('ui.items.prev'), () => goTo(`items/${U.step - 1}`), '', { id: 'prev', disabled: U.step === 1 }), btn(U.step === 4 ? t('ui.tab.files') : t('ui.items.next'), () => goTo(U.step === 4 ? 'files' : `items/${U.step + 1}`), '', { id: 'next' })),
  ]
}
/** The text of the step is fetched before it is asked for: a copy has to happen within the press. */
const sheet = { key: '', text: null }
async function prepareSheet() {
  const key = `${F.id}/${S.rev}/${U.step}`
  if (sheet.key === key) return
  Object.assign(sheet, { key, text: null })
  try { const r = await call('sheet', { id: F.id, step: U.step }); if (sheet.key === key) sheet.text = r.text } catch (e) { if (sheet.key === key) sheet.key = ''; console.warn(e) }
}
async function copyStep() {
  const name = t(`ui.items.step${U.step}`)
  if (sheet.text !== null) return copyText(sheet.text, name)
  try { await copyText((await call('sheet', { id: F.id, step: U.step })).text, name) } catch (e) { sayError(e) }
}

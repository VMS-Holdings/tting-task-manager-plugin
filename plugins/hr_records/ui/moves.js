// Moves that were saved: their rows (also in a person's history), changing and canceling one, and the tab that lists them.
/** The move being changed: `{ m, at, v, touched, problems, effect }`. One at a time. */
let E = null

// ---------- one row ----------
/** `date`: the row begins with its day. `batch`: says which announcement it came with. */
function moveRow(m, { batch = false, pick = null } = {}) {
  const canEdit = m.id && m.state !== 'canceled', open = E?.m.id === m.id && m.id
  const bad = canEdit && Bad.get(m.id)
  return h('li', { class: 'move' + (m.state === 'canceled' ? ' off' : '') + (open ? ' open' : ''), 'data-move': m.id ?? undefined },
    h('div', { class: 'mhead' }, pick, h('b', { class: 'num' }, dayText(m.date)), kindTag(m.kind), !batch && h('button', { type: 'button', class: 'name strong', onclick: () => openPerson(m.person) }, m.name),
      m.state !== 'done' && stateTag(m.state), !m.id && tag(t('state.auto')), m.edited && tag(t('state.edited')), labelTags(m.labels)),
    h('div', { class: 'mbody' }, moveWords(m),
      m.kind === 'leave' && m.until && h('p', { class: 'sub num' }, `${t('field.until')} ${dayText(m.until)}`),
      m.reason && h('p', { class: 'sub' }, `${t('field.reason')} ${m.reason}`),
      m.body && h('p', { class: 'sub' }, m.body),
      batch && m.batch_title && h('p', { class: 'sub' }, m.batch_title),
      m.quote && h('p', { class: 'quote' }, h('span', { class: 'dim' }, t('draft.source')), ' ', h('q', {}, m.quote))),
    bad && reasons(bad),
    open ? editForm() : canEdit && h('div', { class: 'links' }, link(t('common.edit'), () => startEdit(m), { 'data-edit': m.id }), link(t('moves.cancel'), () => cancelMoves({ ids: [m.id] }, m), { 'data-cancel': m.id })))
}

// ---------- changing one ----------
async function startEdit(m, scroll = false) {
  if (E && !await mayLeave()) return
  E = { m, at: null, v: { date: m.date, until: m.until ?? '', leave: m.leave ?? 'other', reason: m.reason ?? '', title: m.title ?? '', body: m.body ?? '', labels: (m.labels ?? []).join(', ') }, attrs: { ...m.set }, problems: [], effect: null }
  Bad.delete(m.id)
  paint('panel', 'view')
  if (m.kind === 'change') {
    await guard(async () => {
      const { people: [p] } = await call('person.at', { ids: [m.person], date: m.date })
      if (E?.m === m) { E.at = p.attrs; paint('panel', 'view') }
    })
  }
  whenDrawn(() => { byId('edit-date')?.focus({ preventScroll: true }); byId('edit-form')?.scrollIntoView({ block: scroll ? 'center' : 'nearest' }) })
}
function stopEdit() {
  const id = E.m.id
  E = null
  paint('panel', 'view')
  whenDrawn(() => document.querySelector(`[data-edit="${id}"]`)?.focus({ preventScroll: true }))
}
const wasText = (f) => E.m.diffs?.find((d) => d.f === f)?.from
function editForm() {
  const { m, v } = E, live = (k, props = {}, tagName) => liveBox({ id: 'edit-' + k, maxlength: LIMITS[k], ...props }, v[k], (x) => { v[k] = x; tryEdit() }, tagName)
  const attrs = m.kind === 'hire' || (m.kind === 'change' && E.at)
  const e = E.effect
  return h('form', { id: 'edit-form', class: 'editform', novalidate: true, onsubmit: (ev) => { ev.preventDefault(); saveEdit() } }, h('div', { class: 'fields' },
    field(t(m.kind === 'hire' ? 'field.joined' : m.kind === 'exit' ? 'field.exit' : m.kind === 'return' ? 'field.back' : 'field.date'), live('date', { type: 'date' })),
    m.kind === 'leave' && [field(t('field.until'), live('until', { type: 'date' }), { hint: t('help.until') }), field(t('field.leave'), select(v.leave, LEAVES.map((l) => [l, t('leave.' + l)]), (x) => { v.leave = x; tryEdit() }, { id: 'edit-leave' }))],
    m.kind === 'exit' && field(t('field.reason'), live('reason')),
    m.kind === 'note' && [field(t('field.note_title'), live('title')), field(t('field.note_body'), live('body', { rows: 2 }, 'textarea'), { whole: true })],
    attrs && attrFields({ id: 'edit', get: (f) => f in E.attrs ? E.attrs[f] : E.at?.[f] ?? SAME[f], now: (f) => m.kind === 'change' && f in E.attrs ? wasText(f) ?? null : null,
      set: (f, x) => { E.attrs[f] = x; tryEdit(); if (f === 'org' || f === 'lead' || f === 'work') paint('panel', 'view') } }),
    m.kind !== 'hire' && field(t('field.labels'), live('labels'), { hint: t('help.labels'), whole: true })),
    h('div', { id: 'edit-said' }, editSaid()),
    h('div', { class: 'acts end' }, btn(t('common.cancel'), leave(stopEdit), 'quiet', { id: 'edit-cancel' }), h('button', { class: 'btn accent', type: 'submit', id: 'edit-save' }, t('common.save'))))
}
const editSaid = () => [reasons(E.problems), effectWords(E.effect)]
/** Only what was changed. A value set back to what it was before the move leaves the move. */
function editPatch() {
  const { m, v } = E, patch = {}
  if (v.date !== m.date) patch.date = v.date || null
  if (m.kind === 'leave') { if ((v.until || null) !== (m.until ?? null)) patch.until = v.until || null; if (v.leave !== (m.leave ?? 'other')) patch.leave = v.leave }
  for (const k of { exit: ['reason'], note: ['title', 'body'] }[m.kind] ?? []) if (v[k].trim() !== (m[k] ?? '')) patch[k] = v[k].trim()
  if (m.kind !== 'hire' && labelsOf(v.labels).join() !== (m.labels ?? []).join()) patch.labels = labelsOf(v.labels)
  const set = {}, unset = []
  for (const [f, x] of Object.entries(E.attrs)) {
    const before = f in (m.set ?? {}) ? m.set[f] : E.at?.[f]
    if (x === before) continue
    if (m.kind === 'change' && f in (m.set ?? {}) && attrText(f, x) === wasText(f)) unset.push(f)
    else set[f] = x
  }
  if (Object.keys(set).length) patch.set = set
  if (unset.length) patch.unset = unset
  return patch
}
let tryTimer
function tryEdit() {
  clearTimeout(tryTimer)
  tryTimer = setTimeout(async () => {
    const mine = E, patch = E && editPatch()
    if (!mine || (patch.date !== undefined && !sane(patch.date))) return
    let r = { ok: true }
    try { if (Object.keys(patch).length) r = await call('move.edit', { id: mine.m.id, patch, dry: true }) } catch (e) { return console.error(e) }
    if (E !== mine) return
    E.problems = r.problems ?? []
    E.effect = r.effects ? r : null
    if (byId('edit-said')) put('edit-said', editSaid())
  }, 350)
}
async function saveEdit() {
  const mine = E, patch = editPatch()
  clearTimeout(tryTimer)
  if (!Object.keys(patch).length) return stopEdit()
  await guard(async () => {
    const r = await call('move.edit', { id: mine.m.id, patch })
    if (E !== mine) return
    if (!r.ok) { E.problems = r.problems; E.effect = null; return paint('panel', 'view') }
    stopEdit()
    await load()
    say(t('common.saved'))
  })
}

// ---------- canceling ----------
/** Why a move could not be canceled, kept at its row. A batch is `b4`. */
const Bad = new Map()
async function cancelMoves(what, m) {
  // Without its first line a person is not there at all.
  if (m?.kind === 'hire' && what.ids?.length === 1) { openPersonToDelete(m.person); return }
  const key = what.batch ? 'b' + what.batch : what.ids[0]
  await guard(async () => {
    const dry = await call('cancel', { ...what, dry: true })
    if (!dry.ok) { Bad.set(key, dry.problems); return paint('panel', 'view') }
    Bad.delete(key)
    const lines = dry.effects.flatMap((e) => e.diffs.map((d) => t('moves.cancel_line', { name: e.name, field: t('field.' + d.f), from: shown(d.from), to: shown(d.to) })))
    const some = lines.slice(0, 6)
    const body = [
      lines.length ? t('moves.cancel_body') : t('moves.cancel_none'),
      some.join(' · ') + (lines.length > some.length ? ` · ${t('card.more', { n: lines.length - some.length })}` : ''),
      dry.people > 0 && t('moves.cancel_people', { n: dry.people }), dry.orgs > 0 && t('moves.cancel_orgs', { n: dry.orgs }), dry.later > 0 && t('person.later', { n: dry.later })].filter(Boolean).join(' ')
    if (!await confirmAsk(t('moves.cancel_title', { n: dry.moves || what.ids?.length || 1 }), body, t(what.batch ? 'moves.cancel_batch' : 'moves.cancel'), true)) return
    const r = await call('cancel', what)
    if (!r.ok) { Bad.set(key, r.problems); return paint('panel', 'view') }
    for (const id of what.ids ?? M.data?.batches.find((b) => b.id === what.batch)?.rows.map((x) => x.id) ?? []) chosen.delete(id)
    if (what.batch && W.done?.batch === what.batch) W.done = null
    await load()
    say(t('moves.canceled'))
  })
}
async function openPersonToDelete(id) {
  if (U.panel?.kind !== 'person' || U.panel.id !== id) await openPerson(id)
  if (U.panel?.id !== id) return
  I.ask = true
  paint('panel')
  setTimeout(() => byId('delete-ask')?.scrollIntoView({ block: 'nearest' }), 200)
}

// ---------- the tab ----------
const Q = { state: '', kind: '', label: '', org: '', from: '', to: '', find: '' }
const chosen = new Set()
/** `edit`: the batch whose title and note are being changed. */
const M = { data: null, limit: 200, turn: 0, edit: null }
const movesShell = () => [h('div', { id: 'moves-left' }), h('div', { id: 'moves-filters' }), h('div', { id: 'moves-list' }), h('div', { id: 'moves-picked' })]
const movesFilter = () => Object.fromEntries(Object.entries(Q).filter(([k, v]) => v.trim() && (k !== 'from' && k !== 'to' || sane(v))).map(([k, v]) => [k, k === 'org' ? Number(v) : v.trim()]))
async function loadMoves() {
  const mine = ++M.turn
  await guard(async () => {
    const data = await call('moves', { ...movesFilter(), limit: M.limit })
    if (mine !== M.turn) return
    M.data = data
    if (U.tab === 'moves') paint('view')
  })
}
let findTimer
const askMoves = (k, wait = 0) => (v) => { Q[k] = v; M.limit = 200; clearTimeout(findTimer); findTimer = setTimeout(loadMoves, wait) }
function drawMoves() {
  const left = S.draft?.left
  put('moves-left', left > 0 && h('div', { class: 'banner loud' }, h('span', {}, t('draft.left', { n: left })), btn(t('draft.resume'), leave(openWrite), 'small', { id: 'draft-resume' })))
  const any = Object.values(Q).some((v) => v), none = !M.data?.batches.length && !any
  const filter = (k, control) => h('label', { class: 'filter' }, h('span', {}, t(k === 'state' ? 'moves.state' : k === 'kind' ? 'field.kind' : 'moves.' + k)), control)
  put('moves-filters', !(none && M.data) && h('div', { class: 'filters' },
    h('input', { type: 'text', id: 'moves-find', autocomplete: 'off', placeholder: t('moves.find'), 'aria-label': t('moves.find'), value: Q.find, oninput: (e) => askMoves('find', 250)(e.target.value) }),
    filter('state', select(Q.state, [['', t('moves.state_live')], ...['planned', 'done', 'canceled'].map((s) => [s, t('state.' + s)])], askMoves('state'), { id: 'moves-state' })),
    filter('kind', select(Q.kind, [['', t('people.all')], ...KINDS.map((k) => [k, t('kind.' + k)])], askMoves('kind'), { id: 'moves-kind' })),
    S.values.label.length > 0 && filter('label', select(Q.label, [['', t('people.all')], ...S.values.label.map((l) => [l, l])], askMoves('label'), { id: 'moves-label' })),
    filter('org', select(Q.org, [['', t('people.all')], ...orgOpts()], askMoves('org'), { id: 'moves-org' })),
    filter('from', h('input', { type: 'date', id: 'moves-from', value: Q.from, oninput: (e) => askMoves('from', 500)(e.target.value) })),
    filter('to', h('input', { type: 'date', id: 'moves-to', value: Q.to, oninput: (e) => askMoves('to', 500)(e.target.value) })),
    any && btn(t('people.reset'), () => { for (const k in Q) Q[k] = ''; loadMoves() }, 'quiet', { id: 'moves-reset' }),
    btn([svg('save', 14), t('moves.export')], () => exportFile({ what: 'moves', filter: movesFilter() }), 'small', { id: 'export-moves' })))
  const list = byId('moves-list')
  if (!M.data) return list.replaceChildren(h('p', { class: 'dim' }, spin(), ' ', t('common.loading')))
  if (none) list.replaceChildren(h('div', { class: 'empty' }, h('p', {}, t('moves.none')), btn(t('tab.write'), leave(openWrite), 'accent', { id: 'moves-write' })))
  else if (!M.data.batches.length) list.replaceChildren(h('p', { class: 'empty' }, t('moves.none_found')))
  else list.replaceChildren(...M.data.batches.map(batchCard), M.data.more ? btn(t('common.more', { n: M.data.total - M.data.batches.reduce((n, b) => n + b.rows.length, 0) }), () => { M.limit += 200; loadMoves() }, '', { id: 'more-moves' }) : '')
  put('moves-picked', chosen.size > 0 && h('div', { class: 'picked', role: 'status' }, h('b', { class: 'num' }, t('moves.picked', { n: chosen.size })), h('span', { class: 'gap' }),
    btn(t('people.unpick'), () => { chosen.clear(); paint('view') }, 'quiet', { id: 'moves-unpick' }), btn(t('moves.notice'), () => openNotice({ ids: [...chosen] }), 'accent', { id: 'notice-picked' })))
}
function batchCard(b) {
  const live = b.rows.filter((m) => m.state !== 'canceled' && m.id), edit = M.edit?.id === b.id && M.edit
  return h('section', { class: 'batch', 'data-batch': b.id },
    edit ? h('form', { class: 'editform', novalidate: true, onsubmit: (e) => { e.preventDefault(); saveBatch() } }, h('div', { class: 'fields' },
      field(t('field.title'), liveBox({ id: 'batch-title', maxlength: 80 }, edit.title, (x) => { edit.title = x }), { whole: true }),
      field(t('field.note'), liveBox({ id: 'batch-note', maxlength: 500, rows: 2 }, edit.note, (x) => { edit.note = x }, 'textarea'), { whole: true })),
      h('div', { class: 'acts end' }, btn(t('common.cancel'), () => { M.edit = null; paint('view') }, 'quiet'), h('button', { class: 'btn accent', type: 'submit', id: 'batch-save' }, t('common.save'))))
      : h('header', {}, h('div', {}, h('h3', {}, b.title), h('p', { class: 'sub num' }, joined(t('moves.at', { date: stampText(b.at) }), t('moves.count', { n: b.rows.length }))), b.note && h('p', { class: 'sub' }, b.note)),
        live.length > 0 && h('div', { class: 'acts' }, btn(t('moves.notice'), () => openNotice({ batch: b.id }), 'small', { 'data-notice': b.id }),
          btn(t('moves.edit_batch'), () => { M.edit = { id: b.id, title: b.title, note: b.note ?? '' }; paint('view'); whenDrawn(() => byId('batch-title').focus()) }, 'small quiet', { 'data-batch-edit': b.id }),
          btn(t('moves.cancel_batch'), () => cancelMoves({ batch: b.id }), 'small quiet danger', { 'data-batch-cancel': b.id }))),
    Bad.has('b' + b.id) && reasons(Bad.get('b' + b.id)),
    h('ul', { class: 'moverows' }, b.rows.map((m) => moveRow(m, { pick: m.id && m.state !== 'canceled' && h('input', { type: 'checkbox', checked: chosen.has(m.id), 'data-choose': m.id, 'aria-label': t('moves.pick', { name: m.name, kind: t('kind.' + m.kind) }), onchange: (e) => { e.target.checked ? chosen.add(m.id) : chosen.delete(m.id); paint('view') } }) }))))
}
const saveBatch = () => guard(async () => {
  const { id, title, note } = M.edit
  if (!title.trim()) throw new Error('error.need')
  await call('batch.edit', { id, title: title.trim(), note: note.trim() })
  M.edit = null
  await load()
  say(t('common.saved'))
})

// The check list. The server keeps it, and every change gives the whole list back.
let D = null
/** What only the screen knows: rows that are open, what is shown, and values people have on a day. */
const R = { open: new Set(), only: null, same: false, shown: 100, note: false, labels: false, columns: null, bad: null, link: new Set(), orgs: false }
const nowAt = new Map()

let queue = Promise.resolve()
/** One after another, so that the last answer is the newest list. */
function draftDo(method, args = {}) {
  queue = queue.catch(() => {}).then(() => call(method, args)).then((d) => { useDraft(d); return d })
  return guard(() => queue)
}
function useDraft(d) {
  D = d
  R.bad = null
  if (S.draft) S.draft.left = d.rows.filter((r) => r.status !== 'same').length
  if (R.only && !d.rows.some((r) => r.status === R.only)) R.only = null
  for (const id of R.open) { const r = d.rows.find((x) => x.id === id); r ? loadRowNow(r) : R.open.delete(id) }
  paint('panel', 'top', ...(U.tab === 'moves' ? ['view'] : []))
}
const loadDraft = () => draftDo('draft.get')
const newOrgOpts = () => (D?.new_orgs ?? []).map((o) => [o.key, o.name])

// ---------- above the rows ----------
function draftBody() {
  if (!D) return h('p', { class: 'dim' }, spin(), ' ', t('common.loading'))
  const live = D.rows.filter((r) => r.status !== 'same'), same = D.rows.filter((r) => r.status === 'same')
  const count = (s) => live.filter((r) => r.status === s).length
  const kinds = ['new', 'info', 'fix'].filter(count)
  const list = R.only ? live.filter((r) => r.status === R.only) : live
  const free = live.filter((r) => r.status !== 'fix')
  if (!D.rows.length && D.table) return h('section', { id: 'draft' }, h('h3', { id: 'draft-title', tabindex: '-1' }, t('draft.columns')), tableBox(D.table))
  const keepHead = (k) => (x) => draftDo('draft.head', { [k]: x.trim() })
  return h('section', { id: 'draft' },
    h('h3', { id: 'draft-title', tabindex: '-1' }, t('draft.title', { n: live.length })),
    D.table && !D.table.need_map && h('p', { class: 'sub' }, t('draft.by_table')),
    D.dropped > 0 && h('p', { class: 'note' }, t('draft.dropped', { n: D.dropped })),
    D.private && h('p', { class: 'note' }, t('draft.private')),
    D.table && tableBox(D.table),
    D.new_orgs.length > 0 && newOrgs(),
    h('div', { class: 'draftmeta' },
      field(t('field.title'), commitBox({ id: 'draft-head', maxlength: 80 }, D.title, keepHead('title'))),
      D.note || R.note ? field(t('field.note'), commitBox({ id: 'draft-note', maxlength: 500, rows: 2 }, D.note, keepHead('note'), 'textarea')) : null,
      R.labels && field(t('draft.labels_all'), commitBox({ id: 'draft-labels', list: 'words-label' }, '', (x) => { const labels = labelsOf(x); R.labels = false; if (labels.length) draftDo('draft.head', { labels }) }), { hint: t('help.labels') }),
      (!(D.note || R.note) || !R.labels) && h('div', { class: 'links' },
        !(D.note || R.note) && link(t('field.note'), () => { R.note = true; paint('panel'); whenDrawn(() => byId('draft-note').focus()) }, { id: 'draft-note-open' }),
        !R.labels && link(t('draft.labels_all'), () => { R.labels = true; paint('panel'); whenDrawn(() => byId('draft-labels').focus()) }, { id: 'draft-labels-open' }))),
    live.length > 1 && h('div', { class: 'rowbar' },
      free.length > 0 && h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'draft-all', checked: free.every((r) => r.on), onchange: (e) => draftDo('draft.rows', { on: e.target.checked }) }), t('people.pick_all')),
      h('span', { class: 'gap' }),
      kinds.length > 1 && kinds.map((s) => h('button', { type: 'button', class: 'chip small' + (s === 'fix' ? ' warn' : ''), 'data-only': s, 'aria-pressed': String(R.only === s), onclick: () => { R.only = R.only === s ? null : s; R.shown = 100; paint('panel') } }, `${t('draft.status_' + s)} ${comma(count(s))}`))),
    h('ul', { class: 'rows' }, list.slice(0, R.shown).map(draftRow)),
    list.length > R.shown && btn(t('common.more', { n: list.length - R.shown }), () => { R.shown += 200; paint('panel') }, '', { id: 'more-rows' }),
    same.length > 0 && [folder('draft-same', t('draft.same', { n: same.length }), R.same, () => { R.same = !R.same; paint('panel') }), R.same && h('ul', { class: 'rows' }, same.slice(0, 200).map(draftRow))])
}
function tableBox(x) {
  const names = [['', t('draft.skip')], ...x.fields.map((f) => [f, t('field.' + f)])]
  const map = (i, f) => Object.fromEntries(x.columns.filter((c) => !c.private).map((c) => [c.i, c.i === i ? f : c.field === f ? null : c.field]))
  const boxes = () => h('div', { class: 'fields' }, x.columns.filter((c) => !c.private).map((c) => field(t('draft.column', { head: c.head || comma(c.i + 1) }), select(c.field, names, (f) => draftDo('table.map', { map: map(c.i, f || null), apply: x.apply }), { id: 'col-' + c.i }), { hint: c.sample })))
  if (x.need_map) return h('div', { class: 'tablebox' }, h('p', { class: 'note', role: 'alert' }, t('draft.map_help')), boxes(),
    h('div', { class: 'acts' }, btn(t('draft.map_drop'), async () => { await draftDo('table.drop'); whenDrawn(() => (byId('draft-title') ?? memoBox).focus({ preventScroll: true })) }, 'small', { id: 'table-drop' })))
  return h('div', { class: 'tablebox' },
    x.unread.length > 0 && h('p', { class: 'sub' }, t('draft.unread', { names: x.unread.join(', ') })),
    x.can_map && h('div', { class: 'fields' }, field(t('draft.apply'), commitBox({ type: 'date', id: 'table-apply' }, x.apply, (d) => sane(d) && draftDo('table.map', { map: map(-1, null), apply: d })), { whole: true })),
    x.past_note && h('p', { class: 'hint' }, t('draft.past_note')),
    x.can_map && [folder('table-columns', t('draft.columns'), R.columns, () => { R.columns = !R.columns; paint('panel') }), R.columns && boxes()])
}
const parentOpts = (key) => [...S.orgs.map((o) => [o.id, o.path || o.name]), ...D.new_orgs.filter((o) => o.key !== key).map((o) => [o.key, o.name])]
function newOrgs() {
  const many = D.new_orgs.length > 4, open = !many || R.orgs
  return h('div', { class: 'neworgs' },
    many ? folder('new-orgs', t('draft.new_orgs', { n: D.new_orgs.length }), open, () => { R.orgs = !R.orgs; paint('panel') }) : h('b', {}, t('draft.new_orgs', { n: D.new_orgs.length })),
    open && h('ul', {}, D.new_orgs.map((o) => h('li', { 'data-id': o.key }, h('div', { class: 'fields' },
      field(t('field.org'), commitBox({ id: 'new-' + o.key, maxlength: 40 }, o.name, (x) => x.trim() && draftDo('draft.new_org', { key: o.key, name: x.trim() }))),
      field(t('field.parent'), select(o.parent, parentOpts(o.key), (v) => draftDo('draft.new_org', { key: o.key, parent: orgValue(v) }), { id: 'newup-' + o.key }))),
      h('span', { class: 'sub num' }, t('common.people', { n: o.n })), icoBtn('x', t('draft.drop', { name: o.name }), () => draftDo('draft.new_org', { key: o.key, drop: true }), { 'data-drop-org': o.key })))))
}

// ---------- a row ----------
const patchRow = (id, patch) => draftDo('draft.row', { id, patch })
function draftRow(r) {
  const open = R.open.has(r.id), fix = r.status === 'fix', name = r.name || r.said || '-'
  const dim = !r.on && !fix && r.status !== 'same'
  const released = r.diffs.some((d) => d.auto)
  const notes = [released && t('draft.auto'), ...(r.notes ?? []).map((n) => t('draft.' + n))].filter(Boolean)
  return h('li', { class: 'drow' + (fix ? ' fix' : '') + (dim ? ' off' : '') + (open ? ' open' : ''), 'data-id': r.id, 'data-row': r.id },
    h('input', { type: 'checkbox', checked: r.on, disabled: fix || r.status === 'same', 'data-on': r.id, 'aria-label': t('draft.include', { name }), onchange: (e) => patchRow(r.id, { on: e.target.checked }) }),
    h('div', { class: 'rmain' },
      h('div', { class: 'rhead' }, r.status !== 'info' && kindTag(r.kind), h('b', { class: 'rname' }, name), r.who && h('span', { class: 'sub' }, r.who),
        r.date && r.status !== 'info' && h('span', { class: 'rdate num' }, dayText(r.date)),
        r.status !== 'new' && tag(t('draft.status_' + r.status), fix ? 'warn' : 'line'),
        r.default_work && tag(`${t('field.work')} ${t('draft.default_work')}`), labelTags(r.labels)),
      r.kind === 'note' && r.title && h('p', {}, h('b', {}, r.title), r.body && h('span', { class: 'sub' }, ' ' + r.body)),
      r.diffs.length > 0 && diffList(r.diffs),
      r.kind === 'leave' && r.until && h('p', { class: 'sub num' }, `${t('field.until')} ${dayText(r.until)}`),
      r.reason && h('p', { class: 'sub' }, `${t('field.reason')} ${r.reason}`),
      notes.map((n) => h('p', { class: 'sub mark' }, n)),
      fix && r.problems.map((p) => problemBox(r, p)),
      r.quote && h('p', { class: 'quote' }, h('span', { class: 'dim' }, t('draft.source')), ' ', h('q', {}, r.quote))),
    h('div', { class: 'ract' },
      r.status !== 'same' && h('button', { type: 'button', class: 'icon', 'data-edit-row': r.id, 'aria-expanded': String(open), 'aria-label': `${name} ${t('common.edit')}`, title: t('common.edit'), onclick: () => toggleRow(r) }, svg('pen', 15)),
      icoBtn('x', t('draft.drop', { name }), () => { draftDo('draft.remove', { ids: [r.id] }); whenDrawn(() => byId('draft-title')?.focus({ preventScroll: true })) }, { 'data-drop': r.id })),
    open && rowEditor(r))
}
function toggleRow(r, at) {
  if (R.open.has(r.id) && !at) R.open.delete(r.id)
  else { R.open.add(r.id); loadRowNow(r) }
  paint('panel')
  whenDrawn(() => {
    if (!R.open.has(r.id)) return
    const el = byId(`${r.id}-${at}`) ?? document.querySelector(`[data-row="${r.id}"] .editor :is(input, select)`)
    el?.focus({ preventScroll: true })
    el?.scrollIntoView({ block: 'nearest' })
  })
}

// ---------- what has to be mended, with the way to do it ----------
const AT = { date_missing: 'date', date_bad: 'date', title_missing: 'title', name_missing: 'name', email_bad: 'email', number_taken: 'number', nothing: 'org', no_change: 'org' }
function problemBox(r, p) {
  const ways = [], id = `${r.id}-${p.code}`
  const linking = R.link.has(r.id) || p.code === 'who_unknown' && R.link.has(r.said)
  const linkWay = () => link(t('draft.link'), () => { const k = p.code === 'who_unknown' ? r.said : r.id; R.link.has(k) ? R.link.delete(k) : R.link.add(k); paint('panel'); whenDrawn(() => byId(id + '-who')?.focus()) }, { 'data-link': r.id, 'aria-expanded': String(linking) })
  const orgPick = (pick) => select('', [['', t('draft.org_pick')], ...orgOpts(newOrgOpts())], (v) => v && pick(orgValue(v)), { id: id + '-org', 'aria-label': t('draft.org_pick') })
  let more = null
  switch (p.code) {
    case 'who_unknown':
      ways.push(btn(t('draft.to_hire'), () => draftDo('draft.who', { said: r.said, hire: true }), 'small', { 'data-hire': r.id }), linkWay())
      break
    case 'who_many':
      more = h('ul', { class: 'found' }, r.candidates.map((c) => h('li', {}, h('button', { type: 'button', class: 'pickone', 'data-who': `${r.id}-${c.id}`, onclick: () => draftDo('draft.who', { said: r.said, person: c.id }) }, h('span', {}, h('b', {}, c.name), ' ', h('span', { class: 'sub' }, joined(c.org_path || t('hand.no_org'), c.number, c.status_text)))))))
      break
    case 'who_check':
      ways.push(btn(t('draft.this_one'), () => draftDo('draft.who', { id: r.id, sure: true }), 'small', { 'data-sure': r.id }), linkWay())
      break
    case 'org_unknown':
      ways.push(btn(t('draft.org_make', { org: p.vars.org }), () => draftDo('draft.org', { said: p.vars.org, make: true }), 'small', { 'data-make': r.id }), orgPick((use) => draftDo('draft.org', { said: p.vars.org, use })))
      break
    case 'org_many':
      ways.push(orgPick((use) => draftDo('draft.org', { said: p.vars.org, use })))
      break
    case 'lead_no_org':
      ways.push(orgPick((v) => patchRow(r.id, { set: { org: v } })))
      break
    case 'date_missing': case 'date_bad':
      more = h('div', { class: 'fields' }, field(t('field.date'), commitBox({ type: 'date', id }, '', (d) => sane(d) && patchRow(r.id, { date: d }))))
      break
    case 'two_leads':
      if (p.fix) ways.push(btn(t('draft.fix_lead', { name: p.vars.other }), () => draftDo('draft.add', { rows: [{ kind: 'change', person: p.fix.person, date: p.fix.date, set: { lead: false, post: '' } }], mode: 'append' }), 'small', { 'data-fix': r.id }))
      break
  }
  if (!ways.length && !more) ways.push(btn(t('common.edit'), () => toggleRow(r, AT[p.code] ?? 'date'), 'small', { 'data-mend': `${r.id}-${p.code}` }))
  return h('div', { class: 'problem', role: 'group' }, h('p', { class: 'why' }, svg('alert', 14), h('span', {}, problemText(p))),
    ways.length > 0 && h('div', { class: 'acts' }, ways), more,
    linking && /^who_(unknown|check)$/.test(p.code) && picker(id + '-who', { label: t('draft.link'), pick: (who) => { R.link.clear(); draftDo('draft.who', { said: r.said, person: who }) } }))
}

// ---------- every box of a row ----------
const nowKey = (r) => `${r.person}|${r.date}`
async function loadRowNow(r) {
  if (r.kind !== 'change' || !r.person || !r.date) return
  try {
    const { people: [p] } = await call('person.at', { ids: [r.person], date: r.date }), key = nowKey(r)
    if (JSON.stringify(nowAt.get(key)) === JSON.stringify(p?.attrs)) return
    nowAt.set(key, p.attrs)
    paint('panel')
  } catch (e) { console.error(e) }
}
function rowEditor(r) {
  const id = (k) => `${r.id}-${k}`, set = r.set ?? {}, info = r.info ?? {}
  const now = r.kind === 'change' ? nowAt.get(nowKey(r)) : null, hire = r.kind === 'hire'
  const text = (k, name = k, { patch = (x) => ({ [k]: x.trim() || null }), value = r[k], ...props } = {}, tagName) =>
    field(t('field.' + name), commitBox({ id: id(k), maxlength: LIMITS[k], ...props }, value, (x) => patchRow(r.id, patch(x)), tagName), { whole: props.whole, hint: props.hint })
  const infoBox = (k, props) => text(k, k, { ...props, value: info[k], patch: (x) => ({ info: { [k]: x.trim() || null } }) })
  const dateName = { hire: 'joined', exit: 'exit', return: 'back' }[r.kind] ?? 'date'
  const setAttr = (f, x) => patchRow(r.id, !hire && x === fallback(now, set, f) ? { unset: [f] } : { set: { [f]: x } })
  const was = (f) => r.diffs.find((d) => d.f === f)?.from
  return h('div', { class: 'editor' },
    r.status !== 'info' && r.kind !== 'info' && h('div', { class: 'fields' },
      field(t('field.kind'), select(r.kind, KINDS.map((k) => [k, t('kind.' + k)]), (kind) => patchRow(r.id, { kind }), { id: id('kind') })),
      text('date', dateName, { type: 'date', hint: r.kind === 'exit' && t('help.exit') }),
      hire ? text('name', 'name', { whole: true }) : h('div', { class: 'field whole' }, h('span', { class: 'name' }, t('field.person')), h('div', { class: 'who1' }, h('span', {}, h('b', {}, r.name || r.said || '-'), ' ', h('span', { class: 'sub' }, r.who)),
        link(t('hand.who'), () => { R.link.has(id('who')) ? R.link.delete(id('who')) : R.link.add(id('who')); paint('panel'); whenDrawn(() => byId(id('pick'))?.focus()) }, { id: id('who'), 'aria-expanded': String(R.link.has(id('who'))) }))),
      R.link.has(id('who')) && !hire && picker(id('pick'), { label: t('hand.who'), pick: (who) => { R.link.delete(id('who')); patchRow(r.id, { person: who }) } }),
      (hire || (r.kind === 'change' && (now || !r.person || !r.date))) && attrFields({ id: r.id, commit: true, extra: newOrgOpts(), get: (f) => f in set ? set[f] : hire ? SAME[f] : fallback(now, set, f), set: setAttr, now: (f) => hire ? null : was(f) ?? null }),
      r.kind === 'leave' && [field(t('field.leave'), select(r.leave ?? 'other', LEAVES.map((l) => [l, t('leave.' + l)]), (leave) => patchRow(r.id, { leave }), { id: id('leave') })), text('until', 'until', { type: 'date', hint: t('help.until') })],
      r.kind === 'exit' && text('reason', 'reason', { whole: true }),
      r.kind === 'note' && [text('title', 'note_title', { whole: true }), text('body', 'note_body', { rows: 2, whole: true }, 'textarea')],
      text('labels', 'labels', { value: (r.labels ?? []).join(', '), patch: (x) => ({ labels: labelsOf(x) }), hint: t('help.labels'), whole: true })),
    (hire || r.kind === 'info' || r.status === 'info') && h('div', { class: 'fields' }, infoBox('number'), infoBox('email'), infoBox('phone'), !hire && infoBox('joined', { type: 'date' }), infoBox('probation', { type: 'date' }), infoBox('contract', { type: 'date' })))
}

// ---------- registering ----------
const draftFoot = () => D?.rows.length ? [
  R.bad && h('div', { class: 'whole' }, reasons(R.bad)),
  btn(t('draft.clear'), clearDraft, 'quiet', { id: 'draft-clear' }), h('span', { class: 'gap' }),
  btn(R.saving ? [spin(), t('draft.register', { n: D.on })] : t('draft.register', { n: D.on }), register, 'accent big', { id: 'register', disabled: !D.on || !!R.saving })] : []
async function clearDraft() {
  if (!await confirmAsk(t('draft.clear_title'), t('draft.clear_body'), t('draft.clear'), true)) return
  await draftDo('draft.clear')
  R.open.clear()
  whenDrawn(() => memoBox.isConnected && memoBox.focus())
}
async function register() {
  if (R.saving) return
  R.saving = true
  paint('panel')
  await guard(async () => {
    await queue.catch(() => {})
    const r = await call('draft.commit')
    if (!r.ok) { R.bad = r.problems; return }
    D = null
    Object.assign(R, { only: null, same: false, shown: 100, note: false, labels: false, columns: null, bad: null })
    R.open.clear()
    nowAt.clear()
    W.done = r
    W.open = false
    memoBox.value = ''
    clearTimeout(keepTimer)
    await keepNow()
    // In the trial the chart goes to the day by itself.
    if (r.sample) { U.tab = 'chart'; U.org = U.orgForm = null; U.date = r.first ?? null; U.flash = true }
    S.draft.left = 0
    await load()
    whenDrawn(() => { if (byId('panel-body')) byId('panel-body').scrollTop = 0; document.querySelector('#done .accent')?.focus({ preventScroll: true }) })
  })
  R.saving = false
  paint('panel')
}

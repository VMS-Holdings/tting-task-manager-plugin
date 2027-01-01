// Beside the chart: what to look into and what is coming, or the org that was chosen.
let orgSeen = null

function drawSide() {
  const o = U.org && org(U.org)
  put('side', U.orgForm ? orgForm() : o ? orgCard(o) : overview())
}
const part = (title, ...rest) => h('section', { class: 'part' }, h('h3', {}, title), rest)

// ---------- the company ----------
const TODO = {
  lead: (x) => [x.date && x.date > S.today ? t('side.lead_from', { org: org(x.org)?.name, date: dayText(x.date) }) : t('side.lead_empty', { org: org(x.org)?.name }), t('side.lead_do'),
    () => openHand({ kind: 'change', date: x.date && x.date > S.today ? x.date : S.today, set: { org: x.org, lead: true }, prefer: org(x.org)?.members })],
  org: (x) => [t('side.org_empty', { name: x.name }), t('side.org_do'), () => openHand({ kind: 'change', people: [x.person] })],
  probation: (x) => [t('side.probation', { name: x.name, date: dayText(x.date) }), t('side.open'), () => openPerson(x.person)],
  contract: (x) => [t(x.date < S.today ? 'side.contract_past' : 'side.contract', { name: x.name, date: dayText(x.date) }), t('side.exit_do'), () => openHand({ kind: 'exit', people: [x.person], date: x.date }),
    t('side.contract_do'), () => openPerson(x.person, '#info-contract')],
}
function overview() {
  const more = (key, list, make) => {
    const some = U[key] ? list : list.slice(0, 6)
    return [h('ul', { class: 'things' }, some.map(make)), list.length > 6 && link(U[key] ? t('common.less') : t('common.more', { n: list.length - 6 }), () => { U[key] = !U[key]; paint('view') }, { id: 'more-' + key })]
  }
  return [
    part([t('side.todo'), S.todo.length > 0 && h('span', { class: 'count num' }, comma(S.todo.length))], S.todo.length ? more('allTodo', S.todo, (x, n) => {
      const [text, act, go, act2, go2] = TODO[x.kind](x)
      return h('li', { 'data-id': [x.kind, x.org, x.person].join('-') }, h('p', {}, text), h('div', { class: 'links' }, link(act, go, { id: `todo-${n}` }), act2 && link(act2, go2, { id: `todo-${n}b` })))
    }) : h('p', { class: 'dim' }, t('side.todo_none'))),
    part(t('side.coming'), comingList(S.coming, 'allComing', more, t('side.coming_none'))),
    part(t('side.months'), monthList(S.months)),
  ]
}
function comingList(list, key, more, none) {
  if (!list.length) return h('p', { class: 'dim' }, none)
  return more(key, list, (c) => h('li', { class: 'come', 'data-id': [c.kind, c.person, c.date].join('-') },
    h('span', { class: 'on num' }, dayText(c.date, true)),
    h('span', {}, h('button', { type: 'button', class: 'name strong', onclick: () => openPerson(c.person) }, c.name), ' ',
      c.kind === 'anniversary' ? h('span', {}, t('side.years', { n: c.years })) : kindTag(c.kind),
      c.diffs?.length > 0 && c.kind !== 'exit' && c.kind !== 'return' && h('span', { class: 'sub' }, diffList(c.diffs)))))
}

// ---------- one org ----------
async function openOrg(id) {
  if (!await mayLeave()) return
  U.org = id
  U.orgForm = null
  orgSeen = null
  if (U.panel) { U.panel = null; W.hand = null }
  paint('panel', 'top', 'when', 'view')
  await loadOrg()
  if (isList()) byId('side')?.scrollIntoView({ block: 'start', behavior: 'smooth' })
}
function closeOrg() {
  const id = U.org
  U.org = U.orgForm = null
  paint('when', 'view')
  whenDrawn(() => {
    const at = document.querySelector(`[data-org-open="${id}"]`)
    at?.focus({ preventScroll: !isList() })
  })
}
async function loadOrg() {
  const id = U.org
  if (!id) return
  await guard(async () => {
    const v = await call('org.view', { id, date: S.date })
    if (U.org === id) { orgSeen = v; if (viewName() === 'chart') paint('view') }
  })
}
function ratio(title, list) {
  return part(title, h('ul', { class: 'ratio' }, list.map((x) => h('li', {}, h('span', { class: x.name ? '' : 'dim' }, x.name || t('org.undecided')), h('span', { class: 'num' }, t('common.people', { n: x.n }), ' ', h('span', { class: 'dim' }, percent(x.percent))),
    h('span', { class: 'track', 'aria-hidden': 'true' }, h('i', { style: `width:${x.percent}%` }))))))
}
function orgCard(o) {
  const v = orgSeen, bad = U.orgBad?.id === o.id ? U.orgBad : null
  const more = (key, list, make) => h('ul', { class: 'things' }, list.map(make))
  return [
    h('header', { class: 'sidehead' }, h('div', {}, o.id !== 1 && o.path !== o.name && h('p', { class: 'sub' }, o.path), h('h2', {}, o.name)), icoBtn('x', t('common.close'), leave(closeOrg), { id: 'org-close' })),
    o.about && h('p', {}, o.about),
    (o.starts || o.ends) && h('p', { class: 'sub num' }, t('org.period', { from: o.starts ? dayText(o.starts) : '', to: o.ends ? dayText(o.ends) : '' })),
    h('p', { class: 'num' }, t('chart.counts', { direct: o.direct, total: o.total }), o.leave > 0 && ' · ' + t('chart.on_leave', { n: o.leave })),
    h('div', { class: 'acts' },
      btn(t('common.edit'), () => openOrgForm({ id: o.id }), 'small', { id: 'org-edit' }),
      btn(t('org.add_under'), () => openOrgForm({ parent: o.id }), 'small', { id: 'org-add' }),
      o.id !== 1 && btn(t('org.close'), () => openOrgForm({ id: o.id, only: 'ends' }), 'small', { id: 'org-end' }),
      o.id !== 1 && btn(t('org.delete'), () => deleteOrg(o), 'small danger', { id: 'org-delete' })),
    bad && [bad.used && h('p', { class: 'note', role: 'alert' }, t('org.cannot_delete')), reasons(bad.problems)],
    part([t('org.members'), h('span', { class: 'count num' }, comma(o.members.length))], o.members.length || o.gone.length ? h('ul', { class: 'people' },
      o.members.map((id) => person(id)).filter(Boolean).map((p) => h('li', { 'data-id': p.id }, personBtn(p, 'strong'), h('span', { class: 'sub' }, joined(p.id === o.lead?.id && t('field.lead'), p.post, p.rank, p.job)), p.status !== 'active' && statusTag(p), o.came.includes(p.id) && came())),
      o.gone.map((id) => person(id)).filter(Boolean).map((p) => h('li', { class: 'out', 'data-id': p.id }, personBtn(p), gone()))) : h('p', { class: 'dim' }, t('org.members_none'))),
    v && [
      v.coming.length > 0 && part(t('org.coming'), comingList(v.coming, 'orgComing', more)),
      v.jobs.length > 0 && ratio(t('org.jobs'), v.jobs),
      v.ranks.length > 0 && ratio(t('org.ranks'), v.ranks),
      part(t('side.months'), monthList(v.months))],
  ]
}
async function deleteOrg(o) {
  await guard(async () => {
    const dry = await call('org.delete', { id: o.id, dry: true })
    if (dry.ok && !await confirmAsk(t('org.delete_title', { org: o.name }), t('org.delete_body'), t('org.delete'), true)) return
    const r = dry.ok ? await call('org.delete', { id: o.id }) : dry
    if (!r.ok) { U.orgBad = { id: o.id, used: r.used, problems: r.problems }; return paint('view') }
    U.org = null
    await load({ gone: false })
    say(t('org.deleted'))
  })
}

// ---------- adding and changing an org ----------
const orgBoxes = (o, parent) => ({ name: o?.name ?? '', parent: o ? o.parent : parent, about: o?.about ?? '', starts: o?.starts ?? '', ends: o?.ends ?? '' })
let forms = 0
/** `id`: the org to change, or `parent`: where to add one. `only: 'ends'`: just the last day. */
async function openOrgForm({ id = null, parent = 1, only = null }) {
  if (!await mayLeave()) return
  const o = id && org(id)
  const was = orgBoxes(o, parent)
  U.orgForm = { no: ++forms, clash: false, id, only, was, v: { ...was }, problems: [], people: [] }
  U.orgBad = null
  if (U.panel) { U.panel = null; W.hand = null }
  paint('panel', 'top', 'view')
  whenDrawn(() => {
    if (isList()) byId('side').scrollIntoView({ block: 'start' })
    byId(only ? 'org-ends' : 'org-name').focus({ preventScroll: isList() })
  })
}
function closeOrgForm() {
  U.orgForm = null
  paint('view')
  whenDrawn(() => (byId('org-edit') ?? byId('add-org'))?.focus({ preventScroll: true }))
}
function orgForm() {
  const f = U.orgForm, v = f.v, company = f.id === 1
  const set = (k) => (x) => { v[k] = x }
  const day = (k) => field(t('field.' + k), liveBox({ type: 'date', id: 'org-' + k }, v[k], set(k)), { hint: k === 'ends' && t('help.ends') })
  const own = f.id ? under(f.id) : new Set()
  const renamed = f.id && !f.only
  return h('form', { class: 'orgform', 'data-id': 'form' + f.no, novalidate: true, onsubmit: (e) => { e.preventDefault(); saveOrg() } },
    h('header', { class: 'sidehead' }, h('h2', {}, f.only ? t('org.close_title') : t(f.id ? 'org.edit' : 'org.add')), icoBtn('x', t('common.close'), leave(closeOrgForm), { id: 'org-close' })),
    f.only && h('p', { class: 'sub' }, org(f.id).name),
    !f.only && [
      field(t('field.name'), liveBox({ id: 'org-name', maxlength: 40 }, v.name, set('name'))),
      !company && field(t('field.parent'), select(v.parent, S.orgs.filter((o) => !own.has(o.id)).map((o) => [o.id, o.path || o.name]), (x) => { v.parent = Number(x) }, { id: 'org-parent' })),
      field(t('field.about'), liveBox({ id: 'org-about', maxlength: 200, rows: 2 }, v.about, set('about'), 'textarea'))],
    !company && [!f.only && day('starts'), day('ends')],
    renamed && h('p', { class: 'hint' }, t('org.past_note')),
    renamed && !company && h('div', { class: 'field' }, h('span', { class: 'name' }, t('org.order')), h('div', { class: 'acts' },
      btn([svg('up', 14), t('org.up')], () => shiftOrg(f.id, -1), 'small', { id: 'org-up' }), btn([svg('sink', 14), t('org.down')], () => shiftOrg(f.id, 1), 'small', { id: 'org-down' }))),
    reasons(f.problems),
    f.people.length > 0 && h('div', { class: 'note' }, h('p', {}, t('org.move_all_hint')), h('p', { class: 'sub' }, f.people.map((p) => p.name).join(', ')),
      btn(t('org.move_all'), () => openHand({ kind: 'change', people: f.people.map((p) => p.id), date: plusDays(v.ends, 1) }), 'small', { id: 'org-move-all' })),
    h('div', { class: 'acts end' }, btn(t('common.cancel'), leave(closeOrgForm), 'quiet'), h('button', { class: 'btn accent', type: 'submit', id: 'org-save' }, t(f.id ? 'common.save' : 'org.add'))))
}
const shiftOrg = (id, by) => guard(async () => { await call('org.shift', { id, by }); await load() })
async function saveOrg() {
  const f = U.orgForm, v = { ...f.v, name: f.v.name.trim(), about: f.v.about.trim(), starts: f.v.starts || null, ends: f.v.ends || null }
  await guard(async () => {
    const patch = Object.fromEntries(Object.entries(v).filter(([k, x]) => (x ?? '') !== (f.was[k] ?? '')))
    if (f.id && !Object.keys(patch).length) return closeOrgForm()
    if (!await mayWriteOver(f.clash)) return
    const r = await call(f.id ? 'org.edit' : 'org.add', f.id ? { id: f.id, patch } : v)
    if (!r.ok) { f.problems = r.problems ?? []; f.people = r.people ?? []; return paint('view') }
    U.orgForm = null
    U.org = f.id ?? r.id
    if (U.folded) U.folded.delete(v.parent)
    await load()
    say(t('common.saved'))
    if (!isList()) showCard(U.org)
    byId('org-edit')?.focus({ preventScroll: true })
  })
}

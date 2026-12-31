// The roster, and the proxies and the list of who came.
const LIST = { id: null, q: '', status: '', kind: '', vote: '', sort: 'no', page: 1 }
const memberFields = () => [
  { key: 'no', label: t('member.member_no') }, { key: 'name', label: t('member.name') },
  { key: 'kind', label: t('member.kind'), type: 'select', options: ['person', 'group'].map((k) => [k, t(`member.${k}`)]) },
  { key: 'status', label: t('member.status'), type: 'select', options: ['ok', 'pending'].map((k) => [k, t(`member.${k}`)]) },
  { key: 'rep', label: t('member.rep') }, { key: 'contact', label: t('member.contact') },
  { key: 'joined', label: t('member.joined'), type: 'date' }, { key: 'left', label: t('member.left'), type: 'date' },
  { key: 'role', label: t('member.role'), type: 'select', options: [['', t('member.role_none')], ...['chair', 'director', 'auditor'].map((k) => [k, t(`member.${k}`)])] },
]
const editMember = (row) => editRow({ what: 'member', row, title: row.id ? t('member.edit', { name: row.name }) : t('member.add'), fields: memberFields() })
let findTimer = 0

STEPS.members = {
  load(meeting) {
    if (LIST.id !== meeting) Object.assign(LIST, { id: meeting, q: '', status: '', kind: '', vote: '', sort: 'no', page: 1 })
    return call('members.list', { meeting, ...LIST })
  },
  draw(d) {
    const again = (key, value) => { LIST[key] = value; LIST.page = key === 'page' ? value : 1; refresh() }
    const lists = locked() ? [] : [btn(t('member.add'), () => editMember({ kind: 'person', status: 'ok' }), 's', { id: 'add-member' }), btn(t('member.import'), () => openBring({ what: 'member' }), 's main', { id: 'import-member' })]
    const previous = M.meeting.previous
    const copy = previous.length > 0 && !locked() && h('label', { class: 'copy' }, h('span', { class: 'away' }, t('member.copy')), select('', [['', t('member.copy')], ...previous.map((p) => [p.id, t('member.copy_from', { name: p.name, n: p.n })])], { id: 'copy-from', 'aria-label': t('member.copy'), onchange: (e) => { const from = Number(e.target.value); if (from) change(() => call('members.copy', { meeting: U.id, from }), { said: (x) => (x.n ? t('said.added', { n: x.n }) : t('said.nothing_new')) }) } }))
    if (!d.all) return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('member.title'))), empty(t('member.empty'), ...lists, copy, btn(t('member.template'), () => download('template', { what: 'member', meeting: U.id }), 's quiet', { id: 'template-member' })))
    const pick = (key, options) => select(LIST[key], [['', `${t(`member.${key}`)}: ${t('member.all')}`], ...options], { id: `f-${key}`, 'aria-label': t(`member.${key}`), onchange: (e) => again(key, e.target.value) })
    return h('section', { class: 'card' },
      h('header', {}, h('h2', {}, t('member.title')), copy, btn([svg('download', 14), t('act.download')], () => download('export', { what: 'members', meeting: U.id }), 's', { id: 'export-members' }), lists),
      h('div', { class: 'filters' }, h('div', { class: 'seek' }, svg('find'), input(LIST.q, { id: 'find', type: 'search', placeholder: t('member.find'), 'aria-label': t('member.find'), oninput: (e) => { LIST.q = e.target.value; clearTimeout(findTimer); findTimer = setTimeout(() => again('q', LIST.q), 250) } })),
        pick('status', ['ok', 'pending'].map((k) => [k, t(`member.${k}`)])), pick('kind', ['person', 'group'].map((k) => [k, t(`member.${k}`)])), pick('vote', [['yes', t('member.vote_yes')], ['no', t('member.vote_no')]]),
        select(LIST.sort, [['no', t('member.by_no')], ['name', t('member.by_name')], ['joined', t('member.by_joined')]], { id: 'f-sort', 'aria-label': t('member.sort'), onchange: (e) => again('sort', e.target.value) })),
      d.rows.length ? table([t('member.name'), t('member.kind'), t('member.joined'), t('member.status'), t('member.vote'), ''], d.rows.map((m) => h('tr', { 'data-id': `member-${m.id}` },
        h('td', { class: 'who' }, h('b', {}, m.name), h('span', { class: 'dim small num' }, [m.no || t('check.no_number'), m.role && t(`member.${m.role}`), m.rep].filter(Boolean).join(' · '))),
        h('td', {}, t(`member.${m.kind}`)), h('td', { class: 'num nowrap' }, m.joined ? fmtDate(m.joined) : h('span', { class: 'dim' }, '–')), h('td', {}, chip(t(`member.${m.status}`), m.status === 'ok' ? 'ok' : 'wait')),
        h('td', {}, chip(t(m.vote ? 'member.vote_yes' : 'member.vote_no'), m.vote ? 'ok' : '')), h('td', { class: 'r' }, !locked() && btn(t('act.edit'), () => editMember(m), 's', { 'aria-label': t('member.edit', { name: m.name }) })))), 'members')
        : empty(t('member.no_match'), btn(t('member.clear'), () => { Object.assign(LIST, { q: '', status: '', kind: '', vote: '', page: 1 }); refresh() }, 's', { id: 'clear-find' })),
      h('div', { class: 'pager' }, h('span', { class: 'dim small num' }, t('member.shown', { all: d.all, total: d.total })), h('span', { class: 'gap' }),
        d.pages > 1 && [btn(t('act.prev'), () => again('page', d.page - 1), 's', { id: 'prev', disabled: d.page <= 1 }), h('span', { class: 'num small' }, t('member.page', { page: d.page, pages: d.pages })), btn(t('act.next'), () => again('page', d.page + 1), 's', { id: 'next', disabled: d.page >= d.pages })]))
  },
}

// ---------- proxies and who came ----------
const NEW = { id: null, proxy: null, attend: null, shown: { proxy: 100, attend: 100 } }
const freshProxy = () => ({ principal: '', holder: '', relation: 'member', paper: true })
const freshAttend = () => ({ name: '', no: '', how: 'direct', role: 'member' })
const STATE_KIND = { ok: 'ok', review: 'wait', revoked: '', unused: '', guest: '', holder: 'board', same: '', auditor: '', dropped: '' }
const proxyFields = () => [
  { key: 'principal', label: t('record.principal') }, { key: 'principal_no', label: t('record.principal_no') }, { key: 'holder', label: t('record.holder') }, { key: 'holder_no', label: t('record.holder_no') },
  { key: 'relation', label: t('record.relation'), type: 'select', options: ['member', 'family', 'unknown'].map((k) => [k, t(`record.${k}`)]) }, { key: 'paper', label: t('record.paper'), type: 'tick' },
  { key: 'given_date', label: t('record.given_date'), type: 'date' }, { key: 'given_time', label: t('record.given_time'), type: 'time' },
  { key: 'revoked', label: t('record.revoked'), type: 'tick' }, { key: 'revoked_on', label: t('record.revoked_on'), type: 'date', show: (r) => r.revoked }, { key: 'memo', label: t('record.memo'), type: 'area' },
]
const attendFields = () => [
  { key: 'name', label: t('record.name') }, { key: 'no', label: t('record.no') }, { key: 'how', label: t('record.how'), type: 'select', options: ['direct', 'proxy'].map((k) => [k, t(`record.${k}`)]) },
  { key: 'role', label: t('record.role'), type: 'select', options: [['member', t('record.member')], ['guest', t('record.guest')]] }, { key: 'memo', label: t('record.memo'), type: 'area' },
]
const stateText = (s) => t(`record.${s === 'holder' ? 'holder_here' : s}`)
/** Saves the line above the list and goes back to its first field, ready for the next. */
async function addRecord(what, first) {
  const row = NEW[what]
  const need = what === 'proxy' ? [['principal', 'proxy-principal'], ['holder', 'proxy-holder']] : [['name', 'attend-name']]
  const lacks = need.find(([k]) => !row[k].trim())
  if (lacks) return byId(lacks[1])?.focus()
  const out = await change(async () => { const got = await call('row.save', { what, meeting: U.id, row }); NEW[what] = what === 'proxy' ? { ...freshProxy(), relation: row.relation } : { ...freshAttend(), how: row.how }; TYPED.field = null; return got })
  if (out) byId(first)?.focus()
}
STEPS.records = {
  load: (meeting) => call('records.list', { meeting }),
  dirty: () => !!(NEW.proxy?.principal || NEW.proxy?.holder || NEW.attend?.name),
  left() { NEW.id = null },
  draw(d) {
    if (NEW.id !== U.id) Object.assign(NEW, { id: U.id, proxy: freshProxy(), attend: freshAttend(), shown: { proxy: 100, attend: 100 } })
    const text = (what, key, id, label) => field(label, input(NEW[what][key], { id, maxlength: /no$/.test(key) ? 30 : 100, oninput: (e) => { NEW[what][key] = e.target.value } }))
    const pick = (what, key, options, label) => field(label, select(NEW[what][key], options.map((k) => [k, t(`record.${k}`)]), { id: `${what}-${key}`, onchange: (e) => { NEW[what][key] = e.target.value } }))
    const adder = (what, first, last, ...inside) => !locked() && h('form', { class: 'adder', onsubmit: (e) => { e.preventDefault(); addRecord(what, first) } }, inside, h('div', { class: 'line end' }, last, h('span', { class: 'gap' }), h('button', { type: 'submit', class: 'btn main', id: `add-${what}` }, t('act.add'))))
    const rows = (what, all, line, edit) => [h('ul', { class: 'recs' }, all.slice(0, NEW.shown[what]).map((r) => h('li', { 'data-id': `${what}-${r.id}` },
      h('div', { class: 'who' }, line(r)), chip(stateText(r.state), STATE_KIND[r.state]), !locked() && btn(t('act.edit'), () => edit(r), 's', { 'aria-label': `${t('act.edit')}: ${r.principal ?? r.name}` })))),
      all.length > NEW.shown[what] && btn(t('act.more'), () => { NEW.shown[what] += 100; redraw() }, 's quiet', { id: `more-${what}` })]
    const card = (what, title, all, hint, ...inside) => h('section', { class: 'card' }, h('header', {}, h('h2', {}, title, ' ', h('span', { class: 'num dim' }, comma(all.length))), !locked() && btn(t('record.import'), () => openBring({ what }), 's', { id: `import-${what}` })), h('p', { class: 'dim small' }, hint), inside)
    const allowed = M.meeting.rules.proxy_kinds.includes(M.meeting.kind)
    return h('div', { class: 'two' },
      card('proxy', t('record.proxies'), d.proxies, t('record.proxy_means'), !allowed && note('wait', t('record.not_allowed')),
        adder('proxy', 'proxy-principal', tick(t('record.paper'), NEW.proxy.paper, (v) => { NEW.proxy.paper = v }, { id: 'proxy-paper' }), text('proxy', 'principal', 'proxy-principal', t('record.principal')), text('proxy', 'holder', 'proxy-holder', t('record.holder')), pick('proxy', 'relation', ['member', 'family', 'unknown'], t('record.relation'))),
        d.proxies.length ? rows('proxy', d.proxies, (r) => [h('b', {}, r.principal, ' ', h('span', { class: 'dim num' }, r.member?.no || r.principal_no)), h('span', { class: 'dim small' }, [t('record.to', { name: r.holder }), t(`record.${r.relation}`), !r.paper && t('record.no_paper')].filter(Boolean).join(' · '))], (r) => editRow({ what: 'proxy', row: r, title: t('record.edit_proxy'), fields: proxyFields() })) : empty(t('record.proxy_empty'))),
      card('attend', t('record.attends'), d.attends, t('record.name_means'),
        adder('attend', 'attend-name', tick(t('record.guest'), NEW.attend.role === 'guest', (v) => { NEW.attend.role = v ? 'guest' : 'member' }, { id: 'attend-guest' }), text('attend', 'name', 'attend-name', t('record.name')), text('attend', 'no', 'attend-no', t('record.no')), pick('attend', 'how', ['direct', 'proxy'], t('record.how'))),
        d.attends.length ? rows('attend', d.attends, (r) => [h('b', {}, r.name, ' ', h('span', { class: 'dim num' }, r.member?.no || r.no)), h('span', { class: 'dim small' }, [t(`record.${r.how}`), r.memo].filter(Boolean).join(' · '))], (r) => editRow({ what: 'attend', row: r, title: t('record.edit_attend'), fields: attendFields() })) : empty(t('record.attend_empty'))))
  },
}

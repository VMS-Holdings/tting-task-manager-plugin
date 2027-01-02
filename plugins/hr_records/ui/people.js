// The list of people on the day, with what narrows it down.
const PAGE = 200
const F = { find: '', status: '', org: '', post: '', rank: '', job: '', work: '', sort: 'name', down: false, shown: PAGE }
const picked = new Set()
const COLUMNS = ['name', 'status', 'org', 'post', 'rank', 'job', 'work', 'joined', 'tenure', 'number', 'email', 'phone', 'exit']
const STATUSES = ['active', 'probation', 'leave', 'planned', 'left']
const HERE = ['active', 'probation', 'leave']

const peopleShell = () => [h('div', { id: 'people-filters' }), h('div', { id: 'people-sum' }), h('div', { id: 'people-table' }), h('div', { id: 'people-more' }), h('div', { id: 'people-picked' })]

const findBox = h('input', { type: 'text', id: 'people-find', autocomplete: 'off', oninput: () => { F.find = findBox.value; F.shown = PAGE; paint('view') } })
function matching() {
  const q = F.find.trim().toLowerCase(), orgs = F.org ? under(Number(F.org)) : null
  const base = S.people.filter((p) =>
    (!q || [p.name, p.number, p.email].some((x) => x?.toLowerCase().includes(q)))
    && (!orgs || orgs.has(p.org)) && ['post', 'rank', 'job', 'work'].every((k) => !F[k] || p[k] === F[k]))
  return { base, rows: base.filter((p) => F.status === 'every' || (F.status ? p.status === F.status : HERE.includes(p.status))) }
}
const cellText = {
  status: (p) => p.status_text, org: (p) => p.org_path || '', work: (p) => p.work ? t('work.' + p.work) : '',
  joined: (p) => p.joined ?? '', exit: (p) => p.exit ?? '', tenure: (p) => p.tenure ?? -1,
}
function sorted(rows) {
  const collate = new Intl.Collator(lang, { numeric: true }), val = cellText[F.sort] ?? ((p) => p[F.sort] ?? '')
  const by = (a, b) => {
    const [x, y] = [val(a), val(b)]
    // Empty ones stay at the end whichever way it is sorted.
    if ((x === '' || x === -1) !== (y === '' || y === -1)) return x === '' || x === -1 ? 1 : -1
    const n = typeof x === 'number' ? x - y : collate.compare(x, y)
    return (F.down ? -n : n) || collate.compare(a.name, b.name)
  }
  return [...rows].sort(by)
}
const narrowed = () => !!(F.find.trim() || F.status || F.org || F.post || F.rank || F.job || F.work)
function resetPeople() {
  Object.assign(F, { find: '', status: '', org: '', post: '', rank: '', job: '', work: '', shown: PAGE })
  findBox.value = ''
  paint('view')
}

function drawPeople() {
  const { base, rows } = matching(), all = sorted(rows), some = all.slice(0, F.shown), cards = isList()
  for (const id of picked) if (!person(id)) picked.delete(id)
  findBox.placeholder = t('people.search')
  findBox.setAttribute('aria-label', t('people.search'))
  const set = (k) => (v) => { F[k] = v; F.shown = PAGE; paint('view') }
  const pickOne = (k, options) => h('label', { class: 'filter' }, h('span', {}, t('field.' + k)), select(F[k], [['', t('people.all')], ...options], set(k), { id: 'filter-' + k }))
  const words = (k) => S.values[k].length > 0 && pickOne(k, S.values[k].map((v) => [v, v]))
  put('people-filters', h('div', { class: 'filters' }, findBox,
    h('label', { class: 'filter' }, h('span', {}, t('field.status')), select(F.status, [['', t('people.status_all')], ['every', t('people.status_every')], ...STATUSES.map((s) => [s, t('status.' + s)])], set('status'), { id: 'filter-status' })),
    pickOne('org', orgOpts()), words('post'), words('rank'), words('job'), pickOne('work', WORKS.filter((w) => F.work === w || S.people.some((p) => p.work === w)).map((w) => [w, t('work.' + w)])),
    narrowed() && btn(t('people.reset'), resetPeople, 'quiet', { id: 'people-reset' })))
  const count = (s) => base.filter((p) => p.status === s).length
  put('people-sum', h('p', { class: 'sum num' }, h('b', {}, t('people.found', { n: rows.length })), STATUSES.map((s) => [s, count(s)]).filter(([, n]) => n).map(([s, n]) => h('span', { class: 'dim' }, `${t('status.' + s)} ${comma(n)}`))))
  const list = byId('people-table')
  list.className = cards ? 'cards' : 'scroller'
  if (!rows.length) list.replaceChildren(h('div', { class: 'empty' }, h('p', {}, t('people.none')), narrowed() && btn(t('people.reset'), resetPeople)))
  else list.replaceChildren(cards ? h('ul', {}, some.map(personCard)) : table(some, rows))
  put('people-more', all.length > some.length && btn(t('common.more', { n: Math.min(PAGE, all.length - some.length) }), () => { F.shown += PAGE; paint('view') }, '', { id: 'more-people' }))
  put('people-picked', picked.size > 0 && h('div', { class: 'picked', role: 'status' }, h('b', { class: 'num' }, t('people.picked', { n: picked.size })), h('span', { class: 'gap' }),
    btn(t('people.unpick'), () => { picked.clear(); paint('view') }, 'quiet', { id: 'unpick' }),
    btn(t('people.write'), () => openHand({ kind: 'change', people: [...picked] }), 'accent', { id: 'write-picked' })))
}
const pickBox = (p) => h('input', { type: 'checkbox', checked: picked.has(p.id), 'data-pick-person': p.id, 'aria-label': t('people.pick', { name: p.name }), onchange: (e) => { e.target.checked ? picked.add(p.id) : picked.delete(p.id); paint('view') } })
const nameBtn = (p) => h('button', { type: 'button', class: 'name strong', 'data-person': p.id, onclick: () => openPerson(p.id) }, p.name)
function table(some, rows) {
  const every = rows.every((p) => picked.has(p.id))
  const head = (k) => h('th', { scope: 'col', class: 'c-' + k, 'aria-sort': F.sort === k ? (F.down ? 'descending' : 'ascending') : null },
    h('button', { type: 'button', class: 'sort', 'data-sort': k, title: k === 'tenure' ? t('help.tenure') : t('people.sort', { field: t('field.' + k) }), onclick: () => { F.down = F.sort === k && !F.down; F.sort = k; paint('view') } }, t('field.' + k), F.sort === k && svg(F.down ? 'sink' : 'up', 12)))
  const cell = {
    name: (p) => nameBtn(p), status: (p) => [statusTag(p), marksOf(p)], org: (p) => [p.org_path || h('span', { class: 'dim' }, t('hand.no_org')), p.lead && [' ', tag(t('field.lead'))]],
    joined: (p) => p.joined && dayText(p.joined), exit: (p) => p.exit && dayText(p.exit), tenure: (p) => tenureText(p.tenure), work: (p) => cellText.work(p),
  }
  return h('table', {}, h('thead', {}, h('tr', {},
    h('th', { class: 'c-pick' }, h('input', { type: 'checkbox', id: 'pick-all', checked: every, 'aria-label': t('people.pick_all'), onchange: (e) => { for (const p of rows) e.target.checked ? picked.add(p.id) : picked.delete(p.id); paint('view') } })), COLUMNS.map(head))),
  h('tbody', {}, some.map((p) => h('tr', { class: picked.has(p.id) ? 'on' : '', 'data-id': p.id }, h('td', { class: 'c-pick' }, pickBox(p)), COLUMNS.map((k) => h('td', { class: 'c-' + k }, cell[k] ? cell[k](p) : p[k]))))))
}
const personCard = (p) => h('li', { class: 'pcard' + (picked.has(p.id) ? ' on' : ''), 'data-id': p.id }, pickBox(p), h('div', {},
  h('p', { class: 'line1' }, nameBtn(p), p.status !== 'active' && statusTag(p), marksOf(p), p.lead && tag(t('field.lead'))),
  h('p', {}, joined(p.org_path || t('hand.no_org'), p.post, p.rank, p.job)),
  h('p', { class: 'sub num' }, joined(p.work && t('work.' + p.work), `${t('field.joined')} ${dayText(p.joined)}`, tenureText(p.tenure), p.number, p.email, p.phone))))

async function exportPeople() {
  if (!await confirmAsk(t('people.export_title'), t('people.export_body'), t('people.export_do'))) return
  exportFile({ what: 'people', date: S.date, ids: sorted(matching().rows).map((p) => p.id) })
}

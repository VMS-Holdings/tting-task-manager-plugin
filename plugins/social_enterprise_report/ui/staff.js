// The staff list and what is counted from it: the table, the box of one person, a workbook that is read in, and the people of the
// personnel records.

/** What the list shows. `id`: the report it was read for. `link`: the answer of the personnel records, null while it is not there. */
const CREW = { id: null, q: '', filter: 'all', pages: 1, rows: [], total: 0, all: 0, link: null, turn: 0 }
const STAFF_PAGE = 100
const SECRET = { 'data-tting-private': true }
/** Columns that have to be filled in for everybody who is counted, as the server checks them. An empty one is typed in the table. */
const STAFF_COLS = [
  { key: 'birth', kind: 'date', width: 132, private: true }, { key: 'gender', kind: 'code:gender', width: 56 }, { key: 'group', kind: 'code:group', width: 132, private: true }, { key: 'job', kind: 'code:job', width: 100 },
  { key: 'joined', kind: 'date', width: 132 }, { key: 'hours', kind: 'hours', width: 84, typed: true }, { key: 'wage', kind: 'money', width: 124, typed: true }, { key: 'form', kind: 'code:form', width: 96 },
  { key: 'social_job', kind: 'code:social_job', width: 132 }, { key: 'other_support', kind: 'code:other_support', width: 108 }, { key: 'left', kind: 'date', width: 112, free: true },
]
const dayText = (s) => new Intl.DateTimeFormat(lang, { year: 'numeric', month: '2-digit', day: '2-digit' }).format(asDate(s))
const staffName = (key) => (key === 'hours' ? t('list.hours') : key === 'wage' ? t('list.wage') : label(`staff.${key}`))

// ---------- reading ----------
AFTER.staff = async () => {
  if (CREW.id !== U.id) Object.assign(CREW, { id: U.id, q: '', filter: 'all', pages: 1, rows: [], total: 0, all: 0, link: null })
  await readStaff()
  if (!CREW.link) askLink()
}
async function readStaff() {
  const mine = ++CREW.turn
  const { id, q, filter, pages } = CREW
  const got = await Promise.all(Array.from({ length: pages }, (_, i) => call('staff', { id, q, filter, from: i * STAFF_PAGE })))
  if (mine !== CREW.turn || id !== CREW.id) return
  Object.assign(CREW, { rows: got.flatMap((g) => g.rows), total: got[0].total, all: got[0].all })
}
/** The other plugin may take seconds, so the list is there first. */
async function askLink() {
  const { id } = CREW
  CREW.link = { none: true }
  try { const a = await call('link.staff', { id }); if (id === CREW.id) CREW.link = a } catch (e) { console.error(e) }
  if (id === U.id && U.at === 'staff' && (!CREW.link.none || CREW.link.update)) draw()
}
/** Finds people again without touching the field that is typed in: a syllable may still be open in it. */
let finding = null
function findStaff(set, wait = 0) {
  Object.assign(CREW, set, { pages: 1 })
  U.picked.staff?.clear()
  clearTimeout(finding)
  finding = setTimeout(() => readStaff().then(redrawList, sayError), wait)
}
function redrawList() {
  if (!byId('staff-list')) return
  const x = document.querySelector('#staff-list .scroll')?.scrollLeft ?? 0
  put('staff-list', staffList())
  showHeld(byId('staff-list'))
  document.querySelector('#staff-list .scroll')?.scrollTo(x, 0)
}

// ---------- the tab ----------
TABS.staff = () => [staffSums(), staffLines()]

/** The share this type of certificate asks for, in percent, and of whom. */
function staffNeed() {
  const type = val('company.cert_type')
  if (type === 'job') return { need: 30, key: 'staff.ratio' }
  if (type === 'mixed') return { need: 20, key: 'staff.ratio' }
  if (type === 'local_a' && val('company.local_basis') === 'jobs') return { need: 20, key: 'staff.local_ratio', local: true }
  return { need: null, key: 'staff.ratio' }
}
function staffSums() {
  const c = R.calc
  const { need, key, local } = staffNeed()
  const ratio = c[key]
  const met = need == null || ratio == null ? null : ratio >= need * 10
  const cell = (who, k, show, missing) => h('td', { class: 'n' }, calcBtn(`staff.${who}.${k}`, show(c[`staff.${who}.${k}`])), missing > 0 && h('div', { class: 'hint' }, t('list.without', { n: missing })))
  const row = (who) => h('tr', { class: who === 'all' ? 'sum' : '' }, h('th', { scope: 'row', class: 'plain' }, t(`list.${who}`)), ['n', 'own', 'paid', 'other'].map((k) => cell(who, k, won)),
    cell(who, 'wage', won, c[`staff.${who}.no_wage`]), cell(who, 'hours', hours, c[`staff.${who}.no_hours`]))
  const early = !R.head.sample && S.today < `${R.head.year}-12-31`
  return section('staff', { title: t('list.sums') },
    h('div', { class: 'scroll' }, h('table', { class: 'staff-sums' }, h('thead', {}, h('tr', {}, h('th', {}, t('list.kind')), ['n', 'own', 'paid', 'other', 'wage', 'hours'].map((k) => h('th', { class: 'n' }, t(`list.col.${k}`))))), h('tbody', {}, ['weak', 'rest', 'all'].map(row)))),
    h('div', { class: 'bar-row ratio' }, bar((ratio ?? 0) / 1000, need == null ? null : need / 100, met), h('span', { class: 'big' }, calcBtn(key, pct(ratio))),
      h('span', { class: 'hint' }, [local ? t('list.ratio_local') : t('list.ratio', { weak: c['staff.weak.n'], all: c['staff.all.n'] }), need != null && t('list.need', { type: code('cert_type', val('company.cert_type')), need }), local && c['staff.local_unknown'] > 0 && t('list.unknown', { n: c['staff.local_unknown'] })].filter(Boolean).join(' · '))),
    early && h('p', { class: 'hint' }, t('list.early', { date: dateText(`${R.head.year}-12-31`) })))
}

const upButton = (cls = '') => btn([icon('up'), t('list.up')], openRoster, cls, { id: 'roster-up' })
const addButton = () => btn([icon('plus'), t('list.add')], () => openPerson(null), '', { id: 'add-staff' })
const lastButton = () => R.last && btn(t('last.get'), () => fromLast('staff', CREW.all > 0), '', { id: 'staff-last' })
/** Only when there is somebody who is not on the list yet. */
function linkButton() {
  const people = (CREW.link?.people ?? []).filter((p) => !p.there)
  return people.length > 0 && btn(t('list.link', { n: people.filter((p) => p.on).length }), openLink, '', { id: 'staff-link' })
}
const linkTooOld = () => CREW.link?.update && h('p', { class: 'note', id: 'staff-update', style: 'margin-bottom:10px' }, t('list.link_update'))
async function blankForm() {
  try { if (await saveOut(await call('export', { id: IN?.id ?? U.id, what: 'blank' }))) say(t('list.form_note')) } catch (e) { sayError(e) }
}
const clearStaff = () => change(async (id) => {
  const { n, token } = await call('lines.delete', { id, all: 'staff' })
  U.picked.staff?.clear()
  undoable(t('lines.gone', { n }), token)
}).catch(() => {})

function staffLines() {
  const [on, out, blank] = [R.calc['staff.all.n'], R.calc['staff.out'], R.checks.some((k) => k.id === 'staff_blank')]
  const st = [R.staff === 0 || blank ? 'blank' : 'full', R.staff === 0 ? t('list.nobody') : t('list.counted', { on, out })]
  if (R.staff === 0) {
    return section('roster', { title: t('list.roster'), state: st }, linkTooOld(),
      h('div', { class: 'start' }, h('p', {}, t('list.empty')), h('div', { class: 'row wrap' }, upButton('edge'), linkButton(), lastButton(), addButton(), btn([icon('down'), t('list.form')], blankForm, 'quiet', { id: 'staff-form' }))))
  }
  const filter = h('select', { id: 'staff-filter', 'aria-label': t('list.filter'), onchange: (e) => findStaff({ filter: e.target.value }) }, ['all', 'counted', 'out', 'blank'].map((k) => h('option', { value: k }, t(`list.show.${k}`))))
  filter.value = CREW.filter
  return section('roster', { title: t('list.roster'), state: st }, linkTooOld(),
    h('div', { class: 'tools' }, h('input', { type: 'search', id: 'staff-q', 'aria-label': t('list.find'), placeholder: t('list.find'), autocomplete: 'off', value: CREW.q, oninput: (e) => { if (e.target.value !== CREW.q) findStaff({ q: e.target.value }, 200) } }), filter,
      h('span', { class: 'gap' }), upButton(), linkButton(), lastButton(), addButton(),
      icoBtn('more', t('list.more'), (e) => openMenu(e.currentTarget, [[[icon('down'), t('list.form')], blankForm], [[icon('trash'), t('list.clear')], clearStaff, { class: 'danger' }]]), { id: 'staff-more' })),
    h('div', { id: 'staff-list' }, staffList()))
}

function staffList() {
  if (!CREW.rows.length) return [h('div', { class: 'none' }, h('span', {}, t('list.none')), btn(t('list.show_all'), async () => { findStaff({ q: '', filter: 'all' }); byId('staff-q').value = ''; byId('staff-filter').value = 'all' }))]
  const cols = STAFF_COLS
  const head = h('tr', {}, h('th', { class: 'n s1' }, t('list.no')), h('th', { class: 's2' }, pickBox('staff', CREW.rows.map((l) => l.id), t('lines.pick_all'))), h('th', { class: 's3' }, label('staff.name')),
    cols.map((c) => h('th', { class: c.typed ? 'n' : '', style: `min-width:${c.width}px` }, staffName(c.key))), h('th', { style: 'min-width:130px' }, t('list.state')), h('th', { 'aria-label': t('list.detail') }))
  return [
    h('div', { class: 'row found-line' }, h('span', { class: 'hint' }, CREW.total === CREW.all ? t('list.total', { n: CREW.all }) : t('list.found', { n: CREW.total, all: CREW.all })), pickedActs('staff')),
    h('div', { class: `scroll${CREW.rows.length > 14 ? ' tall' : ''}` }, h('table', { class: 'lines edit staff', id: 'lines-staff' }, h('thead', {}, head), h('tbody', {}, CREW.rows.map(personRow)))),
    CREW.rows.length < CREW.total && h('div', { class: 'row more-line' }, btn(t('list.next', { n: Math.min(STAFF_PAGE, CREW.total - CREW.rows.length) }), () => { CREW.pages++; readStaff().then(redrawList, sayError) }, '', { id: 'staff-next' }), h('span', { class: 'hint num' }, `${comma(CREW.rows.length)} / ${comma(CREW.total)}`)),
  ]
}
function personRow(l) {
  const cell = (c) => {
    const v = l.data[c.key]
    const asks = v == null && !c.free && (!l.out || c.key === 'joined')
    const secret = c.private ? SECRET : {}
    if (!c.typed && !asks) return h('td', { class: 'pad', ...secret }, v == null ? '' : c.kind === 'date' ? dayText(v) : code(c.kind.slice(5), v))
    return h('td', { class: asks ? 'asks' : '', ...secret }, inputFor(c.kind, v, (x, el, was) => saveCells('staff', l, { [c.key]: x }, { [c.key]: was }, el), { hold: cellOf(l.id, c.key), 'aria-label': `${l.data.name} ${label(`staff.${c.key}`)}`, 'data-col': c.key, placeholder: asks ? t('empty') : null }))
  }
  const clash = lineClash('staff', l, clashText)
  const wide = STAFF_COLS.length + 5
  return [h('tr', { 'data-id': l.id, class: l.out ? 'out' : '', ondblclick: (e) => { if (!e.target.closest('input, select, button')) openPerson(l) } },
    h('td', { class: 'n s1' }, comma(l.no)), h('td', { class: 's2' }, pickBox('staff', [l.id], `${l.data.name} ${t('lines.pick')}`)), h('td', { class: 's3' }, h('button', { type: 'button', class: 'open', onclick: () => openPerson(l) }, l.data.name)),
    STAFF_COLS.map(cell), h('td', { class: 'pad' }, personState(l)), h('td', { class: 'pad' }, btn(t('list.detail'), () => openPerson(l), 'quiet', { 'aria-label': `${l.data.name} ${t('list.detail')}` }))),
  clash && h('tr', {}, h('td', { colspan: wide }, clash))]
}
function personState(l) {
  const why = l.out === 'left' ? t('list.out.left', { date: dateText(l.data.left, true) }) : l.out ? t(`list.out.${l.out}`) : null
  return [why ? h('span', {}, why) : l.blank ? state('blank') : h('span', {}, t('list.in')),
    !l.out && !l.weak && l.data.group && l.data.group !== 'none' && h('div', { class: 'hint' }, t('list.as_rest')),
    l.origin === 'last' && h('div', { class: 'last' }, t('list.last'), linkBtn(t('last.keep'), act((id) => call('keep', { id, lines: [l.id] })), { 'aria-label': `${l.data.name}: ${t('last.keep')}` }))]
}
const STAFF_KINDS = { name: 'text', birth: 'date', gender: 'code:gender', group: 'code:group', group_since: 'date', job: 'code:job', joined: 'date', left: 'date', hours: 'hours', wage: 'money', wage_from: 'code:wage_from', form: 'code:form', social_job: 'code:social_job', other_support: 'code:other_support', local: 'flag', excluded: 'code:excluded' }
const staffShown = (key, v) => (STAFF_KINDS[key] === 'hours' ? hours(v) : shown(STAFF_KINDS[key], v))
const staffDiff = (a, b) => Object.keys(STAFF_KINDS).filter((k) => JSON.stringify(a[k] ?? null) !== JSON.stringify(b[k] ?? null))
const clashText = (now, mine) => staffDiff(now, mine).map((k) => `${label(`staff.${k}`)} ${staffShown(k, now[k] ?? null)}`).join(', ')

// ---------- one person ----------
/** The person in the box. `of`: the report it was opened in, also when the screen has gone to another. `was`: the data it was opened with. `now`: what somebody else saved meanwhile. */
let PERSON = null
function openPerson(l, key = null, of = { id: U.id, local: val('company.cert_type') === 'local_a' && val('company.local_basis') === 'jobs' }) {
  const data = { wage_from: 'payroll', ...l?.data }
  PERSON = { of, line: l?.id ?? null, rev: l?.rev, origin: l?.origin, was: { ...data }, data, now: null, gone: false, bad: '', busy: false }
  openBox({ title: l ? t('list.person', { name: l.data.name }) : t('list.new'), big: true, body: personBody, foot: personFoot, onclose: () => { PERSON = null },
    dirty: () => !!PERSON && (staffDiff(PERSON.data, PERSON.was).length > 0 || (TYPED.field && byId('box').contains(TYPED.field))) })
  if (key) byId(`one-${key}`)?.focus()
}
function personBody() {
  const d = PERSON.data
  const off = PERSON.now ? staffDiff(PERSON.now.data, d) : []
  const field = (key, { hint, redraw, secret, options } = {}) => {
    const input = inputFor(STAFF_KINDS[key], d[key] ?? null, (v, el) => { d[key] = v; wrongAt(el, ''); if (redraw) redrawBox() }, { id: `one-${key}`, hold: `box/${key}`, 'aria-describedby': hint ? `oneh-${key}` : null, options, ...(secret ? SECRET : {}) })
    // Choosing a kind of person draws the box again before a name that is still typed has been handed over.
    if (key === 'name') input.addEventListener('input', () => { d.name = input.value.trim() || null })
    if (key === 'excluded') input.options[0].textContent = t('list.not_out')
    const under = [hint && h('p', { class: 'hint', id: `oneh-${key}` }, hint), off.includes(key) && h('p', { class: 'state look' }, icon('ask', 14, 2.6), t('list.other', { now: staffShown(key, PERSON.now.data[key] ?? null) }))]
    if (STAFF_KINDS[key] === 'flag') return h('div', { class: 'field' }, h('span', { class: 'label' }, t('list.lives')), h('label', { class: 'tick' }, input, label(`staff.${key}`)), under)
    return h('div', { class: `field${off.includes(key) ? ' off' : ''}` }, h('label', { for: `one-${key}` }, label(`staff.${key}`)), input, under)
  }
  const grouped = d.group && d.group !== 'none'
  return [
    PERSON.gone && h('div', { class: 'clash', role: 'alert' }, h('span', {}, t('clash.gone')), btn(t('clash.as_new'), () => { PERSON.line = null; PERSON.gone = false; savePerson() })),
    PERSON.now && h('div', { class: 'clash', role: 'alert' }, h('span', {}, t('list.changed')), btn(t('clash.theirs'), () => { Object.assign(PERSON, { rev: PERSON.now.rev, data: { ...PERSON.now.data }, was: { ...PERSON.now.data }, now: null }); redrawBox() }), btn(t('clash.mine'), () => { PERSON.rev = PERSON.now.rev; PERSON.now = null; savePerson() })),
    PERSON.origin === 'plugin' && h('p', { class: 'note' }, t('list.from_link')),
    h('div', { class: 'fields one-person', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.matches('input')) { e.preventDefault(); e.target.blur(); savePerson() } } },
      field('name'), field('birth', { secret: true }), field('gender'),
      field('group', { redraw: true, secret: true, hint: t('list.hint.group') }), grouped && field('group_since', { secret: true, hint: d.group === 'low_income' ? t('list.hint.low_income') : t('list.hint.group_since') }), PERSON.of.local && field('local'), field('job'),
      field('joined', { hint: t('list.hint.joined') }), field('left', { hint: t('list.hint.left') }), field('hours'),
      field('wage', { hint: t('list.hint.wage') }), field('wage_from', { hint: t('list.hint.wage_from') }), field('form', { hint: t('list.hint.form') }),
      field('social_job'), field('other_support'), field('excluded', { hint: t('list.hint.excluded') })),
  ]
}
const personFoot = () => [PERSON.line && btn([icon('trash'), t('list.remove')], () => { const { line, of } = PERSON; closeBox(true); removeLines([line], of.id) }, 'danger quiet'), h('span', { class: 'gap' }), h('span', { class: 'wrong', role: 'alert' }, PERSON.bad),
  !PERSON.line && !PERSON.gone && btn(t('list.save_more'), () => savePerson(true), '', { disabled: PERSON.busy }), btn(t('list.save'), () => savePerson(), 'go', { id: 'person-save', disabled: PERSON.busy })]
/** `more`: the box stays for the next person. */
async function savePerson(more = false) {
  const one = PERSON
  // A value that could not be read stays in its field and is not left behind unsaid.
  const wrong = byId('box').querySelector('.field > .wrong')
  if (one.busy || wrong) return wrong?.parentElement.querySelector('input').focus()
  Object.assign(one, { busy: true, bad: '' })
  redrawBox()
  try {
    const out = await change(() => (one.line ? call('line.set', { line: one.line, rev: one.rev, data: one.data }) : call('line.add', { id: one.of.id, kind: 'staff', data: one.data })), { quiet: true, id: one.of.id })
    one.busy = false
    if (PERSON !== one) return
    if (out.clash) { one.now = out.clash; return redrawBox() }
    if (out.gone) { one.gone = true; return redrawBox() }
    closeBox(true)
    if (more) { await queue; openPerson(null, null, one.of) }
  } catch (e) {
    Object.assign(one, { busy: false, bad: errorText(e) })
    if (PERSON !== one) return
    redrawBox()
    const key = { 'bad.staff_name': 'name', 'bad.left_before': 'left' }[/bad\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]]
    if (key) { byId(`one-${key}`).setAttribute('aria-invalid', 'true'); byId(`one-${key}`).focus() }
  }
}

// ---------- the way to a person ----------
/** Goes through the pages of the server: a person can be behind what is on the screen. */
async function personOf(id) {
  for (let from = 0, all = 1; from < all; from += STAFF_PAGE) {
    const got = await call('staff', { id: U.id, q: '', filter: 'all', from })
    const l = got.rows.find((r) => r.id === id)
    if (l) return l
    all = got.total
  }
  return null
}
FIX.open_staff = async (id, key = null) => {
  try {
    const l = await personOf(id)
    await goTo('staff', { section: 'roster', line: id })
    if (l) openPerson(l, key)
  } catch (e) { sayError(e) }
}
FIX.staff = async (k) => {
  if (k.line) return FIX.open_staff(k.line, { staff_hours: 'hours', staff_new_wage: 'wage', staff_elder: 'group', staff_not_elder: 'group', staff_low_income: 'group_since', staff_twice: 'name' }[k.id])
  if (k.id !== 'staff_blank') return goTo('staff', { section: k.id === 'no_staff' ? 'roster' : 'staff' })
  if (CREW.id !== U.id) await AFTER.staff().catch(sayError)
  Object.assign(CREW, { q: '', filter: 'blank', pages: 1 })
  await readStaff().catch(sayError)
  await goTo('staff', { section: 'roster' })
  document.querySelector(`#staff-list .asks [data-col="${CSS.escape((k.vars.field ?? '').split('.')[1] ?? '')}"]`)?.focus()
}

// ---------- the people of the personnel records ----------
let LINKED = null
function openLink() {
  LINKED = { id: U.id, on: new Set(CREW.link.people.filter((p) => p.on).map((p) => p.outer)), busy: false }
  const { people, at, old } = CREW.link
  const tick = (p) => h('input', { type: 'checkbox', checked: LINKED.on.has(p.outer), disabled: p.there, 'aria-label': p.name, onchange: (e) => { e.target.checked ? LINKED.on.add(p.outer) : LINKED.on.delete(p.outer); redrawBox() } })
  openBox({ title: t('list.link_title'), body: () => [
    old && h('p', { class: 'note' }, t('list.link_old', { date: dateText(new Date(at).toLocaleDateString('sv')) })),
    h('p', { class: 'hint' }, t('list.link_note')),
    h('div', { class: 'scroll' }, h('table', { class: 'lines' }, h('thead', {}, h('tr', {}, h('th', { style: 'width:36px' }, h('span', { class: 'sr' }, t('lines.pick'))), h('th', {}, label('staff.name')), h('th', {}, label('staff.joined')), h('th', {}, label('staff.left')))),
      h('tbody', {}, people.map((p) => h('tr', { 'data-id': p.outer, class: p.there ? 'out' : '' }, h('td', {}, tick(p)), h('td', {}, h('b', {}, p.name), p.there && h('div', { class: 'hint' }, t('list.there'))), h('td', {}, p.joined ? dayText(p.joined) : NONE), h('td', {}, p.left ? dayText(p.left) : ''))))))],
  foot: () => [h('span', { class: 'gap' }), btn(t('list.link_go', { n: LINKED.on.size }), addLinked, 'go', { id: 'link-go', disabled: !LINKED.on.size || LINKED.busy })] })
}
async function addLinked() {
  LINKED.busy = true
  redrawBox()
  try {
    const out = await change((id) => call('link.staff.add', { id, people: [...LINKED.on] }), { id: LINKED.id })
    closeBox(true)
    CREW.link = null
    undoable(t('list.added', { n: out.added }), out.token)
  } catch { LINKED.busy = false; redrawBox() }
}

// ---------- a workbook ----------
const ROSTER = '.xlsx,.xlsm,.csv,.tsv'
const ROSTER_COLS = ['name', 'rrn', 'birth', 'gender', 'group', 'group_since', 'job', 'joined', 'left', 'hours', 'wage', 'form', 'social_job', 'other_support', 'local']
/** What is read in. `open`: the answer of the server. `hand`: what the person chose, which the model does not change. */
let IN = null
const columnName = (f) => (f === 'rrn' ? t('roster.rrn') : label(`staff.${f}`))
function openRoster() {
  IN = { id: U.id, staff: R.staff, turn: 0, name: '', token: null, open: null, map: {}, jobs: {}, hand: new Set(), replace: false, dry: null, bad: '', part: null, matching: false, by: '', saving: false, all: false }
  openBox({ title: t('list.up'), big: true, body: rosterBody, foot: rosterFoot, dirty: () => !!IN?.open, onclose: () => { IN = null } })
}
/** A field for files that stays in the page, and the button that opens it. */
function fileButton(id, name, accept, take, { cls = '', many = false, ...attrs } = {}) {
  const input = h('input', { type: 'file', id, accept, multiple: many, hidden: true, onchange: () => { const files = [...input.files]; input.value = ''; if (files.length) take(many ? files : files[0]) } })
  return [input, btn([icon('file'), name], () => input.click(), cls, attrs)]
}
/** Lets files fall on an element. */
function dropOn(el, take) {
  const over = (on) => (e) => { if (!e.dataTransfer?.types.includes('Files')) return; e.preventDefault(); e.stopPropagation(); el.classList.toggle('over', on) }
  el.addEventListener('dragover', over(true))
  el.addEventListener('dragleave', over(false))
  el.addEventListener('drop', (e) => { over(false)(e); const files = [...(e.dataTransfer?.files ?? [])]; if (files.length) take(files) })
  return el
}
// A file beside its place would make the window open it.
for (const kind of ['dragover', 'drop']) addEventListener(kind, (e) => { if (e.dataTransfer?.types.includes('Files')) e.preventDefault() })

/** The server's words for a file it cannot read speak of pasting, which is not possible here. */
const rosterError = (e) => (String(e?.message ?? e).includes('error.file_kind') ? t('roster.kind') : errorText(e))
async function takeRoster(file) {
  const my = IN
  const turn = ++my.turn
  Object.assign(my, { name: file.name, open: null, token: null, bad: '', part: 0, dry: null, matching: false })
  redrawBox()
  try {
    const { token } = await sendFile(file, (p) => { my.part = p; const el = byId('roster-part'); if (el) el.textContent = pct(Math.round(p * 1000)) })
    if (IN !== my || turn !== my.turn) return
    my.token = token
    await openSheet({})
  } catch (e) { if (IN === my) { Object.assign(my, { part: null, bad: rosterError(e) }); redrawBox() } }
}
async function openSheet({ sheet, head }) {
  const my = IN
  const turn = ++my.turn
  Object.assign(my, { bad: '', dry: null, matching: false })
  try {
    const open = await call('roster.open', { token: my.token, sheet, head })
    if (IN !== my || turn !== my.turn) return
    Object.assign(my, { open, part: null, by: '', hand: new Set(), map: Object.fromEntries(open.columns.filter((c) => c.field).map((c) => [c.i, c.field])), jobs: Object.fromEntries(open.jobs.filter((j) => j.job).map((j) => [j.text, j.job])) })
    my.jobCol = Object.keys(my.map).find((k) => my.map[k] === 'job')
    redrawBox()
    if (open.head == null) return
    countRoster()
    if (open.columns.some((c) => !c.field) || open.jobs.some((j) => !j.job)) matchRoster()
  } catch (e) { if (IN === my) { Object.assign(my, { part: null, bad: rosterError(e) }); redrawBox() } }
}
/** The model looks at what the tables do not know. What the person has chosen meanwhile stays. */
async function matchRoster() {
  const my = IN
  const { turn } = my
  my.matching = true
  redrawBox()
  let out = null
  try { out = await call('roster.match', { token: my.token, sheet: my.open.sheet, head: my.open.head }) } catch (e) { console.error(e) }
  if (IN !== my || turn !== my.turn || !my.matching) return
  my.matching = false
  my.by = out?.by === 'model' ? 'model' : 'rules'
  if (out?.by === 'model') {
    for (const [i, f] of Object.entries(out.map)) if (!my.hand.has(`c${i}`) && !Object.values(my.map).includes(f)) my.map[i] ??= f
    for (const [text, job] of Object.entries(out.jobs)) if (!my.hand.has(`j${text}`)) my.jobs[text] = job
    readJobs()
    countRoster()
  }
  redrawBox()
}
/** Another column holds the jobs now: the names in it are read again. */
async function readJobs() {
  const my = IN
  const col = Object.keys(my.map).find((k) => my.map[k] === 'job')
  if (col === my.jobCol) return
  my.jobCol = col
  let jobs = []
  try { if (col != null) jobs = (await call('roster.open', { token: my.token, sheet: my.open.sheet, head: my.open.head, job_col: Number(col) })).jobs } catch (e) { console.error(e) }
  if (IN !== my || my.jobCol !== col) return
  my.open.jobs = jobs
  for (const j of jobs) if (j.job) my.jobs[j.text] ??= j.job
  countRoster()
  redrawBox()
}
const rosterArgs = () => ({ id: IN.id, token: IN.token, sheet: IN.open.sheet, head: IN.open.head, map: IN.map, jobs: IN.jobs, replace: IN.replace })
/** Counts what would come in, without saving. */
let counting = null
function countRoster() {
  const my = IN
  clearTimeout(counting)
  counting = setTimeout(async () => {
    if (IN !== my || !my.open) return
    const args = rosterArgs()
    const same = () => IN === my && JSON.stringify(args) === JSON.stringify(rosterArgs())
    try { const dry = await call('roster.save', { ...args, dry: true }); if (same()) Object.assign(my, { dry, bad: '' }) } catch (e) { if (same()) Object.assign(my, { dry: null, bad: errorText(e) }) }
    if (IN === my) redrawBox()
  }, 150)
}
function rosterBody() {
  const pick = (name, cls) => fileButton('roster-file', name, ROSTER, takeRoster, { cls, id: 'roster-pick' })
  if (!IN.open) {
    if (IN.part != null) return h('div', { class: 'wait' }, spin(), h('p', { role: 'status' }, t('roster.reading', { name: IN.name }), ' ', h('span', { id: 'roster-part', class: 'num' }, pct(Math.round(IN.part * 1000)))))
    return [dropOn(h('div', { class: 'drop' }, h('p', { class: 'lead' }, t('roster.drop')), h('div', { class: 'row wrap' }, pick(t('roster.pick'), 'edge'), btn([icon('down'), t('list.form')], blankForm, 'quiet')), h('p', { class: 'hint' }, t('roster.limits'))), (files) => takeRoster(files[0])),
      IN.bad && h('p', { class: 'wrong', role: 'alert' }, IN.bad), h('p', { class: 'note' }, t('roster.rrn_note'))]
  }
  const { open } = IN
  const sheet = open.sheets.length > 1 && h('label', { class: 'side-by' }, t('roster.sheet'), selectOf(open.sheets.map((n, i) => [String(i), n]), String(open.sheet), (v) => openSheet({ sheet: Number(v) }), { id: 'roster-sheet' }))
  const head = h('label', { class: 'side-by' }, t('roster.head'), selectOf([open.head == null && ['', t('pick')], ...open.first.map((_, i) => [String(i), t('roster.row', { n: i + 1 })]), open.head >= open.first.length && [String(open.head), t('roster.row', { n: open.head + 1 })]].filter(Boolean), open.head == null ? '' : String(open.head), (v) => v !== '' && openSheet({ sheet: open.sheet, head: Number(v) }), { id: 'roster-head' }))
  const top = h('div', { class: 'row wrap roster-top' }, h('b', { class: 'cut' }, IN.name), open.head != null && h('span', { class: 'hint' }, t('roster.rows', { n: open.rows })), h('span', { class: 'gap' }), sheet, head, pick(t('roster.other'), 'quiet'))
  if (open.head == null) {
    return [top, h('p', { class: 'note' }, t('roster.no_head')), IN.bad && h('p', { class: 'wrong', role: 'alert' }, IN.bad),
      h('div', { class: 'scroll', ...SECRET }, h('table', { class: 'lines' }, h('tbody', {}, open.first.map((r, i) => h('tr', {}, h('td', { style: 'width:120px' }, btn(t('roster.is_head', { n: i + 1 }), () => openSheet({ sheet: open.sheet, head: i }))), r.slice(0, 12).map((c) => h('td', {}, c)))))))]
  }
  return [top,
    h('div', { class: 'note', role: 'status' }, IN.matching ? [spin(), h('span', {}, t('roster.matching')), btn(t('mat.stop'), () => { IN.matching = false; redrawBox() }, '', { id: 'roster-stop' })] : h('span', {}, IN.by === 'model' ? t('roster.by_model') : IN.by === 'rules' ? t('roster.by_rules') : t('roster.sent')), h('span', { class: 'hint' }, t('roster.rrn_note'))),
    h('div', { class: 'pair roster' }, h('div', {}, h('h3', {}, t('roster.columns')), columnTable()), h('div', {}, open.jobs.length > 0 && [h('h3', {}, t('roster.jobs')), jobTable()], IN.staff > 0 && intoList(), countNode()))]
}
function selectOf(list, value, onchange, attrs = {}) {
  const el = h('select', { ...attrs, onchange: (e) => onchange(e.target.value) }, list.map(([v, l]) => h('option', { value: v }, l)))
  el.value = value
  return el
}
function columnTable() {
  const choose = (i) => (v) => {
    // One thing stands in one column: the other one gives it up.
    for (const [k, f] of Object.entries(IN.map)) if (v && f === v) { delete IN.map[k]; IN.hand.add(`c${k}`) }
    if (v) IN.map[i] = v; else delete IN.map[i]
    IN.hand.add(`c${i}`)
    readJobs()
    countRoster()
    redrawBox()
  }
  return h('table', { class: 'map' }, h('thead', {}, h('tr', {}, h('th', {}, t('roster.theirs')), h('th', { style: 'width:52%' }, t('roster.ours')))),
    h('tbody', {}, IN.open.columns.map((c) => h('tr', { 'data-id': `c${c.i}` }, h('td', {}, h('b', {}, c.name || t('roster.nameless', { n: c.i + 1 })), c.seen.length > 0 && h('div', { class: 'hint cut', ...SECRET }, c.seen.join(', '))),
      h('td', {}, selectOf([['', t('roster.skip')], ...ROSTER_COLS.map((f) => [f, columnName(f)])], IN.map[c.i] ?? '', choose(c.i), { class: IN.map[c.i] ? '' : 'faded', 'aria-label': `${c.name || c.i + 1} ${t('roster.ours')}` }))))))
}
const jobTable = () => h('table', { class: 'map' }, h('thead', {}, h('tr', {}, h('th', {}, t('roster.job_theirs')), h('th', { style: 'width:52%' }, label('staff.job')))),
  h('tbody', {}, IN.open.jobs.map((j) => h('tr', { 'data-id': `j${j.text}` }, h('td', {}, j.text), h('td', {}, selectOf([['', t('pick')], ...codeList('job')], IN.jobs[j.text] ?? '', (v) => { if (v) IN.jobs[j.text] = v; else delete IN.jobs[j.text]; IN.hand.add(`j${j.text}`); countRoster(); redrawBox() }, { 'aria-label': `${j.text} ${label('staff.job')}` }))))))
const intoList = () => h('fieldset', { class: 'plain-set' }, h('legend', {}, t('roster.into', { n: IN.staff })), [[false, 'add'], [true, 'replace']].map(([v, k]) => h('label', { class: 'tick' }, h('input', { type: 'radio', name: 'roster-into', value: k, checked: IN.replace === v, onchange: () => { IN.replace = v; countRoster(); redrawBox() } }), h('span', {}, t(`roster.${k}`), h('span', { class: 'hint' }, ` ${t(`roster.${k}_note`)}`)))))
function countNode() {
  if (IN.bad) return h('p', { class: 'wrong', role: 'alert' }, IN.bad)
  if (!IN.dry) return null
  const { added, skipped, unread } = IN.dry
  return h('div', { class: 'will-add' }, h('p', { role: 'status' }, h('b', {}, t('roster.will', { n: added })), skipped > 0 && ` · ${t('roster.skipped', { n: skipped })}`),
    unread.length > 0 && [h('p', { class: 'state look' }, icon('ask', 14, 2.6), t('roster.unread', { n: unread.length })), h('ul', { class: 'unread' }, unread.slice(0, IN.all ? 1000 : 5).map((u) => h('li', {}, t('roster.at', { row: u.row, col: u.col || columnName(u.field) }), h('span', { class: 'hint' }, ` ${columnName(u.field)}`)))), !IN.all && unread.length > 5 && linkBtn(t('roster.all'), () => { IN.all = true; redrawBox() })])
}
const rosterFoot = () => [IN.open && h('span', { class: 'hint' }, t('roster.after')), h('span', { class: 'gap' }), btn([IN.saving && spin(), IN.dry ? t('roster.go', { n: IN.dry.added }) : t('list.save')], saveRoster, 'go', { id: 'roster-go', disabled: !IN.dry?.added || IN.saving })]
async function saveRoster() {
  const my = IN
  const args = rosterArgs()
  my.saving = true
  redrawBox()
  try {
    const out = await change(() => call('roster.save', args), { quiet: true, id: my.id })
    closeBox(true)
    undoable([t('list.added', { n: out.added }), out.unread.length > 0 && t('roster.left_empty', { n: out.unread.length })].filter(Boolean).join(' '), out.token)
  } catch (e) { if (IN === my) { Object.assign(my, { saving: false, dry: null, bad: errorText(e) }); redrawBox() } else sayError(e) }
}

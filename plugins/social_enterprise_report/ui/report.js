// The second tab: meetings, reinvestment, services and what is done for the area, with the boxes of a meeting and a service.

const COUNTED = ['exec', 'worker', 'user', 'local', 'other']
/** The state in the head of a part, in the words of what is most pressing there. */
function headState(key) {
  const level = R.states[key]
  const k = R.checks.find((x) => x.section === key && x.level === level && !x.passed && typeof raw(`work.short.${x.id}`) === 'string')
  return k ? [level, t(`work.short.${k.id}`, { ...k.vars, ...Object.fromEntries(['short', 'sum', 'n'].filter((v) => k.vars[v] != null).map((v) => [v, k.vars[v]])) })] : null
}
/** Yes or no to what only a person knows, once it was asked. */
const answers = (...keys) => h('div', { class: 'halves answers' }, keys.filter(Boolean).map((k) => fieldBox(k, { type: 'code:yes_no' })))

// ---------- a line in a box ----------
/** What is typed in the open box. `was`: the data it began with. `clash`: the line as somebody else left it. */
const editOf = (kind, line, data) => ({ kind, id: U.id, year: R.head.year, book: R, line: line?.id ?? null, rev: line?.rev ?? null, data, was: JSON.stringify(data), clash: null, gone: false, err: null, busy: false })
/** The report the box belongs to. It can be gone while the box is open, and what was typed stays. */
const bookOf = (E) => { if (R && U.id === E.id) E.book = R; return E.book }
const AT = { 'bad.date': 'date', 'bad.other_year': 'date', 'bad.order': 'to', 'bad.body': 'body', 'bad.body_name': 'body', 'bad.body_twice': 'body', 'bad.service_name': 'name', 'bad.local_more': 'targets' }
const isMoved = (E, key) => E.clash && JSON.stringify(E.clash.data[key] ?? null) !== JSON.stringify(E.data[key] ?? null)
/** Goes over the open box again when it is still this one. */
const redrawEdit = (E) => { if (BOX?.edit === E) redrawBox() }

/** Saves the box. `ready()` gives the data to send. The box stays open for everything that did not get through. */
async function saveEdit(E, ready) {
  if (E.busy) return
  Object.assign(E, { busy: true, err: null })
  redrawEdit(E)
  let done = null
  try {
    done = await change(async () => {
      const data = ready()
      // The server makes the new body with its meeting or not at all.
      const body = E.bodyNew ? { kind: E.bodyNew, name: E.bodyNew === 'other' ? E.bodyName : null } : undefined
      return E.line ? call('line.set', { line: E.line, rev: E.rev, data, body }) : call('line.add', { id: E.id, kind: E.kind, data, body })
    }, { quiet: true, id: E.id })
    if (done.clash) E.clash = done.clash
    if (done.gone) Object.assign(E, { gone: true, clash: null })
  } catch (e) {
    const key = /bad\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
    E.err = { at: (key === 'bad.other_year' && E.kind === 'service' ? 'from' : AT[key]) ?? 'top', text: errorText(e) }
  }
  Object.assign(E, { busy: false })
  if (!done?.id) {
    redrawEdit(E)
    byId('box')?.querySelector('.clash, .wrong')?.scrollIntoView({ block: 'nearest' })
    return
  }
  if (BOX?.edit === E) await closeBox(true)
  await queue
  const row = document.querySelector(`#main [data-id="${done.id}"]`)
  row?.scrollIntoView({ block: 'nearest' })
  row?.focus({ preventScroll: true })
}
/** Above the fields: somebody else was faster, or the line is not there any more. `says`: the fields that differ and their values now. */
function editNote(E, says, save) {
  if (E.gone) return h('div', { class: 'clash', role: 'alert' }, h('span', {}, t('clash.gone')), btn(t('clash.as_new'), () => { Object.assign(E, { line: null, rev: null, gone: false }); save() }), btn(t('close'), () => closeBox(true)))
  if (E.clash) {
    const now = E.clash
    return clashNote(says(now.data).filter(([key]) => isMoved(E, key)).map(([, name, v]) => `${name} ${v}`).join(', ') || t('work.same'),
      () => { const data = structuredClone(now.data); Object.assign(E, { data, was: JSON.stringify(data), rev: now.rev, clash: null, bodyNew: null }); redrawEdit(E) },
      () => { Object.assign(E, { rev: now.rev, clash: null }); save() })
  }
  return E.err?.at === 'top' && h('p', { class: 'wrong', role: 'alert' }, E.err.text)
}
const wrongIn = (E, key) => E.err?.at === key && h('p', { class: 'wrong', role: 'alert' }, E.err.text)
const editField = (E, key, name, field, { wide, more } = {}) => h('div', { class: `field${wide ? ' wide' : ''}${isMoved(E, key) ? ' moved' : ''}` }, h('label', { for: field.id }, name), field, more, wrongIn(E, key))
const editFoot = (E, save, remove, sum) => [E.line && !E.gone && btn([icon('trash'), t('work.delete')], remove, 'quiet danger'), sum != null && h('span', { class: 'tally', id: 'tally', 'aria-live': 'polite' }, sum), h('span', { class: 'gap' }), btn(t('work.cancel'), () => closeBox()),
  btn(E.busy ? [spin(), t('saved.now')] : t('work.save'), save, 'go', { id: 'edit-save', disabled: E.busy || E.gone })]
/** A number that is read while it is typed. What is no number stays as it is typed, and is not saved. */
function numberField(kind, value, onread, attrs) {
  const [parse, show, bad] = READ[kind]
  return h('input', { type: 'text', inputmode: 'numeric', class: 'num', autocomplete: 'off', value: value == null ? '' : typeof value === 'string' ? value : show(value),
    oninput: (e) => { const n = parse(e.target.value); onread(Number.isNaN(n) ? e.target.value : n) },
    onchange: (e) => { const n = parse(e.target.value); wrongAt(e.target, Number.isNaN(n) ? t(bad) : ''); if (Number.isFinite(n) && n !== null) e.target.value = show(n) }, ...attrs })
}

// ---------- meetings ----------
const bodyName = (b) => b?.data.name || (b ? code('body', b.data.kind) : NONE)
const mainBody = () => R.lines.body.find((b) => b.data.main) ?? null
const headsIn = (people) => people.filter((p) => COUNTED.includes(p.role)).length
const newestFirst = (lines) => [...lines].sort((a, b) => (a.data.date < b.data.date ? 1 : a.data.date > b.data.date ? -1 : b.id - a.id))

function monthsOf(body) {
  const mine = R.lines.meeting.filter((m) => m.data.body === body.id)
  const half = (key, from) => {
    const n = R.calc[`meet.${body.id}.${key}`]
    const level = R.checks.find((k) => k.id === `no_${key}_half`)?.level ?? 'look'
    return n > 0 ? h('span', { class: 'hint' }, t(`work.${key}`), ' ', calcBtn(`meet.${body.id}.${key}`, t('unit.times', { n: won(n) }))) : state(level, t(`work.${key}_none`))
  }
  return [R.lines.body.length > 1 && h('p', { class: 'hint' }, t('work.by_body', { name: bodyName(body) })),
    h('div', { class: 'year' }, Array.from({ length: 12 }, (_, i) => {
      const n = mine.filter((m) => Number(m.data.date.slice(5, 7)) === i + 1).length
      return h('span', { class: n ? 'met' : '', title: n ? `${monthName(i + 1)} · ${t('unit.times', { n: won(n) })}` : null }, monthName(i + 1), n > 0 && h('span', { class: 'sr' }, ` ${t('unit.times', { n: won(n) })}`))
    })),
    h('div', { class: 'halfs' }, half('first'), half('second'))]
}
function tookTable() {
  const num = (b, role) => h('td', { class: 'n' }, calcBtn(`meet.${b.id}.${role}`, t('unit.people', { n: won(R.calc[`meet.${b.id}.${role}`]) })))
  return h('div', { class: 'scroll took' }, h('table', {},
    h('thead', {}, h('tr', {}, h('th', { class: 'who', rowspan: 2, scope: 'col' }, label('body.kind')), h('th', { class: 'c', colspan: 2 }, t('work.inside')), h('th', { class: 'c', colspan: 3 }, t('work.outside')), h('th', { class: 'n', rowspan: 2, scope: 'col' }, t('work.held'))),
      h('tr', {}, COUNTED.map((r) => h('th', { class: 'n', scope: 'col' }, r === 'other' ? t('work.others') : code('role', r))))),
    h('tbody', {}, R.lines.body.map((b) => h('tr', { 'data-id': b.id },
      h('td', { class: 'who' }, h('div', { class: 'row wrap', style: 'gap:0 6px' }, h('b', {}, bodyName(b)), b.data.main && h('span', { class: 'hint' }, label('body.main')),
        icoBtn('more', t('work.body_more', { name: bodyName(b) }), (e) => bodyMenu(e.currentTarget, b), { 'aria-haspopup': 'menu', 'aria-expanded': false }))),
      COUNTED.map((r) => num(b, r)), h('td', { class: 'n' }, calcBtn(`meet.${b.id}.count`, t('unit.times', { n: won(R.calc[`meet.${b.id}.count`]) }))))))))
}
function bodyMenu(opener, b) {
  const n = R.lines.meeting.filter((m) => m.data.body === b.id).length
  openMenu(opener, [
    !b.data.main && [t('work.make_main'), () => saveCells('body', b, { main: true }, { main: false })],
    [t('work.rename'), () => openBody(b)],
    [n ? t('work.delete_body_with', { n }) : t('work.delete_body'), () => change(async (id) => {
      const { token } = await call('lines.delete', { id, lines: [b.id] })
      undoable(n ? t('work.body_gone_with', { name: bodyName(b), n }) : t('work.body_gone', { name: bodyName(b) }), token)
    }).catch(() => {}), { class: 'btn-danger' }],
  ].filter(Boolean))
}
function openBody(line) {
  const E = editOf('body', line, structuredClone(line.data))
  const save = () => saveEdit(E, () => E.data)
  openBox({ title: t('work.rename'), edit: E, dirty: () => JSON.stringify(E.data) !== E.was,
    body: () => h('div', { class: 'work-box' }, editNote(E, (d) => [['name', label('body.name'), d.name ?? code('body', d.kind)], ['main', label('body.main'), code('yes_no', d.main ? 'yes' : 'no')]], save),
      editField(E, 'body', label('body.name'), h('input', { id: 'body-name', type: 'text', maxlength: 60, value: E.data.name ?? '', placeholder: E.data.kind === 'board' ? code('body', 'board') : '', oninput: (e) => { E.data.name = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) save() } }))),
    foot: () => editFoot({ ...E, line: null }, save) })
}
function tagOf(p) {
  return h('span', { class: `tag ${p.role}` }, p.name && h('span', {}, p.name), p.name ? h('small', {}, code('role', p.role)) : code('role', p.role))
}
function meetingRows() {
  const rows = newestFirst(R.lines.meeting)
  return rows.length > 0 && h('ul', { class: 'rows sub', id: 'lines-meeting' }, rows.map((m) => {
    const { people } = m.data
    return h('li', {}, h('button', { type: 'button', class: 'line meet', 'data-id': m.id, onclick: () => openMeeting(m.id) },
      h('b', {}, dateText(m.data.date, true)), h('span', { class: 'body' }, bodyName(R.lines.body.find((b) => b.id === m.data.body))),
      h('span', { class: 'tags' }, people.length ? people.slice(0, 12).map(tagOf) : h('span', { class: 'hint' }, t('work.nobody')), people.length > 12 && h('span', { class: 'hint' }, t('work.more_people', { n: people.length - 12 }))),
      h('span', { class: 'count' }, t('work.counted', { n: headsIn(people) }))))
  }))
}
function meetingsPart() {
  const body = mainBody()
  const some = R.lines.meeting.length > 0
  return section('meetings', { state: headState('meetings'), acts: some || R.lines.body.length ? btn([icon('plus'), t('work.add_meeting')], () => openMeeting(), '', { id: 'add-meeting' }) : [] },
    !R.lines.body.length ? h('div', { class: 'none' }, h('span', {}, t('work.no_meetings')), btn([icon('up'), t('materials.open')], () => openMaterials({ type: 'minutes' }), 'edge'), btn([icon('plus'), t('work.add_meeting')], () => openMeeting(), '', { id: 'add-meeting' }))
      : [body && monthsOf(body), tookTable(), meetingRows()],
    some && answers('ask.outside_ok', body?.data.kind === 'board' && 'ask.registered'))
}

/** What this person was the last time, in any meeting but this one. */
function roleBefore(name, but) {
  const same = name.trim()
  if (!same) return null
  for (const m of newestFirst(R?.lines.meeting ?? [])) {
    const p = m.id !== but && m.data.people.find((x) => x.name === same && x.role !== 'ask')
    if (p) return p.role
  }
  return null
}
const freshPerson = () => ({ name: '', role: 'ask' })
/** The box of one meeting, or of a new one. `id`: the line. */
function openMeeting(id = null) {
  const line = id && R.lines.meeting.find((m) => m.id === id)
  if (id && !line) return say(t('clash.gone'))
  const data = line ? structuredClone(line.data) : { body: (mainBody() ?? R.lines.body[0])?.id ?? null, date: null, people: [freshPerson(), freshPerson(), freshPerson()] }
  const E = editOf('meeting', line, data)
  // `board` or `other` while the body is made together with the meeting.
  E.bodyNew = data.body == null ? 'board' : null
  E.bodyName = ''
  // Whose role was picked by hand is left alone when the name changes.
  E.hand = new Set(line ? data.people : [])
  const people = () => E.data.people.filter((p) => p.name.trim() || p.role !== 'ask')
  const tally = () => { const all = people(); return [...COUNTED, 'skip', 'ask'].map((r) => [r, all.filter((p) => p.role === r).length]).filter(([, n]) => n).map(([r, n]) => `${code('role', r)} ${won(n)}`).concat(t('work.counted', { n: headsIn(all) })).join(' · ') }
  const recount = () => byId('tally')?.replaceChildren(tally())
  const save = () => saveEdit(E, () => ({ ...E.data, people: people() }))
  const add = () => { E.data.people.push(freshPerson()); redrawBox(); byId('box').querySelector('.person:last-of-type input')?.focus() }
  const person = (p, i) => {
    const tip = h('span', { class: 'hint tip' }, E.tip === p ? t('work.role_before') : '')
    const role = h('select', { class: `role ${p.role}`, 'aria-label': `${t('work.person_no', { n: i + 1 })}: ${label('meeting.role')}`, onchange: (e) => { p.role = e.target.value; E.hand.add(p); if (E.tip === p) E.tip = null; role.className = `role ${p.role}`; tip.textContent = ''; recount() } }, codeList('role').map(([v, l]) => h('option', { value: v }, l)))
    role.value = p.role
    return h('div', { class: 'person' },
      h('input', { type: 'text', maxlength: 60, value: p.name, placeholder: label('meeting.person'), 'aria-label': `${label('meeting.person')} ${i + 1}`,
        oninput: (e) => {
          p.name = e.target.value
          if (!E.hand.has(p)) {
            const was = roleBefore(p.name, E.line)
            p.role = role.value = was ?? 'ask'
            role.className = `role ${p.role}`
            E.tip = was ? p : null
            tip.textContent = was ? t('work.role_before') : ''
          }
          recount()
        },
        onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); add() } } }),
      role, icoBtn('x', `${p.name || t('work.person_no', { n: i + 1 })}: ${t('work.delete')}`, () => { E.data.people.splice(i, 1); redrawBox() }), tip)
  }
  const like = () => newestFirst(R?.lines.meeting ?? []).find((m) => m.id !== E.line && m.data.body === E.data.body && m.data.people.length)
  const names = (list) => list.map((p) => `${p.name || NONE} (${code('role', p.role)})`).join(' · ') || NONE
  openBox({
    title: line ? t('work.meeting_edit') : t('work.add_meeting'), edit: E, dirty: () => JSON.stringify({ ...E.data, people: people() }) !== JSON.stringify({ ...JSON.parse(E.was), people: JSON.parse(E.was).people.filter((p) => p.name || p.role !== 'ask') }) || !!E.bodyName,
    body: () => {
      const { lines } = bookOf(E)
      const bodies = lines.body
      const pickBody = h('select', { id: 'meeting-body', onchange: (e) => { const v = e.target.value; E.bodyNew = ['board', 'other'].includes(v) ? v : null; E.data.body = E.bodyNew ? null : Number(v); redrawBox(); if (v === 'other') byId('meeting-body-name').focus() } },
        bodies.map((b) => h('option', { value: String(b.id) }, bodyName(b))), !bodies.some((b) => b.data.kind === 'board') && h('option', { value: 'board' }, code('body', 'board')), h('option', { value: 'other' }, t('work.new_body')))
      pickBody.value = E.bodyNew ?? String(E.data.body)
      const last = !people().length && like()
      return h('div', { class: 'work-box' },
        editNote(E, (d) => [['body', label('meeting.body'), bodyName(lines.body.find((b) => b.id === d.body))], ['date', label('meeting.date'), dateText(d.date)], ['people', label('meeting.people'), names(d.people)]], save),
        h('div', { class: 'both' }, editField(E, 'body', label('meeting.body'), pickBody, { more: E.bodyNew === 'other' && h('input', { id: 'meeting-body-name', type: 'text', maxlength: 60, value: E.bodyName, placeholder: t('work.body_like'), 'aria-label': label('body.name'), oninput: (e) => { E.bodyName = e.target.value } }) }),
          editField(E, 'date', label('meeting.date'), h('input', { id: 'meeting-date', type: 'date', min: `${E.year}-01-01`, max: `${E.year}-12-31`, value: E.data.date ?? '', oninput: (e) => { E.data.date = e.target.value || null } }))),
        h('div', { class: 'row wrap' }, h('h3', {}, label('meeting.people')), h('span', { class: 'gap' }), last && linkBtn(t('work.like_last', { date: dateText(last.data.date, true) }), () => { E.data.people = structuredClone(last.data.people); E.hand = new Set(E.data.people); redrawBox() })),
        h('div', { class: `people${isMoved(E, 'people') ? ' moved' : ''}` }, E.data.people.map(person)),
        h('div', {}, btn([icon('plus'), t('work.add_person')], add, '', { id: 'add-person' })),
        h('p', { class: 'tally', id: 'tally', 'aria-live': 'polite' }, tally()),
        !line && h('div', { class: 'row wrap hint' }, t('work.have_minutes'), linkBtn(t('materials.open'), async () => { if (await closeBox()) openMaterials({ type: 'minutes' }) })))
    },
    foot: () => editFoot(E, save, async () => { await closeBox(true); removeLines([E.line], E.id) }),
  })
}

// ---------- reinvestment ----------
const REINVEST = ['jobs', 'service', 'workers', 'community', 'etc']
/** Puts one cell of the list where it belongs. `line`: as it was drawn, or null for the empty row of a kind. */
function saveSlot(kind, at, line, key, value, was, field) {
  if (line) return saveCells('reinvest', line, { [key]: value }, { [key]: was }, field)
  if (value == null) return
  const mine = { id: U.id, book: R }
  const text = field.value
  return change(async (id) => {
    // The empty row can have become a line while the person went on typing in it.
    const now = bookOf(mine).lines.reinvest.filter((l) => l.data.kind === kind)[at]
    if (now) return putCells(id, 'reinvest', now, { [key]: value }, {})
    moreRows[kind] = false
    const made = await call('line.add', { id, kind: 'reinvest', data: { kind, [key]: value } })
    // What could not be read in the other cells goes along with the row.
    for (const k of ['what', 'people', 'amount']) {
      const old = HELD.get(placeOf(`${kind}${at}/${k}`, id))
      if (old && k !== key) HELD.set(cellOf(made.id, k, id), old)
      HELD.delete(placeOf(`${kind}${at}/${k}`, id))
    }
    TYPED.saved(field, text)
  }, { quiet: true, at: field.dataset.hold }).catch((e) => refuse(field, null, e))
}
function reinvestTable() {
  const cols = [['what', 'text', 'what-in'], ['people', 'int', ''], ['amount', 'money', 'won']]
  const row = (kind, line, i) => {
    const clash = line && lineClash('reinvest', line, (now, mine) => cols.filter(([k]) => !same(now[k], mine[k])).map(([k, type]) => `${label(`reinvest.${k}`)} ${shown(type, now[k])}`).join(', '))
    // The id stays the same when the empty row becomes a line, so that the cursor stays too.
    return [h('tr', { id: `re-${kind}-${i}`, class: line ? null : 'open', 'data-id': line?.id },
      h('td', { class: 'pad kind' }, h('div', { class: 'row' }, h('span', {}, i ? '' : code('reinvest', kind)), !i && line && icoBtn('plus', `${code('reinvest', kind)}: ${t('lines.add')}`, () => { moreRows[kind] = true; draw(); document.querySelector(`#re-${kind}-${R.lines.reinvest.filter((l) => l.data.kind === kind).length} input`)?.focus() }))),
      cols.map(([k, type, cls]) => h('td', { class: cls, 'data-name': label(`reinvest.${k}`) }, inputFor(type, line?.data[k] ?? null, (v, el, was) => saveSlot(kind, i, line, k, v, was, el), { hold: line ? cellOf(line.id, k) : placeOf(`${kind}${i}/${k}`), 'aria-label': `${code('reinvest', kind)}${i ? ` ${i + 1}` : ''}: ${label(`reinvest.${k}`)}`, 'data-col': k, maxlength: k === 'what' ? 300 : null }))),
      h('td', { class: 'pad end' }, (line || i > 0) && icoBtn('x', `${line?.data.what ?? code('reinvest', kind)}: ${t('work.delete')}`, () => { moreRows[kind] = false; if (line) removeLines([line.id]); else draw() }))),
    clash && h('tr', { class: 'note-row' }, h('td', { colspan: 5 }, clash))]
  }
  return h('table', { class: 'edit slots sub', id: 'lines-reinvest' },
    h('thead', {}, h('tr', {}, h('th', {}, label('reinvest.kind')), h('th', {}, label('reinvest.what')), h('th', { class: 'n', style: 'width:120px' }, label('reinvest.people')), h('th', { class: 'n', style: 'width:170px' }, label('reinvest.amount')), h('th', { style: 'width:36px' }, h('span', { class: 'sr' }, t('work.delete'))))),
    h('tbody', {}, REINVEST.map((kind) => {
      const lines = R.lines.reinvest.filter((l) => l.data.kind === kind)
      return [...lines, ...(!lines.length || moreRows[kind] ? [null] : [])].map((l, i) => row(kind, l, i))
    }), h('tr', { class: 'sum' }, h('td', {}, t('work.sum')), h('td', { class: 'n', colspan: 3 }, calcBtn('reinvest.sum', t('unit.won', { n: won(R.calc['reinvest.sum']) }))), h('td', { class: 'end' }))))
}
/** Kinds with one more empty row, asked for by the person. */
const moreRows = {}

function reinvestBar() {
  const [profit, base, sum, short] = ['profit', 'base', 'sum', 'short'].map((k) => R.calc[`reinvest.${k}`])
  const year = String(R.head.year - 1)
  if (profit == null) return h('p', { class: 'none' }, t('work.profit_open', { year }))
  if (profit === 0) return h('p', { class: 'none' }, t('work.profit_none', { year }))
  // Not every kind of organisation has to keep to the two thirds: the server says it with a check.
  const asked = R.checks.find((k) => k.id === 'reinvest_short')
  return h('div', { class: 'bar-row' }, bar(sum / profit, 2 / 3, sum > profit ? false : short === 0 ? true : asked ? false : null), h('span', { class: 'big' }, t('unit.won', { n: won(sum) })),
    h('span', { class: 'hint' }, t('work.base_line', { year, profit: won(profit), base: won(base) }), sum > profit && ` · ${t('work.over_profit', { n: won(sum - profit) })}`),
    short > 0 ? calcBtn('reinvest.short', t('work.short.reinvest_short', { short })) : h('span', { class: 'hint' }, t('work.base_reached')))
}
function yearsOfProfit() {
  const y = R.head.year
  const { prev_net: net, prev_reserve: reserve } = R.suggest
  const give = (key, n) => n != null && val(key) !== n && linkBtn(t('work.put_last', { n: won(n) }), () => saveField(key, n))
  const line = (name, node) => h('div', {}, h('span', {}, name), node)
  const sum = (key) => calcBtn(key, R.calc[key] == null ? NONE : t('unit.won', { n: won(R.calc[key]) }))
  return h('div', { class: 'two-years' },
    h('div', { class: 'one-year now' }, h('h3', {}, t('work.profit_of', { year: String(y - 1) }), h('span', { class: 'to' }, ` → ${t('work.to_report')}`)),
      h('div', { class: 'pairs' }, fieldBox('profit.prev_net', { type: 'money', after: give('profit.prev_net', net) }), fieldBox('profit.prev_reserve', { type: 'money', after: give('profit.prev_reserve', reserve) })),
      h('div', { class: 'profit-sums' }, line(t('calc.reinvest.profit'), sum('reinvest.profit')), line(t('work.two_thirds'), sum('reinvest.base')))),
    h('div', { class: 'one-year' }, h('h3', {}, t('work.profit_of', { year: String(y) }), h('span', { class: 'to' }, ` → ${t('sections.plan')}`), ' ', linkBtn(t('work.write_plan'), () => openPlan('plan.reinvest'))),
      h('div', { class: 'pairs' }, ['reserve', 'undistributed', 'dividend'].map((k) => fieldBox(`profit.${k}`, { type: 'money' }))),
      h('div', { class: 'profit-sums' }, line(t('calc.finance.net'), sum('finance.net')), line(t('calc.plan.profit'), sum('plan.profit')), line(t('work.two_thirds'), sum('plan.base')), line(t('calc.dividend.limit'), sum('dividend.limit')))))
}
const reinvestPart = () => section('reinvest', { state: headState('reinvest'), acts: draftActs('reinvest.what') }, reinvestBar(), reinvestTable(), yearsOfProfit(), R.lines.reinvest.length > 0 && answers('ask.no_bonus'))

// ---------- services ----------
/** The share that is asked for, by the kind of certificate, and which share it is. */
function serviceAim() {
  const type = val('company.cert_type')
  if (type === 'local_a') return { key: 'services.local_ratio', need: val('company.local_basis') === 'service' ? 20 : null, check: 'service_local_ratio' }
  return { key: 'services.ratio', need: { service: 30, mixed: 20 }[type] ?? null, check: 'service_ratio' }
}
const inSums = (l) => !l.data.excluded && l.data.targets.length > 0
const byText = (d) => (d.by === 'people' ? '' : t(`work.x_${d.by}`, { n: won(d.times ?? 0) }))
const targetName = (x) => (x.who === 'else' && x.text) || code('group', x.who)
function serviceSums() {
  const { key, need, check } = serviceAim()
  const ratio = R.calc[key]
  const short = R.checks.some((k) => k.id === check)
  const types = codeList('service_type').filter(([k]) => R.lines.service.some((l) => !l.data.excluded && l.data.types.includes(k)))
  const who = Object.keys(raw('code.group')).filter((g) => R.calc[`served.${g}`] != null)
  const told = (g) => R.lines.service.filter(inSums).flatMap((l) => l.data.targets.filter((x) => x.who === g).map((x) => `${l.data.name}${x.text ? ` · ${x.text}` : ''} (${t('unit.people', { n: won(x.n ?? 0) })}${byText(l.data)})`)).join(', ')
  return [
    ratio != null && h('div', { class: 'bar-row' }, bar(ratio / 1000, need && need / 100, need == null ? null : !short), h('span', { class: 'big' }, calcBtn(key, pct(ratio))),
      h('span', { class: 'hint' }, t(key === 'services.ratio' ? 'work.ratio_line' : 'work.local_ratio_line', { weak: won(R.calc.served_weak), all: won(R.calc.served_all) }), need != null && ` ${t('work.need', { type: code('cert_type', val('company.cert_type')), need })}`), h('span')),
    types.length > 0 && h('div', { class: 'row wrap sub' }, h('span', { class: 'hint' }, label('service.types')), types.map(([, l]) => pill(l))),
    who.length > 0 && h('table', { class: 'sub' },
      h('thead', {}, h('tr', {}, h('th', { style: 'width:24%' }, label('service.who')), h('th', {}, t('work.what_served')), h('th', { class: 'n' }, t('calc.served')))),
      h('tbody', {}, who.map((g) => h('tr', {}, h('td', {}, code('group', g)), h('td', { class: 'what' }, told(g)), h('td', { class: 'n' }, calcBtn(`served.${g}`, t('unit.people', { n: won(R.calc[`served.${g}`]) }))))),
        h('tr', { class: 'sum' }, h('td', { colspan: 2 }, t('work.sum')), h('td', { class: 'n' }, calcBtn('served_all', t('unit.people', { n: won(R.calc.served_all) })))))),
  ]
}
const daysOf = (d) => (!d.from ? t('empty') : !d.to || d.to === d.from ? dateText(d.from, true) : `${dateText(d.from, d.from.startsWith(R.head.year))} ~ ${dateText(d.to, d.to.startsWith(R.head.year))}`)
const servedBy = (d) => d.targets.reduce((n, x) => n + (Number(x.n) || 0), 0) * (d.by === 'people' ? 1 : Number(d.times) || 0)
function serviceRows() {
  return R.lines.service.length > 0 && h('ul', { class: 'rows sub', id: 'lines-service' }, R.lines.service.map((l) => {
    const d = l.data
    const open = R.checks.some((k) => k.id === 'service_open' && k.line === l.id)
    return h('li', {}, h('button', { type: 'button', class: 'line serve', 'data-id': l.id, onclick: () => openService(l.id) },
      h('b', { class: d.excluded ? 'off' : '' }, d.name), h('span', { class: 'hint when' }, daysOf(d), ' · ', d.types.map((x) => code('service_type', x)).join(', ') || t('work.no_type')),
      h('span', { class: `count${d.excluded ? ' off' : ''}` }, d.excluded ? t('work.not_counted') : t('unit.people', { n: won(servedBy(d)) })),
      open ? state('blank') : d.excluded ? h('span', { class: 'hint' }, code('service_out', d.excluded)) : state(d.confirmed ? 'full' : 'look', t(d.confirmed ? 'work.confirmed' : 'work.unconfirmed'))),
    l.origin === 'last' && h('div', { class: 'last' }, t('last.mark'), linkBtn(t('last.keep'), act((id) => call('keep', { id, lines: [l.id] })), { 'aria-label': `${d.name}: ${t('last.keep')}` })))
  }))
}
function servicesPart() {
  const some = R.lines.service.length > 0
  const last = R.last && btn(t('last.get'), () => fromLast('service', some))
  const add = btn([icon('plus'), t('work.add_service')], () => openService(), '', { id: 'add-service' })
  return section('services', { state: headState('services'), acts: some ? [last, add] : [] },
    some ? [serviceSums(), serviceRows()] : h('div', { class: 'none' }, h('span', {}, t(R.uses.services === 'must' ? 'work.no_services' : 'work.no_services_may')), btn([icon('up'), t('materials.open')], () => openMaterials({ type: 'service' }), 'edge'), last, add))
}

/** The months of the year of the report that the days touch. */
function monthsIn(from, to, year) {
  if (!from) return null
  const [a, b] = [from < `${year}-01-01` ? `${year}-01-01` : from, (to || from) > `${year}-12-31` ? `${year}-12-31` : to || from]
  return a > b ? null : Number(b.slice(5, 7)) - Number(a.slice(5, 7)) + 1
}
function openService(id = null) {
  const line = id && R.lines.service.find((l) => l.id === id)
  if (id && !line) return say(t('clash.gone'))
  const E = editOf('service', line, line ? structuredClone(line.data) : { name: null, types: [], from: null, to: null, by: 'times', times: null, value: null, excluded: null, confirmed: false, targets: [{ who: null, text: null, n: null, local: null }] })
  const near = () => val('company.cert_type') === 'local_a' || E.data.targets.some((x) => x.local != null)
  const d = () => E.data
  const filled = (x) => x.who || x.n != null || x.text
  const months = () => monthsIn(d().from, d().to, E.year)
  const each = (x) => {
    const n = Number(x.n)
    if (x.n == null || Number.isNaN(n)) return ''
    if (d().by === 'people') return t('unit.people', { n: won(n) })
    return !Number(d().times) ? '' : t('work.product', { n: won(n), times: byText(d()), all: won(n * d().times) })
  }
  const total = () => (d().excluded ? t('work.not_counted') : t('work.total', { n: won(servedBy(d())) }))
  const recount = () => { d().targets.forEach((x, i) => { const el = byId(`t-sum-${i}`); if (el) el.textContent = each(x) }); byId('tally')?.replaceChildren(total()) }
  const hint = () => { const n = months(); return d().by === 'months' && n && n !== d().times ? linkBtn(t('work.put_months', { n }), () => { d().times = n; redrawBox() }) : null }
  const redate = () => { const at = byId('months'); at?.replaceChildren(...[hint()].filter(Boolean)) }
  const save = () => {
    // A day that does not exist looks empty to the page.
    const off = ['from', 'to'].map((k) => byId(`service-${k}`)).find((el) => el.validity.badInput)
    if (off) { wrongAt(off, t('bad.date')); return off.focus() }
    const bad = [d().times, d().value].some((v) => typeof v === 'string') ? 'times' : d().targets.some((x) => [x.n, x.local].some((v) => typeof v === 'string')) ? 'targets' : null
    if (bad) { E.err = { at: bad, text: t('bad.number') }; return redrawBox() }
    if (d().targets.some((x) => !x.who && (x.n != null || x.text))) { E.err = { at: 'targets', text: t('work.pick_who') }; return redrawBox() }
    return saveEdit(E, () => ({ ...d(), targets: d().targets.filter((x) => x.who) }))
  }
  const target = (x, i) => {
    const name = x.who ? targetName(x) : t('work.target_no', { n: i + 1 })
    return h('div', { class: `target${near() ? ' near' : ''}` },
      inputFor('code:group', x.who, (v) => { x.who = v; if (v !== 'else') x.text = null; redrawBox() }, { 'aria-label': `${label('service.who')} ${i + 1}` }),
      numberField('int', x.n, (n) => { x.n = n; recount() }, { 'aria-label': `${name}: ${label('service.n')}`, placeholder: near() ? null : label('service.n') }),
      near() && numberField('int', x.local, (n) => { x.local = n }, { 'aria-label': `${name}: ${label('service.local')}`, title: label('service.local') }),
      h('span', { class: 'sum', id: `t-sum-${i}` }, each(x)), icoBtn('x', `${name}: ${t('work.delete')}`, () => { d().targets.splice(i, 1); redrawBox() }, { class: 'icon x' }),
      x.who === 'else' && h('input', { class: 'free', type: 'text', maxlength: 60, value: x.text ?? '', placeholder: label('service.text'), 'aria-label': `${name}: ${label('service.text')}`, oninput: (e) => { x.text = e.target.value || null } }))
  }
  const saysTargets = (list) => list.map((x) => `${targetName(x)} ${won(x.n)}`).join(' · ') || NONE
  openBox({
    title: line ? t('work.service_edit') : t('work.add_service'), edit: E, dirty: () => JSON.stringify(E.data) !== E.was,
    body: () => h('div', { class: 'work-box' },
      editNote(E, (n) => [['name', label('service.name'), n.name], ['types', label('service.types'), n.types.map((x) => code('service_type', x)).join(', ') || NONE], ['from', label('service.from'), dateText(n.from)], ['to', label('service.to'), dateText(n.to)],
        ['by', label('service.by'), code('by', n.by)], ['times', label('service.times'), won(n.times)], ['targets', label('service.who'), saysTargets(n.targets)], ['excluded', label('service.excluded'), n.excluded ? code('service_out', n.excluded) : NONE],
        ['value', label('service.value'), won(n.value)], ['confirmed', label('service.confirmed'), code('yes_no', n.confirmed ? 'yes' : 'no')]], save),
      editField(E, 'name', label('service.name'), h('input', { id: 'service-name', type: 'text', maxlength: 100, value: d().name ?? '', oninput: (e) => { d().name = e.target.value || null } })),
      h('div', { class: `field${isMoved(E, 'types') ? ' moved' : ''}` }, h('span', { class: 'label', id: 'l-types' }, label('service.types')),
        h('div', { class: 'picks', role: 'group', 'aria-labelledby': 'l-types' }, codeList('service_type').map(([k, l]) => h('button', { type: 'button', 'aria-pressed': d().types.includes(k), onclick: () => { d().types = d().types.includes(k) ? d().types.filter((x) => x !== k) : [...d().types, k]; redrawBox() } }, l)))),
      h('div', { class: 'both' }, ['from', 'to'].map((k) => editField(E, k, label(`service.${k}`), h('input', { id: `service-${k}`, type: 'date', max: '2200-12-31', value: d()[k] ?? '', oninput: (e) => { if (!e.target.validity.badInput) { d()[k] = e.target.value || null; wrongAt(e.target, ''); redate() } } })))),
      h('div', { class: 'both' },
        h('div', { class: `field${isMoved(E, 'by') ? ' moved' : ''}` }, h('span', { class: 'label', id: 'l-by' }, label('service.by')),
          h('div', { class: 'picks', role: 'group', 'aria-labelledby': 'l-by' }, codeList('by').map(([k, l]) => h('button', { type: 'button', 'aria-pressed': d().by === k, onclick: () => { d().by = k; if (k === 'months' && !d().times) d().times = months(); redrawBox() } }, l)))),
        d().by !== 'people' && editField(E, 'times', t(`work.how_${d().by}`), numberField('int', d().times, (n) => { d().times = n; recount(); redate() }, { id: 'service-times' }), { more: h('div', { id: 'months' }, hint()) })),
      h('h3', {}, t('work.targets')),
      h('div', { class: `targets${isMoved(E, 'targets') ? ' moved' : ''}` }, near() && h('div', { class: 'target near target-names', 'aria-hidden': 'true' }, ['who', 'n', 'local'].map((k) => h('span', {}, label(`service.${k}`))), h('span', { class: 'sum' }), h('span', { class: 'x' })), d().targets.map(target)), wrongIn(E, 'targets'),
      h('div', {}, btn([icon('plus'), t('work.add_target')], () => { d().targets.push({ who: null, text: null, n: null, local: null }); redrawBox(); byId('box').querySelector('.target:last-of-type select')?.focus() }, '', { id: 'add-target' })),
      h('div', { class: 'both' },
        editField(E, 'excluded', label('service.excluded'), h('select', { id: 'service-excluded', onchange: (e) => { d().excluded = e.target.value || null; recount() } }, h('option', { value: '' }, t('work.keep_in')), codeList('service_out').map(([v, l]) => h('option', { value: v, selected: d().excluded === v }, l)))),
        editField(E, 'value', label('service.value'), numberField('money', d().value, (n) => { d().value = n }, { id: 'service-value' }))),
      h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: d().confirmed, onchange: (e) => { d().confirmed = e.target.checked } }), label('service.confirmed'))),
    foot: () => editFoot(E, save, async () => { await closeBox(true); removeLines([E.line], E.id) }, total()),
  })
}

// ---------- for the area, and what is new ----------
/** What a text has to tell. The Korean names are the ones a second look at the text answers with. */
const TOPICS = {
  local_a: { agenda: '지역 의제', weak: '지역 취약계층 비율', sources: '지역 자원 활용' },
  local_b: { agenda: '지역 의제', business: '하는 사업', share: '의제에 쓴 비율', partners: '지역 자원 연계' },
  other: { support: '취약계층 지원', unlike: '영리기업과 다른 점', community: '지역사회공헌' },
}
TOPICS.local_c = TOPICS.local_b
function topicList(key) {
  const list = TOPICS[val('company.cert_type')]
  const gone = R.checks.filter((k) => k.id === 'text_missing' && k.field === key && !k.passed).map((k) => k.vars.said)
  return list && h('aside', { class: 'topics' }, h('h3', {}, t('work.topics')), h('ul', {}, Object.entries(list).map(([k, ko]) => (gone.includes(ko) ? h('li', { class: 'miss-it' }, icon('ask', 14, 2.6), t(`work.topic.${k}`), ` · ${t('work.topic_gone')}`) : h('li', {}, t(`work.topic.${k}`))))))
}
const writeBox = (key, rows) => h('div', { class: 'write' }, h('div', {}, fieldBox(key, { type: 'long', wide: true, rows })), topicList(key))
function shareOfArea() {
  const type = val('company.cert_type')
  if (type === 'local_a') {
    const key = val('company.local_basis') === 'service' ? 'services.local_ratio' : 'staff.local_ratio'
    return h('p', { class: 'row wrap sub' }, h('span', {}, t(`calc.${key}`)), calcBtn(key, pct(R.calc[key])), h('span', { class: 'hint' }, t('work.need_plain', { need: 20 })))
  }
  const basis = val('local.basis')
  const all = basis && R.calc[`local.suggest_${basis}`]
  const ratio = R.calc['local.ratio']
  const over = R.checks.some((k) => ['local_ratio', 'local_over'].includes(k.id))
  return [h('div', { class: 'fields sub' }, fieldBox('local.basis', { type: 'code:basis' }),
    fieldBox('local.total', { type: 'money', after: all != null && val('local.total') !== all && linkBtn(t(`work.put_${basis}`, { n: won(all) }), () => saveField('local.total', all)) }), fieldBox('local.main', { type: 'money' })),
  ratio != null && h('div', { class: 'bar-row sub' }, bar(ratio / 1000, 0.4, !over), h('span', { class: 'big' }, calcBtn('local.ratio', pct(ratio))), h('span', { class: 'hint' }, t('work.need_plain', { need: 40 })), h('span'))]
}
const localPart = () => section('local', { state: headState('local'), acts: draftActs('local.text') }, R.uses.local !== 'off' && [h('div', { class: 'halves' }, fieldBox('local.sido', { placeholder: t('work.sido_like') }), fieldBox('local.gugun', { placeholder: t('work.gugun_like') })), shareOfArea(), writeBox('local.text', 12)])
const otherPart = () => section('other', { state: headState('other'), acts: draftActs('other.text') }, R.uses.other !== 'off' && [fieldBox('other.target', { type: 'long', wide: true, rows: 2 }), writeBox('other.text', 12)])

TABS.report = () => [meetingsPart(), reinvestPart(), servicesPart(), localPart(), otherPart()]

// ---------- where a check is put right ----------
const toPart = (part, k = {}) => goTo('report', { section: part, field: k.field?.includes('.') ? k.field : null })
FIX.open_meeting = async (id) => { await toPart('meetings'); openMeeting(id) }
FIX.open_service = async (id) => { await toPart('services'); openService(id) }
FIX.open_reinvest = (id) => goTo('report', { section: 'reinvest', line: id })
FIX.meetings = (k) => (k.line ? FIX.open_meeting(k.line) : ['no_meeting', 'no_first_half', 'no_second_half', 'no_worker', 'no_outside'].includes(k.id) ? FIX.open_meeting() : toPart('meetings', k))
FIX.role_ask = FIX.few_people = FIX.meetings
FIX.services = (k) => (k.line ? FIX.open_service(k.line) : k.id === 'no_service' ? FIX.open_service() : toPart('services', k))

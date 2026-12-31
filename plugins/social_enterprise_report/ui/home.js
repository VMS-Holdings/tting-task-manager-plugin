// The list of reports: how long is left, what each one still needs, and when it was handed in.
const STATUS = { writing: '', done: 'full', submitted: 'brand', fix_asked: 'fix', fixed: 'brand', approved: 'full' }
const DAYS = ['submitted', 'fix_asked', 'fix_due', 'fixed']
/** What is typed in a box over the list. */
let NEW = null
let SENT = null

function art() {
  const NS = 'http://www.w3.org/2000/svg'
  const el = (tag, attrs, ...inside) => {
    const node = document.createElementNS(NS, tag)
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v)
    node.append(...inside)
    return node
  }
  const from = [['staff', 18, 'exec'], ['finance', 52, 'worker'], ['meetings', 86, 'local'], ['services', 120, 'other']]
  return el('svg', { viewBox: '0 0 420 150', fill: 'none', role: 'img', 'aria-label': t('home.art'), class: 'art' },
    ...from.flatMap(([key, y, color]) => [
      el('path', { d: `M128 ${y + 6}C195 ${y + 6} 195 75 262 75`, stroke: 'var(--brand)', 'stroke-width': 1.5, opacity: .5 }),
      el('rect', { x: 10, y: y - 7, width: 118, height: 26, rx: 5, fill: 'var(--panel)', stroke: 'var(--input)' }),
      el('rect', { x: 18, y: y + 1, width: 10, height: 10, rx: 2, fill: `var(--p-${color})` }),
      el('text', { x: 36, y: y + 10.5, 'font-size': 12, fill: 'var(--ink)' }, t(`home.art_${key}`))]),
    el('rect', { x: 270, y: 10, width: 96, height: 130, rx: 6, fill: 'var(--brand-soft)' }),
    el('rect', { x: 262, y: 4, width: 96, height: 130, rx: 6, fill: 'var(--panel)', stroke: 'var(--brand)', 'stroke-width': 1.5 }),
    ...[24, 38, 52, 66, 80, 94, 108].map((y, i) => el('path', { d: `M276 ${y}h${i % 3 === 1 ? 44 : 66}`, stroke: 'var(--input)', 'stroke-width': 4, 'stroke-linecap': 'round' })),
    el('circle', { cx: 350, cy: 126, r: 13, fill: 'var(--s-full)' }),
    el('path', { d: 'm344 126 4 4 8-8', stroke: 'var(--bg)', 'stroke-width': 2.5, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }))
}

// ---------- the screen ----------
function home() {
  const { next, reports } = S
  const now = reports.find((r) => r.year === next.year && !r.sample)
  const sample = reports.some((r) => r.sample)
  const look = btn(t('home.sample'), openSample, 'quiet', { id: 'sample' })
  const create = btn([icon('plus'), t('home.create')], askYear, 'go', { id: 'create' })
  return h('main', { class: 'home' },
    h('div', { class: 'next' }, h('span', { class: 'day' }, now?.submitted ? t(`status.${now.status}`) : daysText(next.days)),
      h('div', { class: 'what' }, h('h1', {}, t('home.next', { year: String(next.year), date: dateText(next.due) })), h('p', { class: 'hint' }, t('home.notice'))),
      reports.length > 0 && create),
    reports.length ? [h('div', { class: 'row total' }, h('h2', {}, t('home.count', { n: reports.length })), h('span', { class: 'gap' }), !sample && look), reportTable(reports)]
      : h('div', { class: 'first' }, art(), h('h2', {}, t('home.first')), h('p', { class: 'hint' }, t('home.first_hint')), h('div', { class: 'row wrap middle' }, create, look)))
}
function reportTable(reports) {
  const left = (r) => (r.blank + r.fix ? [r.blank > 0 && pill(t('home.blank', { n: r.blank }), 'blank'), r.fix > 0 && pill(t('home.fix', { n: r.fix }), 'fix')] : h('span', { class: 'hint' }, t('home.none')))
  const day = (r, k) => h('td', { class: 'day' }, r[k] ? dateText(r[k]) : h('span', { class: 'hint' }, NONE), k === 'fixed' && r.late && [' ', pill(t('home.late'), 'fix')])
  const row = (r) => h('tr', { class: 'report', 'data-id': r.id, onclick: (e) => { if (!e.target.closest('button')) openReport(r.id) } },
    h('td', { class: 'y' }, h('button', { type: 'button', class: 'open', onclick: () => openReport(r.id) }, h('span', {}, t('home.row', { year: String(r.year) })), ' ', h('span', { class: 'hint' }, t('home.hand_in', { year: String(r.year + 1) }))),
      h('div', { class: 'hint' }, r.name || t('home.unnamed'), r.sample && [' ', pill(t('sample.mark'))])),
    h('td', { class: 's' }, pill(t(`status.${r.status}`), STATUS[r.status])),
    h('td', { class: 'left' }, h('span', { class: 'row wrap tight' }, left(r))),
    DAYS.map((k) => day(r, k)),
    h('td', { class: 'until' }, dueText(r)),
    h('td', { class: 'n m' }, icoBtn('more', t('home.more', { year: String(r.year) }), (e) => openMenu(e.currentTarget, [[[icon('pen'), t('home.record')], () => sentBox(r), { class: 'record' }], [[icon('trash'), t('home.delete')], () => removeReport(r), { class: 'delete' }]]), { 'aria-haspopup': 'menu', 'aria-expanded': 'false' })))
  return h('table', { class: 'lines reports', 'aria-label': t('home.list') },
    h('thead', {}, h('tr', {}, ['year', 'status', 'left', ...DAYS].map((k) => h('th', {}, t(`home.${k}`))), h('th', { class: 'until' }), h('th', { style: 'width:44px' }))),
    h('tbody', {}, reports.map(row)))
}
/** The one day that matters now, for a narrow screen. */
const dueText = (r) => (r.status === 'fix_asked' && r.fix_due ? t('home.until', { date: dateText(r.fix_due, true) }) : r.submitted ? dateText(r.submitted) : `${t('home.until', { date: dateText(r.due, true) })} · ${daysText(r.days)}`)

// ---------- a new one ----------
function askYear() {
  NEW = { year: S.suggested, carry: true, busy: false }
  const thisYear = Number(S.today.slice(0, 4))
  const years = Array.from({ length: thisYear - 2006 }, (_, i) => thisYear - i)
  const there = () => S.reports.find((r) => r.year === NEW.year && !r.sample)
  const before = () => S.reports.filter((r) => !r.sample && r.year < NEW.year).sort((a, b) => b.year - a.year)[0]
  const go = async () => {
    if (NEW.busy) return
    if (there()) { const { id } = there(); await closeBox(true); return openReport(id) }
    NEW.busy = true
    redrawBox()
    try {
      const { id } = await call('create', { year: NEW.year, carry: !!before() && NEW.carry })
      await closeBox(true)
      await refresh()
      openReport(id)
    } catch (e) { NEW.busy = false; redrawBox(); sayError(e) }
  }
  openBox({
    title: t('home.new_title'),
    body: () => [
      h('div', { class: 'field short' }, h('label', { for: 'create-year' }, t('home.year')),
        inputFor('code', String(NEW.year), (v) => { if (v) NEW.year = Number(v); redrawBox() }, { id: 'create-year', options: years.map((y) => [String(y), t('home.row', { year: String(y) })]) })),
      there() ? h('p', { class: 'note' }, t('home.exists'))
        : before() ? h('label', { class: 'pickline' }, h('input', { type: 'checkbox', id: 'create-carry', checked: NEW.carry, onchange: (e) => { NEW.carry = e.target.checked } }), h('span', {}, t('home.carry', { year: String(before().year) }), h('span', { class: 'hint' }, t('home.carry_hint'))))
          : h('p', { class: 'hint' }, t('home.no_carry'))],
    foot: () => [h('span', { class: 'gap' }), btn(t('home.cancel'), () => closeBox(), 'quiet'), btn([NEW.busy && spin(), t(there() ? 'home.resume' : 'home.go')], go, 'go', { id: 'create-go', disabled: NEW.busy })],
  })
}

// ---------- when it was handed in ----------
/** What is wrong with the days, by field: the server only says that something is. */
function wrongDays(v) {
  const out = {}
  const need = (k, first) => { if (v[k] && !v[first]) out[k] = 'bad.day_missing'; else if (v[k] && v[first] && v[k] < v[first]) out[k] = 'bad.day_order' }
  need('fix_asked', 'submitted')
  need('fix_due', 'fix_asked')
  need('fixed', 'fix_asked')
  if (v.approved && !v.submitted) out.approved = 'bad.day_missing'
  return out
}
function sentBox(r) {
  SENT = { ...Object.fromEntries(DAYS.map((k) => [k, r[k]])), approved: r.approved }
  const was = JSON.stringify(SENT)
  const field = (k) => h('div', { class: 'field' }, h('label', { for: `sent-${k}` }, t(`home.${k}`)), inputFor('date', SENT[k], (v) => { SENT[k] = v }, { id: `sent-${k}` }))
  const save = async () => {
    // A day typed only in part has no value of its own.
    const half = DAYS.filter((k) => byId(`sent-${k}`).validity.badInput)
    const wrong = wrongDays(SENT)
    for (const k of half) wrong[k] = 'bad.date'
    for (const k of [...DAYS, 'approved']) wrongAt(byId(`sent-${k}`), wrong[k] ? t(wrong[k]) : '')
    const first = [...DAYS, 'approved'].find((k) => wrong[k])
    if (first) return byId(`sent-${first}`).focus()
    try {
      await change(() => call('report.set', { id: r.id, set: SENT }))
      await closeBox(true)
      say(t('home.recorded'))
    } catch { /* the person was told */ }
  }
  openBox({
    title: t('home.record_title', { year: String(r.year) }),
    dirty: () => JSON.stringify(SENT) !== was,
    body: () => [h('p', { class: 'hint' }, t('home.record_hint')), h('div', { class: 'halves days' }, DAYS.map(field)),
      h('div', { class: 'in-line' }, h('label', { class: 'pickline' }, h('input', { type: 'checkbox', id: 'sent-approved', checked: SENT.approved, onchange: (e) => { SENT.approved = e.target.checked } }), h('span', {}, t('home.approved'))))],
    foot: () => [h('span', { class: 'gap' }), btn(t('home.cancel'), () => closeBox(), 'quiet'), btn(t('home.save'), save, 'go', { id: 'record-save' })],
  })
}

// ---------- gone ----------
async function removeReport(r) {
  if (r.sample) return clearSample()
  const year = String(r.year)
  if (!(await confirmAsk(t('home.delete_title', { year }), t('home.delete_body'), t('home.delete'), true))) return
  await change(async () => { await call('report.delete', { id: r.id }); say(t('home.deleted', { year })) }).catch(() => {})
}
const openSample = () => change(async () => { const { id } = await call('sample.load'); await openReport(id, 'company') }).catch(() => {})
/** Takes the sample away. What a person changed in it is theirs, so then they are asked first. */
async function clearSample() {
  const r = S.reports.find((x) => x.sample)
  if (!r) return
  const touched = R?.head.sample ? R.head.touched : r.touched
  if (touched && !(await confirmAsk(t('home.clear_title'), t('home.clear_body'), t('sample.clear'), true))) return
  const here = U.id === r.id
  await change(async () => {
    await call('sample.clear')
    if (here) await goHome()
    say(t('home.cleared'))
  }).catch(() => {})
}

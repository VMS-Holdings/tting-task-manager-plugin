// The month: moving through it, the calendar of everybody, the sums, and the files.
const LEAVE_SHORT = (l) => t('kind.short_' + l.kind)

function drawBar() {
  const some = S.staff.length > 0
  if (!show('bar', some)) return clear('bar')
  paint('bar', [S.month, S.month === S.today.slice(0, 7), inputOpen(), U.menu, U.saving], () => [
    h('div', { class: 'move' }, icoBtn('left', t('month.prev'), () => goMonth(monthPlus(S.month, -1)), { id: 'prev' }), h('h1', { 'aria-live': 'polite' }, monthText(S.month)), icoBtn('right', t('month.next'), () => goMonth(monthPlus(S.month, 1)), { id: 'next' }),
      btn(t('month.today'), () => goMonth(S.today.slice(0, 7)), 'small', { id: 'today', disabled: S.month === S.today.slice(0, 7) })),
    gap(),
    openInputBtn(inputOpen() ? '' : 'accent'), exportMenu()])
}
const openInputBtn = (cls) => btn(t('input.title'), () => { U.input = !inputOpen(); draw(); if (U.input) { byId('input').scrollIntoView({ block: 'nearest' }); box.focus({ preventScroll: true }) } }, cls, { id: 'open-input', 'aria-expanded': String(inputOpen()), 'aria-controls': 'input' })
async function goMonth(month) { U.month = month; U.allIssues = false; await load() }

// ---------- files ----------
const exportFile = (what) => once('export', async () => {
  U.menu = false
  U.saving = true
  draw()
  try { await saveFile((await call('export', { what, month: S.month })).file) } finally { U.saving = false; draw() }
})
function exportMenu() {
  const item = (what) => h('button', { type: 'button', role: 'menuitem', 'data-id': 'export-' + what, onclick: () => exportFile(what) }, t('export.' + what, { month: monthText(S.month) }))
  return h('div', { class: 'menu-of' }, btn([U.saving ? spin() : svg('save', 15), t('common.export')], () => openMenu(!U.menu), '', { id: 'export', 'aria-haspopup': 'menu', 'aria-expanded': String(!!U.menu), disabled: !!U.saving }),
    U.menu && h('div', { class: 'menu', role: 'menu', 'aria-label': t('export.title') }, ['sums', 'records', 'leaves'].map(item), h('p', { class: 'hint' }, t('export.hint'))))
}
function openMenu(on) {
  U.menu = on
  drawBar()
  on ? document.querySelector('.menu button').focus() : byId('export')?.focus()
}
document.addEventListener('click', (e) => { if (U.menu && !e.target.closest('.menu-of')) { U.menu = false; drawBar() } })
document.addEventListener('keydown', (e) => {
  if (!U.menu) return
  const all = [...document.querySelectorAll('.menu button')], at = all.indexOf(document.activeElement)
  if (e.key === 'Escape') { e.preventDefault(); openMenu(false) }
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all.at((at + (e.key === 'ArrowDown' ? 1 : -1)) % all.length).focus() }
})

// ---------- before there is anything ----------
function drawFirst() {
  const none = !S.staff.length
  if (!show('first', none || (!S.records && !S.draft))) return clear('first')
  paint('first', [none, inputOpen()], () => none ? [
    h('h1', {}, t('month.first_title')), h('p', {}, t('month.first_body')),
    h('div', { class: 'acts' }, sampleBtn(), btn(t('month.add_staff'), () => openStaff(), '', { id: 'first-staff' }), openInputBtn(''))]
    : [h('p', {}, t('month.empty'))])
  byId('first').classList.toggle('small', !none)
}
const sampleBtn = () => btn(t('sample.load'), () => once('sample', () => doing(async () => {
  const { month } = await call('sample.load')
  Object.assign(U, { month, input: null })
  await load()
  openTab('month')
  byId('read')?.focus({ preventScroll: true })
})), 'accent', { id: 'load-sample' })

// ---------- the calendar ----------
/** `at` is the cell the arrow keys start from: the whole calendar is one stop of the Tab key. */
const C = { at: null, month: null }
function cellFace(c) {
  const time = (v, late, what) => v ? h('span', { class: 'time' + (late ? ' late' : '') }, v, what) : null
  const next = c.next && h('sup', {}, t('common.next_day_short')), miss = () => h('span', { class: 'miss' }, '!')
  const half = c.leaves.length > 0 && h('span', { class: 'kind' }, c.leaves.map(LEAVE_SHORT).join(' ')), asks = c.pending.length > 0 && h('span', { class: 'kind asks' }, LEAVE_SHORT(c.pending[0]))
  const both = [time(c.came, c.late > 0) ?? miss(), time(c.went, c.early > 0, next) ?? (c.state === 'working' || c.state === 'out' ? h('span', { class: 'time none' }, '···') : miss())]
  if (c.came || c.went) return [both, half, asks]
  if (c.state === 'absent') return [h('span', { class: 'absent' }, svg('x', 16)), half, asks]
  if (c.state === 'off') return h('span', { class: 'none' }, '–')
  return [half, asks]
}
const cellClass = (c) => ['cell', c.state, c.leaves.length && c.state !== 'off' && 'on-leave'].filter(Boolean).join(' ')
function drawCalendar() {
  if (!show('month', S.staff.length > 0 && S.rows.length > 0)) return
  paint('calendar-head', [S.until], () => [
    h('h2', {}, t('month.calendar')), S.until && h('span', { class: 'hint' }, t('month.until', { day: plainDay(S.until) })), gap(),
    h('ul', { class: 'legend' }, [[h('span', { class: 'time late' }, '09:25'), 'month.legend_late'], [h('span', { class: 'miss' }, '!'), 'month.legend_missing'], [h('span', { class: 'absent' }, svg('x', 13)), 'month.legend_absent'],
      [h('i', { class: 'swatch on-leave' }), 'month.legend_leave'], [h('i', { class: 'swatch asks' }), 'status.pending'], [h('i', { class: 'swatch off' }, '–'), 'month.legend_off']].map(([mark, key]) => h('li', {}, h('span', { 'aria-hidden': 'true' }, mark), t(key))))])
  const place = byId('calendar'), left = place.scrollLeft, top = place.scrollTop
  const drawn = paint('calendar', [S.month, S.days, S.rows.map((r) => [r.staff, r.name, r.cells])], () => h('table', { class: 'days', onkeydown: moveCell, onfocusin: (e) => { const b = e.target.closest('[data-at]'); if (b) stopAt(b.dataset.at) } },
    h('thead', {}, h('tr', {}, h('th', { scope: 'col', class: 'corner' }, t('month.staff')), S.days.map((d, i) => h('th', { scope: 'col', class: [d.today && 'today', d.holiday != null && 'holiday', d.weekday > 5 && 'weekend'].filter(Boolean).join(' ') },
      h('button', { type: 'button', 'data-day': d.day, 'data-at': `0:${i}`, tabindex: -1, 'aria-label': [dayText(d.day), d.today && t('month.today'), d.holiday != null && (d.holiday || t('month.holiday_title'))].filter(Boolean).join(', '), title: d.holiday || t('month.holiday_add', { day: plainDay(d.day) }), onclick: () => openHoliday(d.day) },
        h('b', {}, Number(d.day.slice(8))), h('span', {}, d.holiday || weekdayName(d.weekday))))))),
    h('tbody', {}, S.rows.map((r, y) => h('tr', { 'data-id': 'line' + r.staff }, h('th', { scope: 'row' }, h('button', { type: 'button', class: 'name', 'data-id': 'row' + r.staff, onclick: () => openPerson(r.staff), title: r.name }, h('span', {}, r.name))),
      r.cells.map((c, i) => h('td', { class: S.days[i].today ? 'today' : '' }, h('button', { type: 'button', class: cellClass(c), 'data-cell': `${r.staff}:${c.day}`, 'data-at': `${y + 1}:${i}`, tabindex: -1, 'aria-label': t('cell.label', { name: r.name, day: dayText(c.day), what: signed(whatOf(c)) }), onclick: () => openDay(r.staff, c.day) }, cellFace(c)))))))))
  if (!drawn) return
  if (C.month !== S.month) { C.month = S.month; C.at = null; requestAnimationFrame(seeDay) } else { place.scrollLeft = left; place.scrollTop = top }
  stopAt(C.at ?? `1:${Math.max(0, S.days.findIndex((d) => d.day === (seenDay() ?? S.days[0].day)))}`)
}
const seenDay = () => S.days.find((d) => d.today)?.day ?? S.until
/** Today, or the last day with records, is at the right with one more day after it. */
function seeDay() {
  const place = byId('calendar'), day = seenDay(), head = day && place.querySelector(`[data-day="${day}"]`)?.parentElement
  if (head) place.scrollLeft = head.offsetLeft + head.offsetWidth * 2 - place.clientWidth
}
function stopAt(at) {
  const all = byId('calendar').querySelectorAll('[data-at][tabindex="0"]')
  for (const b of all) b.tabIndex = -1
  const b = byId('calendar').querySelector(`[data-at="${at}"]`) ?? byId('calendar').querySelector('[data-at="1:0"]')
  if (b) { b.tabIndex = 0; C.at = b.dataset.at }
}
function moveCell(e) {
  const by = { ArrowLeft: [0, -1], ArrowRight: [0, 1], ArrowUp: [-1, 0], ArrowDown: [1, 0] }[e.key], from = e.target.closest('[data-at]')?.dataset.at.split(':').map(Number)
  if (!by || !from) return
  const next = byId('calendar').querySelector(`[data-at="${from[0] + by[0]}:${from[1] + by[1]}"]`)
  e.preventDefault()
  next?.focus()
}

// ---------- the sums ----------
const SUMS = ['workdays', 'came', 'worked', 'extra', 'late', 'early', 'absent', 'missing', 'leave']
function drawSums() {
  if (!S.rows.length) return
  paint('sums', [S.rows.map((r) => [r.staff, r.name, r.sum])], () => [h('h2', {}, t('month.sums')), h('div', { class: 'scroll' }, h('table', { class: 'table press' },
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('month.staff')), SUMS.map((k) => h('th', { scope: 'col', class: 'num' }, t('sum.' + k))))),
    h('tbody', {}, S.rows.map(({ staff, name, sum: s }) => h('tr', { 'data-id': 'sum-row' + staff, onclick: () => openPerson(staff) }, h('th', { scope: 'row' }, h('button', { type: 'button', class: 'name', 'data-id': 'sum' + staff }, name)),
      num(t('unit.days', { n: s.workdays })), num(t('unit.days', { n: s.came })), num(hours(s.worked)), num(orNone(s.extra, hours(s.extra))),
      num(orNone(s.late.n, t('sum.times_minutes', s.late))), num(orNone(s.early.n, t('sum.times_minutes', s.early))), num(orNone(s.absent, h('b', { class: 'bad' }, t('unit.days', { n: s.absent })))),
      num(orNone(s.missing, h('b', { class: 'warn' }, t('unit.count', { n: s.missing })))), num(orNone(s.leave, t('unit.days', { n: s.leave }))))))))])
}
function drawMonth() {
  drawBar()
  drawFirst()
  drawApplied()
  drawInput()
  drawIssues()
  drawReview()
  drawCalendar()
  drawSums()
  byId('work').className = !byId('input').hidden && !byId('issues').hidden && !S.draft?.rows.length ? 'side' : ''
}

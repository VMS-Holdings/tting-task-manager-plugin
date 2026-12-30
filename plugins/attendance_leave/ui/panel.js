// The panel at the side, its fields, the question about balances, and what the calendar opens in it.
let P = null
/** `state` is what the fields write into: a changed one is asked about before it is dropped. `back` opens what was there before. `place` is where the person is with it open; a question has none. */
function openPanel(title, body, { place = null, state = null, foot = null, wide = false, submit = null, first = null, back = null } = {}) {
  const from = P ? P.from : { el: document.activeElement, at: handle(document.activeElement) }
  P = { place, state, was: JSON.stringify(state), from, back }
  byId('app').inert = true
  put('say')
  const inner = h(submit ? 'form' : 'div', { class: 'inside', ...(submit && { novalidate: true, oninput: clearBad, onsubmit: (e) => { e.preventDefault(); once('panel', submit) } }) },
    h('div', { class: 'content' }, body), foot && h('footer', {}, foot))
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet' + (wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: -1 },
    h('header', {}, back && icoBtn('back', t('common.close'), closePanel), h('h2', {}, title), icoBtn('x', t('common.close'), () => closePanel(true), { id: 'panel-close' })), inner))
  const at = first && byId('panel').querySelector(`[data-field="${first}"]`)
  ;(at || byId('panel').querySelector('.sheet')).focus()
  mark()
}
async function closePanel(all) {
  if (!P || P.asking) return
  const mine = P
  if (JSON.stringify(P.state) !== P.was) {
    P.asking = true
    const go = await confirmAsk(t('common.leave_ask'), t('common.leave_body'), t('common.leave'), true)
    mine.asking = false
    if (!go || P !== mine) return
  }
  all === true ? shutPanel() : donePanel()
}
/** After saving, or when nothing is lost: what was there before comes back. */
function donePanel() { P?.back ? P.back() : shutPanel() }
function shutPanel() {
  const from = P?.from
  P = null
  byId('app').inert = false
  put('panel')
  const back = from?.el?.isConnected ? from.el : from?.at && document.querySelector(from.at)
  if (back && back !== document.body) back.focus({ preventScroll: true })
  mark()
}
const saveBtn = (text = t('common.save')) => h('button', { type: 'submit', class: 'btn accent', id: 'save' }, text)
const gap = () => h('span', { class: 'gap' })

// ---------- fields ----------
const reason = (name) => h('span', { class: 'bad', role: 'alert', 'data-bad': name, hidden: true })
/** One field with its name, a hint and a place for what is wrong with it. */
function field(name, label, control, hint = null) {
  const input = control.matches('input, select, textarea') ? control : control.querySelector('input, select, textarea')
  input?.setAttribute('data-field', name)
  return h('label', { class: 'field' }, h('span', { class: 'name' }, label), control, reason(name), hint && h('span', { class: 'hint' }, hint))
}
const input = (state, name, type = 'text', extra = {}) => h('input', { type, value: state[name] ?? '', autocomplete: 'off', ...extra, oninput: (e) => { state[name] = e.target.value; extra.oninput?.(e) } })
const optional = (label) => [label, h('span', { class: 'opt' }, `(${t('common.optional')})`)]
function showBad(root, bad) {
  for (const el of root.querySelectorAll('[data-bad]')) { el.textContent = sayText(bad[el.dataset.bad]); el.hidden = !bad[el.dataset.bad] }
  for (const el of root.querySelectorAll('[data-field]')) bad[el.dataset.field] ? el.setAttribute('aria-invalid', 'true') : el.removeAttribute('aria-invalid')
  root.querySelector('[aria-invalid]')?.focus()
  const rest = Object.keys(bad).find((k) => !root.querySelector(`[data-bad="${k}"]`))
  if (rest) say(sayText(bad[rest]), { error: true, ms: 6000 })
}
function clearBad(e) {
  // Ticking the next day is the answer to what is wrong with the going.
  const name = e.target.dataset?.field === 'next' ? 'went' : e.target.dataset?.field
  const wrong = name ? e.currentTarget.querySelectorAll(`[data-field="${name}"][aria-invalid]`) : []
  if (!wrong.length) return
  for (const el of wrong) el.removeAttribute('aria-invalid')
  for (const el of e.currentTarget.querySelectorAll(`[data-bad="${name}"]`)) el.hidden = true
}
/** A time as text, so it is the same 24 hours in every language. */
function timeInput(state, name, { onsettle = () => {}, ...extra } = {}) {
  return h('input', { type: 'text', inputmode: 'numeric', class: 'time', autocomplete: 'off', maxlength: 8, placeholder: '--:--', value: state[name] ?? '', ...extra,
    oninput: (e) => { state[name] = e.target.value },
    onchange: (e) => {
      const got = readTime(e.target.value)
      if (got) { state[name] = e.target.value = got.time; if (got.next && name === 'went') state.next = true }
      onsettle()
    } })
}
/** What the server is told: a time, nothing, or what was written, which it then calls wrong. */
const timeSent = (text) => { const s = (text ?? '').trim(); return s ? readTime(s)?.time ?? s : null }
/** The two times of a day. With `guess`, going home before coming ticks the next day; without it the server asks. */
function timeFields(state, { now = false, was = null, guess = true, changed = () => {} } = {}) {
  let touched = state.next || !guess
  const next = h('input', { type: 'checkbox', checked: state.next, 'data-field': 'next', onchange: (e) => { state.next = e.target.checked; touched = true; changed() } })
  const settle = () => {
    const a = readTime(state.came || was?.came || ''), b = readTime(state.went ?? '')
    if (!touched && a && b) state.next = state.next || minutesOf(b.time) < minutesOf(a.time)
    if (!state.went) state.next = false
    next.checked = state.next
    changed()
  }
  const came = timeInput(state, 'came', { onsettle: settle, placeholder: was?.came ?? '--:--' }), went = timeInput(state, 'went', { onsettle: settle, placeholder: was?.went ?? '--:--' })
  const nowBtn = (el, name) => now && btn(t('record.now'), () => { state[name] = el.value = clock(); el.removeAttribute('aria-invalid'); settle() }, 'small', { 'data-key': 'now-' + name })
  return [
    h('div', { class: 'field' }, h('label', { class: 'name', for: 'f-came' }, t('record.came')), h('span', { class: 'withbtn' }, Object.assign(came, { id: 'f-came' }), nowBtn(came, 'came')), reason('came')),
    h('div', { class: 'field' }, h('label', { class: 'name', for: 'f-went' }, t('record.went')), h('span', { class: 'withbtn' }, Object.assign(went, { id: 'f-went' }), nowBtn(went, 'went')), reason('went'), h('label', { class: 'check' }, next, t('common.next_day'))),
  ].map((el, i) => { (i ? went : came).dataset.field = i ? 'went' : 'came'; return el })
}

// ---------- what else changes ----------
/** Some changes move the balance of people. Who and by how much is seen first. Null: the person went back. */
async function changeBalances(method, args) {
  const look = await call(method, { ...args, dry: true })
  if (look?.bad) return look
  if (look?.changes?.length && !await askImpact(look.changes)) return null
  return call(method, args)
}
let answer = null
function askImpact(changes) {
  const at = document.activeElement
  byId('panel').inert = byId('app').inert = true
  return new Promise((resolve) => {
    answer = (go) => { answer = null; put('ask'); byId('panel').inert = false; byId('app').inert = !!P; at?.focus?.({ preventScroll: true }); resolve(go) }
    const title = t('impact.title', { n: changes.length })
    put('ask', h('div', { class: 'scrim', onclick: () => answer?.(false) }), h('div', { class: 'dialog', role: 'alertdialog', 'aria-modal': 'true', 'aria-label': title },
      h('h2', {}, title), h('ul', {}, changes.map((c) => h('li', {}, t('impact.line', c)))),
      h('footer', {}, gap(), btn(t('common.cancel'), () => answer(false), '', { id: 'impact-no' }), btn(t('impact.go'), () => answer(true), 'accent', { id: 'impact-go' }))))
    byId('impact-go').focus()
  })
}

// ---------- one day of one person ----------
const rowOf = (staff) => S.rows.find((r) => r.staff === staff)
const cellOf = (staff, day) => rowOf(staff)?.cells.find((c) => c.day === day)
const staffOf = (id) => S.staff.find((s) => s.id === id)
const wentText = (c) => c.next ? `${c.went} ${t('common.next_day_short')}` : c.went
/** Everything a cell shows, in words. */
function whatOf(c) {
  const leaves = c.leaves.map(kindText)
  const state = c.state === 'leave' && leaves.length ? null : c.state === 'done' ? null : t('cell.' + c.state)
  return [state, ...leaves, c.came && t('cell.came_at', { time: c.came }), c.went && t('cell.went_at', { time: wentText(c) }),
    c.late > 0 && t('cell.late', { n: c.late }), c.early > 0 && t('cell.early', { n: c.early }), ...c.pending.map((l) => t('cell.pending', { kind: kindText(l) }))].filter(Boolean)
}
const planText = (p) => t('record.plan', { from: p.from, to: p.next ? `${p.to} ${t('common.next_day_short')}` : p.to })

function openDay(staff, day, { first = null, back = null } = {}) {
  const c = cellOf(staff, day), name = staffOf(staff)?.name ?? ''
  const state = { came: c?.came ?? '', went: c?.went ?? '', next: !!c?.next, rest: c?.rest ?? '', note: c?.note ?? '' }
  const said = c && whatOf(c).filter((x) => !x.includes(c.came || '\n') && !x.includes(c.went || '\n'))
  const submit = async () => {
    const rest = String(state.rest).trim()
    const r = await call('record.save', { staff, day, came: timeSent(state.came), went: timeSent(state.went), next: !!state.went && state.next, rest: rest === '' ? null : Number(rest), note: state.note.trim() || null })
    if (r.bad) return showBad(byId('panel'), r.bad)
    await load()
    donePanel()
    say(t('common.saved'))
  }
  const remove = () => once('panel', async () => {
    const { removed } = await call('record.delete', { staff, day })
    await load()
    donePanel()
    say(t('common.deleted'), { ms: 10000, act: [t('common.undo'), () => run(() => call('record.restore', { removed }))] })
  })
  openPanel(`${name} · ${dayText(day)}`, [
    c && h('p', { class: 'facts' }, c.plan && h('span', {}, planText(c.plan)), said.map((x) => tag(x)), c.worked != null && h('span', {}, t('record.worked', { time: hours(c.worked) })), c.extra > 0 && h('span', {}, t('record.extra', { time: hours(c.extra) }))),
    reason('day'),
    h('div', { class: 'pair' }, timeFields(state, { now: day === S.today, guess: !!c?.plan?.next })),
    field('rest', optional(t('record.rest')), input(state, 'rest', 'number', { min: 0, step: 1, inputmode: 'numeric' }), t('record.rest_hint')),
    field('note', optional(t('record.note')), input(state, 'note', 'text', { maxlength: 200 })),
  ], { place: `${back ? `person-${staff}/` : ''}day-${staff}.${day}`, state, submit, back, first: first ?? (c?.state === 'no_out' || (c?.came && !c.went) ? 'went' : 'came'), foot: [c?.has && btn(t('record.delete'), remove, 'danger quiet', { id: 'delete' }), gap(), saveBtn()] })
}

// ---------- one month of one person ----------
function openPerson(staff) {
  const row = rowOf(staff)
  if (!row) return
  const head = ['day', 'plan', 'came', 'went', 'rest', 'worked', 'extra', 'verdict', 'note']
  const line = (c) => {
    const rest = c.came && c.went && c.worked != null ? minutesOf(c.went) + (c.next ? 1440 : 0) - minutesOf(c.came) - c.worked : c.rest
    const verdict = whatOf(c).filter((x) => !(c.came && x === t('cell.came_at', { time: c.came })) && !(c.went && x === t('cell.went_at', { time: wentText(c) })))
    return h('tr', { class: c.state === 'off' ? 'dim' : '' },
      h('th', { scope: 'row' }, link(dayText(c.day), () => openDay(staff, c.day, { back: () => openPerson(staff) }), { 'data-key': 'p' + c.day })),
      num(c.plan ? t('common.to', { from: c.plan.from, to: c.plan.to }) : ''), h('td', { class: 'num' + (c.late > 0 ? ' late' : '') }, c.came), h('td', { class: 'num' + (c.early > 0 ? ' late' : '') }, c.went && wentText(c)),
      num(rest == null ? '' : hours(rest)), num(c.worked == null ? '' : hours(c.worked)), num(c.extra > 0 ? hours(c.extra) : ''),
      h('td', { class: 'verdict' }, verdict.join(', ') || (c.state === 'done' ? t('cell.done') : '')), h('td', { class: 'memo' }, c.note))
  }
  openPanel(t('person.month', { name: row.name, month: monthText(S.month) }), [
    h('h3', {}, t('person.weeks')),
    h('ul', { class: 'weeks' }, row.weeks.map((w) => h('li', {}, h('span', {}, t('common.to', { from: plainDay(w.from), to: plainDay(w.to) })), h('b', { class: 'num' }, hours(w.worked)),
      w.left != null && h('span', { class: w.left < 0 ? 'bad' : 'hint' }, t(w.left < 0 ? 'person.week_over' : 'person.week_left', { time: hours(w.left) }))))),
    h('div', { class: 'scroll' }, h('table', { class: 'table' }, h('thead', {}, h('tr', {}, head.map((k) => h('th', { scope: 'col', class: ['day', 'verdict', 'note'].includes(k) ? '' : 'num' }, t('person.' + k))))),
      h('tbody', {}, row.cells.filter((c) => c.state !== 'out' || c.has).map(line)))),
  ], { place: 'person-' + staff, wide: true })
}

// ---------- a day off for everybody ----------
function openHoliday(day) {
  const had = S.holidays.find((x) => x.day === day)
  const state = { name: had?.name ?? '' }
  const submit = async () => {
    const r = await changeBalances('holiday.save', { rows: [{ day, name: state.name.trim() }] })
    if (!r) return
    if (r.bad) return showBad(byId('panel'), r.bad)
    shutPanel()
    await load()
    say(t('common.saved'))
  }
  openPanel(`${t('month.holiday_title')} · ${dayText(day)}`, [reason('day'), field('name', optional(t('holiday.name')), input(state, 'name', 'text', { maxlength: 40, placeholder: t('holiday.name_hint') }))], {
    place: 'holiday-' + day, state, submit, first: 'name', foot: [had && btn(t('common.delete'), () => once('panel', () => dropHoliday(had)), 'danger quiet', { id: 'delete' }), gap(), saveBtn(had ? t('common.save') : t('month.holiday_add', { day: plainDay(day) }))] })
}
async function dropHoliday({ day, name }) {
  if (!await changeBalances('holiday.delete', { day })) return
  if (P) shutPanel()
  await load()
  say(t('common.deleted'), { ms: 10000, act: [t('common.undo'), () => run(() => call('holiday.save', { rows: [{ day, name }] }))] })
}

// The panel at the side, its fields, the question about balances, and what the calendar opens in it.
let P = null
/** The open panel while it is drawn again with what was changed elsewhere. */
let carry = null
/** What becomes of an open panel: `ended` is said when nothing was typed in it, else `note` stays on top of what was. */
const GONE = { ended: 'edit.gone_closed', note: 'edit.lost' }, PUTS_BACK = { ended: 'edit.gone_closed', note: 'edit.gone' }, DECIDED = { ended: 'bad.not_pending', note: 'bad.not_pending' }, SETTLED = { ended: 'edit.settled', note: 'edit.settled' }
/**
 * `state` is what the fields write into and `kept` what they were: a changed one is asked about before it is dropped. `back` opens what was there before. `place` is where the person is with it open; a question has none.
 * `now` tells what it shows by now: `{ shown, fields }`, one of the four above, or null when that cannot be told. `fit` and `same` are for what is not one field each. `redo(state)` opens it again. `pairs`: fields that only mean something together.
 */
function openPanel(title, body, { place = null, state = null, kept = state, foot = null, wide = false, submit = null, first = null, back = null, now = null, pairs = [], redo }) {
  const held = carry, from = P ? P.from : { el: document.activeElement, at: handle(document.activeElement) }
  P = Object.assign(held ?? { note: null, over: false }, { place, state, was: JSON.stringify(kept), base: structuredClone(kept), shown: JSON.stringify(now?.()?.shown), from, back, now, pairs, redo })
  byId('app').inert = true
  if (!held) put('say')
  const inner = h(submit ? 'form' : 'div', { class: 'inside', ...(submit && { novalidate: true, oninput: clearBad, onsubmit: (e) => { e.preventDefault(); once('panel', submit) } }) },
    h('div', { class: 'content' }, body), foot && h('footer', {}, foot))
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet' + (wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: -1 },
    h('header', {}, back && icoBtn('back', t('common.close'), closePanel), h('h2', {}, title), icoBtn('x', t('common.close'), () => closePanel(true), { id: 'panel-close' })), inner))
  drawNote()
  if (held) return
  const at = first && byId('panel').querySelector(`[data-field="${first}"]`)
  ;(at || byId('panel').querySelector('.sheet')).focus()
  mark()
}
function drawNote() {
  byId('panel-note')?.remove()
  if (P.note) byId('panel').querySelector('.sheet > header').after(h('p', { class: 'note', role: 'status', id: 'panel-note' }, t(P.note)))
}
async function closePanel(all) {
  if (!P || P.asking) return
  const mine = P
  if (!untouched()) {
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

// ---------- an open panel, and what is changed elsewhere ----------
const untouched = () => JSON.stringify(P.state) === P.was
/** A letter that is still being composed, or half a date, would be lost by drawing. */
const midWord = () => !!TYPED.composing || !!document.activeElement?.validity?.badInput
function redrawPanel(state = P.state) {
  carry = P
  try { drawAround(() => carry.redo(state), true) } finally { carry = null }
}
const isChanged = (k, a, b) => JSON.stringify(a[k]) !== JSON.stringify(b[k])
/** What was typed stays, the rest takes the new values. */
const mixFields = ({ state, base, pairs }, now) => Object.fromEntries(Object.keys(now).map((k) => [k, (pairs.find((p) => p.includes(k)) ?? [k]).some((x) => isChanged(x, state, base)) ? state[k] : now[k]]))
/** Brings the open panel up to what was changed elsewhere. False when a person has to look before it may be saved. */
function followPanel(forced = false) {
  const mine = P
  if (!mine?.now || mine.over || mine.asking || !forced && (ownWork || midWord())) return true
  const now = mine.now()
  if (now?.ended) {
    if (untouched()) { shutPanel(); say(t(now.ended), { ms: 6000 }) } else { Object.assign(mine, { over: true, note: now.note }); drawNote() }
    return false
  }
  if (!now || JSON.stringify(now.shown) === mine.shown) return true
  // Left as it was found, the field the person is in takes the new value too.
  if (untouched()) TYPED.field = null
  const same = now.same ? now.same(mine.state) : !now.fields || JSON.stringify(now.fields) === mine.was, state = now.fit ? now.fit(mine.state) : now.fields ? mixFields(mine, now.fields) : mine.state
  if (now.note) mine.note = now.note
  else if (!same) mine.note = JSON.stringify(state) === JSON.stringify(now.fields) ? null : 'edit.changed'
  redrawPanel(state)
  return same
}
const lookAgain = () => { say(t('edit.again'), { error: true, ms: 6000 }) }
/**
 * Sends a change made from what the screen shows. When something was changed since that was read, the server does nothing: it is
 * read first, and sent again when `same` says that it still means the same. Nothing comes back when a person has to look, or went back.
 */
async function sendSure(work, same, read = load) {
  for (let n = 0; n < 3; n++) {
    const r = await work()
    if (!r?.stale) return r
    await read()
    if (!same()) return null
  }
  throw new Error('error.failed')
}
/** Saves what is open, reads the screen again and closes it. `make(fields, before)` gives the method and what to send. */
const savePanel = (make, { send = (method, args) => call(method, { ...args, rev: S.rev }), read, said = () => t('common.saved') } = {}) => doing(async () => {
  const mine = P
  const r = await sendSure(() => send(...make(mine.state, mine.base)), () => P === mine && (followPanel(true) || (P === mine && !mine.over && lookAgain())), read)
  if (!r) return
  if (r.bad) return P === mine && showBad(byId('panel'), r.bad)
  await load()
  if (P === mine) donePanel()
  say(said(r))
})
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
  const nowBtn = (el, name) => now && btn(t('record.now'), () => { state[name] = el.value = clock(); el.removeAttribute('aria-invalid'); settle() }, 'small', { 'data-id': 'now-' + name })
  return [
    h('div', { class: 'field' }, h('label', { class: 'name', for: 'f-came' }, t('record.came')), h('span', { class: 'withbtn' }, Object.assign(came, { id: 'f-came' }), nowBtn(came, 'came')), reason('came')),
    h('div', { class: 'field' }, h('label', { class: 'name', for: 'f-went' }, t('record.went')), h('span', { class: 'withbtn' }, Object.assign(went, { id: 'f-went' }), nowBtn(went, 'went')), reason('went'), h('label', { class: 'check' }, next, t('common.next_day'))),
  ].map((el, i) => { (i ? went : came).dataset.field = i ? 'went' : 'came'; return el })
}

// ---------- what else changes ----------
/** Some changes move the balance of people. Who and by how much is seen first. Null: the person went back. */
async function changeBalances(method, args) {
  const { rev } = S, look = await call(method, { ...args, rev, dry: true })
  if (look?.bad || look?.stale) return look
  if (look?.changes?.length && !await askImpact(look.changes)) return null
  return call(method, { ...args, rev })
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

const dayFields = (c) => ({ came: c?.came ?? '', went: c?.went ?? '', next: !!c?.next, rest: c?.rest ?? '', note: c?.note ?? '' })
function openDay(staff, day, { first = null, back = null, typed = null } = {}) {
  const c = cellOf(staff, day), name = staffOf(staff)?.name ?? '', had = !!c?.has
  const kept = dayFields(c), state = typed ?? { ...kept }
  const said = c && whatOf(c).filter((x) => !x.includes(c.came || '\n') && !x.includes(c.went || '\n'))
  const submit = () => savePanel((s) => {
    const rest = String(s.rest).trim()
    return ['record.save', { staff, day, came: timeSent(s.came), went: timeSent(s.went), next: !!s.went && s.next, rest: rest === '' ? null : Number(rest), note: s.note.trim() || null }]
  })
  const remove = () => once('panel', () => doing(async () => {
    const { removed } = await call('record.delete', { staff, day })
    await load()
    donePanel()
    say(t('common.deleted'), { ms: 10000, act: [t('common.undo'), () => run(() => call('record.restore', { removed }))] })
  }))
  const now = () => {
    const x = cellOf(staff, day)
    return !staffOf(staff) ? GONE : !x ? null : had && !x.has ? PUTS_BACK : { shown: [name, x], fields: dayFields(x) }
  }
  openPanel(`${name} · ${dayText(day)}`, [
    c && h('p', { class: 'facts' }, c.plan && h('span', {}, planText(c.plan)), said.map((x) => tag(x)), c.worked != null && h('span', {}, t('record.worked', { time: hours(c.worked) })), c.extra > 0 && h('span', {}, t('record.extra', { time: hours(c.extra) }))),
    reason('day'),
    h('div', { class: 'pair' }, timeFields(state, { now: day === S.today, guess: !!c?.plan?.next })),
    field('rest', optional(t('record.rest')), input(state, 'rest', 'number', { min: 0, step: 1, inputmode: 'numeric' }), t('record.rest_hint')),
    field('note', optional(t('record.note')), input(state, 'note', 'text', { maxlength: 200 })),
  ], { place: `${back ? `person-${staff}/` : ''}day-${staff}.${day}`, state, kept, submit, back, now, pairs: [['went', 'next']], redo: (typed) => openDay(staff, day, { first, back, typed }), first: first ?? (c?.state === 'no_out' || (c?.came && !c.went) ? 'went' : 'came'), foot: [c?.has && btn(t('record.delete'), remove, 'danger quiet', { id: 'delete' }), gap(), saveBtn()] })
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
      h('th', { scope: 'row' }, link(dayText(c.day), () => openDay(staff, c.day, { back: () => openPerson(staff) }), { 'data-id': 'p' + c.day })),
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
  ], { place: 'person-' + staff, wide: true, redo: () => openPerson(staff), now: () => { const x = rowOf(staff); return !staffOf(staff) ? GONE : x ? { shown: [S.month, x] } : null } })
}

// ---------- a day off for everybody ----------
const holidayOf = (day) => S.holidays.find((x) => x.day === day)
function openHoliday(day, typed = null) {
  const had = holidayOf(day), kept = { name: had?.name ?? '' }, state = typed ?? { ...kept }
  const submit = () => savePanel((s) => ['holiday.save', { rows: [{ day, name: s.name.trim() }], rename: true }], { send: changeBalances })
  const now = () => { const x = holidayOf(day); return had && !x ? PUTS_BACK : { shown: x, fields: { name: x?.name ?? '' } } }
  openPanel(`${t('month.holiday_title')} · ${dayText(day)}`, [reason('day'), field('name', optional(t('holiday.name')), input(state, 'name', 'text', { maxlength: 40, placeholder: t('holiday.name_hint') }))], {
    place: 'holiday-' + day, state, kept, submit, now, redo: (typed) => openHoliday(day, typed), first: 'name', foot: [had && btn(t('common.delete'), () => once('panel', () => dropHoliday(had)), 'danger quiet', { id: 'delete' }), gap(), saveBtn(had ? t('common.save') : t('month.holiday_add', { day: plainDay(day) }))] })
}
const dropHoliday = (x) => doing(async () => {
  const { day, name } = x
  if (!await sendSure(() => changeBalances('holiday.delete', { day }), () => JSON.stringify(holidayOf(day)) === JSON.stringify(x) || lookAgain())) return
  if (P) shutPanel()
  await load()
  say(t('common.deleted'), { ms: 10000, act: [t('common.undo'), () => run(() => call('holiday.save', { rows: [{ day, name }], back: true }))] })
})

// Where the staff differ from the HR records plugin. It is asked for in the background; nothing changes before "apply".
let HR = null
const Ask = { rev: null, busy: false }
/** Asked again whenever something here was changed. */
async function askHr() {
  if (Ask.busy || Ask.rev === S.rev) return
  Object.assign(Ask, { busy: true, rev: S.rev })
  try { HR = await call('hr.read') } catch (e) { console.error(e) } finally { Ask.busy = false }
  if (U.tab === 'staff') drawStaff()
}
const hrNote = () => HR && h('div', { class: 'note hr-note' }, h('span', {}, t('hr.note', { n: HR.rows.length })), btn(t('hr.look'), openHr, 'small', { id: 'open-hr' }))

function openHr() {
  const { rows, read_on } = HR
  /** By the id there: who it is here, the fields to take over and the name of a new one. */
  const picks = {}
  const optionOf = (r, as = picks[r.id]?.as) => r.state === 'change' ? r : r.options.find((o) => String(o.staff) === String(as))
  const sent = () => rows.filter((r) => picks[r.id] && (r.state !== 'change' || picks[r.id].fields.length)).map((r) => ({ id: r.id, ...picks[r.id] }))
  const pick = (r, as, fields = []) => { if (as == null) delete picks[r.id]; else picks[r.id] = { as, fields, ...(as === 'new' && r.called && { name: r.called }) } }
  const told = (day) => day ? fullDay(day) : t('common.none')
  const about = (x) => [x.dept, t('hr.joined_on', { date: fullDay(x.joined) }), x.last_day && `${t('staff.last_day')} ${fullDay(x.last_day)}`].filter(Boolean).join(' · ')
  const tick = (label, on, onchange, extra) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: on, onchange: (e) => { onchange(e.target.checked); draw() }, ...extra }), h('span', {}, label))
  const easy = rows.filter((r) => r.state !== 'who'), likely = rows.filter((r) => r.likely)
  const fieldsOf = (r) => optionOf(r)?.changes.map((c) => tick([t('staff.' + c.k), ' ', h('span', { class: 'was' }, told(c.from)), ' → ', h('b', {}, told(c.to))], !!picks[r.id]?.fields.includes(c.k), (on) => {
    const now = picks[r.id]?.fields ?? []
    pick(r, r.state === 'change' ? r.staff : picks[r.id].as, on ? [...now, c.k] : now.filter((k) => k !== c.k))
  }, { 'data-key': `${r.id}-${c.k}` }))
  const line = (r) => h('li', { 'data-hr': r.id },
    h('p', { class: 'hr-name' }, r.state === 'new' && h('input', { type: 'checkbox', checked: !!picks[r.id], 'data-key': r.id + '-new', 'aria-label': `${t('hr.new')}: ${r.name}`, onchange: (e) => { pick(r, e.target.checked ? 'new' : null); draw() } }),
      h('b', {}, r.name), h('span', { class: 'hint' }, about(r)), tag(t('hr.' + r.state), { new: 'new', change: 'change', who: 'fix' }[r.state])),
    r.state === 'who' && h('label', { class: 'field' }, h('span', { class: 'name' }, t('hr.who_ask')), select(picks[r.id]?.as, [['', t('hr.pick')], ...r.options.map((o) => [o.staff, `${o.name} (${about(o)})`]), ['new', t('hr.as_new')]], (v) => { pick(r, v === '' ? null : v === 'new' ? v : Number(v)); draw() }, { 'data-key': r.id + '-who' })),
    picks[r.id]?.name != null && h('label', { class: 'field' }, h('span', { class: 'name' }, t('hr.call_it')), h('input', { type: 'text', maxlength: 60, value: picks[r.id].name, 'data-key': r.id + '-name', oninput: (e) => { picks[r.id].name = e.target.value } })),
    fieldsOf(r), r.state === 'who' && optionOf(r) && h('p', { class: 'hint' }, t('hr.remember')))
  const list = h('div', { class: 'stack' }), save = saveBtn('')
  function draw() {
    const at = list.contains(document.activeElement) ? handle(document.activeElement) : null
    list.replaceChildren(...[
      easy.length > 1 && tick(t('hr.all'), easy.every((r) => picks[r.id] && (r.state === 'new' || picks[r.id].fields.length === r.changes.length)), (on) => { for (const r of easy) pick(r, on ? r.staff ?? 'new' : null, on ? r.changes?.map((c) => c.k) : []) }, { id: 'hr-all' }),
      likely.length > 0 && h('div', {}, btn(t('hr.likely', { n: likely.length }), () => { for (const r of likely) if (!picks[r.id]) pick(r, r.options[0].staff); draw() }, 'small', { id: 'hr-likely' })),
      h('ul', { class: 'hr' }, rows.map(line)), rows.some((r) => picks[r.id]?.as === 'new') && h('p', { class: 'hint' }, t('hr.hours'))].filter(Boolean))
    save.textContent = t('hr.apply', { n: sent().length })
    save.disabled = !sent().length
    if (at) list.querySelector(at)?.focus({ preventScroll: true })
  }
  const submit = async () => {
    const out = await changeBalances('hr.take', { rows: sent() })
    if (!out) return
    shutPanel()
    await load()
    say(t('hr.done', { n: out.matched }))
  }
  draw()
  openPanel(t('hr.title'), [h('p', {}, t('hr.help')), read_on && h('p', { class: 'note' }, t('hr.read_on', { date: fullDay(read_on) })), list], { place: 'hr', state: picks, submit, foot: [gap(), save] })
}

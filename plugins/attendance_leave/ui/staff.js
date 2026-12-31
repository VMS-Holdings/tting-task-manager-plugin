// The people: when they joined and when they work.
function drawStaff() {
  askHr()
  const now = S.staff.filter((s) => !s.gone), gone = S.staff.filter((s) => s.gone)
  paint('staff-bar', [], () => [h('h1', {}, t('tab.staff')), gap(), btn([svg('plus', 15), t('staff.new')], () => openStaff(), 'accent', { id: 'new-staff' })])
  const line = (s) => h('tr', { 'data-id': 'staff' + s.id, class: s.gone ? 'dim' : '', onclick: () => openStaff(s) },
    h('th', { scope: 'row' }, h('button', { type: 'button', class: 'name', 'data-id': 'person' + s.id }, s.name), s.sample && tag(t('common.sample'))),
    h('td', {}, fullDay(s.joined)), h('td', {}, weekdaysText(s.weekdays)), h('td', { class: 'num' }, t('common.to', { from: s.starts, to: s.ends <= s.starts ? `${s.ends} ${t('common.next_day_short')}` : s.ends })), h('td', {}, s.last_day && fullDay(s.last_day)))
  paint('people', [S.staff, U.gone, HR], () => !S.staff.length ? h('div', { class: 'first' }, h('p', {}, t('staff.empty')), HR?.old && h('p', {}, t('hr.old')), h('div', { class: 'acts' }, HR?.rows.length > 0 && btn(t('hr.bring'), () => openHr(), 'accent', { id: 'open-hr' }), sampleBtn())) : [
    hrNote(),
    h('div', { class: 'scroll' }, h('table', { class: 'table press' }, h('thead', {}, h('tr', {}, ['name', 'joined', 'weekdays', 'hours', 'last_day'].map((k) => h('th', { scope: 'col', class: k === 'hours' ? 'num' : '' }, t('staff.' + k))))),
      h('tbody', {}, now.map(line), U.gone && gone.map(line)))),
    gone.length > 0 && btn([h('span', { class: 'turn' + (U.gone ? ' on' : '') }, svg('right', 14)), t('staff.gone', { n: gone.length })], () => { U.gone = !U.gone; drawStaff() }, 'quiet small', { 'data-id': 'gone', 'aria-expanded': String(!!U.gone) })])
}
const staffFields = (s) => ({ name: s?.name ?? '', joined: s?.joined ?? '', last_day: s?.last_day ?? '', weekdays: s?.weekdays ?? [1, 2, 3, 4, 5], starts: s?.starts ?? '09:00', ends: s?.ends ?? '18:00', used: '' })
function openStaff(s = null, typed = null) {
  const kept = staffFields(s), state = typed ?? { ...kept }
  const granted = h('p', { class: 'cost', role: 'status' })
  let mine = 0
  const peekDays = async () => {
    const n = ++mine
    if (!isDay(state.joined)) return granted.replaceChildren()
    try { const r = await call('staff.peek', { joined: state.joined, last_day: state.last_day || null }); if (n === mine) granted.replaceChildren(...(r?.granted == null ? [] : [h('b', {}, t('staff.peek', { n: r.granted }))])) } catch (e) { console.error(e) }
  }
  peekDays()
  const days = h('fieldset', { class: 'field' }, h('legend', { class: 'name' }, t('staff.weekdays')), h('div', { class: 'choices days' }, [1, 2, 3, 4, 5, 6, 7].map((n) => h('label', {}, h('input', { type: 'checkbox', checked: state.weekdays.includes(n), 'data-field': 'weekdays', 'aria-label': weekdayName(n, 'long'), onchange: (e) => {
    state.weekdays = e.target.checked ? [...state.weekdays, n].sort() : state.weekdays.filter((x) => x !== n)
  } }), h('span', { 'aria-hidden': 'true' }, weekdayName(n))))), reason('weekdays'))
  const submit = () => savePanel((x, before) => {
    const all = { name: x.name.trim(), joined: x.joined || null, last_day: x.last_day || null, weekdays: x.weekdays, starts: timeSent(x.starts), ends: timeSent(x.ends) }
    // The server keeps what is not sent.
    if (s) return ['staff.save', { id: s.id, ...Object.fromEntries(Object.entries(all).filter(([k]) => isChanged(k, x, before))) }]
    return ['staff.save', { ...all, ...(String(x.used).trim() && { used: Number(x.used) }) }]
  }, s ? { send: changeBalances } : {})
  const remove = () => once('panel', async () => {
    if (!await confirmAsk(t('staff.delete_ask', { name: s.name }), t('staff.delete_body', s.n), t('common.delete'), true)) return
    await doing(async () => {
      await call('staff.delete', { id: s.id })
      if (U.filter.staff === s.id) U.filter.staff = null
      shutPanel()
      await load()
    })
    say(t('common.deleted'))
  })
  const now = () => { const x = s && staffOf(s.id); return !s ? null : x ? { shown: x, fields: staffFields(x) } : GONE }
  openPanel(t(s ? 'staff.edit' : 'staff.new'), [
    field('name', t('staff.name'), input(state, 'name', 'text', { maxlength: 60 })),
    h('div', { class: 'pair' }, field('joined', t('staff.joined'), input(state, 'joined', 'date', { oninput: peekDays })), field('last_day', optional(t('staff.last_day')), input(state, 'last_day', 'date', { oninput: peekDays }))),
    granted, days,
    h('div', { class: 'pair' }, field('starts', t('staff.starts'), timeInput(state, 'starts')), field('ends', t('staff.ends'), timeInput(state, 'ends'))),
    s ? h('p', { class: 'hint' }, t('staff.again')) : field('used', optional(t('staff.used')), input(state, 'used', 'number', { min: 0, max: 365, step: .01, inputmode: 'decimal' }), t('staff.used_hint')),
  ], { place: 'staff-' + (s?.id ?? 'new'), state, kept, submit, now, redo: (typed) => openStaff(s && (staffOf(s.id) ?? s), typed), first: s ? null : 'name', foot: [s && btn(t('staff.delete'), remove, 'danger quiet', { id: 'delete' }), gap(), saveBtn()] })
}

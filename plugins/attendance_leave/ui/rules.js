// How things are counted, and the days nobody works.
const R = { state: null, was: '' }
function drawRules() {
  const s = S.settings, now = JSON.stringify(s)
  // What is being changed stays until it is saved, unless the assistant changed it meanwhile.
  if (R.was !== now) { R.was = now; R.state = { ...s } }
  paint('rules', [s], () => {
    const st = R.state, save = h('button', { type: 'submit', class: 'btn accent', id: 'save-rules' }, t('common.save'))
    const fit = () => { save.disabled = JSON.stringify(sent()) === JSON.stringify(sentOf(s)) }
    const sentOf = (x) => ({ basis: x.basis, round: x.round, grace: x.grace === '' ? null : Number(x.grace), auto_rest: !!x.auto_rest, week_limit: x.week_limit === '' ? null : Number(x.week_limit) }), sent = () => sentOf(st)
    const round = choices('round', t('rules.round'), st, [['exact', t('rules.round_exact')], ['half', t('rules.round_half')]], fit)
    round.hidden = st.basis !== 'fiscal'
    const law = h('p', { class: 'hint' }, t('leave.law'))
    law.hidden = st.basis === 'none'
    const submit = async () => {
      const r = await changeBalances('settings.save', sent())
      if (!r) return
      if (r.bad) return showBad(byId('rules'), r.bad)
      await load()
      say(t('common.saved'))
    }
    fit()
    return h('form', { novalidate: true, oninput: (e) => { clearBad(e); fit() }, onsubmit: (e) => { e.preventDefault(); once('rules', submit) } }, h('h2', {}, t('rules.title')),
      choices('basis', t('rules.basis'), st, ['joined', 'fiscal', 'none'].map((k) => [k, t('rules.basis_' + k)]), () => { round.hidden = st.basis !== 'fiscal'; law.hidden = st.basis === 'none'; fit() }), law, round,
      h('div', { class: 'pair' }, field('grace', t('rules.grace'), input(st, 'grace', 'number', { min: 0, max: 120, step: 1, inputmode: 'numeric' }), t('rules.grace_hint')),
        field('week_limit', t('rules.week_limit'), input(st, 'week_limit', 'number', { min: 0, max: 168, step: 1, inputmode: 'numeric' }), t('rules.week_limit_hint'))),
      h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: st.auto_rest, onchange: (e) => { st.auto_rest = e.target.checked; fit() } }), h('span', {}, t('rules.auto_rest'), h('span', { class: 'hint' }, t('rules.auto_rest_hint')))),
      h('div', { class: 'acts' }, gap(), save))
  })
}

const H = { day: '', name: '', text: '', many: false, unread: [] }
async function addHolidays(args, done) {
  const r = await changeBalances('holiday.save', args)
  if (!r) return
  if (r.bad) return showBad(byId('holidays'), r.bad)
  done()
  H.unread = r.unread ?? []
  await load()
  say(t('holiday.added', { n: r.n }))
}
function drawHolidays() {
  paint('holidays', [S.holidays, H.many, H.unread], () => [
    h('h2', {}, t('holiday.title')), h('p', { class: 'hint' }, t('holiday.hint')),
    H.many ? h('form', { class: 'adding', oninput: clearBad, onsubmit: (e) => { e.preventDefault(); once('holiday', () => addHolidays({ text: H.text }, () => { H.text = ''; H.many = false })) } },
      field('text', t('holiday.paste'), h('textarea', { rows: 5, value: H.text, 'data-key': 'holiday-text', oninput: (e) => { H.text = e.target.value } }), t('holiday.paste_hint')),
      h('div', { class: 'acts' }, gap(), btn(t('common.cancel'), () => { H.many = false; drawHolidays() }, 'quiet'), h('button', { type: 'submit', class: 'btn accent', id: 'add-holidays' }, t('common.add'))))
      : h('form', { class: 'one', novalidate: true, oninput: clearBad, onsubmit: (e) => { e.preventDefault(); once('holiday', () => addHolidays({ rows: [{ day: H.day || null, name: H.name.trim() }] }, () => { H.day = H.name = '' })) } },
        field('day', t('holiday.day'), h('input', { type: 'date', value: H.day, 'data-key': 'holiday-day', oninput: (e) => { H.day = e.target.value } })),
        field('name', optional(t('holiday.name')), h('input', { type: 'text', maxlength: 40, value: H.name, placeholder: t('holiday.name_hint'), 'data-key': 'holiday-name', oninput: (e) => { H.name = e.target.value } })),
        h('div', { class: 'acts' }, h('button', { type: 'submit', class: 'btn', id: 'add-holiday' }, t('common.add')), btn(t('holiday.paste'), () => { H.many = true; drawHolidays(); byId('holidays').querySelector('textarea').focus() }, 'quiet', { id: 'paste-holidays' }))),
    H.unread.length > 0 && h('div', { class: 'note', role: 'status' }, h('div', {}, h('p', {}, t('holiday.unread', { n: H.unread.length })), H.unread.map((x) => h('p', { class: 'hint' }, x))), icoBtn('x', t('common.close'), () => { H.unread = []; drawHolidays() })),
    S.holidays.length ? h('ul', { class: 'lines' }, S.holidays.map((x) => h('li', {}, h('span', { class: 'day' }, dates({ dateStyle: 'medium' }).format(dateOf(x.day)), ' ', h('span', { class: 'hint' }, weekdayName(((dateOf(x.day).getDay() + 6) % 7) + 1))), h('div', {}, x.name, x.sample && tag(t('common.sample'))),
      icoBtn('trash', t('holiday.delete', { day: plainDay(x.day) }), () => once('holiday', () => dropHoliday(x)), { 'data-key': 'holiday' + x.day })))) : h('p', { class: 'empty' }, t('holiday.none')),
  ])
}
function drawSettings() {
  drawRules()
  drawHolidays()
}

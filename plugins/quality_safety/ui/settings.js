// What the person sets for this plugin: name, days, times, the words of the matrix, the kinds of permit, people, the sample.
/** `types` holds what is being written for a kind of permit, `was` how it stood when that began. */
const SETTING = { open: {}, types: {}, was: {}, people: false }
/** What was typed is handed over, so the field shows what is kept from now on. */
const settingSave = (set, said = t('common.saved')) => { TYPED.field = null; return change('prefs.save', { set }, { said }) }
SCREENS.settings = {
  nav: 'settings',
  load: async () => ({ people: await wsList('person', { f: SETTING.people ? {} : { hidden: false }, q: WS_Q.settings ?? '', sort: 'title' }, WS_PAGES.settings) }),
  dirty: () => Object.keys(SETTING.types).length > 0,
  left: () => { SETTING.types = {}; SETTING.was = {} },
  draw({ people }) {
    const p = S.prefs
    return h('div', { class: 'wrap' }, h('div', { class: 'top' }, h('h1', {}, t('nav.settings'))), h('div', { class: 'settings' },
      settingCard(t('prefs.me'), t('prefs.me_body'), h('div', { style: 'max-width:280px' }, personBox(p.me, (me) => { if (me?.name !== S.prefs.me?.name || me?.id !== S.prefs.me?.id) settingSave({ me }) }, { id: 'pref-me', label: t('prefs.me') }))),
      settingCard(t('prefs.due'), t('prefs.due_body'), h('div', { class: 'fields three' }, ['high', 'medium', 'low'].map((k) => settingNumber(t(`priority.${k}`), p.due[k], 0, 365, t('prefs.days'), (n) => settingSave({ due: { ...S.prefs.due, [k]: n } }), true)))),
      settingCard(t('prefs.notices'), null, h('div', { class: 'fields' }, settingNumber(t('prefs.soon'), p.soon, 1, 1440, t('prefs.minutes'), (soon) => settingSave({ soon })), settingNumber(t('prefs.review'), p.review, 0, 365, t('prefs.days_before'), (review) => settingSave({ review })))),
      settingCard(t('prefs.levels'), t('prefs.levels_body'), h('div', { class: 'halves' }, ['likelihood', 'severity'].map((which) => h('div', { class: 'stack', style: 'gap:6px' }, h('h3', {}, t(`${which}.title`)), [1, 2, 3, 4, 5].map((n) => h('label', { class: 'levelrow' }, h('span', { class: 'num sub' }, n), h('input', { type: 'text', maxlength: 40, value: scaleName(which, n), placeholder: t(`${which}.${n}`), 'aria-label': `${t(`${which}.title`)} ${n}`, onchange: (e) => { const names = [1, 2, 3, 4, 5].map((i) => scaleName(which, i)); names[n - 1] = e.target.value.trim() || t(`${which}.${n}`); e.target.value = names[n - 1]; settingSave({ levels: { ...S.levels, [which]: names } }) } }))))))),
      settingCard(t('prefs.types'), null, strip('', 'circle-alert', t('prefs.types_note')), h('div', { class: 'stack', style: 'gap:8px' }, WS_KINDS.map(settingType)), wsNote(t('prefs.types_from'))),
      settingPeople(people),
      settingCard(t('prefs.sample'), t('prefs.sample_body'), h('div', { class: 'bar' }, S.sample ? btn(t('first.sample_clear'), clearSample, 'danger', { icon: 'trash-2' }) : btn(t('prefs.sample_load'), () => change('sample.load', {}, { said: t('prefs.sample_loaded') }), 'soft', { icon: 'download', id: 'sample-load' })))))
  },
}
const settingCard = (title, body, ...inside) => h('section', { class: 'card' }, h('h2', {}, title), body && wsNote(body), h('div', { class: 'stack', style: 'margin-top:10px' }, inside))
/** A whole number that is kept when the field is left. */
function settingNumber(words, value, min, max, unit, onkeep, empty = false) {
  const bad = h('p', { class: 'badline', role: 'alert' })
  const input = h('input', { type: 'number', min, max, step: 1, value: value ?? '', onchange: () => {
    const n = input.value.trim() === '' ? null : Number(input.value)
    const ok = n == null ? empty && !input.validity.badInput : Number.isInteger(n) && n >= min && n <= max
    input.setAttribute('aria-invalid', String(!ok)); bad.textContent = ok ? '' : t('prefs.number', { min, max })
    if (ok) onkeep(n)
  } })
  return h('div', {}, field(words, h('span', { class: 'unit' }, input, sub(unit))), bad)
}
/** What was changed elsewhere in a kind of permit, for the question whose words stay. */
function settingRows(there, was, mine) {
  const parts = [['permit.checks', (x) => x.checks.join('\n')], ['prefs.extra', (x) => x.extra.map((e) => e.must ? `${e.label} (${t('prefs.must')})` : e.label).join('\n')], ['prefs.max', (x) => t('prefs.max_is', { n: x.max })], ['field.points', (x) => t(`prefs.point_${x.point}`)], ['permit.test', (x) => x.test], ['prefs.reading', (x) => x.reading ? `${x.reading.label} · ${t('prefs.every_is', { n: x.reading.every })}` : t('prefs.no_reading')]]
  return parts.filter(([, words]) => words(there) !== words(was)).map(([name, words]) => [t(name), words(there) || '–', words(mine) || '–'])
}
function settingType(key) {
  const now = S.types[key]
  const own = SETTING.types[key] ?? structuredClone(now)
  const touch = () => { if (!SETTING.types[key]) SETTING.was[key] = structuredClone(now); SETTING.types[key] = own; box.querySelector('.typefoot').hidden = false }
  const redraw = () => { touch(); drawAround(drawPage) }
  const move = (list, n, by) => { const [x] = list.splice(n, 1); list.splice(n + by, 0, x); redraw() }
  const save = async () => {
    const set = { ...own, checks: own.checks.map((c) => c.trim()).filter(Boolean), extra: own.extra.filter((x) => x.label.trim()).map((x, n) => ({ ...x, label: x.label.trim(), key: x.key ?? `own${Date.now()}${n}` })) }
    if (!(Number.isInteger(set.max) && set.max >= 1 && set.max <= 24)) return say(t('prefs.max_bad'), { error: true })
    if (set.reading && (!set.reading.label.trim() || !(Number.isInteger(set.reading.every) && set.reading.every >= 1 && set.reading.every <= 1440))) return say(t('prefs.reading_bad'), { error: true })
    if (!set.checks.length || !set.test.trim()) return say(t('prefs.checks_bad'), { error: true })
    // The settings have no revision, so what stands there now is looked at before it is written over.
    let there
    try { there = (await call('state')).types[key] } catch (e) { return sayError(e) }
    if (JSON.stringify(there) !== JSON.stringify(SETTING.was[key])) {
      const rows = settingRows(there, SETTING.was[key], set)
      const pick = await askWhose(rows)
      if (pick === 'latest') { delete SETTING.types[key]; return load() }
      if (pick !== 'mine') return
    }
    const kept_ = SETTING.types[key]; delete SETTING.types[key]
    if (!await settingSave({ types: { [key]: set } })) { SETTING.types[key] = kept_; drawAround(drawPage) }
  }
  const number = (of, name, max) => h('input', { type: 'number', min: 1, max, value: of[name], oninput: (e) => { of[name] = e.target.value === '' ? null : Number(e.target.value); touch() } })
  const box = wsFold(`type-${key}`, SETTING.open, h('span', { class: 'kindcell' }, svg(WS_ICON[key]), t(`hazard.${key}`)), sub([t('prefs.max_is', { n: now.max }), now.reading ? t('prefs.every_is', { n: now.reading.every }) : t('prefs.no_reading')].join(' · ')),
    h('div', { class: 'stack' }, h('div', {}, h('h3', {}, t('permit.checks')), own.checks.map((c, n) => h('div', { class: 'editrow' }, h('input', { type: 'text', maxlength: 200, value: c, 'aria-label': `${t('permit.checks')} ${n + 1}`, oninput: (e) => { own.checks[n] = e.target.value; touch() } }), icoBtn('arrow-up', t('common.up'), () => move(own.checks, n, -1), { disabled: !n }), icoBtn('arrow-down', t('common.down'), () => move(own.checks, n, 1), { disabled: n === own.checks.length - 1 }), icoBtn('x', `${t('common.remove')}: ${c}`, () => { own.checks.splice(n, 1); redraw() }))), btn(t('prefs.check_add'), () => { own.checks.push(''); redraw(); byId(`type-${key}`).querySelector(`[aria-label="${CSS.escape(`${t('permit.checks')} ${own.checks.length}`)}"]`)?.focus() }, 'quiet small', { icon: 'plus' })),
      h('div', {}, h('h3', {}, t('prefs.extra')), own.extra.map((x) => h('div', { class: 'editrow' }, h('input', { type: 'text', maxlength: 80, value: x.label, 'aria-label': t('prefs.extra'), oninput: (e) => { x.label = e.target.value; touch() } }), checkbox(t('prefs.must'), x.must, (v) => { x.must = v; touch() }), icoBtn('x', `${t('common.remove')}: ${x.label}`, () => { own.extra.splice(own.extra.indexOf(x), 1); redraw() }))), btn(t('prefs.extra_add'), () => { own.extra.push({ label: '', must: false }); redraw() }, 'quiet small', { icon: 'plus' })),
      h('div', { class: 'fields' }, field(t('prefs.max'), h('span', { class: 'unit' }, number(own, 'max', 24), sub(t('prefs.hours')))), field(t('field.points'), select(own.point, [['must', t('prefs.point_must')], ['may', t('prefs.point_may')]], (v) => { own.point = v; touch() })), field(t('permit.test'), wsText(own, 'test', { onchange: touch }), { all: true })),
      h('div', {}, checkbox(t('prefs.reading'), !!own.reading, (v) => { own.reading = v ? { label: '', every: 60 } : null; redraw() }), own.reading && h('div', { class: 'fields', style: 'margin-top:8px' }, field(t('prefs.reading_label'), wsText(own.reading, 'label', { onchange: touch })), field(t('prefs.reading_every'), h('span', { class: 'unit' }, number(own.reading, 'every', 1440), sub(t('prefs.minutes')))))),
      S.prefs.types?.[key] && h('div', {}, btn(t('prefs.type_reset'), async () => { delete SETTING.types[key]; await settingSave({ types: { [key]: null } }, t('prefs.type_was_reset')) }, 'quiet small', { icon: 'rotate-ccw' })), h('div', { class: 'bar typefoot', hidden: !SETTING.types[key] }, h('span', { class: 'sub gap' }, t('prefs.not_saved')), btn(t('common.cancel'), () => { delete SETTING.types[key]; drawAround(drawPage) }, 'quiet small'), btn(t('common.save'), save, 'go small'))))
  return box
}
function settingPeople(people) {
  const edit = (r = null) => {
    const set = { name: r?.title ?? '', dept: r?.dept ?? '' }; const name = wsText(set, 'name', { maxlength: 80 })
    wsWindow({ title: t(r ? 'prefs.person_edit' : 'prefs.person_add'), set, go: t('common.save'), body: h('div', { class: 'fields' }, field(t('sign.name'), name, { must: true }), field(t('prefs.dept'), wsText(set, 'dept', { maxlength: 80 }))), send: () => set.name.trim() ? wsSend('person.save', { ...(r && { id: r.id }), name: set.name.trim(), dept: set.dept.trim(), hidden: r?.hidden ?? false }, t('common.saved')) : wsNeed(name, t('error.required')) })
  }
  const hide = (r, hidden) => change('person.save', { id: r.id, name: r.title, dept: r.dept, hidden }, { said: t(hidden ? 'prefs.hidden' : 'prefs.shown'), ...(hidden ? { undo: () => hide(r, false) } : {}) })
  return h('section', { class: 'card', id: 'people' }, h('header', {}, h('h2', {}, t('prefs.people')), h('span', { class: 'sub num' }, comma(people.total)), gap(), btn(t('prefs.person_add'), () => edit(), 'soft small', { icon: 'user-plus' })),
    h('div', { class: 'filters' }, wsSearch('settings', t('prefs.person_search'), 'person-search'), checkbox(t('prefs.show_hidden'), SETTING.people, (v) => { SETTING.people = v; WS_PAGES.settings = 1; load() })),
    people.rows.length ? people.rows.map((r) => h('div', { class: 'line', 'data-id': `person-${r.id}` }, avatar(r.title), h('span', { class: 'what' }, link(r.title, () => edit(r)), r.dept && wsSub(r.dept)), r.from && sub(t('common.from_hr')), wsSample(r), r.hidden && pill(t('prefs.is_hidden')), btn(t(r.hidden ? 'prefs.unhide' : 'prefs.hide'), () => hide(r, !r.hidden), 'quiet small'), icoBtn('pencil', `${t('common.edit')}: ${r.title}`, () => edit(r)))) : wsNote(t(WS_Q.settings ? 'common.no_match' : 'prefs.people_none')), wsMore('settings', people))
}

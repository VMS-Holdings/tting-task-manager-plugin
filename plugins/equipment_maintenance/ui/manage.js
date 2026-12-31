// Lists and preferences: people, places, vendors, kinds, reasons, causes of breakdowns, goals and the samples.
const MG = { at: 'prefs', cause: null, words: '' }
const LISTS = ['people', 'locations', 'vendors', 'categories', 'part_types', 'asset_types', 'reasons']
const CURRENCIES = ['KRW', 'USD', 'EUR', 'JPY', 'CNY', 'BRL', 'GBP', 'CAD', 'AUD', 'MXN', 'INR', 'VND', 'THB', 'SGD', 'TWD', 'CHF']

VIEWS.manage = {
  head: () => h('div', { class: 'head', style: 'min-height:64px' }, h('h1', {}, t('nav.manage'))),
  body: () => h('div', { class: 'split manage' }, h('div', { class: 'box', id: 'list' }, h('div', { class: 'scroll', style: 'padding:6px' }, ['prefs', ...LISTS, 'causes', 'sample'].map((k) => h('button', { class: 'side', type: 'button', id: 'manage-' + k, 'aria-current': MG.at === k ? 'true' : null, onclick: () => { MG.at = k; MG.words = ''; redraw() } }, h('span', { class: 'gap' }, t('manage.' + k)), S.names[k] && h('span', { class: 'tiny num' }, S.names[k].length))))),
    h('div', { class: 'box' }, h('div', { class: 'scroll' }, MG.at === 'prefs' ? prefsBox() : MG.at === 'causes' ? choicesBox() : MG.at === 'sample' ? sampleBox() : namesBox(MG.at)))),
}
const currencyName = (c) => `${c} · ${new Intl.DisplayNames(lang, { type: 'currency' }).of(c)}`
/** Numbers typed and not saved yet: { text, was }. Without them a screen drawn anew would forget what was typed. */
const PREFS = {}
async function keepPref(key) {
  const typed = PREFS[key]
  if (!typed || typed.saving) return
  const n = typed.text === '' ? null : Number(typed.text)
  typed.saving = true
  const kept = n === (S.prefs[key] ?? null) || await act(() => call('prefs.save', { [key]: n }))
  typed.saving = false
  if (!kept) return
  if (PREFS[key] === typed) { delete PREFS[key]; TYPED.field = null } else PREFS[key].was = n
  redraw()
}
function prefsBox() {
  const p = S.prefs, save = (x) => act(() => call('prefs.save', x))
  const pick = (id, label, now, options, value, hint) => field(label, h('button', { class: 'input who', type: 'button', id, 'aria-haspopup': 'listbox', onclick: (e) => openMenu(e.currentTarget, options.map((o) => ({ text: o.text, on: o.id === value, act: o.act })), { search: options.length > 8, create: id === 'me' ? async (name) => { const n = await makeName('people', name); await save({ me: n }) } : null }) }, h('span', { class: 'gap cut' }, now || t('common.choose')), svg('down', 14)), { hint })
  const number = (id, label, key, hint) => {
    const typed = PREFS[key], theirs = typed && typed.was !== (p[key] ?? null)
    const leave = (e) => { if (e.type === 'focusout' || (e.key === 'Enter' && !e.isComposing)) setTimeout(() => { if (e.key || document.activeElement?.id !== id || !document.hasFocus()) keepPref(key) }) }
    return field(label, h('input', { class: 'input', id, type: 'number', min: 0, step: 'any', value: typed?.text ?? p[key] ?? '', oninput: (e) => { PREFS[key] = { text: e.target.value, was: PREFS[key] ? PREFS[key].was : p[key] ?? null } }, onfocusout: leave, onkeydown: leave }), { hint: theirs ? h('span', { class: 'ambertext', role: 'status' }, `${t('common.changed_meanwhile')} (${num(p[key])})`) : hint })
  }
  return h('div', { class: 'sec', style: 'display:grid;gap:16px;max-width:560px' },
    pick('me', t('manage.me'), nameOf('people', p.me), [{ id: null, text: t('common.none'), act: () => save({ me: null }) }, ...S.names.people.filter((x) => !x.team).map((x) => ({ id: x.id, text: x.name, act: () => save({ me: x.id }) }))], p.me, t('manage.me_more')),
    pick('currency', t('manage.currency'), currencyName(p.currency), CURRENCIES.map((c) => ({ id: c, text: currencyName(c), act: async () => { if (c !== p.currency && await confirmAsk(t('manage.ask_currency', { name: c }), t('manage.ask_currency_body'), t('manage.change'))) save({ currency: c }) } })), p.currency),
    number('rate', t('manage.rate'), 'rate', t('manage.rate_more')),
    h('div', { class: 'pair' }, number('goal-between', t('manage.goal_between'), 'goal_between', t('manage.goal_between_more')), number('goal-repair', t('manage.goal_repair'), 'goal_repair', t('manage.goal_repair_more'))),
    h('label', { class: 'who' }, h('input', { type: 'checkbox', id: 'notices', checked: p.notices, onchange: (e) => save({ notices: e.target.checked }) }), h('span', {}, h('div', {}, t('manage.notices')), h('div', { class: 'tiny' }, t('manage.notices_more')))))
}
function namesBox(list) {
  const rows = S.names[list].filter((x) => has(MG.words, x.name, x.contact, x.phone))
  return [h('div', { class: 'dhead' }, h('h2', {}, t('manage.' + list)), h('label', { class: 'search', style: 'flex-basis:200px' }, svg('search'), h('input', { id: 'search', type: 'text', value: MG.words, 'aria-label': t('common.search'), placeholder: t('common.search'), oninput: (e) => { MG.words = e.target.value; redraw() } })), btn([svg('plus', 14), t('common.add')], () => nameForm(list), 'main', { id: 'new' })),
    rows.length ? h('div', {}, rows.map((x) => h('div', { class: 'row', 'data-id': x.id, style: 'cursor:default;align-items:center' }, list === 'people' && face(x.name), h('div', { class: 'mid' }, h('div', { class: 'title' }, h('span', { class: 'cut' }, x.name), x.team && pill(t('manage.team')), x.critical && pill(t('manage.critical'), 'amber')), h('span', { class: 'tiny cut' }, [x.team_id && nameOf('people', x.team_id), x.contact, x.phone, x.mail, t('manage.used', { n: x.uses })].filter(Boolean).join(' · '))),
      icoBtn('edit', t('manage.edit_named', { name: x.name }), () => nameForm(list, x)), icoBtn('trash', t('manage.delete_named', { name: x.name }), async () => { if (await confirmAsk(t('manage.ask_delete', { name: x.name }), x.uses ? t('manage.ask_delete_used', { n: x.uses }) : t('manage.ask_delete_free'), t('common.delete'), true)) await act(() => call('name.delete', { id: x.id })) })))) : h('p', { class: 'sub', style: 'padding:20px' }, t(MG.words ? 'common.nothing_found' : 'manage.empty'))]
}
const nameForm = (list, x = {}) => openForm({
  title: t(x.id ? 'manage.edit_named' : 'manage.add_to', { name: x.id ? x.name : t('manage.' + list) }), kind: 'dialog', need: ['name'],
  v: { id: x.id, list, name: x.name ?? '', ...(list === 'people' ? { team: x.team ?? false, team_id: x.team_id ?? null, contact: x.contact ?? '' } : list === 'vendors' ? { contact: x.contact ?? '', phone: x.phone ?? '', mail: x.mail ?? '', note: x.note ?? '' } : list === 'part_types' ? { critical: x.critical ?? false } : {}) },
  fields: (f) => [f.text('name', t('common.name'), { first: true, max: 100 }),
    list === 'people' && [f.toggle('team', t('manage.is_team')), !f.v.team && f.pick('team_id', t('manage.team'), () => S.names.people.filter((p) => p.team && p.id !== x.id).map((p) => ({ id: p.id, text: p.name }))), !f.v.team && f.text('contact', t('manage.contact'))],
    list === 'vendors' && [f.text('contact', t('manage.contact_person')), h('div', { class: 'pair' }, f.text('phone', t('manage.phone')), f.text('mail', t('manage.mail'))), f.area('note', t('common.note'))],
    list === 'part_types' && f.toggle('critical', t('manage.is_critical'))],
  save: (v) => call('name.save', v),
})
function choicesBox() {
  const one = byIdIn(S.causes, MG.cause) ?? S.causes[0]
  const ask = (x) => confirmAsk(t('manage.ask_delete', { name: x.name }), t('manage.ask_choice'), t('common.delete'), true)
  const write = (kind, parent, x = {}) => openForm({ title: t(x.id ? 'manage.edit_named' : 'manage.add_to', { name: x.id ? x.name : t('manage.kind_' + kind) }), kind: 'dialog', need: ['name'], v: { id: x.id, parent, kind, name: x.name ?? '' }, fields: (f) => f.text('name', t('common.name'), { first: true, max: 100 }), save: (v) => call('choice.save', v), done: (out) => { if (kind === 'category') { MG.cause = out.id; redraw() } } })
  return [h('div', { class: 'dhead' }, h('h2', {}, t('manage.causes')), btn([svg('plus', 14), t('manage.kind_category')], () => write('category', null), 'main', { id: 'new' })),
    h('div', { class: 'filters', style: 'padding-top:12px' }, S.causes.map((c) => h('button', { class: 'chip', type: 'button', 'data-id': 'category' + c.id, 'aria-pressed': c.id === one?.id, onclick: () => { MG.cause = c.id; redraw() } }, c.name))),
    one && [h('div', { class: 'who', style: 'padding:0 20px 8px' }, h('h3', { class: 'gap' }, one.name), icoBtn('edit', t('manage.edit_named', { name: one.name }), () => write('category', null, one)), icoBtn('trash', t('manage.delete_named', { name: one.name }), async () => { if (await ask(one)) await act(() => call('choice.delete', { id: one.id })) })),
      h('div', { class: 'choices' }, [['problem', 'problems'], ['failure', 'failures'], ['cause', 'causes'], ['remedy', 'remedies']].map(([kind, key]) => h('div', {}, h('div', { class: 'cap' }, t('manage.kind_' + kind)), h('div', { class: 'lines' }, one[key].map((x) => h('div', { 'data-id': x.id }, h('span', { class: 'gap' }, x.name), icoBtn('edit', t('manage.edit_named', { name: x.name }), () => write(kind, one.id, x), { class: 'icon small' }), icoBtn('trash', t('manage.delete_named', { name: x.name }), async () => { if (await ask(x)) await act(() => call('choice.delete', { id: x.id })) }, { class: 'icon small' }))), h('button', { type: 'button', class: 'link', onclick: () => write(kind, one.id) }, svg('plus', 14), t('common.add'))))))]]
}
const sampleBox = () => h('div', { class: 'sec', style: 'display:grid;gap:12px;justify-items:start' }, h('h3', {}, t('manage.sample')), h('p', { class: 'sub' }, t(S.sample ? 'manage.sample_on' : 'manage.sample_off')), S.sample ? btn(t('sample.clear'), clearSample, 'tall', { id: 'sample-clear' }) : sampleBtn('main'))

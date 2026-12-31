// The settings: the company's name and how employee numbers are given.
const setBad = {}
/** What was not taken stays in its box. */
let refused = ''
const keepSetting = (k) => (v) => guard(async () => {
  delete setBad[k]
  if (k === 'prefix' && !/^[A-Za-z0-9]{0,10}$/.test(v)) { setBad[k] = [t('error.number')]; refused = v; return paint('view') }
  await call('settings.set', { [k]: typeof v === 'string' ? v.trim() : v })
  await load()
  say(t('common.saved'))
})
function drawSettings() {
  const s = S.settings
  put('settings', h('h2', {}, t('set.title')),
    field(t('set.company'), commitBox({ id: 'set-company', maxlength: 40 }, s.company, keepSetting('company')), { hint: t('set.company_help') }),
    h('div', { class: 'field' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'set-auto', checked: s.auto, 'aria-describedby': 'set-auto-help', onchange: (e) => keepSetting('auto')(e.target.checked) }), t('set.auto')), h('span', { class: 'hint', id: 'set-auto-help' }, t('set.auto_help'))),
    s.auto && field(t('set.prefix'), commitBox({ id: 'set-prefix', maxlength: 10 }, setBad.prefix ? refused : s.prefix, keepSetting('prefix')), { hint: [t('set.prefix_help'), t('set.example', { number: s.example })], bad: setBad.prefix }),
    h('div', { class: 'field' }, h('b', {}, t('set.model')), h('span', { class: 'hint' }, t('set.model_help'))),
    h('p', { class: 'note' }, t('set.privacy')))
}

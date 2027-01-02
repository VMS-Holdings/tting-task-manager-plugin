// The boxes of each kind of record, as `src/model.rs` names them, and how their values are written out.
const FIELDS = {
  job: ['name', 'from', 'to', 'pay_kind', 'pay', 'bonus', 'held_kind', 'pension', 'health', 'employment', 'income_tax', 'local_tax', 'bonus_tax', 'sme'],
  side: ['name', 'month', 'gross'],
  family: ['relation', 'name', 'birth_year', 'disabled', 'low_income', 'claimed', 'born'],
  spend: ['category', 'title', 'amount', 'refunded', 'from', 'to', 'person', 'stage', 'cap'],
  todo: ['text', 'due', 'category', 'amount'],
  me: ['birth_year', 'disabled', 'no_home', 'householder', 'rent_home_ok', 'mortgage_home_ok', 'married', 'single_parent', 'woman'],
  side_answers: ['side_big', 'side_expense', 'side_rate'],
}
const MONEY = new Set(['pay', 'bonus', 'pension', 'health', 'employment', 'income_tax', 'local_tax', 'bonus_tax', 'gross', 'amount', 'refunded', 'side_expense'])
const HELD = ['pension', 'health', 'employment', 'income_tax', 'local_tax']
const AREAS = {
  card: ['card_credit', 'card_debit', 'card_market', 'card_transit', 'card_culture'],
  medical: ['medical', 'glasses', 'postpartum'],
  education: ['tuition', 'academy', 'uniform'],
  insurance: ['insurance', 'insurance_disabled'],
  home: ['rent', 'jeonse_loan', 'mortgage'],
  saving: ['housing_sub', 'pension_saving', 'irp', 'public_pension'],
  donation: ['donation', 'religious', 'hometown'],
}
/** Counts only what was paid for oneself, so the person is not asked. */
const ONLY_ME = new Set(['rent', 'housing_sub', 'jeonse_loan', 'mortgage', 'pension_saving', 'irp', 'public_pension', 'hometown'])
const CARDS = new Set(AREAS.card), MEDICAL = new Set(AREAS.medical)

const OPTS = {
  pay_kind: ['annual', 'month', 'total'], held_kind: ['month', 'total'], sme: ['none', 'youth', 'other'], born: ['no', 'first', 'second', 'third'],
  married: ['unknown', 'no', 'this_year', 'before'], stage: ['me', 'school', 'univ'], cap: [600, 800, 1800, 2000],
}
const optsOf = (field) => OPTS[field].map((v) => [v, t(`opt.${field}.${v}`)])
const TRI = ['yes', 'no', 'unknown']
const triOpts = () => TRI.map((v) => [v, t('common.' + v)])
const yesNo = () => [['true', t('common.yes')], ['false', t('common.no')]]
const monthOpts = () => Array.from({ length: 12 }, (_, i) => [i + 1, monthText(i + 1)])
const relOpts = (long) => ['spouse', 'child', 'parent', 'sibling'].map((v) => [v, t(`${long ? 'rel_long' : 'rel'}.${v}`)])

/** A select of the kinds of spending by area. `none`: what stands there before one is picked. */
function catSelect(value, onpick, none, extra = {}) {
  const el = h('select', { ...extra, onchange: () => onpick(el.value || null) }, h('option', { value: '' }, none),
    Object.entries(AREAS).map(([area, cats]) => h('optgroup', { label: t('area.' + area) }, cats.map((c) => h('option', { value: c }, t('cat.' + c))))))
  el.value = value ?? ''
  return el
}
/** `more`: people who are not saved yet, by key. */
function personSelect(value, onpick, more = [], extra = {}) {
  const people = [...Object.entries(S.people), ...more], known = people.some(([id]) => id === String(value))
  const el = h('select', { ...extra, onchange: () => onpick(/^\d+$/.test(el.value) ? Number(el.value) : el.value) }, !known && h('option', { value: '', disabled: true }, t('bad.choose')), people.map(([id, name]) => h('option', { value: id }, name)))
  el.value = known ? String(value) : ''
  return el
}

/** A value the way a person reads it. */
function valueText(field, v) {
  if (v == null || v === '') return t('panel.empty_value')
  if (MONEY.has(field)) return won(v)
  if (field in OPTS) return t(`opt.${field}.${v}`)
  if (typeof v === 'boolean') return t(v ? 'common.yes' : 'common.no')
  if (TRI.includes(v)) return t('common.' + v)
  if (['from', 'to', 'month'].includes(field)) return monthText(v)
  if (field === 'category') return t('cat.' + v)
  if (field === 'relation') return t('rel.' + v)
  if (field === 'person') return S.people[v] ?? t('panel.empty_value')
  if (field === 'side_rate') return `${v / 10}%`
  if (field === 'due') return dateText(v)
  return String(v)
}
const labelOf = (kind, field) => t('field.' + (field === 'name' && (kind === 'job' || kind === 'side') ? kind + '_name' : field))

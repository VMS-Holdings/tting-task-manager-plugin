// The first question (what kind of cooperative, how much one share is), the same later as settings, and the sample.
const CURRENCIES = ['KRW', 'USD', 'JPY', 'CNY', 'EUR', 'BRL']
/** Only what a person changed. Everything else shows what is saved. */
let form = {}
const formNow = () => ({ kind: form.kind ?? S.setup?.kind ?? 'social', currency: form.currency ?? S.setup?.currency ?? S.currency, unit: 'unit' in form ? form.unit : S.setup?.unit ?? null })
const formChanged = () => (S.setup ? ['kind', 'unit', 'currency'].filter((k) => k in form && form[k] !== S.setup[k]) : [])

const kindPick = (now) => h('div', { class: 'pick', role: 'radiogroup', 'aria-label': t('first.kind') }, ['ordinary', 'social'].map((k) => h('label', {},
  h('input', { type: 'radio', name: 'kind', value: k, id: `kind-${k}`, checked: now.kind === k, onchange: () => { form.kind = k; redraw() } }), h('span', {}, h('b', {}, t(`kind.${k}`)), h('span', { class: 'hint' }, t(`kind.${k}_hint`))))))
/** The amount keeps its face value when the currency changes: 10,000 stays 10,000. */
function pickCurrency(code) {
  const { unit, currency } = formNow()
  if (unit != null) form.unit = Math.round((unit / 10 ** DIGITS[currency]) * 10 ** DIGITS[code])
  form.currency = code
  redraw()
}
const unitFields = (now, hint = null) => h('div', { class: 'unitline' },
  field(t('first.unit'), inCurrency(now.currency, () => moneyBox(now.unit ?? form.text, (n, text) => { Object.assign(form, { unit: n, text: text.trim() }); if (form.wrong) { form.wrong = null; redraw() } if (S.setup) lockSave() }, { id: 'unit', placeholder: plain(10000 * 10 ** digits()) })), { need: true, hint, error: form.wrong && t(form.wrong) }),
  field(t('first.currency'), h('select', { id: 'currency', onchange: (e) => pickCurrency(e.target.value) }, CURRENCIES.map((c) => h('option', { value: c, selected: c === now.currency, disabled: S.has_money && DIGITS[c] !== DIGITS[S.setup?.currency ?? c] }, `${c} ${sign(c)}`)))))
const sign = (c) => new Intl.NumberFormat(lang, { style: 'currency', currency: c, currencyDisplay: 'narrowSymbol' }).formatToParts(0).find((p) => p.type === 'currency').value

/** The key of what is wrong, `null` when the amount of a share can be used. */
function unitWrong(now) {
  if (now.unit == null || now.unit < 1) return 'bad.unit'
  return now.unit > 100_000_000 * 10 ** DIGITS[now.currency] ? 'error.unit_range' : null
}

SCREENS.first = {
  draw() {
    const now = formNow()
    return h('div', { class: 'first' }, artFirst(), h('h1', {}, t('first.title')), h('p', { class: 'lead' }, t('first.lead')),
      kindPick(now), unitFields(now),
      h('div', { class: 'starts' }, btn([form.busy === 'start' && spin(), t('first.start')], start, 'go', { id: 'start', disabled: !!form.busy }),
        S.can_sample && btn([form.busy === 'sample' && spin(), t('first.sample')], loadSample, 'line', { id: 'load-sample', disabled: !!form.busy })))
  },
}
async function start() {
  const now = formNow()
  form.wrong = unitWrong(now)
  if (form.wrong) { redraw(); return byId('unit').focus() }
  await busyWith('start', () => call('setup.save', { kind: now.kind, unit: now.unit, currency: now.currency }))
}
const loadSample = () => busyWith('sample', () => call('sample.load'))
/** Locks the buttons while it runs. What was typed stays when it fails. */
async function busyWith(name, work) {
  if (form.busy) return
  form.busy = name
  redraw()
  const out = await run(async () => (await work()) ?? {})
  form = out ? {} : { ...form, busy: null }
  redraw()
  return out
}

const lockSave = () => { byId('setup-save').disabled = !!form.busy || !formChanged().length }
SCREENS.setup = {
  draw() {
    const now = formNow()
    return [titleLine(t('setup.title'), t('setup.lead')),
      h('section', { class: 'card setup' }, h('div', { class: 'label', 'aria-hidden': 'true' }, t('first.kind')), kindPick(now), unitFields(now, t('setup.unit_hint')), S.has_money && h('p', { class: 'hint' }, t('setup.currency_locked')),
        h('div', { class: 'bar' }, btn([form.busy === 'save' && spin(), form.busy === 'save' ? t('common.saving') : t('common.save')], saveSetup, 'go', { id: 'setup-save', disabled: !!form.busy || !formChanged().length }))),
      h('section', { class: 'card setup sampler' }, h('div', {}, h('h2', {}, t('setup.sample')), h('p', { class: 'hint' }, t(S.sample || S.can_sample ? 'setup.sample_hint' : 'setup.sample_busy'))),
        S.sample ? btn(t('sample.clear'), clearSample, 'bad', { id: 'sample-off' }) : btn([form.busy === 'sample' && spin(), t('sample.load')], loadSample, 'line', { id: 'sample-load', disabled: !S.can_sample || !!form.busy }))]
  },
  leave: () => formChanged().map((k) => t(`field.${k}`)),
  left() { form = {} },
}
async function saveSetup() {
  const now = formNow(), { kind, unit, currency } = now
  form.wrong = unitWrong(now)
  if (form.wrong) { redraw(); return byId('unit').focus() }
  const save = async () => {
    const r = await busyWith('save', () => call('setup.save', { kind, unit, currency }))
    if (r) sayResult(t('common.saved'), r)
    return r
  }
  const counts = S.counts.members + S.counts.deposits + S.counts.refunds
  if (!counts || (unit === S.setup.unit && currency === S.setup.currency)) return save()
  let what
  try { what = await call('setup.check', { kind, unit, currency }) } catch (e) { return sayError(e) }
  dialog({
    title: () => t('setup.ask_title'),
    body: () => [h('p', {}, t('setup.ask_total', { before: money(what.before), after: inCurrency(currency, () => money(what.after)) })), what.reheld > 0 && h('p', {}, t('setup.ask_reheld', { n: what.reheld }))],
    save: ['setup.ask_save', save],
  })
}

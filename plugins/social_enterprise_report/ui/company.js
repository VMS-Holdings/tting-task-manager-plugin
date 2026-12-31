// The first tab: the company, who to call, its owners, its articles, what it was given and who it works with.
/** The support the ministry pays by itself. Whether it is written changes by year: the notice of 2026 said it is not. */
const DIRECT = ['gov_jobs', 'gov_experts', 'gov_dev', 'gov_insurance']
const DIRECT_FREE = [2025]
/** How the day a change of the articles counts from is found, by the form of the company. */
const PERMIT = ['civil_corp', 'public_corp', 'welfare_corp', 'consumer_coop', 'social_coop', 'social_coop_union']
/** What the official form expects in the place of a name when nobody owns a share. It goes into the report, so it is not translated. */
const NOBODY = '해당 없음'

FIX.owner = (k) => goTo('company', { section: 'owner', line: k.line })
FIX.article = (k) => goTo('company', { section: 'article', line: k.line })
FIX.no_owner = FIX.owner_sum = FIX.owner
FIX.no_article = FIX.article
FIX.contact_phone = () => goTo('company', { field: 'contact.work_phone' })
FIX.support = (k) => goTo('company', { section: 'support', line: k.line })
FIX.partners = (k) => goTo('company', { section: 'partners', line: k.line })

// ---------- what a choice changes ----------
const joined = (list) => list.join(', ')
/** The type and the form decide which parts, papers and rules count. The person hears what became different. */
async function coChoose(key, value, field, was) {
  const uses = { ...R.uses }
  const on = new Set(R.docs.filter((d) => d.on).map((d) => d.key))
  const had = new Set(R.checks.map((k) => k.key))
  const id = U.id
  const out = await saveField(key, value, field, was)
  await queue
  if (!out || 'clash' in out || U.id !== id || !R) return
  const turned = (to) => Object.keys(R.uses).filter((k) => R.uses[k] !== uses[k] && R.uses[k] === to && !(to === 'may' && uses[k] === 'must')).map((k) => `${NUMBER[k]} ${t(`sections.${k}`)}`)
  const docs = R.docs.filter((d) => d.on && !on.has(d.key)).map((d) => (d.key === 'doc.etc' && d.why ? `${label(d.key)} (${t(d.why)})` : label(d.key)))
  const more = R.checks.filter((k) => !had.has(k.key) && k.level !== 'blank' && !k.passed)
  const lines = [['off', turned('off')], ['must', turned('must')], ['may', turned('may')], ['docs', docs]].filter(([, l]) => l.length).map(([k, l]) => t(`co.${k}`, { names: joined(l) }))
  if (more.length && lines.length < 2) lines.push(t('co.more_checks', { name: checkText(more[0]) }))
  if (lines.length) say(lines.join(' '))
}
/** A question that is a sentence of its own, with a box to tick. */
const coTick = (key, hint) => h('div', { class: 'field co-tick' }, h('label', { class: 'pickline', for: `f-${key}` }, inputFor('flag', val(key), (v, el, was) => coChoose(key, v, el, was), { id: `f-${key}`, 'data-key': key }), h('span', {}, label(key))), val(key) && h('p', { class: 'hint' }, hint), originOf(key), clashOf(key, 'flag'))

// ---------- parts without a number of their own ----------
/** The worst of the checks about these lines. */
function coLevel(part, there = true) {
  const mine = R.checks.filter((k) => !k.passed && ((k.field ?? '').split('.')[0] === part || k.id === `no_${part}`))
  return ['fix', 'blank', 'look'].find((l) => mine.some((k) => k.level === l)) ?? (there ? 'full' : 'free')
}
const coHead = (key, acts, level) => ({ title: t(`co.${key}`), acts, state: level ? [level] : false })
const addBtn = (id, onclick, text = t('lines.add')) => btn([icon('plus'), text], onclick, '', { id })

function company() {
  const type = val('company.cert_type')
  const ended = ['returning', 'returned', 'cancelled'].includes(val('company.cert_status'))
  return section('company', {},
    h('div', { class: 'row wrap head' }, h('h3', {}, t('co.same')), h('span', { class: 'hint' }, t('co.same_hint'))),
    h('div', { class: 'fields' },
      fieldBox('company.name', { lent: true }), fieldBox('company.rep_name', { lent: true }), fieldBox('company.cert_no', { lent: true }),
      fieldBox('company.cert_type', { lent: true, type: 'code:cert_type', save: coChoose }), fieldBox('company.cert_date', { lent: true, type: 'date' }),
      type === 'local_a' && fieldBox('company.local_basis', { type: 'code:local_basis', save: coChoose }),
      fieldBox('company.address', { lent: true, wide: true })),
    h('div', { class: 'ask-row' }, h('span', {}, label('ask.cert_same')), yesNo('ask.cert_same', label('ask.cert_same'))),
    h('h3', {}, t('co.info')),
    h('div', { class: 'fields' },
      fieldBox('company.cert_status', { type: 'code:cert_status', save: coChoose }), ended && fieldBox('company.cert_end', { type: 'date' }),
      fieldBox('company.org_form', { type: 'code:org_form', save: coChoose }), val('company.org_form') === 'other' && fieldBox('company.org_form_other'),
      fieldBox('company.biz_no', { inputmode: 'numeric' }), fieldBox('company.insurance_no', { inputmode: 'numeric' }),
      fieldBox('company.rep_gender', { type: 'code:gender' }), fieldBox('company.rep_birth', { type: 'int', maxlength: 4 }),
      fieldBox('company.phone', { type: 'text', inputmode: 'tel' }), fieldBox('company.fax', { inputmode: 'tel' }),
      h('div', { class: 'halves' }, fieldBox('company.labor_office'), fieldBox('company.local_gov')),
      h('div', { class: 'halves' }, coTick('company.is_unit', t('co.unit_hint')), coTick('company.has_branches', t('co.branch_hint')))),
    h('h3', {}, t('co.work')),
    h('div', { class: 'halves' }, ['industry', 'class', 'item', 'work'].flatMap((k) => ['main', 'sub'].map((rank) => fieldBox(`company.${rank}_${k}`, k === 'industry' ? { type: 'code:industry' } : {}))),
      fieldBox('company.purpose', { type: 'long', wide: true, hint: t('co.purpose_hint'), after: h('div', { class: 'row wrap' }, draftActs('company.purpose')) })))
}
const contact = () => section('contact', coHead('contact', null, null),
  h('div', { class: 'fields' }, fieldBox('contact.name', { private: true }), fieldBox('contact.rank'), fieldBox('contact.email', { private: true, inputmode: 'email' }),
    fieldBox('contact.work_phone', { private: true, inputmode: 'tel', hint: t('co.either_hint') }), fieldBox('contact.mobile', { private: true, inputmode: 'tel' })))

function owners() {
  const lines = R.lines.owner
  const sum = R.calc['owners.sum']
  const nobody = () => addLine('owner', { name: NOBODY, share: 10000 })
  return section('owner', coHead('owner', [pickedActs('owner'), R.last && btn(t('co.from_last'), () => fromLast('owner', lines.length > 0), 'quiet', { id: 'owner-last' }), !lines.length && btn(t('co.nobody'), nobody, '', { id: 'no-owner' }), addBtn('add-owner', () => addLine('owner', { share: 0 }))], coLevel('owner')),
    lineTable('owner', [{ key: 'name' }, { key: 'org' }, { key: 'title' }, { key: 'share', kind: 'share', width: 130 }], { empty: t('co.owner_empty'), min: 620,
      sum: [h('td', { class: 'pad', colspan: 3 }, t('co.sum'), sum !== 10000 && h('span', { class: 'state fix' }, ' ', icon('bang', 13, 2.6), t('co.owner_off'))), h('td', { class: 'pad n' }, calcBtn('owners.sum', share(sum)))] }),
    lines.length > 0 && h('p', { class: 'hint under' }, t('co.owner_hint')))
}
function articles() {
  const lines = R.lines.article
  const answer = val('company.articles_changed')
  const form = val('company.org_form')
  const until = (l) => {
    if (!l.data.changed) return h('span', { class: 'hint' }, t('co.due_none'))
    if (!l.counted) return h('span', { class: 'state look' }, icon('ask', 13, 2.6), t('co.due_other'))
    const date = dateText(l.due, true)
    if (l.data.reported && l.data.reported_on) return l.data.reported_on > l.due ? h('span', { class: 'state fix' }, icon('bang', 13, 2.6), t('co.due_late', { date })) : h('span', { class: 'state full' }, icon('check', 13, 2.6), t('co.due_done', { date }))
    if (!l.data.reported && S.today > l.due) return h('span', { class: 'state fix' }, icon('bang', 13, 2.6), t('co.due_over', { date }))
    return t('co.due_until', { date })
  }
  // An empty day looks like today in WebKit, so the field is there only when there is something to write in it.
  const told = (l) => (l.data.reported ? inputFor('date', l.data.reported_on, (v, el, was) => saveCells('article', l, { reported_on: v }, { reported_on: was }, el), { hold: cellOf(l.id, 'reported_on'), 'aria-label': label('article.reported_on'), 'data-col': 'reported_on' }) : NONE)
  const table = answer === 'yes' || lines.length > 0
  return section('article', coHead('article', [pickedActs('article'), table && addBtn('add-article', () => addLine('article', { kind: 'purpose' }))], answer == null ? 'blank' : coLevel('article')),
    h('div', { class: 'ask-row' }, h('span', {}, label('company.articles_changed'), isBlank('company.articles_changed') && h('span', { class: 'miss' }, ' ', t('state.blank'))),
      yesNo('company.articles_changed', label('company.articles_changed'), { onanswer: (v) => coChoose('company.articles_changed', v, null) }), originOf('company.articles_changed')),
    !table && h('p', { class: 'hint' }, t(answer === 'no' ? 'co.article_no' : 'co.article_ask')),
    answer === 'no' && lines.length > 0 && h('p', { class: 'note' }, t('co.article_kept')),
    table && h('p', { class: 'hint co-lead' }, t(!form || form === 'other' ? 'co.count_both' : PERMIT.includes(form) && !val('company.is_unit') ? 'co.count_permit' : 'co.count_vote')),
    table && lineTable('article', [{ key: 'kind', kind: 'code:article', width: 224 }, { key: 'changed', kind: 'date', width: 150 }, { key: 'reported', kind: 'flag', width: 90 }, { key: 'reported_on', kind: 'date', width: 150, show: told }, { name: t('co.due'), show: until }], { empty: t('co.article_empty'), min: 830 }))
}
function support() {
  const all = R.lines.support
  const half = (side) => {
    const lines = all.filter((l) => (l.data.kind ?? 'gov').startsWith(side))
    const options = codeList('support').filter(([k]) => k.startsWith(side))
    const table = lineTable('support', [{ key: 'kind', kind: 'code', options, width: 236 }, { key: 'what' }, { key: 'amount', kind: 'money', width: 170 }], { lines, empty: t(`co.${side}_empty`), min: 710,
      sum: [h('td', { class: 'pad', colspan: 2 }, t('co.subtotal')), h('td', { class: 'pad n' }, calcBtn(`support.${side}`, won(R.calc[`support.${side}`])))] })
    // Both halves are one list to the shared parts, so the id of the list is on what holds them.
    const inner = table.querySelector('table')
    if (inner) inner.id = `lines-support-${side}`
    return [h('div', { class: 'row wrap head' }, h('h3', {}, t(`co.${side}`)), h('span', { class: 'gap' }), addBtn(`add-${side}`, () => addLine('support', { kind: side === 'gov' ? 'gov_fund' : 'priv_company' }), t(`co.add_${side}`))), table]
  }
  const direct = joined(DIRECT.map((k) => code('support', k)))
  const calc = (key, name, cls) => h('div', { class: cls ?? '' }, h('dt', {}, t(`co.${name}`)), h('dd', { class: 'num' }, key.startsWith('support') && R.calc[key] != null ? calcBtn(key, won(R.calc[key])) : won(val(key))))
  const diff = R.calc['support.diff']
  return section('support', { acts: pickedActs('support') },
    h('div', { id: 'lines-support' },
      half('gov'), h('p', { class: 'hint under' }, t(DIRECT_FREE.includes(R.head.year) ? 'co.direct_free' : 'co.direct_ask', { names: direct })),
      half('priv'), h('p', { class: 'hint under' }, t('co.donation'))),
    (all.length > 0 || val('finance.other_income') != null) && h('dl', { class: 'sums' }, calc('support.income', 'total'), calc('finance.other_income', 'income'), diff != null && calc('support.diff', 'diff', diff ? 'off' : null)),
    all.some((l) => ['gov_fund', 'priv_finance'].includes(l.data.kind)) && h('p', { class: 'hint' }, t('co.loan')))
}
function partners() {
  const lines = R.lines.partner
  const money = (key) => ({ key, kind: 'money', width: 124 })
  const sum = (key) => h('td', { class: 'pad n' }, calcBtn(`partners.${key}`, won(R.calc[`partners.${key}`])))
  return section('partners', { acts: [pickedActs('partner'), addBtn('add-partner', () => addLine('partner', { kind: 'company' }))] },
    lineTable('partner', [{ key: 'kind', kind: 'code:partner', width: 188 }, { key: 'name', width: 170 }, money('finance'), money('buying'), money('outsourcing'), money('management'), { key: 'other1_what', width: 150 }, money('other1'), { key: 'other2_what', width: 150 }, money('other2')], { empty: t('co.partner_empty'), min: 1420,
      sum: [h('td', { class: 'pad', colspan: 2 }, t('co.sum')), sum('finance'), sum('buying'), sum('outsourcing'), sum('management'), h('td'), sum('other1'), h('td'), sum('other2')] }),
    lines.length > 0 && h('p', { class: 'hint under' }, t('co.partner_hint')))
}
TABS.company = () => [company(), contact(), owners(), articles(), support(), partners()]

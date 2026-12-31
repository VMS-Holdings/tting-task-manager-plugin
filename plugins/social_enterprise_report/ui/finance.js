// The third tab: the statement of income and the statement of cost, as the numbers of the report.
/** The sum of the sales book of another plugin, by report. It is read behind the screen and asked again after a minute. */
const BOOK = {}
AFTER.finance = async () => {
  const { id } = U
  if (BOOK[id] && Date.now() - BOOK[id].at < 60_000) return
  BOOK[id] = { ...BOOK[id], at: Date.now() }
  call('link.sales', { id }).then((o) => {
    const update = !!o.update
    // A book that is too old takes nothing away of what it said before.
    const sum = o.none ? (update ? BOOK[id].sum ?? null : null) : o.sum
    if (BOOK[id].sum === sum && !!BOOK[id].update === update) return
    Object.assign(BOOK[id], { sum, update })
    if (U.id === id && U.at === 'finance') draw()
  }, console.error)
}
/** What went into a number and what was left out. The server writes the note in the words of the report. */
function accounts(key) {
  const note = R.fields[key]?.note
  if (!note) return null
  return note.split('\n').map((line) => {
    const m = /^(넣음|뺌):\s*(.+)$/.exec(line)
    return h('p', { class: 'hint' }, m ? t(m[1] === '뺌' ? 'fin.out' : 'fin.in', { list: m[2] }) : line)
  })
}
/** A name and its value, two cells of the table. */
function moneyCell(key, more = null) {
  const ko = official(key)
  return [h('label', { class: 'k', for: `f-${key}` }, h('span', {}, label(key), ko && h('span', { class: 'orig', lang: 'ko' }, ko)), isBlank(key) && h('span', { class: 'miss' }, t('state.blank'))),
    h('div', { class: 'v in-line' }, inputFor('money', val(key), (v, el, was) => saveField(key, v, el, was), { id: `f-${key}`, hold: placeOf(key), 'data-key': key, big: true }), accounts(key), originOf(key), more, clashOf(key, 'money'))]
}
const moneyAuto = (key, text = won(R.calc[key])) => [h('div', { class: 'k' }, t(`calc.${key}`)), h('div', { class: 'v auto num' }, R.calc[key] == null ? NONE : calcBtn(key, text))]
const moneyBlock = (name, acts, ...cells) => {
  const n = cells.length % 3
  return [h('div', { class: 'row wrap head' }, h('h3', {}, t(`fin.${name}`)), h('span', { class: 'gap' }), acts), h('div', { class: 'money' }, cells, n > 0 && h('div', { class: `rest r${3 - n}` }))]
}
function salesBook() {
  const sum = BOOK[U.id]?.sum
  if (sum == null) return null
  const was = val('finance.sales')
  if (sum === was) return h('p', { class: 'hint' }, t('fin.book_same'))
  return linkBtn(t('fin.book', { n: won(sum) }), async () => {
    const out = await saveField('finance.sales', sum, null)
    if (out && !('clash' in out)) say(t('fin.book_put'), { act: [t('undo'), () => saveField('finance.sales', was, null, sum)] })
  }, { id: 'sales-book' })
}

TABS.finance = () => {
  const ratio = R.calc['finance.ratio']
  const none = val('finance.no_sheet') === true
  return section('finance', { acts: h('label', { class: 'row hint thousand' }, h('input', { type: 'checkbox', id: 'thousand', checked: U.thousand, onchange: (e) => { U.thousand = e.target.checked; draw() } }), t('fin.thousand')) },
    U.thousand && h('p', { class: 'note', role: 'status' }, t('fin.thousand_on')),
    moneyBlock('sales', null, moneyCell('finance.sales', [salesBook(), BOOK[U.id]?.update && h('p', { class: 'hint', id: 'book-update' }, t('fin.book_update'))]), moneyCell('finance.public_sales'), moneyAuto('finance.private')),
    moneyBlock('cost', null, moneyCell('finance.cogs'), moneyCell('finance.goods_cogs'), moneyCell('finance.sga'), moneyCell('finance.staff_cost'), moneyAuto('finance.gross'), moneyAuto('finance.operating')),
    moneyBlock('other', null, moneyCell('finance.other_income'), moneyCell('finance.other_cost'), moneyCell('finance.tax'), moneyAuto('finance.pretax'), moneyAuto('finance.net')),
    moneyBlock('sheet', [clashOf('finance.no_sheet', 'flag'), h('label', { class: 'row hint' }, inputFor('flag', none, (v, el, was) => saveField('finance.no_sheet', v, el, was), { id: 'f-finance.no_sheet', 'data-key': 'finance.no_sheet' }), label('finance.no_sheet'))],
      ...(none ? [] : [moneyCell('finance.materials'), moneyCell('finance.expenses'), moneyCell('finance.labor')]), moneyAuto('finance.income'), moneyAuto('finance.labor_all'), moneyAuto('finance.ratio', pct(ratio))),
    none && h('p', { class: 'hint under' }, t('fin.sheet_off')),
    h('div', { class: 'ask-row' }, h('span', {}, label('ask.mixed')), yesNo('ask.mixed', label('ask.mixed')),
      (val('ask.mixed') === 'yes' || val('finance.mixed_support') != null) && fieldBox('finance.mixed_support', { type: 'money', big: true })),
    h('h3', {}, t('fin.ratio')),
    ratio == null ? h('p', { class: 'hint' }, t('fin.ratio_none'))
      : h('div', { class: 'bar-row', id: 'ratio' }, bar(ratio / 2000, .25, ratio >= 500), h('span', { class: 'big' }, calcBtn('finance.ratio', pct(ratio))), h('span', { class: 'hint' }, t('fin.ratio_hint'))))
}

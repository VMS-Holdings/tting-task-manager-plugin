// The third tab, who still has to pay, and what it shares with the stock: numbers on top, a table to look through, one line to correct.
/** The box to look for a name is made once per tab and language, so a redraw does not break what is being typed in it. */
function drawList(tab, { top, tools, table, empty }) {
  const x = S[tab]
  if (x.as_of == null) return put('body', h('section', { class: 'card blank' }, h('p', {}, empty),
    x.latest && h('p', { class: 'latest' }, h('span', { class: 'hint' }, t('owed.latest', { date: dayName(x.latest.date) })), btn(t('owed.go_latest'), () => goMonth(x.latest.month), 'small', { id: 'go-latest' })),
    h('div', { class: 'bar' }, btn(t('top.input'), openInput, 'accent', { 'data-key': 'put' }), btn(t('first.by_hand'), tools.add, '', { id: 'add' }))))
  if (byId('rows')?.dataset.tab !== tab || byId('rows').dataset.lang !== lang) {
    const mine = U.list[tab], label = t(tab === 'stock' ? 'stock.find' : 'owed.find')
    put('body', h('div', { class: 'stats', id: 'stats' }),
      h('div', { class: 'tools' },
        h('input', { type: 'search', id: 'find', placeholder: label, 'aria-label': label, autocomplete: 'off', spellcheck: 'false', value: mine.find, oninput: (e) => { mine.find = e.target.value; drawRows(table()) } }),
        tools.filters?.map(([key, text]) => btn(text, () => { mine.only = mine.only === key ? null : key; still(draw) }, 'toggle', { id: 'only-' + key })),
        gap(), btn([svg('plus', 14), tools.addText], tools.add, '', { id: 'add' }), btn(t('owed.change_as_of'), () => openAsOf(tab), '', { id: 'as-of' }), copyTable(tab)),
      h('section', { class: 'card flat', id: 'rows', 'data-tab': tab, 'data-lang': lang }))
  }
  for (const [key] of tools.filters ?? []) byId('only-' + key).setAttribute('aria-pressed', String(U.list[tab].only === key))
  put('stats', top)
  drawRows(table())
}
const statOf = (words) => (label, value, ...more) => h('div', { class: 'stat' }, h('span', { class: 'what' }, label), h('strong', { class: words ? 'words' : '' }, value), more.flat(Infinity).filter(Boolean).map((x) => typeof x === 'string' ? h('span', { class: 'hint' }, x) : x))
const stat = statOf(false), wordStat = statOf(true)
const same = (text) => text.normalize('NFKC').toLowerCase().replace(/\s+/g, '')

/** columns: { key, label, num, cell(row), by(row) }. `by` is what the column is sorted by. */
function drawRows({ rows, columns, nobody, before, after }) {
  const tab = byId('rows').dataset.tab, mine = U.list[tab]
  // A safety stock that is being typed is not taken away. The table is drawn when it is done.
  const at = document.activeElement
  if (at?.dataset.safety && at.value !== at.dataset.was) { U.late = true; return }
  U.late = false
  const find = same(mine.find), how = columns.find((c) => c.key === mine.sort?.key)
  let list = rows.filter((r) => !find || same(r.name).includes(find))
  if (how) list = [...list].sort((a, b) => {
    const x = how.by(a), y = how.by(b)
    if (x == null || y == null) return (x == null) - (y == null)
    return (typeof x === 'string' ? x.localeCompare(y, lang) : x - y) * mine.sort.dir
  })
  const sort = (c) => { mine.sort = { key: c.key, dir: mine.sort?.key === c.key ? -mine.sort.dir : c.num ? -1 : 1 }; still(() => drawRows({ rows, columns, nobody, before, after })) }
  still(() => put('rows', before,
    list.length ? h('table', { class: 'list ' + tab },
      h('thead', {}, h('tr', {}, columns.map((c) => h('th', { scope: 'col', class: c.num ? 'num' : '', 'aria-sort': c === how ? mine.sort.dir > 0 ? 'ascending' : 'descending' : null },
        c.by ? h('button', { type: 'button', 'data-key': `sort-${c.key}`, title: t('owed.sort', { name: c.label }), onclick: () => sort(c) }, c.label, c === how && h('span', { 'aria-hidden': 'true' }, mine.sort.dir > 0 ? ' ↑' : ' ↓')) : h('span', {}, c.label))))),
      h('tbody', {}, list.map((r) => h('tr', { 'data-line': r.key, onclick: (e) => { if (!e.target.closest('button, input')) e.currentTarget.querySelector('[data-row]').click() } },
        columns.map((c) => h('td', { class: `${c.key}${c.num ? ' num' : ''}`, 'data-label': c.label }, c.cell(r)))))))
      : h('p', { class: 'empty' }, nobody), after))
}
const rowBtn = (r, open) => h('button', { class: 'name', type: 'button', 'data-row': r.key, onclick: () => open(r) }, r.name)
const signed = (v, text) => v == null ? '–' : v === 0 ? text(0) : `${arrow(v)} ${text(v, true)}`

function drawOwed() {
  const x = S.receivables
  drawList('receivables', {
    empty: t('owed.empty'),
    top: [
      stat(t('owed.total'), x.sum == null ? t('now.missing') : money(x.sum), x.as_of && t('owed.as_of', { date: dayName(x.as_of) }), h('span', { class: 'change' }, change({ ...x, show: 'diff' })), cameFrom('receivables')),
      stat(t('owed.old'), money(x.old_sum ?? 0), t('owed.old_n', { n: x.old_n, days: S.old_days })),
      x.advance > 0 && stat(t('owed.advance'), money(x.advance)),
    ],
    tools: { add: () => openOwed(), addText: t('owed.add') },
    table: () => ({
      rows: S.receivables.rows, nobody: t('owed.nobody'),
      columns: [
        { key: 'who', label: t('table.customer'), by: (r) => r.name, cell: (r) => [rowBtn(r, openOwed), rowCame('receivables', r.key) && h('span', { class: 'hint' }, rowCame('receivables', r.key))] },
        { key: 'balance', num: true, label: t('table.balance'), by: (r) => r.balance, cell: (r) => money(r.balance) },
        { key: 'share', num: true, label: t('table.share'), by: (r) => r.share, cell: (r) => r.share == null ? '–' : percent(r.share) },
        { key: 'diff', num: true, label: t('table.diff'), by: (r) => r.diff, cell: (r) => signed(r.diff, money) },
        { key: 'oldest', num: true, label: t('table.oldest'), by: (r) => r.oldest, cell: (r) => r.oldest ? dayName(r.oldest) : '–' },
        { key: 'days', num: true, label: t('table.days'), by: (r) => r.days, cell: (r) => r.days == null ? '–' : [t('owed.days', { n: r.days }), r.late != null && h('span', { class: 'hint' }, t('owed.late', { n: tenths(r.late) }))] },
        { key: 'marks', label: t('table.mark'), cell: (r) => r.marks.map(markTag) },
      ],
    }),
  })
}
function openOwed(r) {
  const month = S.month, boxes = () => ({ name: r?.name ?? '', balance_text: r?.balance_text ?? '', oldest: r?.oldest ?? '' })
  openPanel(t(r ? 'owed.edit' : 'owed.add'), (s) => [
    r && history(t('owed.history'), r.bars.map((b) => ({ month: b.month, v: b.amount })), money),
    field('name', t('table.customer'), textBox(s, 'name', { 'data-first': !r })),
    field('balance', t('table.balance'), numBox(s, 'balance_text')),
    field('oldest', t('table.oldest'), dayBox(s, 'oldest', { max: S.receivables.as_of ?? S.today })),
  ], { state: boxes(), place: r && `line-${r.id}`, now: r && rowNow('receivables', month, () => r, (x) => { r = x; return boxes() }), foot: () => [r && !P.gone && deleteLine('receivable.delete', month, r), gap(), keepBtn()], submit: saving('receivable.save', (s, p) => ({ month, ...ofRow(r, p), ...s })) })
}
/** The line as it is now. One that was put in again has a new id. */
const rowNow = (what, month, last, take) => () => {
  if (S.month !== month) return P.base
  const was = last(), rows = S[what].rows, row = rows.find((x) => x.id === was.id) ?? rows.find((x) => x.key === was.key)
  return row ? take(row) : null
}
/** What was deleted is put in anew. */
const ofRow = (r, p) => r && !p.gone && { id: r.id, was: p.base }
const deleteLine = (method, month, r) => btn(t('edit.delete_one'), once(async () => {
  if (!await confirmAsk(t('edit.delete_one_title', { name: r.name }), t('edit.delete_body'), t('edit.delete_one'), true)) return
  await call(method, { month, id: r.id })
  shutPanel()
  await load()
  say(t('edit.deleted'))
}), 'danger', { id: 'delete' })

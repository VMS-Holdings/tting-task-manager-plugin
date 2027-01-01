// The card uses, the canceled ones and the person's own: one table, three places.
const PLACE_OF = { cards: 'list', canceled: 'canceled', own: 'own' }
/** What each screen is looking for. A day that is `undefined` is the usual period, '' is no end on that side. */
const LISTS = { cards: null, canceled: {}, own: {} }
const LIST = { page: 1, screen: null, picks: new Map(), more: false, opening: false, at: null, finding: false, turn: 0 }
const asking = () => LISTS[U.screen]

// ---------- columns ----------
const COLUMNS = {
  state: { width: 90, draw: (r) => [stateTag(r.state), (r.answered || r.part) && h('span', { class: 'after' }, r.answered ? t('state.answered') : t('state.part_done', r.part))] },
  used: { width: 98, cls: 'num', draw: (r) => usedText(r), title: (r) => dayTime(r.day, r.time ?? t('field.no_time'), 'long') },
  card: { width: 78, draw: (r) => [r.issuer, r.last].filter(Boolean).join(' '), title: (r) => [t('kind.' + r.kind), r.issuer, r.last].filter(Boolean).join(' ') },
  amount: { width: 84, cls: 'r num', draw: (r) => h('span', { class: r.left < 0 ? 'minus' : null }, S.filters.currencies.length > 1 ? moneyText(r.left, r.currency) : moneyNumber(r.left, r.currency)) },
  purpose: { width: 76, draw: (r) => r.purposes.length > 1 ? t('cards.many_purposes', { n: r.purposes.length }) : r.purposes[0] ?? suggestionChip(r, 'purpose'), title: (r) => r.purposes.join(', ') },
  project: { width: 120, draw: (r) => r.projects.length > 1 ? h('span', { class: 'proj-cell' }, h('span', { class: 'dots' }, r.projects.slice(0, 3).map((p) => dot(p.color))), h('span', { class: 'cut' }, t('cards.many_projects', { n: r.projects.length }))) : r.projects[0] ? projectName(r.projects[0]) : suggestionChip(r, 'project'), title: (r) => r.projects.map((p) => p.name).join(', ') },
  user: { width: 60, draw: (r) => r.user, title: (r) => r.user },
  proofs: { width: 62, draw: (r) => h('span', { class: 'proofs' }, r.proofs.map(proofSign)) },
  doc_number: { width: 104, draw: (r) => r.doc_number, title: (r) => r.doc_number },
  posted: { width: 92, cls: 'num', draw: (r) => dayText(r.posted) },
  approval: { width: 92, cls: 'num', draw: (r) => r.approval, title: (r) => r.approval },
}
/** Latin letters need more room for a state and a purpose, and less for a project of two lines. */
const LATIN = { state: 104, used: 96, card: 76, amount: 72, purpose: 90, project: 96, user: 72, proofs: 60 }
const widthOf = (k) => (/^(ko|ja|zh)/.test(lang) ? null : LATIN[k]) ?? COLUMNS[k]?.width
const usualColumns = ['state', 'used', 'card', 'amount', 'purpose', 'project', 'user', 'proofs']
/** The day without its year only while nobody could take it for another year. */
const usedText = (r) => r.day > `${S.today.slice(0, 4) - 1}${S.today.slice(4)}` ? dayTime(r.day, r.time) : dayText(r.day)
function suggestionChip(r, what) {
  const s = r.suggestion?.[what]
  if (!s) return null
  const name = t('cards.suggested', { name: s.name })
  return h('button', { class: 'chip', type: 'button', title: [name, r.suggestion.why].filter(Boolean).join(' · '), 'aria-label': `${t('cards.take', { shop: r.shop })}: ${s.name}`, onclick: () => takeSuggestions([r.id]) }, what === 'project' && dot(s.color), h('span', { class: 'cut' }, s.name))
}
/** The shop is always there: after the day, or after the state. */
function shownColumns() {
  const keys = S.prefs.columns.filter((k) => COLUMNS[k] && (U.screen === 'cards' || k !== 'state'))
  const at = keys.indexOf('used') + 1 || keys.indexOf('state') + 1
  return [...keys.slice(0, at), 'shop', ...keys.slice(at)]
}

// ---------- reading ----------
/** The first of last month. */
function usualStart(today) {
  const [y, m] = today.split('-').map(Number)
  return m === 1 ? `${y - 1}-12-01` : `${y}-${String(m - 1).padStart(2, '0')}-01`
}
const periodOf = (f, today) => ({ from: f.from ?? usualStart(today), to: f.to ?? today })
async function readList(screen) {
  // The first screen needs today and the kept filters before `S` is there.
  const s = S ?? await call('state')
  LISTS.cards ??= s.prefs.keep ? { ...s.prefs.filters } : {}
  if (LIST.screen !== screen) Object.assign(LIST, { screen, page: 1, picks: new Map(), at: null, more: false })
  const f = LISTS[screen], days = periodOf(f, s.today)
  const data = await call('cards', { ...f, place: PLACE_OF[screen], from: days.from || undefined, to: days.to || undefined, page: LIST.page, size: s.prefs.size })
  LIST.page = data.page
  return data
}
/** Another question to the list. The page starts again. */
function askList(change) {
  Object.assign(asking(), change)
  LIST.page = 1
  keepFilters()
  load()
}
function keepFilters() {
  if (U.screen === 'cards' && S.prefs.keep) savePrefs({ filters: JSON.parse(JSON.stringify(LISTS.cards)) })
}
function savePrefs(change) {
  Object.assign(S.prefs, change)
  return call('prefs.save', change).catch(sayError)
}
/** While the person types only the list below is drawn: a field that is taken out in the middle of a character loses it. */
let findTimer
function findText(text) {
  asking().text = text || undefined
  clearTimeout(findTimer)
  findTimer = setTimeout(async () => {
    const mine = ++LIST.turn, screen = U.screen
    LIST.page = 1
    try {
      const data = await readList(screen)
      if (mine !== LIST.turn || screen !== U.screen) return
      U.data = data
      drawListing()
      keepFilters()
    } catch (e) { sayError(e) }
  }, 200)
}
const FILTERS = ['card', 'user', 'purpose', 'project', 'currency', 'abroad', 'kind', 'doc_number', 'proof', 'nondeduct']
const filterCount = (f) => FILTERS.filter((k) => f[k] !== undefined).length + (f.min !== undefined || f.max !== undefined)
function clearFilters() {
  // Nothing was asked and still nothing is there: what there is lies outside the usual period.
  const nothingAsked = !Object.values(asking()).some((v) => v !== undefined)
  LISTS[U.screen] = nothingAsked && !U.data.total ? { from: '', to: '' } : {}
  askList({})
}
/** Makes the period reach the day, so that what was just added is on the list. */
function showDay(day) {
  const f = LISTS.cards ??= {}, { from } = periodOf(f, S.today)
  if (day && from && day < from) f.from = day
}

// ---------- drawing ----------
function drawCards(data) {
  const f = asking(), days = periodOf(f, S.today), main = U.screen === 'cards'
  const day = (key) => dateInput(days[key], (v) => { if (!v || v >= '1900') askList({ [key]: v ?? '' }) }, { id: 'list-' + key, 'aria-label': t('cards.' + key) })
  const n = filterCount(f)
  const out = [
    h('div', { class: 'top' },
      main ? btn([icon('plus'), t('cards.import')], () => openImport(), 'main', { id: 'import-open' }) : h('h1', {}, t('nav.' + U.screen)),
      h('span', { class: 'period' }, day('from'), h('span', { class: 'dim', 'aria-hidden': 'true' }, '–'), day('to')),
      h('span', { class: 'find' }, icon('find'), h('input', { id: 'find', type: 'search', value: f.text ?? '', placeholder: t('cards.find'), 'aria-label': t('cards.find'), oninput: (e) => findText(e.target.value.trim()) })),
      btn([n ? t('cards.more_n', { n }) : t('cards.more'), icon(LIST.more ? 'up' : 'down', 12)], () => { LIST.more = LIST.opening = !LIST.more; redraw() }, '', { id: 'more-filters', 'aria-expanded': LIST.more, 'aria-controls': 'filters' }),
      h('button', { class: 'btn icon', type: 'button', id: 'columns', 'aria-label': t('cards.columns'), title: t('cards.columns'), 'aria-haspopup': 'true', 'aria-expanded': false, onclick: (e) => columnsMenu(e.currentTarget) }, icon('cols'))),
    LIST.more && filterPanel(f),
    h('div', { id: 'listing' }, listing(data)),
  ]
  LIST.opening = false
  return out
}
const drawListing = () => byId('listing') && drawAround(() => put('listing', listing(U.data)))

function listing(data) {
  for (const id of LIST.picks.keys()) if (!data.ids.includes(id)) LIST.picks.delete(id)
  for (const r of data.rows) if (LIST.picks.has(r.id)) LIST.picks.set(r.id, r)
  const main = U.screen === 'cards'
  return [main && stateButtons(data.counts), LIST.picks.size > 0 && pickedBar(), data.rows.length ? useTable(data) : noRows(), data.rows.length > 0 && useFoot(data)]
}
function noRows() {
  if (U.screen !== 'cards' && !S.menu[U.screen]) return nothing(t('cards.empty_' + U.screen))
  return nothing(t('cards.no_match'), btn(t('cards.clear'), clearFilters, '', { id: 'no-match-clear' }))
}
const stateButtons = (counts) => h('div', { class: 'states', role: 'group', 'aria-label': t('field.state') }, ['all', ...STATES].map((s) => {
  const on = (asking().state ?? 'all') === s
  return h('button', { type: 'button', id: 'state-' + s, 'aria-pressed': on, onclick: () => askList({ state: on || s === 'all' ? undefined : s }) }, s !== 'all' && stateMark(s), t('state.' + s), ' ', h('b', {}, comma(counts[s] ?? 0)))
}))

function useTable(data) {
  const columns = shownColumns(), width = columns.reduce((n, k) => n + (widthOf(k) ?? 122), 34)
  const all = data.rows.every((r) => LIST.picks.has(r.id))
  const head = h('input', { type: 'checkbox', checked: all, 'aria-label': t('cards.check_all'), onchange: () => { for (const r of data.rows) all ? LIST.picks.delete(r.id) : LIST.picks.set(r.id, r); drawListing() } })
  head.indeterminate = !all && data.rows.some((r) => LIST.picks.has(r.id))
  return h('div', { class: 'sheet', id: 'sheet' }, h('table', { class: 'uses', id: 'uses', style: `min-width:${width}px` },
    h('colgroup', {}, h('col', { style: 'width:34px' }), columns.map((k) => h('col', { style: COLUMNS[k] ? `width:${widthOf(k)}px` : null }))),
    h('thead', {}, h('tr', {}, h('th', {}, h('label', { class: 'pick' }, head)), columns.map((k) => h('th', { class: k === 'amount' ? 'r' : null, scope: 'col' }, t(k === 'proofs' ? 'field.proofs_col' : 'field.' + k))))),
    h('tbody', {}, data.rows.map((r, i) => useRow(r, columns, data, i)))))
}
function useRow(r, columns, data, i) {
  const main = U.screen === 'cards', near = (n) => r.pair && data.rows[i + n]?.id === r.pair
  const tall = r.refund || (columns.includes('state') && (r.answered || r.part))
  const pair = near(1) ? 'pair first' : near(-1) ? 'pair last' : ''
  const cell = (k) => {
    if (k !== 'shop') return h('td', { class: COLUMNS[k].cls, title: COLUMNS[k].title?.(r) || null }, COLUMNS[k].draw(r))
    return h('td', {}, h('button', { class: 'shop', type: 'button', title: r.shop, onclick: () => openRow(r.id) }, r.shop),
      r.refund ? h('span', { class: 'after num', title: t('cards.refund_line', { refund: moneyText(r.refund, r.currency), left: moneyText(r.left, r.currency) }) }, t('cards.refunded', { amount: moneyText(r.refund, r.currency) })) : null)
  }
  return h('tr', { 'data-id': r.id, class: [main && `is-${r.state}`, tall && 'tall', pair, LIST.at === r.id && 'on'].filter(Boolean).join(' '), onclick: (e) => { if (!e.target.closest('button, input, label')) openRow(r.id) } },
    h('td', {}, h('label', { class: 'pick' }, h('input', { type: 'checkbox', checked: LIST.picks.has(r.id), 'aria-label': t('cards.check', { shop: `${dayText(r.day, 'short')} ${r.shop}` }), onchange: () => pickRow(r) }))),
    columns.map(cell))
}
const pickRow = (r) => { LIST.picks.has(r.id) ? LIST.picks.delete(r.id) : LIST.picks.set(r.id, r); LIST.at = r.id; drawListing() }
function openRow(id) { LIST.at = id; openCard(id, { ids: U.data.ids }) }

function useFoot(data) {
  const turnTo = (page) => { LIST.page = page; load() }
  const sums = data.sums.length ? data.sums : [{ currency: S.filters.currencies[0] ?? 'KRW', amount: 0, n: 0, claim: 0, claim_n: 0 }]
  const line = (key, amount, n) => h('div', {}, t(key), sums.map((s) => [h('span', {}, t('cards.count', { n: s[n] })), h('b', {}, moneyText(s[amount], s.currency))]))
  return h('div', { class: 'foot' },
    h('div', { class: 'pages' },
      select(S.prefs.size, [15, 30, 50].map((n) => [n, String(n)]), (v) => { savePrefs({ size: Number(v) }); turnTo(1) }, { id: 'page-size', 'aria-label': t('cards.page_size'), title: t('cards.page_size') }),
      iconBtn('left', t('cards.prev_page'), () => turnTo(data.page - 1), { id: 'page-prev', disabled: data.page <= 1 }), h('span', { class: 'num' }, t('cards.page', { page: data.page, pages: Math.max(1, data.pages) })),
      iconBtn('right', t('cards.next_page'), () => turnTo(data.page + 1), { id: 'page-next', disabled: data.page >= data.pages })),
    h('div', { class: 'sums' }, line('cards.total', 'amount', 'n'), U.screen === 'cards' && line('cards.claimed', 'claim', 'claim_n')))
}

// ---------- more filters ----------
function filterPanel(f) {
  const any = ['', t('cards.any')]
  const pickOne = (key, name, options, read = (v) => v) => h('label', {}, h('span', {}, name), select(f[key] ?? '', [any, ...options], (v) => askList({ [key]: v === '' ? undefined : read(v) }), { id: 'filter-' + key }))
  const yes = (v) => v === 'true', named = (list) => [...list.map((x) => [x.id, x.name]), [0, t('field.none')]]
  const currency = f.currency ?? S.filters.currencies[0] ?? 'KRW'
  const amount = (key) => h('input', { id: 'filter-' + key, class: 'num', inputmode: 'decimal', value: f[key] === undefined ? '' : moneyNumber(f[key], currency), 'aria-label': t('cards.' + key), onchange: (e) => {
    const n = amountOf(e.target.value, currency)
    if (Number.isNaN(n)) return say(t('bad.amount'))
    askList({ [key]: n ?? undefined })
  } })
  return h('div', { class: 'more' + (LIST.opening ? ' opening' : ''), id: 'filters' },
    pickOne('card', t('field.card'), S.filters.cards.map((c) => [c, c])), pickOne('user', t('field.user'), S.filters.users.map((u) => [u, u])),
    pickOne('purpose', t('field.purpose'), named(S.purposes), Number), pickOne('project', t('field.project'), named(S.projects), Number),
    pickOne('currency', t('field.currency'), S.filters.currencies.map((c) => [c, c])), pickOne('abroad', t('field.abroad'), [['false', t('field.home')], ['true', t('field.away')]], yes),
    pickOne('kind', t('field.kind'), ['corp', 'personal', 'other'].map((k) => [k, t('kind.' + k)])),
    h('label', {}, h('span', {}, t('field.doc_number')), h('input', { id: 'filter-doc_number', value: f.doc_number ?? '', maxlength: 60, onchange: (e) => askList({ doc_number: e.target.value.trim() || undefined }) })),
    pickOne('proof', t('field.proofs'), [['with', t('cards.with')], ['without', t('cards.without')]]), pickOne('nondeduct', t('field.deduct'), [['false', t('field.deduct')], ['true', t('field.nondeduct')]], yes),
    h('div', { class: 'f' }, h('span', {}, t('field.amount')), h('span', { class: 'two' }, amount('min'), h('span', { 'aria-hidden': 'true' }, '–'), amount('max'))),
    h('div', { class: 'end' },
      U.screen === 'cards' && h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'filter-keep', checked: S.prefs.keep, onchange: (e) => savePrefs({ keep: e.target.checked, filters: e.target.checked ? { ...LISTS.cards } : {} }) }), t('cards.keep')),
      h('button', { class: 'link', type: 'button', id: 'filter-clear', onclick: clearFilters }, t('cards.clear'))))
}

// ---------- which columns ----------
function columnsMenu(anchor) {
  const box = h('div', { id: 'column-list' })
  const set = (columns) => { savePrefs({ columns }); drawListing(); drawAround(fill) }
  const fill = () => {
    const on = S.prefs.columns.filter((k) => COLUMNS[k])
    const swap = (i, j) => { const next = [...on]; [next[i], next[j]] = [next[j], next[i]]; set(next) }
    box.replaceChildren(...[...on, ...Object.keys(COLUMNS).filter((k) => !on.includes(k))].map((k) => {
      const i = on.indexOf(k), name = t('field.' + k)
      return h('div', { class: 'column', 'data-id': k },
        h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: i >= 0, onchange: () => set(i >= 0 ? on.filter((x) => x !== k) : [...on, k]) }), h('span', { class: 'cut' }, name)),
        i >= 0 && [iconBtn('up', t('cards.column_up', { name }), () => swap(i, i - 1), { disabled: i === 0 }), iconBtn('down', t('cards.column_down', { name }), () => swap(i, i + 1), { disabled: i === on.length - 1 })])
    }), h('button', { type: 'button', id: 'columns-reset', onclick: () => set([...usualColumns]) }, icon('turn'), t('cards.columns_reset')))
  }
  fill()
  menu(anchor, [box], { id: 'columns-menu' })
}

// ---------- what is checked ----------
function pickedBar() {
  const rows = [...LIST.picks.values()], ids = rows.map((r) => r.id), sums = new Map()
  for (const r of rows) sums.set(r.currency, (sums.get(r.currency) ?? 0) + r.left)
  const amount = [...sums].map(([currency, n]) => moneyText(n, currency)).join(' + ')
  const some = rows.some((r) => r.suggestion), main = U.screen === 'cards'
  return h('div', { class: 'picked', id: 'picked', role: 'group', 'aria-label': t('fill.picked') }, h('b', {}, t('cards.picked', { n: rows.length, amount })),
    main ? [
      btn(t('cards.fill'), () => ids.length === 1 ? openRow(ids[0]) : openFill(ids), '', { id: 'pick-fill' }),
      btn(LIST.finding ? [spin(), t('cards.suggesting')] : t('cards.suggest'), () => findSuggestions(ids), '', { id: 'pick-suggest', disabled: LIST.finding }),
      some && btn(t('cards.take_all'), () => takeSuggestions(rows.filter((r) => r.suggestion).map((r) => r.id)), '', { id: 'pick-take' }),
      btn(t('cards.move'), (e) => moveMenu(e.currentTarget, rows), '', { id: 'pick-move', 'aria-haspopup': 'true', 'aria-expanded': false }),
      btn(t('cards.ask'), () => openRequest(ids), '', { id: 'pick-ask' }),
    ] : btn(t('cards.restore'), () => moveCards(rows, 'list'), '', { id: 'pick-restore' }),
    iconBtn('trash', t('act.delete'), () => deleteCards(rows), { id: 'pick-delete' }), iconBtn('x', t('cards.pick_clear'), () => { LIST.picks.clear(); drawListing() }, { id: 'pick-clear' }))
}
/** Says what was done and how many were left as they were. */
function sayDone(text, out) {
  say([text, out.skipped?.length && skippedText(out.skipped)].filter(Boolean).join('. '), { act: undoAct(out.undo) })
}
const skippedText = (skipped) => t(skipped.every((s) => ['settled', 'split'].includes(s.why)) ? 'cards.skipped' : 'cards.left_out', { n: skipped.length })
async function takeSuggestions(ids) {
  const out = await run(() => call('suggest.take', { ids }))
  if (out) sayDone(t('cards.taken', { n: out.n }), out)
}
/** A model may take a while, so this does not hold up other work the way `run` does. */
async function findSuggestions(ids) {
  if (LIST.finding || !await tellOnce()) return
  LIST.finding = true
  drawListing()
  try {
    const { n } = await call('suggest', { ids })
    if (n) say(t('cards.found', { n }), { act: [t('cards.take_all'), () => takeSuggestions(ids)], ms: 9000 })
    else say(t('cards.no_suggestion'))
  } catch (e) { sayError(e) }
  LIST.finding = false
  load()
}
const MOVES = { list: 'cards.to_list', canceled: 'cards.to_canceled', own: 'cards.to_own' }
const moveMenu = (anchor, rows, from = 'list') => menu(anchor, Object.keys(MOVES).filter((p) => p !== from).map((place) => ({ text: t(MOVES[place]), act: () => moveCards(rows, place), props: { id: 'move-' + place } })))
/** Asks about the other half of a pair only when it is not among the rows. */
async function moveCards(rows, place) {
  const ids = rows.map((r) => r.id)
  const pairs = rows.some((r) => r.pair && !ids.includes(r.pair)) ? await askPairs() : true
  if (pairs === null) return
  const out = await run(() => call('cards.move', { ids, place, pairs }))
  if (out) sayDone(t('cards.moved', { n: out.n }), out)
  return out
}
const askPairs = () => new Promise((resolve) => {
  let pairs = true, answer = null
  const win = dialog('move', { title: t('cards.move'), width: 400, onclose: () => resolve(answer),
    body: () => h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'move-pairs', checked: pairs, onchange: (e) => { pairs = e.target.checked } }), t('cards.pair_too')),
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close(), '', { style: 'min-height:36px' }), btn(t('cards.move'), () => { answer = pairs; win.close() }, 'main', { id: 'move-yes' })] })
})
async function deleteCards(rows) {
  const lines = rows.slice(0, 5).map((r) => `${dayText(r.day)} ${r.shop} ${moneyText(r.amount, r.currency)}`)
  if (rows.length > 5) lines.push(t('card.more', { n: rows.length - 5 }))
  if (!await confirmAsk(t('cards.delete_title', { n: rows.length }), t('cards.delete_body', { list: lines.join('\n') }), t('act.delete'), true)) return null
  const out = await run(() => call('cards.delete', { ids: rows.map((r) => r.id) }))
  if (out) sayDone(t('cards.deleted', { n: out.n }), out)
  return out
}

// ---------- the keyboard ----------
function listKey(e) {
  if (e.altKey || e.ctrlKey || e.metaKey || !U.data?.rows?.length) return
  const inTable = e.target.closest?.('#uses'), free = inTable || e.target === document.body
  const rows = U.data.rows, at = rows.findIndex((r) => r.id === (Number(e.target.closest?.('#uses tr[data-id]')?.dataset.id) || LIST.at))
  if (!free) return
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    toRow(rows[Math.max(0, Math.min(rows.length - 1, at < 0 ? 0 : at + (e.key === 'ArrowDown' ? 1 : -1)))].id)
  } else if (at >= 0 && e.key === 'Enter' && !e.target.closest('button')) openRow(rows[at].id)
  else if (at >= 0 && e.key === ' ' && !e.target.matches('input, .chip')) { e.preventDefault(); pickRow(rows[at]) }
}
function toRow(id) {
  LIST.at = id
  for (const tr of document.querySelectorAll('#uses tr[data-id]')) tr.classList.toggle('on', Number(tr.dataset.id) === id)
  focusRow(id)
}
/** Scrolls so that neither the head of the table nor its end hides the row. */
function focusRow(id) {
  const button = document.querySelector(`#uses [data-id="${id}"] .shop`)
  button?.focus({ preventScroll: true })
  button?.closest('tr').scrollIntoView({ block: 'nearest' })
}

for (const name of Object.keys(PLACE_OF)) SCREENS[name] = { read: () => readList(name), draw: drawCards, key: listKey }

// ---------- many at once ----------
function openFill(ids) {
  const rows = ids.map((id) => LIST.picks.get(id) ?? U.data.rows?.find((r) => r.id === id)).filter(Boolean)
  const set = {}, sums = new Map()
  let count = null
  for (const r of rows) sums.set(r.currency, (sums.get(r.currency) ?? 0) + r.left)
  const fill = (key, value) => { if (value === '' || value == null) delete set[key]; else set[key] = value }
  const same = ['', t('fill.same')]
  const win = dialog('fill', {
    title: t('fill.title'), width: 640,
    body: () => h('div', { class: 'fill' }, h('div', { class: 'fields' },
      field(t('field.purpose'), select(set.purpose ?? '', [same, ...purposeOptions()], (v) => fill('purpose', v && Number(v)), { id: 'fill-purpose' })),
      field(t('field.project'), select(set.project ?? '', [same, ...projectOptions()], (v) => fill('project', v && Number(v)), { id: 'fill-project' })),
      field(t('field.user'), sameHint(personInput(set.user, ({ name, ref }) => { fill('user', name.trim()); fill('user_ref', set.user && ref) }, { id: 'fill-user' }))),
      field(t('field.posted'), dateInput(set.posted, (v) => fill('posted', v), { id: 'fill-posted' })),
      field(t('field.note'), h('textarea', { id: 'fill-note', maxlength: 300, placeholder: t('fill.same'), value: set.note ?? '', oninput: (e) => fill('note', e.target.value.trim()) }), { wide: true })),
    h('aside', {}, h('p', { class: 'dim' }, t('fill.picked')), h('b', { class: 'num' }, t('cards.count', { n: rows.length })), [...sums].map(([currency, n]) => h('b', { class: 'num' }, moneyText(n, currency))),
      count?.skipped.length > 0 && h('div', { class: 'left-out', role: 'status' }, h('p', {}, skippedText(count.skipped)), h('ul', {}, count.skipped.map((s) => h('li', { class: 'cut' }, rows.find((r) => r.id === s.id)?.shop)))),
      h('p', { class: 'hint' }, t('fill.hint')))),
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close(), '', { style: 'min-height:36px' }), btn(t('fill.save', { n: count?.n ?? rows.length }), save, 'main', { id: 'fill-save', disabled: count?.n === 0 })],
    canClose: async () => {
      if (!Object.keys(set).length) return true
      const answer = await askLeave()
      if (answer === 'save') save()
      return answer === 'drop'
    },
  })
  call('cards.fill', { ids, set: {}, dry: true }).then((r) => { count = r; if (!win.closed) win.draw() }, console.error)
  async function save() {
    if (!Object.keys(set).length) return say(t('error.nothing'))
    const out = await run(() => call('cards.fill', { ids, set }))
    if (!out) return
    LIST.picks.clear()
    win.close(true)
    drawListing()
    sayDone(t('fill.saved', { n: out.n }), out)
  }
}
const sameHint = (box) => { box.querySelector('input').placeholder = t('fill.same'); return box }
/** The starred ones first. */
const purposeOptions = () => [...S.purposes].sort((a, b) => b.star - a.star).map((p) => [p.id, (p.star ? '★ ' : '') + p.name])
/** One that is over can not be chosen anew, and stays where it was chosen. */
const projectOptions = (now) => S.projects.map((p) => [p.id, p.open ? p.name : `${p.name} · ${t('projects.closed')}`, !p.open && p.id !== now])

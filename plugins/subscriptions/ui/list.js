// The sums at the top, the tabs, and the list with its categories.
function drawBanner() {
  put('banner', S.sample > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })))
}
async function clearSample() {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true)) return
  U.ask = false
  await run(async () => { await call('sample.clear'); say(t('sample.cleared')) })
}

function drawTop() {
  if (S.empty) return put('top')
  const s = S.top
  const stat = (label, value, more, go) => h(go ? 'button' : 'div', { class: 'stat', ...go }, h('span', { class: 'name' }, label, go && svg('right', 13)), h('span', { class: 'fig' }, value, more && h('small', {}, more)))
  put('top',
    h('div', { class: 'sums' },
      h('div', { class: 'main' }, h('span', { class: 'name' }, t('top.month')), h('strong', { id: 'month' }, money(s.month))),
      h('div', { class: 'stats' },
        stat(t('top.year'), money(s.year)),
        stat(t('top.week'), money(s.week.sum), t('top.count', { n: s.week.n }), { type: 'button', id: 'week', onclick: () => { const back = U.month; U.month = null; setTab('due'); if (back) load(); byId('tab-due').focus() } }),
        s.saved_year != null && stat(t('top.saved'), money(s.saved_year), null, { type: 'button', id: 'saved', onclick: () => { setTab('review'); byId('gone')?.scrollIntoView({ block: 'start' }); byId('gone')?.focus({ preventScroll: true }) } }))),
    (s.trial_month != null || s.no_rate > 0) && h('div', { class: 'asides' },
      s.trial_month != null && h('p', {}, t('top.trial', { amount: money(s.trial_month) })),
      s.no_rate > 0 && h('p', {}, t('top.no_rate', { n: s.no_rate }), ' ', link(t('top.set_rate'), () => openRates(true), { id: 'set-rate' }))))
}

function drawAsk() {
  const on = U.ask && !S.empty && S.review.why_empty !== 'no_target'
  put('ask', on && h('div', { class: 'note' }, h('span', {}, t('check.ask_review')), btn(t('review.run'), () => { setTab('review'); byId('tab-review').focus(); runReview() }, 'small', { id: 'ask-review' })))
}

// ---------- tabs ----------
const TABS = ['list', 'due', 'review']
function setTab(tab) { U.tab = tab; drawTabs(); drawTab() }
function drawTabs() {
  for (const k of TABS) byId('at-' + k).hidden = S.empty || U.tab !== k
  put('tabs', !S.empty && h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('tab.label'), onkeydown: moveTab }, TABS.map((k) =>
    h('button', { class: 'tab', type: 'button', role: 'tab', id: 'tab-' + k, 'aria-controls': 'at-' + k, 'aria-selected': String(U.tab === k), tabindex: U.tab === k ? '0' : '-1', onclick: () => { setTab(k); byId('tab-' + k).focus() } }, t('tab.' + k)))))
}
function moveTab(e) {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key], at = TABS.indexOf(U.tab)
  const to = step ? (at + step + TABS.length) % TABS.length : { Home: 0, End: TABS.length - 1 }[e.key]
  if (to == null) return
  e.preventDefault()
  setTab(TABS[to])
  byId('tab-' + TABS[to]).focus()
}
function drawTab() {
  if (!S.empty) ({ list: drawList, due: drawDue, review: drawReview })[U.tab]()
  markPlace(placeOf())
}
/** The tab is the place. What opens from it is a dialog over it. */
const placeOf = () => U.tab
onPlace(async (at) => {
  if (P) await closePanel()
  if (P) return markPlace(placeOf())
  U.tab = TABS.includes(at) ? at : TABS[0]
  if (S) draw()
})

// ---------- the list ----------
/** Made once, so that a redraw does not break what is being typed. */
const L = {}
function makeTools() {
  L.q = h('input', { type: 'search', id: 'q', autocomplete: 'off', oninput: () => { U.q = L.q.value; drawSubs() } })
  L.cat = h('select', { id: 'filter', onchange: () => { U.cat = L.cat.value; drawList() } })
  L.sort = h('select', { id: 'sort', onchange: () => { U.sort = L.sort.value; drawSubs() } })
  put('tools', L.q, L.cat, L.sort)
}
function fill(el, options, value) {
  const key = JSON.stringify(options)
  if (el.dataset.key !== key) {
    el.dataset.key = key
    el.replaceChildren(...options.map(([v, label]) => h('option', { value: v }, label)))
  }
  el.value = value
}
function drawList() {
  const has = new Set(S.subs.filter((s) => s.status !== 'cancelled').map((s) => s.category))
  if (U.cat) has.add(U.cat)
  L.q.placeholder = t('list.find')
  L.q.setAttribute('aria-label', t('list.find'))
  if (L.q.value !== U.q) L.q.value = U.q
  L.cat.setAttribute('aria-label', t('field.category'))
  fill(L.cat, [['', t('list.all')], ...S.categories.filter((c) => has.has(c)).map((c) => [c, catName(c)])], U.cat)
  L.sort.setAttribute('aria-label', t('list.sort'))
  fill(L.sort, ['date', 'amount', 'name'].map((k) => [k, t('list.by_' + k)]), U.sort)
  drawSubs()
  drawShares()
}
const SORTS = {
  date: () => 0,
  amount: (a, b) => (b.month ?? -1) - (a.month ?? -1),
  name: (a, b) => a.name.localeCompare(b.name, lang),
}
function drawSubs() {
  const q = U.q.trim().toLowerCase()
  const fits = (s) => (!U.cat || s.category === U.cat) && (!q || `${s.name}\n${s.note}`.toLowerCase().includes(q))
  const kept = S.subs.filter((s) => s.status !== 'cancelled'), found = kept.filter(fits).sort(SORTS[U.sort])
  const rows = found.filter((s) => !s.ended), ended = found.filter((s) => s.ended)
  const narrowed = !!(U.cat || q), open = U.ended || (narrowed && !rows.length)
  put('subs',
    rows.map(subRow),
    !rows.length && !(narrowed && ended.length) && (narrowed
      ? h('div', { class: 'empty' }, h('p', {}, t('list.none_found')), btn(t('list.show_all'), () => { U.q = U.cat = ''; drawList(); L.q.focus() }, 'small', { id: 'show-all' }))
      : h('p', { class: 'empty' }, t('list.none_left'))),
    ended.length > 0 && [folder('ended', t('list.ended', { n: ended.length }), open, () => { U.ended = !open; drawSubs(); byId('ended').focus() }), open && ended.map(subRow)])
}
function subRow(s) {
  const plain = s.every === 1 && s.unit === 'month' && s.currency === S.currency
  const when = s.ended ? t('list.ended_on', { date: dayText(s.next) }) : !s.next ? t('list.no_date') : s.days === 0 ? t('when.today') : t('when.both', { date: dayText(s.next), days: inDays(s.days) })
  return h('button', { class: 'sub' + (U.fresh.has(s.id) ? ' fresh' : ''), type: 'button', 'data-id': s.id, onclick: () => openSub(s) },
    h('span', { class: 'who' }, s.name, s.trial && tag(t('list.trial')), s.status === 'to_cancel' && tag(t('list.to_cancel'), 'warn'), !s.autorenew && !s.ended && tag(t('list.ends')), s.sample && S.sample < S.subs.length && tag(t('list.sample'))),
    h('span', { class: 'about' }, `${catName(s.category)} · ${cycleText(s.every, s.unit)}`),
    h('span', { class: 'when' }, when),
    h('span', { class: 'much' }, money(s.amount, s.currency)),
    !plain && !s.ended && h('span', { class: 'month' }, s.month == null ? t('due.no_rate') : t('list.a_month', { amount: money(s.month) })))
}

function drawShares() {
  const top = Math.max(...S.shares.map((c) => c.percent), 1)
  byId('shares').hidden = !S.shares.length
  put('shares', S.shares.length > 0 && [h('h3', {}, t('list.shares')), S.shares.map((c) => {
    const on = U.cat === c.category
    return h('button', { class: 'share', type: 'button', 'aria-pressed': String(on), 'data-id': c.category, onclick: () => { U.cat = on ? '' : c.category; drawAround(drawList) } },
      h('span', { class: 'line' }, h('span', { class: 'who' }, catName(c.category)), h('span', {}, money(c.month)), h('span', { class: 'pct' }, percent(c.percent))),
      h('span', { class: 'track' }, h('span', { class: 'fill', style: `width:${Math.max(1, c.percent / top * 100)}%` })))
  })])
}

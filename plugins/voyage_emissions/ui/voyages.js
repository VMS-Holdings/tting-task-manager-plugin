// The voyages: the list with its filters, and one voyage down to how its numbers were worked out.
const VOY_ALL = { q: '', scope: '', status: '', sort: 'date' }
const voyFilter = { ...VOY_ALL }
const voyPort = (p) => p?.name || p?.code || t('voyages.unknown_port')
const voyTitle = (v) => v.state === 'berth' ? t('voyages.berth_only', { port: voyPort(v.to ?? v.from) }) : [voyPort(v.from), ' ', svg('arrow', 14), ' ', h('span', { class: 'unseen' }, '→'), voyPort(v.to)]
const voyDates = (v) => v.state === 'open' ? `${dayShort(v.start)} – ${t('voyages.open')}` : span(v.start, v.arr ?? v.end)
const voyLong = (v) => { const n = (v.arr ?? v.end) - v.start; return n <= 0 ? '' : n < 1440 ? t('common.hours', { n: num(n / 60, 1) }) : t('common.days', { n: Math.round(n / 1440) }) }

async function voyRead() {
  const list = await call('voyages', { ship: U.ship, year: U.year, ...voyFilter })
  const one = async (id) => {
    try { return id ? await call('voyage', { id }) : null } catch (e) {
      if (!/no_(voyage|ship)/.test(e.message)) throw e
      return null
    }
  }
  const picked = await one(U.voyage)
  if (!picked) { lost ||= !!U.voyage; U.voyage = null }
  // On a wide window the space beside the list is never empty.
  return { list, one: picked ?? await one(matchMedia('(min-width: 861px)').matches ? list.rows[0]?.id : null) }
}
function drawVoyages() {
  return document.querySelector('#view > .voy')?.dataset.lang === lang ? voyRefresh() : show(voyRead, voyPaint)
}
/** Changes everything but the search field: replacing that would break a syllable that is being put together. */
async function voyRefresh() {
  const mine = ++turn
  let d
  try { d = await voyRead() } catch (e) { return mine === turn && failed(e) }
  if (mine !== turn) return
  shown = whatShows()
  const box = document.querySelector('#view > .voy')
  if (!box || !d.list.total) return keeping(() => put('view', voyPaint(d)))
  keeping(() => {
    voySync(box)
    box.dataset.open = String(!!U.voyage)
    box.querySelector('.v-rows').replaceWith(voyRows(d))
    box.querySelector('.v-detail').replaceWith(voyDetail(d.one))
  })
}
function voySync(box) {
  for (const x of box.querySelectorAll('[data-scope]')) x.setAttribute('aria-pressed', String(x.dataset.scope === voyFilter.scope))
  for (const k of ['q', 'sort', 'status']) { const x = box.querySelector('#' + k); if (x.value !== voyFilter[k]) x.value = voyFilter[k] }
}
function voyPaint(d) {
  if (!d.list.total) return h('div', { class: 'none-yet' }, h('p', {}, t('voyages.empty')), btn(t('top.put'), () => editReport(null, { ship: U.ship }), 'accent'))
  const box = h('div', { class: 'voy', 'data-lang': lang, 'data-open': String(!!U.voyage) }, h('section', { class: 'v-list' }, voyFilters(), voyRows(d)), voyDetail(d.one))
  voySync(box)
  return box
}

// ---------- the list ----------
function voyChange(patch) {
  Object.assign(voyFilter, patch)
  return voyRefresh()
}
let voyTyping
function voyFilters() {
  const typed = (e) => { clearTimeout(voyTyping); voyTyping = setTimeout(() => voyChange({ q: e.target.value }), 120) }
  const chip = (scope, text) => h('button', { type: 'button', class: 'chip', 'data-scope': scope, onclick: () => voyChange({ scope }) }, text)
  return h('div', { class: 'filters' }, h('input', { id: 'q', type: 'search', placeholder: t('voyages.search'), 'aria-label': t('voyages.search'), autocomplete: 'off', oninput: typed }),
    select('date', ['date', 'eua', 'co2e'].map((k) => [k, t('voyages.sort_' + k)]), (sort) => voyChange({ sort }), { id: 'sort', 'aria-label': t('voyages.sort') }),
    h('div', { class: 'chips', role: 'group', 'aria-label': t('voyages.scope') }, chip('', t('voyages.all')), [100, 50, 0].map((x) => chip(String(x), pctText(x))), chip('uk', t('voyages.uk'))),
    select('', [['', t('voyages.any_status')], ...['open', 'done', 'fix', 'settled'].map((k) => [k, t('voyages.' + k)])], (status) => voyChange({ status }), { id: 'status', 'aria-label': t('voyages.status') }))
}
function voyRows({ list, one }) {
  const byCo2 = voyFilter.sort === 'co2e'
  const move = (e) => {
    const step = { ArrowDown: 'nextElementSibling', ArrowUp: 'previousElementSibling' }[e.key], next = step && document.activeElement.closest('.v-row')?.[step]
    if (!next?.matches('.v-row')) return
    e.preventDefault()
    next.focus()
  }
  return h('div', { class: 'v-rows', 'data-scroll': `v-rows ${U.ship} ${U.year}`, onkeydown: move }, list.rows.length ? [
    h('p', { class: 'v-head' }, h('span', {}, t('voyages.count', { n: list.rows.length })), h('span', {}, byCo2 ? `${t('voyage.co2e')} (t)` : t('voyage.eua'))), list.rows.map((v) => voyRow(v, one, byCo2)),
  ] : h('div', { class: 'none-yet' }, h('p', {}, t('voyages.no_match')), btn(t('voyages.clear'), () => { voyChange(VOY_ALL); byId('q').focus() })))
}
function voyRow(v, one, byCo2) {
  const value = byCo2 ? num(v.co2e, 3) : !v.covered ? t('ship.not_covered') : v.scope == null ? t('band.unknown') : v.eua === 0 && v.uka > 0 ? h('span', { class: 'uk-ink' }, `${t('voyages.uk')} ${num(v.uka, 3)}`) : orZero(v.eua)
  const pick = async (e) => {
    // WebKit does not focus a clicked button, and the arrow keys start from the focus.
    e.currentTarget.focus()
    await go('voyages', { voyage: v.id })
    if (byId('voy-back')?.offsetParent) byId('voy-back').focus()
  }
  return h('button', { type: 'button', class: 'v-row', id: 'row-' + v.id, 'data-id': v.id, 'data-voyage': v.id, 'aria-current': one?.id === v.id ? 'true' : null, onclick: pick },
    h('b', {}, v.checks.block + v.checks.confirm > 0 && h('i', { class: 'dot', role: 'img', 'aria-label': t('band.fix') }), voyTitle(v)), h('b', { class: 'num right' }, value),
    h('span', { class: 'dim sm num' }, [voyDates(v), voyLong(v), v.no, U.ship == null && v.ship_name].filter(Boolean).join(' · ')), h('span', { class: 'dim sm num right' }, v.statement?.no),
    band(v.track, { from: yearStart(U.year), to: yearStart(U.year + 1), size: 'xs' }))
}

// ---------- one voyage ----------
function voyDetail(v) {
  if (!v) return h('section', { class: 'v-detail' }, h('p', { class: 'none-yet' }, t('voyages.pick')))
  const gt = v.ship_info.gt, eu = gt >= 5000, fueleu = gt > 5000 && v.year >= 2025, balance = v.totals.fueleu.balance
  const four = (label, value, unit, cls = '') => h('div', {}, h('dt', {}, label), h('dd', { class: cls }, value, unit && h('small', {}, ' ' + unit)))
  const none = [t('ship.not_covered'), null, 'dim off']
  const back = async () => { const id = v.id; await go('voyages', { voyage: null }); byId('row-' + id)?.focus() }
  const dated = new Intl.DateTimeFormat(lang, { timeZone: 'UTC', year: 'numeric', month: 'short', day: 'numeric' })
  return h('section', { class: 'v-detail' }, h('div', { class: 'v-body', 'data-scroll': 'voyage ' + v.id },
    btn([svg('left', 14), t('common.back')], back, 'small', { id: 'voy-back' }),
    h('header', { class: 'route' }, h('h1', {}, voyTitle(v)), h('span', { class: 'dim num' }, v.state === 'open' ? `${day(v.start)} – ${t('voyages.open')}` : dated.formatRange(v.start * MIN, (v.arr ?? v.end) * MIN))),
    h('p', { class: 'dim' }, link(v.ship_name, () => go('home', { ship: v.ship })), v.no && ` · ${t('report.voyage_no')} ${v.no}`),
    h('p', { class: 'dim why' }, [...new Set([v.state !== 'berth' && v.why, v.berth && v.berth_why])].filter(Boolean).map((k) => t('why.' + k)).join(' ')),
    v.check_list.length > 0 && h('div', { class: 'cell fixes' }, homeChecks(v.check_list, v.ship)),
    h('dl', { class: 'four num' }, four(t('voyage.co2e'), num(v.totals.co2e, 3), 't'), four(t('voyage.eua'), ...(eu ? [orZero(v.totals.eua), null, v.totals.eua > 0 ? 'sea-ink' : 'dim'] : none)),
      four(t('voyage.uka'), ...(eu ? [orZero(v.totals.uka), null, v.totals.uka > 0 ? 'uk-ink' : 'dim'] : none)), four(t('voyage.fueleu'), ...(fueleu ? [signedOrZero(balance), 't', signClass(balance)] : none))),
    band(v.track, { from: v.start, to: v.end, size: 'sm', marks: v.legs.map((l) => l.to) }), voyLegs(v),
    v.totals.shore > 0 && h('p', { class: 'hint num' }, t('voyage.shore', { n: num(v.totals.shore, 0) })), homeUnscoped(v.totals.unscoped), voySteps(v),
    v.offhires.length > 0 && h('div', { class: 'cell fixes' }, h('h2', {}, t('ship.offhires')), h('ul', { class: 'lines' }, v.offhires.map(offhireLine)))),
  h('footer', { class: 'v-foot' }, v.statement && btn(t('voyage.open_statement', { no: v.statement.no }), () => go('statements', { statement: v.statement.id }), 'accent'),
    btn(t('voyage.make'), () => newStatement({ kind: 'voyage', voyage: v.id }), v.statement ? '' : 'accent', { id: 'make-statement' }), btn(t('voyage.offhire'), () => editOffhire(null, { ship: v.ship, start: v.start, stop: v.end }), '', { id: 'add-offhire' })))
}
const voyScope = (scope, uk) => [scope == null ? t('band.unknown') : (scope || !uk) && pctText(scope), uk > 0 && `${t('band.uk')} ${pctText(uk)}`].filter(Boolean).join(', ')
function voyLegs(v) {
  const n = (text) => h('td', { class: 'n' }, text)
  const line = (l) => h('tr', { 'data-id': l.report, title: t('report.edit'), onclick: () => editReport(l.report, { ship: v.ship }) }, h('td', { class: 'num' }, h('button', { type: 'button', class: 'leg', 'aria-label': `${dayTime(l.to)}, ${t('event.' + l.kind)}, ${t('report.edit')}` }, dayTime(l.to)), l.checks.length > 0 && h('i', { class: 'dot', role: 'img', 'aria-label': t('band.fix') })),
    h('td', {}, h('span', { class: `state ${l.berth ? 'berth' : ''} ${l.scope > 0 ? '' : l.uk_scope > 0 ? 'uk' : 'zero'}` }, t('state.' + l.state))), n(l.dist == null ? '' : num(l.dist, 1)), n(l.speed == null ? '' : num(l.speed, 1)), h('td', { class: 'num' }, fuelsText(l.used) || '–'), n(num(l.co2e, 3)), n(voyScope(l.scope, l.uk_scope)), n(orZero(l.eua || l.uka)))
  const sum = (part, label) => h('tr', { class: 'sum' }, h('td', { colspan: 2 }, label), n(part.dist ? num(part.dist, 1) : ''), h('td'), h('td', { class: 'num' }, fuelsText(part.fuels)), n(num(part.co2e, 3)), h('td'), n(orZero(part.eua || part.uka)))
  const sea = v.legs.filter((l) => !l.berth), berth = v.legs.filter((l) => l.berth)
  return h('div', { class: 'wide' }, h('table', { class: 'legs' }, h('thead', {}, h('tr', {}, [['time'], ['state'], ['dist', 1], ['speed', 1], ['fuel'], ['co2e', 1], ['scope', 1]].map(([k, right]) => h('th', { class: right ? 'n' : null }, t('voyage.' + k))), h('th', { class: 'n' }, t('paper.allowances')))),
    h('tbody', {}, sea.map(line), sea.length > 1 && sum(v.sea, t('voyage.sea_sum')), berth.map(line), berth.length > 1 && sum(v.berth, t('voyage.berth_sum')))))
}
/** One line for each fuel, with the very numbers it was worked out from. */
function voySteps(v) {
  if (!v.steps.length) return null
  const years = new Set(v.steps.map((s) => s.year)).size > 1, uk = v.steps.some((s) => s.uka > 0)
  const icy = ['IA', 'IAS'].includes(v.ship_info.ice)
  const worked = (s, scope, got, uks) => {
    const gas = !uks && s.co2_only ? s.co2 : s.co2e
    const start = `${tonnesText(s.t)} t × ${num(s.t ? gas / s.t : 0, 4)} = ${num(gas, 3)}`
    if (scope == null) return `${start} → ${t('band.unknown')}`
    return [t('voyage.step', { t: tonnesText(s.t), factor: num(s.t ? gas / s.t : 0, 4), co2e: num(gas, 3), scope: String(scope), eua: num(got, 3) }), !uks && scope > 0 && s.phase < 100 && t('rule.phase', { n: s.phase }), !uks && scope > 0 && icy && s.year <= 2030 && t('rule.ice', { ice: t('ice.' + v.ship_info.ice) })].filter(Boolean).join(', ')
  }
  const line = (s) => {
    const twin = v.steps.some((o) => o !== s && o.fuel === s.fuel && o.berth === s.berth && o.year === s.year)
    const label = [years && s.year, t(s.berth ? 'voyage.step_berth' : 'voyage.step_sea', { fuel: fuelCode(s.fuel) }), twin && t('machine.' + s.machine)].filter(Boolean).join(', ')
    return [h('p', {}, h('span', { class: 'dim' }, label), h('span', {}, worked(s, s.scope, s.eua, false))), s.uka > 0 && h('p', {}, h('span', { class: 'uk-ink' }, `${label}, ${t('band.uk')}`), h('span', {}, worked(s, s.uk_scope, s.uka, true)))]
  }
  const notes = [t('voyage.rounding'), t('rule.eu'), uk && t('rule.uk'), v.steps.some((s) => s.uk_scope > 0 && !s.uka) && t('ship.uk_from'), v.steps.some((s) => s.co2_only) && t('rule.co2_only')].filter(Boolean)
  const box = h('details', { id: 'steps', ontoggle: () => { voyStepsOpen = box.open } }, h('summary', {}, t('voyage.steps')), h('div', { class: 'steps num' }, v.steps.map(line)), notes.map((x) => h('p', { class: 'hint' }, x)))
  box.open = voyStepsOpen
  return box
}
let voyStepsOpen = false

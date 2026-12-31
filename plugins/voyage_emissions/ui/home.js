// The overview: all ships, one ship, the band of voyages, and the panes for a ship, an off-hire and a counterparty.
const pctText = (x) => new Intl.NumberFormat(lang, { style: 'percent', maximumFractionDigits: 2 }).format(x / 100)
const tonnesText = (x) => new Intl.NumberFormat(lang, { maximumFractionDigits: 3 }).format(x)
const orZero = (x) => Math.abs(x) < 0.0005 ? '0' : num(x, 3)
const signedOrZero = (x) => Math.abs(x) < 0.0005 ? '0' : signed(x, 3)
const signClass = (x) => Math.abs(x) < 0.0005 ? 'dim' : x < 0 ? 'neg' : 'pos'
const yearStart = (y) => Date.UTC(y, 0, 1) / MIN
/** The short code of a fuel, or the name the person gave it. */
const fuelCode = (id) => { const f = S.fuels.find((x) => x.id === id); return !f || !f.own && /^[A-Z]{3}$/.test(id) ? id : f.name }
const fuelsText = (list) => {
  const sum = new Map()
  for (const u of list ?? []) sum.set(u.fuel, (sum.get(u.fuel) ?? 0) + u.t)
  return [...sum].map(([fuel, x]) => `${fuelCode(fuel)} ${tonnesText(x)}`).join(' · ')
}

// ---------- the band ----------
function bandLabel(x) {
  const scope = x.scope == null ? t('band.unknown') : x.zone === 'uk' ? `${t('band.uk')} ${pctText(x.scope)}` : pctText(x.scope)
  const date = x.open ? `${dayShort(x.from)} – ${t('voyages.open')}` : span(x.from, x.to)
  const unknown = t('voyages.unknown_port')
  return x.berth ? t('band.label_berth', { port: x.to_name ?? x.name ?? unknown, scope, date }) : t('band.label', { from: x.name ?? unknown, to: x.to_name ?? unknown, scope, date })
}
let bandsGrown = ''
/** Voyages and stays along time; the height is the scope. With `onpick` each one is a button and the arrow keys move between them. `marks`: times to tick. */
function band(list, { from, to, size = 'md', onpick, name = '', marks = [] }) {
  const at = (x) => (Math.min(Math.max(x, from), to) - from) / (to - from) * 100
  const seen = list.filter((x) => x.to > from && x.from < to)
  const segs = seen.map((x, i) => h(onpick ? 'button' : 'span', {
    class: ['seg', x.scope == null ? 'unknown' : 's' + x.scope, x.zone === 'uk' && 'uk', x.berth && 'berth', x.open && 'open', x.flag && 'flag'].filter(Boolean).join(' '),
    style: `left:${at(x.from)}%;width:${at(x.to) - at(x.from)}%`,
    ...(onpick && { type: 'button', id: `seg-${x.voyage}-${x.berth ? 'stay' : 'sea'}`, 'data-voyage': x.voyage, tabindex: i ? -1 : 0, 'aria-label': bandLabel(x), onclick: () => onpick(x.voyage) }),
  }, h('i')))
  // Grows once for each screen, not each time the screen is read again.
  const screen = `${U.view} ${U.ship} ${U.year}`
  const grows = size !== 'xs' && bandsGrown !== screen
  queueMicrotask(() => { bandsGrown = screen })
  const box = h('div', { class: `track ${size}${grows ? ' grows' : ''}`, ...(onpick ? { role: 'group', 'aria-label': t('band.track', { name }) } : { 'aria-hidden': 'true' }) },
    ['md', 'lg'].includes(size) && monthStarts(yearOf(from)).map((x) => h('u', { class: 'month', style: `left:${at(x)}%` })), marks.map((x) => h('u', { style: `left:${at(x)}%` })), segs)
  if (!onpick) return box
  const tip = h('div', { class: 'tip num', 'aria-hidden': 'true', hidden: true })
  const tell = (e) => {
    const x = seen[segs.indexOf(e.target.closest('.seg'))]
    tip.hidden = !x
    if (!x) return
    const mid = (at(x.from) + at(x.to)) / 2
    tip.textContent = bandLabel(x) + (x.eua > 0 ? `, ${t('voyage.eua')} ${num(x.eua, 3)}` : '')
    tip.style.cssText = `left:${mid}%;translate:-${mid}% 0`
  }
  box.append(tip)
  box.addEventListener('pointerover', tell)
  box.addEventListener('focusin', tell)
  for (const gone of ['pointerleave', 'focusout']) box.addEventListener(gone, () => { tip.hidden = true })
  box.addEventListener('keydown', (e) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key], next = step && segs[segs.indexOf(document.activeElement) + step]
    if (!next) return
    e.preventDefault()
    document.activeElement.tabIndex = -1
    next.tabIndex = 0
    next.focus()
  })
  return box
}
const monthStarts = (year) => Array.from({ length: 12 }, (_, m) => Date.UTC(year, m, 1) / MIN)
const bandMonths = (d) => h('div', { class: 'months', 'aria-hidden': 'true' }, monthStarts(d.year).map((x) => h('span', { style: `left:${(x - d.from) / (d.to - d.from) * 100}%` }, fmt(x, { month: 'short' }))))
function bandLegend(tracks) {
  const mark = (cls, text) => h('span', {}, h('b', { class: 'seg ' + cls }, h('i')), text)
  return h('div', { class: 'legend' }, mark('s100', t('band.eu100')), mark('s50', t('band.eu50')), mark('s0', t('band.eu0')), mark('s100 berth', t('band.berth')), mark('s100 uk', t('band.uk')),
    tracks.flat().some((x) => x.scope == null) && mark('unknown', t('band.unknown')), h('span', {}, h('b', { class: 'dot' }), t('band.fix')))
}
/** Opens a voyage from anywhere, with nothing filtered away. */
async function openVoyage(id) {
  Object.assign(voyFilter, VOY_ALL)
  await go('voyages', { voyage: id })
  const row = document.querySelector('.v-row[aria-current]')
  row?.scrollIntoView({ block: 'nearest' })
  ;(byId('voy-back')?.offsetParent ? byId('voy-back') : row)?.focus({ preventScroll: true })
}

// ---------- nothing yet ----------
const EMPTY_BAND = [[4, 41, 0], [41, 53, 0, 'berth'], [53, 128, 50], [128, 144, 100, 'berth'], [144, 191, 100], [191, 207, 100, 'berth', 'uk'], [207, 263, 50, '', 'uk'], [263, 279, 100, 'berth'], [279, 360, 50, 'open']]
function drawEmpty() {
  U.year = null // the year of the first reports, once there are some
  const load = async (e) => {
    const button = e.currentTarget
    button.disabled = true
    button.prepend(spin())
    await doing(async () => {
      try {
        await call('sample.load')
        await reload()
      } catch (x) { sayError(x) }
    })
    button.disabled = false
    button.querySelector('.spin')?.remove()
  }
  return show(async () => null, () => h('section', { class: 'first' },
    band(EMPTY_BAND.map(([from, to, scope, kind, zone = 'eu']) => ({ from: from * 1440, to: to * 1440, scope, zone, berth: kind === 'berth', open: kind === 'open' })), { from: 0, to: 365 * 1440, size: 'lg' }),
    h('h1', {}, t('home.empty_title')), h('p', {}, t('home.empty_body')),
    h('div', { class: 'row' }, btn(t('sample.load'), load, 'accent', { id: 'load-sample' }), btn(t('top.add_ship'), () => editShip(null), '', { id: 'add-ship' }), btn(t('top.put_file'), () => openCsv(), '', { id: 'open-file' }))))
}

// ---------- all ships ----------
function drawHome() {
  const args = { ship: U.ship, year: U.year }
  if (U.ship == null) return show(() => call('overview', args), homeFleet)
  return show(async () => {
    const [d, voyages] = await Promise.all([call('ship', args), call('voyages', args)])
    const eua = new Map(voyages.rows.map((r) => [r.id, r.eua]))
    for (const x of d.track) x.eua = eua.get(x.voyage)
    return d
  }, homeShip)
}
const homeUnscoped = (x) => x > 0 && h('p', { class: 'hint' }, t('home.unscoped', { n: num(x, 3) }))
function homeFleet(d) {
  const fact = (label, value) => h('div', {}, h('dt', {}, label), h('dd', {}, value))
  const due = [['due_report', d.due.report], ['due_eu', d.due.eu], d.uka > 0 && ['due_uk', d.due.uk]].filter((x) => x && x[1] >= S.now).sort((a, b) => a[1] - b[1])[0]
  const ending = d.end != null ? num(d.end, 1) : d.end_why === 'early' && h('small', {}, t('end.early'))
  return h('div', {}, h('section', { class: 'lead' }, h('h1', {}, t('home.title', { year: String(d.year) }), h('b', { class: 'num' }, orZero(d.eua), h('small', {}, t('home.unit')))),
    h('dl', { class: 'facts num' }, ending && fact(t('home.end'), ending), fact(t('home.uk'), orZero(d.uka)), fact(t('home.penalty'), money(d.penalty, 'EUR')), due && fact(t('home.' + due[0]), day(due[1])))),
  h('section', { class: 'fleet' }, h('div', { class: 'r hd' }, h('span', {}, t('home.ship')), bandMonths(d), h('span', { class: 'right' }, t('home.eua')), h('span', { class: 'right' }, t('home.balance')), h('span', {}, t('ship.cii')), h('span', { class: 'right' }, t('home.last'))), d.ships.map((s) => homeRow(s, d))),
  bandLegend(d.ships.map((s) => s.track)), homeUnscoped(d.ships.reduce((sum, s) => sum + s.unscoped, 0)))
}
const gradeBox = (g) => h('span', { class: 'grade g' + g }, g)
/** Nothing can be worked out before a second report ends the first leg. */
const justOne = (x, year) => x.reports === 1 && yearOf(x.last) === year
function homeRow(s, d) {
  const none = (text) => h('span', { class: 'dim sm' }, text)
  const f = s.fueleu, fixes = s.checks.block + s.checks.confirm
  return h('div', { class: 'r', 'data-id': s.id }, h('div', { class: 'who' }, h('button', { type: 'button', class: 'name', 'data-ship': s.id, id: 'ship-' + s.id, title: s.name, onclick: () => go('home', { ship: s.id }) }, h('span', { class: 'clip2' }, s.name)), h('div', { class: 'dim sm' }, t('kind.' + s.kind))),
    s.track.length ? band(s.track, { from: d.from, to: d.to, name: s.name, onpick: openVoyage }) : h('p', { class: 'track none' }, t(!s.reports ? 'home.no_reports' : justOne(s, d.year) ? 'ship.one_report' : 'data.empty_year')),
    h('div', { class: 'right num', 'data-label': t('home.eua') }, !s.covered ? none(t('ship.not_covered')) : [h('span', { class: 'big' }, orZero(s.eua)), s.end >= 0.05 && h('div', { class: 'dim sm' }, t('home.end_short', { n: num(s.end, 1) }))]),
    h('div', { class: 'right num', 'data-label': t('home.balance') }, !f.covered ? none(t('ship.not_covered')) : f.ghg == null && !f.total ? none('–') : [h('span', { class: 'big ' + signClass(f.total) }, `${signedOrZero(f.total)} t`), f.ghg != null && h('div', { class: 'dim sm' }, `${num(f.ghg, 4)} g/MJ`)]),
    h('div', { class: 'why', 'data-label': t('ship.cii') }, s.cii.grade ? gradeBox(s.cii.grade) : none(s.track.length ? t('cii.' + s.cii.why) : '–')),
    h('div', { class: 'right' }, fixes > 0 && h('button', { type: 'button', class: 'fix', onclick: () => go('data', { ship: s.id, dataTab: 'checks' }) }, t('home.fix', { n: fixes })), h('div', { class: 'dim sm num' }, s.last == null ? '–' : yearOf(s.last) === d.year ? dayShort(s.last) : day(s.last))))
}

// ---------- one ship ----------
const homeCell = (title, side, ...rest) => h('section', { class: 'cell' }, h('h2', {}, h('span', {}, title), side && h('span', { class: 'num' }, side)), rest)
function homeShip(d) {
  const s = d.ship, notes = [d.uncounted > 0 && t('ship.uncounted', { n: tonnesText(d.uncounted) }), d.before_first && yearOf(d.before_first.at) === d.year && t('ship.before_first', { n: tonnesText(d.before_first.t) })].filter(Boolean)
  const about = [t('kind.' + s.kind), `GT ${comma(s.gt)}`, s.dwt && `DWT ${comma(s.dwt)}`, s.ice && t('ice.' + s.ice), s.imo && `IMO ${s.imo}`].filter(Boolean).join(' · ')
  return h('div', {}, h('div', { class: 'shiphead' }, h('h1', {}, s.name), h('span', { class: 'dim num' }, about), btn(t('common.edit'), () => editShip(s), 'small', { id: 'edit-ship' })),
    d.track.length > 0 && [bandMonths(d), band(d.track, { from: d.from, to: d.to, size: 'lg', name: s.name, onpick: openVoyage }), bandLegend([d.track])],
    notes.map((x) => h('p', { class: 'hint' }, x)), homeUnscoped(d.eu.unscoped),
    !d.reports ? h('div', { class: 'none-yet' }, h('p', {}, t('ship.no_reports')), h('div', { class: 'row' }, btn(t('top.put_one'), () => editReport(null, { ship: s.id }), 'accent'), btn(t('top.put_file'), () => openCsv())))
      : !d.track.length ? h('div', { class: 'none-yet' }, h('p', {}, t(justOne(d, d.year) ? 'ship.one_report' : 'data.empty_year')), h('div', { class: 'row' }, btn(t('top.put_one'), () => editReport(null, { ship: s.id }), 'accent'))) : null,
    h('div', { class: 'cells' }, d.track.length > 0 && [homeEu(d), homeFuelEu(d), homeCii(d), d.uk.uka > 0 && homeUk(d)], homeOffhires(d), homeParties(d)),
    d.checks.length > 0 && h('section', { class: 'cell fixes' }, h('h2', {}, h('span', {}, t('ship.exceptions'))), homeChecks(d.checks, s.id)))
}
const homeEnd = (part) => part.end >= 0.05 ? `${t('home.end')} ${num(part.end, 1)}` : part.end_why === 'early' ? t('end.early') : null
function homeEu(d) {
  if (!d.covered) return homeCell(t('ship.eu'), null, h('p', { class: 'v dim' }, t('ship.not_covered')), h('p', { class: 'hint' }, t('ship.small')), h('p', { class: 'num' }, `${t('voyage.co2e')} ${num(d.eu.co2e, 3)} t`))
  return homeCell(t('ship.eu'), homeEnd(d.eu), h('p', { class: 'v num' }, orZero(d.eu.eua), h('small', {}, `${t('voyage.co2e')} ${num(d.eu.co2e, 3)} t`)), homeCurve(d, 1, d.eu.end, t('ship.chart')))
}
const homeUk = (d) => homeCell(t('ship.uk'), homeEnd(d.uk), h('p', { class: 'v num uk-ink' }, num(d.uk.uka, 3), d.year === 2026 && h('small', {}, t('ship.uk_from'))), homeCurve(d, 2, d.uk.end, t('ship.uk')))
/** What has piled up so far, with the rest of the year dashed. `k`: which number of a point. */
function homeCurve(d, k, end, label) {
  const last = d.points.at(-1)
  if (!last?.[k]) return null
  const top = Math.max(last[k], end ?? 0), x = (at) => (at - d.from) / (d.to - d.from) * 100, y = (v) => 39 - v / top * 37
  const line = d.points.map((p) => `${x(p[0]).toFixed(2)} ${y(p[k]).toFixed(2)}`).join(' L')
  const dot = h('b', { class: 'dot', hidden: true }), tip = h('div', { class: 'tip num', hidden: true })
  const plot = h('div', { class: 'plot', role: 'img', 'aria-label': `${label}. ${t('ship.points', { n: num(last[k], 3) })}` })
  plot.innerHTML = `<svg viewBox="0 0 100 40" preserveAspectRatio="none"><path class="area" d="M${x(d.points[0][0]).toFixed(2)} 39 L${line} L${x(last[0]).toFixed(2)} 39Z"/><path class="line" d="M${line}"/>${end == null ? '' : `<path class="line ahead" d="M${x(last[0]).toFixed(2)} ${y(last[k]).toFixed(2)} L100 ${y(end).toFixed(2)}"/>`}</svg>`
  plot.append(dot, tip)
  plot.addEventListener('pointermove', (e) => {
    const r = plot.getBoundingClientRect(), at = d.from + (e.clientX - r.left) / r.width * (d.to - d.from)
    const p = d.points.reduce((a, b) => Math.abs(b[0] - at) < Math.abs(a[0] - at) ? b : a)
    dot.hidden = tip.hidden = false
    dot.style.cssText = `left:${x(p[0])}%;top:${y(p[k]) / 40 * 100}%`
    tip.textContent = `${dayTime(p[0])}, ${num(p[k], 3)}`
    tip.style.cssText = `left:${x(p[0])}%;translate:-${x(p[0])}% 0`
  })
  plot.addEventListener('pointerleave', () => { dot.hidden = tip.hidden = true })
  return h('div', { class: 'curve' + (k === 2 ? ' uk' : '') }, plot, bandMonths(d))
}
function homeFuelEu(d) {
  const f = d.fueleu
  if (!f.covered) return homeCell(t('ship.fueleu'), null, h('p', { class: 'v dim' }, t('ship.not_covered')), d.ship.gt <= 5000 && h('p', { class: 'hint' }, t('voyage.not_covered')))
  const width = (x) => x / (Math.max(f.ghg ?? 0, f.limit) * 1.06) * 100
  return homeCell(t('ship.fueleu'), f.penalty > 0 && t('ship.penalty', { n: money(f.penalty, 'EUR') }),
    h('p', { class: 'v num ' + signClass(f.total) }, `${signedOrZero(f.total)} t`, h('small', {}, t('ship.total'))),
    f.ghg != null && [h('div', { class: 'gauge', 'aria-hidden': 'true' }, h('i', { style: `width:${width(Math.min(f.ghg, f.limit))}%` }), f.ghg > f.limit && h('i', { class: 'beyond', style: `left:${width(f.limit)}%;width:${width(f.ghg - f.limit)}%` }), h('u', { style: `left:${width(f.limit)}%` })),
      h('p', { class: 'ends num sm' }, h('span', {}, t('ship.actual', { n: num(f.ghg, 4) })), h('span', { class: 'dim' }, t('ship.limit', { n: num(f.limit, 4) })))],
    homeCarry(d), Math.abs(f.by_voyage - f.balance) > 0.0005 && h('p', { class: 'hint num' }, t('ship.voyage_sum', { n: signed(f.by_voyage, 3) })))
}
/** What the person typed about the year but has not saved. Kept out of the elements because the screen is read again by itself. */
let carryDraft = null
function homeCarry(d) {
  const f = d.fueleu, key = `${d.ship.id} ${d.year}`
  if (carryDraft?.key !== key) carryDraft = null
  const now = carryDraft ?? { key, rev: f.rev, carry: inField(f.carry), deficits: inField(f.deficits) }
  const form = h('form', { class: 'carry', novalidate: true, onsubmit: (e) => { e.preventDefault(); save() } })
  const typed = (name) => (e) => { now[name] = e.target.value; carryDraft = now; saver.hidden = false }
  const input = (name) => h('input', { id: 'year-' + name, value: now[name], inputmode: name === 'carry' ? 'text' : 'numeric', class: 'num', oninput: typed(name) })
  const saver = h('button', { type: 'submit', class: 'btn small', id: 'year-save', hidden: !carryDraft }, t('common.save'))
  async function save(force) {
    const carry = readNum(now.carry) ?? 0, deficits = readNum(now.deficits) ?? 1
    const errors = Object.entries({ carry, deficits }).filter(([, x]) => Number.isNaN(x)).map(([field]) => ({ field, key: 'number' }))
    if (errors.length) return showErrors(form, errors)
    saver.disabled = true
    carryDraft = null
    const r = await mutate('year.save', { ship: d.ship.id, year: d.year, carry, deficits, rev: now.rev, ...(force && { force }) }, { said: t('common.saved') })
    saver.disabled = false
    if (r?.ok) return
    carryDraft = now
    if (r?.errors) showErrors(form, r.errors)
    if (r?.conflict) {
      carryDraft.conflict = r.conflict
      reload()
    }
  }
  const c = now.conflict
  form.append(h('div', { class: 'f' }, h('span', { class: 'label' }, t('ship.this_year')), h('p', { class: 'num fixed' }, `${signedOrZero(f.balance)} t`)),
    field(t('ship.carry'), input('carry'), { name: 'carry' }), field(t('ship.deficits'), input('deficits'), { name: 'deficits' }), saver)
  return [c && conflictBar({ conflict: c }, { diff: [[t('ship.carry'), inField(c.carry)], [t('ship.deficits'), inField(c.deficits)]], show: () => { carryDraft = null; reload() }, mine: () => { delete now.conflict; save(true) } }), form, h('p', { class: 'hint' }, t('ship.carry_hint'))]
}
function homeCii(d) {
  const c = d.cii, known = c.value != null
  const place = () => {
    const edges = [0, ...c.bounds, c.bounds[3] * 1.25], i = 'ABCDE'.indexOf(c.grade)
    return (i + Math.min((c.value - edges[i]) / (edges[i + 1] - edges[i]), 1)) * 20
  }
  return homeCell(t('ship.cii'), known && t('ship.before_corrections'),
    h('p', { class: 'v num' + (known ? '' : ' dim') }, known ? num(c.value, 4) : '–', c.required != null && h('small', {}, t('ship.required', { n: num(c.required, 4) }))),
    c.grade ? h('div', { class: 'scale num' }, h('u', { style: `left:${place()}%` }), [...'ABCDE'].map((g) => h('span', { class: 'grade g' + g, 'data-off': g !== c.grade, 'aria-current': g === c.grade ? 'true' : null }, g)), c.bounds.map((b, i) => h('small', { style: `left:${(i + 1) * 20}%` }, num(b, 4))))
      : [h('p', {}, t('cii.' + c.why)), c.why === 'too_small' && h('p', { class: 'hint' }, t('ship.small')), c.why === 'need_dwt' && btn(t('ship.edit'), () => editShip(d.ship), 'small')])
}
const homeLine = (id, title, text, what, edit, remove) => h('li', { 'data-id': id }, h('div', {}, h('b', {}, title), h('span', { class: 'dim num' }, text)), icoBtn('edit', `${t('common.edit')}: ${what}`, edit), icoBtn('x', `${t('common.delete')}: ${what}`, remove))
const homeRemove = (method, id) => async () => tellGone(await mutate(method, { id }, { said: t('common.deleted') }))
const offhireLine = (o) => homeLine(o.id, t('reason.' + o.reason), [`${dayTime(o.start)} – ${dayTime(o.stop)}`, yearOf(o.start) !== U.year && yearOf(o.start), o.used?.length ? fuelsText(o.used) + ' t' : t('paper.off_time'), o.note].filter(Boolean).join(' · '), t('reason.' + o.reason), () => editOffhire(o, { ship: o.ship }), homeRemove('offhire.delete', o.id))
function homeOffhires(d) {
  const list = d.offhires.toSorted((a, b) => b.start - a.start)
  return homeCell(t('ship.offhires'), btn(t('common.add'), () => editOffhire(null, { ship: d.ship.id }), 'small', { id: 'new-offhire', 'aria-label': t('offhire.new') }), list.length ? h('ul', { class: 'lines' }, list.map(offhireLine)) : h('p', { class: 'dim' }, t('ship.no_offhires')))
}
function homeParties(d) {
  const text = (p) => [pctText(p.share), ['eu', 'uk', 'fueleu'].filter((k) => p[k]).map((k) => t('party.' + k)).join(', '), `${day(p.start)} – ${p.stop == null ? t('party.ongoing') : day(p.stop)}`].join(' · ')
  return homeCell(t('ship.parties'), btn(t('common.add'), () => editParty(null, { ship: d.ship.id }), 'small', { id: 'new-party', 'aria-label': t('party.new') }),
    d.parties.length ? h('ul', { class: 'lines' }, d.parties.map((p) => homeLine(p.id, p.name, text(p), p.name, () => editParty(p, { ship: p.ship }), homeRemove('party.delete', p.id)))) : h('p', { class: 'dim' }, t('ship.no_parties')))
}
const homeChecks = (list, ship) => h('ul', { class: 'lines' }, list.map((c) => h('li', { 'data-id': c.key }, h('span', { class: 'mark ' + (c.block ? 'stop' : 'ask') }, t(c.block ? 'check.block' : 'check.confirm')),
  h('div', {}, h('b', {}, checkText(c)), h('span', { class: 'dim num' }, dayTime(c.at))), btn(t('common.edit'), () => editReport(c.report, { ship, field: c.fix?.field }), 'small'))))

// ---------- the panes ----------
/** A pane that edits one row. `nums`: the names typed as numbers. `shows`: [[label, row => text]] for what changed meanwhile. */
function editPane({ id, title, row, nums = [], method, arg, fields, tidy = (x) => x, shows, remove, done, gone }) {
  const toDraft = (x) => ({ ...structuredClone(x), ...Object.fromEntries(nums.map((k) => [k, inField(x[k])])) })
  let d = toDraft(row), was = JSON.stringify(d), answer = null, busy = false
  const read = () => {
    const { out, back } = withoutEmpty({ ...d, ...Object.fromEntries(nums.map((k) => [k, readNum(d[k])])) }, d.used ? ['used'] : [])
    return { value: tidy(out), back }
  }
  async function save(force = false) {
    if (busy) return
    const { value, back } = read()
    const wrong = [...nums.filter((k) => Number.isNaN(value[k])), ...(d.used ?? []).flatMap((u, i) => Number.isNaN(u.t) ? [`used.${i}.t`] : [])].map((field) => ({ field, key: 'number' }))
    if (wrong.length) return showErrors(byId('pane'), wrong)
    busy = true
    const r = await mutate(method, { [arg]: value, ...(force && { force }) }, { said: t('common.saved') })
    busy = false
    if (!r) return
    if (r.ok) { side.close(); return done?.(r) }
    if (SIDE !== side) return
    if (r.errors) return showErrors(byId('pane'), r.errors.map((e) => ({ ...e, field: back(e.field) })))
    answer = r
    side.draw()
    byId('pane').querySelector('.err button')?.focus()
  }
  const bar = () => conflictBar(answer, {
    diff: answer.conflict ? shows.map(([label, text]) => [label, text(answer.conflict), text(read().value)]).filter(([, now, mine]) => now !== mine) : [],
    show: () => { d = toDraft(answer.conflict); was = JSON.stringify(d); answer = null; side.draw() },
    mine: () => save(true),
    add: () => { delete d.id; delete d.rev; answer = null; side.draw(); save() },
  })
  const side = openSide({ id, title, dirty: () => JSON.stringify(d) !== was, gone: row.id && gone, stay: () => { answer = { gone: true }; side.draw() },
    body: () => h('form', { id: 'pane', novalidate: true, onsubmit: (e) => { e.preventDefault(); save() } }, answer && bar(), fields(paneFields(d))),
    foot: () => [row.id && remove && btn(remove[0], () => remove[1](side), 'quiet danger'), h('span', { class: 'gap' }), btn(t('common.close'), () => closeSide()), btn(t('common.save'), null, 'accent', { id: 'save', type: 'submit', form: 'pane' })] })
}
/** Fields that write straight into the draft, so nothing is redrawn while the person types. */
function paneFields(d) {
  const keep = (name) => (e) => { d[name] = e.target.value }
  return { d,
    text: (name, label, { hint, ...extra } = {}) => field(label, h('input', { value: d[name] ?? '', autocomplete: 'off', oninput: keep(name), ...extra }), { name, hint }),
    pick: (name, label, options, hint) => field(label, select(d[name], options, (v) => { d[name] = v }), { name, hint }),
    tick: (name, label) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', name, checked: d[name], onchange: (e) => { d[name] = e.target.checked } }), label),
    when(name, label, hint) {
      const at = d[name] == null ? { date: '', time: '' } : toParts(d[name])
      const set = () => { d[name] = date.value ? fromParts(date.value, clockIn.value) : null }
      const date = h('input', { type: 'date', value: at.date, max: '9999-12-31', oninput: set }), clockIn = h('input', { type: 'time', value: at.time, 'aria-label': `${label}, ${t('report.clock')}`, oninput: set })
      const f = field(label, date, { name, hint }), box = h('div', { class: 'when' })
      date.replaceWith(box)
      box.append(date, clockIn)
      return f
    },
  }
}
const SHIP_KINDS = ['bulk', 'gas', 'tanker', 'container', 'general', 'reefer', 'combination', 'lng', 'vehicle', 'roro_cargo', 'roro_pax', 'hsc', 'cruise', 'other']
function editShip(ship) {
  const kinds = SHIP_KINDS.map((k) => [k, t('kind.' + k)]), ice = ['', 'IC', 'IB', 'IA', 'IAS'].map((k) => [k, t('ice.' + (k || 'none'))]), engines = ['', 'otto_ms', 'otto_ss', 'diesel_ss', 'lbsi'].map((k) => [k, t('engine.' + (k || 'none'))])
  const named = (options) => (k) => options.find(([v]) => v === (k ?? ''))?.[1] ?? '–'
  const plain = (x) => x == null || x === '' ? '–' : String(x)
  async function remove(side) {
    try {
      const { reports } = await call('ship.count', { id: ship.id })
      if (!(await confirmAsk(t('ship.delete_ask', { name: ship.name }), t('ship.delete_body', { n: reports }), t('common.delete'), true))) return
    } catch (e) { return sayError(e) }
    const r = await mutate('ship.delete', { id: ship.id }, { said: t('common.deleted') })
    if (r?.ok || r?.gone) side.close()
    tellGone(r)
  }
  editPane({ id: 'ship', title: t(ship ? 'ship.edit' : 'ship.new'), method: 'ship.save', arg: 'ship', nums: ['gt', 'dwt'],
    row: ship ?? { name: '', imo: null, kind: '', gt: null, dwt: null, ice: '', lng_main: '', lng_aux: '' },
    tidy: (x) => ({ ...x, name: x.name.trim(), imo: x.imo?.trim() || null }),
    shows: [['name', plain], ['imo', plain], ['kind', named(kinds)], ['gt', plain], ['dwt', plain], ['ice', named(ice)], ['lng_main', named(engines)], ['lng_aux', named(engines)]].map(([k, text]) => [t('ship.' + k), (x) => text(x[k])]),
    fields: (f) => [f.text('name', t('ship.name'), { maxlength: 60 }), f.pick('kind', t('ship.kind'), ship ? kinds : [['', ''], ...kinds]),
      h('div', { class: 'two' }, f.text('gt', t('ship.gt'), { inputmode: 'numeric', class: 'num' }), f.text('dwt', t('ship.dwt'), { inputmode: 'numeric', class: 'num' })),
      h('div', { class: 'two' }, f.text('imo', `${t('ship.imo')} (${t('common.optional')})`, { inputmode: 'numeric', maxlength: 12 }), f.pick('ice', t('ship.ice'), ice)),
      h('div', { class: 'two' }, f.pick('lng_main', t('ship.lng_main'), engines), f.pick('lng_aux', t('ship.lng_aux'), engines)), h('p', { class: 'hint' }, t('ship.lng_hint'))],
    gone: ship && (() => !S.ships.some((s) => s.id === ship.id)), remove: ship && [t('ship.delete'), remove],
    done: (r) => { if (!ship && r.id) go('home', { ship: r.id }) } })
}
const paneDelete = (method, id) => async (side) => { const r = await mutate(method, { id }, { said: t('common.deleted') }); if (r?.ok || r?.gone) side.close(); tellGone(r) }
/** Whether a ship no longer has the row with this id in one of its lists. */
const notInShip = (list, x) => async () => !S.ships.some((s) => s.id === x.ship) || !(await call('ship', { ship: x.ship, year: U.year }))[list].some((o) => o.id === x.id)
const paneShip = (id) => h('p', { class: 'pane-ship' }, S.ships.find((s) => s.id === id)?.name)
const whenText = (x) => x == null ? '–' : `${day(x)} ${clock(x)}`
function editOffhire(o, { ship, start = null, stop = null } = {}) {
  const reasons = ['offhire', 'drydock', 'emergency', 'other'].map((k) => [k, t('reason.' + k)])
  editPane({ id: 'offhire', title: t(o ? 'offhire.edit' : 'offhire.new'), method: 'offhire.save', arg: 'offhire',
    row: o ? { ...o, used: o.used ?? [] } : { ship, start, stop, reason: 'offhire', used: [], note: '' },
    tidy: (x) => ({ ...x, used: x.used?.length ? x.used : null }),
    shows: [[t('offhire.start'), (x) => whenText(x.start)], [t('offhire.stop'), (x) => whenText(x.stop)], [t('offhire.reason'), (x) => t('reason.' + x.reason)], [t('offhire.used'), (x) => fuelsText(x.used) || '–'], [t('offhire.note'), (x) => x.note || '–']],
    fields: (f) => [paneShip(o?.ship ?? ship), f.when('start', t('offhire.start')), f.when('stop', t('offhire.stop')), f.pick('reason', t('offhire.reason'), reasons),
      h('div', { class: 'f', 'data-field': 'used' }, h('p', { class: 'label' }, t('offhire.used')), fuelRows(f.d.used, (list) => { f.d.used = list }, { machine: true, name: 'used' }), h('p', { class: 'hint' }, t('offhire.used_hint'))),
      f.text('note', t('offhire.note'), { maxlength: 300 }), h('p', { class: 'hint' }, t('offhire.hint'))],
    gone: o && notInShip('offhires', o), remove: o && [t('common.delete'), paneDelete('offhire.delete', o.id)] })
}
function editParty(p, { ship } = {}) {
  const settles = ['eu', 'uk', 'fueleu']
  editPane({ id: 'party', title: t(p ? 'party.edit' : 'party.new'), method: 'party.save', arg: 'party', nums: ['share'],
    row: p ?? { ship, name: '', start: yearStart(U.year), stop: null, share: 100, eu: true, uk: true, fueleu: false },
    tidy: (x) => ({ ...x, name: x.name.trim() }),
    shows: [[t('party.name'), (x) => x.name], [t('party.start'), (x) => whenText(x.start)], [t('party.stop'), (x) => x.stop == null ? t('party.ongoing') : whenText(x.stop)], [t('party.share'), (x) => String(x.share)], [t('party.settle'), (x) => settles.filter((k) => x[k]).map((k) => t('party.' + k)).join(', ')]],
    fields: (f) => [paneShip(p?.ship ?? ship), f.text('name', t('party.name'), { maxlength: 60 }), f.when('start', t('party.start')), f.when('stop', t('party.stop'), t('party.stop_hint')), f.text('share', t('party.share'), { inputmode: 'decimal', class: 'num' }),
      h('fieldset', { class: 'f', name: 'settle', 'data-field': 'settle' }, h('legend', { class: 'label' }, t('party.settle')), settles.map((k) => f.tick(k, t('party.' + k))))],
    gone: p && notInShip('parties', p), remove: p && [t('common.delete'), paneDelete('party.delete', p.id)] })
}

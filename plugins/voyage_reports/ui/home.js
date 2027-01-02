// The first screen: the ships on the left, the chosen one with its passage and its reports on the right.
const HOME = {
  KINDS: ['dep', 'noon', 'arr'],
  ship: null, page: null, list: null,
  /** The ship of the place '': the one the person began with, so that the app's way back leads to it. */
  root: null,
  /** `null`: the usual period. '' has no end on that side. */
  from: null, to: null, kinds: new Set(['dep', 'noon', 'arr']), q: '',
  chosen: new Set(), last: null, flash: new Set(), seen: null, fuel: 0, back: null, top: 0,
}
const STATUS_ICON = { draft: 'pen', sent: 'ok', changed: 'redo', got: 'inbox' }

function monthBefore(day) {
  const [y, m, d] = day.split('-').map(Number)
  const last = new Date(Date.UTC(y, m - 1, 0)).getUTCDate()
  return new Date(Date.UTC(y, m - 2, Math.min(d, last))).toISOString().slice(0, 10)
}
const usualFrom = () => monthBefore(NOW.state.today)
/** The end is left open while the person has not set one: a ship can be a day ahead of this computer. */
const conditions = () => ({ from: HOME.from ?? usualFrom(), to: HOME.to ?? '', kinds: HOME.kinds.size === 3 ? [] : [...HOME.kinds], q: HOME.q.trim() })
/** Reads at least `want` reports, and once more when the person has changed the conditions meanwhile. */
async function readList(ship, want = 0) {
  for (;;) {
    const by = conditions()
    const out = { ship, by: JSON.stringify(by), rows: [], voyages: {}, more: false }
    do {
      const got = await call('list', { ship, ...by, offset: out.rows.length })
      out.rows.push(...got.rows)
      Object.assign(out.voyages, got.voyages)
      out.more = got.more && got.rows.length > 0
    } while (out.more && out.rows.length < want)
    if (out.by === JSON.stringify(conditions())) return out
  }
}
function takeList(list) {
  const before = HOME.list
  if (before?.ship === list.ship && before.by === list.by && !before.more) {
    const had = new Set(before.rows.map((r) => r.id))
    for (const r of list.rows) if (!had.has(r.id)) HOME.flash.add(r.id)
  }
  HOME.list = list
  const now = new Set(list.rows.map((r) => r.id))
  for (const id of HOME.chosen) if (!now.has(id)) HOME.chosen.delete(id)
}
/** The conditions have changed: only the list is drawn again. */
async function findAgain(want = 0) {
  const { ship } = HOME
  drawFind()
  try {
    const list = await readList(ship, want)
    if (HOME.ship !== ship || NOW.name !== 'home' || !byId('list')) return
    takeList(list)
    drawAround(drawList)
  } catch (e) { sayError(e) }
}
/** Shows these reports of a ship and lets them light up, whatever the conditions were. */
function showReports(ship, ids, days) {
  if (HOME.ship !== ship) forgetShip(ship)
  Object.assign(HOME, { q: '', kinds: new Set(HOME.KINDS), to: HOME.to && null })
  const first = days.filter(Boolean).sort()[0]
  if (first && first < (HOME.from ?? usualFrom())) HOME.from = first
  HOME.flash = new Set(ids)
  return go(`ship/${ship}`)
}
function forgetShip(ship) {
  Object.assign(HOME, { ship, page: null, list: null, q: '', last: null, seen: null, fuel: 0, back: null, top: 0 })
  HOME.chosen.clear()
}

SCREENS.home = {
  async load(args) {
    if (args.ship == null || !NOW.state) NOW.state = await call('state')
    const { ships, seen } = NOW.state
    const there = (id) => ships.some((s) => s.id === id)
    const ship = args.ship ?? [HOME.root, seen, ships[0]?.id].find(there)
    if (ship == null) return null
    HOME.root ??= ship
    const same = HOME.ship === ship && HOME.list
    if (HOME.ship !== ship) forgetShip(ship)
    const [page, list] = await Promise.all([call('ship.page', { ship }), readList(ship, same ? HOME.list.rows.length : 0)])
    if (seen !== ship) call('look', { ship }).catch(console.error)
    return { page, list }
  },
  draw(data) {
    if (!data) return homeEmpty()
    HOME.page = data.page
    takeList(data.list)
    // What needs its place on the screen comes when it is there.
    queueMicrotask(afterHome)
    return h('div', { class: 'app' }, fleet(), h('div', { class: 'page', id: 'page' }, slimBar(), NOW.state.sample && sampled(), shipTop(), data.page.strip && strip(data.page.strip),
      data.page.reports
        ? [h('div', { class: 'find', id: 'find' }, findRow()), h('div', { id: 'list' }, listTable()), h('div', { id: 'bulk' }, bulkBar())]
        : h('div', { class: 'none' }, seaPicture(), h('p', {}, t(data.page.ship.own ? 'home.first' : 'home.first_got')))))
  },
  leave() { HOME.top = byId('page')?.scrollTop ?? 0 },
  keys(e) {
    if (e.key === 'Escape' && HOME.chosen.size) { HOME.chosen.clear(); drawAround(drawList) }
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!step || !document.activeElement?.matches('#list .kind')) return
    const all = [...byId('list').querySelectorAll('.kind')]
    e.preventDefault()
    all[all.indexOf(document.activeElement) + step]?.focus()
  },
  files(m) { go('inbox').then(() => takeInboxFile(m.items)) },
}
function afterHome() {
  HOME.flash.clear()
  if (!byId('page')) return
  fitStrip()
  if (HOME.top) { byId('page').scrollTop = HOME.top; HOME.top = 0 }
  if (HOME.back != null) { byId('list')?.querySelector(`[data-id="${HOME.back}"] .kind`)?.focus({ preventScroll: true }); HOME.back = null }
}
let shownFuels = 0
let shownNumber = true
addEventListener('resize', () => {
  if (NOW.name !== 'home' || !byId('page')) return
  fitStrip()
  if (byId('list') && (fuelRoom() !== shownFuels || numbered() !== shownNumber)) drawAround(drawList)
})

// ---------- the ships ----------
function shipLine({ at, port, to_go }) {
  if (at === 'none') return t('home.no_report')
  if (at === 'port') return port ? t('home.in_port', { port }) : t('opt.port')
  if (at === 'transit') return port && to_go ? t('home.transit', { port, n: num(to_go) }) : t('opt.transit')
  return port ? (to_go ? t('home.at_sea', { port, n: num(to_go) }) : t('home.at_sea_to', { port })) : t('home.at_sea_only')
}
const shipGroups = () => [['own', NOW.state.ships.filter((s) => s.own)], ['others', NOW.state.ships.filter((s) => !s.own)]].filter(([, all]) => all.length)
const sideActs = () => [
  [t('home.add_ship'), openShipNew, 'plus', 'add-ship'], [t('home.receive'), () => go('inbox'), 'inbox', 'receive'],
  [t('home.trash'), () => go('trash'), 'trash', 'trash'], [t('home.templates'), () => go('templates'), 'text', 'templates'],
]
const sideBtn = ([text, act, icon, id]) => btn(text, act, { icon, id, cls: 'bare' })
// Only what leads to another place is in a `nav`: adding a ship opens a dialog.
const fleet = () => h('aside', { class: 'fleet', id: 'fleet' },
  h('nav', { class: 'ships', 'aria-label': t('home.ship') }, shipGroups().map(([key, all]) => [h('h2', {}, t(`home.${key}`)), all.map((s) =>
    h('button', { class: 'ship', type: 'button', 'data-id': s.id, 'aria-current': s.id === HOME.ship, title: `${s.name}\n${shipLine(s)}`, onclick: () => { if (s.id !== HOME.ship) go(`ship/${s.id}`) } },
      h('b', {}, s.name), s.noon === 'missing' ? h('span', { class: 'late' }, t('home.no_noon')) : h('span'), h('small', {}, shipLine(s))))])),
  h('div', { class: 'foot' }, sideBtn(sideActs()[0]), h('nav', { 'aria-label': t('c.menu') }, sideActs().slice(1).map(sideBtn))))
/** The same in a window too narrow for a list beside it. */
const slimBar = () => h('div', { class: 'slim' },
  h('select', { class: 'f', id: 'ship-pick', 'aria-label': t('home.ship'), onchange: (e) => go(`ship/${e.target.value}`) }, shipGroups().map(([key, all]) => h('optgroup', { label: t(`home.${key}`) }, all.map((s) => h('option', { value: s.id, selected: s.id === HOME.ship }, s.name))))),
  icoBtn('cog', t('home.settings', { ship: HOME.page.ship.name }), () => go(`ship/${HOME.ship}/settings`)),
  icoBtn('more', t('c.menu'), (e) => openMenu(e.currentTarget, sideActs().map((x) => x.slice(0, 3))), { id: 'side-menu' }))

// ---------- one ship ----------
const sampled = () => h('div', { class: 'sampled' }, t('home.sample_on'), btn(t('home.sample_clear'), clearSample, { cls: 'bare', id: 'sample-clear' }))
async function clearSample() {
  try {
    const { n } = await call('sample.own')
    if (!await confirmAsk(t('home.sample_clear'), n ? t('home.sample_clear_own', { n }) : t('home.sample_on'), t('home.sample_clear'), true)) return
    await call('sample.clear')
    HOME.root = null
    go('')
  } catch (e) { sayError(e) }
}
function shipTop() {
  const { ship, big, noon_id, next_port, eta } = HOME.page
  const write = (kind) => go(kind === 'noon' && noon_id ? `ship/${ship.id}/report/${noon_id}` : `ship/${ship.id}/report/new-${kind}`)
  const main = big === 'noon' ? t('home.today_noon') : t(`report_of.${big}`)
  const row = NOW.state.ships.find((s) => s.id === ship.id)
  return h('div', { class: 'top' },
    h('div', { class: 'who' }, h('h1', {}, h('span', { title: ship.name }, ship.name), icoBtn('cog', t('home.settings', { ship: ship.name }), () => go(`ship/${ship.id}/settings`), { id: 'ship-settings' })),
      h('p', {}, next_port ? bold('home.next', { port: next_port }, 'port') : row && shipLine(row), next_port && eta && [' · ', bold('home.eta', { when: whenLong(eta) }, 'when')])),
    ship.own
      ? [btn(main, () => write(big), { icon: big, cls: 'main', id: big }), ['noon', 'arr', 'dep'].filter((k) => k !== big).map((k) => btn(t(`kind.${k}`), () => write(k), { icon: k, id: k, 'aria-label': t(`report_of.${k}`) }))]
      : btn(t('home.receive'), () => go('inbox'), { icon: 'inbox', cls: 'main' }))
}

// ---------- the passage ----------
const WAVES = '<svg preserveAspectRatio="none" viewBox="0 0 800 72" aria-hidden="true"><g fill="none" stroke="var(--sea-line)" stroke-opacity=".35"><path d="M0 60q100-14 200 0t200 0 200 0 200 0"/><path d="M0 16q100-10 200 0t200 0 200 0 200 0"/></g></svg>'
const dayShort = (day) => day.slice(5)
function strip({ ports, ticks, done }) {
  const at = (pos) => `${5 + pos * .9}%`
  const open = (id) => () => openReport(id)
  const before = HOME.seen
  HOME.seen = new Set(ticks.map((x) => x.day))
  const box = h('section', { class: 'strip' + (ticks.length > 20 ? ' dense' : ''), id: 'strip', 'aria-label': t('home.strip') },
    h('i', { class: 'leg', style: `left:5%;width:${done * .9}%` }), h('i', { class: 'leg rest', style: `left:${at(done)};width:${(100 - done) * .9}%` }),
    ticks.map(({ report, pos, day, dist, state }) => {
      const missing = state !== 'done'
      const today = state === 'today'
      const text = missing ? (today ? t('home.today') : t('home.missing_day', { date: dayShort(day) })) : `${t('report_of.noon')} ${dayShort(day)}${dist ? `, ${num(dist)} ${t('unit.nm')}` : ''}`
      const press = report ? open(report) : today && HOME.page.ship.own ? () => go(`ship/${HOME.ship}/report/new-noon`) : null
      const props = { class: 'tick' + (missing ? ' miss' : '') + (before && !before.has(day) ? ' fresh' : ''), style: `left:${at(pos)}`, title: text, 'aria-label': text }
      return [press ? h('button', { type: 'button', onclick: press, ...props }) : h('span', { role: 'img', ...props }),
        dist && h('span', { class: 'lab', 'aria-hidden': 'true', style: `left:${at(pos)}` }, num(dist)),
        h('span', { class: 'sub' + (missing ? ' miss' : ''), 'aria-hidden': 'true', style: `left:${at(pos)}` }, today ? t('home.today') : dayShort(day))]
    }),
    ports.map(({ report, name, pos, when, done: there }, i) => {
      const end = i === 0 ? ' first' : i === ports.length - 1 && pos > 50 ? ' last' : ''
      const left = end === ' first' ? '2.5%' : end ? '97.5%' : at(pos)
      const props = { class: 'port' + (there ? '' : ' to'), style: `left:${at(pos)}`, title: `${name} ${whenShort(when)}`, 'aria-label': `${name} ${whenShort(when)}` }
      return [report ? h('button', { type: 'button', onclick: open(report), ...props }) : h('span', { role: 'img', ...props }),
        h('span', { class: `lab big${end}`, 'aria-hidden': 'true', style: `left:${left}` }, name),
        when && h('span', { class: `sub big${end}`, 'aria-hidden': 'true', style: `left:${left}` }, dayShort(when.day))]
    }))
  box.insertAdjacentHTML('afterbegin', WAVES)
  return box
}
/** Leaves out texts that would touch: the ports and the days without a report stay, of the others every second, third … one. */
function fitStrip() {
  const box = byId('strip')
  if (!box) return
  const GAP = 6
  for (const line of ['.lab', '.sub']) {
    const all = [...box.querySelectorAll(line)].map((el) => { el.classList.remove('off'); const r = el.getBoundingClientRect(); return { el, from: r.left - GAP / 2, to: r.right + GAP / 2 } })
    const touch = (a, b) => a.from < b.to && b.from < a.to
    const kept = []
    const keep = (x) => { if (kept.some((k) => touch(k, x))) x.el.classList.add('off'); else kept.push(x) }
    const [big, miss, rest] = [(x) => x.el.matches('.big'), (x) => x.el.matches('.miss'), (x) => !x.el.matches('.big, .miss')].map((is) => all.filter(is))
    // The day that is missing now, both ends of the passage, then the ports between them.
    miss.reverse()
    if (miss[0]) keep(miss.shift())
    for (const x of [big[0], big.at(-1), ...big.slice(1, -1)].filter((x, i, list) => x && list.indexOf(x) === i)) keep(x)
    miss.forEach(keep)
    let every = 1
    const row = rest.reverse()
    while (every < row.length && row.some((x, i) => i >= every && i % every === 0 && touch(x, row[i - every]))) every++
    row.forEach((x, i) => { if (i % every) x.el.classList.add('off'); else keep(x) })
  }
}

// ---------- find ----------
function toggleKind(kind) {
  if (!HOME.kinds.delete(kind)) HOME.kinds.add(kind)
  // With none of them there would be nothing to find.
  if (!HOME.kinds.size) HOME.KINDS.forEach((k) => HOME.kinds.add(k))
  findAgain()
}
function showAll() {
  Object.assign(HOME, { from: '', to: '', q: '', kinds: new Set(HOME.KINDS) })
  if (byId('find-text')) byId('find-text').value = ''
  findAgain()
}
let typing
const periodText = () => {
  const { from } = conditions()
  const to = HOME.to ?? NOW.state.today
  // Dates of another year say which one.
  const short = (day) => day.slice(0, 4) === NOW.state.today.slice(0, 4) ? dayShort(day) : day
  return `${from ? short(from) : t('home.from')} ~ ${to ? short(to) : t('home.to')}`
}
const everything = () => { const { from, kinds, q } = conditions(); return HOME.to === '' && !from && !kinds.length && !q }
function findRow() {
  const { unsent, past, ship } = HOME.page
  return [
    h('button', { class: 'f', id: 'period', type: 'button', 'aria-haspopup': 'dialog', 'aria-label': `${t('home.from')}, ${t('home.to')}: ${periodText()}`, onclick: (e) => openPeriod(e.currentTarget) }, periodText()),
    h('div', { class: 'seg', role: 'group', 'aria-label': t('home.kinds') }, HOME.KINDS.map((k) => h('button', { type: 'button', 'aria-pressed': HOME.kinds.has(k), onclick: () => toggleKind(k) }, svg(k, 14), t(`kind.${k}`)))),
    h('input', { class: 'f q', id: 'find-text', type: 'search', placeholder: t('home.find'), 'aria-label': t('home.find'), value: HOME.q, maxlength: 60, oninput: (e) => { HOME.q = e.target.value; clearTimeout(typing); typing = setTimeout(findAgain, 200) } }),
    btn(t('home.show_all'), showAll, { cls: 'bare', id: 'show-all', hidden: everything() }),
    h('span', { class: 'gap' }),
    ship.own && unsent > 0 && btn(t('home.send_unsent', { n: unsent }), () => openSend({ ids: [], ship: ship.id, kind: null }), { icon: 'send', id: 'unsent' }),
    ship.own && !unsent && past && btn(t('home.past'), () => openSend({ ship: ship.id, past: true }), { icon: 'send', id: 'unsent' }),
  ].filter(Boolean)
}
function openPeriod(anchor) {
  const day = (key, value) => h('div', { class: 'fld' }, h('label', { for: `find-${key}` }, t(`home.${key}`)), h('input', { class: 'f', type: 'date', id: `find-${key}`, value, max: '9999-12-31', onchange: (e) => {
    HOME[key] = e.target.value
    // Turned round, the other end moves along.
    const { from, to } = { from: HOME.from ?? usualFrom(), to: HOME.to }
    if (from && to && from > to) { const other = key === 'from' ? 'to' : 'from'; HOME[other] = HOME[key]; byId(`find-${other}`).value = HOME[key] }
    findAgain()
  } }))
  openPop(anchor, [day('from', conditions().from), day('to', HOME.to ?? NOW.state.today)], { cls: 'when', role: 'dialog', 'aria-label': periodText() })
  byId('find-from').focus()
}
function drawFind() {
  if (!byId('find')) return
  // A field that is drawn anew would break off a Korean or Japanese character on its way.
  if (TYPED.composing) byId('show-all').hidden = everything()
  else drawAround(() => put('find', findRow()))
}

// ---------- the reports ----------
const openReport = (id) => { HOME.back = id; return go(`ship/${HOME.ship}/report/${id}`) }
/** Where the window is too narrow for the number, it is in the title of the row and in the report. */
const numbered = () => innerWidth > 1000
const fuelRoom = () => { const w = innerWidth - 280; return w >= 1080 ? 4 : w >= 940 ? 3 : 2 }
function drawList() { put('list', listTable()); put('bulk', bulkBar()); HOME.flash.clear() }
function placeText({ kind, place, lat, lon }) {
  const at = [lat, lon].filter(Boolean).join(' ')
  const where = kind === 'noon' && place !== 'sea' && place ? t(`opt.${place}`) : ''
  return [where, at].filter(Boolean).join(' · ') || t('c.none')
}
/** A narrow list has no room for both; the title has them. */
const placeShort = (all) => innerWidth > 1200 ? all : all.split(' · ')[0]
function listTable() {
  const { list, page } = HOME
  if (!list.rows.length) return h('div', { class: 'none' }, h('p', {}, t('home.not_found')), btn(t('home.show_all'), showAll))
  const fuels = [...new Set([...page.ship.fuels, ...list.rows.flatMap((r) => Object.keys(r.rob))])]
  shownFuels = fuelRoom()
  shownNumber = numbered()
  if (HOME.fuel >= fuels.length) HOME.fuel = 0
  const shown = fuels.length > shownFuels ? fuels.slice(HOME.fuel, HOME.fuel + shownFuels) : fuels
  const others = fuels.filter((f) => !shown.includes(f))
  const cols = 6 + (numbered() ? 1 : 0) + shown.length
  const all = list.rows.every((r) => HOME.chosen.has(r.id))
  const some = list.rows.some((r) => HOME.chosen.has(r.id))
  const every = h('input', { type: 'checkbox', checked: all, 'aria-label': t('c.all'), onchange: () => { if (all) HOME.chosen.clear(); else list.rows.forEach((r) => HOME.chosen.add(r.id)); drawAround(drawList) } })
  every.indeterminate = some && !all
  // Names of kinds and states are longer outside the languages written in blocks.
  const wordy = !['ko', 'ja', 'zh-Hans'].includes(lang)
  // The position has to fit beside the number of the report.
  const tight = wordy && numbered() && innerWidth <= 1200
  const col = (w) => h('col', { style: w ? `width:${w}px` : null })
  const next = () => { HOME.fuel = HOME.fuel + shownFuels >= fuels.length ? 0 : HOME.fuel + shownFuels; drawAround(drawList) }
  const heads = new Set()
  let voyage
  return [h('table', { class: 'list' },
    h('colgroup', {}, col(tight ? 28 : 30), col(wordy ? 106 : 68), col(114), col(0), shown.map(() => col(innerWidth > 1200 ? 100 : tight ? 64 : wordy ? 66 : numbered() ? 78 : 72)), col(tight ? 102 : wordy ? 106 : 84), numbered() && col(102), col(34)),
    h('thead', {}, h('tr', {}, h('th', { class: 'pick' }, every), h('th', {}, t('home.col_kind')), h('th', {}, t('home.col_time')), h('th', {}, t('home.col_place')),
      shown.map((f, i) => h('th', { class: 'n', title: `${f} ${t('fuel.rob')} (${t('unit.t')})` }, h('span', { class: 'fuel-name' }, h('span', {}, f),
        others.length > 0 && i === shown.length - 1 && h('button', { class: 'others', type: 'button', id: 'other-fuels', title: others.join(', '), 'aria-label': `${t('fuel.rob')}: ${others.join(', ')}`, onclick: next }, `+${others.length}`)))),
      h('th', {}, t('home.col_status')), numbered() && h('th', {}, t('home.col_number')), h('th', {}, h('span', { class: 'away' }, t('c.menu'))))),
    h('tbody', {}, list.rows.map((r) => {
      const key = r.voyage ?? `no ${r.voyage_no}`
      const head = key !== voyage && voyageHead(r, cols, heads)
      voyage = key
      return [head, reportRow(r, shown, fuels)]
    }))),
  list.more && h('div', { class: 'more' }, btn(t('c.more'), async (e) => { e.currentTarget.disabled = true; await findAgain(list.rows.length + 1) }, { id: 'more' }))].filter(Boolean)
}
function voyageHead(r, cols, heads) {
  const v = HOME.list.voyages[r.voyage]
  const line = v && (v.from || v.to) && t(v.dist ? 'home.voyage_line' : 'home.voyage_line_no', { from: v.from || t('c.none'), to: v.to || t('c.none'), n: num(v.dist) })
  const id = r.voyage != null && !heads.has(r.voyage) ? `voyage-${r.voyage}` : null
  heads.add(r.voyage)
  return h('tr', { class: 'voy' }, h('td', { colspan: cols }, h('div', { class: 'voyrow' }, h('b', {}, r.voyage_no ? t('home.voyage', { no: r.voyage_no }) : t('home.no_voyage')), h('span', { title: line || null }, line || ''),
    r.voyage != null && r.voyage_no && btn(t('home.abstract'), () => go(`ship/${HOME.ship}/voyage/${r.voyage}`), { id, 'aria-label': `${t('home.voyage', { no: r.voyage_no })} ${t('home.abstract')}` }))))
}
function pick(id, on, range) {
  const ids = HOME.list.rows.map((r) => r.id)
  const [a, b] = [ids.indexOf(HOME.last), ids.indexOf(id)]
  const group = range && a >= 0 ? ids.slice(Math.min(a, b), Math.max(a, b) + 1) : [id]
  for (const x of group) if (on) HOME.chosen.add(x); else HOME.chosen.delete(x)
  HOME.last = id
  drawAround(drawList)
}
/** In the list one decimal is enough; the exact amount is in the title and in the report. */
const tons = (v) => v == null ? t('c.none') : num(Number(v).toFixed(1))
function reportRow(r, shown, fuels) {
  const place = placeText(r)
  const rest = fuels.filter((f) => r.rob[f] != null).map((f) => `${f} ${num(r.rob[f], 1)}`)
  return h('tr', { class: 'r' + (HOME.flash.has(r.id) ? ' flash' : ''), 'data-id': r.id, title: r.number, 'aria-selected': HOME.chosen.has(r.id), onclick: (e) => { if (!e.target.closest('button, input, .pick') && !String(getSelection())) openReport(r.id) } },
    h('td', { class: 'pick' }, h('input', { type: 'checkbox', checked: HOME.chosen.has(r.id), 'aria-label': t('home.pick', { number: shortNo(r.number) }), onclick: (e) => pick(r.id, e.target.checked, e.shiftKey) })),
    h('td', { class: 'what' }, h('button', { class: 'kind', type: 'button', 'aria-label': `${t(`report_of.${r.kind}`)}, ${whenShort(r.when)}`, onclick: () => openReport(r.id) }, svg(r.kind), t(`kind.${r.kind}`))),
    h('td', { class: 'time', title: r.when ? `${r.when.local.replace('T', ' ')} (UTC${zone(r.when.offset)})` : null }, whenShort(r.when)),
    h('td', { class: 'dim where', title: place }, placeShort(place)),
    shown.map((f) => h('td', { class: 'n', title: rest.join('\n') }, tons(r.rob[f]))),
    h('td', { class: 'state', title: t(`status_long.${r.status}`) }, h('span', { class: `st is-${r.status}` }, svg(STATUS_ICON[r.status], 14), t(`status.${r.status}`))),
    numbered() && h('td', { class: 'dim', title: r.number }, shortNo(r.number)),
    h('td', { class: 'fuels', title: rest.join('\n') }, fuels.filter((f) => r.rob[f] != null).map((f) => h('span', {}, f, ' ', h('b', {}, tons(r.rob[f])))), !rest.length && t('c.none')),
    h('td', { class: 'act' }, icoBtn('more', `${shortNo(r.number)} ${t('c.menu')}`, (e) => openMenu(e.currentTarget, rowActs([r])))))
}
function rowActs(rows) {
  const ids = rows.map((r) => r.id)
  const first = rows.every((r) => r.voyage === rows[0].voyage) ? rows[0].voyage : null
  const days = rows.map((r) => r.when?.day).sort()
  return [
    HOME.page.ship.own && [t('home.send'), () => openSend({ ids, ship: HOME.ship, kind: rows[0].kind, days }), 'send'],
    [t('home.export'), () => openExport({ what: 'reports', ids, ship: HOME.ship, first }), 'out'],
    [t('c.delete'), () => deleteReports(ids), 'trash', true],
  ]
}
function bulkBar() {
  const rows = HOME.list.rows.filter((r) => HOME.chosen.has(r.id))
  if (!rows.length) return []
  return [h('div', { class: 'bulk', role: 'group', 'aria-label': t('home.chosen', { n: rows.length }) }, h('b', {}, t('home.chosen', { n: rows.length })),
    rowActs(rows).filter(Boolean).map(([text, act, icon, danger]) => btn(text, act, { icon, cls: danger ? 'danger' : '' })),
    icoBtn('x', t('c.cancel'), () => { HOME.chosen.clear(); drawAround(drawList) }))]
}
async function deleteReports(ids) {
  const at = HOME.list.rows.findIndex((r) => r.id === ids[0])
  try {
    const { n } = await call('report.delete', { ids })
    HOME.chosen.clear()
    await refresh()
    byId('list')?.querySelectorAll('.kind')[Math.max(0, Math.min(at, HOME.list.rows.length - 1))]?.focus({ preventScroll: true })
    say(t('home.deleted', { n }), { ms: 8000, act: [t('c.undo'), async () => {
      try { await call('report.restore', { ids }); await refresh() } catch (e) { sayError(e) }
    }] })
  } catch (e) { sayError(e) }
}

// ---------- nothing yet ----------
function seaPicture() {
  const box = h('span', { 'aria-hidden': 'true' })
  box.innerHTML = '<svg width="260" height="150" viewBox="0 0 260 150" fill="none"><circle cx="130" cy="34" r="15" fill="var(--look-soft)" stroke="var(--look)" stroke-width="2"/><path d="M130 6v6M102 34h6M152 34h6M110 14l4 4M150 14l-4 4" stroke="var(--look)" stroke-width="2" stroke-linecap="round"/><path d="M130 58v20" stroke="var(--sea-line)" stroke-width="2" stroke-dasharray="2 5"/><path d="M62 100h136l-14 26H78z" fill="var(--sea)"/><path d="M84 100V86h34v14M150 100V74h26v26" fill="var(--sea-soft)" stroke="var(--sea)" stroke-width="2"/><path d="M157 82h12M157 90h12" stroke="var(--sea)" stroke-width="2"/><path d="M14 130q14-8 28 0t28 0 28 0 28 0 28 0 28 0 28 0 28 0" stroke="var(--sea-line)" stroke-width="2" stroke-linecap="round"/></svg>'
  return box
}
function homeEmpty() {
  const load = async (e) => {
    const button = e.currentTarget
    button.disabled = true
    button.prepend(spin())
    try { await call('sample.load'); HOME.root = null; await go('') } catch (err) { button.disabled = false; button.querySelector('.spin').remove(); sayError(err) }
  }
  return h('div', { class: 'empty' }, seaPicture(), h('p', {}, t('home.empty')),
    h('div', { class: 'acts' }, btn(t('home.add_ship'), openShipNew, { icon: 'plus', cls: 'main', id: 'add-ship' }), btn(t('home.load_sample'), load, { id: 'sample', style: 'height:36px' })),
    btn(t('home.receive'), () => go('inbox'), { cls: 'bare', id: 'receive' }))
}

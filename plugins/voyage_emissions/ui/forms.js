// Putting reports in: one at a time, a whole voyage, from text, from a file. And the fields for ports, fuels and times.

// ---------- words ----------
/** Only the decimals that are there. */
const amount = (x, digits = 3) => x == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: digits }).format(x)
const fuelName = (id) => S.fuels.find((f) => f.id === id)?.name ?? id
const portName = (p) => p ? p.name || p.code : ''
const shipName = (id) => S.ships.find((s) => s.id === id)?.name ?? ''
/** `HFO 219 · MGO 1`, the machines added up. */
function fuelText(list) {
  const sums = new Map()
  for (const { fuel, t: n } of list ?? []) if (n != null) sums.set(fuel, (sums.get(fuel) ?? 0) + n)
  return [...sums].map(([id, n]) => `${fuelName(id)}\u00a0${amount(n)}`).join(' · ')
}
const lineText = (list) => (list ?? []).map((x) => [fuelName(x.fuel), x.machine && t('machine.' + x.machine), amount(x.t)].filter(Boolean).join(' ')).join(' · ')
const REPORT_CELLS = {
  at: ['column.time_utc', (r) => r.at == null ? '' : `${day(r.at)} ${clock(r.at)}`],
  kind: ['column.event', (r) => t('event.' + r.kind)],
  port: ['column.port', (r) => portName(r.port)],
  to_port: ['column.to_port', (r) => portName(r.to_port)],
  purpose: ['column.purpose', (r) => r.purpose && t('purpose.' + r.purpose)],
  dist: ['column.distance_nm', (r) => amount(r.dist, 1)],
  used: ['data.fuel', (r) => lineText(r.used)],
  rob: ['report.rob', (r) => lineText(r.rob)],
  taken: ['report.taken', (r) => lineText(r.taken)],
  cargo: ['column.cargo_t', (r) => amount(r.cargo)],
  shore: ['column.shore_kwh', (r) => amount(r.shore)],
  voyage_no: ['column.voyage_no', (r) => r.voyage_no],
  note: ['column.note', (r) => r.note],
}
/** What differs between two reports: [[label, before, after]]. */
const changesOf = (was, now) => Object.values(REPORT_CELLS).map(([label, cell]) => [t(label), cell(was) || '', cell(now) || '']).filter(([, a, b]) => a !== b)
const changeLines = (list) => list.map(([label, a, b]) => h('p', { class: 'change num' }, h('span', { class: 'dim' }, label), ' ', h('s', {}, a || '–'), ' → ', h('b', {}, b || '–')))

// ---------- fields ----------
/** Its value reads with `readNum`; one that is no number is found by `wrongNumbers`. */
const numberInput = (name, value, onchange, extra = {}) => h('input', { name, inputmode: 'decimal', autocomplete: 'off', 'data-number': true, value: inField(value), oninput: (e) => onchange(readNum(e.target.value)), ...extra })
/** Call before sending: a number that is none would arrive as an empty one. */
const wrongNumbers = (box) => [...box.querySelectorAll('[data-number]')].filter((x) => Number.isNaN(readNum(x.value))).map((x) => ({ field: x.name, key: 'number' }))
const composing = (e) => e.isComposing || e.keyCode === 229
function enterSaves(box, save) {
  box.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || e.defaultPrevented || composing(e) || !e.target.matches('input:not([type=checkbox], [type=file])')) return
    e.preventDefault()
    save()
  })
  return box
}
/** Like `field`, for something made of several inputs. */
function boxField(label, box, input = box.input) {
  input.id ||= 'f' + ++fieldNo
  return h('div', { class: 'f', 'data-field': input.name }, h('label', { for: input.id }, label), box)
}
const groupField = (label, name, box) => h('div', { class: 'f', role: 'group', 'aria-label': label, 'data-field': name }, h('p', { class: 'f-label' }, label), box)
/** Opens what is folded over a wrong field, then marks them all. */
function showWrong(box, errors) {
  for (const e of errors) box.querySelector(`[name="${CSS.escape(e.field)}"]`)?.closest('details')?.setAttribute('open', '')
  showErrors(box, errors)
  for (const x of box.querySelectorAll('[aria-invalid]')) x.addEventListener('input', () => {
    byId(x.getAttribute('aria-describedby'))?.remove()
    x.removeAttribute('aria-invalid')
  }, { once: true })
}
/** One try to save what a pane holds. Gives the answer when it went through. Wrong fields are marked; `other` gets a conflict, a row that is gone or a clash. */
async function trySave({ box, method, args, said, back = (f) => f, other }) {
  const button = byId('save')
  if (button?.disabled) return null
  const wrong = wrongNumbers(box)
  if (wrong.length) { showWrong(box, wrong); return null }
  box.querySelector('.err')?.remove()
  if (button) button.disabled = true
  const r = await mutate(method, args, { said })
  if (button) button.disabled = false
  if (r?.ok) return r
  if (r?.errors) showWrong(box, r.errors.map((e) => ({ ...e, field: back(e.field) })))
  else if (r) other?.(r)
  return null
}
const saveFoot = (save, remove) => [remove && btn(t('common.delete'), remove, 'quiet danger', { id: 'delete' }), h('span', { class: 'gap' }), btn(t('common.close'), () => closeSide()), btn(t('common.save'), save, 'accent', { id: 'save' })]
/** Tells apart a number that is none from an empty one, so that both count as typed. */
const snapshot = (x) => JSON.stringify(x, (_, v) => Number.isNaN(v) ? 'NaN' : v)
const shipSelect = (value, onchange) => field(t('report.ship'), select(value, S.ships.map((s) => [s.id, s.name]), (v) => onchange(Number(v))), { name: 'ship' })

const ZONES = [-720, -660, -600, -570, -540, -480, -420, -360, -300, -240, -210, -180, -120, -60, 0, 60, 120, 180, 210, 240, 270, 300, 330, 345, 360, 390, 420, 480, 525, 540, 570, 600, 630, 660, 720, 765, 780, 840]
const zoneText = (m) => m ? `UTC${m < 0 ? '−' : '+'}${Math.floor(Math.abs(m) / 60)}${m % 60 ? ':' + String(Math.abs(m) % 60).padStart(2, '0') : ''}` : 'UTC'
let lastZone = 0
/** A day and a time, null until both are there. With `zone` the time zone can be chosen and the time in UTC is shown. */
function whenField(label, at, onchange, { name = 'at', zone = false, shift = 0, date: onDay = '' } = {}) {
  const start = at == null ? { date: onDay, time: '' } : toParts(at, shift)
  const date = h('input', { type: 'date', required: true, name, value: start.date, 'aria-label': label ? `${label}, ${t('report.date')}` : null })
  const time = h('input', { type: 'time', required: true, name: name + '.time', value: start.time, 'aria-label': label ? `${label}, ${t('report.clock')}` : null })
  const utc = h('p', { class: 'hint num' })
  const read = () => date.value && time.value ? fromParts(date.value, time.value, shift) : null
  const tell = () => { const x = read(); utc.textContent = x == null ? '' : t('report.utc', { time: `${day(x)} ${clock(x)}` }) }
  const changed = () => { tell(); onchange(read()) }
  for (const x of [date, time]) x.addEventListener('input', changed)
  const box = zone
    ? h('div', { class: 'f', 'data-field': name }, h('div', { class: 'at-row' }, field(t('report.date'), date), field(t('report.clock'), time),
      field(t('report.zone'), select(shift, ZONES.map((m) => [m, zoneText(m)]), (v) => { shift = lastZone = Number(v); changed() }), { name: name + '.zone' })), utc)
    : h('div', { class: 'f', 'data-field': name }, h('p', { class: 'f-label' }, label), h('div', { class: 'at-row two' }, date, time))
  // The three small fields must not catch the messages meant for the whole.
  for (const x of box.querySelectorAll('.at-row [data-field]')) x.removeAttribute('data-field')
  tell()
  box.half = () => !!date.value !== !!time.value
  return box
}

const REGIONS = ['eu', 'eea', 'gb', 'ni', 'om_fr', 'om_es', 'om_pt', 'other']
/** Finds a port by name or code. One that is not in the list keeps its name and gets a region by hand. The input is `box.input`. */
function portField(value, onchange, { name = 'port' } = {}) {
  let port = value ?? null, found = [], at = 0, turn = 0, waits = false, timer, told
  const id = 'ports-' + ++fieldNo
  const input = h('input', { name, role: 'combobox', 'aria-expanded': 'false', 'aria-controls': id, 'aria-autocomplete': 'list', autocomplete: 'off', spellcheck: 'false', maxlength: 60, placeholder: t('report.port_hint'), value: portName(port) })
  const list = h('div', { class: 'port-list', role: 'listbox', id, hidden: true })
  const more = h('div', { class: 'port-more' })
  const box = h('div', { class: 'port' }, input, list, more)
  box.input = input
  const set = (p) => { port = p; onchange(p) }
  function open(on) {
    list.hidden = !on
    input.setAttribute('aria-expanded', String(on))
    if (!on) input.removeAttribute('aria-activedescendant')
  }
  function choose(p) {
    turn++
    set(p)
    input.value = portName(p)
    open(false)
    explain()
  }
  /** Below the input: which rules the port falls under, or a way to say so. */
  function explain() {
    told = port?.name
    if (!port) return more.replaceChildren()
    if (port.code && port.region) return more.replaceChildren(h('p', { class: 'hint' }, `${port.code} · ${t('region.' + port.region)}`))
    const out = h('span', { class: 'hint', role: 'status' })
    const ask = btn(t('report.port_ask'), async () => {
      const mine = turn
      ask.disabled = true
      out.replaceChildren(spin(), ' ', t('report.port_asking'))
      let p = null
      try { p = (await call('port.ask', { name: port.name })).port } catch { /* the region can still be chosen */ }
      if (mine !== turn) return
      ask.disabled = false
      out.replaceChildren(p ? btn(t('report.port_suggest', { name: portName(p), code: p.code }), () => choose(p), 'small') : t('report.port_unknown'))
    }, 'small')
    more.replaceChildren(h('p', { class: 'hint' }, t('report.port_new')),
      h('div', { class: 'port-own' }, select(port.region, [['', t('region.pick')], ...REGIONS.map((r) => [r, t('region.' + r)])], (region) => set({ ...port, region }), { name: name + '.region', 'aria-label': t('region.pick') }), ask), out)
  }
  /** The person is done typing: takes the port that is called exactly so. */
  function settlePort() {
    open(false)
    const same = port && !port.code && found.find((p) => p.exact)
    // Drawing the same lines again would take the button away from under the press that ended the typing.
    if (same) choose(same)
    else if (told !== port?.name || !more.children.length) explain()
  }
  function move(n) {
    at = n
    ;[...list.children].forEach((x, i) => x.setAttribute('aria-selected', String(i === at)))
    input.setAttribute('aria-activedescendant', list.children[at].id)
    list.children[at].scrollIntoView({ block: 'nearest' })
  }
  function offer() {
    const line = (i, work, ...inside) => h('div', { role: 'option', id: `${id}-${i}`, onmousedown: (e) => e.preventDefault(), onclick: work }, inside)
    list.replaceChildren(...found.map((p, i) => line(i, () => choose(p), h('span', {}, p.name, lang === 'ko' && p.ko && h('span', { class: 'dim' }, ' ' + p.ko)), h('span', { class: 'dim' }, `${p.code} · ${t('region.' + p.region)}`))),
      line(found.length, () => { open(false); explain() }, h('span', { class: 'dim' }, t('report.port_new'))))
    open(true)
    move(0)
  }
  input.addEventListener('input', () => {
    const q = input.value.trim(), mine = ++turn
    clearTimeout(timer)
    set(q ? { code: '', name: q, region: '' } : null)
    more.replaceChildren()
    waits = !!q
    if (!q) return open(false)
    timer = setTimeout(async () => {
      let ports = []
      try { ports = (await call('ports', { q })).ports } catch { /* the name alone will do */ }
      if (mine !== turn) return
      waits = false
      found = ports
      found.length && document.activeElement === input ? offer() : settlePort()
    }, 150)
  })
  input.addEventListener('blur', () => { if (!waits) settlePort() })
  input.addEventListener('keydown', (e) => {
    if (composing(e)) return
    if (e.key === 'Enter' && (waits || !list.hidden)) { e.preventDefault(); if (!list.hidden) list.children[at].click() }
    if (e.key === 'Escape' && !list.hidden) { e.preventDefault(); settlePort() }
    if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && !list.hidden) { e.preventDefault(); const n = list.children.length; move((at + (e.key === 'ArrowDown' ? 1 : -1) + n) % n) }
  })
  explain()
  return box
}

/** Lines of fuel, machine and tonnes, named `<name>.<line>.t`. A new line starts with one of `like` that is not there yet. */
function fuelRows(list, onchange, { machine = true, name = 'used', like = [] } = {}) {
  const rows = (list ?? []).map((x) => ({ ...x }))
  const box = h('div', { class: 'fuel-rows' + (machine ? '' : ' whole') })
  const tell = () => onchange(rows.map((x) => ({ ...x })))
  const there = (x) => rows.some((r) => r.fuel === x.fuel && (!machine || r.machine === x.machine))
  const fresh = () => {
    const x = like.find((l) => !there(l)) ?? S.fuels.map((f) => ({ fuel: f.id, machine: 'main' })).find((l) => !there(l)) ?? { fuel: S.fuels[0].id, machine: 'main' }
    return machine ? { fuel: x.fuel, machine: x.machine ?? 'main', t: null } : { fuel: x.fuel, t: null }
  }
  function paint() {
    box.replaceChildren(...rows.map((x, i) => {
      const set = (key) => (v) => { x[key] = v; tell() }
      const at = `${name}.${i}`
      return h('div', { class: 'fr', 'data-field': at },
        select(x.fuel, S.fuels.map((f) => [f.id, f.name]), set('fuel'), { name: at + '.fuel', 'aria-label': t('report.fuel') }),
        machine && select(x.machine, ['main', 'aux', 'boiler', 'other', 'none'].map((m) => [m, t('machine.' + m)]), set('machine'), { name: at + '.machine', 'aria-label': t('report.machine') }),
        numberInput(at + '.t', x.t, set('t'), { 'aria-label': t('report.tonnes'), class: 'n' }),
        icoBtn('x', t('common.remove_line'), () => { rows.splice(i, 1); paint(); tell(); box.lastChild.focus() }))
    }), h('button', { type: 'button', class: 'add-line', onclick: () => { rows.push(fresh()); paint(); tell(); box.children[rows.length - 1].querySelector('select').focus() } }, svg('plus', 14), t('report.add_fuel')))
  }
  paint()
  return box
}

// ---------- the fields of one report ----------
const EMPTY_REPORT = { port: null, to_port: null, purpose: '', dist: null, cargo: null, shore: null, voyage_no: '', used: [], rob: [], taken: [], note: '' }
const MAIN_FIELDS = { dep: ['port', 'to_port', 'used'], noon: ['dist', 'used'], arr: ['port', 'purpose', 'dist', 'used'], anchor: ['dist', 'used'], weigh: ['used'] }
const MORE_FIELDS = { dep: ['cargo', 'voyage_no', 'shore', 'dist', 'rob', 'taken', 'note'], noon: ['rob', 'taken', 'shore', 'note'], arr: ['cargo', 'shore', 'rob', 'taken', 'note'], anchor: ['rob', 'taken', 'shore', 'note'], weigh: ['dist', 'rob', 'taken', 'shore', 'note'] }
const FUEL_LISTS = ['used', 'rob', 'taken']
const PURPOSES = ['cargo', 'passengers', 'bunkers', 'supplies', 'crew', 'repair', 'distress', 'sts', 'weather', 'rescue']
const hasValue = (v) => Array.isArray(v) ? v.length > 0 : v != null && v !== ''
/** What a report of this kind needs is in `main`, the rest is folded into `more`. A field that came with a value is never hidden. `marks`: { <field>: <key under mark> }. */
function reportForm(given, { prefix = '', like = [], shift = 0, onDay, marks = {}, onchange = () => {} } = {}) {
  const r = { ...given }
  const set = (key) => (v) => { r[key] = v; onchange() }
  const text = (key, max) => h('input', { value: r[key] ?? '', maxlength: max, autocomplete: 'off', oninput: (e) => set(key)(e.target.value) })
  const number = (key) => field(t('report.' + key), numberInput(prefix + key, r[key], set(key)))
  const lines = (key) => groupField(t('report.' + key), prefix + key, fuelRows(r[key], set(key), { machine: key === 'used', name: prefix + key, like: key === 'used' ? like : r.used }))
  const fields = {
    port: boxField(t('report.port'), portField(r.port, set('port'), { name: prefix + 'port' })),
    to_port: boxField(`${t('report.to_port')} (${t('common.optional')})`, portField(r.to_port, set('to_port'), { name: prefix + 'to_port' })),
    purpose: field(t('report.purpose'), select(r.purpose || 'cargo', PURPOSES.map((p) => [p, t('purpose.' + p)]), set('purpose')), { name: prefix + 'purpose' }),
    dist: number('dist'), cargo: number('cargo'), shore: number('shore'),
    voyage_no: field(t('report.voyage_no'), text('voyage_no', 40), { name: prefix + 'voyage_no' }),
    used: lines('used'), rob: lines('rob'), taken: lines('taken'),
    note: field(t('report.note'), h('textarea', { rows: 2, maxlength: 300, value: r.note ?? '', oninput: (e) => set('note')(e.target.value) }), { name: prefix + 'note' }),
  }
  const main = h('div'), folded = h('div', { class: 'folded' })
  const more = h('details', { class: 'fold' }, h('summary', {}, t('report.more')), folded)
  let shown = new Set()
  function arrange() {
    const first = MAIN_FIELDS[r.kind]
    const rest = [...MORE_FIELDS[r.kind], ...Object.keys(fields).filter((k) => hasValue(given[k]) && !first.includes(k) && !MORE_FIELDS[r.kind].includes(k))]
    shown = new Set([...first, ...rest])
    main.replaceChildren(...first.map((k) => fields[k]))
    folded.replaceChildren(...rest.map((k) => fields[k]))
    if (rest.some((k) => hasValue(given[k]) || Object.keys(marks).some((m) => m.split('.')[0] === k))) more.open = true
  }
  const kind = h('div', { class: 'seg-pick', name: prefix + 'kind', role: 'group', 'aria-label': t('data.event'), 'data-field': prefix + 'kind' }, Object.keys(MAIN_FIELDS).map((k) => h('button', { type: 'button', 'data-kind': k, 'aria-pressed': String(r.kind === k), onclick: () => {
    r.kind = k
    for (const x of kind.children) x.setAttribute('aria-pressed', String(x.dataset.kind === k))
    arrange()
    onchange()
  } }, t('event.' + k))))
  const when = whenField('', r.at, set('at'), { name: prefix + 'at', zone: true, shift, date: onDay })
  arrange()
  for (const [key, mark] of Object.entries(marks)) {
    const name = prefix + key + (key === 'at' && mark === 'zone' ? '.zone' : '')
    const box = [when, kind, ...Object.values(fields)].find((x) => x.querySelector(`[name="${CSS.escape(name)}"]`) || x.getAttribute('name') === name)
    const input = box?.querySelector(`[name="${CSS.escape(name)}"]`) ?? box
    if (!input) continue
    const line = h('p', { class: 'mark-why' }, t('mark.' + mark))
    input.setAttribute('data-marked', '')
    ;(input.closest('[data-field]') ?? box).append(line)
    const spot = input.closest('[data-field]') ?? box
    spot.addEventListener(input === kind ? 'click' : 'input', () => { input.removeAttribute('data-marked'); line.remove(); delete marks[key] }, { once: true })
  }
  return { kind, when, main, more, fields, read: () => ({ ...r, purpose: r.kind === 'arr' ? r.purpose || 'cargo' : r.purpose, ...Object.fromEntries(Object.entries(EMPTY_REPORT).filter(([k]) => !shown.has(k))) }) }
}
/** Fuel lines without an amount are not sent. `back` turns the numbers of the lines sent into those on the screen. */
function withoutEmpty(row, lists = FUEL_LISTS) {
  const kept = {}, out = { ...row }
  for (const key of lists) {
    kept[key] = (row[key] ?? []).flatMap((x, i) => x.t == null ? [] : [i])
    out[key] = (row[key] ?? []).filter((x) => x.t != null)
  }
  return { out, back: (name) => name.replace(/^(\w+)\.(\d+)/, (all, key, i) => kept[key]?.[i] == null ? all : `${key}.${kept[key][i]}`) }
}

// ---------- one report ----------
/** `kind`, `at` and `onDay` (a date) start a new report that a check says is missing. */
async function editReport(id, { ship = null, field: goTo = null, kind = null, at = null, onDay = null } = {}) {
  if (!id && !S.ships.length) return editShip(null)
  let r, prev = null
  try {
    if (id) r = await call('report', { id })
    else ({ report: r, prev } = await call('report.blank', { ship: ship ?? U.ship ?? S.ships[0].id }))
  } catch (e) { return sayError(e) }
  if (kind) Object.assign(r, { kind, at })
  if (goTo?.startsWith('used') && !r.used.length) try { r.used = (await call('report.blank', { ship: r.ship })).report.used } catch { /* lines can be added by hand */ }
  let form, first, turn = 0, timer, pane, asNew = false
  const bar = h('div'), slot = h('div'), ships = shipSelect(r.ship, pickShip)
  const live = h('div', { class: 'live num', role: 'status' }), odd = h('p', { class: 'bad' })
  const box = enterSaves(h('div', { class: 'report-form' }, bar, slot), () => save())
  const read = () => ({ ...form.read(), ship: r.ship, ...(asNew && { id: 0 }) })
  function fill() {
    form = reportForm(r, { like: prev?.used ?? r.used, shift: id ? 0 : lastZone, onDay, onchange: touched })
    slot.replaceChildren(form.kind, ships, form.when, form.main, live, odd, form.more)
    first = snapshot(read())
  }
  async function pickShip(next) {
    const typed = id || snapshot(read()) !== first
    r.ship = next
    if (typed) return touched()
    try { ({ report: r, prev } = await call('report.blank', { ship: next })) } catch (e) { return sayError(e) }
    fill()
    look()
  }
  function touched() {
    turn++
    clearTimeout(timer)
    timer = setTimeout(look, 300)
  }
  async function look() {
    const mine = turn, now = read()
    let p = null
    if (now.at != null) try { p = await call('report.preview', { report: withoutEmpty(now).out }) } catch { /* only a hint */ }
    if (mine !== turn || SIDE !== pane) return
    const cell = (label, value) => h('span', {}, label, h('b', {}, value))
    live.replaceChildren(cell(t('report.live_hours'), num(p?.hours, 1) || '–'), cell(t('report.live_speed'), p?.speed == null ? '–' : `${num(p.speed, 1)} ${t('common.unit_kn')}`), cell(t('report.live_co2e'), p?.co2e == null ? '–' : `${num(p.co2e, 3)} t`))
    if (p?.first) live.append(h('p', { class: 'hint' }, t('report.first')))
    // A blank form has no fuel and no distance yet; that is not worth a warning.
    const warn = p?.warn && (id || !p.warn.kind.startsWith('no_')) ? p.warn : null
    const fast = warn?.kind.startsWith('fast') && form.main.contains(form.fields.dist)
    const dist = form.fields.dist.querySelector('input')
    dist.classList.toggle('odd', !!fast)
    odd.replaceChildren(...(warn ? [checkText(warn)] : []))
    if (warn?.kind === 'fast_zero') odd.append(' ', link(t('check.fix_to', { value: amount(now.dist / 10, 1) }), () => { dist.value = inField(now.dist / 10); dist.dispatchEvent(new Event('input')); dist.focus() }))
    fast ? form.fields.dist.append(odd) : live.after(odd)
  }
  async function save(force = false) {
    const { out, back } = withoutEmpty(read())
    const done = await trySave({ box, method: 'report.save', args: { report: out, force }, said: t('common.saved'), back, other })
    if (done) pane.close()
  }
  function other(answer, focus = true) {
    const now = answer.conflict
    if (answer.clash) bar.replaceChildren(h('div', { class: 'err', role: 'alert' }, h('span', {}, t('report.clash', { time: dayTime(answer.clash.at), event: t('event.' + answer.clash.kind) })), btn(t('report.clash_open'), () => leaveFor(() => editReport(answer.clash.id)), 'small')))
    else bar.replaceChildren(conflictBar(answer, {
      diff: now ? changesOf(r, now).map(([label, , b]) => [label, b || '–']) : [],
      show: () => leaveFor(() => editReport(id)),
      mine: () => save(true),
      add: () => { asNew = true; save() },
    }))
    if (!focus) return
    bar.scrollIntoView({ block: 'nearest' })
    bar.querySelector('button')?.focus()
  }
  const remove = async () => { const r = await mutate('report.delete', { id }, { said: t('common.deleted') }); if (r?.ok || r?.gone) pane.close(); tellGone(r) }
  fill()
  pane = openSide({ id: 'report', title: t(id ? 'report.edit' : 'report.new'), body: () => box, foot: () => saveFoot(() => save(), id && remove), dirty: () => snapshot(read()) !== first, onclose: () => clearTimeout(timer),
    gone: id && (() => notThere('report', { id }, /no_report/)), stay: () => other({ gone: true }, false) })
  look()
  const target = goTo && box.querySelector(`[name="${CSS.escape(goTo)}"]`)
  if (target) {
    target.closest('details')?.setAttribute('open', '')
    target.focus()
    target.select?.()
  }
}
/** Whether a record is gone. A reading that failed for another reason says nothing about it. */
async function notThere(method, args, says) {
  try { await call(method, args); return false } catch (e) { return says.test(e.message) }
}
/** Leaves the pane for another one, asking first when something typed would be lost. */
async function leaveFor(next) {
  await closeSide()
  if (!SIDE) next()
}

// ---------- a whole voyage ----------
async function openVoyageForm() {
  if (!S.ships.length) return editShip(null)
  const v = { ship: U.ship ?? S.ships[0].id, from: null, dep: null, to: null, arr: null, dist: null, sea: [], berth: [], left_at: null, cargo: null, voyage_no: '' }
  let like = []
  try {
    const { report, prev } = await call('report.blank', { ship: v.ship })
    like = report.used
    v.sea = like.map((x) => ({ ...x }))
    v.from = prev?.kind === 'arr' ? prev.port : null
  } catch (e) { return sayError(e) }
  const set = (key) => (x) => { v[key] = x }
  const bar = h('div')
  const when = (key) => whenField(t('ventry.' + key), v[key], set(key), { name: key })
  const left = when('left_at')
  left.append(h('p', { class: 'hint' }, t('ventry.left_hint')))
  const optional = (key) => `${t('report.' + key)} (${t('common.optional')})`
  const box = enterSaves(h('div', {}, bar, shipSelect(v.ship, set('ship')),
    boxField(t('ventry.from'), portField(v.from, set('from'), { name: 'from' })), when('dep'),
    boxField(t('ventry.to'), portField(null, set('to'), { name: 'to' })), when('arr'),
    field(t('voyage.dist') + ` (${t('common.unit_nm')})`, numberInput('dist', null, set('dist'))),
    groupField(t('ventry.sea'), 'sea', fuelRows(v.sea, set('sea'), { name: 'sea', like })),
    groupField(t('ventry.berth'), 'berth', fuelRows(v.berth, set('berth'), { name: 'berth', like: [...like].reverse() })), left,
    h('div', { class: 'two' }, field(optional('cargo'), numberInput('cargo', null, set('cargo'))), field(optional('voyage_no'), h('input', { maxlength: 40, autocomplete: 'off', oninput: (e) => set('voyage_no')(e.target.value) }), { name: 'voyage_no' }))), () => save())
  const first = snapshot(v)
  async function save() {
    if (left.half()) return showWrong(box, [{ field: 'left_at', key: 'need' }])
    const { out, back } = withoutEmpty(v, ['sea', 'berth'])
    const done = await trySave({ box, method: 'voyage.save', args: out, said: t('ventry.saved'), back, other: ({ clash }) => {
      if (!clash) return
      bar.replaceChildren(h('div', { class: 'err', role: 'alert' }, h('span', {}, t('report.clash', { time: dayTime(clash.at), event: t('event.' + clash.kind) })), btn(t('report.clash_open'), () => leaveFor(() => editReport(clash.id)), 'small')))
      bar.scrollIntoView({ block: 'nearest' })
      bar.querySelector('button').focus()
    } })
    if (done) pane.close()
  }
  const pane = openSide({ id: 'voyage', title: t('ventry.title'), body: () => box, foot: () => saveFoot(save), dirty: () => snapshot(v) !== first })
}

// ---------- reports out of a text ----------
const PASTE_MAX = 8000
/** Lives on while the pane is closed, so that the text is read to its end. */
let PASTE = null
function openPaste() {
  if (!S.ships.length) return editShip(null)
  const P = PASTE ??= { ship: U.ship ?? S.ships[0].id, text: '', reading: false, problem: null, rows: null, by: null, stamp: null, told: null }
  let pane
  const notice = (text, cls = 'note') => text && h('p', { class: cls, role: 'status' }, text)
  function asking() {
    const count = h('span', { class: 'hint num' })
    const tell = () => { count.textContent = `${comma(P.text.length)} / ${comma(PASTE_MAX)}`; count.classList.toggle('neg', P.text.length > PASTE_MAX) }
    const area = h('textarea', { id: 'paste-text', rows: 15, value: P.text, oninput: (e) => { P.text = e.target.value; tell() } })
    tell()
    return h('div', {}, P.problem && h('div', { class: 'err', role: 'alert' }, P.problem), shipSelect(P.ship, (v) => { P.ship = v }), field(t('paste.text'), area, { name: 'text' }),
      h('div', { class: 'below' }, h('span', { class: 'hint' }, t('paste.hint')), h('span', { class: 'gap' }), count), P.reading && h('p', { class: 'busy', role: 'status' }, spin(), t('paste.reading')))
  }
  function answered() {
    return h('div', { class: 'paste' }, h('section', { class: 'paste-text' }, h('h3', {}, t('paste.source')), h('pre', { tabindex: 0 }, P.text)),
      h('section', {}, P.told && notice(P.told, 'note warn'), P.by !== 'model' && notice(t('paste.by_rules'), 'note warn'), notice(P.nothing ? t('paste.nothing') : t('paste.found', { n: P.found })), P.rows.map(card)))
  }
  function card(row, i) {
    const form = row.form = reportForm(row.report, { prefix: `${i}.`, like: row.report.used, marks: row.marks, onchange: () => title.replaceChildren(...sum()) })
    const sum = () => { const r = form.read(); return [h('b', {}, r.at == null ? '–' : dayTime(r.at)), ' ', t('event.' + r.kind), h('span', { class: 'dim' }, ' ', [r.dist != null && !Number.isNaN(r.dist) && `${amount(r.dist, 1)} ${t('common.unit_nm')}`, fuelText(r.used)].filter(Boolean).join(' · '))] }
    const title = h('span', { class: 'num' }, sum())
    const drop = icoBtn('x', t('common.remove_line'), () => { keepRows(); P.rows.splice(i, 1); pane.draw() })
    return h('details', { class: 'read-row', open: P.rows.length < 3 || Object.keys(row.marks ?? {}).length > 0 }, h('summary', {}, title, h('span', { class: 'gap' }), row.exists && h('span', { class: 'ck-tag c' }, t('paste.over')), drop),
      h('div', {}, row.exists && changeLines(changesOf(row.exists, row.report)), form.kind, form.when, form.main, form.more))
  }
  /** Takes over what was typed before the lines are numbered anew. */
  const keepRows = () => { for (const row of P.rows) { row.report = row.form.read() } }
  function take(rows) {
    P.rows = rows
    P.found = rows.length
    P.nothing = rows.length === 1 && rows[0].report.at == null && !rows[0].report.used.length && rows[0].report.dist == null
  }
  async function readText() {
    P.problem = !P.text.trim() ? t('error.nothing') : P.text.length > PASTE_MAX ? t('error.too_long') : null
    if (P.problem) return pane.draw()
    P.reading = true
    pane.draw()
    try {
      const r = await call('read', { ship: P.ship, text: P.text })
      Object.assign(P, { by: r.by, stamp: r.stamp, told: null })
      take(r.rows)
    } catch (e) { P.problem = errorText(e) }
    P.reading = false
    if (PASTE !== P) return
    if (P.pane === SIDE) return P.pane.draw()
    say(P.problem ?? t('paste.found', { n: P.found }), { error: !!P.problem, ms: 10000, act: [t('top.put_text'), openPaste] })
  }
  async function save() {
    const box = byId('side').querySelector('.paste')
    const wrong = wrongNumbers(box)
    if (wrong.length) return showWrongRows(box, wrong)
    const sent = P.rows.map((row) => withoutEmpty({ ...row.form.read(), id: 0, ship: P.ship }))
    const button = byId('paste-save')
    button.disabled = true
    const r = await mutate('rows.save', { ship: P.ship, rows: sent.map((x) => x.out), stamp: P.stamp ?? undefined }, { said: (x) => t('csv.saved', { n: x.n ?? sent.length }) })
    button.disabled = false
    if (r?.ok) { PASTE = null; P.text = ''; P.rows = null; pane.close() }
    if (r?.errors) showWrongRows(box, r.errors.map((e) => ({ ...e, field: e.field.replace(/^(\d+)\.(.*)$/, (_, i, rest) => `${i}.${sent[i]?.back(rest) ?? rest}`) })))
    if (r?.changed) { P.stamp = r.stamp ?? P.stamp; P.told = t('csv.changed'); take(r.changed); pane.draw() }
  }
  function showWrongRows(box, errors) {
    for (const e of errors) box.querySelectorAll('.read-row')[parseInt(e.field)]?.setAttribute('open', '')
    showWrong(box, errors)
  }
  const foot = () => P.rows
    ? [btn(t('paste.again'), async () => { if (await confirmAsk(t('common.unsaved'), t('common.unsaved_body'), t('common.discard'), true)) { Object.assign(P, { rows: null, text: '', problem: null }); pane.draw(); byId('paste-text').focus() } }, 'quiet'), h('span', { class: 'gap' }), btn(t('common.close'), () => closeSide()), btn(t('paste.save', { n: P.rows.length }), save, 'accent', { id: 'paste-save', disabled: !P.rows.length })]
    : [btn(t('common.close'), () => closeSide()), btn(t('paste.read'), readText, 'accent', { id: 'paste-read', disabled: P.reading })]
  pane = P.pane = openSide({ id: 'paste', title: t('paste.title'), wide: true, body: () => P.rows ? answered() : asking(), foot, dirty: () => !P.reading && !!(P.text.trim() || P.rows), onclose: () => { if (!P.reading && PASTE === P) PASTE = null } })
  if (!P.rows) byId('paste-text').focus()
}

// ---------- reports out of a file ----------
const CSV_MAX = 5 * 1024 * 1024
/** What a column of a file is called here: `HFO_main`, `rob_HFO`, `port`. */
function columnName(id) {
  const [, stock, fuel] = /^(rob|bunker)_(.+)$/.exec(id) ?? []
  if (stock) return t('column.' + stock, { fuel: fuelName(fuel) })
  const [, burnt, machine] = /^(.+)_(main|aux|boiler|other)$/.exec(id) ?? []
  if (burnt) return t('column.used', { fuel: fuelName(burnt), machine: t('machine.' + machine) })
  if (S.fuels.some((f) => f.id === id)) return t('column.used', { fuel: fuelName(id), machine: t('machine.none') })
  return typeof raw('column.' + id) === 'string' ? t('column.' + id) : id
}
const fileText = (file) => new Promise((done, fail) => {
  const reader = new FileReader()
  reader.onload = () => done(reader.result.slice(reader.result.indexOf(',') + 1))
  reader.onerror = () => fail(new Error('error.file_gone'))
  reader.readAsDataURL(file)
})
function openCsv(file = null) {
  let p = null, told = null, problem = null, busy = false, turn = 0, folded = null
  const input = h('input', { type: 'file', id: 'csv-file', class: 'unseen', accept: '.csv,.tsv,.txt,text/csv', tabindex: -1, 'aria-label': t('csv.pick'), onchange: () => { const f = input.files[0]; if (f) load(f); input.value = '' } })
  /** Every answer shows the whole preview again; one that comes late is dropped. */
  async function ask(work) {
    const mine = ++turn
    busy = true
    problem = told = null
    pane.draw()
    try {
      const r = await work()
      if (mine !== turn || SIDE !== pane) return
      if (r) p = r
    } catch (e) {
      if (mine !== turn || SIDE !== pane) return
      problem = errorText(e)
      if (/file_gone/.test(e.message)) p = null
    }
    busy = false
    pane.draw()
  }
  const load = (f) => ask(async () => {
    if (f.size > CSV_MAX) throw new Error('error.file_big')
    return call('csv.open', { name: f.name, b64: await fileText(f) })
  })
  const again = (change = {}) => ask(() => call('csv.preview', { token: p.token, map: p.map, ships: Object.fromEntries(p.ships.map((s) => [s.name, s.ship])), order: p.order, ...change }))
  const askColumns = () => ask(async () => {
    const r = await call('csv.ask', { token: p.token, map: p.map })
    const next = r.by ? await call('csv.preview', { token: p.token, map: r.map, ships: Object.fromEntries(p.ships.map((s) => [s.name, s.ship])), order: p.order }) : null
    told = t(r.by ? 'csv.asked' : 'csv.ask_failed')
    return next
  })
  function empty() {
    const over = (on) => (e) => { e.preventDefault(); drop.classList.toggle('over', on) }
    const drop = h('div', { class: 'drop', ondragover: over(true), ondragleave: over(false), ondrop: (e) => { over(false)(e); if (e.dataTransfer.files[0]) load(e.dataTransfer.files[0]) } },
      svg('file', 28), h('p', {}, t('csv.drop')), btn(busy ? [spin(), t('csv.pick')] : t('csv.pick'), () => input.click(), 'accent', { id: 'csv-pick', disabled: busy }), h('p', { class: 'hint' }, t('csv.limit')))
    return [drop, h('p', { class: 'below' }, link(t('csv.template'), () => saveFile({ what: 'template', format: 'csv' }), { id: 'csv-template' }))]
  }
  function columns() {
    const unused = p.map.filter((m) => !m).length
    // Columns nobody needs are common; the rows below matter more unless nothing can be read without a column.
    const lacking = !p.map.includes('time_utc') || !p.map.includes('event') || p.new + p.over + p.same === 0
    const pick = (i) => (v) => again({ map: p.map.map((m, n) => n === i ? v : v && m === v ? '' : m) })
    return h('details', { class: 'fold', open: folded === null ? lacking : !folded, ontoggle: (e) => { folded = !e.target.open } }, h('summary', {}, t('csv.columns'), unused > 0 && h('span', { class: 'dim num' }, ` · ${t('csv.unused')} ${comma(unused)}`)),
      h('div', { class: 'cols' }, p.columns.map((c, i) => h('div', { class: 'col' }, h('div', {}, h('b', {}, c.name || '–'), h('p', { class: 'hint num' }, c.samples.filter(Boolean).join(', '))), svg('arrow', 14),
        select(p.map[i], [['', t('csv.unused')], ...p.fields.map((f) => [f, columnName(f)])], pick(i), { name: `map.${i}`, 'aria-label': c.name || t('csv.columns'), 'data-unused': !p.map[i], disabled: busy })))),
      unused > 0 && btn(t('csv.ask'), askColumns, 'small', { id: 'csv-ask', disabled: busy }))
  }
  const whose = () => p.ships.filter((s) => typeof s.ship !== 'number' || shipName(s.ship).toLowerCase() !== s.name.toLowerCase()).map((s, i) => field(t('csv.which_ship', { name: s.name || '–' }),
    select(s.ship ?? '', [['', t('csv.skip_ship')], ...S.ships.map((x) => [x.id, x.name]), ['new', t('csv.new_ship')]], (v) => again({ ships: Object.fromEntries(p.ships.map((x) => [x.name, x === s ? v === 'new' ? v : Number(v) || null : x.ship])) }), { disabled: busy }), { name: `ships.${i}`, hint: `${t('csv.read')} ${comma(s.n)}` }))
  function line(row) {
    const r = row.report
    return h('li', { 'data-id': row.line, 'data-state': row.state }, h('span', { class: 'ck-tag ' + { bad: 'b', over: 'c', new: 'n', same: '' }[row.state] }, t('csv.' + row.state)), h('div', { class: 'num' },
      h('span', { class: 'dim' }, t('csv.line', { n: row.line })), ' ', r && [h('b', {}, `${dayTime(r.at)} ${t('event.' + r.kind)}`), h('span', { class: 'dim' }, ' ', [shipName(r.ship), portName(r.port), r.dist != null && `${amount(r.dist, 1)} ${t('common.unit_nm')}`, fuelText(r.used)].filter(Boolean).join(' · '))],
      row.why && h('b', {}, t('badrow.' + row.why.key, { ...row.why.vars, column: columnName(row.why.vars?.column ?? '') })), row.state === 'over' && row.was && changeLines(changesOf(row.was, r))))
  }
  const preview = () => [
    h('div', { class: 'below top' }, h('b', { class: 'file-name' }, p.name), busy && spin(), h('span', { class: 'gap' }), btn(t('csv.other_file'), () => input.click(), 'small', { id: 'csv-other' })),
    told && h('p', { class: 'note warn', role: 'status' }, told),
    h('dl', { class: 'counts num' }, ['read', 'new', 'over', 'same', 'bad'].map((k) => h('div', { 'data-count': k, class: k === 'bad' && p.bad ? 'neg' : null }, h('dt', {}, t('csv.' + k)), h('dd', {}, comma(p[k]))))),
    p.ask_order && field(t('csv.date_order'), select(p.order, [['dmy', t('csv.dmy')], ['mdy', t('csv.mdy')]], (order) => again({ order }), { disabled: busy }), { name: 'order' }),
    whose(), columns(), p.twice > 0 && h('p', { class: 'note warn' }, t('csv.twice', { n: p.twice })), h('ul', { class: 'csv-rows', 'aria-busy': String(busy) }, p.rows.map(line)),
  ]
  async function save() {
    busy = true
    pane.draw()
    const r = await mutate('csv.save', { token: p.token, map: p.map, ships: Object.fromEntries(p.ships.map((s) => [s.name, s.ship])), order: p.order, stamp: p.stamp }, { said: (x) => t('csv.saved', { n: x.n }) })
    busy = false
    if (r?.ok) { p = null; return pane.close() }
    if (r?.changed) { p = r.changed; told = t('csv.changed') }
    pane.draw()
  }
  const pane = openSide({ id: 'csv', title: t('csv.title'), wide: true, dirty: () => !!p, body: () => [input, problem && h('div', { class: 'err', role: 'alert' }, problem), p ? preview() : empty()],
    foot: () => p ? [btn(t('common.close'), () => closeSide()), btn(t('csv.save', { n: p.new + p.over }), save, 'accent', { id: 'csv-save', disabled: busy || p.new + p.over === 0 })] : [] })
  if (file) load(file)
  else byId('csv-pick').focus()
}
// A file dropped beside the target would otherwise replace the whole screen.
for (const kind of ['dragover', 'drop']) addEventListener(kind, (e) => e.preventDefault())

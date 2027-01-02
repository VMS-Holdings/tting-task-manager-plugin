// The open charter as the person sees it, and every field of its form. A field is known by its name in the terms: `delivery/est`,
// `hire/h1/rate`. The number and the side stand beside the terms and are kept here as `#no` and `#side`.
/**
 * base: the terms as they were read. doc: the same with what the person changed. old: what stood in a field when they began, where
 * somebody else has changed it since. moved: those fields. paints: what shows a value the server works out.
 */
const CT = { id: undefined, view: null, base: {}, doc: {}, old: new Map(), moved: new Set(), bad: new Map(), told: [], tried: false, calc: {}, checks: {}, tab: 'basic', clock: null, turn: 0, timer: 0, paints: [], heads: [], saving: false, fresh: false, gone: false, fault: '', open: new Set() }
const CT_LISTS = ['comms', 'hire', 'extras', 'fuels', 'sea', 'stay', 'notices', 'extensions', 'purchases', 'ports', 'options', 'freight', 'surcharges', 'claims', 'cargoes', 'ship_types', 'noms']
const ctClone = (x) => JSON.parse(JSON.stringify(x ?? null))
const ctSame = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)
const ctRows = (list, doc = CT.doc) => (Array.isArray(doc[list]) ? doc[list] : [])

function ctGet(at, doc = CT.doc) {
  const [name, a, b] = at.split('/')
  if (a === undefined) return doc[name]
  if (!CT_LISTS.includes(name)) return doc[name]?.[a]
  const row = ctRows(name, doc).find((r) => r.id === a)
  return b === undefined ? row : row?.[b]
}
function ctPut(at, value, doc = CT.doc) {
  const [name, a, b] = at.split('/')
  if (a === undefined) doc[name] = value
  else if (!CT_LISTS.includes(name)) (doc[name] ??= {})[a] = value
  else { const row = ctRows(name, doc).find((r) => r.id === a); if (row) row[b] = value }
}

// ---------- what was changed ----------
/** Everything that differs from what was read, as `save` takes it. */
function ctDiff(base = CT.base, doc = CT.doc) {
  const out = []
  const tell = (at, old, value) => { if (!ctSame(old, value)) out.push({ at, old: old ?? null, value: value ?? null }) }
  for (const name of Object.keys(doc)) {
    if (CT_LISTS.includes(name)) {
      const was = ctRows(name, base), now = ctRows(name, doc)
      for (const r of now) {
        const b = was.find((x) => x.id === r.id)
        if (!b) out.push({ at: `${name}/+`, old: null, value: r })
        else for (const key of Object.keys(r)) if (key !== 'id') tell(`${name}/${r.id}/${key}`, b[key], r[key])
      }
      const left = was.filter((b) => now.some((r) => r.id === b.id))
      for (const b of was) if (!left.includes(b)) out.push({ at: `${name}/${b.id}`, old: b, value: null })
      const ids = now.map((r) => r.id)
      const alone = [...left.map((b) => b.id), ...ids.filter((id) => !left.some((b) => b.id === id))]
      if (!ctSame(ids, alone)) out.push({ at: `${name}/=`, old: was.map((r) => r.id), value: ids })
    } else if (doc[name] && typeof doc[name] === 'object') for (const key of Object.keys(doc[name])) tell(`${name}/${key}`, base[name]?.[key], doc[name][key])
    else tell(name, base[name], doc[name])
  }
  return out
}
/** A date and the mark that it is the person's own are one field to them. */
const ctPlain = (at) => at.replace(/\/own_(from|to|start|end)$/, '/$1').replace(/^period\/(first|last)_lock$/, 'period/$1')
const ctCount = () => { const all = ctDiff().filter((x) => !x.at.endsWith('/=')); return all.length ? new Set(all.map((x) => (x.at.endsWith('/+') ? `${x.at}${x.value.id}` : ctPlain(x.at)))).size : ctDiff().length }
const ctDirty = () => CT.fresh || ctDiff().length > 0

/** What was read, made whole: an answer with holes must not stop the screen. */
function ctTerms(v) {
  const doc = ctClone(v.doc)
  doc['#no'] = v.no ?? ''
  doc['#side'] = v.side
  return doc
}
/** Takes what the server has now. What the person changed stays, and a field that changed on both sides is marked. */
function ctAdopt(v, keep = true) {
  const next = ctTerms(v)
  const doc = ctClone(next)
  const mine = keep ? ctDiff() : []
  if (!keep) { CT.old.clear(); CT.moved.clear(); CT.bad.clear(); CT.tried = false }
  const both = (at) => { if (!CT.old.has(at)) CT.old.set(at, ctClone(ctGet(at, CT.base))); CT.moved.add(at) }
  for (const { at, value } of mine) {
    const [name, id, cell] = at.split('/')
    if (id === '+') { if (!ctRows(name, doc).some((r) => r.id === value.id)) (doc[name] ??= []).splice(ctRows(name).findIndex((r) => r.id === value.id), 0, ctClone(value)); continue }
    if (id === '=') continue
    const rowed = CT_LISTS.includes(name)
    const now = ctGet(at, next)
    if (rowed && cell === undefined) {
      if (!now) continue
      if (!ctSame(now, ctGet(at, CT.base))) both(at)
      doc[name] = ctRows(name, doc).filter((r) => r.id !== id)
      continue
    }
    if (rowed && !ctGet(`${name}/${id}`, next)) {
      // Somebody removed the row the person is changing. It stays here, so that saving asks about it.
      ;(next[name] ??= []).push(ctClone(ctGet(`${name}/${id}`, CT.base)))
      ;(doc[name] ??= []).push(ctClone(ctGet(`${name}/${id}`)))
      CT.moved.add(at)
      continue
    }
    if (ctSame(now, value)) { CT.old.delete(at); CT.moved.delete(at) } else if (!ctSame(now, ctGet(at, CT.base))) both(at)
    ctPut(at, value, doc)
  }
  for (const { at, value } of mine.filter((x) => x.at.endsWith('/='))) {
    const name = at.split('/')[0]
    const place = (r) => { const n = value.indexOf(r.id); return n < 0 ? 1e6 : n }
    if (doc[name]) doc[name] = [...doc[name]].sort((a, b) => place(a) - place(b))
  }
  Object.assign(CT, { id: v.id ?? null, view: v, base: next, doc, gone: false })
  if (!mine.length) { CT.turn++; Object.assign(CT, { calc: v.calc ?? {}, checks: v.checks ?? {}, told: [], fault: '' }) } else ctCalcSoon(0)
}

// ---------- names and words ----------
/** `hire/h1/rate` without the row: `hire/rate`. */
const ctKind = (at) => { const p = at.split('/'); return CT_LISTS.includes(p[0]) && p.length > 2 ? `${p[0]}/${p[2]}` : at }
const CT_LABEL = {
  '#no': 'f.no', '#side': 'report.side', party: () => t(`f.party_${CT.view.kind === 'tc' ? (CT.doc['#side'] === 'in' ? 'owner' : 'charterer') : CT.doc['#side'] === 'in' ? 'owner' : 'shipper'}`),
  qty: () => t(CT.view.kind === 'coa' ? 'f.total_qty' : 'f.qty'), turns: 'sub.turns', status: 'f.status', side: 'report.side', no: 'f.no',
  'hire/unit': 'f.unit', 'extensions/n': 'f.period', 'extensions/unit': 'f.unit', 'extensions/rate_unit': 'ct.rate_unit', 'extensions/remind': 'ct.remind', 'purchases/remind': 'ct.remind', 'purchases/what': 'report.what', 'purchases/price_date': 'ct.price_date',
  'comms/address': 'ct.address', 'comms/how': 'ct.how', 'extras/comm': 'ct.extra_comm', 'extras/on': 'ct.extra_on', 'sea/state': 'ct.load_state', 'sea/fuels': 'report.per_day', 'stay/fuels': 'report.per_day', 'fuels/name': 'report.fuel',
  'fuels/del_est': 'ct.del_est', 'fuels/del_act': 'ct.del_act', 'fuels/red_est': 'ct.red_est', 'fuels/red_act': 'ct.red_act', 'notices/days': 'ct.days_before', 'notices/send': 'ct.way', 'notices/sent': 'ct.sent', 'extensions/told': 'ct.told', 'purchases/told': 'ct.told',
  'ports/rate': 'report.port_rate', 'options/rate': 'report.port_rate', 'ports/way': 'report.what', 'options/way': 'report.what', 'freight/load': 'f.load_port', 'freight/dis': 'f.dis_port', 'claims/from': 'ct.claim_from', 'claims/days': 'ct.claim_days', 'noms/due': 'ct.nom_due', 'noms/start': 'ct.nom_start', 'noms/important': 'ct.important', 'surcharges/what': 'report.what',
}
/** What a field is called. A field of a row has the place of the row before it. */
function ctName(at, short = false) {
  const kind = ctKind(at)
  const [name, id, cell] = at.split('/')
  const own = CT_LABEL[kind]
  const text = own ? (typeof own === 'function' ? own() : t(own)) : [`f.${kind.replaceAll('/', '_')}`, cell && `report.${cell}`, cell && `f.${cell}`, `f.${name}`].filter(Boolean).map((k) => raw(k)).find((x) => typeof x === 'string') ?? name
  if (short || !CT_LISTS.includes(name) || id === undefined) return text
  const n = ctRows(name).findIndex((r) => r.id === id)
  return [`${t(`f.${name}`)}${n >= 0 ? ` ${comma(n + 1)}` : ''}`, cell && text].filter(Boolean).join(' · ')
}
/** The choices of a field: what is kept and the key of its text. */
const CT_CHOICES = {
  '#side': () => [['in', `side.${CT.view.kind}_in`], ['out', `side.${CT.view.kind}_out`]],
  'hire/unit': [['day', 'unit.per_day'], ['month', 'unit.per_month']], 'extensions/rate_unit': [['day', 'unit.per_day'], ['month', 'unit.per_month']], 'extensions/unit': [['month', 'unit.month'], ['day', 'unit.day']],
  'period/min_unit': [['month', 'unit.month'], ['day', 'unit.day']], 'period/max_unit': [['month', 'unit.month'], ['day', 'unit.day']], 'period/basis': ['max', 'min', 'min_net', 'mid', 'custom', 'option'].map((x) => [x, `basis.${x}`]),
  'comms/unit': [['pct', 'unit.pct'], ['day', 'unit.per_day'], ['lump', 'unit.lump']], 'comms/how': [['deduct', 'ct.deduct'], ['apart', 'ct.apart']], 'extras/unit': [['lump', 'unit.lump'], ['per30', 'unit.per30'], ['average', 'unit.average'], ['month', 'unit.per_month']],
  'sea/state': [['ballast', 'report.ballast'], ['laden', 'report.laden']], 'stay/what': ['load', 'discharge', 'idle_on', 'idle_off'].map((x) => [x, `report.${x}`]), 'notices/at': [['delivery', 'f.delivery'], ['redelivery', 'f.redelivery']],
  'follow/delivery': ['off', 'est', 'act'].map((x) => [x, `follow.${x}`]), 'follow/redelivery': ['off', 'est', 'act'].map((x) => [x, `follow.${x}`]), 'extensions/state': ['open', 'used', 'declined'].map((x) => [x, `option.${x}`]), 'purchases/state': ['open', 'used', 'declined'].map((x) => [x, `option.${x}`]),
  'purchases/what': ['right', 'duty', 'other'].map((x) => [x, `option.${x}`]), tol: ['MOLOO', 'MOLCO', 'MOO', 'MCO', 'LOO', 'LCO', 'NOOPT', 'MNMX', 'MNMXO', 'MNMXC'].map((x) => [x, `tol.${x}`, x]), 'dem/per': [['day', 'unit.per_day'], ['hour', 'unit.per_hour']],
  'ports/way': [['load', 'report.load'], ['dis', 'report.discharge']], 'options/way': [['load', 'report.load'], ['dis', 'report.discharge']], 'freight/unit': [['ton', 'unit.ton'], ['lump', 'unit.lump'], ['day', 'unit.per_day']],
  'surcharges/what': [['deadfreight', 'report.deadfreight'], ['overage', 'report.overage'], ['bunker', 'report.bunker'], ['port', 'ct.port_cost'], ['other', 'report.other']], 'surcharges/unit': [['lump', 'unit.lump'], ['pct', 'unit.pct'], ['ton', 'unit.ton']], cycle: [['month', 'ct.whole_month']],
}
const ctChoices = (at) => { const c = CT_CHOICES[ctKind(at)]; return (typeof c === 'function' ? c() : c ?? []).map(([v, key, code]) => [v, code ? `${code} · ${t(key)}` : t(key)]) }
/** A value in words, for the record of changes and where two values stand side by side. */
function ctWords(at, value) {
  if (value == null || value === '') return t('ct.empty')
  if (typeof value === 'boolean' || value === 'true' || value === 'false') return t(String(value) === 'true' ? 'act.yes' : 'act.no')
  if (Array.isArray(value)) return value.map((x) => (x && typeof x === 'object' ? [x.name, num(x.qty)].filter(Boolean).join(' ') : x)).join(', ') || t('ct.empty')
  if (typeof value === 'object') return Object.entries(value).filter(([k, v]) => k !== 'id' && v != null && v !== '' && typeof v !== 'boolean').map(([k, v]) => ctWords(`${at}/${k}`, v)).slice(0, 5).join(' ') || t('ct.empty')
  return ctChoices(at).find(([v]) => v === value)?.[1] ?? num(value)
}

// ---------- locked ----------
function ctLocked(at) {
  const [name, part, cell] = at.split('/')
  const locked = CT.view.locked ?? []
  if (CT.view.lock === 'cancelled') return true
  // Its row of hire was made from these.
  if (cell && /^(n|unit|rate|rate_unit|start|end)$/.test(cell) && ctUsed(name, part)) return true
  return locked.includes(name.replace('#', '')) && !(name === 'laycan' && part?.startsWith('narrow'))
}
const ctLockWhy = () => t(CT.view.lock === 'cancelled' ? 'ct.locked_cancelled' : 'ct.locked_confirmed')
const ctLockMark = () => h('span', { class: 'locked', role: 'img', 'aria-label': ctLockWhy(), title: ctLockWhy() }, svg('lock', 13))

// ---------- the clock of a port ----------
const CT_CLOCKS = new Map()
/** Minutes a zone is ahead of GMT at a moment in milliseconds. */
function ctAhead(zone, ms) {
  if (!CT_CLOCKS.has(zone)) CT_CLOCKS.set(zone, new Intl.DateTimeFormat('en-US', { timeZone: zone, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' }))
  const p = Object.fromEntries(CT_CLOCKS.get(zone).formatToParts(ms).map((x) => [x.type, Number(x.value)]))
  return (Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute) - Math.floor(ms / 60000) * 60000) / 60000
}
const ctStampOf = (ms) => new Date(ms).toISOString().slice(0, 16).replace('T', ' ')
const ctToLocal = (s, zone) => ctStampOf(asDate(s).getTime() + ctAhead(zone, asDate(s).getTime()) * 60000)
/** The moment in GMT of what a clock in the port shows. A time the clock skips is the first one after it, and of a time it shows twice it is the earlier. */
function ctFromLocal(s, zone) {
  const wall = asDate(s).getTime()
  const ways = [...new Set([wall - 864e5, wall + 864e5].map((ms) => ctAhead(zone, ms)))]
  const fits = ways.map((n) => wall - n * 60000).filter((ms) => ms + ctAhead(zone, ms) * 60000 === wall).sort((a, b) => a - b)
  if (fits.length) return { at: ctStampOf(fits[0]), note: fits.length > 1 ? 'twice' : null }
  let [a, b] = [wall - 864e5, wall + 864e5]
  const before = ctAhead(zone, a)
  while (b - a > 60000) { const mid = Math.floor((a + b) / 120000) * 60000; if (ctAhead(zone, mid) === before) a = mid; else b = mid }
  return { at: ctStampOf(b), note: 'none' }
}
/** The zone a time is shown in, or nothing for GMT. */
function ctZone(at) {
  if (CT.clock !== 'local') return null
  const [name, part] = at.split('/')
  if (['delivery', 'redelivery'].includes(name) && ['est', 'proj', 'act'].includes(part)) return CT.doc[name]?.tz || null
  return name === 'period' && ['first', 'last'].includes(part) ? CT.doc.redelivery?.tz || null : null
}

// ---------- reading and writing one value ----------
/** A quantity without the zeros that only fill its places. */
const ctQty = (v) => num(/\./.test(v ?? '') ? String(v).replace(/\.?0+$/, '') : v)
const ctTrim = (s) => s.replace(/ (00:00|23:59)$/, '')
/** What stands in a field: `own` is false when the server worked it out. */
function ctValue(at) {
  const [name, id, cell] = at.split('/')
  const v = ctGet(at)
  const calc = CT.calc ?? {}
  if (name === 'hire' && (cell === 'from' || cell === 'to')) return ctGet(`${name}/${id}/own_${cell}`) ? { v, own: true } : { v: calc.hire?.[id]?.[cell], own: false }
  if (name === 'extensions' && (cell === 'start' || cell === 'end')) return ctGet(`${name}/${id}/own_${cell}`) ? { v, own: true } : { v: calc.exts?.[id]?.[cell], own: false }
  if (name === 'period' && (id === 'first' || id === 'last')) return CT.doc.period?.[`${id}_lock`] ? { v, own: true, held: true } : { v: calc[id], own: false }
  if (at === 'redelivery/est' && calc.est && !calc.est_own) return { v: calc.est, own: false, fixed: true }
  if ((at === 'min' || at === 'max') && !String(CT.doc.tol).startsWith('MNMX')) return { v: calc[at], own: false, fixed: true }
  if (name === 'notices' && cell === 'date') { const r = ctGet(`notices/${id}`) ?? {}; if (r.days != null && !r.sent && CT.doc.follow?.[r.at] !== 'off') return { v: calc.notices?.[id]?.date, own: false, fixed: true } }
  if (name === 'comms' && cell === 'unit' && v == null) return { v: calc.comms?.[id]?.unit ?? 'pct', own: false }
  return { v, own: true }
}
const ctOwnMark = (at) => { const [name, id, cell] = at.split('/'); return name === 'period' && (id === 'first' || id === 'last') ? `period/${id}_lock` : (name === 'hire' && /^(from|to)$/.test(cell)) || (name === 'extensions' && /^(start|end)$/.test(cell)) ? `${name}/${id}/own_${cell}` : null }

/** The person changed a field. */
function ctSet(at, value) {
  if (ctLocked(at)) return
  ctPut(at, value)
  const mark = ctOwnMark(at)
  if (mark) ctPut(mark, value != null)
  for (const key of [...CT.bad.keys()]) if (key === at || key.startsWith(`${at}/`)) CT.bad.delete(key)
  ctCalcSoon()
  ctPaint()
}
/** Asks for the values that follow from the terms, 0.3 seconds after the last key. */
function ctCalcSoon(ms = 300) {
  clearTimeout(CT.timer)
  const mine = ++CT.turn
  CT.timer = setTimeout(async () => {
    const { id, view } = CT
    if (!view) return
    const doc = Object.fromEntries(Object.entries(CT.doc).filter(([k]) => k[0] !== '#'))
    let out = null, fault = ''
    try { out = await call('calc', { id, kind: view.kind, side: CT.doc['#side'], doc }) } catch (e) { fault = errorText(e) }
    if (mine !== CT.turn || view !== CT.view) return
    CT.fault = fault
    if (out) {
      Object.assign(CT, { calc: out.calc ?? {}, checks: out.checks ?? {}, told: out.bad ?? [] })
      const needs = ['need_vessel', 'need_cargo', 'need_party']
      CT.bad = new Map(CT.told.filter((b) => CT.tried || !needs.includes(b.key)).map((b) => [b.at, b.key]))
    }
    ctPaint(true)
  }, ms)
}
/** Shows values the server worked out again, and what is wrong. A value that became another one is lit for a moment. */
function ctPaint(light = false) {
  for (const paint of [...CT.heads, ...CT.paints]) paint(light)
}
function ctLight(el) {
  el.classList.remove('fresh')
  void el.offsetWidth
  el.classList.add('fresh')
}
/** Text that follows from the terms. */
function ctAuto(read, props = {}, tag = 'span') {
  const el = h(tag, props)
  const paint = (light) => { const now = read() ?? ''; if (el.textContent === String(now)) return; el.textContent = now; if (light) ctLight(el) }
  paint()
  CT.paints.push(paint)
  return el
}

const ctId = (at) => `f-${at.replaceAll('/', '-').replace('#', '')}`
/** Every kind of field in one: `type` is text, num, int, day, stamp, end, bool, pick, area, zone. */
function ctInput(at, type, o = {}) {
  const locked = ctLocked(at)
  const numeric = type === 'num' || type === 'int'
  const timed = type === 'stamp' || type === 'end'
  const show = ({ v }) => {
    if (v == null) return ''
    if (numeric) return num(v)
    if (!timed || !/^\d{4}-\d\d-\d\d \d\d:\d\d$/.test(v)) return String(v)
    const zone = ctZone(at)
    return o.trim ? ctTrim(v) : zone ? ctToLocal(v, zone) : v
  }
  const read = (text) => {
    if (type === 'text' || type === 'area') return text
    if (numeric) { const n = readNum(text); return n === undefined ? text : n != null && type === 'int' && /^-?\d+$/.test(n) ? Number(n) : n }
    const v = type === 'day' ? readDate(text) : readStamp(text, type === 'end')
    if (v === undefined) return text
    const zone = v && timed && ctZone(at)
    return zone ? ctFromLocal(v, zone).at : v
  }
  const props = { id: ctId(at), 'aria-label': o.label ?? ctName(at), 'data-at': at }
  let el
  if (type === 'bool') el = h('input', { ...props, type: 'checkbox', checked: !!ctGet(at), disabled: locked, onchange: () => { ctSet(at, el.checked); o.after?.() } })
  else if (type === 'pick') el = select(ctValue(at).v ?? '', o.options ?? ctChoices(at), (v) => { ctSet(at, v); o.after?.() }, { ...props, disabled: locked })
  else {
    el = h(type === 'area' ? 'textarea' : 'input', {
      ...props, ...(type === 'area' ? { rows: o.rows ?? 4 } : { type: 'text' }), class: numeric ? 'num' : timed || type === 'day' ? 'when-in' : null, inputmode: numeric ? 'decimal' : null, autocomplete: 'off', spellcheck: 'false', maxlength: o.max ?? (type === 'area' ? 8000 : type === 'text' ? 120 : 40),
      placeholder: o.hint ?? null, title: null,
      oninput: () => ctSet(at, read(el.value)),
      onchange: () => {
        const zone = timed && ctZone(at)
        const typed = zone && readStamp(el.value, type === 'end')
        const { note } = typed ? ctFromLocal(typed, zone) : {}
        if (note) say(t(`ct.clock_${note}`, { at: ctToLocal(ctFromLocal(typed, zone).at, zone) }), { ms: 7000 })
        o.after?.()
      },
      onblur: () => paint(),
    })
    if (o.suggest && !locked) suggests(el, o.suggest, (name) => { ctSet(at, name); o.after?.() })
  }
  const paint = (light) => {
    const now = ctValue(at)
    if (type === 'bool') el.checked = !!now.v
    else if (type === 'pick') { if (document.activeElement !== el && el.value !== String(now.v ?? '')) el.value = now.v ?? '' } else {
      const text = show(now)
      if ((document.activeElement !== el || !now.own) && el.value !== text && !(document.activeElement === el && TYPED.field === el)) { el.value = text; if (light && !now.own) ctLight(el) }
      el.readOnly = locked || !!now.fixed
      el.classList.toggle('auto', !now.own)
      if (o.open) el.classList.toggle('open-rate', now.v == null)
    }
    const key = document.activeElement === el && TYPED.field === el ? null : CT.bad.get(at)
    if (key) el.setAttribute('aria-invalid', 'true')
    else el.removeAttribute('aria-invalid')
    el.title = key ? t(`bad.${key}`) : locked ? ctLockWhy() : CT.moved.has(at) ? t('ct.moved') : ''
    el.classList.toggle('moved', CT.moved.has(at))
  }
  if (locked) { el.setAttribute('aria-disabled', 'true'); el.addEventListener('click', () => say(ctLockWhy())) }
  paint()
  CT.paints.push(paint)
  return el
}

/** A field with its name above it and what is wrong with it below. `inner`: one or two inputs of these names. */
function ctField(at, type, o = {}) {
  const ats = [at, ...(o.with ? [o.with[0]] : [])]
  const input = type === 'own' ? o.el : ctInput(at, type, o)
  const second = o.with && ctInput(o.with[0], o.with[1], o.with[2] ?? {})
  const wrong = h('span', { class: 'wrong', hidden: true })
  const dot = h('span', { class: 'moved-dot', role: 'img', 'aria-label': t('ct.moved'), title: t('ct.moved'), hidden: true })
  const held = h('span', { class: 'held', role: 'img', 'aria-label': t('ct.held'), title: t('ct.held'), hidden: true }, svg('lock', 12))
  const paint = () => {
    const now = document.activeElement
    const bad = ats.find((a) => CT.bad.has(a) && !(TYPED.field === now && now?.dataset?.at === a))
    wrong.hidden = !bad
    wrong.textContent = bad ? t(`bad.${CT.bad.get(bad)}`) : ''
    dot.hidden = !ats.some((a) => CT.moved.has(a))
    held.hidden = !ctValue(at).held
  }
  paint()
  CT.paints.push(paint)
  const name = o.label ?? ctName(at)
  return h('div', { class: `field ${o.cls ?? ''}`, 'data-field': at }, h('span', { class: 'flabel' }, h('label', { for: ctId(at) }, name), o.tag && h('small', {}, o.tag), ctLocked(at) && ctLockMark(), held, dot), second ? h('div', { class: `pair ${o.pair ?? ''}` }, input, second) : input, wrong, o.below)
}
const ctCheck = (at, text, o = {}) => h('label', { class: 'tick', for: ctId(at) }, ctInput(at, 'bool', { label: text, ...o }), h('span', {}, text), ctLocked(at) && ctLockMark())

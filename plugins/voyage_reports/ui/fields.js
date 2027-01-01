// One field of a report: how it is drawn, what the person typed into it and what is sent for it.
// `REP` is the report on the screen (see report.js). `REP.typed` holds what is not saved yet: { base, text | day, time | value, ready }.
let REP = null
/** What `fields` of the server says. The screen has no list of its own. */
let SPEC = null

const idOf = (key) => `f-${key.replace(/\s/g, '_')}`
const inputOf = (key) => byId(idOf(key))
const FUEL_FIELD = { type: 'num', group: 'fuel', unit: 't' }
const fieldOf = (key) => key.startsWith('fuel.') ? { ...FUEL_FIELD, key } : SPEC.fields.find((f) => f.key === key && f.on.includes(REP.kind))
const fuelPart = (part) => part.split('_').map((w) => t(`fuel.${w}`)).join(' ')
function labelOf(key, kind = REP.kind) {
  if (key.startsWith('fuel.')) {
    const at = key.lastIndexOf('.')
    return t('fuel.named', { fuel: key.slice(5, at), part: fuelPart(key.slice(at + 1)) })
  }
  return t(['port', 'dist', 'revs'].includes(key) ? `f.${key}_${kind}` : `f.${key}`)
}
const optionText = (v) => ['opt', 'unit'].map((g) => raw(`${g}.${v}`)).find((x) => x && typeof x === 'string') ?? v

// ---------- values ----------
const saved = (key) => REP.r.values[key] ?? { port: null, anchorages: [] }[fieldOf(key)?.type] ?? ''
const portOnly = (v) => v?.name ? { code: v.code ?? null, name: v.name } : null
const sideOf = (key) => REP.sides[key] ?? /[NSEW]$/.exec(saved(key))?.[0] ?? REP.r.sides?.[key]
/** `12-31`, `1231` and `2026.12.31` as `2026-12-31`. The year brings it nearest to `near`, or to today. */
function dayText(text, near) {
  const s = text.trim().replace(/[./]/g, '-').replace(/^(\d{4})(\d\d)(\d\d)$/, '$1-$2-$3').replace(/^(\d\d)(\d\d)$/, '$1-$2')
  const m = /^(\d{1,2})-(\d{1,2})$/.exec(s)
  if (!m) return s
  const by = Date.parse((near || NOW.state.today).slice(0, 10))
  const year = new Date(by).getUTCFullYear()
  const days = [year, year - 1, year + 1].map((y) => `${y}-${pad(m[1])}-${pad(m[2])}`).filter((d) => !Number.isNaN(Date.parse(d)) && new Date(Date.parse(d)).getUTCDate() === +m[2])
  const far = (d) => Math.abs(Date.parse(d) - by)
  return days.sort((a, b) => far(a) - far(b))[0] ?? `${year}-${pad(m[1])}-${pad(m[2])}`
}
const anyDay = () => [saved('at'), ...Object.values(REP.r.values).filter((v) => /^\d{4}-\d\d-\d\d /.test(v))].find(Boolean)
function timeText(day, time, near) {
  if (!time.trim()) return ''
  return /\d-\d/.test(time) || !day.trim() ? time.trim() : `${dayText(day, near)} ${time.trim()}`
}
/** What is sent for what was typed. Undefined: not enough of it yet, such as a date without a time. */
function valueOf(key, e) {
  const { type } = fieldOf(key)
  if (type === 'anchorages' && e.value.some(anchorOpen)) return undefined
  if ('value' in e) return type === 'port' ? portOnly(e.value) : type === 'anchorages' ? e.value.map(anchorSent).filter((x) => x.place || x.down || x.up) : e.value
  if (type === 'time') return !e.time.trim() && e.day.trim() && !e.base ? undefined : timeText(e.day, e.time, e.base || anyDay())
  const text = e.text.trim()
  if (type === 'num') return plainNum(text)
  if ((type === 'lat' || type === 'lon') && text && !/^[-−]|[NSEW]/i.test(text)) return text + (sideOf(key) ?? '')
  return text
}
const plainAnchor = (x) => ({ place: x.place, down: x.down, up: x.up })
function same(key, a, b) {
  const { type } = fieldOf(key)
  if (type === 'num') return a === b || (a !== '' && b !== '' && Number(a) === Number(b))
  if (type === 'port') return JSON.stringify(portOnly(a)) === JSON.stringify(portOnly(b))
  if (type === 'anchorages') return JSON.stringify(a.map(plainAnchor)) === JSON.stringify(b.map(plainAnchor))
  return a === b
}
/** The value as it stands on the screen now, saved or not. */
function known(key) {
  const e = REP.typed.get(key)
  return (e && valueOf(key, e)) ?? saved(key)
}
const isEmpty = (v) => v == null || v === '' || (Array.isArray(v) && !v.length)

// ---------- how a value reads ----------
const decimalSign = () => new Intl.NumberFormat(lang).formatToParts(1.5).find((p) => p.type === 'decimal').value
/** For people: `1,057.8`. */
function pretty(key, v) {
  const { type } = fieldOf(key) ?? {}
  if (isEmpty(v)) return ''
  if (type === 'port') return v.label ?? v.name ?? String(v)
  if (type === 'anchorages') return v.map((x) => x.place).join(', ')
  if (type === 'num') return Number.isFinite(Number(v)) ? num(v) : String(v)
  if (type === 'pick' || type === 'yes') return optionText(v)
  return String(v)
}
/** For the field a person is in: no signs between the thousands. */
const bare = (key, v) => fieldOf(key).type === 'num' ? String(v).replace('.', decimalSign()) : String(v)
const noSide = (v) => v.replace(/[NSEW]$/, '')
/** What stands in the field: { text } or { day, time }. */
function shown(key) {
  const e = REP.typed.get(key)
  const { type } = fieldOf(key)
  const v = e && 'value' in e ? e.value : saved(key)
  if (e && !('value' in e)) return e
  if (type === 'time') return { day: v.includes(' ') ? v.slice(0, 10) : '', time: v.split(' ').at(-1) }
  if (type === 'lat' || type === 'lon') return { text: noSide(v) }
  if (type === 'num') return { text: isEmpty(v) ? '' : REP.at === key ? bare(key, v) : pretty(key, v) }
  return { text: v ?? '' }
}

// ---------- typing ----------
/** Takes what the person did. `now`: it is finished, such as a choice from a list. */
function edit(key, patch, now = false) {
  if (!canEdit(key)) return
  const e = { base: REP.typed.get(key)?.base ?? saved(key), sent: REP.typed.get(key)?.sent, ...('value' in patch ? {} : shownText(key)), ...patch }
  REP.typed.set(key, e)
  delete REP.errors[key]
  clearTimeout(REP.timer)
  if (now) return settle(key)
  const s = REP
  REP.timer = setTimeout(() => { if (REP === s) for (const k of [...s.typed.keys()]) settle(k, true) }, 800)
}
const shownText = (key) => { const { text, day, time } = shown(key); return fieldOf(key).type === 'time' ? { day, time } : { text } }
/** A pause in the middle of `34-12.5` or `12:` is not the end of it. */
function isWhole(key, e) {
  const { type } = fieldOf(key)
  const whole = (time) => /^\d{1,2}:\d\d$|^\d{4}$/.test(time.trim())
  if (type === 'anchorages') return e.value.every((x) => !('downDay' in x) || [x.downTime, x.upTime].every((v) => !v.trim() || whole(v)))
  if ('value' in e) return true
  if (type === 'time') return whole(e.time)
  if (type === 'lat' || type === 'lon') return /[NSEW]$/i.test(e.text.trim())
  if (type === 'span') return /:\d\d$/.test(e.text)
  return true
}
/** Sends the field when there is something to send. `paused`: the person is still in it. */
function settle(key, paused = false) {
  const e = REP.typed.get(key)
  if (!e || (paused && !isWhole(key, e))) return
  const v = valueOf(key, e)
  if (v === undefined) { if (!paused) REP.errors[key] = 'bad.time'; return paint() }
  if (e.sent === undefined && !(key in REP.clash) && same(key, v, e.base)) {
    if (!paused && !(fieldOf(key).type === 'anchorages' && e.value.some((x) => !anchorHas(x)))) REP.typed.delete(key)
    return paint()
  }
  if (key in REP.clash || e.refused === JSON.stringify(v)) return
  e.ready = true
  flush(REP)
}

const canEdit = (key) => REP.r.editable && !REP.r.deleted && !REP.r.locked.includes(key)
/** What every field has: its name, its place in the report and what is wrong with it. */
function common(key, more = {}) {
  const on = notes(key)
  const pair = more['data-pair'] ?? key
  return {
    id: idOf(key), 'data-key': key, 'data-pair': pair, autocomplete: 'off', spellcheck: 'false', readOnly: !canEdit(key), 'aria-invalid': on.level === 'stop' ? true : null, 'aria-describedby': on.lines.length ? `m-${idOf(key)}` : null,
    onfocus: (e) => {
      const first = REP.at !== key
      REP.at = key
      if (first && fieldOf(key).type === 'num' && !REP.typed.has(key)) {
        const text = shown(key).text
        if (e.target.value !== text) { e.target.value = text; e.target.select() }
      }
    },
    onblur: (e) => {
      if (!e.target.isConnected || e.relatedTarget?.dataset?.pair === pair) return
      REP.at = null
      settle(key)
      paint()
    },
    ...more,
  }
}
/** Enter goes on to the next field, past the dates: a time alone is enough. */
function onward(e) {
  if (e.key !== 'Enter' || e.isComposing || e.defaultPrevented || e.metaKey || e.ctrlKey) return
  e.preventDefault()
  const all = [...byId('sheet').querySelectorAll('input[data-key], select[data-key], textarea[data-key]')].filter((x) => !x.readOnly && !x.disabled)
  const here = all.findIndex((x) => x === e.target || x.dataset.pair === e.target.dataset.pair)
  if (all[here + 1]) { all[here + 1].focus(); all[here + 1].matches('input[type=text]') && all[here + 1].select() }
  else e.target.blur()
}

// ---------- what is wrong with a field ----------
/** { level, lines: [{ level, text, node }] } */
function notes(key) {
  const lines = []
  const { errors, clash, r } = REP
  if (errors[key]) lines.push({ level: 'stop', text: t(errors[key]) })
  if (key in clash) lines.push({ level: 'look', text: t('report.clash', { value: pretty(key, clash[key]) || t('c.none') }), acts: [[t('report.mine'), () => solve(key, true)], [t('report.theirs'), () => solve(key, false)]] })
  for (const c of r.checks) if (c.key === key && !c.accepted) lines.push({ level: c.level, text: c.text, check: true })
  if (!lines.length && REP.tried && r.missing.includes(key)) lines.push({ level: 'stop', text: t('check.missing', { field: labelOf(key) }), named: true })
  return { lines, level: lines.some((l) => l.level === 'stop') ? 'stop' : lines[0]?.level ?? '' }
}
const message = (key, name = '') => {
  const { lines } = notes(key)
  return lines.length ? h('div', { class: 'msg', id: `m-${idOf(key)}` }, lines.map((l) => h('p', { class: l.level }, name && !l.named && `${name}: `, l.text, l.acts?.map(([text, act]) => btn(text, act, { cls: 'mini' }))))) : null
}
/** The person chose between their own value and the one from elsewhere. */
function solve(key, mine) {
  const e = REP.typed.get(key)
  delete REP.clash[key]
  if (!mine || !e) { REP.typed.delete(key); return paint() }
  Object.assign(e, { base: saved(key), sent: undefined })
  settle(key)
  paint()
}

// ---------- drawing a field ----------
const isAuto = (key) => canEdit(key) && REP.r.auto.includes(key) && !REP.typed.has(key) && !isEmpty(saved(key))
function needed(f) {
  if (!f.need_on?.includes(REP.kind)) return false
  const port = REP.kind === 'noon' && known('place') === 'port'
  return f.need === 'yes' || (f.need === 'port' ? port : !port)
}
const nameLine = (f, more) => h('label', { for: idOf(f.key) }, h('span', {}, labelOf(f.key), needed(f) && canEdit(f.key) ? ' *' : ''), isAuto(f.key) && h('i', {}, t('c.auto')), more)
const box = (key, cls, ...inside) => h('div', { class: `in ${cls} ${canEdit(key) ? '' : 'locked'} ${notes(key).level}`.replace(/\s+/g, ' ').trim() }, inside)
const cellOf = (f, body, { wide = '', under = null, name = nameLine(f) } = {}) => h('div', { class: `cell ${wide}`.trim(), 'data-id': f.key }, name, body, h('div', { class: 'under' }, message(f.key), under))

const typedInput = (key, props = {}) => h('input', { ...common(key), type: 'text', value: shown(key).text, oninput: (e) => { if (e.target.value !== shown(key).text) edit(key, { text: e.target.value }) }, onkeydown: onward, ...props })
function choices(key, all, props = {}) {
  const now = known(key)
  const { onfocus, onblur, readOnly, ...rest } = common(key)
  return h('select', { ...rest, disabled: readOnly, onkeydown: onward, onchange: (e) => edit(key, { text: e.target.value }, true), ...props },
    [...new Set([...(now && fieldOf(key).type === 'offset' ? [] : ['']), ...all, now])].map((v) => h('option', { value: v, selected: v === now }, v === '' ? t('c.none') : optionText(v))))
}
const unitOf = (f) => f.unit ? raw(`unit.${f.unit}`) || '' : ''
/** Two fields for one moment. The date can stay empty: the server finds it. */
function moment(key, name = labelOf(key)) {
  const { day, time } = shown(key)
  const props = common(key)
  const step = (e) => {
    const by = { ArrowUp: 1, ArrowDown: -1 }[e.key]
    if (!by) return onward(e)
    const d = new Date(`${dayText(e.target.value || saved(key).slice(0, 10), anyDay())}T00:00:00Z`)
    if (Number.isNaN(+d)) return
    e.preventDefault()
    d.setUTCDate(d.getUTCDate() + by)
    e.target.value = d.toISOString().slice(0, 10)
    edit(key, { day: e.target.value })
  }
  return [
    box(key, 'day', h('input', { ...props, id: `${idOf(key)}-day`, 'data-key': null, 'data-day': key, type: 'text', value: day, 'aria-label': `${name} ${t('report.date')}`, onkeydown: step, oninput: (e) => { if (e.target.value !== shown(key).day) edit(key, { day: e.target.value }) } })),
    box(key, 'clock', h('input', { ...props, type: 'text', value: time, 'aria-label': `${name} ${t('report.time')}`, onkeydown: onward, oninput: (e) => { if (e.target.value !== shown(key).time) edit(key, { time: e.target.value }) } })),
  ]
}
function side(key, letters) {
  const now = sideOf(key) ?? letters[0]
  return h('button', { type: 'button', disabled: !canEdit(key), 'aria-label': `${labelOf(key)} ${now}`, onclick: () => {
    const text = shownText(key).text
    REP.sides[key] = letters[1 - letters.indexOf(now)]
    if (text.trim()) edit(key, { text: text.replace(/[NSEW]$/i, '') }, true)
    paint()
  } }, now)
}
/** A field of any type with its name above it. */
function cell(f) {
  const { key, type } = f
  if (type === 'port') return cellOf(f, portBox(f))
  if (type === 'time') return key === 'eta' ? etaCell(f) : cellOf(f, h('div', { class: 'moment' }, moment(key)))
  if (type === 'yes') return h('div', { class: 'cell tick' }, h('span'), h('label', { class: 'check' }, h('input', { ...common(key), type: 'checkbox', disabled: !canEdit(key), checked: known(key) === 'yes', onchange: (e) => edit(key, { text: e.target.checked ? 'yes' : '' }, true) }), labelOf(key)), h('div', { class: 'under' }, message(key)))
  if (key === 'place') return cellOf(f, placeBox(f))
  if (type === 'pick' || type === 'offset') return cellOf(f, box(key, 'pick', choices(key, type === 'offset' ? SPEC.offsets : f.options)))
  if (type === 'lat' || type === 'lon') return cellOf(f, box(key, 'num', typedInput(key), side(key, type === 'lat' ? 'NS' : 'EW')))
  if (key === 'cargo') return cellOf(f, box(key, 'num', typedInput(key), choices('cargo_unit', fieldOf('cargo_unit').options, { 'aria-label': labelOf('cargo_unit') })))
  if (type === 'num' || type === 'span') return cellOf(f, box(key, 'num', typedInput(key), unitOf(f) && h('u', {}, unitOf(f))))
  return cellOf(f, box(key, '', typedInput(key, { maxlength: f.max_len })))
}
/** Three words side by side: which one is chosen changes the fields below. */
function placeBox(f) {
  const { onfocus, onblur, readOnly, autocomplete, spellcheck, ...props } = common(f.key)
  const now = known(f.key)
  const move = (e) => {
    const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]
    if (!by) return
    e.preventDefault()
    const all = f.options
    const next = all[(all.indexOf(now) + by + all.length) % all.length]
    edit(f.key, { text: next }, true)
    e.currentTarget.children[all.indexOf(next)].focus()
  }
  return h('div', { ...props, class: `three ${notes(f.key).level}`.trim(), role: 'radiogroup', 'aria-label': labelOf(f.key), onkeydown: move },
    f.options.map((v, i) => h('button', { type: 'button', role: 'radio', 'aria-checked': v === now, tabindex: v === now || (!now && !i) ? '0' : '-1', disabled: readOnly, onclick: () => { edit(f.key, { text: v }, true); paint() } }, optionText(v))))
}
function etaCell(f) {
  const hint = REP.r.eta_hint
  return cellOf(f, h('div', { class: 'moment eta' }, moment('eta'), box('eta_offset', 'pick', choices('eta_offset', SPEC.offsets, { 'aria-label': labelOf('eta_offset') }))), {
    wide: 'w2',
    under: hint && hint !== known('eta') && canEdit('eta') && h('button', { type: 'button', class: 'hint', onclick: () => fill([{ key: 'eta', to: hint }]) }, t('report.eta_hint', { when: whenLong({ local: hint.replace(' ', 'T') }) })),
  })
}

// ---------- ports ----------
/** The list under the port field that is open: { key, rows, at, country, countries, q }. */
let PORTS = null
const portText = (v) => v ? v.label ?? v.name : ''
const portNow = (key) => REP.typed.get(key)?.value ?? saved(key)
function portBox(f) {
  const { key } = f
  const { onfocus, onblur, ...props } = common(key)
  const open = PORTS?.key === key
  const v = known(key)
  return box(key, 'harbour', h('input', {
    ...props, type: 'text', role: 'combobox', 'aria-expanded': open, 'aria-controls': 'ports', 'aria-autocomplete': 'list', 'aria-activedescendant': open && PORTS.rows.length ? `port-${PORTS.at}` : null, placeholder: canEdit(key) ? t('port.find') : null,
    value: REP.looking?.key === key ? REP.looking.text : portText(portNow(key)),
    onfocus: () => { REP.at = key }, onclick: (e) => { if (!PORTS && canEdit(key)) { e.target.select(); findPorts(key, '') } },
    oninput: (e) => { if (e.target.value === (REP.looking?.text ?? portText(portNow(key)))) return; REP.looking = { key, text: e.target.value }; findPorts(key, e.target.value.trim()) },
    onkeydown: (e) => portKeys(e, key),
    onblur: (e) => { if (!e.target.isConnected || byId('ports-pop')?.contains(e.relatedTarget)) return; REP.at = null; leavePort(key) },
  }), v?.code && h('u', {}, v.code))
}
let portTurn = 0
async function findPorts(key, q, country = PORTS?.key === key ? PORTS.country : '') {
  if (!canEdit(key)) return
  const mine = ++portTurn
  PORTS = { key, rows: [], at: 0, countries: PORTS?.countries ?? [], ...(PORTS?.key === key ? PORTS : {}), q, country }
  const out = await call('ports', { q, country, ship: REP.args.ship }).catch((e) => { sayError(e); return null })
  if (mine !== portTurn || !out || !REP || !PORTS) return
  const typed = REP.looking?.text.trim()
  PORTS.countries = out.countries
  PORTS.rows = [...out.rows, ...(typed ? [{ code: null, name: typed, asIs: true }] : [])]
  PORTS.at = 0
  drawPorts()
  paint()
}
function portKeys(e, key) {
  if (e.isComposing) return
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
  if (step) {
    e.preventDefault()
    if (!PORTS) return findPorts(key, REP.looking?.text.trim() ?? '')
    if (PORTS.rows.length) PORTS.at = (PORTS.at + step + PORTS.rows.length) % PORTS.rows.length
    drawPorts()
    e.target.setAttribute('aria-activedescendant', `port-${PORTS.at}`)
  } else if (e.key === 'Escape' && (PORTS || REP.looking)) { e.preventDefault(); endLooking(key, portNow(key)); paint() }
  else if ((e.key === 'Enter' || e.key === 'Tab') && PORTS?.rows.length && (REP.looking?.text.trim() || e.key === 'Enter')) { choosePort(key, PORTS.rows[PORTS.at]); onward(e) }
  else onward(e)
}
/** Ends the search. The field shows its port at once: drawing it again keeps the letters that stand in it. */
function endLooking(key, port) {
  REP.looking = null
  closePorts()
  const field = inputOf(key)
  if (field) field.value = portText(port)
}
function choosePort(key, row) {
  endLooking(key, row)
  edit(key, { value: row && { code: row.code, name: row.name, label: row.label ?? row.name } }, true)
  paint()
}
/** Out of the field with the mouse: what was typed counts, as the port it names or as it is. */
function leavePort(key) {
  const text = REP.looking?.text.trim()
  const rows = PORTS?.rows ?? []
  if (text === undefined) closePorts()
  else choosePort(key, text ? rows.find((r) => [r.name, r.label, r.code].some((x) => x?.toLowerCase() === text.toLowerCase())) ?? { code: null, name: text } : null)
  paint()
}
function closePorts() {
  portTurn++
  PORTS = null
  byId('ports-pop')?.remove()
}
function drawPorts() {
  const { key, rows, at, country: chosen, countries, q } = PORTS
  const field = inputOf(key)
  if (!field) return closePorts()
  const back = () => inputOf(key)?.focus()
  const pop = h('div', { class: 'pop ports', id: 'ports-pop', onmousedown: (e) => {
    // WebKit does not focus a list that is pressed: the port field would think it was left.
    if (e.target.closest('select')) e.target.closest('select').focus()
    else e.preventDefault()
  }, onkeydown: (e) => { if (e.key === 'Escape') { e.preventDefault(); endLooking(key, portNow(key)); back(); paint() } },
    onfocusout: (e) => { if (e.target.isConnected && !byId('ports-pop')?.contains(e.relatedTarget) && e.relatedTarget !== inputOf(key)) leavePort(key) } },
  h('div', { class: 'ports-top' }, h('span', {}, q ? '' : t('port.recent')), h('select', { 'aria-label': t('port.any'), onchange: (e) => { findPorts(key, REP.looking?.text.trim() ?? '', e.target.value); back() } },
    ['', ...countries].map((c) => h('option', { value: c, selected: c === chosen }, c ? country(c) : t('port.any'))))),
  h('div', { role: 'listbox', id: 'ports', 'aria-label': t('port.find') }, rows.map((r, i) => h('button', { type: 'button', role: 'option', id: `port-${i}`, tabindex: '-1', 'aria-selected': i === at, onclick: () => choosePort(key, r) },
    r.asIs ? h('span', { class: 'as-is' }, t('port.as_is', { name: r.name })) : [h('b', {}, r.label ?? r.name), h('span', {}, r.label && r.label !== r.name ? r.name : ''), h('small', {}, country(r.country)), h('code', {}, r.code)]))),
  !isEmpty(saved(key)) && h('button', { type: 'button', class: 'clear', tabindex: '-1', onclick: () => choosePort(key, null) }, svg('x', 14), t('port.clear')))
  byId('ports-pop')?.replaceWith(pop) ?? document.body.append(pop)
  if (!pop.isConnected) document.body.append(pop)
  const b = field.closest('.in').getBoundingClientRect()
  const wide = Math.min(Math.max(b.width, 340), innerWidth - 16)
  Object.assign(pop.style, { width: `${wide}px`, left: `${Math.max(8, Math.min(b.left, innerWidth - wide - 8))}px` })
  const below = innerHeight - b.bottom - 12
  const up = below < 220 && b.top > below
  pop.style.maxHeight = `${Math.min(380, up ? b.top - 12 : below)}px`
  Object.assign(pop.style, up ? { bottom: `${innerHeight - b.top + 4}px` } : { top: `${b.bottom + 4}px` })
  pop.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' })
}

// ---------- anchorages ----------
const halves = (x) => /^\d{4}-\d\d-\d\d /.test(x) ? [x.slice(0, 10), x.slice(11)] : ['', x ?? '']
const anchorRow = (x) => { const [downDay, downTime] = halves(x.down); const [upDay, upTime] = halves(x.up); return { place: x.place, downDay, downTime, upDay, upTime, hadDown: !!x.down, hadUp: !!x.up } }
const anchorHas = (x) => [x.place, x.downTime, x.upTime].some((v) => v.trim())
/** A date that was typed without its time. Where a time stood before, the person has taken it away. */
const anchorOpen = (x) => 'downDay' in x && ((x.downDay.trim() && !x.downTime.trim() && !x.hadDown) || (x.upDay.trim() && !x.upTime.trim() && !x.hadUp))
const anchorSent = (x) => 'downDay' in x ? { place: x.place.trim(), down: timeText(x.downDay, x.downTime, anyDay()), up: timeText(x.upDay, x.upTime, anyDay()) } : plainAnchor(x)
const anchorRows = () => (REP.typed.get('anchorages')?.value ?? saved('anchorages')).map((x) => 'downDay' in x ? x : anchorRow(x))
function anchorages(f) {
  const { key } = f
  const rows = anchorRows()
  const put = (i, patch, now) => edit(key, { value: anchorRows().map((x, n) => n === i ? { ...x, ...patch } : x) }, now)
  const { id, onfocus, onblur, ...props } = common(key)
  const one = (i, part, name, cls) => box(key, cls, h('input', { ...props, id: `anchor-${i}-${part}`, 'data-key': `${key}.${i}.${part}`, 'data-pair': key, type: 'text', value: rows[i][part], 'aria-label': name, placeholder: part === 'place' ? t('report.anchor_place') : null, onkeydown: onward,
    onfocus: () => { REP.at = key }, onblur: (e) => { if (!e.target.isConnected || e.relatedTarget?.dataset?.pair === key) return; REP.at = null; settle(key) },
    oninput: (e) => { if (e.target.value !== anchorRows()[i]?.[part]) put(i, { [part]: e.target.value }) } }))
  const pair = (i, part) => { const name = t(`f.anchor_${part}`); return h('div', { class: 'leg-time' }, h('small', {}, name), one(i, `${part}Day`, `${name} ${t('report.date')}`, 'day'), one(i, `${part}Time`, `${name} ${t('report.time')}`, 'clock')) }
  return [
    rows.length > 0 && h('ol', { class: 'anchors' }, rows.map((x, i) => h('li', {}, one(i, 'place', t('report.anchor_place'), 'place'), pair(i, 'down'), pair(i, 'up'),
      canEdit(key) ? icoBtn('x', t('report.anchor_remove', { n: i + 1 }), () => { edit(key, { value: anchorRows().filter((_, n) => n !== i) }, true); paint() }) : h('span')))),
    message(key),
    canEdit(key) && rows.length < 20 && btn(t('report.anchor_add'), () => {
      edit(key, { value: [...anchorRows(), anchorRow({ place: '', down: '', up: '' })] })
      paintNow()
      byId(`anchor-${rows.length}-place`)?.focus()
    }, { icon: 'plus', cls: 'bare add', id: 'anchor-add' }),
  ]
}

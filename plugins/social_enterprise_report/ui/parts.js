// What every screen of the report is made of: pictures, values as people read them, fields that save by themselves, tables that are
// typed in, and the one box that opens over the screen.

// ---------- what everything is drawn from ----------
/** `state` of the server, and `report` of the open one. */
let S = null
let R = null
/** What only the screen knows. `at`: home, a tab, check, preview or plan. `id`: the open report. */
const U = { at: 'home', id: null, active: true, saving: 0, savedAt: 0, failed: [], thousand: false, picked: {}, help: {}, passed: false, level: '', evidence: null }
/** What each tab draws, and what it reads besides the report. */
const TABS = {}
const AFTER = {}

// ---------- pictures ----------
const PATHS = {
  left: 'm15 18-6-6 6-6', right: 'm9 18 6-6-6-6', up: 'M12 3v12|m7 8 5-5 5 5|M5 21h14', down: 'M12 3v12|m7 10 5 5 5-5|M5 21h14', plus: 'M12 5v14M5 12h14', check: 'm5 12 5 5L20 7', x: 'M18 6 6 18M6 6l12 12',
  bang: 'M12 5v9M12 19v.1', ask: 'M9 8a3 3 0 1 1 4 3c-1 .5-1 1-1 2.5M12 19v.1', ring: 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14z', more: 'M5 12h.1M12 12h.1M19 12h.1', spark: 'M12 3l2 6 6 3-6 3-2 6-2-6-6-3 6-3z',
  file: 'M14 3H6v18h12V7z|M14 3v4h4', trash: 'M4 7h16|M9 7V4h6v3|M6 7l1 13h10l1-13', pen: 'M4 20h4L20 8l-4-4L4 16z', off: 'M6 12h12',
}
function icon(name, size = 16, width = 1.9) {
  const NS = 'http://www.w3.org/2000/svg'
  const svg = document.createElementNS(NS, 'svg')
  for (const [k, v] of Object.entries({ width: size, height: size, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': width, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' })) svg.setAttribute(k, v)
  for (const d of PATHS[name].split('|')) svg.appendChild(document.createElementNS(NS, 'path')).setAttribute('d', d)
  return h('span', { class: 'ico', 'aria-hidden': 'true' }, svg)
}
const btn = (label, onclick, cls = '', attrs = {}) => h('button', { type: 'button', class: `btn ${cls}`, onclick, ...attrs }, label)
const icoBtn = (name, label, onclick, attrs = {}) => h('button', { type: 'button', class: 'icon', 'aria-label': label, title: label, onclick, ...attrs }, icon(name))
const linkBtn = (label, onclick, attrs = {}) => h('button', { type: 'button', ...attrs, class: `link ${attrs.class ?? ''}`, onclick }, label)
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const pill = (text, cls = '') => h('span', { class: `pill ${cls}` }, text)
const MARKS = { full: 'check', fix: 'bang', look: 'ask', blank: 'ring', free: 'ring', off: 'off' }
const state = (level, text = t(`state.${level}`)) => h('span', { class: `state ${level}` }, icon(MARKS[level], 14, 2.6), text)

// ---------- values as people read them ----------
const NONE = '—'
const minus = (s) => s.replace('-', '−')
const won = (n) => (n == null ? NONE : minus(comma(n)))
const one = (n) => minus(new Intl.NumberFormat(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(n / 10))
const pct = (n) => (n == null ? NONE : `${one(n)}%`)
const hours = (n) => (n == null ? NONE : one(n))
const share = (n) => (n == null ? NONE : `${new Intl.NumberFormat(lang, { maximumFractionDigits: 2 }).format(n / 100)}%`)
const asDate = (s) => { const [y, m, d] = String(s).split('-').map(Number); return new Date(y, m - 1, d) }
const dateText = (s, short = false) => (s ? new Intl.DateTimeFormat(lang, short ? { month: 'long', day: 'numeric' } : { year: 'numeric', month: 'long', day: 'numeric' }).format(asDate(s)) : NONE)
const monthName = (m, width = 'short') => new Intl.DateTimeFormat(lang, { month: width }).format(new Date(2026, m - 1, 1))
const code = (set, name) => (name == null || name === '' ? NONE : t(`code.${set}.${name}`))
const codeList = (set, but = []) => Object.keys(raw(`code.${set}`) ?? {}).filter((k) => !but.includes(k)).map((k) => [k, code(set, k)])
const label = (key) => t(`f.${key}`)
/** The name in the official form, for people who read the screen in another language. */
const official = (key) => S?.ko?.[key] ?? null
const val = (key) => R?.fields[key]?.v ?? null
const daysText = (n) => (n == null ? '' : n === 0 ? t('due.today') : n > 0 ? `D-${n}` : t('due.over', { n: -n }))

// ---------- values as people type them ----------
const mark = (type) => new Intl.NumberFormat(lang, { useGrouping: 'always' }).formatToParts(1234567.8).find((p) => p.type === type)?.value
/** A whole number with the marks of this language. NaN when a mark could be either of the two: 60.000 is no 60. */
function whole(s) {
  if (/^\d+$/.test(s)) return Number(s)
  // Two groups of three say themselves what the mark is.
  if (/^\d{1,3}([.,])\d{3}(\1\d{3})+([.,]0{1,2})?$/.test(s)) return Number(s.replace(/[.,]0{1,2}$/, '').replace(/[.,]/g, ''))
  if (mark('decimal') === '.') return /^\d{1,3}\.000$/.test(s) || !/^\d[\d,]*(\.0+)?$/.test(s) ? NaN : Number(s.replace(/,/g, ''))
  const groups = mark('group') === '.' ? /^[1-9]\d*(\.\d{3,})*(,0{1,2})?$/ : /^\d+(,0{1,2})?$/
  return groups.test(s) ? Number(s.replace(/,0+$/, '').replace(/\./g, '')) : NaN
}
/** Won from "1,000,000원", "△500", "(500)" and "-500". NaN when it is not an amount. */
function money(text) {
  const s = String(text).replace(/[\s원₩]/g, '').replace(/^krw/i, '')
  if (!s) return null
  const [, inside, sign, plain] = /^(?:\((.+)\)|([-−–△▲]?)(.+))$/.exec(s) ?? []
  const n = whole(inside ?? plain ?? '')
  return n && (inside != null || sign) ? -n : n
}
/** `by`: how many parts of one are kept. */
function decimal(text, by) {
  const s = String(text).replace(/[\s%]/g, '')
  if (!s) return null
  if (mark('decimal') === ',') return /^\d+([.,]\d+)?$/.test(s) ? Math.round(Number(s.replace(',', '.')) * by) : NaN
  return /^(\d+|\d{1,3}(,\d{3})+)(\.\d+)?$/.test(s) ? Math.round(Number(s.replace(/,/g, '')) * by) : NaN
}
function count(text) {
  const s = String(text).replace(/\s/g, '')
  return !s ? null : s.includes(',') && mark('decimal') === '.' && !/^\d{1,3}(,\d{3})+$/.test(s) ? NaN : whole(s)
}
const ungrouped = (n) => new Intl.NumberFormat(lang, { useGrouping: false, maximumFractionDigits: 2 }).format(n)
const READ = {
  money: [money, (n) => comma(n), 'bad.amount'],
  int: [count, (n) => String(n), 'bad.number'],
  share: [(s) => decimal(s, 100), (n) => ungrouped(n / 100), 'bad.number'],
  hours: [(s) => decimal(s, 10), (n) => ungrouped(n / 10), 'bad.number'],
}

// ---------- what is typed and not saved yet ----------
const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)
/** Where a value belongs, as `data-hold` of its field: a field or a cell of a report. In a box it begins with `box/`. */
const placeOf = (key, id = U.id) => `${id}/${key}`
const cellOf = (line, key, id = U.id) => `${id}/line${line}/${key}`
/** What could not be read or saved, by place: `{ text, why }`. It is in its field again whenever the screen is drawn. */
const HELD = new Map()
/** The value a field had when the person began to type, by place. The field itself may have been drawn anew since. */
const BEGAN = new Map()
/** What this screen saved last, by place: going over that is no clash with somebody else. */
const OWN = new Map()
function showHeld(root = document) {
  for (const el of root.querySelectorAll('[data-hold]')) {
    const held = HELD.get(el.dataset.hold)
    if (held) { if (el !== document.activeElement) el.value = held.text; wrongAt(el, held.why, held.text) }
  }
}
addEventListener('input', ({ target: el }) => { const at = el.dataset?.hold; if (at && el.was !== undefined && !BEGAN.has(at)) BEGAN.set(at, el.was) }, true)
function beganWith(el, now) {
  const at = el.dataset.hold
  const was = BEGAN.has(at) ? BEGAN.get(at) : el.was
  BEGAN.delete(at)
  el.was = now
  return was
}
/** What a wrong value says, under the field it is in. */
function wrongAt(field, text, typed = field.value) {
  field.setAttribute('aria-invalid', String(!!text))
  const box = field.closest('.field, td, .in-line') ?? field.parentElement
  box.querySelector(':scope > .wrong')?.remove()
  if (text) box.append(h('p', { class: 'wrong', role: 'alert' }, text))
  const at = field.dataset.hold
  if (at) text ? HELD.set(at, { text: typed, why: text }) : HELD.delete(at)
}
/**
 * One field for a value. `kind`: text, long, money, int, share, hours, date, flag, or `code:<set>` (`options` in place of a set).
 * `onchange(value, field, was)` gets the value, `null` for empty, when the person leaves the field, and what it was when they began.
 * `hold`: the place of the value. What cannot be read stays in the field with the reason.
 */
function inputFor(kind, value, onchange, { options, big, hold = null, ...attrs } = {}) {
  const give = (v, el) => onchange(v, el, beganWith(el, v))
  const el = fieldFor(kind, value, give, options, big, { ...attrs, 'data-hold': ['flag', 'date'].includes(kind) ? null : hold })
  el.was = value ?? null
  return el
}
function fieldFor(kind, value, onchange, options, big, attrs) {
  if (kind === 'flag') return h('input', { type: 'checkbox', checked: value === true, onchange: (e) => onchange(e.target.checked, e.target), ...attrs })
  if (kind.startsWith('code:') || kind === 'code') {
    const list = options ?? codeList(kind.slice(5))
    const el = h('select', { onchange: (e) => onchange(e.target.value || null, e.target), ...attrs }, h('option', { value: '' }, t('pick')), list.map(([v, l]) => h('option', { value: v }, l)))
    el.value = value ?? ''
    return el
  }
  if (kind === 'long') return h('textarea', { rows: 4, value: value ?? '', onchange: (e) => onchange(e.target.value.trim() || null, e.target), ...attrs })
  if (kind === 'date') return h('input', { type: 'date', max: '2200-12-31', value: value ?? '', onchange: (e) => { if (e.target.validity.badInput) return wrongAt(e.target, t('bad.date')); wrongAt(e.target, ''); onchange(e.target.value || null, e.target) }, ...attrs })
  const read = READ[kind]
  if (!read) return h('input', { type: 'text', value: value ?? '', onchange: (e) => onchange(e.target.value.trim() || null, e.target), ...attrs })
  const [parse, show, bad] = read
  return h('input', { type: 'text', inputmode: kind === 'money' ? 'text' : 'decimal', class: 'num', autocomplete: 'off', value: value == null ? '' : show(value),
    onpaste: (e) => {
      // A table in thousands of won.
      if (!U.thousand || !big) return
      const n = parse(e.clipboardData.getData('text'))
      if (!Number.isFinite(n)) return
      e.preventDefault()
      e.target.value = comma(n * 1000)
      e.target.dispatchEvent(new Event('change', { bubbles: true }))
    },
    onchange: (e) => {
      const n = parse(e.target.value)
      if (Number.isNaN(n)) return wrongAt(e.target, t(bad))
      wrongAt(e.target, '')
      if (n !== null) e.target.value = show(n)
      onchange(n, e.target)
    }, ...attrs })
}

// ---------- saving ----------
let queue = Promise.resolve()
/** Until the screen has what was saved, also when it was being read already. */
async function caughtUp() {
  await refresh()
  while (refreshing) await new Promise((r) => setTimeout(r, 20))
}
/** What did not get through in the open report. */
const failures = () => U.failed.filter((f) => f.id === U.id)
/**
 * Does `work(id)` with the report that is open now, then reads the report again. What went wrong stays on the screen with a way to try it again.
 * `quiet`: the caller says it. `at`: the place of the value that is saved.
 */
function change(work, { quiet = false, at = null, id = U.id } = {}) {
  U.saving++
  drawSaved()
  const settled = () => { U.failed = U.failed.filter((f) => f.id !== id || f.at !== at) }
  const run = queue.then(async () => {
    try {
      const out = await work(id)
      settled()
      if (HELD.delete(at)) BEGAN.delete(at)
      U.savedAt = Date.now()
      return out
    } catch (e) {
      const key = String(e?.message ?? e)
      if (key.includes('error.no_report') && id === U.id) { await lost(); throw e }
      settled()
      // What a person typed wrong is said where it was typed; what did not get through is offered again.
      if (!/bad\.|error\.(?!storage|failed)/.test(key)) U.failed.push({ id, at, work })
      if (HELD.has(at)) HELD.get(at).why = errorText(e)
      if (!quiet) sayError(e)
      throw e
    } finally {
      U.saving--
      drawSaved()
    }
  })
  queue = run.then(caughtUp, () => draw())
  return run
}
function retry() {
  const mine = failures()
  U.failed = U.failed.filter((f) => !mine.includes(f))
  for (const f of mine) change(f.work, f).catch(() => {})
}
/** For a press on a button: the person was told already. */
const act = (work) => () => change(work).catch(() => {})
/** Says under a field why its value was not saved. The field may have been drawn anew since. */
function refuse(field, was, e) {
  if (!field) return sayError(e)
  wrongAt(field, errorText(e))
  const at = field.dataset.hold
  if (at) BEGAN.set(at, was)
  if (!field.isConnected) at ? showHeld() : sayError(e)
}

/** `line.set` and the others when somebody else was faster: the two values, and which one stays. */
function clashNote(now, keep, mine) {
  return h('div', { class: 'clash', role: 'alert' }, h('span', {}, t('clash.now', { now })), btn(t('clash.theirs'), keep), btn(t('clash.mine'), mine))
}

/** What the person typed and could not be saved because somebody else changed it, by place. */
const CLASH = {}
/** The note about it. `kind`: of the value. */
function clashOf(key, kind) {
  const at = placeOf(key)
  const c = CLASH[at]
  return c && clashNote(shown(kind, c.now), () => { delete CLASH[at]; refresh() }, () => { delete CLASH[at]; saveField(key, c.mine, null, c.now) })
}
/** `was`: what the person saw when they began. */
function saveField(key, value, field, was = val(key)) {
  const at = placeOf(key)
  if (same(value, was) && R.fields[key]?.origin !== 'last') {
    U.failed = U.failed.filter((f) => f.at !== at)
    drawSaved()
    if (HELD.delete(at) || !same(val(key), value)) draw()
    return
  }
  const text = field?.value
  return change(async (id) => {
    let out = await call('field.set', { id, key, was, value })
    if ('clash' in out && OWN.has(at) && same(OWN.get(at), out.clash)) out = await call('field.set', { id, key, was: out.clash, value })
    if ('clash' in out) CLASH[at] = { mine: value, now: out.clash }
    else { delete CLASH[at]; OWN.set(at, out.value); if (field) TYPED.saved(field, text) }
    return out
  }, { quiet: !!field, at }).catch((e) => refuse(field, was, e))
}
const shown = (kind, v) => (v == null ? t('empty') : kind === 'money' ? won(v) : kind === 'date' ? dateText(v) : kind === 'hours' ? hours(v) : kind === 'share' ? share(v) : kind.startsWith('code:') ? code(kind.slice(5), v) : kind === 'flag' ? code('yes_no', v ? 'yes' : 'no') : String(v))

/** The little line under a field: where it came from, or what is missing. */
function originOf(key) {
  const f = R.fields[key]
  if (f?.origin === 'last') return h('span', { class: 'last' }, t('last.mark'), linkBtn(t('last.keep'), act((id) => call('keep', { id, keys: [key] })), { 'aria-label': `${label(key)}: ${t('last.keep')}` }))
  return null
}
const isBlank = (key) => R.checks.some((k) => k.level === 'blank' && k.field === key)
/**
 * A field of the report with its name. `type`: a kind of `inputFor`. `lent`: written as it is in the certificate. `wide`: the whole row.
 * `after`: more nodes under it. It saves when the person leaves it, with `save` in place of `saveField`.
 */
function fieldBox(key, { type = 'text', lent = false, wide = false, hint = null, options, name = label(key), after = [], save = saveField, private: secret = false, ...attrs } = {}) {
  const field = inputFor(type, val(key), (v, el, was) => save(key, v, el, was), { id: `f-${key}`, hold: placeOf(key), 'data-key': key, options, 'aria-describedby': hint ? `h-${key}` : null, 'data-tting-private': secret || null, ...attrs })
  const ko = official(key)
  return h('div', { class: `field${lent ? ' lent' : ''}${wide ? ' wide' : ''}` },
    h('label', { for: `f-${key}` }, name, ko && h('span', { class: 'orig', lang: 'ko' }, ko), isBlank(key) && h('span', { class: 'miss' }, t('state.blank'))),
    field, hint && h('p', { class: 'hint', id: `h-${key}` }, hint), originOf(key),
    clashOf(key, type), after)
}

// ---------- parts of a report ----------
const NUMBER = { company: 1, meetings: 2, reinvest: 3, support: 4, finance: 5, staff: 6, services: 7, local: 8, other: 9, partners: 10 }
/** A part with its name, its state and what can be done in it. `state`: `[level, text]` in place of the one the server gives, or false for none. */
function section(key, { state: st, title = t(`sections.${key}`), acts = [], help = true, sub = null } = {}, ...children) {
  if (R.uses[key] === 'off') return h('div', { class: 'off-line', id: `sec-${key}` }, icon('off'), `${title} · ${t('off_line')}`)
  const level = R.states[key]
  const lines = help && typeof raw(`help.${key}`) === 'string' ? t(`help.${key}`).split('\n') : null
  const lasts = R.checks.find((k) => k.id === 'from_last' && k.section === key)
  return h('section', { class: 'sec', id: `sec-${key}`, tabindex: '-1' },
    h('header', {}, h('h2', {}, title, lang !== 'ko' && S.ko[`sections.${key}`] && h('span', { class: 'orig', lang: 'ko' }, ` ${S.ko[`sections.${key}`]}`)),
      st === false ? null : st ? state(...st) : level && state(level), sub, h('span', { class: 'gap' }), acts,
      lines && linkBtn(t('help_open'), () => { U.help[key] = !U.help[key]; draw() }, { 'aria-expanded': !!U.help[key] })),
    lines && U.help[key] && h('ul', { class: 'help' }, lines.map((l) => h('li', {}, l))),
    lasts && h('div', { class: 'note' }, h('span', {}, t('last.some', { n: lasts.vars.n })), btn(t('last.keep_all'), act((id) => call('keep', { id, section: key })))),
    children)
}
/** A calculated number. Pressing it opens what it is made of. */
const calcBtn = (key, text) => h('button', { type: 'button', class: 'calc', 'data-calc': key, 'aria-expanded': U.evidence?.key === key, title: t('evidence_open'), onclick: () => openEvidence(key) }, text)
/** A bar with a mark at the limit. `part` and `mark` from 0 to 1. */
const bar = (part, mark, met) => h('div', { class: `bar ${met == null ? '' : met ? 'met' : 'short'}`, 'aria-hidden': 'true' }, h('i', { style: `width:${Math.max(0, Math.min(1, part)) * 100}%` }), mark != null && h('b', { style: `left:${mark * 100}%` }))

// ---------- lines typed in a table ----------
/** Lines that could not be saved, by id: the `cells` the person typed and the line that is there `now`. */
const LINECLASH = {}
/** The lines as the server gave them back, by id. The list on the screen can be older. */
const LINESAVED = {}
function lineNow(kind, line) {
  const there = (kind === 'staff' ? CREW.rows : R?.lines[kind] ?? []).find((l) => l.id === line.id) ?? line
  return LINESAVED[line.id]?.rev > there.rev ? LINESAVED[line.id] : there
}
/** Puts `cells` into the line as it is now. Only a cell that somebody else changed since `was` is a clash. */
async function putCells(id, kind, line, cells, was) {
  let now = lineNow(kind, line)
  for (let turn = 0; turn < 5; turn++) {
    const moved = Object.keys(cells).some((k) => {
      const at = cellOf(line.id, k, id)
      return !same(now.data[k], was[k]) && !same(now.data[k], cells[k]) && !(OWN.has(at) && same(OWN.get(at), now.data[k]))
    })
    if (moved) break
    const data = { ...now.data, ...cells }
    const out = await call('line.set', { line: line.id, rev: now.rev, data })
    if (out.gone) return say(t('clash.gone'), { act: [t('clash.as_new'), () => change(() => call('line.add', { id, kind, data }), { id }).catch(() => {})] })
    if (!out.clash) {
      LINESAVED[line.id] = { id: line.id, rev: out.rev, data: out.data }
      for (const k of Object.keys(cells)) OWN.set(cellOf(line.id, k, id), out.data[k])
      return
    }
    now = out.clash
  }
  LINECLASH[line.id] = { cells: { ...LINECLASH[line.id]?.cells, ...cells }, now }
}
const saveCells = (kind, line, cells, was, field = null, text = field?.value) => change(async (id) => { await putCells(id, kind, line, cells, was); if (field) TYPED.saved(field, text) }, { quiet: !!field, at: cellOf(line.id, Object.keys(cells).join()) })
  .catch((e) => refuse(field, Object.values(was)[0], e))
/** The note about a line. `differ(now, mine)`: what is different, in words. */
function lineClash(kind, line, differ) {
  const c = LINECLASH[line.id]
  const settle = (f) => () => { delete LINECLASH[line.id]; f() }
  return c && clashNote(differ(c.now.data, { ...c.now.data, ...c.cells }) || t('work.same'), settle(refresh), settle(() => saveCells(kind, c.now, c.cells, c.now.data)))
}
const undoable = (text, token) => say(text, { act: [t('undo'), act(() => call('restore', { token }))] })
async function removeLines(ids, from = U.id) {
  await change(async (id) => {
    const { n, token } = await call('lines.delete', { id, lines: ids })
    ids.forEach((i) => Object.values(U.picked).forEach((p) => p.delete(i)))
    undoable(t('lines.gone', { n }), token)
  }, { id: from }).catch(() => {})
}
/** Buttons for what was picked in one list. */
function pickedActs(kind) {
  const on = U.picked[kind] ?? new Set()
  return on.size > 0 && btn([icon('trash'), t('lines.delete', { n: on.size })], () => removeLines([...on]), 'danger', { class: 'btn danger delete-picked' })
}
/** The check box of a line, or of all of them (`ids`). */
function pickBox(kind, ids, name) {
  const on = (U.picked[kind] ??= new Set())
  const all = ids.length > 0 && ids.every((i) => on.has(i))
  return h('input', { type: 'checkbox', checked: all, 'aria-label': name, onchange: (e) => { ids.forEach((i) => (e.target.checked ? on.add(i) : on.delete(i))); draw() } })
}
/** From the last report: into an empty list at once, else the person says whether it takes the place of what is there. */
function fromLast(kind, there) {
  const { id } = U
  const take = (replace) => change(async () => { const o = await call('last', { id, kind, replace }); undoable(t('last.added', { n: o.added, skipped: o.skipped }), o.token) }, { id }).catch(() => {})
  if (!there) return take(false)
  openBox({ title: t('last.title'), body: () => [h('p', {}, t('last.ask'))], foot: () => [btn(t('last.add'), () => { closeBox(true); take(false) }), btn(t('last.replace'), () => { closeBox(true); take(true) }, 'go')] })
}
/**
 * A list that is typed in its own table. `columns`: `[{ key, kind, width, name, show, options, fixed }]`; `show(line)` in place of a field.
 * `sum`: the cells of the last row. `empty`: what is said when there is none. `fresh`: the data of a new line.
 */
function lineTable(kind, columns, { lines = R.lines[kind], sum = null, empty = '', fresh = {}, min = 0, ends = null } = {}) {
  if (!lines.length) return h('div', { class: 'none' }, h('span', {}, empty))
  const cell = (l, c) => {
    if (c.show) return h('td', { class: `pad ${c.cls ?? ''}` }, c.show(l))
    return h('td', {}, inputFor(c.kind ?? 'text', l.data[c.key], (v, el, was) => saveCells(kind, l, { [c.key]: v }, { [c.key]: was }, el), { hold: cellOf(l.id, c.key), 'aria-label': c.name ?? label(`${kind}.${c.key}`), options: c.options, 'data-col': c.key }))
  }
  const row = (l) => {
    const differ = (now, mine) => columns.filter((x) => x.key && !same(now[x.key], mine[x.key])).map((x) => `${x.name ?? label(`${kind}.${x.key}`)} ${shown(x.kind ?? 'text', now[x.key])}`).join(', ')
    const clash = lineClash(kind, l, differ)
    return [h('tr', { 'data-id': l.id }, h('td', { class: 'pad' }, pickBox(kind, [l.id], t('lines.pick'))), columns.map((x) => cell(l, x)), ends && h('td', { class: 'pad n' }, ends(l))),
      l.origin === 'last' && h('tr', {}, h('td'), h('td', { colspan: columns.length + (ends ? 1 : 0) }, h('span', { class: 'last' }, t('last.mark'), linkBtn(t('last.keep'), act((id) => call('keep', { id, lines: [l.id] })))))),
      clash && h('tr', {}, h('td'), h('td', { colspan: columns.length + (ends ? 1 : 0) }, clash))]
  }
  return h('div', { class: 'scroll' }, h('table', { class: 'edit', style: min ? `min-width:${min}px` : null, id: `lines-${kind}` },
    h('thead', {}, h('tr', {}, h('th', { style: 'width:36px' }, pickBox(kind, lines.map((l) => l.id), t('lines.pick_all'))), columns.map((c) => h('th', { class: ['money', 'int', 'share', 'hours'].includes(c.kind) ? 'n' : '', style: c.width ? `width:${c.width}px` : null }, c.name ?? label(`${kind}.${c.key}`))), ends && h('th'))),
    h('tbody', {}, lines.map(row), sum && h('tr', { class: 'sum' }, h('td'), sum))))
}
/** Adds a line and puts the person in its first field. */
async function addLine(kind, data) {
  try {
    const { id } = await change((id) => call('line.add', { id, kind, data }))
    await queue
    document.querySelector(`#lines-${kind} tr[data-id="${id}"] :is(input:not([type=checkbox]), select)`)?.focus()
  } catch { /* the person was told */ }
}

// ---------- the box over the screen ----------
let BOX = null
/** `body` and `foot` are functions, drawn again by `redrawBox`. `dirty()`: something typed would be lost. */
function openBox(box) {
  BOX = { ...box, back: BOX?.back ?? document.activeElement }
  for (const places of [HELD, BEGAN]) for (const at of [...places.keys()]) if (String(at).startsWith('box/')) places.delete(at)
  redrawBox()
  byId('veil').hidden = false
  const first = byId('box').querySelector('.in :is(input, select, textarea, button):not(:disabled)') ?? byId('box').querySelector('button')
  first?.focus()
}
function redrawBox() {
  if (!BOX) return
  drawAround(() => {
    const inner = h('div', { class: `box${BOX.big ? ' big-box' : ''}`, id: 'box', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'box-title' },
      h('header', {}, h('h2', { id: 'box-title' }, BOX.title), h('span', { class: 'gap' }), icoBtn('x', t('close'), () => closeBox(), { id: 'box-close' })),
      h('div', { class: 'in' }, BOX.body()), h('footer', {}, BOX.foot()))
    put('veil', inner)
    showHeld(inner)
  })
}
async function closeBox(force = false) {
  if (!BOX) return true
  if (!force && BOX.dirty?.() && !(await confirmAsk(t('close_ask.title'), t('close_ask.body'), t('close_ask.go'), true))) return false
  const { back, onclose } = BOX
  BOX = null
  byId('veil').hidden = true
  put('veil')
  onclose?.()
  if (back?.isConnected) back.focus()
  return true
}
addEventListener('keydown', (e) => {
  if (e.isComposing) return
  if (e.key === 'Escape') {
    if (document.querySelector('.menu')) return closeMenu()
    if (BOX) return void closeBox()
    if (U.evidence) return closeEvidence()
  }
  if (e.key === 'Tab' && BOX) {
    const all = [...byId('box').querySelectorAll('button, input, select, textarea, a[href]')].filter((x) => !x.disabled && x.offsetParent)
    const [first, last] = [all[0], all.at(-1)]
    if (e.shiftKey ? document.activeElement === first : document.activeElement === last) { e.preventDefault(); (e.shiftKey ? last : first)?.focus() }
  }
})

// ---------- a small menu ----------
function closeMenu() { const m = document.querySelector('.menu'); if (m) { m.remove(); m.opener?.setAttribute('aria-expanded', 'false'); m.opener?.isConnected && m.opener.focus() } }
/** `items`: `[label, onclick, attrs]`. It opens under the button, inside the window. */
function openMenu(opener, items) {
  const was = document.querySelector('.menu')
  closeMenu()
  if (was?.opener === opener) return
  const at = opener.getBoundingClientRect()
  const m = h('div', { class: 'menu', role: 'menu', style: 'position:fixed' }, items.map(([l, f, a]) => h('button', { type: 'button', role: 'menuitem', ...a, onclick: () => { closeMenu(); f() } }, l)))
  m.opener = opener
  document.body.append(m)
  m.style.left = `${Math.max(8, Math.min(at.right - m.offsetWidth, innerWidth - m.offsetWidth - 8))}px`
  m.style.top = `${at.bottom + 4 + m.offsetHeight > innerHeight ? at.top - m.offsetHeight - 4 : at.bottom + 4}px`
  opener.setAttribute('aria-expanded', 'true')
  m.querySelector('button').focus()
}
addEventListener('pointerdown', (e) => { if (!e.target.closest('.menu') && e.target.closest('button') !== document.querySelector('.menu')?.opener) closeMenu() })

// ---------- one line at the bottom ----------
let saying = null
/** Ten seconds, with one thing to press. */
function say(text, { act: does } = {}) {
  clearTimeout(saying)
  put('say', h('div', { class: 'said' }, h('span', {}, text), does && btn(does[0], () => { put('say'); does[1]() }, '', { id: 'say-act' })))
  saying = setTimeout(() => put('say'), 10_000)
}
const sayError = (e) => say(errorText(e))

// ---------- files ----------
function pickFile(accept) {
  return new Promise((resolve) => {
    const input = h('input', { type: 'file', accept, onchange: () => resolve(input.files[0] ?? null) })
    input.click()
  })
}
const PART = 512 * 1024
/** Sends a file to the plugin's own folder in parts. */
async function sendFile(file, onpart = () => {}) {
  let token = null
  for (let at = 0; at === 0 || at < file.size; at += PART) {
    const bytes = new Uint8Array(await file.slice(at, at + PART).arrayBuffer())
    let bin = ''
    for (let i = 0; i < bytes.length; i += 32768) bin += String.fromCharCode(...bytes.subarray(i, i + 32768))
    const out = await call('upload', { token, name: file.name, data: btoa(bin), last: at + PART >= file.size })
    token = out.token
    onpart(Math.min(1, (at + PART) / (file.size || 1)))
  }
  return { token, size: file.size }
}
/** Asks the app to put a file of the plugin's folder into Downloads. False when it could not. A preview has no app to answer. */
const saveOut = ({ file }) => Promise.race([request('save_file', { file }).then(() => true, (e) => { sayError(e); return false }), new Promise((r) => setTimeout(r, 1500, true))])

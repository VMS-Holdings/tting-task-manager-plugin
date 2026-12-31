// The 24 hours of a day: the bar a person paints, the thin strip in tables, the list of spans, and how times are written.
// A day is 96 cells of 15 minutes. Spans are [from, to) in cells.
const CELLS = 96
const pad2 = (n) => String(n).padStart(2, '0')
/** 34 → 08:30, 96 → 24:00, 104 → 02:00 */
const clock = (c) => { const x = c > CELLS ? c - CELLS : c; return `${pad2(Math.floor(x / 4))}:${pad2((x % 4) * 15)}` }
const spanText = ([a, b]) => `${clock(a)}-${clock(b)}`
/** 33 → 8시간 15분 */
const long = (q) => { const hours = Math.floor(q / 4), m = (q % 4) * 15; return hours && m ? t('time.hm', { h: hours, m }) : m ? t('time.m', { m }) : t('time.h', { h: hours }) }
const longMinutes = (min) => { const hours = Math.floor(min / 60), m = Math.round(min % 60); return hours && m ? t('time.hm', { h: hours, m }) : hours ? t('time.h', { h: hours }) : t('time.m', { m }) }
/** 33 → 08:15 */
const total = (q) => `${pad2(Math.floor(q / 4))}:${pad2((q % 4) * 15)}`

// ---------- spans ----------
const sum = (spans) => spans.reduce((n, [a, b]) => n + b - a, 0)
const toCells = (spans) => { const c = new Uint8Array(CELLS); for (const [a, b] of spans) c.fill(1, a, Math.min(b, CELLS)); return c }
function toSpans(cells) {
  const out = []
  for (let i = 0, from = -1; i <= cells.length; i++) {
    if (cells[i] && from < 0) from = i
    if (!cells[i] && from >= 0) { out.push([from, i]); from = -1 }
  }
  return out
}
/** The spans with [a, b) all work or all rest. */
const painted = (spans, a, b, work) => { const c = toCells(spans); c.fill(work ? 1 : 0, a, b); return toSpans(c) }
/** Sorted, and one where they touch or overlap. Keeps what runs past 96. */
function tidy(spans) {
  const out = []
  for (const [a, b] of [...spans].sort((x, y) => x[0] - y[0])) {
    const last = out.at(-1)
    if (last && a <= last[1]) last[1] = Math.max(last[1], b); else out.push([a, b])
  }
  return out
}
const sameSpans = (a, b) => JSON.stringify(a) === JSON.stringify(b)
const union = (a, b) => toSpans(toCells([...a, ...b]))
const minus = (a, b) => { const o = toCells(b); return toSpans(toCells(a).map((v, i) => v & ~o[i] & 1)) }
const overlap = (spans, others) => { const o = toCells(others); return toSpans(toCells(spans).map((v, i) => v & o[i])) }

// ---------- a night typed as one span ----------
// It belongs to two days. What it added to the next day is remembered, so that another end takes just that back.
/** `had`: what this day put into the next one before, or null. → [the next day now, what to remember] */
function carry(next, had, tail) {
  const base = minus(next, had?.added ?? [])
  return [union(base, tail), tail.length ? { to: tail.at(-1)[1], added: minus(tail, base) } : null]
}
/** The spans with the last one as it was typed (22:00-02:00). `into`: how far the next day goes on with the work of midnight. */
const asTyped = (spans, into, had) => had && spans.at(-1)?.[1] === CELLS && into >= had.to ? [...spans.slice(0, -1), [spans.at(-1)[0], CELLS + had.to]] : spans
/** Spans that may touch, overlap or run past midnight → [today's, the next day's]. */
const overMidnight = (spans) => { const c = twoDays(spans); return [toSpans(c.slice(0, CELLS)), toSpans(c.slice(CELLS))] }
const twoDays = (spans) => { const c = new Uint8Array(CELLS * 2); for (const [a, b] of spans) c.fill(1, a, b); return c }

// ---------- dates ----------
const asDate = (d) => new Date(`${d}T12:00:00`)
const isoOf = (x) => `${x.getFullYear()}-${pad2(x.getMonth() + 1)}-${pad2(x.getDate())}`
const plusDays = (d, n) => { const x = asDate(d); x.setDate(x.getDate() + n); return isoOf(x) }
const daysBetween = (a, b) => Math.round((asDate(b) - asDate(a)) / 864e5)
const fmt = (options) => (d) => new Intl.DateTimeFormat(lang, options).format(asDate(d))
const dayShort = fmt({ month: 'numeric', day: 'numeric' })
const dayWeek = fmt({ month: 'short', day: 'numeric', weekday: 'short' })
const dayFull = fmt({ year: 'numeric', month: 'short', day: 'numeric' })
const dayLong = fmt({ year: 'numeric', month: 'long', day: 'numeric', weekday: 'long' })
const monthName = (m) => new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(asDate(`${m}-01`))
/** Monday first. */
const weekdays = (style = 'short') => [...Array(7)].map((_, i) => new Intl.DateTimeFormat(lang, { weekday: style }).format(new Date(2024, 0, 1 + i, 12)))
/** 22:00, or with its date when it is not `day`. */
const pointText = (p, day) => !p ? '' : p.date === day ? clock(p.cell) : t('time.until_other_day', { date: p.date === plusDays(day, 1) ? t('common.tomorrow') : dayShort(p.date), time: clock(p.cell) })

// ---------- drawing ----------
const place = (el, a, b) => { el.style.left = `${(a / CELLS) * 100}%`; el.style.width = `${((b - a) / CELLS) * 100}%`; return el }
const block = (cls, [a, b]) => place(h('i', { class: cls }), a, b)
const blocks = (day, spans, watch) => [
  ...spans.map((s) => block('b-work', s)),
  ...overlap(watch ?? day.watch ?? [], spans).map((s) => block('b-watch', s)),
]
const hatches = (day, only) => only
  ? [block(only.level === 'red' ? 'b-red' : 'b-amber', [only.from, only.to])]
  : [...(day.amber ?? []).map((s) => block('b-amber', s)), ...(day.red ?? []).map((s) => block('b-red', s))]

/** The thin day of a table: `now` is the cell of now, or null. */
function strip(day, { now = null, scale = true } = {}) {
  const off = day.state === 'off'
  return h('div', { class: `strip${off ? ' off' : ''}`, role: 'img', 'aria-label': off ? t('bar.locked_off') : [t('bar.totals', { work: total(day.work), rest: total(day.rest) }), day.red?.length && `${t('bar.legend_bad')} ${day.red.map(spanText).join(', ')}`].filter(Boolean).join('. ') },
    h('div', { class: 'strip-box' }, blocks(day, day.spans), hatches(day), now != null && [block('b-ahead', [now, CELLS]), place(h('i', { class: 'b-now' }), now, now)]),
    scale && h('div', { class: 'strip-scale', 'aria-hidden': 'true' }, [0, 6, 12, 18, 24].map((x) => h('span', { style: `left:${(x / 24) * 100}%` }, String(x)))))
}

// Where the keyboard was on a bar, by its label: the page draws a new bar after every change.
let lastSpot = { label: null, cursor: 32, keys: false }

/**
 * The bar a person paints. `day` is a Day; `onpaint(spans)` is told once, when the hand lets go.
 * { label, height, now, locked(text when it cannot be painted), only(Issue), base(spans: what differs gets a dashed edge), onlocked }
 * `label` also tells one bar from another: the keyboard's place on it is kept by that name.
 */
function dayBar(day, { label, height = 76, now = null, locked = null, only = null, base = null, onpaint, onlocked } = {}) {
  let spans = day.spans
  let from = null, to = null, work = true, anchor = null, id = null
  let { cursor, keys } = lastSpot.label === label ? lastSpot : { cursor: 32, keys: false }
  const spot = () => { lastSpot = { label, cursor, keys } }
  const box = h('div', { class: 'bar-box', style: `height:${height}px` })
  const tip = h('div', { class: 'bar-tip num', hidden: true })
  const voice = h('span', { class: 'unseen', 'aria-live': 'polite' })
  const el = h('div', { class: `bar${locked ? ' locked' : ''}`, tabindex: '0', role: 'application', 'aria-label': label, title: locked, 'aria-disabled': locked ? 'true' : null },
    h('div', { class: 'bar-hours', 'aria-hidden': 'true' }, [...Array(23)].map((_, i) => h('span', { class: (i + 1) % 3 ? 'minor' : '', style: `left:${((i + 1) / 24) * 100}%` }, String(i + 1)))),
    box, tip, voice, locked && h('div', { class: 'bar-lock' }, h('span', {}, locked)))
  function draw() {
    box.replaceChildren(...blocks(day, spans), ...(base ? toSpans(toCells(base).map((v, i) => v ^ toCells(spans)[i])).map((s) => block('b-diff', s)) : []),
      ...hatches(day, only), h('i', { class: 'b-grid' }), ...(now == null ? [] : [block('b-ahead', [now, CELLS]), place(h('i', { class: 'b-now' }), now, now)]))
    if (from != null) box.append(block(work ? 'b-ghost work' : 'b-ghost rest', range()))
    if (keys && document.activeElement === el && from == null) box.append(block('b-cursor', anchor == null ? [cursor, cursor + 1] : [Math.min(anchor, cursor), Math.max(anchor, cursor) + 1]))
  }
  const range = () => [Math.min(from, to), Math.max(from, to) + 1]
  const cellAt = (e) => { const r = box.getBoundingClientRect(); return Math.max(0, Math.min(CELLS - 1, Math.floor(((e.clientX - r.left) / r.width) * CELLS))) }
  function showTip() {
    const [a, b] = range()
    tip.hidden = false
    tip.textContent = t('time.span', { range: spanText([a, b]), length: long(b - a) })
    const w = box.clientWidth, half = tip.offsetWidth / 2
    tip.style.left = `${Math.max(half, Math.min(w - half, ((to + 0.5) / CELLS) * w))}px`
  }
  function stop() { from = to = null; tip.hidden = true; if (id != null && el.hasPointerCapture?.(id)) el.releasePointerCapture(id); id = null }
  function apply(a, b, on) {
    spot()
    const next = painted(spans, a, b, on)
    if (sameSpans(next, spans)) { draw(); return flushDraws() }
    spans = next
    day = { ...day, spans, red: [], amber: [] }
    draw()
    onpaint?.(spans)
  }
  el.addEventListener('pointerdown', (e) => {
    if (e.button) return
    if (locked) return onlocked?.()
    id = e.pointerId
    el.setPointerCapture(id)
    from = to = cursor = cellAt(e)
    anchor = null
    keys = false
    work = !toCells(spans)[from]
    draw(); showTip()
  })
  el.addEventListener('pointermove', (e) => { if (from == null) return; const c = cellAt(e); if (c !== to) { to = cursor = c; draw(); showTip() } })
  el.addEventListener('pointerup', () => { if (from == null) return; const [a, b] = range(); stop(); apply(a, b, work) })
  el.addEventListener('pointercancel', () => { stop(); draw(); flushDraws() })
  el.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && from != null) { e.preventDefault(); e.stopPropagation(); stop(); draw(); return flushDraws() }
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -4, ArrowDown: 4, Home: -CELLS, End: CELLS }[e.key]
    if ((step || e.key === ' ' || e.key === 'Enter') && from != null) return e.preventDefault()
    if (step || e.key === ' ' || e.key === 'Enter') keys = true
    if (step) {
      e.preventDefault()
      if (e.shiftKey) anchor ??= cursor; else anchor = null
      cursor = Math.max(0, Math.min(CELLS - 1, cursor + step))
      spot()
      voice.textContent = t(toCells(spans)[cursor] ? 'bar.cell_work' : 'bar.cell_rest', { time: clock(cursor) })
      return draw()
    }
    if (e.key === 'Escape' && anchor != null) { e.preventDefault(); e.stopPropagation(); anchor = null; draw(); return flushDraws() }
    if (e.key === ' ' || e.key === 'Enter') {
      e.preventDefault()
      if (locked) return onlocked?.()
      const a = Math.min(anchor ?? cursor, cursor), b = Math.max(anchor ?? cursor, cursor) + 1
      const on = !toCells(spans)[anchor ?? cursor]
      anchor = null
      apply(a, b, on)
      voice.textContent = t(on ? 'bar.cell_work' : 'bar.cell_rest', { time: spanText([a, b]) })
    }
  })
  el.addEventListener('focus', () => { keys ||= el.matches(':focus-visible'); draw() })
  el.addEventListener('blur', () => { anchor = null; draw(); setTimeout(flushDraws) })
  /** True while the hand is down or Shift is choosing cells: the page is not drawn again then. */
  el.busy = () => from != null || anchor != null
  draw()
  return el
}

/** What a time field holds → a cell. `up`: an end that is not on a quarter goes up, a start goes down. */
function cellOf(value, up) {
  const m = /^(\d{1,2})(?::?(\d{2}))?$/.exec(value.trim())
  const minute = Number(m?.[2] ?? 0)
  if (!m || +m[1] > 24 || minute > 59 || (+m[1] === 24 && minute)) return null
  const min = +m[1] * 60 + minute
  return up ? Math.ceil(min / 15) : Math.floor(min / 15)
}
/** The cell of a field, or null. Marks the field when what it holds is no time. */
function checkTime(el, up) {
  let c = cellOf(el.value, up)
  if (c === CELLS && !up) c = null
  c == null && el.value.trim() ? el.setAttribute('aria-invalid', 'true') : el.removeAttribute('aria-invalid')
  return c
}
/** What to say under time fields: nothing when each holds a time or is empty. */
const badTime = (box) => box.querySelector('.time[aria-invalid]') ? t('bar.bad_time') : ''
const timeField = (cell, label, onset, extra = {}) => h('input', { class: 'time num', value: cell == null ? '' : clock(cell), placeholder: '00:00', maxlength: 5, inputmode: 'numeric', 'aria-label': label, onfocus: (e) => e.target.select(), onchange: (e) => onset(e.target.value, e.target), ...extra })

/**
 * The spans of a day as numbers. `onset(spans)` is given all of them, in order. One may end past 96: 22:00-02:00 is
 * [88, 104]. `toCells` would cut it off; `Nights.typed` and `carry` put the rest into the next day.
 */
function spanList(spans, { onset, locked = false }) {
  const row = (s, i, fresh) => {
    let a = s?.[0] ?? null, b = s ? (s[1] > CELLS ? s[1] - CELLS : s[1]) : null
    const bad = h('span', { class: 'bad', role: 'alert' })
    const line = h('li', { class: `span-row${fresh ? ' fresh' : ''}` })
    const set = () => {
      if (a == null || b == null || line.querySelector('[aria-invalid]')) return
      if (a === b) { bad.textContent = t('bar.same'); return }
      onset(tidy([...spans.filter((_, n) => n !== i), [a, b < a ? b + CELLS : b]]))
    }
    const field = (cell, label, up, put) => timeField(cell, label, (v, el) => { const c = checkTime(el, up); bad.textContent = badTime(line); if (c == null) return; el.value = clock(c); put(c); set() }, { disabled: locked })
    line.append(...[field(a, t('bar.span_from'), false, (c) => { a = c }), h('span', { 'aria-hidden': 'true' }, '–'), field(b, t('bar.span_to'), true, (c) => { b = c }),
      h('span', { class: 'hint num' }, s ? long(s[1] - s[0]) : ''), s?.[1] > CELLS && h('span', { class: 'hint' }, t('bar.over_midnight', { time: clock(s[1]) })), !locked && icoBtn('x', s ? t('bar.remove_span', { range: spanText(s) }) : t('common.close'), () => fresh ? line.remove() : onset(spans.filter((_, n) => n !== i))), bad].filter(Boolean))
    return line
  }
  const list = h('ul', { class: 'spans' }, spans.map((s, i) => row(s, i)))
  return h('div', { class: 'span-list' }, h('h3', {}, t('bar.spans')), !spans.length && h('span', { class: 'hint' }, t('bar.no_spans')), list,
    !locked && btn([svg('plus', 14), t('bar.add_span')], () => { const line = row(null, -1, true); list.append(line); line.querySelector('input').focus() }, 'small quiet'))
}

// ---------- words the screens share ----------
const rankName = (rank) => !rank ? '' : rank.startsWith('#') ? t(`rank.${rank.slice(1)}`) : rank
const ruleName = (rule) => !rule ? '' : rule.key ? t(`rule.name.${rule.key}`) : rule.name
const issueText = (i) => t(`issue.${i.kind}`, { limit: long(i.limit) })
const isRest = (kind) => ['cont', 'rest24', 'split', 'rest7'].includes(kind)
/** 휴식이 24시간에 10시간보다 적음 | 22:00-23:00, 9시간뿐 */
const issueWhen = (i) => [spanText([i.from, i.to]), t(isRest(i.kind) ? 'issue.only' : 'issue.as_much', { time: long(i.worst) }), i.carried && t('issue.carried'), i.used && t('issue.used'), i.level === 'amber' && t('issue.allowed')].filter(Boolean).join(', ')
const legend = (...kinds) => h('div', { class: 'legend' }, kinds.map((k) => h('span', {}, h('i', { class: `key k-${k}` }), t({ work: 'common.work', watch: 'common.watch', rest: 'common.rest', bad: 'bar.legend_bad', ex: 'bar.legend_ex' }[k]))))

// ---------- the screens ----------
/** name → { open(args), draw(), leave() → may it be left } */
const SCREENS = {}
/** What `boot` said last. */
let BOOT = null
/** The open screen. It stands here and not in main.js: a timer of a screen may look at it before that has run. */
let ROUTE = { name: 'now', args: {} }
let active = true
const ruleOf = (id) => BOOT.rules.find((r) => r.id === id)
const crewOf = (id) => BOOT.crew.find((c) => c.id === id)
const clockOf = (ms) => { const d = new Date(ms); return `${pad2(d.getHours())}:${pad2(d.getMinutes())}` }
// What the activity of a violation can be, under its headings.
const activityOptions = () => [['', t('sheet.activity')], ...[...new Set(BOOT.activities.map((a) => a.group))].map((g) => [t(`activity_group.${g}`), null, BOOT.activities.filter((a) => a.group === g).map((a) => [a.id, t(`activity.${a.id}`)])])]

// Three boards over time: laycans by port, installments by charter, and ships by who has them.
const SCH = { what: 'laycan', wide: 16, from: null, mid: null, data: null, turn: 0, tip: null, idle: null, filter: { laycan: { status: [], side: '' }, hire: { state: [], side: '' }, vessels: {} } }
const SCH_WHATS = ['laycan', 'hire', 'vessels']
const SCH_WIDE = { day: 44, week: 16, month: 5 }
/** Days read at once. The board reads the next stretch before the person comes to its end. */
const SCH_DAYS = 730
const SCH_STATES = ['paid', 'done', 'plan', 'soon', 'late', 'gap']
const SCH_STATUS = ['opportunity', 'target', 'enquiry', 'offer', 'confirmed', 'fixed', 'subjects', 'delivered', 'scheduled', 'redelivered']
const SCH_DAY = 864e5
const schAdd = (day, n) => new Date(Date.parse(`${day}T00:00:00Z`) + n * SCH_DAY).toISOString().slice(0, 10)
const schDays = (a, b) => (asDate(b) - asDate(a)) / SCH_DAY
const schName = () => (innerWidth <= 640 ? 104 : 160)

const schRead = (what) => {
  const { status, state, side } = SCH.filter[what]
  return call('schedule', { what, from: SCH.from, to: schAdd(SCH.from, SCH_DAYS), status, state, side })
}
screen('schedule', {
  async load([what]) {
    if (!SCH_WHATS.includes(what)) what = 'laycan'
    const today = S?.today ?? new Date().toLocaleDateString('sv')
    SCH.from ??= schAdd(today, -SCH_DAYS / 2)
    const data = await schRead(what)
    return () => {
      SCH.what = what
      SCH.data = data
      schDraw()
    }
  },
  leave() { schTip(null); return true },
})

const schChart = () => byId('sch-chart')
/** Days from the first one of the board to the middle of what is seen. */
const schMiddle = () => { const c = schChart(); return (c.scrollLeft + (c.clientWidth - schName()) / 2) / SCH.wide }
function schScroll(days, part = 0.5) {
  const c = schChart()
  c.scrollLeft = days * SCH.wide - (c.clientWidth - schName()) * part
}

function schDraw() {
  const { what } = SCH
  const filter = SCH.filter[what]
  const n = (filter.status?.length ? 1 : 0) + (filter.state?.length ? 1 : 0) + (filter.side ? 1 : 0)
  const held = schChart() && SCH.mid === null ? { x: schMiddle(), y: schChart().scrollTop } : null
  const was = held && schChart().dataset.from === SCH.from
  put('screen', h('div', { class: 'plan' },
    h('div', { class: 'bar' },
      h('div', { class: 'seg', role: 'group', 'aria-label': t('nav.schedule') }, SCH_WHATS.map((w) => h('button', { type: 'button', id: `sch-${w}`, 'aria-pressed': w === what, onclick: () => go(`schedule/${w}`) }, t(`sch.${w}`)))),
      h('div', { class: 'steps' },
        icoBtn('left', t('act.prev'), () => schStep(-1), { id: 'sch-prev' }),
        btn(t('act.today'), () => schTo(S.today, 0.25), '', { id: 'sch-today' }),
        icoBtn('right', t('act.next'), () => schStep(1), { id: 'sch-next' })),
      h('span', { class: 'gap' }),
      what !== 'vessels' && h('button', { type: 'button', class: `btn ${n ? 'on' : ''}`, id: 'filter-open', 'aria-pressed': n > 0, 'aria-label': n ? `${t('act.filter')} ${comma(n)}` : t('act.filter'), title: t('act.filter'), onclick: schFilterOpen }, svg('filter'), h('span', { class: 'word' }, t('act.filter')), n > 0 && h('span', { class: 'n' }, comma(n))),
      h('div', { class: 'steps' }, icoBtn('minus', t('sch.out_zoom'), () => schZoom(SCH.wide / 1.35), { id: 'sch-less' }), icoBtn('plus', t('sch.in_zoom'), () => schZoom(SCH.wide * 1.35), { id: 'sch-more' })),
      h('div', { class: 'seg', id: 'sch-scale', role: 'group', 'aria-label': t('sch.scale') }, Object.entries(SCH_WIDE).map(([k, w]) => h('button', { type: 'button', id: `sch-by-${k}`, onclick: () => schZoom(w) }, t(`sch.${k}`))))),
    h('div', { class: 'chart', id: 'sch-chart', onscroll: schScrolled, onkeydown: schKeys }),
    h('div', { class: 'legend' }, schLegend())))
  schChart().addEventListener('wheel', (e) => { if (e.ctrlKey || e.metaKey) { e.preventDefault(); schZoom(SCH.wide * (e.deltaY < 0 ? 1.12 : 1 / 1.12)) } }, { passive: false })
  schBoard()
  if (was) { schScroll(held.x); schChart().scrollTop = held.y } else if (SCH.mid) schScroll(schDays(SCH.from, SCH.mid)); else schScroll(schDays(SCH.from, S.today), 0.25)
  SCH.mid = null
  schSeen()
}

// ---------- the board ----------
function schScales() {
  for (const [k, w] of Object.entries(SCH_WIDE)) byId(`sch-by-${k}`).setAttribute('aria-pressed', Math.abs(SCH.wide - w) < 0.01)
}
function schMonths() {
  const out = []
  for (let day = `${SCH.from.slice(0, 7)}-01`, end = schAdd(SCH.from, SCH_DAYS); day < end;) {
    const next = schAdd(day, 32).slice(0, 7) + '-01'
    out.push({ day, at: Math.max(0, schDays(SCH.from, day)), to: Math.min(SCH_DAYS, schDays(SCH.from, next)) })
    day = next
  }
  return out
}
function schBoard() {
  const { data, wide } = SCH
  const chart = schChart()
  const lanes = data.lanes ?? []
  schScales()
  chart.dataset.from = SCH.from
  chart.style.setProperty('--who', `${schName()}px`)
  chart.style.setProperty('--day', `${wide}px`)
  const first = (8 - asDate(SCH.from).getUTCDay()) % 7 // the first Monday
  const marks = []
  if (wide >= 26) for (let i = 0; i < SCH_DAYS; i++) marks.push([i, 'day'])
  else if (wide >= 9) for (let i = first; i < SCH_DAYS; i += 7) marks.push([i])
  const wideMonth = wide * 30
  const months = schMonths()
  const x = (days) => `${(days / SCH_DAYS) * 100}%`
  const today = schDays(SCH.from, S.today)
  const seen = today >= 0 && today <= SCH_DAYS
  chart.replaceChildren(h('div', { class: 'time', style: `width:${schName() + SCH_DAYS * wide}px` },
    h('div', { class: 'months' },
      h('div', { class: 'corner' }, t(`sch.by_${SCH.what}`)),
      h('div', { class: 'scale' },
        months.map((m) => h('div', { class: 'month', style: `left:${m.at * wide}px;width:${(m.to - m.at) * wide}px` }, h('b', {}, wideMonth < 110 ? (/-01-/.test(m.day) ? dateFmt({ year: 'numeric' }).format(asDate(m.day)) : dateFmt({ month: 'short' }).format(asDate(m.day))) : monthText(m.day)))),
        marks.map(([i]) => { const d = asDate(schAdd(SCH.from, i)); return h('span', { class: `mark ${[0, 6].includes(d.getUTCDay()) && wide >= 26 ? 'off' : ''} ${i === today ? 'now' : ''}`, style: `left:${i * wide}px` }, d.getUTCDate()) }),
        seen && h('span', { class: 'nowt', style: `left:${today * wide}px` }, t('act.today')))),
    h('div', { class: 'lanes' },
      h('div', { class: 'under', 'aria-hidden': 'true' },
        wide >= 9 && h('i', { class: 'weeks', style: `background-position-x:${(wide >= 26 ? 0 : first) * wide}px;background-size:${(wide >= 26 ? 1 : 7) * wide}px 100%` }),
        months.map((m) => h('i', { class: 'mline', style: `left:${m.at * wide}px` }))),
      lanes.map((l) => schLane(l, x)),
      h('div', { class: 'lane rest', 'aria-hidden': 'true' }, h('div', { class: 'who' })),
      seen && h('i', { class: 'nowline', 'aria-hidden': 'true', style: `left:${schName() + today * wide}px` }))),
  h('div', { id: 'sch-none', class: 'none', role: 'status' }))
  const one = chart.querySelector('.bar1')
  if (one) one.tabIndex = 0
}

/** Puts what overlaps on levels of its own. Gives the level of each bar and how many there are. */
function schLevels(bars) {
  const ends = []
  const at = bars.map((b) => {
    let n = ends.findIndex((end) => end <= b.from)
    if (n < 0) n = ends.length
    ends[n] = b.to
    return n
  })
  return [at, ends.length]
}
const schPen = document.createElement('canvas').getContext('2d')
const schFits = (text, px) => { schPen.font = `600 12px ${getComputedStyle(document.body).fontFamily}`; return schPen.measureText(text).width <= px }

/** The first words that fit, or nothing. */
function schShort(text, px) {
  const words = text.split(' ')
  while (words.pop() !== undefined && words.length) { const some = `${words.join(' ')}…`; if (schFits(some, px)) return some }
  return ''
}

function schLane(l, x) {
  const { what, wide } = SCH
  const ship = what === 'vessels'
  const strips = l.bars.filter((b) => b.what === 'ext')
  const bars = l.bars.filter((b) => b.what !== 'ext').sort((a, b) => (a.from < b.from ? -1 : a.from > b.from ? 1 : 0))
  const [levels, n] = schLevels(bars)
  const top = ship && l.back.length ? 26 : 11
  const under = top + Math.max(1, n) * 28 - 4
  const tall = Math.max(46, under + (strips.length ? 24 : 0) + (ship ? 6 : 11))
  const side = what === 'hire' && l.bars.find((b) => b.contract)
  const name = l.name || t(what === 'laycan' ? 'sch.no_port' : 'list.no_vessel')
  return h('div', { class: 'lane', 'data-id': l.key || 'none' },
    h('div', { class: 'who', title: [name, l.sub].filter(Boolean).join(' · ') }, h('b', { class: 'cut' }, name), (l.sub || side) && h('span', { class: 'sub cut' }, l.sub || side.no)),
    h('div', { class: 'track', style: `width:${SCH_DAYS * wide}px;min-height:${tall}px` },
      h('button', { type: 'button', class: 'btn small away', hidden: true, onclick: (e) => schTo(e.currentTarget.dataset.day) }),
      l.back.map((b) => schBar(b, x, 4, tall - 8)),
      bars.map((b, i) => b.whole && schWhole(b, x, top + levels[i] * 28)),
      bars.map((b, i) => schBar(b, x, top + levels[i] * 28, 24)),
      strips.map((b) => schBar(b, x, under + 2, 24))))
}
const schPlace = (a, b, x) => {
  const from = Math.max(0, schDays(SCH.from, a)), to = Math.min(SCH_DAYS, schDays(SCH.from, b))
  return { from, to, style: `left:${x(from)};width:calc(${x(Math.max(0, to - from))} - 1px);` }
}
const schWhole = (b, x, top) => { const p = schPlace(b.whole.from, b.whole.to, x); return p.to > p.from && h('i', { class: 'whole', style: `${p.style}top:${top - 3}px` }) }

const schWords = (b) => ({
  laycan: () => named(b.text) || b.no,
  turn: () => (b.amount == null ? t('turn.rate_open') : num(b.amount)),
  gap: () => t('turn.gap'),
  in: () => [t('sch.in'), b.party].filter(Boolean).join(' · '),
  out: () => [b.over && t('sch.over'), t('sch.out'), b.party].filter(Boolean).join(' · '),
  ext: () => t('sch.ext'),
  free: () => t('sch.free', { days: b.days ?? 0 }),
}[b.what]?.() ?? named(b.text) ?? '')
const schState = (b) => ({ turn: () => t(b.state === 'paid' ? 'sch.settled' : `turn.${b.state}`), laycan: () => [t(`status.${b.status}`), !b.firm && t('sch.optional')].filter(Boolean).join(' · ') }[b.what]?.() ?? '')
/** The lines of what a bar is, for the pointer and as its name. */
const schLines = (b) => [
  [b.no, b.turn && t('sch.turn', { n: b.turn })].filter(Boolean).join(' · ') || schWords(b),
  b.what === 'laycan' ? named(b.text) : b.no && !['turn'].includes(b.what) ? schWords(b) : null,
  b.what === 'in' || b.what === 'out' ? null : b.party,
  b.what === 'laycan' ? `${b.from.slice(0, 10)} ~ ${b.to.slice(0, 10)} ${t('clock.port')}` : `${stamp(b.from)} ~ ${stamp(b.to)} ${t('clock.gmt')}`,
  b.whole && t('sch.whole', { from: b.whole.from.slice(0, 10), to: b.whole.to.slice(0, 10) }),
  b.what === 'turn' ? [b.amount == null ? t('turn.rate_open') : `${b.currency} ${num(b.amount)}`, schState(b)].join(' · ') : schState(b),
].filter(Boolean)

function schBar(b, x, top, tall) {
  const p = schPlace(b.from, b.to, x)
  const px = (p.to - p.from) * SCH.wide
  const text = schWords(b)
  const color = b.what === 'laycan' ? `--c:var(--s-${STATUS_COLOR[b.status] ?? 'plain'})` : b.what === 'turn' ? `--c:var(--b-${b.state})` : ''
  const more = b.what === 'laycan' && b.party ? `${text} · ${b.party}` : text
  const said = schFits(more, px - 16) ? more : b.what === 'in' || schFits(text, px - 14) ? text : ['laycan', 'out'].includes(b.what) ? schShort(text, px - 14) : '' // an amount is never cut short
  return h('button', { type: 'button', tabindex: -1, class: `bar1 ${b.what} ${b.state ?? ''} ${b.firm === false ? 'maybe' : ''} ${b.over ? 'over' : ''}`, 'data-id': b.key, 'aria-label': schLines(b).join(', '), style: `${p.style}top:${top}px;height:${tall}px;${color}`,
    onclick: () => schPress(b), onpointerenter: (e) => schTip(e.currentTarget, b), onpointerleave: () => schTip(null), onfocus: (e) => { schRove(e.currentTarget); if (e.currentTarget.matches(':focus-visible')) schTip(e.currentTarget, b) }, onblur: () => schTip(null) },
  (b.beyond ?? []).map((o) => { const q = schPlace(o.from, o.to, x); const all = p.to - p.from; return all > 0 && h('i', { class: 'beyond', style: `left:${((q.from - p.from) / all) * 100}%;width:${((q.to - q.from) / all) * 100}%` }) }),
  said && h('span', {}, said))
}
function schPress(b) {
  schTip(null)
  if (!b.contract) return openNew()
  go(b.what === 'turn' || b.what === 'gap' ? `contracts/${b.contract}/turns` : b.what === 'ext' ? `contracts/${b.contract}/options` : `contracts/${b.contract}`)
}

function schTip(by, b) {
  SCH.tip?.remove()
  SCH.tip = null
  if (!by) return
  const box = h('div', { class: 'tip', role: 'tooltip' }, schLines(b).map((line, i) => h(i ? 'span' : 'b', {}, line)))
  document.body.append(box)
  const r = by.getBoundingClientRect(), c = schChart().getBoundingClientRect()
  box.style.left = `${Math.max(8, Math.min(Math.max(r.left, c.left + schName()), innerWidth - box.offsetWidth - 8))}px`
  box.style.top = `${r.bottom + 6 + box.offsetHeight > innerHeight - 8 ? r.top - box.offsetHeight - 6 : r.bottom + 6}px`
  SCH.tip = box
}

function schLegend() {
  const item = (cls, color, text) => h('span', {}, h('i', { class: cls, style: color && `--c:var(--${color})` }), text)
  if (SCH.what === 'hire') return SCH_STATES.map((s) => item(s === 'gap' ? 'gap' : '', `b-${s}`, s === 'gap' ? t('turn.gap') : s === 'paid' ? t('sch.settled') : t(`turn.${s}`)))
  if (SCH.what === 'vessels') return [item('in', null, t('sch.in')), item('out', null, t('sch.out')), item('ext', null, t('sch.ext')), item('free', null, t('sch.free_name')), item('overs', null, t('sch.over'))]
  const there = new Set((SCH.data.lanes ?? []).flatMap((l) => l.bars.map((b) => b.status)))
  const maybe = (SCH.data.lanes ?? []).some((l) => l.bars.some((b) => !b.firm))
  return [...SCH_STATUS.filter((s) => there.has(s)).map((s) => item('', `s-${STATUS_COLOR[s]}`, t(`status.${s}`))), maybe && item('maybe', 's-plain', t('sch.optional'))]
}

// ---------- moving ----------
let schFrame = 0
function schScrolled() {
  schTip(null)
  cancelAnimationFrame(schFrame)
  schFrame = requestAnimationFrame(schSeen)
  clearTimeout(SCH.idle)
  SCH.idle = setTimeout(() => {
    const c = schChart()
    if (!c || W.shown !== 'schedule') return
    const edge = 40
    const a = c.scrollLeft / SCH.wide, b = a + (c.clientWidth - schName()) / SCH.wide
    if (b - a < SCH_DAYS / 2 && (a < edge || b > SCH_DAYS - edge)) schTo(schAdd(SCH.from, Math.round((a + b) / 2)), 0.5, true)
  }, 180)
}
/** Goes to a day. When it is near the end of what was read, the stretch around it is read first. */
async function schTo(day, part = 0.5, anew = false) {
  const at = schDays(SCH.from, day)
  const room = schChart().clientWidth / SCH.wide
  if (!anew && at > room && at < SCH_DAYS - room) { schScroll(at, part); return schSeen() }
  const mine = ++SCH.turn
  const from = SCH.from
  SCH.from = schAdd(day, -SCH_DAYS / 2)
  try {
    const { what } = SCH
    const data = await schRead(what)
    if (mine !== SCH.turn || W.shown !== 'schedule' || SCH.what !== what) return
    SCH.data = data
    const top = schChart().scrollTop
    const key = document.activeElement?.closest?.('.bar1')?.dataset.id
    schBoard()
    schScroll(schDays(SCH.from, day), part)
    schChart().scrollTop = top
    if (key) schChart().querySelector(`.bar1[data-id="${CSS.escape(key)}"]`)?.focus({ preventScroll: true })
    schSeen()
  } catch (e) { if (mine === SCH.turn) SCH.from = from; sayError(e) }
}
function schStep(way) {
  const c = schChart()
  const days = (c.clientWidth - schName()) / SCH.wide
  schTo(schAdd(SCH.from, Math.round(schMiddle() + way * days * 0.8)))
}
/** The day in the middle stays there. */
function schZoom(wide) {
  const c = schChart()
  const mid = schMiddle()
  const top = c.scrollTop
  // The whole board has to be wider than the window, and a day not wider than a hand.
  SCH.wide = Math.max((c.clientWidth - schName()) / SCH_DAYS, 2.5, Math.min(64, wide))
  schBoard()
  schScroll(mid)
  c.scrollTop = top
  schSeen()
}
/** Says when nothing stands in the part that is seen, and leads to the nearest bar. */
function schSeen() {
  const c = schChart(), box = byId('sch-none')
  if (!c || !box) return
  const a = c.scrollLeft / SCH.wide, b = a + (c.clientWidth - schName()) / SCH.wide
  let some = false
  const nears = (SCH.data.lanes ?? []).map((l) => {
    let near = null
    for (const bar of [...l.bars, ...l.back]) {
      const [p, q] = [schDays(SCH.from, bar.from), schDays(SCH.from, bar.to)]
      if (p < b && q > a) { some = true; return null }
      const away = p >= b ? p - b : a - q
      if (!near || away < near.away) near = { away, day: (p >= b ? bar.from : bar.to).slice(0, 10), next: p >= b }
    }
    return near
  })
  const near = nears.reduce((best, n) => (n && (!best || n.away < best.away) ? n : best), null)
  // A line with nothing to see says where its bar is. When none has any, one box says it for all.
  c.querySelectorAll('.away').forEach((el, i) => {
    const n = some ? nears[i] : null
    el.hidden = !n
    if (!n || el.dataset.day === n.day) return
    el.dataset.day = n.day
    el.setAttribute('aria-label', t('sch.to', { day: dayText(n.day) }))
    el.replaceChildren(...(n.next ? [dayNear(n.day), svg('right', 13)] : [svg('left', 13), dayNear(n.day)]))
  })
  const day = some ? null : near?.day ?? SCH.data.near
  const filter = SCH.filter[SCH.what]
  const asked = !!(filter.side || filter.status?.length || filter.state?.length)
  const key = some ? '' : `${day}`
  if (box.dataset.key === key && box.childNodes.length) return
  box.dataset.key = key
  box.replaceChildren(...(some ? [] : [h('div', { class: 'nonebox' }, h('span', {}, t(day ? 'sch.none' : `sch.never_${SCH.what}`)), day && btn(t('sch.to', { day: dayNear(day) }), () => schTo(day), 'small'),
    !day && asked && btn(t('act.clear_filter'), () => schFilter({ side: '', ...(SCH.what === 'hire' ? { state: [] } : { status: [] }) }), 'small'))]))
}

function schRove(el) {
  for (const x of schChart().querySelectorAll('.bar1[tabindex="0"]')) if (x !== el) x.tabIndex = -1
  el.tabIndex = 0
}
function schKeys(e) {
  if (e.key === 'Escape') return schTip(null)
  const now = e.target.closest?.('.bar1')
  if (!now) return
  const lanes = [...schChart().querySelectorAll('.lane')].map((l) => [...l.querySelectorAll('.bar1')].sort((a, b) => a.offsetLeft - b.offsetLeft || a.offsetTop - b.offsetTop)).filter((l) => l.length)
  const row = lanes.findIndex((l) => l.includes(now)), at = lanes[row].indexOf(now)
  const nearest = (l) => l?.reduce((best, x) => (Math.abs(x.offsetLeft - now.offsetLeft) < Math.abs(best.offsetLeft - now.offsetLeft) ? x : best))
  const to = { ArrowRight: () => lanes[row][at + 1], ArrowLeft: () => lanes[row][at - 1], ArrowDown: () => nearest(lanes[row + 1]), ArrowUp: () => nearest(lanes[row - 1]), Home: () => lanes[row][0], End: () => lanes[row].at(-1) }[e.key]
  if (!to) return
  e.preventDefault()
  const next = to()
  if (!next) return
  const c = schChart()
  const left = next.offsetLeft, seen = c.clientWidth - schName()
  if (left < c.scrollLeft || left + Math.min(next.offsetWidth, seen) > c.scrollLeft + seen) c.scrollLeft = left - 24
  next.focus({ preventScroll: true })
  next.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  // The scroll above takes the words away; they come back once it is over.
  requestAnimationFrame(() => requestAnimationFrame(() => { if (document.activeElement === next) next.dispatchEvent(new FocusEvent('focus')) }))
}

function schFilter(change) {
  Object.assign(SCH.filter[SCH.what], change)
  SCH.mid = schAdd(SCH.from, Math.round(schMiddle()))
  return refresh()
}
function schFilterOpen() {
  const hire = SCH.what === 'hire'
  const key = hire ? 'state' : 'status'
  const now = SCH.filter[SCH.what]
  const picked = new Set(now[key])
  let { side } = now
  const dlg = dialog({ title: t('act.filter'), width: 460, body: [
    tickBoxes(t('f.status'), hire ? SCH_STATES : SCH_STATUS, picked, (s) => (hire ? (s === 'paid' ? t('sch.settled') : t(`turn.${s}`)) : t(`status.${s}`))),
    field(t('filter.side'), select(side, [['', t('act.all')], ['in', t(hire ? 'filter.pay' : 'filter.in')], ['out', t(hire ? 'filter.get' : 'filter.out')]], (v) => { side = v }, { 'aria-label': t('filter.side') })),
  ], foot: [btn(t('act.clear_filter'), () => { dlg.close(true); schFilter({ side: '', [key]: [] }) }, 'quiet'), h('span', { class: 'gap' }), btn(t('act.cancel'), () => dlg.close()), btn(t('filter.use'), () => { dlg.close(true); schFilter({ side, [key]: [...picked] }) }, 'main', { id: 'filter-use' })] })
}
let schSize = 0
addEventListener('resize', () => { clearTimeout(schSize); schSize = setTimeout(() => { if (W.shown === 'schedule' && SCH.data && schChart()) schZoom(SCH.wide) }, 120) })

// The schedule: one line for each vessel, a bar from the day a survey opens to the day it must be done.
const plan0 = { from: null, months: 12, look: 'bars', kinds: { survey: true, audit: true, renewal: true } }
const span = () => { const from = plan0.from ?? `${today().slice(0, 7)}-01`; return { from, to: addMonths(from, plan0.months) } }
const readSchedule = () => call('schedule', { from: plan0.from, months: plan0.months })
const itemGroup = (i) => (i.audit ? 'audit' : i.renewal ? 'renewal' : 'survey')
const shown = (items) => items.filter((i) => plan0.kinds[itemGroup(i)])
/** The days it can be done on, one text for each window: between two of them nothing can be done. */
const windowsOf = (i) => (i.windows ?? [[i.opens, i.due]]).map(([a, b]) => (a && b && a !== b ? t('plan.period', { from: a, to: b }) : b ?? a)).filter(Boolean)
const windowText = (i) => windowsOf(i).join(', ') || t('item.no_date')
const windowLines = (i) => { const all = windowsOf(i); return all.length ? all.map((x) => h('div', {}, x)) : t('item.no_date') }

function drawSchedule() {
  const { from, to } = span()
  const see = (change) => { Object.assign(plan0, change); load() }
  const move = (n) => see({ from: n ? addMonths(from, n * Math.max(1, Math.round(plan0.months / 2))) : null })
  const every = Object.values(plan0.kinds).every(Boolean)
  const top = h('div', { class: 'filters' },
    pickOne(plan0.months, [3, 12, 36, 60].map((n) => [n, t('schedule.months', { n })]), (n) => see({ months: n }), t('schedule.range')),
    h('div', { class: 'steps' }, icoBtn('left', t('schedule.prev'), () => move(-1), { id: 'schedule-prev' }), h('b', { class: 'date', 'aria-live': 'polite' }, `${from.slice(0, 7)} ~ ${addMonths(to, -1).slice(0, 7)}`), icoBtn('right', t('schedule.next'), () => move(1), { id: 'schedule-next' }),
      btn(t('common.today'), () => move(0), 'small', { id: 'schedule-today', disabled: !plan0.from })),
    h('span', { class: 'gap' }),
    h('div', { class: 'row', role: 'group', 'aria-label': t('schedule.kinds') }, ['survey', 'audit', 'renewal'].map((k) => chip([plan0.kinds[k] && svg('check', 13), t(k === 'renewal' ? 'item.renew_group' : `item.${k}`)], () => { plan0.kinds[k] = !plan0.kinds[k]; draw() }, plan0.kinds[k], { id: `kind-${k}` }))),
    pickOne(plan0.look, [['bars', t('schedule.bars')], ['list', t('schedule.list')]], (v) => { plan0.look = v; draw() }, t('schedule.look')))
  const inside = (i) => i.due && i.due >= from && (i.opens ?? i.due) < to
  const any = V.rows.some((r) => shown(r.items).some(inside)) || shown(V.late).length > 0
  const body = any ? (plan0.look === 'bars' ? gantt() : monthList()) : h('div', { class: 'card' }, nothing(t('schedule.empty'),
    plan0.months < 60 && btn(t('schedule.see_60'), () => see({ months: 60 }), '', { id: 'see-60' }),
    !every && btn(t('common.clear_filters'), () => { plan0.kinds = { survey: true, audit: true, renewal: true }; draw() })))
  return h('div', {}, top, body)
}

/** The arrows go from bar to bar, and up or down to the nearest one of another vessel. */
function walkBars(e) {
  const at = document.activeElement
  if (!e.key.startsWith('Arrow') || !at.matches('.bar')) return
  e.preventDefault()
  const box = e.currentTarget, line = at.closest('.line'), bars = [...box.querySelectorAll('.bar')]
  if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') return bars[bars.indexOf(at) + (e.key === 'ArrowRight' ? 1 : -1)]?.focus()
  const lines = [...box.children].filter((l) => l === line || l.querySelector('.bar')), x = at.getBoundingClientRect().left
  const next = lines[lines.indexOf(line) + (e.key === 'ArrowDown' ? 1 : -1)]
  const far = (b) => Math.abs(b.getBoundingClientRect().left - x)
  if (next) [...next.querySelectorAll('.bar')].sort((a, b) => far(a) - far(b))[0]?.focus()
}
function gantt() {
  const { from, to } = span()
  const all = between(from, to)
  const at = (d) => Math.min(100, Math.max(0, between(from, d) / all * 100))
  // A month needs about 40 pixels to say its name.
  const wide = (byId('view').clientWidth - (innerWidth > 760 ? 250 : 160)) / plan0.months
  const step = [1, 2, 3, 6, 12].find((n) => n >= (plan0.months > 36 ? 6 : plan0.months > 12 ? 3 : 1) && n * wide >= 40) ?? 12
  const months = Array.from({ length: Math.ceil(plan0.months / step) }, (_, i) => addMonths(from, i * step))
  const grid = () => h('div', { class: 'grid' }, months.slice(1).map((m) => h('i', { style: `left:${at(m)}%` })))
  const covered = today() >= from && today() < to
  const now = covered && h('div', { class: 'now', style: `left:${at(today())}%` })
  const monthName = (m, i) => [h('small', {}, m.slice(0, 4) !== months[i - 1]?.slice(0, 4) && m.slice(0, 4)), new Intl.DateTimeFormat(lang, { timeZone: 'UTC', month: 'short' }).format(dayMs(m))]
  const row = (r) => {
    const ends = []
    // What was missed before this period still stands at its left edge while the period holds today.
    const gone = (i) => covered && i.state === 'overdue' && i.due < from
    const bars = shown(r.items).filter((i) => i.due && (gone(i) || (i.due >= from && (i.opens ?? i.due) < to))).map((i) => {
      const a = at(i.opens ?? i.due), b = gone(i) ? 1.2 : Math.max(at(i.due), a + 0.6)
      let lane = ends.findIndex((e) => e < a)
      if (lane < 0) lane = ends.length
      ends[lane] = b
      const inBar = (d) => (at(d) - a) / (b - a) * 100
      const words = [`${r.name} · ${itemTitle(i)}`, windowText(i), leftText(i.left)]
      return h('button', { type: 'button', class: `bar b-${i.state}${i.opens < from ? ' open-left' : ''}${i.due > to ? ' open-right' : ''}`, 'data-id': `item-${i.id}`, 'data-item': i.id, 'data-key': `bar-${i.id}`, 'aria-label': words.join(', '), style: `left:${a}%;width:${b - a}%;top:${8 + lane * 24}px`, onclick: () => { tip(); openItem(i.id) }, onmousemove: (e) => tip(words, e), onmouseleave: () => tip(), onfocus: (e) => tip(words, e.target), onblur: () => tip() },
        h('span', { class: 'body' }, i.gap && !gone(i) && h('span', { class: 'rest', style: `left:${inBar(i.gap[0])}%;width:${inBar(i.gap[1]) - inBar(i.gap[0])}%` }), i.base > from && i.base < to && i.base !== i.due && h('span', { class: 'base', style: `left:${inBar(i.base)}%` }), i.booking && svg('anchor', 12)))
    })
    const stays = (r.ports ?? []).filter((p) => p.depart >= from && p.arrive < to).map((p) => {
      const words = t('schedule.stay', { port: p.port, from: p.arrive, to: p.depart })
      return h('div', { class: 'stay', role: 'img', 'aria-label': words, style: `left:${at(p.arrive)}%;width:${at(addDay(p.depart)) - at(p.arrive)}%`, onmousemove: (e) => tip(words, e), onmouseleave: () => tip() })
    })
    return h('div', { class: 'line', 'data-id': `vessel-${r.id}` }, h('button', { type: 'button', class: 'who', 'data-key': `who-${r.id}`, onclick: () => go('vessels', { vessel: r.id }) }, statePic(r.state, { named: true }), h('span', { title: r.name }, r.name), r.id === 'company' && svg('building', 15)),
      h('div', { class: 'track', style: `min-height:${Math.max(40, 16 + ends.length * 24)}px` }, grid(), stays, bars, !bars.length && h('span', { class: 'word' }, t(r.state === 'none' ? 'schedule.none' : 'schedule.outside')), now && now.cloneNode()))
  }
  return h('div', { class: 'gantt', onkeydown: walkBars },
    h('div', { class: 'line head' }, h('div', { class: 'who' }, t('schedule.vessel')), h('div', { class: 'track months' }, months.map((m, i) => h('span', { style: `width:${at(months[i + 1] ?? to) - at(m)}%` }, monthName(m, i))), now && now.cloneNode())),
    V.rows.map(row))
}
const addDay = (d) => isoDay(dayMs(d) + DAY)

function monthList() {
  const { from, to } = span()
  const items = shown(V.rows.flatMap((r) => r.items)).filter((i) => i.due && i.due >= from && (i.opens ?? i.due) < to && i.state !== 'overdue').sort((a, b) => a.due < b.due ? -1 : 1)
  const late = shown(V.late)
  const groups = [...Map.groupBy(items, (i) => i.due.slice(0, 7))].map(([m, list]) => [monthWord(dayMs(`${m}-01`)), list])
  if (late.length) groups.unshift([t('schedule.late'), late, 't-overdue'])
  return h('div', { class: 'card' }, itemTable(groups, true))
}
/** Items with their dates; on a vessel's own page its name is left out. `groups` is one list, or `[title, list]` for each part. `note` stands under the overdue ones. */
function itemTable(groups, named = false, extra = null, note = null) {
  const parts = Array.isArray(groups[0]) ? groups : [[null, groups]]
  const heads = [named && 'vessel', 'items', 'window', 'due', 'left', 'status'].filter(Boolean)
  const row = (i) => h('tr', { 'data-id': `item-${i.id}`, 'data-go': i.id, 'data-item': i.id, onclick: () => openItem(i.id) },
    named && h('td', { class: 'main' }, h('b', { title: whose(i) }, whose(i))),
    h('td', { class: named ? 'rest' : 'main' }, h('button', { type: 'button', class: 'link', 'data-key': `item-${i.id}`, title: itemTitle(i) }, itemTitle(i)), i.manual && [' ', h('span', { class: 'tag' }, t('item.manual'))], i.recheck && [' ', h('span', { class: 'tag look' }, t('item.recheck'))], i.booking && [' ', h('span', { class: 'tag sea' }, t(`status.${i.booking.status}`))], i.handled === 'waiting' && [' ', h('span', { class: 'tag' }, t('item.waiting'))], i.opens && i.due && i.opens !== i.due && h('span', { class: 'under-name date' }, windowLines(i))),
    h('td', { class: 'rest date period' }, i.opens && i.due && i.opens !== i.due ? windowLines(i) : ''),
    h('td', { class: 'side date due' }, i.due ?? t('item.no_date')),
    h('td', { class: `side date t-${i.state}` }, leftText(i.left)),
    h('td', { class: 'state-cell' }, stateWord(i.state)),
    extra && h('td', { class: 'side act' }, extra(i)))
  return h('table', { class: 'folds keep items' },
    h('thead', {}, h('tr', {}, heads.map((k) => h('th', { scope: 'col', class: k === 'window' ? 'period' : '' }, t(`table.${k}`))), extra && h('th', { scope: 'col' }, h('span', { class: 'sr' }, t('item.receive'))))),
    parts.map(([title, list, cls = '']) => h('tbody', {}, title && h('tr', { class: 'part' }, h('th', { scope: 'rowgroup', colspan: heads.length, class: cls }, title)), list.map((i, n) => [row(i), note && i.state === 'overdue' && list[n + 1]?.state !== 'overdue' && h('tr', { class: 'after' }, h('td', { colspan: heads.length + (extra ? 1 : 0) }, h('p', { class: 'note-line warn' }, svg('warn'), note)))]))))
}

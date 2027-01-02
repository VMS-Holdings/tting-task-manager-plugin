// The month: every date of the chosen fields, in the color of its field.
const Cal = { month: null, keys: ['ends'], folder: null, filter: null, day: null }
const calTone = (key) => (key === 'event' ? 5 : key === 'ends' ? 1 : key === 'notice' ? 2 : [3, 4, 6][Cal.keys.filter((k) => !['ends', 'notice'].includes(k)).indexOf(key) % 3] ?? 6)
/** The days on the page: whole weeks from Sunday, five of them or six. */
function calDays(month) {
  const [y, m] = month.split('-').map(Number)
  const first = new Date(y, m - 1, 1), last = new Date(y, m, 0).getDate()
  const lead = first.getDay()
  return Array.from({ length: Math.max(35, Math.ceil((lead + last) / 7) * 7) }, (_, i) => iso(new Date(y, m - 1, 1 - lead + i)))
}
/** How many lines fit in a day, so that the whole month stays on the screen. */
const calFit = (weeks) => Math.max(2, Math.floor(((innerHeight - 174) / weeks - 28) / 22))
let calTall = innerHeight
addEventListener('resize', () => { if (calTall !== innerHeight && document.querySelector('.month')) { calTall = innerHeight; clearTimeout(Cal.wait); Cal.wait = setTimeout(reread, 200) } })
const calMove = (n) => { const [y, m] = Cal.month.split('-').map(Number); const d = new Date(y, m - 1 + n, 1); if (d.getFullYear() < 1900 || d.getFullYear() > 2199) return; Cal.month = iso(d).slice(0, 7); Cal.day = null; reread() }
const dateFields = () => S.fields.filter((f) => f.kind === 'date')
const fieldName = (key) => (key === 'event' ? t('cal.event') : S.fields.find((f) => f.key === key)?.name ?? '')

SCREENS.cal = {
  async load() {
    Cal.month ??= S.today.slice(0, 7)
    Cal.keys = Cal.keys.filter((k) => S.fields.some((f) => f.key === k))
    if (Cal.folder && !S.folders.some((f) => f.id === Cal.folder)) Cal.folder = null
    const days = calDays(Cal.month)
    return { days, ...await call('calendar', { from: days[0], to: days.at(-1), keys: Cal.keys, folder: Cal.folder, filter: Cal.filter }) }
  },
  draw(d) {
    const [y, m] = Cal.month.split('-').map(Number)
    const on = Map.groupBy ? Map.groupBy(d.events, (e) => e.date) : d.events.reduce((a, e) => a.set(e.date, [...(a.get(e.date) ?? []), e]), new Map())
    const names = new Map(d.holidays.map((x) => [x.date, x.name]))
    const n = filterCount(Cal.filter)
    const fit = calFit(d.days.length / 7)
    const keys = [...Cal.keys, ...(d.events.some((e) => e.key === 'event') ? ['event'] : [])]
    const title = btn(monthName(y, m), (e) => calPick(e.currentTarget), 'quiet month-name', { id: 'cal-month' })
    return [topBar(t('menu.cal')),
      h('div', { class: 'tools' },
        tool('box', S.folders.find((f) => f.id === Cal.folder)?.name ?? t('cal.all_folders'), (e) => menu(e.currentTarget, [{ text: t('cal.all_folders'), on: !Cal.folder, run: () => { Cal.folder = null; reread() } }, null, ...S.folders.map((f) => ({ icon: 'box', text: f.name, on: Cal.folder === f.id, run: () => { Cal.folder = f.id; reread() } }))]), { on: !!Cal.folder }),
        tool('filter', n ? t('cal.filter_n', { n }) : t('cal.filter'), (e) => filterBox(e.currentTarget, Cal.filter, (f) => { Cal.filter = f; reread() }), { on: n > 0 }),
        tool('cal', t('cal.fields_n', { n: Cal.keys.length }), (e) => calFields(e.currentTarget), { on: true, id: 'cal-fields' }), h('span', { class: 'gap' }), askHere()),
      h('div', { class: 'calbar' },
        h('div', { class: 'row legend' }, keys.length ? keys.map((k) => pill(fieldName(k), 'k' + calTone(k))) : h('span', { class: 'tiny' }, t('cal.no_fields'))),
        title,
        h('div', { class: 'row' }, btn(t('cal.prev'), () => calMove(-1), 's', { id: 'cal-prev', icon: 'left' }), btn([t('cal.next'), svg('right', 14)], () => calMove(1), 's', { id: 'cal-next' }), btn(t('cal.today'), () => { Cal.month = S.today.slice(0, 7); Cal.day = null; reread() }, 's', { id: 'cal-today' }))),
      h('div', { class: 'body flush' },
        h('div', { class: 'month' },
          d.days.slice(0, 7).map((x) => h('div', { class: 'wd' }, new Intl.DateTimeFormat(lang, { weekday: 'short' }).format(day(x)))),
          d.days.map((x, i) => {
            const all = on.get(x) ?? []
            const cls = ['day', (i % 7 === 0 || i % 7 === 6) && 'off', x.slice(0, 7) !== Cal.month && 'out', x === S.today && 'today', x === Cal.day && 'open'].filter(Boolean).join(' ')
            return h('div', { class: cls, 'data-day': x }, h('header', {}, names.has(x) && clip(names.get(x), { class: 'none' }), h('b', {}, Number(x.slice(8)))),
              all.length > 0 && h('button', { class: 'dots-only', type: 'button', 'aria-label': t('cal.day_n', { date: longDay(x), n: all.length }), onclick: () => { Cal.day = x; reread() } }, all.slice(0, 4).map((e) => h('i', { style: `background:var(--c${calTone(e.key)})` }))),
              all.slice(0, all.length > fit ? fit - 1 : fit).map(calEvent),
              all.length > fit && link(t('cal.more', { n: all.length - fit + 1 }), (e) => pop(e.currentTarget, () => [h('p', { class: 'strong' }, longDay(x)), all.map(calEvent)], { width: 260, cls: 'daybox' })))
          })),
        Cal.day && h('section', { class: 'daylist' }, h('h3', {}, longDay(Cal.day)), (on.get(Cal.day) ?? []).map(calEvent))),
    ]
  },
}
const calEvent = (e) => h('button', { class: 'ev k' + calTone(e.key), type: 'button', 'data-contract': e.contract, 'data-id': `${e.key}:${e.contract ?? e.alert}`, title: `${fieldName(e.key)}: ${e.name}`, onclick: () => { closePop(false); e.contract ? go('detail', { id: e.contract }) : go('alerts', { edit: e.alert }) } }, h('span', { class: 'clip' }, e.name))
const calFields = (anchor) => pop(anchor, () => h('div', { class: 'checks' }, dateFields().map((f) => h('label', { class: 'mi' }, h('input', { type: 'checkbox', checked: Cal.keys.includes(f.key), onchange: (e) => { Cal.keys = e.target.checked ? [...Cal.keys, f.key] : Cal.keys.filter((k) => k !== f.key); reread() } }), h('span', {}, f.name)))))
function calPick(anchor) {
  let year = Number(Cal.month.slice(0, 4))
  const box = pop(anchor, () => h('div'), { width: 250, cls: 'monthbox' })
  const draw = () => putIn(box, h('div', { class: 'row' }, icoBtn('left', t('cal.prev_year'), () => { year = Math.max(1900, year - 1); draw() }, 's'), h('b', { class: 'num gap', style: 'text-align:center' }, year), icoBtn('right', t('cal.next_year'), () => { year = Math.min(2199, year + 1); draw() }, 's')),
    h('div', { class: 'months' }, Array.from({ length: 12 }, (_, i) => { const v = `${year}-${String(i + 1).padStart(2, '0')}`; return btn(new Intl.DateTimeFormat(lang, { month: 'short' }).format(new Date(year, i, 1)), () => { Cal.month = v; Cal.day = null; closePop(); reread() }, v === Cal.month ? 'main s' : 'quiet s') })))
  if (box) { draw(); box.place(); box.querySelector('.main, button')?.focus() }
}

// Works on the days they are due, by month or by week. Those without a day wait at the side.
const CALENDAR = { by: 'month', at: null, seen: '' }
const dayAfter = (day, n) => { const d = dateOf(day); d.setDate(d.getDate() + n); return ymd(d) }
/** 0 for Sunday, as the language begins its week. */
const weekStart = () => { try { const l = new Intl.Locale(lang === 'ko' ? 'ko-KR' : lang === 'en' ? 'en-US' : lang), info = l.getWeekInfo?.() ?? l.weekInfo; return (info?.firstDay ?? 7) % 7 } catch { return 0 } }
const placed = (w) => w.due ?? w.start
const TURN = { doing: 2, open: 1, hold: 3, done: 4, cancelled: 4 }
const placeRank = (w) => w.late ? 0 : TURN[w.status]
const entryLook = (w) => w.late ? 'red' : w.status === 'done' || w.status === 'cancelled' ? 'shut' : w.status

function workTip(w) {
  return [h('b', {}, `#${w.number} ${w.title}`), h('div', {}, [t('work_status.' + w.status), t('priority.' + w.priority)].join(' · ')), assetOf(w.asset) && h('div', {}, assetOf(w.asset).name), w.assignees.length > 0 && h('div', {}, w.assignees.map((id) => nameOf('people', id)).join(', ')), w.due != null && h('div', {}, `${t('common.due')} ${dueText(w)}`)]
}
let tipBox = null
const hideTip = () => { tipBox?.remove(); tipBox = null }
function showTip(from, nodes) {
  hideTip()
  tipBox = h('div', { class: 'tip work-tip', role: 'tooltip' }, nodes)
  document.body.append(tipBox)
  const r = from.getBoundingClientRect(), m = tipBox.getBoundingClientRect()
  tipBox.style.left = Math.max(8, Math.min(r.left, innerWidth - m.width - 8)) + 'px'
  tipBox.style.top = (r.bottom + m.height + 8 > innerHeight ? r.top - m.height - 6 : r.bottom + 6) + 'px'
}
const entry = (w) => h('button', { class: 'entry ' + entryLook(w), type: 'button', 'data-id': w.id, id: 'row-work-' + w.id, 'aria-current': U.at.work === w.id ? 'true' : null, 'aria-label': `${w.title}, ${w.late ? t('work.due_late') : t('work_status.' + w.status)}`, onmouseenter: (e) => showTip(e.currentTarget, workTip(w)), onmouseleave: hideTip, onfocus: (e) => { if (e.currentTarget.matches(':focus-visible')) showTip(e.currentTarget, workTip(w)) }, onblur: hideTip, onclick: () => { hideTip(); WINDOWS.at(-1)?.close(true); openHere(w) } }, svg(w.late ? 'late' : WORK_LOOK[w.status][1], 12), h('span', { class: 'cut' }, w.title))

WORK_VIEWS.calendar = (found) => {
  hideTip()
  CALENDAR.at ??= S.today
  const month = CALENDAR.by === 'month', at = dateOf(CALENDAR.at), days = {}, loose = []
  for (const w of found) { const ms = placed(w); if (ms == null) { if (ACTIVE.includes(w.status)) loose.push(w) } else (days[ymd(ms)] ??= []).push(w) }
  for (const list of Object.values(days)) list.sort((a, b) => placeRank(a) - placeRank(b) || RANK[a.priority] - RANK[b.priority])
  const from = month ? new Date(at.getFullYear(), at.getMonth(), 1) : at, back = (from.getDay() - weekStart() + 7) % 7, first = dayAfter(ymd(from), -back)
  const count = month ? Math.ceil((back + new Date(at.getFullYear(), at.getMonth() + 1, 0).getDate()) / 7) * 7 : 7, most = month ? 3 : 14
  const move = (n) => { CALENDAR.at = month ? ymd(new Date(at.getFullYear(), at.getMonth() + n, 1)) : dayAfter(CALENDAR.at, n * 7); redraw() }
  const title = month ? new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' }).format(at) : new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'short', day: 'numeric' }).formatRange(dateOf(first), dateOf(dayAfter(first, 6)))
  const cell = (day) => {
    const list = days[day] ?? [], out = month && dateOf(day).getMonth() !== at.getMonth()
    return h('div', { class: 'day' + (out ? ' out' : ''), 'data-id': 'day' + day }, h('button', { class: 'fill', type: 'button', title: t('work.new_on', { date: dayText(day) }), 'aria-label': t('work.new_on', { date: dayText(day) }), onclick: () => FORMS.work({ due: noonOf(day) }) }),
      h('span', { class: 'date-no' + (day === S.today ? ' today' : ''), 'aria-current': day === S.today ? 'date' : null }, dateOf(day).getDate()), list.slice(0, most).map(entry), list.length > most && h('button', { class: 'link more-day', type: 'button', 'aria-label': t('work.day_all', { date: dayText(day), n: list.length }), onclick: () => openWindow({ title: dayText(day), kind: 'dialog', body: () => h('div', { class: 'day-list' }, list.map(entry)) }) }, '+' + (list.length - most)))
  }
  if (CALENDAR.seen !== CALENDAR.by + CALENDAR.at) { CALENDAR.seen = CALENDAR.by + CALENDAR.at; requestAnimationFrame(() => document.querySelector('.date-no.today')?.closest('.day').scrollIntoView({ block: 'nearest' })) }
  const names = Array.from({ length: 7 }, (_, i) => h('div', { class: 'week-day' }, new Intl.DateTimeFormat(lang, { weekday: 'short' }).format(dateOf(dayAfter(first, i)))))
  return beside([h('div', { class: 'cal-head' }, icoBtn('left', t(month ? 'work.month_before' : 'work.week_before'), () => move(-1), { id: 'cal-before' }), icoBtn('right', t(month ? 'work.month_next' : 'work.week_next'), () => move(1), { id: 'cal-next' }), h('h2', { 'aria-live': 'polite' }, title), btn(t('work.today'), () => { CALENDAR.at = S.today; redraw() }, 'small', { id: 'cal-today' }), gap(), segment([['month', null, t('work.by_month')], ['week', null, t('work.by_week')]], CALENDAR.by, (v) => { CALENDAR.by = v; redraw() })),
    h('div', { class: 'cal-body' }, h('div', { class: 'cal ' + CALENDAR.by, style: `--rows:${count / 7}` }, names, Array.from({ length: count }, (_, i) => cell(dayAfter(first, i)))),
      h('div', { class: 'loose' }, h('div', { class: 'cap' }, t('work.no_day'), ' ', h('span', { class: 'count soft' }, loose.length)), loose.slice(0, 200).map(entry), !loose.length && h('p', { class: 'tiny' }, t('work.no_day_none'))))])
}

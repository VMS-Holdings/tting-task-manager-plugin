// How the list is used: what was read, whether the list keeps its shape, and which sources are hardly read.
/** `rows`: the blogs in the order they stand in while the monitor is open. One that moved away when it is ticked would look lost. */
const M = { days: 7, read: 7, data: null, failed: '', table: false, rows: [] }
const RANGES = [7, 30]

async function loadMonitor() {
  const { days } = M
  let got
  try { got = await call('monitor', { days }) } catch (e) {
    M.failed = errorText(e)
    if (M.data) sayError(e)
  }
  await released()
  if (M.days !== days) return
  if (got) Object.assign(M, { data: got, read: days, failed: '' })
  else M.days = M.read
  if (U.tab === 'monitor' && !D) paintMonitor()
}
const swatch = (b) => h('i', { class: `swatch ${b}`, 'aria-hidden': 'true' })

// ---------- numbers ----------
function tile(icon, label, value, note) {
  return h('div', { class: 'tile' }, h('p', { class: 'label' }, svg(icon, 14), label), h('p', { class: 'value num' }, value), h('p', { class: 'sub num' }, note))
}
function tiles({ totals: now, before }) {
  const was = (v) => (before.shown ? t('monitor.before', { value: v }) : t('monitor.no_before'))
  return h('div', { class: 'tiles' },
    tile('eye', t('monitor.opened'), comma(now.opened), was(comma(before.opened))),
    tile('chart', t('monitor.rate'), percent(now.opened, now.shown), t('monitor.of_shown', { count: now.shown })),
    tile('clock', t('monitor.time'), stay(now.seconds), was(stay(before.seconds))),
    tile('done', t('monitor.finished'), comma(now.finished), was(comma(before.finished))),
    tile('short', t('monitor.shorts'), comma(now.shorts), was(comma(before.shorts))))
}

// ---------- the shape of the list ----------
function mixBar(name, parts) {
  const all = parts.reduce((a, p) => a + p.n, 0)
  return h('div', { class: 'mix' }, h('span', { class: 'sub' }, name), h('div', { class: 'stack', role: 'img', 'aria-label': `${name}: ${parts.map((p) => `${t(`bucket.${p.b}`)} ${p.n}`).join(', ')}` },
    parts.filter((p) => p.n).map((p) => h('div', { class: p.b, style: `flex-grow:${p.n}`, onpointermove: (e) => tip(e, [[swatch(p.b), t(`bucket.${p.b}`), comma(p.n)]]), onpointerleave: noTip }))), h('span', { class: 'num sub' }, t('list.count', { n: all })))
}
function mixPanel({ mix }) {
  return h('section', { class: 'panel', id: 'mix' }, h('h2', {}, t('monitor.mix')), h('p', { class: 'sub' }, t('monitor.mix_note')),
    h('div', { class: 'mixes' }, mixBar(t('monitor.goal'), mix.map((m) => ({ b: m.bucket, n: m.goal }))), mixBar(t('monitor.now'), mix.map((m) => ({ b: m.bucket, n: m.now })))),
    h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('filter.bucket')), h('th', { class: 'n' }, t('monitor.goal')), h('th', { class: 'n' }, t('monitor.now')), h('th', { class: 'n' }, t('monitor.opened')), h('th', { class: 'n' }, t('monitor.time')))),
      h('tbody', {}, mix.map((m) => h('tr', {}, h('th', { scope: 'row' }, swatch(m.bucket), t(`bucket.${m.bucket}`), h('span', { class: 'sub' }, t(`monitor.${m.bucket}_is`))), h('td', { class: 'n num' }, `${comma(m.goal)} (${percent(m.goal, mix.reduce((a, x) => a + x.goal, 0))})`), h('td', { class: 'n num' }, comma(m.now)), h('td', { class: 'n num' }, comma(m.opened)), h('td', { class: 'n num' }, stay(m.seconds)))))))
}

// ---------- day by day ----------
const dayName = (day, opts) => new Intl.DateTimeFormat(lang, opts).format(new Date(`${day}T00:00`))
/** Round steps, and a top line at or above the largest value. */
function scale(max) {
  const step = [1, 2, 5, 10, 20, 50, 100, 200, 500].find((s) => max / s <= 4) ?? Math.ceil(max / 4)
  return Array.from({ length: Math.max(1, Math.ceil(max / step)) + 1 }, (_, i) => i * step)
}
function dayPanel({ per_day: days }) {
  const sum = (d) => BUCKETS.reduce((a, b) => a + d[b], 0)
  const lines = scale(Math.max(...days.map(sum)))
  const top = lines.at(-1)
  const few = days.length <= 7
  const said = (d, n) => few || n === days.length - 1 || (n % 7 === 0 && n < days.length - 3)
  const plot = () => h('div', { class: 'plot', role: 'img', 'aria-label': t('monitor.per_day') },
    h('div', { class: 'grid' }, lines.map((v) => h('div', { style: `bottom:${(v / top) * 100}%` }, h('span', { class: 'num' }, comma(v))))),
    h('div', { class: 'columns' }, days.map((d, n) => h('div', { class: 'column', onpointermove: (e) => tip(e, [...BUCKETS].reverse().map((b) => [swatch(b), t(`bucket.${b}`), comma(d[b])]), dayName(d.day, { month: 'long', day: 'numeric', weekday: 'short' })), onpointerleave: noTip },
      h('div', { class: 'bars', style: `height:${(sum(d) / top) * 100}%` }, few && sum(d) > 0 && h('b', { class: 'num' }, comma(sum(d))), [...BUCKETS].reverse().filter((b) => d[b]).map((b) => h('i', { class: b, style: `flex-grow:${d[b]}` }))),
      said(d, n) && h('span', { class: 'x num' }, dayName(d.day, few ? { day: 'numeric', weekday: 'short' } : { month: 'numeric', day: 'numeric' }))))))
  const table = () => h('div', { class: 'scroll' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('monitor.day')), BUCKETS.map((b) => h('th', { class: 'n' }, t(`bucket.${b}`))), h('th', { class: 'n' }, t('monitor.sum')))), h('tbody', {}, [...days].reverse().map((d) => h('tr', {}, h('th', { scope: 'row' }, dayName(d.day, { month: 'short', day: 'numeric', weekday: 'short' })), BUCKETS.map((b) => h('td', { class: 'n num' }, comma(d[b]))), h('td', { class: 'n num' }, comma(sum(d))))))))
  return h('section', { class: 'panel' }, h('div', { class: 'ends' }, h('h2', {}, t('monitor.per_day')), h('span', { class: 'gap' }), h('span', { class: 'legend' }, BUCKETS.map((b) => h('span', {}, swatch(b), t(`bucket.${b}`)))), btn(t(M.table ? 'monitor.as_chart' : 'monitor.as_table'), () => { M.table = !M.table; paintMonitor() }, 'small quiet', { id: 'as-table' })), M.table ? table() : plot())
}

// ---------- sources and topics ----------
const rate = (r) => (r.shown ? r.opened / r.shown : 0)
const bar = (r, most) => h('div', { class: 'rate' }, h('div', { class: 'track' }, h('i', { style: `width:${most ? (rate(r) / most) * 100 : 0}%` })), h('span', { class: 'num' }, r.shown ? percent(r.opened, r.shown) : '–'))
const stateTag = { going: 'warn', new: '', fine: '', kept: '' }
function sourcePanel({ sources, rule, opened_ever: ever }) {
  const order = { going: 0 }
  const stood = (s) => (M.rows.includes(s.id) ? M.rows.indexOf(s.id) : Infinity)
  const rows = [...sources].sort((a, b) => (stood(a) === stood(b) ? 0 : stood(a) - stood(b)) || (order[a.state] ?? 1) - (order[b.state] ?? 1) || rate(b) - rate(a) || b.shown - a.shown)
  M.rows = rows.map((s) => s.id)
  const best = Math.max(0, ...rows.map(rate))
  return h('section', { class: 'panel', id: 'usage' }, h('h2', {}, t('monitor.sources')),
    h('p', { class: 'sub' }, t('monitor.rule', { days: rule.after_days, within: rule.within_days, shown: rule.shown, most: rule.at_most }), ever < rule.warm && ` ${t('monitor.warming', { count: rule.warm - ever })}`),
    rows.length ? h('div', { class: 'scroll' }, h('table', { class: 'wide' }, h('thead', {}, h('tr', {}, h('th', {}, t('filter.source')), h('th', { class: 'n' }, t('monitor.shown')), h('th', { class: 'n' }, t('monitor.opened')), h('th', {}, t('monitor.rate')), h('th', { class: 'n stay' }, t('monitor.time')), h('th', {}, t('monitor.state')), h('th', {}))),
      h('tbody', {}, rows.map((s) => h('tr', { id: `use-${s.id}` }, h('th', { scope: 'row' }, h('span', { class: 'cell' }, logo(s.title, s.url), h('span', { class: 'cut', title: s.title }, s.title)), h('span', { class: 'tally num' }, `${t('monitor.shown')} ${comma(s.shown)} · ${t('monitor.opened')} ${comma(s.opened)}`)), h('td', { class: 'n num' }, comma(s.shown)), h('td', { class: 'n num' }, comma(s.opened)), h('td', { class: 'share' }, bar(s, best)), h('td', { class: 'n num stay' }, stay(s.seconds)), h('td', { class: 'state' }, h('span', { class: `tag ${stateTag[s.state]}` }, s.state === 'going' && svg('warn', 12), t(`monitor.state_${s.state}`))), h('td', {}, s.found && keepToggle(s.id, s.keep, s.title))))))) : h('p', { class: 'empty' }, t('source.none')))
}
function gonePanel({ dropped }) {
  return dropped.length > 0 && h('section', { class: 'panel' }, h('h2', {}, t('monitor.gone')), h('p', { class: 'sub' }, t('monitor.gone_note')), h('ul', { class: 'gone' }, dropped.map((d) => h('li', {}, logo(d.title, `https://${d.host}`), h('span', { class: 'who' }, h('span', { class: 'name' }, d.title), h('span', { class: 'sub num' }, t('monitor.gone_why', { date: date(d.at), shown: d.shown, opened: d.opened }))), btn([svg('undo'), t('monitor.restore')], () => change('restore_source', { id: d.id }, t('monitor.restored', { title: d.title })), 'small', { id: `restore-${d.id}` })))))
}
function topicPanel({ topics }) {
  const rows = [...topics].sort((a, b) => b.opened - a.opened || b.shown - a.shown)
  const best = Math.max(1, ...rows.map((r) => r.opened))
  return rows.length > 0 && h('section', { class: 'panel' }, h('h2', {}, t('monitor.topics')), h('p', { class: 'sub' }, t('monitor.topics_note')), h('div', { class: 'topics' }, rows.map((r) => h('div', { class: 'topic-row', onpointermove: (e) => tip(e, [[null, t('monitor.opened'), comma(r.opened)], [null, t('monitor.shown'), comma(r.shown)], [null, t('monitor.time'), stay(r.seconds)]], r.name || t('topic.other')), onpointerleave: noTip }, h('span', { class: 'cut' }, r.name || t('topic.other')), h('div', { class: 'track' }, h('i', { style: `width:${(r.opened / best) * 100}%` })), h('span', { class: 'num' }, comma(r.opened))))))
}

// ---------- the page ----------
function paintMonitor() {
  const m = M.data
  noTip()
  fill('monitor',
    h('div', { class: 'ends top' }, h('p', { class: 'sub' }, t('monitor.private')), h('span', { class: 'gap' }), h('div', { class: 'group wide' }, RANGES.map((n) => h('button', { type: 'button', id: `range-${n}`, 'aria-pressed': String(M.days === n), onclick: () => { M.days = n; M.rows = []; loadMonitor() } }, t('monitor.days', { n }))))),
    !m ? (M.failed ? notRead(M.failed, () => { M.failed = ''; drawMonitor() }) : h('p', { class: 'empty' }, spin(), t('list.loading'))) : [
      m.totals.shown === 0 && h('p', { class: 'note' }, t('monitor.nothing')),
      tiles(m), h('div', { class: 'two' }, dayPanel(m), mixPanel(m)), sourcePanel(m), gonePanel(m), topicPanel(m)])
}
function drawMonitor() {
  paintMonitor()
  loadMonitor()
}
/** The numbers behind the mark under the pointer. */
function tip(e, rows, title) {
  const box = byId('tip')
  box.replaceChildren(...[title && h('p', {}, title), ...rows.map(([mark, name, value]) => h('div', {}, mark, h('span', {}, name), h('b', { class: 'num' }, value)))].filter(Boolean))
  box.hidden = false
  const { width, height } = box.getBoundingClientRect()
  box.style.left = `${Math.max(8, Math.min(innerWidth - width - 8, e.clientX + 14))}px`
  box.style.top = `${Math.max(8, e.clientY - height - 12)}px`
}
const noTip = () => { byId('tip').hidden = true }

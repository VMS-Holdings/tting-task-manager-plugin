// The past, a point a minute or more, and which apps were busy at the chosen time.
const SPANS = ['hour', 'day', 'week', 'month']
async function readHistory(again = false) {
  const range = S.past_range
  const line = await call('history.line', { range })
  if (range !== S.past_range) return
  S.line = line
  const there = line.points.find((p) => p.at === S.at)
  if (!there || again) S.at = line.points.reduce((a, b) => !a || b.cpu > a.cpu ? b : a, null)?.at ?? null
  await readBusy()
}
async function readBusy() {
  const at = S.at
  const rows = at == null ? [] : (await call('history.at', { range: S.past_range, at })).rows
  if (at !== S.at) return
  S.busy = rows
  if (S.tab === 'history') redraw()
}
const guard = (p) => p.catch((e) => toast(errorText(e), 'error'))
const whenPast = (at) => S.past_range === 'hour' || S.past_range === 'day' ? clock(at) : new Intl.DateTimeFormat(lang, { month: 'numeric', day: 'numeric', hour: 'numeric', minute: S.past_range === 'week' ? '2-digit' : undefined }).format(at)
function viewHistory() {
  const L = S.line
  const pickSpan = segments(t('history.range'), S.past_range, SPANS.map((k) => [k, t('range.' + k)]), (v) => { S.past_range = v; S.at = null; redraw(); guard(readHistory(true)) })
  const empty = (title, text) => h('div', { class: 'empty' }, h('h2', {}, title), h('p', {}, text))
  if (S.meta.days == null) return h('div', { class: 'page' }, empty(t('history.off'), t('history.off_text')))
  if (!L) return h('div', { class: 'page' }, pickSpan, h('p', { class: 'soft' }, t('common.loading')))
  if (!L.points.length) return h('div', { class: 'page' }, pickSpan, empty(t('history.none'), t(L.first ? 'history.none_here' : 'history.none_text')))
  const top = (...keys) => byteRoof(Math.max(102400, ...L.points.flatMap((p) => keys.map((k) => p[k]))))
  const rate = (v) => `${size(v)}/s`
  const one = (k, lines, text, max, height) => h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('perf.' + k))),
    chart(t('perf.' + k), { lines, text, height, when: whenPast, read: () => ({ from: L.from, to: L.to, gap: L.size * 1.5, points: L.points, max }), pick: (p) => { S.at = p.at; guard(readBusy()) }, picked: () => S.at }))
  const at = L.points.find((p) => p.at === S.at)
  return h('div', { class: 'page wide' }, h('div', { class: 'line' }, pickSpan, h('span', { class: 'soft' }, t('history.hint'))),
    h('div', { class: 'past' },
      h('div', { class: 'stack' },
        one('cpu', [['cpu', BLUE, t('perf.cpu')]], percent, 100, 170),
        one('memory', [['mem', BLUE, t('perf.memory')]], size, Math.max(...L.points.map((p) => p.mem_total)), 110),
        one('disk', [['disk_read', BLUE, t('perf.read')], ['disk_written', ORANGE, t('perf.written')]], rate, top('disk_read', 'disk_written'), 110),
        one('network', [['net_in', BLUE, t('perf.in')], ['net_out', ORANGE, t('perf.out')]], rate, top('net_in', 'net_out'), 110)),
      h('aside', { class: 'card then' }, h('header', {}, h('h2', {}, at ? t('history.at', { time: L.size > 60000 ? new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).formatRange(at.at, at.at + L.size) : moment(at.at) }) : '')),
        at ? h('p', { class: 'soft' }, t('history.then', { cpu: percent(at.cpu), max: percent(at.cpu_max), mem: size(at.mem) })) : null,
        h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', {}, t('col.app')), h('th', { class: 'num' }, t('col.cpu')), h('th', { class: 'num' }, t('col.mem')))),
          h('tbody', {}, S.busy.map((r) => h('tr', {}, h('td', {}, h('span', { class: 'cut' }, r.name)), h('td', { class: 'num' }, percent(r.cpu)), h('td', { class: 'num' }, size(r.mem)))))))))
}

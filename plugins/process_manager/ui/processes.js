// What runs now: apps, the tree of who started whom, or every process.
const ROW = 34
const MODES = ['app', 'tree', 'list']
const COLUMNS = ['name', 'cpu', 'mem', 'disk', 'pid']
const idOf = (p) => `p${p.pid}:${p.started}`
const diskOf = (p) => p.read == null ? null : p.read + p.written
const sum = (list, f) => list.reduce((a, p) => a + (f(p) ?? 0), 0)
const own = (p, label, depth = 0) => ({ id: idOf(p), label, depth, p, items: [p], cpu: p.cpu, mem: p.mem, disk: diskOf(p), pid: p.pid, guarded: p.guarded })

function order(list) {
  const { key, down } = S.sort
  const by = key === 'name' ? (a, b) => a.label.localeCompare(b.label, lang) : (a, b) => (a.weight?.[key] ?? a[key] ?? -1) - (b.weight?.[key] ?? b[key] ?? -1)
  const sorted = list.sort((a, b) => (down ? -by(a, b) : by(a, b)) || a.id.localeCompare(b.id))
  // The rows stay where they are while the pointer is on them.
  if (!S.still) return sorted
  return sorted.sort((a, b) => (S.rank.get(a.id) ?? 1e9) - (S.rank.get(b.id) ?? 1e9))
}

function buildRows() {
  const q = S.q.trim().toLowerCase(), all = S.live.rows
  const has = (p) => !q || [p.name, p.app_name, p.path, p.cmd, String(p.pid)].some((x) => x?.toLowerCase().includes(q))
  const out = []
  if (S.mode === 'list') out.push(...order(all.filter(has).map((p) => own(p, p.name))))
  if (S.mode === 'app') {
    const apps = new Map()
    for (const p of all) if (has(p)) (apps.get(p.app) ?? apps.set(p.app, []).get(p.app)).push(p)
    const rows = [...apps].map(([key, items]) => items.length === 1 ? own(items[0], items[0].app_name)
      : { id: 'a' + key, label: items[0].app_name, depth: 0, items, cpu: sum(items, (p) => p.cpu), mem: sum(items, (p) => p.mem), disk: sum(items, diskOf), pid: null, guarded: mains(items).every((p) => p.guarded), kids: true, open: S.open.has('a' + key) })
    for (const r of order(rows)) out.push(r, ...(r.open ? order(r.items.map((p) => own(p, p.name, 1))) : []))
  }
  if (S.mode === 'tree') {
    const at = new Map(all.map((p) => [p.pid, p])), under = new Map(), roots = []
    for (const p of all) {
      const up = at.get(p.parent)
      if (up && up !== p && up.started <= p.started) (under.get(up.pid) ?? under.set(up.pid, []).get(up.pid)).push(p)
      else roots.push(p)
    }
    const node = (p, depth) => {
      const kids = (under.get(p.pid) ?? []).map((x) => node(x, depth + 1)).filter(Boolean)
      if (!kids.length && !has(p)) return null
      const r = own(p, p.name, depth)
      r.weight = Object.fromEntries(['cpu', 'mem', 'disk'].map((k) => [k, (r[k] ?? 0) + sum(kids, (x) => x.weight[k])]))
      return Object.assign(r, { kids: kids.length > 0, under: kids, open: !!q || !S.shut.has(r.id) })
    }
    const lay = (list) => { for (const r of order(list)) { out.push(r); if (r.open) lay(r.under) } }
    lay(roots.map((p) => node(p, 0)).filter(Boolean))
  }
  if (!S.still) S.rank = new Map(out.map((r, i) => [r.id, i]))
  S.rows = out
  const known = new Set(out.map((r) => r.id))
  for (const id of S.picked) if (!known.has(id)) { S.picked.delete(id); S.lost = true }
}

const pickedRows = () => S.rows.filter((r) => S.picked.has(r.id))
function pick(id, { add = false, range = false } = {}) {
  if (range && S.cursor) {
    const ids = S.rows.map((r) => r.id), [a, b] = [ids.indexOf(S.cursor), ids.indexOf(id)].sort((x, y) => x - y)
    if (a >= 0) ids.slice(a, b + 1).forEach((x) => S.picked.add(x))
  } else if (add) S.picked.has(id) ? S.picked.delete(id) : S.picked.add(id)
  else S.picked = new Set([id])
  if (!range) S.cursor = id
  chosen()
}
function chosen() {
  S.more = null
  redraw()
  readMore()
}
function fold(r) {
  const set = S.mode === 'app' ? S.open : S.shut
  set.has(r.id) ? set.delete(r.id) : set.add(r.id)
  paintAll()
}

function viewProcesses() {
  const tiles = h('div', { class: 'tiles' })
  const head = h('div', { class: 'tr th', role: 'row' }, COLUMNS.map((k) => {
    const on = S.sort.key === k
    return h('button', { type: 'button', role: 'columnheader', class: `c-${k}`, 'data-k': 'sort-' + k, 'aria-sort': on ? (S.sort.down ? 'descending' : 'ascending') : 'none', onclick: () => { S.sort = { key: k, down: on ? !S.sort.down : k !== 'name' && k !== 'pid' }; redraw() } },
      t('col.' + k), on ? svg(S.sort.down ? 'down' : 'up', 13) : null)
  }))
  const inner = h('div', { class: 'inner' })
  const none = h('p', { class: 'soft none', hidden: true }, t('list.none'))
  const list = h('div', { class: 'scroll', id: 'rows', role: 'treegrid', tabindex: 0, 'aria-label': t('tabs.processes'), 'aria-multiselectable': 'true', 'data-k': 'rows' }, inner, none)
  const paintRows = () => {
    const first = Math.max(0, Math.floor(list.scrollTop / ROW) - 6), last = Math.min(S.rows.length, first + Math.ceil(list.clientHeight / ROW) + 12)
    inner.style.height = `${S.rows.length * ROW}px`
    none.hidden = S.rows.length > 0
    inner.replaceChildren(...S.rows.slice(first, last).map((r, i) => rowNode(r, first + i)))
    S.cursor ? list.setAttribute('aria-activedescendant', S.cursor) : list.removeAttribute('aria-activedescendant')
  }
  const show = (i) => {
    const y = i * ROW
    if (y < list.scrollTop) list.scrollTop = y
    else if (y + ROW > list.scrollTop + list.clientHeight) list.scrollTop = y + ROW - list.clientHeight
  }
  list.addEventListener('scroll', () => { S.scroll = list.scrollTop; paintRows() })
  list.addEventListener('pointerenter', () => { S.still = true })
  list.addEventListener('pointerleave', () => { S.still = false })
  list.addEventListener('click', (e) => {
    const id = e.target.closest('[data-id]')?.dataset.id, r = S.rows.find((x) => x.id === id)
    if (!r) return
    if (e.target.closest('.fold')) return fold(r)
    pick(id, { add: e.metaKey || e.ctrlKey || !!e.target.closest('.tick'), range: e.shiftKey })
  })
  list.addEventListener('dblclick', (e) => { const r = S.rows.find((x) => x.id === e.target.closest('[data-id]')?.dataset.id); if (r?.kids && !e.target.closest('.fold, .tick')) fold(r) })
  list.addEventListener('keydown', (e) => {
    const i = S.rows.findIndex((r) => r.id === S.cursor), r = S.rows[i]
    const page = Math.floor(list.clientHeight / ROW) - 1
    const to = { ArrowDown: i + 1, ArrowUp: i - 1, PageDown: i + page, PageUp: i - page, Home: 0, End: S.rows.length - 1 }[e.key]
    if (to != null && S.rows.length) {
      e.preventDefault()
      const n = Math.max(0, Math.min(S.rows.length - 1, to))
      show(n)
      if (e.shiftKey) { S.picked.add(S.rows[n].id); S.cursor = S.rows[n].id; chosen() } else pick(S.rows[n].id)
    } else if (r && (e.key === 'ArrowRight' || e.key === 'ArrowLeft') && r.kids && r.open === (e.key === 'ArrowLeft')) { e.preventDefault(); fold(r) }
    else if (r && e.key === ' ') { e.preventDefault(); pick(r.id, { add: true }) }
    else if ((e.key === 'Delete' || e.key === 'Backspace') && S.picked.size) { e.preventDefault(); endPicked() }
    else if (e.key === 'Escape' && S.picked.size) { S.picked.clear(); chosen() }
  })
  const count = h('span', { class: 'soft count' })
  PAINT.add(() => {
    buildRows()
    paintTiles(tiles)
    count.textContent = t('list.total', { n: S.live.rows.length })
    if (S.scroll && !list.dataset.set) list.scrollTop = S.scroll
    list.dataset.set = '1'
    paintRows()
  })
  return h('div', { class: 'screen' }, tiles,
    h('div', { class: 'line bar' }, segments(t('list.mode'), S.mode, MODES.map((k) => [k, t('mode.' + k)]), (v) => { S.mode = v; S.picked.clear(); S.cursor = null; S.scroll = 0; redraw() }),
      input('q', S.q, (v) => { S.q = v; paintAll() }, { type: 'search', class: 'search', placeholder: t('list.search'), 'aria-label': t('list.search') }), count),
    h('div', { class: 'split' }, h('div', { class: 'table' }, head, list), viewPanel()))
}

function rowNode(r, i) {
  const on = S.picked.has(r.id)
  const hot = (v, warm, hotter) => v >= hotter ? ' hot' : v >= warm ? ' warm' : ''
  const cell = (k, text, cls = '') => h('span', { class: `c-${k}${cls}`, role: 'gridcell' }, text)
  return h('div', { class: 'tr' + (on ? ' on' : '') + (r.id === S.cursor ? ' cursor' : ''), id: r.id, 'data-id': r.id, role: 'row', 'aria-selected': String(on), 'aria-level': r.depth + 1, 'aria-expanded': r.kids ? String(r.open) : null, style: `top:${i * ROW}px` },
    h('span', { class: 'c-name', role: 'gridcell', style: `padding-left:${Math.min(r.depth, 10) * 18}px` },
      h('span', { class: 'tick', 'aria-hidden': 'true' }), r.kids ? h('span', { class: 'fold', 'aria-hidden': 'true' }, svg(r.open ? 'down' : 'right', 15)) : h('span', { class: 'nofold' }),
      h('span', { class: 'cut', title: r.p?.cmd || r.p?.path || r.label }, r.label), r.items.length > 1 ? h('span', { class: 'many' }, comma(r.items.length)) : null, r.guarded ? svg('lock', 12) : null),
    cell('cpu', percent(r.cpu), hot(r.cpu, 10, 25)), cell('mem', size(r.mem), hot(r.mem / S.live.machine.mem_total, 0.08, 0.2)), cell('disk', speed(r.disk)), cell('pid', r.pid ?? ''))
}

function paintTiles(box) {
  const m = S.live.machine, last = (f) => S.past.map(f)
  const tile = (k, value, more, values, max) => h('button', { type: 'button', class: 'tile', onclick: () => go('performance') }, h('span', { class: 'soft' }, t('perf.' + k)), h('b', {}, value), h('small', {}, more), spark(values, max))
  const disk = m.flow.disk_read + m.flow.disk_written, net = m.flow.net_in + m.flow.net_out
  const top = (f) => byteRoof(Math.max(102400, ...last(f)))
  const diskAll = (p) => p.disk_read + p.disk_written, netAll = (p) => p.net_in + p.net_out
  box.replaceChildren(
    tile('cpu', percent(m.cpu), t('perf.cores', { n: m.cores.length }), last((p) => p.cpu), 100),
    tile('memory', percent(m.mem_used / m.mem_total * 100), t('perf.of', { used: size(m.mem_used), total: size(m.mem_total) }), last((p) => p.mem), m.mem_total),
    tile('disk', `${size(disk)}/s`, t('perf.disk_now', { read: size(m.flow.disk_read), written: size(m.flow.disk_written) }), last(diskAll), top(diskAll)),
    tile('network', `${size(net)}/s`, t('perf.net_now', { in: size(m.flow.net_in), out: size(m.flow.net_out) }), last(netAll), top(netAll)))
}

// ---------- what is chosen ----------
const everyPicked = () => [...new Map(pickedRows().flatMap((r) => r.items).map((p) => [p.pid, p])).values()]
function endPicked() {
  const rows = pickedRows(), items = everyPicked()
  if (items.some((p) => !p.guarded)) endAsk(() => rows.length === 1 ? rows[0].label : t('panel.many', { n: rows.length }), items)
}
let asking = 0
const pickedOne = () => { const rows = pickedRows(); return rows.length === 1 ? mains(rows[0].items)[0] : null }
/** What only one process is asked for: whether it runs slowly, its folder and its ports. */
async function readMore() {
  const p = pickedOne(), mine = ++asking
  if (!p) return
  const more = await call('processes.detail', ref(p)).catch(() => null)
  if (mine !== asking || !more) return
  S.more = more
  redraw()
}

function viewPanel() {
  buildRows()
  const rows = pickedRows()
  if (!rows.length) return null
  const one = rows.length === 1 ? rows[0] : null, p = one?.p, items = everyPicked()
  const able = items.some((x) => !x.guarded)
  const nums = h('div', { class: 'nums' })
  PAINT.add(() => {
    const now = everyPicked()
    nums.replaceChildren(...[['cpu', percent(sum(now, (x) => x.cpu))], ['mem', size(sum(now, (x) => x.mem))], ['disk', `${size(sum(now, diskOf))}/s`]].map(([k, v]) => h('div', {}, h('span', { class: 'soft' }, t('col.' + k)), h('b', {}, v))))
  })
  const line = (k, v) => v ? [h('dt', {}, t('panel.' + k)), h('dd', {}, v)] : null
  const up = p && S.live.rows.find((x) => x.pid === p.parent)
  const slow = one && S.more?.slow
  return h('aside', { class: 'panel', id: 'panel', 'aria-label': t('panel.title') },
    h('header', {}, h('h2', {}, one ? one.label : t('panel.many', { n: rows.length })), icoBtn('x', t('common.close'), () => { S.picked.clear(); chosen() })),
    nums,
    h('div', { class: 'line' }, btn(t('end.open'), endPicked, 'danger', { disabled: !able, 'data-k': 'end' }),
      slow && S.more.slow_sticks ? null : btn(t(slow ? 'slow.undo' : 'slow.do'), () => slowSet(items, !slow), '', { disabled: !able, 'data-k': 'slow' })),
    able ? (slow ? h('p', { class: 'soft' }, t(S.more.slow_sticks ? 'slow.now_sticks' : 'slow.now')) : null) : h('p', { class: 'soft' }, t('panel.guarded')),
    one ? h('dl', {},
      p ? line('pid', String(p.pid)) : line('count', comma(one.items.length)),
      line('path', p?.path), line('cmd', p?.cmd && p.cmd !== p.path ? p.cmd : ''), line('cwd', p && S.more?.cwd),
      line('parent', up ? link(`${up.name} (${up.pid})`, () => reveal(up)) : ''), line('started', p?.started ? moment(p.started * 1000) : ''), line('user', p?.user),
      line('ports', p && S.more?.ports?.length ? S.more.ports.filter((x) => x.listening).map((x) => x.port).join(', ') : '')) : null)
}

/** Shows one process, wherever it was found, below what started it. */
function reveal(p) {
  const known = S.live.rows.find((x) => x.pid === p.pid)
  if (!known) return toast(t('error.gone'), 'info')
  S.mode = 'tree'
  S.q = S.found = String(known.pid)
  S.scroll = 0
  S.cursor = idOf(known)
  S.picked = new Set([S.cursor])
  S.more = null
  go('processes')
  readMore()
}

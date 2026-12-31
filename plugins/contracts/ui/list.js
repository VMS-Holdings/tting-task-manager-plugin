// All contracts and the ones waiting for a look, with the filter that other screens use as well.
const List = { kept: new Map(), picked: new Set(), key: '', mode: 'ok', at: null, data: null, turn: 0, again: null }
ICONS.low = '<path d="M12 5v14M6 13l6 6 6-6"/>'
const LIST_COLS = { ok: ['ends', 'folder', 'type', 'party', 'signed', 'starts', 'amount', 'auto', 'notice'], wait: ['party', 'ends', 'amount', 'folder', 'type', 'created'] }
const LIST_SORT = { ok: [{ key: 'status', dir: 'up' }, { key: 'ends', dir: 'up' }], wait: [{ key: 'created', dir: 'down' }] }

/** Every key a list can show, filter and sort by. */
const listFields = () => {
  const own = (key, kind, icon) => ({ key, name: t('base.field.' + key), kind, icon, basic: true })
  return [own('name', 'text', 'doc'), own('folder', 'choice', 'box'), own('type', 'choice', 'pick'), own('status', 'choice', 'tick'), ...S.fields, own('no', 'text', 'hash'), own('created', 'date', 'cal')]
}
const listIcon = (f) => f.icon ?? KIND_ICON[f.kind]
/** The value of a field as it reads in a contract: a notice day tells how it was counted. */
function fieldText(f, v) {
  if (f.key === 'notice' && v?.n) return [t(v.unit === 'd' ? 'detail.days_before' : 'detail.months_before', { n: v.n }), v.value].filter(Boolean).join(' · ')
  return valText(f, v)
}

// ---------- the filter ----------
const FILTER_OPS = { date: ['between', 'is', 'after', 'before', 'from', 'until', 'empty'], number: ['is', 'over', 'under', 'between', 'empty'], text: ['has', 'is', 'empty'], choice: ['is', 'empty'], check: ['is', 'empty'] }
const filterField = (key) => listFields().find((f) => f.key === key)
const filterEach = (f) => (f?.items ?? []).flatMap((x) => (x.items ? filterEach(x) : [x]))
const filterCount = (filter) => filterEach(filter).length
/** Why a line cannot be used yet: '' when it can. */
function filterWrong(c) {
  const f = filterField(c.key)
  if (!f) return 'gone'
  if (c.op === 'empty') return ''
  if (c.op !== 'between') return String(c.value ?? '').trim() === '' ? 'empty' : ''
  if (!c.value && !c.value2) return 'empty'
  return c.value && c.value2 && (f.kind === 'number' ? Number(c.value) > Number(c.value2) : c.value > c.value2) ? 'order' : ''
}
// What was handed out holds only finished lines; the unfinished ones come back when the form is drawn again.
const filterDrafts = new WeakMap()
/** Lines of conditions inside a form. onChange(filter, ok): only finished lines, and whether all of them are. */
function filterEditor(filter, onChange) {
  const my = structuredClone((filter && filterDrafts.get(filter)) ?? filter ?? { all: true, items: [] })
  const box = h('div', { class: 'filter' })
  const ids = new Map()
  const idOf = (x) => { if (!ids.has(x)) ids.set(x, 'fl-' + ++fieldN); return ids.get(x) }
  const tell = () => {
    const done = (items) => items.map((x) => (x.items ? { all: x.all, items: done(x.items) } : x)).filter((x) => (x.items ? x.items.length : !filterWrong(x)))
    const out = structuredClone({ all: my.all, items: done(my.items) })
    filterDrafts.set(out, structuredClone(my))
    onChange(out, filterEach(my).every((c) => !filterWrong(c)))
  }
  const fresh = (key = 'ends') => ({ key, op: FILTER_OPS[filterField(key).kind][0], value: '', value2: '' })
  const drawn = (focus) => { draw(); tell(); if (focus) byId(focus)?.focus() }
  const both = (group) => h('button', { type: 'button', class: 'pill navy', 'aria-label': t('list.filter_how'), title: t('list.filter_how'), onclick: (e) => { group.all = !group.all; putIn(e.currentTarget, t(group.all ? 'list.filter_all' : 'list.filter_any'), svg('sort', 11)); tell() } }, t(group.all ? 'list.filter_all' : 'list.filter_any'), svg('sort', 11))
  function values(c, f) {
    if (c.op === 'empty') return null
    const label = `${f.name} ${t('list.filter_value')}`
    const set = (k) => (v) => { c[k] = v; mark(c); tell() }
    if (f.kind === 'date' || f.kind === 'number') {
      const one = (k, name) => (f.kind === 'date' ? h('input', { type: 'date', max: '9999-12-31', value: c[k] ?? '', 'aria-label': name, oninput: (e) => set(k)(e.target.value) }) : numberBox(c[k] ?? '', set(k), { 'aria-label': name }))
      return c.op === 'between' ? [one('value', `${f.name} ${t('list.filter_from')}`), h('span', { class: 'tiny' }, '~'), one('value2', `${f.name} ${t('list.filter_to')}`)] : one('value', label)
    }
    if (f.kind === 'text') return h('input', { value: c.value ?? '', maxlength: 120, 'aria-label': label, placeholder: t('list.filter_text'), oninput: (e) => set('value')(e.target.value) })
    const options = f.key === 'folder' ? S.folders.map((x) => [x.id, x.name]) : f.key === 'type' ? S.types.map((x) => [x.id, x.name]) : f.key === 'status' ? ['on', 'ahead', 'past', 'ended'].map((k) => [k, t('common.status.' + k)]) : f.kind === 'check' ? [['1', t('common.yes')], ['0', t('common.no')]] : f.options.map((o) => [o, o])
    return select(c.value, [['', t('list.filter_choose')], ...options], set('value'), { 'aria-label': label })
  }
  const mark = (c) => { const row = box.querySelector(`[data-key="${idOf(c)}"]`), wrong = filterWrong(c); row?.querySelectorAll('.fvals input').forEach((x) => x.setAttribute('aria-invalid', String(wrong === 'order'))); const p = row?.querySelector('.bad'); if (p) p.hidden = wrong !== 'order' }
  const line = (c, group) => {
    const f = filterField(c.key), id = idOf(c)
    const fields = listFields().filter((x) => x.key !== 'no')
    return h('div', { class: 'fline', 'data-key': id }, h('span', { class: 'fgrab', draggable: 'true', title: t('list.move'), 'aria-hidden': 'true' }, svg('drag', 14)),
      select(c.key, [...(f ? [] : [[c.key, t('list.filter_gone')]]), ...fields.map((x) => [x.key, x.name])], (key) => { Object.assign(c, fresh(key)); drawn(id + 'k') }, { id: id + 'k', 'aria-label': t('list.filter_field') }),
      f ? select(c.op, FILTER_OPS[f.kind].map((op) => [op, t('list.op.' + (op === 'is' && f.kind === 'date' ? 'on' : op))]), (op) => { const two = op === 'between' || c.op === 'between'; c.op = op; if (two) c.value2 = ''; drawn(id + 'o') }, { id: id + 'o', 'aria-label': t('list.filter_op') }) : h('span'),
      h('span', { class: 'fvals' }, f && values(c, f)), icoBtn('x', t('list.filter_drop'), () => { group.items.splice(group.items.indexOf(c), 1); drawn(); box.querySelector('button.fadd').focus() }, 's'),
      h('p', { class: 'bad', hidden: true }, t('list.filter_order')))
  }
  const adds = (group, inner) => h('div', { class: 'row fhead' }, group.items.length > 1 && both(group), h('button', { type: 'button', class: 'btn s fadd', onclick: () => { const c = fresh(); group.items.push(c); drawn(idOf(c) + 'k') } }, svg('plus', 13), t('list.filter_add')),
    !inner && h('button', { type: 'button', class: 'btn s quiet', onclick: () => { const c = fresh(); group.items.push({ all: !group.all, items: [c] }); drawn(idOf(c) + 'k') } }, svg('plus', 13), t('list.filter_group')), inner && h('span', { class: 'gap' }), inner && icoBtn('x', t('list.filter_drop_group'), () => { my.items.splice(my.items.indexOf(group), 1); drawn() }, 's'))
  function draw() {
    putIn(box, adds(my), h('div', { class: 'flines' }, my.items.map((x) => (x.items ? h('div', { class: 'fgroupbox', 'data-key': idOf(x) }, adds(x, true), h('div', { class: 'flines' }, x.items.map((c) => line(c, x)))) : line(x, my)))))
    filterEach(my).forEach(mark)
    sortable(box.lastChild, (keys) => { const by = (a, b) => keys.indexOf(idOf(a)) - keys.indexOf(idOf(b)); my.items.sort(by); my.items.forEach((x) => x.items?.sort(by)); tell() })
  }
  draw()
  return box
}
/** The same lines in a box under a button, used only after 적용. onApply gets null when nothing is left. */
function filterBox(anchor, filter, onApply) {
  let now = filter, w
  const ok = btn(t('list.filter_apply'), () => { closePop(); onApply(filterCount(now) ? now : null) }, 'main', { id: 'filter-ok' })
  const editor = (from) => filterEditor(from, (f, fine) => { now = f; ok.disabled = !fine; w?.place() })
  const start = filterCount(filter) ? filter : { all: true, items: [{ key: 'ends', op: 'between', value: '', value2: '' }] }
  const inside = h('div', {}, editor(start))
  ok.disabled = !filterCount(filter)
  w = pop(anchor, (close) => h('div', { class: 'filterbox' }, inside, h('div', { class: 'row' }, btn(t('common.cancel'), () => close()), ok, h('span', { class: 'gap' }), link(t('list.filter_reset'), () => { putIn(inside, editor(null)); now = null; ok.disabled = false; w.place() }))), { width: 660 })
}
const filterTool = (filter, onApply, extra = {}) => { const n = filterCount(filter); return tool('filter', n ? t('list.filter_n', { n }) : t('list.filter'), (e) => filterBox(e.currentTarget, filter, onApply), { on: n > 0, ...extra }) }

// ---------- how the table looks ----------
const listRead = (k) => { try { return JSON.parse(localStorage.getItem('contracts.list.' + k)) ?? {} } catch { return {} } }
const listKeep = (change) => { const k = List.mode; try { localStorage.setItem('contracts.list.' + k, JSON.stringify({ ...listRead(k), ...change })) } catch { List.look = { ...List.look, ...change } } }
function listLook() {
  const saved = { ...listRead(List.mode), ...List.look }, all = listFields().filter((f) => f.key !== 'name'), keys = all.map((f) => f.key)
  const order = [...new Set([...(saved.order ?? []), ...LIST_COLS[List.mode], ...keys])].filter((k) => keys.includes(k))
  const shown = new Set(saved.shown ?? LIST_COLS[List.mode]), pins = saved.pins ?? {}
  const cols = order.filter((k) => shown.has(k)).map((k) => ({ ...all.find((f) => f.key === k), pin: pins[k] ?? '' }))
  const at = { left: 0, '': 1, right: 2 }
  return { order, shown, pins, cols: cols.sort((a, b) => at[a.pin] - at[b.pin]), sort: List.now.sort ?? saved.sort ?? LIST_SORT[List.mode], sorted: !!(List.now.sort ?? saved.sort), size: saved.size ?? 20 }
}
const listSort = (sort) => { List.now.sort = null; listKeep({ sort }); listTurn(1) }
const listTurn = (page) => { List.now.page = page; List.picked.clear(); return listReload() }

// ---------- reading ----------
async function listAsk(args = R.args) {
  const { sort, size } = listLook(), m = List.now
  const ask = (page) => call('contracts.list', { state: List.mode, folder: args.folder, type: m.type, party: args.party, q: m.q.trim(), filter: m.filter, sort, page, size })
  const d = await ask(m.page)
  if (m.page <= Math.max(1, d.pages)) return d
  return ask(m.page = Math.max(1, d.pages))
}
function listLoad(mode, args) {
  const key = [mode, args.folder ?? '', args.party ?? '-'].join(':')
  let m = List.kept.get(key)
  if (!m || 'filter' in args || 'type' in args) m = { filter: null, type: null, q: '', page: 1, sort: null }
  // What the opener asked for is for once: after that the person's own changes count.
  for (const k of ['filter', 'type', 'sort']) if (k in args) { m[k] = args[k] ?? null; delete args[k] }
  if (List.key !== key) List.picked.clear()
  List.kept.set(key, m)
  Object.assign(List, { key, mode, now: m })
  return listAsk(args)
}
async function listReload() {
  const mine = ++List.turn, d = await act(() => listAsk())
  if (!d || mine !== List.turn || !List.at?.table.isConnected) return
  List.data = d
  listFill()
}
const listDraw = (d) => {
  List.data = d
  const m = List.now
  let timer
  const q = h('input', { id: 'list-q', type: 'text', value: m.q, maxlength: 120, placeholder: t('list.quick'), 'aria-label': t('list.quick'), oninput: (e) => { m.q = e.target.value; clearTimeout(timer); timer = setTimeout(() => List.now === m && listTurn(1), 250) } })
  List.at = { tools: h('div', { class: 'tools' }), nav: h('div', { class: 'row' }), table: h('div', { class: 'listtable' }), foot: h('div', { class: 'listfoot' }), pick: h('div', { class: 'pickat' }) }
  const folder = S.folders.find((f) => f.id === R.args.folder)
  const who = R.args.party != null && h('span', { class: 'pill navy' }, svg('people', 12), clip(R.args.party_name || R.args.party), h('button', { type: 'button', class: 'pillx', 'aria-label': t('list.party_off'), onclick: () => go('list', { filter: null }) }, svg('x', 12)))
  const out = [topBar(List.mode === 'wait' ? t('menu.wait') : folder?.name ?? t('menu.list'), ''), List.at.tools, h('div', { class: 'body listbody' }, h('div', { class: 'row listtop' }, h('span', { class: 'quick' }, svg('search', 14), q), who, h('span', { class: 'gap' }), List.at.nav), List.at.table, List.at.foot), List.at.pick]
  listFill(out[0])
  return out
}
/** A party's key is its name, which stays out of the app's history: this stands for it there. */
const partyMark = (key) => [...key].reduce((n, c) => (Math.imul(n, 31) + c.codePointAt(0)) >>> 0, 7).toString(36)
async function listParty(args) {
  const p = args.mark && (await call('parties', {})).rows.find((x) => partyMark(x.key) === args.mark)
  delete args.mark
  if (p) Object.assign(args, { party: p.key, party_name: p.name || t('parties.nobody') })
}
SCREENS.list = { load: async (args) => { await listParty(args); return listLoad('ok', args) }, draw: listDraw, shown: () => listPins() }
SCREENS.wait = { load: (args) => listLoad('wait', args), draw: listDraw, shown: () => listPins() }

// ---------- drawing ----------
function listFill(top = document.querySelector('.page .top')) {
  const d = List.data, m = List.now, look = listLook(), { tools, nav, table, foot } = List.at
  putIn(top.querySelector('.count'), t('common.count', { n: d.total }))
  const type = S.types.find((x) => x.id === m.type)
  putIn(tools, tool('pick', type?.name ?? t('list.all_types'), (e) => menu(e.currentTarget, [{ text: t('list.all_types'), on: !m.type, run: () => { m.type = null; listTurn(1) } }, null, ...S.types.map((x) => ({ text: x.name, on: x.id === m.type, run: () => { m.type = x.id; listTurn(1) } }))]), { on: !!type, id: 'list-type' }),
    tool('cols', t('list.cols'), (e) => listCols(e.currentTarget), { id: 'list-cols' }), filterTool(m.filter, (f) => { m.filter = f; listTurn(1) }, { id: 'list-filter' }), tool('sort', look.sorted ? t('list.sort_n', { n: look.sort.length }) : t('list.sort'), (e) => listSorts(e.currentTarget), { on: look.sorted, id: 'list-sort' }))
  const pages = Math.max(1, d.pages), turn = (by, cls) => icoBtn(by < 0 ? 'left' : 'right', t(by < 0 ? 'list.prev' : 'list.next'), () => listTurn(m.page + by), cls, { disabled: by < 0 ? m.page <= 1 : m.page >= pages })
  const at = () => h('span', { class: 'tiny num' }, `${comma(m.page)}/${comma(pages)}`)
  putIn(nav, turn(-1, 'line s'), at(), turn(1, 'line s'))
  const old = table.querySelector('.gridbox'), scroll = old && [old.scrollLeft, old.scrollTop]
  putIn(table, listGrid(d, look))
  if (scroll) [table.firstChild.scrollLeft, table.firstChild.scrollTop] = scroll
  putIn(foot, d.total > 0 && [select(look.size, [20, 50, 100].map((n) => [n, t('list.size', { n })]), (n) => { listKeep({ size: Number(n) }); listTurn(1) }, { 'aria-label': t('list.size_name'), id: 'list-size' }), h('div', { class: 'row' }, btn(t('list.prev'), () => listTurn(m.page - 1), 's quiet', { icon: 'left', disabled: m.page <= 1 }), at(), btn([t('list.next'), svg('right', 14)], () => listTurn(m.page + 1), 's quiet', { disabled: m.page >= pages })), h('span')])
  listPick()
  if (table.isConnected) listPins()
}
function listGrid(d, look) {
  const wait = List.mode === 'wait', m = List.now
  for (const id of List.picked) if (!d.rows.some((r) => r.id === id)) List.picked.delete(id)
  const every = h('input', { type: 'checkbox', 'aria-label': t('list.pick_all'), checked: d.rows.length > 0 && List.picked.size === d.rows.length, disabled: !d.rows.length, onchange: (e) => { List.picked = new Set(e.target.checked ? d.rows.map((r) => r.id) : []); listFill() } })
  every.indeterminate = List.picked.size > 0 && List.picked.size < d.rows.length
  const mark = (key) => { const s = look.sorted && look.sort.find((x) => x.key === key); return s && h('span', { class: 'sorted', title: t(s.dir === 'up' ? 'list.up' : 'list.down') }, s.dir === 'up' ? '↑' : '↓') }
  const head = (f, extra) => h('button', { type: 'button', id: 'col-' + f.key, onclick: (e) => listHead(e.currentTarget, f, look) }, svg(listIcon(f), 14), h('span', { class: 'clip', title: f.name }, f.name), mark(f.key), extra)
  const narrowed = filterCount(m.filter) > 0 || m.type || m.q.trim() || R.args.party != null
  const clear = () => { Object.assign(m, { filter: null, type: null, q: '', page: 1 }); R.args.party != null ? go('list', { filter: null }) : reread() }
  const none = !d.rows.length && h('div', { class: 'listnone' }, narrowed ? [h('h3', {}, t('list.not_found')), btn(t('list.clear'), clear)] : wait ? [seal(44), h('h3', {}, t('list.wait_none')), h('p', { class: 'sub' }, t('list.wait_none_text')), btn(t('menu.new'), () => go('intake', { folder: R.args.folder }), '', { icon: 'plus' })]
    : [seal(44), h('h3', {}, t('list.none')), h('p', { class: 'sub' }, t('list.none_text')), btn(t('menu.new'), () => go('intake', { folder: R.args.folder }), 'main', { icon: 'plus' })])
  const cls = (f) => [(f.kind === 'number' ? 'r' : ''), f.pin && 'stick pin-' + f.pin, f.key === 'ends' && 'keep'].filter(Boolean).join(' ')
  return h('div', { class: 'gridbox' + (none ? ' bare' : '') }, h('table', { class: 'grid', id: 'grid' },
    h('thead', {}, h('tr', {}, h('th', { class: 'stick' }, h('span', { class: 'name' }, every, head(listFields()[0]))), wait && h('th', { class: 'keep' }, t('list.state')), look.cols.map((f) => h('th', { class: cls(f), 'data-col': f.key }, head(f))),
      h('th', { class: 'plus' }, icoBtn('plus', t('detail.field_add'), listNewField, 's', { id: 'list-field-add' })))),
    h('tbody', {}, d.rows.map((r) => h('tr', { 'data-id': r.id, 'aria-selected': String(List.picked.has(r.id)) },
      h('td', { class: 'stick' }, h('span', { class: 'name' }, h('input', { type: 'checkbox', id: 'pick-' + r.id, checked: List.picked.has(r.id), 'aria-label': t('list.pick', { name: r.name }), onchange: (e) => { List.picked[e.target.checked ? 'add' : 'delete'](r.id); const el = document.activeElement?.id; listFill(); byId(el)?.focus({ preventScroll: true }) } }),
        h('button', { type: 'button', class: 'clip', title: r.name, 'data-contract': r.id, onclick: () => go('detail', { id: r.id }) }, r.name), r.sample && h('span', { class: 'tag' }, t('common.sample')))),
      wait && h('td', { class: 'keep' }, listState(r)), look.cols.map((f) => h('td', { class: cls(f), 'data-col': f.key }, listCell(r, f))), h('td', { class: 'plus' })))),
  ), none)
}
const STATUS_TONE = { on: 'good', ahead: 'navy', past: 'high', ended: 'low' }
const statusPill = (status, extra) => pill(t('common.status.' + status), STATUS_TONE[status], extra)
const listNoValue = () => h('span', { class: 'none' }, t('common.none'))
function listCell(r, f) {
  if (f.key === 'folder') return clip(S.folders.find((x) => x.id === r.folder)?.name ?? '', { class: 'wide1' })
  if (f.key === 'type') { const x = S.types.find((y) => y.id === r.type); return x && h('span', { class: 'pill k' + x.tone }, clip(x.name, { class: 'wide1' })) }
  if (f.key === 'status') return statusPill(r.status)
  if (f.key === 'no') return r.no
  if (f.key === 'created') return iso(new Date(r.created))
  const v = r.vals[f.key], text = valText(f, v)
  const only = f.key === 'ends' && h('span', { class: 'only-s' }, statusPill(r.status))
  if (!text) return only ? [listNoValue(), only] : listNoValue()
  const doubt = v.doubt && h('span', { class: 'doubt', title: t('common.risk.ask') }, svg('warn', 13))
  if (f.key === 'ends') return h('span', { class: 'ends1' }, text, r.status === 'ended' ? statusPill('ended', { class: 'pill low only-l' }) : r.dleft != null && r.dleft <= 30 && dday(r.dleft), doubt, only)
  if (f.kind === 'check') return v.value === '1' ? h('span', { class: 'yes', title: text }, svg('tick', 15), h('span', { class: 'sr' }, text)) : h('span', { class: 'none' }, text)
  return doubt ? h('span', { class: 'ends1' }, clip(text, { class: 'wide2' }), doubt) : f.kind === 'text' ? clip(text, { class: 'wide2' }) : text
}
function listState(r) {
  if (r.state === 'busy') return h('span', { class: 'row1 sub' }, spin(), t('list.reading'))
  if (r.state !== 'fail') return pill(t('menu.wait'), 'mid')
  return h('span', { class: 'row1' }, h('span', { class: 'pill high', title: r.why ? errorText(r.why) : null }, t('list.failed')), btn(t('common.again'), () => rereadContract(r.id), 's'), btn(t('list.by_hand'), () => go('detail', { id: r.id }), 's'))
}
/** Columns kept at the sides stand one beside another, so each needs the width of those before it. */
function listPins() {
  const heads = [...document.querySelectorAll('#grid thead th')]
  for (const [cls, side, all] of [['pin-left', 'left', heads], ['pin-right', 'right', [...heads].reverse()]]) {
    let at = side === 'left' ? heads[0]?.offsetWidth ?? 0 : 0
    for (const th of all) if (th.classList.contains(cls)) { document.querySelectorAll(`#grid [data-col="${th.dataset.col}"]`).forEach((c) => { c.style.left = side === 'left' ? at + 'px' : 'auto'; c.style.right = side === 'right' ? at + 'px' : 'auto' }); at += th.offsetWidth }
  }
}
function listHead(anchor, f, look) {
  const sort = (dir) => () => listSort([{ key: f.key, dir }]), now = look.sorted && look.sort[0]?.key === f.key ? look.sort[0].dir : ''
  const pin = (side) => () => { const pins = { ...look.pins }; side ? pins[f.key] = side : delete pins[f.key]; listKeep({ pins }); listFill() }
  menu(anchor, [{ icon: 'up', text: t('list.up'), on: now === 'up', run: sort('up') }, { icon: 'low', text: t('list.down'), on: now === 'down', run: sort('down') },
    f.key !== 'no' && { icon: 'filter', text: t('list.filter'), run: () => { const from = byId('list-filter'), had = List.now.filter, more = { key: f.key, op: FILTER_OPS[f.kind][0], value: '', value2: '' }; filterBox(from, had ? { all: true, items: had.all ? [...had.items, more] : [had, more] } : { all: true, items: [more] }, (x) => { List.now.filter = x; listTurn(1) }) } },
    ...(f.key === 'name' ? [] : [null, { icon: 'eye', text: t('list.hide'), run: () => { look.shown.delete(f.key); listKeep({ shown: [...look.shown] }); listFill() } },
      ...(f.pin ? [{ icon: 'pin', text: t('list.unpin'), run: pin('') }] : [{ icon: 'pin', text: t('list.pin_left'), run: pin('left') }, { icon: 'pin', text: t('list.pin_right'), run: pin('right') }])]),
    ...(S.fields.some((x) => x.key === f.key && x.by === 'ai') && List.data.rows.length ? [null, { icon: 'spark', text: t('list.reread'), run: () => rereadOpen(List.picked.size ? [...List.picked] : List.data.rows.map((r) => r.id), [f.key]) }] : [])])
}
function listCols(anchor) {
  const box = h('div', { class: 'colbox' })
  const draw = (focus) => {
    const { order, shown } = listLook(), all = listFields()
    const move = (i, by) => { const to = [...order]; [to[i], to[i + by]] = [to[i + by], to[i]]; listKeep({ order: to }); listFill(); draw(order[i] + by) }
    putIn(box, h('div', { class: 'colrow' }, h('span'), h('label', { class: 'row1' }, h('input', { type: 'checkbox', checked: true, disabled: true }), t('base.field.name'))),
      h('div', { class: 'collist' }, order.map((k, i) => { const f = all.find((x) => x.key === k); return h('div', { class: 'colrow', 'data-key': k, draggable: 'true' }, h('span', { class: 'fgrab', 'aria-hidden': 'true' }, svg('drag', 14)),
        h('label', { class: 'row1' }, h('input', { type: 'checkbox', checked: shown.has(k), onchange: (e) => { shown[e.target.checked ? 'add' : 'delete'](k); listKeep({ shown: [...shown] }); listFill() } }), svg(listIcon(f), 14), clip(f.name)),
        icoBtn('up', `${f.name} ${t('common.up')}`, () => move(i, -1), 's', { disabled: i === 0, 'data-go': k + -1 }), icoBtn('low', `${f.name} ${t('common.down')}`, () => move(i, 1), 's', { disabled: i === order.length - 1, 'data-go': k + 1 })) })),
      link(t('list.cols_reset'), () => { listKeep({ order: null, shown: null, pins: null }); listFill(); draw() }))
    sortable(box.querySelector('.collist'), (keys) => { listKeep({ order: keys }); listFill() })
    if (focus) box.querySelector(`[data-go="${focus}"]`)?.focus()
  }
  draw()
  pop(anchor, () => box, { width: 290 })
}
function listSorts(anchor) {
  const box = h('div', { class: 'sortbox' })
  let w
  const draw = () => {
    const { sort } = listLook(), all = listFields(), set = (next) => { listSort(next); draw() }
    putIn(box, sort.map((s, i) => h('div', { class: 'row1' }, select(s.key, all.filter((f) => f.key === s.key || !sort.some((x) => x.key === f.key)).map((f) => [f.key, f.name]), (key) => set(sort.with(i, { ...s, key })), { 'aria-label': t('list.sort_field', { n: i + 1 }) }),
      select(s.dir, [['up', t('list.up')], ['down', t('list.down')]], (dir) => set(sort.with(i, { ...s, dir })), { 'aria-label': t('list.sort_dir', { n: i + 1 }) }), icoBtn('up', t('common.up'), () => { const n = [...sort]; [n[i - 1], n[i]] = [n[i], n[i - 1]]; set(n) }, 's', { disabled: !i }), icoBtn('x', t('list.sort_drop'), () => set(sort.filter((_, k) => k !== i)), 's', { disabled: sort.length < 2 }))),
    h('div', { class: 'row' }, btn(t('list.sort_add'), () => { const f = all.find((x) => !sort.some((s) => s.key === x.key)); if (f) set([...sort, { key: f.key, dir: 'up' }]) }, 's', { icon: 'plus', disabled: sort.length >= 5 }), h('span', { class: 'gap' }), link(t('list.filter_reset'), () => { List.now.sort = null; listKeep({ sort: null }); listTurn(1); draw() })))
    w?.place()
  }
  draw()
  w = pop(anchor, () => box, { width: 400 })
}
const listNewField = () => { const w = drawer(t('detail.field_add'), (close) => fieldForm({ contract: null, done: async (key) => { await w.close(); if (!key) return; await reread(); const { shown } = listLook(); listKeep({ shown: [...shown, key] }); listFill() } })) }

// ---------- many at once ----------
function listPick() {
  const ids = [...List.picked]
  putIn(List.at.pick, ids.length > 0 && h('div', { class: 'pick' }, h('b', {}, t('list.picked', { n: ids.length })),
    btn(t('list.set_type'), (e) => menu(e.currentTarget, S.types.map((x) => ({ text: x.name, run: () => contractsMove('type', ids, x) }))), 's', { id: 'pick-type' }), btn(t('list.move_to'), (e) => menu(e.currentTarget, S.folders.map((x) => ({ icon: 'box', text: x.name, run: () => contractsMove('move', ids, x) }))), 's', { id: 'pick-move' }),
    btn(t('list.save'), () => contractsKeep(ids), 's'), btn(t('list.reread'), () => rereadOpen(ids), 's'), btn(t('common.delete'), async () => { if (await contractsDelete(ids)) reread() }, 's', { id: 'pick-delete' }),
    icoBtn('x', t('list.pick_none'), () => { List.picked.clear(); listFill() }, 's')))
}
/** how: 'move' into a folder or 'type'. Tells it with a way back. */
async function contractsMove(how, ids, to) {
  const out = await act(() => call('contracts.' + how, { ids, to: to.id }))
  if (!out) return
  List.picked.clear()
  await reread()
  say(t(how === 'move' ? 'list.moved' : 'list.typed', { n: ids.length, name: to.name }), { ms: 7000, act: [t('common.undo'), () => run(() => call('contracts.back', { back: out.back }))] })
}
async function contractsDelete(ids, name) {
  if (!(await confirmAsk(name ? t('list.delete_one', { name }) : t('list.delete', { n: ids.length }), t('common.no_undo'), t('common.delete'), true))) return false
  if (!(await act(() => call('contracts.delete', { ids })))) return false
  List.picked.clear()
  say(t('common.deleted'))
  return true
}
/** Every file of these contracts into the downloads. */
const contractsKeep = (ids) => act(async () => {
  const files = (await Promise.all(ids.map((id) => call('contracts.get', { id })))).flatMap((c) => c.files.map((f) => f.id))
  if (!files.length) return say(t('list.no_files'), { error: true })
  await keep((await call('files.save', { ids: files })).files)
})

// ---------- asking the AI again ----------
/** Reads values again and shows now and new side by side. Goes on when the panel is closed. */
function rereadOpen(ids, keys) {
  const w = List.again = { ids, keys, job: null, step: null, rows: null, same: 0, on: new Set(), bad: '' }
  rereadShow(w)
  rereadStart(w)
}
async function rereadStart(w) {
  Object.assign(w, { bad: '', rows: null, step: null })
  w.panel?.redraw()
  try {
    w.job = (await call('read.start', { ids: w.ids, keys: w.keys })).job
    const { result } = await job(w.job, (j) => { w.step = j; w.panel?.redraw() })
    w.rows = result.rows
    w.same = result.same
    w.on = new Set(w.rows.keys())
  } catch (e) { w.bad = errorText(e) }
  if (w !== List.again) return
  if (w.panel?.box.isConnected) w.panel.redraw()
  else say(w.bad || t('list.reread_done'), { error: !!w.bad, ms: 9000, act: [t('list.reread_show'), () => rereadShow(w)] })
}
function rereadShow(w) {
  const more = (r) => ({ value: r.value, ...r.more }), fieldOf = (r) => S.fields.find((f) => f.key === r.key) ?? { key: r.key, kind: 'text' }
  const tell = (r, v) => fieldText(fieldOf(r), v && typeof v === 'object' ? v : { value: v ?? '' })
  const apply = async () => {
    const out = await act(() => call('read.apply', { rows: w.rows.filter((_, i) => w.on.has(i)) }))
    if (!out) return
    await w.panel.close()
    await reread()
    say([t('list.reread_applied', { n: out.n }), out.skipped > 0 && t('list.skipped', { n: out.skipped })].filter(Boolean).join(' '))
  }
  w.panel = drawer(t('list.reread'), () => {
    if (w.bad) return h('div', { class: 'sum' }, h('p', { class: 'bad' }, w.bad), h('p', { class: 'sub' }, t('list.reread_failed')), h('div', { class: 'row', style: 'margin-top:10px' }, btn(t('common.again'), () => rereadStart(w), 's'), w.ids.length === 1 && btn(t('list.by_hand'), async () => { await w.panel.close(); if (R.name !== 'detail') go('detail', { id: w.ids[0] }) }, 's')))
    if (!w.rows) return h('div', { class: 'sum' }, wait(t('list.reread_wait', { n: w.ids.length })), w.step?.steps > 1 && h('div', { class: 'meter' }, h('i', { style: `width:${w.step.step / w.step.steps * 100}%` })), h('p', { class: 'tiny' }, t('list.reread_leave')), h('p', { style: 'margin-top:10px' }, btn(t('common.stop'), () => act(() => call('jobs.stop', { id: w.job })), 's')))
    if (!w.rows.length) return h('div', { class: 'empty' }, svg('tick', 28), h('h3', {}, t('list.reread_same')))
    const every = h('input', { type: 'checkbox', checked: w.on.size === w.rows.length, onchange: (e) => { w.on = new Set(e.target.checked ? w.rows.keys() : []); w.panel.redraw() } })
    every.indeterminate = w.on.size > 0 && w.on.size < w.rows.length
    return [h('p', { class: 'sub' }, t('list.reread_text')), h('label', { class: 'row1 strong' }, every, t('list.reread_all', { n: w.rows.length })),
      h('div', { class: 'again' }, w.rows.map((r, i) => h('label', { class: 'card', 'data-id': i }, h('input', { type: 'checkbox', checked: w.on.has(i), onchange: (e) => { w.on[e.target.checked ? 'add' : 'delete'](i); w.panel.redraw() } }),
        h('span', { class: 'agrow' }, h('span', { class: 'strong' }, r.field), w.ids.length > 1 && clip(r.name, { class: 'tiny' }), h('span', { class: 'nownew' }, h('span', {}, h('small', {}, t('list.now')), tell(r, r.now) || listNoValue()), svg('arrow', 14), h('span', { class: 'new' }, h('small', {}, t('list.new')), tell(r, more(r)))), r.quote && h('span', { class: 'quote clip2', title: r.quote }, r.quote))))),
      w.same > 0 && h('p', { class: 'tiny' }, t('list.reread_same_n', { n: w.same })), h('p', { class: 'tiny' }, t('common.ai_note'))]
  }, { footer: (close) => [btn(t(w.rows || w.bad ? 'common.cancel' : 'common.close'), () => close()), w.rows?.length > 0 && btn(t('list.reread_apply', { n: w.on.size }), apply, 'main', { disabled: !w.on.size, id: 'reread-ok' })] })
}
/** A contract whose reading failed: its place in the register is read again, else the values alone. */
async function rereadContract(id) {
  const rows = (await act(() => call('imports.list')))?.rows ?? []
  for (const r of rows) for (const f of r.files) if (f.contract === id) return run(() => call('imports.retry', { id: r.id, file: f.id }))
  rereadOpen([id])
}

// The table of charters: views, looking, columns, and changing several at once. Narrow windows get cards.
const LIST = { view: 'open', look: null, q: '', views: [], pages: 1, picked: new Set(), last: null, skipped: null, timer: null, data: null, widths: null }
const LIST_PAGE = 200
const LIST_COLS = ['no', 'kind', 'title', 'party', 'cp_date', 'term', 'rate', 'next', 'broker', 'coordinator', 'area', 'status']
const LIST_GROUPS = ['vessel', 'party', 'status']
const LIST_STEPS = {
  tc: ['subjects', 'fixed', 'delivered', 'redelivered', 'cancelled'],
  voyage: ['opportunity', 'target', 'enquiry', 'offer', 'confirmed', 'fixed', 'scheduled', 'cancelled', 'withdrawn'],
  coa: ['pending', 'confirmed', 'closed', 'cancelled'],
}
const LIST_NARROW = matchMedia('(max-width: 640px)')
LIST_NARROW.addEventListener('change', () => { if (W.shown === 'list' && LIST.data) drawAround(listDraw) })

// Widths belong to this computer, so they are not in the storage. Where there is no place for them they last until the window closes.
try { LIST.widths = JSON.parse(localStorage.getItem('charter_parties.widths')) } catch { /* only for now */ }
const listKeepWidths = () => { try { localStorage.setItem('charter_parties.widths', JSON.stringify(LIST.widths)) } catch { /* the same */ } }

const listView = (id = LIST.view) => LIST.views.find((v) => String(v.id) === String(id)) ?? LIST.views[0]
/** The number is always there and always first: it stays when the table is pushed sideways. */
const listCols = (cols) => ['no', ...(cols ?? LIST_COLS).filter((c) => c !== 'no' && LIST_COLS.includes(c))]
const listLookOf = (v) => ({ filter: { ...(v?.filter ?? {}) }, sort: v?.sort?.length ? v.sort : [], group: v?.group ?? null, cols: listCols(v?.cols) })
/** What the table is asked for now. The cards beside a charter follow the same order. */
const listArgs = () => { const { filter = { live: true }, sort = [], group } = LIST.look ?? {}; return { q: LIST.q, filter, sort, group: group ?? '' } }
const listChanged = () => !!LIST.look && JSON.stringify(LIST.look) !== JSON.stringify(listLookOf(listView()))

screen('list', {
  async load() {
    LIST.views = (await call('views')).rows ?? []
    if (String(listView()?.id) !== String(LIST.view)) { LIST.view = listView()?.id; LIST.look = null }
    LIST.look ??= listLookOf(listView())
    const args = listArgs()
    const want = LIST.pages * LIST_PAGE
    const parts = await Promise.all(Array.from({ length: Math.ceil(want / 500) }, (_, i) => call('list', { ...args, at: i * 500, limit: Math.min(500, want - i * 500) })))
    const data = { ...parts[0], rows: parts.flatMap((p) => p.rows ?? []) }
    return () => { LIST.data = data; listDraw() }
  },
})

function listLook(change, { q = LIST.q, keep = false } = {}) {
  LIST.look = { ...LIST.look, ...change }
  LIST.q = q
  if (!keep) {
    Object.assign(LIST, { pages: 1, last: null, picked: new Set(), skipped: null })
    byId('list-box')?.scrollTo({ top: 0 })
  }
  return refresh()
}
function listTo(id) {
  LIST.view = id
  return listLook(listLookOf(listView(id)))
}

// ---------- drawing ----------
/** Parts of the filter that the view does not have itself. */
const listFilters = () => {
  const own = listView()?.filter ?? {}
  return Object.entries(LIST.look.filter).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(own[k]) && v !== false && v !== '' && !(Array.isArray(v) && !v.length))
}
const listFilterText = (k, v) => ({
  kind: () => v.map((x) => t(`kind.${x}`)).join(', '),
  status: () => v.map((x) => t(`status.${x}`)).join(', '),
  side: () => t(`filter.${v}`),
  live: () => t('filter.live'),
  cp_from: () => t('filter.since', { day: v }),
  cp_to: () => t('filter.until', { day: v }),
}[k]?.() ?? v)

function listDraw() {
  const { data } = LIST
  if (!data.all) return put('screen', h('div', { class: 'blank first' }, h('p', {}, t('due_none.first')), beginButtons()))
  const narrow = LIST_NARROW.matches
  const { look } = LIST
  const shown = new Set(data.rows.map((r) => r.id))
  for (const id of LIST.picked) if (!shown.has(id)) LIST.picked.delete(id)
  const filters = listFilters()
  const search = h('input', { type: 'search', class: 'find', id: 'list-find', value: LIST.q, 'aria-label': t('list.find'), placeholder: t('list.find'), oninput: (e) => { clearTimeout(LIST.timer); const q = e.target.value; LIST.timer = setTimeout(() => listLook({}, { q }), 200) } })
  const tool = (id, icon, text, run, on) => h('button', { type: 'button', class: `btn ${on ? 'on' : ''}`, id, 'aria-pressed': !!on, 'aria-label': on > 0 ? `${text} ${comma(on)}` : text, title: text, onclick: run }, svg(icon), h('span', { class: 'word' }, text), on > 0 && h('span', { class: 'n' }, comma(on)))
  put('screen', h('div', { class: 'listpage' },
    h('div', { class: 'bar views' },
      h('div', { class: 'chips', role: 'group', 'aria-label': t('list.views') }, LIST.views.map((v) => {
        const on = String(v.id) === String(LIST.view)
        return h('button', { type: 'button', class: 'chip', id: `view-${v.id}`, 'aria-pressed': on, onclick: () => listTo(v.id) }, h('span', { class: 'cut' }, v.own ? v.name : t(`view.${v.id}`)))
      })),
      h('button', { type: 'button', class: 'btn quiet small', id: 'view-save', onclick: (e) => (listView()?.own ? listViewMenu(e.currentTarget) : listViewName(null)) }, svg(listView()?.own ? 'more' : 'plus'), t(listView()?.own ? 'list.view_menu' : 'list.view_save'))),
    h('div', { class: 'bar tools' },
      search,
      h('span', { class: 'sub total' }, t('list.count', { n: data.total })),
      h('span', { class: 'gap' }),
      tool('filter-open', 'filter', t('act.filter'), () => listFilterOpen(), filters.length),
      tool('group-open', 'group', look.group ? t('list.grouped', { by: t(`list.by_${look.group}`) }) : t('list.group'), (e) => menu(e.currentTarget, [null, ...LIST_GROUPS].map((g) => ({ text: g ? t(`list.by_${g}`) : t('act.none'), on: (look.group ?? null) === g, run: () => listLook({ group: g }) })), { right: true }), look.group ? -1 : 0),
      narrow ? tool('sort-open', 'sort', t('list.sort'), (e) => listSortMenu(e.currentTarget), look.sort.length ? -1 : 0) : tool('cols-open', 'columns', t('list.cols'), (e) => listColsOpen(e.currentTarget)),
      tool('csv-save', 'save', 'CSV', (e) => working(e.currentTarget, listCsv))),
    filters.length > 0 && h('div', { class: 'bar picks' }, filters.map(([k, v]) => h('button', { type: 'button', class: 'tag', 'aria-label': t('list.unfilter', { what: listFilterText(k, v) }), onclick: () => { const own = listView()?.filter?.[k]; const next = { ...look.filter }; delete next[k]; listLook({ filter: own === undefined ? next : { ...next, [k]: own } }) } }, h('span', { class: 'cut' }, ['party', 'vessel', 'coordinator'].includes(k) ? `${t(`f.${k}`)}: ${v}` : listFilterText(k, v)), svg('x', 12))),
      h('button', { type: 'button', class: 'link', onclick: () => listLook({ filter: { ...(listView()?.filter ?? {}) } }) }, t('act.clear_filter'))),
    LIST.skipped && h('div', { class: 'note', role: 'status' }, h('div', {}, LIST.skipped.map(([key, nos]) => h('p', {}, t('list.skipped', { n: nos.length }), ' ', t(key), ' ', h('span', { class: 'sub' }, nos.filter(Boolean).slice(0, 8).join(', ') + (nos.length > 8 ? ` +${comma(nos.length - 8)}` : ''))))), icoBtn('x', t('act.close'), () => { LIST.skipped = null; drawAround(listDraw) })),
    data.rows.length ? (narrow ? listCards(data) : listTable(data)) : listNothing(),
    h('div', { id: 'list-band' })))
  listBand()
}

function listNothing() {
  const asked = LIST.q || listFilters().length
  return h('div', { class: 'blank' }, h('p', {}, t(asked ? 'list.none' : 'list.none_view')),
    asked ? btn(t('act.clear_filter'), () => listLook({ filter: { ...(listView()?.filter ?? {}) } }, { q: '' })) : btn(t('list.see_all'), () => listTo('all')))
}

/** Rows with the heading of their group before the first one. The server gives them in the order of its groups. */
function listGrouped({ rows, groups }, row, head) {
  if (!groups) return rows.map(row)
  const out = []
  let at = 0
  for (const g of groups) {
    if (at >= rows.length) break
    out.push(head(g), ...rows.slice(at, at + g.n).map((r, i) => row(r, at + i)))
    at += g.n
  }
  return out
}
const listGroupName = (g) => (LIST.look.group === 'status' ? pill(g.key) : g.name || t(`list.no_${LIST.look.group}`))
const listMore = (data) => data.rows.length < data.total && h('div', { class: 'moreof' }, h('span', { class: 'sub' }, `${comma(data.rows.length)} / ${comma(data.total)}`), h('button', { type: 'button', class: 'btn', id: 'list-more', onclick: (e) => { LIST.pages++; working(e.currentTarget, refresh) } }, t('act.load_more')))

const listDay = (s) => (s ?? '').slice(0, 10)
/** "2026-11-18 ~ 2027-05-18", without the year twice. */
function listTerm(r) {
  const [a, b] = [listDay(r.from), listDay(r.to)]
  if (!a && !b) return ''
  return `${a} ~ ${a && b.slice(0, 4) === a.slice(0, 4) ? b.slice(5) : b}`
}
const listTitle = (r) => named(r.title) || r.vessel || ''
function listNext(d) {
  if (!d) return null
  const text = [h('span', { title: dueName(d) }, dueWord(d))]
  return d.left <= 0 ? [h('span', { class: `badge ${d.left < 0 ? 'late' : 'due'}` }, leftText(d.left)), ' ', text] : [h('span', { class: 'day' }, dayNear(d.date)), ' ', text]
}
const LIST_CELL = {
  kind: (r) => kindText(r),
  title: (r) => listTitle(r),
  party: (r) => r.party,
  cp_date: (r) => r.cp_date,
  term: (r) => h('span', { title: r.laycan ? t('list.laycan') : null }, listTerm(r)),
  rate: (r) => (r.rate == null ? r.rate_unit && h('span', { class: 'badge open' }, t('turn.rate_open')) : h('span', { title: r.currency }, rateText(r.rate, r.rate_unit))),
  next: (r) => listNext(r.next),
  broker: (r) => r.broker,
  coordinator: (r) => r.coordinator,
  area: (r) => r.area,
  status: (r) => pill(r.status),
}
const LIST_RIGHT = ['cp_date', 'rate']

function listTable(data) {
  const { look, widths } = LIST
  const { cols } = look
  const fixed = widths && cols.every((c) => widths[c])
  const [by, down] = look.sort
  const all = data.rows.length > 0 && data.rows.every((r) => LIST.picked.has(r.id))
  const head = h('input', { type: 'checkbox', checked: all, 'aria-label': t('list.pick_all'), onchange: (e) => { LIST.picked = new Set(e.target.checked ? data.rows.map((r) => r.id) : []); listMarks() } })
  head.indeterminate = !all && LIST.picked.size > 0
  const th = (c) => h('th', { scope: 'col', 'data-col': c, class: `${c === 'no' ? 'pin' : ''} ${LIST_RIGHT.includes(c) ? 'num' : ''}`, 'aria-sort': by === c ? (down ? 'descending' : 'ascending') : 'none' },
    h('button', { type: 'button', class: 'by', onclick: () => listLook({ sort: by !== c ? [c, true] : down ? [c, false] : [] }) }, t(`col.${c}`), by === c && svg(down ? 'down' : 'up', 13)),
    h('span', { class: 'grip', 'aria-hidden': 'true', title: t('list.grip'), onpointerdown: (e) => listDrag(e, c), ondblclick: () => listFit(c) }))
  const row = (r, i) => h('tr', { 'data-id': r.id, 'aria-selected': LIST.picked.has(r.id), onclick: (e) => { if (!e.target.closest('input, label, button')) go(`contracts/${r.id}`) } },
    h('td', { class: 'tick' }, h('label', {}, listTick(r, i))),
    cols.map((c) => (c === 'no'
      ? h('td', { class: 'pin' }, h('button', { type: 'button', class: 'to cut', title: r.no, onclick: () => go(`contracts/${r.id}`) }, r.no))
      : h('td', { class: `cut ${LIST_RIGHT.includes(c) ? 'num' : ''}`, title: ['title', 'party', 'broker', 'coordinator', 'area'].includes(c) ? LIST_CELL[c](r) : null }, LIST_CELL[c](r)))),
    fixed && h('td'))
  return h('div', { class: 'box big', id: 'list-box' },
    h('table', { class: `grid ${fixed ? 'fixed' : ''}`, id: 'list-table', style: fixed ? `min-width:${36 + cols.reduce((n, c) => n + widths[c], 0)}px` : null },
      h('colgroup', {}, h('col', { style: 'width:36px' }), cols.map((c) => h('col', { 'data-col': c, style: fixed ? `width:${widths[c]}px` : null })), fixed && h('col')),
      h('thead', {}, h('tr', {}, h('th', { class: 'tick' }, h('label', {}, head)), cols.map(th), fixed && h('th'))),
      h('tbody', {}, listGrouped(data, row, (g) => h('tr', { class: 'grouphead' }, h('th', { colspan: cols.length + 1 + (fixed ? 1 : 0), scope: 'colgroup' }, h('span', {}, listGroupName(g), h('span', { class: 'sub' }, comma(g.n)))))))),
    listMore(data))
}

function listCards(data) {
  const card = (r, i) => h('div', { class: 'cardrow', 'data-id': r.id, 'aria-current': LIST.picked.has(r.id) },
    h('label', {}, listTick(r, i)),
    h('button', { type: 'button', class: 'to', onclick: () => go(`contracts/${r.id}`) },
      h('span', { class: 'two' }, h('b', { class: 'cut' }, r.no), pill(r.status)),
      h('span', { class: 'cut' }, [listTitle(r), r.party].filter(Boolean).join(' · ') || kindText(r)),
      h('span', { class: 'two sub' }, h('span', { class: 'cut' }, [kindText(r), listTerm(r)].filter(Boolean).join(' · ')), h('span', { class: 'gap' }), rateText(r.rate, r.rate_unit)),
      r.next && h('span', { class: 'cut' }, listNext(r.next))))
  return h('div', { class: 'cardrows', id: 'list-cards' }, listGrouped(data, card, (g) => h('h2', {}, listGroupName(g), h('span', { class: 'sub' }, comma(g.n)))), listMore(data))
}

// ---------- choosing rows ----------
/** Shift takes everything from the row pressed before. */
const listTick = (r, i) => h('input', { type: 'checkbox', checked: LIST.picked.has(r.id), 'aria-label': t('list.pick', { no: r.no }), onclick: (e) => {
  const on = e.target.checked
  const { rows } = LIST.data
  const from = e.shiftKey ? rows.findIndex((x) => x.id === LIST.last) : -1
  for (const x of from < 0 ? [r] : rows.slice(Math.min(from, i), Math.max(from, i) + 1)) LIST.picked[on ? 'add' : 'delete'](x.id)
  LIST.last = r.id
  listMarks()
} })
/** Only the marks change, so the table stays as it is. */
function listMarks() {
  for (const el of document.querySelectorAll('#screen tr[data-id], #screen .cardrow')) {
    const on = LIST.picked.has(Number(el.dataset.id))
    el.setAttribute(el.tagName === 'TR' ? 'aria-selected' : 'aria-current', on)
    el.querySelector('input').checked = on
  }
  const head = document.querySelector('#list-table thead input')
  if (head) { head.checked = LIST.picked.size > 0 && LIST.picked.size === LIST.data.rows.length; head.indeterminate = LIST.picked.size > 0 && !head.checked }
  listBand()
}
function listBand() {
  const n = LIST.picked.size
  put('list-band', n > 0 && h('div', { class: 'band', role: 'toolbar', 'aria-label': t('list.picked', { n }) },
    h('b', { role: 'status' }, t('list.picked', { n })),
    btn([t('f.status'), svg('down', 13)], (e) => listStatusMenu(e.currentTarget), 'small'),
    btn(t('f.coordinator'), () => listSet('coordinator'), 'small'),
    btn(t('f.area'), () => listSet('area'), 'small'),
    btn(t('act.delete'), (e) => listDelete(e.currentTarget), 'small danger'),
    icoBtn('x', t('list.unpick'), () => { LIST.picked.clear(); listMarks() })))
}

async function listBulk(set) {
  const answer = await call('bulk', { ids: [...LIST.picked], set })
  const why = new Map()
  for (const x of answer.skipped ?? []) why.set(x.key, [...(why.get(x.key) ?? []), x.no])
  LIST.skipped = why.size ? [...why] : null
  await refresh()
  if (answer.n) sayUndo(t('list.changed', { n: answer.n }), answer.undo, () => { LIST.skipped = null; return refresh() })
  return answer
}
function listStatusMenu(by) {
  const kinds = new Set(LIST.data.rows.filter((r) => LIST.picked.has(r.id)).map((r) => r.kind))
  // Delivered and redelivered follow from the actual times, and what cannot be taken back is asked for one by one.
  const steps = [...new Set([...kinds].flatMap((k) => LIST_STEPS[k]))].filter((s) => !['delivered', 'redelivered', 'cancelled', 'withdrawn'].includes(s))
  menu(by, steps.map((s) => ({ text: t(`status.${s}`), run: () => listBulk({ status: s }).catch(sayError) })))
}
function listSet(key) {
  const label = t(`f.${key}`)
  const input = h('input', { type: 'text', maxlength: 120, 'aria-label': label, autofocus: true, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && !document.querySelector('.pop [aria-selected="true"]')) save.click() } })
  if (key === 'coordinator') suggests(input, 'staff', () => {})
  const save = btn(t('act.save'), () => working(save, async () => { await listBulk({ [key]: input.value.trim() }); dlg.close(true) }), 'main')
  const dlg = dialog({ title: t('list.set', { what: label, n: LIST.picked.size }), width: 400, body: [field(label, input), h('p', { class: 'sub' }, t('list.set_empty'))], foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => dlg.close()), save] })
}
async function listDelete(by) {
  const ids = [...LIST.picked]
  const about = await working(by, () => call('delete.about', { ids }))
  if (!about) return
  const lines = [about.n > 1 ? t('list.ask_many', { n: about.n }) : about.no, ...['turns', 'notices', 'files'].filter((k) => about[k]).map((k) => t(`card.${k}`, { n: about[k] }))].join(' · ')
  const run = async (liftings) => {
    const more = about.liftings ? ` ${liftings === 'delete' ? t('list.with_liftings', { n: about.liftings }) : t('card.keep')}` : ''
    if (!(await confirmAsk(t('card.delete'), `${lines}${more}\n${t('card.forever')}`, t('act.delete'), true))) return
    try {
      const { n } = await call('delete', { ids, ...(about.liftings ? { liftings } : {}) })
      LIST.picked.clear()
      await refresh()
      say(t('list.deleted', { n }))
    } catch (e) { sayError(e) }
  }
  if (!about.liftings) return run()
  const dlg = dialog({ title: t('card.delete'), width: 440, body: [h('p', {}, t('list.has_liftings', { n: about.liftings }))],
    foot: [btn(t('act.cancel'), () => dlg.close()), h('span', { class: 'gap' }), btn(t('list.keep_liftings'), () => { dlg.close(true); run('keep') }), btn(t('list.delete_liftings'), () => { dlg.close(true); run('delete') }, 'danger')] })
}

// ---------- views, filter, columns ----------
function listViewMenu(by) {
  const v = listView()
  menu(by, [
    listChanged() && { text: t('list.view_keep'), icon: 'save', run: () => listViewSave({ view: v.id, name: v.name }) },
    { text: t('list.view_new'), icon: 'plus', run: () => listViewName(null) },
    { text: t('act.rename'), run: () => listViewName(v) },
    { text: t('act.delete'), danger: true, run: async () => {
      try {
        const { undo } = await call('view.delete', { view: v.id })
        await listTo('open')
        sayUndo(t('list.view_gone', { name: v.name }), undo, refresh)
      } catch (e) { sayError(e) }
    } },
  ])
}
async function listViewSave({ view, name }) {
  try {
    const { filter, sort, group, cols } = LIST.look
    const { id, rows } = await call('view.save', { view, name, filter, sort, group, cols })
    LIST.views = rows
    LIST.view = id
    LIST.look = listLookOf(listView(id))
    await refresh()
    say(t('list.view_saved', { name }))
    return true
  } catch (e) { sayError(e) }
}
function listViewName(v) {
  const input = h('input', { type: 'text', maxlength: 120, value: v?.name ?? '', 'aria-label': t('list.view_name'), autofocus: true, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) save.click() } })
  const wrong = h('span', { class: 'wrong', role: 'alert' })
  const save = btn(t('act.save'), () => working(save, async () => {
    const name = input.value.trim()
    if (!name) { wrong.textContent = t('error.name'); input.setAttribute('aria-invalid', 'true'); return input.focus() }
    if (!v) { if (await listViewSave({ name })) dlg.close(true); return }
    LIST.views = (await call('view.save', { view: v.id, name, filter: v.filter, sort: v.sort, group: v.group, cols: v.cols })).rows
    dlg.close(true)
    await refresh()
  }), 'main')
  const dlg = dialog({ title: t(v ? 'list.view_rename' : 'list.view_save'), width: 400, body: [field(t('list.view_name'), input, wrong), !v && h('p', { class: 'sub' }, t('list.view_about'))], foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => dlg.close()), save] })
}

/** Boxes to tick, one for each value. `picked` is changed in place. */
const tickBoxes = (label, values, picked, name) => h('fieldset', { class: 'ticks' }, h('legend', {}, label), values.map((v) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: picked.has(v), onchange: (e) => picked[e.target.checked ? 'add' : 'delete'](v) }), name(v))))

function listFilterOpen() {
  const f = LIST.look.filter
  const kinds = new Set(f.kind ?? [])
  const states = new Set(f.status ?? [])
  const now = { side: f.side ?? '', vessel: f.vessel ?? '', party: f.party ?? '', coordinator: f.coordinator ?? '', cp_from: f.cp_from ?? '', cp_to: f.cp_to ?? '', live: f.live === true }
  const named = (key, kind) => { const i = h('input', { type: 'text', value: now[key], maxlength: 120, 'aria-label': t(`f.${key}`), oninput: (e) => { now[key] = e.target.value.trim() } }); return field(t(`f.${key}`), suggests(i, kind, (v) => { now[key] = v })) }
  const wrong = h('span', { class: 'wrong', role: 'alert' })
  const day = (key) => h('input', { type: 'text', value: now[key], placeholder: '2027-01-15', maxlength: 20, 'aria-label': t(`filter.${key}`), oninput: (e) => { now[key] = e.target.value; e.target.removeAttribute('aria-invalid'); wrong.textContent = '' } })
  const [from, to] = [day('cp_from'), day('cp_to')]
  const use = () => {
    for (const [key, el] of [['cp_from', from], ['cp_to', to]]) {
      const d = readDate(now[key])
      if (d === undefined) { wrong.textContent = t('bad.date'); el.setAttribute('aria-invalid', 'true'); return el.focus() }
      now[key] = d ?? ''
    }
    if (now.cp_from && now.cp_to && now.cp_to < now.cp_from) { wrong.textContent = t('bad.order'); to.setAttribute('aria-invalid', 'true'); return to.focus() }
    const filter = Object.fromEntries(Object.entries({ ...now, kind: [...kinds], status: [...states] }).filter(([, v]) => v !== '' && v !== false && !(Array.isArray(v) && !v.length)))
    dlg.close(true)
    listLook({ filter })
  }
  const dlg = dialog({ title: t('act.filter'), width: 560, body: [
    tickBoxes(t('col.kind'), ['tc', 'voyage', 'coa'], kinds, (k) => t(`kind.${k}`)),
    tickBoxes(t('f.status'), [...new Set(Object.values(LIST_STEPS).flat())], states, (s) => t(`status.${s}`)),
    h('div', { class: 'halves' },
      field(t('filter.side'), select(now.side, [['', t('act.all')], ['in', t('filter.in')], ['out', t('filter.out')]], (v) => { now.side = v }, { 'aria-label': t('filter.side') })),
      named('vessel', 'vessel'), named('party', 'party'), named('coordinator', 'staff'),
      h('div', { class: 'field' }, h('span', {}, t('f.cp_date')), h('div', { class: 'pair' }, from, to), wrong)),
    h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: now.live, onchange: (e) => { now.live = e.target.checked } }), t('filter.live')),
  ], foot: [btn(t('act.clear_filter'), () => { dlg.close(true); listLook({ filter: { ...(listView()?.filter ?? {}) } }) }, 'quiet'), h('span', { class: 'gap' }), btn(t('act.cancel'), () => dlg.close()), btn(t('filter.use'), use, 'main', { id: 'filter-use' })] })
}

function listSortMenu(by) {
  const [now, down] = LIST.look.sort
  menu(by, [{ text: t('act.none'), on: !now, run: () => listLook({ sort: [] }) }, ...LIST_COLS.map((c) => ({ text: t(`col.${c}`), sub: now === c ? t(down ? 'list.down' : 'list.up') : null, on: now === c, run: () => listLook({ sort: now === c && down ? [c, false] : [c, true] }) }))], { right: true })
}

/** Which columns, in which order and how wide: everything a pointer does on the headings, for the keyboard too. */
function listColsOpen(by) {
  const box = h('div', { class: 'cols', role: 'dialog', 'aria-label': t('list.cols') })
  const set = async (cols, c, what) => {
    await listLook({ cols }, { keep: true })
    draw()
    const row = box.querySelector(`[data-col="${c}"]`)
    const same = row?.querySelector(`[data-do="${what}"]`)
    ;(same && !same.disabled ? same : row?.querySelector('input'))?.focus()
  }
  const draw = () => {
    const { cols } = LIST.look
    const order = [...cols, ...LIST_COLS.filter((c) => !cols.includes(c))]
    box.replaceChildren(...order.map((c, i) => {
      const on = cols.includes(c)
      const move = (n) => { const next = [...cols]; next.splice(i, 1); next.splice(i + n, 0, c); return set(next, c, n < 0 ? 'up' : 'down') }
      const name = t(`col.${c}`)
      const wider = (n) => { listMeasure(); LIST.widths[c] = Math.max(56, Math.min(480, LIST.widths[c] + n)); listKeepWidths(); return set(cols, c, n < 0 ? 'less' : 'more') }
      const tool = (icon, key, does, run, off) => icoBtn(icon, `${name}: ${t(does)}`, run, { 'data-do': key, disabled: !on || off })
      return h('div', { class: 'colrow', 'data-col': c },
        h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: on, disabled: c === 'no', onchange: () => set(on ? cols.filter((x) => x !== c) : [...cols, c], c, 'tick') }), h('span', { class: 'cut' }, name)),
        tool('minus', 'less', 'list.narrower', () => wider(-24)), tool('plus', 'more', 'list.wider', () => wider(24)),
        tool('up', 'up', 'list.earlier', () => move(-1), i <= 1), tool('down', 'down', 'list.later', () => move(1), i === 0 || i >= cols.length - 1))
    }), h('div', { class: 'colfoot' }, btn(t('list.cols_first'), async () => { LIST.widths = null; listKeepWidths(); await listLook({ cols: listLookOf(listView()).cols }, { keep: true }); draw(); box.querySelector('button.btn')?.focus() }, 'quiet small')))
  }
  draw()
  // The table is drawn anew while this stays open, so the button it belongs to is looked up each time.
  const close = pop(by, box, { right: true })
  box.querySelector('input:not(:disabled)')?.focus()
  return close
}

/** Takes the widths as they are drawn now for the columns nobody has set. */
function listMeasure() {
  LIST.widths = { ...LIST.widths }
  for (const c of LIST.look.cols) LIST.widths[c] ??= Math.round(document.querySelector(`#list-table th[data-col="${c}"]`)?.offsetWidth ?? 120)
}
function listDrag(e, c) {
  if (e.button !== 0) return
  e.preventDefault()
  listMeasure()
  const from = LIST.widths[c]
  const x = e.clientX
  let moved = false
  const move = (ev) => {
    if (!moved && Math.abs(ev.clientX - x) < 3) return
    if (!moved) { moved = true; drawAround(listDraw) }
    LIST.widths[c] = Math.max(56, Math.min(640, Math.round(from + ev.clientX - x)))
    const table = byId('list-table')
    table.querySelector(`col[data-col="${c}"]`).style.width = `${LIST.widths[c]}px`
    table.style.minWidth = `${36 + LIST.look.cols.reduce((n, k) => n + LIST.widths[k], 0)}px`
  }
  const up = () => {
    for (const [name, on] of [['pointermove', move], ['pointerup', up], ['pointercancel', up]]) removeEventListener(name, on)
    document.body.classList.remove('dragging')
    if (moved) listKeepWidths()
  }
  document.body.classList.add('dragging')
  for (const [name, on] of [['pointermove', move], ['pointerup', up], ['pointercancel', up]]) addEventListener(name, on)
}
/** As wide as the longest text in it. */
function listFit(c) {
  listMeasure()
  const n = LIST.look.cols.indexOf(c) + 2
  const pen = document.createElement('span')
  pen.className = 'gauge'
  document.body.append(pen)
  let wide = 56
  for (const cell of document.querySelectorAll(`#list-table tr:not(.grouphead) > :nth-child(${n})`)) {
    pen.style.font = getComputedStyle(cell).font
    pen.replaceChildren(...[...cell.childNodes].map((x) => x.cloneNode(true)))
    wide = Math.max(wide, Math.ceil(pen.offsetWidth) + 22)
  }
  pen.remove()
  LIST.widths[c] = Math.min(640, wide)
  listKeepWidths()
  drawAround(listDraw)
}

async function listCsv() {
  const made = await call('csv', { ...listArgs(), cols: LIST.look.cols })
  await saveFile(made.file)
  say(t('list.csv', { n: made.n, name: made.name }))
}

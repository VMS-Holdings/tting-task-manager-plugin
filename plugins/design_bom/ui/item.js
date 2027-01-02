// One item: what it is, which version is used when, and what is in it.
const IT = {}
const STEP = 200
function openIt(id, hist, tab) {
  Object.assign(IT, { id, hist, tab, view: 'tree', all: null, flip: new Set(), fresh: null, draft: null, base: '', gone: false, pane: null, shown: STEP, file: null, zoom: 0 })
}

screen('item', {
  nav: 'items',
  async load({ id, hist = null, tab }) {
    if (IT.id !== id || IT.hist !== hist) openIt(id, hist, tab)
    if (IT.gone) return null
    const item = await call('items.get', hist ? { id, hist } : { id })
    const list = tabsOf(item)
    if (!list.includes(IT.tab)) IT.tab = list[0]
    const old = hist ? { hist } : {}
    const [tree, sum, lots, board, files] = await Promise.all([
      holds(item) && call('bom.tree', { id, ...old }),
      holds(item) && IT.view === 'sum' && call('bom.rollup', { id, ...old }).then((r) => r.rows),
      IT.tab === 'lots' && call('lots.list', { item: id, limit: 300, offset: 0 }),
      IT.tab === 'suppliers' && call('suppliers.board', { need: false, item: id }),
      item.kind === 'doc' && call('docs.files', { doc: id, ...old }),
    ])
    return { item, tree: tree && tree.rows, more: tree && !!tree.more, sum, lots, board, files }
  },
  draw(data) {
    if (!data) return
    const { item } = data
    const E = IT.draft
    const doc = item.kind === 'doc'
    put('main', h('div', { class: 'with item' + (IT.pane ? '' : ' alone') },
      h('div', { class: 'column', id: 'item-column' },
        E && h('div', { class: 'edit', id: 'edit-bar' }, editBar()),
        item.old && h('div', { class: 'old-bar' }, svg('eye'), h('span', {}, t('item.old', { rev: revText(item.old.rev), at: when(item.old.at) })), h('span', { class: 'gap' }), btn(t('item.old_back'), () => go('item', { id: item.id }, { keepPlace: true }), { cls: 'plain small', id: 'item-now' })),
        item.old && h('div', { class: 'water', 'aria-hidden': 'true' }, h('span', {}, revText(item.old.rev))),
        h('div', { class: 'page' }, head(item), lockNote(item), !E && !item.old && timeline(item.when),
          doc && !E ? docBody(data) : [cards(item), doc ? docBody(data) : [tabRow(item), h('div', { id: 'tab-body', role: 'tabpanel' }, BODIES[IT.tab](data))]])),
      IT.pane))
  },
  dirty: () => !!IT.draft && JSON.stringify(IT.draft) !== IT.base,
  leave() { IT.draft = null; IT.pane = null; IT.id = null },
})
const tabsOf = (item) => item.kind === 'doc' ? ['suppliers'] : [holds(item) && 'bom', 'docs', 'lots', 'suppliers'].filter(Boolean)
const BODIES = {
  bom: (d) => bomTab(d), docs: (d) => docsTab(d.item), suppliers: (d) => supplierTab(d),
  lots: (d) => lotsTab(d),
}
const setPane = (pane) => { IT.pane = pane; redraw() }

// ---------- the top ----------
function head(item) {
  const E = IT.draft
  if (E) return h('div', { class: 'head' }, h('input', { type: 'text', class: 'big-name', id: 'edit-name', maxlength: 120, 'aria-label': t('field.name'), value: E.name, oninput: (e) => { E.name = e.target.value; e.target.classList.toggle('bad', !E.name.trim()); drawBar() } }), example(item.sample))
  const no = whyOf(item.can.edit)
  const icons = item.old ? [icoBtn('out', t('item.export'), (e) => exportMenu(e.currentTarget, item), { id: 'item-export' }), icoBtn('clock', t('item.history'), (e) => openHistory(e.currentTarget, item), { id: 'item-history' })] : [
    icoBtn('pen', t('common.edit'), () => edit(), { why: no, id: 'item-edit' }),
    icoBtn('copy', t('item.copy'), () => copyItem(item), { id: 'item-copy' }),
    icoBtn('bin', t('common.delete'), () => deleteItem(item), { why: whyOf(item.can.delete), id: 'item-delete' }),
    icoBtn('tree', t('item.used'), (e) => openUsed(e.currentTarget, item), { id: 'item-used' }),
    icoBtn('out', t('item.export'), (e) => exportMenu(e.currentTarget, item), { id: 'item-export' }),
    icoBtn('clock', t('item.history'), (e) => openHistory(e.currentTarget, item), { id: 'item-history' }),
    icoBtn('change', t('item.change'), (e) => changeMenu(e.currentTarget, item), { id: 'item-change' }),
    icoBtn('dots', t('item.more'), (e) => moreMenu(e.currentTarget, item), { id: 'item-more' })]
  return h('div', { class: 'head' }, h('h1', { title: item.name }, item.name), example(item.sample), h('span', { class: 'gap' }), h('span', { class: 'icons' }, icons))
}
function lockNote(item) {
  const L = item.lock ?? item.draft
  if (!L || item.old) return null
  const open = L.state === 'open'
  return h('div', { class: `note ${open ? '' : 'teal'}`, id: 'item-lock' }, svg(open ? 'lock' : 'change'), h('span', {}, t(open ? 'item.locked' : 'item.in_draft', { number: L.number })), move(item.rev, L.next_rev), h('span', { class: 'gap' }), btn(L.number, () => openChange(L.change), { cls: 'plain small' }))
}

// ---------- which version is used when ----------
const dayNo = (d) => Date.parse(`${d}T00:00:00Z`) / 86400000
function whenWords(w) {
  if (w.kind === 'none') return t('item.no_release')
  const from = (n) => n && [n.start && t('home.from', { from: day(n.start), rev: revText(n.rev) }), n.lot != null && t('home.from', { from: lotName(n.lot), rev: revText(n.rev) })].filter(Boolean).join(' · ')
  if (w.kind === 'lot') return `${from({ ...w.next, start: null })}, ${t('item.before_lot', { rev: revText(w.rev) })}`
  return w.kind === 'soon' ? from(w.next) : [t('item.now', { rev: revText(w.rev) }), from(w.next)].filter(Boolean).join(' · ')
}
function timeline(w) {
  const words = whenWords(w)
  const uses = [...w.uses].sort((a, b) => a.rel - b.rel).slice(-5)
  const now = w.kind === 'now' ? h('span', { class: 'now' }, t('item.now_label'), ' ', h('b', {}, revText(w.rev))) : h('span', { class: 'now' }, words)
  if (uses.length < 2 && !uses.some((u) => u.start && u.start > S.today)) return h('div', { class: 'when plain' }, now, w.kind === 'now' && uses[0] && h('span', { class: 'dim small' }, t('item.since', { day: day(uses[0].start ?? uses[0].day) })))
  const today = dayNo(S.today)
  const bars = uses.map((u, i) => {
    const ends = uses.slice(i + 1).flatMap((x) => x.end ? [dayNo(x.end) + 1] : x.lot == null ? [dayNo(x.start ?? x.day)] : [])
    return { ...u, from: dayNo(u.start ?? u.day), to: ends.length ? Math.min(...ends) : u.phase === 'done' ? today : null }
  })
  const far = Math.max(today, ...bars.flatMap((b) => [b.from, b.to ?? b.from]))
  const lo = Math.max(Math.min(today - 1, ...bars.map((b) => b.from)), today - Math.max(30, 2 * (far - today)))
  const hi = far + Math.max(6, (far - lo) * 0.25)
  const at = (x) => Math.max(0, Math.min(100, (x - lo) / (hi - lo) * 100))
  const side = (x) => x < 5 ? 'translateX(0)' : x > 94 ? 'translateX(-100%)' : null
  const ticks = [{ x: at(today), text: t('common.today'), today: true }]
  for (const b of [...bars].reverse()) { const x = at(b.from); if (b.from > lo && ticks.every((k) => Math.abs(k.x - x) > 9)) ticks.push({ x, text: day(b.start ?? b.day) }) }
  const flag = bars.filter((b) => b.lot != null).at(-1)
  return h('div', { class: 'when' }, now, h('div', { class: 'line', role: 'img', 'aria-label': words },
    bars.map((b, i) => at(b.to ?? hi) - at(b.from) > 0 && h('span', { class: `bar ${b.phase === 'done' ? 'done' : b.phase === 'soon' ? 'soon' : b.is_now ? 'now' : 'still'}`, title: t(`item.phase_${b.phase}`, { rev: revText(b.rev) }), style: `left:${at(b.from)}%;width:${at(b.to ?? hi) - at(b.from)}%;top:${(bars.length - i) % 2 ? 28 : 14}px` }, revText(b.rev))),
    flag && h('span', { class: 'flag', style: at(flag.from) > 78 ? 'right:0' : `left:${at(flag.from)}%` }, t('home.from', { from: lotName(flag.lot), rev: revText(flag.rev) })),
    h('span', { class: 'today', style: `left:${at(today)}%` }),
    ticks.map((k) => h('span', { class: 'tick' + (k.today ? ' red-text' : ''), style: `left:${k.x}%${side(k.x) ? `;transform:${side(k.x)}` : ''}` }, k.text))),
    h('span', { class: 'when-words dim small' }, words))
}

// ---------- the three cards ----------
const kv = (...pairs) => h('div', { class: 'kv' }, pairs.filter(Boolean).map(([k, v]) => [h('span', {}, k), v instanceof Node ? v : h('span', {}, v)]))
const mark = (key, extra = {}) => h('input', { type: 'text', value: IT.draft[key], 'aria-label': t(`field.${key}`), id: `edit-${key}`, ...extra, oninput: (e) => { IT.draft[key] = e.target.value; e.target.classList.toggle('bad', !!extra.wrong?.(e.target.value)); drawBar() }, wrong: null })
const cards = (item) => h('div', { class: 'cards' }, overviewCard(item), detailCard(item), effectCard(item))
function overviewCard(item) {
  const E = IT.draft
  const frozen = item.old || E || item.can.edit
  const picture = thumb(item, true)
  return h('div', { class: 'panel' }, h('h3', {}, t('item.overview')), h('div', { class: 'over' },
    item.kind !== 'doc' && (frozen ? picture : h('button', { type: 'button', class: 'photo-button', id: 'item-photo', 'aria-label': t(item.photo ? 'item.photo_change' : 'item.photo_add'), title: t(item.photo ? 'item.photo_change' : 'item.photo_add'), onclick: (e) => photoMenu(e.currentTarget, item) }, picture)),
    kv([t('field.number'), h('b', { class: 'num' }, item.number)], [t('field.ext'), E ? mark('ext', { maxlength: 25 }) : item.ext || '-'], [t('field.rev'), versionOf(item)], [t('field.status'), h('span', {}, status(item.status))])))
}
function detailCard(item) {
  const E = IT.draft
  const labels = item.labels.length ? h('span', { class: 'pills' }, item.labels.map((x) => h('span', { class: 'pill' }, x))) : '-'
  return h('div', { class: 'panel' }, h('h3', {}, t('item.detail')), E ? kv(
    [t('field.descr'), h('textarea', { rows: 2, id: 'edit-descr', 'aria-label': t('field.descr'), oninput: (e) => { E.descr = e.target.value; drawBar() } }, E.descr)],
    [t('field.unit'), h('span', { class: 'pair' }, pick(t('field.unit'), E.unit, UNITS.map((u) => [u, t(`unit.${u}`)]), (v) => { E.unit = v; drawBar() }, { id: 'edit-unit' }), h('span', { class: 'dim' }, t('field.weight')), mark('weight', { inputmode: 'decimal', wrong: (v) => v.trim() && !goodAmount(v) }), h('span', { class: 'dim' }, 'kg'))],
    [t('field.labels'), mark('labels', { placeholder: t('items.labels_hint') })]) : kv(
    [t('field.descr'), h('span', { class: 'lines', title: item.descr }, item.descr || '-')],
    [t('field.category'), t(`category.${item.category}`)],
    [t('field.unit'), `${t(`unit.${item.unit}`)}${item.weight != null ? ` · ${amount(item.weight)} kg` : ''}`],
    [t('field.labels'), labels],
    [t('field.created'), `${day(dayOf(item.created))} · ${t('item.edited', { day: when(item.updated) })}`]))
}
function effectCard(item) {
  const u = [...item.when.uses].sort((a, b) => a.rel - b.rel).at(-1)
  const can = u && !item.old && !IT.draft
  return h('div', { class: 'panel' }, h('h3', {}, u ? t('item.effect_of', { rev: revText(u.rev) }) : t('item.effect'), h('span', { class: 'gap' }), can && btn(t('common.edit'), () => effectWindow(item, u), { cls: 'quiet small', why: item.lock?.state === 'open' ? whyOf(item.can.edit) : null, id: 'effect-edit' })),
    u ? kv([t('field.start'), u.start ? day(u.start) : t('item.on_release', { day: day(u.day) })], [t('field.end'), day(u.end)], [t('field.lot'), u.lot != null ? t('home.start', { day: lotName(u.lot) }) : '-']) : h('p', { class: 'dim' }, t('item.no_release')))
}

function effectWindow(item, u) {
  const F = { dates: !!(u.start || u.end), start: u.start ?? '', end: u.end ?? '', byLot: u.lot != null, lot: u.lot != null ? String(u.lot) : '' }
  const was = JSON.stringify(F)
  const next = Number(S.next_lot.replace(/\D/g, ''))
  const whys = () => [F.dates && (!F.start || !F.end) && t('error.dates_both'), F.dates && F.start && F.end && F.start > F.end && t('error.dates_order'), F.byLot && !(Number(F.lot) >= 1) && t('error.lot_number')].filter(Boolean)
  const save = async (v = item.v) => {
    if (!F.dates && !F.byLot && (u.start || u.end || u.lot != null) && !await confirmAsk(t('item.effect_clear'), t('item.effect_clear_body', { rev: revText(u.rev) }), t('item.effect_clear_yes'), true)) return
    if (await act(() => call('effect.set', { item: item.id, v, start: F.dates ? F.start : null, end: F.dates ? F.end : null, lot: F.byLot ? Number(F.lot) : null }), { again: save, seen: () => box.close() })) { box.close(); say(t('common.saved')) }
  }
  const foot = () => byId('effect-save')?.replaceWith(button())
  const button = () => btn(t('common.save'), () => save(), { cls: 'main', why: whys(), id: 'effect-save' })
  const date = (key) => field(t(`field.${key}`), h('input', { type: 'date', value: F[key], id: `effect-${key}`, 'aria-label': t(`field.${key}`), class: F[key] ? '' : 'bad', oninput: (e) => { F[key] = e.target.value; e.target.classList.toggle('bad', !F[key]); foot() } }))
  const box = dialog((close) => ({
    title: t('item.effect_title', { rev: revText(u.rev) }),
    body: h('div', { class: 'form' }, h('p', { class: 'dim' }, t('item.effect_body')),
      check(t('item.by_date'), F.dates, (on) => { F.dates = on; if (on && !F.start) Object.assign(F, { start: plusDays(S.today, 1), end: plusDays(S.today, 2) }); box.draw() }, { id: 'effect-by-date' }),
      F.dates && h('div', { class: 'two inset' }, date('start'), date('end')),
      F.dates && F.start && F.start < S.today && note('', 'warn', t('check.past')),
      check(t('item.by_lot'), F.byLot, (on) => { F.byLot = on; if (on && !F.lot) F.lot = String(next); box.draw() }, { id: 'effect-by-lot' }),
      F.byLot && h('div', { class: 'inset tools' }, h('span', { class: 'num dim' }, 'LOT-'), h('input', { type: 'text', inputmode: 'numeric', class: 'short', id: 'effect-lot', 'aria-label': t('field.lot'), value: F.lot, oninput: (e) => { F.lot = e.target.value.replace(/\D/g, '').slice(0, 9); if (F.lot !== e.target.value) e.target.value = F.lot; foot() } }), btn(t('item.next_lot', { lot: S.next_lot }), () => { F.lot = String(next); box.draw() }, { cls: 'quiet small' }))),
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.shut()), button()],
  }), { sure: () => JSON.stringify(F) === was || confirmAsk(t('common.throw_title'), t('common.throw_body'), t('common.throw'), true) })
}

// ---------- editing ----------
/** The rows come on their own: the tree on the screen is cut when it is very long, and what is missing in a save is deleted. */
async function edit({ add = false } = {}) {
  const { item } = NOW.data
  let rows = []
  try { if (holds(item)) rows = (await call('bom.tree', { id: item.id, depth: 1 })).rows } catch (e) { return sayError(e) }
  if (IT.id !== item.id || IT.hist || IT.draft || NOW.name !== 'item') return
  IT.draft = { v: item.v, name: item.name, ext: item.ext ?? '', descr: item.descr ?? '', unit: item.unit, weight: item.weight ?? '', labels: item.labels.join(', '),
    bom: rows.filter((r) => r.level === 1).map((r) => ({ uid: String(r.key), key: r.key, item: r.item, qty: r.qty ?? '', seq: r.seq ?? '', refs: r.refs ?? '', note: r.note ?? '', pin: r.pin, rev: r.rev, newer: r.newer })) }
  IT.base = JSON.stringify(IT.draft)
  IT.shown = STEP
  if (add) { IT.tab = 'bom'; openPicker() } else setPane(null)
  if (!add) byId('edit-name')?.focus()
}
const emptyRows = () => IT.draft.bom.filter((r) => !r.qty.trim()).length
function editWhys() {
  const E = IT.draft
  const none = emptyRows()
  return [!E.name.trim() && t('error.name'), E.ext.trim().length > 25 && t('error.ext_long'), E.weight.trim() && !goodAmount(E.weight) && t('error.weight'),
    none && t('bom.qty_empty', { n: none }), E.bom.some((r) => r.qty.trim() && !goodAmount(r.qty)) && t('error.qty')].filter(Boolean)
}
const editBar = () => [svg('pen'), h('span', { class: 'cut' }, t('common.editing')), h('span', { class: 'gap' }), btn(t('common.cancel'), cancelEdit, { id: 'edit-cancel' }), btn(t('common.save'), () => saveEdit(), { cls: 'main', why: editWhys(), id: 'edit-save' })]
function drawBar() {
  byId('edit-bar')?.replaceChildren(...editBar())
  const tab = byId('tab-bom')
  if (tab) tab.replaceChildren(...bomTabText())
}
const bomTabText = () => {
  const bad = IT.draft ? IT.draft.bom.filter((r) => !goodAmount(r.qty)).length : 0
  return ['BOM', bad ? h('span', { class: 'badge', 'aria-label': t('bom.qty_empty', { n: bad }) }, bad) : h('i', {}, comma(IT.draft ? IT.draft.bom.length : NOW.data.item.bom_count))]
}
async function cancelEdit() {
  if (SCREENS.item.dirty() && !await confirmAsk(t('common.throw_title'), t('common.throw_body'), t('common.throw'), true)) return
  IT.draft = null
  setPane(null)
  byId('item-edit')?.focus()
}
async function saveEdit(v) {
  const E = IT.draft
  if (!SCREENS.item.dirty()) return cancelEdit()
  const bom = holds(NOW.data.item) && { bom: E.bom.map(({ key, item, qty, seq, refs, note, pin }) => ({ ...(key != null && { key }), item: item.id, qty: decimal(qty), seq: seq.trim(), refs: refs.trim(), note: note.trim(), pin })) }
  const out = await act(() => call('items.save', { id: IT.id, v: v ?? E.v, name: E.name.trim(), category: NOW.data.item.category, ext: E.ext.trim(), descr: E.descr.trim(), unit: E.unit, weight: E.weight.trim() ? decimal(E.weight) : null, labels: labelsOf(E.labels), ...bom }),
    { again: saveEdit, seen: () => { IT.draft = null; IT.pane = null; refresh() } })
  if (!out) return
  IT.draft = null
  IT.pane = null
  say(t('common.saved'))
}

// ---------- what the buttons do ----------
async function copyItem(item) {
  const out = await act(() => call('items.copy', { id: item.id, suffix: t('item.copy_suffix') }))
  if (out && await go('item', { id: out.id })) say(t('item.copied', { number: out.number }))
}
async function deleteItem(item) {
  if (!await confirmAsk(t('item.delete_title', { name: item.name }), t('item.delete_body'), t('common.delete'), true)) return
  IT.gone = true
  if (!await act(() => call('items.delete', { id: item.id }), { leave: true })) { IT.gone = false; return }
  NOW.past = NOW.past.filter(([name, args]) => name !== 'item' || args.id !== item.id)
  await go('items', {}, { keepPlace: true })
  say(t('common.deleted'))
}
async function openUsed(anchor, item) {
  let rows
  try { rows = (await call('items.used', { id: item.id })).rows } catch (e) { return sayError(e) }
  pop(byId(anchor.id) ?? anchor, (close) => [h('div', { class: 'head' }, h('h2', {}, t('item.used')), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), close)),
    rows.length ? h('div', { class: 'scroll' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('field.number')), h('th', {}, t('field.name')), h('th', { class: 'right' }, t('field.qty')), h('th', {}, t('field.rev')), h('th', {}, t('field.status')))),
      h('tbody', {}, rows.map((r) => h('tr', { 'data-id': r.item.id }, h('td', {}, itemLink(r.item)), h('td', { class: 'wide named' }, r.item.name), h('td', { class: 'right num', title: r.indirect ? t('item.used_all') : null }, amount(r.qty), r.indirect && h('span', { class: 'dim small' }, ` ${t('item.used_sum')}`)), h('td', {}, versionOf(r.item)), h('td', {}, status(r.item.status))))))) : h('p', { class: 'dim pad' }, t('item.used_none'))], { cls: 'sheet-pop' })
}
async function exportOut(what) {
  const out = await act(() => call('export', { what, id: IT.id, ...(IT.hist && { hist: IT.hist }) }))
  if (out) keep(out.files)
}
const exportMenu = (anchor, item) => menu(anchor, [...(holds(item) ? ['tree', 'flat', 'rollup'] : []), 'history'].map((what) => ({ text: t(`item.out_${what}`), icon: what === 'history' ? 'clock' : 'sheet', run: () => exportOut(what) })))
function moreMenu(anchor, item) {
  const no = whyOf(item.can.edit)
  menu(anchor, [
    { text: t('item.label'), icon: 'pin', run: () => labelWindow(item), why: no ?? (item.can.label ? null : t('error.not_design')) },
    { text: t('item.category'), icon: 'item', run: () => categoryWindow(item), why: no ?? (item.can.category ? null : t('error.released')) },
    { text: t('item.revert'), icon: 'clock', run: () => revert(item), danger: true, why: no ?? (item.can.revert ? null : t(item.last ? 'item.revert_same' : 'error.no_release')) },
  ])
}
function labelWindow(item) {
  const F = { rev: '', memo: '' }
  const good = () => GOOD_REV.test(F.rev.trim())
  const button = () => btn(t('common.save'), () => save(), { cls: 'main', why: good() ? null : t('item.label_rule'), id: 'label-save' })
  const save = async (v = item.v) => { if (await act(() => call('items.label', { id: item.id, v, rev: F.rev.trim() === '-' ? '' : F.rev.trim().toUpperCase(), memo: F.memo.trim() }), { again: save, seen: () => box.close() })) { box.close(); say(t('common.saved')) } }
  const box = dialog((close) => ({ title: t('item.label'), body: h('div', { class: 'form' }, h('p', { class: 'dim' }, t('item.label_body')),
    field(t('field.rev'), h('input', { type: 'text', maxlength: 3, class: 'short', value: F.rev, id: 'label-rev', 'aria-label': t('field.rev'), placeholder: 'A', oninput: (e) => { F.rev = e.target.value; byId('label-save').replaceWith(button()) } })), h('p', { class: 'dim small' }, t('item.label_rule')),
    field(t('field.memo'), h('input', { type: 'text', value: F.memo, id: 'label-memo', maxlength: 200, 'aria-label': t('field.memo'), oninput: (e) => { F.memo = e.target.value } }))),
  foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.shut()), button()] }), { sure: () => !F.rev.trim() && !F.memo.trim() || confirmAsk(t('common.throw_title'), t('common.throw_body'), t('common.throw'), true) })
}
function categoryWindow(item) {
  let to = item.category
  const save = async (v = item.v) => { const out = await act(() => call('items.category', { id: item.id, v, category: to }), { again: save, seen: () => box.close() }); if (out) { box.close(); say(t('item.renumbered', { number: out.number })) } }
  const box = dialog((close) => ({ title: t('item.category'), body: h('div', { class: 'form' }, h('div', { class: 'tiles', role: 'group', 'aria-label': t('field.category') }, CATEGORIES.map((c) => h('button', { type: 'button', 'aria-pressed': to === c, onclick: () => { to = c; box.draw() } }, picture(c, 34), h('span', {}, t(`category.${c}`))))), note('', 'warn', t('item.category_body', { number: item.number }))),
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), close), btn(t('item.category_do'), () => save(), { cls: 'main', why: to === item.category ? t('error.nothing') : null, id: 'category-save' })] }))
}
async function revert(item, v = item.v) {
  let look
  try { look = await call('items.revert_look', { id: item.id }) } catch (e) { return sayError(e) }
  const body = [t('item.revert_body', { rev: revText(item.last.rev), what: [...new Set(look.diffs.map((d) => fieldName(d.field)))].join(', ') || '-' }), look.lost.length && t('item.revert_lost', { what: look.lost.join(', ') })].filter(Boolean).join('\n')
  if (!await confirmAsk(t('item.revert_title'), body, t('item.revert'), true)) return
  if (await act(() => call('items.revert', { id: item.id, v }), { again: (v2) => revert(item, v2), seen: () => refresh() })) say(t('item.reverted'))
}
function photoMenu(anchor, item) {
  const save = async (file, v = item.v) => { if (await act(async () => call('items.photo', { id: item.id, v, ...(file && { upload: await upload(file) }) }), { again: (v2) => save(file, v2), seen: () => refresh() })) say(t('common.saved')) }
  const choose = () => { const pickFile = h('input', { type: 'file', hidden: true, accept: 'image/png,image/jpeg,image/webp,image/gif,image/svg+xml', 'aria-label': t('item.photo_add'), onchange: () => { if (pickFile.files[0]) save(pickFile.files[0]); pickFile.remove() } }); document.body.append(pickFile); pickFile.click() }
  if (!item.photo) return choose()
  menu(anchor, [{ text: t('item.photo_change'), icon: 'image', run: choose }, { text: t('item.photo_drop'), icon: 'bin', danger: true, run: () => save(null) }])
}
async function changeMenu(anchor, item) {
  if (item.lock?.state === 'open') return openChange(item.lock.change)
  let drafts = []
  try { drafts = (await call('changes.list', { state: 'draft', limit: 8, offset: 0 })).rows.filter((c) => c.state === 'draft') } catch (e) { return sayError(e) }
  const inside = item.draft?.change ?? item.lock?.change
  menu(byId('item-change') ?? anchor, [{ text: t('item.change_new'), icon: 'plus', run: () => newChange({ items: [item.id] }) },
    ...drafts.map((c) => ({ text: `${c.number} ${c.name}`, icon: 'change', run: () => c.id === inside ? openChange(c.id) : putIn(c.id, item) }))])
}
async function putIn(change, item) {
  const out = await act(async () => {
    const c = await call('changes.get', { id: change })
    const lines = c.lines.filter((l) => l.item.id !== item.id && (!l.auto || l.touched)).map((l) => ({ item: l.item.id, next_status: l.next_status, ...(l.open && l.next_rev != null && { next_rev: l.next_rev }), ...(l.auto && { auto: true }) }))
    return call('changes.save', { id: change, v: c.v, lines: [...lines, { item: item.id, next_status: item.status }] })
  }, { again: () => putIn(change, item) })
  if (out) openChange(change)
}

// ---------- tabs ----------
const tabRow = (item) => {
  const names = { bom: 'BOM', docs: t('item.docs'), lots: t('nav.lots'), suppliers: t('nav.suppliers') }
  const row = tabs(tabsOf(item).map((key) => ({ id: `tab-${key}`, key, text: names[key], n: { bom: item.bom_count, docs: item.doc_count, lots: item.lot_count, suppliers: item.supplier_count }[key] })), IT.tab, (key) => { IT.tab = key; IT.pane = null; refresh() })
  if (holds(item)) row.firstChild.replaceChildren(...bomTabText())
  return row
}
function lotsTab({ item, lots }) {
  if (!lots) return h('div', { class: 'pad' }, spin())
  const why = whyOf(item.can.lot)
  const make = btn(t('item.new_lot'), () => newLot({ item: item.id }), { cls: 'small', icon: 'plus', why, id: 'new-lot' })
  if (!lots.rows.length) return h('div', { class: 'box' }, empty(t('item.lots_none'), t('item.lots_none_body'), !item.old && make))
  return [!item.old && h('div', { class: 'tools' }, h('span', { class: 'gap' }), make), lotTable(lots.rows, { of: item.id })]
}
async function sendMenu(anchor, item) {
  let rows
  try { rows = (await call('suppliers.list')).rows.filter((x) => !x.ended) } catch (e) { return sayError(e) }
  menu(anchor, [...rows.map((x) => ({ text: x.name, icon: 'sup', run: () => sendTo({ supplier: x.id, items: [item.id] }) })), { text: t('item.sup_more'), icon: 'plus', run: () => go('suppliers') }])
}
function supplierTab({ item, board }) {
  if (!board) return h('div', { class: 'pad' }, spin())
  const pairs = (board.rows.find((r) => r.item.id === item.id)?.pairs ?? []).filter((p) => p.state !== 'none')
  const send = btn(t('item.send'), (e) => sendMenu(e.currentTarget, item), { cls: 'small', icon: 'mail', why: item.last ? null : t('error.no_release'), id: 'item-send' })
  if (!pairs.length) return h('div', { class: 'box' }, empty(t('item.sup_none'), t('item.sup_none_body'), !item.old && send))
  return [h('div', { class: 'tools' }, h('span', { class: 'dim small' }, t('item.sup_note')), h('span', { class: 'gap' }), !item.old && send),
    h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, ['item.supplier', 'item.answer', 'item.sent_rev', 'item.sent_day', 'item.reply_day'].map((k) => h('th', {}, t(k))))),
      h('tbody', {}, pairs.map((p) => h('tr', { 'data-id': p.supplier }, h('td', { class: 'wide named' }, link(p.supplier_name, () => go('suppliers', { supplier: p.supplier }))), h('td', {}, pairCell(p, (e) => openPair(p.supplier, p.item.id, e?.currentTarget))), h('td', {}, revision(p.sent_rev)), h('td', { class: 'num' }, day(p.sent_day)), h('td', { class: `num ${p.state === 'late' ? 'red-text' : ''}` }, day(p.reply_due)))))))]
}

// ---------- BOM ----------
/** Every row with its own place in the tree: the same assembly can be there more than once. */
function placed(tree) {
  const over = []
  return tree.map((r) => { over.length = r.level - 1; const path = [...over, r.key].join('/'); over.push(r.key); return { ...r, path, up: over.slice(0, -1).map((_, i) => over.slice(0, i + 1).join('/')) } })
}
const isOpen = (path) => (IT.all ?? NOW.data.tree.length <= 60) !== IT.flip.has(path)
const revCell = (r) => [revision(r.rev), r.newer != null ? h('span', { class: 'pill amber', title: t('bom.pinned') }, svg('lock', 11), t('bom.newer', { rev: revText(r.newer) })) : r.pin != null && h('span', { class: 'pill', title: t('bom.pinned') }, svg('lock', 11), t('bom.pin'))]
/** Long lists grow as the person comes to their end. */
function grower(total) {
  if (IT.shown >= total) return null
  const grow = () => { IT.shown += STEP; redraw() }
  const button = btn(t('common.more'), grow, { cls: 'small' })
  new IntersectionObserver((seen, me) => { if (seen.some((x) => x.isIntersecting)) { me.disconnect(); if (button.isConnected) grow() } }, { rootMargin: '300px' }).observe(button)
  return h('div', { class: 'acts' }, button)
}
function bomTab({ item, tree, more, sum }) {
  if (IT.draft) return bomEdit()
  const no = whyOf(item.can.edit)
  const bring = (cls) => btn(t('bom.import'), () => openSheet({ id: item.id, v: item.v }), { cls, icon: 'up', why: no, id: 'bom-import' })
  if (!tree.length) return h('div', { class: 'box' }, empty(t('bom.none'), t('bom.none_body'), !item.old && [btn(t('common.add'), () => edit({ add: true }), { cls: 'main', icon: 'plus', why: no, id: 'bom-add' }), bring('')]))
  const V = IT.view
  const deep = tree.some((r) => r.has)
  const set = (all) => { IT.all = all; IT.flip.clear(); redraw() }
  return [h('div', { class: 'tools' }, seg(t('bom.view'), V, [['tree', t('bom.tree'), 'tree'], ['grid', t('bom.grid'), 'sheet'], ['sum', t('bom.sum'), 'sum']], (v) => { IT.view = v; IT.shown = STEP; v === 'sum' ? refresh() : redraw() }, { tree: 'bom-tree', grid: 'bom-grid', sum: 'bom-sum' }),
    V === 'tree' && deep && [btn(t('bom.open_all'), () => set(true), { cls: 'quiet small', id: 'bom-open' }), btn(t('bom.close_all'), () => set(false), { cls: 'quiet small', id: 'bom-close' })],
    h('span', { class: 'gap' }), !item.old && bring('small'), btn(t('item.export'), () => exportOut({ tree: 'tree', grid: 'flat', sum: 'rollup' }[V]), { cls: 'small', icon: 'out', id: 'bom-export' })),
  more && V !== 'sum' && note('', 'warn', t('bom.long', { n: tree.length })), V === 'sum' ? sumTable(sum) : treeTable(tree, V === 'grid')]
}
function treeTable(tree, flat) {
  const rows = placed(tree).filter((r) => flat || r.up.every(isOpen))
  const fresh = IT.fresh
  const deep = tree.some((r) => r.has)
  IT.fresh = null
  const fold = (r) => { IT.flip.has(r.path) ? IT.flip.delete(r.path) : IT.flip.add(r.path); IT.fresh = r.path; redraw() }
  const th = (key, cls) => h('th', { class: cls }, t(`field.${key}`))
  return [h('div', { class: 'box scroll', id: 'bom-table' }, h('table', {},
    h('thead', {}, h('tr', {}, flat && th('level', 'right'), th('number'), th('name'), th('qty', 'right'), th('rev'), th('status'), th('refs'), th('seq'), th('note'))),
    h('tbody', {}, rows.slice(0, IT.shown).map((r) => h('tr', { 'data-id': r.path, class: fresh != null && r.up.includes(fresh) ? 'fresh' : null },
      flat && h('td', { class: 'right num dim' }, r.level),
      h('td', {}, h('span', { class: 'level', style: flat ? null : `margin-left:${(r.level - 1) * 22}px` }, !flat && deep && h('span', { class: 'fold' }, r.has && h('button', { type: 'button', class: 'fold-button', 'aria-expanded': isOpen(r.path), 'aria-label': `${r.item.number} ${t(isOpen(r.path) ? 'bom.fold' : 'bom.unfold')}`, onclick: () => fold(r) }, svg(isOpen(r.path) ? 'down' : 'right', 13))), thumb(r.item), itemLink(r.item))),
      h('td', { class: 'wide named', title: r.item.name }, r.item.name), h('td', { class: 'right num' }, amount(r.qty)), h('td', {}, revCell(r)), h('td', {}, status(r.item.status)),
      h('td', { class: 'some', title: r.refs }, r.refs || h('span', { class: 'dim' }, '-')), h('td', { class: 'num' }, r.seq || '-'), h('td', { class: 'dim some', title: r.note }, r.note)))))), grower(rows.length)]
}
function sumTable(rows) {
  if (!rows) return h('div', { class: 'pad' }, spin())
  return [h('div', { class: 'box scroll', id: 'bom-table' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('field.number')), h('th', {}, t('field.name')), h('th', {}, t('field.category')), h('th', {}, t('field.rev')), h('th', { class: 'right' }, t('bom.sum_qty')), h('th', {}, t('field.unit')))),
    h('tbody', {}, rows.slice(0, IT.shown).map((r) => h('tr', { 'data-id': r.item.id }, h('td', {}, h('span', { class: 'level' }, thumb(r.item), itemLink(r.item))), h('td', { class: 'wide named' }, r.item.name), h('td', { class: 'dim' }, t(`category.${r.item.category}`)), h('td', {}, revision(r.rev)),
      h('td', { class: 'right num' }, r.qty == null ? h('span', { class: 'dim' }, t('bom.too_big')) : h('b', {}, amount(r.qty))), h('td', { class: 'dim' }, t(`unit.${r.item.unit}`))))))), grower(rows.length)]
}

// ---------- BOM while editing ----------
function bomEdit() {
  const { bom } = IT.draft
  const cell = (r, key, cls, extra = {}) => h('input', { type: 'text', value: r[key], 'data-col': key, class: cls + (key === 'qty' && !goodAmount(r.qty) ? ' bad' : ''), 'aria-label': `${r.item.number} ${t(`field.${key}`)}`, onkeydown: down, onfocus: (e) => e.target.select(),
    oninput: (e) => { r[key] = e.target.value; if (key === 'qty') e.target.classList.toggle('bad', !goodAmount(r.qty)); drawBar() }, ...extra })
  const waiting = SCREENS.item.dirty()
  const box = h('div', { class: 'box scroll', id: 'bom-table' }, bom.length ? h('table', { class: 'editing' },
    h('thead', {}, h('tr', {}, ['number', 'name', 'qty', 'rev', 'status', 'refs', 'seq', 'note'].map((k) => h('th', { class: k === 'qty' ? 'right' : '' }, t(`field.${k}`))), h('th', {}, h('span', { class: 'sr' }, t('bom.drop'))))),
    h('tbody', {}, bom.slice(0, IT.shown).map((r) => h('tr', { 'data-id': r.uid },
      h('td', {}, h('span', { class: 'level' }, thumb(r.item), h('span', { class: 'num' }, r.item.number))), h('td', { class: 'wide named', title: r.item.name }, r.item.name),
      h('td', { class: 'right' }, cell(r, 'qty', 'qty', { inputmode: 'decimal' })),
      h('td', {}, h('button', { type: 'button', class: 'rev-button', title: t('bom.pin_change'), 'aria-label': `${r.item.number} ${t('bom.pin_change')}`, onclick: (e) => pinMenu(e.currentTarget, r) }, revCell(r), svg('down', 12))),
      h('td', {}, status(r.item.status)), h('td', {}, cell(r, 'refs', 'refs')), h('td', {}, cell(r, 'seq', 'seq')), h('td', {}, cell(r, 'note', 'memo')),
      h('td', {}, icoBtn('x', `${r.item.number} ${t('bom.drop')}`, () => { bom.splice(bom.indexOf(r), 1); redraw() }, { size: 14 })))))) : empty(t('bom.none'), t('bom.none_add'), btn(t('common.add'), openPicker, { cls: 'main', icon: 'plus' })))
  box.addEventListener('dragover', (e) => { if (e.dataTransfer.types.includes('text/x-item')) { e.preventDefault(); box.classList.add('over') } })
  box.addEventListener('dragleave', (e) => { if (!box.contains(e.relatedTarget)) box.classList.remove('over') })
  box.addEventListener('drop', (e) => { const ids = e.dataTransfer.getData('text/x-item'); box.classList.remove('over'); if (ids) { e.preventDefault(); addRows(JSON.parse(ids)) } })
  return [h('div', { class: 'tools' }, btn(t('common.add'), openPicker, { cls: 'main small', icon: 'plus', id: 'bom-add' }),
    btn(t('bom.import'), () => openSheet({ id: IT.id, v: IT.draft.v, onuse: () => { IT.draft = null; IT.pane = null } }), { cls: 'small', icon: 'up', why: waiting ? t('bom.save_first') : null, id: 'bom-import' }), h('span', { class: 'gap' }), h('span', { class: 'dim small keys' }, t('bom.keys'))), box, grower(bom.length)]
}
/** Enter goes to the same column of the next row, with Shift to the one before. Tab is the browser's own. */
function down(e) {
  if (e.key !== 'Enter' || e.isComposing) return
  e.preventDefault()
  const row = e.target.closest('tr')
  const to = e.shiftKey ? row.previousElementSibling : row.nextElementSibling
  to?.querySelector(`[data-col="${e.target.dataset.col}"]`)?.focus()
}
function openPicker() {
  if (IT.pane?.id === 'bom-picker') return byId('bom-picker-find')?.focus()
  const id = IT.id
  setPane(itemPicker({
    id: 'bom-picker', title: t('bom.pick'), add: t('common.add'), onadd: addRows, keep: (r) => r.kind !== 'doc', closed: () => setPane(null),
    async no(rows) {
      const { no } = await call('bom.can_add', { id, items: rows.map((r) => r.id) })
      return Object.fromEntries(rows.flatMap((r) => no[r.id] ? [[r.id, t(`bom.no_${no[r.id]}`)]] : r.status === 'old' ? [[r.id, t('bom.no_old')]] : []))
    },
    onnew: (name) => newItem({ name, done: async (made) => { await addRows([made]); IT.pane?.reread() } }), newText: (name) => t('bom.make', { name }),
  }))
  byId('bom-picker-find')?.focus()
}
let made = 0
async function addRows(ids) {
  let items
  try { items = await Promise.all(ids.map((id) => call('items.get', { id }))) } catch (e) { return sayError(e) }
  const E = IT.draft
  if (!E) return
  let seq = Math.max(0, ...E.bom.map((r) => parseInt(r.seq, 10) || 0))
  const first = `n${made + 1}`
  for (const item of items) E.bom.push({ uid: `n${++made}`, item, qty: '', seq: String(++seq), refs: '', note: '', pin: null, rev: item.rev, newer: null })
  IT.shown = Math.max(IT.shown, E.bom.length)
  if (innerWidth <= 800) IT.pane = null
  redraw()
  drawBar()
  const qty = document.querySelector(`#bom-table tr[data-id="${first}"] .qty`)
  qty?.focus({ preventScroll: true })
  qty?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}
/** Follow the newest version, or stay at one that is final. set(pin, rev, newer) */
async function versionMenu(anchor, id, pin, set) {
  let item
  try { item = await call('items.get', { id }) } catch (e) { return sayError(e) }
  const uses = [...item.when.uses].sort((a, b) => b.rel - a.rel)
  const last = uses[0]
  menu(anchor, [{ text: t('bom.follow', { rev: revText(item.rev) }), icon: pin == null ? 'ok' : 'arrow', run: () => set(null, item.rev, null) },
    ...uses.map((u) => ({ text: t('bom.stay', { rev: revText(u.rev), day: day(u.day) }), icon: pin === u.rel ? 'ok' : 'lock', run: () => set(u.rel, u.rev, u.rel === last.rel ? null : last.rev) }))])
}
const pinMenu = (anchor, r) => versionMenu(anchor, r.item.id, r.pin, (pin, rev, newer) => { Object.assign(r, { pin, rev, newer }); redraw() })

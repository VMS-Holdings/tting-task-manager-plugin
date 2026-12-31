// Lots: the list, one lot, and the window that makes a lot with the versions it will use.
const LOT_LIST = { q: '', state: '', old: false }
let lotGrouped = true
const LOT_COLOR = { wait: '', run: 'blue', done: '' }
const listLots = later(() => refresh(), 200)
const lotState = (s) => h('span', { class: `pill ${LOT_COLOR[s]}` }, t(`lotstate.${s}`))
const lotLabels = (list) => list.map((x) => h('span', { class: 'pill' }, x))
const splitLabels = (text) => [...new Set(text.split(/[,，、]/).map((x) => x.trim()).filter(Boolean))]
const isDay = (x) => /^\d{4}-\d\d-\d\d$/.test(x ?? '')
/** Why a lot needs a look, in a few words. */
function lotWarn(w, wide = false) {
  if (!w) return null
  const text = w.item && !wide ? t('lot.warn_child', { name: w.item.name, rev: revText(w.rev) }) : t(`lot.warn_${w.why === 'due' || w.why === 'old' ? w.why : 'use'}`, { rev: revText(w.rev) })
  return h('span', { class: `pill fill ${w.level}`, title: w.from ? t('lot.warn_from', { from: isDay(w.from) ? day(w.from) : w.from, rev: revText(w.rev) }) : null }, svg('warn', 12), text)
}
/** `of`: the item whose lots these are. Then it says which version of that item each lot uses, grouped by version. */
function lotTable(rows, { of } = {}) {
  const open = (r) => go('lot', { id: r.id })
  const heads = [t('change.number'), t(of ? 'lot.main' : 'field.number'), t('field.name'), t('field.rev'), t('field.run'), t('field.due'), t('field.status'), t('field.labels'), '']
  const revOf = (r) => of ? r.made ?? r.rev : r.rev
  const row = (r) => h('tr', { class: 'go', 'data-id': r.id, onclick: () => open(r) },
    h('td', {}, link(r.number, () => open(r), { 'aria-label': `${r.number} ${r.item.name}` })), h('td', {}, itemLink(r.item)), h('td', { class: 'wide', title: r.item.name }, r.item.name, ' ', example(r.sample), of && r.role === 'child' && h('span', { class: 'pill' }, t('lot.as_child'))),
    h('td', {}, revision(revOf(r))), h('td', { class: 'right num' }, comma(r.qty)), h('td', { class: 'num' }, day(r.due)), h('td', {}, lotState(r.state)), h('td', {}, h('span', { class: 'labels' }, lotLabels(r.labels))), h('td', { class: 'right' }, lotWarn(r.warn)))
  const groups = of && lotGrouped ? [...new Set(rows.map(revOf))].map((rev) => [rev, rows.filter((r) => revOf(r) === rev)]) : [[null, rows]]
  const table = h('div', { class: 'box scroll' }, h('table', { class: 'lots' }, h('thead', {}, h('tr', {}, heads.map((x, n) => h('th', { class: n === 4 ? 'right' : null }, x)))),
    h('tbody', {}, groups.flatMap(([rev, list]) => [rev != null && h('tr', { class: 'group-row' }, h('th', { colspan: 9, scope: 'rowgroup' }, t('lot.group', { rev: revText(rev) }), h('span', { class: 'dim' }, t('lot.sum', { n: list.length, qty: comma(list.reduce((a, r) => a + r.qty, 0)) })))), ...list.map(row)]))))
  return of ? h('div', {}, h('div', { class: 'tools' }, check(t('lot.by_version'), lotGrouped, (on) => { lotGrouped = on; redraw() }), h('span', { class: 'gap' }), h('span', { class: 'dim small' }, t('common.count', { n: rows.length }))), table) : table
}

screen('lots', {
  load: () => call('lots.list', { q: LOT_LIST.q, ...(LOT_LIST.state && { state: LOT_LIST.state }), old: LOT_LIST.old, limit: 300, offset: 0 }),
  draw({ total, qty, rows }) {
    const some = LOT_LIST.q || LOT_LIST.state || LOT_LIST.old
    const add = btn(t('lot.new'), () => newLot(), { cls: 'main', icon: 'plus', id: 'new-lot' })
    if (!S.counts.lots && !some) return put('main', h('div', { class: 'page' }, h('div', { class: 'head' }, h('h1', {}, t('nav.lots'))), empty(t('lot.empty'), t('lot.empty_body'), add)))
    put('main', h('div', { class: 'page' },
      h('div', { class: 'head wraps' }, h('h1', {}, t('nav.lots')), h('span', { class: 'dim num' }, t('lot.sum', { n: total, qty: comma(qty) })), h('span', { class: 'gap' }), add),
      h('div', { class: 'tools' }, searchBox(t('lot.find'), LOT_LIST.q, (q) => { LOT_LIST.q = q; listLots() }, { id: 'lot-find' }),
        pick(t('change.all_states'), LOT_LIST.state, [['', t('change.all_states')], ...['wait', 'run', 'done'].map((s) => [s, t(`lotstate.${s}`)])], (v) => { LOT_LIST.state = v; refresh() }),
        check(t('lot.only_old'), LOT_LIST.old, (on) => { LOT_LIST.old = on; refresh() }, { id: 'lot-old' })),
      rows.length ? lotTable(rows) : empty(t('common.search_none'), null, btn(t('common.clear_filters'), () => { Object.assign(LOT_LIST, { q: '', state: '', old: false }); byId('lot-find').value = ''; refresh() }))))
  },
})

// ---------- one lot ----------
const lotArgs = (d, x = {}) => ({ id: d.id, v: d.v, due: d.due, labels: d.labels, note: d.note, state: d.state, ...x })
/** `x`: only what the person changed. When someone else was first, the rest is taken from what they saved. */
async function saveLot(d, x, close = () => {}) {
  const again = async (v) => { try { saveLot({ ...await call('lots.get', { id: d.id }), v }, x, close) } catch (e) { sayError(e) } }
  if (await act(() => call('lots.save', lotArgs(d, x)), { again, seen: () => { close(); refresh() } })) { close(); say(t('common.saved')) }
}
screen('lot', {
  nav: 'lots',
  load: ({ id }) => call('lots.get', { id }),
  draw(d) {
    const again = () => newLot({ item: d.item.id, qty: d.qty, due: d.due, labels: d.labels, note: d.note })
    const w = d.warn
    put('main', h('div', { class: 'page' },
      h('div', { class: 'head wraps' }, icoBtn('left', t('lot.to_list'), () => go('lots')), h('h1', { class: 'num' }, d.number), lotState(d.state), example(d.sample), h('span', { class: 'gap' }),
        btn(t('common.delete'), () => deleteLot(d), { cls: 'danger', icon: 'bin', id: 'lot-delete' }), btn(t('common.edit'), () => editLot(d), { icon: 'pen', id: 'lot-edit' })),
      w && h('div', { class: `note ${w.level === 'red' ? 'red' : ''}` }, svg('warn'), h('span', {}, t(w.item ? 'lot.note_child' : w.why === 'old' ? 'lot.note_old' : w.why === 'due' ? 'lot.note_due' : 'lot.note_use', { name: w.item?.name ?? d.item.name, made: revText(d.rev), rev: revText(w.rev), from: isDay(w.from) ? day(w.from) : w.from ?? '' })), h('span', { class: 'gap' }), btn(t('lot.again'), again, { cls: 'small', id: 'lot-again' })),
      h('div', { class: 'cards lot-cards' },
        h('div', { class: 'panel' }, h('h3', {}, t('lot.overview')), h('div', { class: 'lot-item' }, thumb(d.item, true), h('div', { class: 'kv' }, h('span', {}, t('lot.main')), h('span', {}, itemLink(d.item), ' ', d.item.name), h('span', {}, t('field.rev')), h('span', {}, revision(d.rev), status(d.status)), h('span', {}, t('field.run')), h('b', { class: 'num' }, comma(d.qty)), h('span', {}, t('field.due')), h('span', { class: `num${d.state !== 'done' && d.due < S.today ? ' red-text' : ''}` }, day(d.due), d.state !== 'done' && d.due < S.today ? ` · ${t('lot.past')}` : '')))),
        h('div', { class: 'panel' }, h('h3', {}, t('lot.progress')), h('div', { class: 'lot-state' }, seg(t('field.status'), d.state, ['wait', 'run', 'done'].map((s) => [s, t(`lotstate.${s}`)]), (state) => saveLot(d, { state }))), h('div', { class: 'kv' }, h('span', {}, t('field.labels')), h('span', { class: 'labels' }, d.labels.length ? lotLabels(d.labels) : '-'), h('span', {}, t('field.memo')), h('span', { class: 'said-text' }, d.note || '-'))),
        h('div', { class: 'panel' }, h('h3', {}, t('lot.record')), h('div', { class: 'kv num' }, h('span', {}, t('field.created')), h('span', {}, when(d.created)), h('span', {}, t('field.updated')), h('span', {}, when(d.updated)), h('span', {}, t('change.who')), h('span', {}, who(d.by))))),
      h('div', { class: 'head sub' }, h('h2', {}, t('lot.children')), h('span', { class: 'dim small' }, t('lot.children_hint'))),
      d.rows.length ? h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, [t('field.number'), t('field.name'), t('field.rev'), t('lot.per'), t('lot.make_qty'), t('lot.now_rev'), ''].map((x, n) => h('th', { class: n === 3 || n === 4 ? 'right' : null }, x)))),
        h('tbody', {}, d.rows.map((r) => h('tr', { 'data-id': `${r.item.id}:${r.rev}` }, h('td', {}, itemLink(r.item)), h('td', { class: 'wide', title: r.item.name }, r.item.name), h('td', {}, revision(r.rev)), h('td', { class: 'right num dim' }, `${amount(r.per)} ${t(`unit.${r.item.unit}`)}`),
          h('td', { class: 'right num' }, r.manual && h('span', { class: 'pill' }, t('lot.manual')), ' ', amount(r.qty)), h('td', { class: 'num' }, revText(r.now_rev)), h('td', { class: 'right' }, lotWarn(r.warn, true))))))) : h('div', { class: 'box' }, h('p', { class: 'dim pad center' }, t('lot.no_children')))))
  },
})
async function deleteLot(d) {
  if (!await confirmAsk(t('lot.delete_title', { number: d.number }), t('lot.delete_body'), t('common.delete'), true)) return
  if (await act(async () => { const r = await call('lots.delete', { id: d.id }); Object.assign(NOW, { name: 'lots', args: {}, data: null, ready: false }); return r })) { say(t('common.deleted')); show(true) }
}
function editLot(d) {
  const F = { due: d.due, labels: d.labels.join(', '), note: d.note, state: d.state, qty: String(d.qty) }
  const start = JSON.stringify(F)
  const w = dialog((close) => ({
    title: t('lot.edit_title', { number: d.number }),
    body: h('div', { class: 'form two' }, label(t('field.due'), h('input', { type: 'date', value: F.due, onchange: (e) => { F.due = e.target.value; drawSoon(w.draw) } })),
      label(t('field.run'), h('input', { type: 'text', inputmode: 'numeric', value: F.qty, class: goodRun(whole(F.qty)) ? null : 'bad', disabled: d.state !== 'wait', title: d.state !== 'wait' ? t('error.lot_started') : null, oninput: (e) => { F.qty = e.target.value }, onchange: () => drawSoon(w.draw) })),
      h('div', { class: 'all' }, h('span', { class: 'dim small' }, t('field.status')), h('div', {}, seg(t('field.status'), F.state, ['wait', 'run', 'done'].map((s) => [s, t(`lotstate.${s}`)]), (s) => { F.state = s; w.draw() }))),
      label(t('lot.labels_hint'), h('input', { type: 'text', value: F.labels, oninput: (e) => { F.labels = e.target.value } }), { class: 'all' }), label(t('field.memo'), h('textarea', { rows: 3, maxlength: 500, value: F.note, oninput: (e) => { F.note = e.target.value } }), { class: 'all' }),
      h('p', { class: 'dim small all' }, t('lot.rev_fixed'))),
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => w.shut()), btn(t('common.save'), () => {
      if (d.state === 'wait' && !goodRun(whole(F.qty))) return say(t('error.run'), { error: true })
      const was = JSON.parse(start)
      const x = { due: F.due, labels: splitLabels(F.labels), note: F.note, state: F.state, ...(d.state === 'wait' && { qty: whole(F.qty) }) }
      for (const key of Object.keys(x)) if (F[key] === was[key]) delete x[key]
      saveLot(d, x, close)
    }, { cls: 'main', id: 'lot-save', why: [!F.due && t('lot.due_first'), d.state === 'wait' && !goodRun(whole(F.qty)) && t('error.run')] })],
  }), { sure: () => JSON.stringify(F) === start || throwAway() })
}
const goodRun = (n) => Number.isInteger(n) && n >= 1 && n <= 9999999
/** Pieces are whole: `1.5` is not a number of them. */
const whole = (text) => { const d = decimal(text); return d && /^\d+$/.test(d) ? Number(d) : NaN }

// ---------- a new lot ----------
/** One part can be in a lot twice, in two versions. */
const rowKey = (r) => `${r.item.id}:${r.rel ?? ''}`
/** `item`: the id of what is made. The rest fills the window again from an older lot. */
async function newLot({ item, qty = 1, due = '', labels = [], note: memo = '' } = {}) {
  const F = { item: null, rel: null, qty: String(qty), due, labels: labels.join(', '), note: memo, children: true, set: {}, typed: {}, off: new Set(), plan: null, q: '', hits: null, n: 0, stale: true, error: null, found: 0 }
  let touched = false
  if (item != null) try { F.item = await call('items.get', { id: item }) } catch (e) { return sayError(e) }
  const run = () => whole(F.qty)
  // A lot is made with what the last answer showed, so an answer to an older question does not count and nothing is made meanwhile.
  const change = () => { touched = true; F.n++; Object.assign(F, { stale: true, error: null }) }
  const badRows = () => F.children && (F.plan?.rows ?? []).some((r) => !r.none && !F.off.has(rowKey(r)) && F.typed[rowKey(r)] != null)
  const whyNot = () => [!F.item && t('lot.item_first'), !goodRun(run()) && t('lot.qty_first'), !F.due && t('lot.due_first'), F.item?.last?.status === 'old' && t('error.lot_old'), badRows() && t('lot.qty_bad'), F.error].filter(Boolean)
  const w = dialog((close) => lotWindow(close), { cls: 'wide', sure: () => !touched || throwAway() })
  const plan = async () => {
    if (!F.item || !goodRun(run())) return
    const n = ++F.n
    Object.assign(F, { stale: true, error: null })
    try {
      const out = await call('lots.plan', { item: F.item.id, ...(F.rel != null && { rel: F.rel }), qty: run(), children: F.children, set: F.set })
      if (n !== F.n || !w.box.isConnected) return
      Object.assign(F, { plan: out, stale: false }); w.draw()
    } catch (e) { if (n === F.n) { F.error = problem(e); sayError(e); w.draw() } }
  }
  const replanLot = later(plan, 200)
  const find = later(async () => {
    const n = ++F.found
    try { const { rows } = await call('items.list', { q: F.q, sort: 'number', desc: true, limit: 100 }); if (n === F.found && w.box.isConnected) { F.hits = rows.filter((r) => r.kind !== 'doc').slice(0, 8); w.draw() } } catch (e) { sayError(e) }
  })
  const choose = (b) => { Object.assign(F, { item: b, rel: null, set: {}, typed: {}, plan: null, hits: null }); F.off.clear(); change(); w.draw(); plan(); w.box.querySelector('#lot-qty')?.focus() }
  const setRun = (text) => { F.qty = text; change() }
  function lotWindow(close) {
    const p = F.plan
    const hint = p?.hint && t(p.hint.key, { ...p.hint.vars, ...(isDay(p.hint.vars?.day) && { day: day(p.hint.vars.day) }) })
    const rows = F.children ? p?.rows ?? [] : []
    return {
      title: p ? t('lot.new_title', { number: p.number }) : t('lot.new'),
      body: [
        h('div', { class: 'lot-form' },
          h('div', { class: 'span2 lot-field' }, h('span', { class: 'dim small' }, t('lot.main')), F.item ? h('div', { class: 'chosen' }, thumb(F.item), h('span', { class: 'num dim' }, F.item.number), h('b', { class: 'cut' }, F.item.name), h('span', { class: 'gap' }), icoBtn('x', t('lot.other_item'), () => { Object.assign(F, { item: null, plan: null, q: '' }); change(); find(); w.draw() }, { size: 14 }))
            : h('div', { class: 'find' }, svg('find', 15), h('input', { type: 'search', id: 'lot-item', 'data-first': true, placeholder: t('lot.item_find'), 'aria-label': t('lot.item_find'), value: F.q, oninput: (e) => { F.q = e.target.value; find() } }))),
          label(t('field.rev'), pick(t('field.rev'), p?.rel, (p?.choices ?? []).map((c) => [c.rel, `${revText(c.rev)} · ${t(`status.${c.status}`)}`]), (v) => { F.rel = Number(v); change(); plan(); w.draw() }, { id: 'lot-rev', disabled: !p })),
          h('div', { class: 'lot-field' }, h('span', { class: 'dim small' }, t('field.run')), h('span', { class: 'stepper' }, icoBtn('minus', t('lot.less'), () => { setRun(String(Math.max(1, (run() || 1) - 1))); w.draw(); replanLot() }, { size: 14 }),
            h('input', { type: 'text', inputmode: 'numeric', id: 'lot-qty', class: goodRun(run()) ? null : 'bad', 'aria-label': t('field.run'), value: F.qty, oninput: (e) => { const was = goodRun(run()); setRun(e.target.value); replanLot(); if (was !== goodRun(run()) && !e.isComposing) w.draw() }, onchange: () => drawSoon(w.draw) }), icoBtn('plus', t('lot.more'), () => { setRun(String((run() || 0) + 1)); w.draw(); replanLot() }, { size: 14 }))),
          label(t('field.due'), h('input', { type: 'date', id: 'lot-due', value: F.due, onchange: (e) => { F.due = e.target.value; touched = true; drawSoon(w.draw) } })),
          label(t('lot.labels_hint'), h('input', { type: 'text', value: F.labels, oninput: (e) => { F.labels = e.target.value; touched = true } }), { class: 'span2' }), label(t('field.memo'), h('input', { type: 'text', maxlength: 500, value: F.note, oninput: (e) => { F.note = e.target.value; touched = true } }), { class: 'span3' })),
        !F.item && F.hits && h('div', { class: 'box hits' }, F.hits.length ? F.hits.map((r) => h('button', { type: 'button', class: `pick${r.last ? '' : ' off'}`, 'aria-disabled': r.last ? null : 'true', 'data-id': r.id, onclick: () => r.last ? choose(r) : say(t('error.no_release')) }, thumb(r), h('span', { class: 'num dim' }, r.number), h('span', { class: 'cut' }, r.name), r.last ? revision(r.last.rev) : h('span', { class: 'dim small' }, t('lot.no_release')))) : h('p', { class: 'dim pad center' }, t('common.search_none'))),
        F.due && F.due < S.today && note('', 'warn', h('span', {}, t('lot.due_past'))),
        hint && note('teal', 'clock', h('span', {}, hint)), p?.changed && p.hint?.key !== 'lot_hint.changed' && note('', 'warn', h('span', {}, t('lot_hint.changed', { rev: revText(p.rev) }))),
        F.item && F.item.kind !== 'part' && [h('div', { class: 'tools' }, check(t('lot.with_children'), F.children, (on) => { F.children = on; change(); w.draw(); plan() }, { id: 'lot-children' }), h('span', { class: 'gap' }), F.stale && !F.error && goodRun(run()) && spin(), rows.length > 0 && h('span', { class: 'dim small' }, t('common.count', { n: rows.length }))), F.children && rows.length > 0 && childTable(rows)],
      ],
      foot: [h('span', { class: 'dim small' }, t('lot.freeze')), h('span', { class: 'gap' }), btn(t('common.cancel'), () => w.shut()), btn(t('lot.make'), async () => {
        // A press can come right after typing, before the window was drawn again.
        if (F.stale && !whyNot().length) await plan()
        if (whyNot().length || F.stale) return say(whyNot().join('; ') || t('common.working'))
        const out = await act(() => call('lots.make', { item: F.item.id, rel: F.plan.rel, qty: run(), due: F.due, labels: splitLabels(F.labels), note: F.note, children: F.children, set: F.set, off: [...F.off] }))
        if (!out) return
        close(); say(t('lot.made', { number: out.number ?? F.plan.number })); go('lot', { id: out.id })
      }, { cls: 'main', id: 'lot-make', why: whyNot() })],
    }
  }
  const childTable = (rows) => h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'slim', 'aria-label': t('lot.with_it') }), [t('field.number'), t('field.name'), t('field.rev'), t('lot.per'), t('lot.make_qty')].map((x, n) => h('th', { class: n > 2 ? 'right' : null }, x)))),
    h('tbody', {}, rows.map((r) => {
      const id = rowKey(r), off = r.none || F.off.has(id)
      return h('tr', { 'data-id': id, class: off ? 'faded' : null }, h('td', { class: 'slim' }, h('input', { type: 'checkbox', checked: !off, disabled: r.none, 'aria-label': `${r.item.number} ${r.item.name} ${revText(r.rev)}`, onchange: (e) => { e.target.checked ? F.off.delete(id) : F.off.add(id); touched = true; w.draw() } })),
        h('td', { class: 'num' }, r.item.number), h('td', { class: 'wide', title: r.item.name }, r.item.name), h('td', {}, r.none ? h('span', { class: 'pill' }, t('lot.no_release')) : revision(r.rev)), h('td', { class: 'right num dim' }, `${amount(r.per)} ${t(`unit.${r.item.unit}`)}`),
        h('td', { class: 'right' }, (r.manual || F.typed[id] != null) && !off && icoBtn('swap', t('lot.auto_again'), () => { delete F.set[id]; delete F.typed[id]; change(); w.draw(); plan() }, { size: 14 }), r.manual && !off && h('span', { class: 'pill' }, t('lot.manual')), ' ',
          h('input', { type: 'text', inputmode: 'decimal', class: `qty-field${F.typed[id] != null && !off ? ' bad' : ''}`, disabled: off, 'aria-label': `${t('lot.make_qty')}: ${r.item.name} ${revText(r.rev)}`, value: off ? '0' : F.typed[id] ?? F.set[id] ?? r.qty ?? '', onchange: (e) => {
            const qty = decimal(e.target.value)
            change()
            if (qty && /^\d{1,13}(\.\d{1,4})?$/.test(qty)) { F.set[id] = qty; delete F.typed[id] } else { F.typed[id] = e.target.value; say(t('lot.qty_bad'), { error: true }) }
            drawSoon(w.draw); plan()
          } })))
    }))))
  if (F.item) plan(); else find()
}

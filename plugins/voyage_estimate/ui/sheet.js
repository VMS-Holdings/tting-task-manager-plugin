// One option of an estimate, or the terms of a voyage: the ship, the cargo, the route, the costs and what is earned.
const SH = { doc: null, turn: -1, seq: 0, ship: null, note: null, more: false, naming: false, cards: new Set(), last: new Map() }
const NARROW = matchMedia('(max-width: 600px)')
NARROW.addEventListener('change', () => { if (S.data) redraw() })

// A cell saves when the person presses something else, and drawing the answer may replace what is being pressed: press what stands there now.
let pressed = null
const words = (el) => el.getAttribute('aria-label') ?? el.textContent
addEventListener('pointerdown', (e) => { const el = e.target.closest?.('button, input[type="checkbox"], input[type="radio"]'); pressed = el && { el, find: again(el), said: words(el) } }, true)
addEventListener('pointerup', (e) => {
  const p = pressed
  pressed = null
  if (!p || p.el.isConnected) return
  const now = p.find(), r = now?.getBoundingClientRect()
  if (now && words(now) === p.said && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom) now.click()
}, true)

// Letting go of the mouse drops the selection that entering a cell made, and typing would then add to the old number.
let entered = null
addEventListener('mousedown', (e) => { entered = e.target.matches?.('.cell > .in:not(select)') && e.target !== document.activeElement ? e.target : null }, true)
addEventListener('click', (e) => { if (e.target === entered && entered.type === 'text') setTimeout((f) => { if (f === document.activeElement && f.selectionStart === f.selectionEnd) f.select() }, 0, entered) })
// What a menu opens gives the focus back to the button of the menu, not to an item that is gone.
addEventListener('click', (e) => { if (e.target.closest?.('.menu button')) document.querySelector('[aria-haspopup][aria-expanded="true"]')?.focus() }, true)

// ---------- parts of the sheet ----------
/** A small window that asks for one text. */
function askText({ title, label, value = '', most = 80, ph = '', ok = t('act.save'), empty = false, note = null, list = null, save }) {
  const field = h('input', { class: 'field broad', value, maxlength: most, placeholder: ph, 'aria-label': label, autocomplete: 'off', spellcheck: 'false' })
  const send = () => run(async () => {
    const text = field.value.trim()
    if (!text && !empty) { say(t('bad.name'), { error: true }); return field.focus() }
    await save(text)
    if (W.open === me) me.close(true)
  })
  field.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); send() } })
  list?.(field, () => {})
  const me = win({ title, w: 420, h: note ? 260 : 200, cls: 'fits', body: [h('label', { class: 'stack' }, h('span', { class: 'dim' }, label), field), note], dirty: () => field.value !== value, foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), btn(ok, send, 'main', { id: 'win-apply' })] })
  field.select()
  return me
}
/** As many decimals as the value needs, between `least` and four. */
const decimals = (x, least = 0) => { for (let d = least; d < 4; d++) if (Math.abs(x * 10 ** d - Math.round(x * 10 ** d)) < 1e-7) return d; return 4 }
/** The column takes the width of what is written: the field itself has none. */
function sized(box) {
  const f = box.querySelector?.('.in')
  if (!f) return box
  box.classList.add('sized')
  const fit = () => { box.dataset.w = f.tagName === 'SELECT' ? f.selectedOptions[0]?.textContent ?? '' : f.value || f.placeholder }
  fit()
  f.addEventListener('input', fit)
  return box
}
/** A cell of the sheet. A choice that cannot be changed shows its words, not its value. */
function k(o) {
  const ro = o.ro ?? S.data.readonly
  return sized(cell({ save: setCell, ...o, ro, ...(ro && o.kind === 'select' ? { kind: 'text', value: o.options.find(([v]) => v === o.value)?.[1] ?? '' } : {}) }))
}
/** A date and time that reads short and opens as a field when it is entered. It is saved when the person leaves it, not at every part of it. */
function whenCell({ ph = '', year, ...o }) {
  const box = cell({ save: setCell, ro: S.data.readonly, ...o, kind: 'time' })
  const f = box.querySelector?.('input')
  if (!f) return h('span', { class: 'calc r num' }, stamp(o.value, o.tz, year))
  box.classList.add('when')
  box.prepend(h('span', { class: `shown${o.value == null ? ' dim' : ''}`, 'aria-hidden': 'true' }, o.value == null ? ph : stamp(o.value, o.tz, year)))
  let written = false
  box.addEventListener('change', (e) => { if (e.isTrusted) { e.stopPropagation(); written = true } }, true)
  f.addEventListener('blur', () => { if (written) { written = false; f.dispatchEvent(new Event('change')) } })
  return box
}
const currencies = (body) => [null, ...Object.keys(body.rates ?? {})]
/** An amount with its currency. The currency is offered when the option has more than one. */
function money({ path, value, save = setCell, body = S.data.body, ro = S.data.readonly, ph = '0', ...o }) {
  const cur = value?.cur ?? null, clash = CLASH.get(path)
  if (clash && [clash.now, clash.mine].some((x) => x && typeof x === 'object')) CLASH.set(path, { now: clash.now?.v ?? null, mine: clash.mine?.v ?? null })
  const box = cell({ path, value: value?.v ?? null, ph, ro, ...o, save: (v, p, force) => save(v == null ? null : { v, cur }, p, force) })
  if (ro) { if (cur && value) box.prepend(h('small', { class: 'dim' }, `${cur} `)); return box }
  if (cur || currencies(body).length > 1) {
    box.classList.add('with-cur')
    box.prepend(h('button', { class: `cur${cur ? ' set' : ''}`, type: 'button', tabindex: cur ? 0 : -1, 'aria-label': t('sheet.currency_of', { name: o.label, cur: cur ?? body.currency }), 'aria-haspopup': 'menu',
      onclick: (e) => menu(e.currentTarget, currencies(body).map((c) => [c ?? body.currency, () => save({ v: value?.v ?? 0, cur: c }, path), { on: c === cur }])) }, cur ?? body.currency))
  }
  return sized(box)
}
/** A worked-out number. It is tinted for a moment when it differs from what stood there. */
function fig(key, text, cls = '') {
  const was = SH.last.get(key)
  SH.last.set(key, text)
  return h('span', { class: `num ${cls}${was != null && was !== text ? ' lit' : ''}` }, text)
}
const paren = (x) => x < 0 && num(x) !== num(0) ? `(${num(-x)})` : num(x)

/**
 * Rows as a table, or as cards that open where the window is narrow. `cols`: [label, class]. A row is { id, cls, head, cells }, and a cell
 * a node, [node, class] or null where the column says nothing.
 */
function grid({ id, cls, label, cols, rows, over = null, foot = null, footCard = null, move = null, grip }) {
  const td = (c, n) => { const [node, more] = Array.isArray(c) ? c : [c, c == null ? 'na' : '']; return h('td', { class: [cols[n][1], more].filter(Boolean).join(' ') }, node) }
  if (NARROW.matches) return h('div', { class: 'cards', id }, rows.map((r) => {
    const key = `${id}-${r.id}`, open = SH.cards.has(key)
    return h('div', { class: 'item', 'data-id': r.id },
      h('button', { class: 'card-head', type: 'button', 'aria-expanded': open, onclick: () => { SH.cards[open ? 'delete' : 'add'](key); redraw() } }, h('span', { class: 'grow' }, r.head), svg(open ? 'up' : 'down', 15)),
      open && h('div', { class: 'card-body' }, r.cells.map((c, n) => { const [node, more = ''] = Array.isArray(c) ? c : [c]; return node && h('div', { class: `kv ${cols[n][0] ? '' : 'last'}` }, cols[n][0] && h('span', { class: 'dim' }, cols[n][2] ?? cols[n][0]), h('div', { class: `${cols[n][1]} ${more}` }, node)) })))
  }), footCard)
  const body = h('tbody', {}, rows.map((r) => h('tr', { class: r.cls, 'data-id': r.id }, r.cells.map(td))))
  if (move && !S.data.readonly) sortable(body, 'tr:not(.first)', grip, move)
  const table = h('table', { class: cls, 'aria-label': label }, h('thead', {}, over, h('tr', {}, cols.map(([text, c, full]) => h('th', { class: c, scope: 'col', title: full, 'aria-label': full ?? (text ? null : t('act.more')) }, text)))), body, foot && h('tfoot', {}, foot))
  queueMicrotask(() => table.isConnected && table.style.setProperty('--k', `${table.querySelector('thead tr:last-child th').offsetWidth}px`))
  return h('div', { class: 'sheet', id }, table)
}
const section = (id, title, tools, ...body) => h('section', { class: 'sec', id }, h('header', {}, h('h2', {}, title), tools), body)
const addRow = (list, more = {}) => run(() => change('doc.add', { list, after: null, row: {}, ...more }).then((v) => { const to = v.added && document.querySelector(`#app [data-id="${CSS.escape(v.added)}"] .in`); if (NARROW.matches && v.added) { SH.cards.add(`${list}-sheet-${v.added}`); redraw() } to?.focus(); return v }))
const removeRow = (list, id, text, more = {}) => run(async () => { const v = await change('doc.remove', { list, ids: [id], ...more }); sayGone([text, ...noteText(v)].join(' · '), undoOf(v)) })

// ---------- the head ----------
function setDigits(by) {
  const to = Math.max(0, Math.min(4, S.digits + by))
  if (to === S.digits) return
  S.digits = S.meta.settings.digits = to
  redraw()
  call('settings.set', { key: 'digits', value: to }).catch(sayError)
}
const undo = (method) => run(async () => { const v = await change(method); if (v.skipped) say(t('note.skipped', { n: v.skipped })) })
async function openCompare(v) {
  const ids = v.estimate.options.map((o) => o.id).slice(0, 8), mine = Number(v.doc.split(':')[1])
  if (ids.length > 1 && !S.meta.settings.compare?.ids?.includes(mine)) { await call('compare.keep', { ids, base: ids.includes(mine) ? mine : ids[0], by: S.meta.settings.compare?.by ?? 'cargo' }); await meta() }
  go('compare')
}
function analyzeItems(v) {
  const all = { voyage: ['target', 'sensitivity', 'solve', 'speed', 'loadable'], relet: ['sensitivity', 'loadable'], tc: ['sensitivity'] }[v.kind]
  const open = { target: openTarget, sensitivity: openSensitivity, solve: openSolve, speed: openSpeed, loadable: openLoadable }
  return [...all.map((w) => [t(`wins.${w}`), open[w], { id: `win-${w}` }]), ...(v.estimate ? [null, [t('wins.set_all'), openSetAll, { id: 'win-set-all' }]] : [])]
}
function sheetHead(v) {
  const voy = v.voyage, mark = isMark(v), row = v.estimate && { id: v.estimate.id, name: v.estimate.name, main: { id: Number(v.doc.split(':')[1]) } }
  const paper = () => go(`${S.at.replace(/\/terms$/, '')}/paper`)
  const naming = () => {
    const f = h('input', { class: 'field', id: 'est-name', value: v.estimate.name, maxlength: 80, 'aria-label': t('est.name'), autocomplete: 'off' })
    let over = false
    const end = (keep) => run(async () => { if (over) return; over = true; SH.naming = false; const name = f.value.trim(); if (keep && name && name !== v.estimate.name) await call('estimates.rename', { id: v.estimate.id, name, old: v.estimate.name }); await refresh(); redraw() })
    f.addEventListener('blur', () => { if (f.isConnected) end(true) })
    f.addEventListener('keydown', (e) => { if (e.isComposing) return; if (e.key === 'Enter') end(true); if (e.key === 'Escape') end(false) })
    return f
  }
  const more = () => [
    ...(NARROW.matches ? [[t('act.undo'), () => undo('doc.undo'), { icon: 'undo', off: !v.undo }], [t('act.redo'), () => undo('doc.redo'), { icon: 'redo', off: !v.redo }]] : []),
    [t('sheet.reset'), () => run(() => change('doc.reset', { seq: SH.seq })), { icon: 'undo', off: v.readonly || v.seq === SH.seq }],
    ...(row ? [[t('est.save_as'), () => copyEstimate(row), { icon: 'file' }]] : []),
    ...(NARROW.matches ? [null, ...analyzeItems(v), null, ...(row ? [[t('tab.compare'), () => run(() => openCompare(v))]] : []), ...(mark ? [] : [[t('sheet.paper'), paper]])] : []),
    ...(matchMedia('(max-width: 860px)').matches ? [[t('sheet.fewer'), () => setDigits(-1)], [t('sheet.finer'), () => setDigits(1)]] : []),
    ...(row ? [null, [t('est.delete'), () => removeEstimate(row), { icon: 'trash', danger: true }]] : []),
  ]
  return h('div', { class: 'top' },
    icoBtn('back', t(mark ? 'sheet.to_mark' : voy ? 'sheet.to_voyage' : 'sheet.to_list'), () => go(mark ? S.at.replace(/\/terms$/, '') : voy ? `voyages/${v.voyage.id}/legs` : ''), { id: 'back' }),
    voy ? h('h1', {}, v.name) : h('h1', {}, SH.naming ? naming() : h('button', { class: 'title', type: 'button', id: 'rename', title: t('act.rename'), onclick: () => { SH.naming = true; redraw(); byId('est-name')?.select() } }, v.estimate.name)),
    mark && h('span', { class: 'tag' }, t('trash.milestone')), voy && !v.readonly && h('span', { class: 'tag mode' }, t('sheet.terms')),
    h('span', { class: 'rule wide-only' }),
    icoBtn('undo', t('act.undo'), () => undo('doc.undo'), { id: 'undo', class: 'icon wide-only', disabled: !v.undo }), icoBtn('redo', t('act.redo'), () => undo('doc.redo'), { id: 'redo', class: 'icon wide-only', disabled: !v.redo }),
    [['fewer', -1, '.0'], ['finer', 1, '.00']].map(([key, by, text]) => h('button', { class: 'icon wide-only', type: 'button', id: `digits-${key}`, title: t(`sheet.${key}`), 'aria-label': t(`sheet.${key}`), disabled: S.digits + by < 0 || S.digits + by > 4, onclick: () => setDigits(by) }, h('b', {}, text))),
    icoBtn('more', t('act.more'), (e) => menu(e.currentTarget, more()), { id: 'sheet-more', 'aria-haspopup': 'menu' }),
    h('span', { class: 'gap' }),
    !v.readonly && menuBtn(t('sheet.analyze'), () => analyzeItems(v), 'quiet wide-only', { id: 'menu-analyze' }),
    row && btn(t('tab.compare'), () => run(() => openCompare(v)), 'quiet wide-only', { id: 'open-compare' }),
    !mark && btn(t('sheet.paper'), paper, 'quiet wide-only', { id: 'open-paper' }),
    row && btn(t('sheet.start'), () => openStart(row.main.id), 'main', { id: 'start-voyage' }))
}

// ---------- the options of the estimate ----------
const showOption = (v) => { const id = Number(v.doc.split(':')[1]); return go(`estimates/${v.estimate.id}/${id}`, { data: v, instead: false }) }
const optionCall = (method, args) => run(async () => { const v = await call(method, args); await meta(); showOption(v); told(v); return v })
function optionMenu(v, o, at) {
  const n = v.estimate.options.length
  return [
    [t('act.rename'), () => askText({ title: t('act.rename'), label: t('sheet.option_name'), value: o.name, most: 40, save: async (name) => { await call('options.rename', { id: o.id, name, old: o.name }); await refresh() } }), { icon: 'pencil' }],
    [t('act.copy'), () => optionCall('options.copy', { id: o.id }), { icon: 'file' }],
    [t('sheet.as_main'), () => run(async () => { await call('estimates.main', { id: v.estimate.id, option_id: o.id }); await refresh() }), { icon: 'check', off: v.estimate.main_id === o.id }],
    null,
    ...['voyage', 'relet', 'tc'].filter((x) => x !== o.kind).map((x) => [t('sheet.convert', { kind: t(`kind.${x}`) }), () => optionCall('options.convert', { id: o.id, kind: x }), { icon: KIND_ICON[x] }]),
    null,
    [t('sheet.move_left'), () => moveOption(o.id, at - 1), { icon: 'back', off: !at }], [t('sheet.move_right'), () => moveOption(o.id, at + 1), { icon: 'right', off: at === n - 1 }],
    null,
    [t('act.delete'), () => run(async () => {
      const here = S.data.doc === `option:${o.id}`, next = await call('options.delete', { id: o.id })
      here ? showOption(next) : await refresh()
      const at = S.at
      sayGone(t('est.gone', { name: o.name }), () => run(async () => { const back = await call('options.restore', { id: o.id }); await meta(); here && S.at === at ? showOption(back) : await refresh() }))
    }), { icon: 'trash', danger: true }],
  ]
}
const moveOption = (id, to) => run(async () => { await call('options.move', { id: Number(id), to }); await refresh() })
function optionTabs(v) {
  const mine = Number(v.doc.split(':')[1]), all = v.estimate.options
  const box = h('div', { class: 'tabs', role: 'tablist', id: 'options', 'aria-label': t('sheet.options') }, all.map((o, n) => {
    const on = o.id === mine
    const open = (e) => { e.preventDefault(); menu(e.currentTarget, optionMenu(v, o, n)) }
    return h('button', { class: 'tab', type: 'button', role: 'tab', id: `option-${o.id}`, 'data-id': o.id, 'aria-selected': on, tabindex: on ? 0 : -1, 'aria-haspopup': on ? 'menu' : null, title: v.estimate.main_id === o.id && all.length > 1 ? t('sheet.is_main') : null,
      onclick: (e) => on ? open(e) : go(`estimates/${v.estimate.id}/${o.id}`), oncontextmenu: open,
      onkeydown: (e) => { const to = { ArrowRight: n + 1, ArrowLeft: n - 1 }[e.key]; if (to != null) { e.preventDefault(); byId(`option-${all.at(to % all.length).id}`).focus() } } },
    svg(KIND_ICON[o.kind], 15), h('span', { class: 'clip' }, o.name), h('span', { class: `num ${tone(o.profit)}` }, num(o.profit, 0)), on && svg('down', 12))
  }), icoBtn('plus', t('sheet.add_option'), (e) => menu(e.currentTarget, kindItems((kind) => call('options.add', { estimate_id: v.estimate.id, kind }).then(showOption))), { id: 'add-option', 'aria-haspopup': 'menu', disabled: all.length >= 20 }))
  sortable(box, '.tab', '.tab', moveOption)
  queueMicrotask(() => box.querySelector('[aria-selected="true"]').scrollIntoView({ block: 'nearest', inline: 'nearest' }))
  return box
}

// ---------- the ship ----------
const fuelNames = () => [...new Set([...(S.meta.settings.fuels ?? []), ...Object.keys(S.data.body.prices ?? {})])]
function fuelCell(path, value, label, empty = null) {
  const save = (v, p, force) => {
    if (v !== '+') return setCell(v, p, force)
    redraw()
    askText({ title: t('sheet.add_fuel'), label: t('sheet.fuel_name'), most: 20, save: async (name) => { await call('settings.set', { key: 'fuels', value: [...new Set([...fuelNames(), name])] }); await meta(); await setCell(name, p) } })
  }
  return k({ path, value: value ?? null, kind: 'select', label, save, options: [...(empty ? [[null, empty]] : []), ...fuelNames().map((f) => [f, f]), ['+', t('sheet.add_fuel')]] })
}
let ships = []
const shipNames = suggest(async (q) => (ships = (await call('vessels.list', { q })).rows), (r) => [r.name, r.dwt ? `${plain(r.dwt)} DWT` : ''])
const takeShip = (id) => run(() => change('doc.vessel', { vessel_id: id }))
const saveShip = () => run(async () => {
  const { id, ...values } = S.data.body.vessel
  if (!values.name) return say(t('bad.name'), { error: true })
  const r = await call('vessels.save', { id: null, values, old: null })
  await look()
  say(r.same ? t('sheet.ship_same') : t('sheet.ship_saved'))
})
function shipPart(v) {
  const s = v.body.vessel, sets = s.sets ?? [], on = sets.find((x) => x.id === v.body.set) ?? sets[0], open = SH.ship ?? !(s.name && on?.ballast)
  const flip = () => { SH.ship = !open; redraw() }
  const changed = v.vessel_changed && !v.readonly && h('span', { class: 'said-here' }, h('span', { class: 'tag' }, t('sheet.ship_differs')), btn(t('sheet.ship_take'), () => takeShip(s.id), 'small'))
  if (!open) return h('div', { class: 'ship-row' }, h('button', { class: 'ship', type: 'button', id: 'ship', 'aria-expanded': false, onclick: flip },
    svg('ship', 18), h('b', { class: 'clip' }, s.name), s.dwt != null && h('span', { class: 'dim num' }, `${plain(s.dwt)} DWT`), on && [h('span', { class: 'tag mode' }, on.name), h('span', { class: 'num' }, t('sheet.speeds', { a: plain(on.ballast) || '—', b: plain(on.laden) || '—' })),
      h('span', { class: 'dim num more-ship' }, t('sheet.burns', { a: plain(on.main?.ballast) || '—', b: plain(on.main?.laden) || '—' }))], h('span', { class: 'gap' }), h('span', { class: 'dim' }, svg('down'))), changed)
  const spec = (key, o = {}) => h('label', { class: 'spec' }, h('span', { class: 'dim' }, t(`sheet.${key}`)), k({ path: `vessel/${key}`, value: s[key], label: t(`sheet.${key}`), cls: 'boxed', ...o }))
  const p = on && `vessel/sets/${on.id}`
  const burn = (key, name, fuel, cells) => h('tr', {}, h('th', { class: 'rowhead', scope: 'row' }, name), h('td', {}, fuelCell(`${p}/${key}/fuel`, on[key]?.fuel, `${name} ${t('sheet.fuel')}`, key.endsWith('zone') ? t('sheet.as_normal') : null)),
    cells.map(([f, span = 1]) => h('td', { class: 'r num', colspan: span }, k({ path: `${p}/${key}/${f}`, value: on[key]?.[f] ?? null, label: `${name} ${t(`sheet.burn_${f}`)}` }))))
  const main = [['ballast'], ['laden'], ['idle'], ['work']], aux = [['sea', 2], ['idle'], ['work']]
  return h('section', { class: 'sec ship-open' },
    h('header', {}, svg('ship', 18), h('h2', {}, t('sheet.ship')), changed, h('span', { class: 'gap' }),
      !v.readonly && menuBtn(t('sheet.ship_load'), () => ships.map((r) => [r.dwt ? `${r.name} · ${plain(r.dwt)} DWT` : r.name, () => takeShip(r.id)]), 'small quiet', { id: 'load-ship', onclick: async (e) => { const b = e.currentTarget; try { ships = (await call('vessels.list', { q: '' })).rows } catch (x) { return sayError(x) } menu(b, ships.length ? ships.map((r) => [r.dwt ? `${r.name} · ${plain(r.dwt)} DWT` : r.name, () => takeShip(r.id)]) : [h('p', { class: 'dim pad' }, t('sheet.no_ships'))]) } }),
      !v.readonly && btn(t('sheet.ship_keep'), saveShip, 'small quiet', { id: 'save-ship' }), icoBtn('up', t('sheet.fold'), flip, { id: 'ship', 'aria-expanded': true })),
    h('div', { class: 'ship-two' },
      h('div', { class: 'specs' },
        spec('ship_name', { path: 'vessel/name', value: s.name, kind: 'text', list: shipNames, save: (name, path, force) => { const r = ships.find((x) => x.name === name); return r ? change('doc.vessel', { vessel_id: r.id }) : setCell(name, path, force) } }),
        spec('type', { kind: 'text', most: 40 }), spec('dwt'), spec('draft'), spec('tpc'),
        spec('built', { value: s.built == null ? null : String(s.built), kind: 'text', most: 4, save: (x, path, force) => { const n = readNum(x); if (Number.isNaN(n)) throw new Error('bad.number'); return setCell(n, path, force) } }),
        spec('grain'), spec('bale'), spec('gt'), spec('suez'), spec('panama')),
      on && h('div', { class: 'burns' },
        h('div', { class: 'bar' }, tabbar(sets.map((x) => [x.id, x.name || '—', { id: `set-${x.id}`, disabled: v.readonly && x !== on }]), on.id, (id) => setCell(id, 'set').catch(sayError)),
          !v.readonly && icoBtn('plus', t('sheet.add_set'), () => { const { id, ...row } = on; run(() => change('doc.add', { list: 'sets', after: null, row: { ...row, name: t('sheet.set_n', { n: sets.length + 1 }) } })) }, { id: 'add-set', disabled: sets.length >= 5 }),
          !v.readonly && icoBtn('more', t('sheet.set_menu', { name: on.name }), (e) => menu(e.currentTarget, [
            [t('act.rename'), () => askText({ title: t('act.rename'), label: t('sheet.set_name'), value: on.name, most: 20, save: (name) => setCell(name, `${p}/name`) }), { icon: 'pencil' }],
            [t('act.delete'), () => removeRow('sets', on.id, t('est.gone', { name: on.name })), { icon: 'trash', danger: true, off: sets.length < 2 }]]), { id: 'set-menu', 'aria-haspopup': 'menu' })),
        h('div', { class: 'sheet' }, h('table', { class: 'burn', 'aria-label': t('sheet.burn_table') },
          h('thead', {}, h('tr', {}, h('th', {}, t('sheet.per_day')), h('th', {}, t('sheet.fuel')), main.map(([f]) => h('th', { class: 'r', scope: 'col' }, t(`sheet.burn_${f}`))))),
          h('tbody', {},
            h('tr', {}, h('th', { class: 'rowhead', scope: 'row' }, t('sheet.speed_kn')), h('td', { class: 'na' }), ['ballast', 'laden'].map((f) => h('td', { class: 'r num' }, k({ path: `${p}/${f}`, value: on[f], label: `${t('sheet.speed_kn')} ${t(`sheet.burn_${f}`)}` }))), h('td', { class: 'na', colspan: 2 })),
            burn('main', t('sheet.main'), 0, main), burn('main_zone', t('sheet.main_zone'), 0, main), burn('aux', t('sheet.aux'), 0, aux), burn('aux_zone', t('sheet.aux_zone'), 0, aux)))))))
}

// ---------- the cargo ----------
const cargoName = (c) => [c.name || t('sheet.cargo'), c.account].filter(Boolean).join(' · ')
function cargoMenu(v, c, n) {
  const list = 'cargo', last = v.body.cargo.length - 1
  return [
    [t('sheet.details'), () => openCargo(c.id), { icon: 'pencil' }],
    [t('wins.split'), () => openCargoSplit(c.id), { icon: 'anchor', off: !c.qty }],
    [t('act.copy'), () => { const { id, ...row } = c; addRow(list, { after: c.id, row }) }, { icon: 'file', off: v.body.cargo.length >= 10 }],
    [t('sheet.move_up'), () => run(() => change('doc.move', { list, id: c.id, to: n - 1 })), { icon: 'up', off: !n }], [t('sheet.move_down'), () => run(() => change('doc.move', { list, id: c.id, to: n + 1 })), { icon: 'down', off: n === last }],
    null, [t('act.delete'), () => removeRow(list, c.id, t('est.gone', { name: cargoName(c) })), { icon: 'trash', danger: true }],
  ]
}
/** Rate and total freight of one side: the one that was written is a field, the other is tinted as worked out. */
function freightCells(v, c, side = '') {
  const o = side ? c.out ?? {} : c, calc = side ? v.calc.cargo[c.id]?.out ?? {} : v.calc.cargo[c.id] ?? {}, p = `cargo/${c.id}${side}`, fixed = o.total != null, locked = !!v.body.lock
  const name = side ? `${t('sheet.give')} ` : '', rate = fixed || locked ? calc.rate ?? o.rate : o.rate
  return [
    [k({ path: `${p}/rate`, value: rate, digits: rate == null ? null : decimals(rate, 2), label: `${name}${t('sheet.rate')}`, ro: v.readonly || locked, ph: '0.00' }), fixed || locked ? 'c' : ''],
    [k({ path: `${p}/total`, value: calc.freight ?? null, digits: S.digits, label: `${name}${t('sheet.total')}`, ro: v.readonly || locked }), fixed ? '' : 'c'],
  ]
}
function cargoPart(v) {
  const relet = v.kind === 'relet', rows = v.body.cargo, ro = v.readonly
  const base = (c) => ['account', 'name', 'load', 'discharge'].map((f) => k({ path: `cargo/${c.id}/${f}`, value: c[f], kind: 'text', label: t(`sheet.${f === 'name' ? 'cargo' : f}`), list: f === 'load' || f === 'discharge' ? ports : null }))
  const rate = (c, f, side = '') => k({ path: `cargo/${c.id}${side}/${f}`, value: (side ? c.out : c)?.[f] ?? null, kind: 'pct', label: `${side ? `${t('sheet.give')} ` : ''}${t(`pnl.${f}`)}`, ph: '0%' })
  const qty = (c) => k({ path: `cargo/${c.id}/qty`, value: c.qty, label: t('sheet.qty'), ph: '0' })
  const last = (c, n) => !ro && icoBtn('more', t('est.menu_of', { name: cargoName(c) }), (e) => menu(e.currentTarget, cargoMenu(v, c, n)), { 'aria-haspopup': 'menu' })
  const units = [...new Set(rows.map((c) => c.unit || 'MT'))], qtyName = units.length === 1 ? `${t('sheet.qty')} ${units[0]}` : t('sheet.qty')
  const names = [[t('sheet.account'), ''], [t('sheet.cargo'), ''], [t('sheet.load'), ''], [t('sheet.discharge'), ''], [qtyName, 'r num']]
  // Side by side the head over the columns says whose terms they are; in a card each line has to.
  const whose = (which, key) => `${t(`sheet.${which}`)} · ${t(key)}`
  const side = (which, first) => [['sheet.rate', `r num${first}`], ['sheet.total', 'r num'], ['pnl.address', 'r num'], ['pnl.broker', 'r num'], ['sheet.net', 'r num']].map(([key, c]) => [t(key), c, whose(which, key)])
  const cols = relet ? [...names, ...side('get', ' starts'), [t('sheet.account'), 'starts', whose('give', 'sheet.account')], ...side('give', ''), ['', 'act']] : [...names, [t('sheet.rate'), 'r num'], [t('sheet.total'), 'r num'], [t('pnl.address'), 'r num'], [t('pnl.broker'), 'r num'], [t('sheet.tax'), 'r num', t('pnl.tax')], [t('pnl.liner'), 'r num'], ['', 'act']]
  const cells = (c, n) => {
    const calc = v.calc.cargo[c.id] ?? {}
    if (relet) return [...base(c), qty(c), ...freightCells(v, c), rate(c, 'address'), rate(c, 'broker'), [num(calc.net), 'c v'], k({ path: `cargo/${c.id}/out/account`, value: c.out?.account ?? '', kind: 'text', label: `${t('sheet.give')} ${t('sheet.account')}` }), ...freightCells(v, c, '/out'), rate(c, 'address', '/out'), rate(c, 'broker', '/out'), [num(calc.out?.net), 'c v'], last(c, n)]
    return [...base(c), qty(c), ...freightCells(v, c), rate(c, 'address'), rate(c, 'broker'), rate(c, 'tax'), [ro ? num(calc.liner) : h('button', { class: 'in-btn', type: 'button', 'aria-label': `${t('pnl.liner')} ${num(calc.liner)}`, onclick: () => openCosts('liner') }, num(calc.liner)), 'c'], last(c, n)]
  }
  const over = relet && h('tr', { class: 'over' }, h('th', { colspan: 5 }), h('th', { colspan: 5, class: 'starts', scope: 'colgroup' }, t('sheet.get')), h('th', { colspan: 6, class: 'starts', scope: 'colgroup' }, t('sheet.give')), h('th'))
  const total = (x, cls = '') => h('td', { class: `r v num ${cls}` }, x)
  const foot = rows.length > 1 && !relet && h('tr', {}, h('td', { class: 'v', colspan: 4 }, t('sheet.sum')), total(plain(v.calc.qty) || '—'), total(num(v.calc.avg_rate)), total(num(rows.reduce((a, c) => a + (v.calc.cargo[c.id]?.freight ?? 0), 0))), h('td', { colspan: 5 }))
  return section('cargo', t('sheet.cargo'), [
    v.body.lock && h('span', { class: 'locked' }, svg('lock', 14), t(`sheet.locked_${v.body.lock.what}`)), h('span', { class: 'gap' }),
    btn(t('wins.loadable'), openLoadable, 'small quiet', { id: 'open-loadable' }),
    !ro && h('button', { class: 'btn small', type: 'button', id: 'add-cargo', disabled: rows.length >= 10, onclick: () => addRow('cargo') }, svg('plus', 14), t('sheet.add_cargo'))],
  rows.length ? grid({ id: 'cargo-sheet', cls: `cargo${relet ? ' relet' : ''}`, label: t('sheet.cargo'), cols, over, foot,
    rows: rows.map((c, n) => ({ id: c.id, head: [h('b', {}, cargoName(c)), h('small', { class: 'dim' }, [`${plain(c.qty) || '—'} ${c.unit ?? 'MT'}`, `${c.load || '—'} → ${c.discharge || '—'}`].join(' · ')), h('span', { class: 'num gain' }, num(v.calc.cargo[c.id]?.freight))], cells: cells(c, n) })) })
    : h('div', { class: 'lines' }, h('div', { class: 'dim' }, t('sheet.no_cargo'))))
}

// ---------- the route ----------
const LEG_TYPES = ['load', 'discharge', 'bunker', 'canal', 'pass']
const CANALS = ['suez', 'panama', 'kiel']
const canalKey = (x) => CANALS.find((c) => c === x || t(`canal.${c}`) === x)
const rowName = (l) => l.port || t(`leg.${l.type}`)
const portWork = (l) => l.type === 'load' || l.type === 'discharge'
function moveLeg(id, to) { return run(() => change('doc.move', { list: 'legs', id, to })) }
function legMenu(v, l, n, anchor) {
  const all = v.body.legs, next = all[n + 1], prev = all[n - 1], group = l.group && all.filter((x) => x.group === l.group).map((x) => x.id)
  const add = (after, type) => addRow('legs', { after, row: { type } })
  const more = (items) => setTimeout(() => menu(anchor, items))
  return [
    [t('sheet.charge_of'), () => openCharge(l.id), { icon: 'anchor' }],
    [t('sheet.leg_speed'), () => more([[t('sheet.same_set'), () => run(async () => { await change('doc.set', { sets: [{ path: `legs/${l.id}/set`, new: null }, { path: `legs/${l.id}/speed`, new: null }] }) }), { on: !l.set && l.speed == null }], ...v.body.vessel.sets.map((s) => [`${s.name} · ${t('sheet.speeds', { a: plain(s.ballast), b: plain(s.laden) })}`, () => run(() => change('doc.set', { sets: [{ path: `legs/${l.id}/set`, new: s.id }, { path: `legs/${l.id}/speed`, new: null }] })), { on: l.set === s.id }])])],
    [t('sheet.zone_port'), () => run(() => setCell(!l.zone_port, `legs/${l.id}/zone_port`)), { on: !!l.zone_port, id: 'zone-port' }],
    [t('sheet.tz'), () => askText({ title: t('sheet.tz'), label: rowName(l), value: l.tz ?? '', ph: 'Asia/Seoul', empty: true, list: zones, save: (tz) => setCell(tz || null, `legs/${l.id}/tz`) }), { icon: 'clock' }],
    null,
    [t('sheet.add_above'), () => more(LEG_TYPES.map((x) => [t(`leg.${x}`), () => add(prev.id, x)])), { icon: 'up' }], [t('sheet.add_below'), () => more(LEG_TYPES.map((x) => [t(`leg.${x}`), () => add(l.id, x)])), { icon: 'plus' }],
    [t('sheet.move_up'), () => moveLeg(l.id, n - 1), { icon: 'up', off: n < 2 }], [t('sheet.move_down'), () => moveLeg(l.id, n + 1), { icon: 'down', off: !next }],
    group ? [t('sheet.ungroup'), () => run(() => change('doc.group', { legs: group, on: false })), { icon: 'link' }]
      : [t('sheet.group'), () => run(() => change('doc.group', { legs: [...(next.group ? all.filter((x) => x.group === next.group).map((x) => x.id) : [next.id]), l.id], on: true, rate: l.rate, idle: l.idle })), { icon: 'link', off: !portWork(l) || next?.type !== l.type }],
    null, [t('act.delete'), () => removeRow('legs', l.id, t('est.gone', { name: rowName(l) })), { icon: 'trash', danger: true }],
  ]
}
let zoneNames = null
const zones = suggest(async (q) => { zoneNames ??= Intl.supportedValuesOf('timeZone'); return zoneNames.filter((z) => z.toLowerCase().includes(q.toLowerCase().replace(/ /g, '_'))) }, (z) => [z])
const dayText = (at, tz, n, year) => at != null ? stamp(at, tz, year) : n != null ? t('sheet.day_n', { n: num(n, 1) }) : '—'
function routeKeys(c) {
  const key = (name, x, color) => h('span', { class: 'key dim num', style: `--k:${color}` }, t(name), ' ', num(x, 2))
  return [h('b', { class: 'num total-days' }, t('sheet.days_n', { n: num(c.days, 2) })), key('sheet.ballast', c.ballast, 'color-mix(in oklab, var(--mode) 45%, var(--bg))'), key('sheet.laden', c.laden, 'var(--mode)'), key('sheet.in_port', c.port, 'var(--port-day)'), c.zone_days > 0 && key('sheet.zone', c.zone_days, 'var(--zone)'),
    c.no_miles > 0 && h('span', { class: 'tag poor' }, t('sheet.no_miles', { n: c.no_miles }))]
}
function daysBar(v) {
  const parts_ = v.body.legs.flatMap((l, n) => {
    const c = v.calc.legs[l.id], before = v.calc.legs[v.body.legs[n - 1]?.id]
    if (!c) return []
    const sea = n ? c.day_in != null && before?.day_out != null ? c.day_in - before.day_out : c.sea : 0
    return [[c.laden ? 'l' : 'b', sea, `${t(c.laden ? 'sheet.laden' : 'sheet.ballast')} → ${rowName(l)}`], ['p', c.stay, rowName(l)]]
  }).filter(([, d]) => d > 0)
  return parts_.length > 0 && h('div', { class: 'days', 'aria-hidden': 'true' }, parts_.map(([cls, d, name]) => h('i', { class: cls, style: `flex:${d}`, title: `${name} ${t('sheet.days_n', { n: num(d, 2) })}` })))
}
function utcButton() { return h('button', { class: 'btn small quiet', type: 'button', id: 'utc', 'aria-pressed': S.utc, title: t('sheet.utc_hint'), onclick: () => { S.utc = !S.utc; redraw() } }, svg('clock', 14), t(S.utc ? 'sheet.utc' : 'sheet.local')) }
/** Asks first for the empty distances and those that were only estimated. */
function fillButton(v) {
  return btn(t('sheet.fill'), (e) => { const b = e.currentTarget; b.prepend(spin()); run(async () => { const r = await change('doc.fill'); if (!r.notes?.length) say(t('sheet.filled', { n: r.filled ?? 0 })) }).finally(() => b.isConnected && b.querySelector('.spin')?.remove()) }, 'small', { id: 'fill-distance', title: 'F9', disabled: v.body.legs.length < 2 })
}
function legCells(v, l, n, year) {
  const ro = v.readonly, c = v.calc.legs[l.id] ?? {}, p = `legs/${l.id}`, name = rowName(l), all = v.body.legs, next = v.calc.legs[all[n + 1]?.id], prevLeg = all[n - 1]
  const lab = (key) => `${name} ${t(`sheet.${key}`)}`
  const rail = h('span', { class: `rail ${n ? (c.laden ? '' : 'ballast') : 'first'} ${next ? (next.laden ? '' : 'next-ballast') : 'last'}`, title: n && !ro ? t('sheet.drag') : null }, h('i', { class: `dot ${n ? 'full' : ''}` }))
  const port = k({ path: `${p}/port`, value: l.port, kind: 'text', label: t('sheet.port_of', { type: t(`leg.${l.type}`) }), list: ports, ph: t('sheet.port') })
  if (l.zone_port) port.append(h('span', { class: 'eca', title: t('sheet.zone_port') }, h('span', { class: 'sr' }, t('sheet.zone_port'))))
  if (!n) return [[[rail, t('leg.start')], 'k'], port, ...Array(11).fill(null), null, [whenCell({ path: 'start', value: v.body.start, tz: l.tz, label: t('sheet.start_at'), year: year.sail, ph: t('sheet.start_at') }), ''], ro ? null : h('span')]
  const grouped = l.group && all.some((x) => x !== l && x.group === l.group), later = grouped && prevLeg.group === l.group
  const groupSave = (f) => (value) => { const g = all.filter((x) => x.group === l.group); return change('doc.group', { legs: g.map((x) => x.id), on: true, rate: g[0].rate, idle: g[0].idle, [f]: value }) }
  const works = portWork(l)
  const miles = k({ path: `${p}/miles`, value: l.miles, label: lab('miles'), ph: t('sheet.write') })
  if (l.miles != null && l.by) {
    if (l.by === 'hand') miles.title = t('by.hand')
    else miles.prepend(h('span', { class: `by ${l.by}`, title: l.by === 'guess' && l.miles < 500 ? t('sheet.short_guess') : t(`sheet.by_${l.by}`) }, t(`by.${l.by}`)))
  }
  const speed = k({ path: `${p}/speed`, value: l.speed ?? c.speed ?? null, digits: 2, label: lab('speed'), save: (x, path, force) => l.set && x != null ? change('doc.set', { sets: [{ path: `${p}/set`, new: null }, { path, new: x }] }) : setCell(x, path, force) })
  const chargeCell = l.charge?.mode === 'one' && !l.charge.toll ? money({ path: `${p}/charge/one`, value: l.charge.one, label: lab('charge') }) : ro ? num(c.charge) : h('button', { class: 'in-btn', type: 'button', 'aria-label': `${lab('charge')} ${num(c.charge)}`, onclick: () => openCharge(l.id) }, plain(c.charge, S.digits))
  return [
    [[rail, grouped && h('span', { class: 'joined', title: t('sheet.grouped') }, svg('link', 12)), k({ path: `${p}/type`, value: l.type, kind: 'select', label: t('sheet.type_of', { name }), options: LEG_TYPES.map((x) => [x, t(`leg.${x}`)]) })], 'k'],
    port, [miles, l.miles == null ? 'need' : ''], k({ path: `${p}/zone_miles`, value: l.zone_miles, label: lab('zone_miles'), ph: '0' }), k({ path: `${p}/weather`, value: l.weather, kind: 'pct', label: lab('weather'), ph: '0%' }),
    [speed, l.set || l.speed != null ? 'own' : ''], [num(c.sea, 2), 'c v'],
    works ? k({ path: `${p}/rate`, value: l.rate, label: lab('rate_day'), ph: '0', ro: ro || later, ...(grouped ? { save: groupSave('rate') } : {}) }) : null,
    later ? null : k({ path: `${p}/idle`, value: l.idle, digits: 2, label: lab('idle'), ph: '0', ...(grouped ? { save: groupSave('idle') } : {}) }),
    works ? [k({ path: `${p}/work`, value: l.work ?? c.work ?? null, digits: 2, label: lab('work') }), l.work == null ? 'c' : 'own'] : null,
    works ? money({ path: `${p}/dem`, value: l.dem, label: `${name} ${t('pnl.dem')}` }) : null, works ? money({ path: `${p}/des`, value: l.des, label: `${name} ${t('pnl.des')}` }) : null,
    [chargeCell, l.charge?.mode === 'one' && !l.charge.toll ? '' : 'c'],
    [dayText(c.arrive, l.tz, c.day_in, year.arrive), 'c v'], [dayText(c.sail, l.tz, c.day_out, year.sail), 'c v'],
    !ro && icoBtn('more', t('est.menu_of', { name }), (e) => { const b = e.currentTarget; menu(b, legMenu(v, l, n, b)) }, { 'aria-haspopup': 'menu' }),
  ]
}
/** The year is said again only where it changes. */
function years(v) {
  let year = new Date().getFullYear()
  const next = (at, tz) => { const was = year; if (at != null) year = Number(parts(at, tz).year); return was }
  return v.body.legs.map((l, n) => { const c = v.calc.legs[l.id]; return { arrive: next(n ? c?.arrive : null, l.tz), sail: next(n ? c?.sail : v.body.start, l.tz) } })
}
function routePart(v) {
  const ro = v.readonly, c = v.calc, legs = v.body.legs, year = years(v)
  const cols = [[t('sheet.type'), 'k'], [t('sheet.port'), 'port'], [t('sheet.miles'), 'r num'], [t('sheet.zone_miles'), 'r num', t('sheet.zone_miles_full')], [t('sheet.weather'), 'r num', t('sheet.weather_full')], [t('sheet.speed'), 'r num'], [t('sheet.sea_days'), 'r num'], [t('sheet.rate_day'), 'r num', t('sheet.rate_day_full')], [t('sheet.idle'), 'r num', t('sheet.idle_full')], [t('sheet.work'), 'r num', t('sheet.work_full')], [t('pnl.dem'), 'r num'], [t('pnl.des'), 'r num'], [t('sheet.charge'), 'r num'], [t('sheet.arrive'), 'r num'], [t('sheet.sail'), 'r num'], ['', 'act']]
  const margin = (key) => k({ path: key, value: v.body[key], digits: 2, label: t(`sheet.${key}`), ph: '0' })
  const f = (x, cls = '') => h('td', { class: `r v num ${cls}` }, x)
  const e = c.expenses
  const foot = h('tr', {}, h('td', { class: 'v k2', colspan: 2 }, t('sheet.margin_sum')), f(plain(c.miles)), f(plain(c.zone_miles)), h('td', { colspan: 2 }), h('td', { class: 'r num', title: t('sheet.margin_sea') }, margin('margin_sea')), h('td'), h('td', { class: 'r num', title: t('sheet.margin_port') }, margin('margin_port')),
    f(num(legs.reduce((a, l) => a + (c.legs[l.id]?.work ?? 0), 0), 2)), f(plain(e.dem, S.digits)), f(plain(e.des, S.digits)), f(plain(e.charge, S.digits)), h('td', { class: 'r', colspan: 3 }, utcButton()))
  const footCard = h('div', { class: 'item card-body' }, h('div', { class: 'kv' }, h('span', { class: 'dim' }, t('sheet.margin_sea')), h('div', { class: 'r num' }, margin('margin_sea'))), h('div', { class: 'kv' }, h('span', { class: 'dim' }, t('sheet.margin_port')), h('div', { class: 'r num' }, margin('margin_port'))), utcButton())
  const add = (type) => addRow('legs', { after: legs.at(-1).id, row: { type } })
  return section('route', t('sheet.route'), [routeKeys(c), h('div', { class: 'tools' },
    h('span', { class: 'canals' }, CANALS.map((x) => h('label', {}, h('input', { type: 'checkbox', id: `canal-${x}`, checked: v.body.canals?.[x], disabled: ro, onchange: (ev) => setCell(ev.target.checked, `canals/${x}`).catch(sayError) }), t(`canal.${x}`)))),
    h('button', { class: 'btn small quiet', type: 'button', id: 'open-map', onclick: () => openMap() }, svg('map', 15), t('sheet.map')),
    !ro && menuBtn(t('sheet.add_leg'), () => LEG_TYPES.map((x) => [t(`leg.${x}`), () => add(x)]), 'small quiet', { id: 'add-leg', disabled: legs.length >= 30 }), !ro && fillButton(v))],
  daysBar(v),
  grid({ id: 'route-sheet', cls: 'route', label: t('sheet.route'), cols, foot, footCard, grip: '.rail', move: (id, to) => moveLeg(id, to + 1),
    rows: legs.map((l, n) => ({ id: l.id, cls: n ? '' : 'first', cells: legCells(v, l, n, year[n]), head: [h('b', {}, `${t(`leg.${l.type}`)} ${l.port || '—'}`), h('small', { class: 'dim num' }, n ? [l.miles == null ? t('sheet.write') : t('sheet.miles_n', { n: plain(l.miles) }), dayText(c.legs[l.id]?.arrive, l.tz, c.legs[l.id]?.day_in, year[n].arrive)].join(' · ') : dayText(v.body.start, l.tz, 0, year[n].sail))] })) }))
}

// ---------- a ship hired and let out again ----------
function tcParts(v) {
  const b = v.body, tc = b.tc ?? {}, c = v.calc, ro = v.readonly, start = b.legs[0], tz = start?.tz
  const row = (label, node) => h('div', {}, h('span', {}, label), h('span', { class: 'r num put' }, node))
  const pct_ = (path, value, label) => k({ path, value, kind: 'pct', label, ph: '0%', cls: 'boxed' }), amt = (path, value, label) => money({ path, value, label, cls: 'boxed' })
  const text = (path, value, label, list) => k({ path, value: value ?? '', kind: 'text', label, list, cls: 'boxed' })
  const steps = tc.steps ?? []
  const stepRow = (s, n) => h('tr', { 'data-id': s.id }, h('td', { class: 'r num' }, k({ path: `tc/steps/${s.id}/rate`, value: s.rate, label: t('sheet.hire_day') })),
    h('td', { class: 'r num' }, n === steps.length - 1 ? h('span', { class: 'calc r' }, t('sheet.rest')) : k({ path: `tc/steps/${s.id}/days`, value: s.days, label: t('sheet.for_days'), ph: '—' })),
    h('td', { class: 'r num' }, n === steps.length - 1 ? null : whenCell({ path: `tc/steps/${s.id}/until`, value: s.until, tz, label: t('sheet.until'), ph: '—' })),
    h('td', { class: 'act' }, !ro && icoBtn('x', t('sheet.drop_step', { n: n + 1 }), () => removeRow('steps', s.id, t('sheet.step_gone')), { disabled: steps.length < 2 })))
  const seg = (key, days, name, from, to, own) => h('tr', { class: own ? 'let' : '' }, h('td', { class: 'v' }, h('b', {}, name)), h('td', { class: 'r num' }, own ? h('span', { class: 'calc r num' }, num(c.tc?.days == null ? tc.days : tc.days, 2)) : k({ path: `tc/${key}`, value: tc[key], digits: 2, label: name, ph: '0' })), h('td', { class: 'r num' }, own ? null : k({ path: `tc/${key}_zone`, value: tc[`${key}_zone`], digits: 2, label: `${name} ${t('sheet.zone')}`, ph: '0' })), h('td', { class: 'c v r num' }, from == null ? '—' : stamp(from, tz)), h('td', { class: 'c v r num' }, to == null ? '—' : stamp(to, tz)))
  return [
    h('div', { class: 'halves' },
      h('section', { class: 'sec', id: 'hired' }, h('header', {}, h('h2', {}, t('sheet.hired'))), h('div', { class: 'lines tall' },
        row(t('sheet.hire_day'), k({ path: 'hire', value: b.hire, label: t('sheet.hire_day'), ph: '0', cls: 'boxed' })), row(t('pnl.address'), pct_('hire_comm', b.hire_comm, t('pnl.address'))), row(t('pnl.ballast_bonus'), amt('ballast_bonus', b.ballast_bonus, t('pnl.ballast_bonus'))),
        row(t('pnl.hold'), amt('hold', b.hold, t('pnl.hold'))), h('button', { type: 'button', id: 'cost-comms', disabled: ro, onclick: () => openCosts('comms') }, h('span', {}, t('pnl.comms')), h('span', { class: 'num' }, num(c.expenses.comms))))),
      h('section', { class: 'sec', id: 'let' }, h('header', {}, h('h2', {}, t('sheet.let')), h('span', { class: 'gap' }), !ro && h('button', { class: 'btn small', type: 'button', id: 'add-step', disabled: steps.length >= 6, onclick: () => addRow('steps') }, svg('plus', 14), t('sheet.add_step'))),
        h('div', { class: 'lines tall two-col' },
          row(t('sheet.account'), text('tc/account', tc.account, t('sheet.account'))), row(t('sheet.for_days'), k({ path: 'tc/days', value: tc.days, label: t('sheet.for_days'), ph: '0', cls: 'boxed' })),
          row(t('sheet.delivery'), text('tc/delivery', tc.delivery, t('sheet.delivery'), ports)), row(t('sheet.redelivery'), text('tc/redelivery', tc.redelivery, t('sheet.redelivery'), ports)),
          row(t('pnl.address'), pct_('tc/address', tc.address, `${t('sheet.let')} ${t('pnl.address')}`)), row(t('pnl.broker'), pct_('tc/broker', tc.broker, `${t('sheet.let')} ${t('pnl.broker')}`)),
          row(t('pnl.ballast_bonus'), amt('tc/bonus', tc.bonus, `${t('sheet.let')} ${t('pnl.ballast_bonus')}`)), row(t('pnl.hold'), amt('tc/hold', tc.hold, `${t('sheet.let')} ${t('pnl.hold')}`)), row(t('sheet.comms_30'), amt('tc/comms', tc.comms, `${t('sheet.let')} ${t('sheet.comms_30')}`))),
        h('div', { class: 'sheet gap-top' }, h('table', { class: 'steps', 'aria-label': t('sheet.steps') }, h('thead', {}, h('tr', {}, h('th', { class: 'r' }, t('sheet.hire_day')), h('th', { class: 'r' }, t('sheet.for_days')), h('th', { class: 'r' }, t('sheet.until')), h('th', { 'aria-label': t('act.more') }))), h('tbody', {}, steps.map(stepRow)))))),
    section('route', t('sheet.route'), [h('b', { class: 'num total-days' }, t('sheet.days_n', { n: num(c.days, 2) })), h('span', { class: 'gap' }), utcButton()],
      h('div', { class: 'days', 'aria-hidden': 'true' }, [['b', tc.before], ['l', tc.days], ['b', tc.after]].filter(([, d]) => d > 0).map(([cls, d]) => h('i', { class: cls, style: `flex:${d}` }))),
      h('div', { class: 'sheet', id: 'route-sheet' }, h('table', { class: 'tc-route', 'aria-label': t('sheet.route') }, h('thead', {}, h('tr', {}, h('th', {}, t('sheet.part')), h('th', { class: 'r' }, t('sheet.days')), h('th', { class: 'r', title: t('sheet.zone') }, t('sheet.zone')), h('th', { class: 'r' }, t('sheet.from')), h('th', { class: 'r' }, t('sheet.until')))),
        h('tbody', {},
          h('tr', {}, h('td', { class: 'v' }, h('div', { class: 'port-in' }, h('b', {}, t('leg.start')), start && k({ path: `legs/${start.id}/port`, value: start.port, kind: 'text', label: t('sheet.port_of', { type: t('leg.start') }), list: ports, ph: t('sheet.port'), cls: 'boxed' }))), h('td', { class: 'na', colspan: 3 }), h('td', { class: 'r num' }, whenCell({ path: 'start', value: b.start, tz, label: t('sheet.start_at'), ph: t('sheet.start_at') }))),
          seg('before', tc.before, t('sheet.before'), b.start, c.tc?.start), seg('days', tc.days, `${t('sheet.let_time')} · ${tc.delivery || '—'} → ${tc.redelivery || '—'}`, c.tc?.start, c.tc?.end, true), seg('after', tc.after, t('sheet.after'), c.tc?.end, null)),
        h('tfoot', {}, h('tr', {}, h('td', { class: 'v' }, t('sheet.margin_sea')), h('td', { class: 'r num' }, k({ path: 'margin_sea', value: b.margin_sea, digits: 2, label: t('sheet.margin_sea'), ph: '0' })), h('td', { colspan: 3 })))))),
  ]
}

// ---------- costs, fuel and the result ----------
/** The lines of the running costs, and the window behind each. */
function costLines(v) {
  const e = v.calc.expenses
  return [['charge', e.charge], ['bunker', e.bunker], ['comm', e.address + e.broker], e.tax ? ['tax', e.tax] : null, ['laytime', e.des - e.dem], ['liner', e.liner], ['comms', e.comms], ['hold', e.hold], ['other', e.ballast_bonus + e.routing + e.emission + e.other]].filter(Boolean)
}
const openCost = (key) => key === 'charge' ? openCharge() : key === 'bunker' ? openStock() : openCosts(key)
const headed = (title, tools, ...body) => h('section', {}, h('header', { class: 'small-head' }, h('h2', {}, title), h('span', { class: 'gap' }), tools), body)
function costsBox(v) {
  return headed(t('pnl.opex'), null, h('div', { class: 'lines' }, costLines(v).map(([key, x]) => {
    const inside = [h('span', {}, t(`pnl.${key}`)), fig(`cost-${key}`, paren(x))]
    return v.readonly ? h('div', {}, inside) : h('button', { type: 'button', id: `cost-${key}`, 'aria-haspopup': 'dialog', onclick: () => openCost(key) }, inside)
  }), h('div', { class: 'sum' }, h('span', {}, t('pnl.opex')), fig('opex', num(v.calc.opex)))))
}
function fuelBox(v) {
  const own = v.body.stock?.use
  return headed(t('pnl.bunker'), v.kind !== 'tc' && btn(t('wins.stock'), openStock, 'small quiet', { id: 'open-stock' }), h('div', { class: 'sheet' }, h('table', { class: 'fuels', 'aria-label': t('pnl.bunker') },
    h('thead', {}, h('tr', {}, h('th', {}, t('sheet.fuel')), h('th', { class: 'r' }, t('sheet.price')), h('th', { class: 'r' }, t('sheet.used')), h('th', { class: 'r' }, t('sheet.amount')))),
    h('tbody', {}, v.calc.fuels.map((f) => h('tr', {}, h('td', { class: 'v' }, f.fuel), own ? h('td', { class: 'c v r num' }, num(f.price)) : h('td', { class: 'r num' }, k({ path: `prices/${f.fuel}`, value: v.body.prices[f.fuel] ?? null, label: `${f.fuel} ${t('sheet.price')}`, ph: t('sheet.write') })), h('td', { class: 'c v r num' }, num(f.used)), h('td', { class: 'c v r num' }, fig(`fuel-${f.fuel}`, num(f.amount)))))))),
  own && h('p', { class: 'dim tip' }, t('sheet.stock_price')))
}
function resultBox(v) {
  const c = v.calc, b = v.body, put_ = (label, node) => h('div', {}, h('span', {}, label), h('span', { class: 'r num put' }, node)), line = (key, x) => h('div', {}, h('span', { class: 'dim' }, t(`pnl.${key}`)), fig(key, num(x)))
  const relet = v.kind === 'relet'
  return headed(t('sheet.result'), !v.readonly && btn(t('sheet.currency', { cur: b.currency }), openCurrency, 'small quiet', { id: 'open-currency' }), h('div', { class: 'lines' },
    v.kind === 'voyage' && [put_(t('sheet.hire_day'), k({ path: 'hire', value: b.hire, label: t('sheet.hire_day'), ph: '0', cls: 'boxed' })), put_(t('sheet.hire_comm'), k({ path: 'hire_comm', value: b.hire_comm, kind: 'pct', label: t('sheet.hire_comm'), ph: '0%', cls: 'boxed' }))],
    line('revenue', c.revenue), !relet && [line('opex', c.opex), line('op_profit', c.op_profit), h('div', {}, h('span', { class: 'dim' }, t('sheet.hire_total')), fig('hire', num(c.hire)))], relet && line('cost', c.cost),
    h('div', { class: 'earn' }, h('span', {}, t('pnl.profit'), ' ', h('span', { class: 'dim' }, b.currency)), fig('profit', num(c.profit), tone(c.profit)))))
}
const minus = (a, b) => a == null && b == null ? null : (a ?? 0) - (b ?? 0)
/** Two sides and what lies between them. `total`: the last column is what is left. */
function twoSides(label, names, get, give, total) {
  const cell_ = (x) => h('td', { class: 'c v r num' }, num(x))
  return h('div', { class: 'sheet' }, h('table', { class: 'sides', 'aria-label': label }, h('thead', {}, h('tr', {}, h('th', {}), names.map((n) => h('th', { class: 'r', scope: 'col' }, t(n))))),
    h('tbody', {}, [[get[0], get[1]], [give[0], give[1]]].map(([name, xs]) => h('tr', {}, h('th', { class: 'rowhead', scope: 'row' }, name), xs.map(cell_))), h('tr', { class: 'gap-row' }, h('th', { class: 'rowhead', scope: 'row' }, t('pnl.gap')), get[1].map((x, n) => { const d = minus(x, give[1][n]); return h('td', { class: `v r num ${total && n === get[1].length - 1 ? tone(d) : ''}` }, signed(d)) })))))
}
function moneyPart(v) {
  const c = v.calc
  if (v.kind === 'relet') {
    const r = c.relet ?? { in: {}, out: {} }, keys = ['freight', 'comm', 'tax', 'liner', 'laytime', 'net'], names = ['pnl.freight', 'pnl.comm', 'pnl.tax', 'pnl.liner', 'pnl.laytime', 'sheet.net']
    const side = (x) => keys.map((key) => ['comm', 'tax', 'liner'].includes(key) && x[key] ? -x[key] : x[key])
    return h('div', { class: 'halves wide-left' }, headed(t('sheet.both_sides'), !v.readonly && btn(t('sheet.other_money'), () => openCosts('other'), 'small quiet', { id: 'cost-other' }), twoSides(t('sheet.both_sides'), names, [t('sheet.get'), side(r.in)], [t('sheet.give'), side(r.out)], true)), resultBox(v))
  }
  if (v.kind === 'tc') {
    const x = c.tc ?? { in: {}, out: {} }, zero = (n) => n ?? 0
    const get = [x.out.hire, -zero(x.out.comm), x.out.bonus, x.out.hold, x.out.comms, null], give = [x.in.hire, null, x.in.bonus, x.in.hold, x.in.comms, x.out.bunker]
    return [h('section', { class: 'sec' }, h('header', { class: 'small-head' }, h('h2', {}, t('sheet.both_sides')), h('span', { class: 'gap' }), !v.readonly && btn(t('sheet.other_money'), () => openCosts('other'), 'small quiet', { id: 'cost-other' })),
      twoSides(t('sheet.both_sides'), ['pnl.hire', 'pnl.comm', 'pnl.ballast_bonus', 'pnl.hold', 'pnl.comms', 'pnl.bunker'], [t('sheet.let'), get], [t('sheet.hired'), give], false)), h('div', { class: 'halves' }, fuelBox(v), resultBox(v))]
  }
  return h('div', { class: 'three' }, costsBox(v), fuelBox(v), resultBox(v))
}

// ---------- the note ----------
/** A long text of the body. It saves when the person leaves it, as a cell does. */
function longField(props, path) {
  const field = h('textarea', { maxlength: 4000, ...props })
  let held = field.value
  leaving(field, path, (x) => { if (x !== held) { held = x; setCell(x, path).catch(sayError) } })
  return field
}
function notePart(v) {
  const b = v.body, open = SH.note ?? false, clash = CLASH.get('note')
  const field = open && longField({ class: 'field broad', rows: 5, 'aria-label': t('sheet.note'), readOnly: v.readonly, value: b.note ?? '' }, 'note')
  return h('section', { class: 'sec note-part' },
    h('button', { class: 'fold', type: 'button', id: 'note', 'aria-expanded': open, onclick: () => { SH.note = !open; redraw(); if (!open) document.querySelector('.note-part textarea')?.focus() } }, svg(open ? 'down' : 'right', 14), h('h2', {}, t('sheet.note')), !open && h('span', { class: 'dim clip' }, b.note)),
    open && h('div', { 'data-id': 'note' }, field, clash && h('div', { class: 'note' }, h('span', {}, t('sheet.note_clash')), btn(t('act.keep_theirs'), () => { CLASH.delete('note'); redraw() }, 'small'), btn(t('act.keep_mine'), () => setCell(clash.mine, 'note', true).catch(sayError), 'small main')),
      h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: b.note_on_paper, disabled: v.readonly, onchange: (e) => setCell(e.target.checked, 'note_on_paper').catch(sayError) }), t('sheet.note_on_paper'))))
}

// ---------- what is earned ----------
const checkText = (c) => t(c.key, { ...c.vars, ...(c.vars?.tons ? { tons: local(String(c.vars.tons)) } : {}), ...(canalKey(c.vars?.canal) ? { canal: t(`canal.${canalKey(c.vars.canal)}`) } : {}) })
/** Goes to the cell a check is about, opening what hides it. */
function toCell(path) {
  if (!path) return
  const [list, id, key] = path.split('/')
  if (list === 'stock') return openStock()
  if (list === 'vessel') SH.ship = true
  if (NARROW.matches && (list === 'cargo' || list === 'legs')) SH.cards.add(`${list === 'cargo' ? 'cargo' : 'route'}-sheet-${id}`)
  redraw()
  // This one is a choice in the menu of the row.
  const more = key === 'zone_port' && document.querySelector(`#route-sheet [data-id="${CSS.escape(id)}"] .icon[aria-haspopup="menu"]`)
  if (more) { more.scrollIntoView({ block: 'center' }); return setTimeout(() => { more.click(); byId('zone-port')?.focus() }) }
  const box = document.querySelector(`#app [data-id="${CSS.escape(key === 'zone_port' ? id : path)}"]`), to = box?.matches('tr, .item') ? box : box?.querySelector('.in')
  if (to) { to.scrollIntoView({ block: 'center', inline: 'center' }); to.focus?.() } else if (/^legs\/[^/]+\/charge/.test(path)) openCharge(id)
}
function checksMenu(v, anchor) {
  menu(anchor, v.checks.flatMap((c) => {
    const canal = c.key === 'check.no_canal_row' && canalKey(c.vars?.canal), leg = c.path?.split('/')[1]
    return [[checkText(c), () => toCell(c.path), { icon: 'warn' }], ...(canal && leg && !v.readonly ? [[t('sheet.add_canal_row', { canal: t(`canal.${canal}`) }), () => run(() => change('doc.canal_row', { leg, canal })), { icon: 'plus' }]] : [])]
  }))
}
function lockButton(v, what) {
  const on = v.body.lock?.what === what
  if (v.kind !== 'voyage' || v.readonly) return null
  const value = what === 'profit' ? v.calc.profit : v.calc.daily, name = t(on ? 'sheet.unlock' : 'sheet.lock', { name: t(`pnl.${what}`) })
  return h('button', { class: `lock${on ? ' on' : ''}`, type: 'button', id: `lock-${what}`, 'aria-pressed': on, 'aria-label': name, title: on ? name : t('sheet.lock_hint', { name: t(`pnl.${what}`) }), disabled: value == null, onclick: () => run(() => setCell(on ? null : { what, value }, 'lock')) }, svg(on ? 'lock' : 'unlock', 13))
}
const SHARE_COLOR = { hire: '--hire', bunker: '--fuel', charge: '--port-day', comm: '--fee' }
function morePanel(v) {
  const c = v.calc, one = (key, text) => h('div', {}, h('small', { class: 'dim' }, t(`sheet.${key}`)), h('b', { class: 'num' }, text))
  const shares = (c.shares ?? []).filter((s) => s.amount)
  return h('div', { class: 'plus-panel', id: 'result-more', role: 'region', 'aria-label': t('sheet.more') },
    h('div', { class: 'plus-nums' }, one('day_revenue', num(c.day_revenue)), one('day_cost', num(c.day_cost)), one('day_profit', num(c.day_profit)), one('margin', pct(c.margin, 2)), one('ton_profit', num(c.ton_profit)), one('ton_cost', num(c.ton_cost)), c.daily_off != null && one('daily_off', num(c.daily_off))),
    shares.length > 0 && h('div', { class: 'mix' }, h('div', { class: 'share-bar', 'aria-hidden': 'true' }, shares.filter((s) => s.pct > 0).map((s) => h('i', { style: `flex:${s.pct};background:var(${SHARE_COLOR[s.key] ?? '--other'})` }))),
      h('ul', {}, shares.map((s) => h('li', {}, h('span', { class: 'key', style: `--k:var(${SHARE_COLOR[s.key] ?? '--other'})` }, t(`pnl.${s.key}`)), h('span', { class: 'num dim' }, num(s.amount)), h('b', { class: 'num' }, pct(s.pct)))))))
}
function resultStrip(v) {
  const c = v.calc, n = v.checks.length
  const box = (cls, label, node) => h('div', { class: cls }, h('small', {}, label), node)
  return [SH.more && morePanel(v), h('div', { class: 'strip', id: 'strip' },
    box('days-box', t('pnl.days'), fig('s-days', num(c.days, 2))), box('less', t('pnl.revenue'), fig('s-revenue', num(c.revenue))), box('less', t(v.kind === 'relet' ? 'pnl.cost' : 'pnl.opex'), fig('s-opex', num(v.kind === 'relet' ? c.cost : c.opex))),
    h('div', { title: t('sheet.daily_hint') }, h('small', {}, t('pnl.daily'), lockButton(v, 'daily')), fig('s-daily', num(c.daily))),
    h('div', { class: 'big' }, h('small', {}, t('pnl.profit'), ' ', v.body.currency, lockButton(v, 'profit')), fig('s-profit', num(c.profit), tone(c.profit))),
    h('span', { class: 'gap' }),
    h('button', { class: `btn quiet small checks-btn${n ? ' some' : ''}`, type: 'button', id: 'open-checks', disabled: !n, 'aria-haspopup': n ? 'menu' : null, title: n ? null : t('sheet.checks_none'), 'aria-label': n ? t('sheet.checks_n', { n }) : t('sheet.checks_none'), onclick: (e) => checksMenu(v, e.currentTarget) }, svg(n ? 'warn' : 'check', 15), h('span', { class: 'words' }, t('sheet.checks')), n > 0 && h('b', { class: 'num' }, n)),
    h('button', { class: 'btn quiet small', type: 'button', id: 'more-result', 'aria-expanded': SH.more, 'aria-label': t('sheet.more'), onclick: () => { SH.more = !SH.more; redraw() } }, h('span', { class: 'words' }, t('sheet.more')), svg(SH.more ? 'down' : 'up', 14)))]
}

screen('sheet', {
  async load(rest) {
    if (rest[3] === 'terms') return opened(await call('doc.get', { doc: `milestone:${rest[2]}` }))
    if (rest[1] === 'terms') return call('doc.get', { doc: `voyage:${rest[0]}` })
    if (rest[1]) return call('options.get', { id: Number(rest[1]) })
    const { rows } = await call('estimates.list', { q: '', days: null, sort: 'updated', desc: true, offset: 0, limit: PAGE })
    const row = rows.find((r) => r.id === Number(rest[0]))
    if (!row) throw new Error('error.gone')
    return call('options.get', { id: row.main.id })
  },
  draw(v) {
    if (SH.doc !== v.doc || SH.turn !== turnNo) { Object.assign(SH, { doc: v.doc, turn: turnNo, seq: v.seq, ship: null, note: null, naming: false }); SH.last.clear() }
    const done = v.voyage?.state === 'done' && h('div', { class: 'note' }, svg('lock', 15), h('span', {}, t('sheet.done_voyage')), h('span', { class: 'gap' }), btn(t('sheet.reopen'), () => run(async () => { await call('voyages.reopen', { id: v.voyage.id }); await refresh() }), 'small', { id: 'reopen' }))
    return [sheetHead(v), v.estimate && optionTabs(v), h('div', { class: 'scroll', id: 'sheet' }, done, shipPart(v), v.kind === 'tc' ? tcParts(v) : [cargoPart(v), routePart(v)], moneyPart(v), notePart(v)), resultStrip(v)]
  },
})

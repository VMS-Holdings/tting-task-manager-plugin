// The tables of the form and what stands on each tab, except the installments.
const ctNewId = () => `n${Date.now().toString(36)}${Math.random().toString(36).slice(2, 7)}`
/** What a new row begins with. */
const CT_BLANK = {
  comms: () => ({ name: '', address: false, rate: null, unit: null, how: 'deduct', from: null, to: null, note: '' }),
  hire: () => ({ rate: null, unit: ctRows('hire').at(-1)?.unit ?? 'day', from: null, to: null, own_from: false, own_to: false, note: '', ext: null }),
  extras: () => ({ name: '', unit: 'lump', amount: null, comm: false, from: null, to: null, on: 'first', note: '' }),
  fuels: () => ({ name: '', del_est: null, del_act: null, red_est: null, red_act: null, del_price: null, red_price: null }),
  sea: () => ({ speed: null, state: 'laden', fuels: [] }), stay: () => ({ what: 'load', fuels: [] }),
  notices: (at) => ({ at, days: null, date: null, name: '', send: true, sent: null }),
  extensions: () => ({ n: null, unit: 'month', rate: null, rate_unit: 'day', start: null, end: null, own_start: false, own_end: false, deadline: null, remind: '30', note: '', state: 'open', told: null, kept: null }),
  purchases: () => ({ what: 'right', deadline: null, price_date: null, price: null, currency: CT.doc.currency || 'USD', told: null, remind: '30', note: '', state: 'open' }),
  ports: (way) => ({ way: way ?? 'load', port: '', berth: '', cargo: CT.doc.cargo ?? '', qty: null, rate: null, terms: '', turn: null }), options: (way) => CT_BLANK.ports(way),
  freight: () => ({ load: '', dis: '', cargo: '', unit: 'ton', rate: null, note: '' }), surcharges: () => ({ what: 'other', name: '', unit: 'lump', amount: null, note: '' }), claims: () => ({ who: '', days: null, from: '' }),
  cargoes: () => ({ name: '' }), ship_types: () => ({ name: '' }), noms: () => ({ name: '', due: null, start: null, important: false, note: '' }),
}
/** What a copy of a row does not take along: what happened to the first one. */
const CT_ALONE = { extensions: { state: 'open', told: null, kept: null }, purchases: { state: 'open', told: null }, notices: { sent: null }, hire: { ext: null } }

const ctTouch = () => { ctCalcSoon(); drawAround(ctDrawBody); ctPaint() }
function ctAddRow(list, row, at = null) {
  const rows = ctRows(list)
  const made = { id: ctNewId(), ...row }
  CT.doc[list] = at == null ? [...rows, made] : [...rows.slice(0, at), made, ...rows.slice(at)]
  ctTouch()
  const line = document.querySelector(`#ct-body tr[data-id="${made.id}"]`)
  line?.querySelector('input:not([type=checkbox]), select')?.focus()
  line?.scrollIntoView({ block: 'nearest' })
}
const ctUsed = (list, id) => list === 'extensions' && !CT.fresh && ctRows(list, CT.base).some((r) => r.id === id && r.state === 'used')
function ctDropRow(list, id) {
  if (ctUsed(list, id)) return say(t('error.option_kept'), { error: true, ms: 7000 })
  CT.doc[list] = ctRows(list).filter((r) => r.id !== id)
  for (const at of [...CT.bad.keys()]) if (at.startsWith(`${list}/${id}`)) CT.bad.delete(at)
  ctTouch()
  byId(`add-${list}`)?.focus()
}
function ctRowMenu(by, list, row, more = []) {
  const at = ctRows(list).findIndex((r) => r.id === row.id)
  menu(by, [
    ...more,
    { text: t('act.insert'), icon: 'up', run: () => ctAddRow(list, CT_BLANK[list](row.way ?? row.at), at) },
    { text: t('act.copy_row'), icon: 'doc', run: () => ctAddRow(list, { ...ctClone(row), ...CT_ALONE[list], id: ctNewId() }, at + 1) },
    { text: t('act.remove_row'), icon: 'x', danger: true, run: () => ctDropRow(list, row.id) },
  ], { right: true })
}
const ctCols = {
  text: (key, w, o = {}) => ({ key, w, type: 'text', ...o }), num: (key, w = 96, o = {}) => ({ key, w, type: 'num', ...o }), pick: (key, w = 92, o = {}) => ({ key, w, type: 'pick', ...o }), day: (key, w = 104, o = {}) => ({ key, w, type: 'day', ...o }),
  stamp: (key, w = 136, o = {}) => ({ key, w, type: 'stamp', ...o }), tick: (key, w = 70, o = {}) => ({ key, w, type: 'bool', ...o }), auto: (label, w, read, o = {}) => ({ label, w, read, ...o }), cell: (label, w, draw, o = {}) => ({ label, w, draw, ...o }),
}
/**
 * A list of the terms as a table. `cols`: a field of the row with its type, `read` for what follows from the terms, `draw` for anything
 * else. `where` takes a part of the rows, and `blank` is what tells it to a new one.
 */
function ctTable(list, cols, { title = t(`f.${list}`), where = () => true, blank, head = [], none = null, addText = t('act.add_row'), more = () => [], tone = () => '', id = list, tail = null } = {}) {
  const locked = ctLocked(list)
  const rows = ctRows(list).filter(where)
  const wrong = h('p', { class: 'wrong', role: 'alert', hidden: true })
  const paint = () => {
    const hit = [...CT.bad].find(([at]) => at === list || rows.some((r) => at.startsWith(`${list}/${r.id}`)) || (at.startsWith(`${list}/`) && !ctRows(list).some((r) => at.startsWith(`${list}/${r.id}`))))
    const now = document.activeElement
    const hide = !hit || (TYPED.field === now && now?.dataset?.at === hit[0])
    wrong.hidden = hide
    wrong.textContent = hide ? '' : `${ctName(hit[0])}: ${t(`bad.${hit[1]}`)}`
  }
  paint()
  CT.paints.push(paint)
  const heading = (c) => c.label ?? ctName(`${list}/x/${c.key}`, true)
  const row = (r) => {
    const open = (e) => { if (locked || (e.target.matches?.('input, textarea') && e.target === document.activeElement && getSelection()?.toString())) return; e.preventDefault(); ctRowMenu(line.querySelector('.rowmenu'), list, r, more(r)) }
    const line = h('tr', { 'data-id': r.id, class: tone(r), oncontextmenu: open }, cols.map((c) => {
      const at = `${list}/${r.id}/${c.key}`
      if (c.draw) return h('td', { class: c.cls }, c.draw(r))
      if (c.read) return h('td', { class: `auto ${c.cls ?? 'num'}` }, ctAuto(() => c.read(r)))
      const n = ctRows(list).indexOf(r) + 1
      return h('td', { class: c.type === 'bool' ? 'tickcell' : null }, ctInput(at, c.type, { ...c, label: `${heading(c)} ${comma(n)}` }))
    }), !locked && h('td', { class: 'menucell' }, icoBtn('more', `${t('act.more')} ${comma(ctRows(list).indexOf(r) + 1)}`, (e) => ctRowMenu(e.currentTarget, list, r, more(r)), { class: 'icon rowmenu', 'aria-haspopup': 'menu' })))
    return line
  }
  return h('section', { class: 'part', id: `part-${id}`, 'data-part': list },
    title && h('header', {}, h('h3', {}, title), locked && ctLockMark(), h('span', { class: 'gap' }), head),
    rows.length > 0 ? h('div', { class: 'box' }, h('table', { class: 'grid' }, h('thead', {}, h('tr', {}, cols.map((c) => h('th', { class: (c.type === 'num' || c.type === 'int' || (c.read && !c.cls)) ? 'num' : c.type === 'bool' ? 'tickcell' : null, style: `min-width:${c.w}px` }, heading(c))), !locked && h('th', { style: 'width:36px' }, h('span', { class: 'only' }, t('act.more'))))), h('tbody', {}, rows.map(row)), tail))
      : none && h('p', { class: 'sub ct-none' }, none),
    wrong,
    !locked && h('button', { type: 'button', class: 'btn quiet small add', id: `add-${id}`, onclick: () => ctAddRow(list, CT_BLANK[list](blank)) }, svg('plus', 14), addText))
}
const ctPart = (title, ...inner) => h('section', { class: 'part' }, title && h('header', {}, h('h3', {}, title)), inner)
const ctFields = (...inner) => h('div', { class: 'fields' }, inner)

// ---------- fields that stand on more than one tab ----------
const ctDays = (n) => (n == null || n === '' ? '' : t('ct.days', { n: num(n) }))
const ctBasics = {
  vessel: () => ctField('vessel', 'text', { suggest: 'vessel' }),
  party: () => ctField('party', 'text', { suggest: 'party' }),
  no: () => ctField('#no', 'text', { max: 60, hint: CT.fresh ? t('ct.no_auto') : null }),
  side: () => ctField('#side', 'pick', { after: () => drawAround(ctDraw) }),
  cp: () => ctField('cp_date', 'day'),
  laycan: () => ctField('laycan/from', 'stamp', { label: t('f.laycan'), tag: t('clock.local'), trim: true, with: ['laycan/to', 'end', { trim: true }] }),
  narrow: () => ctField('laycan/narrow_from', 'stamp', { label: t('report.narrowed'), tag: t('clock.local'), trim: true, with: ['laycan/narrow_to', 'end', { trim: true }], below: ctAuto(() => (CT.calc.narrow_out ? t('ct.narrow_out') : ''), { class: 'sub narrow-out', role: 'status' }) }),
  currency: () => ctField('currency', 'text', { max: 3, cls: 'short' }),
  coordinator: () => ctField('coordinator', 'text', { suggest: 'staff' }),
  area: () => ctField('area', 'text'),
}
const ctCommCols = () => [
  ctCols.text('name', 176, { suggest: 'broker' }), ctCols.num('rate', 90), ctCols.pick('unit', 92), ctCols.pick('how', 126), ctCols.tick('address', 76),
  ...(CT.view.kind === 'tc' ? [ctCols.stamp('from'), ctCols.stamp('to')] : []), ctCols.text('note', 120, { max: 8000 }),
]

// ---------- time charter ----------
function ctTabTc() {
  const { doc } = CT
  const zones = ctZones()
  const line = (port) => h('tr', { 'data-id': port },
    h('th', { scope: 'row' }, t(`f.${port}`)),
    h('td', {}, ctInput(`${port}/port`, 'text', { suggest: 'port' })),
    h('td', {}, ctInput(`${port}/tz`, 'pick', { options: zones(doc[port]?.tz), after: () => { drawAround(ctDraw) } })),
    ['est', 'proj', 'act'].map((x) => h('td', { class: x === 'proj' ? 'est' : null }, ctInput(`${port}/${x}`, 'stamp'))),
    h('td', { class: 'auto num' }, ctAuto(() => { const d = CT.calc.diff?.[port]; return d == null ? '' : t('ct.hours', { n: ctQty(d) }) })),
    h('td', {}, ctInput(`${port}/note`, 'text', { max: 8000 })))
  const none = (text) => h('td', { class: 'off' }, h('span', { class: 'only' }, text))
  const span = (x) => h('tr', { 'data-id': x }, h('th', { scope: 'row' }, t(`basis.${x}`)),
    h('td', {}, ctInput(`period/${x}`, 'num')), h('td', {}, ctInput(`period/${x}_unit`, 'pick')),
    x === 'min' ? h('td', {}, ctInput('period/less', 'num')) : none(t('act.none')), x === 'max' ? h('td', {}, ctInput('period/more', 'num')) : none(t('act.none')),
    h('td', { class: 'withmark' }, h('span', { class: 'tag' }, t(x === 'min' ? 'ct.first' : 'ct.last')), ctInput(`period/${x === 'min' ? 'first' : 'last'}`, 'stamp'), ctHeld(`period/${x === 'min' ? 'first' : 'last'}`)))
  const head = (labels) => h('thead', {}, h('tr', {}, labels.map(([text, w, cls]) => h('th', { class: cls, style: `min-width:${w}px` }, text))))
  return [
    ctPart(null, ctFields(ctBasics.vessel(), ctBasics.party(), ctBasics.no(), ctBasics.side(), ctBasics.cp(), ctField('form', 'text'), ctBasics.laycan(), ctBasics.narrow(), h('div', { class: 'field ticks' }, ctCheck('laycan/firm', t('f.laycan_firm'))))),
    ctPart(t('report.handing'), h('div', { class: 'box', id: 'part-handing' }, h('table', { class: 'grid' },
      head([[t('report.what'), 44], [t('report.port'), 100], [t('ct.zone'), 138], ...['est', 'proj', 'act'].map((x) => [`${t(`report.${x}`)}${CT.clock === 'local' ? '' : ` · ${t('clock.gmt')}`}`, 138]), [t('ct.diff'), 62, 'num'], [t('f.note'), 80]]), h('tbody', {}, line('delivery'), line('redelivery')))),
      ctWrongs(['delivery', 'redelivery']), CT.clock === 'local' && ['delivery', 'redelivery'].some((p) => !doc[p]?.tz) && h('p', { class: 'sub ct-none' }, t('ct.need_zone'))),
    ctPart(t('f.period'), h('div', { class: 'box', id: 'part-period' }, h('table', { class: 'grid' },
      head([[t('report.what'), 56], [t('f.period'), 80, 'num'], [t('f.unit'), 84], [t('f.period_less'), 74, 'num'], [t('f.period_more'), 74, 'num'], [t('ct.first_last'), 240]]), h('tbody', {}, span('min'), span('max')))),
      ctWrongs(['period']),
      h('div', { class: 'fields after' }, ctField('period/basis', 'pick', { after: () => { ctTouch() } }), doc.period?.basis === 'custom' && ctField('period/basis_days', 'num'),
        h('div', { class: 'field' }, h('span', {}, t('f.redelivery_est')), h('p', { class: 'readout' }, ctAuto(() => { const v = CT.calc.est; const z = ctZone('redelivery/est'); return v ? (z ? ctToLocal(v, z) : v) : t(CT.calc.basis_why ?? 'ct.empty') }))))),
    ctPart(null, ctFields(ctBasics.currency(), ctBasics.coordinator(), ctBasics.area())),
  ]
}
/** The lock of a day the person set, which gives it back to the terms. */
function ctHeld(at) {
  const b = icoBtn('lock', t('ct.give_back'), () => { ctSet(at, null); byId(ctId(at))?.focus() })
  const paint = () => { b.hidden = !ctValue(at).held || ctLocked(at) }
  paint()
  CT.paints.push(paint)
  return b
}
/** What is wrong in fields that stand in a table of their own. */
function ctWrongs(names) {
  const el = h('p', { class: 'wrong', role: 'alert', hidden: true })
  const paint = () => {
    const now = document.activeElement
    const hit = [...CT.bad].find(([at]) => names.includes(at.split('/')[0]) && !(TYPED.field === now && now?.dataset?.at === at))
    el.hidden = !hit
    el.textContent = hit ? `${ctName(hit[0])}: ${t(`bad.${hit[1]}`)}` : ''
  }
  paint()
  CT.paints.push(paint)
  return el
}
let CT_ZONES = null
const ctZones = () => {
  CT_ZONES ??= (() => { try { return Intl.supportedValuesOf('timeZone') } catch { return [] } })()
  return (now) => [['', t('ct.no_zone')], ...(now && !CT_ZONES.includes(now) ? [[now, now]] : []), ...CT_ZONES.map((z) => [z, z.replaceAll('_', ' ').replace(/^([^/]+)\/(.+)$/, '$2 · $1')])]
}

function ctTabHire() {
  const { doc } = CT
  const usual = ['15', '30', 'month']
  const other = !usual.includes(doc.cycle)
  const locked = ctLocked('cycle')
  const cycle = select(other ? 'own' : doc.cycle, [['15', t('ct.days', { n: '15' })], ['30', t('ct.days', { n: '30' })], ['month', t('ct.whole_month')], ['own', t('basis.custom')]], (v) => { ctSet('cycle', v === 'own' ? '10' : v); ctTouch() }, { id: 'f-cycle-pick', 'aria-label': t('f.cycle'), disabled: locked })
  return [
    ctTable('hire', [ctCols.num('rate', 110, { open: true, hint: t('turn.rate_open') }), ctCols.pick('unit', 84), ctCols.stamp('from'), ctCols.stamp('to'), ctCols.auto(t('report.days'), 76, (r) => num(CT.calc.hire?.[r.id]?.days)), ctCols.text('note', 130, { max: 8000 }),
      ctCols.cell(t('ct.from_what'), 90, (r) => (r.ext ? h('span', { class: 'badge' }, t('ct.by_option')) : ctFlag(() => CT.calc.hire?.[r.id]?.note === 'differs' && t('ct.differs'))))], { none: t('turns.need_hire') }),
    ctPart(t('report.billing'), ctFields(
      h('div', { class: 'field' }, h('span', { class: 'flabel' }, t('f.cycle')), other ? h('div', { class: 'pair' }, cycle, ctInput('cycle', 'num', { label: t('ct.cycle_days') })) : cycle, ctWrongs(['cycle'])),
      h('div', { class: 'field' }, h('span', { class: 'flabel' }, t('ct.when_paid')), h('div', {}, segment(doc.advance !== false, [[true, t('f.advance'), { disabled: locked, id: 'adv-yes' }], [false, t('ct.arrears'), { disabled: locked, id: 'adv-no' }]], (v) => { ctSet('advance', v); ctTouch() }, t('ct.when_paid')))),
      ctField('offhire_days', 'num'),
      doc.cycle === 'month' && h('div', { class: 'field ticks' }, ctCheck('natural', t('f.natural'))))),
    ctTable('comms', ctCommCols(), { none: t('ct.none_comms') }),
    ctTable('extras', [ctCols.text('name', 210), ctCols.num('amount', 100), ctCols.pick('unit', 100), ctCols.cell(ctName('extras/x/on', true), 170, (r) => ctOn(r)), ctCols.stamp('from'), ctCols.stamp('to'), ctCols.tick('comm', 96), ctCols.text('note', 120, { max: 8000 })], { none: t('ct.none_extras') }),
  ]
}
/** A mark that comes and goes with what the server works out. */
function ctFlag(read, cls = 'due') {
  const el = h('span', { class: `badge ${cls}` })
  const paint = (light) => { const text = read() || ''; if (el.textContent !== text && light) ctLight(el); el.textContent = text; el.hidden = !text }
  paint()
  CT.paints.push(paint)
  return el
}
/** A lump sum stands in the first installment, the last one, or the one of a day. */
function ctOn(r) {
  const at = `extras/${r.id}/on`
  if (r.unit !== 'lump') return h('span', { class: 'sub pad' }, t('ct.every_turn'))
  const day = r.on && !['first', 'last'].includes(r.on)
  return h('div', { class: 'pair tight' }, select(day ? 'day' : r.on, [['first', t('report.first')], ['last', t('report.last')], ['day', t('ct.on_day')]], (v) => { ctSet(at, v === 'day' ? S.today : v); ctTouch() }, { id: `${ctId(at)}-pick`, 'aria-label': ctName(at), disabled: ctLocked('extras') }), day && ctInput(at, 'day'))
}

function ctTabFuel() {
  const names = [...new Set([...ctRows('fuels').map((f) => f.name), ...['sea', 'stay'].flatMap((l) => ctRows(l).flatMap((r) => (r.fuels ?? []).map((f) => f.name)))].filter(Boolean))].slice(0, 8)
  const burn = (list) => (names.length ? names : ['']).map((name) => ctCols.cell(name ? t('ct.burn', { name }) : t('report.per_day'), 104, (r) => {
    const at = `${list}/${r.id}/fuels`
    const now = () => (ctGet(at) ?? []).find((f) => f.name === name)?.qty
    const el = h('input', { type: 'text', class: 'num', inputmode: 'decimal', id: `${ctId(at)}-${names.indexOf(name)}`, 'data-at': at, 'aria-label': `${name || t('report.per_day')} ${comma(ctRows(list).indexOf(r) + 1)}`, value: num(now()), readOnly: ctLocked(list), maxlength: 20,
      oninput: () => { const n = readNum(el.value); const v = n === undefined ? el.value : n; const had = ctGet(at) ?? []; ctSet(at, v == null ? had.filter((f) => f.name !== name) : had.some((f) => f.name === name) ? had.map((f) => (f.name === name ? { name, qty: v } : f)) : [...had, { name, qty: v }]) },
      onblur: () => { el.value = num(now()) } })
    const paint = () => { const n = (ctGet(at) ?? []).findIndex((f) => f.name === name); const bad = document.activeElement !== el && [...CT.bad.keys()].some((k) => k === at || k.startsWith(`${at}/${n}/`)); if (bad) el.setAttribute('aria-invalid', 'true'); else el.removeAttribute('aria-invalid') }
    paint()
    CT.paints.push(paint)
    return el
  }))
  const q = (key) => ctCols.num(key, 92)
  return [
    ctTable('fuels', [ctCols.text('name', 104, { after: ctTouch }), q('del_est'), q('del_act'), ctCols.auto(t('ct.diff'), 76, (r) => ctQty(CT.calc.fuels?.[r.id]?.del_diff)), q('del_price'), q('red_est'), q('red_act'), ctCols.auto(t('ct.diff'), 76, (r) => ctQty(CT.calc.fuels?.[r.id]?.red_diff)), q('red_price')], { none: t('ct.none_fuels') }),
    h('div', { class: 'field ticks after' }, ctCheck('fuel_in_hire', t('f.fuel_in_hire'))),
    ctTable('sea', [ctCols.pick('state', 96), ctCols.num('speed', 90), ...burn('sea')], { none: t('ct.none_sea') }),
    ctTable('stay', [ctCols.pick('what', 150), ...burn('stay')], { none: t('ct.none_stay') }),
    ctPart(t('report.limits'), ctFields(ctField('limits/wind', 'num', { tag: t('ct.wind') }), ctField('limits/wave', 'num', { tag: t('ct.wave') }), ctField('limits/swell', 'num', { tag: t('ct.wave') }))),
  ]
}

function ctTabNotices() {
  const { doc } = CT
  const side = (at) => {
    const box = h('input', { type: 'text', id: `days-${at}`, placeholder: '20/10/5', maxlength: 60, 'aria-label': `${t(`f.${at}`)} · ${t('ct.notice_days')}`, onkeydown: (e) => { if (e.key === 'Enter') { e.preventDefault(); go_.click() } } })
    const go_ = btn(t('ct.make'), () => ctMakeNotices(at, box, go_), 'small', { id: `make-${at}`, disabled: ctLocked('notices') })
    const rows = ctRows('notices').filter((r) => r.at === at)
    return h('div', { class: 'col' },
      h('div', { class: 'noticebar' }, h('label', { class: 'field' }, h('span', {}, `${t(`f.${at}`)} · ${t('ct.notice_days')}`), h('span', { class: 'join' }, box, go_)), ctField(`follow/${at}`, 'pick', { label: t('ct.follow'), after: ctTouch })),
      ctTable('notices', [
        ctCols.cell(t('ct.done_col'), 62, (r) => {
          const mine = r.send ? 'due_act.sent' : 'due_act.received'
          const at_ = `notices/${r.id}`
          const saved = ctRows('notices', CT.base).some((x) => x.id === r.id)
          const tick = h('input', { type: 'checkbox', id: `sent-${r.id}`, checked: !!r.sent, disabled: ctLocked('notices') || CT.view.template != null, title: r.sent ? dayText(r.sent, true) : null, 'aria-label': `${t(mine)} ${ctNoticeName(r)}`, onchange: async () => {
            if (!saved || CT.fresh) { tick.checked = !!r.sent; return ctSaveFirst() }
            tick.disabled = true
            await ctDo(null, 'notice.sent', { id: CT.id, notice: r.id, on: tick.checked }, t(tick.checked ? 'ct.notice_sent' : 'ct.notice_unsent', { name: ctNoticeName(ctGet(at_) ?? r) }))
          } })
          return tick
        }, { cls: 'tickcell' }),
        { key: 'days', w: 62, type: 'int' }, ctCols.day('date', 100), ctCols.cell(ctName('notices/x/send', true), 84, (r) => select(r.send ? 'send' : 'get', [['send', t('report.send')], ['get', t('report.receive')]], (v) => { ctSet(`notices/${r.id}/send`, v === 'send'); ctTouch() }, { id: `f-notices-${r.id}-send`, 'aria-label': ctName(`notices/${r.id}/send`), disabled: ctLocked('notices') })), ctCols.text('name', 110, { hint: t('ct.notice_auto') }),
        ctCols.cell(t('ct.letter'), 86, (r) => (rows.indexOf(r) >= 0 ? btn(t('ct.write'), () => (ctDirty() ? ctSaveFirst() : openWrite({ id: CT.id, what: 'notice', notice: r.id })), 'small quiet', { 'aria-label': `${t('ct.write')} ${ctNoticeName(r)}`, ...(rows.indexOf(r) === 0 && at === ctFirstNotice() ? { id: 'write-open' } : {}) }) : null)),
      ], { title: t(`f.${at}`), where: (r) => r.at === at, blank: at, id: `notices-${at}`, none: t('ct.none_notices'), tone: (r) => (r.sent ? 'past' : '') }))
  }
  return [h('div', { class: 'ct-two wide' }, side('delivery'), side('redelivery')), h('p', { class: 'sub ct-none' }, t('ct.notice_about'))]
}
const ctFirstNotice = () => (ctRows('notices').some((r) => r.at === 'delivery') ? 'delivery' : 'redelivery')
const ctNoticeName = (r) => r.name || t(`notice_name.${r.at}${r.days ? '' : '_day'}`, { days: r.days ?? 0 })
async function ctMakeNotices(at, box, button) {
  if (ctDirty()) return ctSaveFirst()
  const out = await working(button, () => call('notice.make', { id: CT.id, at, text: box.value }))
  if (!out) return
  if (out.bad?.length) return say(t(`bad.${out.bad[0].key}`), { error: true })
  sayUndo(t('ct.notices_made'), out.undo, refresh)
  await refresh()
}

// ---------- options ----------
function ctTabOptions() {
  const late = (r) => r.state === 'open' && r.deadline && r.deadline < (S?.today ?? '')
  const acts = (list) => ctCols.cell(t('f.status'), 196, (r) => {
    const saved = !CT.fresh && ctRows(list, CT.base).some((x) => x.id === r.id) && CT.view.template == null
    const word = list === 'extensions' ? 'ext' : 'buy'
    const n = comma(ctRows(list).indexOf(r) + 1)
    const set = (state, text) => btn(text, (e) => (list === 'extensions' && state === 'used' ? ctExercise(e.currentTarget, r) : ctOption(e.currentTarget, word, r, state)), 'small', { id: `${state}-${r.id}`, 'aria-label': `${text} ${n}` })
    return h('div', { class: 'acts' }, h('span', { class: `badge ${late(r) ? 'late' : r.state === 'used' ? 'ok' : ''}` }, t(late(r) ? 'option.late' : `option.${r.state}`)),
      saved && !ctLocked(list) && (r.state === 'open' ? [set('used', t('ct.use')), set('declined', t('option.declined'))] : set('open', t('act.undo'))))
  })
  return [
    ctTable('extensions', [ctCols.num('n', 70), ctCols.pick('unit', 88), ctCols.num('rate', 100, { open: true, hint: t('turn.rate_open') }), ctCols.pick('rate_unit', 80), ctCols.day('deadline', 104), acts('extensions'), ctCols.stamp('start'), ctCols.stamp('end'), ctCols.num('remind', 76), ctCols.day('told', 104), ctCols.text('note', 120, { max: 8000 })],
      { none: t('ct.none_ext'), tone: (r) => (r.state === 'open' ? '' : 'past') }),
    ctTable('purchases', [ctCols.pick('what', 90), ctCols.day('deadline', 104), acts('purchases'), ctCols.day('price_date', 104), ctCols.num('price', 120), ctCols.text('currency', 64, { max: 3 }), ctCols.num('remind', 76), ctCols.day('told', 104), ctCols.text('note', 120, { max: 8000 })], { none: t('ct.none_buy'), tone: (r) => (r.state === 'open' ? '' : 'past') }),
  ]
}
async function ctOption(button, word, r, state) {
  if (ctDirty()) return ctSaveFirst()
  await ctDo(button, 'option.set', { id: CT.id, [word]: r.id, state }, t(`ct.option_${state}`))
}
/** What exercising an extension changes is shown first, and agreed to in the same window. */
async function ctExercise(button, r) {
  if (ctDirty()) return ctSaveFirst()
  const id = CT.id
  const look = await working(button, () => call('option.look', { id, ext: r.id }))
  if (!look || CT.id !== id) return
  if (!look.can) return say(typeof raw(look.why ?? '') === 'string' ? t(look.why) : t('error.failed'), { error: true })
  const line = (name, ...value) => h('div', {}, h('dt', {}, name), h('dd', {}, value))
  const change = (was, now) => (was && was !== now ? [h('s', {}, was), ' → ', h('b', {}, now)] : h('b', {}, now ?? ''))
  const yes = btn(t('ct.use'), async () => {
    const out = await working(yes, () => call('option.set', { id, ext: r.id, state: 'used' }))
    if (!out) return
    if (out.bad?.length) return say(t(`bad.${out.bad[0].key}`), { error: true })
    await d.close(true)
    sayUndo(t('ct.option_used'), out.undo, refresh)
    await refresh()
  }, 'main', { id: 'option-yes' })
  const d = dialog({ title: t('card.exercise'), width: 480, body: [h('dl', { class: 'looks' },
    look.adds && line(t('card.adds'), h('b', {}, rateText(look.adds.rate, look.adds.unit)), h('div', { class: 'sub' }, `${look.adds.from ?? ''} – ${look.adds.to ?? ''}`)),
    line(t('f.period_first'), change(look.first_was, look.first)), line(t('card.ends'), change(look.last_was, look.last)),
    look.cuts?.length > 0 && line(t('card.cuts'), look.cuts.map((c) => h('div', {}, `${c.from ?? ''} – `, change(c.to, c.new_to))))), look.locked && h('p', { class: 'sub' }, t('ct.option_held'))], foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), yes] })
}

// ---------- cargo ----------
function ctTabCargo() {
  const coa = CT.view.kind === 'coa'
  const call_ = (way) => [ctCols.text('port', 120, { suggest: 'port' }), ctCols.text('berth', 90), ctCols.text('cargo', 90, { suggest: 'cargo' }), ctCols.num('qty', 90), ctCols.num('rate', 90), ctCols.text('terms', 88), ctCols.num('turn', 80)]
  const mnmx = String(CT.doc.tol).startsWith('MNMX')
  return [
    ctPart(null, ctFields(
      ctField('cargo', 'text', { suggest: 'cargo' }), ctField('qty', 'num', { with: ['unit', 'text', { max: 12 }], pair: 'wide-first' }), ctField('tol_pct', 'num', { label: t('report.tolerance'), with: ['tol', 'pick', { after: ctTouch }], pair: 'wide-last' }),
      ctField('min', 'num', { label: t('ct.min_max'), with: ['max', 'num', { hint: t('ct.full') }], below: h('span', { class: 'sub', hidden: !mnmx }, t('ct.max_about')) }), ctBasics.party(), ctBasics.no(),
      coa ? [ctField('start', 'day', { label: t('f.period'), with: ['end', 'day'] }), ctField('firm', 'num', { label: t('ct.firm_optional'), with: ['optional', 'num'] }), ctField('per_lifting', 'num')] : [ctBasics.vessel(), ctBasics.laycan(), ctBasics.narrow()],
      ctBasics.cp(), ctBasics.side(), ctBasics.currency(), ctBasics.coordinator(), ctBasics.area(), coa ? ctTemplatePick() : h('div', { class: 'field ticks' }, ctCheck('laycan/firm', t('f.laycan_firm'))))),
    ctTable('ports', [ctCols.pick('way', 78), ...call_()], { none: t('ct.none_ports') }),
    h('div', { class: 'ct-two' }, ['load', 'dis'].map((way) => ctTable('options', call_().filter((c) => !['cargo', 'qty'].includes(c.key)), { title: `${t('f.options')} · ${t(way === 'load' ? 'report.load' : 'report.discharge')}`, where: (r) => r.way === way, blank: way, id: `options-${way}` }))),
    coa && h('div', { class: 'ct-two' }, ctTable('cargoes', [ctCols.text('name', 160, { suggest: 'cargo' })]), ctTable('ship_types', [ctCols.text('name', 160)])),
  ]
}
/** The frame new liftings are made from. The list comes later than the form. */
function ctTemplatePick() {
  const now = CT.doc.template
  const el = select(String(now ?? ''), [['', t('act.none')], ...(now ? [[String(now), CT.names?.[now] ?? t('ct.reading')]] : [])], (v) => ctSet('template', v ? Number(v) : null), { id: 'f-template', 'aria-label': t('f.template'), disabled: ctLocked('template') })
  call('templates', { kind: 'voyage' }).then(({ rows = [] }) => {
    CT.names = Object.fromEntries(rows.map((r) => [r.id, r.name]))
    if (!el.isConnected || document.activeElement === el) return
    const v = String(CT.doc.template ?? '')
    el.replaceChildren(...[['', t('act.none')], ...rows.map((r) => [String(r.id), r.name]), ...(v && !CT.names[v] ? [[v, t('ct.no_frame')]] : [])].map(([x, text]) => h('option', { value: x, selected: x === v }, text)))
  }).catch(sayError)
  return h('div', { class: 'field' }, h('label', { for: 'f-template' }, t('f.template')), el)
}

function ctTabFreight() {
  const { view, doc, calc } = CT
  const from = view.coa && doc.use_coa
  const match = (r) => ctFlag(() => CT.calc.freight?.id === r.id && t('ct.match'), 'ok')
  const cols = [ctCols.text('load', 140, { suggest: 'port', max: 1000 }), ctCols.text('dis', 140, { suggest: 'port', max: 1000 }), ctCols.text('cargo', 100, { suggest: 'cargo' }), ctCols.num('rate', 100, { open: true, hint: t('turn.rate_open') }), ctCols.pick('unit', 112), ...(view.kind === 'voyage' ? [ctCols.cell(t('ct.fits'), 76, match)] : []), ctCols.text('note', 120, { max: 8000 })]
  const kept = calc.coa_freight ?? []
  const names = ['load', 'dis', 'cargo', 'rate', 'unit', 'note']
  return [
    view.coa && h('div', { class: 'field ticks before' }, ctCheck('use_coa', `${t('f.use_coa')} (${view.coa.no})`, { after: ctTouch })),
    from ? h('section', { class: 'part', id: 'part-freight' }, h('header', {}, h('h3', {}, t('f.freight')), h('span', { class: 'gap' }), btn(t('ct.open_coa'), () => go(`contracts/${view.coa.id}/freight`), 'small')),
      kept.length ? h('div', { class: 'box' }, h('table', { class: 'grid fixed' }, h('thead', {}, h('tr', {}, names.map((k) => h('th', { class: k === 'rate' ? 'num' : null }, ctName(`freight/x/${k}`, true))), h('th', {}, t('ct.fits')))),
        h('tbody', {}, kept.map((r) => h('tr', { 'data-id': r.id }, names.map((k) => h('td', { class: k === 'rate' ? 'num' : null }, k === 'unit' ? ctWords('freight/x/unit', r.unit) : k === 'rate' && r.rate == null ? t('turn.rate_open') : ctCellText(r[k]))), h('td', {}, match(r))))))) : h('p', { class: 'sub ct-none' }, t('ct.none_freight')))
      : ctTable('freight', cols, { none: t('ct.none_freight') }),
    view.kind === 'voyage' && h('p', { class: 'sub ct-none' }, ctAuto(() => (CT.calc.freight?.why ? t(`why.${CT.calc.freight.why}`) : ''))),
    ctTable('surcharges', [ctCols.pick('what', 120), ctCols.text('name', 140), ctCols.num('amount', 100), ctCols.pick('unit', 112), ctCols.text('note', 140, { max: 8000 })], { none: t('ct.none_surcharges') }),
    ctTable('comms', ctCommCols(), { none: t('ct.none_comms') }),
    ctPart(t('report.billing'), ctFields(ctPercent(), ctField('min_invoice', 'num'), ctField('pay_terms', 'area', { rows: 2, cls: 'full' }))),
  ]
}
const ctCellText = (v) => (v == null ? '' : num(v))
const ctPercent = () => h('div', { class: 'pair' }, ctField('invoice_pct', 'num'), h('div', { class: 'field' }, h('span', {}, t('f.balance_pct')), h('p', { class: 'readout' }, ctAuto(() => num(CT.calc.balance_pct)))))

function ctTabDem() {
  const line = (x) => h('tr', { 'data-id': x }, h('th', { scope: 'row' }, t(x === 'load' ? 'report.load' : 'report.discharge')), ['dem', 'des', 'hours'].map((k) => h('td', {}, ctInput(`dem/${x}_${k}`, 'num'))))
  return [
    h('section', { class: 'part', id: 'part-dem' }, h('header', {}, h('h3', {}, t('sub.dem')), ctLocked('dem') && ctLockMark()),
      h('div', { class: 'box' }, h('table', { class: 'grid' }, h('thead', {}, h('tr', {}, h('th', { style: 'min-width:60px' }, t('report.what')), ['ct.dem', 'ct.des', 'ct.allowed'].map((k) => h('th', { class: 'num', style: 'min-width:120px' }, t(k))))), h('tbody', {}, line('load'), line('dis')))), ctWrongs(['dem']),
      h('div', { class: 'fields after' }, ctField('dem/per', 'pick'), h('div', { class: 'field ticks' }, ctCheck('dem/reversible', t('f.dem_reversible'))))),
    ctTable('claims', [ctCols.text('who', 160), { key: 'days', w: 90, type: 'int' }, ctCols.text('from', 220)], { none: t('ct.none_claims') }),
  ]
}

// ---------- tasks and liftings ----------
function ctTaskWhen(x) {
  if (x.date) return dayNear(x.date)
  if (x.waits) return t(x.base === 'laycan' ? 'task.waits' : 'ct.waits', { base: t(`f.${x.base}`) })
  return t('ct.no_day')
}
const ctTaskState = (x, id = '') => h('select', { id: `${id}state-${x.id}`, 'aria-label': `${t('f.status')} ${x.name}`, onchange: async (e) => {
  const out = await call('task.state', { task: x.id, state: e.target.value }).catch((err) => { sayError(err); return null })
  if (out) sayUndo(t('ct.task_state', { name: x.name, state: t(`task.${e.target.value}`) }), out.undo, refresh)
  await refresh()
} }, ['todo', 'doing', 'done'].map((s) => h('option', { value: s, selected: s === x.state }, t(`task.${s}`))))
function ctTabTasks() {
  const tasks = CT.view.tasks ?? []
  return [h('section', { class: 'part' }, h('header', {}, h('h3', {}, t('sub.tasks')), h('span', { class: 'gap' }), h('button', { type: 'button', class: 'btn small', id: 'ct-task-add', onclick: ctNewTask }, svg('plus', 14), t('ct.task_add'))),
    tasks.length ? h('div', { class: 'box' }, h('table', { class: 'grid fixed' }, h('thead', {}, h('tr', {}, [t('report.name'), t('ct.due'), t('report.from'), t('f.coordinator'), t('f.status')].map((x) => h('th', {}, x)))),
      h('tbody', { id: 'ct-tasks' }, tasks.map((x) => h('tr', { 'data-id': `t${x.id}`, class: x.state === 'done' ? 'past' : '' }, h('td', {}, h('button', { type: 'button', class: 'link plain', onclick: () => openTask({ task: x }) }, x.important && h('span', { class: 'flagged', role: 'img', 'aria-label': t('ct.important') }, svg('flag', 13)), x.name)), h('td', {}, ctTaskWhen(x)), h('td', {}, dayNear(x.start)), h('td', {}, x.coordinator ?? ''), h('td', {}, ctTaskState(x, 'tab-')))))))
      : h('p', { class: 'sub ct-none' }, t('ct.none_tasks')))]
}
const ctNewTask = () => (CT.fresh ? ctSaveFirst() : openTask({ contract: CT.id }))

function ctTabLiftings() {
  const { view, calc } = CT
  const l = view.liftings ?? { rows: [] }
  const rows = l.rows ?? []
  const unit = view.doc.unit
  const open = (r) => go(`contracts/${r.id}`)
  const done = rows.filter((r) => r.done).length
  const add = h('button', { type: 'button', class: 'btn main small', id: 'plan-open', disabled: CT.fresh || view.lock === 'cancelled' || view.template != null, onclick: () => (ctDirty() ? ctSaveFirst() : openPlan({ id: CT.id, what: 'liftings' })) }, svg('plus', 14), t('ct.plan_open'))
  return [h('section', { class: 'part', id: 'part-liftings' },
    h('header', {}, h('h3', {}, t('ct.lift_sum', { left: rows.length - done, done, all: rows.length })), h('span', { class: 'gap' }), add),
    rows.length ? h('div', { class: 'box' }, h('table', { class: 'grid fixed lifts' }, h('thead', {}, h('tr', {}, [['#'], [t('col.no')], [t('report.qty'), 'num'], [t('f.load_port')], [t('f.dis_port')], [t('f.laycan')], [t('f.status')], [t('ct.firmness')], [t('f.vessel')]].map(([x, cls]) => h('th', { class: cls }, x)))),
      h('tbody', { id: 'ct-lifts' }, rows.map((r) => h('tr', { 'data-id': r.id, class: r.done ? 'past' : '', style: `--c:var(--s-${STATUS_COLOR[r.status]})`, onclick: (e) => { if (!e.target.closest('button')) open(r) } },
        h('td', { class: 'num' }, comma(r.seq ?? 0)), h('td', {}, h('button', { type: 'button', class: 'link plain', onclick: () => open(r) }, r.no)), h('td', { class: 'num' }, num(r.qty), r.unit !== unit && ` ${r.unit}`), h('td', {}, r.load), h('td', {}, r.dis), h('td', {}, r.from ? `${dayNear(r.from)} – ${dayNear(r.to)}` : t('ct.empty')), h('td', {}, pill(r.status)), h('td', {}, t(r.firm ? 'ct.firm' : 'ct.optional')), h('td', {}, r.vessel ?? '')))),
      h('tfoot', {}, h('tr', {}, h('td', { colspan: 2 }, t('turn.total')), h('td', { class: 'num' }, num(l.qty)), h('td', { colspan: 6 }, t('ct.lift_counts', { firm: l.firm ?? 0, optional: l.optional ?? 0 }))))))
      : h('p', { class: 'sub ct-none' }, t('ct.none_liftings')),
    calc.over && h('p', { class: 'wrong' }, t('ct.lift_over')), l.other_units > 0 && h('p', { class: 'sub ct-none' }, t('ct.other_units', { n: l.other_units })))]
}
function ctTabNoms() {
  const offset = (key) => ctCols.cell(ctName(`noms/x/${key}`, true), 170, (r) => {
    const at = `noms/${r.id}/${key}`
    const v = ctGet(at)
    const plain = v == null || Number.isInteger(v)
    const n = h('input', { type: 'text', inputmode: 'numeric', class: 'num', id: ctId(at), 'data-at': at, maxlength: 4, value: v == null ? '' : plain ? Math.abs(v) : v, readOnly: ctLocked('noms'), 'aria-label': `${ctName(at)} ${t('ct.day_count')}`, oninput: () => take() })
    const side = select(v > 0 ? 'after' : 'before', [['before', t('ct.before')], ['after', t('ct.after')]], () => take(), { id: `${ctId(at)}-side`, 'aria-label': `${ctName(at)} ${t('ct.before_after')}`, disabled: ctLocked('noms') })
    const take = () => { const x = readNum(n.value); ctSet(at, x == null || x === undefined ? (x === null ? null : n.value) : /^\d+$/.test(x) ? (side.value === 'before' ? -1 : 1) * Number(x) || 0 : n.value) }
    const paint = () => { if (CT.bad.has(at) && document.activeElement !== n) n.setAttribute('aria-invalid', 'true'); else n.removeAttribute('aria-invalid') }
    paint()
    CT.paints.push(paint)
    return h('div', { class: 'pair tight' }, n, side)
  })
  const many = CT.view.liftings?.rows?.filter((r) => !r.done).length ?? 0
  const too = !CT.fresh && many > 0 && h('label', { class: 'tick', hidden: true }, h('input', { type: 'checkbox', id: 'noms-too', checked: CT.nomsToo !== false, onchange: (e) => { CT.nomsToo = e.target.checked } }), h('span', {}, t('ct.noms_too', { n: many })))
  if (too) { const paint = () => { too.hidden = !ctDiff().some((x) => x.at.startsWith('noms/')) }; paint(); CT.paints.push(paint) }
  return [ctTable('noms', [ctCols.text('name', 180), offset('due'), offset('start'), ctCols.tick('important', 64), ctCols.text('note', 160, { max: 8000 })], { none: t('ct.none_noms') }), too, h('p', { class: 'sub ct-none' }, t('ct.noms_about'))]
}

// ---------- the rest ----------
function ctTabMore() {
  const { kind } = CT.view
  const cargo = kind !== 'tc'
  const voyage = kind === 'voyage'
  return [
    ctPart(null, ctFields(
      cargo && ctField('form', 'text'), ctField('place', 'text'), ctField('ref', 'text'), kind !== 'coa' && ctField('voyage', 'text'),
      cargo ? [ctField('vessel_type', 'text'), voyage && ctField('nominated', 'text', { suggest: 'vessel' }), ctField('draft', 'num'), ctField('destination', 'text'), ctField('supplier', 'text', { suggest: 'party' }), ctField('receiver', 'text', { suggest: 'party' }), ctField('stowage', 'num')] : [ctPercent(), ctField('pay_terms', 'area', { rows: 2, cls: 'full' })])),
    ctFiles(),
    ctPart(null, ctField('note', 'area', { rows: 4 })),
    ctPart(null, ctField('handover', 'area', { rows: 4, below: CT.view.template == null && h('div', {}, btn([svg('doc', 14), t('ct.write_handover')], () => (ctDirty() ? ctSaveFirst() : openWrite({ id: CT.id, what: 'handover', onText: (text) => { ctSet('handover', text); ctPaint() } })), 'small quiet', { id: 'handover-open' })) })),
    ctPart(null, ctField('source', 'area', { rows: 8, max: 40000, cls: 'mono' })),
  ]
}
const ctSize = (n) => (n < 1024 * 1024 ? `${comma(Math.max(1, Math.round(n / 1024)))} KB` : `${comma(Math.round(n / 104857.6) / 10)} MB`)
function ctFiles() {
  const files = CT.view.files ?? []
  const off = CT.fresh || CT.view.template != null
  const pick = h('input', { type: 'file', id: 'file-pick', multiple: true, hidden: true, onchange: () => { ctSendFiles([...pick.files]); pick.value = '' } })
  const url = h('input', { type: 'text', id: 'link-url', placeholder: 'https://', maxlength: 2000, 'aria-label': t('ct.link'), onkeydown: (e) => { if (e.key === 'Enter') { e.preventDefault(); add.click() } } })
  const add = btn(t('ct.link_add'), async () => { if (!/^https?:\/\/\S+$/i.test(url.value.trim())) { say(t('error.address'), { error: true }); return url.focus() } const v = await working(add, () => call('file.add', { id: CT.id, url: url.value.trim(), name: '' })); if (v) { url.value = ''; await refresh() } }, 'small', { id: 'link-add' })
  const names = { pdf: 'doc', link: 'link' }
  const section = h('section', { class: 'part files', id: 'part-files' }, h('header', {}, h('h3', {}, t('ct.files')), h('span', { class: 'gap' }), !off && btn([svg('clip', 14), t('ct.file_add')], () => pick.click(), 'small', { id: 'file-add' }), pick),
    files.length > 0 && h('ul', { class: 'box filelist' }, files.map((f) => h('li', { 'data-id': `f${f.id}` }, svg(names[f.kind] ?? 'clip'), h('button', { type: 'button', class: 'link plain cut', title: f.name, onclick: (e) => (f.url ? openUrl(f.url) : ctFileOut(e.currentTarget, f)) }, f.name), h('span', { class: 'sub' }, f.url ? t('ct.link') : ctSize(f.size ?? 0)), icoBtn('more', `${t('act.more')} ${f.name}`, (e) => ctFileMenu(e.currentTarget, f), { 'aria-haspopup': 'menu' })))),
    off ? h('p', { class: 'sub ct-none' }, t('ct.files_after')) : [h('p', { class: 'sub ct-none' }, t('ct.files_drop')), h('div', { class: 'join linkbar' }, url, add)])
  if (!off) {
    section.addEventListener('dragover', (e) => { if (!e.dataTransfer?.types.includes('Files')) return; e.preventDefault(); section.classList.add('over') })
    section.addEventListener('dragleave', (e) => { if (!section.contains(e.relatedTarget)) section.classList.remove('over') })
    section.addEventListener('drop', (e) => { e.preventDefault(); section.classList.remove('over'); ctSendFiles([...(e.dataTransfer?.files ?? [])]) })
  }
  return section
}
async function ctSendFiles(files) {
  const { id } = CT
  if (!files.length || id == null) return
  const button = byId('file-add')
  let sent = 0
  await working(button, async () => { for (const f of files) { await call('file.add', { id, token: await sendFile(f) }); sent++ } })
  if (sent) { say(t('ct.files_added', { n: sent })); await refresh() }
}
const ctFileOut = (by, f) => working(by, async () => { const out = await call('file.out', { file: f.id }); await saveFile(out.file); say(t('ct.file_saved', { name: out.name })) })
function ctFileMenu(by, f) {
  menu(by, [
    f.url ? { text: t('act.open'), icon: 'link', run: () => openUrl(f.url) } : { text: t('ct.download'), icon: 'save', run: () => ctFileOut(by, f) },
    { text: t('act.rename'), icon: 'doc', run: () => ctAskName(t('act.rename'), f.name, async (name) => { await call('file.rename', { file: f.id, name }); await refresh() }) },
    { text: t('act.delete'), icon: 'x', danger: true, run: async () => {
      if (!(await confirmAsk(t('card.file'), `${f.name}\n${t('card.forever')}`, t('act.delete'), true))) return
      try { await call('file.delete', { file: f.id }); await refresh() } catch (e) { sayError(e) }
    } },
  ], { right: true })
}
/** A window with one name in it. */
function ctAskName(title, value, run) {
  const wrong = h('p', { class: 'wrong', role: 'alert' })
  const input = h('input', { type: 'text', id: 'ct-name', value, maxlength: 120, 'aria-label': t('report.name'), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); save.click() } } })
  const save = btn(t('act.save'), async () => {
    if (!input.value.trim()) { wrong.textContent = t('error.name'); return input.focus() }
    await working(save, async () => { try { await run(input.value.trim()); await d.close(true) } catch (e) { wrong.textContent = errorText(e) } })
  }, 'main')
  const d = dialog({ title, width: 420, body: [h('label', { class: 'field' }, h('span', {}, t('report.name')), input), wrong], foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), save] })
  input.select()
}

const CT_TABS = {
  tc: { basic: ctTabTc, hire: ctTabHire, turns: () => ctTabTurns(), fuel: ctTabFuel, notices: ctTabNotices, options: ctTabOptions, more: ctTabMore },
  voyage: { basic: ctTabCargo, freight: ctTabFreight, dem: ctTabDem, tasks: ctTabTasks, more: ctTabMore },
  coa: { basic: ctTabCargo, freight: ctTabFreight, dem: ctTabDem, liftings: ctTabLiftings, noms: ctTabNoms, more: ctTabMore },
}
/** The tab a field stands on. */
function ctTabOf(at) {
  const name = at.split('/')[0]
  const tc = CT.view.kind === 'tc'
  const homes = { hire: 'hire', extras: 'hire', cycle: 'hire', natural: 'hire', advance: 'hire', offhire_days: 'hire', comms: tc ? 'hire' : 'freight', fuels: 'fuel', fuel_in_hire: 'fuel', sea: 'fuel', stay: 'fuel', limits: 'fuel', notices: 'notices', follow: 'notices', extensions: 'options', purchases: 'options',
    freight: 'freight', surcharges: 'freight', min_invoice: 'freight', use_coa: 'freight', dem: 'dem', claims: 'dem', noms: 'noms', liftings: 'liftings', turns: 'turns', pay_terms: tc ? 'more' : 'freight', invoice_pct: tc ? 'more' : 'freight', form: tc ? 'basic' : 'more',
    ...Object.fromEntries(['place', 'ref', 'voyage', 'vessel_type', 'nominated', 'draft', 'destination', 'supplier', 'receiver', 'stowage', 'note', 'handover', 'source', 'files'].map((x) => [x, 'more'])) }
  const tab = homes[name] ?? 'basic'
  return CT_TABS[CT.view.kind][tab] ? tab : 'basic'
}

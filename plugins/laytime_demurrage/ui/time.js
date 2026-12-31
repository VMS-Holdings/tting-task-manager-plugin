// The time sheet: a line above it with what can be done, the whole stay as one bar, and the rows. The same data also shows as the
// list of what was deducted.
const rowKey = (r) => `${r.port}|${r.from}`
/** The rows of the chosen port or pool. */
const rowsNow = () => sumOf().rows ?? []
const nameOfKind = (k) => t(k ? `kind.${k}` : 'cuts.locked')
const causeOf = (r) => (r.cause ? t(`cause.${r.cause}`, { name: r.holiday ?? '' }).trim() : '')
const whyOf = (r) => [r.why, r.cause !== 'worked' || !r.why ? causeOf(r) : ''].filter(Boolean).join(' · ')

function drawTime() {
  const rows = rowsNow(), ready = rows.some((r) => !r.mark)
  const hasRecords = portsOf().some((p) => p.records.length)
  byId('tools').hidden = byId('bar').hidden = !ready && !hasRecords
  if (ready || hasRecords) {
    region('tools', JSON.stringify([lang, U.sel, U.look, portsOf().map((p) => [S.view.ports[p.id].overlaps, S.view.ports[p.id].out]), S.view.calc.ports.length, sumOf().warn, S.view.total.warn]), drawTools)
    region('bar', JSON.stringify([lang, U.sel, rows]), drawStrip)
  }
  region('rec', JSON.stringify([lang, U.rec && [U.rec.port, U.rec.record, U.rec.n]]), drawRec)
  if (!ready && !hasRecords) {
    region('tablebox', JSON.stringify([lang, U.sel, 'blank']), () => pool() ? h('div', { class: 'blank' }, h('p', {}, t('time.none'))) : h('div', { class: 'blank' }, h('p', {}, t('time.none')),
      h('div', { class: 'do' }, btn(t('import.title'), () => importWin(), ''), btn(t('time.none_type'), () => document.querySelector(`[data-at="${at(port().nor ? 'start' : 'nor')}"]`).focus()))))
    return
  }
  const cuts = U.look === 'cuts'
  region('tablebox', JSON.stringify([lang, U.sel, U.look, S.view.calc.ports.map((p) => p.name), S.view.calc.show, cuts ? portsOf().map((p) => [S.view.ports[p.id].cuts, p.records]) : rows, cuts && sumOf().used]), cuts ? drawCuts : drawTable)
  if (!cuts) paintPick()
}

// ---------- the line above ----------
function drawTools() {
  const over = portsOf().flatMap((p) => S.view.ports[p.id].overlaps.map((o) => ({ ...o, port: p.id })))
  const out = portsOf().reduce((n, p) => n + S.view.ports[p.id].out, 0)
  const warned = [...new Set(portsOf().flatMap((p) => S.view.ports[p.id].warn).concat(sumOf().warn ?? []))].filter((w) => w === 'once_hand' || w === 'term_uncounted_worked')
  const id = portsOf()[0]?.id
  return h('div', { class: 'tools' },
    seg(t('time.view'), [['time', t('time.view'), { id: 'view-time' }], ['cuts', t('time.cuts'), { id: 'view-cuts' }]], U.look, (v) => { U.look = v; U.edit = null; draw() }, true),
    btn([ic('plus', 13), t('time.add')], () => openRec({ port: id }), 'quiet small', { id: 'row-add' }),
    btn(t('holidays.title'), () => holidaysWin(id), 'quiet small', { id: 'holidays' }),
    btn(t('advice.title'), () => adviceWin(id), 'quiet small', { id: 'advice', title: t('advice.sent') }),
    btn(t('time.reset'), (e) => { const all = () => change('rows.reset'); return S.view.calc.ports.length < 2 ? all() : menu(e.currentTarget, [...portsOf().map((p) => [portsOf().length > 1 ? portName(p.id) : t('time.reset_port'), () => change('rows.reset', { port: p.id })]), [t('time.reset_all'), all]]) }, 'quiet small', { id: 'reset' }),
    h('span', { class: 'gap' }),
    warned.map((w) => h('span', { class: 'note still' }, t(`warn.${w}`))),
    out > 0 && h('button', { type: 'button', class: 'note', id: 'clean', onclick: () => change('record.clean', portsOf().length > 1 ? {} : { port: id }) }, t('time.clean', { n: out })),
    over.length > 0 && h('button', { type: 'button', class: 'note', id: 'overlaps', onclick: () => overlapsWin(over) }, t('time.overlaps', { n: over.length })))
}
function overlapsWin(all) {
  const nameOf1 = (id, p) => { const r = port(p).records.find((x) => x.id === id); return r ? r.why || nameOfKind(r.kind) : id }
  openWin({ id: 'overlap-win', title: t('time.overlaps', { n: all.length }), body: () => h('ul', { class: 'lines' }, all.map((o) => h('li', {}, h('b', { class: 'num' }, `${shortAt(o.from)} – ${shortAt(o.to, true)}`), h('span', {}, t('time.overlap', { a: nameOf1(o.a, o.port), b: nameOf1(o.b, o.port), pct: o.pct }))))) })
}

// ---------- the stay in one bar ----------
const lookOf1 = (r) => (r.late ? 'late' : !r.pct ? 'no' : r.pct < 100 ? 'part' : 'yes')
function drawStrip() {
  const parts = []
  for (const r of rowsNow()) {
    if (r.mark) { if (r.mark === 'again') parts.push({ look: 'sea', port: r.port, long: 0 }); continue }
    const long = ms(r.to) - ms(r.from), look = lookOf1(r), last = parts.at(-1)
    // Neighbours that look the same are one piece: a stay of a year has a few hundred pieces, not thousands.
    if (last?.look === look && last.port === r.port) Object.assign(last, { long: last.long + long, to: r.to })
    else parts.push({ look, port: r.port, long, from: r.from, to: r.to })
  }
  const go1 = (e) => {
    const piece = e.target.closest('i[data-n]')
    const p = piece && parts[piece.dataset.n]
    if (!p?.from) { const r = rowsNow().find((x) => x.begins) ?? rowsNow().find((x) => !x.mark); return r && pickRow(r, true) }
    const box = piece.getBoundingClientRect()
    const time = stamp(ms(p.from) + (p.long * Math.max(0, Math.min(1, (e.clientX - box.left) / box.width))))
    const r = rowsNow().find((x) => !x.mark && x.port === p.port && x.from <= time && time < x.to)
    if (r) pickRow(r, true)
  }
  return h('button', { type: 'button', id: 'strip', class: 'strip', 'aria-label': t('time.strip'), onclick: go1 }, h('span', {},
    parts.map((p, n) => h('i', { class: p.look, 'data-n': n, style: p.long ? `flex:${Math.max(1, Math.round(p.long / 60_000))}` : null, title: p.from ? `${shortAt(p.from)} – ${shortAt(p.to, true)}` : null }))))
}

// ---------- the rows ----------
const CHUNK = 60
const COLS = [46, 32, 46, 52, 52, 58, 52, 0, 30, 30, 30, 58]
let TABLE = { rows: [], bodies: [] }
const heightOf = (r) => (r.begins ? 47 : 25)
function drawTable() {
  const rows = rowsNow()
  const marks = new Map()
  let last = '', month = ''
  rows.forEach((r) => { const s = r.mark ? r.at : r.from; const day = s.slice(0, 10), m = s.slice(0, 7); marks.set(r, { day: day !== last, month: m !== month }); last = day; month = m })
  const make = (r, n) => rowLine(r, n, marks.get(r))
  const box = h('table', { class: 'time', id: 'time', onkeydown: tableKeys, onclick: (e) => { const tr = e.target.closest('tr[data-n]'); if (tr && !e.target.closest('input')) pickRow(rows[tr.dataset.n]) } },
    h('colgroup', {}, COLS.map((w) => h('col', w ? { style: `width:${w}px` } : {}))),
    h('thead', {}, h('tr', {}, ['month', 'day', 'week', 'from', 'to', 'count', 'pct'].map((k) => h('th', { rowspan: 2, scope: 'col' }, h('span', { class: 'cut', title: t(`time.${k}`) }, t(`time.${k}`)))), h('th', { rowspan: 2, scope: 'col', class: 'why' }, t('time.why')), h('th', { colspan: 3, scope: 'colgroup' }, t('time.used')), h('th', { rowspan: 2 }, h('span', { class: 'hide' }, t('do.more')))),
      h('tr', {}, ['d', 'h', 'm'].map((k) => h('th', { scope: 'col' }, h('span', { class: 'cut' }, t(`time.${k}`)))))))
  TABLE = { rows, bodies: [], make }
  const whole = rows.length <= CHUNK * 4
  for (let from = 0; from < rows.length; from += CHUNK) {
    const body = h('tbody')
    const chunk = { body, from, shown: false }
    TABLE.bodies.push(chunk)
    if (whole || from === 0) fill(chunk)
    else body.append(h('tr', { class: 'rest' }, h('td', { colspan: 12, style: `height:${rows.slice(from, from + CHUNK).reduce((n, r) => n + heightOf(r), 0)}px` })))
    box.append(body)
  }
  if (!whole) {
    const watch = new IntersectionObserver((seen) => { for (const s of seen) if (s.isIntersecting) { fill(TABLE.bodies.find((c) => c.body === s.target)); watch.unobserve(s.target) } }, { root: byId('sheet'), rootMargin: '900px 0px' })
    for (const c of TABLE.bodies) if (!c.shown) watch.observe(c.body)
  }
  return box
}
function fill(chunk) {
  if (!chunk || chunk.shown) return
  chunk.shown = true
  chunk.body.replaceChildren(...TABLE.rows.slice(chunk.from, chunk.from + CHUNK).map((r, i) => TABLE.make(r, chunk.from + i)))
}
/** The line of row `n` on the screen, made now when it was too far away to be there. */
function lineOf(n) { fill(TABLE.bodies[Math.floor(n / CHUNK)]); return document.querySelector(`#time tr[data-n="${n}"]`) }

function rowLine(r, n, first) {
  const s = r.mark ? r.at : r.from
  const sunday = new Date(ms(s)).getUTCDay() === 0
  const date = [h('td', { class: 'md num' }, first.month && dayText(s, { month: 'short' })), h('td', { class: 'dd num' }, first.day && s.slice(8, 10)), h('td', { class: `wd ${sunday ? 'sun' : ''}` }, first.day && dayText(s, { weekday: 'short' }))]
  const day = { 'data-day': dayText(s, { month: 'short', day: 'numeric', weekday: 'short' }), 'data-n': n, 'data-of': r.port }
  if (r.mark) return h('tr', { class: `mk ${first.day ? 'first' : ''}`, 'data-mark': r.mark, ...day }, date, h('td', { class: 'fr' }), h('td', { class: 'to num' }, r.mark === 'start' || r.mark === 'again' ? r.at.slice(11) : endOf(r.at).t), h('td', { class: 'ct' }), h('td', { class: 'pc' }), h('td', { class: 'why' }, h('span', { class: 'cut' }, `${t(`time.${r.mark}`)} · ${portName(r.port)}`)), h('td', { class: 'u' }), h('td', { class: 'u' }), h('td', { class: 'u' }), h('td', { class: 'act' }))
  const used = split(r.used), to = endOf(r.to).t, why = whyOf(r)
  const about = t('time.row', { from: r.from.slice(11), to })
  const cls = [!r.pct && 'no', r.begins && 'start', r.late && 'late', first.day && 'first'].filter(Boolean).join(' ')
  const cell = (k, label, text, act, more = '') => (editing(r, k) ? editBox(k) : h('button', { type: 'button', class: `${k} cell ${more}`, 'aria-label': `${label} ${text || t('clause.blank')}, ${about}`, onclick: act }, k === 'pct' ? h('span', { class: 'cut' }, text) : text))
  return h('tr', { class: cls, 'data-from': r.from, ...day }, date,
    h('td', { class: 'fr num' }, r.from.slice(11)),
    h('td', { class: 'to num' }, cell('to', t('time.to'), to, () => openEdit(r, 'to'))),
    h('td', { class: 'ct' }, h('button', { type: 'button', class: 'count cell', 'aria-pressed': r.pct > 0, 'aria-label': `${t('time.count')} ${t(r.pct ? 'time.yes' : 'time.no')}, ${about}`, onclick: () => { pickRow(r); setRow(r, { pct: r.pct ? 0 : 100 }) } }, h('span', { class: 'cut' }, t(r.pct ? 'time.yes' : 'time.no')))),
    h('td', { class: 'pc num hatch' }, cell('pct', t('time.pct'), `${r.pct}%`, () => openEdit(r, 'pct'), r.own ? 'own' : '')),
    h('td', { class: `why hatch ${why || r.over || r.begins ? '' : 'nil'}` }, editing(r, 'why') ? editBox('why') : h('button', { type: 'button', class: 'why cell', 'aria-label': `${t('time.why')} ${why || t('clause.blank')}, ${about}`, title: why || null, onclick: () => openEdit(r, 'why') },
      h('span', { class: 'cut' }, why), r.over && h('span', { class: 'tag' }, t('time.over')), r.begins && h('b', { class: 'num begins' }, t('time.begins', { at: atText(r.begins) })))),
    [used.d, used.h, used.m].map((x) => h('td', { class: `u num ${x ? '' : 'zero'}` }, x)),
    h('td', { class: 'act' }, editing(r, 'split') ? editBox('split') : h('span', {}, ms(r.to) - ms(r.from) > 60_000 && icon('cut', `${t('time.split')}, ${about}`, () => openEdit(r, 'split'), { class: 'icon split', size: 14 }),
      hasAbove(r, n) && icon('minus', `${t('time.merge')}, ${about}`, () => mergeRow(r), { class: 'icon merge', size: 14 }))))
}
const hasAbove = (r, n) => { const up = TABLE.rows[n - 1]; return !!up && !up.mark && up.port === r.port }

// ---------- which row ----------
function paintPick() {
  document.querySelector('#time tr.pick')?.classList.remove('pick')
  const n = U.pick ? TABLE.rows.findIndex((r) => !r.mark && rowKey(r) === U.pick) : -1
  if (n >= 0) document.querySelector(`#time tr[data-n="${n}"]`)?.classList.add('pick')
}
function pickRow(r, show = false) {
  if (!r || r.mark) return
  U.pick = rowKey(r)
  if (show) {
    if (U.look !== 'time') { U.look = 'time'; draw() }
    const tr = lineOf(TABLE.rows.findIndex((x) => rowKey(x) === U.pick && !x.mark))
    tr?.scrollIntoView({ block: 'center', behavior: 'instant' })
    tr?.querySelector('button.pct')?.focus({ preventScroll: true })
  }
  paintPick()
}
/** Up and down go to the same column of the next row that can be changed. */
function tableKeys(e) {
  const way = { ArrowDown: 1, ArrowUp: -1 }[e.key]
  if (!way || e.isComposing || e.metaKey || e.ctrlKey || e.altKey) return
  const tr = e.target.closest('tr[data-n]')
  if (!tr) return
  e.preventDefault()
  if (e.target.id === 'edit') return saveEdit(way)
  let n = +tr.dataset.n + way
  while (TABLE.rows[n]?.mark) n += way
  if (!TABLE.rows[n]) return
  const next = lineOf(n)
  pickRow(TABLE.rows[n])
  const cls = ['to', 'count', 'pct', 'why', 'split', 'merge'].find((c) => e.target.classList.contains(c)) ?? 'pct'
  ;(next.querySelector(`button.${cls}`) ?? next.querySelector('button.pct')).focus({ preventScroll: true })
  next.scrollIntoView({ block: 'nearest', behavior: 'instant' })
}

// ---------- changing a row ----------
const editing = (r, col) => U.edit?.col === col && U.edit.port === r.port && U.edit.from === r.from
const editText = (r, col) => (col === 'to' ? endOf(r.to).t : col === 'pct' ? String(r.pct) : col === 'split' ? stamp((ms(r.from) + ms(r.to)) / 2).slice(11) : r.why)
function openEdit(r, col) {
  pickRow(r)
  const was = editText(r, col), before1 = U.edit && rowAt(U.edit)
  U.edit = { port: r.port, from: r.from, to: r.to, pct: r.pct, col, was, text: was, error: null, busy: false }
  if (before1 && before1 !== r) redrawRow(before1)
  redrawRow(r)
  byId('edit')?.focus()
  byId('edit')?.select()
}
/** Only the row itself is made again when a cell opens or closes. */
function redrawRow(r) {
  const n = TABLE.rows.findIndex((x) => !x.mark && rowKey(x) === rowKey(r))
  if (n < 0 || U.look !== 'time') return
  const old = lineOf(n)
  const first = { day: old.classList.contains('first'), month: !!old.querySelector('.md').textContent }
  keepPlace(() => old.replaceWith(rowLine(TABLE.rows[n], n, first)))
  paintPick()
}
function editBox(col) {
  const e = U.edit
  const label = { to: t('time.to'), pct: t('time.pct'), why: t('time.why'), split: t('time.split_at') }[col]
  const box = h('input', { id: 'edit', class: `in ${col === 'why' ? '' : 'num'}`, value: e.text, 'aria-label': label, autocomplete: 'off', maxlength: col === 'why' ? 300 : 8, 'aria-invalid': e.error ? 'true' : null, 'aria-describedby': e.error ? 'edit-bad' : null, inputmode: col === 'why' ? null : 'numeric',
    oninput: () => { e.text = box.value },
    onblur: () => { if (drawing || U.edit !== e || e.busy) return; if (e.text === e.was) settled().then(() => { if (U.edit === e) closeEdit() }); else if (e.text !== e.refused) saveEdit(0, false) },
    onkeydown: (k) => {
      if (k.isComposing) return
      if (k.key === 'Enter') { k.preventDefault(); saveEdit() }
      if (k.key === 'Escape') { k.preventDefault(); k.stopPropagation(); closeEdit(true) }
    } })
  return h('span', { class: `editing ${col}` }, col === 'split' && h('span', { class: 'hide' }, label), box, e.error && h('span', { class: 'bad', id: 'edit-bad', role: 'alert' }, t(e.error)))
}
const rowAt = (e) => rowsNow().find((r) => !r.mark && r.port === e.port && r.from === e.from)
function closeEdit(focus = false) {
  const e = U.edit
  U.edit = null
  if (!e) return
  const r = rowAt(e)
  if (r) redrawRow(r)
  if (focus) focusCell(e.port, e.from, e.col)
}
const focusCell = (p, from, col) => document.querySelector(`#time tr[data-of="${CSS.escape(p)}"][data-from="${from}"] button.${col}`)?.focus({ preventScroll: true })
function readEdit(e) {
  if (e.col === 'why') return { value: e.text.trim() }
  if (e.col === 'pct') return readPct(e.text)
  const clock = readClock(e.text)
  if (!clock) return { error: 'error.date' }
  let value = joinAt(e.from.slice(0, 10), clock)
  // 00:00 as the end of a row can only be the midnight that closes the day.
  if (e.col === 'to' && value <= e.from && clock === '00:00') value = joinAt(e.from.slice(0, 10), '24:00')
  if (e.col === 'to' && value <= e.from) return { error: 'error.end_before' }
  return e.col === 'split' && (value <= e.from || value >= e.to) ? { error: 'error.row_split' } : { value }
}
async function saveEdit(way = 0, focus = true) {
  const e = U.edit
  if (!e || e.busy) return
  const next = () => {
    if (way) {
      let n = TABLE.rows.findIndex((r) => !r.mark && r.port === e.port && r.from === e.from) + way
      while (TABLE.rows[n]?.mark) n += way
      if (TABLE.rows[n]) { lineOf(n).scrollIntoView({ block: 'nearest', behavior: 'instant' }); openEdit(TABLE.rows[n], e.col === 'split' ? 'pct' : e.col) }
    } else if (focus) focusCell(e.port, e.from, e.col)
  }
  if (e.text === e.was && e.col !== 'split') { closeEdit(); return next() }
  const { value, error } = readEdit(e)
  if (error) { Object.assign(e, { error, refused: e.text }); if (!focus) await settled(); if (U.edit !== e) return; const r = rowAt(e); if (r) redrawRow(r); return focus && byId('edit')?.focus() }
  e.busy = true
  const where = { port: e.port, from: e.from, to: e.to, pct: e.pct }
  try {
    const done = await queue(async () => {
      const id = U.id
      const view = await (e.col === 'split' ? call('row.split', { id, ...where, at: value }) : call('row.set', { id, ...where, set: { [e.col]: value } }))
      if (U.edit === e) U.edit = null
      await take(id, view)
      return true
    })
    // An answer that changed nothing leaves the table as it was, with the open field in it.
    if (done && !U.edit && byId('edit')) { const r = rowAt(e); if (r) redrawRow(r) }
    if (done && !U.edit) next()
  } catch (err) {
    e.busy = false
    if (isGone(err, U.id)) return
    Object.assign(e, { error: keyOf(err), refused: e.text })
    if (keyOf(err) === 'error.changed') await reopen()
    if (U.edit !== e) return sayError(err)
    // The row may have been cut anew elsewhere: what was typed moves to the one that covers its beginning.
    const r = rowsNow().find((x) => !x.mark && x.port === e.port && x.from <= e.from && e.from < x.to)
    if (!r) { U.edit = null; return sayError(err) }
    Object.assign(e, { from: r.from, to: r.to, pct: r.pct })
    redrawRow(r)
    byId('edit')?.focus()
  }
}
const setRow = (r, set) => change('row.set', { port: r.port, from: r.from, to: r.to, pct: r.pct, set })
async function mergeRow(r) {
  const up = TABLE.rows[TABLE.rows.indexOf(r) - 1]
  if (await change('row.merge', { port: r.port, from: r.from, to: r.to, pct: r.pct })) { pickRow(up); focusCell(up.port, up.from, 'pct') }
}

// ---------- what was deducted ----------
function drawCuts() {
  const rows = portsOf().flatMap((p) => S.view.ports[p.id].cuts.map((c) => ({ ...c, port: p.id })))
  const many = portsOf().length > 1
  const total = rowsNow().filter((r) => !r.mark).reduce((n, r) => n + (ms(r.to) - ms(r.from)) / 600, 0)
  const head = ['cuts.kind', 'time.from', 'time.to', 'cuts.length', 'cuts.less', 'time.why', 'cuts.cut']
  const line = (c) => {
    const rec = c.record && port(c.port).records.find((r) => r.id === c.record)
    const open = () => openRec({ port: c.port, ...rec, record: rec.id, old: rec })
    const why = [c.why || causeOf(c), many && portName(c.port)].filter(Boolean).join(' · ')
    return h('tr', { class: rec ? '' : 'locked', 'data-key': `${c.port}${c.record ?? ''}${c.from}`, ...(rec && { 'data-record': rec.id, oncontextmenu: (e) => { e.preventDefault(); menu(e.currentTarget.querySelector('.menu-of'), recMenu(c.port, rec)) } }) },
      h('td', { class: 'c0' }, rec ? h('button', { type: 'button', class: 'link kindof', onclick: open }, nameOfKind(c.kind)) : h('span', { class: 'route', title: t('cuts.locked') }, ic('lock', 13), h('span', {}, causeOf(c) || t('cuts.locked')))),
      h('td', { class: 'num' }, shortAt(c.from)), h('td', { class: 'num' }, shortAt(c.to, true)), h('td', { class: 'num r' }, clockSpan(c.length)), h('td', { class: 'num r' }, `${100 - c.pct}%`),
      h('td', { class: 'why' }, h('span', { class: 'cut', title: why }, why), !c.used && c.record && h('span', { class: 'sub' }, ` ${t('time.over')}`)), h('td', { class: 'num r' }, clockSpan(c.cut)),
      h('td', { class: 'act' }, rec && icon('dots', `${t('do.more')} · ${why}`, (e) => menu(e.currentTarget, recMenu(c.port, rec)), { class: 'icon menu-of', size: 14 })))
  }
  const shown = rows.slice(0, 400)
  return [rows.length ? h('table', { class: 'cuts', id: 'cuts' }, h('thead', {}, h('tr', {}, head.map((k, n) => h('th', { scope: 'col', class: [3, 4, 6].includes(n) ? 'r' : '' }, t(k))), h('th', {}, h('span', { class: 'hide' }, t('do.more'))))), h('tbody', {}, shown.map(line))) : h('p', { class: 'blank' }, t('cuts.none')),
    sumOf().used != null && total > 0 && h('p', { class: 'cutsum num' }, t('cuts.sum', { all: span(total), cut: span(total - sumOf().used), used: span(sumOf().used) }))]
}
const recMenu = (p, rec) => [[t('rec.change'), () => openRec({ port: p, ...rec, record: rec.id, old: rec })], [t('do.delete'), () => dropRec(p, rec.id), true]]
async function dropRec(p, id) { if (await change('record.delete', { port: p, records: [id] })) say(t('rec.deleted'), { act: [t('do.undo'), () => step('undo')] }) }

// ---------- one record, written by hand ----------
const PCT = { stop: 0, delay: 50, work: 100 }
let recN = 0
function openRec(rec) {
  const r = U.pick && rowsNow().find((x) => !x.mark && rowKey(x) === U.pick)
  const start = r && r.port === rec.port ? r : null
  U.rec = { kind: 'stop', pct: 0, why: '', from: start?.from ?? null, to: start?.to ?? null, error: null, ...rec, n: ++recN }
  U.rec.text = { fd: U.rec.from?.slice(0, 10) ?? '', ft: U.rec.from?.slice(11) ?? '', td: U.rec.to ? endOf(U.rec.to).d : '', tt: U.rec.to ? endOf(U.rec.to).t : '', pct: String(U.rec.pct) }
  U.edit = null
  draw()
  byId('rec-kind')?.focus()
  byId('rec').scrollIntoView({ block: 'nearest', behavior: 'instant' })
}
function closeRec() { U.rec = null; draw(); byId('row-add')?.focus() }
function drawRec() {
  const r = U.rec
  if (!r) return null
  const many = portsOf().length > 1 && !r.record
  const text = (k, name, cls, more = {}) => { const n = h('input', { id: `rec-${k}`, class: `in num ${cls}`, value: r.text[k], 'aria-label': name, autocomplete: 'off', oninput: () => { r.text[k] = n.value }, ...more }); return n }
  const pct = text('pct', t('time.pct'), 'pct', { inputmode: 'numeric', maxlength: 4 })
  return h('form', { class: 'rec-form', onsubmit: (e) => { e.preventDefault(); saveRec() }, onkeydown: (e) => { if (e.key === 'Escape') { e.stopPropagation(); closeRec() } } },
    many && h('select', { class: 'sel', id: 'rec-port', 'aria-label': t('port.list'), onchange: (e) => { r.port = e.target.value } }, options(portsOf().map((p) => [p.id, portName(p.id)]), r.port)),
    h('select', { class: 'sel', id: 'rec-kind', 'aria-label': t('cuts.kind'), onchange: (e) => { r.kind = e.target.value; r.text.pct = pct.value = String(PCT[r.kind]) } }, options(['stop', 'delay', 'work'].map((k) => [k, t(`kind.${k}`)]), r.kind)),
    h('span', { class: 'set' }, text('fd', t('times.date', { name: t('time.from') }), 'd', { placeholder: 'YYYY-MM-DD' }), text('ft', t('times.clock', { name: t('time.from') }), 't', { placeholder: 'HH:MM' }), h('span', { class: 'unit' }, '–'),
      text('td', t('times.date', { name: t('time.to') }), 'd', { placeholder: 'YYYY-MM-DD' }), text('tt', t('times.clock', { name: t('time.to') }), 't', { placeholder: 'HH:MM' })),
    h('span', { class: 'set' }, pct, h('span', { class: 'unit' }, '%')),
    h('input', { id: 'rec-why', class: 'in grow', value: r.why, maxlength: 300, placeholder: t('time.why'), 'aria-label': t('time.why'), oninput: (e) => { r.why = e.target.value } }),
    h('span', { class: 'set' }, h('button', { type: 'submit', class: 'btn small main', id: 'rec-save' }, t(r.record ? 'do.save' : 'do.add')), btn(t('do.cancel'), closeRec, 'quiet small'), r.record && btn(t('do.delete'), () => { const { port: p, record } = r; closeRec(); dropRec(p, record) }, 'quiet small')),
    h('p', { class: 'bad', id: 'rec-bad', role: 'alert' }))
}
async function saveRec() {
  const r = U.rec, { text } = r
  const bad = (key) => { byId('rec-bad').textContent = t(key) }
  const near = sumOf(r.port).start ?? undefined
  const d1 = readDate(text.fd, near), t1 = readClock(text.ft), d2 = text.td.trim() ? readDate(text.td, d1 ?? near) : d1, t2 = readClock(text.tt), pct = readPct(text.pct)
  if (!d1 || !t1 || !d2 || !t2) return bad('error.date')
  if (pct.error) return bad(pct.error)
  const [from, to] = [joinAt(d1, t1), joinAt(d2, t2)]
  if (to <= from) return bad('error.end_before')
  try {
    if (!await change('record.save', { port: r.port, ...(r.record && { record: r.record, old: r.old }), kind: r.kind, from, to, pct: pct.value, why: r.why.trim() }, { quietly: true })) return
    U.pick = `${r.port}|${from}`
    if (U.rec === r) closeRec()
  } catch (e) {
    if (keyOf(e) === 'error.changed') await reopen()
    if (U.rec === r) bad(keyOf(e))
    else sayError(e)
  }
}

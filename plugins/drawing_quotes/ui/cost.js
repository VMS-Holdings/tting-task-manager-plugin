// Cost and price of one part: four tables in one column, the panel of a line, the first cost, and what is asked before confirming.
const COST = {
  shut: new Set(), share: false,
  edit: null, typed: null, focus: null, // the cell that is open, by its key
  pending: new Map(), saving: null, // what was typed and is on its way, and the promise of the last of it
  margin: null, asking: false, next: null, turn: 0, // the slider while it moves: { bp, lines, price }
}
const costDraw = () => draw()
const MOST_BP = { margin: 9500, markup: 100000 }
const SCOPE = { material: 'm', inside: 'i', outside: 'o' }
const scopeTag = (scope) => h('span', { class: `k ${SCOPE[scope] ?? 'a'}` }, t(`price.scope.${scope}`))
const lineName = (l) => t('cost.material_name', { name: l.name || t('cost.no_name'), method: t(`cost.method.${l.method}`) })
const shownOf = (f) => f?.own ?? f?.calc ?? null
/** An amount a person types, in the smallest unit of the currency. */
const toMinor = (text, currency) => { const n = readNumber(text); return n == null || n < 0 ? null : Math.round(n * 10 ** digitsOf(currency)) }
const notNegative = (read) => (text) => { const n = read(text); return n == null || n < 0 ? null : n }
const isLocked = (part) => part.confirmed_at != null
/** Nothing to set a price on yet: the draft is what comes next. */
const noCost = (part) => part.cost.sums.total.every((v) => !v)
const hasLines = (part) => !!(part.cost.materials.length || part.cost.operations.length)
const leftReviews = (part) => part.reviews.filter((r) => r.state === 'open').length

/** A button that waits for its work: it says so and cannot be pressed twice. */
function workBtn(words, work, cls = '', extra = {}) {
  const b = btn(words, async () => {
    if (b.disabled) return
    b.disabled = true
    b.prepend(spin())
    try { await work() } finally { b.disabled = false; b.querySelector('.spin')?.remove() }
  }, cls, extra)
  return b
}
/** What was typed is on its way, or was refused: a click that needs it waits for `COST.saving`, which is false when it did not go through. */
function onItsWay(work) {
  COST.saving = work
  work.then(() => HELD).then(() => setTimeout(() => { if (COST.saving === work) COST.saving = null }))
}
/** What a dialog saves. `done` runs when it went through, also when somebody else had changed it and the person chose their own value;
 * with the value that is there now the dialog `d` has nothing left to do. */
const sendFrom = (d, method, args, done = () => d.close()) => send(method, args, { saved: done, kept: () => d.close() })
const saidUndo = (text, method, args) => say(text, { act: [t('cost.do.undo'), () => send(method, args)] })

// ---------- the note beside a value: shown when it is pointed at or has the focus ----------
const TIP = h('div', { class: 'tip', role: 'tooltip', hidden: true })
function showTip(el) {
  const text = el?.dataset.tip
  if (!text) { TIP.hidden = true; return }
  if (!TIP.isConnected) document.body.append(TIP)
  TIP.textContent = text
  TIP.hidden = false
  const at = el.getBoundingClientRect(), me = TIP.getBoundingClientRect()
  TIP.style.left = `${Math.max(8, Math.min(at.right - me.width, innerWidth - me.width - 8))}px`
  TIP.style.top = `${at.top - me.height - 6 < 8 ? at.bottom + 6 : at.top - me.height - 6}px`
}
for (const kind of ['pointerover', 'focusin']) addEventListener(kind, (e) => showTip(e.target.closest?.('[data-tip]')))
for (const kind of ['pointerdown', 'focusout', 'scroll', 'keydown']) addEventListener(kind, () => showTip(null), true)

// ---------- a value that is changed where it stands ----------
/**
 * `text`: what the open field holds. `read(text)`: the value to send, null when it cannot be read. `save(value)` sends it, null for
 * an emptied field. `own`: the person's own value, with the arrow back to the calculated one. `blank`: can be emptied without one.
 */
function costCell(cell) {
  const { key, shown, sub, text = '', unit, label, read, save, own = false, tip, locked, look = '', bad, blank = false } = cell
  const pending = COST.pending.get(key) ?? null
  if (COST.edit === key && !locked) {
    const again = COST.typed != null
    const field = h('input', { class: 'field mono typing', id: 'cost-edit', 'aria-label': label, inputmode: 'decimal', value: COST.typed ?? text, autocomplete: 'off', maxlength: '24' })
    /** Only this cell is drawn: a button that is being pressed stays where it is. */
    const close = (back) => {
      TYPED.saved(field)
      Object.assign(COST, { edit: null, typed: null, focus: back ? key : null })
      const box = field.closest('.typing-box')
      if (box?.isConnected) box.replaceWith(costCell(cell))
    }
    const commit = (back) => {
      if (COST.edit !== key) return
      const now = field.value.trim(), empty = now === '', value = empty ? null : read(now)
      // Refused once already and left as it was: the person has been told, and goes on elsewhere.
      if (now === text || (again && !back && now === field.defaultText) || (empty && !own && !blank)) return close(back)
      if (!empty && value == null) {
        say(t('cost.unread', { text: now }), { error: true })
        if (!back) { onItsWay(Promise.resolve(false)); return close(false) }
        return field.setAttribute('aria-invalid', 'true')
      }
      COST.pending.set(key, now)
      close(back)
      onItsWay(Promise.resolve(save(value)).then((fine) => {
        COST.pending.delete(key)
        if (!fine && !COST.edit && !OVER.length) Object.assign(COST, { edit: key, typed: now })
        costDraw()
        return !!fine
      }))
    }
    field.defaultText = field.value.trim()
    field.addEventListener('keydown', (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter') { e.preventDefault(); commit(true) }
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(true) }
    })
    field.addEventListener('blur', () => { if (!TYPED.drawing) commit(false) })
    later(() => { const f = byId('cost-edit'); if (f && document.activeElement !== f) { f.focus(); f.select() } })
    return h('span', { class: 'typing-box' }, field, unit && h('small', {}, unit))
  }
  if (COST.focus === key) later(() => { COST.focus = null; document.querySelector(`[data-key="${CSS.escape(key)}"]`)?.focus({ preventScroll: true }) })
  const inside = [h('span', {}, pending ?? shown), sub != null && h('small', {}, pending ? ' ' : sub)]
  if (locked || !save) return h('span', { class: `cell mono ${look} ${own ? 'own' : ''} ${bad ? 'bad' : ''}`, 'data-tip': tip, tabindex: tip ? '0' : null }, inside)
  return h('span', { class: `cellbox ${own ? 'own' : ''}` },
    h('button', { class: `cell mono ${look} ${bad ? 'bad' : ''}`, type: 'button', 'data-key': key, 'aria-label': t('cost.cell', { name: label, value: pending ?? shown }), 'aria-busy': pending != null, 'data-tip': tip, onclick: () => { Object.assign(COST, { edit: key, typed: null }); costDraw() } }, inside),
    own && h('button', { class: 'icon back', type: 'button', 'aria-label': t('cost.back_named', { name: label }), 'data-tip': tip, onclick: () => save(null) }, svg('undo', 13)))
}
/** After what is being drawn now is in the page. */
const later = (work) => queueMicrotask(() => setTimeout(work))
const ownTip = (f, show) => f?.own == null ? null : f.calc == null ? t('cost.tip.own', { when: when(f.at) }) : t('cost.tip.changed', { calc: show(f.calc), when: when(f.at) })

// ---------- the tables ----------
const costHead = (id, words, part, middle = null) => h('tr', { class: 'sec' },
  h('th', { class: 'name', scope: 'col' }, h('button', { class: 'fold', type: 'button', 'aria-expanded': !COST.shut.has(id), onclick: () => { COST.shut.has(id) ? COST.shut.delete(id) : COST.shut.add(id); costDraw() } }, svg('next', 14), words)),
  middle ?? [h('td', {}), h('td', {})],
  part.cost.quantities.map((n) => h('th', { class: 'mono', scope: 'col' }, t('cost.qty', { n }))))
const columns = (part) => h('colgroup', {}, h('col'), h('col', { class: 'time' }), h('col', { class: 'time' }), part.cost.quantities.map(() => h('col', { class: 'amount' })))
/** The amounts are as wide as the longest of them, so that both tables keep one set of columns. */
function amountWidth(part) {
  const c = part.cost, cur = part.currency
  const longest = (list) => Math.max(...list.map((v) => money(Math.round(v ?? 0), cur).length)), digits = 10 ** digitsOf(cur)
  const small = longest([...c.sums.total, ...c.price.total, ...c.price.profit, ...[...c.materials, ...c.operations].flatMap((l) => l.amounts.map((a) => a.v))])
  const strong = part.decimals ? Math.max(...c.price.unit_e4.map((v) => price(v ?? 0, cur, part.decimals).length)) : longest(c.price.unit_e4.map((v) => (v ?? 0) / 10000 * digits))
  return Math.max(96, Math.round(small * 8.7 + 44), Math.round(strong * 9.8 + 46))
}
const board = (part, rows, extra = {}) => h('div', { class: 'board', style: `--n:${part.cost.quantities.length};--amount:${amountWidth(part)}px`, onscroll: (e) => { for (const b of document.querySelectorAll('.cost .board')) if (b.scrollLeft !== e.target.scrollLeft) b.scrollLeft = e.target.scrollLeft }, ...extra }, h('table', { class: 't' }, columns(part), h('tbody', {}, rows)))

function sourceDot(source) {
  if (!['actual', 'quote'].includes(source?.kind)) return null
  const text = [t(`cost.source.${source.kind}`, { number: source.number || t('app.unnamed') }), source.at && when(source.at), source.other_material && t('cost.other_material')].filter(Boolean).join(' · ')
  return h('span', { class: 'dot', role: 'img', tabindex: '0', 'aria-label': text, 'data-tip': text })
}
function amountCells(part, line, kind, name) {
  const method = kind === 'material' ? 'material_line.change' : 'operation.change', cur = part.currency
  return line.amounts.map((a, i) => {
    const n = part.cost.quantities[i], label = t('cost.amount_of', { name, n })
    if (a.missing && !isLocked(part)) return h('td', {}, h('button', { class: 'miss', type: 'button', 'aria-label': t('cost.cell', { name: label, value: t(`cost.missing.${a.missing}`) }), onclick: () => linePanel(kind, line.id) }, t(`cost.missing.${a.missing}`)))
    const set = (v) => send(method, { id: line.id, rev: line.rev, set: { amounts: { [n]: v } } })
    return h('td', {}, costCell({
      key: `${kind}:${line.id}:${n}`, label, shown: a.v == null ? '—' : money(a.v, cur), sub: a.v == null ? '' : money(each(a.v, n), cur), text: a.v == null ? '' : num(a.v / 10 ** digitsOf(cur), digitsOf(cur)),
      read: (x) => toMinor(x, cur), save: set, own: a.own, tip: a.own ? t('cost.tip.amount') : null, locked: isLocked(part),
    }))
  })
}
function lineActs(kind, line, name, locked) {
  return h('span', { class: 'acts' }, icoBtn('open', t('cost.open_line', { name }), () => linePanel(kind, line.id), {}, 's'), !locked && icoBtn('bin', t('cost.delete_line', { name }), () => deleteLine(kind, line.id, name), {}, 's hide'))
}
async function deleteLine(kind, id, name) {
  const base = kind === 'material' ? 'material_line' : 'operation'
  const a = await send(`${base}.delete`, { id })
  if (a) saidUndo(t('cost.deleted', { name }), `${base}.restore`, { removed: a.removed })
  return a
}
const lineTitle = (kind, line, name) => h('button', { class: 'nm', type: 'button', title: name, onclick: () => linePanel(kind, line.id) }, name)

function materialRow(part, line) {
  const name = lineName(line)
  return h('tr', { 'data-id': `m${line.id}` },
    h('td', { class: 'name' }, h('div', {}, h('span', { class: 'nogrip' }), lineTitle('material', line, name), sourceDot(line.source), line.note && noteMark(line.note), line.warn && h('span', { class: 'miss' }, t(`cost.warn.${line.warn}`)), lineActs('material', line, name, isLocked(part)))),
    h('td', { colspan: '2', class: 'count-cell' }, line.counts && Math.max(...line.counts) > 0 && h('span', { class: 'hint' }, t(`cost.pieces.${line.method}`, { n: line.pieces ?? 0 }))),
    amountCells(part, line, 'material', name))
}
const noteMark = (note) => h('span', { class: 'note-mark', role: 'img', tabindex: '0', 'aria-label': note, 'data-tip': note }, svg('info', 13))

function timeCell(part, op, field) {
  const label = t(`cost.${field === 'setup_cs' ? 'setup_of' : 'run_of'}`, { name: op.name || t('cost.no_name') })
  if (op.place === 'outside') return h('td', {}, h('span', { class: 'no-time', 'aria-label': t('cost.no_time') }, '—'))
  const f = op.fields[field], unit = op[field === 'setup_cs' ? 'setup_unit' : 'run_unit'], v = shownOf(f)
  const change = (body) => send('operation.change', { id: op.id, rev: op.rev, ...body })
  return h('td', {}, costCell({
    key: `op:${op.id}:${field}`, label, shown: v == null ? isLocked(part) ? '—' : t('cost.write') : time(v, unit), text: v == null ? '' : num(v / TIME[unit], 2), unit: t(`cost.unit.${unit}`),
    read: notNegative((x) => toCs(x, unit)), save: (n) => change({ set: { [field]: n } }), own: f.own != null, blank: true, tip: ownTip(f, (x) => time(x, unit)), locked: isLocked(part),
  }))
}
function operationRow(part, op, i, all) {
  const name = op.name || t('cost.no_name'), locked = isLocked(part)
  const move = async (to) => { if (to < 0 || to >= all.length || to === i) return; COST.focus = `grip:${op.id}`; await send('operation.move', { id: op.id, to }); later(() => document.querySelector(`[data-key="grip:${op.id}"]`)?.focus()) }
  const grip = h('button', { class: 'grip', type: 'button', 'data-key': `grip:${op.id}`, 'aria-label': t('cost.move', { name }), 'aria-haspopup': 'menu' }, svg('grip', 14))
  grip.addEventListener('click', () => { if (grip.dragged) { grip.dragged = false; return } menu(grip, [{ text: t('cost.move_up'), off: i ? '' : t('cost.first'), act: () => move(i - 1) }, { text: t('cost.move_down'), off: i < all.length - 1 ? '' : t('cost.last'), act: () => move(i + 1) }]) })
  grip.addEventListener('keydown', (e) => { if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); move(i + (e.key === 'ArrowUp' ? -1 : 1)) } })
  grip.addEventListener('pointerdown', (e) => dragRow(e, grip, i, move))
  return h('tr', { 'data-id': `o${op.id}`, class: 'op-row' },
    h('td', { class: 'name' }, h('div', {}, locked ? h('span', { class: 'nogrip' }) : grip, lineTitle('operation', op, name), sourceDot(op.source), op.place === 'outside' && scopeTag('outside'), op.note && noteMark(op.note), lineActs('operation', op, name, locked))),
    timeCell(part, op, 'setup_cs'), timeCell(part, op, 'run_cs'), amountCells(part, op, 'operation', name))
}
function dragRow(e, grip, from, move) {
  if (e.button) return
  const rows = [...grip.closest('tbody').querySelectorAll('tr.op-row')], y = e.clientY
  let to = from, on = false
  const clean = () => rows.forEach((r) => r.classList.remove('drag', 'before', 'after'))
  const over = new AbortController(), listen = { signal: over.signal }
  grip.setPointerCapture(e.pointerId)
  grip.addEventListener('pointermove', (m) => {
    if (!on && Math.abs(m.clientY - y) < 5) return
    on = grip.dragged = true
    const gap = rows.filter((r) => { const b = r.getBoundingClientRect(); return m.clientY > b.top + b.height / 2 }).length
    clean()
    rows[from].classList.add('drag')
    to = gap > from ? gap - 1 : gap
    if (to !== from) rows[Math.min(gap, rows.length - 1)].classList.add(gap >= rows.length ? 'after' : 'before')
  }, listen)
  for (const kind of ['pointerup', 'pointercancel']) grip.addEventListener(kind, () => { over.abort(); clean(); if (on && kind === 'pointerup') move(to) }, listen)
}

function materialRows(part) {
  const locked = isLocked(part), quantity = !locked && h('td', { colspan: '2', class: 'in-head' }, btn(t('cost.quantities'), () => quantitiesDialog(part), 'quiet small', { id: 'quantities' }))
  return [costHead('material', t('cost.materials'), part, quantity || null), !COST.shut.has('material') && [
    part.cost.materials.map((l) => materialRow(part, l)),
    !locked && addRow(part, t('cost.add_material'), (e) => menu(e.currentTarget, ['block', 'bar', 'sheet', 'direct'].map((method) => ({ text: t(`cost.method.${method}`), act: async () => { const a = await send('material_line.add', { part: part.id, method, material_id: part.material_id }); if (a) linePanel('material', a.id) } }))), 'add-material')]]
}
const addRow = (part, words, act, id) => h('tr', { class: 'add' }, h('td', { class: 'name' }, h('button', { class: 'btn quiet', type: 'button', id, onclick: act }, svg('plus', 14), words)), h('td', { colspan: String(2 + part.cost.quantities.length) }))
function operationRows(part) {
  const locked = isLocked(part), c = part.cost
  return [costHead('operation', t('cost.operations'), part, [h('th', { scope: 'col' }, t('cost.setup')), h('th', { scope: 'col' }, t('cost.run'))]), !COST.shut.has('operation') && [
    c.operations.map((o, i) => operationRow(part, o, i, c.operations)),
    !locked && addRow(part, t('cost.add_operation'), () => operationDialog(part), 'add-operation'),
    h('tr', {}, h('td', { class: 'name' }, h('div', {}, h('span', { class: 'nogrip' }), t('cost.yield'))), h('td', {}), h('td', {}), c.quantities.map((n) => h('td', {}, costCell({
      key: `yield:${n}`, label: t('cost.yield'), shown: percent(part.yield_bp), text: num(part.yield_bp / 100, 2), unit: '%', locked,
      read: (x) => { const bp = toBp(x); return bp >= 100 && bp <= 10000 ? bp : null }, save: (bp) => send('part.change', { id: part.id, rev: part.rev, set: { yield_bp: bp } }),
    })))),
    h('tr', {}, h('td', { class: 'name' }, h('div', {}, h('span', { class: 'nogrip' }), t('cost.make'))), h('td', {}), h('td', {}), c.make.map((n) => h('td', { class: 'mono' }, comma(n))))]]
}
function sumRows(part) {
  const { sums, quantities } = part.cost, cur = part.currency
  const cell = (v, i) => h('td', {}, h('span', { class: 'cell mono' }, COST.share
    ? h('span', {}, sums.total[i] ? percent(Math.round(v / sums.total[i] * 10000), 1) : '—')
    : [h('span', {}, money(v, cur)), h('small', {}, money(each(v, quantities[i]), cur))]))
  const row = (words, tag, list, cls = '') => h('tr', { class: cls }, h('td', { class: 'name' }, h('div', {}, h('span', { class: 'nogrip' }), h('span', { class: 'nm' }, words), tag)), h('td', {}), h('td', {}), list.map(cell))
  const seg = h('td', { colspan: '2', class: 'in-head' }, h('span', { class: 'seg small' }, [false, true].map((on) => h('button', { type: 'button', 'aria-pressed': COST.share === on, onclick: () => { COST.share = on; costDraw() } }, t(on ? 'cost.as_share' : 'cost.as_amount')))))
  return [costHead('sum', t('cost.cost'), part, seg), !COST.shut.has('sum') && ['material', 'inside', 'outside'].map((k) => row(t(`cost.sum.${k}`), scopeTag(k), sums[k])), row(t('cost.sum.total'), null, sums.total, 'sum')]
}

// ---------- the price ----------
function priceRows(part) {
  const c = part.cost, cur = part.currency, locked = isLocked(part), { lines, price: p } = COST.margin?.price ? COST.margin : c
  const anyOwn = c.price.unit_own
  const plain = (words, list, cls = '') => h('tr', { class: cls }, h('td', { class: 'name' }, h('div', {}, h('span', { class: 'nogrip' }), words)), h('td', {}), h('td', {}), list.map((x) => h('td', { class: 'mono' }, x)))
  const amount = (v, i) => h('span', { class: `cell ${v < 0 ? 'bad' : ''}` }, h('span', {}, money(v, cur)), h('small', {}, money(each(v, c.quantities[i]), cur)))
  return [costHead('price', t('price.lines'), part),
    !COST.shut.has('price') && [lines.map((l) => h('tr', { 'data-id': `p${l.id}` },
      h('td', { class: 'name' }, h('div', {}, h('span', { class: 'nogrip' }), l.fixed || locked ? h('span', { class: 'nm', title: l.name }, l.name) : h('button', { class: 'nm', type: 'button', title: l.name, onclick: () => priceLineDialog(part, l) }, l.name), l.scope !== 'all' && scopeTag(l.scope), h('span', { class: 'hint' }, t(`price.mode.${l.mode}`)),
        !l.fixed && !locked && h('span', { class: 'acts' }, icoBtn('pen', t('price.change_line', { name: l.name }), () => priceLineDialog(part, l), {}, 's'), icoBtn('bin', t('cost.delete_line', { name: l.name }), () => deletePriceLine(l), {}, 's hide')))),
      h('td', {}), h('td', {}),
      l.rates.map((r, i) => {
        const n = c.quantities[i], set = (bp) => send('price.change', { id: l.id, rev: l.rev, set: { own: { [n]: bp } } })
        return h('td', {}, costCell({
          key: `rate:${l.id}:${n}`, label: t('price.rate_of', { name: l.name, n }), shown: percent(r.bp, 2, 2), sub: money(l.added[i], cur), text: num(r.bp / 100, 2), unit: '%', look: anyOwn[i] ? 'faded' : '',
          read: (x) => { const bp = toBp(x); return bp >= 0 && bp <= MOST_BP[l.mode] ? bp : null }, save: set, own: r.own, locked,
          tip: anyOwn[i] ? t('price.not_used') : r.own ? t('price.tip_rate', { rate: percent(l.bp) }) : null,
        }))
      }))),
    !locked && addRow(part, t('price.add'), () => priceLineDialog(part), 'add-price')],
    plain(h('span', { class: 'nm' }, t('price.total')), p.total.map((v) => money(v, cur)), 'sum'),
    h('tr', { class: 'unit' }, h('td', { class: 'name' }, h('div', {}, h('span', { class: 'nogrip' }), h('b', {}, t('price.unit')), h('span', { class: 'hint' }, cur))), h('td', {}), h('td', {}), p.unit_e4.map((v, i) => {
      const n = c.quantities[i], set = (e4) => send('price.unit', { part: part.id, quantity: n, e4 })
      return h('td', {}, costCell({
        key: `unit:${n}`, label: t('price.unit_of', { n }), shown: v == null ? '—' : price(v, cur, part.decimals ?? digitsOf(cur)), sub: p.below[i] ? t('price.below') : null, text: v == null ? '' : num(v / 10000, 4), look: 'strong', bad: p.below[i],
        read: notNegative((x) => { const step = 10 ** (4 - (part.decimals ?? digitsOf(cur))), e4 = toE4(x); return e4 == null ? null : Math.round(e4 / step) * step }), save: set, own: p.unit_own[i], tip: p.unit_own[i] ? t('price.tip_unit') : null, locked,
      }))
    })),
    plain(h('span', {}, t('price.profit')), p.profit.map(amount)),
    plain(h('span', {}, t('price.markup')), p.markup_bp.map((x) => percent(x, 2, 2))),
    plain(h('span', {}, t('price.margin')), p.margin_bp.map((x) => percent(x, 2, 2)), 'sum')]
}
const priceBoard = (part) => board(part, priceRows(part), { id: 'price-board' })

/** While the slider moves the server is asked for one position at a time; the last one waiting is asked next. */
async function previewMargin(part, bp) {
  COST.next = bp
  if (COST.asking) return
  COST.asking = true
  const mine = COST.turn
  try {
    while (COST.next != null && mine === COST.turn) {
      const now = COST.next
      COST.next = null
      const a = await call('price.preview', { part: part.id, bp: now })
      if (mine !== COST.turn || U.part?.id !== part.id) break
      COST.margin = { bp: COST.next ?? now, lines: a.lines, price: a.price }
      const old = byId('price-board')
      if (old) { const x = old.scrollLeft; old.replaceWith(priceBoard(U.part)); byId('price-board').scrollLeft = x }
      byId('margin-units')?.replaceWith(marginUnits(U.part))
    }
  } catch (e) { sayError(e) } finally { COST.asking = false }
}
async function saveMargin(part, bp) {
  COST.turn++
  COST.next = null
  const done = COST.turn
  const a = await send('price.margin', { part: part.id, bp })
  if (done === COST.turn) { COST.margin = null; costDraw() }
  return a
}
/** The unit prices beside the slider, so that what it does is seen where it is moved. */
function marginUnits(part) {
  const { quantities, price: saved } = part.cost, { unit_e4, below } = COST.margin?.price ?? saved
  return h('div', { class: 'units', id: 'margin-units' }, h('b', {}, t('price.unit')), h('dl', {}, quantities.map((n, i) => h('div', { class: below[i] ? 'bad' : '' }, h('dt', {}, t('cost.qty', { n })), h('dd', { class: 'mono' }, unit_e4[i] == null ? '—' : price(unit_e4[i], part.currency, part.decimals ?? digitsOf(part.currency)))))))
}
function marginBar(part) {
  const line = part.cost.lines.find((l) => l.fixed) ?? part.cost.lines[0], locked = isLocked(part)
  if (!line) return null
  const bp = COST.margin?.bp ?? line.bp, most = 6000
  const fill = (x) => `--at:${Math.min(100, x / most * 100)}%`
  const slider = h('input', { type: 'range', id: 'margin', min: '0', max: '60', step: '1', value: String(Math.min(60, Math.round(bp / 100))), 'aria-label': t('price.all_margin'), 'aria-valuetext': percent(bp), style: fill(bp), disabled: locked })
  const text = h('input', { class: 'field mono', id: 'margin-text', inputmode: 'decimal', autocomplete: 'off', maxlength: '8', value: num(bp / 100, 2, 2), 'aria-label': t('price.all_margin_text'), disabled: locked })
  slider.addEventListener('input', () => {
    const now = Number(slider.value) * 100
    slider.style = fill(now)
    slider.setAttribute('aria-valuetext', percent(now))
    text.value = num(now / 100, 2, 2)
    COST.margin = { ...COST.margin, bp: now }
    previewMargin(part, now)
  })
  slider.addEventListener('change', () => { TYPED.saved(slider); saveMargin(U.part, Number(slider.value) * 100) })
  const commit = () => {
    const now = toBp(text.value)
    if (now === line.bp && line.rates.every((r) => r.bp === now)) { text.value = num(now / 100, 2, 2); return }
    if (now == null || now < 0 || now > MOST_BP.margin) { onItsWay(Promise.resolve(false)); text.setAttribute('aria-invalid', 'true'); return say(t('price.margin_range'), { error: true }) }
    TYPED.saved(text)
    COST.margin = { bp: now }
    onItsWay(saveMargin(U.part, now).then(Boolean))
  }
  text.addEventListener('change', commit)
  text.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); text.value = num(line.bp / 100, 2, 2); TYPED.saved(text) } })
  return h('div', { class: 'margin' }, h('b', {}, t('price.all_margin')), slider, h('span', { class: 'pc' }, text, h('span', { 'aria-hidden': 'true' }, '%')), marginUnits(part))
}
function priceHead(part) {
  const locked = isLocked(part)
  return h('div', { class: 'divide' }, h('h2', {}, t('price.title')), !locked && h('span', { class: 'hint' }, t('price.yours')), h('span', { class: 'gap' }), !locked && [
    pick(t('price.decimals'), [['', t('price.decimals_auto')], ...[2, 3, 4].map((n) => [n, t('price.decimals_n', { n })])], part.decimals ?? '', (v) => send('price.decimals', { part: part.id, digits: v === '' ? null : Number(v) }), { id: 'decimals' }),
    btn(t('price.many'), () => ratesDialog(part), '', { id: 'rates' })])
}

// ---------- the pane ----------
/** What a draft cannot be made without, or null. */
const draftNeeds = (part) => part.x == null || part.y == null || part.z == null ? part.process_id == null ? 'both' : 'size' : part.process_id == null ? 'process' : null
function toInfo(part) { U.side = 'info'; openPart(part.id) }
function briefBar(part) {
  const locked = isLocked(part), need = draftNeeds(part), first = noCost(part)
  const gap = (words) => locked ? h('span', { class: 'hint' }, '—') : h('button', { class: 'edit', type: 'button', onclick: () => toInfo(part) }, words)
  const axis = (k) => h('span', { class: `ax-${k}` }, len(part[k], part.unit) || '—')
  const size = [part.x, part.y, part.z], none = size.every((x) => x == null), some = size.some((x) => x == null)
  const process = locked ? part.process || '—' : h('button', { class: 'edit', type: 'button', id: 'process', title: part.process || null, 'aria-haspopup': 'dialog', 'aria-label': t('cost.cell', { name: t('cost.process'), value: part.process || t('cost.choose') }), onclick: () => processDialog(part) }, h('span', { class: 'nm' }, part.process || t('cost.choose')), svg('down', 13))
  return h('div', { class: `brief ${need ? 'short' : ''}` },
    h('dl', {},
      h('div', {}, h('dt', {}, t('cost.size')), h('dd', { class: 'mono' }, none ? gap(t('cost.write')) : [axis('x'), ' × ', axis('y'), ' × ', axis('z'), ` ${part.unit} `, some && gap(t('cost.write'))])),
      h('div', {}, h('dt', {}, t('cost.material')), h('dd', { title: part.material || null }, part.material ? h('span', { class: 'nm' }, part.material) : gap(t('cost.write')))),
      h('div', {}, h('dt', {}, t('cost.process')), h('dd', {}, process))),
    h('span', { class: 'gap' }),
    !locked && h('div', { class: 'do' },
      part.cost.undo && icoBtn('undo', t('cost.undo'), () => send('cost.undo', { part: part.id }), { id: 'cost-undo' }),
      btn(part.similar == null ? t('cost.similar') : t('cost.similar_n', { n: part.similar }), () => go(`parts/${part.id}/similar`), '', { id: 'similar' }),
      btn(t('cost.draft.make'), async () => { await COST.saving; draftDialog(U.part) }, first ? 'main' : '', { id: 'draft', disabled: !!need, 'aria-describedby': need ? 'draft-why' : null })),
    need && !locked && h('p', { class: 'why-not', id: 'draft-why' }, t(`cost.draft.need.${need}`)))
}
function lastBar(part) {
  const last = part.cost.last
  if (!last?.text) return null
  return h('div', { class: 'last' }, svg('info'), h('span', {}, h('b', {}, t('cost.last_time')), ' ', last.text), last.part && h('button', { class: 'btn quiet small', type: 'button', onclick: () => go(`history/${last.part}`) }, last.number || t('cost.see_work')))
}
function costPane(part) {
  if (COST.of !== part.id) Object.assign(COST, { of: part.id, edit: null, typed: null, pending: new Map(), saving: null, margin: null, next: null, turn: COST.turn + 1 })
  const locked = isLocked(part), some = hasLines(part), left = leftReviews(part), missing = part.cost.missing
  const rows = [materialRows(part), operationRows(part)]
  return h('div', { class: 'cost', id: 'cost' },
    h('div', { class: 'scroll' }, briefBar(part),
      lastBar(part),
      !some && !locked && h('p', { class: 'start' }, t('cost.empty')),
      board(part, some ? [rows, sumRows(part)] : rows),
      some && [priceHead(part), marginBar(part), priceBoard(part)]),
    locked && h('div', { class: 'foot settled' }, svg('check'), h('b', {}, t('cost.confirmed', { when: when(part.confirmed_at) })), h('span', { class: 'gap' }), workBtn(t('cost.reopen'), () => send('price.reopen', { part: part.id }), '', { id: 'reopen' }), btn(t('actual.write'), () => actualsOf(part.id), 'main', { id: 'actuals' })),
    some && !locked && h('div', { class: 'foot' },
      h('span', { class: 'hint' }, left && missing ? t('price.left_both', { n: left, m: missing }) : left ? t('price.left', { n: left }) : missing ? t('price.left_missing', { n: missing }) : ''),
      workBtn(t('price.confirm'), async () => { if (await COST.saving !== false) return confirmPrice(U.part) }, noCost(part) && !draftNeeds(part) ? '' : 'main', { id: 'confirm' })))
}
async function confirmPrice(part, sure = false) {
  const left = leftReviews(part), missing = part.cost.missing
  if (!sure && (left || missing)) {
    const first = [...part.cost.materials.map((l) => ['material', l]), ...part.cost.operations.map((l) => ['operation', l])].find(([, l]) => l.amounts.some((a) => a.missing))
    dialog({
      title: t('price.confirm_title'), width: 440,
      body: () => h('ul', { class: 'left-list' }, left > 0 && h('li', {}, svg('info'), t('price.left', { n: left })), missing > 0 && h('li', {}, svg('info'), t('price.left_missing_long', { n: missing }))),
      foot: (d) => [h('span', { class: 'gap' }), btn(t('price.confirm_anyway'), () => { d.close(); confirmPrice(U.part ?? part, true) }, '', { id: 'confirm-anyway' }),
        left ? btn(t('price.see_reviews'), () => { d.close(); U.side = 'review'; openPart(part.id) }, 'main', { id: 'see-reviews' }) : first && btn(t('price.see_missing'), () => { d.close(); linePanel(first[0], first[1].id) }, 'main')],
    })
    return
  }
  const a = await send('price.confirm', { part: part.id, rev: part.rev })
  if (a) saidUndo(t('price.confirmed'), 'price.reopen', { part: part.id })
}

// ---------- small dialogs ----------
const cancelBtn = (d, words = t('cost.do.cancel'), extra = {}) => btn(words, () => d.ask(), '', extra)
/** Sends, and closes the dialog when it went through. */
const saveBtn = (d, words, work, extra = {}) => workBtn(words, async () => { if (await work()) d.close() }, 'main', extra)

/** Reads the quantities a person typed: whole numbers from 1 to 1,000,000, each once, from small to large. null when one is none of them. */
function readQuantities(texts) {
  const all = texts.map((x) => x.trim()).filter(Boolean).map(readNumber)
  return all.length && all.every((n) => Number.isInteger(n) && n >= 1 && n <= 1e6) ? [...new Set(all)].sort((a, b) => a - b) : null
}
function quantitiesEditor(list, save) {
  const rows = list.map(String)
  dialog({
    title: t('cost.quantities'), width: 360,
    body: (d) => [h('ul', { class: 'qty-list' }, rows.map((v, i) => h('li', { 'data-id': `q${i}` }, h('input', { class: 'field mono', inputmode: 'numeric', maxlength: '9', value: v, 'aria-label': t('cost.quantity_n', { n: i + 1 }), oninput: (e) => { rows[i] = e.target.value; d.check() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); d.box.querySelector('.btn.main').click() } } }), icoBtn('x', t('cost.remove_quantity', { n: v }), () => { rows.splice(i, 1); d.draw() }, { disabled: rows.length < 2 })))),
      rows.length < 8 ? h('button', { class: 'btn quiet', type: 'button', onclick: () => { rows.push(''); d.draw(); [...d.box.querySelectorAll('.qty-list input')].at(-1).focus() } }, svg('plus', 14), t('cost.add_quantity')) : h('p', { class: 'hint' }, t('cost.quantity_most')),
      h('p', { class: 'error-line', role: 'alert', id: 'quantity-error' })],
    foot: (d) => { d.check = () => { const bad = rows.some((x) => x.trim() && !readQuantities([x])); byId('quantity-error').textContent = bad ? t('cost.quantity_bad') : ''; d.box.querySelector('.btn.main').disabled = bad || !readQuantities(rows) }; return [h('span', { class: 'gap' }), cancelBtn(d), saveBtn(d, t('cost.do.save'), () => save(readQuantities(rows), d))] },
  })
}
async function quantitiesDialog(part) {
  await COST.saving
  const { rev, quantities: begun } = U.part ?? part
  quantitiesEditor(begun, (quantities, d) => sendFrom(d, 'part.change', { id: part.id, rev, set: { quantities } }))
}

/** Every operation name a template knows, for the choices of a new line. */
const knownOperations = () => [...new Map(S.processes.flatMap((p) => p.operations).filter((o) => o.name).map((o) => [o.name, o])).values()]
function operationDialog(part) {
  const now = { name: '', place: 'inside' }
  const add = async (d, name, place) => { const a = await send('operation.add', { part: part.id, name, place }); if (a) { d.close(); if (place === 'inside') { COST.edit = `op:${a.id}:setup_cs`; COST.typed = null; costDraw() } else linePanel('operation', a.id) } return false }
  const used = new Set(part.cost.operations.map((o) => o.name)), known = knownOperations().filter((o) => !used.has(o.name)).slice(0, 12)
  dialog({
    title: t('cost.add_operation'), width: 440,
    body: (d) => [h('div', { class: 'fields' },
      labeled(t('cost.name'), h('input', { class: 'field', maxlength: '80', value: now.name, autofocus: true, oninput: (e) => { now.name = e.target.value; d.box.querySelector('.btn.main').disabled = !now.name.trim() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && now.name.trim()) d.box.querySelector('.btn.main').click() } })),
      h('div', { class: 'seg', role: 'group', 'aria-label': t('cost.place') }, ['inside', 'outside'].map((p) => h('button', { type: 'button', 'aria-pressed': now.place === p, onclick: () => { now.place = p; d.redraw() } }, t(`price.scope.${p}`))))),
    known.length > 0 && [h('p', { class: 'cap' }, t('cost.known_operations')), h('div', { class: 'choicechips' }, known.map((o) => btn(o.name, () => add(d, o.name, o.place), 'small')))]],
    foot: (d) => [h('span', { class: 'gap' }), cancelBtn(d), saveBtn(d, t('cost.do.add'), () => add(d, now.name.trim(), now.place), { disabled: !now.name.trim() })],
  })
}
async function deletePriceLine(l) {
  const a = await send('price.delete', { id: l.id })
  if (a) saidUndo(t('cost.deleted', { name: l.name }), 'price.restore', { removed: a.removed })
  return a
}
async function priceLineDialog(part, old) {
  await COST.saving
  const line = old && (U.part.cost.lines.find((l) => l.id === old.id) ?? old)
  const now = line ? { name: line.name, scope: line.scope, mode: line.mode, text: num(line.bp / 100, 2) } : { name: '', scope: 'material', mode: 'margin', text: '' }
  const set = () => { const bp = toBp(now.text); return now.name.trim() && bp != null && bp >= 0 && bp <= MOST_BP[now.mode] ? { name: now.name.trim(), scope: now.scope, mode: now.mode, bp } : null }
  dialog({
    title: line ? t('price.change_title') : t('price.add'), width: 440,
    body: (d) => { const look = () => { d.box.querySelector('.btn.main').disabled = !set() }; return h('div', { class: 'fields' },
      labeled(t('cost.name'), h('input', { class: 'field', maxlength: '80', value: now.name, oninput: (e) => { now.name = e.target.value; look() } })),
      labeled(t('price.over'), pick(t('price.over'), ['material', 'inside', 'outside', 'all'].map((x) => [x, t(`price.over_${x}`)]), now.scope, (v) => { now.scope = v })),
      h('div', { class: 'duo' }, labeled(t('price.how'), pick(t('price.how'), ['margin', 'markup'].map((x) => [x, t(`price.mode_long.${x}`)]), now.mode, (v) => { now.mode = v; look() })),
        labeled(t('price.rate'), h('span', { class: 'with' }, h('input', { class: 'field mono', inputmode: 'decimal', maxlength: '9', value: now.text, oninput: (e) => { now.text = e.target.value; look() } }), '%')))) },
    foot: (d) => [line && workBtn(t('cost.do.delete'), async () => { if (await deletePriceLine(line)) d.close() }, 'quiet danger'), h('span', { class: 'gap' }), cancelBtn(d), saveBtn(d, t(line ? 'cost.do.save' : 'cost.do.add'), () => line ? sendFrom(d, 'price.change', { id: line.id, rev: line.rev, set: set() }) : send('price.add', { part: part.id, ...set() }), { disabled: !set() })],
  })
}
function ratesDialog(part) {
  const now = { how: 'set', text: '', on: new Set(part.cost.quantities), own: false }
  const ok = () => { const bp = toBp(now.text); return bp != null && bp >= 0 && bp <= MOST_BP.markup && now.on.size > 0 }
  dialog({
    title: t('price.many'), width: 440,
    body: (d) => { const look = () => { d.box.querySelector('.btn.main').disabled = !ok() }; return h('div', { class: 'fields' },
      h('div', { class: 'seg', role: 'group', 'aria-label': t('price.how') }, ['set', 'up', 'down'].map((x) => h('button', { type: 'button', 'aria-pressed': now.how === x, onclick: () => { now.how = x; d.redraw() } }, t(`price.many_${x}`)))),
      labeled(t('price.rate'), h('span', { class: 'with' }, h('input', { class: 'field mono', inputmode: 'decimal', maxlength: '8', value: now.text, autofocus: true, oninput: (e) => { now.text = e.target.value; look() } }), '%')),
      h('fieldset', {}, h('legend', {}, t('price.many_for')), h('div', { class: 'checks' }, part.cost.quantities.map((n) => h('label', {}, h('input', { type: 'checkbox', checked: now.on.has(n), onchange: (e) => { e.target.checked ? now.on.add(n) : now.on.delete(n); look() } }), t('cost.qty', { n }))))),
      h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: now.own, onchange: (e) => { now.own = e.target.checked } }), t('price.many_own'))) },
    foot: (d) => [h('span', { class: 'gap' }), cancelBtn(d), saveBtn(d, t('cost.do.change'), async () => { const a = await send('price.rates', { part: part.id, how: now.how, bp: toBp(now.text), quantities: [...now.on], own_too: now.own }); if (a?.clamped) say(t('price.clamped', { n: a.clamped })); return a }, { disabled: !ok() })],
  })
}
function processDialog(part) {
  let chosen = part.process_id
  const change = async (d, how) => { const a = await send('part.process', { id: part.id, rev: (U.part ?? part).rev, process: chosen, how }); if (a) { d.close(); if (how === 'replace' && hasLines(part)) saidUndo(t('cost.process_changed'), 'cost.undo', { part: part.id }) } return false }
  dialog({
    title: t('cost.process_title'), width: 520,
    body: (d) => { const p = S.processes.find((x) => x.id === chosen); return S.processes.length ? [
      h('div', { class: 'radio', role: 'radiogroup', 'aria-label': t('cost.process') }, namesFor(S.processes, part).map((x) => h('button', { type: 'button', role: 'radio', 'data-id': x.id, 'aria-checked': x.id === chosen, onclick: () => { chosen = x.id; d.redraw() } }, h('span', { class: 'nm' }, x.name), h('span', { class: 'hint' }, t('cost.template_lines', { n: x.operations.length }))))),
      p && p.currency && p.currency !== part.currency && h('p', { class: 'warn-line' }, t('cost.other_currency', { theirs: p.currency, ours: part.currency })),
      p && chosen !== part.process_id && hasLines(part) && h('p', { class: 'hint' }, t('cost.process_warn'))] : h('p', {}, t('cost.no_process')) },
    foot: (d) => { const same = chosen == null || chosen === part.process_id; return [h('span', { class: 'gap' }), cancelBtn(d),
      !S.processes.length ? btn(t('cost.to_templates'), () => { d.close(); go('setup/processes') }, 'main')
        : [hasLines(part) && workBtn(t('cost.process_keep'), () => change(d, 'keep'), '', { disabled: same }), workBtn(t(hasLines(part) ? 'cost.process_replace' : 'cost.process_take'), () => change(d, 'replace'), 'main', { disabled: same })]] },
  })
}

// ---------- the panel of one line ----------
const LINE_FIELDS = {
  block: ['x', 'y', 'z', 'allowance', 'density', 'price_e4'], bar: ['bar_length', 'grip', 'part_length', 'kerf', 'facing', 'bar_e4'], sheet: ['sheet_l', 'sheet_w', 'part_l', 'part_w', 'gap', 'sheet_e4'], direct: ['piece_e4'],
  inside: ['setup_cs', 'run_cs', 'setup_rate_e4', 'run_rate_e4'], outside: ['min_e4', 'piece_e4', 'area_rate_e4'], more: ['efficiency_bp', 'attended_bp', 'labor_rate_e4', 'crew'],
}
/** Fields that hold only what was given: the others fall back to the part or to a usual value. */
const GIVEN = /_cs$|^(setup_rate|run_rate|min|piece|area_rate|price|bar|sheet)_e4$|^(density|bar_length|sheet_l|sheet_w)$/
/** How a field of a line is shown and read, and the unit beside it. */
function fieldKind(key, line, part) {
  const unit = key === 'setup_cs' ? line.setup_unit : line.run_unit, cur = part.currency
  if (key.endsWith('_cs')) return { unit: t(`cost.unit.${unit}`), show: (v) => num(v / TIME[unit], 2), read: (x) => toCs(x, unit) }
  if (key.endsWith('_e4')) return { unit: key === 'price_e4' ? t(`cost.per.${line.per ?? 'kg'}`, { currency: cur }) : key.includes('rate') && key !== 'area_rate_e4' ? t('cost.per.hour', { currency: cur }) : key === 'area_rate_e4' ? t('cost.per.cm2', { currency: cur }) : cur, show: (v) => price(v, cur), read: toE4 }
  if (key.endsWith('_bp')) return { unit: '%', show: (v) => num(v / 100, 2), read: (x) => { const n = toBp(x); return n != null && n <= 10000 ? n : null } }
  if (key === 'density') return { unit: 'g/cm³', show: (v) => num(v, 4), read: readNumber }
  if (key === 'crew') return { unit: '', show: (v) => num(v, 2), read: readNumber }
  return { unit: part.unit, show: (v) => len(v, part.unit), read: (x) => toMm(x, part.unit) }
}
async function linePanel(kind, id) {
  await COST.saving
  const part = U.part, find = () => (kind === 'material' ? U.part?.cost.materials : U.part?.cost.operations)?.find((l) => l.id === id)
  const first = find()
  if (!first) return
  const base = kind === 'material' ? 'material_line' : 'operation', which = kind === 'material' ? 'material_line' : 'operation', locked = isLocked(part)
  let line = first, preview = null, asking = false, again = false, timer, offers = null, wasMethod = null, saved = false
  const now = { name: line.name, note: line.note ?? '', place: line.place, setup_unit: line.setup_unit, run_unit: line.run_unit, texts: {} }
  const shape = () => ({ ...line, ...now })
  const keys = () => kind === 'material' ? LINE_FIELDS[line.method] : now.place === 'outside' ? LINE_FIELDS.outside : [...LINE_FIELDS.inside, ...LINE_FIELDS.more]
  const change = () => {
    const set = {}, bad = []
    for (const k of ['name', 'note', ...(kind === 'operation' ? ['place', 'setup_unit', 'run_unit'] : [])]) if (now[k] !== (line[k] ?? '')) set[k] = typeof now[k] === 'string' ? now[k].trim() : now[k]
    for (const [k, text] of Object.entries(now.texts)) {
      if (!keys().includes(k)) continue
      const f = line.fields[k]
      if (text === null) { set[k] = null; continue }
      if (!text.trim()) { if (f?.own != null) set[k] = null; continue }
      const v = fieldKind(k, shape(), part).read(text)
      if (v == null || v < 0) bad.push(k)
      else if (v !== f?.own) set[k] = v
    }
    return { set, bad, dirty: Object.keys(set).length > 0 }
  }
  const ready = () => { const { bad, dirty } = change(); return !bad.length && (dirty || !!wasMethod) }
  const look = (d) => {
    const { bad } = change()
    for (const f of d.box.querySelectorAll('[data-field]')) f.setAttribute('aria-invalid', String(bad.includes(f.dataset.field)))
    const b = d.box.querySelector('#line-save')
    if (b) b.disabled = !ready()
    clearTimeout(timer)
    timer = setTimeout(() => ask(d), 250)
  }
  const ask = async (d) => {
    if (asking) { again = true; return }
    const { set, bad } = change()
    if (bad.length || !OVER.includes(d)) return
    asking = true
    try { preview = await call('cost.preview', { [which]: id, set }); if (OVER.includes(d)) byId('line-preview')?.replaceWith(shown()) } catch (e) { sayError(e) }
    asking = false
    if (again) { again = false; ask(d) }
  }
  const shown = () => {
    const a = preview ?? line, cur = part.currency
    return h('section', { id: 'line-preview', class: 'line-amounts' }, h('h3', {}, t('cost.preview')),
      h('table', { class: 'plain' }, h('thead', {}, h('tr', {}, [t('cost.quantity'), a.counts && t(`cost.counts.${line.method}`), t('cost.amount'), t('cost.one_piece')].filter(Boolean).map((x) => h('th', { scope: 'col' }, x)))),
        h('tbody', {}, part.cost.quantities.map((n, i) => h('tr', {}, h('td', { class: 'mono' }, comma(n)), a.counts && h('td', { class: 'mono' }, comma(a.counts[i])), a.amounts[i].missing ? h('td', { colspan: '2', class: 'miss' }, t(`cost.missing.${a.amounts[i].missing}`)) : [h('td', { class: 'mono' }, money(a.amounts[i].v, cur)), h('td', { class: 'mono' }, money(each(a.amounts[i].v, n), cur))])))),
      a.weight != null && h('p', { class: 'hint' }, t('cost.weight', { kg: num(a.weight, 4) })), a.pieces != null && h('p', { class: 'hint' }, t(`cost.pieces.${line.method}`, { n: a.pieces })), a.warn && h('p', { class: 'warn-line' }, t(`cost.warn_long.${a.warn}`)))
  }
  const row = (d, k) => {
    const f = line.fields[k] ?? { calc: null, own: null }, kindOf = fieldKind(k, shape(), part), id2 = `line-${k}`
    const unitPick = k.endsWith('_cs') && !locked, blank = now.texts[k] === null, calc = f.calc == null || blank ? '—' : kindOf.show(f.calc)
    const canBlank = !locked && f.calc != null && f.own == null && GIVEN.test(k), name = t(`cost.field.${k}`)
    return h('div', { class: 'fpair' }, h('label', { for: id2 }, t(`cost.field.${k}`), !unitPick && kindOf.unit && h('small', {}, kindOf.unit)),
      h('span', { class: 'mono calc' }, canBlank && icoBtn(blank ? 'undo' : 'x', t(blank ? 'cost.unblank' : 'cost.blank', { name }), () => { if (blank) delete now.texts[k]; else now.texts[k] = null; d.redraw(); look(d) }, {}, 's'), h('span', {}, calc)),
      h('span', { class: 'with' }, h('input', { class: `field mono ${f.own != null ? 'mine' : ''}`, id: id2, 'data-field': k, autofocus: k === keys()[0] && !locked, 'aria-label': t(`cost.field.${k}`), 'aria-description': [t('cost.calculated_is', { value: calc }), kindOf.unit].join(' '), inputmode: 'decimal', autocomplete: 'off', maxlength: '20', disabled: locked, 'data-tip': ownTip(f, (v) => `${kindOf.show(v)} ${kindOf.unit}`), value: now.texts[k] ?? (f.own == null ? '' : kindOf.show(f.own)), oninput: (e) => { now.texts[k] = e.target.value; look(d) } }),
        unitPick && pick(t('cost.unit_of', { name: t(`cost.field.${k}`) }), ['h', 'm', 's'].map((u) => [u, t(`cost.unit.${u}`)]), now[k === 'setup_cs' ? 'setup_unit' : 'run_unit'], (v) => {
          now[k === 'setup_cs' ? 'setup_unit' : 'run_unit'] = v
          d.redraw(); look(d)
        })))
  }
  const priceField = () => ({ block: 'price_e4', bar: 'bar_e4', sheet: 'sheet_e4', direct: 'piece_e4' })[line.method]
  const takeSaved = () => { line = find() ?? line; now.texts = {}; preview = null }
  const setMethod = async (d, method) => {
    const from = line.method
    if (!await sendFrom(d, 'material_line.change', { id, rev: line.rev, set: { method } }, () => { wasMethod ??= from; takeSaved(); if (OVER.includes(d)) { d.redraw(); look(d) } })) d.redraw()
  }
  /** `done` runs once it is saved, at once when there is nothing to save. */
  const save = (d, done) => {
    const { set, dirty } = change()
    const through = () => { saved = true; takeSaved(); done() }
    return dirty ? sendFrom(d, `${base}.change`, { id, rev: line.rev, set }, through) : through()
  }
  const keepLine = async (d) => { try { const a = await call('line.keep', { [which]: id }); say(t('cost.kept', { name: a.name ?? '' })); await load(true) } catch (e) { sayError(e) } if (OVER.includes(d)) d.redraw() }
  const title = kind === 'material' ? t('cost.material_line') : t('cost.operation_line')
  const more = kind === 'operation' && LINE_FIELDS.more.some((k) => { const f = line.fields[k]; return f && shownOf(f) !== { efficiency_bp: 10000, attended_bp: 10000, labor_rate_e4: 0, crew: 1 }[k] })
  let moreOpen = more
  const d = dialog({
    title, side: true, width: 440, id: 'line-panel',
    guard: async () => !change().dirty || locked || confirmAsk(t('cost.leave.title'), t('cost.leave.body'), t('cost.leave.yes'), true),
    onclose: () => { clearTimeout(timer); if (wasMethod && !saved) { const l = find(); if (l) send('material_line.change', { id, rev: l.rev, set: { method: wasMethod } }) } },
    body: (d) => { const source = line.source; return h('div', { class: 'fields' },
      labeled(t('cost.name'), h('input', { class: 'field', maxlength: '80', disabled: locked, value: now.name, oninput: (e) => { now.name = e.target.value; look(d) } })),
      kind === 'material' ? labeled(t('cost.method_title'), pick(t('cost.method_title'), ['block', 'bar', 'sheet', 'direct'].map((m) => [m, t(`cost.method.${m}`)]), line.method, (m) => setMethod(d, m), { disabled: locked }))
        : h('div', { class: 'seg', role: 'group', 'aria-label': t('cost.place') }, ['inside', 'outside'].map((p) => h('button', { type: 'button', disabled: locked, 'aria-pressed': now.place === p, onclick: () => { now.place = p; d.redraw(); look(d) } }, t(`price.scope.${p}`)))),
      h('div', { class: 'fpairs' }, h('div', { class: 'fpair cap-row' }, h('span', {}), h('span', {}, t('cost.calculated')), h('span', {}, t('cost.instead'))),
        (kind === 'material' ? LINE_FIELDS[line.method] : LINE_FIELDS[now.place]).map((k) => row(d, k))),
      offers?.length > 0 && !locked && h('div', { class: 'stockoffer' }, h('h3', {}, t('cost.stock_price')), offers.map((o) => h('button', { type: 'button', 'data-id': o.id, onclick: () => { now.texts[priceField()] = price(o.price_e4, part.currency); d.redraw(); look(d) } }, h('span', { class: 'nm' }, o.detail ? t('cost.stock_item', { name: o.name, detail: o.detail }) : o.name), h('b', { class: 'mono' }, price(o.price_e4, part.currency)))), h('p', { class: 'hint' }, t('cost.stock_no_currency'))),
      kind === 'operation' && now.place === 'inside' && h('details', { class: 'more', open: moreOpen, ontoggle: (e) => { moreOpen = e.target.open } }, h('summary', {}, svg('next', 14), t('cost.more')), h('div', { class: 'fpairs' }, LINE_FIELDS.more.map((k) => row(d, k)))),
      shown(),
      labeled(t('cost.note'), h('textarea', { class: 'field', rows: '3', maxlength: '1000', disabled: locked, value: now.note, oninput: (e) => { now.note = e.target.value; look(d) } })),
      h('div', { class: 'line-end' }, source?.kind && h('span', { class: 'hint' }, sourceText(source)), !locked && workBtn(t('cost.delete_this'), async () => { if (await deleteLine(kind, id, kind === 'material' ? lineName(line) : line.name || t('cost.no_name'))) { saved = true; d.close() } }, 'quiet danger', { id: 'line-delete' }))) },
    foot: (d) => locked ? [h('span', { class: 'hint' }, t('cost.locked')), h('span', { class: 'gap' }), cancelBtn(d, t('app.close'))] : [
      (kind === 'operation' || line.method === 'block') && workBtn(t(kind === 'material' ? 'cost.keep_material' : 'cost.keep_operation'), () => save(d, () => keepLine(d)), 'quiet', { id: 'line-keep' }),
      h('span', { class: 'gap' }), cancelBtn(d), workBtn(t('cost.do.save'), () => save(d, () => d.close()), 'main', { id: 'line-save', disabled: !ready() })],
  })
  if (kind === 'material' && !locked) call('others.prices', { q: line.name }).then((a) => { offers = a.items.slice(0, 3); if (offers.length && OVER.includes(d)) { d.redraw(); look(d) } }, () => {})
}
/** Where a value came from, in words. */
function sourceText(s) {
  if (!s?.kind) return ''
  return t(`cost.source.${s.kind}`, { number: s.number || t('app.unnamed') })
}

// ---------- the first cost, from past work ----------
/** What a draft puts in beside the times and the prices. */
const DRAFT_MORE = ['efficiency_bp', 'attended_bp', 'labor_rate_e4', 'crew', 'allowance', 'density', 'bar_length', 'grip', 'kerf', 'facing', 'sheet_l', 'sheet_w', 'gap']
function draftDialog(part) {
  const at = { d: null, off: null, failed: null, picks: new Map(), touched: false, waiting: false, offer: null, choosing: false, changed: false, turn: 0 }
  const cur = part.currency
  /** `keep`: what the person chose stays chosen. */
  const show = (d, keep = false) => { const was = keep ? at.picks : new Map(); Object.assign(at, { d, offer: null, picks: new Map(d.lines.map((l) => [l.key, was.get(l.key) ?? l.on])) }) }
  const stop = (off) => { at.turn++; Object.assign(at, { off, d: null, waiting: false }); box.redraw() }
  async function read(base) {
    const mine = ++at.turn
    Object.assign(at, { waiting: true, offer: null, failed: null, touched: false })
    try {
      const a = await call('draft', { part: part.id, ...(base ? { base } : {}) })
      if (mine !== at.turn || !OVER.includes(box)) return
      if (a.off) return stop(a.off)
      show(a.draft)
      box.redraw()
      if (!a.draft.base) { at.waiting = false; return box.redraw() }
      const b = await call('draft', { part: part.id, ...(base ? { base } : {}), ai: true })
      if (mine !== at.turn || !OVER.includes(box)) return
      at.waiting = false
      if (b.off) return stop(b.off)
      if (at.touched && b.draft.by === 'ai') at.offer = b.draft
      else show(b.draft, at.touched)
      box.redraw()
    } catch (e) {
      if (mine !== at.turn || !OVER.includes(box)) return
      at.waiting = false
      if (!at.d) at.failed = errorText(e)
      box.redraw()
    }
  }
  const lineTimes = (v, l) => {
    if (!v) return [h('span', { class: 'hint' }, t('cost.draft.none'))]
    const out = [], add = (k, text) => out.push(h('div', {}, h('span', { class: 'what' }, t(`cost.draft.${k}`)), ' ', h('span', { class: 'mono' }, text)))
    if (v.setup_cs != null) add('setup', time(v.setup_cs, v.setup_unit ?? l.to.setup_unit ?? 'm'))
    if (v.run_cs != null) add('run', time(v.run_cs, v.run_unit ?? l.to.run_unit ?? 'm'))
    if (v.setup_rate_e4 != null && v.setup_rate_e4 === v.run_rate_e4) add('rate', price(v.setup_rate_e4, cur, 0, true))
    else for (const k of ['setup_rate_e4', 'run_rate_e4']) if (v[k] != null) add(k === 'setup_rate_e4' ? 'setup_rate' : 'run_rate', price(v[k], cur, 0, true))
    for (const k of ['min_e4', 'piece_e4', 'area_rate_e4', 'bar_e4', 'sheet_e4']) if (v[k] != null) add(k.slice(0, -3), price(v[k], cur, 0, true))
    if (v.price_e4 != null) add(v.per === 'cm3' ? 'price_cm3' : 'price_kg', price(v.price_e4, cur, 0, true))
    const line = { ...l.to, ...v }
    for (const k of DRAFT_MORE) if (v[k] != null) { const { unit, show: said } = fieldKind(k, line, part); out.push(h('div', {}, h('span', { class: 'what' }, t(`cost.field.${k}`)), ' ', h('span', { class: 'mono' }, unit === '%' ? `${said(v[k])}%` : `${said(v[k])} ${unit}`.trim()))) }
    return out.length ? out : [h('span', { class: 'hint' }, t('cost.draft.no_time'))]
  }
  const lineRow = (l) => {
    const name = l.kind === 'material' && l.to.method ? t('cost.material_name', { name: l.name, method: t(`cost.method.${l.to.method}`) }) : l.name
    return h('tr', { 'data-id': l.key, class: at.picks.get(l.key) ? '' : 'off' },
      h('td', {}, h('input', { type: 'checkbox', checked: at.picks.get(l.key), 'aria-label': name, onchange: (e) => { at.touched = true; at.picks.set(l.key, e.target.checked); box.redraw() } })),
      h('td', {}, h('b', {}, name), h('div', { class: 'hint' }, l.action === 'add' ? t('cost.draft.adds') : l.own ? t('cost.draft.yours') : t('cost.draft.changes'))),
      h('td', { 'data-head': t('cost.draft.now') }, lineTimes(l.now, l)), h('td', { class: 'to', 'data-head': t('cost.draft.to') }, lineTimes(l.to, l)),
      h('td', { class: 'hint', 'data-head': t('cost.draft.from') }, sourceText(l.source), l.source?.at && l.source.kind !== 'process' && h('div', {}, when(l.source.at)), l.source?.other_material && h('div', { class: 'miss' }, t('cost.other_material'))))
  }
  const baseCard = (b) => h('div', { class: 'base' }, pastPicture(b.file), h('div', { class: 'who' }, h('div', { class: 'inrow' }, h('b', { class: 'mono nm' }, b.number || t('app.unnamed')), b.revision && h('span', { class: 'tag' }, b.revision), matchTag(b.match_bp), b.actual && h('span', { class: 'tag' }, t('similar.actual'))),
    at.d.why && h('p', {}, at.d.why), h('span', { class: 'hint' }, howText(at.d.how))),
    at.d.others?.length > 1 && btn(t('cost.draft.other'), () => { at.choosing = !at.choosing; box.redraw() }, '', { id: 'draft-other', 'aria-expanded': at.choosing }))
  const body = (d) => {
    d.box.setAttribute('aria-busy', String(at.waiting))
    if (at.failed) return h('div', { class: 'blank' }, h('p', {}, at.failed), btn(t('cost.do.again'), () => { read(); box.redraw() }))
    if (at.off) return h('p', {}, t(`cost.draft.need.${at.off}`))
    if (!at.d) return h('div', { class: 'blank', role: 'status' }, spin(), h('p', {}, t('cost.draft.looking')))
    const { base, others = [], learned, cautions = [], lines, by } = at.d
    return [
      at.changed && h('p', { class: 'warn-line', role: 'alert' }, t('cost.draft.changed')),
      base ? baseCard(base) : h('div', { class: 'note' }, h('p', {}, t('cost.draft.no_past')), h('div', {}, btn(t('import.title'), () => { box.close(); importDialog() }))),
      at.choosing && h('ul', { class: 'others' }, others.map((o) => h('li', {}, h('button', { type: 'button', 'data-id': o.id, 'aria-pressed': o.id === base?.id, onclick: () => { at.choosing = false; if (o.id !== base?.id) read(o.id); box.redraw() } }, pastPicture(o.file), h('b', { class: 'mono nm' }, o.number || t('app.unnamed')), o.revision && h('span', { class: 'tag' }, o.revision), matchTag(o.match_bp), h('span', { class: 'gap' }), h('span', { class: 'hint' }, t(o.actual ? 'similar.actual' : 'similar.no_actual')))))),
      h('div', { class: 'ai-line', role: 'status' }, at.waiting ? [spin(), t('cost.draft.waiting')] : at.offer ? [h('span', { class: 'dot' }), t('cost.draft.offer'), btn(t('cost.draft.see_offer'), () => { at.touched = false; show(at.offer); box.redraw() }, 'small', { id: 'draft-offer' })] : base && by === 'rules' ? t('cost.draft.by_rules') : ''),
      learned && h('div', { class: 'last' }, svg('info'), h('div', {}, h('b', {}, t('cost.last_time')), ' ', learned)),
      cautions.length > 0 && h('div', { class: 'last ai' }, h('span', { class: 'dot', title: t('cost.draft.by_ai') }), h('div', {}, h('b', {}, t('cost.draft.watch')), h('ul', {}, cautions.map((c) => h('li', {}, c))))),
      lines.length ? h('table', { class: 'prop', id: 'draft-lines' }, h('thead', {}, h('tr', {}, h('th', {}), ['line', 'now', 'to', 'from'].map((k) => h('th', { scope: 'col' }, t(`cost.draft.${k}`))))), h('tbody', {}, lines.map(lineRow))) : h('p', {}, t('cost.draft.nothing')),
      h('p', { class: 'hint end' }, t('cost.draft.price_yours'))]
  }
  const use = async () => {
    const keys = [...at.picks].filter(([, on]) => on).map(([k]) => k)
    try {
      // Only the last draft is kept, and that is the offer nobody took: the one on the screen is made once more.
      if (at.offer) { const same = await call('draft', { part: part.id, base: at.d.base?.id }); if (same.off) return stop(same.off); show(same.draft, true) }
      const a = await call('draft.use', { part: part.id, stamp: at.d.stamp, keys })
      if (a.changed) { at.turn++; Object.assign(at, { changed: true, waiting: false }); show(a.draft, true); return box.redraw() }
      if (a.off) return stop(a.off)
      if (!take(a)) return
      at.turn++
      box.close()
      await load(true)
      saidUndo(t('cost.draft.used', { n: keys.length }), 'cost.undo', { part: part.id })
    } catch (e) { sayError(e) }
  }
  const box = dialog({
    title: t('cost.draft.title'), width: 720, id: 'draft-box', body,
    foot: (d) => { const n = [...at.picks.values()].filter(Boolean).length; return [h('span', { class: 'hint' }, at.d ? t('cost.draft.chosen', { n, all: at.picks.size }) : ''), h('span', { class: 'gap' }), cancelBtn(d, at.off ? t('app.close') : undefined, { id: 'draft-cancel' }), at.d && workBtn(t('cost.draft.use'), use, 'main', { id: 'draft-use', disabled: !n })] },
    onclose: () => { at.turn++ },
  })
  read()
}
const howText = (how) => how ? t(`cost.draft.how.${how.material === 'any' ? 'any' : 'family'}${how.process ? '_process' : ''}`, { pct: how.pct }) : ''

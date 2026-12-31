// One invoice beside its order: the head, the lines, what differs, and saving. The source is in source.js, the decision in decide.js.
const HEAD = ['order_no', 'supplier', 'ship', 'currency', 'subtotal', 'tax', 'total', 'line_count']
const HEAD_MORE = ['account', 'due', 'terms', 'number', 'issued', 'received', 'voyage', 'bill_to', 'deliver_to', 'rate', 'rate_date', 'note']
const HEAD_QUIET = ['tax', 'terms', 'number', 'received', 'voyage', 'bill_to', 'deliver_to', 'rate', 'rate_date', 'note']
const HEAD_NUMBERS = ['subtotal', 'tax', 'total', 'rate']
const LINE_NUMBERS = ['qty', 'price', 'discount', 'amount']
const LINE_KEEPS = ['text', 'part_no', 'qty', 'unit', 'price', 'discount', 'amount', 'order_line', 'hand', 'ship', 'voyage', 'kind']
const KINDS = ['port', 'agency', 'cargo', 'fuel', 'commission', 'ets', 'fueleu', 'parts', 'stores', 'repair', 'lube', 'insurance', 'crew', 'other']
const LIST_OF = { supplier: 'dl-suppliers', ship: 'dl-ships', voyage: 'dl-voyages', currency: 'dl-currencies' }
const MAX_LINES = 300
const NARROW = 900

// `base` is what the server keeps, `now` what is shown: `base`, or the answer to what is typed but not saved.
let INV = null
let newLines = 0
const shared = () => window.SHARED ?? {}
const startOn = (rest, inv) => ({ rest, base: inv, now: inv, side: inv, set: {}, rows: null, order: undefined, auto: {}, removed: [], more: !inv.id, v: 0, got: 0, sent: null, timer: 0, saving: false, busy: '', err: '', gone: false, turned: '', show: 'match', opened: new Set(), chosen: new Set(), reasons: false, shut: new Set(), nodes: new Map(), wasExtra: new Map() })
const blankInvoice = () => ({ id: null, set: { currency: '' }, head: HEAD.map((field) => ({ field, order: null, invoice: null, diff: null, percent: null, ok: null })), lines: [], reasons: [], notes: [], checks: [], files: [], events: [], cost: [], order_lines: [], origin: {}, unsure: [], supplier: null, order: null, mode: 'order', state: 'new', result: 'none', reading: '', account: { status: 'none' }, matched: { n: 0, of: 0 } })
const isLocked = () => ['approved', 'rejected'].includes(INV.base.state)
const modeNow = () => INV.set.mode ?? INV.now.mode ?? 'order'
const isAnswered = () => INV.got === INV.v
const currencyNow = () => headValue('currency') || ''

// ---------- what is typed ----------
const plain = (text) => { const { group, point } = marks(); return String(text ?? '').replace(/[\s\u00a0\u202f]/g, '').replaceAll(group, '').replace(point, '.') }
function isSame(text, was, number) {
  const [a, b] = [String(text ?? '').trim(), String(was ?? '')]
  if (a === b) return true
  return number && !!a && !!b && /^-?\d*\.?\d+$/.test(plain(a)) && Number(plain(a)) === Number(b)
}
/** "1.234" alone could be read as a thousand and more. A fourth digit says that it is a fraction. */
const exact = (v) => (/^-?\d{1,3}\.\d{3}$/.test(v ?? '') ? `${v}0` : v)
const pick = (line) => Object.fromEntries(LINE_KEEPS.map((k) => [k, line[k] ?? (LINE_NUMBERS.includes(k) || k === 'order_line' ? null : k === 'hand' ? false : '')]))
const blankRow = (v = {}) => ({ key: `n${++newLines}`, id: null, v: { ...pick({}), ...v }, typed: Object.fromEntries(Object.keys(v).map((k) => [k, true])) })
const isBlank = (r) => ['text', 'part_no', 'qty', 'price', 'amount', 'kind'].every((k) => !r.v[k])
const rowsOf = (lines) => lines.map((l) => ({ key: String(l.id), id: l.id, v: pick(l), typed: {} }))
const rowsNow = () => INV.rows ?? rowsOf(INV.base.lines)
const lineToSend = (r) => ({ id: r.id, ...r.v, ...Object.fromEntries(LINE_NUMBERS.map((k) => [k, r.typed[k] ? r.v[k] : exact(r.v[k])])) })
const linesToSend = () => INV.rows.filter((r) => r.id || !isBlank(r)).map(lineToSend)
function hasDraft() {
  if (!INV) return false
  return Object.values(INV.set).some((v) => INV.base.id || v) || INV.order !== undefined || (INV.rows != null && JSON.stringify(linesToSend()) !== JSON.stringify(rowsOf(INV.base.lines).map(lineToSend)))
}
function toSend(more = {}) {
  const { base } = INV
  return { ...(base.id ? { id: base.id, rev: base.rev } : {}), set: { ...INV.set }, ...(INV.rows ? { lines: linesToSend() } : {}), ...(INV.order !== undefined ? { order_id: INV.order } : {}), ...more }
}
const shownText = (v, number) => (v == null || v === '' ? '' : number ? num(v) : String(v))
/** What the field holds: the typed text until the server has read it, then as the server read it. */
function headValue(f) {
  return f in INV.set && !isAnswered() ? INV.set[f] : INV.now.set[f] ?? INV.set[f] ?? ''
}
const headText = (f) => (f in INV.set && !isAnswered() ? INV.set[f] : shownText(headValue(f), HEAD_NUMBERS.includes(f)))
function setHead(f, text) {
  const was = INV.base.set[f] ?? ''
  if (f in INV.set ? INV.set[f] === text : isSame(text, was, HEAD_NUMBERS.includes(f))) return
  if (isSame(text, was, HEAD_NUMBERS.includes(f))) delete INV.set[f]
  else INV.set[f] = text
  delete INV.auto[f]
  if (f === 'supplier') fillFromSupplier(text)
  touch()
}
function fillFromSupplier(name) {
  const s = (shared().suppliers ?? []).find((x) => x.name.toLowerCase() === name.trim().toLowerCase())
  if (!s) return
  for (const f of ['currency', 'terms']) {
    if (!s[f] || (headValue(f) && !INV.auto[f])) continue
    INV.set[f] = s[f]
    INV.auto[f] = true
  }
  if (Object.keys(INV.auto).length) setTimeout(drawInvoice)
}
const findRow = (key) => INV.rows?.find((r) => r.key === key)
const editRows = () => (INV.rows ??= rowsOf(INV.base.lines))
function setLine(key, f, value) {
  const shown = viewRows().find((r) => r.key === key)
  const was = INV.base.lines.find((l) => String(l.id) === key)
  const number = LINE_NUMBERS.includes(f)
  if (!shown || (shown.typed[f] ? shown.v[f] === value : isSame(value, shown.v[f], number))) return
  editRows()
  const row = findRow(key)
  if (was && isSame(value, was[f], number)) { row.v[f] = pick(was)[f]; delete row.typed[f] } else { row.v[f] = value; row.typed[f] = true }
  touch()
}
function setLines(keys, values) {
  editRows()
  for (const key of keys) for (const [f, v] of Object.entries(values)) { const row = findRow(key); if (row) { row.v[f] = v; row.typed[f] = true } }
  touch(0)
  drawInvoice()
}
const linkLine = (key, id) => setLines([key], { order_line: id, hand: true })

/** Something was typed: the comparison is asked again when the person has stopped for a moment. */
function touch(ms = 400) {
  INV.v++
  clearTimeout(INV.timer)
  INV.timer = setTimeout(compareAgain, ms)
  const save = byId('save')
  if (save && !INV.saving) save.disabled = !hasDraft()
}
async function compareAgain() {
  const me = INV, v = me.v
  if (me.saving) return
  let answer = null, err = ''
  if (hasDraft()) {
    const args = toSend({ dry: true })
    const keys = me.rows?.filter((r) => r.id || !isBlank(r)).map((r) => r.key) ?? null
    try { answer = await call('invoice.save', args) } catch (e) { err = errorText(e) }
    if (me === INV && v === me.v) me.sent = keys
  }
  while (TYPED.composing) await TYPED.composing
  if (me !== INV || v !== me.v || !byId('inv')) return
  me.err = err
  if (!hasDraft()) answer = { invoice: me.base }
  if (answer?.invoice) Object.assign(me, { now: answer.invoice, got: v })
  drawInvoice()
}

/** Each line with what the server worked out for it (`c`). */
function viewRows() {
  const { now } = INV, rows = rowsNow()
  const byIdOf = new Map(now.lines.map((l) => [l.id, l]))
  const inOrder = INV.sent?.length === now.lines.length ? new Map(INV.sent.map((k, i) => [k, now.lines[i]])) : null
  return rows.map((r) => ({ ...r, c: (r.id && byIdOf.get(r.id)) || (now !== INV.base && inOrder?.get(r.key)) || null }))
}
const lineValue = (r, f) => (r.typed[f] && !(isAnswered() && r.c) ? r.v[f] : r.c?.[f] ?? r.v[f])
const lineText = (r, f) => (r.typed[f] && !(isAnswered() && r.c) ? r.v[f] ?? '' : shownText(lineValue(r, f), LINE_NUMBERS.includes(f)))

// ---------- saving ----------
async function saveInvoice(more = {}) {
  if (!INV || INV.saving || !hasDraft() || isLocked()) return false
  const me = INV, sent = toSend(more), rows = JSON.stringify(me.rows)
  clearTimeout(me.timer)
  me.saving = true
  drawInvoice()
  let answer
  try { answer = await call('invoice.save', sent) } catch (e) { me.err = errorText(e); sayError(e) }
  me.saving = false
  if (me !== INV) return false
  if (answer?.invoice) {
    for (const [f, v] of Object.entries(sent.set)) if (me.set[f] === v) delete me.set[f]
    if (JSON.stringify(me.rows) === rows) Object.assign(me, { rows: null, sent: null, removed: [] })
    Object.assign(me, { order: undefined, auto: {}, base: answer.invoice, now: answer.invoice, side: { ...me.side, ...answer.invoice }, err: '', gone: false, turned: '' })
    me.got = ++me.v
    if (hasDraft()) touch()
    if (document.activeElement && isTypedIn(document.activeElement)) TYPED.saved(document.activeElement)
    say(t('act.saved'))
    if (me.rest !== String(answer.invoice.id)) {
      me.rest = String(answer.invoice.id)
      goTo(`invoices/${me.rest}`)
    } else drawInvoice()
    refresh()
    return true
  }
  if (answer?.gone) me.gone = true
  if (answer?.locked) me.turned = answer.locked
  if (answer?.conflict) openConflict(answer)
  touch()
  drawInvoice()
  return false
}
function saveAsNew() {
  const { now } = INV
  INV.rows = viewRows().map((r) => ({ ...r, id: null, key: r.id ? `n${++newLines}` : r.key, v: { ...r.v, order_line: null, hand: false } }))
  INV.set = { ...now.set, ...INV.set, mode: modeNow() }
  for (const f of HEAD_NUMBERS) INV.set[f] = exact(INV.set[f])
  Object.assign(INV, { base: blankInvoice(), side: blankInvoice(), gone: false, order: undefined, sent: null })
  return saveInvoice()
}
async function openConflict({ conflict, rev }) {
  const me = INV
  const said = (f, v) => (f === 'lines' ? t('inv.lines_n', { n: v?.length ?? 0 }) : f === 'mode' ? t(v === 'cost' ? 'inv.use_cost' : 'inv.use_order') : f === 'account' ? h('span', { 'data-tting-private': true }, v || '—') : shownText(v, HEAD_NUMBERS.includes(f)))
  const picks = await pickConflict(conflict, (f) => t(`field.${f}`), said)
  if (!picks || me !== INV) return
  for (const { field: f } of conflict) {
    if (picks[f] === 'mine') continue
    if (f === 'lines') Object.assign(me, { rows: null, order: undefined, removed: [] })
    else delete me.set[f]
  }
  if (hasDraft()) return saveInvoice({ rev, force: true })
  refresh()
}
/** What works on what is saved asks to save first. */
function needsSaved() {
  if (!hasDraft()) return false
  say(t('decide.no_unsaved'), { act: [t('act.save'), () => saveInvoice()] })
  return true
}
/** A call that changes this invoice at once and answers with it. */
async function change(what, method, args) {
  if (INV.busy) return null
  const me = INV
  me.busy = what
  drawInvoice()
  try {
    const a = await call(method, { id: me.base.id, ...args })
    if (me === INV && a?.invoice) takeInvoice({ ...me.side, ...a.invoice })
    return a
  } catch (e) { sayError(e); return null } finally {
    me.busy = ''
    if (me === INV && byId('inv')) drawInvoice()
  }
}
/** What came from the server takes the place of what is shown. What is typed stays, on top of it when nobody else changed the same. */
function takeInvoice(inv) {
  const { base } = INV
  INV.side = inv
  const apart = Object.keys(INV.set).some((f) => (f === 'mode' ? inv.mode !== base.mode : !isSame(inv.set[f], base.set[f]))) || ((INV.rows || INV.order !== undefined) && JSON.stringify([inv.lines.map(pick), inv.order?.id]) !== JSON.stringify([base.lines.map(pick), base.order?.id]))
  if (!hasDraft()) {
    clearTimeout(INV.timer)
    Object.assign(INV, { base: inv, now: inv, rows: null, order: undefined, sent: null, err: '', turned: '', removed: [], set: {} })
    INV.got = ++INV.v
    return
  }
  INV.turned = ['approved', 'rejected'].includes(inv.state) ? inv.state : ''
  if (apart || INV.turned) return
  INV.base = inv
  touch()
}
const isFieldIn = (el) => isTypedIn(el) || el?.isContentEditable

/** Another invoice begins at its top, with nothing of the one before. */
function begin(rest, inv) {
  clearTimeout(INV?.timer)
  byId('inv')?.remove()
  INV = startOn(rest, inv)
}

SCREENS.invoice = {
  async read(rest) {
    if (rest === 'new') {
      return () => {
        const stays = byId('inv') && INV?.rest === 'new'
        if (!stays) { begin('new', blankInvoice()); INV.rows = [blankRow()]; INV.opened.add(INV.rows[0].key) }
        drawInvoice()
        if (!stays) setTimeout(() => byId('inv-supplier')?.focus())
      }
    }
    let inv = null
    // What is typed outlives the invoice. Without it main.js says that it is gone and shows the list.
    try { inv = await call('invoice.get', { id: Number(rest), list: listFilter() }) } catch (e) { if (INV?.rest !== rest || !this.dirty() || !String(e?.message ?? e).includes('error.not_there')) throw e }
    return () => {
      if (!inv) INV.gone = true
      else if (byId('inv') && INV?.rest === rest) takeInvoice(inv)
      else begin(rest, inv)
      drawInvoice()
    }
  },
  draw: () => drawInvoice(),
  dirty: () => !!byId('inv') && hasDraft(),
  files(items) {
    if (!INV?.base.id || isLocked()) return
    const what = INV.side.files.some((f) => f.what === 'invoice') ? 'extra' : 'invoice'
    return sendFiles(items, { what, invoice: INV.base.id, done: refresh })
  },
}

// ---------- the screen ----------
/** A window that gives the cursor back also when what opened it was drawn anew meanwhile. */
function openHere(o) {
  const from = document.activeElement
  const back = from && from !== document.body ? again(from) : () => null
  return openWindow({ ...o, closed: () => { o.closed?.(); setTimeout(() => { if (!OPENED.length && document.activeElement === document.body) back()?.focus({ preventScroll: true }) }) } })
}
function drawInvoice() {
  if (!INV) return
  drawAround(() => {
    if (!byId('inv')) {
      put('screen', h('section', { id: 'inv', class: 'inv' },
        h('header', { id: 'inv-head', class: 'inv-head' }), h('div', { id: 'band', class: 'band none' }), h('div', { id: 'inv-under' }), h('div', { id: 'inv-chips' }),
        h('div', { id: 'inv-panes', class: 'panes' }, h('div', { id: 'match', class: 'pane match-pane' }), h('section', { id: 'source', class: 'pane source' }), h('div', { id: 'checks', class: 'pane checks' })),
        h('div', { id: 'inv-lists' })))
      INV.nodes.clear()
    }
    put('inv-lists', Object.entries({ suppliers: (shared().suppliers ?? []).map((s) => s.name), ships: shared().ships, voyages: shared().voyages, currencies: shared().currencies }).map(([k, all]) => h('datalist', { id: `dl-${k}` }, (all ?? []).map((v) => h('option', { value: v })))))
    drawHead()
    drawBand()
    drawUnder()
    drawChecks()
    drawMatch()
    drawSource()
    const panes = byId('inv-panes')
    panes.dataset.show = INV.show
    panes.classList.toggle('folded', isFolded())
    panes.classList.toggle('bare', !INV.side.id)
    panes.classList.toggle('checked', INV.now.checks.length > 0)
  })
  for (const el of document.querySelectorAll('#match textarea')) grow(el)
}
function grow(el) { el.style.height = 'auto'; el.style.height = `${Math.max(28, el.scrollHeight + 2)}px` }

function drawHead() {
  const { base, side } = INV
  const number = headValue('number'), isNew = !base.id
  put('inv-head',
    icoBtn('left', t('act.back'), () => goTo('invoices'), { id: 'back' }),
    h('h1', { class: 'cut', title: number || null }, isNew ? t('inv.new') : number || t('list.no_number')),
    h('span', { class: 'cut inv-who' }, isNew ? '' : headValue('supplier') || t('list.no_supplier')),
    !isNew && h('span', { id: 'inv-state' }, pill(side.state)),
    side.sample && h('span', { class: 'pill plain' }, t('list.sample')),
    side.refund && h('span', { class: 'pill plain' }, t('list.refund')),
    h('span', { class: 'gap' }),
    isFolded() && btn([svg('fold'), t('source.unfold')], () => foldSource(false), 'unfold', { id: 'source-unfold' }),
    !isNew && [icoBtn('left', t('inv.prev'), () => goTo(`invoices/${side.prev}`), { id: 'prev', disabled: !side.prev }), icoBtn('right', t('inv.next'), () => goTo(`invoices/${side.next}`), { id: 'next', disabled: !side.next })],
    !isLocked() && btn([INV.saving && spin(), t('act.save')], () => saveInvoice(), isNew ? 'main' : '', { id: 'save', disabled: INV.saving || !hasDraft() }),
    !isNew && btn(t('inv.decide'), openDecide, 'main', { id: 'decide' }),
    !isNew && icoBtn('more', t('act.menu'), (e) => openMenu(e.currentTarget, [
      !isLocked() && !isReading() && side.files.some((f) => f.what === 'invoice') && [t('reading.again'), readAgain, { id: 'read-again' }],
      !isLocked() && [t('source.attach'), attachFile],
      [t('act.delete'), deleteInvoice, { danger: true, id: 'inv-delete', disabled: side.state === 'approved' }],
    ]), { id: 'inv-menu', 'aria-haspopup': 'menu', 'aria-expanded': 'false' }))
}
async function deleteInvoice() {
  const me = INV
  if (!(await confirmAsk(t('inv.delete_title', { number: me.base.set.number || t('list.no_number') }), t('inv.delete_body'), t('act.delete'), true))) return
  try {
    await call('invoice.delete', { id: me.base.id })
    Object.assign(me, { set: {}, rows: null, order: undefined })
    say(t('act.deleted'))
    goTo('invoices')
  } catch (e) { sayError(e) }
}
const attachFile = () => pickFiles({ what: 'extra', invoice: INV.base.id, done: refresh })

// ---------- the band and what stands under it ----------
const isReading = () => ['waiting', 'reading'].includes(INV.side.reading)
function goReason(r) {
  if (r.vars?.id && ['same_number', 'alike', 'same_rejected'].includes(r.code)) return goTo(`invoices/${r.vars.id}`)
  if (r.line) return goPart(`line:${r.line}`)
  goPart(r.field ?? r.vars?.field ?? (r.code.startsWith('cost') || r.code === 'no_expected' ? 'cost' : r.code === 'no_match' ? 'order_no' : 'lines'))
}
/** Goes to a field, a line or the lines, and shows for a second where it is. */
function goPart(to) {
  if (INV.show !== 'match') { INV.show = 'match'; drawInvoice() }
  if (HEAD_QUIET.includes(to) && !INV.more) showQuiet(to)
  const key = /^line:(.+)/.exec(to)?.[1]
  const at = key ? document.querySelector(`#lines [data-id="${CSS.escape(key)}"], #extra [data-id="${CSS.escape(key)}"]`) : to === 'lines' ? byId('lines-part') : to === 'cost' ? byId('cost-part') ?? byId('lines-part') : document.querySelector(`#match [data-row="${CSS.escape(to === 'mode' ? 'order_no' : to)}"]`)
  if (!at) return
  at.scrollIntoView({ block: to === 'lines' || to === 'cost' ? 'start' : 'center' })
  at.classList.remove('flash')
  void at.offsetWidth
  at.classList.add('flash')
  setTimeout(() => at.classList.remove('flash'), 1000)
  ;(at.querySelector('input:not([type=checkbox]), textarea') ?? at.querySelector('button'))?.focus({ preventScroll: true })
}
function drawBand() {
  const { now, side } = INV, band = byId('band')
  const gap = h('span', { class: 'gap' })
  if (isReading()) {
    band.className = 'band none'
    return put('band', spin(), h('strong', {}, t(`reading.${side.reading}`)), h('span', { class: 'band-why' }, t('reading.waits')), gap, btn(t('act.stop'), () => change('stop', 'invoice.stop', {}).then(refresh), 'small', { id: 'read-stop' }))
  }
  band.className = `band ${now.result}`
  band.hidden = !INV.base.id && !hasDraft()
  const wide = innerWidth >= NARROW, seen = now.reasons.slice(0, wide ? 2 : 1), rest = now.reasons.length - seen.length
  const line = now.result === 'ok' ? h('span', { class: 'band-why' }, t(modeNow() === 'cost' ? 'inv.ok_cost' : 'inv.ok_line'))
    : now.result === 'none' ? h('span', { class: 'band-why' }, t('inv.none_line'))
    : h('span', { class: 'band-why' }, seen.map((r, i) => [i > 0 && ' · ', h('button', { type: 'button', class: 'band-go', onclick: () => goReason(r) }, reason(r))]))
  put('band', svg(RESULT_ICON[now.result], 18), h('strong', {}, t(`result.${now.result}`)), line,
    now.reasons.length > 0 && now.result !== 'none' && btn([rest > 0 ? t('inv.more_reasons', { n: rest }) : t('inv.all_reasons'), svg(INV.reasons ? 'rise' : 'caret', 14)], () => { INV.reasons = !INV.reasons; drawInvoice() }, 'small', { id: 'reasons', 'aria-expanded': INV.reasons, 'aria-controls': 'reason-list' }),
    gap,
    now.result === 'none' && !isLocked() && [btn(t('inv.add_order'), addOrder, 'small', { id: 'band-order' }), modeNow() !== 'cost' && btn(t('inv.use_cost'), () => setMode('cost'), 'small', { id: 'band-cost' })],
    INV.base.id && ['look', 'stop'].includes(now.result) && now.reasons.length > 0 && btn(t('inv.ask'), openAsk, 'small', { id: 'ask' }))
}
const addOrder = () => openOrderAdd({ number: headValue('order_no'), supplier: headValue('supplier'), ship: headValue('ship'), currency: headValue('currency') })
function setMode(mode) {
  if (mode === INV.base.mode) delete INV.set.mode
  else INV.set.mode = mode
  touch(0)
  drawInvoice()
}
function drawUnder() {
  const { base, now, side } = INV, out = []
  const strip = (cls, ...in_) => h('div', { class: `under strip ${cls}` }, in_)
  if (INV.gone) out.push(strip('stop', svg('look'), h('span', {}, t('inv.gone')), h('span', { class: 'gap' }), btn(t('inv.save_new'), saveAsNew, 'small', { id: 'save-new' })))
  if (INV.turned) out.push(strip('look', svg('lock'), h('span', {}, t('inv.state_changed', { state: t(`state.${INV.turned}`) })), h('span', { class: 'gap' }), btn(t('decide.reopen'), () => change('reopen', 'invoice.reopen', {}), 'small')))
  if (INV.err) out.push(h('div', { class: 'under strip stop', role: 'alert' }, svg('look'), h('span', {}, INV.err)))
  if (INV.reasons && now.reasons.length) out.push(h('ul', { class: 'under reason-list', id: 'reason-list' }, now.reasons.map((r) => h('li', {}, h('button', { type: 'button', class: 'link', onclick: () => goReason(r) }, reason(r))))))
  if (['failed', 'stopped'].includes(side.reading)) out.push(strip('look', svg('look'), h('strong', {}, t(`reading.${side.reading}`)), side.error && h('span', {}, errorText(side.error)), h('span', { class: 'gap' }), !isLocked() && btn(t('reading.again'), readAgain, 'small', { id: 'read-again' })))
  if (now.account.status === 'changed' && !now.account.checked) out.push(accountBlock())
  if (base.decided?.changed && isLocked()) out.push(strip('look', svg('look'), h('span', {}, t(base.state === 'approved' ? 'inv.then_now' : 'inv.rejected_then_now', { was: t(`result.${base.decided.result}`), now: t(`result.${base.result}`) }))))
  if (isLocked()) out.push(strip('', svg('lock'), h('span', {}, t(`inv.locked_${base.state}`))))
  if (now.notes?.length) out.push(h('ul', { class: 'under notes' }, now.notes.map((n) => h('li', {}, h('button', { type: 'button', onclick: () => goReason({ ...n, field: n.field ?? { first_account: 'account', date_order: 'issued', due_before: 'due', percent_only: 'rate', refund: 'total' }[n.code] }) }, reason(n))))))
  put('inv-under', out)
}
function accountBlock() {
  const how = h('input', { class: 'field', id: 'account-how', maxlength: 300, placeholder: t('inv.account_how_hint'), oninput: () => { byId('account-ok').disabled = !how.value.trim() } })
  how.value = INV.how ?? ''
  how.addEventListener('input', () => { INV.how = how.value })
  return h('div', { class: 'under account' },
    h('dl', { 'data-tting-private': true }, h('div', {}, h('dt', {}, t('inv.account_was')), h('dd', {}, INV.now.account.was ?? '—')), h('div', {}, h('dt', {}, t('inv.account_now')), h('dd', {}, headValue('account')))),
    !isLocked() && h('div', { class: 'account-do' }, h('p', { class: 'sub' }, t('inv.account_warn')),
      h('form', { class: 'bar', onsubmit: (e) => { e.preventDefault(); checkAccount() } }, h('label', { class: 'lab gap' }, t('inv.account_how'), how), h('button', { class: 'btn', id: 'account-ok', type: 'submit', disabled: !(INV.how ?? '').trim() || !!INV.busy }, INV.busy === 'account' && spin(), t('inv.account_checked')))))
}
async function checkAccount() {
  if (needsSaved()) return
  const how = (INV.how ?? '').trim()
  if (how && (await change('account', 'invoice.account', { how }))) { INV.how = ''; refresh() }
}
async function readAgain() {
  if (needsSaved()) return
  const go = async (lines) => { if ((await aiAllowed()) === null) return; await change('read', 'invoice.read', { lines }); refresh() }
  if (!INV.base.lines.length) return go('replace')
  const w = openHere({ id: 'read-lines', width: 440, draw: () => ({
    title: t('reading.replace_title'), body: h('p', {}, t('reading.replace_body')),
    foot: [btn(t('reading.keep'), () => { w.close(); go('keep') }), btn(t('reading.replace'), () => { w.close(); go('replace') }, 'main')],
  }) })
}

// ---------- what is there and what is missing ----------
const checkName = (group, key) => t(group === 'need' ? `field.${key}` : `check.${key}`)
function goCheck(group, item) {
  if (item.to) return goPart(item.to)
  const { now } = INV
  const line = now.reasons.find((r) => r.line)
  const to = { linked: 'order_no', head: now.head.find((r) => r.ok === false)?.field ?? 'order_no', lines: line ? `line:${line.line}` : 'lines', sums: 'subtotal', no_dup: 'number', cost: 'cost', billed_received: 'lines' }[item.key]
  goPart(to ?? item.key)
}
function drawChecks() {
  const groups = INV.now.checks
  const isOff = (g) => g.items.length > 0 && g.items.every((x) => x.ok == null)
  const bad = (g) => g.items.filter((x) => x.ok === false)
  const icon = (ok, size) => h('span', { class: `res ${ok == null ? 'none' : ok ? 'ok' : 'look'}`, role: 'img', 'aria-label': ok == null ? t('check.not_used') : t(ok ? 'result.ok' : 'result.look') }, svg(ok == null ? 'lock' : ok ? (size ? 'tick' : 'check') : 'look', size ?? 16))
  put('checks', h('h2', {}, t('check.title')), groups.map((g) => {
    const shut = INV.shut.has(g.key)
    return h('section', {},
      h('h3', {}, h('button', { type: 'button', 'aria-expanded': !shut, onclick: () => { INV.shut[shut ? 'delete' : 'add'](g.key); drawInvoice() } }, icon(isOff(g) ? null : !bad(g).length), h('span', {}, t(`check.${g.key}`)), svg(shut ? 'caret' : 'rise', 14))),
      !shut && h('ul', {}, g.items.map((x) => h('li', {}, h('button', { type: 'button', class: x.ok == null ? 'off' : '', title: x.ok == null ? t('check.not_used') : null, onclick: () => goCheck(g.key, x) }, checkName(g.key, x.key), icon(x.ok, 14))))))
  }))
  const show = (k) => h('button', { type: 'button', id: `show-${k}`, 'aria-pressed': INV.show === k, onclick: () => { INV.show = k; drawInvoice() } }, t(k === 'match' ? 'inv.compare' : 'inv.source'))
  put('inv-chips', h('div', { class: 'under chips brief' },
    INV.side.id && h('div', { class: 'seg shows' }, show('match'), show('source')),
    groups.map((g) => {
      const n = bad(g).length, first = bad(g)[0] ?? g.items[0], name = t(`check.${g.key}`)
      const text = g.key === 'need' ? t('check.need_n', { n: g.items.filter((x) => x.ok).length, of: g.items.filter((x) => x.ok != null).length }) : n ? t('check.look_n', { name, n }) : name
      return h('button', { type: 'button', class: `chip ${n ? 'look' : ''}`, title: isOff(g) ? t('check.not_used') : null, onclick: () => first && goCheck(g.key, first) }, svg(isOff(g) ? 'lock' : n ? 'look' : 'tick', 14), text)
    })))
  byId('inv-chips').hidden = !groups.length && !INV.side.id
}

// ---------- the comparison: the head ----------
function drawMatch() {
  const { now } = INV, rows = viewRows(), cost = modeNow() === 'cost'
  const inBox = new Set()
  for (const r of rows) {
    // A line does not jump to the other list under the cursor of the person who types in it.
    const typing = document.activeElement?.closest?.('[data-id]')?.dataset.id === r.key && isFieldIn(document.activeElement)
    const extra = r.id != null && !cost && (typing && INV.wasExtra.has(r.key) ? INV.wasExtra.get(r.key) : !!r.c?.extra)
    INV.wasExtra.set(r.key, extra)
    if (extra) inBox.add(r.key)
  }
  for (const key of INV.nodes.keys()) if (!rows.some((r) => r.key === key)) INV.nodes.delete(key)
  for (const key of INV.chosen) if (!rows.some((r) => r.key === key)) INV.chosen.delete(key)
  const total = headValue('total'), currency = currencyNow()
  const mode = (k) => h('button', { type: 'button', id: `mode-${k}`, 'aria-pressed': modeNow() === k, disabled: isLocked(), onclick: () => setMode(k) }, t(`inv.use_${k}`))
  put('match',
    h('div', { class: 'sum-line' }, h('b', { class: 'total' }, total && isAnswered() ? money(now.set.total, currency) : total ? `${headText('total')} ${currency}` : '—'),
      currency && currency !== shared().base && (now.base_total ? h('span', { class: 'sub num' }, money(now.base_total, shared().base)) : INV.base.id && total && h('span', { class: 'sub' }, t('reading.needs_rate', { base: shared().base }))),
      h('span', { class: 'gap' }),
      h('div', { class: 'seg', role: 'group', 'aria-label': t('field.mode') }, mode('order'), mode('cost'))),
    headTable(cost),
    inBox.size > 0 && extraPart(rows.filter((r) => inBox.has(r.key))),
    now.cost?.length > 0 && costPart(),
    linesPart(rows.filter((r) => !inBox.has(r.key)), rows, cost))
}
const mark = (ok, label) => ok == null ? null : h('span', { class: `res ${ok ? 'ok' : 'look'}`, role: 'img', 'aria-label': label ?? t(ok ? 'result.ok' : 'result.look'), title: label ?? null }, svg(ok ? 'check' : 'look'))
function dotOf(f) {
  if (f in INV.set || headValue(f) === '') return null
  const { origin, unsure } = INV.now
  const [cls, key] = unsure?.includes(f) ? ['miss', 'unsure_mark'] : { read: ['', 'read_mark'], rule: ['rule', 'rule_mark'], memory: ['memory', 'memory_mark'] }[origin?.[f]] ?? []
  return key && h('i', { class: `dot ${cls}`, role: 'img', 'aria-label': t(`inv.${key}`), title: t(`inv.${key}`) })
}
function headField(f) {
  const long = ['account', 'note', 'deliver_to', 'bill_to'].includes(f)
  const fixed = isLocked() || (['rate', 'rate_date'].includes(f) && currencyNow() === shared().base)
  const missing = INV.now.reasons.some((r) => r.code === 'missing' && (r.field ?? r.vars?.field) === f)
  return h(long ? 'textarea' : 'input', {
    class: 'field cell', id: `inv-${f}`, 'data-field': f, 'aria-label': t(`field.${f}`), 'aria-invalid': missing || null, value: headText(f), readOnly: fixed, title: long ? null : headText(f) || null, rows: long ? 1 : null,
    list: fixed ? null : LIST_OF[f], maxlength: { currency: 3, note: 2000, number: 60, order_no: 60, account: 80 }[f] ?? 300, autocomplete: 'off', spellcheck: 'false', placeholder: '—', inputmode: HEAD_NUMBERS.includes(f) ? 'decimal' : null,
    oninput: (e) => { if (long) grow(e.target); setHead(f, f === 'currency' ? e.target.value.toUpperCase() : e.target.value) },
    onblur: (e) => { if (isAnswered()) e.target.value = headText(f) },
  })
}
/** Fields that hold nothing to compare or to mend wait under one button, so that the lines are near. */
const isQuiet = (f, look, r) => !INV.more && HEAD_QUIET.includes(f) && !look && !r?.order && !(f in INV.set) && !INV.now.unsure?.includes(f) && !(f === 'rate' && currencyNow() && currencyNow() !== shared().base && !INV.now.base_total)
function showQuiet(to = null) {
  INV.more = true
  drawInvoice()
  if (!to) byId('head-table').querySelector('.quiet input, .quiet textarea')?.focus()
}
function headTable(cost) {
  const { now } = INV, locked = isLocked()
  const byField = new Map(now.head.map((r) => [r.field, r]))
  const flagged = new Set(now.reasons.filter((r) => !r.line).map((r) => r.field ?? r.vars?.field))
  const fields = [...HEAD, ...(byField.has('billed_before') ? ['billed_before'] : []), ...HEAD_MORE].filter((f) => f !== 'rate_date' || currencyNow() !== shared().base)
  const cells = fields.map((f) => {
    const r = byField.get(f), numbers = [...HEAD_NUMBERS, 'line_count', 'billed_before'].includes(f)
    const typed = f in INV.set && !isAnswered()
    const look = r?.ok === false || flagged.has(f) || (f === 'account' && now.account.status === 'changed')
    const orderSide = f === 'order_no' ? orderCell() : r ? shownText(r.order, numbers) || '—' : '—'
    if (isQuiet(f, look, r)) return null
    let diff = r?.diff ?? null
    if (f === 'line_count' && r?.order && r?.invoice) diff = String(Number(r.invoice) - Number(r.order))
    return h('tr', { 'data-row': f, class: [look && 'look', HEAD_QUIET.includes(f) && 'quiet'].filter(Boolean).join(' ') },
      h('th', { scope: 'row' }, t(`field.${f}`)),
      !cost && h('td', { class: 'theirs' }, orderSide),
      h('td', { class: 'mine', 'data-tting-private': f === 'account' }, h('div', { class: 'cell-in' }, h('span', { class: 'dot-at' }, dotOf(f)), ['line_count', 'billed_before'].includes(f) ? h('span', { class: 'cell still' }, shownText(r?.invoice, true) || '—') : headField(f))),
      h('td', { class: 'diff' }, typed ? null : [!isZero(diff) && h('span', { class: 'num' }, num(diff, { sign: true })), !isZero(r?.percent) && h('span', { class: 'sub num' }, `${num(r.percent, { sign: true })}%`), sideOf(f, locked)]),
      h('td', { class: 'fits' }, typed ? null : f === 'account' ? accountMark() : mark(r?.ok)))
  })
  return h('table', { class: 'match', id: 'head-table' }, h('thead', {}, h('tr', {}, h('th', {}, t('inv.item')), !cost && h('th', {}, t('inv.order_side')), h('th', { class: 'mine' }, t('inv.invoice_side')), h('th', { class: 'num' }, t('inv.diff')), h('th', { 'aria-label': t('inv.fits') }))), h('tbody', {}, cells, cells.includes(null) && h('tr', { class: 'rest' }, h('td', { colspan: cost ? 4 : 5 }, btn([t('act.more'), svg('caret')], () => showQuiet(), 'quiet small', { id: 'head-more' })))))
}
function accountMark() {
  const { status, checked } = INV.now.account
  return status === 'same' || checked ? mark(true) : status === 'changed' ? h('span', { class: 'res stop', role: 'img', 'aria-label': t('result.stop') }, svg('stop')) : null
}
/** What a value without an order value says instead of a difference. */
function sideOf(f, locked) {
  const { now } = INV
  const sub = (text, cls = '') => h('span', { class: `sub ${cls}` }, text)
  if (now.unsure?.includes(f) && !(f in INV.set)) return sub(t('inv.unsure_mark'), 'look-ink')
  if (f === 'supplier' && now.supplier?.is_new) return sub(t('inv.new_supplier'))
  if (f === 'account') {
    const a = now.account
    return a.checked ? sub(t('inv.account_done', { date: when(a.checked.at), how: a.checked.how })) : a.status !== 'none' && sub(t(`inv.account_${a.status}`), a.status === 'changed' ? 'over' : '')
  }
  if (f === 'due' && now.days != null && !locked) return sub(now.days === 0 ? t('days.today') : now.days < 0 ? t('days.over_long', { n: -now.days }) : t('days.left_long', { n: now.days }), now.days < 0 ? 'over' : '')
  if (f === 'rate' && !locked && currencyNow() && currencyNow() !== shared().base) return btn([INV.busy === 'rate' && spin(), t(INV.busy === 'rate' ? 'inv.getting_rate' : 'inv.get_rate')], getRate, 'small', { id: 'get-rate', disabled: !!INV.busy })
  return null
}
async function getRate() {
  const me = INV
  me.busy = 'rate'
  drawInvoice()
  try {
    const { rate, date } = await call('invoice.rate', { currency: currencyNow(), date: (isAnswered() && me.now.set.issued) || shared().today })
    if (me !== INV) return
    Object.assign(me.set, { rate: exact(rate), rate_date: date })
    touch(0)
    say(t('inv.rate_of', { date: day(date) }))
  } catch (e) { sayError(e) } finally { me.busy = ''; if (me === INV && byId('inv')) drawInvoice() }
}
function orderCell() {
  const { order, order_missing } = INV.now, locked = isLocked()
  if (order) {
    return h('div', { class: 'order-cell' }, h('button', { type: 'button', class: 'link', id: 'order-link', onclick: () => goTo(`orders/${order.id}`) }, order.number),
      !locked && icoBtn('caret', t('act.menu'), (e) => openMenu(e.currentTarget, [[t('inv.choose_order'), chooseOrder], [t('inv.unlink'), () => setOrder(null)]]), { id: 'order-menu', 'aria-haspopup': 'menu', 'aria-expanded': 'false' }))
  }
  if (locked) return '—'
  return h('div', { class: 'order-cell' }, order_missing && h('span', { class: 'sub look-ink' }, t('inv.order_missing', { number: headValue('order_no') })), btn(t('inv.choose_order'), chooseOrder, 'small', { id: 'choose-order' }), btn(t('inv.add_order'), addOrder, 'small', { id: 'add-order' }))
}
function setOrder(o) {
  INV.order = o?.id ?? null
  if (o && !headValue('order_no')) INV.set.order_no = o.number
  if (INV.order === (INV.base.order?.id ?? null)) INV.order = undefined
  touch(0)
  drawInvoice()
}
/** A list to choose one from. `find(q)` gives the rows: { id, main, sub, side }. */
function openPick({ id, title, find, choose, first = null, below = null }) {
  let rows = null, q = '', turn = 0, timer
  const load = async () => {
    const mine = ++turn
    try { const got = await find(q); if (mine === turn) { rows = got; w.redraw() } } catch (e) { sayError(e) }
  }
  const take = (r) => { w.close(true); choose(r) }
  const w = openHere({ id, width: 520, draw: () => ({
    title,
    body: [h('div', { class: 'search' }, svg('search', 15), h('input', { class: 'field', id: `${id}-q`, 'aria-label': title, autofocus: true, value: q, oninput: (e) => { q = e.target.value; clearTimeout(timer); timer = setTimeout(load, 200) } })),
      h('div', { class: 'picks', id: `${id}-rows` }, first && h('button', { type: 'button', class: 'pick-row', 'aria-pressed': first.on, onclick: () => take(null) }, h('span', { class: 'gap' }, first.text)),
        rows == null ? spin() : rows.map((r) => h('button', { type: 'button', class: 'pick-row', 'data-id': r.id, 'aria-pressed': !!r.on, onclick: () => take(r) }, h('span', { class: 'gap' }, h('b', {}, r.main), r.sub && h('span', { class: 'sub' }, r.sub)), r.side && h('span', { class: 'num' }, r.side)))),
      below?.()],
  }) })
  load()
  return w
}
const chooseOrder = () => openPick({
  id: 'pick-order', title: t('inv.choose_order'), first: { text: t('inv.no_order'), on: !INV.now.order }, choose: setOrder,
  find: async (q) => (await call('orders', { q, offset: 0 })).rows.map((o) => ({ ...o, main: o.number, sub: [o.supplier?.name, o.ship].filter(Boolean).join(' · '), side: money(o.total, o.currency), on: o.id === INV.now.order?.id })),
})
function chooseLine(key) {
  const row = viewRows().find((r) => r.key === key)
  const at = row.typed.order_line ? row.v.order_line : row.c?.order_line
  openPick({
    id: 'pick-line', title: t('inv.pick_line'), first: { text: t('inv.not_in_order'), on: !at }, choose: (r) => linkLine(key, r?.id ?? null),
    find: async (q) => (INV.now.order_lines ?? []).filter((l) => `${l.text} ${l.part_no}`.toLowerCase().includes(q.trim().toLowerCase())).map((l) => ({
      id: l.id, main: l.text, on: l.id === at, sub: [l.part_no, l.qty != null && `${num(l.qty)} ${l.unit}`, l.price != null && num(l.price), l.left != null && t('inv.left_qty', { qty: num(l.left) })].filter(Boolean).join(' · '), side: num(l.amount),
    })),
  })
}

// ---------- the comparison: the lines ----------
const kindKeys = () => (shared().kinds?.length ? shared().kinds.map((k) => k.key) : KINDS)
const kindOf = (maybe) => (typeof maybe === 'string' ? maybe : maybe?.kind)
const lineName = (r) => lineValue(r, 'text') || t('list.no_number')
/** The cost of a line, of several, or nothing: from the expected ones, or by ship, voyage and kind. */
function chooseCost(keys) {
  const row = viewRows().find((r) => r.key === keys[0])
  const at = { ship: lineValue(row, 'ship') ?? '', voyage: lineValue(row, 'voyage') ?? '', kind: lineValue(row, 'kind') ?? '' }
  const set = (v) => { INV.chosen.clear(); setLines(keys, v) }
  const field = (f) => h('label', { class: 'lab' }, t(`field.${f}`), h('input', { class: 'field', id: `cost-${f}`, list: LIST_OF[f], value: at[f], placeholder: headValue(f), autocomplete: 'off', oninput: (e) => { at[f] = e.target.value } }))
  const w = openPick({
    id: 'pick-cost', title: t('inv.pick_cost'), choose: (r) => set({ ship: r.ship, voyage: r.voyage, kind: r.kind }),
    find: async (q) => (await call('costs', { q, only: '' })).groups.flatMap((g) => g.rows).map((c) => ({ ...c, main: kindName(c.kind), on: c.ship === at.ship && c.voyage === at.voyage && c.kind === at.kind, sub: `${c.ship} · ${c.voyage || t('cost.no_voyage')}`, side: `${t('cost.left')} ${num(c.left)}` })),
    below: () => h('form', { class: 'cost-by', onsubmit: (e) => { e.preventDefault(); if (!at.kind) return byId('cost-kind').focus(); w.close(true); set({ ...at }) } },
      field('ship'), field('voyage'),
      h('label', { class: 'lab' }, t('field.kind'), h('select', { class: 'field', id: 'cost-kind', onchange: (e) => { at.kind = e.target.value } }, h('option', { value: '' }, t('act.choose')), kindKeys().map((k) => h('option', { value: k, selected: k === at.kind }, kindName(k))))),
      h('div', { class: 'bar cost-do' }, at.kind && btn(t('act.clear'), () => { w.close(true); set({ ship: '', voyage: '', kind: '' }) }), h('button', { class: 'btn main', type: 'submit', id: 'cost-put' }, t('act.add')))),
  })
}
function costButton(r) {
  const kind = lineValue(r, 'kind'), maybe = !kind && kindOf(r.c?.maybe_kind), locked = isLocked()
  if (locked) return h('span', { class: 'code-text' }, kind ? kindName(kind) : '—')
  if (maybe) {
    return h('button', { type: 'button', class: 'code maybe', 'data-field': 'kind', 'aria-haspopup': 'menu', 'aria-expanded': 'false', onclick: (e) => openMenu(e.currentTarget, [
      [t('act.add'), () => answerMaybe(r.id, 'kind', true)], [t('inv.maybe_no'), () => answerMaybe(r.id, 'kind', false)], [t('inv.pick_cost'), () => chooseCost([r.key])]]) }, t('inv.maybe_cost', { kind: kindName(maybe) }))
  }
  const where = [lineValue(r, 'ship'), lineValue(r, 'voyage')].filter(Boolean).join(' · ')
  return h('button', { type: 'button', class: `code ${kind ? '' : 'blank'}`, 'data-field': 'kind', title: where || null, 'aria-label': kind ? `${t('inv.cost')}: ${kindName(kind)}` : t('inv.pick_cost'), onclick: () => chooseCost([r.key]) }, kind ? kindName(kind) : t('act.choose'))
}
function answerMaybe(line, what, yes) {
  if (!needsSaved()) change('maybe', 'invoice.maybe', { ...(line ? { line } : {}), what, yes }).then(refresh)
}
async function suggest() {
  if (needsSaved()) return
  const ai = await aiAllowed(AI_HELP)
  if (!ai) return ai === null ? null : say(t('inv.ai_off'))
  const a = await change('suggest', 'invoice.suggest', {})
  if (a && !a.n) say(t('inv.found_none'))
}
function lineField(r, f, { long = false, wide = false } = {}) {
  const number = LINE_NUMBERS.includes(f), text = lineText(r, f), key = r.key
  const fit = (el) => { if (number && !wide) el.style.width = `calc(${Math.max(2, el.value.length)}ch + 12px)` }
  const el = h(long ? 'textarea' : 'input', {
    class: `field ${wide ? '' : 'cell'} ${number ? 'num' : ''}`, 'data-field': f, 'aria-label': t(`field.${f}`), value: text, readOnly: isLocked(), rows: long ? 1 : null, maxlength: long ? 500 : 60, autocomplete: 'off', spellcheck: 'false', placeholder: number && !wide ? '—' : null, inputmode: number ? 'decimal' : null,
    oninput: (e) => { if (long) grow(e.target); fit(e.target); setLine(key, f, e.target.value) },
    onblur: (e) => { const now = isAnswered() && viewRows().find((x) => x.key === key); if (now) { e.target.value = lineText(now, f); fit(e.target) } },
  })
  fit(el)
  return el
}
function toggleLine(key, open = !INV.opened.has(key)) {
  INV.opened[open ? 'add' : 'delete'](key)
  drawInvoice()
  if (open) setTimeout(() => document.querySelector(`#match [data-id="${CSS.escape(key)}"] textarea`)?.focus())
}
function removeLine(key) {
  editRows()
  const at = INV.rows.findIndex((r) => r.key === key)
  if (at < 0) return
  INV.removed.push({ at, row: INV.rows[at], of: INV })
  INV.rows.splice(at, 1)
  touch(0)
  drawInvoice()
  say(t('inv.line_gone'), { act: [t('act.undo'), putBack] })
  byId('add-line')?.focus({ preventScroll: true })
}
function putBack() {
  const last = INV?.removed.pop()
  put('say')
  if (!last) return
  editRows().splice(last.at, 0, last.row)
  touch(0)
  drawInvoice()
}
function addLine() {
  if (editRows().length >= MAX_LINES) return say(t('error.too_many_lines'), { error: true })
  const row = blankRow()
  INV.rows.push(row)
  drawInvoice()
  toggleLine(row.key, true)
}
const pasteLines = () => openPasteTable({ kind: 'invoice', currency: currencyNow(), done: (lines) => {
  const rows = editRows()
  for (let i = rows.length - 1; i >= 0; i--) if (!rows[i].id && isBlank(rows[i])) rows.splice(i, 1)
  if (rows.length + lines.length > MAX_LINES) say(t('error.too_many_lines'), { error: true })
  rows.push(...lines.slice(0, MAX_LINES - rows.length).map((l) => blankRow(Object.fromEntries(LINE_KEEPS.filter((k) => l[k] != null && l[k] !== '').map((k) => [k, LINE_NUMBERS.includes(k) ? exact(l[k]) : l[k]])))))
  touch(0)
  drawInvoice()
} })
const lineMenu = (r) => icoBtn('more', t('act.menu'), (e) => {
  const linked = r.typed.order_line ? r.v.order_line : r.c?.order_line
  openMenu(e.currentTarget, [
    [t('act.edit'), () => toggleLine(r.key, true)],
    modeNow() === 'order' && INV.now.order && [t('inv.relink'), () => chooseLine(r.key)],
    linked && [t('inv.unlink'), () => linkLine(r.key, null)],
    [t('act.delete'), () => removeLine(r.key), { danger: true }],
  ])
}, { 'aria-haspopup': 'menu', 'aria-expanded': 'false' })
const chooser = (r) => !isLocked() && h('input', { type: 'checkbox', checked: INV.chosen.has(r.key), 'aria-label': t('inv.choose_line', { text: lineName(r) }), onchange: (e) => { INV.chosen[e.target.checked ? 'add' : 'delete'](r.key); drawInvoice() } })
function lineHead(r) {
  const open = INV.opened.has(r.key), text = lineText(r, 'text')
  const why = INV.now.reasons.filter((x) => x.line && x.line === r.id && x.code !== 'extra_line')
  const unsure = r.c?.unsure?.length > 0 && !Object.keys(r.typed).length
  return h('div', { class: 'line-head' }, chooser(r), h('div', { class: 'line-words' },
    open ? lineField(r, 'text', { long: true }) : h('button', { type: 'button', class: 'words', 'aria-expanded': 'false', onclick: () => toggleLine(r.key) }, text || '—'),
    !open && lineValue(r, 'part_no') && h('span', { class: 'was' }, lineValue(r, 'part_no')),
    unsure && h('span', { class: 'was look-ink' }, `${t('inv.unsure_mark')}: ${r.c.unsure.map((f) => t(`field.${f}`)).join(', ')}`),
    why.map((x) => h('span', { class: 'was look-ink' }, reason(x)))))
}
function lineMore(r, fields) {
  return h('div', { class: 'line-more' }, fields.map((f) => h('label', { class: 'lab' }, t(`field.${f}`), lineField(r, f, { wide: true }))), btn(t('act.close'), () => toggleLine(r.key, false), 'small'))
}
function maybeRow(r) {
  const m = r.c?.maybe
  if (!m || isLocked()) return null
  return h('div', { class: 'maybe-row' }, svg('spark', 14), h('span', { class: 'gap' }, t('inv.maybe', { text: m.text }), m.why && h('span', { class: 'sub' }, ` ${m.why}`)), btn(t('inv.maybe_yes'), () => answerMaybe(r.id, 'pair', true), 'small'), btn(t('inv.maybe_no'), () => answerMaybe(r.id, 'pair', false), 'small quiet'))
}
/** Lines are drawn anew only when something in them is different: an invoice can have 300. */
function kept(r, extra, cost, make) {
  const why = INV.now.reasons.filter((x) => x.line && x.line === r.id)
  const sign = JSON.stringify([lang, extra, cost, r.v, r.c, r.typed, Object.keys(r.typed).length > 0 && isAnswered(), INV.opened.has(r.key), INV.chosen.has(r.key), isLocked(), !!INV.now.order, why, currencyNow()])
  const had = INV.nodes.get(r.key)
  if (had?.sign === sign) return had.node
  const node = make()
  INV.nodes.set(r.key, { sign, node })
  return node
}
const findButton = () => !isLocked() && btn([INV.busy === 'suggest' ? spin() : svg('spark', 14), t(INV.busy === 'suggest' ? 'inv.finding' : 'inv.find')], suggest, 'small', { id: 'find-pairs', disabled: !!INV.busy })
function extraPart(rows) {
  return [h('div', { class: 'part-head' }, h('h2', {}, t('inv.extra')), h('span', { class: 'sub' }, t('count.lines', { n: rows.length })), h('span', { class: 'gap' }), findButton()),
    h('div', { class: 'extra', id: 'extra' }, rows.map((r) => kept(r, true, false, () => h('div', { 'data-id': r.key },
      h('div', { class: 'extra-row' }, lineHead(r), h('span', { class: 'num' }, h('b', {}, lineText(r, 'amount') || '—')),
        !isLocked() && btn(t('inv.pick_line'), () => chooseLine(r.key), 'small', { 'data-field': 'order_line' }), costButton(r), !isLocked() && lineMenu(r)),
      maybeRow(r),
      INV.opened.has(r.key) && lineMore(r, ['part_no', 'qty', 'unit', 'price', 'discount', 'amount'])))))]
}
function costPart() {
  return [h('div', { class: 'part-head', id: 'cost-part' }, h('h2', {}, t('inv.cost_title'))),
    h('ul', { class: 'cost-list' }, INV.now.cost.map((c) => h('li', { 'data-id': c.id ?? `${c.ship}/${c.voyage}/${c.kind}`, class: c.missing || isNeg(c.left) ? 'look' : '' },
      h('div', {}, h('b', {}, kindName(c.kind)), h('span', { class: 'sub' }, [c.ship, c.voyage || t('cost.no_voyage')].filter(Boolean).join(' · '))),
      c.missing ? h('span', { class: 'cost-sum' }, h('span', { class: 'look-ink' }, t('inv.no_expected')), btn(t('inv.add_expected'), () => openCostEdit({ ship: c.ship, voyage: c.voyage, kind: c.kind }), 'small'))
        : h('span', { class: 'cost-sum' }, t('inv.cost_sum', { revised: t('inv.cost_revised', { amount: num(c.revised) }), before: num(c.before), now: num(c.now), left: num(c.left) }), ` ${c.currency}`),
      mark(!(c.missing || isNeg(c.left))))))]
}
function linesPart(rows, all, cost) {
  const { now } = INV, locked = isLocked(), chosen = INV.chosen.size, offered = all.some((r) => r.c?.maybe_kind && !lineValue(r, 'kind'))
  const heads = [['text', ''], !cost && ['ordered', 'num'], ['billed', 'num'], !cost && ['got', 'num got'], ['price', 'num'], ['amount', 'num'], !cost && ['diff', 'num'], ['fits', 'fits'], ['cost', ''], !locked && ['menu', '']].filter(Boolean)
  const name = (k) => t(['text', 'price', 'amount'].includes(k) ? `field.${k}` : k === 'menu' ? 'act.menu' : `inv.${k}`)
  const whole = all.length > 0 && all.every((r) => INV.chosen.has(r.key))
  return h('section', { id: 'lines-part' },
    h('div', { class: 'part-head' }, h('h2', {}, t('inv.lines')),
      chosen ? h('span', { class: 'sub' }, t('inv.chosen', { n: chosen })) : now.matched?.of > 0 && h('span', { class: 'sub' }, t('inv.matched', now.matched)),
      h('span', { class: 'gap' }),
      !locked && (chosen ? [btn(t('inv.set_cost'), () => chooseCost([...INV.chosen]), 'small', { id: 'set-cost' }), icoBtn('x', t('act.clear'), () => { INV.chosen.clear(); drawInvoice() })]
        : [INV.removed.length > 0 && btn(t('act.undo'), putBack, 'small', { id: 'undo-line' }), offered && btn(t('inv.maybe_all'), () => answerMaybe(null, 'kind', true), 'small', { id: 'maybe-all' }),
          INV.base.id && cost && !offered && all.some((r) => !lineValue(r, 'kind')) && findButton(),
          btn([svg('plus', 14), t('inv.add_line')], addLine, 'small', { id: 'add-line' }), btn(t('inv.paste_table'), pasteLines, 'small', { id: 'paste-lines' })])),
    h('div', { class: 'scroll', id: 'lines-scroll' }, h('table', { class: 'lines', id: 'lines' },
      h('thead', {}, h('tr', {}, heads.map(([k, cls]) => h('th', { class: cls, 'aria-label': ['fits', 'menu'].includes(k) ? name(k) : null },
        k === 'text' ? h('span', { class: 'line-head' }, !locked && all.length > 1 && h('input', { type: 'checkbox', id: 'choose-all', checked: whole, 'aria-label': t('inv.choose_all'), onchange: () => { INV.chosen = new Set(whole ? [] : all.map((r) => r.key)); drawInvoice() } }), name(k)) : !['fits', 'menu'].includes(k) && name(k))))),
      rows.map((r) => kept(r, false, cost, () => lineRow(r, cost, heads.length))),
      !all.length && h('tbody', {}, h('tr', {}, h('td', { class: 'sub', colspan: heads.length }, t('inv.empty_lines')))))))
}
function lineRow(r, cost, span) {
  const c = r.c, o = c?.order, unit = lineValue(r, 'unit'), look = c?.ok === false ? 'look' : ''
  const under = (v) => o && h('span', { class: 'was' }, v == null ? '—' : num(v))
  const open = INV.opened.has(r.key)
  return h('tbody', { 'data-id': r.key },
    h('tr', { class: look },
      h('td', { class: 'line-text' }, lineHead(r), maybeRow(r)),
      !cost && h('td', { class: 'num' }, o ? [num(o.qty), o.qty != null && ` ${o.unit ?? ''}`, c.left != null && !isZero(c.left) && !isNeg(c.left) && h('span', { class: 'was' }, t('inv.left_qty', { qty: num(c.left) }))] : '—'),
      h('td', { class: 'num' }, h('span', { class: 'qty' }, lineField(r, 'qty'), unit && h('b', {}, unit)), !isZero(c?.billed_before) && h('span', { class: 'was', title: t('field.billed_before') }, `+ ${num(c.billed_before)}`)),
      !cost && h('td', { class: 'num got' }, o ? num(o.received) : '—'),
      h('td', { class: 'num' }, lineField(r, 'price'), !cost && under(o?.price)),
      h('td', { class: 'num' }, lineField(r, 'amount'), !cost && under(o?.amount)),
      !cost && h('td', { class: 'num' }, c?.diff == null ? '—' : num(c.diff, { sign: true }), !isZero(c?.percent) && h('span', { class: 'was' }, `${num(c.percent, { sign: true })}%`)),
      h('td', { class: 'fits' }, mark(c?.ok ?? null)),
      h('td', {}, costButton(r)),
      !isLocked() && h('td', { class: 'line-menu' }, lineMenu(r))),
    open && h('tr', { class: `more-row ${look}` }, h('td', { colspan: span }, lineMore(r, ['part_no', 'unit', 'discount']))))
}

// ---------- the keyboard and the window ----------
addEventListener('keydown', (e) => {
  if (!byId('inv') || !INV || OPENED.length || document.querySelector('.menu')) return
  if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.code === 'KeyS') { e.preventDefault(); saveInvoice() }
  // In a field these keys go from word to word.
  if (e.altKey && !e.metaKey && !e.ctrlKey && ['ArrowLeft', 'ArrowRight'].includes(e.key) && !(isFieldIn(e.target) && !e.target.readOnly && e.target.type !== 'checkbox')) {
    const id = INV.side[e.key === 'ArrowLeft' ? 'prev' : 'next']
    e.preventDefault()
    if (id) goTo(`invoices/${id}`)
  }
})
let wasWide = innerWidth >= NARROW
addEventListener('resize', () => {
  if (wasWide === (wasWide = innerWidth >= NARROW) || !byId('inv')) return
  drawInvoice()
})

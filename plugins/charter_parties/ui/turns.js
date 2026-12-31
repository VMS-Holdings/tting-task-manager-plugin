// The installments of hire: what was paid and what is to come, how each one is worked out, and money that is taken off.
const CT_TURN_COLS = ['n', 'from', 'to', 'days', 'due', 'hire', 'comm', 'extra', 'fuel', 'cut', 'total', 'state']
/** The cut column only takes room when there is something in it. */
const ctTurnCols = () => CT_TURN_COLS.filter((k) => !['cut', 'fuel', 'extra'].includes(k) || CT.calc.hires?.rows?.some((r) => r[k] != null && Number(r[k]) !== 0))
const ctTurnClass = (k) => (['from', 'to', 'due', 'state'].includes(k) ? null : ['comm', 'extra', 'fuel', 'cut'].includes(k) ? 'num lesser' : 'num')
/** Where the total would not fit, the parts of it give way: the opened line still has them. */
const ctTurnFit = (box) => { const table = box.querySelector('.turns'); if (!table) return; table.classList.remove('tight'); table.classList.toggle('tight', table.scrollWidth > table.parentElement.clientWidth + 1) }
const ctOut = () => CT.view.side === 'out'
const ctTurnWord = (state) => t(`turn.${state === 'paid' && ctOut() ? 'got' : state}`)
const ctTurnTone = { paid: '', done: 'done', late: 'late', soon: 'soon', plan: '' }

function ctTabTurns() {
  const box = h('div', { id: 'ct-turns' })
  // The whole line opens what its first button opens.
  box.addEventListener('click', (e) => { if (!e.target.closest('button, input, .how') && !getSelection()?.toString()) e.target.closest('tr[data-id]')?.querySelector('.flip')?.click() })
  let shown = null
  const paint = () => {
    const now = JSON.stringify([CT.calc.hires, ctDirty(), CT.view.gone])
    if (now === shown) return
    const first = shown === null
    shown = now
    const draw = () => { box.replaceChildren(...ctTurnsDraw().flat(Infinity).filter(Boolean)); ctTurnFit(box) }
    if (first) draw(); else drawAround(draw)
  }
  paint()
  CT.paints.push(paint)
  new ResizeObserver(() => ctTurnFit(box)).observe(box)
  return [box]
}

function ctTurnsDraw() {
  const { calc, view } = CT
  const hires = calc.hires ?? {}
  const rows = hires.rows ?? []
  if (view.template != null) return [h('p', { class: 'sub ct-none' }, t('ct.frame_turns'))]
  if (hires.why || !rows.length) {
    const why = hires.why ?? 'turns.need_hire'
    const spot = { 'turns.need_delivery': 'delivery/est', 'turns.need_end': 'period/min', 'turns.need_hire': 'hire' }[why] ?? 'delivery/est'
    return [h('div', { class: 'blank' }, h('p', {}, t(why)), btn(t('ct.go_there'), () => ctJump(spot), '', { id: 'turns-need' })), ctGone()]
  }
  const { total = {}, gap } = hires
  const money = (v) => `${view.doc.currency} ${num(v ?? '0')}`
  const sum = (name, value, n, cls = '') => h('div', { class: cls }, h('span', { class: 'sub' }, name), h('b', {}, n ? money(value) : t('act.none')), n > 0 && h('span', { class: 'sub' }, t('ct.turn_count', { n })))
  const open = CT.open
  const cols = ctTurnCols()
  const drift = rows.some((r) => r.drift)
  return [
    h('div', { class: 'sums' }, sum(t(ctOut() ? 'ct.sum_got' : 'ct.sum_paid'), total.paid, total.n_paid), sum(t(ctOut() ? 'ct.sum_to_get' : 'ct.sum_to_pay'), total.coming, total.n_coming), sum(t('ct.sum_late'), total.late, total.n_late, total.n_late > 0 ? 'late' : '')),
    ctDirty() && h('p', { class: 'hintline', role: 'status' }, t('ct.turns_unsaved')),
    drift && h('div', { class: 'hintline' }, h('span', {}, t('ct.drift_about')), btn(t('ct.carry'), (e) => ctDo(e.currentTarget, 'turn.carry', { id: CT.id }, t('ct.carried')), 'small', { id: 'turn-carry', disabled: ctDirty() })),
    h('div', { class: 'box' }, h('table', { class: 'grid fixed turns' },
      h('thead', {}, h('tr', {}, cols.map((k) => h('th', { class: ctTurnClass(k) }, { n: '#', from: t('report.from'), to: t('report.to'), days: t('report.days'), due: t(ctOut() ? 'ct.due_get' : 'report.due'), state: t('f.status') }[k] ?? (k === 'fuel' ? t('ct.fuel') : k === 'total' ? `${t('turn.total')} ${view.doc.currency}` : t(`turn.${k}`)))))),
      h('tbody', { id: 'ct-turn-rows' }, rows.map((r, i) => [ctTurnRow(r, open.has(r.n), rows[i - 1]), open.has(r.n) && h('tr', { class: 'opened' }, h('td', { colspan: cols.length }, ctTurnHow(r)))]),
        gap && h('tr', { class: 'gaprow' }, h('td', { colspan: cols.length }, h('div', {}, h('span', { class: 'badge due' }, t('turn.gap')), h('span', {}, `${gap.from} – ${gap.to} · ${t('ct.days', { n: num(gap.days) })}`), h('span', { class: 'sub' }, t('turn.no_line')), !ctLocked('hire') && btn([svg('plus', 14), t('ct.gap_add')], async () => { await ctGoTab('hire'); ctAddRow('hire', { ...CT_BLANK.hire(), from: gap.from, own_from: true }) }, 'small', { id: 'gap-add' }))))))),
    h('p', { class: 'sub ct-none' }, t('turn.bank')),
    ctGone(),
  ]
}
/** A date in a crowded row: the year is said only where it differs from the date before it. */
const ctShort = (s, near) => (!s ? '' : [s.slice(5), s.slice(0, 4) !== near?.slice(0, 4) && h('small', {}, s.slice(0, 4))])
function ctTurnRow(r, open, before) {
  const flip = () => { if (CT.open.has(r.n)) CT.open.delete(r.n); else CT.open.add(r.n); const box = byId('ct-turns'); drawAround(() => { box.replaceChildren(...ctTurnsDraw().flat(Infinity).filter(Boolean)); ctTurnFit(box) }) }
  const cell = (k) => {
    if (k === 'n') return h('button', { type: 'button', class: 'flip', 'aria-expanded': open, 'aria-label': t('ct.turn_open', { n: r.n }), onclick: (e) => { e.stopPropagation(); flip() } }, svg(open ? 'down' : 'right', 13), comma(r.n))
    if (k === 'from' || k === 'to') return ctShort(r[k], k === 'from' ? before?.from : r.from)
    if (k === 'due') return ctShort(r.due_date, r.from)
    if (k === 'days') return ctQty(r.days)
    if (k === 'state') return [h('span', { class: `badge t-${r.state}` }, ['late', 'soon'].includes(r.state) && r.left != null ? leftText(r.left) : ctTurnWord(r.state)), r.drift && h('span', { class: 'badge due' }, t('ct.drift'))]
    if (k === 'total') return r.total == null ? h('span', { class: 'badge open-rate' }, t('turn.rate_open')) : [h('b', {}, num(r.total)), ctBack(r.total) && h('small', {}, t(ctOut() ? 'turn.refund_out' : 'turn.refund_in'))]
    return num(r[k])
  }
  return h('tr', { 'data-id': r.n, class: `${open ? 'open' : ''} ${ctTurnTone[r.state] ?? ''}` }, ctTurnCols().map((k) => h('td', { class: ctTurnClass(k) }, cell(k))))
}
const ctBack = (v) => String(v).startsWith('-')

/** How an installment is worked out, line by line, with what can be done about it. */
function ctTurnHow(r) {
  const dirty = ctDirty()
  const off = dirty || CT.view.lock === 'cancelled'
  const rate = (x) => (x.rate == null ? (x.what === 'hire' ? t('turn.rate_open') : ['fuel_in', 'fuel_out'].includes(x.what) ? t('turn.price_open') : '') : `${num(x.rate)}${x.unit === 'pct' ? '%' : x.unit ? ` / ${t({ day: 'ct.day_one', month: 'ct.month_one', per30: 'ct.thirty', average: 'ct.month_mean', ton: 'ct.ton_one', lump: 'unit.lump' }[x.unit] ?? 'unit.lump')}` : ''}`)
  const cuts = r.cuts ?? []
  const lines = (r.lines ?? []).filter((x) => x.what !== 'cut')
  const one = (name, days, how, amount, extra) => h('tr', {}, h('td', {}, name), h('td', { class: 'num' }, days), h('td', { class: 'num' }, how), h('td', { class: 'num' }, amount), h('td', { class: 'menucell' }, extra))
  const mark = (state, text, id, main) => btn(text, (e) => ctMark(e.currentTarget, r, state), main ? 'main' : '', { id, disabled: off || r.total == null })
  const handled = r.state === 'paid' || r.state === 'done'
  return h('div', { class: 'how' },
    h('div', { class: 'howlines' }, h('table', {},
      h('thead', { class: 'only' }, h('tr', {}, [t('report.what'), t('report.days'), t('report.rate'), t('report.amount'), t('act.more')].map((x) => h('th', {}, x)))),
      h('tbody', {}, lines.map((x) => one([t(`turn.${x.what}`), x.name && h('span', { class: 'sub' }, ` ${x.name}`)], x.days == null ? '' : t('ct.days', { n: num(x.days) }), rate(x), x.amount == null ? '' : num(x.amount))),
        cuts.map((x) => one([t(`cut.${x.kind}`), h('span', { class: 'sub' }, ` ${x.why ?? ''}`)], '', '', num(ctMinus(x.amount)), !off && icoBtn('more', `${t('act.more')} ${x.why ?? ''}`, (e) => ctCutMenu(e.currentTarget, r, x), { 'aria-haspopup': 'menu' }))),
        h('tr', { class: 'total' }, h('td', { colspan: 3 }, t('turn.total')), h('td', { class: 'num' }, r.total == null ? t('turn.rate_open') : `${CT.view.doc.currency} ${num(r.total)}`), h('td', {})),
        r.apart != null && one(h('span', { class: 'sub' }, t('turn.apart')), '', '', num(r.apart)))),
    (r.warn ?? []).filter((w) => w.key !== 'rate_open').map((w) => h('p', { class: 'warnline' }, t(`turn.${w.key}`), w.days && ` ${t('ct.days', { n: num(w.days) })}`, w.name && ` ${w.name}`)),
    r.drift && h('p', { class: 'warnline' }, t('ct.drift_line', { v: num(r.drift) }))),
    h('div', { class: 'howacts' },
      h('p', { class: 'sub' }, handled ? t('ct.marked', { state: ctTurnWord(r.state), at: r.marked ? ctToLocal(r.marked, Intl.DateTimeFormat().resolvedOptions().timeZone) : '' }) : `${t(ctOut() ? 'ct.due_get' : 'report.due')} ${r.due ?? ''} ${t('clock.gmt')}`),
      r.state !== 'paid' && mark('paid', ctTurnWord('paid'), 'turn-paid', true),
      !handled && mark('done', t('turn.done'), 'turn-done'),
      handled && btn(t('ct.unmark'), (e) => ctMark(e.currentTarget, r, null), '', { id: 'turn-open', disabled: off }),
      btn([svg('minus', 14), t('ct.cut_add')], () => ctCut(r), 'quiet', { id: 'turn-cut', disabled: off }),
      dirty ? h('p', { class: 'sub' }, t('error.save_first')) : r.total == null && h('p', { class: 'sub' }, t('error.rate_open'))))
}
/** What is taken off is kept as a plain amount and shown as it counts. */
const ctMinus = (v) => (ctBack(v) ? String(v).slice(1) : `-${v}`)
async function ctMark(button, r, state) {
  if (ctDirty()) return ctSaveFirst()
  const out = await working(button, () => call('turn.mark', { id: CT.id, n: r.n, state, seen: r.total }))
  if (!out) return
  if (out.changed !== undefined) {
    say(t('ct.turn_changed', { was: num(r.total), now: num(out.changed) }), { ms: 8000 })
  } else sayUndo(state ? t('ct.turn_marked', { n: r.n, state: ctTurnWord(state) }) : t('ct.turn_open_again', { n: r.n }), out.undo, refresh)
  await refresh()
}
function ctCutMenu(by, r, x) {
  menu(by, [
    { text: t('ct.cut_edit'), icon: 'doc', disabled: !!x.carried, sub: x.carried ? t('ct.cut_carried') : null, run: () => ctCut(r, x) },
    { text: t('ct.cut_drop'), icon: 'x', danger: true, run: () => ctDo(null, 'turn.uncut', { id: CT.id, cut: x.id }, t('ct.cut_dropped')) },
  ], { right: true })
}
/** The window for money that is taken off an installment. */
function ctCut(r, x = null) {
  const { id } = CT
  const rows = CT.calc.hires?.rows ?? []
  const wrong = h('p', { class: 'wrong', role: 'alert' })
  const now = { kind: x?.kind ?? 'offhire', n: r.n }
  const amount = h('input', { type: 'text', class: 'num', inputmode: 'decimal', id: 'cut-amount', value: num(x?.amount), maxlength: 20 })
  const why = h('input', { type: 'text', id: 'cut-why', value: x?.why ?? '', maxlength: 200 })
  const kinds = h('div')
  const drawKinds = () => kinds.replaceChildren(segment(now.kind, [['offhire', t('cut.offhire')], ['other', t('cut.other')]], (v) => { now.kind = v; drawKinds(); kinds.querySelector('[aria-pressed="true"]')?.focus() }, t('report.what')))
  drawKinds()
  const save = btn(t('act.save'), async () => {
    const v = readNum(amount.value)
    if (v == null) { wrong.textContent = t('error.amount'); return amount.focus() }
    if (!why.value.trim()) { wrong.textContent = t('error.why'); return why.focus() }
    await working(save, async () => {
      try {
        const out = await call('turn.cut', { id, n: now.n, ...(x ? { cut: x.id } : {}), kind: now.kind, amount: v, why: why.value.trim() })
        await d.close(true)
        CT.open.add(now.n)
        sayUndo(t(x ? 'ct.cut_changed' : 'ct.cut_added'), out.undo, refresh)
        await refresh()
      } catch (e) { wrong.textContent = errorText(e) }
    })
  }, 'main', { id: 'cut-save' })
  const typed = () => amount.value !== num(x?.amount) || why.value !== (x?.why ?? '')
  const d = dialog({ title: t(x ? 'ct.cut_edit' : 'ct.cut_add'), width: 440, leave: async () => !typed() || confirmAsk(t('ct.leave_title'), t('ct.leave_window'), t('act.discard'), true),
    body: [h('div', { class: 'field' }, h('span', {}, t('report.what')), kinds), h('div', { class: 'fields twocol' }, field(`${t('report.amount')} (${CT.view.doc.currency})`, amount), field(t('turn.n'), select(String(now.n), rows.map((row) => [String(row.n), t('ct.turn_pick', { n: row.n, day: dayNear(row.due_date) })]), (v) => { now.n = Number(v) }, { id: 'cut-turn' }))), field(t('ct.why'), why), h('p', { class: 'sub' }, t('ct.cut_about')), wrong],
    foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), save] })
  amount.focus()
}
/** What was kept of installments the terms no longer have. */
function ctGone() {
  const gone = CT.view.gone ?? []
  if (!gone.length) return null
  return h('section', { class: 'part', id: 'ct-gone' }, h('header', {}, h('h3', {}, t('ct.gone_title'))), h('p', { class: 'sub ct-none' }, t('ct.gone_about')),
    h('ul', { class: 'box filelist' }, gone.map((g) => h('li', { 'data-id': `g${g.n}` }, h('b', {}, t('ct.turn_no', { n: g.n })), h('span', { class: 'cut' }, [g.from && `${g.from} – ${g.to}`, g.state && ctTurnWord(g.state), g.total != null && `${CT.view.doc.currency} ${num(g.total)}`, g.cuts?.length > 0 && t('ct.cut_count', { n: g.cuts.length })].filter(Boolean).join(' · ')), h('span', { class: 'gap' }), btn(t('ct.forget'), (e) => ctDo(e.currentTarget, 'turn.forget', { id: CT.id, n: g.n }, t('ct.forgotten')), 'small', { disabled: ctDirty() })))))
}

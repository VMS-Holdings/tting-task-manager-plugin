// Many at once: the liftings of a contract, or copies of a voyage. A table to look over first, and only the button at the end makes them.
const PLAN_CELLS = ['qty', 'from', 'to', 'load', 'dis', 'status', 'firm', 'vessel']
const PLAN_STATUS = ['opportunity', 'target', 'enquiry', 'offer', 'confirmed', 'fixed', 'scheduled']
/** The sum of what stands in the rows, in thousandths so that nothing is lost. */
const planMilli = (s) => { const [, sign, a, b = ''] = /^(-?)(\d+)(?:\.(\d*))?$/.exec(s ?? '') ?? []; return a === undefined ? 0n : BigInt(`${sign}${a}${b.slice(0, 3).padEnd(3, '0')}`) }
const planText = (n) => { const abs = n < 0n ? -n : n; const part = String(abs % 1000n).padStart(3, '0').replace(/0+$/, ''); return `${abs / 1000n}${part && `.${part}`}` }

/** `what`: `liftings` of a contract of affreightment or `copies` of a voyage. `rows`: from a plan that was read. */
async function openPlan({ id, what = 'liftings', rows = null }) {
  const lifts = what === 'liftings'
  const once = `${id}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`
  const L = { view: null, v: null, rows: [], gone: new Set(), old: false, turn: 0, making: false, set: {}, total: null, own: 0, bad: {}, asking: false, warn: [] }
  const top = h('div', { class: 'planset' })
  const table = h('div', { class: 'plantable' })
  const note = h('p', { class: 'wrong', role: 'alert' })
  const hint = h('div', { class: 'hint', role: 'status', hidden: true })
  const sum = h('div', { class: 'plansum' })
  const make = btn('', () => run(), 'main', { id: 'plan-make' })
  const look = btn(t('plan.look'), () => preview(), '', { id: 'plan-look' })
  const d = dialog({
    title: t(`plan.title_${what}`), width: 900, id: dialogs.length ? 'dlg-plan' : 'dlg', body: [top, hint, table, note],
    foot: [sum, h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), make],
    leave: async () => {
      if (L.making || L.asking) return false
      if (!L.rows.some((r) => r.own || r.touched.size)) return true
      L.asking = true
      const yes = await confirmAsk(t('plan.leave'), t('plan.leave_body'), t('act.discard'), true)
      L.asking = false
      return yes
    },
  })
  d.box.classList.add('planner')
  top.replaceChildren(h('div', { class: 'waiting' }, spin()))
  make.disabled = true

  let templates = []
  try {
    const [view, own, state] = await Promise.all([call('open', { id }), lifts ? call('templates', { kind: 'voyage' }) : { rows: [] }, call('state')])
    if (!d.box.isConnected) return
    L.view = view
    templates = own.rows
    L.set = first(view, state.settings ?? {})
  } catch (e) {
    top.replaceChildren()
    note.textContent = errorText(e)
    return
  }
  drawSet()
  if (rows) { put(rows); hint.hidden = true } else drawRows()
  if (!rows && L.set.n && L.set.start) await preview(false)

  /** What stands in the fields at first: the contract's own numbers, less the liftings there are. */
  function first({ doc, liftings }, settings) {
    const there = liftings?.rows?.length ?? 0
    const promised = (Number(doc.firm) || 0) + (Number(doc.optional) || 0)
    const rest = Math.max(1, promised - there)
    const days = doc.start && doc.end ? Math.max(0, Math.round((asDate(doc.end) - asDate(doc.start)) / 86400000)) : null
    return {
      n: lifts ? (promised ? String(rest) : null) : '1', days: days === null ? null : String(days), start: lifts ? doc.start && `${doc.start} 00:00` : doc.laycan?.from ?? null,
      qty: there && rest === 1 && doc.per_lifting ? doc.per_lifting : doc.qty ?? null, tol_pct: doc.tol_pct ?? null, tol: doc.tol ?? 'MOLOO',
      laycan_days: String(settings.laycan_days ?? 10), status: 'enquiry', template: doc.template ?? null,
    }
  }
  function drawSet() {
    const set = (key, v) => {
      if (v === undefined) L.bad[key] = true
      else { delete L.bad[key]; L.set[key] = v }
      if (L.rows.length && !L.old) { L.old = true; tellOld() }
    }
    const typed = (key, read, name, extra = {}) => {
      const input = h('input', { id: `plan-${key}`, value: key === 'start' ? stamp(L.set[key]) : num(L.set[key]), class: key === 'start' ? '' : 'num', autocomplete: 'off', oninput: () => {
        const v = read(input.value)
        input.toggleAttribute('aria-invalid', false)
        if (v === undefined) input.setAttribute('aria-invalid', 'true')
        set(key, v)
      }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); preview() } }, ...extra })
      return field(name, input)
    }
    const whole = (s) => { const v = readNum(s); return v == null ? v : /^\d+$/.test(v) ? v : undefined }
    const tol = typed('tol_pct', readNum, `${t('plan.tol')} %`)
    top.replaceChildren(
      typed('n', whole, t(lifts ? 'plan.n' : 'plan.n_copies'), { inputmode: 'numeric' }), typed('days', readNum, t('plan.days'), { inputmode: 'decimal' }),
      typed('start', readStamp, t('plan.start'), { placeholder: '2027-01-15 00:00' }), typed('laycan_days', whole, t('plan.laycan_days'), { inputmode: 'numeric' }),
      typed('qty', readNum, t(lifts ? 'plan.qty' : 'plan.qty_each'), { inputmode: 'decimal' }),
      ...(lifts ? [h('div', { class: 'pair tolpair' }, tol, field(t('f.tol'), select(L.set.tol, READ_PICKS.tol.map(([v, key]) => [v, `${v} · ${t(key)}`]), (v) => set('tol', v), { id: 'plan-tol' })))] : []),
      field(t('plan.status'), select(L.set.status, PLAN_STATUS.map((s) => [s, t(`status.${s}`)]), (v) => set('status', v), { id: 'plan-status' })),
      ...(lifts ? [field(t('plan.template'), select(String(L.set.template ?? ''), [['', t('plan.no_template')], ...templates.map((x) => [String(x.id), x.name])], (v) => set('template', v ? Number(v) : null), { id: 'plan-template', disabled: !templates.length }))] : []),
      h('div', { class: 'planacts' }, look, lifts && h('button', { type: 'button', class: 'btn', id: 'plan-read', onclick: () => openRead({ id, what: 'liftings', onLiftings: (items) => { put(items); L.old = false; tellOld() } }) }, svg('doc'), t('plan.read'))))
  }
  function tellOld(text = '') {
    hint.hidden = !L.old && !text
    hint.textContent = text || (L.old ? t('plan.old') : '')
    look.classList.toggle('due', L.old)
  }

  // ---------- the table ----------
  function fresh(r, own = false) { return { ...r, own, touched: new Set(), bad: new Set() } }
  /** Rows of a plan that was read take the place of the table. */
  function put(items) {
    L.rows = items.map(({ quote, check, on, key, ...r }) => ({ ...fresh(r, true), key: `n${++L.own}`, quote, check }))
    L.gone.clear()
    L.total = L.set.qty
    L.v ??= L.view.v
    drawRows()
  }
  /** The new rows, with the cells a person had written, the rows they added and without those they took out. */
  function merge(answer) {
    const before = new Map(L.rows.map((r) => [r.key, r]))
    const next = answer.filter((r) => !L.gone.has(r.key)).map((r) => {
      const was = before.get(r.key)
      const row = fresh(r)
      for (const cell of was?.touched ?? []) { row[cell] = was[cell]; row.touched.add(cell); if (was.bad.has(cell)) row.bad.add(cell) }
      return row
    })
    L.rows = [...next, ...L.rows.filter((r) => r.own)]
  }
  /** `again`: a person pressed for it, so what they took out may come back. */
  async function preview(again = true) {
    const wrong = Object.keys(L.bad)[0]
    if (wrong) { byId(`plan-${wrong}`)?.focus(); return false }
    const mine = ++L.turn
    look.disabled = true
    look.replaceChildren(spin(), t('plan.look'))
    note.textContent = ''
    if (!L.rows.length) table.replaceChildren(h('div', { class: 'waiting' }, spin(), t('plan.looking')))
    try {
      const { set } = L
      const answer = await call('plan', { id, what, n: set.n, days: set.days, start: set.start, qty: set.qty, laycan_days: set.laycan_days, status: set.status, ...(lifts ? { tol_pct: set.tol_pct, tol: set.tol, template: set.template } : {}) })
      if (mine !== L.turn || !d.box.isConnected) return false
      if (!answer.rows) {
        for (const b of answer.bad ?? []) byId(`plan-${b.at}`)?.setAttribute('aria-invalid', 'true')
        note.textContent = [...new Set((answer.bad ?? []).map((b) => t(`bad.${b.key}`)))].join(' ')
        if (again) byId(`plan-${answer.bad?.[0]?.at}`)?.focus()
        drawRows()
        return false
      }
      if (again) L.gone.clear()
      merge(answer.rows)
      L.v = answer.v
      L.total = lifts ? set.qty : null
      L.warn = answer.warn ?? []
      L.old = false
      tellOld()
      drawRows()
      return true
    } catch (e) {
      if (mine === L.turn) { note.textContent = errorText(e); drawRows() }
      return false
    } finally {
      if (mine === L.turn) { look.disabled = false; look.replaceChildren(t('plan.look')) }
    }
  }
  function drawRows() {
    const at = document.activeElement?.closest?.('[data-id]')?.dataset.id
    if (!L.rows.length) {
      table.replaceChildren(h('div', { class: 'blank' }, h('p', {}, t(lifts ? 'plan.empty' : 'plan.empty_copies'))), adder())
      return tell()
    }
    const heads = [['qty', t('report.qty')], ['from', t('f.laycan_from')], ['to', t('f.laycan_to')], ['load', t('f.load_port')], ['dis', t('f.dis_port')], ['status', t('f.status')], lifts && ['firm', `${t('plan.firm')}/${t('plan.optional')}`], ['vessel', t('f.vessel')]].filter(Boolean)
    table.replaceChildren(h('div', { class: 'box' }, h('table', { class: 'grid' },
      h('thead', {}, h('tr', {}, h('th', { class: 'num' }, '#'), heads.map(([cell, name]) => h('th', { class: cell === 'qty' ? 'num' : '' }, name)), h('th', { 'aria-label': t('act.remove_row') }))),
      h('tbody', {}, L.rows.map((r, n) => line(r, n))))), adder())
    if (at) table.querySelector(`[data-id="${at}"] input`)?.focus()
    tell()
  }
  function adder() { return btn([svg('plus'), t('act.add_row')], add, 'quiet', { id: 'plan-add' }) }
  function add() {
    const last = L.rows.at(-1)
    L.rows.push(fresh({ key: `n${++L.own}`, qty: last?.qty ?? null, from: null, to: null, load: last?.load ?? '', dis: last?.dis ?? '', status: last?.status ?? L.set.status, firm: last?.firm ?? true, vessel: '' }, true))
    L.v ??= L.view.v
    drawRows()
    table.querySelector('tbody tr:last-child input')?.focus()
  }
  function line(r, n) {
    const name = (cell) => `${t('plan.row', { n: n + 1 })} ${t({ qty: 'report.qty', from: 'f.laycan_from', to: 'f.laycan_to', load: 'f.load_port', dis: 'f.dis_port', status: 'f.status', firm: 'plan.firm', vessel: 'f.vessel' }[cell])}`
    const put = (cell, v, td) => {
      r.touched.add(cell)
      if (v === undefined) r.bad.add(cell)
      else { r.bad.delete(cell); r[cell] = v }
      td?.classList.toggle('own', !r.own)
      if (cell === 'from' || cell === 'to') {
        const wrong = r.from && r.to && r.to < r.from
        if (wrong) r.bad.add('to')
        else if (!(cell === 'to' && v === undefined)) r.bad.delete('to')
      }
      const tr = table.querySelector(`tr[data-id="${r.key}"]`)
      for (const x of ['qty', 'from', 'to']) tr?.querySelector(`[name=${x}]`)?.setAttribute('aria-invalid', String(r.bad.has(x)))
      tell()
    }
    const typed = (cell, read, kind) => {
      const td = h('td', { class: r.touched.has(cell) && !r.own ? 'own' : '' })
      const input = h('input', { name: cell, value: cell === 'qty' ? num(r[cell]) : r[cell] ?? '', class: cell === 'qty' ? 'num' : '', 'aria-label': name(cell), 'aria-invalid': r.bad.has(cell), maxlength: 120, autocomplete: 'off', oninput: () => put(cell, read(input.value), td) })
      if (kind) suggests(input, kind, (v) => put(cell, v, td))
      td.append(input)
      return td
    }
    const text = (s) => s.trim()
    const choice = (cell, all) => { const td = h('td', { class: r.touched.has(cell) && !r.own ? 'own' : '' }); td.append(select(String(r[cell]), all, (v) => put(cell, cell === 'firm' ? v === 'true' : v, td), { 'aria-label': name(cell) })); return td }
    return h('tr', { 'data-id': r.key, title: r.quote ?? null },
      h('td', { class: 'num sub' }, comma(n + 1), r.check && h('span', { class: 'badge due', title: t(`check.${r.check}`), 'aria-label': t(`check.${r.check}`) }, '!')),
      typed('qty', readNum), typed('from', readStamp), typed('to', (s) => readStamp(s, true)), typed('load', text, 'port'), typed('dis', text, 'port'),
      choice('status', PLAN_STATUS.map((s) => [s, t(`status.${s}`)])), lifts && choice('firm', [['true', t('plan.firm')], ['false', t('plan.optional')]]), typed('vessel', text, 'vessel'),
      h('td', {}, icoBtn('x', `${t('plan.row', { n: n + 1 })} ${t('act.remove_row')}`, () => {
        if (!r.own) L.gone.add(r.key)
        L.rows.splice(L.rows.indexOf(r), 1)
        drawRows()
        ;(table.querySelectorAll('tbody tr')[Math.min(n, L.rows.length - 1)]?.querySelector('input') ?? byId('plan-add'))?.focus()
      })))
  }
  function tell() {
    const n = L.rows.length
    const wrong = L.rows.reduce((a, r) => a + r.bad.size, 0)
    make.disabled = !n || L.making
    make.replaceChildren(...(L.making ? [spin(), t('plan.making')] : [t('plan.make', { n })]))
    if (!n) return sum.replaceChildren()
    const all = L.rows.reduce((a, r) => a + planMilli(r.qty), 0n)
    const off = lifts && L.total ? all - planMilli(L.total) : 0n
    const unit = L.view.doc.unit
    const warn = L.warn.filter((key) => key !== 'why.no_ports' || L.rows.some((r) => !r.load || !r.dis))
    sum.replaceChildren(h('span', {}, `${t('plan.sum')} `, h('b', {}, `${num(planText(all))} ${unit}`)),
      ...[off !== 0n && h('span', { class: 'badge due' }, t(off < 0n ? 'plan.short' : 'plan.over', { v: `${num(planText(off))} ${unit}` })), wrong > 0 && h('span', { class: 'badge late' }, t('plan.fix', { n: wrong })), ...warn.map((key) => h('span', { class: 'sub' }, t(key)))].filter(Boolean))
  }

  // ---------- make them ----------
  async function run() {
    if (L.making || !L.rows.length) return
    const bad = L.rows.find((r) => r.bad.size)
    if (bad) { goWrong(bad.key, [...bad.bad][0]); return }
    // A field above that was changed but not looked at would be lost without a word.
    if (L.old) { await preview(false); return }
    L.making = true
    note.textContent = ''
    tell()
    const { template } = L.set
    try {
      const out = await call('plan.make', { id, v: L.v, once, what, rows: L.rows.map((r) => Object.fromEntries([['key', r.key], ...PLAN_CELLS.map((c) => [c, r[c]])])), ...(lifts ? { tol_pct: L.set.tol_pct, tol: L.set.tol, ...(template ? { template } : {}) } : {}) })
      L.making = false
      if (out.stale) {
        L.v = out.v
        L.view = await call('open', { id })
        if (L.rows.some((r) => !r.own)) await preview(false)
        else L.v = L.view.v
        tellOld(t('plan.stale'))
        return tell()
      }
      if (out.bad) {
        for (const b of out.bad) { const [, key, cell] = b.at.split('/'); L.rows.find((r) => r.key === key)?.bad.add(cell) }
        drawRows()
        const [, key, cell] = out.bad[0].at.split('/')
        note.textContent = [...new Set(out.bad.map((b) => t(`bad.${b.key}`)))].join(' ')
        return goWrong(key, cell)
      }
      await d.close(true)
      say(t('plan.made', { n: out.n }), lifts ? {} : { act: [t('nav.contracts'), () => go('contracts')] })
      await refresh()
    } catch (e) { note.textContent = errorText(e) } finally { L.making = false; if (d.box.isConnected) tell() }
  }
  function goWrong(key, cell) { table.querySelector(`tr[data-id="${key}"] [name=${cell}]`)?.focus() }
}

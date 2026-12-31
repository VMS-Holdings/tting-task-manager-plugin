// The side window of one expense: use, evidence, budget lines and amounts, files. Refunds and choosing an expense are here too.
const blankLine = () => ({ id: null, line_id: null, goods: '', supply: null, vat: null, auto: S.project.alloc?.mode !== 'direct', funds: {}, exec: 0, outside: 0, refunded: 0 })
const blankExpense = () => ({
  id: null, rev: 0, state: 'draft', submitted_on: '', purpose: '', vendor: '', vendor_type: '', biz_no: '', sector: '', pay_method: '', holder: '', paid: '', contracted: '', delivered: '', contract_kind: '', withholding: 0, asset: false, memo: '',
  evidence: { id: null, kind: '', number: '', date: '', issued: '', amount: null, subs: [], sub_text: '' }, lines: [blankLine()], files: [], lacks: [], cancelled: false,
})
const EXPENSE_IN = ['id', 'rev', 'purpose', 'vendor', 'vendor_type', 'biz_no', 'sector', 'pay_method', 'holder', 'paid', 'contracted', 'delivered', 'contract_kind', 'withholding', 'asset', 'memo']
const EVIDENCE_IN = ['id', 'kind', 'number', 'date', 'issued', 'amount', 'subs', 'sub_text']
const only = (o, keys) => Object.fromEntries(keys.map((k) => [k, o[k] ?? null]))
/** What is saved of an expense: the fields a person fills in. Automatic shares are the server's to compute. */
const expenseInput = (x) => ({ ...only(x, EXPENSE_IN), evidence: only(x.evidence, EVIDENCE_IN), lines: x.lines.map((l) => ({ ...only(l, ['id', 'line_id', 'goods', 'supply', 'vat']), auto: !!l.auto, funds: l.auto ? {} : l.funds })), files: x.files.map((f) => ({ id: f.id, label: f.label, shared: !!f.shared })) })
/** Once it is in the portal, amounts, dates and the vendor stay as they are. */
const LOCKED = ['vendor', 'vendor_type', 'biz_no', 'paid', 'contracted', 'delivered', 'withholding', 'date', 'issued', 'amount', 'supply', 'vat', 'lines']
const VENDOR_MORE = ['holder', 'vendor_type', 'biz_no', 'sector']
const USE_MORE = ['pay_method', 'paid', 'contracted', 'delivered', 'contract_kind', 'withholding', 'asset', 'memo']
const isLocked = (path) => LOCKED.includes(path.split('.').at(-1))

const budgetLines = async (at = here()) => (await call('budget', at)).lines
/** The budget lines to choose from, by category. `onpick` gets the id or null. */
function lineSelect(lines, value, onpick, extra = {}, none = t('panel.pick_line')) {
  const groups = Map.groupBy ? Map.groupBy(lines, (l) => l.category) : lines.reduce((m, l) => m.set(l.category, [...(m.get(l.category) ?? []), l]), new Map())
  const el = h('select', { class: 'in', onchange: (e) => onpick(Number(e.target.value) || null), ...extra }, h('option', { value: '' }, none), [...groups].map(([name, ls]) => h('optgroup', { label: name }, ls.map((l) => h('option', { value: l.id }, l.item)))))
  el.value = value ?? ''
  return el
}
const labelSelect = (value, onpick, extra = {}) => select(value || 'etc', LABELS.map((k) => [k, t(`label.${k}`)]), onpick, { 'aria-label': t('panel.file_label'), ...extra })
/** The kind of paper a file is, when its name says so. */
const labelOf = (name) => LABELS.find((k) => k !== 'etc' && name.normalize('NFC').replace(/\s/g, '').toLowerCase().includes(t(`label.${k}`).replace(/\s/g, '').toLowerCase())) ?? 'etc'

// ---------- one field at a time, for what was changed in two places ----------
function flatExpense(x, alike) {
  const { evidence, lines, files, ...top } = expenseInput(x)
  const out = { ...top, files }
  for (const [k, v] of Object.entries(evidence)) out[`evidence.${k}`] = v
  if (alike) lines.forEach((l, i) => { for (const [k, v] of Object.entries(l)) out[`lines.${i}.${k}`] = v })
  else out.lines = lines
  return out
}
function wholeExpense(flat) {
  const x = { evidence: {}, lines: flat.lines ? structuredClone(flat.lines) : [] }
  for (const [path, v] of Object.entries(flat)) {
    const parts = path.split('.')
    if (parts[0] === 'evidence') x.evidence[parts[1]] = v
    else if (parts.length === 3) (x.lines[parts[1]] ??= {})[parts[2]] = v
    else if (path !== 'lines') x[path] = v
  }
  return x
}
/** What a value looks like in words. */
function expenseValue(path, v, { lines = [], files = [] } = {}) {
  const leaf = path.split('.').at(-1)
  if (v == null || v === '' || (Array.isArray(v) && !v.length)) return ''
  if (leaf === 'line_id') return itemName(lines, v)
  if (leaf === 'kind') return orNone('evidence', v)
  if (leaf === 'subs') return v.map((s) => t(`sub.${s}`)).join(', ')
  if (leaf === 'vendor_type' || leaf === 'contract_kind') return t(`${leaf}.${v}`)
  if (leaf === 'pay_method') return t(`pay.${v}`)
  if (leaf === 'asset') return t(v ? 'ui.yes' : 'ui.no')
  if (leaf === 'auto') return t(v ? 'panel.auto' : 'panel.direct')
  if (leaf === 'funds') return fundText(v)
  if (leaf === 'lines') return v.map((l) => `${itemName(lines, l.line_id)} ${comma((l.supply || 0) + (l.vat || 0))}`).join(' · ')
  if (leaf === 'files') return v.map((f) => files.find((x) => x.id === f.id)?.name ?? t(`label.${f.label || 'etc'}`)).join(', ')
  return typeof v === 'number' ? comma(v) : String(v)
}

let openingExpense = false
/** `null`: a new expense, from `draft` when given. `focus`: the path of the field to start in. */
async function openExpense(id = null, { focus = '', tab = 'body', draft = null } = {}) {
  if (openingExpense) return
  openingExpense = true
  const at = here(), home = S.project
  let got, budget
  try { [got, budget] = await Promise.all([id ? call('expense', { id }) : null, budgetLines(at)]) } catch (e) { return sayError(e) } finally { openingExpense = false }

  let x, base, pv, findings, reviews, history
  const take = (g) => {
    x = g ? structuredClone(g.expense) : { ...blankExpense(), ...structuredClone(draft ?? {}) }
    base = JSON.stringify(expenseInput(g ? x : blankExpense()))
    pv = null
    findings = g?.findings ?? []
    reviews = g?.reviews ?? []
    history = g?.history ?? []
  }
  take(got)
  const folds = { vendor: false, more: false }
  let split = null, sides = null, gone = false, leaving = false, busy = false, outside = false, linked = false
  const suggest = { at: -1, job: {}, found: null }
  const now = {} // the parts that are drawn again while typing
  const locked = () => x.state === 'submitted'
  const dirty = () => JSON.stringify(expenseInput(x)) !== base
  const file = (fid) => x.files.find((f) => f.id === fid)

  // ----- what is computed while typing -----
  let timer, asked = 0
  function changed(wait = 150) {
    clearTimeout(timer)
    timer = setTimeout(preview, wait)
    now.sums?.()
  }
  async function preview() {
    const mine = ++asked
    try {
      const r = await call('expense.preview', { expense: { ...expenseInput(x), state: x.state }, ...at })
      if (mine !== asked || !p.el.isConnected) return
      pv = r
      if (r.findings) findings = r.findings
      r.lines.forEach((l, i) => { const line = x.lines[i]; if (line) Object.assign(line, { exec: l.exec, outside: l.outside }, line.auto ? { funds: l.funds } : {}) })
      settleLive()
    } catch { /* Half-typed values are refused here; saving says why. */ }
  }
  const grossNow = () => x.lines.reduce((a, l) => a + (l.supply || 0) + (l.vat || 0), 0)
  const settleLive = () => { now.top?.(); now.evidence?.(); now.lines?.forEach((f) => f()); now.sums?.(); now.slots?.() }

  // ----- the lines at the top -----
  const blank = (path) => { const v = path.split('.').reduce((o, k) => o?.[k], x); return v == null || v === '' || v === 0 || (Array.isArray(v) && !v.length) }
  const lacks = () => (!x.id || locked() || x.cancelled ? [] : [...new Set([...(x.lacks ?? []), 'purpose', 'vendor', 'evidence.date', ...x.lines.flatMap((_, i) => [`lines.${i}.line_id`, `lines.${i}.supply`])])].filter(blank))
  function topLines() {
    const lack = lacks()
    return [
      outside && note('warn', t('ui.changed_elsewhere'), '', btn(t('ui.reload'), async () => { outside = false; await reread(true) }, 'small', { id: 'reload' })),
      locked() && h('div', { class: 'note quiet' }, svg('lock', 16), h('span', {}, t('panel.locked')), gap(), btn(t('panel.reopen'), () => move('draft'), 'small', { id: 'reopen' })),
      lack.length > 0 && h('div', { class: 'note quiet' }, svg('list', 16), h('span', {}, t('panel.lacks', { names: '' }), lack.map((path, i) => [i > 0 && ', ', link(fieldName(path), () => p.focus(path))]))),
      // An untouched form is not wrong yet.
      !x.id && !dirty() ? null : findings.length > 0 ? h('div', { class: 'note list' }, svg('warn'), h('div', {}, h('b', {}, t('panel.need_n', { n: findings.length })), h('ul', {}, findings.map((f) => h('li', {}, link(f.text, () => p.focus(f.field)))))))
        : x.id && pv && (!lack.length || !pv.active) && note('list', cleanText('panel.clean', pv), 'quiet', pv.unconfirmed > 0 && seeRules(home)),
    ]
  }

  // ----- fields -----
  const put1 = (path, v, wait) => { const parts = path.split('.'); const leaf = parts.pop(); parts.reduce((o, k) => o[k], x)[leaf] = v; changed(wait) }
  const get1 = (path) => path.split('.').reduce((o, k) => o?.[k], x)
  const lockOf = (path) => locked() && isLocked(path)
  function cell(path, w, { type = 'text', must = false, label = fieldName(path), options = null, under = null, extra = {}, after = null } = {}) {
    const lock = lockOf(path)
    const set = (v) => { put1(path, v); after?.(v) }
    const more = { ...extra, readOnly: lock }
    const el = type === 'money' ? moneyIn(get1(path), set, more) : type === 'date' ? dateIn(get1(path), set, more) : type === 'select' ? select(get1(path) ?? '', options, set, { ...extra, disabled: lock }) : textIn(get1(path), set, more)
    return field(lock ? [svg('lock', 12), label] : label, el, { w, must, f: path, under })
  }
  const choices = (group, values) => values.map((v) => [v, orNone(group, v)])

  function vendorBox() {
    const list = h('ul', { class: 'suggests', role: 'listbox', id: 'vendor-list', hidden: true })
    let items = [], on = -1, late
    const input = textIn(x.vendor, (v) => { put1('vendor', v); clearTimeout(late); late = setTimeout(look, 150) }, { role: 'combobox', 'aria-expanded': 'false', 'aria-controls': 'vendor-list', 'aria-autocomplete': 'list', autocomplete: 'off', maxlength: 100, readOnly: lockOf('vendor') })
    const shut = () => { list.hidden = true; on = -1; input.setAttribute('aria-expanded', 'false'); input.removeAttribute('aria-activedescendant') }
    const mark = () => { [...list.children].forEach((li, i) => li.setAttribute('aria-selected', String(i === on))); on < 0 ? input.removeAttribute('aria-activedescendant') : input.setAttribute('aria-activedescendant', `vendor-${on}`) }
    async function look() {
      if (!x.vendor.trim()) return shut()
      const q = x.vendor
      try { items = (await call('vendors', { q, ...at })).items } catch { return shut() }
      if (q !== x.vendor || document.activeElement !== input) return
      items = items.filter((v) => v.vendor !== q || v.holder !== x.holder)
      if (!items.length) return shut()
      on = -1
      list.replaceChildren(...items.map((v, i) => h('li', { role: 'option', id: `vendor-${i}`, 'aria-selected': 'false', onmousedown: (e) => { e.preventDefault(); choose(v) } }, h('b', { class: 'one' }, v.vendor), h('span', { class: 'hint one' }, [v.vendor_type && t(`vendor_type.${v.vendor_type}`), v.biz_no, v.sector, v.line_id && itemName(budget, v.line_id)].filter(Boolean).join(' · ')))))
      list.hidden = false
      input.setAttribute('aria-expanded', 'true')
    }
    function choose(v) {
      shut()
      Object.assign(x, { vendor: v.vendor, vendor_type: v.vendor_type, biz_no: v.biz_no, sector: v.sector, holder: v.holder || v.vendor })
      if (v.line_id && x.lines.length === 1 && !x.lines[0].line_id && budget.some((l) => l.id === v.line_id)) x.lines[0].line_id = v.line_id
      p.redraw()
      changed(0)
    }
    input.addEventListener('keydown', (e) => {
      if (e.isComposing || list.hidden) return
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); on = (on + (e.key === 'ArrowDown' ? 1 : on < 0 ? 0 : -1) + items.length) % items.length; mark() }
      if (e.key === 'Enter' && on >= 0) { e.preventDefault(); choose(items[on]) }
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); shut() }
    })
    input.addEventListener('blur', shut)
    const el = field(lockOf('vendor') ? [svg('lock', 12), t('f.vendor')] : t('f.vendor'), input, { w: 'w6', must: true, f: 'vendor' })
    el.classList.add('has-list')
    el.append(list)
    return el
  }
  function useBlock() {
    const bizUnder = () => (x.biz_no && x.biz_no.replace(/\D/g, '').length !== 10 ? t('panel.biz_bad') : '')
    const biz = cell('biz_no', 'w3', { under: bizUnder(), extra: { inputmode: 'numeric', maxlength: 20 }, after: () => { biz.querySelector('.under').textContent = bizUnder() } })
    const moreSum = [x.pay_method && t(`pay.${x.pay_method}`), x.paid && `${t('f.paid')} ${x.paid}`, x.contracted && `${t('f.contracted')} ${x.contracted}`, x.delivered && `${t('f.delivered')} ${x.delivered}`, x.contract_kind && t(`contract_kind.${x.contract_kind}`), x.withholding > 0 && `${t('f.withholding')} ${comma(x.withholding)}`, x.asset && t('f.asset'), x.memo].filter(Boolean).join(' · ')
    const vendorSum = [x.holder && x.holder !== x.vendor && `${t('f.holder')} ${x.holder}`, x.vendor_type && t(`vendor_type.${x.vendor_type}`), x.biz_no, x.sector].filter(Boolean).join(' · ')
    const turn = (k) => () => { folds[k] = !folds[k]; p.redraw() }
    const more = (k, name, sum, cells) => h('div', { class: 'folded ' + (folds.vendor || folds.more || vendorSum || moreSum ? 'w6' : 'w3') }, fold(t(name), folds[k], turn(k), sum, { id: `fold-${k}` }), folds[k] && h('div', { class: 'fields' }, cells()))
    return h('section', { class: 'block' }, h('header', {}, h('h2', {}, t('panel.use'))), h('div', { class: 'fields' },
      cell('purpose', 'w6', { must: true, extra: { maxlength: 200 } }), vendorBox(),
      more('vendor', 'panel.vendor_more', vendorSum, () => [cell('holder', 'w3', { extra: { maxlength: 100 } }), cell('vendor_type', 'w3', { type: 'select', options: choices('vendor_type', ['', 'corp', 'sole', 'person']) }), biz, cell('sector', 'w3', { extra: { maxlength: 100 } })]),
      more('more', 'panel.use_more', moreSum, () => [cell('pay_method', 'w3', { type: 'select', options: choices('pay', ['', 'vendor', 'grant', 'card', 'etc']) }), cell('paid', 'w3', { type: 'date' }),
        cell('contracted', 'w2', { type: 'date' }), cell('delivered', 'w2', { type: 'date' }), cell('contract_kind', 'w2', { type: 'select', options: choices('contract_kind', ['', 'goods', 'service', 'build_general', 'build_special', 'build_other']) }),
        cell('withholding', 'w2', { type: 'money' }), h('div', { class: 'field w4 bottom' }, check(t('f.asset'), x.asset, (v) => put1('asset', v), { 'data-f': 'asset' })), cell('memo', 'w6', { extra: { maxlength: 1000 } })])))
  }
  function evidenceBlock() {
    const e = x.evidence, tax = e.kind === 'etax' || e.kind === 'einvoice'
    const used = calc(''), left = calc(''), shared = h('div', {})
    now.evidence = () => {
      const v = pv?.evidence
      used.textContent = v ? comma(v.used) : '–'
      left.textContent = v?.left != null ? comma(v.left) : '–'
      left.classList.toggle('over', v?.left < 0)
      const together = linked || (e.id && v && v.used > pv.gross)
      if (!!together !== !!shared.firstChild) shared.replaceChildren(...[together && note('link', t('panel.shared_evidence'), 'calm', !locked() && btn(t('panel.unlink_evidence'), () => { linked = false; e.id = null; e.number = ''; p.redraw(); changed(0) }, 'small', { id: 'unlink' }))].filter(Boolean))
    }
    const amount = cell('evidence.amount', 'w2', { type: 'money' })
    now.amount = () => { amount.querySelector('.in').placeholder = comma(grossNow()) }
    const kind = cell('evidence.kind', tax ? 'w2' : 'w3', { type: 'select', must: true, options: choices('evidence', ['', ...KINDS]), after: (v) => { if (v === 'card' && !x.pay_method) x.pay_method = 'card'; p.redraw() } })
    return h('section', { class: 'block' }, h('header', {}, h('h2', {}, t('panel.evidence')), gap(), !locked() && btn(t('panel.pick_evidence'), pickEvidence, 'small plain', { id: 'pick-evidence' })), shared,
      h('div', { class: 'fields' }, kind, cell('evidence.date', tax ? 'w2' : 'w3', { type: 'date', must: true, label: orNone('date_name', e.kind) }), tax && cell('evidence.issued', 'w2', { type: 'date' }),
        e.kind === 'other' && h('div', { class: 'field w6', 'data-field': 'evidence.subs' }, h('span', { class: 'label' }, t('f.subs'), h('span', { class: 'must' }, '*')), h('div', { class: 'toggles', role: 'group', 'aria-label': t('f.subs') }, ['income_report', 'withholding_receipt', 'giro', 'travel', 'resolution', 'receipt', 'etc'].map((s, i) => h('button', { type: 'button', class: 'toggle', 'aria-pressed': String(e.subs.includes(s)), 'data-f': i ? `evidence.subs.${s}` : 'evidence.subs', onclick: () => { e.subs = e.subs.includes(s) ? e.subs.filter((v) => v !== s) : [...e.subs, s]; p.redraw(); changed(0) } }, t(`sub.${s}`))))),
        e.kind === 'other' && e.subs.includes('etc') && cell('evidence.sub_text', 'w6', { extra: { maxlength: 100 } }),
        (e.kind !== 'other' || e.number) && cell('evidence.number', 'w6', { extra: { autocomplete: 'off', class: 'in num start', maxlength: 60 } }),
        amount, field(t('panel.used'), used, { w: 'w2' }), field(t('panel.left'), left, { w: 'w2' })))
  }

  // ----- budget lines and amounts -----
  function lineBox(l, i) {
    const many = x.lines.length > 1
    const under = h('span', { class: 'under num' }), hint = h('div', { class: 'suggested' })
    const exec = calc(''), out = calc(''), shares = {}
    const showOut = S.project.taxed || l.outside > 0
    const pick = lineSelect(budget, l.line_id, (v) => { l.line_id = v; suggest.found = null; drawHint(); changed(0) }, {})
    const line = field(t('f.line'), pick, { w: 'w3', must: true, f: `lines.${i}.line_id` })
    line.append(under, hint)
    function drawHint() {
      const mine = suggest.at === i
      hint.replaceChildren(...[
        mine && suggest.job.busy ? [spin(), link(t('ui.stop'), () => suggest.job.stop(), { class: 'link hint' })]
          : mine && suggest.found?.line_id ? [h('span', { class: 'hint' }, svg('spark', 13), h('b', {}, t('panel.suggested', { name: itemName(budget, suggest.found.line_id) })), ' ', suggest.found.reason), btn(t('panel.suggest_apply'), () => { l.line_id = suggest.found.line_id; pick.value = l.line_id; suggest.found = null; drawHint(); changed(0) }, 'small', { id: 'apply-suggest' })]
            : mine && suggest.found ? h('span', { class: 'hint' }, t('ui.ai_off'))
              : !l.line_id && link([svg('spark', 13), t('panel.suggest')], () => askLine(i), { class: 'link hint', id: `suggest-${i}` })].flat().filter(Boolean))
    }
    drawHint()
    const funds = h('div', { class: 'funds' }, fundsOf().map((k) => field(t(`fund.${k}`), l.auto ? (shares[k] = calc('')) : moneyIn(l.funds[k] ?? null, (v) => { l.funds[k] = v ?? 0; changed() }), { f: `lines.${i}.funds.${k}` })), showOut && field(t('f.outside'), out))
    now.lines[i] = () => {
      const left = pv?.lines[i]?.left
      under.textContent = left == null ? '' : t('panel.budget_left', { n: comma(left) })
      under.classList.toggle('over', left < 0)
      exec.textContent = comma(l.auto ? l.exec : sumOf(l.funds))
      out.textContent = comma(l.outside ?? 0)
      for (const k in shares) shares[k].textContent = comma(l.funds[k] ?? 0)
    }
    now.hints[i] = drawHint
    const cut = () => {
      const whole = moneyIn(split.total, (v) => { split.total = v }, { id: 'split-total', 'aria-label': t('panel.total_in'), placeholder: t('panel.total_in') })
      const doIt = async () => {
        if (!split.total) return whole.focus()
        try { Object.assign(l, await call('expense.split_vat', { total: split.total })) } catch (e) { return sayError(e) }
        split = null
        p.redraw()
        p.focus(`lines.${i}.supply`)
        changed(0)
      }
      whole.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); doIt() } })
      return h('div', { class: 'cut' }, whole, btn(t('panel.split'), doIt, 'small', { id: 'split-go' }), icoBtn('x', t('ui.cancel'), () => { split = null; p.redraw() }))
    }
    return h('div', { class: 'line' },
      (many || l.refunded > 0) && h('div', { class: 'line-head' }, many && h('b', { class: 'num' }, String(i + 1)), l.refunded > 0 && pill(t('panel.refunded', { n: comma(l.refunded) }), 'unsure', 'back'), gap(), many && !locked() && splitButton(i), many && !locked() && icoBtn('trash', t('panel.line_remove'), () => { x.lines.splice(i, 1); if (split) split = null; p.redraw(); changed(0) }, { disabled: l.refunded > 0 })),
      split?.at === i && cut(),
      h('div', { class: 'fields' }, line, cell(`lines.${i}.goods`, 'w3', { extra: { maxlength: 200 } }), cell(`lines.${i}.supply`, 'w2', { type: 'money', must: true }), cell(`lines.${i}.vat`, 'w2', { type: 'money' }), field(t('f.exec'), exec, { w: 'w2' })), funds)
  }
  const splitButton = (i) => btn(t('panel.split_vat'), () => { split = split?.at === i ? null : { at: i, total: null }; p.redraw(); if (split) p.el.querySelector('#split-total').focus() }, 'small plain', { id: `split-${i}` })
  function linesBlock() {
    now.lines = []
    now.hints = []
    now.sums = () => { now.amount?.(); paintSums() }
    const mode = x.lines.every((l) => l.auto) ? 'auto' : 'direct', unit = S.project.alloc?.unit ?? 1
    return h('section', { class: 'block' },
      h('header', {}, h('h2', {}, t('panel.lines')), h('span', { class: 'hint' }, t('won')), gap(), x.lines.length === 1 && !locked() && splitButton(0)),
      x.lines.map(lineBox),
      h('div', { class: 'alloc' }, h('span', { class: 'label' }, t('panel.alloc')), tabs(mode, [['auto', t('panel.auto'), 'alloc-auto'], ['direct', t('panel.direct'), 'alloc-direct']], (v) => setAlloc({ mode: v }), { label: t('panel.alloc') }),
        mode === 'auto' && tabs(unit, [[1, t('panel.unit1'), 'unit-1'], [10, t('panel.unit10'), 'unit-10']], (v) => setAlloc({ unit: v }), { label: t('panel.alloc') })),
      h('div', { class: 'line-foot' }, !locked() && x.lines.length < 50 && btn([svg('plus', 14), t('panel.line_add')], () => { x.lines.push({ ...blankLine(), auto: mode === 'auto' }); p.redraw(); p.focus(`lines.${x.lines.length - 1}.line_id`); changed(0) }, 'small', { id: 'line-more' })))
  }
  /** The way of sharing is kept for the project, so the next expense starts the same way. */
  async function setAlloc(change) {
    if (change.mode) for (const l of x.lines) l.auto = change.mode === 'auto'
    p.home.alloc = { ...p.home.alloc, ...change }
    p.redraw()
    try { await projectChange(p.home.id, { alloc: change }); await load() } catch (e) { sayError(e) }
    changed(0)
  }
  async function askLine(i) {
    suggest.at = i
    suggest.found = null
    const draw = () => now.hints.forEach((f) => f())
    const r = await think(suggest.job, draw, 'ai.items', { drafts: [{ purpose: x.purpose, goods: x.lines[i]?.goods ?? '', vendor: x.vendor }], ...at })
    if (r) { suggest.found = r.items[0] ?? { line_id: null }; draw() }
  }

  // ----- files -----
  const addFiles = (files, label = null) => {
    for (const f of files) if (!file(f.id)) x.files.push({ ...f, label: label ?? labelOf(f.name), shared: false, links: 1, missing_on_disk: false })
    p.redraw()
    changed(0)
  }
  function fileRow(f) {
    const drop = () => { x.files = x.files.filter((v) => v !== f); p.redraw(); changed(0) }
    return h('div', { class: 'file' + (f.missing_on_disk ? ' lost' : '') }, svg(f.missing_on_disk ? 'stop' : 'paper'),
      h('div', { class: 'file-name' }, h('span', { class: 'one', title: f.name }, f.name), h('span', { class: 'hint' + (f.missing_on_disk || f.twin ? ' over' : '') }, f.missing_on_disk ? t('panel.file_gone') : f.twin ? t('panel.file_twin', { vendor: f.twin.vendor }) : [sizeText(f.size), f.shared && f.links > 1 && t('panel.file_links', { n: f.links })].filter(Boolean).join(' · '))),
      h('div', { class: 'file-acts' }, f.missing_on_disk ? dropBox(t('panel.file_again'), null, ([n]) => { if (n) { x.files[x.files.indexOf(f)] = { ...n, label: f.label, shared: f.shared, links: 1, missing_on_disk: false }; p.redraw(); changed(0) } }, { multiple: false, cls: 'again', icon: 'up' })
        : [labelSelect(f.label, (v) => { f.label = v; changed(0) }, { 'data-f': `file.${f.id}.label` }), select(f.shared ? 'shared' : 'own', [['own', t('panel.file_own')], ['shared', t('panel.file_shared')]], (v) => { f.shared = v === 'shared'; changed(0) }, { 'aria-label': `${f.name} ${t('panel.file_shared')}`, 'data-f': `file.${f.id}.shared` })],
      h('span', { class: 'icons' }, !f.missing_on_disk && [icoBtn('eye', `${t('panel.file_look')} ${f.name}`, () => lookFile(f)), icoBtn('save', `${t('panel.file_save')} ${f.name}`, async () => { try { await saveOut(await call('file.export', { id: f.id })) } catch (e) { sayError(e) } })], icoBtn('x', `${t('panel.file_remove')} ${f.name}`, drop))))
  }
  function filesBlock() {
    const slots = h('div', { class: 'slots' }), first = 'files'
    const drop = dropBox(t('panel.file_drop'), null, (fs) => addFiles(fs), { cls: 'drop slim', id: 'file-add' })
    let was = null
    now.slots = () => {
      const missing = pv?.missing ?? []
      if (JSON.stringify(missing) === was) return
      was = JSON.stringify(missing)
      const inside = slots.contains(document.activeElement)
      slots.replaceChildren(...missing.map((k) => dropBox(t(`label.${k}`), t('panel.file_drop'), (fs) => addFiles(fs, k), { cls: 'slot', icon: 'plus', id: `slot-${k}` })))
      const at = slots.querySelector('input') ?? drop.querySelector('input')
      for (const el of [...slots.querySelectorAll('input'), drop.querySelector('input')]) delete el.dataset.f
      at.dataset.f = first
      if (inside) at.focus({ preventScroll: true })
    }
    drop.querySelector('input').dataset.f = first
    return h('section', { class: 'block', 'data-field': 'files' }, h('header', {}, h('h2', {}, t('panel.files')), x.files.length > 0 && h('span', { class: 'hint num' }, comma(x.files.length)), gap(), btn(t('panel.shared_pick'), pickShared, 'small plain', { id: 'pick-shared' })), x.files.map(fileRow), slots, drop)
  }

  // ----- choosing what is already there -----
  function pickEvidence() {
    pickFrom({ title: t('panel.pick_evidence'), find: async (q) => (await call('evidences', { q, ...at })).items, none: t('spend.no_match'),
      row: (e) => [svg(KIND_ICON[e.kind] ?? 'paper'), h('span', { class: 'gap' }, h('b', { class: 'one' }, e.vendor), h('span', { class: 'hint num wraps' }, [e.date, e.number].filter(Boolean).join(' · '))), h('span', { class: 'r num' }, h('b', {}, comma(e.left)), h('span', { class: 'hint block-hint' }, `/ ${comma(e.amount ?? 0)}`))],
      onpick: (e) => {
        x.evidence = { ...x.evidence, issued: '', subs: [], sub_text: '', ...only(e, ['id', 'kind', 'number', 'date', 'amount']), ...Object.fromEntries(['issued', 'subs', 'sub_text'].filter((k) => e[k] != null).map((k) => [k, e[k]])) }
        x.vendor ||= e.vendor
        linked = true
        p.redraw()
        changed(0)
      } })
  }
  function pickShared() {
    pickFrom({ title: t('panel.shared_pick'), find: async (q) => (await call('files', { shared: true, ...at })).items.filter((f) => !file(f.id) && f.name.toLowerCase().includes(q.trim().toLowerCase())), none: t('panel.shared_none'),
      row: (f) => [svg('paper'), h('span', { class: 'one gap' }, f.name), pill(t(`label.${f.label || 'etc'}`)), h('span', { class: 'hint num' }, t('panel.file_links', { n: f.expenses.length }))],
      onpick: (f) => { x.files.push({ ...f, shared: true, links: f.expenses.length + 1 }); p.redraw(); changed(0) } })
  }

  // ----- saving -----
  async function save({ sent = expenseInput(x), more = false } = {}) {
    if (busy) return false
    busy = true
    clearTimeout(timer)
    paintFoot()
    let r
    try { r = await call('expense.save', { expense: sent, ...at }) } catch (e) {
      busy = false
      if (sides) { x = { ...x, ...structuredClone(sent), state: sides.state, files: sent.files.map((f) => ({ ...sides.files.find((v) => v.id === f.id), ...f })) }; sides = null; p.redraw() }
      paintFoot()
      refuse(p, e)
      return false
    }
    busy = false
    if (r.conflict) {
      const theirs = r.conflict.now
      const alike = theirs.lines.length === x.lines.length && theirs.lines.every((l, i) => l.id === x.lines[i].id)
      const was = JSON.parse(base)
      const names = { lines: budget, files: [...theirs.files, ...x.files] }
      sides = sidesOf({ base: flatExpense(was, alike), mine: flatExpense(x, alike), now: flatExpense(theirs, alike), name: (path) => (path.startsWith('lines.') && x.lines.length > 1 ? `${Number(path.split('.')[1]) + 1}. ` : '') + fieldName(path), show: (path, v) => expenseValue(path, v, names), locked: (path) => theirs.state === 'submitted' && isLocked(path), quiet: Array.from({ length: 50 }, (_, i) => `lines.${i}.auto`) })
      Object.assign(sides, { rev: theirs.rev, state: theirs.state, files: names.files })
      p.redraw()
      return false
    }
    if (r.gone) { sides = null; gone = true; p.redraw(); p.el.querySelector('.body').scrollTop = 0; return false }
    sides = null
    if (more) {
      const last = x
      draft = null
      take(null)
      Object.assign(x, { pay_method: last.pay_method })
      x.evidence.kind = last.evidence.kind
      base = JSON.stringify(expenseInput(x))
      linked = false
      p.redraw()
      p.el.querySelector('.body').scrollTop = 0
      p.focus('purpose')
      changed(0)
    } else p.close(true)
    await load()
    say(r.need ? t('panel.saved_need', { n: r.need }) : cleanText('panel.saved_clean', r), !r.need && r.unconfirmed > 0 && !more ? { ms: 8000, act: [t('check.see_rules'), () => goIn(home, 'rules')] } : {})
    return true
  }
  async function move(state) {
    const xid = x.id
    if (dirty() && !(await saveHere())) return
    if (await moveExpenses([xid], state, x.state === 'submitted' && state === 'draft')) await reread(true)
  }
  /** Saves and stays, before something that needs what is saved. */
  async function saveHere() {
    try {
      const r = await call('expense.save', { expense: expenseInput(x) })
      if (r.conflict || r.gone) return save()
      await reread(true)
      return true
    } catch (e) { refuse(p, e); return false }
  }
  async function reread(force = false) {
    if (busy || leaving || gone || !p.el.isConnected) return
    if (!x.id) {
      const lines = await budgetLines(at).catch(() => budget)
      if (sameJson(lines, budget) || !p.el.isConnected) return
      budget = lines
      p.redraw()
      return changed(0)
    }
    let g
    try { g = await call('expense', { id: x.id }) } catch (e) {
      if (!/gone/.test(e.message) || leaving || !p.el.isConnected) return
      if (!dirty()) return goneAway(p)
      gone = true
      return p.redraw()
    }
    if (!force && g.expense.rev === x.rev) return changed(0)
    if (!force && dirty()) { outside = true; return now.top?.() }
    budget = await budgetLines(at).catch(() => budget)
    take(g)
    p.redraw()
    changed(0)
  }

  // ----- the window -----
  const feet = h('div', { class: 'feet' }), sums = h('div', { class: 'sums' })
  /** The amounts stay in sight at the bottom while anything is typed. */
  function paintSums() {
    const all = grossNow()
    // Several lines: the one with the least left.
    const lefts = x.lines.map((l, i) => ({ name: itemName(budget, l.line_id), left: l.line_id ? pv?.lines[i]?.left : null })).filter((v) => v.left != null).sort((a, b) => a.left - b.left)
    const one = (name, value, cls = '') => h('span', { class: cls || null }, name, h('b', { class: 'num' }, value))
    sums.classList.toggle('whole', !!x.id)
    sums.replaceChildren(...[one(t('panel.sum'), comma(all)), one(t('f.exec'), comma(x.lines.reduce((a, l) => a + (l.auto ? l.exec || 0 : sumOf(l.funds)), 0))),
      one(lefts.length > 1 ? `${t('panel.left_now')} (${lefts[0].name})` : t('panel.left_now'), lefts.length ? comma(lefts[0].left) : '–', lefts[0]?.left < 0 ? 'over' : ''),
      x.withholding > 0 && one(t('panel.receive'), comma(all - x.withholding))].filter(Boolean))
  }
  function paintFoot() {
    const at = feet.contains(document.activeElement) ? document.activeElement.id : null
    const next = x.state === 'draft' ? 'ready' : x.state === 'ready' ? 'submitted' : null
    feet.replaceChildren(...(gone ? [gap(), btn(t('ui.close'), () => p.close(true), 'plain'), btn(t('panel.gone_new'), async () => {
      Object.assign(x, { id: null, rev: 0 })
      x.evidence.id = null
      for (const l of x.lines) l.id = null
      gone = false
      await save()
    }, 'accent', { id: 'save', disabled: busy })]
      : sides ? [btn(t('ui.back'), () => { sides = null; p.redraw() }, 'plain'), gap(), btn(t('panel.conflict_save'), () => {
        const sent = wholeExpense({ ...sides.result(), id: x.id, rev: sides.rev })
        return save({ sent })
      }, 'accent', { id: 'save', disabled: busy })]
        : [x.id && icoOrText(), x.id && !x.cancelled && next && btn(t(`panel.to_${next}`), () => move(next), 'plain', { id: `to-${next}`, disabled: busy }), gap(), !x.id || !locked() ? btn(t('panel.save_more'), () => save({ more: true }), '', { id: 'save-more', disabled: busy }) : null, btn([busy && spin(), t('ui.save')], () => save(), 'accent', { id: 'save', disabled: busy })]).filter(Boolean).flat())
    if (at) feet.querySelector(`#${CSS.escape(at)}`)?.focus({ preventScroll: true })
  }
  const icoOrText = () => [x.state === 'draft' && icoBtn('trash', t('ui.delete'), async () => { leaving = true; if (await deleteExpenses([x.id])) p.close(true); else leaving = false }, { id: 'panel-delete' }), btn(t('panel.refund'), async () => { if (!dirty() || (await saveHere())) openRefund(x, home) }, 'plain', { id: 'panel-refund', disabled: busy })].filter(Boolean)
  const bodyTab = () => {
    const top = h('div', { class: 'tops' })
    now.top = () => { const at = top.contains(document.activeElement); top.replaceChildren(...topLines().flat().filter(Boolean)); if (at) p.el.focus({ preventScroll: true }) }
    const out = [top, useBlock(), linesBlock(), evidenceBlock(), filesBlock()]
    settleLive()
    return out
  }
  const turn = (to = 'body') => { tab = to; p.redraw(); p.el.querySelector('.body').scrollTop = 0 }
  const p = openPanel({
    home,
    expense: () => (x.id ? { id: x.id, tab } : null),
    dirty: () => !gone && dirty(),
    onclose: () => { clearTimeout(timer); suggest.job.stop?.() },
    draw() {
      for (const k of Object.keys(now)) delete now[k]
      paintFoot()
      const title = x.id ? x.vendor || x.purpose || t('spend.untitled') : t('panel.new')
      const marks = x.id ? h('span', { class: 'pills' }, statePill(x.state, x.cancelled)) : []
      if (gone) return { title, marks, body: note('stop', t('panel.gone'), 'bad'), foot: feet }
      if (sides) return { title, marks, body: sidesTable(sides), foot: feet }
      const pages = x.id && tabs(tab, [['body', t('panel.tab_body'), 'tab-body'], ['review', t('panel.tab_review'), 'tab-review'], ['history', t('panel.tab_history'), 'tab-history']], turn, { role: 'tab', label: title })
      return { title, marks, tabs: pages, body: tab === 'review' ? reviewTab(reviews, home) : tab === 'history' ? historyTab(history, budget) : bodyTab(), foot: tab === 'body' ? [sums, feet] : null }
    },
  })
  const focusOn = p.focus
  p.focus = (path) => {
    const leaf = path.split('.').at(-1)
    const open = VENDOR_MORE.includes(leaf) ? 'vendor' : USE_MORE.includes(leaf) ? 'more' : null
    if (tab !== 'body' || (open && !folds[open])) { tab = 'body'; if (open) folds[open] = true; p.redraw() }
    return focusOn(path)
  }
  p.turn = turn
  p.onload = p.onoutside = () => reread()
  await preview()
  if (focus) p.focus(focus)
  else if (!x.id) p.focus('purpose')
}

// ---------- the other two tabs ----------
const reviewTab = (reviews, home) => (!reviews.length ? h('p', { class: 'blank' }, svg('fix', 22), t('panel.review_none')) : [...reviews].sort((a, b) => b.round - a.round).map((r) => h('section', { class: 'card review' },
  h('div', { class: 'head slim' }, h('b', { class: 'num' }, t('fix.round', { n: r.round })), pill(t(`review_state.${r.state}`), r.state === 'done' ? 'fine' : 'need'), r.ours && pill(t(`ours.${r.ours}`), 'brand'), gap(), h('span', { class: 'hint num' }, r.date)),
  h('p', { class: 'review-text' }, r.content), h('dl', { class: 'pairs' }, h('dt', {}, t('fix.disallowed')), h('dd', { class: 'num' }, wonText(r.disallowed)), r.action && [h('dt', {}, t('fix.action')), h('dd', {}, r.action)]),
  h('div', { class: 'head slim' }, gap(), btn(t('ui.open'), () => goIn(home, 'fix', { id: r.id }), 'small')))))
/** Newest first. Changes of the same moment stand together. */
function historyTab(history, lines) {
  if (!history.length) return h('p', { class: 'blank' }, svg('list', 22), t('panel.history_none'))
  const time = new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' })
  const value = (field, v) => {
    if (v == null || v === '') return h('span', { class: 'hint' }, t('panel.empty_value'))
    const leaf = field.split('.').at(-1)
    const group = { kind: 'evidence', state: 'state', pay_method: 'pay', vendor_type: 'vendor_type', contract_kind: 'contract_kind', label: 'label' }[leaf]
    const word = group && raw(`${group}.${v}`)
    return typeof word === 'string' ? word : leaf === 'line_id' && /^\d+$/.test(v) ? itemName(lines, Number(v)) : typeof v === 'number' || (/^-?\d{4,}$/.test(v) && !['number', 'biz_no'].includes(leaf)) ? comma(Number(v)) : String(v)
  }
  const named = (field) => { const name = fieldName(field); return name.startsWith('f.') ? field : name }
  const groups = []
  for (const x of [...history].sort((a, b) => b.at - a.at)) groups.at(-1)?.[0].at === x.at && groups.at(-1)[0].who === x.who ? groups.at(-1).push(x) : groups.push([x])
  return h('ol', { class: 'past-list' }, groups.map((g) => h('li', {}, h('p', { class: 'head slim' }, pill(t(`history.${g[0].who}`), g[0].who === 'ai' ? 'brand' : ''), h('span', { class: 'hint num' }, time.format(g[0].at))),
    g.map((x) => h('p', { class: 'past-row' }, h('b', {}, x.field ? named(x.field) : t(`history.${x.what}`)), x.field && x.what !== 'changed' && h('span', { class: 'hint' }, t(`history.${x.what}`)), (x.before !== '' || x.after !== '') && h('span', { class: 'moved-from' }, value(x.field, x.before), svg('right', 13), h('span', {}, value(x.field, x.after))))))))
}

/** Shows a picture or the words of a file. */
async function lookFile(f) {
  let r
  try { r = await call('file.look', { id: f.id }) } catch (e) { return sayError(e) }
  const p = openPanel({ draw: () => ({
    title: f.name,
    body: r.kind === 'image' ? h('img', { class: 'shown', src: `data:${r.mime};base64,${r.data}`, alt: f.name }) : r.text ? h('pre', { class: 'shown-text' }, r.text) : h('p', { class: 'blank' }, svg('paper', 22), t('panel.file_none')),
    foot: [gap(), btn([svg('save', 16), t('panel.file_save')], async () => { try { await saveOut(await call('file.export', { id: f.id })) } catch (e) { sayError(e) } })],
  }) })
  p.onoutside = () => call('file.look', { id: f.id }).catch((e) => { if (/gone/.test(e.message) && p.el.isConnected) goneAway(p) })
}

// ---------- choosing one of many ----------
/** A side window with a search field over a list. Picking one closes it. */
function pickFrom({ title, find, row, onpick, none, help = null }) {
  let q = '', items = [], turn = 0, late
  const list = h('div', { class: 'choices', id: 'pick-list' })
  async function read() {
    const mine = ++turn
    try { items = await find(q) } catch (e) { return sayError(e) }
    if (mine === turn) list.replaceChildren(...(items.length ? items.map((x) => h('button', { class: 'choice', type: 'button', onclick: async () => { await p.close(true); onpick(x) } }, row(x))) : [h('p', { class: 'hint' }, none)]))
  }
  const p = openPanel({ draw: () => ({ title, body: [help && h('p', { class: 'hint' }, help), h('label', { class: 'search full' }, svg('search', 18), h('input', { class: 'in', type: 'search', id: 'pick-q', value: q, placeholder: t('spend.search'), 'aria-label': t('spend.search'), oninput: (e) => { q = e.target.value; clearTimeout(late); late = setTimeout(read, 200) } })), list] }) })
  p.onoutside = async () => { const inside = list.contains(document.activeElement); await read(); if (inside) p.el.querySelector('#pick-q')?.focus({ preventScroll: true }) }
  p.el.querySelector('#pick-q').focus()
  read()
}
/** Lets the person find one expense. `ongot` gets a row of the list. `at`: the project of the window that asks. */
function pickExpense(ongot, at) {
  pickFrom({ title: t('fix.pick'), help: t('fix.pick_help'), none: t('spend.no_match'), onpick: ongot,
    find: async (q) => (await call('expenses', { ...structuredClone(NO_FILTER), q, sort: 'date', desc: true, page: 1, ...at })).rows,
    row: (r) => [h('span', { class: 'num hint pick-date' }, day(r.date)), h('span', { class: 'gap' }, h('b', { class: 'one' }, r.vendor || t('spend.untitled')), h('span', { class: 'hint one' }, r.purpose)), h('b', { class: 'num' }, comma(r.exec))] })
}

// ---------- refunds ----------
async function openRefundOf(id) {
  const home = S.project
  try { await openRefund((await call('expense', { id })).expense, home) } catch (e) { sayError(e) }
}
/** What goes back to the budget when `supply` and `vat` come back from a line. */
function restored(line, supply, vat, { taxed }) {
  if (!supply && !vat) return 0
  if (supply === line.left_supply && vat === line.left_vat) return line.left_exec
  return Math.min(line.left_exec, taxed ? supply : supply + vat)
}
/** `home`: the project of the expense, which a window that stayed may have of its own. */
async function openRefund(expense, home = S.project) {
  const at = { project: home.id }
  let items, lines, busy = false
  const read = async () => { [expense, items, lines] = await Promise.all([call('expense', { id: expense.id }).then((r) => r.expense), call('refunds', { expense_id: expense.id }).then((r) => r.items), budgetLines(at)]) }
  try { await read() } catch (e) { return sayError(e) }
  const blank = () => ({ id: null, line_id: (expense.lines.find((l) => l.left_supply + l.left_vat > 0) ?? expense.lines[0]).id, supply: null, vat: null, reason: '', date: S.today, fee: null, received: '' })
  let r = blank(), base = JSON.stringify(r), { rev } = expense
  const start = (v) => { r = v; base = JSON.stringify(r); rev = expense.rev; p.redraw() }
  const asTyped = (v) => ({ id: v.id, line_id: v.line_id, supply: v.supply, vat: v.vat, reason: v.reason, date: v.date, fee: v.fee || null, received: v.received })
  /** The line as it is without the refund being changed. */
  const lineOf = () => { const l = expense.lines.find((v) => v.id === r.line_id), was = items.find((v) => v.id === r.id && v.line_id === r.line_id); return { ...l, left_supply: l.left_supply + (was?.supply ?? 0), left_vat: l.left_vat + (was?.vat ?? 0), left_exec: l.left_exec + (was?.restored ?? 0) } }
  async function save() {
    if (busy) return
    busy = true
    let got
    try { got = await call('refund.save', { ...r, ...(r.id ? {} : { id: undefined }), supply: r.supply ?? 0, vat: r.vat ?? 0, fee: r.fee ?? 0, expense_id: expense.id, expense_rev: rev }); if (got.conflict || got.gone) throw new Error('error.changed') } catch (e) {
      busy = false
      if (/changed/.test(e.message)) { await read().catch(() => {}); rev = expense.rev; p.redraw() }
      return refuse(p, e)
    }
    busy = false
    p.close(true)
    await load()
    say(t('ui.saved'))
  }
  async function remove(x) {
    let got
    if (!(await run(async () => { got = await call('refund.delete', { id: x.id }); await read(); start(blank()) }))) return
    say(t('refund.deleted'), { ms: 6000, act: [t('ui.undo'), () => run(async () => { await call('refund.restore', { removed: got.removed }); if (p.el.isConnected) { await read(); start(blank()) } })] })
  }
  const p = openPanel({ home, dirty: () => JSON.stringify(r) !== base, draw: (p) => {
    const l = lineOf()
    const back = calc('')
    const math = () => { back.textContent = comma(restored(l, r.supply ?? 0, r.vat ?? 0, p.home)) }
    math()
    const name = (v) => [itemName(lines, v.line_id), v.goods].filter(Boolean).join(' · ')
    const money = (key, label, left) => field(label, moneyIn(r[key], (v) => { r[key] = v; math() }), { w: 'w2', must: key === 'supply', f: key, under: left == null ? null : t('refund.left', { n: comma(left) }) })
    const nothing = l.left_supply + l.left_vat <= 0
    return {
      title: t('refund.title'), marks: [h('span', { class: 'hint one' }, expense.vendor || expense.purpose)],
      body: [h('section', { class: 'block' }, h('div', { class: 'fields' },
        field(t('refund.line'), expense.lines.length > 1 ? select(String(r.line_id), expense.lines.map((v) => [String(v.id), name(v)]), (v) => { r.line_id = Number(v); r.supply = r.vat = null; p.redraw() }) : h('output', { class: 'calc words' }, name(l)), { w: 'w4', f: 'line_id' }),
        h('div', { class: 'field w2 bottom' }, btn(t('refund.all'), () => { r.supply = l.left_supply; r.vat = l.left_vat; p.redraw() }, '', { id: 'refund-all', disabled: nothing })),
        money('supply', t('refund.supply'), l.left_supply), money('vat', t('refund.vat'), l.left_vat), field(t('refund.restored'), back, { w: 'w2' }),
        field(t('refund.reason'), textIn(r.reason, (v) => { r.reason = v }, { maxlength: 300 }), { w: 'w6', must: true, f: 'reason' }),
        field(t('refund.date'), dateIn(r.date, (v) => { r.date = v }), { w: 'w2', must: true, f: 'date' }), field(t('refund.received'), dateIn(r.received, (v) => { r.received = v }), { w: 'w2', f: 'received' }), money('fee', t('refund.fee')),
        h('p', { class: 'hint w6' }, t('refund.received_help')))),
      h('section', { class: 'block' }, h('h2', {}, t('refund.list')), items.length ? h('div', { class: 'card' }, items.map((v) => h('div', { class: 'refund-row' + (v.id === r.id ? ' on' : '') }, h('span', { class: 'num hint' }, day(v.date)), h('span', { class: 'gap' }, h('b', { class: 'one' }, v.reason), h('span', { class: 'hint num wraps' }, [expense.lines.length > 1 && itemName(lines, expense.lines.find((q) => q.id === v.line_id)?.line_id), v.fee > 0 && `${t('refund.fee')} ${comma(v.fee)}`, v.received ? `${t('refund.received')} ${day(v.received)}` : t('check.left_refund')].filter(Boolean).join(' · '))), h('b', { class: 'num' }, comma(v.supply + v.vat)),
        btn(t('ui.edit'), () => { start(asTyped(v)); p.focus('supply') }, 'small'), icoBtn('trash', `${t('ui.delete')} ${v.reason}`, () => remove(v))))) : h('p', { class: 'hint' }, t('refund.none')))],
      foot: [r.id && btn(t('ui.cancel'), () => start(blank()), 'plain'), gap(), btn(t('refund.save'), save, 'accent', { id: 'refund-save', disabled: nothing && !r.id })],
    }
  } })
  p.focus('supply')
  p.onoutside = async () => {
    if (busy) return
    const was = items.find((v) => v.id === r.id)
    try { await read() } catch (e) { if (/gone/.test(e.message) && p.el.isConnected) goneAway(p); return }
    if (!p.el.isConnected || busy) return
    const now = items.find((v) => v.id === r.id), typed = p.dirty()
    if (r.id && !now) say(t('error.gone'), { error: true })
    if (!typed) return start(now ? asTyped(now) : blank())
    // The one being changed is not the one that was opened: saving it then says so.
    if (r.id && now && !sameJson(now, was)) return p.redraw()
    if (!now) r.id = null
    if (!expense.lines.some((l) => l.id === r.line_id)) Object.assign(r, { line_id: blank().line_id, supply: null, vat: null })
    rev = expense.rev
    p.redraw()
  }
}

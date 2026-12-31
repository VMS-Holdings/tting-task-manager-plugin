// The journal of what was approved, and the files it is exported to.
const JOURNAL = { from: '', to: '', report: '', exported: 'no', key: '', asking: '', data: null, open: undefined, picked: new Set() }

function openJournal(report) {
  Object.assign(JOURNAL, { from: '', to: '', report: report ? String(report) : '', exported: report ? 'all' : 'no', open: undefined })
  JOURNAL.picked.clear()
  open('journal')
}
function readJournal() {
  const { from, to, report, exported } = JOURNAL, key = JSON.stringify([S.rev, from, to, report, exported])
  if (JOURNAL.key === key || JOURNAL.asking === key) return
  JOURNAL.asking = key
  call('journal', { ...(from && { from }), ...(to && { to }), ...(report && { report: Number(report) }), exported }).then((data) => {
    if (JOURNAL.asking !== key) return
    Object.assign(JOURNAL, { key, data })
    if (U.tab === 'journal') draw()
  }).catch((e) => { if (JOURNAL.asking === key) { Object.assign(JOURNAL, { key, data: { rows: [] } }); sayError(e); draw() } })
}
const sideSum = (rows, side) => rows.reduce((n, r) => n + (r[side] ?? []).reduce((m, a) => m + a.amount, 0), 0)

SCREENS.journal = {
  draw(root) {
    readJournal()
    const approved = S.reports.filter((r) => r.state === 'approved')
    root.append(...[sampleBanner()].filter(Boolean))
    if (!approved.length) return root.append(blank(t('journal.empty'), t('journal.empty_hint'), btn(t('journal.to_reports'), () => { U.report = null; open('reports') }, 'fill'), btn(t('accounts.title'), openAccounts, '', { id: 'accounts' })))
    const J = JOURNAL, set = (change) => { Object.assign(J, change, { open: undefined }); draw() }
    if (J.report && !approved.some((r) => String(r.id) === J.report)) J.report = ''
    const rows = J.data?.rows ?? []
    J.picked = new Set([...J.picked].filter((id) => rows.some((r) => r.expense === id)))
    const counted = J.picked.size ? rows.filter((r) => J.picked.has(r.expense)) : rows
    const debit = sideSum(counted, 'debit'), credit = sideSum(counted, 'credit'), all = rows.length > 0 && rows.every((r) => J.picked.has(r.expense))
    root.append(h('div', { class: 'main' },
      h('div', { class: 'tools' },
        h('span', { class: 'r-span' }, h('span', { class: 'hint' }, t('col.approved_on')), dated({ id: 'journal-from', value: J.from, 'aria-label': t('report.from'), onchange: (e) => set({ from: e.target.value }) }), '~', dated({ id: 'journal-to', value: J.to, 'aria-label': t('report.to'), onchange: (e) => set({ to: e.target.value }) })),
        select(J.report, [['', t('journal.any_report')], ...approved.map((r) => [String(r.id), r.title])], (report) => set({ report }), { id: 'journal-report', class: 'r-pick-report', 'aria-label': t('col.report') }),
        segment(J.exported, [['no', t('journal.not_yet')], ['yes', t('state.exported')], ['all', t('act.all')]], (exported) => set({ exported }), t('journal.exported')),
        h('span', { class: 'r-acts r-end-acts' }, btn(t('accounts.title'), openAccounts, '', { id: 'accounts' }), btn([svg('save', 15), t('act.export')], () => openExport({ expenses: counted.map((r) => r.expense) }, 'journal'), 'fill', { id: 'export', disabled: !rows.length }))),
      !J.data ? h('div', { class: 'blank' }, spin()) : !rows.length ? blank(t(J.exported === 'no' && !J.from && !J.to && !J.report ? 'journal.all_out' : 'journal.no_match'), '', btn(t('journal.show_all'), () => set({ from: '', to: '', report: '', exported: 'all' })))
        : h('div', { class: 'table r-slips', 'data-scroll': 'journal' },
          h('div', { class: 'r-slip-head' }, h('input', { type: 'checkbox', id: 'slip-all', checked: all, 'aria-label': t('act.pick_all'), onchange: () => { J.picked = new Set(all ? [] : rows.map((r) => r.expense)); draw() } }), h('span', { class: 'r-on-day' }, t('col.date')), h('span', { class: 'gap' }, t('col.shop')), h('span', { class: 'r-ok-day' }, t('col.approved_on')), h('span', { class: 'sum' }, t('col.amount')), h('span', { class: 'r-end' })),
          rows.map((r, n) => journalSlip(r, (J.open === undefined ? n === 0 : J.open === r.expense)))),
      h('div', { class: 'totals' }, h('span', {}, t(J.picked.size ? 'journal.count_picked' : 'journal.count', { n: counted.length })), h('span', { class: 'gap' }), h('span', {}, t('journal.debit_sum'), ' ', h('b', {}, money(debit))), h('span', {}, t('journal.credit_sum'), ' ', h('b', {}, money(credit))),
        rows.length > 0 && (debit === credit ? h('span', { class: 'tag good' }, svg('check', 12), t('journal.same')) : tag(t('journal.differs'), 'bad')))))
  },
}
function journalSlip(r, on) {
  const J = JOURNAL, picked = J.picked.has(r.expense)
  const flip = () => { J.open = on ? null : r.expense; draw() }
  const missing = (r.missing ?? []).map((m) => h('button', { class: 'tag bad r-press', type: 'button', id: `missing-${m}-${r.expense}`, title: t(`journal.fix_${m}`), onclick: (e) => { e.stopPropagation(); const category = expenseOf(r.expense)?.category; m === 'code' && category ? openCategory(category) : openExpense(r.expense, [r.expense]) } }, t(`journal.missing_${m}`)))
  return h('div', { class: 'r-slip' + (picked ? ' on' : ''), 'data-entry': r.expense },
    h('div', { class: 'r-slip-line', onclick: flip },
      h('input', { type: 'checkbox', id: `slip-${r.expense}`, checked: picked, 'aria-label': t('act.pick_one', { name: r.shop }), onclick: (e) => e.stopPropagation(), onchange: () => { picked ? J.picked.delete(r.expense) : J.picked.add(r.expense); draw() } }),
      h('span', { class: 'r-on-day num', title: day(r.date) }, shortDay(r.date)),
      h('span', { class: 'shop gap' }, h('small', {}, h('span', { class: 'cut' }, r.title)), h('b', { title: r.shop }, r.shop)),
      h('span', { class: 'r-flags' }, missing, r.none && tag(t('journal.none')), r.exported_on && tag(t('journal.sent', { date: shortDay(r.exported_on) }), 'good')),
      h('span', { class: 'r-ok-day hint num' }, shortDay(r.approved_on)), h('span', { class: 'sum money' }, money(r.amount)),
      h('button', { class: 'icon r-end', type: 'button', id: `slip-open-${r.expense}`, 'aria-expanded': String(on), 'aria-label': t('journal.unfold', { name: r.shop }), onclick: (e) => { e.stopPropagation(); flip() } }, svg(on ? 'up' : 'down'))),
    on && (r.none ? h('p', { class: 'hint r-owes' }, t('journal.none_why')) : h('div', { class: 'entry' }, journalSide(r.debit, 'debit'), journalSide(r.credit, 'credit'))))
}
const journalSide = (rows, side) => h('div', { class: 'side-box' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('sheet.side')), h('th', {}, t('col.code')), h('th', {}, t('sheet.account')), h('th', { class: 'r' }, t('col.amount')))),
  h('tbody', {}, (rows ?? []).map((a) => h('tr', {}, h('td', {}, t(`sheet.${side}`)), h('td', { class: a.code ? 'num' : 'over' }, a.code || t('journal.no_code')), h('td', { class: a.name ? 'r-account' : 'r-account over' }, a.name || t('report.no_category')), h('td', { class: 'r num' }, money(a.amount)))))))

// ---------- exporting ----------
/** scope: { expenses?, reports? }. `first` is the kind that is chosen to begin with. */
function openExport(scope, first) {
  const ofForms = (unit) => S.forms.filter((f) => f.unit === unit)
  const X = { what: new Set(), format: kept('format', 'xlsx'), busy: false, missing: null }
  const start = first ?? (scope.reports ? ofForms('report')[0]?.id : ofForms('expense')[0]?.id)
  if (start) X.what.add(start)
  const expenses = [...new Set([...(scope.expenses ?? []), ...(scope.reports ?? []).flatMap((id) => reportOf(id)?.expenses ?? [])])].map(expenseOf).filter(Boolean)
  const again = expenses.filter((e) => e.exported_on).length, notYet = expenses.filter((e) => e.state !== 'approved').length
  const go = async (more = {}) => {
    if (X.busy) return
    X.busy = true
    w.draw()
    try {
      const what = [...X.what].filter((k) => typeof k === 'string' || S.forms.some((f) => f.id === k))
      const out = await call('export', { what, format: X.format, ...scope, ...more })
      if (!out.files?.length) {
        X.missing = out.missing?.length ? out.missing : null
        if (!X.missing) say(t('export.nothing'), { error: true })
        return
      }
      for (const f of out.files) await saveFile(f.file, f.name)
      await call('export.done', { token: out.token })
      w.close()
      JOURNAL.picked.clear()
      await load()
      say([t('said.saved_file', { name: out.files.map((f) => f.name).join(', ') }), out.again > 0 && t('export.again', { n: out.again })].filter(Boolean).join(' '), { ms: 8000 })
    } catch (e) { sayError(e) } finally { X.busy = false; if (windows.includes(w)) w.draw() }
  }
  const fix = () => {
    const e = expenseOf(X.missing[0])
    w.close()
    e?.category ? openCategory(e.category) : openExpense(X.missing[0], X.missing)
  }
  const w = openWindow({ id: 'window-export', width: 520, draw: () => {
    if (X.missing) return {
      title: t('export.missing_title', { n: X.missing.length }),
      body: h('div', { class: 'r-stack' }, h('p', {}, t('export.missing_body')), h('ul', { class: 'r-stops' }, X.missing.slice(0, 8).map((id) => expenseOf(id)).filter(Boolean).map((e) => h('li', {}, h('div', { class: 'r-why-not' }, h('b', { class: 'cut' }, e.shop), h('span', { class: 'hint' }, e.category_name || t('report.no_category')), h('span', { class: 'gap' }), h('span', { class: 'money' }, money(e.base))))))),
      foot: [btn(t('export.fix'), fix, '', { id: 'export-fix' }), h('span', { class: 'gap' }), btn(t('export.keep'), () => go({ keep_missing: true }), '', { id: 'export-keep', disabled: X.busy }), btn(t('export.leave'), () => go({ leave_missing: true }), 'fill', { id: 'export-leave', disabled: X.busy })],
    }
    const kind = (key, label, hint) => h('li', {}, h('label', {}, h('input', { type: 'checkbox', id: `what-${key}`, checked: X.what.has(key), onchange: () => { X.what.has(key) ? X.what.delete(key) : X.what.add(key); w.draw() } }), h('span', { class: 'cut' }, label), hint && h('span', { class: 'hint cut' }, hint)))
    const group = (title, items) => items.length > 0 && [h('h3', { class: 'r-group' }, title), h('ul', { class: 'r-choose' }, items)]
    return {
      title: t('act.export'), side: link(t('form.title'), openForms, { id: 'forms', style: 'margin-left:auto' }),
      body: h('div', { class: 'r-stack' },
        h('p', {}, scope.reports ? t('export.scope_reports', { n: scope.reports.length }) : t('export.scope_expenses', { n: expenses.length })),
        group(t('export.for_books'), [kind('journal', t('export.journal'), t('export.journal_hint')), kind('purchase', t('sheet.purchase'), t('export.purchase_hint'))]),
        notYet > 0 && (X.what.has('journal') || X.what.has('purchase')) && h('p', { class: 'hint' }, t('export.only_approved', { n: notYet })),
        group(t('form.unit_expense'), ofForms('expense').map((f) => kind(f.id, f.name, formColumnNames(f.columns)))), group(t('form.unit_report'), ofForms('report').map((f) => kind(f.id, f.name, formColumnNames(f.columns)))),
        h('div', { class: 'r-row-line' }, h('span', {}, t('export.format')), segment(X.format, [['xlsx', t('export.xlsx')], ['csv', 'CSV']], (v) => { X.format = v; keep('format', v); w.draw() }, t('export.format'))),
        again > 0 && h('p', { class: 'r-note-line' }, t('export.again', { n: again }))),
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.close()), btn(X.busy ? [spin(), t('export.making')] : [svg('save', 15), t('export.save')], () => go(), 'fill', { id: 'export-save', disabled: X.busy || !X.what.size })],
    }
  } })
  w.saved = () => w.draw()
}
const formColumnNames = (columns) => columns.map((c) => t(`col.${c}`)).join(', ')

// ---------- the accounts ----------
function openAccounts() {
  const keys = ['personal_corp', 'corp', 'personal_card', 'other_card', 'cash', 'vat']
  const was = structuredClone(S.settings.accounts), now = structuredClone(was), before = JSON.stringify(now)
  const cell = (k, part, label) => h('input', { id: `account-${k}-${part}`, 'data-first': k === keys[0] && part === 'code', value: now[k]?.[part] ?? '', maxlength: part === 'code' ? 20 : 40, 'aria-label': `${label} ${t(part === 'code' ? 'col.code' : 'sheet.account')}`, oninput: (e) => { now[k] = { ...now[k], [part]: e.target.value } } })
  const line = (k) => { const label = t(k === 'vat' ? 'accounts.vat' : `method.${k}`); return h('div', { class: 'r-account-line' }, h('span', {}, k !== 'vat' && methodArt(k), label), cell(k, 'code', label), cell(k, 'name', label)) }
  const w = openWindow({ id: 'window-accounts', width: 560, leave: async () => JSON.stringify(now) === before || confirmAsk(t('form.leave_ask'), t('form.leave_body'), t('form.leave')), draw: () => ({
    title: t('accounts.title'),
    body: h('div', { class: 'r-stack' }, h('p', { class: 'hint' }, t('accounts.hint')), h('div', { class: 'r-account-line top' }, h('span', {}, t('accounts.credit')), h('span', {}, t('col.code')), h('span', {}, t('sheet.account'))), keys.slice(0, 5).map(line), h('div', { class: 'r-account-line top' }, h('span', {}, t('accounts.debit')), h('span', {}, t('col.code')), h('span', {}, t('sheet.account'))), line('vat')),
    foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.ask()), btn(t('act.save'), async () => {
      const mine = Object.fromEntries(keys.map((k) => [k, { code: (now[k]?.code ?? '').trim(), name: (now[k]?.name ?? '').trim() }]))
      const accounts = await overChanges(was, S.settings.accounts, mine, Object.fromEntries(keys.map((k) => [k, t(k === 'vat' ? 'accounts.vat' : `method.${k}`)])), (k, v) => `${v.code} ${v.name}`.trim())
      if (!accounts) return
      if (accounts === 'now') return w.close()
      if (await run(async () => { await call('settings.save', { accounts }); return true })) { w.close(); say(t('said.saved')) }
    }, 'fill', { id: 'accounts-save' })],
  }) })
}

// ---------- the forms ----------
const FORM_COLUMNS = {
  expense: ['date', 'shop', 'category', 'code', 'memo', 'amount', 'supply', 'vat', 'tax_kind', 'refund_amount', 'method', 'card_name', 'last4', 'approval_no', 'attendees', 'report', 'submitter', 'submitted_on', 'state', 'approved_on', 'biz_no', 'currency', 'original_amount'],
  report: ['title', 'state', 'submitter', 'approver', 'submitted_on', 'approved_on', 'count', 'total', 'refund', 'over', 'from', 'to', 'exported_on'],
}
/** Moves an item of a list by dragging its handle; `moved(from, to)` is told where it was let go. */
function formHandle(label, moved) {
  const grip = h('span', { class: 'r-grip', title: label, 'aria-hidden': 'true' }, svg('grip', 14))
  grip.addEventListener('pointerdown', (e) => {
    const item = grip.closest('li'), list = item.parentElement, from = [...list.children].indexOf(item)
    e.preventDefault()
    item.classList.add('r-dragged')
    const move = (ev) => {
      const over = [...list.children].find((x) => { const b = x.getBoundingClientRect(); return x !== item && ev.clientY > b.top && ev.clientY < b.bottom })
      if (!over) return
      const b = over.getBoundingClientRect(), after = ev.clientY > b.top + b.height / 2
      over[after ? 'after' : 'before'](item)
    }
    const drop = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', drop); removeEventListener('pointercancel', drop); item.classList.remove('r-dragged'); moved(from, [...list.children].indexOf(item)) }
    addEventListener('pointermove', move)
    addEventListener('pointerup', drop)
    addEventListener('pointercancel', drop)
  })
  return grip
}
function openForms() {
  const F = {}
  const pick = (f) => Object.assign(F, { id: f.id, unit: f.unit, name: f.name, columns: [...f.columns], first: f.first, wrong: '', was: f })
  const fresh = (unit) => Object.assign(F, { id: null, unit, name: '', columns: FORM_COLUMNS[unit].slice(0, 4), first: false, wrong: '', was: null })
  const dirty = () => (F.was ? F.was.name !== F.name || F.was.columns.join() !== F.columns.join() : F.name !== '')
  const mayLeave = async () => !dirty() || confirmAsk(t('form.leave_ask'), t('form.leave_body'), t('form.leave'))
  const turn = async (to) => { if (await mayLeave()) { to(); w.draw() } }
  const shift = (from, to) => { if (to < 0 || to >= F.columns.length) return; F.columns.splice(to, 0, ...F.columns.splice(from, 1)); w.draw() }
  pick(S.forms[0] ?? { id: null, unit: 'expense', name: '', columns: ['date', 'shop', 'amount'] })
  const save = async () => {
    F.wrong = !F.name.trim() ? t('error.need_name') : !F.columns.length ? t('error.form_empty') : ''
    if (!F.wrong) {
      try {
        const set = await overChanges(F.was, S.forms.find((f) => f.id === F.id), { name: F.name.trim(), columns: F.columns }, { name: t('form.name'), columns: t('form.chosen') }, (k, v) => (k === 'columns' ? formColumnNames(v) : v))
        if (!set) return
        if (set === 'now') { pick(S.forms.find((f) => f.id === F.id)); return w.draw() }
        const { id } = await call('form.save', { ...(F.id && { id: F.id }), unit: F.unit, ...set })
        F.id = id ?? F.id
        await load()
        pick(S.forms.find((f) => f.id === F.id))
        say(t('said.saved'))
      } catch (e) { F.wrong = errorText(e) }
    }
    w.draw()
    if (F.wrong) byId('form-name').focus()
  }
  const remove = async () => {
    if (!(await confirmAsk(t('form.delete_ask', { name: F.name }), t('form.delete_body'), t('act.delete'), true))) return
    try { await call('form.delete', { id: F.id }) } catch (e) { return sayError(e) }
    pick(S.forms.find((f) => f.unit === F.unit && f.id !== F.id) ?? S.forms[0])
    await load()
  }
  const w = openWindow({ id: 'window-forms', width: 760, leave: mayLeave, draw: () => {
    const group = (unit) => { const of = S.forms.filter((f) => f.unit === unit); return [h('h3', { class: 'r-group' }, t(`form.unit_${unit}`), h('span', { class: 'hint num' }, `${of.length} / 20`)), of.map((f) => h('button', { class: 'r-form-pick', type: 'button', id: `form-${f.id}`, 'aria-pressed': String(f.id === F.id), onclick: () => turn(() => pick(f)) }, h('span', { class: 'cut' }, f.name))), h('button', { class: 'r-form-pick r-new', type: 'button', id: `form-new-${unit}`, 'aria-pressed': String(!F.id && F.unit === unit), disabled: of.length >= 20, onclick: () => turn(() => fresh(unit)) }, svg('plus', 13), t('form.new'))] }
    const left = FORM_COLUMNS[F.unit].filter((c) => !F.columns.includes(c))
    return {
      title: t('form.title'),
      body: h('div', { class: 'r-forms' }, h('nav', { 'aria-label': t('form.title') }, group('expense'), group('report')),
        h('div', { class: 'r-stack' },
          h('label', { class: 'up' }, h('span', { class: 'need' }, t('form.name')), h('input', { id: 'form-name', 'data-first': true, value: F.name, maxlength: 30, 'aria-invalid': F.wrong ? 'true' : null, oninput: (e) => { F.name = e.target.value } })),
          F.wrong && h('p', { class: 'wrong', role: 'alert' }, F.wrong),
          h('div', { class: 'r-pair' },
            h('section', {}, h('h3', { class: 'r-group' }, t('form.can')), h('ul', { class: 'r-columns' }, left.map((c) => h('li', {}, h('button', { type: 'button', id: `column-${c}`, onclick: () => { F.columns.push(c); w.draw(); byId(`up-${c}`)?.focus() } }, h('span', { class: 'cut' }, t(`col.${c}`)), svg('plus', 13)))), !left.length && h('li', { class: 'hint' }, t('form.all_in')))),
            h('section', {}, h('h3', { class: 'r-group' }, t('form.chosen'), h('span', { class: 'hint num' }, comma(F.columns.length))), h('ol', { class: 'r-columns' }, F.columns.map((c, n) => h('li', { 'data-column': c }, formHandle(t('form.drag'), shift), h('span', { class: 'cut' }, t(`col.${c}`)), h('span', { class: 'gap' }),
              icoBtn('up', `${t(`col.${c}`)} ${t('act.up')}`, () => { shift(n, n - 1); byId(n - 1 > 0 ? `up-${c}` : `down-${c}`)?.focus() }, { id: `up-${c}`, disabled: n === 0 }), icoBtn('down', `${t(`col.${c}`)} ${t('act.down')}`, () => { shift(n, n + 1); byId(n + 2 < F.columns.length ? `down-${c}` : `up-${c}`)?.focus() }, { id: `down-${c}`, disabled: n === F.columns.length - 1 }),
              icoBtn('x', `${t(`col.${c}`)} ${t('act.delete')}`, () => { F.columns.splice(n, 1); w.draw(); byId(`column-${c}`)?.focus() }, { id: `out-${c}` })))))))),
      foot: [F.id && btn(t('act.delete'), remove, 'red', { id: 'form-delete', disabled: F.first, title: F.first ? t('error.form_first') : null }), h('span', { class: 'gap' }), btn(t('act.close'), () => w.ask()), btn(t('act.save'), save, 'fill', { id: 'form-save' })],
    }
  } })
  // After the shared code has put back what was typed: a name nobody is changing follows what is saved.
  w.saved = () => queueMicrotask(() => {
    if (!windows.includes(w)) return
    const now = S.forms.find((f) => f.id === F.id)
    if (F.was && now && !dirty()) pick(now)
    w.draw()
  })
}

// The first page: what the rules found, what the model thinks is worth a look, what is left before closing, and the monthly checklist.
const CHECK_RULES = {
  dup: ['same_evidence', 'same_day'], missing: ['none', 'unclear', 'number', 'docs', 'quotes'], period: ['period', 'carry'], budget: ['no_item', 'over', 'before_change', 'needs_approval'],
  money: ['vat', 'gap', 'overused', 'refund', 'withholding'], vendor: ['holder', 'sector'],
}
/** `open`: groups the person opened or closed. `notes`: the notes being written, by finding. `list`: the checklist being filled in. */
const CK = { open: {}, notes: {}, look: {}, tried: false, month: '', list: null }
const redrawCheck = () => U.page === 'check' && drawPage()

// ---------- one finding ----------
function fixFinding(f) {
  const last = f.expenses.at(-1)
  if (!last) return go('budget', { tab: 'changes', change_id: f.change_id })
  if (f.rule === 'refund') return openRefundOf(last.id)
  openExpense(last.id, { focus: f.field })
}
const expenseMeta = (e) => [e.vendor, e.date, e.purpose].filter(Boolean).join(' · ')
/** The expenses of a double side by side, the same fields marked. */
function twins(f) {
  const cells = [['vendor', t('col.vendor')], ['date', t('col.date')], f.expenses.some((e) => e.number) && ['number', t('col.number')], ['exec', t('col.exec')], ['purpose', t('col.purpose')]].filter(Boolean)
  return h('div', { class: 'more twins' }, f.expenses.map((e) => h('button', { class: 'twin', type: 'button', 'data-id': `twin:${f.key}:${e.id}`, onclick: () => openExpense(e.id, { focus: f.field }) }, cells.map(([k, name]) => {
    const same = f.same.includes(k)
    return [h('span', { class: 'twin-name' }, name), h('span', { class: 'twin-value' }, h('span', { class: (same ? 'same' : '') + (k === 'vendor' || k === 'purpose' ? ' one' : ' num'), title: same ? t('check.same') : null }, k === 'exec' ? comma(e.exec) : e[k] || t('panel.empty_value')))]
  }))))
}
/** One line of the results. `onfix` replaces what `고치기` does. */
function findingLine(f, { onfix = fixFinding, side = true } = {}) {
  const acted = f.state === 'acted'
  const pair = side && f.group === 'dup' && f.expenses.length > 1
  const tone = f.tone === 'need' ? '' : f.tone
  const under = h('div', { class: 'more under-line' })
  const writing = () => f.key in CK.notes
  function drawNote(focus = false) {
    ok.setAttribute('aria-expanded', String(writing()))
    if (!writing()) return under.replaceChildren(...[acted && f.note && h('p', { class: 'acted-note' }, svg('tick', 14, 2.2), h('span', {}, f.note), h('span', { class: 'hint num' }, f.acted_on))].filter(Boolean))
    const keep = btn(t('check.note_save'), async () => {
      const text = CK.notes[f.key].trim()
      const done = await run(async () => { await call('finding.act', { key: f.key, note: text, confirm: true }); delete CK.notes[f.key] })
      if (done) say(`${t(`rule.${f.rule}.name`)} · ${t('check.acted')}`, { act: [t('ui.undo'), () => run(() => call('finding.reopen', { key: f.key }))], ms: 6000 })
    }, 'small accent', { disabled: !CK.notes[f.key].trim() })
    const box = areaIn(CK.notes[f.key], (v) => { CK.notes[f.key] = v; keep.disabled = !v.trim() }, { rows: 2, maxlength: 500, placeholder: t('check.note_placeholder'), 'aria-label': t('check.note'), 'data-f': `note.${f.key}` })
    under.replaceChildren(h('div', { class: 'note-box' }, box, h('div', { class: 'head slim' }, gap(), btn(t('ui.cancel'), () => { delete CK.notes[f.key]; drawNote(); ok.focus() }, 'small plain'), keep)))
    if (focus) box.focus()
  }
  const ok = acted
    ? btn(t('check.reopen'), () => run(() => call('finding.reopen', { key: f.key })), 'small plain', { 'data-id': `ok:${f.key}` })
    : btn(t('check.ok'), () => { if (writing()) delete CK.notes[f.key]; else CK.notes[f.key] = f.note || ''; drawNote(true) }, 'small plain confirm', { 'data-id': `ok:${f.key}` })
  const row = h('div', { class: 'finding' + (acted ? ' acted' : ''), 'data-rule': f.rule },
    h('span', { class: 'sign ' + tone }, svg(acted ? 'ok' : TONE_ICON[f.tone] ?? 'warn')),
    h('div', { class: 'why' }, h('p', {}, h('b', {}, t(`rule.${f.rule}.name`)), f.text), !pair && f.expenses.length > 0 && h('p', { class: 'meta num wraps' }, expenseMeta(f.expenses.at(-1)), f.expenses.length > 1 && ` +${f.expenses.length - 1}`)),
    h('span', { class: 'money num' }, f.amount ? comma(f.amount) : ''),
    h('span', { class: 'acts' }, !acted && btn(t('check.fix'), () => onfix(f), 'small fix', { 'data-id': `fix:${f.key}` }), ok),
    pair && twins(f), under)
  drawNote()
  return row
}

// ---------- the results ----------
/** A group that opens and closes. The person's choice stays while the plugin is open. */
function groupBox(key, icon, title, n, rows, { open = n > 0, tone = 'need', hint = '' } = {}) {
  const now = CK.open[key] ?? open
  const head = h('button', { class: 'group-head', type: 'button', id: `head-${key}`, 'aria-expanded': String(now), disabled: !rows.length, onclick: () => {
    CK.open[key] = box.classList.toggle('shut') === false
    head.setAttribute('aria-expanded', String(CK.open[key]))
  } }, h('span', { class: 'turn' }, svg('down', 14)), svg(icon), h('h2', {}, title), n != null && h('span', { class: 'pill num ' + (n ? tone : '') }, bump(`group.${key}`, n)), hint && h('span', { class: 'hint one' }, hint))
  const box = h('section', { class: 'card group' + (now && rows.length ? '' : ' shut'), id: `group-${key}` }, head, h('div', { class: 'rows' }, h('div', {}, rows)))
  return box
}
function lookBox(d) {
  const { by, items } = d.looks
  if (CK.look.busy) return h('section', { class: 'card pad' }, busyLine(t('check.look_busy', { n: d.expenses }), CK.look))
  if (CK.tried && by === 'none') return note('stop', t('check.look_off'), 'bad', btn(t('ui.retry'), startLook, 'small'))
  if (!by || by === 'none') return null
  if (!items.length) return note('spark', t('check.look_none'), 'calm')
  const mark = (x, state) => run(() => call('ai.look_mark', { expense_id: x.expense.id, state }))
  return groupBox('look', 'spark', t('check.look_title'), items.filter((x) => x.state !== 'fine').length, items.map((x) => h('div', { class: 'finding' + (x.state === 'fine' ? ' acted' : '') },
    h('span', { class: 'sign ai' }, svg(x.state === 'fine' ? 'ok' : 'spark')),
    h('div', { class: 'why' }, h('p', {}, h('button', { class: 'link strong', type: 'button', 'data-id': `look:${x.expense.id}`, onclick: () => openExpense(x.expense.id) }, x.expense.vendor || x.expense.purpose), ' ', x.reason), h('p', { class: 'meta num wraps' }, expenseMeta(x.expense))),
    h('span', { class: 'money num' }, comma(x.expense.exec)),
    h('span', { class: 'acts' }, x.state === 'open' ? [btn(t('check.look_up'), () => mark(x, 'raised'), 'small'), btn(t('check.look_fine'), () => mark(x, 'fine'), 'small plain')]
      : [pill(t(x.state === 'raised' ? 'check.look_raised' : 'check.look_fine'), x.state === 'raised' ? 'need' : 'fine'), btn(t('check.look_undo'), () => mark(x, 'open'), 'small plain')]))), { open: true, tone: 'brand', hint: t('check.look_body') })
}
/** The waiting line and what came back are under the groups, out of sight from the button. */
const seeLook = () => byId('look-box')?.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth', block: 'center' })
async function startLook() {
  CK.tried = false
  const asked = think(CK.look, redrawCheck, 'ai.look', {})
  setTimeout(seeLook, 80)
  const r = await asked
  if (!r) return
  CK.tried = true
  await load()
  if (!openPanels.length) setTimeout(seeLook, 80)
}
function leftBox(left) {
  const all = ['draft', 'ready', 'unpaid', 'need', 'review', 'refund']
  return h('section', { class: 'block', id: 'left' }, h('h2', {}, t('check.left')), all.every((k) => !left[k])
    ? note('ok', t('check.left_none'), 'good')
    : h('div', { class: 'card left6' }, all.map((k) => h('button', { type: 'button', class: left[k] ? null : 'zero', disabled: !left[k], 'data-id': `left:${k}`, onclick: () => (k === 'review' ? go('fix') : go('spend', { left: k })) }, h('b', {}, bump(`left.${k}`, left[k])), t(`check.left_${k}`)))))
}
async function foundPage() {
  const d = await call('check')
  const { counts } = d
  const before = counts.unconfirmed > 0 && note('warn', t('check.unconfirmed_line', { rules: counts.rules, n: counts.unconfirmed }), '', btn(t('check.see_rules'), () => go('rules'), 'small'))
  if (!d.expenses) return [before, empty(t('check.no_expenses'), t('check.no_expenses_body'), btn([svg('plus', 16), t('spend.add')], () => openExpense(null), 'accent', { id: 'add' })), h('p', { class: 'foot' }, t('foot'))]
  const show = (g) => { CK.open[g] = true; const box = byId(`group-${g}`); box.classList.remove('shut'); byId(`head-${g}`).setAttribute('aria-expanded', 'true'); box.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth', block: 'start' }) }
  const big = (key, label, cls = '') => h('div', { class: 'big ' + cls }, h('b', {}, bump(`big.${key}`, counts[key])), h('span', {}, label))
  const sum = h('section', { class: 'card sum' }, big('need', t('check.need'), counts.need ? 'need' : counts.unconfirmed ? '' : 'clean'), big('acted', t('check.acted')), big('unconfirmed', t('check.unconfirmed')),
    h('div', { class: 'where' }, d.groups.map(({ group, findings }) => h('button', { type: 'button', disabled: !findings.length, id: `where-${group}`, onclick: () => show(group) },
      findings.length ? h('span', { class: 'bar' }, [...findings].sort((a, b) => (b.tone === 'bad') - (a.tone === 'bad')).slice(0, 8).map((f) => h('i', { class: f.tone === 'need' ? null : f.tone }))) : h('span', { class: 'none' }),
      h('span', {}, t(`group.${group}`), ' ', h('b', { class: 'num' }, comma(findings.length)))))))
  const clean = !counts.need && h('section', { class: 'card empty' + (counts.unconfirmed ? '' : ' clean') }, svg(counts.unconfirmed ? 'list' : 'ok', 34, 1.5), h('b', {}, cleanText('check.clean')), h('p', {}, t('check.clean_body')))
  // The same two expenses are drawn side by side once, however many rules they break.
  const drawnPairs = new Set()
  const once = (f) => { const k = f.expenses.map((e) => e.id).sort().join(); return !drawnPairs.has(k) && !!drawnPairs.add(k) }
  return [before, sum, clean || d.groups.map(({ group, findings }) => groupBox(group, group, t(`group.${group}`), findings.length, findings.map((f) => findingLine(f, { side: once(f) })))),
    h('div', { id: 'look-box' }, lookBox(d)), d.acted.length > 0 && groupBox('acted', 'ok', t('check.acted_title'), d.acted.length, d.acted.map((f) => findingLine(f)), { open: false, tone: 'fine' }), leftBox(d.left), h('p', { class: 'foot' }, t('foot'))]
}

// ---------- the monthly checklist ----------
const listDirty = () => !!CK.list?.dirty
async function saveChecklist() {
  const { month, date, rows } = CK.list
  return run(async () => { await call('checklist.save', { month, date, rows: rows.map(({ item, result, action }) => ({ item, result, action })) }); CK.list = null })
}
async function listPage() {
  const d = listDirty() ? CK.list.data : await call('checklist', CK.month ? { month: CK.month } : {})
  if (!d.months.length) return [empty(t('check.month_none'), null, btn([svg('plus', 16), t('spend.add')], () => openExpense(null), 'accent', { id: 'add' }))]
  const L = listDirty() ? CK.list : (CK.list = { data: d, month: d.month, date: d.date || S.today, rows: structuredClone(d.rows), dirty: false })
  const touch = () => { L.dirty = true; keep.disabled = false }
  const keep = btn(t('ui.save'), async () => { if (await saveChecklist()) say(t('ui.saved')) }, 'accent', { id: 'list-save', disabled: !L.dirty })
  const month = select(L.month, d.months.map((m) => [m, m.replace('-', '.')]), async (v) => {
    if (listDirty() && !(await confirmAsk(t('ui.discard_title'), t('ui.discard_body'), t('ui.discard'), true))) { month.value = L.month; return }
    CK.list = null
    CK.month = v
    drawPage()
  }, { id: 'list-month' })
  const line = (r) => {
    const name = t(`checklist.${r.item}`)
    const marks = [['fine', 'ok', t('result.fine')], ['need', 'warn', t('result.need')]].map(([v, icon, text]) => h('button', { type: 'button', class: v, 'aria-pressed': String(r.result === v), 'data-f': `${r.item}.${v}`, onclick: () => {
      r.result = r.result === v ? '' : v
      marks.forEach((b, i) => b.setAttribute('aria-pressed', String(r.result === ['fine', 'need'][i])))
      touch()
    } }, svg(icon, 14, 2), text))
    return h('tr', {}, h('td', { class: 'ck-name' }, h('div', {}, h('span', { class: 'num hint' }, r.item.slice(1)), h('span', {}, name))),
      h('td', { class: 'ck-auto' }, r.auto == null ? '' : r.auto ? h('button', { class: 'pill need go', type: 'button', 'data-id': `auto:${r.item}`, title: t('check.auto_n', { n: r.auto }), onclick: () => openDrill(name, { ids: r.expenses }) }, svg('warn', 13, 2), t('ui.count', { n: r.auto })) : h('span', { class: 'hint', title: t('check.auto_none') }, t('ui.count', { n: 0 }))),
      h('td', { class: 'ck-result' }, h('div', { class: 'two', role: 'group', 'aria-label': `${name} · ${t('checklist.result')}` }, marks)),
      h('td', { class: 'ck-action' }, textIn(r.action, (v) => { r.action = v; touch() }, { 'aria-label': `${name} · ${t('check.action')}`, placeholder: t('check.action'), 'data-f': `${r.item}.action`, maxlength: 500 })))
  }
  const table = (rows) => h('section', { class: 'card' }, h('table', { class: 'table ck' }, h('thead', {}, h('tr', {}, h('th', {}, t('checklist.item')), h('th', {}, t('checklist.auto')), h('th', {}, t('checklist.result')), h('th', {}, t('checklist.action')))), h('tbody', {}, rows.map(line))))
  return [
    h('div', { class: 'head bar-fields' }, h('div', { class: 'inline' }, h('label', { for: 'list-month' }, t('check.month')), month), h('div', { class: 'inline' }, h('label', { for: 'list-date' }, t('check.date')), dateIn(L.date, (v) => { L.date = v; touch() }, { id: 'list-date' })), gap(),
      btn([svg('save', 16), t('report.export')], async () => { if (listDirty() && !(await saveChecklist())) return; try { await saveOut(await call('export', { kind: 'checklist', month: L.month })) } catch (e) { sayError(e) } }, '', { id: 'list-export' }), keep),
    table(L.rows.filter((r) => r.item[0] === 'i')), h('h2', {}, t('check.by_hand')), table(L.rows.filter((r) => r.item[0] === 'd')), h('p', { class: 'foot' }, t('foot'))]
}

PAGES.check = {
  async draw() {
    const tab = (U.tab.check ??= 'found')
    const inside = await (tab === 'found' ? foundPage() : listPage())
    return [pageHead(t('check.title'), tabs(tab, [['found', t('check.found'), 'tab-found'], ['list', t('check.list'), 'tab-list']], (v) => { U.tab.check = v; drawPage(true) }, { role: 'tab', label: t('check.title') }), gap(),
      tab === 'found' && S.project.expenses > 0 && btn([svg('spark', 16), t('check.look')], startLook, '', { id: 'look', disabled: !!CK.look.busy })), inside]
  },
}

// The standards the checks use: which are on, their values, and the sentence of the guideline they come from.
const rulesNew = (project = null) => ({ project, items: null, draft: {}, docs: null, words: null, limits: {}, months: null, open: new Set(), loose: new Set(), basis: {}, revs: {} })
const Rules = rulesNew()
/** What is not saved yet belongs to its project, and waits while another one is open. */
const rulesKept = new Map()
const rulesIn = (id) => (Rules.project === id ? Rules : rulesKept.get(id) ?? rulesNew(id))
function rulesOf(id) {
  if (Rules.project === id) return
  rulesKept.set(Rules.project, { ...Rules })
  Object.assign(Rules, rulesIn(id))
}
const GROUPS = ['dup', 'missing', 'period', 'budget', 'money', 'vendor']
const LIMITS = [['goods_service', 'limit_goods'], ['build_general', 'limit_general'], ['build_special', 'limit_special'], ['build_other', 'limit_other']]
const RULE_VALUES = { number: [['digits', 40]], quotes: [['from', 0], ['count', 20]], carry: [['months', 12]], needs_approval: [['percent', 100]] }

/** A needed paper may name a standard item that this budget does not have. */
const itemNames = (std, items) => new Map([...std.flatMap((c) => [c, ...c.items]).map((i) => [i.code, i.name]), ...items.map((i) => [i.key, i.name])])

PAGES.rules = {
  async draw() {
    const { id } = S.project
    const [r, std] = await Promise.all([call('rules', here()), budgetStd()])
    // Another project was opened meanwhile, and this is not drawn.
    if (S.project?.id !== id) return []
    rulesOf(id)
    Rules.items = r.items
    for (const [key, rule, same] of [['docs', 'docs', (v) => sameJson(Rules.docs, v.rows)], ['words', 'sector', (v) => sameJson(wordsOf(Rules.words), v.words)]]) {
      const now = r.items.find((x) => x.rule === rule)
      // Saved by a tool in the very same words: nothing is left to save.
      if (Rules[key] != null && now.rev !== Rules.revs[key] && same(now.value)) Rules[key] = null
      if (Rules[key] == null) Rules.revs[key] = now.rev
    }
    Rules.names = itemNames(std, r.docs_items)
    return [
      pageHead(t('rules.title'), gap(), btn(t('rules.confirm_all'), () => confirmAllRules(), '', { id: 'rules-all', disabled: !r.unconfirmed }), btn([svg('spark', 16), t('rules.read')], () => openRulesRead(), 'accent', { id: 'rules-read' })),
      r.unconfirmed > 0 && note('warn', t('check.unconfirmed_line', { rules: r.items.length, n: r.unconfirmed })),
      GROUPS.map((g) => ruleGroup(g, r.items.filter((x) => x.group === g))),
      ruleDocs(r.items.find((x) => x.rule === 'docs'), r.docs_items), ruleWords(r.items.find((x) => x.rule === 'sector')), ruleLimits(), ruleEtc(),
    ]
  },
}
function ruleGroup(group, items) {
  const left = items.filter((r) => r.on && !r.confirmed).length
  return items.length > 0 && h('section', { class: 'card group' }, h('header', {}, svg(group), h('h2', {}, t(`group.${group}`)), gap(), left > 0 && pill(`${t('result.before')} ${comma(left)}`, 'need')), items.map(ruleRow))
}
/** Saves a value of a rule. A new value takes the confirmation away, which the row then says. `value` is put over what is saved at that moment. */
function ruleSave(r, { value, ...args }) {
  const at = here(), { loose } = Rules
  return saveSoon(() => run(async () => {
    const now = value && (await call('rules', at)).items.find((x) => x.rule === r.rule)
    await call('rule.save', { rule: r.rule, ...args, ...(value && { value: { ...now.value, ...value } }), ...at })
    if (value && r.confirmed) loose.add(r.rule)
  }))
}
function ruleConfirm(r) {
  const at = here(), { loose } = Rules
  saveSoon(() => run(async () => { await call('rule.confirm', { rules: [r.rule], ...at }); loose.delete(r.rule) }))
}
/** Saves the whole list of papers or words, unless it was changed elsewhere since the person began: they are told, and the next press saves theirs. */
function ruleWhole(r, key, value) {
  const at = here(), mine = Rules[key], { revs, loose } = Rules
  saveSoon(() => run(async () => {
    const got = await call('rule.save', { rule: r.rule, value, rev: revs[key], ...at })
    if (got.conflict) { revs[key] = got.conflict.now.rev; throw new Error('error.changed') }
    if (r.confirmed) loose.add(r.rule)
    const kept = rulesIn(at.project)
    if (kept[key] === mine) kept[key] = null
  }))
}
function ruleRow(r) {
  const open = Rules.open.has(r.rule)
  const flip = () => { open ? Rules.open.delete(r.rule) : Rules.open.add(r.rule); drawPage() }
  const jump = (id) => () => { byId(id)?.scrollIntoView({ block: 'start', behavior: 'smooth' }); byId(id)?.querySelector('select, textarea, button')?.focus({ preventScroll: true }) }
  const input = ([k, max]) => {
    const key = `${r.rule}.${k}`
    const now = Rules.draft[key] ?? r.value[k]
    const keep = () => {
      const n = Rules.draft[key]
      delete Rules.draft[key]
      if (n === undefined) return
      if (n === null || n === r.value[k]) return drawPage()
      ruleSave(r, { value: { [k]: n } })
    }
    return field(t(`rules.value_${k}`), k === 'from' ? moneyIn(now, (n) => { Rules.draft[key] = n }, { ...leaving(keep), disabled: !r.on })
      : h('input', { class: 'in num', type: 'number', min: 0, max, step: 1, value: now, disabled: !r.on, oninput: (e) => { Rules.draft[key] = e.target.value === '' ? null : Math.min(max, Math.max(0, Math.round(Number(e.target.value)))) }, onchange: keep }), { w: k === 'from' ? 'money' : 'short', f: key })
  }
  const loose = Rules.loose.has(r.rule) && !r.confirmed && r.on
  return h('div', { class: 'rule' + (r.on ? '' : ' off'), 'data-rule': r.rule, 'data-id': r.rule },
    h('input', { type: 'checkbox', class: 'rule-on', checked: r.on, 'aria-label': `${t(`rule.${r.rule}.name`)} ${t('rules.on')}`, 'data-f': `${r.rule}.on`, onchange: (e) => ruleSave(r, { on: e.target.checked }) }),
    h('div', { class: 'rule-why' + (r.basis || open ? '' : ' bare') }, h('b', {}, t(`rule.${r.rule}.name`)), h('p', { class: 'hint' }, t(`rule.${r.rule}.about`)),
      h('button', { type: 'button', class: 'fold hint', 'aria-expanded': String(open), 'data-id': `basis-${r.rule}`, onclick: flip }, svg(open ? 'down' : 'right', 12), t(r.basis || open ? 'rules.basis' : 'rules.basis_add'), !open && r.basis && h('span', { class: 'one fold-text' }, r.basis))),
    h('div', { class: 'rule-values' }, (RULE_VALUES[r.rule] ?? []).map(input), r.rule === 'docs' && link(t('rules.docs'), jump('rule-docs')), r.rule === 'sector' && link(t('rules.words'), jump('rule-words'))),
    h('div', { class: 'rule-ok' }, !r.on ? pill(t('rules.off')) : r.confirmed ? h('span', { class: 'pill fine', title: t('rules.confirmed', { date: r.confirmed }) }, svg('tick', 13, 2.2), h('span', { class: 'sr' }, t('rules.confirmed', { date: '' })), h('span', { class: 'num' }, r.confirmed)) : btn(t('rules.confirm'), () => ruleConfirm(r), 'small confirm', { 'data-id': `ok-${r.rule}` })),
    (loose || open) && h('div', { class: 'rule-more' }, loose && h('p', { class: 'loose', role: 'status' }, svg('warn', 14), h('span', {}, t('rules.changed'))),
      open && areaIn(Rules.basis[r.rule] ?? r.basis, (v) => { Rules.basis[r.rule] = v }, { rows: 2, maxlength: 1000, 'data-f': `${r.rule}.basis`, 'aria-label': `${t(`rule.${r.rule}.name`)} ${t('rules.basis')}`, placeholder: t('rules.basis_placeholder'), onchange: async () => { const { basis } = Rules, v = basis[r.rule]; if (v != null && (await ruleSave(r, { basis: v.trim() })) && basis[r.rule] === v) delete basis[r.rule] } })))
}

// ---------- the papers each line needs, the words, the limits ----------
const saveBar = (dirty, onsave, onreset, id) => h('div', { class: 'savebar', hidden: !dirty }, h('span', { class: 'hint' }, t('rules.save_loosens')), gap(), btn(t('ui.cancel'), onreset, 'small plain'), btn(t('ui.save'), onsave, 'small', { id }))
function ruleDocs(r, items) {
  const rows = Rules.docs ?? r.value.rows ?? []
  const edit = (work) => { Rules.docs = structuredClone(Rules.docs ?? rows); work(Rules.docs); drawPage() }
  const known = items.map((i) => [i.key, i.key ? i.name : t('rules.docs_all')])
  return h('section', { class: 'card part', id: 'rule-docs' }, h('header', {}, svg('missing'), h('h2', {}, t('rules.docs')), gap(), btn([svg('plus', 14), t('rules.docs_add')], () => edit((d) => d.push({ item: '', label: LABELS.find((k) => !d.some((x) => !x.item && x.label === k)) ?? 'etc', from: 0 })), 'small', { id: 'docs-add' })),
    h('div', { class: 'docs', role: 'table', 'aria-label': t('rules.docs') },
      h('div', { class: 'docs-row docs-head', role: 'row' }, [t('col.item'), t('panel.file_label'), `${t('rules.value_from')} (${t('won')})`].map((x) => h('span', { role: 'columnheader' }, x))),
      rows.map((x, i) => h('div', { class: 'docs-row', role: 'row', 'data-id': `docs-${i}` },
        select(x.item, known.some(([k]) => k === x.item) ? known : [...known, [x.item, Rules.names.get(x.item) ?? x.item]], (v) => edit((d) => { d[i].item = v }), { 'data-f': `docs.${i}.item`, 'aria-label': t('col.item') }),
        select(x.label, LABELS.map((k) => [k, t(`label.${k}`)]), (v) => edit((d) => { d[i].label = v }), { 'data-f': `docs.${i}.label`, 'aria-label': t('panel.file_label') }),
        // The rows are replaced at the first change, so the fields write to whatever is the draft then.
        h('span', { class: 'docs-from' }, h('span', { class: 'narrow hint' }, t('rules.value_from')), moneyIn(x.from || null, (n) => { Rules.docs ??= structuredClone(rows); Rules.docs[i].from = n ?? 0; byId('docs-save').closest('.savebar').hidden = false }, { placeholder: '0', 'data-f': `docs.${i}.from`, 'aria-label': t('rules.value_from') })),
        icoBtn('x', `${t(`label.${x.label}`)} ${t('ui.delete')}`, () => edit((d) => d.splice(i, 1))))),
      !rows.length && h('p', { class: 'nothing' }, t('ui.none'))),
    saveBar(!!Rules.docs, () => ruleWhole(r, 'docs', { rows: structuredClone(Rules.docs) }), () => { Rules.docs = null; drawPage() }, 'docs-save'))
}
const wordsOf = (text) => [...new Set(text.split(/[,\n，、]/).map((w) => w.trim()).filter(Boolean))]
function ruleWords(r) {
  return h('section', { class: 'card part', id: 'rule-words' }, h('header', {}, svg('vendor'), h('h2', {}, t('rules.words')), h('span', { class: 'hint' }, t('rules.words_help'))),
    h('div', { class: 'part-body' }, areaIn(Rules.words ?? (r.value.words ?? []).join(', '), (v) => { Rules.words = v; byId('words-save').closest('.savebar').removeAttribute('hidden') }, { rows: 4, 'data-f': 'words', 'aria-label': t('rules.words') })),
    saveBar(Rules.words != null, () => ruleWhole(r, 'words', { words: wordsOf(Rules.words) }), () => { Rules.words = null; drawPage() }, 'words-save'))
}
/** Saves some fields of the project. The others stay as they are saved. */
const projectChange = async (id, change) => { if ((await call('project.save', { id, ...change })).gone) throw new Error('error.gone') }
function projectSave(change, after) {
  const { id } = S.project
  saveSoon(() => run(async () => { await projectChange(id, change); after(rulesIn(id)) }))
}
function keepLimits() {
  const { limits } = Rules, sent = { ...limits }
  projectSave({ limits: sent }, () => { for (const k of Object.keys(sent)) if (limits[k] === sent[k]) delete limits[k] })
}
function ruleLimits() {
  return h('section', { class: 'card part' }, h('header', {}, svg('budget'), h('h2', {}, t('rules.limits')), h('span', { class: 'hint' }, t('won'))),
    h('div', { class: 'part-body limits' }, LIMITS.map(([k, name]) => field(t(`rules.${name}`), moneyIn(Rules.limits[k] ?? S.project.limits[k], (n) => { Rules.limits[k] = n ?? 0 }, leaving(() => k in Rules.limits && keepLimits())), { f: `limits.${k}` }))))
}
function ruleEtc() {
  const p = S.project
  const sample = S.projects.some((x) => x.sample)
  const months = Rules.months ?? p.due_months
  return h('section', { class: 'card part' }, h('header', {}, svg('rules'), h('h2', {}, t('rules.etc'))),
    h('div', { class: 'part-body etc' }, h('label', { for: 'due-months' }, t('project.due_months')),
      select(String(months), Array.from({ length: 13 }, (_, i) => [String(i), t('project.due_months_unit', { n: i })]), (v) => { const due_months = (Rules.months = Number(v)); projectSave({ due_months }, (kept) => { if (kept.months === due_months) kept.months = null }) }, { id: 'due-months', class: 'in fit', 'data-f': 'due_months' }), h('span', { class: 'hint num' }, p.due_date)),
    h('div', { class: 'part-foot' }, btn(t('rules.edit_project'), () => openProject(p.id), '', { id: 'project-edit' }), gap(),
      sample && btn(t('project.clear_sample'), async () => { if (await confirmAsk(t('project.clear_title'), t('project.clear_body'), t('project.clear_sample'), true)) run(() => call('sample.clear')) }, 'danger', { id: 'sample-clear' }),
      !p.sample && btn(t('project.delete'), () => removeProject(p), 'danger', { id: 'project-delete' })))
}

async function confirmAllRules(then = null) {
  const at = here()
  const items = Rules.items?.length && Rules.project === S.project.id ? Rules.items : (await call('rules', at)).items
  const n = S.counts.unconfirmed || items.filter((r) => !r.confirmed).length
  if (!(await confirmAsk(t('rules.confirm_all_title'), t('rules.confirm_all_body', { n }), t('rules.confirm_all')))) return
  await saves
  if (await run(async () => { await call('rule.confirm', { rules: 'all', ...at }); Rules.loose.clear() })) then?.()
}

// ---------- the guideline as text ----------
/** A value of a rule in words. */
function ruleText(rule, value, names) {
  if (rule === 'docs') return (value?.rows ?? []).map((r) => `${r.item ? names.get(r.item) ?? r.item : t('rules.docs_all')}: ${t(`label.${r.label}`)}${r.from ? ` (${t('rules.value_from')} ${comma(r.from)})` : ''}`).join('\n') || t('ui.none')
  if (rule === 'sector') return (value?.words ?? []).join(', ') || t('ui.none')
  const parts = (RULE_VALUES[rule] ?? []).filter(([k]) => value?.[k] != null).map(([k]) => `${t(`rules.value_${k}`)} ${comma(value[k])}`)
  return parts.join('\n') || t('rules.on')
}
async function openRulesRead(then = null) {
  const at = here()
  const source = { text: '', file_id: null, name: '' }
  const job = { redraw: () => p.redraw() }
  const used = new Set()
  const memo = { rule: '', text: '' }
  let got = null
  let last = null
  let rules = null
  let names = new Map()
  const again = async () => {
    const std = await budgetStd()
    rules = await call('rules', at)
    names = itemNames(std, rules.docs_items)
  }
  try { await again() } catch (e) { return sayError(e) }
  const read = async (args) => {
    last = args
    const r = await askAi(job, () => p.redraw(), 'ai.rules', { ...args, ...at })
    if (r) { got = r; used.clear(); p.redraw() }
  }
  const use = (key, work) => panelSave(p, async () => { await work(); await again() }).then((ok) => { if (ok) { used.add(key); p.redraw() } })
  const card = (key, name, now, found, quote, isFound, go, label) => h('article', { class: 'line match', 'data-rule': key },
    h('div', { class: 'head tight' }, h('h3', {}, name), !isFound && pill(t('ui.not_found'), 'need', 'warn'), gap(), used.has(key) ? pill(t('rules.used'), 'fine', 'tick') : btn(label, go, 'small', { 'data-f': `use.${key}` })),
    h('div', { class: 'match-row' }, h('div', {}, h('span', { class: 'hint' }, t('rules.now')), h('p', { class: 'match-v' }, now)), h('span', { class: 'match-to' }, svg('right', 16)), h('div', { class: 'to' + (isFound ? '' : ' doubt') }, h('span', { class: 'hint' }, t('rules.found')), h('p', { class: 'match-v' }, found))),
    quote && h('figure', {}, h('figcaption', { class: 'hint' }, t('rules.quote')), h('blockquote', {}, quote)))
  const memoBox = () => h('section', { class: 'block memo' }, h('header', {}, h('h2', {}, t('rules.memo'))),
    h('div', { class: 'fields' }, field(t('col.rule'), select(memo.rule, [['', t('rules.pick')], ...rules.items.map((r) => [r.rule, t(`rule.${r.rule}.name`)])], (v) => { memo.rule = v; p.redraw() }), { w: 'w6', f: 'memo.rule' }), field(t('rules.basis'), areaIn(memo.text, (v) => { memo.text = v; byId('memo-save').disabled = !memo.rule || !v.trim() }, { rows: 3, maxlength: 1000 }), { w: 'w6', f: 'memo.text' })),
    h('div', { class: 'head tight' }, gap(), btn(t('ui.save'), () => panelSave(p, async () => { await call('rule.save', { rule: memo.rule, basis: memo.text.trim(), ...at }); await again() }).then((ok) => { if (ok) { say(t('ui.saved')); memo.rule = memo.text = ''; p.redraw() } }), 'small', { id: 'memo-save', disabled: !memo.rule || !memo.text.trim() })))
  const p = openPanel({
    dirty: () => !got && !!source.text.trim(), onclose: () => { if (used.size) then?.() },
    draw: (p) => ({
      title: t('rules.read_title'),
      body: !got ? [h('p', { class: 'hint' }, t('rules.read_body')), readerBox({ source, job, busy: t('rules.read_busy'), go: read }), job.failed && !job.busy && failedNote(() => read(last))]
        : [h('div', { class: 'block tight' }, madeBy(got), !got.items.length && !got.project && note('ask', t('rules.read_none'), 'calm')),
          got.project && card('project', t('rules.period'), `${S.project.start} ~ ${S.project.end}`, `${got.project.start || '–'} ~ ${got.project.end || '–'}`, got.project.basis, got.project.found !== false, () => use('project', () => projectChange(at.project, { ...(got.project.start && { start: got.project.start }), ...(got.project.end && { end: got.project.end }) })), t('rules.period_use')),
          got.items.map((x) => card(x.rule, t(`rule.${x.rule}.name`), ruleText(x.rule, x.now, names), ruleText(x.rule, x.value, names), x.quote, x.found, () => use(x.rule, async () => {
            await call('rule.save', { rule: x.rule, on: true, value: x.value, basis: x.quote, ...at })
            await call('rule.confirm', { rules: [x.rule], ...at })
            Rules.loose.delete(x.rule)
          }), t('rules.use'))),
          memoBox()],
      foot: got && [btn(t('write.again'), () => { got = null; p.redraw() }, 'plain'), gap(), btn(t('start.done'), () => p.close(true), 'accent', { id: 'rules-done' })],
    }),
  })
  p.onoutside = async () => { try { await again() } catch { return } if (got && p.el.isConnected && !p.saving) p.redraw() }
  byId('text')?.focus()
}

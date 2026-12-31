// The setup: process templates, materials, the rules that ask for a review, and the defaults.
const SETS = { open: null, rules: null, hits: {}, rulesAt: null, failed: null }
const SECTIONS = ['processes', 'materials', 'rules', 'defaults']

function setupPage() {
  const inside = { processes: processesPart, materials: materialsPart, rules: rulesPart, defaults: defaultsPart }[U.setup]
  return h('div', { class: 'setup' },
    h('nav', { 'aria-label': t('setup.title') }, SECTIONS.map((k) => h('button', { type: 'button', id: `setup-${k}`, 'aria-current': U.setup === k ? 'page' : 'false', onclick: () => go(`setup/${k}`) }, t(`setup.${k}.title`)))),
    h('div', { class: 'setup-in', id: `in-${U.setup}` }, inside()))
}
const setupHead = (key, ...acts) => h('div', { class: 'titlebar' }, h('h1', {}, t(`setup.${key}.title`)), h('span', { class: 'gap' }), acts)

/** A field of a table that saves when it is left. `read` gives the value, `undefined` when the text cannot be read; empty is null. */
function cellField({ label, text, read = (x) => x.trim(), save, unit, wide, cls = '', extra = {} }) {
  const field = h('input', { class: `field ${cls}`, 'aria-label': label, value: text, autocomplete: 'off', ...extra })
  field.addEventListener('change', () => {
    const now = field.value.trim(), v = now === '' && !extra.required ? null : read(now)
    if (v === undefined || (extra.required && !now)) { field.setAttribute('aria-invalid', 'true'); return say(now ? t('cost.unread', { text: now }) : t('error.need_name'), { error: true }) }
    field.removeAttribute('aria-invalid')
    if (now === text) return
    TYPED.saved(field)
    save(v)
  })
  field.addEventListener('keydown', (e) => { if (e.key === 'Escape') { field.value = text; field.removeAttribute('aria-invalid'); TYPED.saved(field) } })
  return unit ? h('span', { class: `with ${wide ? 'wide' : ''}` }, field, h('small', {}, unit)) : field
}
const positive = (read, most = Infinity) => (x) => { const n = read(x); return n == null || n < 0 || n > most ? undefined : n }

/** The currency of amounts that were written down. Another one empties them: a number means something else in it. */
const currencyPick = (now, filled, asked, change, extra = {}) => pick(t('setup.defaults.currency'), S.currencies.map((c) => [c.code, c.code]), now, async (code) => {
  if (filled && !await confirmAsk(t('setup.currency_ask', { code }), t(asked), t('setup.currency_yes'), true)) return draw()
  change(code)
}, extra)

// ---------- process templates ----------
/**
 * One save after the other, each with what the one before made of the template. `edit` changes a copy; what it changed is
 * drawn at once.
 */
let templates = Promise.resolve()
function saveProcess(id, edit) {
  templates = templates.then(async () => {
    const now = S.processes.find((p) => p.id === id)
    if (!now) return null
    const next = structuredClone(now)
    edit(next)
    return send('process.save', { id, rev: now.rev, name: next.name, yield_bp: next.yield_bp, operations: next.operations, prices: next.prices, currency: next.currency || S.defaults.currency })
  })
  return templates
}
function processesPart() {
  const add = async () => {
    const a = await send('process.save', { name: freeName(t('setup.processes.new'), S.processes), yield_bp: 10000, operations: [], prices: [{ name: t('price.scope.all'), scope: 'all', mode: 'margin', bp: 0 }] })
    if (a) { SETS.open = a.id; U.focus = `#process-${a.id} .process-name input`; draw() }
  }
  return [setupHead('processes', btn(t('setup.processes.add'), add, 'main', { id: 'process-add' })),
    S.processes.length ? h('ul', { class: 'stack', id: 'processes' }, S.processes.map(processCard)) : h('p', { class: 'hint' }, t('setup.processes.none'))]
}
function freeName(name, list) { let n = 1, now = name; while (list.some((x) => x.name === now)) now = `${name} ${++n}`; return now }
function processCard(p) {
  const open = SETS.open === p.id, set = (edit) => saveProcess(p.id, edit), cur = p.currency || S.defaults.currency
  const head = h('div', { class: 'stack-head' }, h('button', { class: 'fold wide', type: 'button', 'aria-expanded': open, onclick: () => { SETS.open = open ? null : p.id; draw() } }, svg('next', 14), h('b', { class: 'nm' }, p.name), p.sample && h('span', { class: 'tag' }, t('setup.is_sample')), h('span', { class: 'hint' }, t('setup.processes.about', { n: p.operations.length, rate: percent(p.yield_bp) }))),
    p.currency && p.currency !== S.defaults.currency && h('span', { class: 'tag' }, p.currency),
    icoBtn('bin', t('cost.delete_line', { name: p.name }), async () => { if (await confirmAsk(t('setup.processes.delete_ask', { name: p.name }), t('setup.processes.delete_text'), t('cost.do.delete'), true)) { const a = await send('process.delete', { id: p.id }); if (a) say(t('cost.deleted', { name: p.name })) } }))
  if (!open) return h('li', { 'data-id': p.id, id: `process-${p.id}` }, head)
  const inside = p.operations.map((o, i) => [o, i]), amounts = p.operations.flatMap((o) => Object.entries(o)).filter(([k, v]) => k.endsWith('_e4') && v != null)
  const timeField = (o, i, k) => {
    const unit = o[`${k}_unit`] ?? 'm', name = t(k === 'setup' ? 'cost.setup_of' : 'cost.run_of', { name: o.name })
    return h('span', { class: 'with' }, cellField({ label: name, cls: 'mono', text: o[`${k}_cs`] == null ? '' : num(o[`${k}_cs`] / TIME[unit], 2), read: positive((x) => toCs(x, unit)), save: (v) => set((x) => { x.operations[i][`${k}_cs`] = v }), extra: { inputmode: 'decimal', maxlength: '12' } }),
      pick(t('cost.unit_of', { name }), ['h', 'm', 's'].map((u) => [u, t(`cost.unit.${u}`)]), unit, (v) => set((x) => { x.operations[i][`${k}_unit`] = v })))
  }
  const rate = (o, i, k) => cellField({ label: t('setup.processes.field_of', { field: t(`cost.field.${k}`), name: o.name }), cls: 'mono', text: price(o[k], cur), read: positive(toE4, Number.MAX_SAFE_INTEGER), save: (v) => set((x) => { x.operations[i][k] = v }), extra: { inputmode: 'decimal', maxlength: '18' } })
  const opRow = ([o, i]) => h('tr', { 'data-id': `s${i}` },
    h('td', {}, cellField({ label: t('cost.name'), text: o.name, save: (v) => set((x) => { x.operations[i].name = v }), extra: { required: true, maxlength: '80' } })),
    h('td', {}, pick(t('cost.place'), ['inside', 'outside'].map((x) => [x, t(`price.scope.${x}`)]), o.place, (v) => set((x) => { x.operations[i].place = v }))),
    o.place === 'outside'
      ? h('td', { colspan: '4' }, h('div', { class: 'three' }, ['min_e4', 'piece_e4', 'area_rate_e4'].map((k) => h('label', { class: 'inline' }, h('span', {}, t(`cost.field.${k}`)), rate(o, i, k)))))
      : [h('td', {}, timeField(o, i, 'setup')), h('td', {}, timeField(o, i, 'run')), h('td', {}, rate(o, i, 'setup_rate_e4')), h('td', {}, rate(o, i, 'run_rate_e4'))],
    h('td', { class: 'end' }, icoBtn('bin', t('cost.delete_line', { name: o.name }), async () => { const a = await set((x) => { x.operations.splice(i, 1) }); if (a) say(t('cost.deleted', { name: o.name }), { act: [t('cost.do.undo'), () => set((x) => { x.operations.splice(i, 0, o) })] }) }, {}, 's')))
  const priceRow = (l, i) => h('tr', { 'data-id': `l${i}` },
    h('td', {}, cellField({ label: t('cost.name'), text: l.name, save: (v) => set((x) => { x.prices[i].name = v }), extra: { required: true, maxlength: '80' } })),
    h('td', {}, pick(t('price.over'), ['material', 'inside', 'outside', 'all'].map((x) => [x, t(`price.over_${x}`)]), l.scope, (v) => set((x) => { x.prices[i].scope = v }), { disabled: i === 0 && l.scope === 'all' })),
    h('td', {}, pick(t('price.how'), ['margin', 'markup'].map((x) => [x, t(`price.mode_long.${x}`)]), l.mode, (v) => set((x) => { x.prices[i].mode = v }), { disabled: i === 0 && l.scope === 'all' })),
    h('td', {}, cellField({ label: t('price.rate'), cls: 'mono', unit: '%', text: num(l.bp / 100, 2), read: positive(toBp, MOST_BP[l.mode]), save: (v) => set((x) => { x.prices[i].bp = v ?? 0 }), extra: { inputmode: 'decimal', maxlength: '8' } })),
    h('td', { class: 'end' }, !(i === 0 && l.scope === 'all') && icoBtn('bin', t('cost.delete_line', { name: l.name }), async () => { const a = await set((x) => { x.prices.splice(i, 1) }); if (a) say(t('cost.deleted', { name: l.name }), { act: [t('cost.do.undo'), () => set((x) => { x.prices.splice(i, 0, l) })] }) }, {}, 's')))
  const heads = (list) => h('thead', {}, h('tr', {}, list.map((x) => h('th', { scope: 'col' }, x)), h('th', {})))
  return h('li', { 'data-id': p.id, id: `process-${p.id}`, class: 'open' }, head, h('div', { class: 'stack-in' },
    h('div', { class: 'two-short' }, h('div', { class: 'process-name' }, labeled(t('cost.name'), cellField({ label: t('cost.name'), text: p.name, save: (v) => set((x) => { x.name = v }), extra: { required: true, maxlength: '80' } }))),
      labeled(t('cost.yield'), cellField({ label: t('cost.yield'), cls: 'mono', unit: '%', text: num(p.yield_bp / 100, 2), read: (x) => { const n = toBp(x); return n >= 100 && n <= 10000 ? n : undefined }, save: (v) => set((x) => { x.yield_bp = v ?? 10000 }), extra: { inputmode: 'decimal', maxlength: '6' } })),
      labeled(t('setup.defaults.currency'), currencyPick(cur, amounts.length > 0, 'setup.processes.currency_text', (code) => set((x) => { x.currency = code; for (const o of x.operations) for (const k of Object.keys(o)) if (k.endsWith('_e4')) o[k] = null })))),
    h('h2', {}, t('cost.operations')),
    h('div', { class: 'edit-scroll' }, h('table', { class: 'edit-table ops' }, heads([t('cost.name'), t('cost.place'), t('cost.setup'), t('cost.run'), t('setup.processes.rate_in', { rate: t('cost.field.setup_rate_e4'), currency: cur }), t('setup.processes.rate_in', { rate: t('cost.field.run_rate_e4'), currency: cur })]), h('tbody', {}, inside.map(opRow)))),
    h('button', { class: 'btn quiet', type: 'button', onclick: async () => { const n = p.operations.length; U.focus = `#process-${p.id} [data-id="s${n}"] input`; await set((x) => { x.operations.push({ name: freeName(t('setup.processes.new_operation'), x.operations), place: 'inside', setup_unit: 'm', run_unit: 'm', setup_cs: null, run_cs: null, setup_rate_e4: null, run_rate_e4: null }) }) } }, svg('plus', 14), t('cost.add_operation')),
    h('h2', {}, t('price.lines')),
    h('div', { class: 'edit-scroll' }, h('table', { class: 'edit-table prices' }, heads([t('cost.name'), t('price.over'), t('price.how'), t('price.rate')]), h('tbody', {}, p.prices.map(priceRow)))),
    h('button', { class: 'btn quiet', type: 'button', onclick: () => set((x) => { x.prices.push({ name: freeName(t('price.scope.material'), x.prices), scope: 'material', mode: 'margin', bp: 0 }) }) }, svg('plus', 14), t('price.add'))))
}

// ---------- materials ----------
let stocks = Promise.resolve()
function saveStock(id, set) {
  stocks = stocks.then(async () => {
    const now = S.materials.find((m) => m.id === id)
    if (!now) return null
    const { rev, name, family, density, price_e4, per, currency } = { ...now, ...set }
    return send('stock.save', { id, rev, name, family, density, price_e4, per, currency: currency || S.defaults.currency })
  })
  return stocks
}
function materialsPart() {
  const add = async () => { const a = await send('stock.save', { name: freeName(t('setup.materials.new'), S.materials), family: '', density: null, price_e4: null, per: 'kg' }); if (a) { U.focus = `#materials [data-id="${a.id}"] input`; draw() } }
  const families = [...new Set(S.materials.map((m) => m.family).filter(Boolean))]
  return [setupHead('materials', btn(t('setup.materials.add'), add, 'main', { id: 'material-add' })),
    !S.materials.length ? h('p', { class: 'hint' }, t('setup.materials.none')) : h('div', { class: 'edit-scroll' }, h('datalist', { id: 'families' }, families.map((f) => h('option', { value: f }))), h('table', { class: 'edit-table stocks', id: 'materials' },
      h('thead', {}, h('tr', {}, ['cost.name', 'setup.materials.family', 'cost.field.density', 'cost.field.price_e4', 'setup.materials.per'].map((k) => h('th', { scope: 'col' }, t(k))), h('th', {}))),
      h('tbody', {}, S.materials.map((m) => h('tr', { 'data-id': m.id },
        h('td', {}, cellField({ label: t('cost.name'), text: m.name, save: (name) => saveStock(m.id, { name }), extra: { required: true, maxlength: '80' } })),
        h('td', {}, cellField({ label: t('setup.materials.family'), text: m.family, save: (v) => saveStock(m.id, { family: v ?? '' }), extra: { maxlength: '60', list: 'families' } })),
        h('td', {}, cellField({ label: t('cost.field.density'), cls: 'mono', unit: 'g/cm³', text: num(m.density, 4), read: positive(readNumber, 100), save: (density) => saveStock(m.id, { density }), extra: { inputmode: 'decimal', maxlength: '8' } })),
        h('td', {}, h('span', { class: 'with' }, cellField({ label: t('cost.field.price_e4'), cls: 'mono', text: price(m.price_e4, m.currency || S.defaults.currency), read: positive(toE4, Number.MAX_SAFE_INTEGER), save: (price_e4) => saveStock(m.id, { price_e4 }), extra: { inputmode: 'decimal', maxlength: '18', placeholder: t('setup.materials.no_price') } }), currencyPick(m.currency || S.defaults.currency, m.price_e4 != null, 'setup.materials.currency_text', (currency) => saveStock(m.id, { currency, price_e4: null })))),
        h('td', {}, pick(t('setup.materials.per'), ['kg', 'cm3'].map((x) => [x, t(`setup.materials.per_${x}`)]), m.per, (per) => saveStock(m.id, { per }))),
        h('td', { class: 'end' }, m.sample && h('span', { class: 'tag' }, t('setup.is_sample')), icoBtn('bin', t('cost.delete_line', { name: m.name }), async () => { if (await confirmAsk(t('setup.materials.delete_ask', { name: m.name }), t('setup.materials.delete_text'), t('cost.do.delete'), true)) { const a = await send('stock.delete', { id: m.id }); if (a) say(t('cost.deleted', { name: m.name })) } }, {}, 's')))))))]
}

// ---------- defaults ----------
function defaultsPart() {
  const d = S.defaults, set = (x) => send('defaults.save', x)
  const row = (words, field, hint) => h('div', { class: 'set-row' }, h('div', {}, h('b', {}, words), hint && h('p', { class: 'hint' }, hint)), h('div', { class: 'set-field' }, field))
  const mm = (key) => cellField({ label: t(`setup.defaults.${key}`), cls: 'mono', unit: d.drawing_unit, text: len(d[key], d.drawing_unit), read: positive((x) => toMm(x, d.drawing_unit), 1000), save: (v) => set({ [key]: v ?? 0 }), extra: { inputmode: 'decimal', maxlength: '10' } })
  const kinds = new Intl.DisplayNames(lang, { type: 'currency' })
  return [setupHead('defaults'), h('div', { class: 'sets' },
    row(t('setup.defaults.currency'), pick(t('setup.defaults.currency'), S.currencies.map((c) => [c.code, t('setup.defaults.currency_name', { code: c.code, name: kinds.of(c.code) })]), d.currency, (currency) => set({ currency }), { id: 'default-currency' }), t('setup.defaults.currency_hint')),
    row(t('setup.defaults.drawing_unit'), h('span', { class: 'seg', role: 'group', 'aria-label': t('setup.defaults.drawing_unit') }, ['mm', 'in'].map((u) => h('button', { type: 'button', 'aria-pressed': d.drawing_unit === u, onclick: () => set({ drawing_unit: u }) }, u)))),
    row(t('cost.quantities_plain'), h('button', { class: 'btn', type: 'button', id: 'default-quantities', onclick: () => quantitiesEditor(d.quantities, (quantities) => set({ quantities })) }, h('span', { class: 'mono' }, d.quantities.map((n) => comma(n)).join(' / ')), svg('pen', 14))),
    row(t('setup.defaults.allowance'), mm('allowance'), t('setup.defaults.allowance_hint')),
    row(t('setup.defaults.kerf'), mm('kerf'), t('setup.defaults.kerf_hint')),
    row(t('setup.defaults.read_at_once'), toggle(t('setup.defaults.read_at_once'), d.read_at_once, (read_at_once) => set({ read_at_once }), { id: 'read-at-once' }), t('setup.defaults.read_hint')),
    row(t('setup.defaults.sample'), S.sample > 0 ? workBtn(t('setup.defaults.sample_clear'), async () => { if (await confirmAsk(t('setup.defaults.sample_ask'), t('setup.defaults.sample_ask_text'), t('setup.defaults.sample_clear'), true) && await send('sample.clear')) say(t('setup.defaults.sample_cleared')) }, '', { id: 'default-sample-clear' })
      : workBtn(t('setup.defaults.sample_load'), async () => { const a = await send('sample.load'); if (a) openPart(typeof a.part === 'object' ? a.part.id : a.part) }, '', { id: 'default-sample' }), t('setup.defaults.sample_hint')))]
}

// ---------- rules ----------
async function readRules() {
  try { const a = await call('rules'); Object.assign(SETS, { rules: a.rules, hits: a.hits ?? {}, failed: null }) } catch (e) { SETS.failed = errorText(e) }
  draw()
}
const takeRules = (a) => { if (a?.rules) Object.assign(SETS, { rules: a.rules, hits: a.hits ?? SETS.hits }); return a }
function rulesPart() {
  if (SETS.rulesAt !== S.rev) { SETS.rulesAt = S.rev; later(readRules) }
  if (U.rule && SETS.rules && !OVER.length) {
    const rule = SETS.rules.find((r) => r.id === U.rule)
    if (rule) later(() => { if (U.rule === rule.id && !OVER.length) ruleDialog(rule) })
    else { U.rule = null }
  }
  if (!SETS.rules) return [setupHead('rules'), SETS.failed ? h('p', {}, SETS.failed) : h('div', { class: 'blank', 'aria-busy': true }, spin())]
  const turnOn = async (r, on) => { r.on = on; draw(); const a = takeRules(await send('rule.on', { id: r.id, on })); if (!a) r.on = !on; draw() }
  return [setupHead('rules', btn(t('rule.make'), () => ruleDialog(), 'main', { id: 'rule-new' })),
    SETS.rules.length ? h('ul', { class: 'stack', id: 'rules' }, SETS.rules.map((r) => h('li', { 'data-id': r.id, class: r.on ? '' : 'off' }, h('div', { class: 'stack-head rule' },
      h('button', { class: 'rule-open', type: 'button', onclick: () => { U.rule = r.id; draw() } }, h('b', { class: 'nm' }, r.name), h('span', { class: 'hint clamp' }, casesText(r.cases))),
      r.on && SETS.hits[r.id] > 0 && h('span', { class: 'tag' }, t('rule.hits', { n: SETS.hits[r.id] })),
      toggle(t('rule.on_named', { name: r.name }), r.on, (on) => turnOn(r, on)),
      icoBtn('bin', t('cost.delete_line', { name: r.name }), () => deleteRule(r)))))) : h('p', { class: 'hint' }, t('rule.none'))]
}
async function deleteRule(r) {
  if (!await confirmAsk(t('rule.delete_ask', { name: r.name }), t('rule.delete_text'), t('cost.do.delete'), true)) return false
  const a = takeRules(await send('rule.delete', { id: r.id }))
  if (a) { draw(); say(t('cost.deleted', { name: r.name })) }
  return a
}

const SEEN = {
  value: ['length', 'diameter', 'radius', 'angle'],
  tolerance: ['tol_length', 'tol_diameter', 'tol_radius', 'tol_angle', 'tol_gdt'],
  shape: ['hole', 'thread', 'countersink', 'counterbore', 'chamfer', 'surface', 'gdt', 'datum', 'weld', 'bend', 'fit'],
  words: ['text', 'pattern', 'finish'],
  size: ['dim_s', 'dim_m', 'dim_l', 'volume', 'area', 'removal'],
  about: ['material', 'customer', 'quantity_min', 'quantity_max', 'file'],
}
const FINISHES = ['anodize', 'plating', 'heat', 'paint', 'passivate', 'deburr', 'other']
const COMPARE = ['le', 'lt', 'ge', 'gt', 'eq', 'ne', 'between']
/** What can be asked of a signal, and the units its value has. */
function seenKind(see) {
  if (['hole', 'thread'].includes(see)) return { ops: ['has', 'none', 'count_ge', ...COMPARE], units: ['mm', 'in'] }
  if (SEEN.shape.includes(see)) return { ops: ['has', 'none', 'count_ge'] }
  if (see === 'finish') return { ops: ['has', 'none'], words: true }
  if (see === 'text' || see === 'pattern') return { ops: ['has', 'none'], text: true }
  if (see === 'material' || see === 'customer') return { ops: ['eq', 'ne', 'has'], text: true }
  if (see === 'file') return { ops: ['has', 'none'] }
  if (see === 'angle' || see === 'tol_angle') return { ops: COMPARE, units: ['deg'] }
  if (see === 'volume') return { ops: COMPARE, shown: 'mm³' }
  if (see === 'area') return { ops: COMPARE, shown: 'mm²' }
  if (see === 'removal') return { ops: COMPARE, shown: '%' }
  if (see.startsWith('quantity')) return { ops: COMPARE }
  return { ops: COMPARE, units: ['mm', 'in'] }
}
const unitWords = (c) => c.unit === 'deg' ? '°' : c.unit ? ` ${c.unit}` : seenKind(c.see).shown ? ` ${seenKind(c.see).shown}` : ''
const valueWords = (c, v = c.value) => v == null || v === '' ? '…' : c.see === 'finish' ? String(v).split('|').map((w) => t(`rule.finish.${w}`)).join(', ') : typeof v === 'number' ? num(v) + unitWords(c) : c.see === 'text' ? String(v).split('|').join(', ') : String(v)
function conditionText(c) {
  const see = t(`rule.see.${c.see}`), kind = seenKind(c.see)
  if (c.op === 'count_ge') return t('rule.say.count_ge', { see, n: c.count ?? '…' })
  if (c.op === 'between') return t('rule.say.between', { see, a: valueWords(c), b: valueWords(c, c.value2) })
  if (['has', 'none'].includes(c.op) && !kind.text && !kind.words) return t(`rule.say.${c.op}`, { see })
  return t(`rule.say.${c.op}${['has', 'none'].includes(c.op) ? '_value' : ''}`, { see, value: valueWords(c) })
}
const joined = (key, list) => list.reduce((a, b) => t(key, { a, b }))
const casesText = (cases) => cases.length ? joined('rule.or_text', cases.map((c) => joined('rule.and_text', c.all.map(conditionText)))) : ''
const isWhole = (c) => { const k = seenKind(c.see); if (c.op === 'count_ge') return Number.isInteger(c.count) && c.count > 0; if (COMPARE.includes(c.op) && !k.text) return typeof c.value === 'number' && (c.op !== 'between' || typeof c.value2 === 'number'); return k.text || k.words ? !!String(c.value ?? '').trim() : true }
const answerWhole = (a) => a.kind === 'no_quote' || a.kind === 'assign' ? a.kind === 'no_quote' || !!a.text.trim() : a.kind === 'process' ? !!a.process : !!a.text.trim()
const answerWords = (a) => a.kind === 'no_quote' ? a.text || t('rule.answer.no_quote') : a.kind === 'add_line' ? t(a.place === 'outside' ? 'rule.answer_add_outside' : 'rule.answer_add', { name: a.text || '…' }) : a.kind === 'process' ? t('rule.answer_process', { name: S.processes.find((p) => p.id === a.process)?.name ?? '…' }) : a.kind === 'assign' ? t('rule.answer_assign', { name: a.text || '…' }) : a.text || '…'
const newCondition = (see = 'tol_diameter') => { const k = seenKind(see); return { see, op: k.ops[0], value: null, value2: null, unit: k.units?.[0] === 'deg' ? 'deg' : k.units ? S.defaults.drawing_unit : null, count: null } }

/** Makes a rule, or changes one. `rule` without an id is a beginning, such as one made from a finding. */
function ruleDialog(rule = null) {
  const old = rule?.id ? rule : null
  const now = structuredClone({ name: rule?.name ?? '', about: rule?.about ?? '', cases: rule?.cases?.length ? rule.cases : [{ all: [newCondition()] }], answers: rule?.answers?.length ? rule.answers : [{ key: 'ok', kind: 'named', text: t('rule.answer_ok') }], assignee: rule?.assignee ?? '', on: rule?.on ?? true })
  const begun = JSON.stringify(now)
  let hits = null, bad = null, testing = false, turnOf = 0, timer, people = S.known.people
  const missing = () => [!now.name.trim() && 'name', !now.cases.every((c) => c.all.every(isWhole)) && 'signal', !now.answers.length ? 'answer' : !now.answers.every(answerWhole) && 'answer_text', bad && 'pattern'].filter(Boolean)
  const test = () => {
    clearTimeout(timer)
    const mine = ++turnOf
    if (!now.cases.every((c) => c.all.every(isWhole))) { hits = null; bad = null; testing = false; return side() }
    testing = true
    timer = setTimeout(async () => { try { const a = await call('rule.test', { cases: now.cases }); if (mine !== turnOf) return; hits = a.hits; bad = a.bad } catch (e) { if (mine === turnOf) hits = null; console.error(e) } testing = false; if (mine === turnOf) side() }, 300)
    side()
  }
  /** What the words on the left change: the example, the sentence below and the button. The fields stay as they are. */
  const side = () => {
    if (!OVER.includes(d)) return
    byId('rule-preview')?.replaceWith(example())
    const m = missing(), why = byId('rule-why'), b = byId('rule-save')
    if (why) why.textContent = m.length ? t('rule.missing', { what: m.map((x) => t(`rule.need.${x}`)).join(', ') }) : ''
    if (b) b.disabled = m.length > 0
  }
  const redraw = () => { d.redraw(); test() }
  const example = () => h('div', { id: 'rule-preview' }, h('h3', {}, t('rule.preview')),
    h('div', { class: 'review-card' }, h('b', {}, now.name.trim() || t('rule.no_name')), now.about.trim() && h('p', { class: 'hint' }, now.about), now.assignee.trim() && h('span', { class: 'hint' }, t('rule.assignee_is', { name: now.assignee })),
      h('div', { class: 'choices' }, now.answers.map((a) => h('div', { class: a.kind === 'no_quote' ? 'no' : '' }, svg({ no_quote: 'no', add_line: 'wrench', process: 'wrench', assign: 'user' }[a.kind] ?? 'check', 15), h('span', {}, answerWords(a)))))),
    h('p', { class: 'hit-line', role: 'status' }, testing ? [spin(), t('rule.testing')] : bad ? h('span', { class: 'bad' }, t('rule.bad_pattern')) : hits == null ? t('rule.fill_first') : t('rule.would_hit', { n: hits })),
    h('p', { class: 'hint' }, casesText(now.cases)))
  const numberField = (label, c, key) => h('input', { class: 'field mono', 'aria-label': label, inputmode: 'decimal', maxlength: '14', value: c[key] == null ? '' : num(c[key], 6), oninput: (e) => { c[key] = readNumber(e.target.value); if (key === 'count' && c[key] != null && !Number.isInteger(c[key])) c[key] = null; test() } })
  const condition = (c, i, j) => {
    const k = seenKind(c.see), several = now.cases[i].all.length > 1 || now.cases.length > 1
    const valued = !['has', 'none', 'count_ge'].includes(c.op) || k.text || k.words
    return h('div', { class: 'condition', 'data-id': `${i}-${j}` },
      h('div', { class: 'condition-top' }, h('select', { class: 'field', 'aria-label': t('rule.signal_n', { n: j + 1 }), onchange: (e) => { now.cases[i].all[j] = newCondition(e.target.value); redraw() } }, Object.entries(SEEN).map(([g, list]) => h('optgroup', { label: t(`rule.group.${g}`) }, list.map((s) => h('option', { value: s, selected: s === c.see }, t(`rule.see.${s}`)))))),
        several && icoBtn('x', t('rule.remove_signal', { n: j + 1 }), () => { now.cases[i].all.splice(j, 1); if (!now.cases[i].all.length) now.cases.splice(i, 1); redraw() }, {}, 's')),
      h('div', { class: 'condition-how' }, pick(t('rule.compare'), k.ops.map((o) => [o, t(`rule.op.${o}`)]), c.op, (o) => { c.op = o; if (o === 'count_ge') c.count ??= 1; redraw() }),
        c.op === 'count_ge' ? h('span', { class: 'with' }, numberField(t('rule.count'), c, 'count'), t('rule.pieces'))
          : valued && (k.words ? null : k.text ? h('input', { class: `field grow ${c.see === 'pattern' ? 'mono' : ''}`, 'aria-label': t('rule.value'), maxlength: '300', list: c.see === 'material' ? 'rule-materials' : c.see === 'customer' ? 'rule-customers' : null, placeholder: t(`rule.example.${c.see}`), value: c.see === 'text' ? String(c.value ?? '').split('|').join(', ') : c.value ?? '', oninput: (e) => { c.value = c.see === 'text' ? e.target.value.split(',').map((x) => x.trim()).filter(Boolean).join('|') : e.target.value; test() } })
            : h('span', { class: 'with grow' }, numberField(t('rule.value'), c, 'value'), c.op === 'between' && [h('span', {}, '~'), numberField(t('rule.value2'), c, 'value2')], k.units?.length > 1 ? pick(t('rule.unit'), k.units.map((u) => [u, u]), c.unit, (u) => { c.unit = u; test() }) : unitWords(c).trim())),
        k.words && h('div', { class: 'choicechips' }, FINISHES.map((w) => { const on = String(c.value ?? '').split('|').includes(w); return h('button', { class: 'btn small', type: 'button', 'aria-pressed': on, onclick: () => { const all = String(c.value ?? '').split('|').filter(Boolean); c.value = (on ? all.filter((x) => x !== w) : [...all, w]).join('|') || null; redraw() } }, on && svg('check', 13), t(`rule.finish.${w}`)) }))))
  }
  const answer = (a, i) => h('div', { class: 'answer', 'data-id': `answer${i}` },
    pick(t('rule.answer_n', { n: i + 1 }), ['named', 'no_quote', 'add_line', 'process', 'assign'].map((x) => [x, t(`rule.answer.${x}`)]), a.kind, (kind) => { now.answers[i] = { key: a.key, kind, text: kind === 'no_quote' ? t('rule.answer.no_quote') : '', ...(kind === 'add_line' ? { place: 'inside' } : {}) }; redraw() }),
    a.kind === 'process' ? pick(t('cost.process'), [['', t('cost.choose')], ...S.processes.filter((p) => !p.sample).map((p) => [p.id, p.name])], a.process ?? '', (v) => { a.process = Number(v) || null; a.text = S.processes.find((p) => p.id === a.process)?.name ?? ''; side() })
      : a.kind === 'no_quote' ? h('span', {}) : h('input', { class: 'field', 'aria-label': t(`rule.answer_text.${a.kind}`), placeholder: t(`rule.answer_text.${a.kind}`), maxlength: '80', list: a.kind === 'assign' ? 'rule-people' : a.kind === 'add_line' ? 'rule-operations' : null, value: a.text, oninput: (e) => { a.text = e.target.value; const known = a.kind === 'add_line' && knownOperations().find((o) => o.name === a.text); if (known && known.place !== a.place) { a.place = known.place; d.redraw() } side() } }),
    a.kind === 'add_line' ? pick(t('cost.place'), ['inside', 'outside'].map((x) => [x, t(`price.scope.${x}`)]), a.place ?? 'inside', (v) => { a.place = v; side() }) : h('span', {}),
    icoBtn('x', t('rule.remove_answer', { n: i + 1 }), () => { now.answers.splice(i, 1); redraw() }, {}, 's'))
  const freeKey = () => { let n = now.answers.length + 1; while (now.answers.some((a) => a.key === `a${n}`)) n++; return `a${n}` }
  const list = (id, names) => h('datalist', { id }, names.map((n) => h('option', { value: n })))
  const save = async () => {
    const answers = now.answers.map((a) => ({ ...a, text: a.text.trim() }))
    return sendFrom(d, 'rule.save', { ...(old ? { id: old.id, rev: old.rev } : {}), ...now, name: now.name.trim(), about: now.about.trim(), assignee: now.assignee.trim(), answers }, (a) => { takeRules(a); d.close(); say(t(old ? 'rule.saved' : 'rule.made', { name: now.name.trim() })) })
  }
  const d = dialog({
    title: t(old ? 'rule.change' : 'rule.make'), width: 860, id: 'rule-box',
    guard: async () => JSON.stringify(now) === begun || confirmAsk(t('cost.leave.title'), t('cost.leave.body'), t('cost.leave.yes'), true),
    onclose: () => { turnOf++; clearTimeout(timer); if (U.rule) { U.rule = null; draw() } },
    body: () => h('div', { class: 'rule-body' }, h('div', { class: 'fields' },
      list('rule-materials', [...new Set(S.materials.map((m) => m.name))]), list('rule-customers', S.known.customers), list('rule-people', people), list('rule-operations', knownOperations().map((o) => o.name)),
      labeled(t('cost.name'), h('input', { class: 'field', id: 'rule-name', maxlength: '80', placeholder: t('rule.name_example'), value: now.name, oninput: (e) => { now.name = e.target.value; side() } })),
      labeled(t('rule.about'), h('input', { class: 'field', maxlength: '200', value: now.about, oninput: (e) => { now.about = e.target.value; side() } })),
      h('h3', {}, t('rule.when')),
      now.cases.map((c, i) => [i > 0 && h('div', { class: 'or' }, t('rule.or')), h('section', { class: 'case', 'aria-label': t('rule.case', { n: i + 1 }), 'data-id': `case${i}` }, h('header', {}, h('b', {}, t('rule.case', { n: i + 1 })), h('span', { class: 'gap' }), now.cases.length > 1 && icoBtn('bin', t('rule.remove_case', { n: i + 1 }), () => { now.cases.splice(i, 1); redraw() }, {}, 's')),
        c.all.map((x, j) => [j > 0 && h('div', { class: 'and' }, t('rule.and')), condition(x, i, j)]), c.all.length < 10 && h('button', { class: 'btn quiet small', type: 'button', onclick: () => { c.all.push(newCondition()); redraw() } }, svg('plus', 13), t('rule.and')))]),
      now.cases.length < 10 && h('button', { class: 'btn or-add', type: 'button', onclick: () => { now.cases.push({ all: [newCondition()] }); redraw() } }, svg('plus', 14), t('rule.or')),
      h('h3', {}, t('rule.answers')), h('div', { class: 'answers' }, now.answers.map(answer)),
      now.answers.length < 6 && h('button', { class: 'btn quiet', type: 'button', onclick: () => { now.answers.push({ key: freeKey(), kind: 'named', text: '' }); redraw() } }, svg('plus', 14), t('rule.add_answer')),
      labeled(t('rule.assignee'), h('input', { class: 'field', maxlength: '80', list: 'rule-people', value: now.assignee, oninput: (e) => { now.assignee = e.target.value; side() } }))),
    h('aside', {}, example())),
    foot: (d) => [old && workBtn(t('cost.do.delete'), async () => { if (await deleteRule(old)) d.close() }, 'quiet'), h('span', { class: 'hint', id: 'rule-why' }), h('span', { class: 'gap' }), cancelBtn(d), saveBtn(d, t(old ? 'cost.do.save' : 'rule.do_make'), save, { id: 'rule-save', disabled: true })],
  })
  test()
  call('others.people').then((a) => { people = [...new Set([...people, ...a.items])]; if (OVER.includes(d)) byId('rule-people')?.replaceWith(list('rule-people', people)) }, () => {})
}

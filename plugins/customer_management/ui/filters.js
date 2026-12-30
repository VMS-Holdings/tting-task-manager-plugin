// What a list is narrowed to: conditions, the quick ones above the list, and the panel with groups of them.
const LIMIT = 10
const QUICK = { contact: ['owner', 'created', 'last_activity', 'status'], company: ['owner', 'created', 'last_activity', 'status'], deal: ['owner', 'created', 'last_activity', 'close'] }
const PERIODS = ['today', 'yesterday', 'tomorrow', 'this_week', 'last_week', 'next_week', 'this_month', 'last_month', 'next_month', 'last_7', 'last_30']
const OPS = {
  words: ['has', 'not_has', 'is', 'set', 'unset'],
  pick: ['in', 'not_in', 'set', 'unset'],
  number: ['eq', 'gte', 'lte', 'between', 'set', 'unset'],
  day: ['during', 'before', 'after', 'set', 'unset'],
  flag: ['eq'],
}
const FORMS = { choice: 'pick', stage: 'pick', owner: 'pick', money: 'number', int: 'number', percent: 'number', date: 'day', moment: 'day', flag: 'flag' }
const formOf = (kind, key) => FORMS[fieldOf(kind, key).type] ?? 'words'
const opsOf = (kind, key) => (key === 'stage' ? ['in', 'not_in'] : OPS[formOf(kind, key)])
const newCond = (kind, key) => (formOf(kind, key) === 'flag' ? { key, op: 'eq', value: true } : { key, op: opsOf(kind, key)[0], value: null })
const isSpan = (value) => value !== null && typeof value === 'object' && !Array.isArray(value)

/** A condition that is still being written narrows nothing and is not saved. */
function isWhole({ op, value }) {
  if (op === 'set' || op === 'unset') return true
  if (Array.isArray(value)) return value.length > 0
  if (isSpan(value)) return value.from != null && value.to != null && value.from <= value.to
  return value !== null && value !== undefined && value !== ''
}
const cleanFilter = ({ quick, any }) => ({ quick: quick.filter(isWhole), any: any.map((group) => group.filter(isWhole)).filter((group) => group.length) })
const condCount = ({ quick, any }) => quick.length + any.reduce((n, group) => n + group.length, 0)
const optionsOf = (kind, key, value) => {
  const f = fieldOf(kind, key)
  if (f.type === 'stage') return S.stages.map((s) => [s.id, s.name])
  if (f.type === 'choice') return f.options.map((o) => [o, t(`opt.${key}.${o}`)])
  return [...new Set([...S.owners.map((o) => o.name), ...(value ?? [])])].map((name) => [name, name])
}
/** The value of a condition in a few words. */
function condText(kind, { key, op, value }) {
  if (op === 'set' || op === 'unset') return t(`filter.op.${op}`)
  const one = (v) => plain(kind, key, v)
  let words
  if (Array.isArray(value)) words = value.length > 2 ? t('filter.n_chosen', { n: value.length }) : optionsOf(kind, key, value).filter(([v]) => value.includes(v)).map(([, text]) => text).join(', ')
  else if (isSpan(value)) words = t('when.until', formOf(kind, key) === 'day' ? { from: dayText(value.from, { near: false }), to: dayText(value.to, { near: false }) } : { from: one(value.from), to: one(value.to) })
  else if (op === 'during') words = t(`filter.period.${value}`)
  else if (formOf(kind, key) === 'day') words = dayText(value, { near: false })
  else words = formOf(kind, key) === 'words' ? value : one(value)
  return ['not_has', 'not_in', 'gte', 'lte', 'before', 'after'].includes(op) ? t(`filter.short.${op}`, { value: words }) : words
}

// ---------- writing a condition ----------
/** The kind of comparison and its value. `send(cond, typing)` is called with every change. */
function condForm(kind, cond, id, tell) {
  const send = (now, typing) => { cond = now; tell(now, typing) }
  const name = t(`field.${cond.key}`)
  const ops = opsOf(kind, cond.key)
  const op = h('select', { id: `${id}-op`, class: 'compact', 'aria-label': t('filter.how', { name }), onchange: () => send({ ...cond, op: op.value, value: keeps(cond.op, op.value) ? cond.value : null }) }, ops.map((o) => h('option', { value: o }, t(`filter.op.${o}`))))
  op.value = cond.op
  return [ops.length > 1 && op, valueForm(kind, cond, id, send)]
}
const ALIKE = [['has', 'not_has', 'is'], ['in', 'not_in'], ['eq', 'gte', 'lte'], ['before', 'after']]
const keeps = (a, b) => ALIKE.some((set) => set.includes(a) && set.includes(b))
function valueForm(kind, cond, id, send) {
  const { key, op, value } = cond
  if (op === 'set' || op === 'unset') return null
  const name = t(`field.${key}`)
  const form = formOf(kind, key)
  if (form === 'flag') {
    const node = h('select', { id, class: 'compact', 'aria-label': name, onchange: () => send({ ...cond, value: node.value === 'yes' }) }, h('option', { value: 'yes' }, t('flag.yes')), h('option', { value: 'no' }, t('flag.no')))
    node.value = value ? 'yes' : 'no'
    return node
  }
  if (form === 'pick') return h('button', { class: 'box compact chooser', type: 'button', id, 'aria-label': `${name}: ${value?.length ? condText(kind, { ...cond, op: 'in' }) : t('filter.choose')}`, onclick: (e) => checkList(e.currentTarget, kind, key, value ?? [], (now) => send({ ...cond, value: now })) }, h('span', { class: 'cut gap' }, value?.length ? condText(kind, { ...cond, op: 'in' }) : t('filter.choose')), svg('down', 13))
  if (op === 'during') {
    const node = h('select', { id, class: 'compact', 'aria-label': name, onchange: () => send({ ...cond, value: node.value === 'own' ? { from: null, to: null } : node.value || null }) }, h('option', { value: '' }, t('filter.choose')), PERIODS.map((p) => h('option', { value: p }, t(`filter.period.${p}`))), h('option', { value: 'own' }, t('filter.own_days')))
    node.value = isSpan(value) ? 'own' : value ?? ''
    return isSpan(value) ? [node, spanForm(kind, cond, id, send)] : node
  }
  if (op === 'between') return spanForm(kind, { ...cond, value: value ?? { from: null, to: null } }, id, send)
  const one = oneValue(kind, key, value, { id, 'aria-label': name, placeholder: form === 'words' ? t('filter.write') : null }, () => send({ ...cond, value: one.read() ?? null }, true))
  return one.node
}
function spanForm(kind, cond, id, send) {
  const tell = () => send({ ...cond, value: { from: from.read() ?? null, to: to.read() ?? null } }, true)
  const from = oneValue(kind, cond.key, cond.value.from, { id: `${id}-from`, 'aria-label': t('filter.from') }, tell)
  const to = oneValue(kind, cond.key, cond.value.to, { id: `${id}-to`, 'aria-label': t('filter.to') }, tell)
  return h('div', { class: 'span' }, from.node, h('span', { 'aria-hidden': 'true' }, '~'), to.node)
}
/** One field to write in. A year of which only the first digits are there is no day yet. */
function oneValue(kind, key, value, extra, tell) {
  const form = formOf(kind, key)
  const soon = later(tell, 300)
  let c
  if (form === 'number') c = control(kind, key, value, extra)
  else {
    const node = h('input', { value: value ?? '', maxlength: 200, autocomplete: 'off', type: form === 'day' ? 'date' : 'text', max: form === 'day' ? '2200-12-31' : null, ...extra })
    c = { node, read: () => (form === 'day' && node.value < '1900' ? null : node.value.trim() || null) }
  }
  c.node.classList.add('compact')
  c.node.addEventListener('input', () => { c.node.setAttribute('aria-invalid', String(c.read() === undefined)); soon() })
  return c
}
/** Several of the values a field can have. `none` adds the line for records without one. */
function checkList(anchor, kind, key, value, send, none) {
  let now = [...value]
  const boxes = []
  const row = (text, checked, work) => {
    const box = h('input', { type: 'checkbox', checked, onchange: () => work(box.checked) })
    boxes.push(box)
    return h('label', { class: 'item' }, box, h('span', { class: 'cut gap' }, text))
  }
  const rows = optionsOf(kind, key, value).map(([v, text]) => row(text, now.includes(v), (on) => {
    if (none) boxes.at(-1).checked = false
    now = on ? [...now, v] : now.filter((x) => x !== v)
    send(now)
  }))
  const empty = none && row(t('filter.op.unset'), none.on, (on) => { now = []; for (const b of boxes.slice(0, -1)) b.checked = false; none.send(on) })
  popover(anchor, [h('div', { class: 'label' }, t(`field.${key}`)), rows, empty && [h('hr'), empty]], { label: t(`field.${key}`) })
}
/** A field out of all there are, found by its name. */
function pickField(anchor, kind, not, done) {
  const list = h('div', {})
  const all = S.fields[kind].filter((f) => !not.includes(f.key)).map((f) => [f.key, t(`field.${f.key}`)])
  const fill = () => {
    const q = input.value.trim().toLowerCase()
    const found = all.filter(([, text]) => text.toLowerCase().includes(q))
    list.replaceChildren(...(found.length ? found.map(([key, text]) => h('button', { class: 'item', type: 'button', onclick: () => { own.remove(); done(key) } }, text)) : [h('p', { class: 'label' }, t('filter.no_field'))]))
  }
  const input = h('input', { class: 'compact', type: 'search', 'aria-label': t('filter.find_field'), placeholder: t('filter.find_field'), oninput: fill })
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) list.querySelector('button')?.click() })
  fill()
  const own = popover(anchor, [h('div', { class: 'menu-find' }, input), list], { cls: 'fields', label: t('filter.find_field') })
}

// ---------- the quick ones ----------
function setQuick(kind, key, cond, typing = false) {
  const { filter } = shapeOf(kind)
  const at = filter.quick.findIndex((c) => c.key === key)
  const quick = filter.quick.filter((c) => c.key !== key)
  if (cond) quick.splice(at < 0 ? quick.length : at, 0, cond)
  const { chips } = listOf(kind)
  if (!QUICK[kind].includes(key) && !chips.includes(key)) chips.push(key)
  return change(kind, { filter: { ...filter, quick } }, { typing })
}
function quickChips(kind) {
  const { filter } = shapeOf(kind)
  const keys = [...new Set([...QUICK[kind], ...filter.quick.map((c) => c.key), ...listOf(kind).chips])]
  const chip = (key) => {
    const cond = filter.quick.find((c) => c.key === key)
    const on = !!cond && isWhole(cond)
    const name = t(`field.${key}`)
    return h('span', { class: 'chip-box' + (on ? ' on' : '') }, h('button', { class: 'chip', type: 'button', id: `chip-${key}`, 'aria-pressed': on, onclick: () => openChip(kind, key) }, h('span', { class: 'cut' }, on ? t('filter.chip', { name, value: condText(kind, cond) }) : name), !on && svg('down', 13)),
      on && icoBtn('x', t('filter.drop', { name }), () => setQuick(kind, key, null), { class: 'small' }))
  }
  return [keys.map(chip), icoBtn('plus', t('filter.add_quick'), (e) => pickField(e.currentTarget, kind, keys, (key) => { listOf(kind).chips.push(key); drawAround(draw); openChip(kind, key) }), { class: 'small', id: 'chip-add' }),
    condCount(cleanFilter(filter)) > 0 && btn(t('filter.clear'), () => clearNarrowing(kind), 'quiet small', { id: 'filter-clear' })]
}
function openChip(kind, key) {
  if (!byId(`chip-${key}`)) { listOf(kind).chips.push(key); drawAround(draw) }
  const anchor = byId(`chip-${key}`)
  const cond = shapeOf(kind).filter.quick.find((c) => c.key === key)
  const set = (more, typing) => setQuick(kind, key, more && { key, ...more }, typing)
  const form = formOf(kind, key)
  if (form === 'pick') return checkList(anchor, kind, key, cond?.op === 'in' ? cond.value : [], (value) => set(value.length ? { op: 'in', value } : null), key !== 'stage' && { on: cond?.op === 'unset', send: (on) => set(on ? { op: 'unset', value: null } : null) })
  if (form === 'flag') return menu(anchor, [true, false].map((value) => ({ text: t(value ? 'flag.yes' : 'flag.no'), on: cond?.value === value, work: () => set({ op: 'eq', value }) })))
  if (form === 'day') {
    const during = cond?.op === 'during' ? cond.value : null
    return menu(anchor, [...PERIODS.map((p) => ({ text: t(`filter.period.${p}`), on: during === p, work: () => set({ op: 'during', value: p }) })), null,
      { text: t('filter.own_days'), icon: 'cal', on: isSpan(during) || undefined, work: () => writeChip(kind, key, { key, op: 'during', value: isSpan(during) ? during : { from: null, to: null } }) },
      { text: t('filter.op.unset'), on: cond?.op === 'unset', work: () => set({ op: 'unset', value: null }) }])
  }
  writeChip(kind, key, cond ?? newCond(kind, key))
}
function writeChip(kind, key, cond) {
  const box = h('div', { class: 'edit' })
  const fill = () => box.replaceChildren(h('span', { class: 'label' }, t(`field.${key}`)), ...[condForm(kind, cond, 'quick', (now, typing) => {
    cond = now
    setQuick(kind, key, isWhole(now) ? now : null, true)
    if (!typing) { fill(); byId('quick-op')?.focus() }
  })].flat(3).filter(Boolean))
  fill()
  popover(byId(`chip-${key}`), box, { cls: 'edit-box', label: t(`field.${key}`) })
}

// ---------- the panel ----------
function openFilters(kind) {
  if (SIDE?.name === 'filters') return setSide(null)
  return setSide('filters', { kind })
}
/** `edit` changes a copy of the groups. Read anew each time: while a person types, the panel is not drawn again. */
function setGroups(kind, edit, typing) {
  const { filter } = shapeOf(kind)
  const any = structuredClone(filter.any)
  edit(any)
  return change(kind, { filter: { ...filter, any: any.filter((group) => group.length) } }, { typing })
}
PANELS.filters = {
  load: async () => ({}),
  draw(side) {
    const { kind } = side
    const { quick, any } = shapeOf(kind).filter
    const still = side.shown
    side.shown = true
    const add = (g) => (e) => pickField(e.currentTarget, kind, [], async (key) => {
      await setGroups(kind, (all) => (all[g] ??= []).push(newCond(kind, key)))
      const id = `cond-${g}-${(any[g]?.length ?? 0)}`
      byId(id)?.focus()
    })
    const line = (cond, g, i) => h('div', { class: 'cond', id: `line-${g}-${i}` }, h('div', { class: 'cond-name' }, h('b', { class: 'cut gap' }, t(`field.${cond.key}`)), icoBtn('x', t('filter.drop', { name: t(`field.${cond.key}`) }), () => setGroups(kind, (all) => all[g].splice(i, 1)), { class: 'small' })),
      condForm(kind, cond, `cond-${g}-${i}`, (now, typing) => setGroups(kind, (all) => { all[g][i] = now }, typing)))
    const group = (conds, g) => [g > 0 && h('p', { class: 'joint' }, t('filter.or')), h('section', { class: 'conds', 'aria-label': t('filter.group', { n: g + 1 }) },
      h('header', {}, h('h3', { class: 'gap' }, t('filter.group', { n: g + 1 })), icoBtn('copy', t('filter.copy_group', { n: g + 1 }), () => setGroups(kind, (all) => all.splice(g + 1, 0, structuredClone(all[g]))), { class: 'small', disabled: any.length >= LIMIT }), icoBtn('trash', t('filter.remove_group', { n: g + 1 }), () => setGroups(kind, (all) => all.splice(g, 1)), { class: 'small' })),
      conds.map((cond, i) => [i > 0 && h('p', { class: 'hint' }, t('filter.and')), line(cond, g, i)]),
      btn([svg('plus', 14), t('filter.add_cond')], add(g), 'quiet small', { disabled: conds.length >= LIMIT, title: conds.length >= LIMIT ? t('filter.limit') : null }))]
    const on = quick.filter(isWhole)
    return h('aside', { class: 'side filters' + (still ? ' still' : ''), 'aria-label': t('filter.title') }, h('header', {}, h('h2', { class: 'gap' }, t('filter.title')), icoBtn('x', t('do.close'), () => setSide(null))),
      h('div', { class: 'in', id: 'filters-in' },
        on.length > 0 && [h('p', { class: 'label' }, t('filter.quick')), h('div', { class: 'cond-chips' }, on.map((c) => h('span', { class: 'chip-box on' }, h('span', { class: 'chip cut' }, t('filter.chip', { name: t(`field.${c.key}`), value: condText(kind, c) })), icoBtn('x', t('filter.drop', { name: t(`field.${c.key}`) }), () => setQuick(kind, c.key, null), { class: 'small' })))), h('p', { class: 'joint' }, t('filter.and'))],
        any.length ? any.map(group) : h('p', { class: 'hint' }, t('filter.explain')),
        btn([svg('plus', 14), t(any.length ? 'filter.add_group' : 'filter.add_cond')], add(any.length), 'small add-group', { id: 'group-add', disabled: any.length >= LIMIT, title: any.length >= LIMIT ? t('filter.limit') : null })),
      h('footer', {}, btn(t('filter.clear'), () => clearNarrowing(kind), 'quiet small', { disabled: !on.length && !any.length })))
  },
}

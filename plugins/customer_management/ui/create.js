// The panel that makes a contact, a company or a deal, and the windows that look for records.
const SHOWN = {
  contact: ['email', 'first', 'last', 'job', 'phone', 'owner', 'lifecycle', 'company'],
  company: ['name', 'website', 'domain', 'industry', 'phone', 'owner'],
  deal: ['name', 'stage', 'amount', 'close', 'owner', 'dtype', 'priority', 'contact', 'company'],
}
const KIND_NAMES = ['contact', 'company', 'deal']

// ---------- small tools ----------
/** The host of a web address, as a company's domain is kept. Null when it is not one yet. */
function hostOf(text) {
  const host = text.trim().toLowerCase().replace(/^[a-z]+:\/\//, '').replace(/^www\./, '').split(/[/?#:]/)[0]
  return /^[^\s.@]+(\.[^\s.@]+)+$/.test(host) ? host : null
}
/** The closing day a new deal starts with, by the rule in the settings. */
function closeDefault({ how, days } = S.settings.close_rule, stageKind = 'open') {
  if (stageKind !== 'open') return S.today
  if (how === 'none') return null
  if (how === 'days') return plusDays(S.today, days)
  const [y, m] = S.today.split('-').map(Number)
  return isoOf(new Date(y, m + (how === 'next_month_end' ? 1 : 0), 0))
}
/** A label, a control and the reason it was refused. Not a `<label>` around everything: lists with buttons stand in here too. */
function formRow(key, label, ...content) {
  const bad = h('span', { class: 'bad', role: 'alert' })
  const head = h('span', {}, h('label', { for: `f-${key}` }, label))
  const node = h('div', { class: 'field' }, head, content, bad)
  return {
    node,
    must: (on) => { head.className = on ? 'must' : '' },
    wrong(text) {
      bad.textContent = text ?? ''
      const input = node.querySelector('input, select, textarea')
      if (text) input?.setAttribute('aria-invalid', 'true')
      else input?.removeAttribute('aria-invalid')
    },
  }
}

// ---------- a field with a list under it ----------
let openList = null
/** Closes the list under a field. True when there was one, so that Escape does nothing else. */
function shutList() {
  if (!openList) return false
  openList()
  return true
}
/** `options(q)` gives `[{ text, sub, face, icon, work } | { label }]`. The list opens on typing, a press or the arrow keys. */
function combo(input, options) {
  const id = `${input.id}-list`
  const list = h('div', { class: 'combo-list', role: 'listbox', id, 'aria-label': input.getAttribute('aria-label'), hidden: true })
  const node = h('div', { class: 'combo' }, input, list)
  let at = -1
  let asked = 0
  const rows = () => [...list.querySelectorAll('[role=option]')]
  const shut = () => {
    asked++
    list.hidden = true
    at = -1
    input.setAttribute('aria-expanded', 'false')
    input.removeAttribute('aria-activedescendant')
    if (openList === shut) openList = null
  }
  const mark = (n) => {
    const all = rows()
    if (!all.length) return
    at = (n + all.length) % all.length
    all.forEach((r, i) => r.setAttribute('aria-selected', i === at))
    input.setAttribute('aria-activedescendant', all[at].id)
    all[at].scrollIntoView({ block: 'nearest' })
  }
  const show = async () => {
    const mine = ++asked
    const found = await options(input.value.trim())
    if (mine !== asked || !input.isConnected) return
    if (!found.length) return shut()
    list.replaceChildren(...found.map((o, i) => (o.label ? h('div', { class: 'label' }, o.label)
      : h('button', { type: 'button', role: 'option', id: `${id}-${i}`, class: 'item', tabindex: -1, 'aria-selected': false, onclick: () => { shut(); o.work() } }, o.face ?? (o.icon && svg(o.icon, 15)), h('span', { class: 'gap cut' }, o.text), o.sub && h('span', { class: 'hint cut' }, o.sub)))))
    if (openList !== shut) openList?.()
    openList = shut
    at = -1
    list.hidden = false
    input.setAttribute('aria-expanded', 'true')
    list.scrollIntoView({ block: 'nearest' })
  }
  for (const [k, v] of Object.entries({ role: 'combobox', 'aria-expanded': 'false', 'aria-controls': id, 'aria-autocomplete': 'list' })) input.setAttribute(k, v)
  const soon = later(show, 140)
  input.addEventListener('input', soon)
  input.addEventListener('click', show)
  input.addEventListener('keydown', (e) => {
    if (e.isComposing) return
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); if (list.hidden) show(); else mark(at + (e.key === 'ArrowDown' ? 1 : at < 0 ? 0 : -1)) }
    if (e.key === 'Enter' && !list.hidden && at >= 0) { e.preventDefault(); e.stopPropagation(); rows()[at].click() }
  })
  node.addEventListener('focusout', (e) => { if (!node.contains(e.relatedTarget)) shut() })
  list.addEventListener('pointerdown', (e) => e.preventDefault())
  return { node, show, shut }
}
/** Chosen records as chips and a field that looks for more. `add` also takes a name that is not there yet, once. */
function tieField(kind, chosen, { add = false, onchange = () => {} } = {}) {
  let ties = [...chosen]
  let fresh = null
  const input = h('input', { id: `f-${kind}`, 'aria-label': t(`field.${kind}`), placeholder: t(`create.find_${kind}`), autocomplete: 'off', maxlength: 300 })
  const chips = h('div', { class: 'chips' })
  const changed = () => { input.value = ''; fill(); onchange() }
  const chip = (mark, text, drop) => h('span', { class: 'tie-chip' }, mark, h('span', { class: 'cut' }, text), icoBtn('x', t('create.untie', { name: text }), drop, { class: 'small' }))
  const fill = () => {
    chips.replaceChildren(...ties.map((x) => chip(face(kind, x.name), x.name, () => { ties = ties.filter((y) => y !== x); changed(); input.focus() })),
      ...(fresh ? [chip(face(kind, fresh), t('create.fresh', { name: fresh }), () => { fresh = null; changed(); input.focus() })] : []))
    chips.hidden = !ties.length && !fresh
  }
  const box = combo(input, async (q) => {
    const got = await call('find', { q, kinds: [kind], not: ties.map((x) => x.id), limit: 6 }).catch(() => ({}))
    const rows = (got[kind] ?? []).map((x) => ({ text: x.name, sub: x.sub, face: face(kind, x.name), work: () => { ties.push(x); changed() } }))
    if (add && q && !fresh) rows.push({ text: t(`create.new_${kind}`, { name: q }), icon: 'plus', work: () => { fresh = q; changed() } })
    return rows.length ? rows : q ? [{ label: t('find.none') }] : []
  })
  fill()
  return {
    node: h('div', { class: 'tie-field' }, chips, box.node), ids: () => ties.map((x) => x.id), chosen: () => ties, fresh: () => fresh, left: () => input.value.trim(),
    take() { fresh = input.value.trim(); changed() },
    clear() { ties = []; fresh = null; changed() },
  }
}

// ---------- making a record ----------
let creating = null
/** `preset`: `{ v, links: [Lite], before, then(id) }`. */
async function openCreate(kind, preset = {}) {
  if (creating && !await creating.close()) return
  const given = preset.v ?? {}
  const links = preset.links ?? []
  const others = links.filter((x) => !SHOWN[kind].includes(x.kind))
  const rows = {}
  const ties = {}
  let source = null
  let closeTouched = 'close' in given
  let domainFilled = null
  let busy = false
  const start = (key) => {
    if (key in given) return given[key]
    if (key === 'owner') return S.settings.me || null
    if (key === 'stage') return S.stages[0].id
    if (key === 'close') return closeDefault(undefined, stageOf(given.stage ?? S.stages[0].id)?.kind)
    return null
  }
  const row = (key) => {
    if (rows[key]) return rows[key]
    if (key === 'company' || key === 'contact') {
      const tie = ties[key] = tieField(key, links.filter((x) => x.kind === key), { add: key === 'company', onchange: () => check() })
      return rows[key] = { ...formRow(key, t(`field.${key}`), tie.node), read: () => (tie.ids().length || tie.fresh() ? true : null) }
    }
    const c = control(kind, key, start(key))
    let body = c.node
    if (kind === 'company' && key === 'name') body = nameField(c.node)
    if (key === 'website') c.node.addEventListener('input', () => {
      const domain = row('domain').control
      if (domain.value && domain.value !== domainFilled) return
      domain.value = domainFilled = hostOf(c.node.value) ?? ''
    })
    if (key === 'stage') c.node.addEventListener('change', () => {
      if (!closeTouched) rows.close.control.value = closeDefault(undefined, stageOf(c.read()).kind) ?? ''
      drawAround(layout)
    })
    if (key === 'close') c.node.addEventListener('input', () => { closeTouched = true })
    return rows[key] = { ...formRow(key, t(`field.${key}`), body), read: c.read, control: c.node }
  }
  /** The name of a company, with the names other plugins have. */
  const nameField = (input) => {
    const from = h('div', { class: 'from' })
    const offers = (q) => SUGGESTED.companies.filter((c) => c.name.toLowerCase().includes(q.toLowerCase())).slice(0, 30)
    const box = combo(input, async (q) => {
      const found = offers(q).filter((c) => c.name !== q)
      const read = found.length && SUGGESTED.read_on ? [{ label: t('create.read_on', { day: dayText(SUGGESTED.read_on) }) }] : []
      return [...found.map((c) => ({ text: c.name, sub: t(`from.${c.plugin}`), icon: 'build', work: () => { source = c; input.value = c.name; tell(); check() } })), ...read]
    })
    const tell = () => {
      if (source && input.value.trim() !== source.name) source = null
      const n = SUGGESTED.companies.length
      from.replaceChildren(...(source ? [h('span', { class: 'hint' }, t(`from.${source.plugin}`))]
        : !input.value && n ? [h('button', { class: 'link small', type: 'button', onclick: () => { input.focus(); box.show() } }, t('create.offers', { n }))] : []))
    }
    input.addEventListener('input', tell)
    suggestNames().then(tell)
    tell()
    return [box.node, from]
  }
  const required = () => {
    if (kind === 'company') return ['name']
    return kind === 'deal' ? ['name', 'stage', ...stageOf(row('stage').read()).required] : []
  }
  const extra = S.fields[kind].filter((f) => f.edit && given[f.key] != null && !SHOWN[kind].includes(f.key)).map((f) => f.key)
  const recent = h('input', { type: 'checkbox', checked: true, id: 'f-recent' })
  const recentRow = h('label', { class: 'check' }, recent, h('span', {}, t('create.recent')))
  const form = h('div', { class: 'form' })
  const layout = () => {
    const must = required()
    const hung = must.slice(2)
    const depends = hung.length > 0 && h('div', { class: 'depends' }, h('span', { class: 'hint' }, t('create.required', { stage: stageOf(row('stage').read()).name })), hung.map((k) => row(k).node))
    const plainKeys = [...SHOWN[kind], ...extra].filter((k) => !hung.includes(k))
    form.replaceChildren(...plainKeys.flatMap((k) => [row(k).node, ...(k === 'stage' && depends ? [depends] : [])]),
      ...(kind === 'deal' ? [recentRow] : []),
      ...(others.length ? [h('p', { class: 'hint' }, t('create.others', { names: others.map((x) => x.name).join(', ') }))] : []))
    for (const [k, r] of Object.entries(rows)) r.must(must.includes(k))
    check()
  }
  const values = () => {
    const v = {}
    for (const key of [...new Set([...SHOWN[kind], ...extra, ...(kind === 'deal' ? required() : [])])]) if (!ties[key]) v[key] = row(key).read()
    return v
  }
  const print = () => JSON.stringify([form.isConnected && [...form.querySelectorAll('input:not([type=checkbox]), select, textarea')].map((n) => [n.id, n.value]), Object.values(ties).map((x) => [x.ids(), x.fresh()])])
  const ready = () => (kind === 'contact' ? ['first', 'last', 'email'].some((k) => row(k).read()) : required().every((k) => { const v = row(k).read(); return v !== null && v !== '' }))
  const check = () => {
    recentRow.hidden = !(ties.contact?.ids().length || ties.company?.ids().length)
    one.disabled = more.disabled = busy || !ready()
    hint.hidden = !one.disabled || busy
  }
  const said = h('div', { class: 'told', role: 'alert' })
  const close = async (by) => {
    if (by === 'escape' && shutList()) return false
    if (busy || !await mayDiscard(print() !== clean)) return false
    done()
    return true
  }
  const done = () => { creating = null; shutList(); own.remove() }
  const send = async (again) => {
    if (busy || !ready()) return
    said.replaceChildren()
    Object.values(rows).forEach((r) => r.wrong())
    if (ties.company?.left() && !ties.company.fresh()) ties.company.take()
    if (ties.contact?.left()) return row('contact').wrong(t('create.pick_one'))
    const v = values()
    const broken = Object.keys(v).filter((k) => v[k] === undefined)
    if (broken.length) return refuse(broken.map((k) => ({ field: k, error: badKey(fieldOf(kind, k).type) })))
    const ids = [...new Set([...['company', 'contact'].flatMap((k) => ties[k]?.ids() ?? []), ...others.map((x) => x.id)])]
    const fresh = ties.company?.fresh()
    const args = { kind, v: Object.fromEntries(Object.entries(v).filter(([k, x]) => x !== null || k === 'owner' || k === 'close')), links: ids }
    if (ties.company?.ids().length) args.main = ties.company.ids()[0]
    if (fresh) args.new_company = fresh
    if (!recentRow.hidden && kind === 'deal') args.recent = recent.checked
    if ('before' in preset) args.before = preset.before
    if (source) args.source = { plugin: source.plugin, row: source.id }
    busy = true
    check()
    const answer = await run(() => call('rec.add', args))
    busy = false
    check()
    if (!answer || !own.node.isConnected) return
    if (answer.dup) return tellDup(answer.dup)
    if (answer.bad) return refuse(answer.bad)
    if (answer.missing) { layout(); return refuse(answer.missing.map((k) => ({ field: k, error: 'bad.empty' }))) }
    if (!answerOk(answer)) return
    undoable(t(`create.done_${kind}`), answer.batch)
    if (again) return restart()
    done()
    if (preset.then) preset.then(answer.id)
    else openRecord(answer.id)
  }
  const refuse = (list) => {
    const lost = list.filter((b) => !rows[b.field]?.node.isConnected)
    for (const b of list) rows[b.field]?.wrong(t(b.error))
    if (lost.length) said.replaceChildren(h('span', {}, lost.map((b) => t(b.error)).join(' ')))
    form.querySelector('[aria-invalid=true]')?.focus()
  }
  const tellDup = ({ id, name, trashed }) => said.replaceChildren(h('span', { class: 'gap' }, t(trashed ? 'dup.trash' : 'dup.title', { name })), trashed
    ? btn(t('do.restore'), async () => { if (await close() && answerOk(await run(() => call('rec.restore', { ids: [id] })) ?? { gone: 'purged' })) openRecord(id) }, 'small')
    : btn(t('do.open'), async () => { if (await close()) openRecord(id) }, 'small'))
  /** Empties the panel for the next one. The stage and the owner stay. */
  const restart = () => {
    for (const key of extra.splice(0)) delete rows[key]
    for (const [key, r] of Object.entries(rows)) if (r.control && key !== 'stage' && key !== 'owner') r.control.value = ''
    Object.values(ties).forEach((x) => x.clear())
    others.length = 0
    source = domainFilled = null
    closeTouched = false
    if (rows.close) rows.close.control.value = closeDefault(undefined, stageOf(rows.stage.read()).kind) ?? ''
    rows.name?.control.dispatchEvent(new Event('input'))
    shutList()
    layout()
    form.querySelector('input').focus()
    clean = print()
  }
  const one = btn(t('create.one'), () => send(false), 'accent', { id: 'create' })
  const more = btn(t('create.more'), () => send(true), '', { id: 'create-more' })
  const hint = h('p', { class: 'hint' }, t(`create.need_${kind}`))
  const title = t(`create.title_${kind}`)
  const panel = h('aside', { class: 'side over create', role: 'dialog', 'aria-label': title }, h('header', {}, h('h2', { class: 'gap' }, title), icoBtn('x', t('do.close'), () => close())),
    h('div', { class: 'in' }, form), h('footer', {}, said, hint, one, more, btn(t('do.cancel'), () => close(), 'quiet')))
  layout()
  panel.addEventListener('input', () => check())
  panel.addEventListener('change', () => check())
  panel.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || e.isComposing) return
    if (e.target.matches('input:not([type=checkbox], [role=combobox])') || ((e.metaKey || e.ctrlKey) && e.target.matches('input, textarea, select'))) { e.preventDefault(); send(false) }
  })
  const own = layer(panel, { close, focus: form.querySelector('input') })
  creating = { close }
  let clean = print()
}

/** Asks for what a stage needs: a small window. Gives the values, or null. A contact or a company is tied to `rec` right away, or handed to `tie`. */
function askMissing(answer, rec, tie = async (lites) => { const got = await run(() => call('link', { a: rec.id, b: lites.map((x) => x.id), on: true })); return got && answerOk(got) }) {
  return new Promise((resolve) => {
    const stage = stageOf(answer.stage)
    const rows = answer.missing.map((key) => {
      if (key === 'company' || key === 'contact') {
        const ties = tieField(key, [], { onchange: () => check() })
        return { key, ties, ...formRow(key, t(`field.${key}`), ties.node), read: () => (ties.ids().length ? ties.chosen() : null) }
      }
      const c = control('deal', key, key === 'close' ? S.today : null)
      return { key, ...formRow(key, t(`field.${key}`), c.node), read: c.read }
    })
    let given = null
    const save = async () => {
      const bad = rows.filter((r) => r.read() === undefined)
      rows.forEach((r) => r.wrong(bad.includes(r) ? t(badKey(fieldOf('deal', r.key).type)) : ''))
      if (bad.length || go.disabled) return
      const ties = rows.filter((r) => r.ties).flatMap((r) => r.read())
      if (ties.length && !await tie(ties)) return
      given = Object.fromEntries(rows.filter((r) => !r.ties).map((r) => [r.key, r.read()]))
      win.done()
    }
    const go = btn(t('missing.save'), save, 'accent', { id: 'missing-save' })
    const check = () => { go.disabled = rows.some((r) => r.read() === null) }
    const form = h('div', { class: 'form' }, h('p', { class: 'hint' }, t('missing.body', { n: rows.length })), rows.map((r) => { r.must(true); return r.node }))
    form.addEventListener('input', check)
    form.addEventListener('change', check)
    form.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.matches('input:not([role=combobox])')) { e.preventDefault(); save() } })
    check()
    const win = openWindow((w) => ({ title: t('missing.title', { stage: stage?.name ?? t('field.stage') }), body: form, foot: [go, btn(t('do.cancel'), () => w.close(), 'quiet')] }), { size: 'narrow', onclose: () => resolve(given) })
    const own = LAYERS.at(-1)
    const leave = own.close
    own.close = (by) => (by === 'escape' && shutList()) || leave()
    check()
  })
}

// ---------- looking for records ----------
/** A search field over groups of records. The arrow keys move, Enter chooses. `mark(lite)` says whether it is checked. */
function seeker({ kinds, not = [], limit = 8, mark, choose, add }) {
  let at = 0
  let asked = 0
  const input = h('input', { type: 'text', id: 'seek', role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'seek-list', 'aria-label': t('find.label'), placeholder: t(kinds.length > 1 ? 'find.all_hint' : `create.find_${kinds[0]}`), autocomplete: 'off', maxlength: 300 })
  const list = h('div', { class: 'seek-list', id: 'seek-list', role: 'listbox', 'aria-label': t('find.results'), 'aria-multiselectable': mark ? 'true' : null }, h('div', { class: 'wait-line' }), h('div', { class: 'wait-line' }))
  const rows = () => [...list.querySelectorAll('.item')]
  const light = (n) => {
    const all = rows()
    if (!all.length) return input.removeAttribute('aria-activedescendant')
    at = (n + all.length) % all.length
    all.forEach((r, i) => { r.classList.toggle('lit', i === at); if (!mark) r.setAttribute('aria-selected', i === at) })
    input.setAttribute('aria-activedescendant', all[at].id)
    all[at].scrollIntoView({ block: 'nearest' })
  }
  const item = (x) => h('button', { type: 'button', class: 'item', role: 'option', id: `seek-${x.id}`, 'data-id': x.id, tabindex: -1, 'aria-selected': mark ? mark(x) : false, onclick: () => { choose(x); if (mark) { list.querySelector(`[data-id="${x.id}"]`)?.setAttribute('aria-selected', mark(x)); input.focus() } } },
    mark && h('span', { class: 'box-mark', 'aria-hidden': 'true' }, svg('check', 12)), face(x.kind, x.name), h('span', { class: 'gap' }, h('span', { class: 'cut name' }, x.name), x.sub && h('span', { class: 'hint cut' }, x.sub)))
  const look = async () => {
    const mine = ++asked
    const q = input.value.trim()
    let got
    try { got = await call('find', { q, kinds, not, limit }) } catch (e) {
      if (mine === asked) list.replaceChildren(h('div', { class: 'nothing' }, h('p', {}, errorText(e)), btn(t('do.retry'), look, 'small')))
      return
    }
    if (mine !== asked) return
    const groups = kinds.filter((k) => got[k]?.length)
    const makers = add && q ? kinds.map((k) => h('button', { type: 'button', class: 'item', id: `seek-new-${k}`, role: 'option', tabindex: -1, 'aria-selected': false, onclick: () => add(k, q) }, svg('plus', 15), h('span', { class: 'gap cut' }, t(`create.new_${k}`, { name: q })))) : []
    list.replaceChildren(...(groups.length ? groups.map((k) => h('div', { role: 'group', 'aria-label': t(`kind.${k}`) }, h('div', { class: 'label' }, t(q ? `kind.${k}` : `find.recent_${k}`)), got[k].map(item)))
      : [h('div', { class: 'nothing' }, h('h2', {}, t(q ? 'find.none' : 'find.empty')), q && h('p', {}, t('find.none_hint')))]), ...makers)
    light(0)
  }
  input.addEventListener('input', later(look, 120))
  input.addEventListener('keydown', (e) => {
    if (e.isComposing) return
    const way = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (way) { e.preventDefault(); light(at + way) }
    if (e.key === 'Enter') { e.preventDefault(); rows()[at]?.click() }
  })
  look()
  return { input, node: h('div', { class: 'seeker' }, h('div', { class: 'search' }, svg('search', 15), input), list) }
}
const personFrom = (text) => {
  if (text.includes('@')) return { email: text }
  const words = text.split(/\s+/)
  return words.length > 1 ? { first: words.slice(0, -1).join(' '), last: words.at(-1) } : { first: text }
}
/** Looks for records to choose. `done(ids, lites)` runs once. `add` lets the person make one that is not there. */
function openPicker({ kinds, not = [], many = false, add = false }, done) {
  const chosen = new Map()
  const finish = (lites) => { win.done(); done(lites.map((x) => x.id), lites) }
  const go = many && btn('', () => finish([...chosen.values()]), 'accent', { id: 'pick' })
  const count = () => { if (go) { go.disabled = !chosen.size; go.textContent = t('pick.done', { n: chosen.size }) } }
  const find = seeker({
    kinds, not, mark: many ? (x) => chosen.has(x.id) : null,
    choose: (x) => { if (!many) return finish([x]); if (!chosen.delete(x.id)) chosen.set(x.id, x); count() },
    add: add && ((kind, name) => {
      const before = [...chosen.values()]
      win.done()
      openCreate(kind, { v: kind === 'contact' ? personFrom(name) : { name }, then: (id) => done([...before.map((x) => x.id), id], [...before, { id, kind, name, sub: '' }]) })
    }),
  })
  count()
  const win = openWindow((w) => ({ title: t(kinds.length === 1 ? `pick.title_${kinds[0]}` : 'pick.title'), body: find.node, foot: go && [go, btn(t('do.cancel'), () => w.close(), 'quiet')] }), { size: 'seek' })
}
function openFinder() {
  const find = seeker({ kinds: KIND_NAMES, choose: (x) => { win.done(); openRecord(x.id) } })
  const win = openWindow(() => ({ title: t('nav.find'), body: find.node, foot: h('p', { class: 'hint' }, t('find.keys')) }), { size: 'seek' })
}

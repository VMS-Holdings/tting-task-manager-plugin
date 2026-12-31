// Pasting a talk: a text goes in, cards to check come out, and only what is checked is saved.
const PASTE_TOP = 8000
/** The one being written, read or checked. It outlives its window while the model reads. */
let PASTE = null
const PASTE_ORDER = ['company', 'contact', 'deal', 'activity', 'task']
const OP_CLS = { new: 'c7', edit: 'wait', tie: 'brand' }
const ACT_TYPES = ['note', 'call', 'meeting', 'message']

function openPaste(rec) {
  if (!PASTE) PASTE = { step: 'write', text: '', rec: rec ?? null, items: [], by: null, turn: 0, win: null }
  if (PASTE.win) return
  const p = PASTE
  p.hidden = false
  p.win = openWindow((win) => ({ write: pasteWrite, wait: pasteWait, check: pasteCheck })[p.step](p, win), {
    size: 'mid',
    dirty: () => !p.hidden && !p.saved && p.text.trim() !== '',
    onclose() { p.win = null; if (!p.hidden) { p.turn++; if (PASTE === p) PASTE = null } },
  })
}
const pasteStep = (p, step) => { p.step = step; p.win?.redraw(); p.win?.box.querySelector(step === 'write' ? '#paste-text' : 'footer button')?.focus() }

// ---------- writing ----------
function pasteWrite(p) {
  const text = h('textarea', { id: 'paste-text', rows: 9, 'aria-label': t('paste.label'), placeholder: t('paste.hint') }, p.text)
  const count = h('span', { class: 'hint num' })
  const read = btn([svg('spark'), t('paste.read')], () => pasteRead(p), 'ai', { id: 'paste-read' })
  const plainly = btn(t('paste.plain'), () => pastePlain(p), 'quiet', { id: 'paste-plain' })
  const example = h('section', { class: 'example' }, h('header', {}, h('span', { class: 'label gap' }, t('paste.example')), btn(t('paste.use_example'), () => { text.value = p.text = t('paste.example_text'); check(); text.focus() }, 'small')), h('p', {}, t('paste.example_text')))
  const check = () => {
    const n = [...p.text].length
    read.disabled = plainly.disabled = !p.text.trim() || n > PASTE_TOP
    count.className = n > PASTE_TOP ? 'bad num' : 'hint num'
    count.textContent = n > PASTE_TOP ? t('paste.too_long', { n, top: PASTE_TOP }) : t('paste.count', { n, top: PASTE_TOP })
    example.hidden = p.text.trim() !== ''
  }
  text.addEventListener('input', () => { p.text = text.value; check() })
  text.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !read.disabled) { e.preventDefault(); pasteRead(p) } })
  check()
  return {
    title: t('paste.title'),
    body: h('div', { class: 'form' }, h('p', { class: 'hint' }, t('paste.body')), p.rec && h('div', { class: 'chips' }, h('span', { class: 'tie-chip' }, face(p.rec.kind, p.rec.name), h('span', { class: 'cut' }, t('paste.about', { name: p.rec.name })))), text, count, example),
    foot: [read, plainly],
  }
}
async function pasteRead(p) {
  const mine = ++p.turn
  pasteStep(p, 'wait')
  let got = null
  try { got = await call('ai.paste', { text: p.text, ...(p.rec && { record: p.rec.id }) }) } catch (e) { if (mine === p.turn) sayError(e) }
  if (mine !== p.turn) return
  if (got) Object.assign(p, { items: got.items.map(pasteItem), by: got.by, problem: null })
  pasteStep(p, got ? 'check' : 'write')
  if (p.hidden) say(t(got ? 'paste.ready' : 'paste.failed'), { acts: [[t(got ? 'paste.look' : 'do.open'), () => openPaste()]], ms: 30_000 })
}
/** The whole text as one note, without asking a model. */
async function pastePlain(p) {
  const mine = ++p.turn
  const now = (await call('boot').catch(() => S)).now
  if (mine !== p.turn) return
  const tied = p.rec ? [{ ref: 'r', what: p.rec.kind, op: 'tie', id: p.rec.id, name: p.rec.name }] : []
  p.items = [...tied, { ref: 'a', what: 'activity', op: 'new', id: null, name: '', v: { type: 'note', body: p.text.trim(), at: now }, links: tied.map((x) => x.ref) }].map(pasteItem)
  Object.assign(p, { by: null, problem: null })
  pasteStep(p, 'check')
}
const pasteItem = (x) => ({ v: {}, was: {}, links: [], choices: [], check: [], ...x, on: true, wrong: {}, all: { ...x.v }, picked: !x.choices?.length || x.id != null })

// ---------- waiting ----------
function pasteWait(p, win) {
  return {
    title: h('span', { class: 'waiting', role: 'status' }, spin(), t('paste.waiting')),
    body: pasteSplit(p, ['40%', '100%', '80%', '55%', '100%', '65%'].map((width) => h('div', { class: 'wait-line', style: `width:${width}` }))),
    foot: [btn(t('do.cancel'), () => { p.turn++; pasteStep(p, 'write') }), btn(t('paste.meanwhile'), () => { p.hidden = true; win.done() }, 'quiet', { id: 'paste-hide' })],
  }
}
const pasteSplit = (p, right) => h('div', { class: 'split' }, h('div', {}, h('p', { class: 'label' }, t('paste.given')), h('div', { class: 'source', tabindex: 0, role: 'group', 'aria-label': t('paste.given') }, p.text)), h('div', { class: 'cards' }, right))

// ---------- checking ----------
const pasteOn = (p) => p.items.filter((x) => x.on)
/** Why it cannot be saved yet, as a text key. */
function pasteBlock(p) {
  const on = pasteOn(p)
  const refs = new Set(on.map((x) => x.ref))
  if (!on.length) return 'paste.none_on'
  if (on.some((x) => !x.picked)) return 'paste.pick_first'
  if (on.some((x) => Object.values(x.wrong).some(Boolean))) return 'paste.fix_first'
  if (on.some((x) => x.what === 'activity' && !x.links.some((r) => refs.has(r)))) return 'paste.no_record'
  if (on.some((x) => x.what === 'activity' && (x.v.at == null || !(x.v.body || x.v.outcome)))) return 'paste.empty_act'
  if (on.some((x) => x.what === 'task' && !x.v.title)) return 'paste.no_title'
  if (on.some((x) => x.op === 'new' && ((x.what === 'company' || x.what === 'deal') ? !x.v.name : x.what === 'contact' && !(x.v.first || x.v.last || x.v.email)))) return 'paste.no_name'
  return null
}
function pasteCheck(p, win) {
  const save = btn('', () => pasteSave(p), 'accent', { id: 'paste-save' })
  const why = h('span', { class: 'hint gap', role: 'status' })
  const check = () => {
    const block = pasteBlock(p)
    save.disabled = !!block || p.busy
    save.textContent = t('paste.save', { n: pasteOn(p).filter((x) => x.op !== 'tie').length })
    why.textContent = block ? t(block) : ''
  }
  const groups = PASTE_ORDER.map((what) => [what, p.items.filter((x) => x.what === what)]).filter(([, list]) => list.length)
  const cards = [
    p.by === 'rules' && h('div', { class: 'notice' }, h('span', { class: 'gap' }, t('paste.rules')), btn(t('do.retry'), () => pasteRead(p), 'small')),
    p.problem && h('div', { class: 'notice bad-notice', role: 'alert' }, h('span', { class: 'gap' }, p.problem.text), p.problem.acts),
    groups.map(([what, list]) => h('section', { 'aria-label': t(`paste.group_${what}`) }, h('h3', { class: 'label' }, t(`paste.group_${what}`)), list.map((x) => pasteCard(p, x, check)))),
    !p.items.length && h('div', { class: 'nothing' }, h('p', {}, t('paste.nothing')), btn(t('paste.plain'), () => pastePlain(p))),
    p.items.some((x) => x.what === 'activity' || x.what === 'task') && btn([svg('link', 15), t('paste.tie_more')], () => pasteTie(p), 'quiet small', { id: 'paste-tie' }),
  ]
  check()
  return { title: t('paste.check'), body: pasteSplit(p, cards), foot: [save, btn(t('paste.back'), () => pasteStep(p, 'write'), 'quiet'), why] }
}
function pasteTie(p) {
  openPicker({ kinds: KIND_NAMES, many: true, not: p.items.map((x) => x.id).filter((id) => id != null) }, (ids, lites) => {
    pasteAdd(p, lites, p.items.filter((x) => x.what === 'activity' || x.what === 'task'))
    p.win?.redraw()
  })
}
function pasteAdd(p, lites, to) {
  for (const x of lites) {
    const ref = p.items.find((y) => y.id === x.id && KIND_NAMES.includes(y.what))?.ref ?? `more${x.id}`
    if (!p.items.some((y) => y.ref === ref)) p.items.push(pasteItem({ ref, what: x.kind, op: 'tie', id: x.id, name: x.name }))
    for (const y of to) if (!y.links.includes(ref)) y.links.push(ref)
  }
}
/** The record a card stands for, among those that look alike, or null for a new one. */
async function pastePick(p, x, lite) {
  if (!lite) Object.assign(x, { op: 'new', id: null, picked: true, v: { ...x.all }, was: {}, wrong: {} })
  else {
    const got = await call('record', { id: lite.id }).catch((e) => (sayError(e), null))
    if (!got?.rec) return
    const named = ['name', 'first', 'last', 'stage']
    const v = Object.fromEntries(Object.entries(x.all).filter(([k, value]) => !named.includes(k) && value != null && value !== got.rec.v[k]))
    Object.assign(x, { op: Object.keys(v).length ? 'edit' : 'tie', id: lite.id, name: lite.name, picked: true, v, was: Object.fromEntries(Object.keys(v).map((k) => [k, got.rec.v[k] ?? null])), wrong: {} })
  }
  p.problem = null
  p.win?.redraw()
}
function pasteCard(p, x, check) {
  const isRecord = KIND_NAMES.includes(x.what)
  const name = isRecord ? x.name || x.v.name || [x.v.last, x.v.first].filter(Boolean).join(' ') || x.v.email || t(`kind.${x.what}`) : x.what === 'task' ? t('kind.task') : t(`kind.${x.v.type}`)
  const words = !x.picked ? t('paste.op_which') : x.op === 'tie' ? t(`paste.op_tie_${x.what}`) : t(`paste.op_${x.op}`)
  const on = h('input', { type: 'checkbox', checked: x.on, 'aria-label': t('paste.take', { name }), onchange: () => { x.on = on.checked; card.classList.toggle('off', !x.on); check() } })
  const which = x.choices.length > 0 && h('select', { id: `p-${x.ref}-which`, 'aria-label': t('paste.which', { name }), onchange: (e) => { const v = e.target.value; pastePick(p, x, v === 'new' ? null : x.choices.find((c) => String(c.id) === v)) } },
    !x.picked && h('option', { value: '' }, t('paste.choose')), x.choices.map((c) => h('option', { value: c.id }, [c.name, c.sub].filter(Boolean).join(' · '))), h('option', { value: 'new' }, t(`paste.new_${x.what}`)))
  if (which) which.value = !x.picked ? '' : x.id ?? 'new'
  const cells = !x.picked ? [] : isRecord ? pasteValues(p, x, check) : x.what === 'task' ? pasteTask(x, check) : pasteAct(p, x, check)
  const card = h('section', { class: 'found' + (x.on ? '' : ' off'), 'data-id': x.ref },
    h('header', {}, on, isRecord ? face(x.what, name) : kindMark(x.what === 'task' ? 'task' : x.v.type), h('b', { class: 'cut', title: name }, name), pill(words, x.picked ? OP_CLS[x.op] : 'wait')),
    which && h('div', { class: 'cells compact one' }, pasteCell(t('paste.which_label'), which)),
    cells.length > 0 && h('div', { class: 'cells compact' }, cells))
  return card
}
/** `ask` takes the mark of an unsure day away for good, once the person has changed it. */
function pasteCell(label, node, { wide, was, drop, ask, bad } = {}) {
  const mark = ask && h('span', { class: 'ask' }, svg('bang', 13), t('paste.check_day'))
  if (ask) node.addEventListener('input', () => { ask(); mark.remove() })
  return h('div', { class: 'field' + (wide ? ' wide' : '') }, h('span', { class: 'cell-head' }, h('label', { for: node.id }, label), was && h('span', { class: 'was cut' }, was), drop), node, mark, bad)
}
const pasteAsk = (x, key) => x.check.includes(key) && (() => { x.check = x.check.filter((k) => k !== key) })
/** The values of a contact, a company or a deal. A change of what is there stands next to the value it has now. */
function pasteValues(p, x, check) {
  return Object.keys(x.v).filter((k) => fieldOf(x.what, k)?.edit).map((key) => {
    const { type } = fieldOf(x.what, key)
    const c = control(x.what, key, x.v[key], { id: `p-${x.ref}-${key}` })
    const bad = h('span', { class: 'bad', role: 'alert' })
    const read = () => {
      const value = c.read()
      x.wrong[key] = value === undefined
      bad.textContent = value === undefined ? t(badKey(type)) : ''
      if (value !== undefined) x.v[key] = x.all[key] = value
      check()
    }
    c.node.addEventListener('input', read)
    c.node.addEventListener('change', read)
    const label = t(`field.${key}`)
    const drop = x.op === 'edit' && icoBtn('x', t('paste.skip', { name: label }), () => { delete x.v[key]; delete x.was[key]; delete x.wrong[key]; if (!Object.keys(x.v).length) x.op = 'tie'; p.win.redraw() }, { class: 'small' })
    return pasteCell(label, c.node, { wide: type === 'long', was: x.op === 'edit' && t('paste.now', { value: plain(x.what, key, x.was[key]) }), drop, ask: pasteAsk(x, key), bad })
  })
}
function pasteSelect(x, key, options, names, after, empty = true) {
  const node = h('select', { id: `p-${x.ref}-${key}`, onchange: () => { x.v[key] = node.value || null; after() } }, empty && h('option', { value: '' }, t('edit.empty')), options.map((o) => h('option', { value: o }, names(o))))
  node.value = x.v[key] ?? ''
  return node
}
const pasteInput = (x, key, type, value, oninput) => h('input', { id: `p-${x.ref}-${key}`, type, value: value ?? '', ...(type === 'date' && { max: '2200-12-31' }), oninput: (e) => oninput(e.target) })
function pasteTask(x, check) {
  const set = (key) => (node) => { x.wrong[key] = node.validity.badInput; x.v[key] = node.value.trim() || null; if (key === 'due' && !x.v.due) x.v.due_time = null; check() }
  return [
    pasteCell(t('paste.f_title'), pasteInput(x, 'title', 'text', x.v.title, set('title')), { wide: true }),
    pasteCell(t('paste.f_due'), pasteInput(x, 'due', 'date', x.v.due, set('due')), { ask: pasteAsk(x, 'due') }),
    pasteCell(t('paste.f_time'), pasteInput(x, 'due_time', 'time', x.v.due_time, set('due_time'))),
    pasteCell(t('paste.f_task_type'), pasteSelect(x, 'task_type', ['todo', 'call', 'email'], (o) => t(`opt.task_type.${o}`), check, false)),
  ]
}
function pasteAct(p, x, check) {
  const { type } = x.v
  const [day, time] = x.v.at == null ? ['', ''] : dayTime(x.v.at)
  const end = x.v.end_at == null ? '' : dayTime(x.v.end_at)[1]
  const dayNode = pasteInput(x, 'day', 'date', day, () => moved())
  const timeNode = pasteInput(x, 'time', 'time', time, () => moved())
  const endNode = pasteInput(x, 'end', 'time', end, () => moved())
  const moved = () => {
    x.wrong.day = dayNode.validity.badInput
    x.v.at = dayNode.value ? msOf(dayNode.value, timeNode.value) : null
    if (type === 'meeting') {
      x.v.end_at = dayNode.value && endNode.value ? msOf(dayNode.value, endNode.value) : null
      if (x.v.end_at != null && x.v.end_at <= x.v.at) x.v.end_at = msOf(plusDays(dayNode.value, 1), endNode.value)
    }
    check()
  }
  const again = () => {
    const keep = { type: x.v.type, body: x.v.body, at: x.v.at, ...(['call', 'message'].includes(x.v.type) && { direction: x.v.direction ?? 'out' }), ...(x.v.type === 'message' && { channel: x.v.channel ?? 'email' }), ...(x.v.type === 'meeting' && x.v.at != null && { end_at: x.v.at + 36e5 }) }
    x.v = keep
    p.win.redraw()
  }
  const outcomes = { call: ['connected', 'no_answer', 'busy', 'voicemail', 'message', 'booked', 'wrong_number'], meeting: ['scheduled', 'completed', 'rescheduled', 'no_show', 'canceled'] }[type]
  return [
    pasteCell(t('paste.f_body'), h('textarea', { id: `p-${x.ref}-body`, rows: type === 'note' ? 6 : 3, maxlength: 20000, oninput: (e) => { x.v.body = e.target.value.trim() || null; check() } }, x.v.body ?? ''), { wide: true }),
    pasteCell(t('paste.f_type'), pasteSelect(x, 'type', ACT_TYPES, (o) => t(`kind.${o}`), again, false)),
    outcomes && pasteCell(t('paste.f_outcome'), pasteSelect(x, 'outcome', outcomes, (o) => t(`opt.outcome.${o}`), check)),
    pasteCell(t('paste.f_day'), dayNode, { ask: pasteAsk(x, 'at') }),
    pasteCell(t(type === 'meeting' ? 'paste.f_start' : 'paste.f_time'), timeNode),
    type === 'meeting' && pasteCell(t('paste.f_end'), endNode, { ask: pasteAsk(x, 'end_at') }),
    (type === 'call' || type === 'message') && pasteCell(t('paste.f_direction'), pasteSelect(x, 'direction', ['out', 'in'], (o) => t(`opt.${type === 'call' ? 'direction_call' : 'direction'}.${o}`), check)),
    type === 'message' && pasteCell(t('paste.f_channel'), pasteSelect(x, 'channel', ['email', 'text', 'chat', 'post'], (o) => t(`opt.channel.${o}`), check, false)),
  ].filter(Boolean)
}

// ---------- saving ----------
async function pasteSave(p) {
  if (p.busy || pasteBlock(p)) return
  const on = pasteOn(p)
  const refs = new Set(on.map((x) => x.ref))
  const items = on.map(({ ref, what, op, id, name, v, was, links, choices, check }) => ({ ref, what, op, id, name, v, was, links: links.filter((r) => refs.has(r)), choices, check }))
  p.busy = true
  const answer = await run(() => call('paste.save', { items }))
  p.busy = false
  if (!answer) return
  if (answer.dup) return pasteDup(p, answer.dup)
  if (answer.missing) {
    const deals = on.filter((x) => x.what === 'deal' && x.op !== 'tie')
    const deal = deals.find((x) => x.v.stage === answer.stage) ?? deals[0]
    const fill = deal && await askMissing(answer, deal, (lites) => { pasteAdd(p, lites, [deal]); return true })
    if (!fill) return
    Object.assign(deal.v, fill)
    for (const key of Object.keys(fill)) if (deal.op === 'edit') deal.was[key] ??= null
    return pasteSave(p)
  }
  if (!answerOk(answer)) return
  p.saved = true
  p.win?.done()
  const open = p.rec?.id ?? ['deal', 'contact', 'company'].map((k) => on.find((x) => x.what === k && x.id != null)?.id).find(Boolean) ?? answer.ids?.[0]
  undoable(t('paste.saved', { n: answer.n }), answer.batch, open != null && !(G.page === 'record' && G.id === open) ? [[t('paste.open'), () => openRecord(open)]] : [])
}
/** Someone with this email or domain is there already: the card may become that one. */
function pasteDup(p, dup) {
  const same = p.items.filter((x) => x.on && x.what === dup.kind && x.op === 'new')
  const tie = async () => {
    if (dup.trashed && !answerOk(await run(() => call('rec.restore', { ids: [dup.id] })) ?? { gone: 'purged' })) return
    pastePick(p, same[0], dup)
  }
  p.problem = { text: t(dup.trashed ? 'dup.trash' : 'dup.title', { name: dup.name }), acts: same.length === 1 && btn(t(dup.trashed ? 'paste.restore_tie' : 'paste.tie_dup'), tie, 'small') }
  p.win?.redraw()
  byId('window-in')?.scrollTo(0, 0)
}

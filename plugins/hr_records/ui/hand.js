// Writing a move by hand. It becomes rows of the check list, never a saved move by itself.
/** `prefer`: people to offer first. */
async function openHand({ kind = 'change', people = [], date = null, set = {}, prefer = [] } = {}) {
  if (W.hand && !await mayLeave()) return
  const over = U.panel?.kind === 'write' || U.panel?.kind === 'person'
  W.hand = { no: ++forms, kind, people: [...people], date: date ?? S.date ?? S.today, set: { ...set }, prefer, now: {}, name: '', info: {}, leave: 'child', until: '', reason: '', title: '', body: '', labels: '', bad: null, only: U.panel?.kind !== 'write' }
  W.hand.was = typedOf(W.hand)
  W.hand.place = ['hand', kind, people.slice(0, 50).join('.')].filter(Boolean).join('-')
  const first = kind === 'hire' ? '#hand-name' : people.length ? kind === 'change' ? '#hand-org' : '#hand-date' : '#hand-who'
  if (U.panel?.kind === 'write') { paint('panel'); whenDrawn(() => { byId('panel-body').scrollTop = 0; document.querySelector(first)?.focus({ preventScroll: true }) }) }
  else openPanel({ kind: 'write' }, { over, first })
  loadNow()
}
/** What the chosen people have on the day, to begin from and to keep only what is changed. */
async function loadNow() {
  const w = W.hand
  if (!w || w.kind !== 'change' || !w.people.length || !sane(w.date)) return
  try {
    const { people } = await call('person.at', { ids: w.people, date: w.date })
    if (W.hand !== w) return
    const was = w.now
    w.now = Object.fromEntries(people.map((p) => [p.id, p.attrs]))
    if (JSON.stringify(was) !== JSON.stringify(w.now)) paint('panel')
  } catch (e) { sayError(e) }
}
/** A new org takes the lead and the post of the old one with it, unless they are chosen here. */
function fallback(now, set, f) {
  if (!now) return SAME[f]
  return (f === 'lead' || f === 'post') && 'org' in set && set.org !== now.org ? SAME[f] : now[f]
}
function handBody() {
  const w = W.hand, one = w.people.length === 1 ? w.now[w.people[0]] : null, many = w.kind === 'change' && !one
  const again = () => paint('panel')
  const set = (k) => (x) => { w[k] = x; w.bad = null }
  const text = (k, name = k, props = {}, tagName) => field(t('field.' + name), liveBox({ id: 'hand-' + k, maxlength: LIMITS[k], ...props }, w[k], set(k), tagName), { hint: props.hint, whole: props.whole })
  const info = (k, props = {}) => field(t('field.' + k), liveBox({ id: 'hand-' + k, maxlength: LIMITS[k], ...props }, w.info[k], (x) => { w.info[k] = x }))
  const dateName = { hire: 'joined', exit: 'exit', return: 'back' }[w.kind] ?? 'date'
  const day = field(t('field.' + dateName), h('input', { type: 'date', id: 'hand-date', value: w.date, onchange: (e) => { w.date = e.target.value; loadNow() }, oninput: (e) => { w.date = e.target.value } }), { hint: w.kind === 'exit' && t('help.exit') })
  const setAttr = (f, x) => { w.bad = null; if (x === undefined) delete w.set[f]; else w.set[f] = x; if (f === 'org' || f === 'lead' || f === 'work') again() }
  const attrs = () => attrFields({ id: 'hand', many, get: (f) => f in w.set ? w.set[f] : w.kind === 'hire' ? SAME[f] : many ? undefined : fallback(one, w.set, f), set: setAttr,
    extra: newOrgOpts(), now: (f) => one && f in w.set && w.set[f] !== one[f] ? attrText(f, one[f]) : null })
  return h('div', { 'data-id': 'hand' + w.no }, h('form', { id: 'hand', novalidate: true, onsubmit: (e) => { e.preventDefault(); putHand() } },
    h('div', { class: 'fields' },
      field(t('field.kind'), select(w.kind, KINDS.map((k) => [k, t('kind.' + k)]), (k) => { w.kind = k; w.bad = null; again(); loadNow() }, { id: 'hand-kind' })),
      day),
    w.kind === 'hire' ? h('div', { class: 'fields' }, text('name', 'name', { whole: true })) : whoBox(w, again),
    h('div', { class: 'fields' },
      w.kind === 'change' && w.people.length > 1 && h('p', { class: 'note whole' }, t('hand.many', { n: w.people.length })),
      (w.kind === 'hire' || w.kind === 'change') && attrs(),
      w.kind === 'leave' && [field(t('field.leave'), select(w.leave, LEAVES.map((l) => [l, t('leave.' + l)]), set('leave'), { id: 'hand-leave' })), text('until', 'until', { type: 'date', hint: t('help.until') })],
      w.kind === 'exit' && text('reason', 'reason', { whole: true }),
      w.kind === 'note' && [text('title', 'note_title', { whole: true }), text('body', 'note_body', { rows: 2, whole: true }, 'textarea')],
      w.kind === 'hire' && [info('number'), info('email'), info('phone'), info('probation', { type: 'date' }), info('contract', { type: 'date' })],
      text('labels', 'labels', { hint: t('help.labels'), whole: true })),
    w.bad && h('p', { class: 'bad', role: 'alert' }, w.bad)))
}
function whoBox(w, again) {
  const drop = (id) => { w.people = w.people.filter((x) => x !== id); again(); loadNow() }
  const pick = (id) => { w.people.includes(id) ? w.people = w.people.filter((x) => x !== id) : w.people.push(id); w.bad = null; again(); loadNow(); whenDrawn(() => byId('hand-who')?.focus({ preventScroll: true })) }
  const full = w.people.length && !w.more
  return h('div', { class: 'fields' },
    w.people.length > 0 && h('ul', { class: 'chosen whole' }, w.people.map((id) => person(id)).filter(Boolean).map((p) => h('li', { class: 'who1', 'data-id': p.id }, h('span', {}, h('b', {}, p.name), ' ', h('span', { class: 'sub' }, joined(p.org_path || t('hand.no_org'), p.rank))), icoBtn('x', t('draft.drop', { name: p.name }), () => drop(p.id), { 'data-drop-who': p.id })))),
    full ? folder('hand-more', t('hand.who'), false, () => { w.more = true; again(); whenDrawn(() => byId('hand-who').focus()) })
      : picker('hand-who', { label: t('hand.who'), pick, has: (id) => w.people.includes(id), prefer: w.prefer, many: true }))
}
const handFoot = () => [h('span', { class: 'gap' }), btn(t('hand.put'), putHand, 'accent', { id: 'hand-put' })]
let putting = false
async function putHand() {
  const w = W.hand
  if (putting) return
  const wrong = (key, at) => { w.bad = t(key); paint('panel'); whenDrawn(() => byId(at)?.focus()) }
  if (w.kind === 'hire' ? !w.name.trim() : !w.people.length) return w.kind === 'hire' ? wrong('block.name_missing', 'hand-name') : wrong('hand.need_who', 'hand-who')
  if (!sane(w.date)) return wrong('block.date_missing', 'hand-date')
  const base = { kind: w.kind, date: w.date, labels: labelsOf(w.labels) }
  if (w.kind === 'leave') Object.assign(base, { leave: w.leave, until: w.until || null })
  if (w.kind === 'exit') base.reason = w.reason.trim()
  if (w.kind === 'note') Object.assign(base, { title: w.title.trim(), body: w.body.trim() })
  const rows = w.kind === 'hire'
    ? [{ ...base, name: w.name.trim(), set: Object.fromEntries(ATTRS.map((f) => [f, w.set[f] ?? SAME[f]])), info: Object.fromEntries(Object.entries(w.info).filter(([, v]) => v?.trim()).map(([k, v]) => [k, v.trim()])) }]
    : w.people.map((id) => ({ ...base, person: id, ...(w.kind === 'change' && { set: Object.fromEntries(Object.entries(w.set).filter(([f, x]) => !w.now[id] || x !== fallback(w.now[id], w.set, f))) }) }))
  putting = true
  await guard(async () => {
    const d = await call('draft.add', { rows })
    W.hand = null
    W.done = null
    picked.clear()
    // A move that is being changed in the panel behind stays.
    if (U.panel && !E?.inPanel) U.panel.prev = null
    useDraft(d)
    paint('view')
    whenDrawn(() => { const all = document.querySelectorAll('#draft [data-row]'); byId('register')?.focus({ preventScroll: true }); all[all.length - 1]?.scrollIntoView({ block: 'nearest' }) })
  })
  putting = false
}

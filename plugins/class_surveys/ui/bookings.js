// The bookings: the list, and the panel that goes from the vessel and its surveys to the letter and the crew's list.
const bookingFilter = { status: '' }
const STATUSES = ['requested', 'ongoing', 'done', 'canceled']

function drawBookings() {
  const f = bookingFilter
  if (!V.rows.length) return h('section', { class: 'card' }, nothing(t('bookings.empty'), btn(t('bookings.add'), () => openBooking({}), 'fill', { id: 'book' })))
  const n = (s) => V.rows.filter((b) => !s || b.status === s).length
  const rows = V.rows.filter((b) => !f.status || b.status === f.status)
  return h('div', {},
    h('div', { class: 'filters' }, h('div', { class: 'chips', role: 'group', 'aria-label': t('bookings.filter') }, ['', ...STATUSES].map((s) => chip(`${s ? t(`status.${s}`) : t('common.all')} ${comma(n(s))}`, () => { f.status = s; draw() }, f.status === s, { id: `only-${s || 'all'}` }))), h('span', { class: 'gap' }), btn([svg('plus'), t('bookings.add')], () => openBooking({}), 'fill', { id: 'book' })),
    h('section', { class: 'card booked' }, rows.length ? bookingTable(rows, true) : nothing(t('bookings.none'), btn(t('common.clear_filters'), () => { f.status = ''; draw() }))))
}

/** Can it be done on some day of the visit? What is overdue can always be done, and between the two windows of a survey nothing can. */
function inWindow(i, from, to = from) {
  if (i.state === 'overdue') return true
  if ((i.opens && to < i.opens) || (i.due && from > i.due)) return false
  return !(i.gap && from > i.gap[0] && to < i.gap[1])
}
const overlaps = (a, b) => a.windows.some(([a0, a1]) => b.windows.some(([b0, b1]) => (a0 ?? '') <= (b1 ?? '9999') && (b0 ?? '') <= (a1 ?? '9999')))
const LETTER_LANGS = [['en', 'English'], ['ja', '日本語'], ['zh-Hans', '简体中文'], ['ko', '한국어'], ['es', 'Español'], ['fr', 'Français'], ['pt-BR', 'Português (Brasil)']]
const visitDay = (x) => (x.arrive < today() ? today() : x.arrive)

/** `{ id }` opens one; `{ vessel, items, port }` begins a new one, and what its items need is written at once. */
const openBooking = ({ id = null, vessel, items = [], port = null }) => once(`booking ${id}`, async () => {
  let record = id && await call('booking', { id })
  record ??= { id: null, rev: null, vessel: vessel === 'company' ? null : vessel, items: [], office: '', port: port?.port ?? '', arrive: port?.arrive ?? null, depart: port?.depart ?? null, attend: port ? visitDay(port) : null, attend_end: null, time: null, mail_to: '', note: '', subject: '', body: '', letter_lang: 'en', letter_edited: false, prep: [], status: 'requested' }
  let choices = [], ports = [], f, by = {}, taken = null, letterOf = null
  // Which answer is waited for. Another vessel, or closing, forgets it, so a late one changes nothing.
  let writing = null, preparing = null, reading = null
  const LABELS = { office: 'office', port: 'port', arrive: 'arrive', depart: 'depart', attend: 'attend', attend_end: 'attend_end', time: 'time', mail_to: 'mail', note: 'note', subject: 'subject', body: 'body', prep: 'prep', items: 'items' }
  const begin = (r) => { record = r; f = editing(p, r, (k) => LABELS[k] && t(`booking.${LABELS[k]}`)); f.now.prep = structuredClone(r.prep) }
  const isOpen = () => ['requested', 'ongoing'].includes(f.now.status)
  const has = (i) => f.now.items.some((x) => x.id === i.id)
  const draft = () => { const b = f.now; return { vessel: b.vessel, items: b.items.map((i) => i.id), office: b.office, port: b.port, arrive: b.arrive, depart: b.depart, attend: b.attend, attend_end: b.attend_end, time: b.time, mail_to: b.mail_to, note: b.note, subject: b.subject, body: b.body, letter_lang: b.letter_lang, letter_edited: b.letter_edited, prep: b.prep.filter((x) => x.text.trim()) } }
  /** What a letter says: when one of these changes after it was written, it is out of date. */
  const facts = () => { const d = draft(); return JSON.stringify([d.vessel, [...d.items].sort(), d.office, d.port, d.arrive, d.depart, d.attend, d.attend_end, d.time]) }
  const p = steady(openPanel({ width: 560, name: 'booking', onclose: () => { writing = preparing = reading = null }, draw: () => {
    const b = f.now, open = isOpen(), lock = b.status === 'canceled'
    const day = (k, extra = {}) => whenField(p, f, k, t(`booking.${k}`), { disabled: lock, ...extra })
    const word = (k, label, extra = {}) => field(label, input(b[k], (v) => f.set(k, v), { id: `booking-${k}`, disabled: lock, ...extra }), { bad: f.bad[k] })
    return {
      title: id ? t('booking.edit') : t('booking.new'), sub: id ? [whose(f.base), ' · ', t(`status.${b.status}`)] : null,
      body: [noticeOf(f, () => { f.now.prep = structuredClone(f.now.prep); read() }), h('p', { class: 'note-line' }, svg('anchor'), t('booking.notice')),
        !id && h('section', {}, field(t('booking.vessel'), select(b.vessel === undefined ? '' : b.vessel === null ? 'company' : String(b.vessel), ownerOptions(['', t('booking.pick_vessel')]), (v) => { f.set('vessel', v === '' ? undefined : v === 'company' ? null : Number(v)); b.items = []; choices = []; ports = []; taken = null; writing = preparing = null; delete f.bad.items; read() }, { id: 'booking-vessel', 'data-first': '' }), { bad: f.bad.vessel, need: true })),
        b.vessel !== undefined && h('section', {}, h('h3', {}, t('booking.items'), open && h('i', { class: 'need', 'aria-hidden': 'true' }, '*')), taken && h('p', { class: 'note-line warn', role: 'alert' }, svg('warn'), t('conflict.taken', { names: taken })), f.bad.items && h('p', { class: 'bad' }, t(f.bad.items)), itemPicks()),
        h('section', { class: 'fields' },
          word('office', t('booking.office'), { maxlength: 80, list: 'offices' }), h('datalist', { id: 'offices', hidden: true }, S.offices.map((o) => h('option', { value: o }))),
          word('port', t('booking.port'), { maxlength: 80 }),
          ports.length > 0 && open && h('div', { class: 'wide chips', role: 'group', 'aria-label': t('booking.port_pick') }, ports.map((x) => chip([svg('anchor', 13), x.port, h('span', { class: 'date' }, x.arrive.slice(5))], () => pickPort(x), b.port === x.port && b.arrive === x.arrive, { id: `port-${x.id}` }))),
          day('arrive'), day('depart'), day('attend'), day('attend_end'), day('time', { clock: true }),
          word('mail_to', t('booking.mail'), { maxlength: 200, inputmode: 'email' }),
          field(t('booking.note'), area(b.note, (v) => f.set('note', v), { id: 'booking-note', rows: 2, maxlength: 1000, disabled: lock }), { wide: true, bad: f.bad.note })),
        letterPart(open, lock), prepPart(open, lock)],
      foot: [id && moreButton([open && [t('booking.cancel_it'), cancel], [t('common.delete'), remove, { danger: true }]]), h('span', { class: 'gap' }),
        lock && btn(t('booking.reopen'), () => move('requested'), 'fill', { id: 'booking-reopen' }),
        id && b.status === 'requested' && btn(t('booking.start'), () => move('ongoing'), '', { id: 'booking-start' }),
        id && open && btn(t('booking.finish'), finish, '', { id: 'booking-finish' }),
        !id && btn(t('common.cancel'), () => p.close()),
        !lock && btn(id ? t('common.save') : t('booking.create'), save, 'fill', { id: 'save-booking' })],
    }
  } }))
  begin(record)

  const itemPicks = () => {
    const b = f.now
    if (!isOpen()) return h('ul', { class: 'group items' }, b.items.map((i) => h('li', { 'data-id': `item-${i.id}` }, statePic(i.state, { size: 15, named: true }), h('span', { class: 'grow' }, itemTitle(i)), h('span', { class: 'date' }, i.handled === 'done' ? (i.done_on ? t('item.done', { date: i.done_on }) : t('booking.took')) : b.status === 'done' ? i.handled === 'waiting' ? t('item.waiting') : t('booking.skipped') : i.due ?? ''))))
    const rows = [...choices, ...b.items.filter((i) => !choices.some((x) => x.id === i.id))]
    if (!rows.length) return h('p', { class: 'hint' }, reading ? [spin(), ' ', t('common.loading')] : t('booking.no_items'))
    return h('ul', { class: 'group items' }, rows.map((i) => {
      const away = i.booking && i.booking.id !== b.id, on = has(i)
      const note = away ? h('span', { class: 'sub' }, t('item.in_booking')) : on && b.attend && !inWindow(i, b.attend, b.attend_end ?? b.attend) ? h('span', { class: 'bad' }, t('booking.outside')) : !on && b.items.length && b.items.every((x) => overlaps(x, i)) ? h('span', { class: 'sub good' }, t('booking.together')) : null
      return h('li', { 'data-id': `item-${i.id}` }, h('label', { class: 'tick grow' + (away ? ' away' : '') }, h('input', { type: 'checkbox', id: `item-${i.id}`, 'aria-label': [itemTitle(i), note?.textContent].filter(Boolean).join(', '), checked: on, disabled: away, onchange: () => { f.set('items', on ? b.items.filter((x) => x.id !== i.id) : [...b.items, i]); taken = null; p.redraw() } }), statePic(i.state, { size: 15, named: true }), h('span', {}, itemTitle(i), note && [' ', note])),
        h('span', { class: 'date' }, i.state === 'overdue' ? i.due : windowLines(i)))
    }))
  }
  const letterPart = (open, lock) => {
    const b = f.now
    const typed = (k) => (v) => { f.set(k, v); f.now.letter_edited = true; const copy = byId('copy-letter'); if (copy) copy.disabled = !f.now.body }
    return h('section', {}, h('header', { class: 'row' }, h('h3', {}, t('booking.letter')), open && [select(b.letter_lang, LETTER_LANGS, (v) => f.set('letter_lang', v), { id: 'letter-lang', class: 'small', 'aria-label': t('booking.letter_lang') }), btn(writing ? [spin(), t('booking.writing')] : [svg('spark'), t('booking.write')], () => write(), 'small', { id: 'write-letter', disabled: !!writing })]),
      h('div', { class: 'stack' }, input(b.subject, typed('subject'), { id: 'letter-subject', placeholder: t('booking.subject'), 'aria-label': t('booking.subject'), maxlength: 200, disabled: lock }), area(b.body, typed('body'), { id: 'letter-body', rows: b.body ? 11 : 4, placeholder: t('booking.body'), 'aria-label': t('booking.body'), maxlength: 20000, readOnly: lock })),
      h('div', { class: 'row' }, h('span', { class: 'hint grow' }, letterOf && letterOf !== facts() ? h('span', { class: 't-soon' }, t('booking.letter_stale')) : by.letter === 'rules' && t('booking.letter_rules')), btn([svg('copy', 14), t('booking.copy')], () => copyText(`${f.now.subject}\n\n${f.now.body}`), 'small quiet', { id: 'copy-letter', disabled: !b.body })))
  }
  const prepPart = (open, lock) => {
    const b = f.now
    const mark = () => { p.dirty = true }
    const add = (box) => { const text = box.value.trim(); if (!text) return; f.now.prep.push({ text, done: false }); mark(); box.value = ''; p.redraw(); byId('prep-new').focus() }
    return h('section', {}, h('header', { class: 'row' }, h('h3', {}, t('booking.prep')), open && btn(preparing ? [spin(), t('booking.writing')] : [svg('spark'), t('booking.prep_write')], () => prepare(), 'small', { id: 'write-prep', disabled: !!preparing })),
      b.prep.length ? h('ul', { class: 'group prep' }, b.prep.map((x, i) => h('li', { 'data-id': `prep-${i}` }, h('input', { type: 'checkbox', id: `prep-done-${i}`, checked: x.done, disabled: lock, 'aria-label': x.text, onchange: (e) => { x.done = e.target.checked; mark() } }), longLine(x.text, (v) => { f.now.prep[i].text = v; mark() }, { id: `prep-${i}`, class: 'bare', maxlength: 200, 'aria-label': t('booking.prep_line', { n: i + 1 }), readOnly: lock }),
        !lock && icoBtn('x', t('booking.prep_remove', { name: x.text }), () => { b.prep.splice(i, 1); mark(); p.redraw(); byId(`prep-${Math.min(i, b.prep.length - 1)}`)?.focus() }, { id: `prep-x-${i}` })))) : h('p', { class: 'hint' }, t('booking.prep_empty')),
      !lock && h('div', { class: 'row adder' }, h('input', { id: 'prep-new', placeholder: t('booking.prep_add'), 'aria-label': t('booking.prep_add'), maxlength: 200, onkeydown: (e) => { if (e.key === 'Enter' && !composing(e)) { e.preventDefault(); add(e.target) } } }), btn(t('common.add'), () => add(byId('prep-new')), 'small', { id: 'prep-add' })),
      h('div', { class: 'row' }, h('span', { class: 'hint grow' }, by.prep === 'rules' && t('booking.prep_rules')), btn([svg('copy', 14), t('booking.prep_copy')], () => copyText(b.prep.map((x) => `- ${x.text}`).join('\n')), 'small quiet', { id: 'copy-prep', disabled: !b.prep.length })))
  }
  function pickPort(x) {
    const stays = f.now.attend && f.now.attend >= x.arrive && f.now.attend <= (x.depart ?? x.arrive)
    f.set('port', x.port); f.set('arrive', x.arrive); f.set('depart', x.depart ?? null)
    if (!stays) { f.set('attend', visitDay(x)); f.set('attend_end', null) }
    f.raw = {}
    p.redraw()
  }
  async function read() {
    if (f.now.vessel === undefined) return p.redraw()
    const mine = reading = {}
    p.redraw()
    try {
      const v = await call('vessel', { id: f.now.vessel ?? 'company' })
      if (mine !== reading) return
      choices = v.items.filter((i) => (i.handled ?? 'open') === 'open')
      ports = v.ports.filter((x) => (x.depart ?? x.arrive) >= today())
      if (items.length) { f.now.items = choices.filter((i) => items.includes(i.id) && !(i.booking && i.booking.id !== id)); items = [] }
    } catch (e) { sayError(e) }
    reading = null
    p.redraw()
  }
  /** `own` is false when nobody pressed for it: then closing has nothing to ask about. */
  async function write(own = true) {
    if (!f.now.items.length) return say(t('bad.items_empty'), { error: true })
    const b = f.now
    if (b.letter_edited && b.body.trim() && !(await confirmAsk(t('booking.over_title'), t('booking.over_body'), t('booking.over'), true))) return
    const mine = writing = {}
    const before = [b.subject, b.body], of = facts()
    p.redraw()
    const use = (got) => { Object.assign(f.now, { subject: got.subject, body: got.body, letter_edited: false }); by.letter = got.by; letterOf = of; if (own) p.dirty = true; p.redraw() }
    try {
      const got = await call('letter.write', { draft: draft(), lang: b.letter_lang })
      if (mine !== writing) return
      writing = null
      if (f.now.subject === before[0] && f.now.body === before[1]) return use(got)
      say(t('booking.letter_late'), { act: [t('booking.over'), () => use(got)], ms: 12000 })
    } catch (e) { if (mine !== writing) return; writing = null; sayError(e) }
    p.redraw()
  }
  async function prepare(own = true) {
    if (!f.now.items.length) return say(t('bad.items_empty'), { error: true })
    const mine = preparing = {}
    p.redraw()
    try {
      const got = await call('prep.write', { draft: draft() })
      if (mine !== preparing) return
      const have = new Set(f.now.prep.map((x) => x.text.trim()))
      f.now.prep.push(...got.lines.filter((x) => !have.has(x.text.trim())))
      by.prep = got.by
      if (own) p.dirty = true
    } catch (e) { if (mine !== preparing) return; sayError(e) }
    preparing = null
    p.redraw()
  }
  /** Saves without closing. An item that went into another booking meanwhile is left out, and the person looks again. */
  const keep = () => once('save booking', async () => {
    const b = f.now
    clearBad(f)
    if (b.vessel === undefined) f.bad.vessel = 'bad.vessel_empty'
    else if (!b.items.length) f.bad.items = 'bad.items_empty'
    if (!f.raw?.depart && b.arrive && b.depart && b.depart < b.arrive) f.bad.depart = 'bad.depart_order'
    if (!f.raw?.attend_end && b.attend && b.attend_end && b.attend_end < b.attend) f.bad.attend_end = 'bad.end_order'
    if (unread(p, f)) return null
    if (Object.keys(f.bad).length) { p.redraw(); toWrong(p); return null }
    const out = await f.send('booking.save', draft())
    if (!out?.taken) return out
    p.dirty = true
    await read()
    b.items = b.items.filter((i) => { const now = choices.find((x) => x.id === i.id); return now && !(now.booking && now.booking.id !== b.id) })
    taken = out.taken.join(', ')
    p.redraw()
    p.el.querySelector('.note-line.warn')?.scrollIntoView({ block: 'center' })
    return null
  })
  async function save() {
    const out = await keep()
    if (out) { await p.close(true); change(() => out, t('common.saved')) }
  }
  /** What is typed is saved before the status moves; saving gives the booking a new `rev`. */
  async function settled() {
    if (!p.dirty) return true
    if (!(await keep())) return false
    try { begin(await call('booking', { id })); p.dirty = false; return true } catch (e) { sayError(e); return false }
  }
  async function move(to) {
    if (!(await settled())) return
    const out = await f.send('booking.status', { status: to })
    if (f.bad.status) say(t(f.bad.status), { error: true })
    if (out) { await p.close(true); change(() => out, t(to === 'canceled' ? 'booking.canceled' : 'booking.moved')) }
  }
  /** Nobody has to correct what they typed to cancel a booking. */
  async function cancel() {
    if (p.dirty && !(await confirmAsk(t('booking.cancel_title'), t('common.leave_body'), t('booking.cancel_it'), true))) return
    p.dirty = false
    begin(record)
    await move('canceled')
  }
  async function finish() { if (await settled()) { await p.close(true); if (id) { load(); openFinish(id) } } }
  async function remove() {
    if (await confirmAsk(t('booking.delete_title'), t(f.now.status === 'done' ? 'booking.delete_done' : 'booking.delete_body'), t('common.delete'), true)) { await p.close(true); change(() => call('delete', { what: 'booking', ids: [id] }), t('common.deleted')) }
  }
  p.reread = async (own) => {
    if (!id || p.dirty) return
    try { const now = await call('booking', { id }); if (!p.dirty && now.rev !== f.base.rev) begin(now) } catch (e) { return leavePanel(p, e, own) }
    if (!p.dirty) read()
  }
  await read()
  if (!id && f.now.items.length) { write(false); prepare(false) }
  return p
})

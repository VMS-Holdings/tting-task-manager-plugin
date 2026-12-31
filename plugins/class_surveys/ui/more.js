// The smaller panels: receiving a survey, finishing a booking, fleets, settings and the bell.

// ---------- received ----------
/** One survey that was done: its day, and for a renewal the certificate that came with it. `day` is what the date begins with. */
function takenRow(p, item, day) {
  const r = { item, took: true, later: false, look: null, files: [], bad: {}, turn: 0, own: new Set() }
  r.day = boxOf(p, { date: day })
  r.cert = boxOf(p, { issued: day, expires: null, number: '', issuer: '' })
  r.look_up = async () => {
    const mine = ++r.turn
    if (!r.day.now.date) return
    try {
      const got = await call('complete.preview', { item: item.id, date: r.day.now.date })
      if (mine !== r.turn) return
      r.look = got
      // What the person wrote stays; the rest follows the day.
      const c = r.cert.now
      if (!r.own.has('issued')) c.issued = r.day.now.date
      if (!r.own.has('expires')) c.expires = got.expires ?? null
      if (!r.own.has('issuer')) c.issuer = got.issuer ?? ''
      p.redraw()
    } catch (e) { if (mine === r.turn) sayError(e) }
  }
  return r
}
const renews = (r) => r.look?.renewal ?? r.item.renewal
function takenBody(p, r) {
  const c = r.cert, id = (k) => `took-${r.item.id}-${k}`
  const mine = (k) => () => { r.own.add(k); delete r.bad[k] }
  const word = (k, max, extra = {}) => field(t(`certificate.${k}`), input(c.now[k], (v) => { c.set(k, v); mine(k)() }, { id: id(k), maxlength: max, ...extra }), { bad: c.bad[k] })
  return [h('div', { class: 'fields' }, whenField(p, r.day, 'date', t('item.received_on'), { id: id('date'), need: true, 'data-first': '', on: r.look_up })),
    r.look?.warn && h('p', { class: 'note-line warn', role: 'status' }, svg('warn'), t(r.look.warn)),
    renews(r) && h('div', { class: 'new-cert' },
      h('header', { class: 'row' }, h('h4', {}, t('booking.new_cert')), h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: id('later'), checked: r.later, onchange: (e) => { r.later = e.target.checked; p.dirty = true; p.redraw() } }), t('booking.later'))),
      r.later ? h('p', { class: 'hint' }, t('booking.later_hint'))
        : [h('div', { class: 'fields' }, whenField(p, c, 'issued', t('certificate.issued'), { id: id('issued'), on: mine('issued') }), whenField(p, c, 'expires', t('certificate.expires'), { id: id('expires'), need: true, on: mine('expires') }), word('number', 60, { placeholder: r.look?.number ?? '' }), word('issuer', 60)), heldFiles(p, r.files)])]
}
/** The fields that are wrong before anything is sent. */
function takenWrong(p, rows) {
  for (const r of rows) {
    clearBad(r.day, r.cert)
    if (!r.took) continue
    const { date } = r.day.now, c = r.cert.now
    if (!r.day.raw?.date) { if (!date) r.day.bad.date = 'bad.done_empty'; else if (date > today()) r.day.bad.date = 'bad.done_future' }
    if (!renews(r) || r.later) continue
    if (!r.cert.raw?.expires) { if (!c.expires) r.cert.bad.expires = 'bad.expires_empty'; else if (c.issued >= c.expires) r.cert.bad.expires = 'bad.expires_order' }
  }
  const on = rows.filter((r) => r.took)
  const boxes = on.flatMap((r) => [r.day, ...(renews(r) && !r.later ? [r.cert] : [])])
  if (!boxes.some((o) => Object.keys(o.bad).length)) return false
  p.redraw()
  toWrong(p)
  return true
}
const takenCert = (r) => (!renews(r) ? {} : { cert: r.later ? 'later' : { ...r.cert.now, issued: r.cert.now.issued ?? null, files: r.files.map(({ path, name }) => ({ path, name })) } })
/** `editing.send` keeps one mistake per field; here the same field comes once for every survey, so they are sorted out by `item`. */
async function sendTaken(p, f, rows, method, args) {
  if (f.busy) return null
  f.busy = true
  p.redraw()
  try {
    const out = await call(method, { id: f.now.id, rev: f.now.rev, ...args })
    if (out.conflict) { f.conflict = out.conflict; p.el.querySelector('.panel-body').scrollTop = 0; return null }
    if (!out.bad) { p.dirty = false; return out }
    f.wrong = null
    for (const b of out.bad) {
      const r = rows.find((x) => x.item.id === b.item) ?? (rows.length === 1 ? rows[0] : null)
      if (r && b.field in r.cert.now) r.cert.bad[b.field] = b.key
      else if (r) r.day.bad.date = b.key
      else f.wrong = b.key
    }
    f.missed = true
    return null
  } catch (e) { sayError(e); return null } finally { f.busy = false; p.redraw(); if (f.missed) { f.missed = false; toWrong(p) } }
}

const openReceive = (id) => once(`receive ${id}`, async () => {
  const { item, bookings } = await call('item', { id })
  const waiting = item.handled === 'waiting'
  let row
  const inside = (bookings ?? []).find((b) => ['requested', 'ongoing'].includes(b.status)) ?? item.booking
  const p = steady(openPanel({ width: 520, name: 'receive', onclose: () => { row.turn = -1 }, draw: () => ({
    title: t('item.receive_title', { name: item.name }), sub: [whose(item), item.cert_name && ` · ${item.cert_name}`],
    body: [f.notice(),
      h('p', { class: 'window' }, statePic(item.state, { size: 15, named: true }), h('span', { class: 'date' }, windowLines(item)), h('span', { class: leftClass(item.left) }, leftText(item.left))),
      inside && !waiting && h('p', { class: 'note-line' }, svg('anchor'), h('span', { class: 'grow' }, t('item.in_booking')), link(t('item.see_booking'), async () => { if (await p.close()) openBooking({ id: inside.id }) })),
      f.wrong && h('p', { class: 'bad' }, t(f.wrong)), h('section', {}, takenBody(p, row))],
    foot: [btn(t('common.cancel'), () => p.close()), btn(f.busy ? [spin(), t('item.receive')] : t('item.receive'), save, 'fill', { id: 'receive-save', disabled: f.busy })],
  }) }))
  const f = editing(p, item, () => null)
  row = takenRow(p, item, waiting && item.done_on ? item.done_on : today())
  row.look_up()
  p.el.addEventListener('keydown', saveOnEnter(() => save()))
  const save = async () => {
    if (takenWrong(p, [row])) return
    const out = await sendTaken(p, f, [row], 'item.complete', { date: row.day.now.date, ...takenCert(row) })
    if (out) { await p.close(true); change(() => out, t('common.saved')) }
  }
  return p
})

// ---------- a booking is over ----------
const openFinish = (id) => once(`finish ${id}`, async () => {
  const record = await call('booking', { id })
  const day = record.attend && record.attend < today() ? record.attend : today()
  const known = new Map()
  const rowsNow = () => f.now.items.map((i) => { if (!known.has(i.id)) { const r = takenRow(p, i, day); known.set(i.id, r); r.look_up() } return known.get(i.id) })
  let f, all
  const everyDay = (date) => { for (const r of known.values()) { Object.assign(r.day, { raw: {}, bad: {} }); r.day.now.date = date; r.look_up() } p.soon() }
  const p = steady(openPanel({ width: 560, name: 'finish', onclose: () => { for (const r of known.values()) r.turn = -1 }, draw: () => {
    const rows = rowsNow(), none = rows.every((r) => !r.took)
    const b = f.now
    return {
      title: t('booking.finish_title'), sub: [whose(b), b.office && ` · ${b.office}`, b.attend && ` · ${b.attend}`],
      body: [f.notice(), f.wrong && h('p', { class: 'bad' }, t(f.wrong)),
        rows.length > 1 && h('div', { class: 'fields' }, whenField(p, all, 'date', t('booking.all_on'), { id: 'finish-all', 'data-first': '', on: everyDay })),
        ...rows.map((r) => h('section', { class: 'group took', 'aria-label': itemTitle(r.item) },
          h('header', {}, statePic(r.item.state, { size: 15, named: true }), h('b', { class: 'grow' }, itemTitle(r.item)), pickOne(r.took, [[true, t('booking.took')], [false, t('booking.skipped')]], (v) => { r.took = v; p.dirty = true; p.redraw() }, itemTitle(r.item))),
          r.took ? takenBody(p, r) : h('p', { class: 'hint' }, t('booking.skipped_hint'))))],
      foot: [none && h('p', { class: 'note-line warn full', role: 'alert' }, svg('warn'), t('bad.all_skipped')), btn(t('common.cancel'), () => p.close()),
        none ? btn(t('booking.cancel_it'), cancel, 'fill', { id: 'finish-cancel' }) : btn(f.busy ? [spin(), t('booking.finish_save')] : t('booking.finish_save'), save, 'fill', { id: 'finish-save', disabled: f.busy })],
    }
  } }))
  all = boxOf(p, { date: day })
  f = editing(p, record, (k) => ['office', 'port', 'attend', 'items'].includes(k) && t(`booking.${k}`))
  async function save() {
    const rows = rowsNow()
    if (takenWrong(p, rows)) return
    const out = await sendTaken(p, f, rows, 'booking.complete', { items: rows.map((r) => ({ id: r.item.id, took: r.took, ...(r.took ? { date: r.day.now.date, ...takenCert(r) } : {}) })) })
    if (out) { await p.close(true); change(() => out, t('booking.finished')) }
  }
  async function cancel() {
    const out = await f.send('booking.status', { status: 'canceled' })
    if (out) { await p.close(true); change(() => out, t('booking.canceled')) }
  }
  return p
})

// ---------- fleets ----------
function openFleets() {
  const p = steady(openPanel({ width: 460, name: 'fleets', draw: () => ({
    title: t('fleet.title'), sub: t('fleet.about'),
    body: S.fleets.length ? h('ul', { class: 'rows' }, S.fleets.map((x) => h('li', { 'data-id': `fleet-${x.id}` }, h('button', { type: 'button', class: 'open', id: `fleet-${x.id}`, onclick: () => openFleet(x) }, h('b', {}, x.name), h('span', { class: 'sub' }, t('fleet.count', { n: x.n }))),
      icoBtn('pen', `${t('common.edit')}: ${x.name}`, () => openFleet(x)), icoBtn('trash', `${t('common.delete')}: ${x.name}`, () => remove(x))))) : nothing(t('fleet.empty')),
    foot: btn([svg('plus'), t('fleet.new')], () => openFleet(null), 'fill', { id: 'new-fleet' }),
  }) }))
  async function remove(x) {
    if (await confirmAsk(t('fleet.delete_title', { name: x.name }), t('fleet.delete_body'), t('common.delete'), true)) await change(() => call('delete', { what: 'fleet', ids: [x.id] }), t('common.deleted'))
  }
  p.reread = () => p.redraw()
  return p
}
function openFleet(fleet) {
  let find = ''
  const kindOf = (v) => t(`kind.${v.kind}`)
  const p = steady(openPanel({ width: 460, name: 'fleet', draw: () => {
    const on = new Set(f.now.vessels)
    const fits = (v) => !find || `${v.name} ${kindOf(v)}`.toLowerCase().includes(find)
    const tell = () => { count.textContent = t('fleet.count', { n: on.size }); const seen = S.vessels.filter(fits); all.checked = seen.length > 0 && seen.every((v) => on.has(v.id)); all.indeterminate = !all.checked && seen.some((v) => on.has(v.id)); all.disabled = !seen.length }
    const keep = () => { f.set('vessels', S.vessels.map((v) => v.id).filter((x) => on.has(x))); tell() }
    const boxes = new Map(S.vessels.map((v) => [v, h('input', { type: 'checkbox', id: `in-${v.id}`, checked: on.has(v.id), onchange: (e) => { e.target.checked ? on.add(v.id) : on.delete(v.id); keep() } })]))
    const lines = new Map([...boxes].map(([v, box]) => [v, h('li', { 'data-id': `vessel-${v.id}`, hidden: !fits(v) }, h('label', { class: 'tick' }, box, h('span', { class: 'grow' }, v.name), h('span', { class: 'sub' }, kindOf(v))))]))
    const count = h('span', { class: 'hint' }), none = h('p', { class: 'hint pad', hidden: true }, t('vessels.empty'))
    const all = h('input', { type: 'checkbox', id: 'in-all', onchange: (e) => { for (const [v, box] of boxes) if (fits(v)) { box.checked = e.target.checked; e.target.checked ? on.add(v.id) : on.delete(v.id) } keep() } })
    const look = (v) => { find = v.trim().toLowerCase(); for (const [x, li] of lines) li.hidden = !fits(x); none.hidden = S.vessels.some(fits); tell() }
    tell()
    return {
      title: fleet ? f.base.name : t('fleet.new'),
      body: [f.notice(), field(t('fleet.name'), input(f.now.name, (v) => f.set('name', v), { id: 'fleet-name', maxlength: 40, 'data-first': '' }), { bad: f.bad.name, need: true }),
        h('section', {}, h('header', { class: 'row' }, h('h3', {}, t('fleet.vessels')), count), f.bad.vessels && h('p', { class: 'bad' }, t(f.bad.vessels)),
          S.vessels.length ? [h('div', { class: 'filters' }, h('div', { class: 'find' }, svg('search'), input(find, look, { id: 'find-in-fleet', type: 'search', onkeydown: (e) => e.key === 'Enter' && e.stopPropagation(), placeholder: t('common.search'), 'aria-label': t('common.search') })), h('label', { class: 'tick' }, all, t('certs.pick_all'))), h('ul', { class: 'group ticks' }, [...lines.values()]), none] : h('p', { class: 'hint' }, t('fleet.no_vessels')))],
      foot: [btn(t('common.cancel'), () => p.close()), btn(t('common.save'), save, 'fill', { id: 'keep-fleet' })],
    }
  } }))
  const f = editing(p, fleet ? { id: fleet.id, rev: fleet.rev, name: fleet.name, vessels: fleet.vessels } : { id: null, rev: null, name: '', vessels: [] }, (k) => k === 'name' && t('fleet.name'))
  p.el.addEventListener('keydown', saveOnEnter(() => save()))
  const save = () => once('save fleet', async () => {
    clearBad(f)
    if (!f.now.name.trim()) { f.bad.name = 'bad.name_empty'; p.redraw(); return toWrong(p) }
    const out = await f.send('fleet.save', { name: f.now.name.trim(), vessels: f.now.vessels })
    if (out) { await p.close(true); change(() => out, t('common.saved')) }
  })
  return p
}

// ---------- settings ----------
const WHYS = ['opens', 'days', 'overdue', 'attend', 'passed', 'group']
const openSettings = () => once('settings', async () => {
  const record = await call('settings')
  const p = steady(openPanel({ width: 460, name: 'settings', draw: () => {
    const c = f.now, off = !c.notify
    const tick = (k, disabled) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: `set-${k}`, checked: c[k], disabled, onchange: (e) => { f.set(k, e.target.checked); p.redraw() } }), h('span', {}, t(`set.${k}`)))
    return {
      title: t('set.title'),
      body: [h('div', { class: 'stack wide-gap' }, field(t('set.company'), input(c.company, (v) => f.set('company', v), { id: 'set-company', maxlength: 80, placeholder: t('common.company') }), { bad: f.bad.company }),
        field(t('set.soon'), h('div', { class: 'row' }, h('input', { id: 'set-soon', class: 'short', inputmode: 'numeric', maxlength: 3, value: c.soon, oninput: (e) => f.set('soon', e.target.value.trim()) }), h('span', { class: 'hint' }, t('set.soon_hint'))), { bad: f.bad.soon })),
      h('section', {}, h('h3', {}, t('head.bell')), h('div', { class: 'group ticks' }, tick('notify'), h('div', { class: 'whys' + (off ? ' off' : ''), role: 'group', 'aria-label': t('set.whys') }, WHYS.map((k) => tick(k, off))))),
      h('section', { class: off || !c.days ? 'off' : '' }, h('h3', {}, t('set.before')), h('div', { class: 'chips' }, c.before.map((n) => h('span', { class: 'chip fixed' }, t('set.day', { n }), h('button', { type: 'button', class: 'drop-it', id: `before-${n}`, disabled: off || !c.days, 'aria-label': t('set.before_remove', { n }), title: t('set.before_remove', { n }), onclick: () => { f.set('before', c.before.filter((x) => x !== n)); p.redraw(); byId('before-new')?.focus() } }, svg('x', 13)))),
        c.before.length < 8 && h('span', { class: 'row tight' }, h('input', { id: 'before-new', class: 'short', inputmode: 'numeric', maxlength: 3, disabled: off || !c.days, 'aria-label': t('set.before_add'), onkeydown: (e) => { if (e.key === 'Enter' && !composing(e)) { e.preventDefault(); e.stopPropagation(); add() } } }), btn(t('common.add'), add, 'small', { id: 'before-add', disabled: off || !c.days }))),
        f.bad.before && h('p', { class: 'bad' }, t(f.bad.before))),
      h('section', { class: 'fields' }, whenField(p, f, 'at', t('set.at'), { clock: true, id: 'set-at', disabled: off }),
        field(t('set.fleet'), select(c.fleet == null ? '' : String(c.fleet), [['', t('fleet.all', { n: S.total })], ...S.fleets.map((x) => [String(x.id), t('fleet.option', { name: x.name, n: x.n })])], (v) => f.set('fleet', v ? Number(v) : null), { id: 'set-fleet', disabled: off }), { bad: f.bad.fleet }))],
      foot: [btn(t('common.cancel'), () => p.close()), btn(t('common.save'), save, 'fill', { id: 'save-settings' })],
    }
  } }))
  const f = editing(p, record, () => null)
  const whole = (v, max) => { const n = /^\d{1,3}$/.test(String(v)) ? Number(v) : 0; return n >= 1 && n <= max ? n : null }
  function add(quiet = false) {
    const box = byId('before-new'), text = box?.value.trim()
    if (!text) return true
    const n = whole(text, 365)
    if (!n || (!f.now.before.includes(n) && f.now.before.length >= 8)) { f.bad.before = 'bad.before'; p.redraw(); const now = byId('before-new'); if (now) { now.value = text; now.focus() } return false }
    box.value = ''
    f.set('before', [...new Set([...f.now.before, n])].sort((a, b) => b - a))
    if (quiet !== true) { p.redraw(); byId('before-new')?.focus() }
    return true
  }
  p.el.addEventListener('keydown', saveOnEnter(() => save()))
  const save = () => once('save settings', async () => {
    clearBad(f)
    if (f.now.days && f.now.notify && !add(true)) return
    const soon = whole(f.now.soon, 180)
    if (!soon) f.bad.soon = 'bad.soon'
    if (!f.raw?.at && !f.now.at) f.bad.at = 'bad.time'
    if (unread(p, f)) return
    if (Object.keys(f.bad).length) { p.redraw(); return toWrong(p) }
    f.now.soon = soon
    f.now.company = f.now.company?.trim() ?? ''
    const changed = Object.fromEntries(Object.entries(f.now).filter(([k, v]) => k in f.base && JSON.stringify(v) !== JSON.stringify(f.base[k])))
    if (!Object.keys(changed).length) return p.close(true)
    const out = await f.send('settings.save', changed)
    if (out) { await p.close(true); change(() => out, t('common.saved')) }
  })
  return p
})

// ---------- the bell ----------
const openBell = () => once('bell', async () => {
  const { rows } = await call('notices')
  const words = (n) => { const x = n.item ?? n.booking; return t(`notice.${n.why}`, { vessel: x ? whose(x) : '', item: n.item ? itemTitle(n.item) : '', n: n.n ?? 0, port: n.port ?? '' }) }
  // What can be taken together has no single survey to open: the panel that compares the ports says more.
  const see = (n) => (n.why === 'group' && n.item?.vessel != null ? openPlan(n.item.vessel) : n.booking ? openBooking({ id: n.booking.id }) : openItem(n.item.id))
  const days = Map.groupBy(rows, (n) => n.date)
  const p = openPanel({ width: 420, name: 'bell', draw: () => ({ title: t('bell.title'), body: rows.length ? [...days].map(([d, list]) => h('section', {}, h('h3', { class: 'date' }, d === today() ? t('common.today') : d),
    h('ul', { class: 'notices' }, list.map((n) => h('li', { 'data-id': `notice-${n.id}` }, h('button', { type: 'button', class: n.read ? '' : 'new', disabled: !n.item && !n.booking, onclick: () => see(n) },
      n.item ? statePic(n.item.state, { named: true }) : h('span', { class: 'mark' }, svg('anchor', 18)), h('span', {}, words(n)), !n.read && h('span', { class: 'dot', role: 'img', 'aria-label': t('bell.new') }))))))) : nothing(t('bell.empty')) }) })
  if (rows.some((n) => !n.read)) call('notices.read').then(load).catch(sayError)
  return p
})

// Reading: whatever is pasted or dropped becomes rows to look over, and nothing is kept before the person says so.
/** The reading at hand. It goes on while its panel is closed, so that the other screens can be used meanwhile. */
let reading = null
const READ_FILES = 20
const READ_TYPES = { cert: 't_cert', done: 't_done', port: 't_port', reply: 't_reply' }
const REPLY = { office: 'office', attend: 'attend', attend_end: 'attend_end', time: 'time', status: 'status' }
const replyName = (k) => (k === 'status' ? t('table.status') : t(`booking.${REPLY[k]}`))
/** What the fields named in `why` are called. */
const WHY_FIELD = { vessel: 'booking.vessel', ship_kind: 'vessel.kind', class: 'vessel.class', imo: 'vessel.imo', booking: 'booking.edit', item: 'read.item', done_on: 'read.done_on', port: 'port.name', arrive: 'port.arrive', depart: 'port.depart', office: 'booking.office', attend: 'booking.attend', attend_end: 'booking.attend_end', time: 'booking.time', status: 'table.status' }
const whyValue = (r, k) => JSON.stringify(k === 'vessel' ? [r.vessel, r.company] : k === 'ship_kind' ? r.ship?.kind : k === 'class' ? r.ship?.class : k === 'item' || k === 'done_on' ? r[k] : (r.cert ?? r.port ?? r.reply)?.[k])
/** The reasons to look at a row that still stand: what somebody changed was looked at. */
const whysOf = (x) => (x.r.why ?? []).filter((w) => !w.field || whyValue(x.r, w.field) === whyValue(x.was, w.field))
const readPanel = () => panels.find((p) => p.el.dataset.panel === 'read')

function openRead({ vessel = null, files = [] } = {}) {
  if (files.length && (reading?.job || reading?.rows)) say(t('read.busy'), { ms: 6000 })
  else if (files.length && readPanel()) return reading.take(files)
  if (readPanel()) return readPanel()
  const f = reading ??= { text: '', files: [], vessel, job: null, look: null, rows: null, edited: false, busy: false }
  const p = steady(openPanel({ width: 720, name: 'read', onclose: () => { if (f.job) say(t('read.going_on')); else reading = null }, draw: () => ({
    title: t('read.title'), body: f.rows ? table() : ask(),
    foot: f.rows ? [btn(t('read.again'), again), f.rows.length > 0 && btn(saveWords(), save, 'fill', { id: 'read-save', disabled: f.busy || !picked() })]
      : f.job ? btn(t('common.stop'), stop, '', { id: 'read-stop' }) : btn([svg('scan'), t('read.go')], start, 'fill', { id: 'read-go', disabled: !f.text.trim() && !f.files.length }),
  }) }))
  f.take = (items) => {
    if (f.files.length + items.length > READ_FILES) say(t('read.files_many'), { error: true })
    f.files.push(...items.slice(0, READ_FILES - f.files.length))
    p.dirty = true
    p.redraw()
  }

  // ---------- what to read ----------
  const ask = () => [
    h('textarea', { id: 'read-text', rows: 11, 'data-first': '', placeholder: t('read.placeholder'), 'aria-label': t('read.label'), readOnly: !!f.job, value: f.text, oninput: (e) => { f.text = e.target.value; p.dirty = !!(f.text || f.files.length); byId('read-go').disabled = !f.text.trim() && !f.files.length } }),
    f.files.length > 0 && h('ul', { class: 'group files' }, f.files.map((x, i) => h('li', { 'data-id': `held-${x.path}` }, svg('file'), h('span', { class: 'grow name', title: x.name }, x.name), h('span', { class: 'sub' }, sizeText(x.size)), !f.job && icoBtn('x', t('read.remove_file', { name: x.name }), () => { f.files.splice(i, 1); p.dirty = !!(f.text || f.files.length); p.redraw() })))),
    f.job ? h('div', { class: 'working', role: 'status' }, h('div', { class: 'wait' }, spin(), f.look?.of > 1 ? t('read.running', { of: f.look.of, done: f.look.done }) : t('read.starting')),
      f.look?.of > 1 && h('progress', { max: f.look.of, value: f.look.done, 'aria-label': t('read.title') }), h('p', { class: 'hint' }, t('read.leave')))
      : dropZone(t('read.drop'), f.take, { accept: '.pdf,.xlsx,.xls,.csv,.txt,.tsv,.md,.eml' }),
    h('p', { class: 'hint' }, t('read.photo'), ' ', t('read.sent'))]

  async function start() {
    if (f.job) return
    f.job = 'starting'; f.look = null; p.dirty = false
    p.redraw()
    try { f.job = (await call('read.start', { text: f.text, files: f.files, vessel: f.vessel === 'company' ? null : f.vessel })).job } catch (e) { f.job = null; sayError(e); return finished() }
    if (reading === f) watch(f)
  }
  async function stop() {
    const job = f.job
    f.job = null
    f.look = null
    p.dirty = true
    p.redraw()
    say(t('read.stopped'))
    if (job !== 'starting') call('read.stop', { job }).catch(console.warn)
  }
  const finished = () => { const now = readPanel(); if (now) { now.dirty = true; now.redraw() } }
  async function again() {
    if (f.edited && !(await confirmAsk(t('read.again_title'), t('common.leave_body'), t('read.again'), true))) return
    f.rows = f.look = null; f.edited = false
    p.redraw()
    byId('read-text')?.focus()
  }

  // ---------- what was read ----------
  const table = () => {
    const l = f.look
    const notes = [l.by === 'rules' && t('read.by_rules'), l.cut && t('read.cut', { n: l.cut }), l.many && t('read.many'), l.note && t(l.note)].filter(Boolean).map((x) => h('p', { class: 'note-line warn' }, svg('warn'), x))
    const rest = l.unread?.length > 0 && h('section', { class: 'unread' }, h('h4', {}, t('read.unread', { n: l.unread.length })), h('p', { class: 'hint' }, t('read.unread_hint')), l.unread.map((x) => h('p', { class: 'quote' }, x)))
    if (!f.rows.length) return [notes, rest, nothing(t('read.nothing'), f.files.length > 0 && btn(t('read.keep_files'), async () => { const files = f.files; await p.close(true); openCert(null, { files, ...(f.vessel ? { vessel: f.vessel } : {}) }) }))]
    return [h('div', { class: 'read-head' }, someBox(picked() > 0 && picked() < f.rows.length, { id: 'read-all', checked: picked() === f.rows.length, 'aria-label': t('certs.pick_all'), onchange: (e) => { for (const x of f.rows) x.on = e.target.checked; f.edited = true; p.redraw() } }), h('b', {}, t('read.found', { n: f.rows.length })), f.rows.some((x) => whysOf(x).length) && h('span', { class: 'tag look' }, t('read.to_check', { n: f.rows.filter((x) => whysOf(x).length).length })), rest && h('button', { type: 'button', class: 'tag look', id: 'see-unread', onclick: () => rest.scrollIntoView({ block: 'nearest' }) }, t('read.unread', { n: l.unread.length }), svg('down', 13))), notes, f.rows.map(row), rest]
  }
  const picked = () => f.rows.filter((x) => x.on).length
  const saveWords = () => [f.busy && spin(), t('read.save', { n: picked() })]
  /** The two places outside a row that count the rows. */
  function tally() {
    const n = picked(), all = byId('read-all'), go = byId('read-save')
    if (all) { all.checked = n === f.rows.length; all.indeterminate = n > 0 && !all.checked }
    if (go) { go.disabled = f.busy || !n; go.replaceChildren(...saveWords().filter(Boolean)) }
  }
  /** One of up to 200 rows: it is drawn again by itself. */
  function row(x, i) {
    const { r } = x, id = (k) => `r${i}-${k}`
    x.draw ??= () => { const old = x.node, now = row(x, i); old.className = now.className; redraw(old, ...now.childNodes); x.node = old; tally() }
    const touch = () => { p.dirty = f.edited = true; x.bad = null }
    // What `whenBox` needs of a panel, for this row only.
    const at = { el: p.el, set dirty(v) { touch() }, soon: () => p.soon(x.draw) }
    const box = (name) => (x[name] ??= boxOf(at, r[name]))
    const day = (o, k, label, extra = {}) => whenField(at, o, k, label, { id: id(k), ...extra })
    const word = (o, k, label, max, extra = {}) => field(label, input(o[k], (v) => { o[k] = v; touch() }, { id: id(k), maxlength: max, ...extra }))
    const { cert: c, port: y, reply: a } = r
    const isNew = () => !!r.ship && r.vessel == null && !r.company
    /** What is known of a new ship is asked once, in the first of its rows. */
    const ship = () => {
      const s = r.ship
      if (!isNew() || f.rows.find((o) => o.on && o.r.ship === s && o.r.vessel == null && !o.r.company) !== x) return null
      return h('section', { class: 'new-ship' }, h('b', {}, t('vessel.new')), h('div', { class: 'fields tight' }, field(t('vessel.kind'), select(s.kind ?? 'other', KINDS.map((k) => [k, t(`kind.${k}`)]), (v) => { s.kind = v; touch(); p.soon(x.draw) }, { id: id('ship-kind') })), word(s, 'class', t('vessel.class'), 60), word(s, 'gt', t('vessel.gt'), 12, { inputmode: 'numeric' }), word(s, 'flag', t('vessel.flag'), 60), word(s, 'imo', t('vessel.imo'), 14, { inputmode: 'numeric' })))
    }
    const body = () => {
      const who = r.company ? 'company' : r.vessel ?? (r.new_vessel ? 'new' : '')
      return h('div', { class: 'fields tight' },
        a ? field(t('booking.edit'), select(a.booking == null ? '' : String(a.booking), [['', t('read.pick_booking')], ...(f.look.bookings ?? []).map((b) => [String(b.id), [b.vessel_name, b.attend].filter(Boolean).join(' ')])], (v) => { a.booking = v ? Number(v) : null; touch(); rebefore() }, { id: id('booking') }), { need: true })
          : field(t('booking.vessel'), select(String(who), [r.new_vessel ? ['new', `${r.new_vessel} (${t('read.new_vessel')})`] : ['', t('read.pick_vessel')], ...ownerOptions()], (v) => {
            r.company = v === 'company'; r.vessel = v && v !== 'new' && v !== 'company' ? Number(v) : null; touch()
            if (c && r.company && !COMPANY_KINDS.includes(c.kind)) { x.shipKind = c.kind; c.kind = 'doc' } else if (c && !r.company && x.shipKind) { c.kind = x.shipKind; x.shipKind = null }
            if (r.type === 'done') reitems(); else p.soon()
          }, { id: id('vessel') }), { need: true }),
        ship(),
        c && [field(t('certificate.kind'), h('select', { id: id('kind'), onchange: (e) => { c.kind = e.target.value; touch(); p.soon(x.draw) } }, kindOptions(c.kind, r.company))), c.kind === 'other' && word(c, 'custom', t('certificate.custom'), 80),
          field(t('certificate.form'), select(c.form ?? 'full', formOptions(), (v) => { c.form = v; touch(); p.soon(x.draw) }, { id: id('form') })), word(c, 'number', t('certificate.number'), 60), day(box('cert'), 'issued', t('certificate.issued')), c.form !== 'none' && day(box('cert'), 'expires', t('certificate.expires'), { need: true }), word(c, 'issuer', t('certificate.issuer'), 60)],
        r.type === 'done' && [field(t('read.item'), select(r.item == null ? '' : String(r.item), [['', t('common.none')], ...x.items.map((i) => [String(i.id), itemTitle(i)])], (v) => { r.item = v ? Number(v) : null; touch() }, { id: id('item') })), day(x.own ??= boxOf(at, r), 'done_on', t('read.done_on'), { need: true })],
        y && [word(y, 'port', t('port.name'), 80), day(box('port'), 'arrive', t('port.arrive'), { need: true }), day(box('port'), 'depart', t('port.depart'))],
        a && [word(a, 'office', t('booking.office'), 80, { onchange: () => p.soon(x.draw) }), day(box('reply'), 'attend', t('booking.attend')), day(box('reply'), 'attend_end', t('booking.attend_end')), day(box('reply'), 'time', t('booking.time'), { clock: true }),
          field(t('table.status'), select(a.status ?? '', [['', t('common.none')], ...['requested', 'ongoing'].map((s) => [s, t(`status.${s}`)])], (v) => { a.status = v || null; touch(); p.soon(x.draw) }, { id: id('status') }))])
    }
    const rebefore = async () => {
      if (a.booking) try { const b = await call('booking', { id: a.booking }); a.before = Object.fromEntries(Object.keys(REPLY).map((k) => [k, b[k]])) } catch (e) { sayError(e) } else a.before = null
      x.draw()
    }
    const reitems = async () => {
      r.item = null; x.items = []
      if (r.vessel || r.company) try { x.items = (await call('vessel', { id: r.vessel ?? 'company' })).items } catch (e) { sayError(e) }
      x.draw()
    }
    const said = (k, v) => (k === 'status' && v ? t(`status.${v}`) : shownValue(v))
    const changes = a?.before ? Object.entries(a.before).filter(([k, v]) => k in REPLY && (a[k] ? a[k] !== v : k === 'attend_end' && v && a.attend)) : []
    const whys = whysOf(x)
    x.node = h('div', { class: 'check-row' + (x.on ? '' : ' off'), 'data-type': r.type, 'data-id': `read-${i}` }, h('input', { type: 'checkbox', id: id('on'), checked: x.on, 'aria-label': t('read.include', { name: r.quote }), onchange: (e) => { x.on = e.target.checked; p.dirty = f.edited = true; if (r.ship) p.redraw(); else x.draw() } }),
      h('div', {}, h('div', { class: 'row' }, h('b', {}, t(`read.${READ_TYPES[r.type]}`)), h('span', { class: `tag${r.status === 'same' ? '' : ' sea'}` }, t(`read.${r.status}`)), whys.length > 0 && h('span', { class: 'tag look' }, t('read.check'))),
        whys.length > 0 && h('p', { class: 'reason' }, whys.map((w) => (w.field ? `${t(WHY_FIELD[w.field] ?? `certificate.${w.field}`)}: ${t(`read.why_${w.why}`)}` : t(`read.why_${w.why}`))).join(' ')),
        x.on && body(),
        x.on && changes.length > 0 && h('ul', { class: 'changes' }, changes.map(([k, v]) => h('li', { 'data-id': k }, h('span', { class: 'sub' }, replyName(k)), ' ', t('read.from_to', { from: said(k, v), to: said(k, a[k]) })))),
        x.bad && h('p', { class: 'bad', role: 'alert' }, t(x.bad)),
        h('p', { class: 'quote' }, r.quote)))
    return x.node
  }
  /** What is missing in a row, before anything is sent. */
  function lacking({ r }) {
    const { cert: c, port: y, reply: a } = r
    if (a) return a.booking ? null : 'bad.booking_empty'
    if (r.vessel == null && !r.new_vessel && !r.company) return 'bad.vessel_empty'
    const [, tons] = r.ship && r.vessel == null && !r.company ? readTons(r.ship.gt) : []
    if (tons) return tons
    if (c) return c.kind === 'other' && !c.custom?.trim() ? 'bad.name_empty' : c.form !== 'none' && !c.expires ? 'bad.expires_empty' : c.form !== 'none' && c.issued && c.issued >= c.expires ? 'bad.expires_order' : null
    if (y) return !y.port?.trim() ? 'bad.port_empty' : !y.arrive ? 'bad.arrive_empty' : y.depart && y.depart < y.arrive ? 'bad.depart_order' : null
    // Without a survey the server looks for it, as its certificate may be in the same text.
    return !r.done_on ? 'bad.done_empty' : r.done_on > today() ? 'bad.done_future' : null
  }
  const save = () => once('save read', async () => {
    const on = f.rows.filter((x) => x.on)
    for (const x of f.rows) x.bad = x.on ? lacking(x) : null
    if (unread(p, ...on.flatMap((x) => [x.cert, x.port, x.reply, x.own]).filter(Boolean))) return
    if (on.some((x) => x.bad)) { p.redraw(); return toWrong(p) }
    const certs = on.filter((x) => x.r.type === 'cert').length
    let attach = certs === 1 && f.files.length > 0
    if (certs > 1 && f.files.length) attach = await confirmAsk(t('read.attach_title'), t('read.attach_body', { n: certs }), t('read.attach'))
    f.busy = true; tally()
    try {
      const out = await call('read.save', { rows: on.map(({ r: { items, why, ...r } }) => ({ ...r, ...(r.ship && { ship: { ...r.ship, gt: readTons(r.ship.gt)[0] } }), ...(r.cert?.form === 'none' && { cert: { ...r.cert, expires: null } }) })), files: f.files, attach })
      f.busy = false
      if (out.bad) { for (const b of out.bad) on[b.row].bad = b.key; p.redraw(); return toWrong(p) }
      await p.close(true)
      change(() => out, t('read.saved', { n: out.n }))
    } catch (e) { f.busy = false; sayError(e); tally() }
  })
  if (!f.job && !f.rows && files.length) f.take(files)
  p.dirty = !f.job && !!(f.rows?.length || f.text || f.files.length)
  return p
}

/** Asks how far a reading is until it ends, whether or not its panel is open. */
async function watch(f) {
  while (f.job) {
    const job = f.job
    let look
    try { look = await call('read.look', { job }) } catch (e) { if (f.job !== job) return; f.job = null; sayError(e); break }
    if (f.job !== job) return
    const moved = look.done !== f.look?.done || look.of !== f.look?.of
    f.look = look
    if (look.state !== 'working') {
      f.job = null
      if (look.state === 'done') {
        // Rows of one new ship share what is known of it, so that it is written once.
        const ships = new Map()
        for (const r of look.rows) if (r.ship) { const k = r.new_vessel.trim().toLowerCase(); r.ship = ships.get(k) ?? ships.set(k, r.ship).get(k) }
        f.rows = look.rows.map((r) => ({ r, was: structuredClone(r), items: r.items ?? [], on: r.status !== 'same' })).sort((a, b) => !!b.r.check - !!a.r.check)
      }
      break
    }
    if (moved) readPanel()?.redraw()
    await late(700)
  }
  const p = readPanel()
  if (p) { p.dirty = true; p.redraw(); if (f.rows) byId('read-all')?.focus() } else if (f.rows) say(f.rows.length ? t('read.found', { n: f.rows.length }) : t('read.nothing'), { act: [t('read.see'), () => openRead()], ms: 20000 }); else reading = null
}

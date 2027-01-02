// Channels and their times, a table of posts put in at once, the settings of the screen, the command window and the keys.

// ---------- time zones ----------
const zoneCity = (zone) => zone.split('/').pop().replaceAll('_', ' ')
const zoneNames = new Map()
/** The time zone in the person's language, with its distance from UTC. */
function zoneAbout(zone) {
  if (!zoneNames.has(zone)) {
    const part = (style) => { try { return new Intl.DateTimeFormat(lang, { timeZone: zone, timeZoneName: style }).formatToParts(new Date()).find((p) => p.type === 'timeZoneName')?.value ?? '' } catch { return '' } }
    zoneNames.set(zone, { name: part('longGeneric'), off: part('shortOffset') })
  }
  return zoneNames.get(zone)
}
function openZones(anchor, value, ok, opt = {}) {
  let find = ''
  const all = [...new Set([value, ...S.zones])]
  const list = h('div', { class: 'zone-list' })
  const paint = () => {
    const words = find.toLowerCase()
    const found = all.filter((z) => { const a = zoneAbout(z); return `${z.replaceAll('_', ' ')} ${a.name} ${a.off}`.toLowerCase().includes(words) }).slice(0, 80)
    fill(list, found.length ? found.map((z) => { const a = zoneAbout(z); return h('button', { type: 'button', 'aria-current': z === value ? 'true' : null, onclick: () => { closePop(); ok(z) } }, h('span', { class: 'gap' }, h('span', { class: 'own-line' }, zoneCity(z)), h('span', { class: 'hint own-line' }, a.name)), h('span', { class: 'hint num' }, a.off), z === value && svg('check', 15)) }) : h('p', { class: 'hint pad' }, t('command.none')))
  }
  paint()
  const box = pop(anchor, [h('div', { class: 'find' }, svg('search', 15), h('input', { class: 'field', placeholder: t('common.search'), 'aria-label': t('common.search'), oninput: (e) => { find = e.target.value.trim(); paint() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); list.querySelector('button')?.click() } } })), list], { cls: 'zones', label: t('sched.zone'), ...opt })
  box.el.querySelector('input').focus()
}
const setZone = (tz) => tz !== S.tz && run(() => call('settings.set', { tz }))
const zoneButton = () => btn(zoneCity(S.tz), (e) => openZones(e.currentTarget, S.tz, setZone), 'quiet s1 zone', { icon: 'globe', id: 'zone', title: `${t('sched.zone')}: ${zoneAbout(S.tz).name || S.tz}`, 'aria-label': `${t('sched.zone')}: ${zoneCity(S.tz)}` })

// ---------- a channel ----------
const MONDAY = '2026-01-05'
const noTimes = () => Array.from({ length: 7 }, () => ({ on: true, times: [] }))
const timesIn = (schedule) => schedule.reduce((n, d) => n + (d.on ? d.times.length : 0), 0)
function editChannel(id, serviceId) {
  let old = id == null ? null : channelOf(id)
  if (id != null && !old) return sayError('error.gone')
  const c = old ? structuredClone(old) : { service: serviceId ?? null, name: '', tz: S.tz, schedule: noTimes(), goal: 0 }
  let first = JSON.stringify(c)
  let own = c.goal > 0 && ![1, 3, 5].includes(c.goal), why = null, busy = false
  const change = (fn) => { fn(); why = null; box.redraw() }
  const save = async () => {
    if (busy) return
    if (!c.name.trim()) { why = t('error.need_name'); return box.redraw() }
    busy = true
    try {
      const args = { id: old?.id, rev: old?.rev, service: c.service, name: c.name.trim(), tz: c.tz, schedule: c.schedule, goal: c.goal }
      if (old) {
        const { moves } = await call('channel.save', { ...args, dry: true })
        if (moves > 0 && !(await confirmAsk(t('channel.moves', { n: moves }), '', t('channel.moves_go')))) return
      }
      const r = await call('channel.save', args)
      box.close(true)
      await load()
      old ? sayUndo(t('common.saved'), r.undo) : say(t('common.saved'))
    } catch (e) { why = errorText(e); box.redraw() } finally { busy = false }
  }
  /** Changed elsewhere: what was not touched here follows, and what both changed is told. */
  const follow = () => {
    const now = old && channelOf(old.id), was = JSON.parse(first)
    if (!old || busy || now?.rev === old.rev) return
    if (!now) { why = t('error.gone'); return box.redraw() }
    const same = (a, b) => JSON.stringify(a) === JSON.stringify(b), parts = ['name', 'tz', 'schedule', 'goal']
    const both = parts.some((k) => !same(c[k], was[k]) && !same(now[k], was[k]) && !same(c[k], now[k]))
    for (const k of parts) if (same(c[k], was[k])) c[k] = structuredClone(now[k])
    first = JSON.stringify({ ...c, ...Object.fromEntries(parts.map((k) => [k, now[k]])) })
    old = now
    own = c.goal > 0 && ![1, 3, 5].includes(c.goal)
    why = both ? t('channel.changed') : null
    box.redraw()
  }
  const pickService = () => ({
    head: [h('h2', {}, t('channel.new')), h('span', { class: 'gap' }), closeX(box)],
    body: [h('p', {}, t('channel.pick')), h('div', { class: 'start-grid' }, F.services.map((s) => h('button', { type: 'button', 'data-v': s.id, onclick: () => { change(() => { c.service = s.id; first = JSON.stringify(c) }); byId('channel-name')?.focus() } }, serviceIcon(s.id, 28), h('span', {}, serviceName(s.id)))))],
  })
  const addTime = (anchor, day, name) => {
    let time = '09:00'
    const add = () => { closePop(); if (!day.times.includes(time)) change(() => { day.times = [...day.times, time].sort(); day.on = true }) }
    const at = pop(anchor, [h('input', { type: 'time', class: 'field', value: time, 'aria-label': t('channel.add_time', { day: name }), oninput: (e) => { time = e.target.value || time }, onkeydown: (e) => { if (e.key === 'Enter') { e.preventDefault(); add() } } }), btn(t('common.add'), add, 'accent small')], { cls: 'time-pop', label: t('channel.add_time', { day: name }) })
    at.el.querySelector('input').focus()
  }
  const dayRow = (i) => {
    const day = c.schedule[i], date = addDays(MONDAY, i), name = dayName(date, 'long')
    return h('div', { class: `day-row${day.on ? '' : ' off'}` },
      toggle(day.on, t('channel.day_on', { day: name }), (on) => change(() => { day.on = on }), { id: `day-${i}` }),
      h('span', { class: 'day-name' }, name),
      h('div', { class: 'times' }, day.times.map((time) => h('span', { class: 'time-pill' }, timeText(time), icoBtn('x', t('channel.remove_time', { day: name, time: timeText(time) }), () => change(() => { day.times = day.times.filter((x) => x !== time) }), { class: 'small', size: 12 }))), !day.times.length && h('span', { class: 'hint' }, t('channel.none'))),
      icoBtn('plus', t('channel.add_time', { day: name }), (e) => addTime(e.currentTarget, day, name), { class: 'small', size: 15, id: `add-time-${i}` }))
  }
  const tips = async (n) => { try { const { schedule } = await call('times.tips', { n, taken: c.schedule }); if (schedule) change(() => { c.schedule = schedule }) } catch (e) { sayError(e) } }
  const form = () => {
    const others = S.channels.filter((o) => o.id !== old?.id && timesIn(o.schedule) > 0), have = timesIn(c.schedule)
    const goals = [[0, t('channel.goal_off')], ...[1, 3, 5].map((n) => [n, t('channel.goal_n', { n })]), ['own', t('channel.goal_custom')]]
    return {
      head: [serviceIcon(c.service, 28), h('h2', {}, t(old ? 'channel.edit' : 'channel.new')), h('span', { class: 'hint cut' }, serviceName(c.service)), h('span', { class: 'gap' }), closeX(box)],
      body: [
        h('div', { class: 'two-fields' },
          labelled(t('channel.name'), h('input', { class: 'field', id: 'channel-name', 'data-focus': !old, value: c.name, maxlength: 60, placeholder: t('channel.name_ph'), oninput: (e) => { c.name = e.target.value } }), why),
          h('div', { class: 'labelled' }, h('span', {}, t('channel.zone')), h('button', { type: 'button', class: 'field zone-field', id: 'channel-zone', 'aria-label': `${t('channel.zone')}: ${zoneCity(c.tz)}`, onclick: (e) => openZones(e.currentTarget, c.tz, (z) => change(() => { c.tz = z })) }, h('span', { class: 'cut gap' }, zoneCity(c.tz)), h('span', { class: 'hint' }, zoneAbout(c.tz).off), svg('down', 13)))),
        h('div', { class: 'labelled', role: 'group', 'aria-label': t('channel.goal') }, h('span', {}, t('channel.goal')), h('div', { class: 'flow wrap' },
          seg(own ? 'own' : c.goal, goals, (v) => change(() => { own = v === 'own'; c.goal = own ? c.goal || 2 : v })),
          own && h('input', { type: 'number', class: 'field few', id: 'goal-own', min: 1, max: 21, value: c.goal, 'aria-label': t('channel.goal'), oninput: (e) => { const n = Math.round(+e.target.value); if (n >= 1 && n <= 21) c.goal = n }, onchange: (e) => change(() => { c.goal = Math.min(21, Math.max(1, Math.round(+e.target.value) || 1)) }) }),
          c.goal > have && have > 0 && [h('span', { class: 'hint' }, t('channel.fit_desc')), btn(t('channel.fit', { n: c.goal - have }), () => tips(c.goal - have), 'small', { icon: 'plus' })])),
        h('div', { class: 'labelled', role: 'group', 'aria-label': t('channel.schedule') },
          h('div', { class: 'flow wrap' }, h('b', {}, t('channel.schedule')), h('span', { class: 'gap' }),
            btn(t('channel.tips'), () => tips(c.goal || 3), 'small', { icon: 'sun', id: 'tips' }),
            others.length > 0 && btn(t('channel.copy_from'), (e) => menu(e.currentTarget, others.map((o) => ({ label: o.name, dot: serviceIcon(o.service, 18), act: () => change(() => { c.schedule = structuredClone(o.schedule) }) }))), 'small', { icon: 'copy', after: 'down' })),
          h('p', { class: 'hint' }, t('channel.schedule_desc')),
          h('div', { class: 'day-rows' }, Array.from({ length: 7 }, (_, i) => dayRow((i + S.week_start + 6) % 7)))),
      ],
      foot: [old && btn(t('common.delete'), async () => { if (await removeChannel(old)) box.close(true) }, 'quiet danger-ink', { icon: 'trash' }), h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.close()), btn(t('common.save'), save, 'accent', { id: 'channel-save' })],
    }
  }
  let box = { redraw() {}, close() {} }
  box = dialog((b) => { box = b; return c.service ? form() : pickService() }, { width: 600, label: t(old ? 'channel.edit' : 'channel.new'), leave: () => JSON.stringify(c) === first || !c.service || confirmAsk(t('compose.leave_title'), '', t('compose.leave'), true) })
  box.follow = follow
}
function channelMenu(anchor, c) {
  const at = S.channels.findIndex((o) => o.id === c.id)
  const queue = S.posts.filter((p) => p.status === 'scheduled' && p.channels.includes(c.id)), drafts = S.posts.filter((p) => p.status === 'draft' && p.channels.includes(c.id))
  menu(anchor, [
    { label: t('channel.edit'), icon: 'edit', act: () => editChannel(c.id) },
    { label: t(c.paused ? 'channel.resume' : 'channel.pause'), icon: c.paused ? 'play' : 'pause', act: async () => { if (await run(() => call('channel.pause', { id: c.id, on: !c.paused }))) say(t(c.paused ? 'channel.resumed' : 'channel.paused')) } },
    { label: t('channel.shuffle'), icon: 'shuffle', off: queue.filter((p) => !p.due).length < 2, act: async () => { const r = await run(() => call('channel.shuffle', { id: c.id })); if (r) sayUndo(t('channel.shuffled', { n: r.n }), r.undo) } },
    '-',
    { label: t('channel.up'), icon: 'up', off: at === 0, act: () => moveChannel(c.id, at - 1) },
    { label: t('channel.down'), icon: 'down', off: at === S.channels.length - 1, act: () => moveChannel(c.id, at + 1) },
    '-',
    { label: t('channel.empty_queue'), icon: 'calendar', danger: true, off: !queue.length, act: () => emptyChannel(c, 'queue', queue.length) },
    { label: t('channel.empty_drafts'), icon: 'draft', danger: true, off: !drafts.length, act: () => emptyChannel(c, 'drafts', drafts.length) },
    { label: t('common.delete'), icon: 'trash', danger: true, act: () => removeChannel(c) },
  ])
}
async function removeChannel(c) {
  let posts
  try { ({ posts } = await call('channel.lost', { id: c.id })) } catch (e) { sayError(e); return false }
  if (!(await confirmAsk(t('channel.delete_title', { name: c.name }), t('channel.delete_body', { n: posts ?? 0 }), t('common.delete'), true))) return false
  const r = await run(() => call('channel.delete', { id: c.id }))
  if (r) say(t('common.deleted'))
  return !!r
}
/** Emptying cannot be taken back, so the word has to be written. */
function emptyChannel(c, what, n) {
  const word = t('channel.empty_word')
  let typed = ''
  const right = () => typed.trim().toLocaleLowerCase(lang) === word.toLocaleLowerCase(lang)
  const go = async (box) => {
    if (!right()) return
    box.close(true)
    const r = await run(() => call('channel.empty', { id: c.id, what }))
    if (r) say(t('channel.emptied', { n: r.n }))
  }
  dialog((box) => ({
    head: [serviceIcon(c.service, 26), h('h2', { class: 'cut' }, t(what === 'queue' ? 'channel.empty_queue' : 'channel.empty_drafts')), h('span', { class: 'gap' }), closeX(box)],
    body: [h('b', {}, t('channel.empty_title', { n })), h('p', { id: 'empty-why' }, t('channel.empty_body', { word })),
      h('input', { class: 'field', id: 'empty-word', 'data-focus': true, 'aria-label': word, 'aria-describedby': 'empty-why', autocomplete: 'off', oninput: (e) => { typed = e.target.value; byId('empty-go').disabled = !right() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); go(box) } } })],
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.close()), btn(word, () => go(box), 'danger', { id: 'empty-go', disabled: true })],
  }), { width: 440, label: t(what === 'queue' ? 'channel.empty_queue' : 'channel.empty_drafts') })
}

// ---------- many posts from a table ----------
const Csv = { box: null }
const COLUMNS = ['text', 'image', 'tags', 'when', 'board', 'channel']
function openCsv() {
  Object.assign(Csv, { step: 'give', text: '', source: null, rows: [], columns: null, by: null, left: 0, channels: oneChannel() ? [oneChannel().id] : [], why: null, turn: 0 })
  Csv.box = dialog(drawCsv, { width: 940, cls: 'csv', label: t('csv.title'), leave: () => Csv.step !== 'check' || !Csv.rows.length || confirmAsk(t('compose.leave_title'), '', t('compose.leave'), true), onclose: () => { Csv.box = null; Csv.turn++ } })
}
async function readCsv(source, map) {
  const turn = ++Csv.turn
  Object.assign(Csv, { step: 'read', source, why: null, mapped: !!map })
  Csv.box.redraw()
  try {
    const r = await call('import.read', { ...source, ...(map && { map }) })
    if (turn !== Csv.turn) return
    Object.assign(Csv, { step: 'check', by: r.by, columns: r.columns, left: r.left_out ?? 0, rows: (r.rows ?? []).map((x) => ({ ...x, tags: x.tags ?? [], check: x.check ?? [], why: x.why ?? {}, channels: x.channels ?? [], use: true })) })
    if (!Csv.rows.length && !r.columns) Object.assign(Csv, { step: 'give', why: t('csv.nothing') })
  } catch (e) {
    if (turn !== Csv.turn) return
    Object.assign(Csv, { step: map ? 'check' : 'give', why: errorText(e) })
  }
  Csv.box.redraw()
}
async function takeCsvFile(file) {
  if (!file) return
  if (file.size > 5 * 1024 * 1024) { Csv.why = t('error.too_long'); return Csv.box.redraw() }
  readCsv({ data: await toBase64(file) })
}
const dropCsv = (items) => readCsv({ path: items[0].path })
/** What will happen to a row, in words. The server decides again when the rows are put in. */
function fateOf(row) {
  const to = row.channels.length ? row.channels : Csv.channels
  const variant = { kind: null, parts: [row.text], extra: { board: row.board ?? '' }, files: row.image ? ['image'] : [] }
  const lacks = to.flatMap((id) => problemsOf(id, variant, { image: { kind: 'image' } }))[0]
  if (!row.text.trim() && !row.image) return ['late', t('problem.empty')]
  if (row.unread) return ['late', t(row.date ? 'csv.time_unread' : 'csv.date_unread'), t('csv.as_draft')]
  if (row.date && isPast(row.date, row.time || '12:00')) return ['draft', t('csv.past')]
  if (lacks) return ['draft', t('csv.as_draft'), t(lacks.key, lacks.vars)]
  if (row.date) return ['', t('csv.ok')]
  return to.length && to.every((id) => channelOf(id)?.per_week > 0) ? ['', t('csv.next_free')] : ['draft', t('csv.as_draft')]
}
/** A row goes to the channels chosen for all, or to its own. */
function pickRowChannels(anchor, r, done) {
  const at = anchor.dataset.row
  const box = pop(anchor, [], { cls: 'menu', label: t('csv.col_channel') })
  const set = (ids) => { r.channels = ids; done(); paint() }
  const paint = () => fill(box.el,
    h('button', { type: 'button', role: 'menuitemradio', 'aria-checked': String(!r.channels.length), onclick: () => set([]) }, svg('grid', 16), h('span', { class: 'gap' }, t('csv.same_as_all')), !r.channels.length && svg('check', 15)),
    h('hr'),
    S.channels.map((c) => checkRow(c.id, r.channels.includes(c.id), () => set(flip(r.channels, c.id)), serviceIcon(c.service, 18), h('span', { class: 'cut' }, c.name))))
  paint()
  box.place()
  box.onclose = () => document.querySelector(`.csv [data-row="${at}"]`)?.focus({ preventScroll: true })
}
function drawCsv(box) {
  const redraw = () => box.redraw()
  const head = [h('h2', {}, t('csv.title')), h('span', { class: 'gap' }), closeX(box)]
  const why = Csv.why && h('p', { class: 'why', role: 'alert' }, Csv.why)
  if (Csv.step === 'read') return { head, body: [h('p', { role: 'status' }, t('csv.reading')), h('div', { class: 'waiting', 'aria-hidden': 'true' }, [1, 2, 3].map(() => h('div', { class: 'shimmer' })))], foot: [h('span', { class: 'spin' }), h('span', { class: 'gap' }), btn(t('common.stop'), () => { Csv.turn++; Csv.step = 'give'; redraw() }, '', { icon: 'stop' })] }
  if (Csv.step === 'give') {
    const input = h('input', { type: 'file', class: 'sr', tabindex: '-1', 'aria-label': t('csv.drop'), accept: '.csv,.tsv,.txt,text/csv,text/plain', onchange: (e) => takeCsvFile(e.target.files[0]) })
    return {
      head,
      body: [
        h('div', { class: 'csv-give' },
          h('button', { type: 'button', class: 'drop wide', onclick: () => input.click(), ondragover: (e) => { e.preventDefault(); e.currentTarget.classList.add('over') }, ondragleave: (e) => e.currentTarget.classList.remove('over'), ondrop: (e) => { e.preventDefault(); takeCsvFile(e.dataTransfer.files[0]) } }, svg('upload', 24), h('b', {}, t('csv.drop')), h('span', {}, 'CSV, TSV, TXT')), input,
          labelled(t('csv.paste'), h('textarea', { class: 'field', id: 'csv-text', rows: 7, placeholder: t('csv.paste_ph'), oninput: (e) => { Csv.text = e.target.value; byId('csv-read').disabled = !Csv.text.trim() } }, Csv.text))),
        why, h('p', { class: 'hint' }, t('csv.sent'))],
      foot: [btn(t('csv.example'), async () => { try { const { file } = await call('import.example'); if (await saveFile(file)) say(t('csv.example_saved')) } catch (e) { sayError(e) } }, 'quiet', { icon: 'download' }), h('span', { class: 'gap' }), btn(t('csv.read'), () => readCsv({ text: Csv.text }), 'accent', { id: 'csv-read', disabled: !Csv.text.trim() })],
    }
  }
  const used = Csv.rows.filter((r) => r.use), known = new Set(S.tags.map((x) => x.name.toLowerCase()))
  const fresh = [...new Set(used.flatMap((r) => r.tags))].filter((x) => !known.has(x.toLowerCase()))
  const ready = used.length > 0 && (Csv.channels.length > 0 || used.every((r) => r.channels.length))
  const put = async (how) => {
    try {
      const r = await call('import.apply', { rows: used.map(({ use, why, check, said, ...row }) => row), channels: Csv.channels, how })
      box.close(true)
      await load()
      sayUndo([t('csv.done', { n: r.n }), r.drafts > 0 && t('csv.done_drafts', { n: r.drafts }), r.no_image > 0 && t('csv.no_image', { n: r.no_image })].filter(Boolean).join('. '), r.undo)
    } catch (e) { Csv.why = errorText(e); redraw() }
  }
  const row = (r, i) => {
    const [tone, fate, why] = fateOf(r), odd = (k) => r.check.includes(k) ? ' odd' : ''
    const seen = (...keys) => { r.check = r.check.filter((k) => !keys.includes(k)); if (keys.includes('time')) r.unread = false }
    const told = (k) => r.check.includes(k) && !(r.unread && ['date', 'time'].includes(k)) && h('p', { class: 'odd-why' }, t(`csv.why_${r.why[k] ?? k}`, { said: r.said?.channel ?? '' }))
    const label = (k) => `${i + 1}. ${t(k)}`
    return h('tr', { class: r.use ? '' : 'off', 'data-id': `row-${i}` },
      h('td', {}, h('input', { type: 'checkbox', checked: r.use, 'aria-label': t('csv.include', { n: i + 1 }), onchange: () => { r.use = !r.use; redraw() } })),
      h('td', { class: 'csv-text' }, h('textarea', { class: `field${odd('text')}`, rows: 2, 'aria-label': label('csv.col_text'), onchange: (e) => { r.text = e.target.value; seen('text'); redraw() } }, r.text), told('text')),
      h('td', { class: 'csv-when' }, h('input', { type: 'date', class: `field${odd('date')}`, value: r.date ?? '', 'aria-label': label('csv.date'), onchange: (e) => { r.date = e.target.value || null; if (r.date && !r.time) r.time = '12:00'; seen('date', 'time'); redraw() } }),
        h('input', { type: 'time', class: `field${odd('time')}`, value: r.time ?? '', 'aria-label': label('csv.time'), onchange: (e) => { r.time = e.target.value || null; seen('time'); redraw() } }), r.unread && h('p', { class: 'odd-why' }, r.said?.when), told('date'), told('time')),
      h('td', { class: 'csv-tags' }, h('textarea', { class: `field${odd('tags')}`, rows: 2, title: r.tags.join(', '), 'aria-label': label('csv.col_tags'), onchange: (e) => { r.tags = e.target.value.split(',').map((x) => x.trim()).filter(Boolean).slice(0, 10); redraw() } }, r.tags.join(', '))),
      h('td', { class: 'csv-to' }, h('button', { type: 'button', class: `field${odd('channel')}`, 'data-row': i, 'aria-label': `${label('csv.col_channel')}: ${(r.channels.length ? r.channels : Csv.channels).map((id) => channelOf(id)?.name).join(', ') || t('common.none')}`, onclick: (e) => pickRowChannels(e.currentTarget, r, () => { seen('channel'); redraw() }) }, (r.channels.length || Csv.channels.length) ? channelIcons(r.channels.length ? r.channels : Csv.channels, 18) : h('span', { class: 'hint' }, t('common.none')), svg('down', 12)), told('channel')),
      h('td', { class: 'csv-fate' }, r.image && h('span', { title: r.image, role: 'img', 'aria-label': t('csv.col_image') }, svg('picture', 15)), h('span', { class: `badge ${tone}` }, fate), why && h('p', { class: 'hint' }, why)))
  }
  return {
    head,
    body: [
      Csv.by === 'model' && h('div', { class: 'note-line' }, svg('wand', 15), t('csv.by_model')),
      Csv.by === 'rules' && h('div', { class: 'note-line' }, svg('warn', 15), t('csv.by_rules')),
      Csv.columns && Csv.by !== 'model' && h('details', { class: 'cols', open: Csv.by === 'rules' || Csv.mapped }, h('summary', {}, Csv.columns.map((c) => c.name).filter(Boolean).slice(0, 6).join(', ')),
        h('div', { class: 'col-map' }, Csv.columns.map((c, i) => labelled(c.name || String(i + 1), select(c.as ?? '', [...COLUMNS.map((k) => [k, t(`csv.col_${k}`)]), ['', t('csv.col_skip')]], (v) => readCsv(Csv.source, Csv.columns.map((o, j) => j === i ? v || null : o.as)), { title: c.example ?? '' }))))),
      h('div', { class: 'labelled', role: 'group', 'aria-label': t('csv.to') }, h('span', {}, t('csv.to')), h('div', { class: 'flow wrap' }, S.channels.map((c) => h('button', { type: 'button', class: `chip${Csv.channels.includes(c.id) ? ' on' : ''}`, 'aria-pressed': String(Csv.channels.includes(c.id)), onclick: () => { Csv.channels = flip(Csv.channels, c.id); redraw() } }, serviceIcon(c.service, 20), h('span', { class: 'cut' }, c.name))), !S.channels.length && h('span', { class: 'hint' }, t('error.no_channel')))),
      Csv.rows.length > 0 && h('div', { class: 'flow wrap' }, h('b', {}, t('csv.rows', { n: Csv.rows.length })), Csv.left > 0 && h('span', { class: 'why' }, t('csv.left_out', { n: Csv.left })), fresh.length > 0 && h('span', { class: 'hint' }, t('csv.new_tags', { tags: fresh.join(', ') }))),
      Csv.rows.length > 0 && h('table', {}, h('thead', {}, h('tr', {}, h('th', {}), h('th', {}, t('csv.col_text')), h('th', {}, t('csv.col_when')), h('th', {}, t('csv.col_tags')), h('th', {}, t('csv.col_channel')), h('th', {}, t('csv.state')))), h('tbody', {}, Csv.rows.map(row))),
    ],
    foot: [btn(t('common.back'), () => { Csv.step = 'give'; Csv.why = null; redraw() }, 'quiet'), h('span', { class: 'gap' }), h('span', { class: Csv.why ? 'why' : 'hint', role: 'alert' }, Csv.why ?? (ready || !used.length ? '' : t('csv.need_channel'))), btn(t('csv.draft'), () => put('draft'), '', { disabled: !ready, id: 'csv-draft' }), btn(t('csv.schedule'), () => put('schedule'), 'accent', { disabled: !ready, id: 'csv-schedule' })],
  }
}

// ---------- settings of the screen ----------
function openScreenSettings() {
  U.menu = false
  byId('app').classList.remove('menu-open')
  const set = async (change, box) => { await run(() => call('settings.set', change)); box.redraw() }
  const row = (title, about, control) => h('div', { class: 'set-row' }, h('div', { class: 'gap' }, h('b', {}, title), about && h('p', { class: 'hint' }, about)), control)
  const box = dialog((box) => ({
    head: [h('h2', {}, t('screen.title')), h('span', { class: 'gap' }), closeX(box)],
    body: [
      row(t('screen.zone'), t('screen.zone_desc'), h('button', { type: 'button', class: 'field zone-field', id: 'screen-zone', 'aria-label': `${t('screen.zone')}: ${zoneCity(S.tz)}`, onclick: (e) => openZones(e.currentTarget, S.tz, (tz) => set({ tz }, box)) }, h('span', { class: 'cut gap' }, zoneCity(S.tz)), h('span', { class: 'hint' }, zoneAbout(S.tz).off), svg('down', 13))),
      row(t('screen.week_start'), null, seg(S.week_start, [[0, t('screen.sunday')], [1, t('screen.monday')]], (week_start) => set({ week_start }, box))),
      row(t('screen.slots'), t('screen.slots_desc'), toggle(S.show_slots, t('screen.slots'), (show_slots) => set({ show_slots }, box), { id: 'slots-on' })),
      row(t('screen.sample'), null, S.sample ? btn(t('banner.clear'), async () => { await clearSample(); box.redraw() }, 'small') : btn(t('start.sample'), async () => { await box.close(); run(() => call('sample.load')) }, 'small')),
      row(t('screen.keys'), null, btn(t('keys.help'), openKeys, 'small', { icon: 'keyboard' })),
    ],
  }), { width: 520, label: t('screen.title') })
  box.follow = box.redraw
}

// ---------- keys ----------
const CMD = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl'
function openKeys() {
  const line = (keys, text) => h('div', { class: 'key-line' }, h('span', { class: 'gap' }, text), keys.map((k) => h('kbd', {}, k)))
  dialog((box) => ({
    head: [h('h2', {}, t('keys.title')), h('span', { class: 'gap' }), closeX(box)],
    body: [h('div', {}, line(['N', 'P'], t('keys.new_post')), line(['N', 'I'], t('keys.new_idea')), line(['G', 'P'], t('keys.go_schedule')), line(['G', 'I'], t('keys.go_plan')),
      line(['Shift', 'V'], t('keys.switch')), line(['Shift', 'F'], t('keys.filter')), line(['Shift', 'G'], t('keys.group')), line([CMD, 'Shift', 'K'], t('keys.command')), line(['?'], t('keys.help'))),
      h('div', {}, h('b', { class: 'hint' }, t('keys.in_compose')), line([CMD, 'Enter'], t('keys.schedule')), line([CMD, 'Shift', 'Enter'], t('keys.schedule_new')))],
  }), { width: 460, label: t('keys.title') })
}

// ---------- the command window ----------
function openCommands() {
  let find = '', at = 0, found = []
  const things = [
    { icon: 'plus', label: t('side.new_post'), act: newPost },
    { icon: 'bulb', label: t('plan.new'), act: () => openIdea({}) },
    { icon: 'calendar', label: `${t('side.schedule')} · ${t('sched.calendar')}`, act: () => goTo('schedule', 'calendar') },
    { icon: 'list', label: `${t('side.schedule')} · ${t('sched.list')}`, act: () => goTo('schedule', 'list') },
    { icon: 'board', label: `${t('side.schedule')} · ${t('sched.board')}`, act: () => goTo('schedule', 'board') },
    { icon: 'bulb', label: `${t('side.plan')} · ${t('plan.ideas')}`, act: () => goTo('plan', 'ideas') },
    { icon: 'template', label: `${t('side.plan')} · ${t('plan.templates')}`, act: () => goTo('plan', 'templates') },
    { icon: 'rss', label: `${t('side.plan')} · ${t('plan.feeds')}`, act: () => goTo('plan', 'feeds') },
    { icon: 'wand', label: t('sched.fill'), act: async () => { await goTo('schedule', 'calendar'); openFill() } },
    { icon: 'upload', label: t('sched.csv'), act: openCsv },
    { icon: 'plus', label: t('side.add_channel'), act: () => editChannel(null) },
    { icon: 'settings', label: t('screen.title'), act: openScreenSettings },
    { icon: 'keyboard', label: t('keys.title'), act: openKeys },
  ]
  const has = (text) => text.toLowerCase().includes(find.toLowerCase())
  const search = () => [
    ['do', things.filter((x) => has(x.label))],
    ['channels', S.channels.filter((c) => find && has(`${c.name} ${serviceName(c.service)}`)).map((c) => ({ dot: serviceIcon(c.service, 18), label: c.name, act: () => openChannel(c.id) }))],
    ['posts', allPosts().filter((p) => find && has(p.text)).sort((a, b) => (b.at ?? Infinity) - (a.at ?? Infinity)).slice(0, 8).map((p) => ({ dot: h('span', { class: `mark ${lookOf(p)}` }, svg(LOOK_ICONS[lookOf(p)], 13)), label: p.text.trim().replace(/\s+/g, ' '), side: p.date ? whenText(p.date, p.time) : t('when.no_date'), act: () => openCompose({ id: p.id }) }))],
    ['ideas', S.ideas.filter((i) => find && has(`${i.title} ${i.body}`)).slice(0, 8).map((i) => ({ icon: 'bulb', label: i.title || i.body.trim().split('\n')[0], act: () => openIdea({ id: i.id }) }))],
  ].filter(([, list]) => list.length)
  const list = h('div', { class: 'command-list', role: 'listbox', id: 'command-list', 'aria-label': t('command.title') })
  const go = async (x) => { if (!x) return; await box.close(true); x.act() }
  const paint = () => {
    const groups = search()
    found = groups.flatMap(([, l]) => l)
    at = Math.max(0, Math.min(at, found.length - 1))
    let i = 0
    fill(list, groups.length ? groups.map(([name, l]) => [h('div', { class: 'title' }, t(`command.${name}`)), l.map((x) => { const me = i++; return h('button', { type: 'button', role: 'option', tabindex: '-1', id: `command-${me}`, 'aria-selected': String(me === at), onmousemove: () => { if (at !== me) { at = me; mark() } }, onclick: () => go(x) }, x.icon ? svg(x.icon) : x.dot, h('span', { class: 'cut gap' }, x.label), x.side && h('span', { class: 'hint' }, x.side)) })]) : h('p', { class: 'hint pad' }, t('command.none')))
    mark()
  }
  const input = h('input', { 'data-focus': true, id: 'command-find', role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'command-list', placeholder: t('command.ph'), 'aria-label': t('command.title'), oninput: (e) => { find = e.target.value.trim(); at = 0; paint() }, onkeydown: (e) => {
    if (e.isComposing) return
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step) { e.preventDefault(); at = (at + step + found.length) % (found.length || 1); mark() } else if (e.key === 'Enter') { e.preventDefault(); go(found[at]) }
  } })
  const mark = () => { list.querySelectorAll('[role="option"]').forEach((el, i) => { el.setAttribute('aria-selected', String(i === at)); if (i === at) el.scrollIntoView({ block: 'nearest' }) }); input.setAttribute('aria-activedescendant', `command-${at}`) }
  const box = dialog(() => ({ body: h('div', { 'data-raw': '', class: 'command-body' }, h('div', { class: 'find' }, svg('search', 18), input), list) }), { width: 560, cls: 'command', label: t('command.title') })
  paint()
}

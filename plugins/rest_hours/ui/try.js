// Trying other hours without saving: today and tomorrow of a few people, and who can take a job without breaking the rules.
async function openTry(crewIds) {
  const LIMIT = 15
  const asked = [...crewIds]
  let ids = [...crewIds]
  let d = null, which = 0, turn = 0
  /** Only what differs from what is saved: [{ crew_id, date, spans }] */
  let drafts = []
  /** The day after tomorrow, when a job runs past midnight: `crew:date` → { base, rev }. The window has no tab for it. */
  const beyond = new Map()
  /** The job as it was put on people: crew_id → [{ date, cells: spans the job added }] */
  const placed = new Map()
  /** What 「위반 없는 근무로」 did: crew_id → { date, removed, cover } */
  const eased = new Map()
  const unfolded = new Map()
  /** Nights typed on today's bars: crew_id → what they added to tomorrow */
  const nights = new Map()
  /** `crew`: who the text names: { who, any, ids, id: the one chosen, 'any' of a rank, 'none', or '' while it is open }. `wrong`: what a time field holds that is no time. */
  const job = { open: false, date: BOOT.today, from: null, to: null, n: 1, dept: '', task: '', busy: null, by: null, need: null, found: null, out: null, crew: [], wrong: {} }
  const text = h('input', { id: 'job-text', placeholder: t('try.job_hint'), 'aria-label': t('try.job'), maxlength: 300, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) readJob() } })
  const layer = openModal({ id: 'try', wide: true, title: () => t('try.title'), body: spin(), again: () => { text.placeholder = t('try.job_hint'); text.setAttribute('aria-label', t('try.job')); draw() }, leave: async () => !drafts.length || confirmAsk(t('try.close_title'), t('try.close_body'), t('try.close_yes'), true),
    gone: () => !ids.some(crewOf),
    live: () => {
      const left = ids.filter(crewOf)
      if (left.length === ids.length) return
      ids = left
      drafts = drafts.filter((x) => crewOf(x.crew_id))
      return read()
    } })

  // ---------- drafts ----------
  const rowOf = (id) => d?.rows.find((r) => r.crew_id === id)
  const draftOf = (id, date) => drafts.find((x) => x.crew_id === id && x.date === date)
  const baseOf = (id, date) => { const i = d.dates.indexOf(date); return i < 0 ? beyond.get(`${id}:${date}`)?.base : rowOf(id)?.base[i] }
  function setDraft(crew_id, date, spans) {
    const base = baseOf(crew_id, date)
    drafts = drafts.filter((x) => x.crew_id !== crew_id || x.date !== date)
    if (!base || !sameSpans(base, spans)) drafts.push({ crew_id, date, spans })
  }
  async function read() {
    const mine = ++turn
    try {
      const got = await call('try', { crew: ids, drafts })
      if (mine !== turn || !layer.open) return false
      d = got
      draw()
      return true
    } catch (e) {
      if (mine === turn && layer.open) { sayError(e); if (!d) layer.body(h('div', { class: 'nothing' }, h('p', {}, errorText(e)), btn(t('error.retry'), read))) }
      return false
    }
  }
  /** Tomorrow's night goes on into a day this window does not show: it stays in the draft and the server divides it. */
  const nightOf = (r, i) => { const to = i ? (draftOf(r.crew_id, d.dates[1])?.spans.at(-1)?.[1] ?? 0) - CELLS : 0; return i ? (to > 0 ? { to } : null) : nights.get(r.crew_id) }
  const longer = (spans, night) => night && spans.at(-1)?.[1] === CELLS ? [...spans.slice(0, -1), [spans.at(-1)[0], CELLS + night.to]] : spans
  function paint(r, date, spans, typed = false) {
    const i = d.dates.indexOf(date), late = nightOf(r, 1)
    const [own, tail] = overMidnight(spans)
    const patch = (at, x) => { r.days[at] = { ...r.days[at], spans: x, work: sum(x), rest: CELLS - sum(x), issues: [], red: [], amber: [], red_q: 0 } }
    if (i === 0 && typed && (tail.length || nights.has(r.crew_id))) {
      if (r.days[1].state !== 'open') { if (tail.length) { say(t('error.spill_off'), { error: true, ms: 6000 }); return draw() } } else {
        const [next, night] = carry(r.days[1].spans, nights.get(r.crew_id), tail)
        night ? nights.set(r.crew_id, night) : nights.delete(r.crew_id)
        setDraft(r.crew_id, d.dates[1], longer(next, late))
        patch(1, next)
        r.days[0].into = night?.to ?? 0
      }
    }
    if (i === 1 && !typed) nights.delete(r.crew_id)
    setDraft(r.crew_id, date, i === 0 ? own : typed ? spans : longer(own, late))
    patch(i, own)
    eased.delete(r.crew_id)
    if (unfolded.has(r.crew_id)) unfolded.set(r.crew_id, null)
    read()
  }
  function revert(id) {
    drafts = drafts.filter((x) => x.crew_id !== id)
    placed.delete(id)
    eased.delete(id)
    nights.delete(id)
    read()
  }

  // ---------- the job ----------
  let reading = 0
  async function readJob() {
    if (job.busy) return
    if (!text.value.trim()) { job.open = true; draw(); return text.focus() }
    const mine = ++reading
    job.busy = 'read'
    draw()
    try {
      const got = await call('try.read', { text: text.value })
      if (mine !== reading || !layer.open) return
      Object.assign(job, { date: got.date ?? d.dates[0], from: got.from, to: got.to, n: got.n ?? 1, dept: got.dept ?? '', task: got.task ?? '', by: got.by, busy: null, need: null, found: null, wrong: {}, crew: got.crew.map((c) => ({ ...c, id: c.any ? 'any' : c.ids.length === 1 ? c.ids[0] : '' })) })
      if (!d.dates.includes(job.date)) { job.date = ''; job.need = 'try.job_days'; job.open = true; return draw() }
      if (job.by === 'rules' || !ready() || unknown().length) { job.open = true; return draw() }
      await find()
    } catch (e) { if (mine === reading) { job.busy = null; job.open = true; if (layer.open) { draw(); sayError(e) } } }
  }
  const known = () => job.crew.filter((c) => c.ids.length)
  const unknown = () => job.crew.filter((c) => !c.ids.length).map((c) => c.who)
  const named = () => [...new Set(known().map((c) => c.id).filter(Number))]
  function ready() {
    job.need = job.wrong.from || job.wrong.to ? 'bar.bad_time' : !job.date || job.from == null || job.to == null ? 'try.job_need' : job.from === job.to ? 'bar.same' : !(Number.isInteger(job.n) && job.n >= 1) ? 'try.job_people' : known().some((c) => c.id === '') ? 'try.job_which' : null
    return !job.need
  }
  const jobEnd = () => (job.to <= job.from ? job.to + CELLS : job.to)
  async function find() {
    if (job.busy === 'find') return
    if (!ready()) { job.open = true; return draw() }
    for (const id of [...placed.keys()]) takeOut(id)
    job.busy = 'find'
    draw()
    const sent = drafts
    try {
      const got = await call('try.find', { date: job.date, from: job.from, to: jobEnd(), n: job.n, dept: job.dept || null, crew: named(), among: known().filter((c) => c.id === 'any').flatMap((c) => c.ids), drafts: sent })
      if (!layer.open) return
      job.found = { ...got, want: Math.max(job.n, named().length), sent }
      job.busy = null
      job.open = false
      job.out = null
      which = Math.max(0, d.dates.indexOf(job.date))
      for (const id of got.picked) await putIn(got.options.find((o) => o.crew_id === id), false)
      ids = [...ids.filter((x) => placed.has(x)), ...ids.filter((x) => !placed.has(x))]
      await read()
    } catch (e) { job.busy = null; job.open = true; if (layer.open) { draw(); sayError(e) } }
  }
  async function putIn(o, show = true) {
    if (!ids.includes(o.crew_id)) {
      if (ids.length >= LIMIT) return say(t('now.too_many'))
      ids = [...ids, o.crew_id]
    }
    if (!rowOf(o.crew_id) && !await read()) return
    const cells = []
    for (const x of o.drafts) {
      if (!d.dates.includes(x.date)) {
        const { rows } = await call('team', { date: x.date, crew: [o.crew_id] })
        beyond.set(`${o.crew_id}:${x.date}`, { base: rows[0].day.spans, rev: rows[0].day.rev })
      }
      const then = job.found.sent.find((y) => y.crew_id === o.crew_id && y.date === x.date)?.spans ?? baseOf(o.crew_id, x.date) ?? []
      const before = toCells(then)
      const added = toSpans(toCells(x.spans).map((v, i) => v & ~before[i] & 1))
      cells.push({ date: x.date, cells: added })
      // Added to what is there now: it may have been painted since the search began.
      setDraft(o.crew_id, x.date, tidy([...(draftOf(o.crew_id, x.date)?.spans ?? then), ...added]))
    }
    placed.set(o.crew_id, cells)
    eased.delete(o.crew_id)
    if (show) await read()
  }
  /** Takes back the hours the job added and leaves what was painted by hand. */
  function takeOut(id) {
    for (const { date, cells } of placed.get(id) ?? []) {
      const added = toCells(cells)
      setDraft(id, date, toSpans(toCells(draftOf(id, date)?.spans ?? baseOf(id, date) ?? []).map((v, i) => v & ~added[i] & 1)))
    }
    placed.delete(id)
    eased.delete(id)
    if (!asked.includes(id) && !drafts.some((x) => x.crew_id === id)) ids = ids.filter((x) => x !== id)
  }

  function jobBox() {
    const f = (label, el) => h('label', { class: 'field' }, h('span', {}, label), el)
    const wrong = h('p', { class: 'bad', role: 'alert' })
    const time = (key, up) => {
      const put = (v, el) => { const c = checkTime(el, up); job[key] = c; job.wrong[key] = c == null && v.trim(); if (c != null) el.value = clock(c); wrong.textContent = job.wrong.from || job.wrong.to ? t('bar.bad_time') : '' }
      const el = timeField(job[key], t(`try.job_${key}`), put, { id: `job-${key}` })
      if (job.wrong[key]) { el.value = job.wrong[key]; el.setAttribute('aria-invalid', 'true') }
      return el
    }
    const person = (id) => { const c = crewOf(id); return [id, [c?.name, c?.rank && rankName(c.rank)].filter(Boolean).join(', ')] }
    const who = (c, i) => f(t('try.job_who'), select(c.id, [...(c.any ? [['any', c.who]] : c.ids.length > 1 ? [['', t('sheet.choose_one')]] : []), ...c.ids.map(person), ['none', t('try.job_anyone')]], (v) => { c.id = Number(v) || v }, { id: `job-who-${i}` }))
    const words = [job.date && dayWeek(job.date), job.from != null && job.to != null && spanText([job.from, jobEnd()]), job.task, job.dept && t(`dept.${job.dept}`), t('try.people', { n: Number(job.n) || 0 })].filter(Boolean).join(', ')
    return h('section', { class: 'job', 'aria-label': t('try.job') },
      h('div', { class: 'job-say' }, svg('spark', 16), text,
        btn(job.busy === 'read' ? [spin(), t('try.job_reading')] : t('try.job_read'), readJob, 'small', { id: 'job-read', disabled: !!job.busy }),
        btn([t('try.job_fields'), svg(job.open ? 'up' : 'down', 13)], () => { job.open = !job.open; draw() }, 'small quiet', { id: 'job-more', 'aria-expanded': String(job.open) })),
      job.open && [h('div', { class: 'job-fields' },
        f(t('common.date'), select(job.date, [...(job.date ? [] : [['', t('sheet.choose_one')]]), [d.dates[0], `${t('common.today')} ${dayShort(d.dates[0])}`], [d.dates[1], `${t('common.tomorrow')} ${dayShort(d.dates[1])}`]], (v) => { job.date = v }, { id: 'job-date' })),
        f(t('try.job_from'), time('from', false)), f(t('try.job_to'), time('to', true)), known().map(who),
        f(t('try.job_n'), h('input', { class: 'num', id: 'job-n', type: 'number', min: 1, max: LIMIT, value: job.n, onchange: (e) => { job.n = Number(e.target.value) } })),
        f(t('try.job_dept'), select(job.dept, [['', t('try.job_any')], ...['deck', 'engine', 'catering', 'other'].map((x) => [x, t(`dept.${x}`)])], (v) => { job.dept = v }, { id: 'job-dept' })),
        btn(job.busy === 'find' ? spin() : [svg('people', 15), t('try.job_find')], find, 'accent', { id: 'job-find', disabled: !!job.busy })), wrong,
      job.by === 'rules' && h('p', { class: 'hint' }, t('try.job_rules')), h('p', { class: 'hint' }, t('common.sent_to_ai'))],
      unknown().length > 0 && h('p', { class: 'bad', role: 'status' }, t('try.job_unknown', { names: unknown().join(', ') })),
      job.need && h('p', { class: 'bad', role: 'alert' }, t(job.need)),
      job.found && found(words))
  }
  function found(words) {
    const { options, short, picked, want } = job.found
    // Who was named is seen first, with the reason when it cannot be.
    const fit = options.filter((o) => o.ok || o.named), out = options.filter((o) => !o.ok && !o.named)
    const missed = options.filter((o) => o.named && !o.ok).map((o) => o.name)
    const why = (o) => o.why === 'busy' ? t('try.why_busy') : o.why === 'off' ? t('try.why_off') : t('try.why_bad', { when: o.at ? `${o.at.date === job.date ? '' : `${dayShort(o.at.date)} `}${spanText([o.at.from, o.at.to])}` : '' })
    const chip = (o) => {
      const on = placed.has(o.crew_id)
      return h('li', { class: `option${on ? ' on' : ''}${o.ok ? '' : ' out'}`, 'data-crew': o.crew_id }, h('b', {}, o.name), h('span', { class: 'hint' }, rankName(o.rank)), h('span', { class: `hint num${o.ok ? '' : ' t-bad'}` }, o.ok ? t('try.week', { time: long(o.week) }) : why(o)),
        (on || !['busy', 'off'].includes(o.why)) && btn(t(on ? 'try.take_out' : 'try.put_in'), async () => { if (on) { takeOut(o.crew_id); read() } else try { await putIn(o) } catch (e) { sayError(e) } }, 'small', { 'data-key': 'swap', 'aria-label': `${o.name} ${t(on ? 'try.take_out' : 'try.put_in')}` }))
    }
    return h('div', { class: 'found' }, h('p', { class: 'row' }, h('b', {}, words), missed.length ? h('span', { class: 'pill red', role: 'status' }, t('try.named_out', { names: missed.join(', ') })) : short ? h('span', { class: 'pill red', role: 'status' }, picked.length ? t('try.short', { want, got: picked.length }) : t('try.nobody_fits')) : h('span', { class: 'pill green', role: 'status' }, t('try.found', { n: options.filter((o) => o.ok).length }))),
      fit.length > 0 && h('ul', { class: 'options' }, fit.map(chip)),
      out.length > 0 && h('details', { open: job.out ?? (short && !missed.length), ontoggle: (e) => { job.out = e.target.open } }, h('summary', {}, `${t('try.left_out')} ${comma(out.length)}`), h('ul', { class: 'options' }, out.map(chip))))
  }

  // ---------- hours that break nothing ----------
  async function ease(r, day) {
    try {
      const { draft, removed, cover } = await call('try.safe', { crew_id: r.crew_id, date: day.date, drafts })
      if (!layer.open) return
      setDraft(r.crew_id, day.date, draft.spans)
      eased.set(r.crew_id, { date: day.date, removed, cover })
      await read()
    } catch (e) { sayError(e) }
  }
  /** Someone else takes the hours that were given up. */
  async function take(who, date, spans) {
    if (!ids.includes(who.crew_id)) {
      if (ids.length >= LIMIT) return say(t('now.too_many'))
      ids = [...ids, who.crew_id]
      if (!await read()) return
    }
    const i = d.dates.indexOf(date)
    setDraft(who.crew_id, date, tidy([...rowOf(who.crew_id).days[i].spans, ...spans]))
    await read()
  }

  // ---------- drawing ----------
  function row(r) {
    const day = r.days[which]
    const locked = day.state === 'far' ? t('bar.locked_far') : day.state === 'off' ? t('bar.locked_off') : null
    const open = unfolded.has(r.crew_id), only = unfolded.get(r.crew_id) ?? null
    const e = eased.get(r.crew_id)
    const changed = drafts.some((x) => x.crew_id === r.crew_id)
    const later = r.later.filter((x) => x.in > 1)
    return h('section', { class: 'try-row', 'data-crew': r.crew_id, 'aria-label': r.name },
      h('div', { class: 'row' }, h('b', { class: day.red_q ? 't-bad' : '' }, r.name), h('span', { class: 'hint' }, rankName(r.rank)), h('span', { class: 'hint num' }, t('bar.totals', { work: total(day.work), rest: total(day.rest) })),
        day.issues.length > 0 && h('button', { type: 'button', class: `pill ${day.red_q ? 'red' : 'amber'} nc num`, 'data-key': 'nc', 'aria-expanded': String(open), 'aria-label': `${t('team.expand', { name: r.name })}, ${t('issue.count', { n: day.issues.length })}`, onclick: () => { open ? unfolded.delete(r.crew_id) : unfolded.set(r.crew_id, null); draw() } }, t('issue.count', { n: day.issues.length }), svg(open ? 'up' : 'down', 12)),
        later.length > 0 && h('span', { class: 'pill red', title: later.map((x) => dayWeek(x.date)).join(', ') }, t('try.later', { n: later[0].in })), h('span', { class: 'gap' }),
        day.red_q > 0 && !locked && btn(t('try.safe'), () => ease(r, day), 'small quiet', { 'data-key': 'safe', 'aria-label': `${r.name} ${t('try.safe')}` }), icoBtn('undo', `${r.name} ${t('try.revert')}`, () => revert(r.crew_id), { 'data-key': 'revert', disabled: !changed })),
      dayBar(day, { label: t('bar.label', { name: r.name, date: dayWeek(day.date) }), height: 50, base: r.base[which], now: which ? null : d.cell, locked, only, onpaint: (spans) => paint(r, day.date, spans), onlocked: () => say(locked) }),
      e?.date === day.date && h('div', { class: 'cover', role: 'status' }, h('span', {}, t('try.safe_done', { range: e.removed.map(spanText).join(', ') })), e.cover.length ? [h('span', { class: 'hint' }, t('try.cover_who')), e.cover.map((c) => btn(c.name, () => take(c, e.date, e.removed), 'small', { 'aria-label': `${c.name} ${t('try.put_in')}` }))] : h('span', { class: 'hint' }, t('try.cover_none'))),
      open && day.issues.length > 0 && issueList(day, only, (i) => { unfolded.set(r.crew_id, i); draw() }),
      open && !locked && spanList(asTyped(day.spans, day.into, nightOf(r, which)), { onset: (spans) => paint(r, day.date, spans, true) }))
  }
  function draw() {
    if (!d || !layer.open) return
    const seg = (i, label) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(which === i), 'data-key': `day-${i}`, onclick: () => { which = i; unfolded.clear(); draw() } }, `${label} ${dayShort(d.dates[i])}`)
    const n = new Set(drafts.map((x) => x.crew_id)).size
    layer.body(jobBox(), h('div', { class: 'row' }, h('div', { class: 'seg', role: 'tablist', 'aria-label': t('common.date') }, seg(0, t('common.today')), seg(1, t('common.tomorrow'))), legend('work', 'watch', 'bad'), h('span', { class: 'legend' }, h('span', {}, h('i', { class: 'key k-diff' }), t('try.changed')))), d.rows.map(row))
    layer.foot(h('span', { class: 'hint' }, t('try.not_saved')), h('span', { class: 'gap' }), btn(t('common.close'), () => layer.close(), '', { id: 'try-close' }), btn(moving ? spin() : t('try.move', { n }), move, 'accent', { id: 'try-move', disabled: !n || moving }))
  }

  // ---------- into the timesheet ----------
  let moving = false
  const move = () => doing(async () => {
    if (moving) return
    moving = true
    draw()
    const items = drafts.map((x) => { const i = d.dates.indexOf(x.date); return { ...x, rev: i < 0 ? beyond.get(`${x.crew_id}:${x.date}`)?.rev : rowOf(x.crew_id)?.days[i].rev } })
    try {
      const out = await call('days.save', { items })
      layer.drop()
      sayUndo([t('try.moved', { n: out.n }), out.new_bad > 0 && t('log.new_bad', { n: out.new_bad })].filter(Boolean).join(', '), out.batch)
      await reload()
    } catch (e) {
      moving = false
      if (!String(e?.message ?? e).includes('error.changed')) { draw(); return sayError(e) }
      // The base below is new now, so the dashes show what moving again would replace.
      for (const key of beyond.keys()) {
        const [id, date] = key.split(':')
        try { const { rows } = await call('team', { date, crew: [Number(id)] }); beyond.set(key, { base: rows[0].day.spans, rev: rows[0].day.rev }) } catch (err) { sayError(err) }
      }
      await read()
      say(t('try.moved_changed'), { error: true, ms: 9000 })
    }
  })
  await read()
}

// One person's days: the calendar, what is wrong on a day and why, and the bar of that day.

/** One line of text: a pasted line break becomes a space, and Enter saves. */
const lineField = (value, onsave, extra = {}) => h('input', { value, maxlength: 200, onblur: (e) => { if (!e.target.gone) onsave(e.target) }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); onsave(e.target) } },
  onpaste: (e) => {
    const text = e.clipboardData?.getData('text') ?? ''
    if (!/[\r\n]/.test(text)) return
    e.preventDefault()
    const el = e.target, room = el.maxLength - el.value.length + el.selectionEnd - el.selectionStart
    el.setRangeText(text.replace(/\s*[\r\n]+\s*/g, ' ').slice(0, Math.max(0, room)), el.selectionStart, el.selectionEnd, 'end')
  }, ...extra })
/** Draws a bar and its spans again. A stop that got another name keeps the focus by its place. */
function keepStop(node, redraw) {
  const stops = () => [...node.querySelectorAll('.bar, .span-list input, .span-list button')]
  const had = node.contains(document.activeElement), at = stops().indexOf(document.activeElement)
  redraw()
  if (had && !node.contains(document.activeElement)) (stops()[at] ?? stops().at(-1))?.focus({ preventScroll: true })
}

SCREENS.sheet = (() => {
  let d = null, only = null, sub = 'day', crewId = null, date = null
  let turn = 0
  /** The day another screen opened, when it is not today. Going from day to day in the calendar leaves it. */
  let opened = null
  /** The month on paper is over the page. */
  let onPaper = false
  /** Painted, and the server has not counted it yet: the old hatching would be wrong. */
  let waiting = false
  /** Days being picked, or null. `anchor` is where a range starts. */
  let picking = null, anchor = null, dragging = null
  /** The tab beside the day: { id, el }. It lives through redraws. */
  let pane = null
  let parts = null
  let noteWork = null

  async function open(args = {}) {
    const had = crewId
    crewId = args.crew_id ?? (crewOf(crewId) ? crewId : null) ?? (BOOT.crew.find((c) => c.on) ?? BOOT.crew[0])?.id ?? null
    date = args.date ?? date ?? BOOT.today
    if (args.date) opened = date === BOOT.today ? null : date
    sub = args.tab ?? sub
    onPaper = !!args.record
    only = null
    if (had !== crewId) picking = null
    parts = pane = null
    if (crewId == null) { d = null; return draw() }
    await read()
    if (onPaper) await paper()
  }
  /** Where the person is in here, and what opens it again. A day that is open already stays the one the calendar went to. */
  const at = () => crewId == null ? [] : [crewId, sub, sub === 'day' && opened, onPaper && 'record'].filter(Boolean)
  function args([id, tab, ...rest]) {
    if (!id) return {}
    const day = rest.find((x) => /^\d{4}-\d\d-\d\d$/.test(x)) ?? null
    const same = Number(id) === crewId && day === opened
    return { crew_id: Number(id), tab: ['schedule', 'recent'].includes(tab) ? tab : 'day', record: rest.includes('record'), ...(!same && tab === 'day' && { date: day ?? BOOT?.today }) }
  }
  /** What changed elsewhere, where the person is. */
  async function refresh() {
    if (crewId != null && !crewOf(crewId)) { crewId = d = null; pane = null; say(t('save.gone'), { error: true }); return go('crew') }
    if (crewId == null) return open()
    await read()
    pane?.el.refresh?.()
  }
  const again = () => pane?.el.again?.()
  /** Read again with what is painted and not saved yet. An answer that a newer paint has passed is thrown away. */
  async function read() {
    const mine = ++turn
    const got = await call('sheet', { crew_id: crewId, date, drafts: Saver.drafts(crewId) })
    if (mine !== turn) return
    d = got
    waiting = false
    date = d.date
    only = only && (d.day.issues.find((i) => i.kind === only.kind && i.from === only.from) ?? null)
    draw()
    if (ROUTE.name === 'sheet') tellPlace()
  }
  async function saved(id, out) {
    if (id !== crewId || !d) return
    const mine = out.revs?.find((r) => r.date === d.day.date)
    if (mine) d.day.rev = mine.rev
    try { await boot(); if (ROUTE.name === 'sheet') await read() } catch (e) { sayError(e) }
  }
  async function show(tab, to = date) {
    if (tab !== sub && !await leavePane()) return
    if (tab === 'recent' && sub !== tab) await Saver.save(crewId)
    if (to !== date) only = null
    sub = tab
    date = to
    await read().catch(sayError)
  }
  const move = (to) => show('day', to)
  const leavePane = async () => !pane?.el.leave || await pane.el.leave()
  async function leave() {
    if (!await leavePane()) return false
    if (document.activeElement?.id === 'note') document.activeElement.blur()
    if (await noteWork === false && !await confirmAsk(t('save.leave_title'), t('save.leave_body'), t('save.leave_yes'), true)) return false
    pane = null
    return true
  }

  // ---------- the head ----------
  function who() {
    const same = new Set(BOOT.crew.filter((c, i, all) => all.some((x, j) => j !== i && x.name === c.name)).map((c) => c.id))
    const option = (c) => h('option', { value: c.id }, same.has(c.id) && c.rank ? `${c.name} (${rankName(c.rank)})` : c.name)
    const groups = [['on', BOOT.crew.filter((c) => c.on)], ['next', BOOT.crew.filter((c) => !c.on && c.next)], ['past', BOOT.crew.filter((c) => !c.on && !c.next)]].filter(([, list]) => list.length)
    const el = h('select', { class: 'who', id: 'who', 'aria-label': t('sheet.choose'), onchange: async (e) => { if (!await go('sheet', { crew_id: Number(e.target.value), date, tab: sub })) e.target.value = crewId } },
      groups.length > 1 ? groups.map(([k, list]) => h('optgroup', { label: t(`sheet.group_${k}`) }, list.map(option))) : BOOT.crew.map(option))
    el.value = crewId
    return el
  }
  function head() {
    const tabs = ['day', 'schedule', 'recent']
    const tab = (id) => h('button', { type: 'button', role: 'tab', id: `sub-${id}`, 'aria-selected': String(sub === id), tabindex: sub === id ? null : '-1', onclick: () => sub !== id && show(id) }, t(`sheet.sub_${id}`))
    return [who(), d.assignment && h('div', { class: 'seg', role: 'tablist', 'aria-label': t('sheet.title') }, tabs.map(tab)), h('span', { class: 'gap' }),
      d.missing.n > 0 && h('button', { class: 'pill red', id: 'missing', type: 'button', onclick: () => move(d.missing.first) }, t('sheet.missing', { n: d.missing.n })), Saver.badge(crewId),
      d.assignment && btn([svg('book', 15), t('sheet.record')], async () => { if (await Saver.save(crewId)) paper() }, 'small', { id: 'record-open' })]
  }
  function paper() {
    onPaper = !!d.assignment
    tellPlace()
    if (onPaper) return openRecord(crewId, d.month, () => { onPaper = false; tellPlace() })
  }
  const fact = (name, value) => h('div', {}, h('span', { class: 'hint' }, name), h('div', {}, value))
  function facts() {
    const a = d.assignment
    return a && [fact(t('crew.rank'), rankName(a.rank)), fact(t('crew.period'), t('sheet.period', { from: dayFull(a.start), to: a.end ? dayFull(a.end) : t('common.open_end') })), fact(t('crew.watch'), t(a.watch ? 'sheet.watch_yes' : 'sheet.watch_no')),
      d.rule && fact(t('crew.rule'), h('button', { class: 'link t-work', id: 'rule-open', type: 'button', onclick: () => openRule(d.rule) }, ruleName(d.rule))), a.note && fact(t('crew.note'), a.note),
      h('div', { class: `big ${d.month_bad ? 't-bad' : 't-good'}` }, h('b', { class: 'num' }, d.month_bad), h('span', { class: 'hint' }, t('sheet.month_bad'), d.ahead_bad > 0 && `, ${t('sheet.ahead_bad', { n: d.ahead_bad })}`))]
  }

  // ---------- the calendar ----------
  const mayPick = (m) => m && m.kind !== 'off' && !m.far
  function calendar() {
    const cell = (m) => {
      const off = m.kind === 'off'
      const words = [dayLong(m.date), off ? t('sheet.c_off') : t(m.kind === 'work' ? 'common.work' : 'common.rest'), m.edited && t('sheet.c_edited'), m.bad && t('sheet.c_bad'), m.missing && t('sheet.c_missing')].filter(Boolean).join(', ')
      return h('button', { type: 'button', class: ['day', m.kind, m.edited && 'edited', m.bad && 'bad-day', m.missing && 'missing', !m.in && 'other', m.date === BOOT.today && 'today'].filter(Boolean).join(' '), 'data-date': m.date, disabled: off || (picking && m.far), 'aria-label': words,
        // While picking, a pointer picks when it comes down. Only keys and assistive tools get here then.
        onclick: (e) => { if (!picking) move(m.date); else if (!e.detail) pick(m.date, e.shiftKey) } }, h('span', { class: 'num' }, Number(m.date.slice(8))))
    }
    const c = d.counts
    const n = (kind, v) => h('div', { class: `tally ${kind}` }, h('i', { class: 'num' }, v), h('span', {}, t(`sheet.c_${kind}`)))
    const grid = h('div', { class: `cal-grid${d.days.length > 35 ? ' six' : ''}${picking ? ' picking' : ''}`, onkeydown: walk, onpointerdown: pickDown, onpointermove: pickMove }, weekdays().map((w) => h('span', { class: 'wd', 'aria-hidden': 'true' }, w)), d.days.map(cell))
    return [h('div', { class: 'cal-head' }, btn(t('sheet.today'), () => move(BOOT.today), 'small', { id: 'to-today' }), h('span', { class: 'gap' }),
      d.prev ? icoBtn('left', t('sheet.prev'), () => move(d.prev), { id: 'month-prev' }) : h('span', { class: 'icon' }), h('h2', { 'aria-live': 'polite' }, monthName(d.month)), d.next ? icoBtn('right', t('sheet.next'), () => move(d.next), { id: 'month-next' }) : h('span', { class: 'icon' }),
      h('span', { class: 'gap' }), btn(t(picking ? 'sheet.pick_done' : 'sheet.pick_days'), () => { picking = picking ? null : new Set(); anchor = null; draw() }, 'small', { id: 'pick-days', 'aria-pressed': String(!!picking) })),
    grid,
    picking ? h('div', { class: 'pick-bar' }, h('b', { class: 'num', id: 'picked', role: 'status' }), h('span', { class: 'gap' }),
      btn([svg('plus', 14), t('sheet.fill_work')], () => openFill('work'), 'small', { id: 'fill-work' }), btn([svg('empty', 14), t('sheet.fill_rest')], () => openFill('rest'), 'small', { id: 'fill-rest' }), icoBtn('x', t('sheet.pick_none'), () => { picking.clear(); anchor = null; mark() }, { id: 'pick-none' }))
      : h('div', { class: 'tallies' }, n('plan', c.plan), n('edited', c.edited), n('rest', c.rest), n('bad', c.bad), n('missing', c.missing))]
  }
  /** Which days are on. Alone, so that a drag over the days does not draw them again. */
  function mark() {
    for (const el of parts.cal.querySelectorAll('[data-date]')) {
      const on = picking ? picking.has(el.dataset.date) : el.dataset.date === date
      el.classList.toggle('on', on)
      el.setAttribute('aria-pressed', String(on))
    }
    if (!picking) return
    byId('picked').textContent = t('sheet.picked', { n: picking.size })
    for (const id of ['fill-work', 'fill-rest', 'pick-none']) byId(id).disabled = !picking.size
  }
  /** The days on the calendar from one to another that can be picked. */
  const between = (a, b) => { const [x, y] = a < b ? [a, b] : [b, a]; return d.days.filter((m) => mayPick(m) && m.date >= x && m.date <= y).map((m) => m.date) }
  function pick(to, range) {
    if (range && anchor) for (const x of between(anchor, to)) picking.add(x)
    else if (!picking.delete(to)) picking.add(to)
    anchor = to
    mark()
  }
  const dayUnder = (e) => { const to = document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-date]')?.dataset.date; return mayPick(d.days.find((m) => m.date === to)) ? to : null }
  function pickDown(e) {
    const to = picking && !e.button && dayUnder(e)
    if (!to) return
    const from = e.shiftKey && anchor ? anchor : to
    dragging = { from, on: from !== to || !picking.has(to), base: new Set(picking) }
    anchor = from
    dragTo(to)
  }
  function pickMove(e) { if (dragging) { const to = dayUnder(e); if (to) dragTo(to) } }
  function dragTo(to) {
    picking = new Set(dragging.base)
    for (const x of between(dragging.from, to)) dragging.on ? picking.add(x) : picking.delete(x)
    mark()
  }
  for (const end of ['pointerup', 'pointercancel']) addEventListener(end, () => { if (dragging) { dragging = null; draw() } })
  /** Arrows go from day to day. */
  function walk(e) {
    const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[e.key]
    const from = e.target.dataset.date
    if (!by || !from) return
    e.preventDefault()
    for (let x = plusDays(from, by), el; (el = parts.cal.querySelector(`[data-date="${x}"]`)); x = plusDays(x, by)) if (!el.disabled) return el.focus()
  }

  // ---------- the day ----------
  function nowBox() {
    const n = d.now
    if (!n) return null
    const ok = n.status === 'ok', word = t(n.state === 'work' ? 'clock.stop' : 'clock.start')
    parts.now.className = `panel now-box ${ok ? 'good' : 'stop'}`
    return [h('div', {}, h('b', { class: ok ? 't-good' : 't-bad' }, ok ? (n.work_until ? t('sheet.can_work', { time: pointText(n.work_until, BOOT.today) }) : t('sheet.can_always')) : t('sheet.must_rest', { time: pointText(n.rest_until, BOOT.today) })), n.exception && h('span', { class: 'pill amber' }, t('now.exception')),
      h('div', { class: 'elapsed' }, h('span', {}, t(n.state === 'work' ? 'sheet.working' : 'sheet.resting')), h('b', { class: 'num', id: 'elapsed' }, elapsed(n.since)),
        n.next_work != null && h('span', { class: 'hint num' }, t('sheet.next_work', { time: longMinutes(n.next_work) })))),
    h('button', { class: `round big${n.state === 'work' ? ' on' : ''}`, id: 'clock', type: 'button', 'aria-pressed': String(n.state === 'work'), 'aria-label': word, title: word, onclick: async () => { const who = { crew_id: crewId, name: d.crew.name, clock: n.clock, state: n.state }; if (await Saver.save(who.crew_id)) punch(who) } }, svg(n.state === 'work' ? 'stop' : 'play', 26))]
  }
  function elapsed(since) {
    const s = since == null ? Infinity : Math.max(0, Math.floor((Date.now() - since) / 1000))
    return s >= 7 * 86400 ? t('time.over_week') : `${pad2(Math.floor(s / 3600))}:${pad2(Math.floor(s / 60) % 60)}:${pad2(s % 60)}`
  }
  const cellNow = () => { const x = new Date(); return x.getHours() * 4 + Math.floor(x.getMinutes() / 15) }
  let lastCell = cellNow()
  setInterval(() => {
    if (ROUTE.name !== 'sheet' || !d) return
    if (d.now && byId('elapsed')) byId('elapsed').textContent = elapsed(d.now.since)
    // Until when to work or rest is counted from the cell of now.
    if (cellNow() === lastCell || !active || document.hidden || layers.length || Saver.dirty()) return
    lastCell = cellNow()
    reload()
  }, 1000)

  function noteRow() {
    const day = d.day, id = crewId
    return [h('h2', {}, dayLong(day.date)), day.edited && h('span', { class: 'pill plain' }, t('sheet.c_edited')),
      lineField(day.note, (el) => { noteWork = saveNote(el, id, day.date) }, { id: 'note', placeholder: t('sheet.note_hint'), 'aria-label': t('sheet.note'), disabled: day.state === 'off' })]
  }
  /** False when it could not be saved. */
  async function saveNote(el, crew_id, on) {
    const text = el.value.trim()
    const before = el.kept ?? (d?.day.date === on && crew_id === crewId ? d.day.note : null)
    if (text === before) return true
    el.kept = text
    try {
      await call('note.save', { crew_id, date: on, text })
      if (d && crew_id === crewId && d.day.date === on) d.day.note = text
      say(t('sheet.note_saved'))
      await boot()
      return true
    } catch (e) { el.kept = before; sayError(e); return false }
  }

  function barPanel() {
    const day = waiting ? { ...d.day, red: [], amber: [] } : d.day
    const locked = day.state === 'far' ? t('bar.locked_far') : day.state === 'off' ? t('bar.locked_off') : null
    const plan = d.has_schedule || locked
    return [h('div', { class: 'row' }, h('h3', {}, dayWeek(day.date)), h('span', { class: 'num', id: 'totals' }, t('bar.totals', { work: total(day.work), rest: total(day.rest) })), legend('work', ...(d.assignment?.watch ? ['watch'] : []), 'bad', ...(day.amber.length ? ['ex'] : [])), h('span', { class: 'gap' }),
        !plan && btn([svg('plus', 14), t('sheet.to_schedule')], () => show('schedule'), 'small', { id: 'to-schedule', title: t('sheet.no_schedule') }),
        (plan || day.edited) && btn([svg('undo', 14), t('bar.revert')], () => reset('days.revert', 'bar.reverted'), 'small quiet', { id: 'revert', disabled: !day.edited || !!locked }), btn([svg('empty', 14), t('bar.clear')], () => reset('days.clear', 'bar.cleared'), 'small quiet', { id: 'clear', disabled: !!locked || !day.work })),
      dayBar(day, { label: t('bar.label', { name: d.crew.name, date: dayWeek(day.date) }), now: day.date === BOOT.today ? BOOT.cell : null, locked, only, onpaint: (spans) => { Nights.painted(crewId, day.date); paint(spans) } }),
      spanList(Nights.shown(crewId, day), { // After the Tab that ended the typing has moved on, or the focus is lost with the old row.
        onset: (spans) => { const id = crewId; setTimeout(() => { if (id === crewId && d?.day.date === day.date) setSpans(spans) }) }, locked: !!locked })]
  }
  /** The color changes now, and the server's count comes after it. */
  function paint(spans, into = d.day.into) {
    const day = d.day
    only = null
    waiting = true
    // The typed row is one of the day's spans now.
    parts.bar.querySelector('.span-row.fresh')?.classList.remove('fresh')
    Saver.put(crewId, day.date, spans, day.rev)
    d.day = { ...day, spans, into, edited: true, work: sum(spans), rest: CELLS - sum(spans), watch: d.assignment?.watch && day.plan ? day.plan : day.watch }
    const m = d.days.find((x) => x.date === day.date)
    if (m) Object.assign(m, { edited: true, kind: spans.length ? 'work' : 'rest' })
    draw()
    read().catch(sayError)
  }
  /** Spans typed as numbers. What runs past midnight goes into the next day. */
  async function setSpans(spans) {
    const id = crewId, day = d.day
    try {
      const got = await Nights.typed(id, day, spans)
      if (!got) return draw()
      if (id === crewId && d?.day.date === day.date) paint(got.spans, got.into)
      else Saver.put(id, day.date, got.spans, day.rev)
    } catch (e) { sayError(e); draw() }
  }
  /** What is painted is saved first, so that undo comes back to it. */
  async function reset(method, words) {
    const on = d.day.date, id = crewId
    if (!await Saver.save(id)) return
    const out = await run(() => call(method, { crew_id: id, dates: [on] }))
    if (out) sayUndo(t(words), out.batch)
  }

  // ---------- one time into many days ----------
  function openFill(kind) {
    const dates = [...picking].sort(), id = crewId
    const work = kind === 'work'
    let mode = work ? 'replace' : 'rest_all', spans = [[null, null]], seen = null, changed = [], busy = false, asked = 0, sent = null, timer
    // As high as its days from the start: the buttons below stay where they are when the preview comes.
    const list = h('div', { class: 'fill-days', style: `--days:${dates.length + 1}` }), rows = h('ul', { class: 'spans' }), hours = h('div', { class: 'fill-hours' })
    const ready = () => mode === 'rest_all' || (spans.length > 0 && spans.every(([a, b]) => a != null && b != null && a !== b))
    const args = () => ({ crew_id: id, dates, mode, spans: mode === 'rest_all' ? [] : toSpans(twoDays(spans.map(([a, b]) => [a, b < a ? b + CELLS : b]))) })
    const typed = () => mode !== 'rest_all' && [...rows.querySelectorAll('input')].some((x) => x.value.trim())
    const choose = (value, label) => h('label', { class: 'tick' }, h('input', { type: 'radio', name: 'fill-mode', id: `fill-${value}`, checked: mode === value, onchange: () => { mode = value; drawHours(); look() } }), label)
    function drawHours() {
      hours.hidden = mode === 'rest_all'
      hours.replaceChildren(rows, btn([svg('plus', 14), t('bar.add_span')], () => { spans.push([null, null]); drawHours(); look(); rows.lastChild.querySelector('input').focus() }, 'small quiet', { id: 'fill-add-span' }))
      rows.replaceChildren(...spans.map((s, i) => {
        const bad = h('span', { class: 'bad', role: 'alert' }), next = h('span', { class: 'hint num' })
        const tell = () => {
          bad.textContent = badTime(row) || (s[0] != null && s[0] === s[1] ? t('bar.same') : '')
          next.textContent = s[1] != null && s[1] < s[0] ? t('time.next_day', { time: clock(s[1]) }) : ''
        }
        // Counts while it is being typed, so that one press saves. What is no time is said when the field is left.
        const field = (k, label) => timeField(s[k], label, (v, el) => { s[k] = checkTime(el, !!k); if (s[k] != null) el.value = clock(s[k]); tell(); look() },
          { oninput: (e) => { const c = cellOf(e.target.value, !!k); s[k] = c === CELLS && !k ? null : c; if (s[k] != null) e.target.removeAttribute('aria-invalid'); tell(); look() } })
        const row = h('li', { class: 'span-row' }, field(0, t('bar.span_from')), h('span', { 'aria-hidden': 'true' }, '–'), field(1, t('bar.span_to')), next, spans.length > 1 && icoBtn('x', t('sheet.remove_row'), () => { spans.splice(i, 1); drawHours(); look(); hours.querySelector('input')?.focus() }), bad)
        tell()
        return row
      }))
    }
    /** Before and after for each day, counted by the server. Nothing is saved. */
    function look() {
      const want = ready() ? JSON.stringify(args()) : null
      if (want && want === sent) return
      sent = want
      clearTimeout(timer)
      const mine = ++asked
      seen = null
      foot()
      if (!want) return drawList()
      timer = setTimeout(async () => {
        try { const got = await call('days.fill', { ...args(), preview: true }); if (mine === asked) { seen = got; drawList() } } catch (e) { if (mine === asked) wrong(e) }
        if (mine === asked) foot()
      }, 150)
    }
    function wrong(e) {
      const end = d.assignment?.end
      list.replaceChildren(h('p', { class: 'bad', role: 'alert' }, String(e?.message).includes('error.spill_off') && end && dates.includes(end) ? t('fill.spill_off', { date: dayWeek(end) }) : errorText(e)))
    }
    function drawList() {
      const thin = (s) => s ? strip({ spans: s, watch: [], red: [], work: sum(s), rest: CELLS - sum(s) }, { scale: false }) : h('div', { class: 'strip' }, h('div', { class: 'strip-box' }))
      list.replaceChildren(...(changed.length ? [h('div', { class: 'banner warn', role: 'alert' }, t('fill.changed'))] : []),
        ...(seen?.days ?? dates.map((date) => ({ date }))).map((x) => h('div', { class: 'fill-day', 'data-day': x.date }, h('span', { class: 'num' }, dayWeek(x.date)), thin(x.before), h('span', { class: 'hint', 'aria-hidden': 'true' }, '→'), thin(x.after),
          h('span', { class: 'row' }, x.spill && h('span', { class: 'pill plain' }, t('fill.spill')), x.new_bad && h('span', { class: 'pill red' }, t('fill.new_bad', { n: 1 })), changed.includes(x.date) && h('span', { class: 'pill amber' }, t('fill.changed_mark'))))))
    }
    const save = () => doing(async () => {
      if (busy || !ready()) return
      clearTimeout(timer)
      asked++
      busy = true
      foot()
      try {
        // Pressed before the preview came: the days are read now.
        seen ??= await call('days.fill', { ...args(), preview: true })
        const out = await call('days.fill', { ...args(), stamp: seen.stamp })
        if (out.changed) { changed = out.changed; seen = out; drawList(); return }
        layer.drop()
        picking = null
        await reload()
        sayUndo([t('fill.saved', { n: out.n }), out.new_bad > 0 && t('fill.new_bad', { n: out.new_bad })].filter(Boolean).join(' '), out.batch)
      } catch (e) { wrong(e) } finally { busy = false; if (layers.includes(layer)) foot() }
    })
    // The button is changed and never replaced: leaving a field and pressing it are one press.
    const more = h('span', { class: 'pill red', id: 'fill-new-bad', role: 'status', hidden: true }), ok = btn(t('fill.save', { n: dates.length }), save, 'accent', { id: 'fill-save' })
    function foot() {
      more.hidden = !(seen?.new_bad > 0)
      if (!more.hidden) more.textContent = t('fill.new_bad', { n: seen.new_bad })
      if (ok.busy !== busy) ok.replaceChildren(...(busy ? [spin(), t('save.saving')] : [t('fill.save', { n: dates.length })]))
      ok.busy = busy
      ok.disabled = busy || !ready()
    }
    const layer = openModal({ id: 'fill', wide: true, title: () => t(work ? 'fill.title_work' : 'fill.title_rest', { n: dates.length }), leave: () => !typed() || Form.mayDrop(), gone: () => !crewOf(id), again: () => { sent = ok.busy = null; drawHours(); look() }, body: () => [
      h('div', { class: 'row', role: 'radiogroup', 'aria-label': t('log.mode') }, work ? [choose('replace', t('fill.replace')), choose('add', t('fill.add'))] : [choose('rest_all', t('fill.all_day')), choose('rest', t('fill.part'))]),
      hours, list], foot: () => [more, h('span', { class: 'gap' }), btn(t('common.cancel'), () => layer.close()), ok] })
    drawHours()
    drawList()
    foot()
    look()
    const first = work ? hours : layer.box
    first.querySelector('input').focus()
  }

  // ---------- all of it ----------
  function build() {
    const part = (tag, cls) => h(tag, { class: cls })
    parts = { head: part('div', 'sheet-head'), facts: part('section', 'panel facts'), cal: part('section', 'panel cal'), now: part('section', 'panel now-box'), note: part('div', 'note-row'), issues: part('div', 'issue-box'), why: part('div', 'why-box'), bar: part('section', 'panel bar-panel') }
    parts.day = h('div', { class: 'day-tab' }, h('div', { class: 'two' }, parts.cal, h('div', { class: 'side' }, parts.now, h('section', { class: 'panel day-box' }, parts.note, parts.issues, parts.why))), parts.bar)
    parts.pane = h('div', {})
    redraw('page', parts.head, parts.facts, parts.day, parts.pane)
  }
  /** One part drawn again, and gone when there is nothing to say. */
  function fill(part, kids) {
    const list = [kids].flat(Infinity).filter(Boolean)
    part.hidden = !list.length
    swap(part, list)
  }
  let later
  function drawBar() {
    clearTimeout(later)
    // A span that is being typed is nowhere but in its row.
    if (parts.bar.querySelector('.span-row.fresh')?.contains(document.activeElement)) { later = setTimeout(() => parts?.bar.isConnected && drawBar(), 300); return }
    keepStop(parts.bar, () => fill(parts.bar, barPanel()))
  }
  const nothing = (title, body, act, onclick, id) => h('section', { class: 'panel nothing' }, h('h2', {}, title), h('p', {}, body), h('div', { class: 'row' }, btn([svg('plus', 14), act], onclick, 'accent', { id })))
  function draw() {
    if (ROUTE.name !== 'sheet') return
    if (crewId == null) return redraw('page', nothing(t('sheet.no_crew'), t('sheet.no_crew_body'), t('now.add_crew'), () => go('crew', { add: true }), 'crew-add'))
    if (!d) return
    if (!parts?.head.isConnected) build()
    fill(parts.head, head())
    fill(parts.facts, facts())
    const day = sub === 'day' && !!d.assignment
    parts.day.hidden = !day
    parts.pane.hidden = day
    if (!d.assignment) { pane = null; return parts.pane.replaceChildren(nothing(t('sheet.no_assignment'), t('sheet.no_assignment_body'), t('sheet.add_assignment'), () => go('crew', { crew_id: crewId, assign: true }), 'assignment-add')) }
    if (!day) {
      if (pane?.id !== sub) { pane = { id: sub, el: sub === 'schedule' ? scheduleTab(crewId, { onopen: move }) : recentTab(crewId, { onopen: move }) }; parts.pane.replaceChildren(pane.el) }
      return
    }
    pane = null
    parts.pane.replaceChildren()
    if (!dragging) { fill(parts.cal, calendar()); mark() }
    fill(parts.now, nowBox())
    fill(parts.note, noteRow())
    fill(parts.issues, issueList(d.day, only, (i) => { only = i; draw() }))
    fill(parts.why, causeBox(crewId, d.day, { onsaved: () => reload() }))
    drawBar()
  }
  return { open, refresh, again, draw, leave, saved, at, args }
})()

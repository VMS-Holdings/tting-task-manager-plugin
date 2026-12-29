// The first screen: the clock, the subjects, the sums and the entries by day.
const DAY = 86400, SHOWN = 8
/** The parts of the clock. They stay while the rest is drawn again. */
const T = {}
let skew = 0

// ---------- the clock ----------
/** Keeps the server's clock. Both run on one computer, so a second or less apart is only the way here. */
function setClock(now) { const next = now * 1000 - Date.now(); if (Math.abs(next - skew) > 1500) skew = Math.abs(next) > 1500 ? next : 0 }
const nowSecs = () => Math.floor((Date.now() + skew) / 1000)
const elapsed = () => S?.running ? Math.max(0, nowSecs() - S.running.start) : 0
const overDay = () => !!S.running && (S.running.over_day || elapsed() > DAY)
const clockText = (secs) => [Math.floor(secs / 3600), ...[Math.floor(secs / 60) % 60, secs % 60].map((n) => String(n).padStart(2, '0'))].join(':')

function buildTimer() {
  T.shown = undefined
  T.clock = h('div', { id: 'clock', role: 'timer' }, clockText(0))
  T.pick = picker({ id: 'timer-subject', label: t('timer.subject'), cls: 'bare', onpick: (s) => S.running ? run('timer', () => call('timer.update', { id: S.running.id, subject_id: s.id })) : (U.pick = s) })
  T.since = btn([], openStart, 'quiet small', { id: 'since' })
  T.memo = setBox(h('input', { type: 'text', id: 'timer-memo', maxlength: 200, autocomplete: 'off', placeholder: t('timer.memo_hint'), 'aria-label': t('timer.memo'),
    oninput: () => { clearTimeout(T.wait); if (S?.running) T.wait = setTimeout(sendMemo, 600) }, onblur: () => sendMemo(),
    onkeydown: (e) => { if (e.key !== 'Enter' || composing(e)) return; S.running ? sendMemo() : begin(U.pick?.id ?? null) } }), '')
  T.go = h('button', { class: 'btn accent big', type: 'button', id: 'timer-go', onclick: single(() => S.running ? stop() : begin(U.pick?.id ?? null)) })
  T.discard = btn(t('timer.discard'), single(discard), 'quiet', { id: 'discard' })
  T.askText = h('span', { class: 'what' })
  T.ask = h('div', { class: 'note', id: 'ask', role: 'status' }, T.askText, h('div', { class: 'bar' },
    btn(t('timer.keep'), () => run('timer', () => call('timer.keep')), 'small', { id: 'keep-on' }), btn(t('timer.ended_at'), () => openEnd(), 'small', { id: 'ended-at' }), btn(t('timer.discard'), single(discard), 'small', { id: 'discard-long' })))
  T.chips = h('div', { id: 'chips' })
  T.box = h('div', { class: 'clockbox' }, T.clock,
    h('div', { class: 'now' }, h('div', { class: 'doing' }, T.pick.el, T.idle = h('span', { class: 'hint' }, t('timer.idle')), T.since), h('div', { class: 'memoline' }, T.memo, T.go, T.discard)))
  put('hero', T.ask, T.box, T.chips)
}

function drawHero() {
  const r = S.running
  setClass(T.box, 'on', !!r)
  T.box.setAttribute('style', tint(r?.color))
  if (!r && U.pick && !usable().some((s) => s.id === U.pick.id)) U.pick = null
  T.pick.set(r ? { id: r.subject_id, name: r.name, color: r.color } : usable().find((s) => s.id === U.pick?.id))
  T.idle.hidden = !!r
  T.since.hidden = T.discard.hidden = !r
  if (r) {
    const day = r.date === S.today ? '' : dayName(r.date) + ' '
    T.since.replaceChildren(t('timer.since', { time: day + r.from }), svg('pen', 13))
    T.since.setAttribute('aria-label', `${T.since.textContent}, ${t('timer.edit_start')}`)
    T.since.title = t('timer.edit_start')
  }
  T.go.replaceChildren(svg(r ? 'stop' : 'play', 16), t(r ? 'timer.stop' : 'timer.start'))
  drawMemo()
  drawChips()
  paintClock()
}
/** What is being written stays for what starts next. Written for something that is over by now, it goes there. */
function drawMemo() {
  const id = S.running?.id ?? null, memo = S.running?.memo ?? ''
  if (id === T.shown) return S.running ? fill(T.memo, memo) : null
  const before = T.shown
  T.shown = id
  const writing = T.memo === document.activeElement && clean(T.memo.value) !== clean(T.memo.was)
  if (writing && !before) return T.memo.was = memo
  clearTimeout(T.wait)
  if (writing) saveMemo(before, T.memo.value)
  setBox(T.memo, memo)
}
let sending = Promise.resolve()
/** Sends what was written in the memo box while the clock runs. */
function sendMemo() {
  clearTimeout(T.wait)
  if (!S?.running || clean(T.memo.value) === clean(T.memo.was)) return sending
  return saveMemo(S.running.id, T.memo.was = T.memo.value)
}
function saveMemo(id, memo) {
  // An answer already on its way still has the memo from before.
  ++turn
  return sending = sending.then(() => call('timer.update', { id, memo })).catch(sayError).then(load)
}

function drawChips() {
  const all = usable(), shown = U.allSubjects ? all : all.slice(0, SHOWN)
  const r = S.running
  if (r && !U.allSubjects && all.some((s) => s.id === r.subject_id) && !shown.some((s) => s.id === r.subject_id)) shown[SHOWN - 1] = all.find((s) => s.id === r.subject_id)
  T.chips.replaceChildren(
    ...shown.map((s) => {
      const on = r?.subject_id === s.id
      return h('button', { class: 'chip', type: 'button', 'data-subject': s.id, 'aria-pressed': String(on), 'aria-label': t(on ? 'timer.running_subject' : 'timer.start_subject', { name: s.name }), onclick: single(() => { if (S.running?.subject_id !== s.id) begin(s.id) }) },
        dot(s.color), h('span', { class: 'what' }, s.name), svg(on ? 'clock' : 'play', on ? 15 : 13))
    }),
    ...(all.length > SHOWN ? [btn(t(U.allSubjects ? 'common.less' : 'common.more'), () => { U.allSubjects = !U.allSubjects; keepFocus(drawChips) }, 'quiet', { id: 'more-subjects', 'aria-expanded': String(!!U.allSubjects) })] : []),
    btn([svg('plus', 14), t('timer.add_subject')], () => openSubjects(true), 'quiet', { id: 'add-subject' }))
}

/** The clock and the sums, once a second. */
function paintClock() {
  if (!S || !T.clock) return
  const secs = elapsed(), r = S.running
  T.clock.textContent = clockText(secs)
  T.ask.hidden = !r || (nowSecs() < r.ask_at && !overDay())
  if (!T.ask.hidden) T.askText.textContent = t('timer.long', { time: dur(secs) })
  T.paintSums?.(secs)
}
function tick() {
  paintClock()
  setTimeout(tick, 1005 - (Date.now() + skew) % 1000)
}

// ---------- starting and stopping ----------
/** Starts a subject. A memo belongs to what it was written for, so another subject begins without one. */
const begin = (subject_id, memo = S.running ? '' : clean(T.memo.value), after) => startBy('timer.start', { subject_id, memo }, after)
const goOn = (id) => startBy('timer.continue', { id })
function startBy(method, args, after) {
  return run('timer', async () => {
    await sendMemo()
    const again = () => startBy(method, args, after)
    if (overDay()) return openEnd(again)
    let r
    try { r = await call(method, args) } catch (e) {
      if (/error\.need_end/.test(e?.message)) return openEnd(again)
      throw e
    }
    after?.()
    if (r.same) return
    T.memo.was = T.memo.value
    const name = nameOf(r.entry)
    say(r.stopped ? t('timer.switched', { before: nameOf(r.stopped), time: dur(r.stopped.secs), name }) : t('timer.started', { name }))
  })
}
// Sending the memo reads the screen again: what the person saw when they pressed is what ends.
function stop() {
  const id = S.running?.id ?? 0
  return run('timer', async () => {
    await sendMemo()
    if (overDay()) return openEnd()
    let r
    try { r = await call('timer.stop', { id }) } catch (e) {
      if (/error\.need_end/.test(e?.message)) return openEnd()
      throw e
    }
    sayStopped(r.entry)
  })
}
const sayStopped = (e) => say(t('timer.stopped', { name: nameOf(e), time: dur(e.secs) }))
function discard() {
  const id = S.running?.id ?? 0
  return run('timer', async () => {
    await sendMemo()
    const { removed } = await call('timer.discard', { id })
    say(t('timer.discarded'), undoable(() => run('timer', () => call('entries.restore', { removed })), 'discard'))
  })
}

// ---------- the sums ----------
function drawSums() {
  T.paintSums = null
  if (S.empty) return put('sums')
  const r = S.running, parts = S.sums.week_by.map((w) => ({ ...w }))
  const live = r?.in_week ? parts.find((w) => w.subject_id === r.subject_id) ?? parts[parts.push({ subject_id: r.subject_id, secs: 0 }) - 1] : null
  const today = h('strong'), week = h('strong')
  for (const p of parts) {
    const s = S.subjects.find((x) => x.id === p.subject_id)
    p.time = h('b')
    p.seg = h('i', { style: tint(s?.color) })
    p.key = h('li', {}, dot(s?.color), h('span', { class: 'what' }, nameOf(s)), p.time)
  }
  put('sums', h('div', { class: 'sum' }, h('span', { class: 'name' }, t('sum.today')), today), h('div', { class: 'sum' }, h('span', { class: 'name' }, t('sum.week')), week),
    h('div', { class: 'share' }, h('div', { class: 'stackbar', 'aria-hidden': 'true' }, parts.map((p) => p.seg)), h('ul', { class: 'keys' }, parts.map((p) => p.key))))
  T.paintSums = (secs) => {
    today.textContent = dur(S.sums.today + (r?.in_today ? secs : 0))
    week.textContent = dur(S.sums.week + (r?.in_week ? secs : 0))
    for (const p of parts) {
      const n = p.secs + (p === live ? secs : 0)
      p.time.textContent = dur(n)
      p.seg.style.flexGrow = n
    }
  }
  T.paintSums(elapsed())
}

// ---------- the entries ----------
const sampleBtn = (cls) => btn(t('first.sample'), single(() => run('sample', async () => { await call('sample.add'); say(t('sample.added')) })), cls, { id: 'load-sample' })
function drawList() {
  if (S.empty) return put('list', h('div', { class: 'first' }, h('h1', {}, t('first.title')), h('p', { class: 'lead' }, t('first.body')),
    h('div', { class: 'bar' }, sampleBtn('accent'), btn(t('list.write'), () => openWrite(), '', { id: 'write' }), btn(t('list.add'), () => openEntry(), '', { id: 'add-entry' })), h('p', { class: 'hint' }, t('first.sample_hint'))))
  put('list', h('header', { class: 'listhead' }, h('h2', {}, t('list.title')),
    S.sample.hint && h('button', { class: 'hintpill', type: 'button', id: 'hint-write', onclick: () => openWrite() }, h('span', { class: 'what' }, t('write.hint')), svg('right', 14)),
    h('div', { class: 'bar' }, btn([svg('plus', 14), t('list.add')], () => openEntry(), 'small', { id: 'add-entry' }), btn([svg('text', 14), t('list.write')], () => openWrite(), 'small', { id: 'write' }))),
    S.days.length ? S.days.map(dayBox) : h('p', { class: 'empty' }, t('list.none')),
    S.more && btn(t('common.more'), () => { U.days += 14; load() }, '', { id: 'more-days' }))
}
const dayBox = (d) => h('section', { class: 'day' },
  h('header', {}, h('h3', {}, dayName(d.date)), d.overlap > 0 && h('span', { class: 'warn' }, t('list.overlap', { time: dur(d.overlap) })), h('b', { class: 'num' }, dur(d.secs))),
  d.groups.map((g) => {
    if (g.entries.length === 1) return line(g.entries[0])
    const key = [d.date, g.subject_id, g.memo].join('|'), open = U.open.has(key)
    return [h('div', { class: 'entry' },
      h('button', { class: 'main', type: 'button', 'data-k': key, 'aria-expanded': String(open), onclick: () => { open ? U.open.delete(key) : U.open.add(key); keepFocus(drawList) } },
        dot(g.color), h('span', { class: 'what' }, h('b', {}, nameOf(g)), g.memo && h('span', { class: 'memo' }, g.memo)), h('span', { class: 'when' }, h('span', { class: 'count' }, t('list.group', { n: g.entries.length }), svg(open ? 'down' : 'right', 13))), h('span', { class: 'long' }, dur(g.secs))),
      againBtn(g.entries[0]), h('span', { class: 'icon' })),
    open && h('div', { class: 'inner' }, g.entries.map((e) => line(e)))]
  }))
const againBtn = (e) => icoBtn('play', t('list.continue_label', { name: nameOf(e) }), single(() => goOn(e.id)), { 'data-k': `go-${e.id}` })
/** One entry. Pressing it opens it. `day` shows its date where the days have no headings. */
const line = (e, day = false) => h('div', { class: 'entry' },
  h('button', { class: 'main', type: 'button', 'data-k': `entry-${e.id}`, title: t('list.edit_label', { name: nameOf(e), time: dur(e.secs) }), onclick: () => openEntry(e) },
    dot(e.color), h('span', { class: 'what' }, h('b', {}, nameOf(e)), e.memo && h('span', { class: 'memo' }, e.memo)),
    h('span', { class: 'when' }, day && h('span', {}, shortDay(e.date)), h('span', {}, hours(e)), e.next_day && h('span', { class: 'small' }, t('common.next_day'))), h('span', { class: 'long' }, dur(e.secs))),
  againBtn(e), icoBtn('trash', t('list.delete_label', { name: nameOf(e), time: dur(e.secs) }), single(() => removeEntry(e.id)), { 'data-k': `del-${e.id}` }))
function removeEntry(id) {
  return run(`del-${id}`, async () => {
    const { removed } = await call('entries.delete', { ids: [id] })
    say(t('list.deleted'), undoable(() => run('undo', () => call('entries.restore', { removed }))))
  })
}

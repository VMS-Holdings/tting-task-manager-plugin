// Learning a course: the contents on the left, one unit on the right, and the end of the course.
// `U` here: menu, toc (narrow screens), checked, card, way, redo, draft, file, older, sub, all, grade, self, going, look, answer, words.
const here = () => ({ course: R.course, unit: R.unit })
const unitOf = (d) => d.course.units.find((u) => u.key === R.unit) ?? d.course.units[0]
const working = new Set()
/** Work that a second press must not start again. Only the same `name` waits: other buttons go on. */
const once = (name, work) => async () => {
  if (working.has(name)) return
  working.add(name)
  try { await work() } catch (e) { sayError(e) } finally { working.delete(name) }
}

// ---------- the frame ----------
/** The units as they were drawn last, so that only a new check pops. */
let before = { course: null }
function freshly(c) {
  const now = { course: c.key }
  const pops = new Set()
  for (const u of c.units) {
    now[u.key] = u.status
    if (before.course === c.key && u.status === 'done' && before[u.key] !== 'done') pops.add(u.key)
  }
  before = now
  return pops
}
const tocShut = () => (narrow() ? !U.toc : !!S.ui.toc_shut)
function flipToc() {
  if (narrow()) U.toc = !U.toc
  else remember('toc_shut', !S.ui.toc_shut)
  draw()
}
matchMedia('(max-width: 860px)').addEventListener('change', () => { if (D && ['learn', 'finish'].includes(R.page)) draw() })
const tocBtn = (id) => icoBtn('panel', t(tocShut() ? 'learn.toc_open' : 'learn.toc_shut'), flipToc, { id, 'aria-expanded': String(!tocShut()) })
const sideHead = (c) => h('div', { class: 'who' }, link(t('act.back'), () => go({ page: c.enrolled ? 'mine' : 'courses' }), { class: 'small', id: 'back' }), h('h2', {}, c.title), h('div', { class: 'gauge' }, meter(c.progress), h('span', { class: 'num' }, pct(c.progress))))

function side(c, cur) {
  const pops = freshly(c)
  const row = (u) => {
    const name = u.title + (u.status === 'none' ? '' : `, ${t(`status.${u.status}`)}`)
    return h('button', { type: 'button', class: 'unit', id: `unit-${u.key}`, disabled: !u.open, 'aria-current': u.key === cur ? 'true' : null, 'aria-label': name, title: u.open ? u.title : t('learn.locked_unit'), onclick: () => (u.key === cur && narrow() ? flipToc() : openUnit(c, u.key)) },
      unitMark(u, 20, pops.has(u.key)), h('span', { class: 'name' }, u.title), !u.open && svg('lock', 14))
  }
  return h('aside', { class: 'side' }, h('div', { class: 'cap' }, tocBtn('toc')), sideHead(c), h('nav', { class: 'toc', 'data-scroll': 'toc', 'aria-label': t('learn.toc') },
    c.made ? madeSide(c, cur) : c.groups.map((g) => [h('h3', {}, g.title), c.units.filter((u) => u.group === g.key).map(row)]),
    ['done', 'failed'].includes(c.status) && h('button', { type: 'button', class: 'unit', id: 'unit-finish', 'aria-label': t('learn.finish'), title: t('learn.finish'), 'aria-current': cur === 'finish' ? 'true' : null, onclick: () => go({ page: 'finish', course: c.key }) }, svg('flag', 20), h('span', { class: 'name' }, t('learn.finish')))))
}
const frame = (c, cur, ...stage) => h('div', { class: 'learn' + (tocShut() ? ' shut' : '') }, side(c, cur), h('main', { class: 'stage' }, stage))

/** What comes after this unit, or null when it cannot be opened yet or nothing is left. */
function onward(c) {
  const i = c.units.findIndex((u) => u.key === R.unit)
  const next = c.units[i + 1]
  if (next) return next.open ? () => openUnit(c, next.key) : null
  if (['done', 'failed'].includes(c.status)) return () => go({ page: 'finish', course: c.key })
  const left = c.units.find((u) => u.key !== R.unit && u.need && u.open && u.status !== 'done')
  return left ? () => openUnit(c, left.key) : null
}
const finishUnit = once('done', async () => {
  const r = await call('unit.done', here())
  if (r.finished) return go({ page: 'finish', course: R.course })
  if (r.next) return openUnit(D.course, r.next)
  await load()
  await onward(D.course)?.()
})

const tested = (d) => d.kind === 'test' && d.run && U.going
function navBar(d) {
  const c = d.course, u = unitOf(d), i = c.units.indexOf(u)
  const last = i === c.units.length - 1
  const done = u.status === 'done'
  const lock = done ? null : d.kind === 'task' ? 'learn.lock_task' : d.kind === 'test' ? 'learn.lock_test' : d.check && !checked(d)?.ok ? 'learn.lock_check' : null
  const to = onward(c)
  const step = done || lock ? to : finishUnit
  const why = lock && h('span', { class: 'why', title: t(lock) }, svg('lock', 16), h('span', {}, d.check && link(t('learn.has_check'), () => byId('check').scrollIntoView({ block: 'center', behavior: 'smooth' }), { id: 'has-check' }), h('span', {}, t(lock))))
  const helped = !tested(d) && d.kind !== 'quiz' && d.helper && btn(h('span', {}, t('learn.helper')), () => d.helper.ok && flipHelper(), 'plain', { id: 'helper-open', icon: 'spark', 'aria-label': t('learn.helper'), 'aria-pressed': String(helperOpen), 'aria-disabled': d.helper.ok ? null : 'true', 'data-tip': d.helper.ok ? null : t('helper.short_unit') })
  // A made course goes on from inside its chapters.
  if (c.made) return (narrow() || helped) && h('div', { class: 'nav' }, narrow() && tocBtn('toc-open'), h('span', { class: 'gap' }), helped)
  return h('div', { class: 'nav' }, narrow() && tocBtn('toc-open'),
    i > 0 && btn(t('learn.prev'), () => openUnit(c, c.units[i - 1].key), 'line', { id: 'prev', icon: 'left' }),
    h('span', { class: 'gap' }), helped, why,
    lock ? !c.seq && to && btn(t('learn.skip'), to, 'line', { id: 'skip', after: 'right' })
      : step && btn(t(last ? 'learn.last' : 'learn.next'), step, 'main', { id: 'next', after: 'right', 'data-tip': last ? null : t(done ? 'learn.next_only' : 'learn.next_done') }))
}

let tipShut = false
const tipShown = (d) => !tipShut && !S.ui.tip && !d.course?.made
function seeTip() { tipShut = true; remember('tip', true) }
/** On a task it lies under the page, so that it never covers the buttons there. */
const tipBox = (d) => tipShown(d) && h('aside', { class: 'tipbox' + (d.kind === 'task' ? ' under-page' : ''), 'aria-label': t('learn.tip') },
  h('header', {}, h('b', {}, t('learn.tip')), icoBtn('x', t('act.close'), () => { seeTip(); draw() }, { small: true, id: 'tip-close' })),
  drawn('<svg class="tippic" viewBox="0 0 220 56"><path d="M14 56V18a10 10 0 0 1 10-10h172a10 10 0 0 1 10 10v38" fill="var(--well)" stroke="var(--input)" stroke-width="2"/><rect x="26" y="19" width="26" height="22" rx="5" fill="var(--panel)" stroke="var(--main)" stroke-width="2"/><path d="m42 25-5 5 5 5" fill="none" stroke="var(--main)" stroke-width="2.500" stroke-linecap="round" stroke-linejoin="round"/><rect x="168" y="19" width="26" height="22" rx="5" fill="var(--main)"/><path d="m178 25 5 5-5 5" fill="none" stroke="var(--on-main)" stroke-width="2.500" stroke-linecap="round" stroke-linejoin="round"/></svg>'),
  h('p', {}, t('learn.tip_body')))

const VIEWS = { read: (d) => readView(d), steps: (d) => stepsView(d), task: (d) => taskView(d), test: (d) => testView(d) }
/** What the unit shows. The parts of a made course bring their own column. */
function unitBody(d) {
  if (d.kind === 'chapter') return chapterView(d)
  if (d.kind === 'quiz') return quizView(d)
  return h('div', { class: 'in' }, d.course.made || unitOf(d).open ? VIEWS[d.kind](d) : nothing(t('learn.locked_unit'), null, []))
}
PAGES.learn = {
  async load(route) {
    const args = { course: route.course, unit: route.unit }
    try {
      if (!route.opened) {
        await call('open', args).catch((e) => { if (!String(e.message).includes('error.locked')) throw e })
        route.opened = true
      }
      const [unit, helper] = await Promise.all([call('unit', args), call('helper', args).catch(() => null)])
      return { ...unit, helper, skew: unit.now - Date.now() }
    } catch (e) {
      if (String(e.message).includes('error.gone')) return { gone: true }
      throw e
    }
  },
  draw(d) {
    if (d.gone) return nothing(t('learn.gone'), null, [btn(t('act.go_list'), () => go({ page: 'courses' }), 'main', { id: 'go-list' })])
    const body = h('div', { class: 'body', 'data-scroll': 'body', tabindex: '-1' }, unitBody(d))
    const withHelper = helperOpen && d.helper?.ok && !tested(d)
    return frame(d.course, R.unit, navBar(d), withHelper ? h('div', { class: 'with-helper', style: `--helper:${helperWidth()}px` }, body, helperPane(d.helper)) : body, tipBox(d))
  },
  after(d, fresh) {
    if (d.gone) return
    drawDrawer()
    for (const id of ['answer', 'helper-input']) if (byId(id)) grow(id)
    foldAnswer()
    if (fresh && !closeOver) document.querySelector('.body').focus({ preventScroll: true })
    if (fresh && R.paste && d.task) setWay('text')
    if (fresh && R.sent) showSent()
    showTime()
    followHelper()
  },
  async leave() {
    if (D?.course && tipShown(D)) seeTip()
    const box = U.draft
    if (!box) return
    await saveDraft(box)
    if (box.text !== box.saved) kept.set(box.key, box)
  },
  key(e) {
    if (D?.kind !== 'steps' || e.target.closest('.toc, .helper')) return
    if (e.key === 'ArrowRight') toCard(U.card + 1)
    if (e.key === 'ArrowLeft') toCard(U.card - 1)
  },
}

// ---------- reading ----------
/** The answer to the question that was told right or wrong: just now, or on an earlier visit. */
const checked = (d) => (U.checked !== undefined ? U.checked : typeof d.check?.ok === 'boolean' ? { option: d.check.picked, ok: d.check.ok, why: d.check.why } : null)
const sampleBox = (good, text) => h('div', { class: `sample ${good ? 'good' : 'bad'}` }, h('b', {}, svg(good ? 'check' : 'x', 14), t(good ? 'read.good' : 'read.bad')), text)
const readView = (d) => h('div', { class: 'read' }, h('h1', {}, unitOf(d).title), d.paras.map((p) => h('p', {}, p)), sampleBox(true, d.good), sampleBox(false, d.bad), d.check && checkBox(d))
function checkBox(d) {
  const seen = checked(d)
  const send = once('check', async () => {
    const mine = U, option = U.pick
    const r = await call('check', { ...here(), option })
    mine.checked = { option, ...r }
    await load()
  })
  const pick = (id) => { U.pick = id; U.checked = null; draw() }
  const now = seen?.option ?? U.pick
  return h('section', { class: 'box q', id: 'check' }, h('header', {}, svg('one'), h('span', {}, h('span', { class: 'small dim over' }, t('read.check')), d.check.ask)),
    h('div', { role: 'radiogroup', 'aria-label': d.check.ask }, d.check.options.map((o) => h('label', { class: 'opt' + (seen && o.id === seen.option ? (seen.ok ? ' right' : ' wrong') : '') }, h('input', { type: 'radio', name: 'check', class: 'dot', id: `check-${o.id}`, checked: o.id === now, disabled: seen?.ok, onchange: () => pick(o.id) }), o.text))),
    seen ? h('div', { class: `told ${seen.ok ? 'good' : 'bad'}`, role: 'status' }, svg(seen.ok ? 'check' : 'x', 16), h('span', {}, h('b', {}, t(seen.ok ? 'read.right' : 'read.wrong')), seen.why && h('span', {}, seen.why)), !seen.ok && btn(t('read.pick_again'), () => { pick(null); byId('check-1').focus() }, 'plain s', { id: 'check-again' }))
      : h('div', { class: 'center' }, btn(t('act.send'), send, 'main', { id: 'check-send', disabled: !U.pick })))
}

// ---------- step by step ----------
function toCard(n) {
  if (n < 0 || n > D.steps.length + 1) return
  U.card = n
  draw()
}
function stepsView(d) {
  const n = (U.card ??= 0), end = d.steps.length + 1
  const s = d.steps[n - 1]
  const card = n === 0 ? [h('h2', {}, t('steps.intro')), h('p', {}, d.intro), h('div', { class: 'center' }, btn(t('steps.start'), () => toCard(1), 'main', { id: 'step-start', after: 'right' }))]
    : n === end ? [h('span', { class: 'mark good big' }, svg('check', 22)), h('h2', {}, t('steps.outro')), h('p', {}, d.outro), h('div', { class: 'center' }, btn(t('steps.restart'), () => toCard(0), 'line', { id: 'step-restart', icon: 'again' }))]
      : [h('span', { class: 'chip main' }, t('steps.n', { n })), h('h2', {}, s.do), h('p', {}, h('b', {}, t('steps.why')), ' ', s.why), h('div', { class: 'prompt' }, h('header', {}, h('h3', {}, t('steps.example')), copyBtn(s.prompt)), h('p', {}, holes(s.prompt)))]
  return h('div', { class: 'steps' }, h('h1', {}, unitOf(d).title),
    h('div', { class: 'deck' }, icoBtn('left', t('steps.prev'), () => toCard(n - 1), { id: 'card-prev', class: 'turn', disabled: n === 0 }),
      h('section', { class: `box card ${s ? '' : 'edge'}`, 'aria-live': 'polite' }, card), icoBtn('right', t('steps.next'), () => toCard(n + 1), { id: 'card-next', class: 'turn', disabled: n === end })),
    h('div', { class: 'numbers' }, d.steps.map((_, i) => h('button', { type: 'button', id: `step-${i + 1}`, 'aria-label': t('steps.n', { n: i + 1 }), 'aria-current': i + 1 === n ? 'step' : null, onclick: () => toCard(i + 1) }, String(i + 1))),
      h('button', { type: 'button', id: 'step-end', 'aria-label': t('steps.outro'), title: t('steps.outro'), 'aria-current': n === end ? 'step' : null, onclick: () => toCard(end) }, svg('check', 16))))
}

// ---------- a task: the words being written ----------
/** Answers that could not be saved when the person left, by course and unit. */
const kept = new Map()
/** `text` is on the screen, `saved` is what the plugin has, `rev` the number it was saved under. */
function draftOf(d) {
  const key = `${R.course}/${R.unit}`
  const box = (U.draft ??= kept.get(key) ?? { key, args: here(), text: d.draft.text, saved: d.draft.text, rev: d.draft.rev })
  kept.delete(key)
  if (!box.saving && d.draft.rev > box.rev && d.draft.text !== box.saved && d.draft.text) {
    if (box.text === box.saved) Object.assign(box, { text: d.draft.text, saved: d.draft.text, rev: d.draft.rev })
    else box.clash = { ...d.draft }
  }
  return box
}
async function saveDraft(box, force = false) {
  clearTimeout(box.timer)
  if (box.saving) await box.saving
  if (!force && (box.text === box.saved || box.clash)) return
  const text = box.text
  box.saving = call('draft.save', { ...box.args, text, rev: box.rev, force }).then((r) => {
    // An emptied draft was sent somewhere else: nothing of anyone is lost by writing over it.
    if (r.clash && r.text) box.clash = { text: r.text, rev: r.rev }
    else if (r.clash) Object.assign(box, { rev: r.rev, again: true })
    else Object.assign(box, { saved: text, rev: r.rev, clash: null })
  }, sayError).finally(() => { box.saving = null })
  showSaved(box)
  await box.saving
  if (box.again) { box.again = false; return saveDraft(box, true) }
  if (U.draft === box && box.clash) draw()
  showSaved(box)
}
function showSaved(box) {
  if (U.draft !== box || !byId('answer-saved')) return
  put('answer-saved', box.saving ? t('task.saving') : box.saved && box.text === box.saved ? [svg('check', 14), t('task.saved')] : null)
}
const flushDraft = () => { if (U.draft) saveDraft(U.draft) }
document.addEventListener('visibilitychange', flushDraft)
addEventListener('pagehide', flushDraft)
addEventListener('blur', flushDraft)

function setWay(way) {
  U.way = way
  U.newest = D.subs[0]?.id
  U.file = null
  draw()
  byId('answering')?.scrollIntoView({ block: 'nearest' })
  byId(way === 'text' ? 'answer' : way === 'file' ? 'file-pick' : 'answer-send')?.focus({ preventScroll: true })
}
const closeWay = () => { flushDraft(); U.way = U.redo = null; U.file = null; draw() }
/** At once, not sliding: a drawing in the middle of the slide would stop it half way. */
const showSent = () => byId('mine-box')?.scrollIntoView({ block: 'start' })
/** Sends the answer, then shows what became of it. */
const send = (kind, what) => once('send', async () => {
  const mine = U, box = U.draft
  clearTimeout(box?.timer)
  await box?.saving
  await call('task.send', { ...here(), kind, ...what() })
  Object.assign(mine, { way: null, redo: null, file: null, draft: null, sub: null, older: [] })
  await load()
  say(t('task.sent'))
  showSent()
})

// ---------- a task: the time ----------
const LAST_MINUTES = 5 * 60000
const nowOf = (d) => Date.now() + d.skew
const timeLeft = (d) => Math.max(0, Math.min(d.time.end_at - nowOf(d), d.time.limit ? d.time.limit * 60000 : Infinity))
const dueAt = (time) => (time.due ? new Date(`${time.due}T${time.due_time || '23:59'}:${time.due_time ? '00' : '59'}`).getTime() : null)
const dueText = (time) => (time.due_time ? when(dueAt(time)) : day(dueAt(time)))
const pastDue = (d) => d.time.due && nowOf(d) > dueAt(d.time)
const running = (d) => d.kind === 'task' && d.task && d.time.started_at && d.time.end_at && !d.time.over
function showTime() {
  const e = byId('time-left')
  if (!e || !running(D)) return
  const left = timeLeft(D)
  e.lastChild.textContent = t('time.left', { t: clock(Math.ceil(left / 1000)) })
  e.className = `chip num ${left < LAST_MINUTES ? 'bad' : 'main'}`
}
/** At the end of the time the words on the screen are saved first, then the plugin hands them in. */
async function endTime() {
  if (R?.page !== 'learn' || !D?.time || !running(D)) return
  showTime()
  const left = timeLeft(D)
  if (left < 2500) flushDraft()
  if (left > 0 || U.ended === D.time.end_at) return
  U.ended = D.time.end_at
  if (U.draft) await saveDraft(U.draft)
  await call('rev').catch(console.error)
  U.way = U.redo = U.draft = null
  await load()
}
setInterval(endTime, 1000)

/** The window for the time: a limit, a due date, and when the unit ends. */
function openTime() {
  const time = D.time
  const v = { limit: time.limit ? String(time.limit) : '', due: time.due ?? '', due_time: time.due_time ?? '', ends: time.ends }
  const bad = () => ({ limit: v.limit.trim() && !(/^\d{1,3}$/.test(v.limit.trim()) && +v.limit >= 1 && +v.limit <= 600), due: v.due && dueAt(v) < nowOf(D) })
  const check = () => {
    const b = bad()
    byId('limit-bad').textContent = t(b.limit ? 'time.bad_limit' : 'time.limit_hint')
    byId('limit-bad').className = b.limit ? 'small wrong' : 'small dim'
    byId('due-bad').textContent = b.due ? t('time.bad_due') : ''
    byId('time-save').disabled = !!(b.limit || b.due)
    byId('due-time').disabled = !v.due
  }
  const input = (key) => ({ class: 'field', value: v[key], oninput: (e) => { v[key] = e.target.value; check() } })
  const ends = h('div')
  const drawEnds = () => ends.replaceChildren(seg(v.ends, [['graded', t('time.ends_graded')], ['sent', t('time.ends_sent')]], (to) => { v.ends = to; drawEnds(); byId(`ends-${to}`).focus() }, t('time.ends'), 'ends'))
  const save = once('time', async () => {
    if (!await act('task.time', { ...here(), limit: v.limit.trim() ? +v.limit : null, due: v.due || null, due_time: v.due && v.due_time ? v.due_time : null, ends: v.ends })) return
    U.ended = null
    over()
  })
  drawEnds()
  over(h('form', { class: 'window when', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'time-title', onsubmit: (e) => { e.preventDefault(); if (!byId('time-save').disabled) save() } },
    h('header', {}, h('h2', { id: 'time-title' }, t('time.set'))), h('div', { class: 'mid' }, h('label', {}, h('b', {}, t('time.limit')), h('input', { ...input('limit'), id: 'limit', inputmode: 'numeric', autocomplete: 'off', autofocus: true, 'aria-describedby': 'limit-bad' })), h('p', { id: 'limit-bad' }),
    h('div', { class: 'two' }, h('label', {}, h('b', {}, t('time.due')), h('input', { ...input('due'), type: 'date', id: 'due', 'aria-describedby': 'due-bad' })), h('label', {}, h('b', {}, t('time.due_time')), h('input', { ...input('due_time'), type: 'time', id: 'due-time' }))), h('p', { id: 'due-bad', class: 'small wrong', role: 'status' }),
    h('div', { class: 'ends' }, h('b', {}, t('time.ends')), ends)),
    h('div', { class: 'foot' }, h('button', { class: 'btn main', type: 'submit', id: 'time-save' }, t('act.save')), btn(t('act.cancel'), () => over(), 'plain', { id: 'time-cancel' }))))
  check()
}

// ---------- a task ----------
const part = (title, ...what) => h('section', {}, h('h3', {}, title), what)
const graded = (s) => s.state === 'done'
const reading = (s) => s.busy && !graded(s)
const readingLine = (s) => [dots(), h('b', {}, t('task.grading')), s.slow && h('span', { class: 'small dim' }, t('play.slow'))]
function taskView(d) {
  if (!d.task) return makingTask(d)
  const task = d.task, time = d.time
  const waits = time.limit && !time.started_at && unitOf(d).status !== 'done'
  const tryIt = (fresh) => once('try', async () => { const { id } = await call('try.start', { ...here(), fresh }); await go({ page: 'session', id }) })
  const lastTry = d.tries.find((x) => x.state === 'done')
  return [
    h('div', { class: 'titlebar' }, h('h1', {}, task.title), h('div', { class: 'times' },
      time.due && chip(t('time.due_chip', { at: dueText(time) }), pastDue(d) ? 'bad' : '', 'flag'), running(d) && h('span', { class: 'chip num main', id: 'time-left', role: 'timer' }, svg('clock', 13), ''), btn(t('time.set'), openTime, 'plain s', { id: 'time-set', icon: 'clock' }))),
    h('div', { class: 'task' },
      part(t('task.scene'), h('p', {}, task.scene)), part(t('task.todo'), h('p', {}, task.todo)),
      h('section', { class: 'prompt' }, h('header', {}, h('h3', {}, t('task.prompt')), copyBtn(task.prompt.join('\n\n'))), promptText(task.prompt),
        !waits && h('div', { class: 'bar wrap' }, btn(t(d.open_try ? 'task.resume' : 'task.try'), tryIt(false), 'main', { id: 'try', icon: 'chat' }), d.open_try && btn(t('task.fresh'), tryIt(true), 'plain', { id: 'try-fresh' }), !d.open_try && lastTry && link(t('task.see_try'), () => go({ page: 'session', id: lastTry.id }), { id: 'see-try' }),
          h('span', { class: 'small dim' }, task.first === 'ai' ? t('task.ai_first', { who: task.ai }) : t('task.me_first')))),
      part(t('task.goals'), h('ul', { class: 'goals' }, task.goals.map((g) => h('li', {}, svg('target', 16), h('span', {}, g))))),
      part(t('task.how'), h('p', {}, task.how)),
      h('div', { id: 'answering' }, answerPart(d, waits)),
      !U.way && !U.redo && d.subs.length > 0 && subBox(d)),
  ]
}
/** A long prompt is folded, so that the button to try it stays in sight. */
function promptText(parts) {
  const lines = parts.map((p) => h('p', {}, holes(p)))
  if (parts.join('\n').split('\n').reduce((n, l) => n + Math.ceil((l.length + 1) / 70), 0) <= 10) return lines
  return [h('div', { class: U.wholePrompt ? null : 'folded' }, lines), link(t(U.wholePrompt ? 'task.show_less' : 'task.show_all'), () => { U.wholePrompt = !U.wholePrompt; draw() }, { id: 'prompt-all', 'aria-expanded': String(!!U.wholePrompt) })]
}
const makingTask = (d) => [h('h1', {}, unitOf(d).title), d.state === 'failed'
  ? strip(t('ai.down'), t('made.failed'), [btn(t('made.remake'), () => act('made.retry', { course: R.course, what: 'task' }), 'main s', { id: 'remake' })])
  : h('div', { class: 'task', role: 'status' }, h('p', { class: 'bar dim' }, dots(), t('made.making')), h('div', { class: 'lines' }, bones(100, 92, 70)), bone('height:150px;border-radius:10px'), h('div', { class: 'lines' }, bones(40, 46, 38)))]
const bones = (...widths) => widths.map((w) => bone(`width:${w}%;height:12px`))

/** Where the answer is given: what stands in the way, the three ways, or the one that was chosen. */
function answerPart(d, waits) {
  const sub = d.subs[0]
  const show = U.way || U.redo || !sub
  if (pastDue(d)) return (show || !sub.pass) && strip(t('time.past_due'), '')
  if (d.time.over && (show || !sub.pass)) return strip(t(sub?.auto ? 'task.auto' : 'time.over'), sub?.auto || sub && sub.at >= d.time.started_at ? '' : t('time.over_body'), [btn(t('time.restart'), () => act('task.start', here()), 'main s', { id: 'task-restart' })], 'warn', 'clock')
  if (!show) return null
  if (waits) return h('div', { class: 'box gate' }, svg('clock', 26), h('p', {}, t('time.start_sub', { n: d.time.limit })), btn(t('time.start'), () => act('task.start', here()), 'main', { id: 'task-start' }))
  if (U.way) return h('section', { class: 'box answer' }, U.newest !== sub?.id && strip(t('task.already'), '', [], '', 'info'), ANSWERS[U.way](d))
  const ended = d.tries.some((x) => x.state === 'done')
  const way = (key, icon, sub, off) => h('button', { type: 'button', class: 'way', id: `way-${key}`, disabled: off, onclick: () => setWay(key) }, svg(icon, 26), t(`task.by_${key}`), h('span', { class: 'small' }, t(sub)))
  return [h('p', { class: 'dim choose' }, t('task.choose')), h('div', { class: 'ways' },
    way('chat', 'chat', ended ? 'task.by_chat_sub' : 'task.by_chat_off', !ended), way('text', 'text', draftOf(d).text.trim() ? 'task.by_text_draft' : 'task.by_text_sub'), way('file', 'upload', 'task.by_file_sub')),
  sub && h('div', { class: 'center' }, btn(t('act.cancel'), closeWay, 'plain s', { id: 'answer-cancel' }))]
}
const answerFoot = (off, onsend, left) => h('div', { class: 'bar' }, left, h('span', { class: 'gap' }), btn(t('act.send'), onsend, 'main', { id: 'answer-send', disabled: off }), btn(t('act.cancel'), closeWay, 'plain', { id: 'answer-cancel' }))

const MOST = 20000
const ANSWERS = {
  chat(d) {
    const talks = d.tries.filter((x) => x.state === 'done')
    U.talk ??= talks[0].id
    return [h('h3', {}, t('task.pick_chat')), h('div', { class: 'talks', role: 'radiogroup', 'aria-label': t('task.pick_chat') }, talks.map((x) => h('label', { class: 'opt' }, h('input', { type: 'radio', class: 'dot', name: 'talk', id: `talk-${x.id}`, checked: x.id === U.talk, onchange: () => { U.talk = x.id; draw() } }), h('span', {}, when(x.at)), x.score == null ? chip(t('task.no_score')) : scoreChip(x.score)))),
      answerFoot(false, send('chat', () => ({ session: U.talk })), link(t('task.see_try'), () => go({ page: 'session', id: U.talk }), { id: 'see-talk' }))]
  },
  text(d) {
    const box = draftOf(d)
    const left = () => (box.text.length >= MOST - 1000 ? t('task.left', { n: MOST - box.text.length }) : '')
    const write = (e) => {
      box.text = e.target.value
      byId('answer-send').disabled = !box.text.trim()
      byId('answer-left').textContent = left()
      grow('answer')
      showSaved(box)
      clearTimeout(box.timer)
      box.timer = setTimeout(() => saveDraft(box), 500)
    }
    const theirs = () => { Object.assign(box, { text: box.clash.text, saved: box.clash.text, rev: box.clash.rev, clash: null }); draw() }
    setTimeout(() => showSaved(box))
    return [h('label', { for: 'answer' }, h('h3', {}, t('task.mine'))),
      box.clash && strip(t('task.clash'), '', [btn(t('task.clash_mine'), async () => { await saveDraft(box, true); draw() }, 'main s', { id: 'clash-mine' }), btn(t('task.clash_see'), theirs, 'plain s', { id: 'clash-see' })]),
      h('textarea', { class: 'field', id: 'answer', value: box.text, maxlength: MOST, placeholder: t('task.placeholder'), oninput: write }),
      answerFoot(!box.text.trim(), send('text', () => ({ text: box.text })), [h('span', { class: 'small dim bar tight', id: 'answer-saved', role: 'status' }), h('span', { class: 'small dim', id: 'answer-left' }, left())])]
  },
  file() {
    const f = U.file
    const choose = h('input', { type: 'file', class: 'sr', tabindex: '-1', 'aria-hidden': 'true', onchange: (e) => e.target.files[0] && take(e.target.files[0]) })
    const pick = (text, look) => btn(text, () => choose.click(), look, { id: 'file-pick', icon: 'upload' })
    const zone = h('div', { class: 'drop', ondragover: (e) => { e.preventDefault(); zone.classList.add('on') }, ondragleave: () => zone.classList.remove('on'), ondrop: (e) => { e.preventDefault(); zone.classList.remove('on'); if (e.dataTransfer.files[0]) take(e.dataTransfer.files[0]) } },
      choose, f?.taking ? [dots(), h('p', {}, t('task.file_taking'))] : f?.id ? [svg('read', 26), h('b', {}, f.name), h('span', { class: 'small dim' }, bytes(f.size)), !f.readable && h('p', { class: 'small keep' }, svg('info', 14), t('task.file_keep')), pick(t('task.file_change'), 'plain s')]
        : [svg('upload', 26), h('p', {}, t('task.file_drop')), pick(t('task.file_pick'), 'line s'), h('p', { class: 'small dim' }, t('task.file_kinds')), f?.bad && h('p', { class: 'small wrong', role: 'alert' }, f.bad)])
    return [h('h3', {}, t('task.mine')), zone, answerFoot(!f?.id, send('file', () => ({ file: U.file.id })))]
  },
}
const bytes = (n) => new Intl.NumberFormat(lang, { style: 'unit', unit: n < 1e6 ? 'kilobyte' : 'megabyte', maximumFractionDigits: 1 }).format(Math.max(0.1, n / (n < 1e6 ? 1e3 : 1e6)))
const take = (file) => taken(() => { if (file.size > 50 * 1024 * 1024) throw new Error('error.file_big'); return takeFile(file, 'task') })
async function taken(work) {
  const mine = U.file = { taking: true }
  draw()
  let got
  try { got = await work() } catch (e) { got = { bad: errorText(e) } }
  if (U.file !== mine) return
  U.file = got
  draw()
  byId(got.id ? 'answer-send' : 'file-pick')?.focus({ preventScroll: true })
}
// A file dropped on the plugin's window: the app has put it into the plugin's folder already.
addEventListener('message', ({ source, data: m }) => {
  if (source !== parent || m?.kind !== 'files' || R?.page !== 'learn' || U.way !== 'file' || !m.items?.[0]) return
  taken(() => call('file.take', { path: m.items[0].path, name: m.items[0].name, use: 'task' }))
})

// ---------- a task: what was handed in and how it was graded ----------
const stateOf = (s) => t(!graded(s) ? 'status.wait' : s.pass ? 'task.pass' : 'task.fail')
function subBox(d) {
  const all = [...d.subs, ...(U.older ??= [])]
  const s = all.find((x) => x.id === U.sub) ?? all[0]
  const newest = s === all[0]
  const more = once('older', async () => {
    const r = await call('task.older', { ...here(), before: all.at(-1).id })
    U.older = [...U.older, ...r.subs.filter((x) => !all.some((y) => y.id === x.id))]
    U.noMore = !r.subs.length
    draw()
  })
  const history = all.length > 1 || d.subs_total > 1
  return h('div', { class: 'handed', id: 'mine-box' },
    history && h('div', { class: 'bar wrap' }, h('b', {}, t('task.history')), picker('history', s.id, all.map((x, i) => [x.id, t('task.history_row', { at: i ? when(x.at) : `${t('task.history_now')} · ${when(x.at)}`, state: stateOf(x) })]), (id) => { U.sub = id; U.all = false; U.grade = U.self = null }, { label: t('task.history'), last: all.length < d.subs_total && !U.noMore && link(t('task.history_more'), more, { id: 'history-more' }) })),
    s.auto && !(newest && d.time.over && !s.pass) && strip(t('task.auto'), '', [], '', 'clock'),
    h('section', { class: 'box handed-in' }, h('header', {}, h('h3', {}, t('task.mine')), h('span', { class: 'small dim' }, when(s.at)), h('span', { class: 'gap' }), chip(t(`task.by_${s.kind}`), '', { chat: 'chat', text: 'text', file: 'upload' }[s.kind])),
      s.kind === 'file' ? h('p', { class: 'bar' }, svg('read'), h('b', { class: 'break' }, s.file?.name), s.file?.size && h('span', { class: 'small dim' }, bytes(s.file.size)))
        : h('p', { class: 'long' + (U.all ? '' : ' fold'), id: 'mine-text' }, s.text),
      s.kind !== 'file' && link(t(U.all ? 'task.show_less' : 'task.show_all'), () => { U.all = !U.all; draw() }, { id: 'mine-all', 'aria-expanded': String(!!U.all) }),
      s.kind === 'chat' && s.session && link(t('task.see_try'), () => go({ page: 'session', id: s.session }), { id: 'see-sent' })),
    gradeBox(d, s, newest))
}
function foldAnswer() {
  const p = byId('mine-text')
  if (p) byId('mine-all').hidden = !U.all && p.scrollHeight <= p.clientHeight + 1
}
function edit(d, s) {
  if (s.kind !== 'text') { U.redo = true; return draw() }
  const box = draftOf(d)
  if (!box.text.trim()) box.text = s.text
  setWay('text')
}
function gradeBox(d, s, newest) {
  const readable = s.kind !== 'file' || s.file?.readable !== false
  const regrade = async () => { if (s.by !== 'me' || await confirmAsk(t('task.regrade_ask'), t('task.regrade_body'), t('task.regrade'))) act('task.regrade', { id: s.id }) }
  const openGrade = () => { U.self = null; U.grade = { score: s.score == null ? '' : String(s.score), comment: s.comment ?? '', pass: s.pass ?? true, was: s.by }; draw(); byId('grade-score').focus() }
  const openSelf = () => { U.grade = null; U.self = []; draw(); byId('self-save').scrollIntoView({ block: 'nearest' }) }
  const acts = newest && !U.grade && !U.self && h('div', { class: 'bar wrap' },
    !pastDue(d) && !d.time.over && (graded(s) && s.pass ? btn(t('task.again'), () => { U.redo = true; draw(); byId('way-text')?.focus() }, 'plain s', { id: 'answer-again', icon: 'again' }) : btn(t('task.edit'), () => edit(d, s), 'plain s', { id: 'answer-edit', icon: 'task' })),
    graded(s) && readable && btn(t('task.regrade'), regrade, 'plain s', { id: 'regrade', disabled: s.busy }), btn(t('task.grade'), openGrade, 'plain s', { id: 'grade' }))
  const forms = newest && (U.grade ? gradeForm(s) : U.self && selfForm(d, s))
  if (reading(s)) return h('section', { class: 'box outcome', role: 'status' }, h('header', {}, readingLine(s)), h('div', { class: 'lines' }, bones(96, 70)), d.task.goals.map(() => h('div', { class: 'verdict' }, bone('width:20px;height:20px;border-radius:50%'), bone('width:46%;height:12px;margin-top:4px'))), forms, acts)
  if (!graded(s)) return h('section', { class: 'box outcome' }, h('header', {}, mark('wait'), h('b', {}, t('task.waiting'))),
    readable && s.error && strip(t('ai.down'), t('ai.score'), newest ? [btn(t('task.self'), openSelf, 'plain s', { id: 'self' }), btn(t('act.retry'), regrade, 'main s', { id: 'retry' })] : []),
    !readable && strip(t('task.file_keep'), '', newest ? [btn(t('task.self'), openSelf, 'main s', { id: 'self' })] : [], '', 'info'), forms, acts)
  return h('section', { class: 'box outcome' }, h('header', {}, s.score != null && h('strong', { class: `num ${tone(s.score)}-ink` }, t('mine.score', { n: s.score })), chip(t(s.pass ? 'task.pass' : 'task.fail'), s.pass ? 'good' : 'bad', s.pass ? 'check' : 'x'), s.score == null && chip(t('task.no_score')), h('span', { class: 'gap' }), h('span', { class: 'small dim' }, t(s.by === 'me' ? 'task.by_me' : 'task.by_ai'))),
    s.busy && h('div', { class: 'bar wrap', role: 'status' }, readingLine(s)),
    s.error && newest && strip(t('ai.down'), t('ai.score'), [btn(t('act.retry'), regrade, 'main s', { id: 'retry' })]),
    s.comment && h('div', {}, h('b', {}, t('task.comment')), h('p', { class: 'long' }, s.comment)), s.goals?.length > 0 && verdicts(s.goals), forms, acts)
}
const wholeScore = (v) => !v.trim() || (/^\d{1,3}$/.test(v.trim()) && +v <= 100)
function gradeForm(s) {
  const g = U.grade
  const save = once('grade', async () => {
    if (!await act('task.grade', { id: s.id, score: g.score.trim() ? +g.score : null, comment: g.comment.trim(), pass: g.pass })) return
    U.grade = null
    draw()
    say(t('task.graded'))
  })
  const type = (e) => { g.score = e.target.value; const ok = wholeScore(g.score); byId('grade-bad').textContent = ok ? '' : t('task.grade_bad'); byId('grade-save').disabled = !ok }
  return h('div', { class: 'form' }, h('h3', {}, t('task.grade')),
    s.by === 'ai' && g.was !== 'ai' && s.score != null && strip(t('task.ai_said', { n: s.score }), '', [], '', 'info'),
    h('label', {}, h('b', {}, t('task.grade_score')), h('input', { class: 'field few', id: 'grade-score', inputmode: 'numeric', autocomplete: 'off', value: g.score, 'aria-describedby': 'grade-bad', oninput: type })), h('p', { class: 'small wrong', id: 'grade-bad', role: 'status' }, wholeScore(g.score) ? '' : t('task.grade_bad')),
    h('label', {}, h('b', {}, t('task.grade_comment')), h('textarea', { class: 'field', id: 'grade-comment', rows: 3, maxlength: 2000, value: g.comment, oninput: (e) => { g.comment = e.target.value } })),
    seg(g.pass, [[true, t('task.pass')], [false, t('task.fail')]], (v) => { g.pass = v; draw() }, t('task.grade'), 'pass'),
    h('div', { class: 'bar' }, btn(t('act.save'), save, 'main s', { id: 'grade-save', disabled: !wholeScore(g.score) }), btn(t('act.cancel'), () => { U.grade = null; draw() }, 'plain s', { id: 'grade-cancel' })))
}
/** The person says for each goal how it went. */
function selfForm(d, s) {
  const goals = d.task.goals
  const save = once('self', async () => {
    if (!await act('task.self', { id: s.id, goals: U.self })) return
    U.self = null
    draw()
    say(t('task.graded'))
  })
  return h('div', { class: 'form' }, h('h3', {}, t('task.self')), h('p', { class: 'small dim' }, t('task.self_sub')),
    goalPicker(goals, U.self, (v) => { U.self = v; draw() }),
    h('div', { class: 'bar' }, btn(t('act.save'), save, 'main s', { id: 'self-save', disabled: goals.some((_, i) => !U.self[i]) }), btn(t('act.cancel'), () => { U.self = null; draw() }, 'plain s', { id: 'self-cancel' })))
}

// ---------- a test ----------
/** Answers picked but not sent yet, by run and question: they outlive a visit to another page. */
const picked = new Map()
const HINT = { many: 'test.many', order: 'test.order' }
function testView(d) {
  const { run, result } = d
  if (run && U.going) return questionView(d)
  const start = once('start', async () => { const mine = U; await call('test.start', here()); Object.assign(mine, { going: true, look: null }); await load(); focusQuestion() })
  if (result && !run) return resultView(d, start)
  return h('div', { class: 'opening' }, h('h1', {}, unitOf(d).title), drawn(testArt()), h('p', {}, t('test.total', { n: run?.total ?? d.count })), result && h('p', { class: 'dim' }, t('test.best', { n: result.best })), btn(t(run ? 'test.resume' : 'test.start'), start, 'main', { id: 'test-start' }))
}
const focusQuestion = () => byId('question')?.focus({ preventScroll: true })
const two = (n) => String(n).padStart(2, '0')
const ready = (q, a) => (q.type === 'match' ? q.left.every((l) => a?.[l.id]) : q.type === 'many' ? a?.length > 0 : ['blank', 'short'].includes(q.type) ? !!a?.trim() : !!a)
function questionView(d) {
  const run = d.run
  const n = U.look ?? run.n
  const q = run.questions[n]
  const old = n < run.n
  const key = `${run.id}/${run.n}`
  const answer = old ? q.mine : picked.get(key) ?? (q.type === 'order' ? q.options.map((o) => o.id) : null)
  const change = (a, redraw = true) => { picked.set(key, a); redraw ? draw() : (byId('test-send').disabled = !ready(q, a)) }
  const look = (to) => { U.look = to === run.n ? null : to; draw(); focusQuestion() }
  const send = once('answer', async () => {
    const mine = U
    const r = await call('test.answer', { ...here(), id: run.id, n: run.n, answer: picked.get(key) ?? answer })
    picked.delete(key)
    Object.assign(mine, { look: null, going: !r.done })
    await load()
    if (U !== mine) return
    document.querySelector('.body').scrollTop = 0
    focusQuestion()
  })
  const enter = (e) => { if (plainEnter(e) && !byId('test-send').disabled) send() }
  return [h('div', { class: 'count' }, icoBtn('left', t('test.prev'), () => look(n - 1), { id: 'look-prev', disabled: n === 0 }), h('span', { class: 'num' }, h('b', {}, two(n + 1)), `/${two(run.total)}`), icoBtn('right', t('test.next'), () => look(n + 1), { id: 'look-next', disabled: !old })),
    h('section', { class: 'box q' }, h('header', { id: 'question', tabindex: '-1' }, svg(q.type === 'short' ? 'text' : q.type), h('span', {}, asked(q), HINT[q.type] && h('span', { class: 'small dim under-ask' }, t(HINT[q.type])))),
      FIELDS[q.type](q, answer, change, old, enter), !old && h('div', { class: 'center' }, btn(t('act.send'), send, 'main', { id: 'test-send', disabled: !ready(q, answer) })))]
}
/** The blank in a sentence is drawn as a gap. */
const asked = (q) => (q.type === 'blank' ? q.ask.split(/_{2,}/).flatMap((x, i) => (i ? [h('span', { class: 'hole', role: 'img', 'aria-label': t('test.blank') }), x] : [x])) : q.ask)
const choices = (type) => (q, a, change, old) => h('div', { role: type === 'radio' ? 'radiogroup' : 'group', 'aria-label': q.ask }, q.options.map((o) => {
  const on = type === 'radio' ? a === o.id : !!a?.includes(o.id)
  const pick = () => change(type === 'radio' ? o.id : on ? a.filter((x) => x !== o.id) : [...(a ?? []), o.id])
  return h('label', { class: 'opt' }, h('input', { type, name: 'answer', class: type === 'radio' ? 'dot' : 'tickbox', id: `option-${o.id}`, checked: on, disabled: old, onchange: pick }), o.text)
}))
const textOf = (list, id) => list.find((o) => o.id === id)?.text ?? ''
const FIELDS = {
  one: choices('radio'),
  many: choices('checkbox'),
  match: (q, a, change, old) => q.left.map((l) => h('div', { class: 'pair' }, h('span', {}, l.text), old ? h('span', {}, textOf(q.right, a?.[l.id])) : picker(`match-${l.id}`, a?.[l.id], q.right.map((r) => [r.id, r.text]), (v) => change({ ...Object.fromEntries(Object.entries(a ?? {}).filter(([, x]) => x !== v)), [l.id]: v }), { label: l.text, empty: t('test.choose') }))),
  order: (q, a, change, old) => orderList(q, a, change, old),
  blank: (q, a, change, old, enter) => h('input', { type: 'text', class: 'field', id: 'answer-word', value: a ?? '', readOnly: old, maxlength: 200, autocomplete: 'off', placeholder: t('test.write'), 'aria-label': t('test.blank'), oninput: (e) => change(e.target.value, false), onkeydown: enter }),
  short: (q, a, change, old) => h('textarea', { class: 'field', id: 'answer-word', rows: 4, value: a ?? '', readOnly: old, maxlength: 2000, placeholder: t('test.write'), 'aria-label': t('test.write'), oninput: (e) => change(e.target.value, false) }),
}
function orderList(q, a, change, old) {
  const swap = (i, j) => { const to = [...a]; [to[i], to[j]] = [to[j], to[i]]; change(to); (byId(`${j < i ? 'up' : 'down'}-${a[i]}`)?.disabled ? byId(`${j < i ? 'down' : 'up'}-${a[i]}`) : byId(`${j < i ? 'up' : 'down'}-${a[i]}`))?.focus() }
  const list = h('ol', { class: 'order' }, a.map((id, i) => h('li', { 'data-id': id, onpointerdown: old ? null : drag }, !old && h('span', { class: 'grip', 'aria-hidden': 'true' }), h('b', { class: 'num' }, String(i + 1)), h('span', { class: 'name' }, textOf(q.options, id)),
    !old && [icoBtn('up', `${t('test.up')}: ${textOf(q.options, id)}`, () => swap(i, i - 1), { small: true, id: `up-${id}`, disabled: i === 0 }), icoBtn('down', `${t('test.down')}: ${textOf(q.options, id)}`, () => swap(i, i + 1), { small: true, id: `down-${id}`, disabled: i === a.length - 1 })])))
  function drag(e) {
    if (e.target.closest('button') || e.button) return
    const row = e.currentTarget
    e.preventDefault()
    row.classList.add('held')
    const move = (m) => {
      const past = [...list.children].filter((x) => x !== row).find((x) => { const b = x.getBoundingClientRect(); return m.clientY < b.top + b.height / 2 })
      if (past === row.nextSibling || (!past && !row.nextSibling)) return
      list.insertBefore(row, past ?? null)
      ;[...list.children].forEach((x, i) => { x.querySelector('b').textContent = String(i + 1) })
    }
    const drop = () => {
      removeEventListener('pointermove', move)
      removeEventListener('pointerup', drop)
      removeEventListener('pointercancel', drop)
      change([...list.children].map((x) => x.dataset.id))
    }
    addEventListener('pointermove', move)
    addEventListener('pointerup', drop)
    addEventListener('pointercancel', drop)
  }
  return list
}
/** One answer in words: the picked option, the pairs, the order or the text. */
const answerText = (q, a) => (a == null || a.length === 0 ? '–'
  : q.type === 'one' ? textOf(q.options, a)
    : q.type === 'many' ? h('ul', { class: 'bullets' }, a.map((id) => h('li', {}, textOf(q.options, id))))
      : q.type === 'match' ? h('ul', { class: 'bullets' }, q.left.map((l) => h('li', {}, h('span', {}, l.text, h('span', { class: 'arrow', 'aria-hidden': 'true' }, ' → '), textOf(q.right, a[l.id])))))
        : q.type === 'order' ? h('ol', { class: 'counted' }, a.map((id) => h('li', {}, textOf(q.options, id)))) : a)
const ROUND = 2 * Math.PI * 98 * 0.78
let ringSeen = null
function ring(result) {
  const circle = (color, share, cls = '') => `<circle class="arc ${cls}" cx="113" cy="113" r="98" stroke="var(--${color})" stroke-width="10" stroke-dasharray="${ROUND * share} 999"/>`
  const grow = ringSeen === result.id ? '' : 'grow'
  ringSeen = result.id
  return h('div', { class: 'ring' }, drawn(`<svg width="226" height="226" viewBox="0 0 226 226"><g transform="rotate(129.6 113 113)">${circle('track', 1)}${result.score > 0 ? circle(tone(result.score), result.score / 100, grow) : ''}</g></svg>`), h('div', { class: 'in' }, h('span', { class: 'dim' }, t('test.score')), h('b', { class: 'num' }, pct(result.score))))
}
function resultView(d, start) {
  const r = d.result
  const save = once('paper', () => keepFile(() => call('test.save', here())))
  return [h('h1', {}, unitOf(d).title),
    h('div', { class: 'ringrow' }, ring(r), h('div', {}, h('h2', {}, t(r.pass ? 'test.passed' : 'test.failed')), h('p', {}, t('test.done_at', { at: when(r.at) })), r.best > r.score && h('p', { class: 'dim' }, t('test.best', { n: r.best })),
      h('div', { class: 'bar wrap' }, r.pass ? chip(t('task.pass'), 'good', 'check') : chip(t('task.fail'), 'bad', 'x'), link([svg('again', 15), t('test.again')], start, { id: 'test-again' }), link([svg('download', 15), t('test.save')], save, { id: 'test-save' })))),
    r.items.map(({ q, mine, answer, ok, why }) => h('section', { class: 'box q' }, h('header', {}, svg(q.type === 'short' ? 'text' : q.type), h('span', {}, asked(q)), h('span', { class: 'gap' }), chip(t(ok ? 'test.right' : 'test.wrong'), ok ? 'good' : 'bad', ok ? 'check' : 'x')),
      h('dl', { class: 'answers' }, h('dt', {}, t('test.mine')), h('dd', {}, answerText(q, mine)), (!ok || q.type === 'short') && [h('dt', {}, t('test.answer')), h('dd', {}, answerText(q, answer))]), why && h('p', { class: 'small dim' }, why)))]
}

// ---------- the helper ----------
let helperOpen = false
let helperSeen = { key: '', n: 0 }
/** What was asked last, to ask it again when no answer came. */
let lastAsk = null
const helperWidth = () => Math.min(560, Math.max(320, S.ui.helper_w ?? 384))
function flipHelper() {
  helperOpen = !helperOpen
  helperSeen = { key: '', n: 0 }
  draw()
  byId(helperOpen ? 'helper-input' : 'helper-open')?.focus()
}
const askHelper = (kind, text = '') => once('ask', async () => {
  const mine = U
  lastAsk = { ...here(), kind, text }
  await call('helper.ask', { ...here(), kind, text })
  Object.assign(mine, { words: '', back: null })
  await load()
})
function helperPane(m) {
  const kinds = ['simple', 'short', 'quiz']
  // The words of a question that got no answer come back once: what is typed since then stays.
  if (m.back && U.back !== m.back) { U.back = m.back; U.words ||= m.back }
  const again = m.error && (lastAsk?.course === R.course && lastAsk.unit === R.unit ? lastAsk : m.back && { kind: 'free', text: m.back })
  const type = (e) => { U.words = e.target.value; grow('helper-input'); byId('helper-send').disabled = m.busy || !U.words.trim() }
  const enter = (e) => { if (plainEnter(e)) { e.preventDefault(); if (!byId('helper-send').disabled) askHelper('free', U.words.trim())() } }
  const pills = kinds.map((k) => h('button', { type: 'button', class: 'pill', id: `helper-${k}`, disabled: m.busy, onclick: askHelper(k) }, t(`helper.${k}`)))
  const slides = helperSeen.key ? '' : ' new'
  return h('aside', { class: 'helper' + slides, 'aria-label': t('helper.title') }, h('div', { class: 'widen', role: 'separator', tabindex: '0', id: 'helper-width', 'aria-orientation': 'vertical', 'aria-label': t('helper.width'), 'aria-valuemin': 320, 'aria-valuemax': 560, 'aria-valuenow': helperWidth(), onpointerdown: widen, onkeydown: (e) => { const by = { ArrowLeft: 20, ArrowRight: -20 }[e.key]; if (by) { e.preventDefault(); remember('helper_w', Math.min(560, Math.max(320, helperWidth() + by))); draw() } } }),
    h('header', {}, h('h2', {}, t('helper.title')), h('span', { class: 'gap' }), m.msgs.length > 0 && btn(t('helper.clear'), () => { lastAsk = null; U.asks = {}; act('helper.clear', here()) }, 'plain s', { id: 'helper-clear' }), icoBtn('x', t('helper.close'), flipHelper, { small: true, id: 'helper-close' })),
    h('div', { class: 'chat', 'data-scroll': 'helper', id: 'helper-chat', 'aria-live': 'polite' }, m.msgs.length || m.busy || m.error ? [m.msgs.map((x, n) => helperSaid(x, n)), m.busy && h('div', { class: 'bar' }, dots(), m.slow && h('span', { class: 'small dim' }, t('play.slow')), h('span', { class: 'gap' }), btn(t('act.stop'), () => act('helper.stop', here()), 'plain s', { id: 'helper-stop' })),
      m.error && strip(t('ai.down'), t('ai.helper'), again ? [btn(t('act.retry'), askHelper(again.kind, again.text), 'main s', { id: 'helper-again' })] : []),
      !m.busy && !m.error && h('div', { class: 'chips' }, pills)]
      : h('div', { class: 'open' }, drawn(helperFace(64)), h('b', {}, t('helper.start')), pills)),
    h('div', { class: 'typing' }, h('div', { class: 'row' }, h('textarea', { class: 'field', id: 'helper-input', rows: 1, maxlength: 2000, value: U.words ?? '', placeholder: t('helper.input'), 'aria-label': t('helper.input'), oninput: type, onkeydown: enter }), icoBtn('send', t('act.send'), () => askHelper('free', U.words.trim())(), { id: 'helper-send', class: 'btn main', disabled: m.busy || !U.words?.trim() })), h('p', { class: 'under' }, t('play.by_ai'))))
}
const helperSaid = (x, n) => h('div', { class: 'said-by' + (x.who === 'me' ? ' me' : '') }, h('span', { class: 'face' }, x.who === 'me' ? svg('user', 18) : drawn(helperFace(36))), h('b', {}, t(x.who === 'me' ? 'play.me' : 'helper.title')),
  h('div', { class: 'words' }, x.who === 'me' ? h('p', { class: 'long' }, x.text || t(`helper.${x.kind}`)) : blocks(x.blocks), x.q && helperQuestion(x.q, n)))
function helperQuestion(q, n) {
  const mine = ((U.asks ??= {})[n] ??= { picks: [], retry: false })
  const told = q.picked && !mine.retry
  const now = told ? q.picked : mine.picks
  const right = (id) => [q.answer].flat().includes(id)
  const pick = (id) => { mine.picks = q.many ? (mine.picks.includes(id) ? mine.picks.filter((x) => x !== id) : [...mine.picks, id]) : [id]; draw() }
  const send = once('helped', async () => { await call('helper.answer', { ...here(), n, picked: mine.picks }); Object.assign(mine, { retry: false, picks: [] }); await load() })
  return h('div', { class: 'box asks' }, h('b', {}, q.ask), h('div', { role: q.many ? 'group' : 'radiogroup', 'aria-label': q.ask }, q.options.map((o) => h('label', { class: 'opt' + (told && now.includes(o.id) ? (right(o.id) || q.ok ? ' right' : ' wrong') : '') }, h('input', { type: q.many ? 'checkbox' : 'radio', class: q.many ? 'tickbox' : 'dot', name: `ask-${n}`, id: `ask-${n}-${o.id}`, checked: now.includes(o.id), disabled: told, onchange: () => pick(o.id) }), o.text))),
    told ? [h('div', { class: `told ${q.ok ? 'good' : 'bad'}`, role: 'status' }, svg(q.ok ? 'check' : 'x', 16), h('span', {}, h('b', {}, t(q.ok ? 'test.right' : 'test.wrong')), q.why && h('span', {}, q.why))),
      h('div', { class: 'bar wrap' }, !q.ok && btn(t('helper.again'), () => { mine.retry = true; draw() }, 'plain s', { id: `ask-again-${n}` }), q.ok && btn(t('helper.more'), askHelper('quiz'), 'plain s', { id: `ask-more-${n}` }))]
      : btn(t('helper.check'), send, 'main s', { id: `ask-send-${n}`, disabled: !mine.picks.length }))
}
function widen(e) {
  const pane = document.querySelector('.with-helper')
  const end = pane.getBoundingClientRect().right
  let to = helperWidth()
  e.preventDefault()
  const move = (m) => { to = Math.round(Math.min(560, Math.max(320, end - m.clientX))); pane.style.setProperty('--helper', `${to}px`) }
  const drop = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', drop); remember('helper_w', to); draw() }
  addEventListener('pointermove', move)
  addEventListener('pointerup', drop)
}
/** A new line in the helper is brought into view, else the scrolled place stays. */
function followHelper() {
  const chat = byId('helper-chat')
  if (!chat) return
  const key = `${R.course}/${R.unit}`
  const n = D.helper.msgs.length + (D.helper.busy ? 0.5 : 0) + (D.helper.error ? 0.7 : 0)
  if (helperSeen.key !== key || n > helperSeen.n) {
    // A long answer is read from its first line.
    const last = [...chat.querySelectorAll('.said-by')].at(-1)
    chat.scrollTop = Math.min(chat.scrollHeight - chat.clientHeight, last && !D.helper.busy ? last.offsetTop - 12 : Infinity)
  }
  helperSeen = { key, n }
}

// ---------- the end of a course ----------
PAGES.finish = {
  load: (route) => call('finish', { course: route.course }),
  draw(d) {
    const c = d.course, ok = d.status !== 'failed'
    const line = ok && !c.made && typeof raw(`course.${c.key}.finish`) === 'string' ? t(`course.${c.key}.finish`) : t(ok ? 'finish.done_sub' : 'finish.failed_sub')
    const card = (id, pic, title, sub, to) => h('button', { type: 'button', class: 'next', id: `next-${id}`, onclick: to }, pic, h('span', {}, h('b', {}, title), h('span', {}, sub)))
    const practice = (kind) => card(kind, drawn(lineArt(kind, 34)), t(`space.${kind}`), t(`finish.${kind}_sub`), () => go({ page: 'ask', kind, topic: d.topic, person: c.person }))
    const failed = !ok && c.units.find((u) => u.key === d.failed_unit)
    return frame(c, 'finish', narrow() && h('div', { class: 'nav' }, tocBtn('toc-open')), h('div', { class: 'body', 'data-scroll': 'body', tabindex: '-1' }, h('div', { class: 'in finish-page' },
      drawn(finishArt(ok)), h('h1', {}, t(ok ? 'finish.done' : 'finish.failed')), h('p', { class: 'dim' }, line), d.score != null && chip(t('finish.score', { n: d.score }), ok ? 'good' : 'bad'), h('h2', {}, t('finish.what')),
      h('div', { class: 'nexts' },
        failed && card('failed', svg('again', 26), t('finish.to_failed'), failed.title, () => openUnit(c, failed.key)),
        d.next ? card('course', h('span', { class: 'thumb' }, drawn(picture(d.next.art, d.next.shape))), t('finish.next'), d.next.title, () => openDrawer(d.next.key)) : card('learn', drawn(lineArt('learn', 34)), t('space.learn'), t('finish.learn_sub'), () => go({ page: 'ask', kind: 'learn' })),
        card('mine', svg('book', 26), t('finish.mine'), t('finish.mine_sub'), () => go({ page: 'mine' })), card('about', svg('info', 26), t('finish.about'), t('finish.about_sub'), () => openDrawer(c.key)),
        ['drill', 'role', 'story'].map(practice)))))
  },
  after: () => drawDrawer(),
}

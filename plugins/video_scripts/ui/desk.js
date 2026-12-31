// One script: the frame, planning, the versions, writing in the background and getting the text out.

/** The open script. `T.outline` and `T.script` are its two texts. */
let D = null
const textSide = () => (R.side === 'plan' ? 'outline' : 'script')
const pageOf = (side) => (side === 'outline' ? 'plan' : 'script')
const textNow = () => D.T[textSide()]
const running = (job) => !!job && ['running', 'waiting'].includes(job.state)
/** The editor on the screen, when it can be typed in. */
const editorNow = () => { const T = D && R.page === 'desk' && R.side !== 'prompter' && textNow(); return T && T.ed.el.isConnected && T.ed.el.isContentEditable ? T.ed : null }

PAGES.desk = {
  narrow: true,
  get full() { return R.side === 'prompter' },
  async load(r) {
    if (D && D.id !== r.id) await flushDesk()
    let row
    try { row = await call('script.get', { id: r.id }) } catch (e) {
      if (!/error\.gone/.test(String(e?.message))) throw e
      return () => drawGone(r.id)
    }
    if (row.channel !== S.channel?.id) { await call('channel.pick', { id: row.channel }); S = await call('state') }
    const job = row.job && !row.job.steps ? (await call('job.get', { script: r.id })).job : row.job
    if (r.side === 'prompter' && D?.id === r.id) await flushDesk()
    const roll = r.side === 'prompter' ? await call('prompter', { script: r.id }) : null
    return () => {
      if (D?.id !== row.id) D = newDesk(row)
      takeRow(row)
      r.side ??= ['plan', 'script'].includes(row.side) ? row.side : row.text.text ? 'script' : 'plan'
      if (roll) return openRoll(roll)
      closeRoll()
      takeJob(job)
      if (!D.root.isConnected) put('place', D.root)
      drawDesk()
      if (R.side === 'plan' && !D.row.asked && !D.row.questions.length && !running(D.job)) askQuestions()
    }
  },
  async leave() {
    if (!D || (await flushDesk())) { closeRoll(); return true }
    say(t(D.T.outline.clash || D.T.script.clash ? 'clash.text' : 'common.unsaved'), { error: true, ms: 6000 })
    return false
  },
  key(e) {
    if (R.side === 'prompter') return rollKey(e)
    if (!D || e.altKey || e.shiftKey) return
    const key = e.key.toLowerCase(), mod = MAC ? e.metaKey : e.ctrlKey
    const work = (e.metaKey || e.ctrlKey) && key === 'j' ? openReady : mod && key === 'k' ? () => openSources(D.row) : mod && key === 'l' ? () => go(`scripts/${D.id}/script`) : null
    if (work) { e.preventDefault(); work() }
  },
  files(items) { if (D) openSources(D.row).files(items) },
}

function newDesk(row) {
  const d = { id: row.id, row, T: {}, job: null, tab: 'text', busy: new Set(), told: {}, naming: null, open: null, scroll: {} }
  d.word = saveWord(() => flushDesk())
  d.keep = keeper('script.save', row, {
    told: (state) => { d.word.show(state); if (state === 'gone') refresh() },
    saved: (got) => {
      if (got.length_moved) d.told.length = t('desk.length_moved', { time: got.length_moved.time })
      if (d !== D) return
      takeRow(got.row)
      drawDesk()
    },
  })
  for (const side of ['outline', 'script']) {
    const T = d.T[side] = { side, at: null, base: '', old: null, clash: null, timer: null, running: null }
    T.ed = wordsEditor({
      id: side === 'outline' ? 'outline' : 'words', cls: `for-${side}`, label: t(side === 'outline' ? 'desk.outline' : 'desk.script'), hint: t(side === 'outline' ? 'desk.outline_hint' : 'desk.empty'),
      changed() { clearTimeout(T.timer); T.timer = setTimeout(() => saveText(d, side), 600); if (d === D) drawStarts() },
    })
    T.ed.el.addEventListener('focusout', () => saveText(d, side))
  }
  d.answers = h('textarea', { id: 'answers', rows: 3, maxlength: 8000, 'aria-label': t('desk.answers'), placeholder: t('desk.answers_hint'), oninput: (e) => d.keep.set('answers', e.target.value), onblur: () => d.keep.flush() })
  d.talk = newTalk(d)
  const slot = (cls) => h('div', { class: cls })
  d.slots = { head: h('header'), three: slot('three'), planBands: slot('slot'), quiz: slot('slot'), draft: slot('slot'), go: slot('slot'), line: slot('line2'), bands: slot('slot bands'), body: slot('slot'), starts: slot('slot') }
  const s = d.slots
  d.pages = { plan: h('div', { class: 'sheet' }, s.three, s.planBands, s.quiz, s.draft, s.go), script: h('div', {}, s.line, s.bands, s.body, s.starts) }
  d.paper = h('section', { class: 'paper', 'aria-label': t('desk.text') })
  d.grip = gripOf(d)
  d.tabs = h('div', { class: 'desk-tabs' })
  d.split = h('div', { class: 'split' }, d.talk.node, d.grip, d.paper)
  d.root = h('div', { id: 'desk', 'data-tab': 'text' }, s.head, d.tabs, d.split)
  setWidth(d, S.prefs.talk_width ?? 36)
  return d
}
/** Fills a part only when it is something else: an element that stays keeps its cursor. */
function fill(slot, ...nodes) {
  nodes = nodes.flat(Infinity).filter(Boolean)
  if (nodes.length !== slot.childNodes.length || nodes.some((n, k) => n !== slot.childNodes[k])) slot.replaceChildren(...nodes)
}
function setWidth(d, percent) {
  d.width = Math.round(Math.max(20, Math.min(80, percent)))
  d.split.style.setProperty('--talk', `${d.width}%`)
  d.grip?.setAttribute('aria-valuenow', d.width)
}
function gripOf(d) {
  const keep = () => { S.prefs.talk_width = d.width; call('prefs.save', { key: 'talk_width', value: d.width }).catch(sayError) }
  return h('button', {
    class: 'grip', type: 'button', role: 'separator', 'aria-orientation': 'vertical', 'aria-label': t('desk.width'), title: t('desk.width'), 'aria-valuemin': 20, 'aria-valuemax': 80,
    onkeydown: (e) => {
      const to = { ArrowLeft: d.width - 2, ArrowRight: d.width + 2, Home: 20, End: 80 }[e.key]
      if (to != null) { e.preventDefault(); setWidth(d, to); keep() }
    },
    onpointerdown: (e) => {
      e.preventDefault()
      d.grip.focus()
      d.grip.setPointerCapture(e.pointerId)
      const box = d.split.getBoundingClientRect()
      const move = (ev) => setWidth(d, ((ev.clientX - box.left) / box.width) * 100)
      const stop = () => { d.grip.removeEventListener('pointermove', move); keep() }
      d.grip.addEventListener('pointermove', move)
      d.grip.addEventListener('lostpointercapture', stop, { once: true })
    },
  })
}

// ---------- what is read and what is typed ----------
function takeRow(row) {
  D.row = { ...D.row, ...row }
  D.keep.take(D.row)
  for (const [side, text] of [['outline', row.outline], ['script', row.text]]) if (text) takeText(D, side, text)
  if (document.activeElement !== D.answers && D.answers.value !== D.keep.value('answers')) D.answers.value = D.keep.value('answers')
}
const dirty = (T) => T.at && T.ed.md() !== T.base
/** Shows a text that came from the server, unless the person has typed since: then saving finds out. */
function takeText(d, side, text, sure = false) {
  const T = d.T[side], was = T.at
  if (was && !sure && (text.n < was.n || (text.n === was.n && text.rev < was.rev) || T.clash || T.running || dirty(T))) return
  T.at = text
  if (!was || sure || T.ed.md().trimEnd() !== text.text.trimEnd()) T.ed.set(text.text)
  T.base = T.ed.md()
}
const timed = (work) => Promise.race([work, new Promise((_, no) => setTimeout(() => no(new Error('error.storage')), 15000))])
/** True when what is typed is saved. */
async function saveText(d, side) {
  const T = d.T[side]
  clearTimeout(T.timer)
  if (T.running) { await T.running.catch(() => {}); return saveText(d, side) }
  if (T.clash) return false
  if (!dirty(T)) return true
  const text = T.ed.md()
  d.word.show('saving')
  T.running = timed(call('text.save', { script: d.id, side, n: T.at.n, rev: T.at.rev, text }))
  try {
    const got = await T.running
    T.running = null
    if (got.clash && got.clash.text !== text) {
      T.clash = got.clash
      d.word.show('')
      if (d === D) drawDesk()
      return false
    }
    T.at = got.text ?? got.clash
    T.base = text
    if (got.numbers) d.row.numbers = got.numbers
    if (T.at.text.trimEnd() !== text.trimEnd() && !dirty(T) && !TYPED.composing) { T.ed.set(T.at.text); T.base = T.ed.md() }
    d.word.show('saved')
    if (d === D && T.ed.el.isConnected) { drawHead(); drawLine(); drawPlan(); drawStarts(); dressNow() }
    return dirty(T) ? saveText(d, side) : true
  } catch (e) {
    T.running = null
    const why = String(e?.message)
    d.word.show('unsaved')
    if (/error\.gone/.test(why)) refresh()
    else if (!/error\.storage/.test(why)) sayError(e)
    return false
  }
}
async function flushDesk() {
  const d = D
  if (!d) return true
  const all = await Promise.all([saveText(d, 'outline'), saveText(d, 'script'), d.keep.flush()])
  return all.every(Boolean) || !!d.gone
}
/** `over`: my text goes over the one that came. Otherwise mine stays as a version under it. */
async function settleText(side, over) {
  const d = D, T = d.T[side]
  await doing('clash', async () => {
    const got = await call('text.keep', { script: d.id, side, text: T.ed.md(), over })
    T.clash = null
    takeText(d, side, got.text, true)
    if (got.numbers) d.row.numbers = got.numbers
  })
}
/** Puts a mended part into the text, shows it there, and offers the way back. */
async function swapWords(d, side, old, now, message = null) {
  if (!(await saveText(d, side))) throw new Error('error.moved')
  const before = d.T[side].at.n
  const got = await call('text.swap', { script: d.id, side, old, new: now, message })
  d.T[side].old = null
  takeText(d, side, got.text, true)
  if (got.numbers) d.row.numbers = got.numbers
  if (d !== D) return
  if (textSide() !== side) await go(`scripts/${d.id}/${pageOf(side)}`)
  else drawDesk()
  const range = d.T[side].ed.rangeOf(now)
  if (range) {
    const box = d.paper.getBoundingClientRect(), at = range.getBoundingClientRect()
    if (at.top < box.top + 90 || at.bottom > box.bottom) range.startContainer.parentElement?.scrollIntoView({ block: 'center' })
    paintRanges('fresh', [range])
    setTimeout(() => paintRanges('fresh', []), 2500)
  }
  say(t('mend.done'), { act: [t('common.undo'), () => restoreText(side, before, false)] })
}
/** One work of a kind at a time. What it changed is read again. */
async function doing(key, work, failed = sayError) {
  const d = D
  if (!d || d.busy.has(key)) return
  d.busy.add(key)
  drawAround(drawDesk)
  try { await work(d) } catch (e) { failed(e) } finally { d.busy.delete(key) }
  if (d === D) { drawAround(drawDesk); await refresh() }
}

// ---------- the frame ----------
function drawGone(id) {
  const mine = D?.id === id ? ['script', 'outline'].filter((side) => dirty(D.T[side])).map((side) => D.T[side].ed.md()) : []
  if (D?.id === id) D.gone = true
  closeRoll()
  put('place', h('div', { class: 'page' }, h('div', { class: 'start' }, h('h2', {}, t('desk.gone')),
    h('div', { class: 'go' }, mine.length > 0 && btn(t('clash.copy_mine'), () => copyText(mine.join('\n\n')), '', { icon: 'copy' }), btn(t('idea.to_list'), () => { D = null; go('scripts') }, 'main')))))
}
function drawDesk() {
  if (!D || R.page !== 'desk' || R.side === 'prompter' || D.gone) return
  const page = D.pages[R.side]
  if (page.parentNode !== D.paper) {
    if (D.shown) D.scroll[D.shown] = D.paper.scrollTop
    D.paper.replaceChildren(page)
    D.paper.scrollTop = D.scroll[R.side] ?? 0
    D.shown = R.side
    hideBar()
  }
  drawHead()
  drawTabs()
  drawTalk()
  drawLine()
  drawBody()
  drawPlan()
  drawStarts()
  dressNow()
}
function dressNow() {
  const T = textNow(), text = T.old ?? T.at
  const show = T.side === 'outline' ? (s) => ({ long: s.measure.time }) : (s) => ({ at: s.at })
  dressHeadings(T.old ? D.slots.body : T.ed.el, text.sections ?? [], show)
  if (T.ed.el.isConnected) T.ed.dress(T.side === 'script' && !running(D.job) ? D.row.numbers ?? [] : [])
  else { paintRanges('cue', []); paintRanges('doubt', []) }
}
function drawTabs() {
  D.root.dataset.tab = D.tab
  const tab = (name, icon) => h('button', { type: 'button', role: 'tab', 'aria-selected': D.tab === name, onclick: () => { D.tab = name; hideBar(); drawAround(drawTabs); if (name === 'talk' && D.talk.count) D.talk.list.scrollTop = D.talk.list.scrollHeight; drawSend() } }, svg(icon, 14), t(`desk.${name}`))
  D.tabs.replaceChildren(h('div', { class: 'seg', role: 'tablist' }, tab('talk', 'message-square'), tab('text', 'file-text')))
}
function drawHead() {
  const d = D, T = textNow(), text = T.old ?? T.at
  const side = (name, icon) => h('button', { type: 'button', id: `side-${name}`, 'aria-pressed': R.side === name, onclick: () => pickSide(name) }, svg(icon, 14), h('span', {}, t(`desk.${name}`)))
  if (d.naming && !d.naming.isConnected) d.naming = null
  const title = d.naming ?? h('button', { class: 'name', type: 'button', id: 'script-name', title: d.keep.value('title'), 'aria-label': t('desk.rename', { title: d.keep.value('title') }), onclick: rename }, d.keep.value('title'))
  const busy = running(d.job)
  fillHead(d.slots.head, [
    menuButton(), icoBtn('arrow-left', t('common.back'), () => go('scripts'), { id: 'desk-back' }), title, h('span', { class: 'gap' }),
    h('div', { class: 'seg', role: 'group', 'aria-label': t('desk.side') }, side('plan', 'lightbulb'), side('script', 'scroll-text')), h('span', { class: 'gap' }),
    text.last > 0 && h('div', { class: 'versions' }, icoBtn('chevron-left', t('desk.older'), () => turnBack(-1), { id: 'older', disabled: busy || text.n <= 1 || T.oldest === text.n }), h('span', { class: 'hint num' }, t('desk.version', { n: text.n, all: T.at.n })), icoBtn('chevron-right', t('desk.newer'), () => turnBack(1), { id: 'newer', disabled: busy || !T.old })),
    d.word.box,
    icoBtn('paperclip', t('desk.sources'), () => openSources(d.row), { id: 'sources' }),
    btn(t('desk.export'), () => openExport(d.row, textSide()), 'small', { icon: 'download', id: 'export', 'aria-label': t('desk.export') }),
    icoBtn('ellipsis', t('common.more'), (e) => deskMenu(e.currentTarget), { id: 'more', 'aria-haspopup': 'menu' }),
  ])
}
/** The field of the title stays in place while everything beside it is drawn again. */
function fillHead(head, nodes) {
  nodes = nodes.filter(Boolean)
  const kept = nodes.find((n) => n === D.naming)
  if (!kept) return head.replaceChildren(...nodes)
  for (const c of [...head.childNodes]) if (c !== kept) c.remove()
  const at = nodes.indexOf(kept)
  kept.before(...nodes.slice(0, at))
  kept.after(...nodes.slice(at + 1))
}
function rename() {
  const d = D, was = d.keep.value('title')
  let over = false
  const end = (save) => {
    if (over) return
    over = true
    const text = input.value.replace(/\s+/g, ' ').trim()
    if (save && text) d.keep.set('title', text, { now: true })
    d.naming = null
    if (d === D) { drawHead(); byId('script-name')?.focus() }
  }
  const input = h('input', { class: 'name', id: 'script-title', 'aria-label': t('talk.title'), maxlength: 255, value: was, onblur: () => end(true), onkeydown: (e) => {
    if (inLetter(e)) return
    if (e.key === 'Enter' || e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); end(e.key === 'Enter') }
  } })
  byId('script-name').replaceWith(input)
  d.naming = input
  input.focus()
  input.select()
}
function pickSide(name) {
  if (name === R.side) { D.tab = 'text'; return drawTabs() }
  D.tab = 'text'
  D.keep.set('side', name, { now: true })
  flushDesk()
  go(`scripts/${D.id}/${name}`)
}
function deskMenu(button) {
  const T = textNow(), busy = running(D.job), small = innerWidth <= 600
  menuAt(button, [
    small && [t('desk.sources'), () => openSources(D.row), { icon: 'paperclip' }],
    small && T.at.last > 0 && [t('desk.older'), () => turnBack(-1), { icon: 'chevron-left', disabled: busy || (T.old ?? T.at).n <= 1 }],
    small && T.old && [t('desk.newer'), () => turnBack(1), { icon: 'chevron-right' }],
    [t('desk.compare'), openCompare, { icon: 'columns-3', disabled: T.at.last < 2 }],
    [t('desk.start_over'), startOver, { icon: 'rotate-ccw', disabled: busy || !(D.T.outline.at.text || D.T.script.at.text) }],
    [t('scripts.rename'), rename, { icon: 'pencil' }],
    [t('common.delete'), deleteScript, { icon: 'trash-2', danger: true }],
  ])
}
async function deleteScript() {
  const d = D
  if (!(await confirmAsk(t('scripts.delete_title'), t('scripts.delete_body', { title: d.row.title, n: d.row.versions }), t('common.delete'), true))) return
  try {
    await call('script.delete', { id: d.id })
    d.gone = true
    for (const T of Object.values(d.T)) clearTimeout(T.timer)
    D = null
    S = await call('state')
    R = { page: 'scripts', id: null, side: null }
    await show()
    say(t('scripts.deleted'))
  } catch (e) { sayError(e) }
}

// ---------- versions ----------
async function turnBack(way) {
  const d = D, side = textSide(), T = d.T[side]
  if (!T.old && !(await saveText(d, side))) return
  await doing('version', async () => {
    const { rows } = await call('version.list', { script: d.id, side }), now = (T.old ?? T.at).n
    const to = way < 0 ? rows.filter((v) => v.n < now).sort((a, b) => b.n - a.n)[0] : rows.filter((v) => v.n > now).sort((a, b) => a.n - b.n)[0]
    T.oldest = Math.min(...rows.map((v) => v.n))
    if (to) T.old = to.n >= T.at.n ? null : await call('version.get', { script: d.id, side, n: to.n })
  })
}
async function restoreText(side, n, tell = true) {
  const d = D
  if (!d) return
  const before = d.T[side].at.n
  await doing('version', async () => {
    if (!(await saveText(d, side))) throw new Error('error.moved')
    await call('version.restore', { script: d.id, side, n })
    d.T[side].old = null
    if (tell) say(t('desk.restored'), { act: [t('common.undo'), () => restoreText(side, before, false)] })
  })
}
async function startOver() {
  const d = D
  if (!(await flushDesk())) return
  await doing('version', async () => {
    const was = await call('script.start_over', { id: d.id })
    d.T.outline.old = d.T.script.old = null
    d.own = false
    say(t('desk.started_over'), { act: [t('common.undo'), () => doing('version', async () => { for (const side of ['outline', 'script']) if (was[side]) await call('version.restore', { script: d.id, side, n: was[side] }) })] })
  })
}
const oldBand = (T) => T.old && h('div', { class: 'note', role: 'status' }, svg('clock'), h('span', {}, t('desk.viewing', { n: T.old.n }), ' ', h('span', { class: 'soft' }, t(`desk.why_${T.old.why}`), ' · ', day(T.old.updated))),
  btn(t('desk.restore'), () => restoreText(T.side, T.old.n), 'small', { icon: 'rotate-ccw', id: 'restore', disabled: running(D.job) }), btn(t('desk.to_now'), () => { T.old = null; drawAround(drawDesk) }, 'small', { id: 'to-now' }))
async function openCompare() {
  const d = D, side = textSide()
  if (!(await saveText(d, side))) return
  let rows, got = null, a, b
  try {
    rows = (await call('version.list', { script: d.id, side })).rows.sort((x, y) => y.n - x.n)
    b = (d.T[side].old ?? rows[0]).n
    a = rows.find((v) => v.n < b)?.n
    if (a == null) [a, b] = [b, rows[0].n]
    got = await call('version.compare', { script: d.id, side, a, b })
  } catch (e) { return sayError(e) }
  const name = (v) => [v.n, `${v.n}. ${t(`desk.why_${v.why}`)} · ${amount(v.measure)} · ${new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', hour: 'numeric', minute: 'numeric' }).format(v.updated)}`]
  const read = async () => { try { got = await call('version.compare', { script: d.id, side, a, b }); layer.draw() } catch (e) { sayError(e) } }
  const said = (s) => s.replace(/^#{1,6} /gm, '').replace(/\*\*/g, '')
  const text = (kind) => got.parts.filter((p) => p.kind === 'same' || p.kind === kind).map((p) => (p.kind === 'same' ? said(p.text) : h(kind === 'cut' ? 'del' : 'ins', {}, said(p.text))))
  const layer = open((l) => [dialogTop(l, t('desk.compare')),
    h('div', { class: 'two' }, field(t('desk.compare_from'), pick(t('desk.compare_from'), a, rows.map(name), (v) => { a = Number(v); read() })), field(t('desk.compare_to'), pick(t('desk.compare_to'), b, rows.map(name), (v) => { b = Number(v); read() }))),
    h('p', { class: 'hint', role: 'status' }, got.parts.every((p) => p.kind === 'same') ? t('desk.compare_same') : t('desk.delta', { sign: got.delta > 0 ? '+' : got.delta < 0 ? '−' : '', amount: t(`count.more_${got.unit}`, { n: Math.abs(got.delta) }) })),
    h('div', { class: 'ba versus' }, h('div', { tabindex: 0, 'aria-label': t('desk.compare_from') }, text('cut')), h('div', { tabindex: 0, 'aria-label': t('desk.compare_to') }, text('add')))], { cls: 'dialog wide', label: t('desk.compare') })
}

// ---------- the script ----------
const bandsOf = (T) => [
  R.side !== 'prompter' && clashOf(D.keep, 'title', drawDesk),
  T.clash && h('div', { class: 'note', role: 'alert' }, svg('triangle-alert'), h('span', {}, t('clash.text')), btn(t('clash.save_mine'), () => settleText(T.side, true), 'small', { id: 'clash-mine' }), btn(t('clash.see_theirs'), () => settleText(T.side, false), 'small', { id: 'clash-theirs' })),
  oldBand(T),
]
function drawLine() {
  const d = D, T = d.T.script, m = (T.old ?? T.at).measure, target = d.row.target, busy = running(d.job), none = !T.at.text
  const numbers = d.row.numbers?.length ?? 0
  d.slots.line.replaceChildren(
    h('span', { class: 'long' }, h('b', {}, amount(m)), ` · ${m.about} `, h('span', { class: 'soft' }, `/ ${t('count.target', { time: target.time })}`)),
    h('span', { class: 'meter', 'aria-hidden': 'true' }, h('i', { style: `width:${Math.min(100, Math.round((100 * m.count) / Math.max(1, target.count)))}%` })), h('span', { class: 'gap' }),
    h('span', { class: 'tune' },
      numbers > 0 && !T.old && btn(t('desk.numbers', { n: numbers }), openNumbers, 'small quiet', { icon: 'triangle-alert', id: 'numbers', disabled: busy }),
      btn(t('desk.hooks'), openHooks, 'small quiet', { icon: 'sparkles', id: 'hooks', disabled: busy || !!T.old }),
      btn(t('desk.polish'), () => startJob('voice'), 'small quiet', { icon: 'wand-sparkles', id: 'polish', disabled: busy || none || !!T.old, busy: d.busy.has('job'), title: none ? t('error.no_text') : null })),
    btn(t('desk.prompter'), () => go(`scripts/${d.id}/prompter`), 'small', { icon: 'play', id: 'prompter-open', disabled: none, title: none ? t('error.no_text') : null }))
}
function drawBody() {
  const d = D, T = d.T.script, s = d.slots, busy = running(d.job)
  const card = R.side === 'script' ? jobCard(d.job) : null
  s.line.hidden = busy && d.job.kind === 'all'
  s.bands.replaceChildren(...[!busy && card, ...bandsOf(T)].filter(Boolean))
  if (busy) {
    const parts = d.job.parts ?? []
    const shown = d.job.kind === 'voice' && !parts.length ? T.at.text : parts.join('\n\n')
    const key = `${shown.length}`
    if (d.jobText?.key !== key) d.jobText = { key, node: readWords(shown, { 'aria-label': t('desk.script'), 'aria-live': 'off' }) }
    fill(s.body, card, shown && d.jobText.node)
  } else if (T.old) {
    if (T.oldNode?.n !== T.old.n) T.oldNode = { n: T.old.n, node: readWords(T.old.text, { 'aria-label': t('desk.viewing', { n: T.old.n }) }) }
    fill(s.body, T.oldNode.node)
  } else fill(s.body, T.ed.el)
}
/** Under an empty script: the two ways to begin. */
function drawStarts() {
  const d = D, T = d.T.script, empty = T.ed.blank() && !running(d.job) && !T.old, outline = !d.T.outline.ed.blank()
  if (R.side !== 'script') return
  if (empty === d.slots.starts.childNodes.length > 0 && d.slots.starts.dataset.outline === String(outline) && !d.busy.size) return
  d.slots.starts.dataset.outline = outline
  d.slots.starts.replaceChildren(...(!empty ? [] : [h('div', { class: 'begin' },
    h('div', { class: 'go' }, btn(t('desk.write_script'), () => startJob('draft'), 'main', { icon: 'sparkles', id: 'write-script', disabled: !outline, busy: d.busy.has('job') }),
      btn(t('desk.from_outline'), () => doing('outline', async () => { if (await flushDesk()) await call('outline.to_script', { script: d.id }) }), '', { icon: 'pencil', id: 'from-outline', disabled: !outline })),
    !outline && h('p', { class: 'hint' }, t('desk.no_outline'), ' ', h('button', { class: 'link', type: 'button', onclick: () => pickSide('plan') }, t('desk.plan'))))]))
}
function openNumbers() {
  const d = D
  const layer = open((l) => [dialogTop(l, t('desk.numbers_title')), h('p', { class: 'hint' }, t('desk.numbers_hint')),
    h('ul', { class: 'rows' }, d.row.numbers.map((n, k) => h('li', { 'data-id': `n${k}` },
      h('button', { class: 'item gap', type: 'button', onclick: () => goTo(n) }, h('b', { class: 'num' }, n.number), h('span', { class: 'cut2' }, n.sentence)),
      btn(t('desk.number_ok'), async () => {
        try { d.row.numbers = (await call('number.ok', { script: d.id, number: n.number, sentence: n.sentence })).numbers } catch (e) { return sayError(e) }
        drawLine()
        dressNow()
        d.row.numbers.length ? layer.draw() : layer.close(true)
      }, 'small', { icon: 'check' }))))], { label: t('desk.numbers_title') })
  layer.changed = () => (d.row.numbers.length ? layer.draw() : layer.close(true))
  async function goTo(n) {
    await layer.close(true)
    const { ed } = d.T.script, range = findNumber(ed.parts(), n)
    if (!range) return
    ed.last = range
    ed.act(() => {})
    range.startContainer.parentElement.scrollIntoView({ block: 'center' })
  }
}
function openHooks() {
  const d = D
  let busy = false, wrong = null
  async function make() {
    if (busy) return
    busy = true
    wrong = null
    layer.draw()
    try { if (await flushDesk()) d.row.hooks = (await call('hooks.make', { script: d.id })).hooks } catch (e) { wrong = errorText(e) }
    busy = false
    if (LAYERS.includes(layer)) layer.draw()
  }
  async function use(hook) {
    if (busy) return
    busy = true
    layer.draw()
    try {
      if (!(await saveText(d, 'script'))) throw new Error('error.moved')
      const before = d.T.script.at.n, got = await call('hook.use', { id: hook.id })
      takeText(d, 'script', got.text, true)
      if (got.numbers) d.row.numbers = got.numbers
      d.row.hooks = d.row.hooks.map((x) => ({ ...x, used: x.id === hook.id }))
      await layer.close(true)
      drawDesk()
      d.paper.scrollTop = 0
      say(t('mend.done'), { act: [t('common.undo'), () => restoreText('script', before, false)] })
    } catch (e) { busy = false; wrong = errorText(e); layer.draw() }
  }
  const layer = open((l) => {
    const list = d.row.hooks ?? [], making = busy || d.row.hooks_making
    return [dialogTop(l, t('desk.hooks')), h('p', { class: 'hint' }, t('desk.hooks_hint'), ' ', t('common.sent')),
      wrong && h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, wrong)),
      making && !list.length ? h('div', { class: 'hooks', role: 'status', 'aria-label': t('common.working') }, [0, 1, 2].map(() => h('div', { class: 'hook' }, h('div', { class: 'gap wait' }, h('div', { class: 'bone' }), h('div', { class: 'bone', style: 'width:60%' })))))
        : h('div', { class: 'hooks' }, list.map((x) => h('div', { class: `hook${x.used ? ' used' : ''}`, 'data-id': x.id }, h('p', { class: 'gap' }, x.text), h('span', { class: 'hint' }, t(`way.${x.way}`)),
          h('div', { class: 'line' }, icoBtn('copy', t('common.copy'), () => copyText(x.text)), x.used ? h('span', { class: 'tag used' }, svg('check', 14), t('desk.hook_used')) : btn(t('desk.hook_use'), () => use(x), 'small', { disabled: making || !d.T.script.at.text }))))),
      h('div', { class: 'go' }, h('span', { class: 'gap' }), btn(t(list.length ? 'desk.hooks_again' : 'desk.hooks_make'), make, list.length ? '' : 'main', { icon: list.length ? 'refresh-cw' : 'sparkles', busy: making, id: 'hooks-make' }))]
  }, { label: t('desk.hooks') })
  layer.changed = () => layer.draw()
}

// ---------- planning ----------
async function askQuestions(again = false) {
  const d = D
  if (d.asking && !again) return
  d.asking = true
  await doing('questions', async () => {
    if (!(await d.keep.flush())) return
    const got = await call('questions.make', { script: d.id })
    Object.assign(d.row, { questions: got.questions, asked: true })
  })
}
const planPick = (name) => (value) => { D.told.length = null; D.keep.set(name, value, { now: true }) }
const makeOutline = () => doing('outline', async (d) => {
  if (!(await flushDesk())) return
  d.told.filled = null
  d.told.outline = null
  await siftSources(d.row)
  const got = await call('outline.make', { script: d.id })
  d.told.filled = got.by === 'template'
  d.T.outline.old = null
  d.quiz = false
}, (e) => { D.told.outline = errorText(e) })
function drawPlan() {
  if (R.side !== 'plan') return
  const d = D, s = d.slots, T = d.T.outline, k = d.keep, busy = running(d.job), making = d.busy.has('outline'), asking = d.busy.has('questions')
  const has = !T.ed.blank(), draft = has || d.own || !!T.old, short = !!S.templates.find((x) => x.id === k.value('template'))?.short
  const part = (label, node) => h('div', { class: 'field' }, h('span', { 'aria-hidden': 'true' }, label), node)
  const threeKey = JSON.stringify([k.value('template'), k.value('language'), k.value('length'), d.told.length, busy, Object.keys(k.clashes), S.templates.length])
  if (d.threeKey !== threeKey) {
    d.threeKey = threeKey
    s.three.replaceChildren(
      part(t('desk.template'), templatePick(k.value('template'), planPick('template'), { id: 'plan-template', disabled: busy })), part(t('desk.language'), languagePick(k.value('language'), planPick('language'), { id: 'plan-language', disabled: busy })),
      part(t('desk.length'), lengthPick(k.value('length'), short, planPick('length'), { id: 'plan-length', disabled: busy })),
      ...[d.told.length && h('p', { class: 'hint wide', role: 'status' }, d.told.length), ...['template', 'language', 'length'].map((n) => clashOf(k, n, drawDesk, (v) => (n === 'template' ? S.templates.find((x) => x.id === v)?.name : n === 'language' ? t(`language.${v}`) : t('time.ms', { m: Math.floor(v / 60), s: v % 60 }))))].filter(Boolean))
  }
  s.planBands.replaceChildren(...[jobCard(d.job), ...bandsOf(T),
    d.row.not_in_outline && has && !busy && h('div', { class: 'note' }, h('span', {}, t('desk.not_in_outline')), btn(t('desk.remake_outline'), makeOutline, 'small', { icon: 'refresh-cw', busy: making })),
    d.told.filled && h('div', { class: 'note', role: 'status' }, svg('triangle-alert'), h('span', {}, t('desk.filled')), btn(t('common.retry'), makeOutline, 'small', { busy: making })),
    d.told.outline && h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, d.told.outline), btn(t('common.retry'), makeOutline, 'small', { busy: making }))].filter(Boolean))
  drawQuiz(!draft || d.quiz, draft, asking, busy)
  const shape = `${draft}${making}${busy}${T.old?.n}`
  if (T.old && T.oldNode?.n !== T.old.n) T.oldNode = { n: T.old.n, node: readWords(T.old.text, { class: 'words for-outline' }) }
  if (d.draftShape !== shape) {
    d.draftShape = shape
    T.ed.el.contentEditable = String(!busy && !making)
    s.draft.replaceChildren(...(making ? [h('section', { class: 'quiz draft', role: 'status', 'aria-label': t('common.working') }, h('header', {}, h('h3', { class: 'gap' }, t('desk.outline')), spin()), h('div', { class: 'wait' }, [40, 92, 80, 36, 88, 74].map((w) => h('div', { class: 'bone', style: `width:${w}%` }))))]
      : draft ? [h('section', { class: 'quiz draft' }, h('header', {}, h('h3', { class: 'gap' }, t('desk.outline')), !busy && has && btn(t('desk.remake_outline'), makeOutline, 'small quiet', { icon: 'refresh-cw', id: 'make-outline' })), T.old ? T.oldNode.node : T.ed.el)] : []))
  }
  s.go.hidden = busy
  s.go.classList.toggle('stays', draft)
  s.go.replaceChildren(h('div', { class: 'go' },
    has ? btn(t('desk.write_script'), () => startJob('draft'), 'main big', { icon: 'sparkles', id: 'write-script', busy: d.busy.has('job'), disabled: making || !!T.old }) : btn(t('desk.make_outline'), makeOutline, 'main big', { icon: 'sparkles', id: 'make-outline', busy: making }),
    btn(t('desk.in_one_go'), openOneGo, 'big', { icon: 'wand-sparkles', id: 'one-go', disabled: making })),
  h('div', { class: 'line under' }, h('p', { class: 'hint gap' }, t('common.sent')), !draft && !making && btn(t('desk.own_outline'), () => { d.own = true; drawDesk(); T.ed.el.focus() }, 'small quiet', { icon: 'pencil', id: 'own-outline' })))
}
function drawQuiz(open, folds, asking, busy) {
  const d = D, k = d.keep
  const key = JSON.stringify([open, folds, asking, busy, d.row.questions, 'answers' in k.clashes])
  if (d.quizKey === key) return
  d.quizKey = key
  const head = h('header', {},
    folds ? h('button', { class: 'fold-quiz gap', type: 'button', id: 'quiz-fold', 'aria-expanded': open, onclick: () => { d.quiz = !open; drawAround(drawDesk) } }, svg(open ? 'chevron-down' : 'chevron-right'), h('h3', {}, t('desk.questions'))) : h('span', { class: 'hint gap' }, t(asking ? 'desk.making_questions' : 'desk.questions_hint')),
    open && btn(t('desk.ask_again'), () => askQuestions(true), 'small quiet', { icon: 'refresh-cw', id: 'ask-again', busy: asking, disabled: busy }),
    open && btn(t('desk.add_source'), () => openSources(d.row, 'add'), 'small', { icon: 'paperclip', id: 'add-source' }))
  // The answers are typed in while the questions change above them.
  const list = !open ? null : asking ? h('ol', { class: 'asks', role: 'status', 'aria-label': t('desk.making_questions') }, [78, 64, 84, 58].map((w, n) => h('li', {}, h('i', {}, n + 1), h('div', { class: 'bone', style: `width:${w}%` })))) : h('ol', { class: 'asks' }, d.row.questions.map((q, n) => h('li', {}, h('i', {}, n + 1), h('span', {}, q))))
  if (!d.quizBox) d.quizBox = { top: h('div'), foot: h('div', { class: 'answer' }, d.answers, h('div')) }
  const { top, foot } = d.quizBox
  top.replaceChildren(...[head, list].filter(Boolean))
  foot.hidden = !open
  foot.lastChild.replaceChildren(...[clashOf(k, 'answers', () => { d.answers.value = k.value('answers'); drawDesk() })].filter(Boolean))
  if (!foot.isConnected || foot.closest('.slot') !== d.slots.quiz) d.slots.quiz.replaceChildren(h('section', { class: 'quiz' }, top, foot))
}

// ---------- writing in the background ----------
const lasting = (s) => (s < 60 ? t('time.s', { s }) : s < 3600 ? t('time.ms', { m: Math.floor(s / 60), s: s % 60 }) : t('time.hm', { h: Math.floor(s / 3600), m: Math.floor((s % 3600) / 60) }))
let clock = null
function takeJob(job) {
  const was = D.job
  D.job = job ? { ...job, since: Date.now() - (job.elapsed ?? 0) * 1000 } : null
  clearInterval(clock)
  if (running(job) && job.state === 'running') {
    clock = setInterval(() => {
      const at = D?.root.querySelector('.job-time')
      if (!at) return clearInterval(clock)
      if (!document.hidden) at.textContent = t('job.elapsed', { time: lasting(Math.max(0, Math.round((Date.now() - D.job.since) / 1000))) })
    }, 1000)
  }
  if (!running(was) || running(job) || (job && job.state !== 'done')) return
  D.T.outline.old = D.T.script.old = null
  D.jobText = null
  if (was.kind === 'voice') say(t('desk.polished'))
  if (R.side === 'plan') { R.side = 'script'; D.keep.set('side', 'script', { now: true }); markPlace(placeOf(R)) }
}
/** What stands over the text while it is written, and what is left to say afterwards. */
function jobCard(job) {
  if (!job) return null
  const end = () => doing('job', (d) => call('write.stop', { script: d.id }))
  const x = () => icoBtn('x', t('common.close'), end, { id: 'job-close' })
  if (job.state === 'done') {
    const skipped = job.steps.filter((s) => s.state === 'skipped' || s.state === 'failed')
    return skipped.length ? h('div', { class: 'note', role: 'status' }, svg('circle-check'), h('span', {}, t('job.skipped_some', { steps: skipped.map((s) => t(`job.${s.step}`)).join(', ') })), x()) : null
  }
  if (!running(job)) return h('div', { class: `note${job.state === 'failed' ? ' err' : ''}`, role: 'alert' }, svg(job.state === 'failed' ? 'triangle-alert' : 'pause'), h('span', {}, t(`job.${job.state}`)), btn(t('job.resume'), () => doing('job', (d) => call('write.resume', { script: d.id })), 'small', { icon: 'play', id: 'job-resume', busy: D.busy.has('job') }), x())
  const waits = job.state === 'waiting', steps = job.steps, n = Math.min(steps.length, Math.max(1, steps.findIndex((s) => s.state === 'now') + 1 || steps.filter((s) => s.state !== 'left').length + 1))
  const parts = [!waits && steps.length > 1 && t('job.step', { all: steps.length, n }), job.sections > 0 && t('job.section', { all: job.sections, n: job.sections_done })].filter(Boolean).join(' · ')
  const mark = { done: () => svg('circle-check'), now: spin, left: () => svg('circle'), skipped: () => svg('circle-check'), failed: () => svg('triangle-alert') }
  return h('div', { class: `job ${job.kind}`, 'data-state': job.state },
    h('h2', {}, t(waits ? 'job.waiting' : `job.title_${job.kind}`)),
    h('div', {}, h('div', { class: 'go count' }, h('span', { class: 'gap num' }, parts), h('b', { class: 'num' }, `${job.percent}%`)), h('div', { class: 'meter', role: 'progressbar', 'aria-label': t(`job.title_${job.kind}`), 'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-valuenow': job.percent }, h('i', { style: `width:${job.percent}%` }))),
    job.kind === 'all' && h('ol', {}, steps.map((s) => h('li', { class: s.state, 'aria-current': s.state === 'now' ? 'step' : null }, mark[s.state](), h('span', { class: 'gap' }, t(`job.${s.step}`)), (s.state === 'skipped' || s.state === 'failed') && h('span', { class: 'hint' }, t('job.skipped'))))),
    h('div', { class: 'go foot' }, h('p', { class: 'hint gap' }, !waits && [h('span', { class: 'job-time num' }, t('job.elapsed', { time: lasting(Math.max(0, Math.round((Date.now() - job.since) / 1000))) })), ' · '], t('job.away'), job.kind !== 'all' && [' ', t('desk.readonly_writing')]), btn(t('job.cancel'), end, '', { id: 'job-stop', busy: D.busy.has('job') })))
}
async function startJob(kind, more = {}) {
  await doing('job', async (d) => {
    if (!(await flushDesk())) return
    if (kind === 'draft') await siftSources(d.row)
    await call('write.start', { script: d.id, kind, research: false, fresh: false, extra: d.row.extra ?? '', ...more })
    d.T.outline.old = d.T.script.old = null
    d.told.filled = null
    d.tab = 'text'
    if (R.side !== 'script') { d.keep.set('side', 'script', { now: true }); await go(`scripts/${d.id}/script`) }
  })
}
function openOneGo() {
  const d = D, has = !d.T.outline.ed.blank(), O = { research: true, fresh: false }
  const extra = h('textarea', { id: 'job-extra', rows: 3, maxlength: 8000, 'aria-label': t('desk.extra'), value: d.keep.value('extra'), oninput: (e) => d.keep.set('extra', e.target.value) })
  open((l) => [dialogTop(l, t('job.setup')), h('p', { class: 'soft' }, t('job.setup_hint')),
    h('div', { class: 'choice' }, onOff(t('job.research'), O.research, () => { O.research = !O.research; l.draw() }, { id: 'job-research' }), h('small', { class: 'hint' }, t('job.research_hint'))),
    has && h('div', { class: 'choice' }, onOff(t('job.fresh'), O.fresh, () => { O.fresh = !O.fresh; l.draw() }, { id: 'job-fresh' })),
    field(t('desk.extra'), extra), h('p', { class: 'hint' }, t('common.sent')),
    h('div', { class: 'go whole' }, btn(t('job.start'), async () => { await l.close(true); startJob('all', { ...O, extra: extra.value }) }, 'main big', { icon: 'wand-sparkles', id: 'job-start', autofocus: true }))], { label: t('job.setup') })
}

// ---------- getting it out ----------
const FORMATS = [['copy', 'copy'], ['docx', 'file-text'], ['pdf', 'download'], ['prompter', 'play']]
function openExport(script, side) {
  const X = { format: 'copy', headings: true, ...S.prefs.export }
  let busy = false
  const text = () => (D?.id === script.id ? D.T[side].ed.md() : (side === 'outline' ? script.outline : script.text)?.text ?? '')
  const has = () => !!(X.format === 'prompter' && D?.id === script.id ? D.T.script.ed.md() : text()).trim()
  const keep = () => { S.prefs.export = { format: X.format, headings: X.headings }; call('prefs.save', { key: 'export', value: S.prefs.export }).catch(sayError) }
  async function send() {
    if (busy || !has()) return
    busy = true
    layer.draw()
    try {
      if (D?.id === script.id && !(await flushDesk())) throw new Error('error.storage')
      if (X.format === 'prompter') { await layer.close(true); return await go(`scripts/${script.id}/prompter`) }
      const got = await call('export', { script: script.id, side, format: X.format === 'copy' ? 'text' : X.format, headings: X.headings })
      await layer.close(true)
      if (X.format === 'copy') return await copyText(got.text)
      const saved = await saveFile(got.file)
      say(t('export.saved', { name: saved?.name ?? got.name }))
    } catch (e) { sayError(e) } finally { busy = false; if (LAYERS.includes(layer)) layer.draw() }
  }
  const layer = open((l) => [dialogTop(l, `${t('export.title')}: ${t(side === 'outline' ? 'desk.outline' : 'desk.script')}`),
    h('div', { class: 'formats', role: 'radiogroup', 'aria-label': t('export.format'), onkeydown: (e) => {
      const way = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]
      if (!way) return
      e.preventDefault()
      X.format = FORMATS[(FORMATS.findIndex(([f]) => f === X.format) + way + 4) % 4][0]
      keep()
      l.draw()
      l.box.querySelector('[aria-checked=true]').focus()
    } }, FORMATS.map(([f, icon]) => h('button', { type: 'button', role: 'radio', id: `export-${f}`, 'aria-checked': X.format === f, tabindex: X.format === f ? 0 : -1, onclick: () => { X.format = f; keep(); l.draw() } }, svg(icon, 20), t(`export.${f}`)))),
    h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'export-headings', checked: X.headings && X.format !== 'prompter', disabled: X.format === 'prompter', onchange: (e) => { X.headings = e.target.checked; keep() } }), t('export.headings')),
    !has() && h('p', { class: 'hint' }, t('export.empty')),
    h('div', { class: 'go whole' }, btn(t(`export.do_${X.format}`), send, 'main big', { id: 'export-go', busy, disabled: !has(), autofocus: true }))], { label: t('export.title') })
  return layer
}

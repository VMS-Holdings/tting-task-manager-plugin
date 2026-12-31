// Writing down what the person is saving for, and checking what was read before it is saved.
const box = h('textarea', { id: 'text', rows: '2', spellcheck: 'false' })
const TRIES = ['ring', 'camp', 'fund']
let keepTimer
/** What is being written stays when the person goes to another screen. */
function keepDraft(ms = 300) {
  clearTimeout(keepTimer)
  keepTimer = setTimeout(() => { if (!U.reading) call('draft.save', { text: box.value, preview: U.preview }).catch(console.error) }, ms)
}
function setText(text) { box.value = text; drawComposer(); grow() }
function grow() { box.style.height = 'auto'; box.style.height = `${Math.min(box.scrollHeight + 2, 260)}px` }
box.addEventListener('input', () => { grow(); U.boxError = null; drawComposer(); keepDraft() })

/** Made once: a redraw in the middle of typing would break the input of Korean, Japanese and Chinese. */
const C = {}
function makeComposer() {
  C.open = h('button', { class: 'openbox', type: 'button', id: 'open-write', 'aria-expanded': 'false', onclick: () => { U.open = true; drawComposer(); grow(); box.focus() } })
  C.tries = h('div', { class: 'tries' })
  C.error = h('p', { class: 'bad', role: 'alert' })
  C.note = h('p', { class: 'hint' })
  C.direct = btn('', () => openNew(), 'quiet', { id: 'direct' })
  C.fold = btn('', () => { U.open = false; drawComposer(); C.open.focus() }, 'quiet')
  C.stop = btn('', stopReading, '', { id: 'stop' })
  C.go = btn('', readText, 'accent', { id: 'read' })
  put('composer', C.open, box, C.error, h('div', { class: 'acts' }, C.direct, h('span', { class: 'gap' }), C.fold, C.stop, C.go), C.note)
}
const bare = () => !S.goals.length
function drawComposer() {
  const reading = !!U.reading, open = bare() || U.open || reading || !!U.preview
  byId('composer').classList.toggle('folded', !open)
  C.open.replaceChildren(svg('plus', 16), t('write.open'))
  C.open.hidden = open
  box.placeholder = t('write.placeholder')
  box.setAttribute('aria-label', t('write.label'))
  box.readOnly = reading
  box.hidden = C.go.hidden = C.note.hidden = !open
  C.go.replaceChildren(...(reading ? [spin(), t('write.reading')] : [t('write.read')]))
  C.go.disabled = reading || !box.value.trim()
  C.stop.textContent = t('write.stop')
  C.stop.hidden = !reading
  C.fold.textContent = t('goal.close')
  C.fold.hidden = !open || bare() || reading || !!U.preview
  C.direct.textContent = t('write.direct')
  C.direct.disabled = reading
  C.error.textContent = U.boxError ?? ''
  C.error.hidden = !U.boxError
  C.note.textContent = t('write.sent_to_ai')
}

// ---------- the first screen ----------
const currencyName = (cur) => { try { return new Intl.DisplayNames(lang, { type: 'currency' }).of(cur) } catch { return cur } }
function drawFirst() {
  const reading = !!U.reading
  byId('app').classList.toggle('first', S.empty)
  put('hero', S.empty ? [h('h1', {}, t('first.title')), h('p', { class: 'lead' }, t('first.lead'))]
    : [h('h1', { class: 'unseen' }, t('name')), bare() && h('p', { class: 'empty' }, t('write.none_yet'))])
  put('start', S.empty && [
    !U.preview && h('div', { class: 'tries' }, h('span', { class: 'name' }, t('write.try')),
      TRIES.map((k) => h('button', { class: 'try', type: 'button', 'data-try': k, disabled: reading, onclick: () => { setText(t('write.try_' + k)); U.boxError = null; drawComposer(); keepDraft(); C.go.focus() } }, t('write.try_' + k)))),
    h('div', { class: 'begin' },
      h('span', { class: 'name' }, t('first.or')),
      btn(t('sample.load'), () => run(() => call('sample.load'), 'sample'), '', { id: 'load-sample', disabled: reading }),
      S.currency_free && h('label', { class: 'currency' }, t('first.currency'),
        select(S.currency, S.currencies.map((c) => [c, `${currencyName(c)} (${c})`]), (currency) => run(() => call('currency.set', { currency }), 'currency'), { id: 'currency', disabled: reading })))])
}

// ---------- reading ----------
async function readText() {
  if (U.reading || !box.value.trim()) return
  U.boxError = [...box.value].length > 2000 ? t('error.too_long') : null
  if (U.boxError) return drawComposer()
  clearTimeout(keepTimer)
  const mine = U.reading = {}
  U.preview = null
  drawReading()
  C.stop.focus()
  try {
    const p = await call('read', { text: box.value })
    if (U.reading !== mine) return
    U.preview = p
  } catch (e) {
    if (U.reading !== mine) return
    U.boxError = faultText(e)
  }
  U.reading = null
  drawReading()
  const title = byId('found')
  title?.focus({ preventScroll: true })
  title?.scrollIntoView({ block: 'nearest' })
  if (!title) box.focus()
}
function drawReading() { drawFirst(); drawComposer(); drawPreview() }
function stopReading() {
  if (!U.reading) return
  U.reading = null
  call('read.stop').catch(console.error)
  drawReading()
  box.focus()
  say(t('write.stopped'))
}

// ---------- the rows ----------
const chosen = () => U.preview.items.filter((r) => r.on)
const extras = () => ['capacity', 'pool'].filter((k) => U.preview[k]?.on)
const sumRows = later(() => U.preview && call('read.sum', { items: U.preview.items.map(({ target, due, monthly, start, on }) => ({ target, due, monthly, start, on })), capacity: U.preview.capacity?.on ? U.preview.capacity.amount : null }), (r) => {
  if (!U.preview || r.items.length !== U.rows.length) return
  U.rows.forEach((row, n) => row.need(r.items[n].need))
  const { before, after } = r
  put('found-sum', h('p', {}, before === after ? t('check.sum_same', { after: money(after) }) : t('check.sum', { before: money(before), after: money(after) })), r.over && h('p', { class: 'hint' }, t('check.over')))
})
function drawPreview() {
  const p = U.preview
  byId('preview').hidden = !p && !U.reading
  U.rows = []
  if (U.reading) return put('preview', h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  if (!p) return put('preview')
  const some = p.items.length > 0
  U.rows = p.items.map(rowOf)
  const extra = (k) => p[k] && h('label', { class: 'check' },
    h('input', { type: 'checkbox', checked: p[k].on, onchange: (e) => { p[k].on = e.target.checked; drawSave(); sumRows(); keepDraft() } }),
    h('span', {}, t('check.' + k, { amount: money(p[k].amount) }), ' ', p[k].mark && tag(t('check.verify'), 'warn')))
  const left = (list, title, text, why) => list?.length > 0 && h('div', { class: 'left' }, h('h3', {}, t(title, { n: list.length })), h('ul', {}, list.map((x) =>
    h('li', {}, h('span', { class: 'what' }, h('q', {}, text(x)), why && h('span', { class: 'hint' }, t('check.reason.' + x.reason))),
      link(t('check.add_line'), () => openNew(text(x), () => { list.splice(list.indexOf(x), 1); drawPreview(); keepDraft() }), { 'aria-label': `${t('check.add_line')}: ${text(x)}` })))))
  put('preview',
    h('h2', { id: 'found', tabindex: '-1' }, some ? t('check.title', { n: p.items.length }) : t('check.nothing')),
    p.by === 'rules' && h('div', { class: 'note' }, h('span', {}, t('check.by_rules')), btn(t('check.again'), readText, 'small', { id: 'read-again' })),
    some && h('div', { id: 'found-sum', 'aria-live': 'polite' }),
    h('div', { class: 'rows' }, U.rows.map((r) => r.el)),
    (p.capacity || p.pool) && h('div', { class: 'extras' }, extra('capacity'), extra('pool')),
    left(p.ignored, 'check.left_out', (x) => x.text, true),
    left(p.unread, 'check.unread', (x) => x),
    h('div', { class: 'acts end' }, btn(t('check.discard'), discard, 'quiet', { id: 'discard' }), (some || p.capacity || p.pool) && btn('', saveRows, 'accent', { id: 'save' })))
  drawSave()
  if (some) sumRows()
}
function drawSave() {
  const b = byId('save')
  if (!b) return
  const n = chosen().length
  b.textContent = n ? t('check.save', { n }) : t('check.save_only')
  b.disabled = U.saving || (!n && !extras().length)
}
function rowOf(r, n) {
  const paintMarks = () => {
    for (const k of BOXES) {
      const mark = r.marks?.[k]
      f[k].marks.replaceChildren(...(mark ? [h('span', { class: 'tag' + (mark === 'check' ? ' warn' : ''), title: t('check.guess_why') }, t(mark === 'check' ? 'check.verify' : 'check.guess'))] : []))
      for (const x of f[k].boxes) x.classList.toggle('guess', !!mark)
    }
  }
  const f = goalFields('check', r, (k, v) => {
    r[k] = v
    if (r.marks) delete r.marks[k]
    if (r.bad) delete r.bad[k]
    if (k === 'name') { r.exists = false; names() }
    U.touched = true
    paintMarks()
    sumRows()
    keepDraft()
  }, { ask: !!r.bad?.due })
  for (const k of ['target', 'due']) if (r.bad?.[k]) f[k].fail(t(r.bad[k]))
  const on = h('input', { type: 'checkbox', checked: r.on, onchange: (e) => { r.on = e.target.checked; el.classList.toggle('off', !r.on); drawSave(); sumRows(); keepDraft() } })
  const drop = icoBtn('x', '', () => leaveOut(r), { class: 'icon drop' }), there = h('p', { class: 'there' }), need = h('p', { class: 'need num' })
  const names = () => {
    on.setAttribute('aria-label', t('check.include', { name: r.name }))
    drop.setAttribute('aria-label', t('check.leave_out_name', { name: r.name }))
    drop.title = t('check.leave_out')
    there.replaceChildren(...(r.exists ? [tag(t('check.exists'), 'warn')] : []))
  }
  const el = h('div', { class: 'item' + (r.on ? '' : ' off'), 'data-id': n }, on, h('div', { class: 'boxes' }, BOXES.map((k) => f[k].wrap), need), drop, there)
  names()
  paintMarks()
  return {
    el, f, r,
    need(n) { need.textContent = n ? t('check.a_month', { amount: money(n) }) : n === 0 && r.target && r.start >= r.target ? t('check.no_need') : '' },
  }
}
function leaveOut(r) {
  const p = U.preview, at = p.items.indexOf(r)
  p.items.splice(at, 1)
  if (!p.items.length && !p.ignored.length && !p.unread.length && !p.capacity && !p.pool) U.preview = null
  drawPreview()
  drawComposer()
  keepDraft()
  const next = document.querySelectorAll('#preview .drop')
  ;(next[Math.min(at, next.length - 1)] ?? byId('found') ?? box).focus()
}
function closePreview() {
  Object.assign(U, { preview: null, boxError: null, touched: false, open: false })
  setText('')
  drawReading()
}
async function discard() {
  if (U.touched && !await confirmAsk(t('goal.close_title'), t('goal.close_ask'), t('check.discard'), true)) return
  closePreview()
  keepDraft(0)
  ;(C.open.hidden ? box : C.open).focus()
}
async function saveRows() {
  if (U.saving) return
  const wrong = U.rows.filter((x) => x.r.on).map((x) => badField(x.f)).find(Boolean)
  if (wrong) { wrong.focus(); wrong.wrap.scrollIntoView({ block: 'center' }); return }
  const p = U.preview, items = U.rows.filter((x) => x.r.on).map((x) => ({ ...goalValues(x.f), memo: x.r.memo ?? '' }))
  U.saving = true
  drawSave()
  clearTimeout(keepTimer)
  try {
    const r = await call('goals.add', { items, ...Object.fromEntries(extras().map((k) => [k, p[k].amount])) })
    closePreview()
    for (const id of r.ids ?? []) U.fresh.add(id)
    await load()
    ;(C.open.hidden ? box : C.open).focus({ preventScroll: true })
    sayUndo(items.length ? t('check.saved', { n: items.length }) : t('check.saved_only'), r)
  } catch (e) { sayError(e) } finally {
    U.saving = false
    drawSave()
  }
}

// Writing what was studied, and checking the entries read from it.
const MAX = 2000
/** The parts of the open panel, or null. */
let W = null

function openWrite() {
  const d = S.draft
  const box = h('textarea', { id: 'text', rows: 4, placeholder: t('write.placeholder'), oninput: () => { clearTimeout(W.wait); W.wait = setTimeout(keepText, 600); drawWriteBar() }, onblur: () => keepText(),
    onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !composing(e)) readText() } })
  setBox(box, d.text)
  if (S.sample.hint && !d.text) box.value = t('sample.text')
  W = { box, bar: h('div', { class: 'bar' }), draft: h('div', { id: 'draft' }), foot: h('footer', { hidden: true }), rows: new Map(), editing: Promise.resolve(), keeping: Promise.resolve(), was: null }
  openPanel({
    title: t('write.title'), wide: true, first: box, onclose: () => { keepText(); W = null },
    body: [h('div', { id: 'composer' }, h('label', { class: 'field' }, h('span', { class: 'name' }, t('write.label')), box), W.bar), h('p', { class: 'hint' }, t('write.sent_to_ai')), W.draft],
  })
  byId('panel').querySelector('form').append(W.foot)
  syncWrite()
}
/** As tall as what is written, up to a point. */
function grow(box) { box.style.height = 'auto'; box.style.height = `${Math.min(box.scrollHeight + box.offsetHeight - box.clientHeight, 300)}px` }
/** Keeping the text does not raise `rev`, and an answer asked for before this one still has the old text. */
function noteText(text) { U.wrote = { text, turn }; S.draft.text = text }
const letters = (s) => [...s].length
/** Text put in as an example is not the person's until they use it. */
const isExample = (box) => !box.was && box.value === t('sample.text')
/** Keeps the text, so that it is there after the panel or the app is closed. */
function keepText() {
  if (!W) return
  clearTimeout(W.wait)
  const { box } = W, text = box.value
  if (text === box.was || isExample(box) || letters(text) > MAX) return W.keeping
  box.was = text
  noteText(text)
  return W.keeping = call('draft.text', { text }).catch(sayError)
}
function drawWriteBar() {
  const n = letters(W.box.value), long = n > MAX, reading = S.draft.state === 'reading'
  W.box.readOnly = reading
  grow(W.box)
  long ? W.box.setAttribute('aria-invalid', 'true') : W.box.removeAttribute('aria-invalid')
  keepFocus(() => W.bar.replaceChildren(...[
    h('span', { class: long ? 'bad' : 'hint', role: long ? 'alert' : null }, t('write.count', { n, max: MAX }), long && ` · ${t('error.too_long')}`), h('span', { class: 'gap' }),
    reading ? [h('span', { class: 'busy', role: 'status' }, spin(), t('write.reading')), btn(t('write.stop'), () => run('read', () => call('draft.stop')), '', { id: 'read-stop' })]
      : btn(t(S.draft.state === 'none' ? 'write.read' : 'write.again'), single(readText), S.draft.state === 'ready' ? '' : 'accent', { id: 'read', disabled: long || !n }),
  ].flat()))
}
function readText() {
  return run('read', async () => {
    const text = W.box.value
    if (!text.trim()) return say(t('error.nothing'), { error: true })
    if (letters(text) > MAX) return
    clearTimeout(W.wait)
    await W.editing
    let r = await call('draft.read', { text, replace: false })
    if (r.confirm) {
      if (!await confirmAsk(t('write.replace_title', { n: r.confirm }), t('write.replace_body'), t('write.replace'), true)) return
      r = await call('draft.read', { text, replace: true })
    }
    noteText(text)
    if (W) W.box.was = text
  })
}

/** Shows the saved draft. Boxes being written in are left alone. */
function syncWrite() {
  if (!W) return
  const d = S.draft
  if (d.text !== W.box.was && (W.box !== document.activeElement || W.box.value === W.box.was || isExample(W.box))) setBox(W.box, d.text)
  drawWriteBar()
  const key = [d.state, d.by, ...d.rows.map((r) => r.row)].join()
  if (key !== W.was) { W.was = key; W.rows.clear(); W.head = h('div'); W.draft.replaceChildren(...draftParts(d)) }
  for (const r of d.rows) W.rows.get(r.row)?.sync(r)
  W.foot.hidden = d.state !== 'ready'
  if (d.state === 'ready') keepFocus(() => W.foot.replaceChildren(btn(t('write.discard'), single(() => run('apply', () => call('draft.discard'))), 'quiet', { id: 'discard-draft' }), h('span', { class: 'gap' }),
    btn(t('write.apply', { n: d.on, time: dur(d.secs) }), single(applyDraft), 'accent', { id: 'apply', disabled: !d.on })))
}
const byHand = () => btn([svg('plus', 14), t('list.add')], () => openEntry(), '', { id: 'by-hand' })
function draftParts(d) {
  if (d.state === 'none') return []
  if (d.state === 'reading') return [h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i'))]
  const dropped = d.dropped > 0 && h('p', { class: 'hint' }, t('write.dropped', { n: d.dropped }))
  if (d.state !== 'ready') return [h('div', { class: 'nothing', role: 'status' }, h('p', {}, t('write.' + d.state)), dropped, byHand())].filter(Boolean)
  return [h('h3', { role: 'status' }, t('write.found', { n: d.rows.length })), d.by === 'rules' && h('p', { class: 'warn' }, t('write.by_rules')), dropped,
    h('div', { class: 'rows' },
      h('div', { class: 'row heads', 'aria-hidden': 'true' }, h('span'), h('span', {}, t('entry.date')), h('span', {}, `${t('entry.from')} ~ ${t('entry.to')}`), h('span', {}, t('entry.length')), h('span', {}, t('entry.subject')), h('span', {}, t('entry.memo'))),
      d.rows.map((r) => { const row = draftRow(r); W.rows.set(r.row, row); return row.el }))].filter(Boolean)
}
const why = (c) => t(c.key, 'secs' in (c.vars ?? {}) ? { ...c.vars, time: dur(c.vars.secs) } : c.vars)

function draftRow({ row }) {
  const wrong = {}
  let now
  /** Changes go one after another, and "넣기" waits for the last. */
  const send = (set) => {
    const name = Object.keys(set)[0], mine = W
    return mine.editing = mine.editing.then(async () => {
      const r = await call('draft.update', { row, set })
      wrong[name] = r.wrong?.find((w) => w.field === name)?.key ?? r.wrong?.[0]?.key
      if (r.draft) { ++turn; S.draft = r.draft; if (box[name]?.value === set[name]) box[name].was = set[name] }
      if (W === mine) r.draft ? syncWrite() : marks()
    }).catch(sayError)
  }
  const input = (name, el, tidy = clean) => {
    el.setAttribute('aria-label', t('entry.' + name))
    el.addEventListener('change', () => { const value = tidy(el.value); if (value === el.was) { wrong[name] = null; el.value = value; return marks() } el.value = value; send({ [name]: value }) })
    return el
  }
  const box = {
    date: input('date', h('input', { type: 'date', max: S.today })), from: input('from', timeBox(), tidyTime), to: input('to', timeBox(), tidyTime),
    length: input('length', h('input', { type: 'text', autocomplete: 'off', title: t('dur.examples') })), memo: input('memo', h('textarea', { rows: 1, maxlength: 200, oninput: () => grow(box.memo), onkeydown: (e) => { if (e.key === 'Enter' && !composing(e)) { e.preventDefault(); box.memo.blur() } } })),
  }
  new ResizeObserver(() => grow(box.memo)).observe(box.memo)
  const on = h('input', { type: 'checkbox', onchange: () => send({ on: on.checked }) })
  const subject = picker({ label: t('entry.subject'), onpick: (s) => send({ subject: s.name ?? '' }), onmake: (name) => send({ subject: name }) })
  const note = Object.fromEntries(['date', 'hours', 'length', 'subject', 'memo', 'row'].map((k) => [k, h('div', { class: 'marks' })]))
  const marks = () => {
    const mark = (names) => [...now.checks.filter((c) => names.includes(c.field)).map((c) => h('span', { class: 'mark' }, h('b', {}, t('write.check')), ' ', why(c))), ...names.filter((n) => wrong[n]).map((n) => h('span', { class: 'bad', role: 'alert' }, t(wrong[n])))]
    const badAt = { 'bad.no_length': 'length', 'bad.length': 'length', 'bad.zero': 'length', 'bad.too_long': 'length', 'bad.future': 'hours', 'bad.time': 'hours', 'bad.date': 'date' }[now.bad] ?? 'row'
    const put = (at, ...more) => note[at].replaceChildren(...[...more, now.bad && badAt === at && h('span', { class: 'bad' }, t(now.bad))].filter(Boolean))
    put('date', ...mark(['date']))
    put('hours', now.next_day && h('span', { class: 'mark' }, t('common.next_day')), ...mark(['from', 'to']))
    put('length', ...mark(['length']))
    put('subject', now.is_new && h('span', { class: 'tag' }, t('write.new_subject')), now.restores && h('span', { class: 'mark' }, t('write.restores')), ...mark(['subject']))
    put('memo', ...mark(['memo']))
    put('row', now.there && h('span', { class: 'tag' }, t('write.there')), now.overlap > 0 && h('span', { class: 'warn' }, t('list.overlap', { time: dur(now.overlap) })), ...mark(['row']), now.quote && quote)
    for (const [k, el] of Object.entries({ ...box, subject: subject.button })) wrong[k] ? el.setAttribute('aria-invalid', 'true') : el.removeAttribute('aria-invalid')
  }
  const quote = h('details', {}, h('summary', {}, t('write.show_quote')), h('q'))
  const cell = (name, ...x) => h('div', { class: 'cell ' + name }, x, name !== 'memo' && note[name])
  const el = h('div', { class: 'row', 'data-row': row }, on, cell('date', box.date), cell('hours', h('div', { class: 'span' }, box.from, h('span', { 'aria-hidden': 'true' }, '~'), box.to)), cell('length', box.length), cell('subject', subject.el), cell('memo', box.memo, note.memo, note.row))
  return { el, wrong, sync(r) {
    now = r
    on.checked = r.on
    on.disabled = !!r.bad
    on.setAttribute('aria-label', t('write.include', { name: nameOf({ name: r.subject }) }))
    setClass(el, 'off', !r.on)
    for (const [k, b] of Object.entries(box)) if (!wrong[k]) b.was === undefined ? setBox(b, r[k] ?? '') : fill(b, r[k] ?? '')
    for (const [k, b] of Object.entries(box)) setClass(b, 'guess', r.checks.some((c) => c.field === k))
    grow(box.memo)
    subject.set({ id: r.subject_id, name: r.subject, color: r.color })
    quote.querySelector('q').textContent = r.quote ?? ''
    marks()
  } }
}
function applyDraft() {
  return run('apply', async () => {
    await W.editing
    if ([...W.rows.values()].some((r) => Object.values(r.wrong).some(Boolean))) return W.draft.querySelector('[aria-invalid]')?.focus()
    await keepText()
    const { n, secs, batch, text } = await call('draft.apply')
    // What was written after the reading is in no entry: it stays, with the panel.
    if (W) {
      if (W.box.value === W.box.was) setBox(W.box, text)
      W.box.value ? W.box.focus() : shutPanel()
    }
    say(t('write.applied', { n, time: dur(secs) }), undoable(() => run('undo', async () => { await call('draft.undo', { batch }); say(t('write.undone')) })))
  })
}

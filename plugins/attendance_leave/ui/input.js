// Putting records in: the text, the file and its columns, and the table to check before anything is saved.
const TEXT_MAX = 10000, FILE_MAX = 2 * 1024 * 1024
/** `known` is the text the server has, `kept` the load after which its answer may be believed. */
const I = { known: '', kept: 0, timer: null, bad: null, file: null, by: null }
const box = h('textarea', { id: 'text', rows: 3, spellcheck: 'false' })
const base = h('input', { id: 'base', type: 'date' })
const file = h('input', { id: 'file', type: 'file', accept: '.csv,.txt,text/csv,text/plain', class: 'unseen', tabindex: -1 })

const reading = () => S.reading?.state === 'reading'
/** Open while there is something in it, unless the person closed it. */
const inputOpen = () => U.input ?? !!(S.draft || S.reading || box.value.trim() || I.file)
const baseSent = () => isDay(base.value) ? base.value : S.today

function makeInput() {
  put('input',
    h('header', {}, h('h2', {}, t('input.title')), h('span', { id: 'text-count', class: 'hint num' })),
    h('div', { id: 'drop' }, box, h('div', { id: 'input-state', role: 'status' }),
      h('div', { class: 'acts' }, h('label', { class: 'base', title: t('input.base_hint') }, h('span', {}, t('input.base')), base, h('span', { class: 'unseen' }, t('input.base_hint'))),
        file, h('span', { id: 'input-acts', class: 'acts' }), h('span', { class: 'hint' }, t('input.to_ai')))),
    h('div', { id: 'columns' }), h('div', { id: 'draft-place' }))
  box.placeholder = t('input.placeholder')
  box.setAttribute('aria-label', t('input.label'))
  file.setAttribute('aria-label', t('input.file'))
}
// Emptied to write something else, the box stays open.
box.addEventListener('input', () => { I.bad = null; if (!box.value.trim()) U.input = true; drawInput(); keepText() })
box.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing && e.keyCode !== 229) { e.preventDefault(); read() } })
base.addEventListener('change', () => keepText())
file.addEventListener('change', () => { const f = file.files[0]; file.value = ''; if (f) openFile(f) })

/** Kept whenever the person stops for a moment. */
function keepText(ms = 600) {
  clearTimeout(I.timer)
  I.timer = setTimeout(saveText, ms)
}
async function saveText() {
  clearTimeout(I.timer)
  I.timer = null
  const text = box.value
  try { await call('input.save', { text, base: isDay(base.value) && base.value !== S.today ? base.value : null }); I.known = text; I.kept = turn } catch (e) { sayError(e) }
}
/** The text of the server comes in only when nothing here is newer. */
function takeText(mine) {
  if (I.timer || mine <= I.kept || box.value !== I.known) return
  if (S.input.text !== box.value) box.value = S.input.text
  I.known = box.value
  if (document.activeElement !== base) base.value = S.input.base ?? S.today
}

function drawInput() {
  if (!show('input', inputOpen())) return
  const busy = reading(), n = box.value.length
  box.readOnly = busy
  byId('input').classList.toggle('checking', !!S.draft)
  byId('text-count').textContent = n > TEXT_MAX * .8 ? t('input.count', { n, max: TEXT_MAX }) : ''
  byId('text-count').classList.toggle('bad', n > TEXT_MAX)
  paint('input-acts', [busy, !!S.draft, !n], () => [
    btn([svg('file', 15), t('input.file')], () => file.click(), '', { disabled: busy, title: t('input.file_hint'), 'data-id': 'pick-file' }),
    btn(t('input.read'), read, S.draft ? '' : 'accent', { id: 'read', disabled: busy || !n })])
  const r = S.reading, bad = I.bad, none = S.draft && !S.draft.rows.length && !r, table = S.draft?.by === 'table'
  paint('input-state', [r, bad, none, table], () => [
    bad && h('p', { class: 'bad' }, sayText(bad)),
    r && h('div', { class: 'state' + (r.state === 'failed' ? ' failed' : '') }, busy && spin(), h('span', {}, t('input.' + r.state, { done: r.done, total: r.total })),
      busy ? btn(t('input.stop'), () => run(() => call('read.stop')), 'small', { id: 'stop' }) : btn(t(r.state === 'failed' ? 'input.again' : 'input.resume'), () => run(() => call('read.resume')), 'small', { id: 'resume' })),
    none && h('div', { class: 'state' }, h('span', {}, t('input.nothing')), btn(t('draft.clear'), () => run(() => call('draft.clear')), 'small', { id: 'clear-draft' })),
    !none && table && h('p', { class: 'hint' }, t('input.by_table'))])
  drawColumns()
  drawDraft()
}

/** Reading again replaces the rows, so the ones that are there are asked about. */
const mayReplace = async () => !S.draft?.rows.length || confirmAsk(t('draft.clear_ask'), t('draft.clear_body'), t('draft.clear'), true)
const read = () => once('read', async () => {
  if (reading() || !box.value.trim() || !await mayReplace()) return
  clearTimeout(I.timer)
  I.timer = null
  const text = box.value
  const r = await call('read', { text, base: baseSent() })
  if (!r.bad) { I.known = text; I.kept = turn; I.file = null; U.applied = null }
  I.bad = r.bad ? r.bad.text : null
  await load()
})

// ---------- a file ----------
const toBase64 = (f) => new Promise((resolve, reject) => { const r = new FileReader(); r.onload = () => resolve(r.result.slice(r.result.indexOf(',') + 1)); r.onerror = () => reject(r.error); r.readAsDataURL(f) })
const openFile = (f) => once('file', async () => {
  if (reading()) return say(t('error.busy'), { error: true })
  U.input = true
  I.file = null
  I.bad = !/\.(csv|txt)$/i.test(f.name) ? { key: 'bad.file_kind' } : f.size > FILE_MAX ? { key: 'bad.file_big', vars: { n: Math.ceil((f.size - FILE_MAX) / 1024) } } : null
  if (I.bad) return drawInput()
  await sendFile({ name: f.name, data: await toBase64(f) })
})
async function sendFile(what, map) {
  if (!await mayReplace()) return
  const r = await call('read.file', { ...what, base: baseSent(), ...(map && { map }) })
  I.bad = r.bad?.file ?? r.bad?.map ?? null
  if (r.by === 'text') addText(r.text)
  if (r.by === 'columns') I.file = { ...what, head: r.head, rows: r.rows, n: r.n, first: false, map: guessColumns(r.rows) }
  if (r.by === 'table') { I.file = null; U.applied = null }
  await load()
}
/** The text of a file goes under what is there. Only the sample gives way to it. */
function addText(text) {
  const had = S.input.sample && box.value === S.input.text ? '' : box.value.trimEnd()
  box.value = had && had !== text.trimEnd() ? `${had}\n\n${text}` : text
  box.scrollTop = box.scrollHeight
  keepText(0)
  box.focus()
}
addEventListener('dragover', (e) => { if (S && !P && e.dataTransfer?.types.includes('Files')) { e.preventDefault(); byId('app').classList.add('dropping') } })
addEventListener('dragleave', (e) => { if (!e.relatedTarget) byId('app').classList.remove('dropping') })
addEventListener('drop', (e) => {
  if (!e.dataTransfer?.files.length) return
  e.preventDefault()
  byId('app').classList.remove('dropping')
  if (S && !P) { openTab('month'); openFile(e.dataTransfer.files[0]) }
})

const COLUMNS = ['name', 'day', 'came', 'went', 'rest', 'note']
/** What each column looks like, for a first choice. */
function guessColumns(rows) {
  const map = Object.fromEntries(COLUMNS.map((k) => [k, null])), take = (k, i) => { if (map[k] === null) map[k] = i }
  for (let i = 0; i < (rows[0]?.length ?? 0); i++) {
    const all = rows.map((r) => (r[i] ?? '').trim()).filter(Boolean)
    if (!all.length) continue
    if (all.every((x) => /^\d{4}[-./]?\d\d?[-./]?\d\d?$|^\d\d?[-./]\d\d?([-./]\d{4})?$/.test(x))) take('day', i)
    else if (all.every((x) => /\d\d?:\d\d/.test(x))) map.came === null ? take('came', i) : take('went', i)
    else if (all.every((x) => !/\d{2}/.test(x) && x.length < 40)) take('name', i)
  }
  return map
}
function drawColumns() {
  const f = I.file
  if (!f) { delete painted.columns; return put('columns') }
  const of = (i) => COLUMNS.find((k) => f.map[k] === i) ?? ''
  paint('columns', [f.map, f.first, f.name, f.head], () => [
    h('h3', {}, t('columns.title')), h('p', { class: 'hint' }, `${f.name} · ${t('columns.body', { n: f.n })}`),
    h('div', { class: 'scroll' }, h('table', { class: 'table' },
      h('thead', {}, h('tr', {}, f.head.map((_, i) => h('th', {}, select(of(i), [['', t('columns.unused')], ...COLUMNS.map((k) => [k, t('columns.' + k)])], (v) => {
        for (const k of COLUMNS) if (f.map[k] === i) f.map[k] = null
        if (v) f.map[v] = i
        drawColumns()
      }, { 'aria-label': t('columns.column', { n: i + 1 }), 'data-id': 'col' + i }))))),
      h('tbody', {}, [f.head, ...f.rows].slice(0, 6).map((r, i) => h('tr', { class: !i && !f.first ? 'dim' : '' }, f.head.map((_, k) => h('td', {}, r[k] ?? ''))))))),
    h('div', { class: 'acts' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: f.first, 'data-id': 'col-first', onchange: (e) => { f.first = e.target.checked; drawColumns() } }), t('columns.first')), gap(),
      btn(t('common.cancel'), () => { I.file = null; I.bad = null; draw() }, 'quiet', { 'data-id': 'col-no' }),
      btn(t('columns.use'), () => once('file', () => sendFile({ name: f.name, data: f.data }, { ...f.map, first: f.first })), 'accent', { id: 'use-columns' })),
  ])
}

// ---------- the table to check ----------
/** `at` the order of the rows: a corrected row stays where it is. `late` what was typed and not sent yet. */
const D = { rows: new Map(), at: [], open: new Set(), late: new Map(), timer: null, max: 60, same: false, joined: {} }
function drawDraft() {
  const d = S.draft
  if (!d?.rows.length) {
    if (byId('draft')) put('draft-place')
    D.rows.clear(); D.open.clear(); D.late.clear()
    Object.assign(D, { at: [], max: 60, same: false, joined: {} })
    return
  }
  if (!byId('draft')) {
    for (const k of ['draft-head', 'draft-links', 'draft-foot', 'draft-more']) delete painted[k]
    put('draft-place', h('div', { id: 'draft' }, h('div', { id: 'draft-head' }), h('div', { id: 'draft-links' }), h('ul', { id: 'draft-rows' }), h('div', { id: 'draft-more' }), h('footer', { id: 'draft-foot' })))
  }
  const byRow = new Map(d.rows.map((r) => [r.id, r]))
  for (const id of D.late.keys()) if (!byRow.has(id)) D.late.delete(id)
  D.at = D.at.filter((id) => byRow.has(id))
  const fresh = d.rows.filter((r) => !D.at.includes(r.id))
  D.at.push(...fresh.filter((r) => r.state === 'fix').map((r) => r.id), ...fresh.filter((r) => r.state !== 'fix').map((r) => r.id))
  const rows = D.at.map((id) => byRow.get(id)), same = rows.filter((r) => r.state === 'same' && !D.open.has(r.id))
  const seen = rows.filter((r) => D.same || !same.includes(r)), n = d.rows.filter((r) => r.on && r.state !== 'fix').length

  paint('draft-head', [d.dropped, d.full], () => [h('h3', {}, t('draft.title')), h('p', { class: 'hint' }, t('draft.hint')), d.dropped > 0 && h('p', { class: 'hint' }, t('draft.dropped', { n: d.dropped })), d.full && h('p', { class: 'warn' }, t('draft.full'))])
  drawLinks([...new Set(d.rows.filter((r) => !r.staff && !r.joined && r.who).map((r) => r.who))])

  const list = byId('draft-rows'), shown = seen.slice(0, D.max)
  for (const [id, row] of D.rows) if (!shown.some((r) => r.id === id)) { row.el.remove(); D.rows.delete(id); D.open.delete(id) }
  shown.forEach((r, i) => {
    if (!D.rows.has(r.id)) D.rows.set(r.id, draftRow())
    const row = D.rows.get(r.id)
    row.update(r)
    if (list.children[i] !== row.el) list.insertBefore(row.el, list.children[i] ?? null)
  })
  paint('draft-more', [seen.length - shown.length, same.length, D.same], () => [
    seen.length > shown.length && moreBtn(seen.length - shown.length, () => { D.max += 200; drawDraft() }, 'rows-more'),
    same.length > 0 && btn([h('span', { class: 'turn' + (D.same ? ' on' : '') }, svg('right', 14)), t('draft.same', { n: same.length })], () => { D.same = !D.same; drawDraft() }, 'quiet small', { 'data-id': 'rows-same', 'aria-expanded': String(D.same) })])
  paint('draft-foot', [n, reading()], () => [btn(t('draft.clear'), clearDraft, 'quiet', { id: 'clear-draft' }), gap(), btn(t('draft.apply', { n }), applyDraft, 'accent', { id: 'apply', disabled: !n || reading() })])
}
/** Names nobody has: one answer goes to every row with that name. */
function drawLinks(names) {
  paint('draft-links', [names, S.staff.map((s) => [s.id, s.name]), Object.keys(D.joined).filter((k) => D.joined[k] !== undefined)], () => names.map((who) => {
    const asNew = who in D.joined || !S.staff.length
    const send = (v) => run(() => call('draft.link', { who, ...v }))
    const joined = h('input', { type: 'date', value: D.joined[who] ?? '', 'aria-label': t('draft.link_joined', { name: who }), 'data-id': 'joined-' + who, oninput: (e) => { D.joined[who] = e.target.value } })
    return h('div', { class: 'linkrow', 'data-id': 'who-' + who }, h('b', {}, t(asNew ? 'draft.link_joined' : 'draft.link', { name: who })),
      asNew ? [joined, btn(t('draft.link_new'), () => isDay(joined.value) ? send({ joined: joined.value }) : joined.focus(), 'small', { 'data-id': 'new-' + who }), S.staff.length > 0 && btn(t('common.cancel'), () => { delete D.joined[who]; drawDraft() }, 'quiet small')]
        : [select('', [['', t('draft.link_pick')], ...S.staff.map((s) => [s.id, s.name])], (v) => v && send({ staff: Number(v) }), { 'aria-label': t('draft.link', { name: who }), 'data-id': 'link-' + who }),
          btn(t('draft.link_new'), () => { D.joined[who] = ''; drawDraft(); byId('draft-links').querySelector(`[data-id="${CSS.escape('joined-' + who)}"]`)?.focus() }, 'small', { 'data-id': 'asnew-' + who })])
  }))
}

const spanText = (came, went, next) => t('common.to', { from: came ?? t('draft.empty_time'), to: went ? (next ? `${went} ${t('common.next_day_short')}` : went) : t('draft.empty_time') })
/** One row: what will happen, and under it the fields once it is pressed. */
function draftRow() {
  let r, seen = '', form = null
  const what = h('div', { class: 'what' }), under = h('div', { class: 'under' })
  const el = h('li', {}, what, under)
  const open = (name) => {
    if (D.open.has(r.id) && !name) D.open.delete(r.id); else D.open.add(r.id)
    fill()
    if (D.open.has(r.id)) (form.el.querySelector(`[data-field="${name}"]`) ?? form.el.querySelector('select')).focus()
  }
  const cell = (cls, name, content) => h('button', { type: 'button', class: 'part ' + cls, onclick: () => open(name), 'data-id': `${r.id}-${cls}` }, content)
  function times() {
    if (r.kind === 'leave') return [h('b', {}, kindText({ kind: r.leave_kind, label: r.label })), r.before != null && h('span', {}, t('draft.balance', { before: comma(r.before), after: comma(r.after) }))]
    const to = r.after ?? r
    const was = r.was && r.state !== 'same' && spanText(r.was.came, r.was.went, r.was.next)
    return [was && [h('span', { class: 'was' }, was), h('span', { 'aria-hidden': 'true' }, ' → ')], h('b', { class: 'num' }, spanText(to.came, to.went, to.next))]
  }
  function fill() {
    const now = JSON.stringify([r, D.open.has(r.id), staffOf(r.staff)?.name])
    if (now === seen) return
    seen = now
    const at = what.contains(document.activeElement) ? handle(document.activeElement) : null
    const name = staffOf(r.staff)?.name ?? r.who, bad = Object.entries(r.problems ?? {}).filter(([k]) => k !== 'staff' || r.staff || !r.who)
    el.className = 'draft-row' + (r.state === 'fix' ? ' fix' : r.on ? '' : ' off')
    el.dataset.row = r.id
    el.dataset.id = 'draft' + r.id
    what.replaceChildren(
      h('input', { type: 'checkbox', checked: r.on && r.state !== 'fix', disabled: r.state === 'fix', 'data-id': r.id + '-on', 'aria-label': t('draft.include', { name }), onchange: (e) => { seen = ''; run(() => call('draft.set', { id: r.id, set: { on: e.target.checked } })) } }),
      cell('who', 'staff', [name || t('draft.who'), r.joined && !r.staff && tag(t('draft.new_person'))]),
      cell('when', r.kind === 'leave' ? 'from' : 'day', r.kind === 'leave' ? daysText(r.from, r.to) : isDay(r.day) ? dayText(r.day) : r.day || t('common.none')),
      cell('times', r.kind === 'leave' ? 'leave_kind' : !r.came || (r.was && r.was.came) ? 'went' : 'came', times()),
      h('span', { class: 'result' }, tag(t('draft.state_' + r.state), r.state)),
      icoBtn('x', t('draft.drop'), () => run(() => call('draft.drop', { ids: [r.id] })), { 'data-id': r.id + '-x' }))
    under.replaceChildren(...[
      bad.length > 0 && h('p', { class: 'bad' }, bad.map(([, s]) => sayText(s)).join(' ')),
      r.quote && h('p', { class: 'quote' }, h('span', { class: 'unseen' }, t('draft.quote') + ': '), h('q', {}, r.quote)),
      r.reason && h('p', { class: 'hint' }, `${t('leave.reason')}: ${r.reason}`),
      r.kind === 'record' && (r.rest != null || r.note) && h('p', { class: 'hint' }, [r.rest != null && `${t('record.rest')} ${comma(r.rest)}`, r.note].filter(Boolean).join(' · ')),
    ].filter(Boolean))
    if (!D.open.has(r.id)) { form?.el.remove(); form = null } else {
      if (form?.kind !== r.kind || form.leave !== r.leave_kind) { const held = form?.el.contains(document.activeElement) && document.activeElement.dataset.field; form?.el.remove(); form = draftForm(r); el.append(form.el); if (held) form.el.querySelector(`[data-field="${held}"]`)?.focus() }
      form.update(r)
    }
    if (at) what.querySelector(at)?.focus({ preventScroll: true })
  }
  return { el, update(next) { r = { ...next, ...(D.late.get(next.id)) }; fill() } }
}
/** Every field of a row. What a person is typing is not written over by an answer of the server. */
function draftForm(r) {
  const id = r.id, state = { ...r, came: r.came ?? '', went: r.went ?? '', rest: r.rest ?? '', next: !!r.next }
  const set = (patch, ms = 0) => { D.late.set(id, { ...D.late.get(id), ...patch }); clearTimeout(D.timer); D.timer = setTimeout(sendLate, ms) }
  const text = (name, type = 'text', extra = {}) => input(state, name, type, { ...extra, oninput: (e) => set({ [name]: type === 'number' ? (e.target.value === '' ? null : Number(e.target.value)) : e.target.value || null }, 400) })
  const day = (name) => h('input', { type: 'date', value: state[name] ?? '', onchange: (e) => set({ [name]: e.target.value || null }) })
  const people = [...(r.staff ? [] : [['', r.joined ? `${r.who} (${t('draft.new_person')})` : t('draft.link_pick')]]), ...S.staff.map((s) => [s.id, s.name])]
  const half = r.leave_kind === 'am' || r.leave_kind === 'pm'
  const el = h('div', { class: 'draft-form', oninput: clearBad },
    field('kind', t('draft.type'), select(r.kind, [['record', t('draft.record')], ['leave', t('draft.leave')]], (v) => set({ kind: v }))),
    field('staff', t('draft.who'), select(r.staff ?? '', people, (v) => v && set({ staff: Number(v) }))),
    r.kind === 'record' ? [
      field('day', t('person.day'), day('day')),
      timeFields(state, { was: r.was, changed: () => set({ came: timeSent(state.came), went: timeSent(state.went), next: !!state.went && state.next }) }).map((x) => { x.querySelectorAll('[id]').forEach((i) => { i.id += id }); x.querySelector('label.name').htmlFor += id; return x }),
      field('rest', t('record.rest'), text('rest', 'number', { min: 0, inputmode: 'numeric' })),
      field('note', t('record.note'), text('note', 'text', { maxlength: 200 })),
    ] : [
      field('leave_kind', t('leave.kind'), select(r.leave_kind, ['annual', 'am', 'pm', 'other'].map((k) => [k, t('kind.' + k)]), (v) => set({ leave_kind: v, ...((v === 'am' || v === 'pm') && { to: state.from }) }))),
      r.leave_kind === 'other' && field('label', t('leave.label'), text('label', 'text', { maxlength: 40, placeholder: t('leave.label_hint') })),
      field('from', t(half ? 'leave.day' : 'leave.from'), h('input', { type: 'date', value: state.from ?? '', onchange: (e) => { state.from = e.target.value; set({ from: e.target.value || null, ...(half && { to: e.target.value || null }) }) } })),
      !half && field('to', t('leave.to'), day('to')),
      field('reason', t('leave.reason'), text('reason', 'text', { maxlength: 200 })),
    ])
  return { el, kind: r.kind, leave: r.leave_kind, update(next) {
    for (const s of el.querySelectorAll('[data-bad]')) { const b = next.problems?.[s.dataset.bad]; s.textContent = sayText(b); s.hidden = !b }
    for (const c of el.querySelectorAll('[data-field]')) {
      const name = c.dataset.field
      next.problems?.[name] ? c.setAttribute('aria-invalid', 'true') : c.removeAttribute('aria-invalid')
      if (c === document.activeElement || D.late.has(id)) continue
      if (c.type === 'checkbox') c.checked = !!next[name]; else if (c.value !== String(next[name] ?? '')) c.value = next[name] ?? ''
      if (name in state) state[name] = next[name] ?? (name === 'next' ? false : '')
    }
  } }
}
/** Sends what was typed. What could not be sent stays typed, and the answer is false. */
const sendLate = () => doing(async () => {
  clearTimeout(D.timer)
  if (!D.late.size) return true
  let ok = true
  try {
    for (const [id, set] of [...D.late]) {
      await call('draft.set', { id, set })
      if (D.late.get(id) === set) D.late.delete(id)
    }
  } catch (e) { ok = false; sayError(e) }
  await load()
  return ok
})
async function clearDraft() {
  if (!await confirmAsk(t('draft.clear_ask'), t('draft.clear_body'), t('draft.clear'), true)) return
  D.late.clear()
  await run(() => call('draft.clear'))
}
const applyDraft = () => once('apply', async () => {
  document.activeElement?.blur()
  sendLate()
  // What was typed or ticked just before is part of the table that goes in. When it could not be saved, nothing goes in.
  while (works.size) if ((await Promise.all(works)).includes(false)) return
  // The server clears the text only when the rows are from it, so it has to know the last one.
  if (I.timer) await saveText()
  await doing(async () => {
    try { Object.assign(U, { applied: await call('draft.apply', { stamp: S.draft?.stamp }), noUndo: false, input: null }) } finally { await load() }
  })
  byId('applied').scrollIntoView({ block: 'nearest' })
})

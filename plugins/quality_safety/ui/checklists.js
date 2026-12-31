// Checklists: the list, making one (empty, from a ready one, by the AI) and the editor.
const CHECKLISTS_FIRST = { q: '', sort: 'updated', archived: false }
SCREENS.checklists = {
  nav: 'checklists',
  load: () => { const k = kept('checklists', CHECKLISTS_FIRST); return call('list', { kind: 'checklist', q: k.q, sort: k.sort, f: { archived: k.archived }, offset: 0, limit: limitsOf('checklists').limit }) },
  draw(d) {
    const k = kept('checklists', CHECKLISTS_FIRST)
    const set = (key) => (v) => { k[key] = v; keep('checklists'); reread() }
    const top = h('div', { class: 'top' }, h('h1', {}, t('nav.checklists')), gap(), btn(t('checklist.by_ai'), () => aiChecklist(), 'soft', { icon: 'sparkles', id: 'checklist-ai' }), btn(t('checklist.new'), () => newChecklist(), 'go', { icon: 'plus', id: 'checklist-new' }))
    if (!d.counts.all && !k.q && !k.archived) return h('div', { class: 'wrap' }, top, h('div', { class: 'empty' }, svg('clipboard-list', 30), h('h2', {}, t('checklist.none')), h('p', {}, t('checklist.none_body')), h('div', { class: 'bar' }, btn(t('checklist.from_ready'), () => readyChecklist(), ''), btn(t('checklist.blank'), () => go('checklist', {}), '')), link(t('inspect.archived_show'), () => set('archived')(true))))
    return h('div', { class: 'wrap' }, top,
      h('div', { class: 'filters' }, searchBox(k.q, set('q'), t('checklist.search'), 'checklist-search'), select(k.sort, ['updated', 'title'].map((s) => [s, t(`inspect.sort_${s}`)]), set('sort'), { class: 'filter tail', 'aria-label': t('common.sort') }), moreBtn(() => [[t(k.archived ? 'inspect.archived_hide' : 'inspect.archived_show'), () => set('archived')(!k.archived), { icon: 'archive' }]])),
      k.archived && strip('', 'archive', t('inspect.archived_on'), btn(t('inspect.archived_hide'), () => set('archived')(false), 'small')),
      d.rows.length ? h('div', { class: 'tablebox' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, tickAll('checklist', d.rows)), ['kind.checklist', 'checklist.count', 'checklist.used', 'inspect.updated'].map((x) => h('th', {}, t(x))), h('th', {}, h('span', { class: 'sr' }, t('common.more'))))),
        h('tbody', {}, d.rows.map((r) => h('tr', { 'data-id': `checklist-${r.id}`, 'aria-selected': PICKED.checklist.has(r.id) }, h('td', {}, tick('checklist', r)),
          h('td', { class: 'main' }, link(r.title, () => open('checklist', r.id)), h('span', { class: 'sub', style: 'display:flex;gap:6px;align-items:center' }, r.description && h('span', { class: 'clip' }, r.description), r.approval && pill(t('checklist.approval_short'), '', 'shield-check'), samplePill(r))),
          h('td', { class: 'num' }, comma(r.items)), h('td', { class: 'num' }, t('checklist.times', { n: r.used })), h('td', { class: 'num nowrap' }, day(r.updated)),
          h('td', { class: 'r nowrap' }, !r.archived && btn(t('inspect.start'), () => beginInspection({ checklist: r.id }), 'small'), ' ', moreBtn(() => checklistMenu(r))))))))
        : h('div', { class: 'empty' }, h('p', {}, t('common.no_match'))),
      moreRows(d, limitsOf('checklists')),
      manyBar('checklist', (ids) => [btn(t(k.archived ? 'common.restore' : 'common.archive'), () => archiveChecklists(ids, !k.archived), 'small', { icon: k.archived ? 'archive-restore' : 'archive' }), btn(t('common.delete'), () => deleteChecklists(ids), 'small danger', { icon: 'trash-2' })]))
  },
  left() { PICKED.checklist.clear(); limitsOf('checklists').limit = PAGE },
}
const archiveChecklists = (ids, on) => forMany('checklist', 'checklist.archive', ids, { on }, { said: t(on ? 'common.archived' : 'common.restored'), undo: () => change('checklist.archive', { ids, on: !on }) })
const deleteChecklists = async (ids) => !!(await confirmAsk(t('checklist.delete_ask', { n: ids.length }), t('checklist.delete_body'), t('common.delete'), true) && await forMany('checklist', 'checklist.delete', ids, {}, { said: t('common.deleted'), reload: U.at.name === 'checklists' }))
const checklistMenu = (r) => [
  [t('common.edit'), () => open('checklist', r.id), { icon: 'pencil' }],
  [t('common.copy'), () => copyChecklist({ id: r.id }), { icon: 'copy' }],
  [t(r.archived ? 'common.restore' : 'common.archive'), () => archiveChecklists([r.id], !r.archived), { icon: r.archived ? 'archive-restore' : 'archive' }],
  [t('common.delete'), async () => { if (await deleteChecklists([r.id]) && U.at.name === 'checklist') go('checklists', {}, { asked: true }) }, { icon: 'trash-2', danger: true }],
]
async function copyChecklist(what) { const r = await change('checklist.copy', what, { reload: false, said: t('did.copied') }); if (r) go('checklist', { id: r.record.id }) }

// ---------- making one ----------
async function newChecklist() {
  const pick = (icon, title, about, what, id) => h('button', { type: 'button', class: 'pick', id, onclick: what }, svg(icon, 20), h('span', { class: 'strong' }, title), h('span', { class: 'sub' }, about))
  if (OPEN.modal && !await OPEN.modal.close()) return
  modal({ title: t('checklist.new'), size: 'wide', body: h('div', { class: 'picks' },
    pick('clipboard-list', t('checklist.blank'), t('checklist.blank_about'), () => go('checklist', {}), 'new-blank'),
    pick('layers', t('checklist.from_ready'), t('checklist.ready_about'), () => readyChecklist(), 'new-ready'),
    pick('sparkles', t('checklist.by_ai'), t('checklist.ai_about'), () => aiChecklist(), 'new-ai')) })
}
/** The ready ones, each with a look inside before it is copied. */
async function readyChecklist() {
  const m = modal({ title: t('checklist.from_ready'), size: 'wide', body: h('div', { class: 'waiting' }, spin(), t('inspect.reading')) })
  const fail = (e, again) => { if (OPEN.modal === m) m.draw(strip('risk', 'circle-alert', errorText(e), btn(t('common.retry'), again, 'small'))) }
  const list = async () => {
    m.foot()
    try {
      const { rows } = await call('ready')
      if (OPEN.modal !== m) return
      m.draw(['quality', 'safety'].map((g) => h('section', { style: 'margin-bottom:14px' }, h('h3', { style: 'margin-bottom:8px' }, t(`checklist.group_${g}`)), h('div', { class: 'picks' }, rows.filter((r) => r.group === g).map((r) => readyPick(r, () => look(r)))))))
    } catch (e) { fail(e, list) }
  }
  const look = async (r) => {
    try {
      const { form } = await call('ready.get', { key: r.key })
      if (OPEN.modal !== m) return
      m.draw(h('h2', {}, r.name), h('p', { class: 'sub', style: 'margin-bottom:8px' }, form.description || r.about), formOutline(form))
      m.foot(btn(t('common.back'), list, 'quiet', { icon: 'chevron-left' }), gap(), btn(t('checklist.take'), () => copyChecklist({ key: r.key }), 'go', { id: 'modal-go' }))
    } catch (e) { fail(e, () => look(r)) }
  }
  list()
}
const formOutline = (form) => h('div', {}, form.cover?.length > 0 && h('section', { class: 'outlined' }, h('h3', {}, t('answer.cover')), form.cover.map((i) => h('div', { class: 'line' }, h('span', { class: 'what' }, i.ask), sub(t(`edit.type_${i.type}`))))),
  sectionsOf(form).map(({ page, section }) => h('section', { class: 'outlined' }, h('h3', {}, section.title || page.title), section.items.map((i) => h('div', { class: 'line' }, h('span', { class: `what${i.must ? ' must' : ''}` }, i.ask), sub(t(`edit.type_${i.type}`)))))))
const readFile = (file) => new Promise((done, fail) => { const r = new FileReader(); r.onload = () => done(String(r.result).split(',')[1] ?? ''); r.onerror = () => fail(new Error('error.unread')); r.readAsDataURL(file) })
/** A checklist from words, a pasted form or a file. Nothing is kept until the person saves it in the editor. */
function aiChecklist() {
  let text = ''; let file = null; let job = null
  const write = (error = null) => {
    job = null
    const box = h('textarea', { id: 'checklist-text', rows: 7, maxlength: 20000, value: text, placeholder: t('checklist.ai_example'), oninput: () => { text = box.value; ready() } })
    const picked = h('div', { class: 'bar' })
    const ok = btn(t('checklist.ai_make'), read, 'go', { id: 'modal-go', icon: 'sparkles' })
    const ready = () => { ok.disabled = !text.trim() && !file }
    const take = (f) => { if (!f) return; if (f.size > 20 * 1024 * 1024) return sayError(new Error('error.file_big')); file = f; shown() }
    const input = h('input', { type: 'file', hidden: true, accept: '.csv,.xlsx,.pdf,.txt,image/*', onchange: () => take(input.files[0]) })
    const shown = () => { picked.replaceChildren(file ? h('span', { class: 'pill' }, svg('paperclip', 12), file.name, h('button', { type: 'button', class: 'link', 'aria-label': `${t('common.remove')}: ${file.name}`, onclick: () => { file = null; shown() } }, svg('x', 12))) : btn(t('checklist.ai_file'), () => input.click(), 'small', { icon: 'paperclip' }), sub(t('checklist.ai_kinds')), input); ready() }
    const body = h('div', { class: 'stack' }, field(t('checklist.ai_label'), box), picked, h('p', { class: 'hint' }, t('checklist.sent')), error && h('p', { class: 'badline', role: 'alert' }, error))
    body.addEventListener('dragover', (e) => { e.preventDefault(); body.classList.add('dropping') }); body.addEventListener('dragleave', () => body.classList.remove('dropping'))
    body.addEventListener('drop', (e) => { e.preventDefault(); body.classList.remove('dropping'); take(e.dataTransfer.files[0]) })
    body.addEventListener('paste', (e) => { const f = e.clipboardData?.files?.[0]; if (f) { e.preventDefault(); take(f) } })
    m.draw(body); shown()
    m.foot(btn(t('common.cancel'), () => m.close(), 'quiet'), ok)
    box.focus()
  }
  const read = async () => {
    let mine = null
    m.draw(h('div', { class: 'stack' }, waitingLine(t('checklist.ai_wait'), () => { mine?.stop(); write() }))); m.foot()
    try {
      const sent = file ? { name: file.name, data: await readFile(file) } : null
      mine = job = askAi('ai.checklist', { ...(text.trim() ? { text } : {}), ...(sent ? { file: sent } : {}) })
      const got = await mine.answer
      if (!got || OPEN.modal !== m || job !== mine) return
      m.close(true)
      go('checklist', { draft: got })
    } catch (e) { if (OPEN.modal === m) write(errorText(e)) }
  }
  const m = modal({ title: t('checklist.by_ai'), dirty: () => !!(text.trim() || file), onclose: () => job?.stop() })
  write()
}

// ---------- the editor ----------
const TYPE_ICON = { choice: 'circle-check', multi: 'list-checks', check: 'check', text: 'pen-line', number: 'gauge', slider: 'sliders-horizontal', date: 'calendar', signature: 'clipboard-pen', photo: 'camera', measure: 'ruler' }
const COLORS = ['green', 'red', 'blue', 'yellow', 'gray']
const LEAST = 1; const MOST = 200; const DEEPEST = 3
let EDIT = null
const madeIds = (form) => { let n = 0; for (const x of JSON.stringify(form).matchAll(/"id":"[a-z]+(\d+)"/g)) n = Math.max(n, Number(x[1])); return () => ++n }
const yesNo = () => [{ id: 'y', text: t('common.yes'), score: 1, color: 'green', flag: false, na: false }, { id: 'n', text: t('common.no'), score: 0, color: 'red', flag: true, na: false }, { id: 'x', text: t('common.na'), score: 0, color: 'blue', flag: false, na: true }]
const blankItem = (id, type = 'choice') => ({ id, ask: '', type, must: false, help: '', options: ['choice', 'multi'].includes(type) ? yesNo() : [], score: 0, scored: false, range: type === 'slider' ? { min: 0, max: 10, step: 1 } : null, spec: null, samples: 1, stock: false, rules: [] })
const snapshot = () => JSON.stringify([EDIT.title, EDIT.form])
const isDirty = () => !!EDIT && snapshot() !== EDIT.was
function beginEdit(rec, args) {
  const from = rec ?? args.draft
  const form = structuredClone(from?.form ?? { description: '', approval: false, cover: [], pages: [{ id: 'p1', title: t('edit.first_page'), sections: [{ id: 's2', title: t('edit.first_part'), gate: false, items: [] }] }] })
  EDIT = { args, id: rec?.id ?? null, rev: rec?.rev, title: from?.title ?? '', form, sel: null, draft: args.draft ?? null, trial: null, bad: null, used: rec?.used ?? 0, at: null }
  EDIT.next = madeIds(form)
  if (!rec && !args.draft) { const first = blankItem(`i${EDIT.next()}`); form.pages[0].sections[0].items.push(first); EDIT.sel = first.id }
  EDIT.sel ??= form.pages[0]?.sections[0]?.items[0]?.id ?? null
  EDIT.was = args.draft ? '' : snapshot()
}
SCREENS.checklist = {
  nav: 'checklists',
  load: ({ id }) => id ? call('get', { kind: 'checklist', id }) : Promise.resolve(null),
  draw(rec, args) {
    if (EDIT?.args !== args || (rec && rec.rev !== EDIT.rev && !isDirty())) beginEdit(rec, args)
    if (EDIT.trial) { EDIT.trial.box ??= h('div', {}, h('div', { class: 'wrap', style: 'padding-bottom:0' }, strip('', 'eye', t('edit.trial_on'), btn(t('edit.trial_end'), endTrial, 'small'))), answerView(EDIT.trial.record(), { trial: EDIT.trial.act })); return EDIT.trial.box }
    return editorView(rec)
  },
  dirty: () => isDirty(),
  left() { EDIT = null; if (ANS) leaveAnswers() },
}
const redrawEditor = () => drawAround(drawPage)
function beginTrial() {
  if (!questions(EDIT.form).length) return say(t('edit.need_item'), { error: true })
  EDIT.trial = trialRun(EDIT.title, structuredClone(EDIT.form)); drawPage(); byId('page').scrollTo(0, 0)
}
function endTrial() { EDIT.trial = null; ANS = null; drawPage(); byId('page').scrollTo(0, 0) }
/** Where a question is: the list it stands in, its place there, and how deep. */
function placeOf(id) {
  let found = null
  const look = (list, depth, parent, section) => list?.forEach((item, at) => { if (item.id === id) found = { item, list, at, depth, parent, section }; item.rules?.forEach((r) => look(r.items, depth + 1, item, section)) })
  look(EDIT.form.cover, 0, null, null)
  sectionsOf(EDIT.form).forEach(({ section }) => look(section.items, 0, null, section))
  return found
}
const heightOf = (item) => Math.max(0, ...(item.rules ?? []).flatMap((r) => (r.items ?? []).map((x) => 1 + heightOf(x))))
/** Top lists in the order they stand in: a question moves on to the next one at the end of its own. */
const topLists = () => [EDIT.form.cover ??= [], ...sectionsOf(EDIT.form).map((x) => x.section.items)]
function shift(id, by) {
  const p = placeOf(id); const to = p.at + by
  if (to >= 0 && to < p.list.length) { p.list.splice(p.at, 1); p.list.splice(to, 0, p.item) } else if (!p.depth) {
    const lists = topLists(); const other = lists[lists.indexOf(p.list) + by]
    if (!other) return
    p.list.splice(p.at, 1); by < 0 ? other.push(p.item) : other.unshift(p.item)
  }
  redrawEditor()
}
const canShift = (id, by) => { const p = placeOf(id); const to = p.at + by; if (to >= 0 && to < p.list.length) return true; const lists = topLists(); return !p.depth && !!lists[lists.indexOf(p.list) + by] }
function swap(list, x, by) { const at = list.indexOf(x); list.splice(at, 1); list.splice(at + by, 0, x); redrawEditor() }
/** Takes something out and offers it back. */
function takeOut(words, what) {
  const before = structuredClone(EDIT.form); const mine = EDIT; const sel = EDIT.sel
  what(); redrawEditor()
  say(words, { act: [t('common.undo'), () => { if (EDIT === mine) { EDIT.form = before; EDIT.sel = sel; redrawEditor() } }] })
}
function removeItem(id) {
  const { list, at, parent } = placeOf(id)
  takeOut(t('edit.item_out'), () => { list.splice(at, 1); EDIT.sel = (list[at] ?? list[at - 1] ?? parent)?.id ?? null })
}
function addItem(list = null, at = null) {
  if (questions(EDIT.form).length >= MOST) return sayError(new Error('error.many'))
  const item = blankItem(`i${EDIT.next()}`)
  const p = !list && EDIT.sel && placeOf(EDIT.sel)
  if (list) list.splice(at ?? list.length, 0, item)
  else if (p) p.list.splice(p.at + 1, 0, item)
  else { if (!sectionsOf(EDIT.form).length) addPage(false); sectionsOf(EDIT.form).at(-1).section.items.push(item) }
  selectItem(item.id, true)
}
function addSection(page, after = null) {
  const s = { id: `s${EDIT.next()}`, title: '', gate: false, items: [] }
  page.sections.splice(after ? page.sections.indexOf(after) + 1 : page.sections.length, 0, s)
  redrawEditor(); rename(s)
}
function addPage(ask = true) {
  const p = { id: `p${EDIT.next()}`, title: t('edit.page_n', { n: EDIT.form.pages.length + 1 }), sections: [{ id: `s${EDIT.next()}`, title: t('edit.first_part'), gate: false, items: [] }] }
  EDIT.form.pages.push(p)
  if (ask) { redrawEditor(); rename(p) }
}
function selectItem(id, focus = false) {
  EDIT.sel = id; redrawEditor()
  byId(`e-${id}`)?.scrollIntoView({ block: 'nearest' })
  if (focus) byId('setting-ask')?.focus()
}
/** Writes a name in the place it stands. `thing` has `title` or `ask`. */
function rename(thing) {
  const key = 'ask' in thing ? 'ask' : 'title'; const at = document.querySelector(`[data-name="${thing.id}"]`)
  if (!at) return
  let done = false
  const end = (keepIt) => { if (done) return; done = true; if (keepIt) thing[key] = box.value.trim(); redrawEditor() }
  const box = h('input', { type: 'text', value: thing[key], maxlength: key === 'ask' ? 1000 : 200, 'aria-label': t('field.title'), onblur: () => end(true), onclick: (e) => e.stopPropagation(), onkeydown: (e) => { if (e.isComposing) return; if (e.key === 'Enter') { e.preventDefault(); end(true) } else if (e.key === 'Escape') { e.stopPropagation(); end(false) } } })
  at.replaceWith(box); box.focus(); box.select()
}

let DRAGGED = null
/** A place where a dragged question can be put: before or after `item`, or into an empty list. */
function dropsItems(node, list, item, depth) {
  const may = () => DRAGGED && DRAGGED !== item?.id && depth + heightOf(placeOf(DRAGGED).item) <= DEEPEST && !questions({ cover: [placeOf(DRAGGED).item], pages: [] }).some((q) => q.item.id === item?.id || q.item.rules?.some((r) => r.items === list))
  const after = (e) => { const r = node.getBoundingClientRect(); return e.clientY > r.top + r.height / 2 }
  const clear = () => node.classList.remove('put-before', 'put-after')
  node.addEventListener('dragover', (e) => { if (!may()) return; e.preventDefault(); e.stopPropagation(); clear(); node.classList.add(item && !after(e) ? 'put-before' : 'put-after') })
  node.addEventListener('dragleave', clear)
  node.addEventListener('drop', (e) => {
    clear()
    if (!may()) return
    e.preventDefault(); e.stopPropagation()
    const p = placeOf(DRAGGED); p.list.splice(p.at, 1)
    list.splice(item ? list.indexOf(item) + (after(e) ? 1 : 0) : 0, 0, p.item)
    EDIT.sel = p.item.id; DRAGGED = null; redrawEditor()
  })
  return node
}
const whenText = (item, w) => item.type === 'check' ? t(w.options?.includes('off') ? 'edit.when_off' : 'edit.when_on') : w.op === 'is' ? (w.options ?? []).map((id) => item.options.find((o) => o.id === id)?.text).filter(Boolean).join(', ') || t('edit.when_none') : t(`edit.when_${w.op}`, { a: w.a == null ? '–' : dec(w.a), b: w.b == null ? '–' : dec(w.b) })
function editorItem(item, list, depth) {
  const on = EDIT.sel === item.id
  const facts = [t(`edit.type_${item.type}`), item.must && t('edit.must'), item.type === 'measure' && item.samples > 1 && t('edit.samples_n', { n: item.samples })].filter(Boolean).join(' · ')
  const row = h('div', { class: `eitem${on ? ' on' : ''}${EDIT.bad === item.id ? ' wrong' : ''}`, id: `e-${item.id}`, 'data-id': `item-${item.id}`, draggable: 'true', style: depth ? `margin-left:${depth * 20}px` : null, ondragstart: (e) => { e.stopPropagation(); DRAGGED = item.id; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', item.ask); row.classList.add('dragged') }, ondragend: () => { DRAGGED = null; row.classList.remove('dragged') } },
    h('span', { class: 'grip' }, svg('grip-vertical', 14)), h('span', { class: 'kindof' }, svg(TYPE_ICON[item.type], 16)),
    h('button', { type: 'button', class: 'pickup', 'aria-pressed': on, onclick: () => { if (EDIT.sel !== item.id) selectItem(item.id) }, ondblclick: () => rename(item) }, h('span', { class: `strong${item.must ? ' must' : ''}`, 'data-name': item.id }, item.ask || t('edit.no_ask')), h('span', { class: 'sub', style: 'display:block' }, facts)),
    h('span', { class: 'rowtools' }, icoBtn('arrow-up', t('common.up'), () => shift(item.id, -1), { disabled: !canShift(item.id, -1) }), icoBtn('arrow-down', t('common.down'), () => shift(item.id, 1), { disabled: !canShift(item.id, 1) }), icoBtn('trash-2', t('common.delete'), () => removeItem(item.id))))
  dropsItems(row, list, item, depth)
  return [row, (item.rules ?? []).filter((r) => r.items?.length).map((r) => [h('div', { class: 'sub whenline', style: `margin-left:${(depth + 1) * 20}px` }, svg('chevron-right', 12), t('edit.when_line', { answer: whenText(item, r.when) })), r.items.map((x) => editorItem(x, r.items, depth + 1))])]
}
function editorView(rec) {
  const { form } = EDIT; const all = questions(form)
  const items = (list) => list.length ? list.map((x) => editorItem(x, list, 0)) : dropsItems(h('div', { class: 'edrop sub' }, t('edit.part_empty')), list, null, 0)
  const addHere = (list) => btn(t('edit.add_item'), () => addItem(list), 'quiet small', { icon: 'plus' })
  const approvalBox = checkbox(t('checklist.approval'), form.approval, (v) => { form.approval = v; mark() })
  return h('div', { class: 'wrap' },
    h('div', { class: 'top editing' }, icoBtn('chevron-left', t('common.back'), () => go('checklists'), { class: 'icon back' }), h('h1', { class: 'clip' }, EDIT.title || t('edit.untitled')), samplePill(rec ?? {}), gap(), sub(t('checklist.items', { n: all.length })), rec && moreBtn(() => checklistMenu(rec).slice(1)), btn(t('edit.trial'), beginTrial, '', { icon: 'eye' }), btn(t('common.save'), saveChecklist, 'go', { id: 'checklist-save', disabled: !isDirty() })),
    EDIT.draft && h('div', { class: 'strip good ai' }, svg('sparkles', 18), h('span', { class: 'gap' }, t(EDIT.draft.by === 'model' ? 'edit.ai_made' : 'edit.rules_made'), EDIT.draft.cut && ` ${t('edit.ai_cut', { n: MOST })}`)),
    h('div', { class: 'cols' }, h('div', { class: 'stack', style: 'gap:10px' },
      h('section', { class: 'card stack', style: 'gap:8px' }, field(t('checklist.title'), h('input', { type: 'text', id: 'checklist-title', maxlength: 200, value: EDIT.title, 'aria-invalid': EDIT.bad === 'title' ? 'true' : null, oninput: (e) => { EDIT.title = e.target.value; mark() } }), { must: true }), field(t('field.description'), h('textarea', { rows: 2, style: 'min-height:0', maxlength: 5000, value: form.description ?? '', oninput: (e) => { form.description = e.target.value; mark() } })), approvalBox),
      h('section', { class: 'epart' }, h('header', {}, h('h2', {}, t('answer.cover')), sub(t('edit.cover_about'))), items(form.cover ??= []), addHere(form.cover)),
      form.pages.map((p, n) => h('section', { class: 'epage' },
        h('header', {}, sub(t('edit.page_n', { n: n + 1 })), h('h2', { ondblclick: () => rename(p) }, h('span', { 'data-name': p.id }, p.title || t('edit.untitled'))), gap(), moreBtn(() => [[t('edit.rename'), () => rename(p), { icon: 'pencil' }], [t('edit.add_part'), () => addSection(p), { icon: 'plus' }], [t('common.up'), () => swap(form.pages, p, -1), { icon: 'arrow-up', disabled: n === 0 }], [t('common.down'), () => swap(form.pages, p, 1), { icon: 'arrow-down', disabled: n === form.pages.length - 1 }], [t('common.delete'), () => takeOut(t('edit.page_out'), () => { form.pages.splice(form.pages.indexOf(p), 1); EDIT.sel = null }), { icon: 'trash-2', danger: true, disabled: form.pages.length === 1 }]], { 'aria-label': `${p.title}: ${t('common.more')}` })),
        p.sections.map((s, i) => h('section', { class: 'epart' },
          h('header', {}, h('h3', { ondblclick: () => rename(s) }, h('span', { 'data-name': s.id }, s.title || t('answer.part'))), gap(), checkbox(t('edit.gate'), s.gate, (v) => { s.gate = v; mark() }), moreBtn(() => [[t('edit.rename'), () => rename(s), { icon: 'pencil' }], [t('common.up'), () => swap(p.sections, s, -1), { icon: 'arrow-up', disabled: i === 0 }], [t('common.down'), () => swap(p.sections, s, 1), { icon: 'arrow-down', disabled: i === p.sections.length - 1 }], [t('common.delete'), () => takeOut(t('edit.part_out'), () => { p.sections.splice(p.sections.indexOf(s), 1); EDIT.sel = null }), { icon: 'trash-2', danger: true, disabled: p.sections.length === 1 }]], { 'aria-label': `${s.title}: ${t('common.more')}` })),
          items(s.items), addHere(s.items))),
        h('div', { class: 'bar' }, btn(t('edit.add_part'), () => addSection(p), 'quiet small', { icon: 'plus' })))),
      h('div', { class: 'bar' }, btn(t('edit.add_page'), () => addPage(), '', { icon: 'plus' }))),
    h('aside', { class: 'card setting', id: 'setting' }, settingPanel())))
}
/** After typing: only the save button follows, so the cursor and a half-made character stay. */
function mark() { const b = byId('checklist-save'); if (b) b.disabled = !isDirty(); EDIT.bad = null }
/** Says under the field why a number cannot be used. `wrong(n)` gives the words for one that does not fit. */
function readsNumber(box, bad, onset, wrong = () => null) {
  box.addEventListener('input', () => {
    const n = readNumber(box.value); const why = box.value.trim() && n === null ? t('error.number') : wrong(n)
    box.setAttribute('aria-invalid', !!why); bad.hidden = !why; bad.textContent = why ?? ''
    if (!why) { onset(n); mark() }
  })
  return box
}
function numberField(label, value, onset, wrong) {
  const bad = h('p', { class: 'badline', hidden: true })
  const made = field(label, readsNumber(h('input', { type: 'text', inputmode: 'decimal', class: 'num', value: numberText(value) }), bad, onset, wrong))
  made.append(bad)
  return made
}
const needed = (n) => n === null ? t('error.required') : null
function specBad(spec) {
  const order = ['min', 'low', 'target', 'high', 'max']; let last = null
  if (spec?.min != null && spec.low == null) return 'low'
  if (spec?.max != null && spec.high == null) return 'high'
  for (const k of order) { const v = spec?.[k]; if (v == null) continue; if (last !== null && v < last) return k; last = v }
  return null
}
function settingPanel() {
  const p = EDIT.sel && placeOf(EDIT.sel)
  if (!p) return h('div', { class: 'empty', style: 'padding:20px 0' }, h('p', {}, t('edit.pick_item')), btn(t('edit.add_item'), () => addItem(), 'small', { icon: 'plus' }))
  const { item, depth } = p
  const set = (key, v) => { item[key] = v; redrawEditor() }
  const retype = (type) => {
    const fresh = blankItem(item.id, type); const lists = ['choice', 'multi']; const counts = ['number', 'slider', 'measure']
    Object.assign(item, { type, options: lists.includes(type) ? item.options.length ? item.options : fresh.options : [], range: type === 'slider' ? item.range ?? fresh.range : null, spec: type === 'measure' ? item.spec ?? { unit: '', target: null, low: null, high: null, min: null, max: null } : null, samples: type === 'measure' ? item.samples || 1 : 1, scored: type === 'slider' && item.scored, stock: type === 'text' && item.stock })
    item.rules = type === 'check' ? [] : item.rules.filter((r) => r.when.op === 'is' ? lists.includes(type) : counts.includes(type))
    redrawEditor()
  }
  const optionRow = (o, n) => { const bad = h('p', { class: 'badline', hidden: true }); return h('div', { class: 'eoption' },
    h('div', { class: 'bar', style: 'flex-wrap:nowrap;gap:4px' }, h('span', { class: `swatch ${o.color}` }), h('input', { type: 'text', value: o.text, maxlength: 200, 'aria-label': t('edit.option_text', { n: n + 1 }), oninput: (e) => { o.text = e.target.value; mark() } }), readsNumber(h('input', { type: 'text', class: 'num', style: 'width:52px;flex:none', inputmode: 'decimal', value: numberText(o.score ?? 0), title: t('edit.score'), 'aria-label': `${o.text} ${t('edit.score')}`, disabled: o.na }), bad, (v) => { o.score = Math.round(v * 100) / 100 }, (v) => needed(v) ?? (Math.abs(v) > 100 ? t('edit.score_range') : null)),
      moreBtn(() => [...COLORS.map((c) => [`${t(`edit.color_${c}`)}${o.color === c ? ' ✓' : ''}`, () => { o.color = c; redrawEditor() }, { icon: null }]), [t('common.up'), () => swap(item.options, o, -1), { icon: 'arrow-up', disabled: n === 0 }], [t('common.down'), () => swap(item.options, o, 1), { icon: 'arrow-down', disabled: n === item.options.length - 1 }], [t('common.delete'), () => takeOut(t('edit.option_out'), () => { item.options.splice(item.options.indexOf(o), 1) }), { icon: 'trash-2', danger: true, disabled: item.options.length <= 2 }]], { 'aria-label': `${o.text}: ${t('common.more')}` })), bad,
    h('div', { class: 'bar small', style: 'gap:14px' }, checkbox(t('edit.flag'), o.flag, (v) => { o.flag = v; if (v) o.na = false; redrawEditor() }), checkbox(t('common.na'), o.na, (v) => { o.na = v; if (v) o.flag = false; redrawEditor() }))) }
  const bad = item.type === 'measure' ? specBad(item.spec) : null
  const warn = h('p', { class: 'badline', hidden: !bad }, bad && t('block.spec', { ask: item.ask, field: t(`field.${bad === 'target' ? 'goal' : bad}`) }))
  const setSpec = (k) => (v) => { item.spec[k] = v; const b = specBad(item.spec); warn.hidden = !b; if (b) warn.textContent = t('block.spec', { ask: item.ask, field: t(`field.${b === 'target' ? 'goal' : b}`) }) }
  const rules = ['choice', 'multi', 'check', 'number', 'slider', 'measure'].includes(item.type)
  return h('div', { class: 'stack' },
    field(t('edit.ask'), h('textarea', { rows: 2, id: 'setting-ask', maxlength: 1000, value: item.ask, 'aria-invalid': EDIT.bad === item.id ? 'true' : null, oninput: (e) => { item.ask = e.target.value; const row = document.querySelector(`[data-name="${item.id}"]`); if (row) row.textContent = item.ask || t('edit.no_ask'); mark() } }), { must: true }),
    field(t('edit.type'), select(item.type, Object.keys(TYPE_ICON).map((x) => [x, t(`edit.type_${x}`)]), retype)),
    checkbox(t('edit.must_long'), item.must, (v) => set('must', v)),
    item.options.length > 0 && h('div', { class: 'field' }, h('span', {}, t('edit.options')), h('div', { class: 'stack', style: 'gap:8px' }, item.options.map(optionRow)), item.options.length < 10 && h('div', {}, btn(t('edit.add_option'), () => { const ids = new Set(item.options.map((o) => o.id)); let n = 1; while (ids.has(`o${n}`)) n++; item.options.push({ id: `o${n}`, text: '', score: 0, color: 'gray', flag: false, na: false }); redrawEditor(); [...document.querySelectorAll('.eoption input[type=text]:not(.num)')].at(-1)?.focus() }, 'quiet small', { icon: 'plus' }))),
    item.type === 'check' && numberField(t('edit.check_score'), item.score, (v) => { item.score = v ?? 0 }),
    item.type === 'slider' && [h('div', { class: 'trio' }, numberField(t('edit.from'), item.range.min, (v) => { item.range.min = v }, needed), numberField(t('edit.to'), item.range.max, (v) => { item.range.max = v }, needed), numberField(t('edit.step'), item.range.step, (v) => { item.range.step = v }, (v) => v > 0 ? null : t('edit.step_need'))), checkbox(t('edit.scored'), item.scored, (v) => set('scored', v))],
    item.type === 'text' && checkbox(t('edit.stock'), item.stock, (v) => set('stock', v)),
    item.type === 'measure' && [h('div', { class: 'trio' }, field(t('field.unit'), h('input', { type: 'text', maxlength: 20, value: item.spec.unit ?? '', oninput: (e) => { item.spec.unit = e.target.value; mark() } })), numberField(t('field.goal'), item.spec.target, setSpec('target')), numberField(t('edit.samples'), item.samples, (v) => { item.samples = v }, (v) => Number.isInteger(v) && v >= 1 && v <= 50 ? null : t('edit.samples_range'))),
      h('div', { class: 'trio pair' }, ['low', 'high', 'min', 'max'].map((k) => numberField(t(`field.${k}`), item.spec[k], setSpec(k)))), warn],
    field(t(item.type === 'measure' ? 'edit.help_measure' : 'edit.help'), h('textarea', { rows: 2, maxlength: 1000, value: item.help ?? '', oninput: (e) => { item.help = e.target.value; mark() } })),
    rules && h('div', { class: 'field' }, h('span', {}, t('edit.rules')), item.rules.map((r) => ruleBox(item, r, depth)), h('div', {}, btn(t('edit.add_rule'), () => { item.rules.push({ when: item.type === 'check' ? { op: 'is', options: [] } : ['choice', 'multi'].includes(item.type) ? { op: 'is', options: item.options.filter((o) => o.flag).slice(0, 1).map((o) => o.id) } : { op: 'over', a: null, b: null }, need: { note: false, photo: false, action: false }, items: [] }); redrawEditor() }, 'quiet small', { icon: 'plus' }))))
}
function ruleBox(item, r, depth) {
  const w = r.when; r.need ??= {}; r.items ??= []
  return h('div', { class: 'erule' },
    h('div', { class: 'bar', style: 'justify-content:space-between' }, h('span', { class: 'strong' }, t('edit.when')), icoBtn('x', t('edit.rule_remove'), () => takeOut(t('edit.rule_out'), () => { item.rules.splice(item.rules.indexOf(r), 1) }))),
    item.type === 'check' ? select(w.options?.[0] ?? '', [['', t('edit.when_on')], ['off', t('edit.when_off')]], (v) => { w.options = v ? [v] : []; redrawEditor() }, { 'aria-label': t('edit.op') }) : w.op === 'is' ? h('div', { class: 'bar', style: 'gap:4px 12px' }, item.options.map((o) => checkbox(o.text, w.options?.includes(o.id), (v) => { w.options = v ? [...(w.options ?? []), o.id] : w.options.filter((x) => x !== o.id); redrawEditor() })))
      : h('div', { class: 'trio' }, field(t('edit.op'), select(w.op, ['over', 'under', 'between'].map((o) => [o, t(`edit.op_${o}`)]), (v) => { w.op = v; redrawEditor() })), numberField(t(w.op === 'between' ? 'edit.from' : 'field.value'), w.a, (v) => { w.a = v }), w.op === 'between' && numberField(t('edit.to'), w.b, (v) => { w.b = v })),
    h('div', { class: 'bar', style: 'gap:4px 12px' }, ['note', 'photo', 'action'].map((k) => checkbox(t(`edit.need_${k}`), r.need[k], (v) => { r.need[k] = v; mark() }))),
    r.items.map((x) => h('div', { class: 'bar', style: 'flex-wrap:nowrap' }, svg('chevron-right', 13), link(x.ask || t('edit.no_ask'), () => selectItem(x.id)))),
    depth < DEEPEST && h('div', {}, btn(t('edit.add_follow'), () => addItem(r.items), 'quiet small', { icon: 'plus' })))
}
async function saveChecklist() {
  const wrong = (id, words) => { EDIT.bad = id; if (id !== 'title') EDIT.sel = id; redrawEditor(); byId(id === 'title' ? 'checklist-title' : `e-${id}`)?.scrollIntoView({ block: 'center' }); byId(id === 'title' ? 'checklist-title' : 'setting-ask')?.focus({ preventScroll: true }); say(words, { error: true, ms: 6000 }) }
  const odd = byId('setting')?.querySelector('.num[aria-invalid="true"]')
  if (odd) { odd.focus(); return say(odd.closest('.field, .eoption').querySelector(':scope > .badline').textContent, { error: true, ms: 6000 }) }
  const all = questions(EDIT.form).map((q) => q.item)
  if (!EDIT.title.trim()) return wrong('title', t('edit.need_title'))
  if (all.length < LEAST) return say(t('edit.need_item'), { error: true })
  if (all.length > MOST) return sayError(new Error('error.many'))
  for (const i of all) {
    if (!i.ask.trim()) return wrong(i.id, t('edit.need_ask'))
    if (i.options.some((o) => !o.text.trim())) return wrong(i.id, t('edit.need_option'))
    const bad = i.type === 'measure' && specBad(i.spec)
    if (bad) return wrong(i.id, t('block.spec', { ask: i.ask, field: t(`field.${bad === 'target' ? 'goal' : bad}`) }))
    if (i.type === 'slider' && i.range.max <= i.range.min) return wrong(i.id, t('edit.need_range'))
    if (i.type !== 'check' && i.rules.some((r) => r.when.op === 'is' ? !r.when.options?.length : r.when.a == null || (r.when.op === 'between' && (r.when.b == null || r.when.b < r.when.a)))) return wrong(i.id, t('edit.need_when'))
  }
  const mine = EDIT; const sent = snapshot()
  const r = await change('checklist.save', { ...(EDIT.id ? { id: EDIT.id, rev: EDIT.rev } : {}), title: EDIT.title.trim(), form: EDIT.form }, { reload: false, said: t('common.saved') })
  if (EDIT !== mine) return
  // The person chose the newer one over theirs.
  if (!r) { if (EDIT.id && U.data?.rev !== EDIT.rev) { beginEdit(U.data, U.at.args); redrawEditor() } return }
  EDIT.id = r.record.id; EDIT.rev = r.record.rev; EDIT.was = sent; EDIT.draft = null
  if (EDIT.title !== EDIT.title.trim()) { EDIT.title = EDIT.title.trim(); EDIT.was = snapshot() }
  U.at.args = EDIT.args = { id: EDIT.id }
  markHere()
  await load()
}

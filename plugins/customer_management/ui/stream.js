// The activities of a record: finding, reading and changing them where they stand. And its files.
const TYPES = ['note', 'call', 'meeting', 'message', 'task', 'auto']
const PAGE_OF_ACTS = 50
const newStream = (id) => ({ id, type: 'all', kinds: new Set(TYPES), q: '', range: null, from: null, to: null, open: new Set(), lit: null, limit: PAGE_OF_ACTS })
let STREAM = newStream(null)
/** What the person is writing inside the cards. Drawing again must not lose it. */
const DRAFTS = new Map()
/** What stood there when the person began: a change that came meanwhile is not written over without asking. */
const BEGUN = new Map()

function loadStream(id) {
  if (STREAM.id !== id) STREAM = newStream(id)
  const { type, kinds, q, from, to, limit } = STREAM
  const types = type !== 'all' ? [type] : kinds.size < TYPES.length ? [...kinds] : undefined
  return call('activities', { id, types, q: q.trim() || undefined, from: from ?? undefined, to: to ?? undefined, limit })
}
/** Opens the activity in the list of all of them, wherever the person came from. */
async function showActivity(record, id) {
  STREAM = { ...newStream(record), open: new Set([id]), lit: id, limit: 500 }
  if (G.page === 'record' && G.id === record) { G.tab = 'activity'; await reload() } else { await openRecord(record); G.tab = 'activity'; await reload() }
  const card = byId('rec-main')?.querySelector(`.act[data-id="${id}"]`)
  if (card) card.scrollIntoView({ block: 'start' })
  else say(t('stream.gone'))
}

// ---------- the tab ----------
const streamFiltered = () => STREAM.q || STREAM.range || STREAM.type !== 'all' || STREAM.kinds.size < TYPES.length
let streamTurn = 0
/** Only the list is drawn after a letter: a new field would cut off a Korean or Japanese character being written. */
const findActs = later(async () => {
  const mine = ++streamTurn, id = STREAM.id
  try {
    const acts = await loadStream(id)
    if (mine !== streamTurn || G.id !== id || !byId('stream-list')) return
    shown.page.acts = acts
    put('stream-list', streamList(shown.page))
  } catch (e) { sayError(e) }
})
function streamTab(data) {
  const { rec, acts } = data
  const set = (more) => { Object.assign(STREAM, more, { limit: PAGE_OF_ACTS, lit: null }); reload() }
  const allOpen = acts.rows.length > 0 && acts.rows.every((a) => a.type === 'auto' || STREAM.open.has(a.id))
  const input = h('input', { type: 'search', id: 'stream-q', value: STREAM.q, placeholder: t('stream.find'), 'aria-label': t('stream.find'), oninput: () => { STREAM.q = input.value; findActs() } })
  return [
    h('div', { class: 'type-tabs', role: 'group', 'aria-label': t('stream.type') }, ['all', ...TYPES.slice(0, 5)].map((type) => h('button', { class: 'chip', type: 'button', 'aria-pressed': STREAM.type === type, onclick: () => set({ type }) }, t(type === 'all' ? 'stream.all' : `kind.${type}`)))),
    h('div', { class: 'stream-tools' }, h('div', { class: 'search' }, svg('search', 15), input),
      h('button', { class: 'chip', type: 'button', id: 'stream-range', 'aria-pressed': !!STREAM.range, 'aria-haspopup': 'menu', onclick: (e) => rangeMenu(e.currentTarget, set) }, rangeText(), svg('down', 13)),
      STREAM.type === 'all' && h('button', { class: 'chip', type: 'button', id: 'stream-kinds', 'aria-pressed': STREAM.kinds.size < TYPES.length, onclick: (e) => kindsBox(e.currentTarget, set) }, STREAM.kinds.size < TYPES.length ? t('stream.kinds_n', { n: STREAM.kinds.size }) : t('stream.kinds'), svg('down', 13)),
      h('span', { class: 'gap' }), acts.rows.length > 0 && btn(t(allOpen ? 'stream.fold_all' : 'stream.unfold_all'), () => { STREAM.open = new Set(allOpen ? [] : acts.rows.map((a) => a.id)); repaint() }, 'quiet small'),
      STREAM.type !== 'all' && !rec.deleted_at && btn([svg('plus', 14), t(`kind.${STREAM.type}`)], () => openComposer(STREAM.type, [rec.id]), 'small')),
    h('div', { class: 'stream', id: 'stream-list' }, streamList(data)),
  ]
}
function streamList({ rec, acts, total }) {
  if (!acts.rows.length) return streamFiltered() && total ? nothing(t('stream.no_match'), null, btn(t('stream.clear'), () => { STREAM = newStream(rec.id); reload() })) : firstTalk(rec)
  const groups = groupActs(acts.rows)
  return [groups.map(([title, rows]) => [h('h3', {}, title), rows.map((a) => actCard(a, rec))]),
    acts.total > acts.rows.length && h('div', { class: 'more-row' }, btn(t('stream.more', { n: acts.total - acts.rows.length }), () => { STREAM.limit += 100; reload() }))]
}
/** Pinned, late, coming (the nearest first), then one group for each month. */
function groupActs(rows) {
  const pinned = [], late = [], coming = [], months = new Map()
  const month = new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'long' })
  for (const a of rows) {
    if (a.pinned) pinned.push(a)
    else if (a.late) late.push(a)
    else if ((a.type === 'task' && !a.done_at) || (a.type === 'meeting' && a.at > S.now)) coming.push(a)
    else {
      const name = month.format(a.done_at ?? a.at)
      if (!months.has(name)) months.set(name, [])
      months.get(name).push(a)
    }
  }
  const when = (a) => (a.type !== 'task' ? a.at : a.due ? msOf(a.due, a.due_time ?? '23:59') : Infinity)
  const sooner = (a, b) => (when(a) === when(b) ? 0 : when(a) - when(b))
  return [[t('stream.pinned'), pinned], [t('stream.late'), late.sort(sooner)], [t('stream.coming'), coming.sort(sooner)], ...months].filter(([, list]) => list.length)
}
const RANGES = { last_7: () => [plusDays(S.today, -6), S.today], last_30: () => [plusDays(S.today, -29), S.today], this_month: () => [`${S.today.slice(0, 7)}-01`, plusDays(plusMonths(`${S.today.slice(0, 7)}-01`, 1), -1)], last_month: () => [plusMonths(`${S.today.slice(0, 7)}-01`, -1), plusDays(`${S.today.slice(0, 7)}-01`, -1)] }
const rangeText = () => (STREAM.range === 'own' ? t('when.until', { from: STREAM.from ? dayText(STREAM.from) : '', to: STREAM.to ? dayText(STREAM.to) : '' }) : t(`stream.range.${STREAM.range ?? 'all'}`))
function rangeMenu(anchor, set) {
  menu(anchor, [{ text: t('stream.range.all'), on: !STREAM.range, work: () => set({ range: null, from: null, to: null }) },
    ...Object.entries(RANGES).map(([key, days]) => ({ text: t(`stream.range.${key}`), on: STREAM.range === key, work: () => { const [from, to] = days(); set({ range: key, from, to }) } })),
    { text: t('stream.range.own'), on: STREAM.range === 'own', work: () => {
      const from = h('input', { type: 'date', value: STREAM.from ?? '' }), to = h('input', { type: 'date', value: STREAM.to ?? '' })
      const own = popover(byId('stream-range'), h('div', { class: 'edit' }, field(t('stream.from'), from), field(t('stream.to'), to), h('div', { class: 'edit-foot' }, btn(t('stream.show'), () => { own.remove(); const [a, b] = [from.value || null, to.value || null]; set({ range: a || b ? 'own' : null, from: a && b && a > b ? b : a, to: a && b && a > b ? a : b }) }, 'accent small'))), { cls: 'edit-box', label: t('stream.range.own') })
    } }])
}
function kindsBox(anchor, set) {
  const kinds = new Set(STREAM.kinds)
  const own = popover(anchor, h('div', { class: 'edit' }, TYPES.map((type) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: kinds.has(type), onchange: (e) => (e.target.checked ? kinds.add(type) : kinds.delete(type)) }), kindMark(type), t(type === 'auto' ? 'stream.auto' : `kind.${type}`))),
    h('div', { class: 'edit-foot' }, btn(t('stream.show'), () => { own.remove(); set({ kinds: kinds.size ? kinds : new Set(TYPES) }) }, 'accent small'))), { cls: 'edit-box', label: t('stream.kinds') })
}

// ---------- one activity ----------
const directionKey = (type) => (type === 'call' ? 'opt.direction_call' : 'opt.direction')
function actTitle(a) {
  if (a.type === 'task') return a.title
  const name = a.type === 'message' && a.channel ? t(`opt.channel.${a.channel}`) : t(`kind.${a.type}`)
  return [name, a.people.map((p) => p.name).join(', ')].filter(Boolean).join(' · ')
}
function actWhen(a) {
  if (a.type === 'task') return a.done_at ? t('stream.done_at', { when: dayText(isoDay(a.done_at)) }) : a.due ? dueText(a) : t('stream.no_due')
  if (a.type === 'meeting' && a.end_at) return t('when.until', { from: momentText(a.at), to: isoDay(a.at) === isoDay(a.end_at) ? timeText(a.end_at) : momentText(a.end_at) })
  return momentText(a.at)
}
const evSide = (x) => (x == null ? t('none') : x.name ?? x)
function autoText({ what, from, to, name }) {
  if (what === 'lifecycle') return t('stream.ev.lifecycle', { from: from ? t(`opt.lifecycle.${from}`) : t('none'), to: to ? t(`opt.lifecycle.${to}`) : t('none') })
  return t(`stream.ev.${what}${what !== 'stage' && name ? '_name' : ''}`, { from: evSide(from), to: evSide(to), name })
}
/** A card that opens. `rec` is the record it is shown on. */
function actCard(a, rec) {
  if (a.type === 'auto') return h('div', { class: 'act auto', 'data-id': a.id }, h('header', {}, kindMark('auto'), h('span', { class: 'gap' }, autoText(a.ev)), h('span', { class: 'when' }, momentText(a.at))))
  if (STREAM.id !== rec.id) STREAM = newStream(rec.id)
  const open = STREAM.open.has(a.id)
  const flip = () => { if (open) STREAM.open.delete(a.id); else STREAM.open.add(a.id); repaint() }
  const draft = DRAFTS.get(`${a.id}:body`)
  return h('article', { class: 'act' + (STREAM.lit === a.id ? ' lit' : ''), 'data-id': a.id },
    h('header', {}, icoBtn(open ? 'down' : 'right', t(open ? 'stream.fold' : 'stream.unfold', { name: actTitle(a) }), flip, { class: 'small', 'aria-expanded': open }),
      a.type === 'task' ? tickBtn(a) : kindMark(a.type), h('b', { class: a.done_at ? 'done-text' : '' }, actTitle(a)), a.pinned && svg('pin', 13), a.late && pill(t('when.late'), 'late'), a.repeat && svg('repeat', 13),
      h('span', { class: 'when' }, actWhen(a)), !rec.deleted_at && icoBtn('dots', t('stream.menu', { name: actTitle(a) }), (e) => actMenu(e.currentTarget, a, rec), { class: 'small', 'aria-haspopup': 'menu' })),
    draft !== undefined ? draftBox(`${a.id}:body`, t('field.body'), 20_000, (text) => editAct(a, { body: text || null }, { body: BEGUN.get(`${a.id}:body`) || null })) : a.body && h('div', { class: 'words' + (open ? '' : ' short') }, richText(a.body)),
    open && actMore(a, rec))
}
function actMenu(anchor, a, rec) {
  menu(anchor, [
    { text: t('do.edit'), icon: 'pen', work: () => openComposer(a.type, [], { act: a }) },
    { text: t(a.pinned ? 'stream.unpin' : 'stream.pin'), icon: 'pin', work: () => run(() => call('act.pin', { id: a.id, record: rec.id, on: !a.pinned })) },
    rec.kind === 'deal' && a.type !== 'task' && { text: t('ai.find_values'), icon: 'spark', work: () => openValues(rec.id, a.id) },
    null,
    { text: t('do.delete'), icon: 'trash', danger: true, work: () => trashActs([a]) },
  ])
}
/** All of it: the words, how it went, who and what it belongs to, files and comments. Most are changed right here. */
function actMore(a, rec) {
  const fixed = !!rec.deleted_at
  const cell = (name, value, work) => h('div', {}, h('span', { class: 'hint' }, name), work && !fixed ? h('button', { class: 'value-btn', type: 'button', title: t('edit.title', { name }), onclick: (e) => work(e.currentTarget) }, value) : h('div', {}, value))
  const pick = (key, options, prefix) => (at) => menu(at, [null, ...options].slice(key === 'direction' ? 1 : 0).map((o) => ({ text: o ? t(`${prefix}.${o}`) : t('edit.empty'), on: a[key] === o, work: () => a[key] !== o && editAct(a, { [key]: o }) })))
  const text = (key, name) => async (at) => { const v = await askText(at, name, a[key] ?? ''); if (v && v !== a[key]) editAct(a, { [key]: v }) }
  const chosen = (key, prefix) => (a[key] ? t(`${prefix}.${a[key]}`) : t('none'))
  const linked = new Set(a.links.map((l) => l.id))
  return h('div', { class: 'more' },
    !fixed && !DRAFTS.has(`${a.id}:body`) && btn([svg('pen', 14), t('stream.edit_words')], () => startDraft(`${a.id}:body`, a.body ?? ''), 'quiet small edit-words'),
    h('div', { class: 'cells' },
      ['call', 'meeting'].includes(a.type) && cell(t('composer.outcome'), chosen('outcome', 'opt.outcome'), pick('outcome', OUTCOMES[a.type], 'opt.outcome')),
      ['call', 'message'].includes(a.type) && cell(t('composer.direction'), chosen('direction', directionKey(a.type)), pick('direction', ['out', 'in'], directionKey(a.type))),
      a.type === 'message' && cell(t('composer.channel'), chosen('channel', 'opt.channel'), pick('channel', CHANNELS, 'opt.channel')),
      a.type === 'task' ? [cell(t('field.due'), a.due ? dueText(a) : t('none'), (at) => editWhen(at, a)), cell(t('field.priority'), chosen('priority', 'opt.priority'), pick('priority', ['low', 'medium', 'high'], 'opt.priority')), cell(t('composer.task_type'), chosen('task_type', 'opt.task_type'), pick('task_type', ['todo', 'call', 'email'], 'opt.task_type')), a.owner && cell(t('field.owner'), a.owner)]
        : cell(t('field.at'), actWhen(a), (at) => editWhen(at, a)),
      ['call', 'meeting'].includes(a.type) && cell(t('composer.subtype'), a.subtype || t('none'), text('subtype', t('composer.subtype'))),
      a.people.length > 0 && h('div', {}, h('span', { class: 'hint' }, t(`composer.people_${a.type}`)), h('div', { class: 'names' }, a.people.map((p) => h('button', { class: 'link', type: 'button', onclick: () => openRecord(p.id) }, p.name))))),
    a.files.length > 0 && h('div', { class: 'file-list' }, a.files.map((f) => fileRow(f, fixed))),
    commentList(a, fixed),
    !fixed && h('div', { class: 'act-foot' }, uploadBtn({ activity: a.id }, a.files.length), h('span', { class: 'gap' }), btn([t('composer.links', { n: a.links.length }), svg('down', 13)], (e) => {
      const chosenIds = new Set(linked)
      chooseLinks(e.currentTarget, { known: [...a.links], chosen: chosenIds, onclose: () => {
        if (chosenIds.size === linked.size && [...chosenIds].every((id) => linked.has(id))) return
        if (!chosenIds.size && a.type !== 'task') return say(t('composer.one_link'), { error: true })
        editAct(a, { links: [...chosenIds] })
      } })
    }, 'quiet small')))
}
/** The time of an activity or the day of a to-do. A meeting keeps its length. */
function editWhen(anchor, a) {
  const [day, time] = a.type === 'task' ? [a.due ?? '', a.due_time ?? ''] : dayTime(a.at)
  const d = h('input', { type: 'date', value: day, max: '2200-12-31', 'aria-label': t('edit.pick_day') }), c = h('input', { type: 'time', value: time, 'aria-label': t('edit.pick_time') })
  const bad = h('span', { class: 'bad', role: 'alert' })
  const save = () => {
    if (d.validity.badInput || c.validity.badInput || (a.type !== 'task' && (!d.value || !c.value))) { bad.textContent = t('bad.date'); return }
    own.remove()
    if (a.type === 'task') return editAct(a, { due: d.value || null, due_time: (d.value && c.value) || null })
    const at = msOf(d.value, c.value)
    editAct(a, { at, ...(a.end_at && { end_at: at + a.end_at - a.at }) })
  }
  const own = popover(anchor, h('div', { class: 'edit' }, h('div', { class: 'day-time' }, field(t('edit.pick_day'), d), field(t('edit.pick_time'), c)), bad, h('div', { class: 'edit-foot' }, btn(t('do.save'), save, 'accent small'))), { cls: 'edit-box', label: t('field.at') })
}
/** What an activity holds, the way it is sent: records and people by id. */
const actValue = (a, key) => (key === 'links' || key === 'people' ? a[key].map((x) => x.id) : a[key] ?? null)
async function editAct(a, set, was = Object.fromEntries(Object.keys(set).map((k) => [k, actValue(a, k)]))) {
  const answer = await run(() => call('act.edit', { id: a.id, set, was }))
  if (!answer) return null
  const ok = answerOk(answer, { again: async ({ field: key, now }) => { if (await editAct(a, set, { ...was, [key]: now }) && key === 'body') { DRAFTS.delete(`${a.id}:body`); repaint() } }, restore: async () => { await run(() => call('act.restore', { ids: [a.id] })); editAct(a, set, was) } })
  if (ok) undoable(t('say.saved'), answer.batch)
  return ok ? answer : null
}

// ---------- writing inside a card ----------
function startDraft(key, text) {
  DRAFTS.set(key, text)
  BEGUN.set(key, text)
  repaint()
  document.querySelector(`[data-draft="${key}"]`)?.focus()
}
function draftBox(key, label, max, save) {
  const area = h('textarea', { 'data-draft': key, 'aria-label': label, maxlength: max, rows: 3, oninput: () => DRAFTS.set(key, area.value) }, DRAFTS.get(key))
  const done = async () => { if (await save(area.value.trim())) { DRAFTS.delete(key); repaint() } }
  return h('div', { class: 'draft', 'data-id': key }, area, h('div', { class: 'edit-foot' }, btn(t('do.cancel'), () => { DRAFTS.delete(key); repaint() }, 'quiet small'), btn(t('do.save'), done, 'accent small')))
}
function commentList(a, fixed) {
  const send = async (body, id) => {
    if (!body) return false
    const save = async (was) => {
      const answer = await run(() => call('comment.save', { activity: a.id, id, body, was }))
      return !!answer && answerOk(answer, { again: async ({ now }) => { if (await save(now)) { DRAFTS.delete(`${a.id}:comment:${id}`); repaint() } } })
    }
    return save(id && BEGUN.get(`${a.id}:comment:${id}`))
  }
  const remove = async (c) => { if (await confirmAsk(t('stream.comment_trash'), c.body.slice(0, 200), t('do.delete'), true)) run(() => call('comment.remove', { id: c.id })) }
  return h('div', { class: 'comments' }, a.comments.map((c) => {
    const key = `${a.id}:comment:${c.id}`
    if (DRAFTS.has(key)) return draftBox(key, t('stream.comment'), 5000, (text) => send(text, c.id))
    return h('div', { class: 'comment' }, h('div', { class: 'gap' }, h('p', {}, c.body), h('span', { class: 'hint' }, momentText(c.at), c.edited_at && ` · ${t('stream.edited')}`)),
      !fixed && [icoBtn('pen', t('stream.comment_edit'), () => startDraft(key, c.body), { class: 'small' }), icoBtn('trash', t('stream.comment_remove'), () => remove(c), { class: 'small' })])
  }), !fixed && (DRAFTS.has(`${a.id}:comment`) ? draftBox(`${a.id}:comment`, t('stream.comment'), 5000, (text) => send(text)) : btn([svg('message', 14), t('stream.comment_add')], () => startDraft(`${a.id}:comment`, ''), 'quiet small')))
}

// ---------- taking away ----------
/** Every record that shows the activity loses it, so the question says how many. A repeated to-do asks which ones. */
async function trashActs(acts) {
  const n = new Set(acts.flatMap((a) => a.links.map((l) => l.id))).size
  const title = acts.length === 1 ? t('stream.trash_title', { name: actTitle(acts[0]) }) : t('stream.trash_many', { n: acts.length })
  const body = t('stream.trash_body', { n })
  let series
  if (acts.some((a) => a.repeat && !a.done_at)) {
    series = await new Promise((resolve) => {
      const win = openWindow(() => ({ title, body: [h('p', {}, t('stream.trash_series')), h('p', { class: 'hint' }, body)], foot: [btn(t('stream.only_this'), () => { resolve(false); win.done() }, 'accent danger'), btn(t('stream.all_after'), () => { resolve(true); win.done() }, 'danger'), btn(t('do.cancel'), () => win.close(), 'quiet')] }), { onclose: () => resolve(null) })
    })
    if (series === null) return false
  } else if (!await confirmAsk(title, n ? body : t('stream.trash_free'), t('do.delete'), true)) return false
  const answer = await run(() => call('act.trash', { ids: acts.map((a) => a.id), series }))
  if (!answer || !answerOk(answer)) return false
  undoable(t('stream.trashed'), answer.batch)
  return true
}

// ---------- words with a little shape ----------
/** `**bold**`, lines that start with `- `, and web addresses. Everything else stays as it was written. */
function richText(text) {
  const out = []
  let list = null
  for (const line of text.split('\n')) {
    if (/^\s*- /.test(line)) {
      if (!list) out.push(list = h('ul', {}))
      list.append(h('li', {}, inlineText(line.replace(/^\s*- /, ''))))
    } else { list = null; out.push(h('div', {}, line ? inlineText(line) : h('br'))) }
  }
  return out
}
const inlineText = (line) => line.split(/(\*\*[^*]+\*\*|https?:\/\/[^\s<>"')\]]+)/).filter(Boolean).map((s) => (/^\*\*[^*]+\*\*$/.test(s) ? h('strong', {}, s.slice(2, -2)) : /^https?:\/\//.test(s) ? h('button', { class: 'link', type: 'button', onclick: () => openUrl(s) }, s) : s))

// ---------- files ----------
const FILE_MAX = 20 * 1024 * 1024
const FILES_MAX = 50
const PIECE = 1024 * 1024
const SENDING = []
const fileSize = (n) => { const [v, unit] = n < 1024 * 1024 ? [Math.max(1, Math.round(n / 1024)), 'kilobyte'] : [n / 1024 / 1024, 'megabyte']; return new Intl.NumberFormat(lang, { style: 'unit', unit, maximumFractionDigits: 1 }).format(v) }
const base64 = (blob) => new Promise((resolve, reject) => { const r = new FileReader(); r.onload = () => resolve(r.result.split(',')[1] ?? ''); r.onerror = () => reject(r.error); r.readAsDataURL(blob) })
/** Sends the chosen files piece by piece. `have`: how many there are already. `show` runs whenever the progress changes. */
async function sendFiles(files, to, have, show) {
  const small = files.filter((f) => f.size <= FILE_MAX)
  const fit = small.slice(0, Math.max(0, FILES_MAX - have))
  const said = [small.length < files.length && t('files.too_big', { n: files.length - small.length }), fit.length < small.length && t('files.too_many')].filter(Boolean)
  if (said.length) say(said.join(' '), { error: true })
  const jobs = fit.map((file) => ({ file, to, name: file.name, part: 0 }))
  SENDING.push(...jobs)
  show()
  const got = []
  for (const job of jobs) {
    const { file } = job
    const parts = Math.max(1, Math.ceil(file.size / PIECE)), key = `${Date.now()}-${Math.random().toString(36).slice(2)}`
    try {
      let answer
      for (let part = 0; part < parts; part++) {
        answer = await call('file.put', { key, name: file.name, size: file.size, part, parts, data: await base64(file.slice(part * PIECE, (part + 1) * PIECE)), ...to })
        job.part = (part + 1) / parts
        show()
      }
      if (answer.file) got.push(answer.file)
    } catch (e) { sayError(e) }
    SENDING.splice(SENDING.indexOf(job), 1)
    show()
  }
  return got
}
const sendingRows = (to) => SENDING.filter((job) => job.to === to || (to.record && job.to.record === to.record) || (to.activity && job.to.activity === to.activity)).map((job) => h('div', { class: 'file-row' }, spin(), h('span', { class: 'gap cut' }, job.name), h('progress', { max: 1, value: job.part, 'aria-label': t('files.sending', { name: job.name }) })))
function pickFiles(done) {
  const input = h('input', { type: 'file', multiple: true, class: 'sr', 'aria-label': t('files.add'), onchange: () => { const files = [...input.files]; input.remove(); if (files.length) done(files) }, oncancel: () => input.remove() })
  byId('layers').append(input)
  input.click()
}
const uploadBtn = (to, have) => [btn([svg('clip', 14), t('files.add')], () => pickFiles(async (files) => { if ((await sendFiles(files, to, have, repaint)).length) say(t('files.added')); reload() }), 'quiet small'), sendingRows(to)]
function fileRow(f, fixed) {
  const trash = async () => {
    if (await run(() => call('file.trash', { ids: [f.id] }))) say(t('files.trashed'), { ms: 10_000, acts: [[t('do.undo'), () => run(() => call('file.restore', { ids: [f.id] }))]] })
  }
  const out = async () => { try { handOver((await call('file.out', { id: f.id })).file) } catch (e) { sayError(e) } }
  return h('div', { class: 'file-row', 'data-id': `file-${f.id}` }, svg('file'), h('span', { class: 'gap cut', title: f.name }, f.name), h('span', { class: 'hint' }, `${fileSize(f.size)} · ${dayText(isoDay(f.at))}`),
    icoBtn('save', t('files.out', { name: f.name }), out, { class: 'small' }), !fixed && icoBtn('trash', t('files.trash', { name: f.name }), trash, { class: 'small' }))
}
function filesTab({ rec, files }) {
  const to = { record: rec.id }
  return [
    !rec.deleted_at && h('div', { class: 'files-top' }, uploadBtn(to, files.length)[0], h('span', { class: 'hint' }, t('files.limits'))),
    files.length || SENDING.length ? h('div', { class: 'file-list' }, sendingRows(to), files.map((f) => fileRow(f, !!rec.deleted_at))) : nothing([svg('clip', 30), h('span', {}, t('files.none'))], t('files.none_body')),
  ]
}

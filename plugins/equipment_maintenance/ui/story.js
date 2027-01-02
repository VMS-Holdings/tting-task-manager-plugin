// What the open records share: comments with what changed, causes of a breakdown, choosing people, and waiting for the AI.

// ---------- people ----------
const STAFF = { people: [], at: null, fresh: true, asked: 0 }
/** Asks the staff records without holding anything up: a menu opened after the answer has them. */
function askStaff() {
  if (Date.now() - STAFF.asked < 6e5) return
  STAFF.asked = Date.now()
  call('others.staff').then((out) => { if (out && !out.off && Array.isArray(out.people)) Object.assign(STAFF, out) }, (e) => console.error(e))
}
/** People and teams for `f.pick` and `f.many`, and under them who is only in the staff records. `take()` gives the id such a person gets here. */
function peopleOptions() {
  askStaff()
  const own = S.names.people.map((p) => ({ id: p.id, text: p.name, more: p.team ? t('story.team') : nameOf('people', p.team_id) }))
  if (!STAFF.people.length) return own
  return [...own, { cap: STAFF.fresh ? t('common.from_staff') : t('story.staff_from', { date: dayText(STAFF.at) }) }, ...STAFF.people.map((p) => ({ id: 'staff' + p.id, text: p.name, more: p.dept, take: async () => {
    const { ids } = await call('others.take_staff', { ids: [p.id] })
    STAFF.people = STAFF.people.filter((x) => x !== p)
    await load()
    if (ids[0] == null) throw new Error('error.gone')
    return ids[0]
  } }))]
}
/** A person as a face and a name. */
const personOf = (id) => { const p = byIdIn(S.names.people, id); return p ? h('span', { class: 'who' }, face(p.name), h('span', { class: 'cut' }, p.name)) : null }

// ---------- waiting for the AI ----------
/** One AI call at a time that can be stopped. `draw` shows the change; an answer that comes after `stop()` is thrown away. */
function aiJob(draw) {
  let no = 0
  const job = {
    on: false,
    async run(ask, take) {
      const mine = ++no
      job.on = true
      draw()
      try {
        const out = await Promise.race([ask(), new Promise((_, no2) => setTimeout(() => no2(new Error('error.failed')), 65000))])
        if (mine !== no) return
        job.on = false
        take(out)
      } catch (e) {
        if (mine !== no) return
        job.on = false
        sayError(e)
      }
      draw()
    },
    stop() { no++; job.on = false; draw() },
  }
  return job
}
const aiWaiting = (job, text) => h('div', { class: 'who sub', role: 'status' }, spin(), h('span', { class: 'gap' }, text), btn(t('common.stop'), () => job.stop(), 'small'))
/** Said when the answer came from rules because the AI gave none. */
const byRules = (out) => out?.by === 'rules' && h('p', { class: 'sub' }, t('story.by_rules'))

// ---------- long lists ----------
const SHOWN = {}
/** The first rows of a long list and a button for more. */
function someRows(id, list, row, step = 100) {
  const n = SHOWN[id] ?? step
  return [list.slice(0, n).map(row), list.length > n && h('button', { class: 'link more-rows', type: 'button', onclick: () => { SHOWN[id] = n + step; redraw() } }, t('story.more_rows', { n: Math.min(step, list.length - n) }))]
}

// ---------- comments and what changed ----------
/** Comments not sent yet, by record, and the comment that is being edited. */
const DRAFTS = {}
const EDITED = { id: null, body: '', was: '', files: [] }
const STORY_FOLD = 12
const STORY_OPEN = new Set()
const STORY_SIGNS = { made: 'plus', comment: 'comment', changed: 'edit', status: 'doing', file: 'clip', deleted: 'trash', restored: 'undo', part: 'parts', alert: 'alerts', rule: 'meters' }

const MOMENTS = ['start', 'due', 'since', 'done']
const CODES = { priority: 'priority', kind: 'kind', criticality: 'criticality' }
/** A value of `data` as people read it: codes by their names, times and amounts written out. `field` is what it is a value of. */
function valueText(field, v, kind) {
  if (v == null || v === '') return t('story.empty')
  if (typeof v === 'boolean') return t(v ? 'story.yes' : 'story.no')
  if (MOMENTS.includes(field)) return when(v)
  if (field === 'estimate') return lasting(v * 6e4)
  if (field === 'amount' || field === 'part_price' || field === 'price') return money(v)
  if (field === 'year' || field === 'number') return String(v)
  const code = `${field === 'status' ? `${kind}_status` : CODES[field] ?? field}.${v}`
  if (typeof raw(code) === 'string') return t(code)
  return typeof v === 'number' ? num(v) : String(v)
}
/** One line of the record: the server's `what` is a key under `story.`, `data` holds what goes into it. */
function storyText(e, kind) {
  const d = e.data ?? {}, of = d.field ?? e.what, values = {}
  for (const [k, v] of Object.entries(d)) values[k] = k === 'from' || k === 'to' ? (e.what === 'part_changed' ? num(v) : valueText(of, v, kind)) : k === 'field' ? t('story.field.' + v) : k === 'qty' ? num(v) : k === 'unit' ? v : k === 'state' ? stateLook(d)[1] : ['parts', 'n', 'days', 'count', 'minutes'].includes(k) ? v
    : k === 'kind' && e.what.startsWith('time_') ? t('time_kind.' + v) : k === 'kind' && e.what.startsWith('cost_') ? t('cost_kind.' + v) : v === '' ? '' : valueText(k, v, kind)
  const plain = d.reason === '' || d.reason_text === '' ? e.what + '_plain' : null
  const key = [e.what === 'changed' && d.from == null && d.to == null ? 'edited' : null, plain, e.what].find((k) => k && typeof raw('story.' + k) === 'string')
  return key ? t('story.' + key, values) : t('story.something')
}
const textFiles = (o, draw) => h('div', { class: 'who wraps' }, fileTiles(o.files, (gone) => { o.files = o.files.filter((x) => x !== gone); draw() }))
async function sendComment(kind, of, o, id = null) {
  if (!o.body.trim() && !o.files.length) return
  const { body, files } = o, now = id != null && U.detail?.data?.story?.find((e) => e.id === id)
  if (now && now.body !== o.was && !(await confirmAsk(t('common.changed_meanwhile'), now.body, t('common.save_mine')))) return
  const out = await act(() => call('comment.save', { id: id ?? undefined, kind, of, text: body.trim(), files: files.map((x) => x.id) }))
  if (!out) return
  if (o.body === body) { o.body = ''; TYPED.field = null }
  if (o.files === files) o.files = []
  if (id != null) EDITED.id = null
  redraw()
}
/** The field for a new comment, or for one that is changed. */
function commentField(kind, of, o, id = null) {
  const send = () => sendComment(kind, of, o, id)
  return h('div', { class: 'say-box', 'data-id': 'say' + (id ?? '') },
    h('textarea', { class: 'input', id: id == null ? 'comment' : null, rows: 2, maxlength: 4000, 'aria-label': t('story.write'), placeholder: t('story.write'), value: o.body, oninput: (e) => { o.body = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); send() } } }),
    textFiles(o, redraw),
    h('div', { class: 'who' }, fileBtn(t('common.add_file'), async (list) => { for (const one of list.slice(0, 20 - o.files.length)) o.files.push(await sendFile(one)); redraw() }), gap(), id != null && btn(t('common.cancel'), () => { EDITED.id = null; redraw() }, 'small'), btn(t(id == null ? 'story.send' : 'common.save'), (e) => busy(e.currentTarget, send), 'small line', { id: id == null ? 'send-comment' : null })))
}
async function removeComment(e) {
  if (await confirmAsk(t('story.delete_title'), t('story.delete_body'), t('common.delete'), true)) await act(() => call('comment.delete', { id: e.id }))
}
/** Comments and changes in one line of time, the oldest first, with the field for a new one. */
function storyBox(kind, data) {
  const key = `${kind}:${data.id}`, all = data.story ?? [], hidden = STORY_OPEN.has(key) ? 0 : Math.max(0, all.length - STORY_FOLD)
  const draft = DRAFTS[key] ??= { body: '', files: [] }
  const line = (e) => {
    const by = nameOf('people', e.by), said = e.what === 'comment'
    if (said && EDITED.id === e.id) return h('li', { 'data-id': 'story' + e.id }, h('span', { class: 'mark' }, svg('edit', 13)), h('div', { class: 'gap' }, commentField(kind, data.id, EDITED, e.id)))
    return h('li', { 'data-id': 'story' + e.id }, said && by ? face(by) : h('span', { class: 'mark' }, svg(STORY_SIGNS[e.what] ?? STORY_SIGNS[e.what.split('_')[0]] ?? 'edit', 13)),
      h('div', { class: 'gap' }, said ? [e.body && h('div', { class: 'said pre' }, e.body)] : h('div', { class: 'pre' }, storyText(e, kind), e.body && h('div', { class: 'sub' }, e.body)),
        e.files?.length > 0 && h('div', { class: 'who wraps story-files' }, fileTiles(e.files)),
        h('div', { class: 'tiny' }, [by, when(e.at), e.edited && t('story.comment_edited')].filter(Boolean).join(' · '))),
      said && moreBtn([{ text: t('common.edit'), icon: 'edit', act: () => { Object.assign(EDITED, { id: e.id, body: e.body, was: e.body, files: [...(e.files ?? [])] }); redraw(); document.querySelector(`[data-id="say${e.id}"] textarea`)?.focus() } }, { text: t('common.delete'), icon: 'trash', danger: true, act: () => removeComment(e) }], { class: 'icon small' }))
  }
  return h('section', { class: 'inner', id: 'story' }, h('h3', {}, t('story.title')),
    hidden > 0 && h('button', { class: 'link story-more', type: 'button', onclick: () => { STORY_OPEN.add(key); redraw() } }, t('story.older', { n: hidden })),
    h('ul', { class: 'story' }, all.slice(hidden).map(line)), commentField(kind, data.id, draft))
}
/** The sign in the head of a record that goes to the field for a comment. */
const commentBtn = () => icoBtn('comment', t('story.write'), () => { const at = byId('comment'); at?.scrollIntoView({ block: 'center', behavior: 'smooth' }); at?.focus({ preventScroll: true }) })

// ---------- causes ----------
const CAUSE_COLUMNS = ['problems', 'failures', 'causes', 'remedies']
/** The causes kept of a machine, or of a work. */
function causesBox(data) {
  const work = 'request_number' in data ? data : null, list = data.causes ?? []
  const from = work ? { asset: data.asset, work: data.id } : { asset: data.id, work: null }
  const one = (c) => h('div', { class: 'cause', 'data-id': 'cause' + c.id }, h('div', { class: 'who' }, pill(c.category), h('span', { class: 'tiny gap' }, dayText(c.at)),
    !work && c.work && linkBtn('#' + c.work_number, () => go('work', c.work), { 'aria-label': t('story.to_work', { number: c.work_number }) }),
    moreBtn([{ text: t('common.edit'), icon: 'edit', act: () => FORMS.cause({ ...from, work: c.work ?? null, cause: c }) }, { text: t('common.delete'), icon: 'trash', danger: true, act: async () => { if (await confirmAsk(t('story.cause_delete_title'), t('story.cause_delete_body'), t('common.delete'), true)) await act(() => call('cause.delete', { id: c.id })) } }], { class: 'icon small' })),
  h('dl', { class: 'kv causes' }, CAUSE_COLUMNS.map((k) => kv(t('story.' + k), (c[k] ?? []).join(', ')))), c.note && h('p', { class: 'sub pre' }, c.note))
  return h('section', { class: 'inner' }, h('header', {}, h('h3', {}, t('story.cause_title')), gap(), linkBtn(t('story.cause_add'), () => FORMS.cause(from), { id: 'add-cause' })), list.length ? h('div', { class: 'causes-list' }, list.map(one)) : h('p', { class: 'sub' }, t('story.cause_none')))
}

FORMS.cause = ({ asset = null, work = null, cause = null } = {}, done = null) => {
  const v = { id: cause?.id, asset: cause?.asset ?? asset, work, category: cause?.category ?? '', ...Object.fromEntries(CAUSE_COLUMNS.map((k) => [k, [...(cause?.[k] ?? [])]])), note: cause?.note ?? '' }
  let said = null
  const job = aiJob(() => { if (WINDOWS.includes(win)) win.draw() })
  const marks = (f, k) => ({ key: k, need: true, wrong: f.wrong[k], extra: f.ai.has(k) && pill(t('common.by_ai'), 'violet', 'ai') })
  const choices = (names, chosen, press, label) => h('div', { class: 'options', role: 'group', 'aria-label': label }, [...new Set([...names, ...chosen])].map((n) => h('button', { class: 'chip', type: 'button', 'aria-pressed': chosen.includes(n), onclick: () => press(n) }, h('span', { class: 'cut' }, n))))
  const win = openForm({
    title: t(cause ? 'story.cause_edit' : 'story.cause_new'), v, need: ['asset', 'category', ...CAUSE_COLUMNS],
    before: (f) => work && !cause && h('div', { class: 'ask-ai' }, job.on ? aiWaiting(job, t('story.cause_reading')) : h('div', { class: 'who' }, svg('ai'), h('span', { class: 'gap' }, said?.why || t('story.cause_ai')), btn(t('story.cause_ask'), () => job.run(() => call('ai.cause', { work }), (out) => {
      said = out
      if (v.category && v.category !== out.category) return
      f.suggest({ category: out.category, ...Object.fromEntries(CAUSE_COLUMNS.map((k) => [k, out[k]?.length ? out[k] : null])) }, out.by)
    }), 'small')), byRules(said)),
    fields: (f) => {
      const now = S.causes.find((c) => c.name === v.category)
      return [asset == null && f.pick('asset', t('common.asset'), assetOptions),
        field(t('story.category'), choices(S.causes.map((c) => c.name), v.category ? [v.category] : [], (n) => { if (n !== v.category) for (const k of CAUSE_COLUMNS) v[k] = []; f.set('category', n) }, t('story.category')), marks(f, 'category')),
        (now || v.category) && CAUSE_COLUMNS.map((k) => field(t('story.' + k), choices((now?.[k] ?? []).map((c) => c.name), v[k], (n) => f.set(k, v[k].includes(n) ? v[k].filter((x) => x !== n) : [...v[k], n]), t('story.' + k)), marks(f, k))),
        f.area('note', t('common.note'), { rows: 2 }), h('p', { class: 'tiny' }, t('story.cause_manage'))]
    },
    save: (x) => call('cause.save', x), done,
  })
  return win
}

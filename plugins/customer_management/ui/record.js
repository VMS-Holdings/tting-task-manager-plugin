// One record on a page of its own and in the panel beside a list, what it is tied to, and the history of its values.
const NARROW = matchMedia('(max-width: 900px)')
NARROW.addEventListener('change', () => { if (S && G.page === 'record') reload() })
/** Draws again with what was read last. Not while another page or panel is on its way: that one draws by itself. */
let painted = []
const markPainted = () => { painted = [G, SIDE] }
const repaint = () => { if (painted[0] === G && painted[1] === SIDE) drawAround(draw) }

function openRecord(id, ids) {
  if (G.page === 'record' && G.id !== id) TRAIL.push(G)
  const list = ['deal', 'contact', 'company'].includes(G.page) ? G.page : G.under
  return go('record', { id, ids, under: ids ? list : undefined })
}
const openPreview = (id) => setSide('preview', { id })

PAGES.record = {
  fixed: true,
  async load(g) {
    const data = await call('record', { id: g.id })
    if (!data.rec) return data
    g.under ??= data.rec.kind
    // Opened at its place, a record does not know yet which others are in the list.
    if (g.listed && !g.ids) g.ids = (await PAGES[g.under].load({ page: g.under })).ids
    if (g.tab === 'activity') data.acts = await loadStream(g.id)
    return data
  },
  draw(g, data) {
    markPainted()
    if (data.gone) return goneScreen(data)
    const tab = g.tab === 'info' && !NARROW.matches ? 'overview' : g.tab ?? 'overview'
    const body = { overview: overview, activity: streamTab, files: filesTab, info: ({ rec, ties }) => sideParts(rec, ties) }[tab]
    return h('div', { class: 'record' }, recordHead(g, data),
      h('div', { class: 'main', id: 'rec-main' }, recordTabs(g, data, tab), h('div', { role: 'tabpanel', 'aria-labelledby': `tab-${tab}` }, body(data))),
      !NARROW.matches && h('aside', { id: 'rec-side', 'aria-label': t('record.info') }, sideParts(data.rec, data.ties)))
  },
}
const goneScreen = ({ gone, into }) => nothing(t(`gone.${gone}`), gone === 'merged' ? t('record.merged_body') : t('record.purged_body'),
  gone === 'merged' && btn(t('gone.see'), () => go('record', { id: into }), 'accent'), btn(t('do.back'), back))

// ---------- the top of the record ----------
function recordHead(g, { rec, ties }) {
  const at = g.ids?.indexOf(rec.id) ?? -1
  const step = (way) => go('record', { ...g, id: g.ids[at + way] })
  const toList = () => (TRAIL.at(-1)?.page === g.under ? back() : go(g.under))
  return h('header', {},
    h('div', { class: 'crumbs' }, icoBtn('left', t('do.back'), back, { class: 'small' }), h('button', { class: 'link', type: 'button', onclick: toList }, t(`nav.${g.under}`)), rec.kind === 'deal' && svg('right', 13),
      h('span', { class: 'cut gap' }, rec.kind === 'deal' && stageOf(rec.v.stage)?.name),
      at >= 0 && [icoBtn('up', t('record.prev'), () => step(-1), { class: 'small', disabled: at === 0 }), h('span', { class: 'num' }, t('record.place', { n: at + 1, all: g.ids.length })), icoBtn('down', t('record.next'), () => step(1), { class: 'small', disabled: at === g.ids.length - 1 }), !rec.deleted_at && h('span', { class: 'bar-line' })],
      !rec.deleted_at && btn([t('do.more'), svg('down', 13)], (e) => recordMenu(e.currentTarget, rec, ties), 'quiet small', { id: 'record-more', 'aria-haspopup': 'menu' })),
    rec.deleted_at && h('div', { class: 'trashed' }, svg('trash', 15), h('span', { class: 'gap' }, t('record.trashed')), btn(t('do.restore'), () => restoreRecord(rec), 'small'), btn(t('record.purge'), () => purgeRecord(rec), 'small danger')),
    h('div', { class: 'title' }, face(rec.kind, rec.name, true),
      h('div', { class: 'gap' }, h('h1', { title: rec.name }, rec.name || t('none')), h('div', { class: 'under' }, underName(rec))), !rec.deleted_at && rounds(rec)),
    rec.kind === 'deal' && stagePath(rec))
}
/** What matters most about the record, in one line under its name. */
function underName(rec) {
  const tie = rec.primary && h('button', { class: 'link', type: 'button', onclick: () => openRecord(rec.primary.id) }, rec.primary.name)
  const value = (key, cls = '') => h('button', { class: `value-btn ${cls}`, type: 'button', disabled: !!rec.deleted_at, title: t('edit.title', { name: t(`field.${key}`) }), onclick: (e) => editValue(e.currentTarget, rec, key) }, rec.v[key] == null ? t(`record.empty_${key}`) : key === 'close' ? closeText(rec) : showValue(rec, key))
  if (rec.kind === 'deal') return [value('amount', 'num strong'), value('close'), tie, rec.calc.stuck && pill([svg('glass', 12), t('field.stuck')], 'wait')]
  if (rec.kind === 'company') return [rec.v.industry && h('span', {}, rec.v.industry), rec.v.domain && h('button', { class: 'link', type: 'button', onclick: () => openUrl(`https://${rec.v.domain}`) }, rec.v.domain), value('lifecycle')]
  return [rec.v.job && h('span', {}, rec.v.job), tie ?? (rec.v.company_text && h('span', {}, rec.v.company_text)),
    rec.v.email && h('span', { class: 'mail-line' }, h('span', { class: 'cut' }, rec.v.email), icoBtn('copy', t('record.copy_email'), () => copyText(rec.v.email), { class: 'small' })), value('lifecycle')]
}
const closeText = (rec) => h('span', { class: rec.calc.close_late ? 'late' : '' }, t(rec.calc.close_late ? 'record.close_late' : 'record.close', { day: dayText(rec.v.close) }))
const rounds = (rec) => h('div', { class: 'rounds' }, ['note', 'call', 'meeting', 'message', 'task'].map((type) => h('button', { class: 'round', type: 'button', id: `new-${type}`, onclick: () => openComposer(type, [rec.id]) }, h('span', { class: 'ring' }, svg(type, 17)), t(`kind.${type}`))))
function stagePath(rec) {
  const now = stageOf(rec.v.stage)
  const open = now?.kind !== 'lost' && now
  return h('div', { class: 'path', id: 'stage-path', role: 'group', 'aria-label': t('field.stage') }, S.stages.map((s) => {
    const here = s.id === now?.id
    const past = open && !here && s.kind === 'open' && (now.kind === 'won' || s.pos < now.pos)
    return h('button', { type: 'button', class: `${past ? 'past' : ''} ${s.kind}`, 'aria-current': here ? 'step' : null, disabled: !!rec.deleted_at, onclick: () => !here && moveDeals([rec.id], s.id, { was: rec.v.stage }) }, s.name)
  }))
}
function recordTabs(g, { total, files }, tab) {
  const one = (key, text) => h('button', { type: 'button', role: 'tab', id: `tab-${key}`, 'aria-selected': tab === key, onclick: async () => { g.tab = key; await reload(); byId('rec-main')?.scrollTo(0, 0) } }, text)
  return h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('record.tabs') }, one('overview', t('record.overview')), one('activity', t('record.activity', { n: total })), one('files', t('record.files', { n: files.length })), NARROW.matches && one('info', t('record.info')))
}

// ---------- what can be done with it ----------
function recordMenu(anchor, rec, ties) {
  menu(anchor, [
    { text: t('record.copy'), icon: 'copy', work: () => copyRecord(rec, ties) },
    rec.kind !== 'deal' && { text: t('record.merge'), icon: 'link', work: () => openPicker({ kinds: [rec.kind], not: [rec.id], many: false, add: false }, ([b]) => go('dups', { a: rec.id, b, kind: rec.kind })) },
    { text: t('history.title'), icon: 'clock', work: () => openHistory(rec.id) },
    null,
    { text: t('do.delete'), icon: 'trash', danger: true, work: () => trashRecord(rec) },
  ])
}
function copyRecord(rec, ties) {
  const v = { ...rec.v }
  delete v.email
  delete v.domain
  openCreate(rec.kind, { v, links: [...ties.company, ...ties.contact, ...ties.deal] })
}
async function trashRecord(rec) {
  if (!await confirmAsk(t('record.trash_title', { name: rec.name }), t('record.trash_body'), t('do.delete'), true)) return
  const answer = await run(() => call('rec.trash', { ids: [rec.id] }))
  if (!answer) return
  if (G.page === 'record') await back()
  undoable(t('record.trashed_now'), answer.batch)
}
async function restoreRecord(rec) {
  const answer = await run(() => call('rec.restore', { ids: [rec.id] }))
  if (answer && answerOk(answer)) say(t('record.restored'))
}
async function purgeRecord(rec) {
  if (!await confirmAsk(t('record.purge_title', { name: rec.name }), t('record.purge_body'), t('record.purge'), true)) return
  if (await run(() => call('rec.purge', { ids: [rec.id] }))) back()
}

// ---------- tabs and parts ----------
function overview(data) {
  const { rec, recent, total } = data
  const cell = (name, value) => h('div', {}, h('span', { class: 'hint' }, name), h('b', {}, value))
  return [
    h('div', { class: 'trio' }, cell(t('field.created'), dayText(isoDay(rec.created_at))), rec.kind === 'deal' ? cell(t('field.stage_days'), plain('deal', 'stage_days', rec.calc.stage_days)) : cell(t('field.lifecycle'), showValue(rec, 'lifecycle')), cell(t('field.last_activity'), showValue(rec, 'last_activity'))),
    !rec.deleted_at && [summaryBox(data), rec.kind === 'deal' && nextBox(data)],
    h('div', { class: 'section-head' }, h('h2', { class: 'gap' }, t('record.recent')), total > recent.length && btn(t('record.all_activity', { n: total }), () => byId('tab-activity').click(), 'quiet small')),
    recent.length ? h('div', { class: 'stream' }, recent.map((a) => actCard(a, rec))) : firstTalk(rec),
  ]
}
const firstTalk = (rec) => nothing([svg('message', 34), h('span', {}, t('record.first_talk'))], t('record.first_talk_body'), ...(rec.deleted_at ? [] : [btn([svg('note', 15), t('kind.note')], () => openComposer('note', [rec.id]), 'accent'), btn([svg('spark', 15), t('nav.paste')], () => openPaste(rec), 'ai')]))

const PARTS = new Map()
/** A part that folds. It stays as the person left it. */
function part(key, title, body, { open = true, action } = {}) {
  const on = PARTS.get(key) ?? open
  return h('section', { class: 'part', 'data-id': `part-${key}` }, h('header', {}, h('button', { class: 'fold', type: 'button', 'aria-expanded': on, onclick: () => { PARTS.set(key, !on); repaint() } }, svg(on ? 'down' : 'right', 14), h('span', {}, title)), action), on && h('div', { class: 'in' }, body()))
}
const sideParts = (rec, ties, pre = '', open = true) => [part(`${pre}info`, t('record.info'), () => facts(rec), { open }), ...['contact', 'company', 'deal'].filter((kind) => kind !== rec.kind || ties[kind].length).map((kind) => tiePart(rec, ties, kind, pre, open))]

const WORKED_OUT = { contact: ['created', 'last_contact', 'next_activity', 'contacts_n', 'activities_n'], company: ['created', 'last_activity', 'last_contact', 'next_activity', 'contacts_n', 'activities_n'], deal: ['weighted', 'created', 'last_contact', 'next_activity', 'contacts_n', 'activities_n'] }
function facts(rec) {
  const kind = rec.kind === 'deal' && stageOf(rec.v.stage)?.kind
  const idle = (key) => rec.v[key] == null && ((key === 'won_reason' && kind !== 'won') || (key === 'lost_reason' && kind !== 'lost') || (key === 'company_text' && rec.primary))
  const name = (key) => h('span', { class: 'hint' }, t(`field.${key}`))
  return [
    S.fields[rec.kind].filter((f) => f.edit && !idle(f.key)).map((f) => h('div', { class: 'fact-line', 'data-id': f.key },
      h('button', { class: 'fact-row', type: 'button', disabled: !!rec.deleted_at, title: t('edit.title', { name: t(`field.${f.key}`) }), onclick: (e) => editValue(e.currentTarget, rec, f.key) }, name(f.key), h('span', { class: 'value' }, factValue(rec, f))),
      f.type === 'url' && rec.v[f.key] && icoBtn('link', t('do.open'), () => openUrl(/^https?:/.test(rec.v[f.key]) ? rec.v[f.key] : `https://${rec.v[f.key]}`), { class: 'small' }),
      icoBtn('clock', t('record.history_of', { name: t(`field.${f.key}`) }), () => openHistory(rec.id, f.key), { class: 'small past-btn' }))),
    h('div', { class: 'worked-out' }, WORKED_OUT[rec.kind].map((key) => h('div', { class: 'fact-row' }, name(key), h('span', { class: 'value' }, showValue(rec, key)))),
      rec.sources.length > 0 && h('div', { class: 'fact-row hint' }, [...new Set(rec.sources.map((s) => t(`from.${s.plugin}`)))].join(', '))),
  ]
}
/** A link inside a button would be a button inside a button, so addresses stay text here. */
function factValue(rec, f) {
  if (f.key === 'prob') return plain('deal', 'prob', rec.v.prob ?? rec.calc.prob)
  if (f.type === 'url') return rec.v[f.key] ?? h('span', { class: 'none' }, t('none'))
  const all = f.type === 'email' ? rec.emails : f.type === 'domain' ? rec.domains : []
  return [showValue(rec, f.key), all.length > 1 && h('span', { class: 'hint' }, t('record.more_addresses', { n: all.length - 1 }))]
}

// ---------- ties ----------
function tiePart(rec, ties, kind, pre, open) {
  const list = ties[kind]
  const add = () => openPicker({ kinds: [kind], not: [rec.id, ...list.map((x) => x.id)], many: true, add: true }, (ids) => tieRecords(rec, ids, true))
  const row = (x) => h('div', { class: 'tied', 'data-id': `tie-${x.id}` }, face(x.kind, x.name), h('div', { class: 'what' },
    h('div', { class: 'tied-name' }, h('button', { class: 'link', type: 'button', onclick: () => openRecord(x.id) }, x.name || t('none')), x.main && kind === 'company' && list.length > 1 && pill(t('record.main'), 'brand')),
    h('div', { class: 'hint' }, kind === 'deal' ? [stageOf(x.stage)?.name, x.amount != null && money(x.amount)].filter(Boolean).join(' · ') : [...new Set([x.sub, x.email])].filter(Boolean).join(' · '))),
  !rec.deleted_at && icoBtn('dots', t('record.tie_menu', { name: x.name }), (e) => menu(e.currentTarget, [
    kind === 'company' && rec.kind !== 'company' && !x.main && { text: t('record.make_main'), icon: 'check', work: () => mainTie(rec, x.id) },
    { text: t('record.untie'), icon: 'x', work: () => tieRecords(rec, [x.id], false) },
  ]), { class: 'small', 'aria-haspopup': 'menu' }))
  return part(`${pre}${kind}`, t(`record.ties_${kind}`, { n: list.length }), () => (list.length ? list.map(row) : h('p', { class: 'hint' }, t(`record.no_${kind}`))),
    { open, action: !rec.deleted_at && btn([svg('plus', 14), t('do.add')], add, 'quiet small', { id: `${pre}tie-${kind}` }) })
}
async function tieRecords(rec, ids, on) {
  const answer = await run(() => call('link', { a: rec.id, b: ids, on }))
  if (answer && answerOk(answer)) undoable(t(on ? 'record.tied' : 'record.untied'), answer.batch)
}
async function mainTie(rec, company) {
  const answer = await run(() => call('link.main', { id: rec.id, company }))
  if (answer && answerOk(answer)) undoable(t('say.saved'), answer.batch)
}

// ---------- the panel beside a list ----------
PANELS.preview = {
  load: ({ id }) => call('record', { id }),
  draw(side, data) {
    markPainted()
    const still = byId('side').querySelector('.side.peek-panel')
    const frame = (body, foot) => h('aside', { class: 'side peek-panel' + (still ? ' still' : ''), 'aria-label': t('do.preview') }, h('header', {}, h('h2', { class: 'gap' }, t('do.preview')), icoBtn('x', t('do.close'), () => setSide(null))), h('div', { class: 'in', id: 'peek-in' }, body), foot && h('footer', {}, foot))
    if (data.gone) return frame(h('p', {}, t(`gone.${data.gone}`)))
    const { rec, ties, recent } = data
    const ids = shown.page?.ids
    return frame([
      h('div', { class: 'peek-top' }, h('div', { class: 'title' }, face(rec.kind, rec.name, true), h('div', { class: 'gap' }, h('h2', {}, rec.name || t('none')), h('div', { class: 'under' }, rec.kind === 'deal' && stagePill(rec.v.stage), underName(rec)))), rec.deleted_at ? h('p', { class: 'hint' }, t('record.trashed')) : rounds(rec)),
      !rec.deleted_at && part('peek-summary', t('ai.summary'), () => summaryBox(data)),
      part('peek-recent', t('record.recent'), () => (recent.length ? h('div', { class: 'stream' }, recent.map((a) => actCard(a, rec))) : h('p', { class: 'hint' }, t('ai.no_activity')))),
      sideParts(rec, ties, 'peek-', false),
    ], btn(t('record.see_all'), () => openRecord(rec.id, Array.isArray(ids) && ids.includes(rec.id) ? ids : undefined), 'accent', { id: 'peek-all' }))
  },
}

// ---------- history ----------
async function openHistory(id, key) {
  const read = () => call('history', { id, field: key })
  let rows
  try { rows = (await read()).rows } catch (e) { return sayError(e) }
  const revert = async (row) => {
    const answer = await run(() => call('rec.revert', { history: row.id }))
    if (!answer || !answerOk(answer)) return
    undoable(t('history.reverted'), answer.batch)
    rows = (await read().catch(() => ({ rows }))).rows
    win.redraw()
  }
  const win = openWindow(() => ({
    title: key ? t('record.history_of', { name: t(`field.${key}`) }) : t('history.title'),
    body: rows.length ? h('ol', { class: 'past-list' }, rows.map((r) => h('li', { 'data-id': r.id },
      h('div', { class: 'gap' }, h('b', {}, t(`field.${r.field}`)), h('p', { class: 'past-change' }, h('span', { class: 'was' }, r.old_text || t('none')), svg('right', 13), h('span', {}, r.new_text || t('none'))), h('p', { class: 'hint' }, `${momentText(r.at)} · ${t(`history.how.${r.how}`)}`)),
      btn(t('history.revert', { value: r.old_text || t('none') }), () => revert(r), 'small', { title: t('history.revert', { value: r.old_text || t('none') }) })))) : nothing(t('history.none')),
  }), { size: 'mid' })
}

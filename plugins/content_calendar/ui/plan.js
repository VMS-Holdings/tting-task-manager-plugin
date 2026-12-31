// Planning: ideas by stage, templates to start from, and feeds to find something in.
const P = { picking: null, naming: null, adding: false, stage: '', tpl: { find: '', whom: '', cat: '', channel: '' }, feeds: null, items: [], more: false, at: {}, busy: false, asked: 0, rev: 0, kept: new Set(), url: '' }
const CAT_COLORS = { intro: 'violet', know: 'teal', happened: 'yellow', ask: 'blue', news: 'pink', behind: 'orange', roundup: 'green', season: 'red', mine: 'gray' }
const planRoot = () => document.querySelector('[data-plan]')
const drawPlanAgain = () => { const root = planRoot(); if (root) { drawPlan(root); fitRows() } }
const ideaOf = (id) => S.ideas.find((x) => x.id === id)
const stageName = (id) => S.stages.find((x) => x.id === id)?.name ?? t('plan.none')
const inStage = (id) => S.ideas.filter((x) => (x.stage_id ?? null) === (id ?? null))

function drawPlan(root) {
  root.dataset.plan = ''
  if (composing && root.contains(document.activeElement)) return whenTyped(() => { if (root.isConnected) drawPlan(root) })
  const at = new Map([...root.querySelectorAll('[data-scroll]')].map((x) => [x.dataset.scroll, [x.scrollLeft, x.scrollTop]]))
  const tab = U.plan_tab || 'ideas'
  keepCursor(() => {
    fill(root,
      h('div', { class: 'head' }, menuButton(), h('h1', {}, t('plan.title'))),
      h('div', { class: 'tabs', role: 'tablist' }, ['ideas', 'templates', 'feeds'].map((x) => h('button', { type: 'button', role: 'tab', id: `tab-${x}`, 'data-id': `tab-${x}`, 'data-tab': x, 'aria-selected': String(x === tab), onclick: () => { P.picking = null; U.plan_tab = x; draw() } }, t(`plan.${x}`)))),
      tab === 'ideas' ? ideasTab() : tab === 'templates' ? templatesTab() : feedsTab())
    for (const x of root.querySelectorAll('[data-scroll]')) if (at.has(x.dataset.scroll)) [x.scrollLeft, x.scrollTop] = at.get(x.dataset.scroll)
  })
  markHere()
}
addEventListener('keydown', (e) => { if (e.key === 'Escape' && P.picking && !pops.length && !dialogs.length) { P.picking = null; drawPlanAgain() } })

// ---------- ideas ----------
/** Tag 0 stands for no tag, stage 0 for no stage. */
const ideaFilter = () => (U.idea_filter ??= { tags: [], stages: [] })
function ideasShown() {
  const { tags, stages } = ideaFilter(), gallery = U.idea_look === 'gallery'
  return S.ideas.filter((x) => (!tags.length || (x.tags.length ? x.tags.some((g) => tags.includes(g)) : tags.includes(0))) && (!gallery || !stages.length || stages.includes(x.stage_id ?? 0)))
}
/** A list of choices that stays open while several are chosen. options: `[value, label, dot colour?]` */
function pickMany(anchor, label, options, chosen, onchange, foot) {
  let now = [...chosen]
  const rows = h('div', { class: 'pop-list' })
  const show = () => keepCursor(() => fill(rows, options.map(([v, text, color]) => h('button', { type: 'button', id: `many-${v}`, class: 'pop-main line', role: 'menuitemcheckbox', 'aria-checked': String(now.includes(v)), onclick: () => { now = now.includes(v) ? now.filter((x) => x !== v) : [...now, v]; onchange(now); show() } },
    color && h('i', { class: 'dot-tag', style: `--tc:var(--t-${color})` }), h('span', { class: 'gap cut' }, text), now.includes(v) && svg('check', 15))),
  now.length > 0 && h('div', { class: 'pop-foot' }, btn(t('plan.clear_filter'), () => { now = []; onchange(now); show() }, 'small quiet', { icon: 'x' }))))
  show()
  pop(anchor, [rows, foot && h('div', { class: 'pop-foot' }, foot)], { label, width: 250 })
}
function ideasTab() {
  const filter = ideaFilter(), gallery = U.idea_look === 'gallery'
  const untagged = [...S.ideas, ...S.posts.filter((p) => p.status !== 'posted')].filter((x) => !x.tags.length).length
  const change = (key) => (now) => { filter[key] = now; draw() }
  const tools = h('div', { class: 'tools', 'data-fit': true },
    btn(t('plan.make'), () => openMaker('make'), 'ai', { icon: 'wand', id: 'make-ideas' }),
    btn(t('plan.split'), () => openMaker('split'), 'quiet s1', { icon: 'split', id: 'split-notes', title: t('plan.split') }),
    (maker?.state === 'wait' || tagger?.state === 'wait') && h('button', { type: 'button', class: 'btn quiet small s2', id: 'ai-busy', 'data-id': 'ai-busy', title: t('ideas.meanwhile'), onclick: () => maker?.state === 'wait' ? showMaker() : showTagger() }, spin(), t(maker?.state !== 'wait' ? 'ai.tags_waiting' : maker.kind === 'split' ? 'ideas.waiting_split' : 'ideas.waiting')),
    h('span', { class: 'gap' }),
    gallery && btn(t('plan.stages'), (e) => pickMany(e.currentTarget, t('plan.stages'), [[0, t('plan.none')], ...S.stages.map((x) => [x.id, x.name])], filter.stages, change('stages')), filter.stages.length ? 'on s2' : 'quiet s2', { icon: 'filter', id: 'idea-stages', title: t('plan.stages'), n: filter.stages.length || null, after: 'down' }),
    btn(t('plan.tags'), (e) => pickMany(e.currentTarget, t('plan.tags'), [...S.tags.map((x) => [x.id, x.name, x.color]), [0, t('plan.untagged')]], filter.tags, change('tags'), untagged >= 3 && S.tags.length > 0 && btn(t('plan.tag_all'), openTagger, 'small ai', { icon: 'wand', id: 'tag-all' })), filter.tags.length ? 'on s2' : 'quiet s2', { icon: 'tag', id: 'idea-tags', title: t('plan.tags'), n: filter.tags.length || null, after: 'down' }),
    seg(gallery ? 'gallery' : 'board', [['board', t('plan.board'), 'board'], ['gallery', t('plan.gallery'), 'grid']], (v) => { U.idea_look = v; draw() }, { class: 'seg s4' }),
    btn(t('plan.new'), () => openIdea(), 's3', { icon: 'plus', id: 'new-idea', title: t('plan.new') }))
  const shown = ideasShown()
  const body = !S.ideas.length && !gallery ? h('div', { class: 'body column' }, noIdeas(), board(shown)) : !S.ideas.length ? h('div', { class: 'body' }, noIdeas())
    : !shown.length ? h('div', { class: 'body' }, empty('filter', t('plan.no_match'), '', btn(t('plan.clear_filter'), () => { U.idea_filter = { tags: [], stages: [] }; draw() })))
      : h('div', { class: 'body' }, gallery ? h('div', { class: 'wall', 'data-scroll': 'wall' }, h('div', { class: 'masonry' }, [...shown].sort((a, b) => b.created - a.created || b.id - a.id).map((x) => ideaCard(x, true)))) : board(shown))
  return [tools, body, P.picking && pickBar()]
}
const noIdeas = () => empty('bulb', t('plan.empty'), t('plan.empty_body'), btn(t('plan.new'), () => openIdea(), 'accent', { icon: 'plus' }), btn(t('plan.make'), () => openMaker('make'), 'ai', { icon: 'wand' }), btn(t('plan.split'), () => openMaker('split'), '', { icon: 'split' }))

function board(shown) {
  const column = (stage) => {
    const id = stage?.id ?? null, list = shown.filter((x) => (x.stage_id ?? null) === id)
    const name = P.naming && P.naming.id === id ? nameBox('stage-name', stage.name, (v) => call('stage.save', { id, rev: P.naming.rev, name: v }), () => { P.naming = null }) : h('span', { class: 'one' }, stage?.name ?? t('plan.none'))
    return h('section', { class: 'col', 'data-stage': id ?? 0, 'data-id': `col-${id ?? 0}`, 'aria-label': stage?.name ?? t('plan.none') },
      h('header', {}, name, h('span', { class: 'count' }, list.length), h('span', { class: 'gap' }),
        icoBtn('plus', `${t('plan.new')} · ${stage?.name ?? t('plan.none')}`, () => openIdea({ stage_id: id }), { class: 'small', size: 15 }),
        stage && icoBtn('dots', t('common.actions', { name: stage.name }), (e) => stageMenu(e.currentTarget, stage), { class: 'small', size: 15, id: `stage-${id}` })),
      h('div', { class: 'list', 'data-scroll': `stage-${id ?? 0}` }, list.map((x) => ideaCard(x))),
      h('button', { type: 'button', class: 'new-in', 'data-id': `new-in-${id ?? 0}`, onclick: () => openIdea({ stage_id: id }) }, svg('plus', 15), t('plan.new')))
  }
  return h('div', { class: 'board', 'data-scroll': 'board' }, column(null), S.stages.map(column),
    P.adding ? h('section', { class: 'col new-col' }, h('header', {}, nameBox('new-stage', '', (v) => call('stage.save', { name: v }), () => { P.adding = false })))
      : h('button', { type: 'button', class: 'new-stage', id: 'add-stage', 'data-id': 'add-stage', onclick: () => { P.adding = true; drawPlanAgain(); const box = byId('new-stage'); box?.focus({ preventScroll: true }); const board = box?.closest('.board'); if (board) board.scrollLeft = board.scrollWidth } }, svg('plus', 15), t('plan.new_stage')))
}
/** A name written in place: Enter keeps it, Esc and an empty name do not. */
function nameBox(id, value, save, close) {
  let done = false
  const end = async (keep, el) => {
    if (done) return
    done = true
    const v = el.value.trim(), work = keep && v && v !== value && save(v)
    close()
    if (work) await run(() => work); else drawPlanAgain()
  }
  return h('input', { class: 'field small-field', id, 'data-id': id, value, maxlength: 40, placeholder: t('plan.stage_name'), 'aria-label': t('plan.stage_name'), onblur: (e) => { if (!replacing && e.target.isConnected) end(true, e.target) }, onkeydown: (e) => {
    if (e.isComposing) return
    if (e.key === 'Enter') { e.preventDefault(); end(true, e.target) }
    if (e.key === 'Escape') { e.stopPropagation(); end(false, e.target) }
  } })
}
/** The name of a stage changed elsewhere while another one is typed for it: what is typed stays, and saving it is up to the person. */
function followNaming() {
  const now = P.naming && S.stages.find((x) => x.id === P.naming.id)
  if (P.naming && !now) { P.naming = null; return say(t('error.gone'), { error: true }) }
  if (!now || now.rev === P.naming.rev) return
  if (now.name !== P.naming.name && byId('stage-name')?.value !== P.naming.name) say(t('plan.stage_changed', { name: now.name }), { error: true, ms: 6000 })
  Object.assign(P.naming, { name: now.name, rev: now.rev })
}
function stageMenu(anchor, stage) {
  const i = S.stages.findIndex((x) => x.id === stage.id)
  menu(anchor, [
    { label: t('common.rename'), icon: 'edit', act: () => { P.naming = { id: stage.id, name: stage.name, rev: stage.rev }; drawPlanAgain(); const b = byId('stage-name'); b?.focus(); b?.select() } },
    { label: t('plan.stage_left'), icon: 'left', off: i === 0, act: () => run(() => call('stage.move', { id: stage.id, by: -1 })) },
    { label: t('plan.stage_right'), icon: 'right', off: i === S.stages.length - 1, act: () => run(() => call('stage.move', { id: stage.id, by: 1 })) },
    '-', { label: t('common.delete'), icon: 'trash', danger: true, act: async () => {
      if (await confirmAsk(t('plan.stage_delete', { name: stage.name }), t('plan.stage_delete_body', { n: inStage(stage.id).length }), t('common.delete'), true)) await run(() => call('stage.delete', { id: stage.id }))
    } }])
}

function ideaCard(x, gallery = false) {
  const picked = P.picking?.has(x.id)
  const open = (e) => {
    if (e.target.closest('.icon, .link')) return
    if (!P.picking) return openIdea({ id: x.id })
    picked ? P.picking.delete(x.id) : P.picking.add(x.id)
    drawPlanAgain()
  }
  const el = h('article', { class: `idea${picked ? ' picked' : ''}`, 'data-idea': x.id, id: `idea-${x.id}`, 'data-id': `idea-${x.id}`, tabindex: '0', role: 'button', 'aria-pressed': P.picking ? !!picked : null, 'aria-label': x.title || x.body.slice(0, 60) || t('plan.untitled'), onclick: open, onkeydown: (e) => { if (e.target === el && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); open(e) } } },
    x.thumb && h('div', { class: 'top-pic' }, thumb(x.thumb), x.video && h('span', { class: 'film' }, svg('play', 18))),
    h('div', {}, x.title && h('h3', { class: 'two' }, x.title), x.body && h('p', { class: 'three' }, x.body), !x.title && !x.body && h('p', {}, t('plan.untitled')),
      x.tags.length > 0 && h('div', { class: 'tags' }, x.tags.map(tagPill)),
      gallery && h('span', { class: 'stage-of' }, svg('board', 12), h('span', { class: 'cut' }, stageName(x.stage_id))),
      x.posts.length > 0 && h('button', { class: 'link small-link', type: 'button', onclick: () => showPosts(x.posts) }, t('plan.posts', { n: x.posts.length }))),
    P.picking ? h('span', { class: 'tick', 'aria-hidden': 'true' }, picked && svg('check', 14)) : icoBtn('dots', t('common.actions', { name: x.title || t('plan.untitled') }), (e) => ideaMenu(e.currentTarget, x), { class: 'small', size: 15, id: `idea-more-${x.id}` }))
  if (!P.picking && !gallery) draggable(el, { start: () => document.querySelectorAll('.drop-line').forEach((n) => n.remove()), over: (px, py) => {
    const col = under(px, py, '.col[data-stage]')
    document.querySelectorAll('.drop-line').forEach((n) => n.remove())
    if (col) { const list = col.querySelector('.list'), next = cardBelow(list, x.id, py); list.insertBefore(h('div', { class: 'drop-line' }), next) }
    return col
  }, drop: (col, _, py) => {
    const next = cardBelow(col.querySelector('.list'), x.id, py)
    document.querySelectorAll('.drop-line').forEach((n) => n.remove())
    moveIdea(x, +col.dataset.stage || null, next ? +next.dataset.idea : null)
  } })
  return el
}
const cardBelow = (list, own, y) => [...list.querySelectorAll('.idea')].find((n) => +n.dataset.idea !== own && (() => { const r = n.getBoundingClientRect(); return y < r.top + r.height / 2 })()) ?? null
async function moveIdea(x, stage_id, before) {
  const list = inStage(stage_id), i = list.findIndex((y) => y.id === x.id)
  if (i >= 0 && (list[i + 1]?.id ?? null) === before) return
  const r = await run(() => call('idea.move', { id: x.id, rev: x.rev, stage_id, before }))
  if (r) sayUndo(t('plan.moved', { stage: stageName(stage_id) }), r.undo)
}
function ideaMenu(anchor, x) {
  menu(anchor, [
    { label: t('plan.to_post'), icon: 'edit', act: () => ideaToPost(x.id) },
    { label: t('common.edit'), icon: 'open', act: () => openIdea({ id: x.id }) },
    { label: t('plan.move'), icon: 'board', more: () => [null, ...S.stages.map((s) => s.id)].map((id) => ({ label: stageName(id), on: (x.stage_id ?? null) === id, act: () => { if ((x.stage_id ?? null) !== id) moveIdea(x, id, inStage(id)[0]?.id ?? null) } })) },
    { label: t('plan.duplicate'), icon: 'copy', act: () => run(() => call('idea.duplicate', { id: x.id })) },
    { label: t('plan.pick'), icon: 'done', act: () => { P.picking = new Set([x.id]); drawPlanAgain() } },
    '-', { label: t('common.delete'), icon: 'trash', danger: true, act: () => deleteIdeas([x.id]) }])
}
async function deleteIdeas(ids) {
  if (!(await confirmAsk(t('plan.delete_title', { n: ids.length }), t('plan.delete_body'), t('common.delete'), true))) return false
  P.picking = null
  const r = await run(() => call('idea.delete', { ids }))
  if (r) say(t('common.deleted'))
  return !!r
}
function pickBar() {
  for (const id of P.picking) if (!ideaOf(id)) P.picking.delete(id)
  const n = P.picking.size, all = ideasShown().map((x) => x.id)
  return h('div', { class: 'pick-bar', role: 'toolbar' }, h('b', {}, t('plan.picked', { n })), btn(t('common.select_all'), () => { P.picking = new Set(all); drawPlanAgain() }, 'quiet small', { id: 'pick-all' }), h('span', { class: 'gap' }), btn(t('plan.delete_n', { n }), () => deleteIdeas([...P.picking]), 'danger small', { icon: 'trash', id: 'delete-picked', disabled: !n }), icoBtn('x', t('common.close'), () => { P.picking = null; drawPlanAgain() }, { class: 'small', id: 'pick-end' }))
}
async function ideaToPost(id) {
  try {
    const { idea, files } = await call('idea.get', { id })
    openCompose({ idea_id: id, text: idea.body, tags: idea.tags, files: idea.files.map((f) => files[f] ?? f) })
  } catch (e) { sayError(e); load() }
}

// ---------- the window of one idea ----------
async function openIdea(o = {}) {
  const v = { id: o.id, title: o.title ?? '', body: o.body ?? '', stage_id: o.stage_id ?? null, tags: [], files: [] }
  const c = { files: {}, sending: [], failed: [], dirty: !!(o.title || o.body), ai: null, conflict: null, busy: false }
  const read = async () => {
    const { idea, files } = await call('idea.get', { id: v.id })
    Object.assign(v, { rev: idea.rev, title: idea.title, body: idea.body, stage_id: idea.stage_id ?? null, tags: [...idea.tags], files: [...idea.files] })
    c.files = files; c.dirty = false; c.conflict = null
  }
  if (v.id) try { await read() } catch (e) { sayError(e); return load() }
  const changed = () => { c.dirty = true; lines() }
  const el = { files: h('div', { class: 'c-lines' }), lines: h('div', { class: 'c-lines' }), ai: h('div'), text: h('div', { class: 'idea-text' }), stage: h('span', { class: 'inline' }) }
  Object.assign(c, { key: () => 0, ids: () => v.files, setIds: (_, ids) => { v.files = ids; changed() }, most: () => FILES_MOST, locked: () => false, drawn: () => { if (el.files.isConnected) keepCursor(() => fill(el.files, fileStrip(c))) } })
  const lines = () => fill(el.lines, c.conflict && h('div', { class: 'note-line', role: 'alert' }, svg('warn'), h('span', { class: 'gap' }, t(c.conflict === 'gone' ? 'idea.gone' : 'idea.conflict')),
    c.conflict !== 'gone' && btn(t('compose.conflict_take'), async () => { try { await read(); all() } catch (e) { sayError(e) } }, 'small'),
    btn(t('idea.conflict_keep'), () => { v.id = undefined; v.rev = undefined; c.conflict = null; save() }, 'small')))
  const texts = () => fill(el.text,
    h('input', { class: 'idea-title', id: 'idea-title', value: v.title, maxlength: 150, placeholder: t('idea.title_ph'), 'aria-label': t('idea.title'), 'data-focus': !v.id, oninput: (e) => { v.title = e.target.value; changed() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); byId('idea-body')?.focus() } } }),
    paper({ id: 'idea-body', value: v.body, max: 10000, label: t('idea.body'), placeholder: t('idea.body_ph'), oninput: (x) => { const had = !blank(v.body); v.body = x; changed(); if (had === blank(x)) ai() } }))
  const ai = () => whenTyped(() => keepCursor(() => fill(el.ai, c.ai && h('div', { class: 'idea-ai' }, h('div', { class: 'pop-head' }, h('b', { class: 'gap' }, t('idea.polish')), icoBtn('x', t('common.close'), () => { c.ai.token++; c.ai = null; ai() }, { class: 'small' })), aiBox(c.ai, {
    text: () => v.body, service: null, kind: null, source: null, drawn: () => { if (c.ai && el.ai.isConnected) ai() },
    replace: (x) => { const was = v.body; write(x); say(t('ai.replaced'), { act: [t('common.undo'), () => write(was)] }) }, insert: (x) => write(`${v.body.trimEnd()}\n\n${x}`.trimStart()),
  })))))
  const write = (x) => { v.body = x; changed(); texts(); ai() }
  const heads = () => keepCursor(() => fill(el.stage,
    btn(stageName(v.stage_id), (e) => menu(e.currentTarget, [null, ...S.stages.map((s) => s.id)].map((id) => ({ label: stageName(id), on: v.stage_id === id, act: () => { v.stage_id = id; changed(); heads() } }))), 'small', { icon: 'board', after: 'down', id: 'idea-stage', 'aria-label': `${t('idea.stage')}: ${stageName(v.stage_id)}` }),
    h('button', { type: 'button', class: 'btn small tags-btn', id: 'idea-tagged', onclick: (e) => pickTags(e.currentTarget, v.tags, (ids) => { v.tags = ids; changed(); heads() }) }, tagsLabel(v.tags), svg('down', 13))))
  const all = () => { heads(); texts(); c.drawn(); lines(); ai() }
  /** Gives the id, or null when it was not saved. */
  const store = async () => {
    if (c.busy) return null
    if (c.sending.length) { await Promise.all(c.sending.map((x) => x.done)) }
    if (blank(v.title) && blank(v.body)) { say(t('idea.need'), { error: true }); return null }
    if (v.id && !c.dirty) return v.id
    c.busy = true
    try {
      const r = await call('idea.save', { ...v, title: v.title.trim() })
      if (r.conflict) { c.conflict = r.conflict; lines(); return null }
      Object.assign(v, r); c.dirty = false
      return r.id
    } catch (e) { sayError(e); return null } finally { c.busy = false }
  }
  const save = async () => { if (await store()) { await box.close(true); await load(); say(t('common.saved')) } }
  const box = dialog((b) => ({
    head: [h('h2', {}, t(v.id ? 'idea.edit' : 'idea.new')), h('span', { class: 'gap' }), el.stage, closeX(b)],
    body: [el.lines, el.text, el.files, el.ai],
    foot: [icoBtn('smile', t('compose.emoji'), (e) => pickEmoji(e.currentTarget, (x) => putAtCursor(byId('idea-body'), x)), { size: 18 }), btn(t('idea.polish'), () => { c.ai ??= newAsk(); ai(); setTimeout(() => el.ai.scrollIntoView({ block: 'end', behavior: 'smooth' })) }, 'quiet', { icon: 'wand', id: 'idea-polish' }), h('span', { class: 'gap' }),
      btn(t('idea.to_post'), async () => { const id = await store(); if (id) { await box.close(true); await load(); ideaToPost(id) } }, '', { id: 'idea-post' }), btn(t('idea.save'), save, 'accent', { id: 'idea-save' })],
  }), { width: 720, cls: 'idea-window', label: t(v.id ? 'idea.edit' : 'idea.new'), leave: () => !c.dirty || (blank(v.title) && blank(v.body) && !v.files.length && !v.id) || confirmAsk(t('idea.leave_title'), '', t('idea.leave'), true) })
  box.files = c
  box.follow = async () => {
    const now = v.id && ideaOf(v.id)
    if (!v.id || c.busy || c.conflict || now?.rev === v.rev) return
    if (now && !c.dirty && !c.sending.length) try { await read(); return whenTyped(all) } catch (e) { console.warn(e) }
    c.conflict = now ? 'changed' : 'gone'
    lines()
  }
  dropZone(box.el, c)
  box.el.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); e.stopPropagation(); save() } })
  all()
  byId(v.id ? 'idea-body' : 'idea-title')?.focus({ preventScroll: true })
}

// ---------- ideas from AI. The asking goes on while its window is closed. ----------
let maker = null
let tagger = null
const toolsAgain = () => { if (U.area === 'plan') drawPlanAgain() }
function openMaker(kind) {
  if (!maker || (maker.kind !== kind && maker.state !== 'wait')) maker = { kind, state: 'ask', what: S.who?.what ?? '', whom: S.who?.whom ?? '', text: maker?.text ?? '', items: [], stage: S.stages[0]?.id ?? null, token: 0 }
  showMaker()
}
async function makeIdeas(m) {
  const token = ++m.token
  if (m.kind === 'make') { S.who = { what: m.what.trim(), whom: m.whom.trim() }; call('settings.set', { who: S.who }).catch((e) => console.warn(e)) }
  m.state = 'wait'; m.show?.(); toolsAgain()
  let r
  try { r = await (m.kind === 'make' ? call('ai.ideas', S.who) : call('ai.split', { text: m.text })) } catch (e) {
    if (m.token !== token) return
    m.state = 'ask'; m.show?.(); toolsAgain(); return sayError(e)
  }
  if (m.token !== token) return
  Object.assign(m, { state: 'done', by: r.by, items: r.items.map((x) => ({ ...x, on: true })) })
  toolsAgain()
  if (m.show) m.show(); else say(t('ideas.result', { n: m.items.length }), { act: [t('ideas.look'), showMaker], ms: 20000 })
}
function showMaker() {
  const m = maker, making = m.kind === 'make'
  if (m.show) return
  const name = t(making ? 'plan.make' : 'plan.split')
  const picked = () => m.items.filter((x) => x.on && !(blank(x.title) && blank(x.body)))
  const ready = () => making ? !blank(m.what) : !blank(m.text)
  const ask = (box) => making ? [h('h3', { class: 'ask-title' }, t('ideas.title')),
    labelled(t('ideas.what'), h('textarea', { class: 'field', id: 'ideas-what', rows: 2, maxlength: 500, value: m.what, placeholder: t('ideas.what_ph'), 'data-focus': true, oninput: (e) => { m.what = e.target.value; go(box) } })),
    labelled(t('ideas.whom'), h('textarea', { class: 'field', id: 'ideas-whom', rows: 2, maxlength: 500, value: m.whom, placeholder: t('ideas.whom_ph'), oninput: (e) => { m.whom = e.target.value } })), h('p', { class: 'hint' }, t('ideas.sent'))]
    : [h('h3', { class: 'ask-title' }, t('ideas.split_title')), h('textarea', { class: 'field', id: 'ideas-text', rows: 9, maxlength: 5000, value: m.text, placeholder: t('ideas.split_ph'), 'aria-label': t('ideas.split_title'), 'data-focus': true, oninput: (e) => { m.text = e.target.value; go(box) } }), h('p', { class: 'hint' }, t('ideas.split_sent'))]
  const go = () => { const b = byId('ideas-go'); if (b) b.disabled = !ready() }
  const count = () => { const b = byId('ideas-save'), n = picked().length; if (b) { b.textContent = t('ideas.save', { n }); b.disabled = !n } }
  const row = (x, i) => h('div', { class: `pick-row${x.on ? '' : ' off'}` }, h('input', { type: 'checkbox', checked: x.on, 'aria-label': t('ideas.include', { title: x.title }), onchange: (e) => { x.on = e.target.checked; e.target.closest('.pick-row').classList.toggle('off', !x.on); count() } }),
    h('div', { class: 'made' }, h('input', { class: 'bare bold', id: `made-title-${i}`, value: x.title, maxlength: 150, placeholder: t('idea.title'), 'aria-label': t('idea.title'), oninput: (e) => { x.title = e.target.value; count() } }), paper({ id: `made-body-${i}`, value: x.body, max: 10000, label: t('idea.body'), oninput: (v) => { x.body = v; count() } }),
      x.tags?.length > 0 && h('div', { class: 'tags' }, x.tags.map(tagPill)), x.check && h('p', { class: 'stop-line' }, svg('warn', 14), h('span', {}, t('ideas.check')))))
  const box = dialog((b) => {
    const head = [h('span', { class: 'btn ai still' }, svg('wand'), name), h('span', { class: 'gap' }), closeX(b)]
    if (m.state === 'wait') return { head, body: [h('p', {}, t(making ? 'ideas.waiting' : 'ideas.waiting_split')), h('div', { class: 'waiting' }, [1, 2, 3].map(() => h('div', { class: 'shimmer' })))],
      foot: [spin(), h('span', { class: 'hint', role: 'status' }, t('ideas.meanwhile')), h('span', { class: 'gap' }), btn(t('common.stop'), () => { m.token++; m.state = 'ask'; m.show(); toolsAgain() }, '', { icon: 'stop', id: 'ideas-stop' })] }
    if (m.state === 'done') return { head, body: [m.by === 'rules' && h('p', { class: 'note-line' }, svg('warn'), h('span', {}, t(making ? 'ideas.by_rules' : 'ideas.split_rules'))), h('h3', { class: 'ask-title' }, m.items.length ? t('ideas.result', { n: m.items.length }) : t('ideas.nothing')), m.items.map(row)],
      foot: [btn(t(making ? 'common.again' : 'common.back'), () => { if (making) return makeIdeas(m); m.state = 'ask'; m.show() }, 'quiet', { icon: making ? 'refresh' : 'left', id: 'ideas-again' }), h('span', { class: 'gap' }),
        select(m.stage ?? '', [['', t('plan.none')], ...S.stages.map((s) => [s.id, s.name])], (x) => { m.stage = x ? +x : null }, { class: 'field fit', 'aria-label': t('ideas.stage'), id: 'ideas-stage' }),
        btn(t('ideas.save', { n: picked().length }), async () => {
          const items = picked().map(({ title, body, tags }) => ({ title: title.trim(), body, tags: (tags ?? []).filter(tagOf) }))
          try { const r = await call('ideas.add', { items, stage_id: m.stage }); maker = null; await b.close(true); await load(); sayUndo(t('ideas.saved', { n: items.length }), r.undo) } catch (e) { sayError(e) }
        }, 'accent', { id: 'ideas-save', disabled: !picked().length })] }
    return { head, body: ask(b), foot: [btn(t(making ? 'ideas.go' : 'ideas.split_go'), () => makeIdeas(m), 'big accent wide', { id: 'ideas-go', disabled: !ready() })] }
  }, { width: m.kind === 'make' ? 480 : 560, cls: 'maker', label: name, onclose: () => { m.show = null } })
  m.show = () => { if (box.el.isConnected) box.redraw() }
}

function openTagger() {
  if (tagger?.state !== 'wait') {
    const g = tagger = { state: 'wait', token: 1, items: [] }
    call('ai.tags').then((r) => {
      if (tagger !== g) return
      Object.assign(g, { state: 'done', by: r.by, items: r.items.map((x) => ({ ...x, on: true })) })
      toolsAgain()
      if (g.show) g.show(); else say(t('ai.tags_title'), { act: [t('ideas.look'), showTagger], ms: 20000 })
    }).catch((e) => { if (tagger !== g) return; tagger = null; g.end?.(); toolsAgain(); sayError(e) })
    toolsAgain()
  }
  showTagger()
}
function showTagger() {
  const g = tagger
  if (!g || g.show) return
  const on = () => g.items.filter((x) => x.on)
  const box = dialog((b) => {
    const head = [h('span', { class: 'btn ai still' }, svg('wand'), t('ai.tags_title')), h('span', { class: 'gap' }), closeX(b)]
    if (g.state === 'wait') return { head, body: [h('p', {}, t('ai.tags_waiting')), h('div', { class: 'waiting' }, [1, 2, 3].map(() => h('div', { class: 'shimmer' })))], foot: [spin(), h('span', { class: 'hint', role: 'status' }, t('ideas.meanwhile')), h('span', { class: 'gap' }), btn(t('common.stop'), () => { tagger = null; b.close(true); toolsAgain() }, '', { icon: 'stop' })] }
    return { head, body: [g.by === 'rules' && h('p', { class: 'note-line' }, svg('warn'), h('span', {}, t('ai.tags_rules'))), g.items.length ? g.items.map((x, i) => h('label', { class: `pick-row${x.on ? '' : ' off'}` }, h('input', { type: 'checkbox', id: `tag-row-${i}`, checked: x.on, onchange: (e) => { x.on = e.target.checked; keepCursor(() => b.redraw()) } }),
      h('div', { class: 'made' }, h('span', { class: 'two' }, h('small', { class: 'hint' }, t(`fill.${x.kind === 'idea' ? 'idea' : 'draft'}`), ' · '), x.title || t('plan.untitled')), h('div', { class: 'tags' }, x.tags.map(tagPill))))) : empty('tag', t('ai.tags_none'))],
      foot: g.items.length ? [h('span', { class: 'gap' }), btn(t('common.cancel'), () => b.close(), 'quiet'), btn(t('ai.tags_save', { n: on().length }), async () => {
        const items = on().map(({ kind, id, tags }) => ({ kind, id, tags }))
        try { const r = await call('tags.apply', { items }); tagger = null; await b.close(true); await load(); sayUndo(t('ai.tags_done', { n: r.n }), r.undo) } catch (e) { sayError(e) }
      }, 'accent', { id: 'tags-save', disabled: !on().length })] : [h('span', { class: 'gap' }), btn(t('common.close'), () => b.close())] }
  }, { width: 520, label: t('ai.tags_title'), onclose: () => { g.show = null } })
  g.show = () => { if (box.el.isConnected) box.redraw() }
  g.end = () => box.close(true)
}

// ---------- templates ----------
const templateOf = (x) => ({ ...x, title: t(`tpl.${x.id}.title`), about: t(`tpl.${x.id}.about`), body: t(`tpl.${x.id}.body`) })
const mineOf = (x) => ({ id: `mine-${x.id}`, own: x, cat: 'mine', emoji: x.emoji || '📝', title: x.title, about: '', body: x.body, whom: [], channels: [] })
function templatesFound({ find = '', whom = '', cat = '', channel = '' }) {
  const word = find.trim().toLowerCase()
  return [...(whom || channel ? [] : S.templates.map(mineOf)), ...F.templates.map(templateOf)].filter((x) => (!cat || x.cat === cat) && (!whom || x.whom.includes(whom) || x.whom.includes('anyone')) && (!channel || x.channels.includes(channel))
    && (!word || `${x.title}\n${x.about}\n${x.body}`.toLowerCase().includes(word)))
}
const catName = (cat) => t(cat === 'mine' ? 'templates.mine' : `tpl_cat.${cat}`)
function templatesTab() {
  const f = P.tpl, set = (key) => (v) => { f[key] = v; drawPlanAgain() }
  const cats = [...new Set(F.templates.map((x) => x.cat))], whoms = ['anyone', 'creator', 'shop', 'expert']
  const chip = (key, icon, label, options) => btn(f[key] ? options.find(([v]) => v === f[key])?.[1] : label, (e) => menu(e.currentTarget, [['', t('common.all')], ...options].map(([v, text]) => ({ label: text, on: f[key] === v, act: () => set(key)(v) }))), f[key] ? 'on round-btn' : 'round-btn', { icon, after: 'down', id: `tpl-${key}` })
  const found = templatesFound(f)
  const shelf = (cat) => {
    const list = found.filter((x) => x.cat === cat)
    return list.length > 0 && h('section', { class: 'shelf-of', 'data-id': `shelf-${cat}` }, h('h2', {}, catName(cat)), h('div', { class: 'shelf', 'data-scroll': `shelf-${cat}`, tabindex: '-1' }, list.map((x) => h('button', { type: 'button', class: 'tpl', style: `--tc:var(--t-${CAT_COLORS[cat]})`, 'data-template': x.id, 'data-id': `template-${x.id}`, onclick: () => showTemplate(x) }, h('span', { class: 'emoji' }, x.emoji), h('span', { class: 'two' }, x.title)))))
  }
  const any = found.length > 0
  return h('div', { class: 'body tall-body' }, h('div', { class: 'templates', 'data-scroll': 'templates' },
    h('div', { class: 'tpl-top' }, h('h2', {}, t('templates.title')), h('div', { class: 'finder' }, svg('search', 17), h('input', { class: 'field', id: 'tpl-find', 'data-id': 'tpl-find', type: 'search', value: f.find, placeholder: t('templates.search'), 'aria-label': t('templates.search'), oninput: (e) => { f.find = e.target.value; whenTyped(drawPlanAgain) } }))),
    h('div', { class: 'tpl-filters' }, chip('whom', 'user', t('templates.whom'), whoms.map((x) => [x, t(`tpl_whom.${x}`)])), chip('cat', 'grid', t('templates.cat'), ['mine', ...cats].map((x) => [x, catName(x)])), h('span', { class: 'tpl-channels' }, F.services.map((s) => h('button', { type: 'button', id: `tpl-ch-${s.id}`, 'data-id': `tpl-ch-${s.id}`, 'aria-pressed': String(f.channel === s.id), 'aria-label': serviceName(s.id), title: serviceName(s.id), onclick: () => set('channel')(f.channel === s.id ? '' : s.id) }, serviceIcon(s.id, 28, { off: f.channel !== s.id })))), h('span', { class: 'gap' }), btn(t('templates.new'), () => editTemplate(null), 'round-btn', { icon: 'plus', id: 'new-template' })),
    any ? ['mine', ...cats].map(shelf) : empty('search', t('templates.none'), '', btn(t('templates.clear'), () => { Object.assign(f, { find: '', whom: '', cat: '', channel: '' }); drawPlanAgain() }))))
}
function showTemplate(x) {
  dialog((box) => ({
    head: [h('span', { class: 'emoji-big' }, x.emoji), h('h2', { class: 'cut' }, x.title), h('span', { class: 'gap' }), x.own && [icoBtn('edit', t('templates.edit'), async () => { await box.close(true); editTemplate(x.own) }), icoBtn('trash', t('common.delete'), async () => {
      if (await confirmAsk(t('templates.delete_title'), t('post.delete_body'), t('common.delete'), true)) { await box.close(true); await run(() => call('template.delete', { id: x.own.id })) }
    })], closeX(box)],
    body: [x.about && h('p', { class: 'hint' }, x.about), h('p', { class: 'tpl-body', style: `--tc:var(--t-${CAT_COLORS[x.cat]})` }, x.body.split(/(\[[^\]]*\])/g).map((s, i) => i % 2 ? h('mark', {}, s) : s)), x.channels.length > 0 && h('div', { class: 'chs' }, x.channels.map((s) => serviceIcon(s, 22)))],
    foot: [h('span', { class: 'gap' }), btn(t('templates.to_idea'), async () => { await box.close(true); if (await run(() => call('idea.save', { title: x.title, body: x.body, stage_id: null, tags: [], files: [] }))) say(t('templates.kept')) }, '', { icon: 'bulb', id: 'template-idea' }), btn(t('templates.use'), async () => { await box.close(true); openCompose({ text: x.body }) }, 'accent', { id: 'template-use' })],
  }), { width: 560, label: x.title })
}
function editTemplate(own, start = {}, saved) {
  const v = { emoji: own?.emoji ?? '📝', title: own?.title ?? '', body: own?.body ?? start.body ?? '' }
  const face = h('button', { type: 'button', class: 'btn emoji-pick', 'aria-label': t('templates.emoji'), title: t('templates.emoji'), onclick: (e) => pickEmoji(e.currentTarget, (x) => { v.emoji = x; face.textContent = x }) }, v.emoji)
  smallForm(t(own ? 'templates.edit' : 'templates.new'), () => [
    h('div', { class: 'inline bottom' }, face, h('div', { class: 'gap' }, labelled(t('idea.title'), h('input', { class: 'field', id: 'template-title', value: v.title, maxlength: 80, 'data-focus': true, oninput: (e) => { v.title = e.target.value } })))),
    labelled(t('templates.body'), h('textarea', { class: 'field', id: 'template-body', rows: 9, maxlength: 10000, value: v.body, placeholder: t('templates.body_ph'), oninput: (e) => { v.body = e.target.value } })),
  ], () => call('template.save', { id: own?.id, rev: own?.rev, ...v }), { width: 520, saved: () => { say(t('common.saved')); saved?.() } })
}

// ---------- feeds ----------
const allFeeds = () => (P.feeds?.groups ?? []).flatMap((g) => g.feeds)
const feedOf = (id) => allFeeds().find((x) => x.id === id)
async function readFeeds(refresh = false, ids) {
  P.busy = refresh || !P.feeds
  drawPlanAgain()
  try {
    P.feeds = await call('feeds')
    if (P.at.feed && !feedOf(P.at.feed)) P.at = {}
    if (P.at.group && !P.feeds.groups.some((g) => g.id === P.at.group)) P.at = {}
    await readItems()
    drawPlanAgain()
    if (refresh && allFeeds().length) { await call('feed.refresh', ids ? { ids } : {}); P.feeds = await call('feeds'); await readItems() }
  } catch (e) { P.feeds ??= { groups: [] }; sayError(e) }
  P.busy = false
  drawPlanAgain()
}
async function readItems(more = false) {
  const at = P.at, last = P.items.at(-1)
  const r = await call('feed.items', { ...at, ...(more && last && { before: last.at }) })
  if (at !== P.at) return
  P.items = more ? [...P.items, ...r.items.filter((x) => !P.items.some((y) => y.id === x.id))] : r.items
  P.more = r.more
}
const showFeed = async (at) => { P.at = at; P.items = []; drawPlanAgain(); try { await readItems() } catch (e) { sayError(e) } drawPlanAgain() }
function feedsTab() {
  // New items are asked for when the tab opens, and what was changed elsewhere is read again.
  if (!P.asked || Date.now() - P.asked > 10 * 60e3) { P.asked = Date.now(); P.rev = S.rev; setTimeout(() => readFeeds(true)) }
  else if (P.rev !== S.rev && !P.busy) { P.rev = S.rev; setTimeout(() => readFeeds()) }
  if (!P.feeds) return h('div', { class: 'body' }, empty('rss', t('common.loading')))
  if (!allFeeds().length) return h('div', { class: 'body tall-body' }, h('div', { class: 'feeds-none', 'data-scroll': 'none' }, empty('rss', t('feeds.empty'), t('feeds.empty_body')), feedAddress(), h('div', { class: 'explore' }, h('h3', {}, t('feeds.explore')), exploreList()), btn(t('feeds.opml'), () => addFeed('opml'), 'quiet', { icon: 'upload' })))
  const here = (at) => (P.at.feed ?? 0) === (at.feed ?? 0) && (P.at.group ?? 0) === (at.group ?? 0)
  const row = (at, label, cls, ...rest) => h('div', { class: `feed-row ${cls}`, 'data-id': at.feed ? `feed-${at.feed}` : at.group ? `group-${at.group}` : 'feeds', 'aria-current': here(at) ? 'true' : null }, h('button', { type: 'button', title: label, onclick: () => showFeed(at) }, h('span', { class: 'one' }, label)), rest)
  const feed = feedOf(P.at.feed), failed = feed ? [feed].filter((x) => x.error) : allFeeds().filter((x) => x.error && (!P.at.group || P.feeds.groups.find((g) => g.id === P.at.group)?.feeds.includes(x)))
  const lastAt = (x) => typeof x.fetched === 'string' ? x.fetched : x.fetched ? new Intl.DateTimeFormat(lang, { timeZone: S.tz, month: 'long', day: 'numeric', hour: 'numeric', minute: '2-digit' }).format(x.fetched) : null
  return [h('div', { class: 'tools' }, btn(t('feeds.add'), () => addFeed('address'), '', { icon: 'plus', id: 'add-feed' }), h('span', { class: 'gap' }), P.busy && h('span', { class: 'hint inline-ico', role: 'status' }, spin(), t('feeds.refreshing')), btn(t('feeds.refresh'), () => readFeeds(true), 'quiet', { icon: 'refresh', id: 'refresh-feeds', disabled: P.busy })),
    h('div', { class: 'body' },
      h('nav', { class: 'feed-list', 'data-scroll': 'feeds', 'aria-label': t('plan.feeds') }, row({}, t('feeds.all'), 'top'), P.feeds.groups.map((g) => [row({ group: g.id }, g.name, 'group', icoBtn('dots', t('common.actions', { name: g.name }), (e) => groupMenu(e.currentTarget, g), { class: 'small', size: 14 })),
        g.feeds.map((x) => row({ feed: x.id }, x.title, 'one', x.error && h('span', { class: 'mark late', title: t('feeds.failed'), role: 'img', 'aria-label': t('feeds.failed') }, svg('warn', 12)), icoBtn('dots', t('common.actions', { name: x.title }), (e) => feedMenu(e.currentTarget, x), { class: 'small', size: 14 })))]),
      btn(t('feeds.new_group'), () => editGroup(null), 'quiet small', { icon: 'plus', id: 'new-group' })),
      h('div', { class: 'feed-items', 'data-scroll': 'items' }, failed.map((x) => h('div', { class: 'note-line', 'data-id': `failed-${x.id}` }, svg('warn'), h('span', { class: 'gap' }, `${x.title}: ${t('feeds.failed')}`, lastAt(x) && h('small', {}, ' ', t('feeds.last', { when: lastAt(x) }))), btn(t('common.retry'), () => readFeeds(true, [x.id]), 'small', { disabled: P.busy }))),
        P.items.map(feedItem), !P.items.length && !P.busy && empty('rss', t('feeds.no_items')), !P.items.length && P.busy && h('div', { class: 'waiting' }, [1, 2, 3].map(() => h('div', { class: 'shimmer' }))),
        P.more && btn(t('common.more'), async () => { try { await readItems(true) } catch (e) { sayError(e) } drawPlanAgain() }, 'quiet', { id: 'more-items' })))]
}
function feedItem(x) {
  const kept = P.kept.has(x.id), source = { title: x.title, summary: x.summary, url: x.url }
  return h('article', { class: 'feed-item', 'data-id': `item-${x.id}` }, h('h3', { class: 'two' }, x.title), x.summary && h('p', { class: 'two' }, x.summary),
    h('footer', {}, h('span', { class: 'hint gap one' }, [feedOf(x.feed)?.title, x.date && (relDay(x.date) ?? dayText(x.date))].filter(Boolean).join(' · ')),
      btn(t(kept ? 'templates.kept' : 'feeds.to_idea'), async () => { if (await run(() => call('idea.save', { title: x.title.slice(0, 150), body: [x.summary, x.url].filter(Boolean).join('\n\n'), stage_id: null, tags: [], files: [] }))) { P.kept.add(x.id); drawPlanAgain() } }, 'small', { icon: kept ? 'check' : 'bulb', disabled: kept }),
      btn(t('feeds.write'), () => openCompose({ source, side: 'ai' }), 'small', { icon: 'edit' }), icoBtn('open', t('feeds.open'), () => openUrl(x.url), { class: 'small', size: 15 })))
}
/** Refuses to write over a name that was changed elsewhere meanwhile. */
function sameName(now, was) {
  if (!now) throw new Error('error.gone')
  if (now.name === was.name) return
  was.name = now.name
  throw new Error('error.changed')
}
const groupMenu = (anchor, g) => menu(anchor, [{ label: t('common.rename'), icon: 'edit', act: () => editGroup(g) }, '-', { label: t('common.delete'), icon: 'trash', danger: true, act: async () => {
  if (!(await confirmAsk(t('feeds.group_delete_title', { name: g.name }), t('feeds.group_delete_body', { n: g.feeds.length }), t('common.delete'), true))) return
  try { await call('feed.group_delete', { id: g.id }) } catch (e) { sayError(e) } readFeeds()
} }])
const feedMenu = (anchor, x) => menu(anchor, [{ label: t('feeds.refresh'), icon: 'refresh', act: () => readFeeds(true, [x.id]) }, x.site && { label: t('feeds.open'), icon: 'open', act: () => openUrl(x.site) }, '-', { label: t('common.delete'), icon: 'trash', danger: true, act: async () => {
  if (!(await confirmAsk(t('feeds.delete_title', { name: x.title }), t('post.delete_body'), t('common.delete'), true))) return
  try { await call('feed.delete', { id: x.id }) } catch (e) { sayError(e) } readFeeds()
} }])
function editGroup(g, saved) {
  let name = g?.name ?? ''
  smallForm(t(g ? 'common.rename' : 'feeds.new_group'), () => labelled(t('feeds.group_name'), h('input', { class: 'field', id: 'group-name', value: name, maxlength: 40, 'data-focus': true, oninput: (e) => { name = e.target.value } })), () => { if (g) sameName(P.feeds.groups.find((x) => x.id === g.id), g); return call('feed.group', { id: g?.id, name: name.trim() }) }, { saved: async (r) => { await readFeeds(); saved?.(r.id) } })
}
async function putFeed(url, group) {
  const r = await call('feed.add', { url: url.trim(), group: group ?? P.feeds?.groups[0]?.id ?? null })
  say(t('feeds.added', { title: r.title }))
  readFeeds()
}
/** The address box. It says what went wrong right under itself. */
function feedAddress(group, done) {
  const why = h('p', { class: 'why', role: 'alert' })
  const go = async () => {
    if (blank(P.url) || add.disabled) return
    add.disabled = true; fill(why); add.prepend(spin())
    try { await putFeed(P.url, group?.()); P.url = ''; input.value = ''; done?.() } catch (e) { fill(why, errorText(e)); input.focus() }
    add.disabled = false; add.querySelector('.spin')?.remove()
  }
  const input = h('input', { class: 'field', id: 'feed-url', 'data-id': 'feed-url', inputmode: 'url', value: P.url, placeholder: t('extra.url_ph'), 'aria-label': t('feeds.url'), 'data-focus': true, oninput: (e) => { P.url = e.target.value; fill(why) }, onkeydown: (e) => { if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); go() } } })
  const add = btn(t('common.add'), go, 'accent', { id: 'feed-go' })
  return h('div', { class: 'labelled feed-address' }, h('span', {}, t('feeds.url')), h('div', { class: 'inline' }, input, add), why)
}
function exploreList(group, drawn = drawPlanAgain) {
  const has = new Set(allFeeds().map((x) => x.url))
  return h('div', { class: 'topics' }, F.explore.map((x) => h('section', {}, h('h4', {}, t(`feed_topic.${x.topic}`)), x.feeds.map((f) => h('div', { class: 'row', 'data-id': f.url }, h('span', { class: 'gap one', title: f.url }, f.title), has.has(f.url) ? h('span', { class: 'hint inline-ico' }, svg('check', 13), t('feeds.added_already')) : btn('', async (e) => {
    const b = e.currentTarget
    b.disabled = true
    try { await putFeed(f.url, group?.()); allFeeds().length || await readFeeds(); has.add(f.url); drawn() } catch (err) { sayError(err); b.disabled = false }
  }, 'small quiet', { icon: 'plus', title: t('common.add'), 'aria-label': `${t('common.add')} ${f.title}` }))))))
}
function addFeed(how) {
  let group = P.at.group ?? P.feeds.groups[0]?.id ?? null
  const of = () => group
  const box = dialog((b) => ({
    head: [h('h2', {}, t('feeds.add')), h('span', { class: 'gap' }), closeX(b)],
    body: [seg(how, [['address', t('feeds.address')], ['opml', t('feeds.opml')], ['explore', t('feeds.explore')]], (v) => { how = v; b.redraw() }),
      labelled(t('feeds.group'), select(group ?? '', [...P.feeds.groups.map((g) => [g.id, g.name]), ['new', `+ ${t('feeds.new_group')}`]], (v) => { if (v !== 'new') group = +v; else editGroup(null, (id) => { group = id; b.redraw() }); if (v === 'new') b.redraw() }, { id: 'feed-group' })),
      how === 'address' && feedAddress(of, () => b.close(true)),
      how === 'opml' && h('button', { type: 'button', class: 'drop wide-drop', id: 'opml-pick', onclick: (e) => e.currentTarget.nextSibling.click() }, svg('upload', 20), h('span', {}, t('feeds.opml'))),
      how === 'opml' && fileInput(async ([f]) => {
        try { const r = await call('feed.opml', { text: await f.text(), group }); await b.close(true); say([t('feeds.opml_done', { n: r.n }), r.left_out > 0 && t('feeds.opml_left', { n: r.left_out })].filter(Boolean).join(' · ')); readFeeds(true) } catch (e) { sayError(e) }
      }, { many: false, accept: '.opml,.xml,text/xml,application/xml' }),
      how === 'explore' && exploreList(of, () => { if (box.el.isConnected) box.redraw() })],
  }), { width: 520, label: t('feeds.add') })
}

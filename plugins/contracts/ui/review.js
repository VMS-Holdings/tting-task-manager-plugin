// Reviews: the list, and one review with its paper on the left and the talk about it on the right.
const RV_STATUS = { open: 'navy', sent: 'mid', done: 'good', stop: '' }
let rvFilter = 'all'
const rvStatusPill = (r, done) => { const b = h('button', { class: 'pill ' + RV_STATUS[r.status], type: 'button', 'aria-haspopup': 'menu', 'aria-label': `${t('review.status')}: ${t('review.status_' + r.status)}`, onclick: () => menu(b, Object.keys(RV_STATUS).map((s) => ({ text: t('review.status_' + s), on: s === r.status, run: async () => { if (await act(() => call('reviews.set', { id: r.id, status: s }).then(() => true))) done(s) } }))) }, t('review.status_' + r.status), svg('down', 12)); return b }
async function rvDelete(r) {
  if (!(await confirmAsk(t('review.delete', { name: r.name }), t('common.no_undo'), t('common.delete'), true))) return false
  if (!(await act(() => call('reviews.delete', { id: r.id }).then(() => true)))) return false
  say(t('common.deleted'))
  return true
}
async function rvRename(r) { const name = await askName(t('review.rename'), r.name, { max: 80 }); return name && (await act(() => call('reviews.rename', { id: r.id, name }).then(() => name))) }

/** One file, from the picker or from outside the window. Gives { up, name } or tells why not. */
async function rvTake(file) {
  const got = file.path ? await call('up.path', { path: file.path, name: file.name }) : await upload(file)
  if (got.why) throw new Error(got.why.includes('.') ? got.why : 'error.' + got.why)
  return got
}
/** A window that takes a paper: a file or words. `send({ up } | { text }, { name, … })` */
function rvPaperBox(title, { file, more, send, ok, name = '', nameLabel = t('review.name') }) {
  let how = 'file', got = file ?? null, body = '', busy = false, bad = ''
  const input = h('input', { value: name || (file?.name ?? '').replace(/\.\w+$/, ''), maxlength: 80 })
  const paint = (close) => {
    const pickOne = async () => { const [f] = await pickFiles(false); if (f) take(f) }
    const take = (f) => { got = f; bad = ''; if (!input.value.trim() || input.value === input.auto) input.value = input.auto = f.name.replace(/\.\w+$/, '').slice(0, 80); redraw() }
    const seg = h('div', { class: 'seg' }, [['file', t('review.from_file')], ['text', t('review.from_text')]].map(([k, x]) => h('button', { type: 'button', 'aria-pressed': String(how === k), onclick: () => { how = k; bad = ''; redraw() } }, x)))
    const zone = h('button', { class: 'dropzone', type: 'button', onclick: pickOne, ondragover: (e) => { e.preventDefault(); zone.classList.add('over') }, ondragleave: () => zone.classList.remove('over'), ondrop: (e) => { e.preventDefault(); e.stopPropagation(); if (e.dataTransfer.files[0]) take(e.dataTransfer.files[0]) } }, svg(got ? 'doc' : 'in', 20), got ? h('b', {}, got.name) : h('span', {}, t('review.drop')), h('small', {}, t(got ? 'review.drop_other' : 'review.drop_kinds')))
    const box = h('textarea', { rows: 9, maxlength: 200000, 'aria-label': t('review.from_text'), placeholder: t('review.paste'), value: body, oninput: (e) => { body = e.target.value } })
    const go = btn(busy ? t('review.reading') : ok, async () => {
      if (busy) return
      if (how === 'file' ? !got : body.trim().length < 20) { bad = t(how === 'file' ? 'review.need_file' : 'review.need_text'); return redraw() }
      if (!input.value.trim()) { bad = t('error.name_empty'); return redraw() }
      busy = true; bad = ''; redraw()
      try { await send(how === 'file' ? { up: (await rvTake(got)).up } : { text: body }, input.value.trim()); await close() } catch (e) { busy = false; bad = errorText(e); if (/no_text/.test(e.message)) how = 'text'; redraw() }
    }, 'main', { id: 'paper-ok', disabled: busy })
    if (busy) go.prepend(spin())
    return [seg, how === 'file' ? zone : box, field(nameLabel, input), more?.(), h('p', { class: 'tiny' }, t('common.ai_goes')), bad && h('p', { class: 'bad', role: 'alert' }, bad), h('div', { class: 'row end' }, btn(t('common.cancel'), () => close()), go)]
  }
  let shut
  const redraw = () => putIn(w.box.querySelector('.in'), paint(shut))
  const w = dialog(title, (close) => { shut = close; return paint(close) }, { width: 540 })
  return w
}
const rvNew = (file) => rvPaperBox(t('review.new'), { file, ok: t('review.start'), send: async (src, name) => {
  const { id } = await call('reviews.start', { ...src, name })
  setTimeout(() => go('review', { id }))
} })

SCREENS.reviews = {
  nav: 'review',
  load: () => call('reviews.list'),
  drop: (files) => rvNew(files[0]),
  draw({ rows }) {
    const shown = rows.filter((r) => rvFilter === 'all' || r.status === rvFilter)
    const head = topBar(t('menu.review'), rows.length ? comma(rows.length) : null)
    if (!rows.length) return [head, h('div', { class: 'body' }, empty(t('review.none'), t('review.none_text'), btn(t('review.none_up'), () => rvNew(), 'main', { icon: 'in' })))]
    const line = (r) => {
      const more = icoBtn('more', t('common.more'), () => menu(more, [
        { icon: 'pen', text: t('review.rename'), run: async () => { if (await rvRename(r)) reread() } },
        { icon: 'trash', text: t('common.delete'), danger: true, run: async () => { if (await rvDelete(r)) reread() } }], { right: true }), 's')
      return h('tr', { 'data-id': r.id },
        h('td', { class: 'stick' }, h('div', { class: 'name' }, h('button', { type: 'button', 'data-review': r.id, onclick: () => go('review', { id: r.id }) }, clip(r.name)), r.sample && pill(t('common.sample'))), h('p', { class: 'tiny rvsub' }, [t('review.status_' + r.status), t('review.version', { n: r.version }), r.left > 0 && `${t('review.col_left')} ${t('review.left', { n: r.left })}`].filter(Boolean).join(' · '))),
        h('td', {}, rvStatusPill(r, () => reread())),
        h('td', { class: 'num' }, r.left > 0 ? t('review.left', { n: r.left }) : h('span', { class: 'none' }, t('review.left_none'))),
        h('td', { class: 'sidec' }, r.side ? clip(r.side) : h('span', { class: 'none' }, t('review.side_none'))), h('td', { class: 'num' }, r.version), h('td', { title: when(r.changed) }, iso(new Date(r.changed))), h('td', { class: 'end' }, more))
    }
    return [head,
      h('div', { class: 'tools' }, h('div', { class: 'seg', role: 'group', 'aria-label': t('review.status') }, ['all', ...Object.keys(RV_STATUS)].map((s) => h('button', { type: 'button', 'aria-pressed': String(rvFilter === s), id: 'rv-' + s, onclick: () => { rvFilter = s; reread() } }, s === 'all' ? t('common.all') : t('review.status_' + s), ' ', h('span', { class: 'num tiny' }, comma(s === 'all' ? rows.length : rows.filter((r) => r.status === s).length))))), h('span', { class: 'gap' }), btn(t('review.new'), () => rvNew(), 's', { icon: 'plus', id: 'review-new' })),
      h('div', { class: 'body' }, shown.length ? h('div', { class: 'gridbox' }, h('table', { class: 'grid rvgrid' }, h('thead', {}, h('tr', {}, [t('common.name'), t('review.status'), t('review.col_left'), t('review.side'), t('review.col_version'), t('review.col_changed'), ''].map((x, i) => h('th', { class: ['stick', '', '', 'sidec'][i] || null }, x)))), h('tbody', {}, shown.map(line)))) : empty(t('review.none_here'), '', btn(t('review.show_all'), () => { rvFilter = 'all'; reread() })))]
  },
}

// ---------- one review ----------
/** What the open review shows that is not in the data. */
let RV = null
const rvStart = (r) => ({ r, id: r.id, card: r.step === 'judge' ? 'list' : 'auto', issue: null, fold: false, word: null, choice: {}, busy: false, turns: [], live: [], ed: null, timer: 0, saving: null, waiting: false, hand: false, lost: null, pick: null, tab: 'talk', job: 0, step: 0, fail: '', saved: null, form: null, add: null, noting: new Set() })
const rvIssues = () => RV.r.issues
const rvIssue = () => rvIssues().find((i) => i.id === RV.issue)
const rvOpen = () => rvIssues().filter((i) => i.state === 'open')
const rvChecks = (c) => (Array.isArray(c) ? { rows: c, ai: true } : c)
const rvPick = (i) => RV.choice[i.id] ?? i.chosen
const rvLast = () => RV.r.versions.at(-1)
const rvHere = (me) => RV === me && R.name === 'review'

SCREENS.review = {
  full: true,
  load: async ({ id }) => {
    const r = await call('reviews.get', { id })
    const chat = r.chat ? await call('chats.get', { id: r.chat }).catch(() => null) : null
    return { r, chat }
  },
  drop: (files) => rvIncoming(files[0]),
  draw({ r, chat }) {
    const old = RV?.id === r.id ? RV : null
    clearTimeout(old?.timer)
    RV = Object.assign(rvStart(r), old && { tab: old.tab, choice: old.choice, live: old.live, saved: old.saved, hand: old.hand })
    RV.turns = chat?.turns ?? []
    const me = RV
    RV.ed = editor(r.doc, { label: r.name, marks: rvMarks(), onChange: () => rvDirty(), onMark: (id) => { if (typeof id === 'number' && RV.issue !== id && !RV.lost && !RV.add) rvShow(id, false) }, onPick: (p) => { if (rvHere(me)) rvFloat(p) } })
    const desk = h('div', { class: 'desk', id: 'rv-desk' }, RV.ed.sheet, h('div', { id: 'rv-float' }))
    desk.addEventListener('scroll', () => rvFloat(RV?.pick), { passive: true })
    const page = split(h('div', { class: 'rvleft' }, RV.ed.bar, desk), h('section', { class: 'rev', id: 'rv-panel', 'aria-label': t('review.panel') }), { key: 'review', start: 39 })
    page.classList.add('rvsplit')
    page.id = 'rv-split'
    return [h('header', { class: 'top', id: 'rv-top' }), h('div', { class: 'seg rvtabs', id: 'rv-tabs' }), page]
  },
  shown(page, data, args) {
    const open = rvIssues().find((i) => i.id === args.issue)
    delete args.issue
    if (open) rvShow(open.id); else rvPaint()
    rvEnter()
  },
  leave: async () => { if (!(await rvFlush())) return false; clearTimeout(RV?.timer); RV = null; return true },
  quiet: () => { rvSoft(); return true },
  save: () => rvFlush(),
}

/** Something else changed the data: take it in without touching what the person is doing. */
async function rvSoft() {
  const me = RV
  if (!me) return
  try {
    await takeIn(async () => { const r = await call('reviews.get', { id: me.id }); return () => rvTakeIn(r) }, () => !rvHere(me) || me.busy || me.waiting || !!me.saving || me.noting.size > 0)
  } catch (e) { if (rvHere(me) && /gone/.test(e.message)) { me.waiting = false; sayError(e); back('reviews') } }
}
/** Puts a Review that came back on the screen. */
function rvTakeIn(r, anew = false) {
  const paperNew = anew || r.rev !== RV.r.rev, stepNew = r.step !== RV.r.step
  RV.r = r
  if (paperNew) RV.ed.set(r.doc, rvMarks(), rvPlace()); else RV.ed.mark(rvMarks(), rvPlace())
  if (stepNew && r.step === 'judge') RV.card = 'list'
  else if (stepNew || (RV.card === 'issue' && !rvIssue())) RV.card = 'auto'
  rvPaint()
}
const rvMarks = () => rvIssues().flatMap((i) => {
  const cls = [i.state === 'done' ? 'done' : '', RV.card === 'issue' && RV.issue === i.id && (i.kind !== 'add' || i.state === 'done') ? 'spot' : ''].filter(Boolean).join(' ')
  return i.at?.length ? [{ id: i.id, at: i.at, cls }] : []
}).concat(RV.check?.at?.length ? [{ id: 'check', at: RV.check.at, cls: 'spot' }] : [])
const rvPlace = () => { const i = RV.card === 'issue' && rvIssue(); return i && i.kind === 'add' && i.state !== 'done' ? i.at.at(-1)?.block ?? null : null }
const rvMark = () => RV.ed.mark(rvMarks(), rvPlace())
const rvLook = (id = RV.issue) => { const place = rvPlace(); showIn(byId('rv-desk'), RV.ed.node(id) ?? (place != null ? RV.ed.sheet.children[place] : null)) }

// ---------- saving what is written ----------
function rvDirty() {
  const me = RV
  me.waiting = true
  rvSavedText()
  clearTimeout(me.timer)
  me.timer = setTimeout(() => { if (RV === me) rvFlush() }, 1000)
}
/** Saves the paper when something waits. False when it could not be saved. */
async function rvFlush() {
  const me = RV
  if (!me) return true
  clearTimeout(me.timer)
  if (me.saving) await me.saving
  if (!me.waiting) return true
  me.waiting = false
  me.saving = rvSave(me)
  const ok = await me.saving
  me.saving = null
  if (RV === me && ok) { rvSavedText(); if (me.waiting) return rvFlush() }
  return ok
}
async function rvSave(me, was = me.r.rev) {
  const doc = me.ed.doc()
  try {
    const out = await call('reviews.doc', { id: me.id, doc, was })
    if (out.conflict) {
      if (await clash(...rvApart(out.conflict.now, rvWords(doc)))) return rvSave(me, out.conflict.rev)
      const r = await call('reviews.get', { id: me.id })
      if (RV === me) rvTakeIn(r, true)
      return true
    }
    me.r.rev = out.rev
    me.r.dirty = true
    if (out.issues) me.r.issues = out.issues
    return true
  } catch (e) {
    if (/gone/.test(e.message)) { const words = rvWords(doc); say(errorText(e), { error: true, ms: 12000, act: [t('review.copy_mine'), () => copyText(words)] }); me.waiting = false; return true }
    me.waiting = true
    if (RV === me) rvSavedText(true)
    sayError(e)
    return false
  }
}
/** Only the lines that two papers do not share. */
function rvApart(a, b) { const x = a.split('\n'), y = b.split('\n'), own = (l, other) => l.filter((s) => s.trim() && !other.includes(s)).join('\n'); return [own(x, y), own(y, x)] }
const rvWords = (doc) => doc.b.map((b) => (b.rows ? b.rows.map((r) => r.map((c) => c.map((s) => s.x).join('')).join('\t')).join('\n') : (b.s ?? []).map((s) => s.x).join(''))).join('\n')
function rvSavedText(bad = false) {
  const el = byId('rv-saved')
  if (!el) return
  putIn(el, bad ? [t('review.not_saved'), ' ', link(t('common.again'), () => rvFlush())] : RV.waiting || RV.saving ? t('review.saving') : RV.r.dirty ? [h('i', { class: 'odot', title: t('review.not_version') }), h('span', { class: 'lbl' }, t('review.not_version'))] : t('review.saved'))
  el.title = !bad && RV.r.dirty ? t('review.not_version_text') : ''
}

/** Runs one change of the review. While it runs the buttons rest. */
async function rvDo(work) {
  const me = RV
  if (me.busy) return
  if (!(await rvFlush())) return
  me.busy = true
  rvPaint()
  const out = await act(work)
  me.busy = false
  if (RV !== me) return
  if (out?.step) rvTakeIn(out); else if (out?.review) rvTakeIn(out.review); else rvPaint()
  return out
}

// ---------- painting ----------
function rvPaint() {
  const { r } = RV
  const more = icoBtn('more', t('common.more'), () => menu(more, [
    { icon: 'pen', text: t('review.rename'), run: async () => { const name = await rvRename(r); if (name) { RV.r.name = name; rvPaint() } } },
    { icon: 'copy', text: t('review.comments_copy'), run: rvComments },
    { icon: 'box', text: t('review.keep'), run: rvKeep },
    { icon: 'refresh', text: t('review.restart'), run: () => rvRestart() }, null,
    { icon: 'trash', text: t('common.delete'), danger: true, run: async () => { if (await rvDelete(r)) { RV.waiting = false; back('reviews') } } }], { right: true }), 'line', { id: 'r-more' })
  const down = btn(t('review.download'), () => menu(down, [{ icon: 'doc', text: t('review.as_docx'), run: () => rvExport('docx') }, { icon: 'text', text: t('review.as_txt'), run: () => rvExport('txt') }], { right: true }), '', { icon: 'in', id: 'r-down' })
  put('rv-top', icoBtn('left', t('common.back'), () => back('reviews')), h('b', { class: 'clip', title: r.name }, r.name), pill(t('review.version', { n: r.version }), 'navy'), rvStatusPill(r, (s) => { r.status = s; rvPaint() }), h('span', { class: 'tiny', id: 'rv-saved', role: 'status' }), h('span', { class: 'gap' }),
    btn(t('review.versions'), rvVersions, '', { icon: 'history', id: 'r-versions' }), btn(t('review.compare'), () => go('compare', { id: r.id }), '', { id: 'r-compare', disabled: r.versions.length < 2, title: r.versions.length < 2 ? t('review.compare_none') : null }), down, more)
  rvSavedText()
  put('rv-tabs', [['paper', t('review.tab_paper')], ['talk', t('review.tab_talk')]].map(([k, x]) => h('button', { type: 'button', 'aria-pressed': String(RV.tab === k), onclick: () => { RV.tab = k; rvPaint() } }, x)))
  byId('rv-split').dataset.tab = RV.tab
  rvPanel()
  markPlace(placeOf())
}
const RV_WIDE = { mode: 6, side: 12, topics: 18, notes: 24, run: 38, judge: 60, check: 78, finish: 90 }
function rvPanel(scroll = true) {
  const { r } = RV, box = byId('rv-panel'), was = byId('ask-review'), written = was?.value ?? '', talk = box.querySelector('.talk')
  const at = talk && talk.scrollHeight - talk.scrollTop - talk.clientHeight > 8 ? talk.scrollTop : null, focus = box.contains(document.activeElement) ? document.activeElement.id : null
  const inner = box.querySelector('.askcard > .in')?.scrollTop, key = [RV.card, RV.issue, r.step].join()
  const judged = rvIssues().length - rvOpen().length
  const wide = RV.saved ? 100 : r.step === 'judge' && rvIssues().length ? 46 + (judged / rvIssues().length) * 28 : RV_WIDE[r.step]
  const now = rvCard()
  const card = now && h('div', { class: 'askcard' + (RV.fold ? ' folded' : ''), id: 'rv-card' }, h('header', {}, now.back && icoBtn('left', t('review.back_list'), now.back, 's'), now.risk && pill(t('common.risk.' + now.risk), now.risk), h('h3', {}, now.title), now.n && h('span', { class: 'tiny num' }, now.n), now.see && icoBtn('eye', t('review.see'), now.see, 's'), h('button', { class: 'icon s', type: 'button', 'aria-label': t(RV.fold ? 'review.unfold' : 'review.fold'), title: t(RV.fold ? 'review.unfold' : 'review.fold'), 'aria-expanded': String(!RV.fold), onclick: () => { RV.fold = !RV.fold; rvPanel() }, id: 'rv-fold' }, h('span', { class: 'chev' }, svg('down', 14)))),
    !RV.fold && [now.body && h('div', { class: 'in' }, now.body), now.foot && h('footer', {}, now.foot)])
  const wording = RV.word?.how === 'say'
  const hint = t(wording ? 'review.say_word' : 'review.say_ask')
  const text = h('textarea', { rows: 1, id: 'ask-review', maxlength: 2000, 'aria-label': hint, placeholder: hint, value: written, oninput: (e) => { rvGrow(e.target); send.disabled = !e.target.value.trim() }, onkeydown: (e) => { if (entered(e) && !e.shiftKey) { e.preventDefault(); rvSend() } if (e.key === 'Escape' && wording) { e.stopPropagation(); RV.word = null; rvPanel() } } })
  const send = icoBtn('up', t('review.send'), rvSend, 's', { id: 'ask-review-send', disabled: !written.trim() || RV.asking })
  putIn(box, h('div', { class: 'steps', role: 'progressbar', 'aria-label': t('review.progress'), 'aria-valuenow': Math.round(wide), 'aria-valuemin': 0, 'aria-valuemax': 100 }, h('i', { style: `width:${RV.wide ?? wide}%` })),
    h('div', { class: 'talk', tabindex: 0, 'aria-label': t('review.talk') }, rvTalk()), card, h('div', { class: 'say' }, h('div', { class: 'saybox' + (wording ? ' on' : '') }, text, send)), h('p', { class: 'foot' }, t('common.ai_note')))
  RV.wide = wide
  requestAnimationFrame(() => { const i = box.querySelector('.steps i'); if (i) i.style.width = wide + '%' })
  rvGrow(text)
  const list = box.querySelector('.talk')
  list.scrollTop = scroll ? list.scrollHeight : at ?? list.scrollHeight
  if (inner && box.dataset.key === key) { const i = box.querySelector('.askcard > .in'); if (i) i.scrollTop = inner }
  box.dataset.key = key
  if (focus) byId(focus)?.focus({ preventScroll: true })
  else if (focus === '') byId('rv-card')?.querySelector('footer .main:not(:disabled), .opt, .issue, button')?.focus({ preventScroll: true })
}
const rvGrow = (el) => { el.style.height = 'auto'; el.style.height = Math.min(120, el.scrollHeight) + 'px' }
const rvTick = (text, on = true) => h('p', { class: 'tick' }, on ? svg('tick', 14) : spin(), text)
const rvMine = (pairs, extra = {}) => h(extra.onclick ? 'button' : 'div', { class: 'mine', type: extra.onclick ? 'button' : null, ...extra }, pairs.map(([k, v]) => [h('small', {}, k), h('span', {}, v)]))

// ---------- the talk so far ----------
function rvTalk() {
  const { r } = RV, order = ['mode', 'side', 'topics', 'notes', 'run', 'judge', 'check', 'finish'], at = order.indexOf(r.step)
  const side = r.parties.find((p) => p.key === r.side)
  const answers = [[t('review.q_mode'), r.mode && t('review.mode_' + r.mode)], [t('review.q_side'), side && side.name], [t(rvTopic()), r.topics.map((v) => r.topic_options.find((o) => o.value === v)?.name ?? v).join(', ') || t('review.nothing')], [t('review.q_notes'), r.notes || t('review.nothing')]]
  const out = [h('p', {}, t(r.can_diff ? 'review.start_diff' : 'review.start_text'))]
  if (at < 4) {
    if (at > 0) out.push(rvMine([answers[0]]), h('p', {}, t(r.mode === 'diff' ? 'review.will_diff' : 'review.will_all')), r.parties.length > 0 && rvTick(t('review.read_parties')), r.parties.length > 1 && h('p', {}, rich(t('review.parties', { a: r.parties[0].name, b: r.parties[1].name }))))
    if (at > 1) out.push(rvMine([answers[1]]), h('p', {}, t('review.side_ok', { name: side?.name ?? '' })))
    if (at > 2) out.push(rvMine([answers[2]]))
    return [...out, rvLive()]
  }
  out.push(rvMine(answers.filter(([, v]) => v), { onclick: () => rvRestart(), title: t('review.answers_again'), 'aria-label': t('review.answers_again') }))
  if (r.step === 'run' && !RV.hand) {
    if (RV.job) out.push(...rvSteps(RV.step), h('div', { class: 'row' }, btn(t('common.stop'), rvStop, 's', { id: 'rv-stop' })))
    else if (RV.fail) out.push(h('p', { class: 'bad', role: 'alert' }, RV.fail, ' ', t('review.paper_same')))
  } else {
    if (!RV.hand && r.summary) out.push(...rvSteps(5), ...rich(r.summary))
    if (!RV.hand && !rvIssues().length) out.push(h('p', {}, h('b', {}, t('review.found_none'))))
    const said = rvIssues().filter((i) => i.state !== 'open').map((i) => [i.judged, h('button', { type: 'button', class: 'tick link', onclick: () => rvShow(i.id) }, svg(i.state === 'done' ? 'tick' : 'minus', 14), h('span', {}, t(i.state !== 'done' ? 'review.line_skip' : i.kind === 'add' ? 'review.line_added' : 'review.line_done', { place: i.place || i.title })))])
    const c = rvChecks(r.checks)
    if (c && ['check', 'finish'].includes(r.step)) said.push([c.at ?? Infinity, [rvTick(t('review.checked')), !c.ai && h('p', { class: 'sub' }, t('review.check_no_ai')), h('p', {}, h('b', {}, c.rows.length ? t('review.check_found', { n: c.rows.length }) : t('review.check_none')))]])
    return [...out, ...[...said, ...rvLive()].sort((a, b) => a[0] - b[0]).map((x) => x[1])]
  }
  return [...out, rvLive().map((x) => x[1])]
}
const rvSteps = (n) => ['cut', 'terms', 'unfair', 'missing', 'risk'].slice(0, n + 1).map((k, i) => rvTick(t(`review.step_${k}${i < n ? '' : '_now'}`), i < n))
/** What was said in this round, each with its time. */
function rvLive() {
  const turn = (x) => (x.who === 'me' ? h('div', { class: 'mine say' }, x.text) : h('div', { class: 'reply' }, rich(x.text), (x.more?.cites ?? []).map((c) => h('button', { type: 'button', class: 'pill navy', onclick: () => rvQuote(c.quote) }, c.place || clip(c.quote)))))
  const now = [...RV.turns, ...RV.live].filter((x) => !x.at || x.at >= RV.r.since)
  return now.map((x) => [x.at ?? Number.MAX_VALUE, x.fail ? h('div', {}, h('p', { class: 'bad', role: 'alert' }, x.fail), h('div', { class: 'row' }, btn(t('common.again'), x.again, 's'))) : x.wait ? rvTick(x.wait, false) : turn(x)])
}
/** Finds words in the paper and shows them. */
function rvQuote(quote) {
  const flat = (s) => s.replace(/\s+/g, ''), want = flat(quote)
  const el = [...RV.ed.sheet.children].find((e) => flat(e.textContent).includes(want) || (e.textContent.length > 10 && want.includes(flat(e.textContent))))
  if (!el) return say(t('review.quote_gone'))
  rvToPaper()
  showIn(byId('rv-desk'), el)
  el.classList.remove('fresh'); void el.offsetWidth; el.classList.add('fresh')
}
const rvToPaper = () => { RV.tab = 'paper'; byId('rv-split').dataset.tab = 'paper'; byId('rv-tabs').querySelectorAll('button').forEach((b, i) => b.setAttribute('aria-pressed', String(!i))) }

// ---------- the card below ----------
const rvTopic = () => 'review.topic_' + (['nda', 'work', 'lease'].includes(RV.r.topic) ? RV.r.topic : 'etc')
function rvCard() {
  const { r } = RV
  if (RV.form) return rvSaveCard()
  if (RV.add) return rvAddCard()
  if (RV.saved) return rvSavedCard()
  if (RV.word?.next) return rvWordCard()
  if (RV.card === 'issue' && rvIssue()) return rvIssueCard(rvIssue())
  if (r.step === 'mode') return rvOptions(t('review.mode_title'), t(r.can_diff ? 'review.mode_text_diff' : 'review.mode_text'), [
    { key: 'all', name: t('review.mode_all'), tag: !r.can_diff, about: t('review.mode_all_text') }, { key: 'diff', name: t('review.mode_diff'), tag: r.can_diff, off: !r.can_diff, about: t(r.can_diff ? 'review.mode_diff_text' : 'review.mode_diff_none') }], (k) => rvAnswer('mode', k))
  if (r.step === 'side') return rvSideCard()
  if (r.step === 'topics') return rvTopicsCard()
  if (r.step === 'notes') return rvNotesCard()
  if (r.step === 'run' && !RV.hand) return RV.fail ? { title: t('review.fail_title'), body: h('p', { class: 'sub' }, t('review.fail_text')), foot: [btn(t('review.by_hand'), () => { RV.hand = true; RV.card = 'list'; rvPaint() }, '', { id: 'rv-hand' }), btn(t('common.again'), rvRun, 'main', { id: 'rv-again' })] } : null
  if (RV.card === 'list') return rvListCard()
  const c = rvChecks(r.checks)
  if (c && (r.step === 'finish' || r.step === 'check')) return {
    title: t(c.rows.length ? 'review.check_title' : 'review.finish_title'),
    body: c.rows.length > 0 && c.rows.map((x) => h('button', { type: 'button', class: 'issue', onclick: () => { RV.check = x; rvMark(); rvToPaper(); showIn(byId('rv-desk'), RV.ed.node('check')) } }, pill(t(x.by === 'ai' ? 'common.by.ai' : 'review.by_rule'), 'ask'), h('span', {}, x.text))),
    foot: [btn(t('review.see_items'), () => { RV.card = 'list'; rvPaint() }, 'quiet left'), c.rows.length > 0 && btn(t('review.check_again'), rvCheck, '', { disabled: RV.busy }), btn(t('review.save_version'), () => rvForm(), 'main', { id: 'rv-save' })],
  }
  if (RV.checking) return null
  if (!rvIssues().length || rvOpen().length) return rvListCard()
  return { title: t('review.all_judged'), body: h('p', { class: 'sub' }, t('review.all_judged_text')), foot: [btn(t('review.see_items'), () => { RV.card = 'list'; rvPaint() }, 'quiet left'), btn(t('review.save_version'), () => rvForm()), btn(t('review.check'), rvCheck, 'main', { id: 'rv-check' })] }
}
const rvOptions = (title, text, rows, pick, more = {}) => ({ title, ...more, body: [text && h('p', { class: 'sub' }, text), h('div', { class: 'opts' }, rows.map((o) => h('button', { type: 'button', class: 'opt', disabled: o.off || RV.busy, onclick: () => pick(o.key) }, h('span', {}, h('b', {}, o.name), o.tag && [' ', pill(t('review.best'), 'navy')], o.about && h('small', {}, o.about)))))] })
const rvAnswer = async (step, value) => { const out = await rvDo(() => call('reviews.answer', { id: RV.id, step, value })); if (out?.step === 'run') rvRun() }
function rvSideCard() {
  const { r } = RV
  if (r.parties.length && !RV.names) return { ...rvOptions(t('review.side_title'), t('review.side_text'), r.parties.map((p) => ({ key: p.key, name: p.name, about: p.role })), (k) => rvAnswer('side', k), { n: '1/3' }), foot: btn(t('review.side_fix'), () => { RV.names = r.parties.map((p) => p.name); rvPanel() }, 'quiet left') }
  const names = (RV.names ??= ['', ''])
  const box = (i) => field(t(i ? 'review.party_b' : 'review.party_a'), h('input', { id: 'party-' + i, maxlength: 120, value: names[i], oninput: (e) => { names[i] = e.target.value; ok.disabled = !names.every((x) => x.trim()) } }))
  const ok = btn(t('review.next'), async () => { const out = await rvDo(() => call('reviews.set', { id: r.id, parties: names.map((name, i) => ({ key: r.parties[i]?.key ?? 'ab'[i], name: name.trim(), role: r.parties[i]?.role ?? '' })) }).then(() => call('reviews.get', { id: r.id }))); if (out) { RV.names = null; rvPaint() } }, 'main', { disabled: !names.every((x) => x.trim()) || RV.busy })
  return { title: t('review.side_title'), n: '1/3', body: h('div', { class: 'stack' }, h('p', { class: 'sub' }, t(r.parties.length ? 'review.side_fix_text' : 'review.side_unknown')), box(0), box(1)), foot: ok }
}
function rvTopicsCard() {
  const { r } = RV, on = (RV.topics ??= new Set(r.topics))
  return { title: t(rvTopic()), n: '2/3', body: [h('p', { class: 'sub' }, t('review.topics_text')), h('div', { class: 'opts' }, r.topic_options.map((o) => h('label', { class: 'opt' }, h('input', { type: 'checkbox', checked: on.has(o.value), onchange: (e) => { e.target.checked ? on.add(o.value) : on.delete(o.value) } }), h('span', {}, h('b', {}, o.name), o.about && h('small', {}, o.about)))))],
    foot: btn(t('review.next'), () => rvAnswer('topics', [...on]), 'main', { id: 'rv-next', disabled: RV.busy }) }
}
function rvNotesCard() {
  RV.notes ??= RV.r.notes
  const box = h('textarea', { rows: 4, maxlength: 2000, id: 'rv-notes', 'aria-label': t('review.notes_title'), placeholder: t('review.notes_hint'), value: RV.notes, oninput: (e) => { RV.notes = e.target.value } })
  return { title: t('review.notes_title'), n: '3/3', body: [h('p', { class: 'sub' }, t('review.notes_text')), box, h('p', { class: 'tiny' }, t('common.ai_goes'))], foot: [btn(t('review.skip'), () => rvAnswer('notes', ''), '', { id: 'rv-skip', disabled: RV.busy }), btn(t('review.run'), () => rvAnswer('notes', RV.notes.trim()), 'main', { id: 'rv-next', disabled: RV.busy })] }
}
function rvListCard() {
  const all = rvIssues(), open = rvOpen()
  const add = btn(t('review.add'), () => rvAdd(), 'quiet left', { icon: 'plus', id: 'issue-add' })
  if (!all.length) return { title: t(RV.hand ? 'review.hand_title' : 'review.none_title'), body: h('p', { class: 'sub' }, t('review.hand_text')), foot: [add, btn(t('review.save_version'), () => rvForm(), RV.hand ? '' : 'main', { id: 'rv-save' })] }
  return { title: t(open.length ? 'review.list_title' : 'review.list_done'), n: `${comma(all.length - open.length)}/${comma(all.length)}`,
    body: all.map((i) => h('button', { type: 'button', class: 'issue' + (i.state === 'open' ? '' : ' past'), 'data-issue': i.id, 'data-id': i.id, onclick: () => rvShow(i.id) }, i.state !== 'open' && h('span', { class: 'ico', role: 'img', 'aria-label': t('review.state_' + i.state) }, svg(i.state === 'done' ? 'tick' : 'minus', 14)), pill(t('common.risk.' + i.risk), i.risk), h('span', {}, i.title))),
    foot: [add, open.length ? btn(t('review.in_order'), () => rvShow(open[0].id), 'main', { id: 'in-order' }) : btn(t('review.go_on'), () => { RV.card = 'auto'; rvPaint() }, 'main', { id: 'rv-on' })] }
}

// ---------- one item ----------
function rvShow(id, look = true) {
  if (RV.issue !== id) { RV.word = null; RV.lost = null }
  if (RV.card !== 'issue') RV.under = RV.card
  RV.issue = id; RV.card = 'issue'; RV.fold = false; RV.form = null; RV.add = null; RV.check = null
  if (RV.tab === 'paper' && innerWidth < 720) RV.tab = 'talk'
  rvMark()
  rvPaint()
  if (look) rvLook()
}
/** The app went to an item of the open review, or out of it to the card the item was opened from. */
function rvLed(issue) {
  if (rvIssues().some((i) => i.id === issue)) return rvShow(issue)
  Object.assign(RV, { card: RV.card === 'issue' ? RV.under ?? 'list' : RV.card, word: null, lost: null, form: null, add: null })
  rvMark()
  rvPaint()
}
const rvToList = () => { RV.card = 'list'; RV.word = null; RV.lost = null; rvMark(); rvPaint() }
/** The next open item after this one, or the list of what comes when all are judged. */
function rvNext() {
  const all = rvIssues(), at = all.findIndex((i) => i.id === RV.issue)
  const next = [...all.slice(at + 1), ...all.slice(0, at + 1)].find((i) => i.state === 'open')
  if (next) return rvShow(next.id)
  RV.card = 'auto'; RV.word = null
  rvMark(); rvPaint()
}
function rvIssueCard(i) {
  const open = i.state === 'open', pick = i.kind === 'pick', chosen = rvPick(i), can = pick ? !!chosen : !!i.new
  const words = (d, x) => h('div', { class: 'sugg' }, d?.length ? diffView(d) : x)
  const hand = RV.word?.how === 'hand' && h('div', { class: 'stack' }, h('b', {}, t('review.hand_word')), RV.word.fail && h('p', { class: 'bad', role: 'alert' }, RV.word.fail), h('textarea', { rows: 5, maxlength: 12000, id: 'word-text', 'aria-label': t('review.hand_word'), value: RV.word.text, oninput: (e) => { RV.word.text = e.target.value } }))
  const sugg = hand || (pick
    ? [h('p', { class: 'strong' }, t('review.pick_title')), h('div', { class: 'opts', role: 'radiogroup', 'aria-label': t('review.pick_title') }, i.options.map((o) => h('label', { class: 'opt' + (chosen === o.key ? ' on' : '') }, h('input', { type: 'radio', name: 'pick', id: 'pick-' + o.key, checked: chosen === o.key, disabled: !open, onchange: () => { RV.choice[i.id] = o.key; rvPanel(false); byId('pick-' + o.key)?.focus({ preventScroll: true }) } }), h('span', {}, h('b', {}, t('review.pick_' + o.key)), h('span', { class: 'words' }, o.key === 'mine' || !o.diff?.length ? o.x || t('review.pick_cut') : diffView(o.diff)), chosen === o.key && o.about && h('span', { class: 'sugg sub' }, o.about)))))]
    : [h('p', { class: 'strong' }, t(i.kind === 'add' ? 'review.add_new' : 'review.suggest')), i.kind === 'add' && h('p', { class: 'tiny' }, t('review.add_place', { place: i.place })), i.head && h('p', { class: 'strong' }, i.head), i.new ? words(i.diff, i.new) : h('p', { class: 'sub' }, t('review.no_word'))])
  const lost = RV.lost === i.id
  const notes = h('details', { class: 'notes', open: !!RV.notesOpen, ontoggle: (e) => { RV.notesOpen = e.target.open } }, h('summary', {}, svg('chat', 14), t('review.notes'), (i.reason || i.comment) && h('span', { class: 'dot' })),
    h('div', { class: 'stack' }, field(t('review.reason'), rvNoteBox(i, 'reason'), { hint: t('review.reason_hint') }), field(t('review.comment'), rvNoteBox(i, 'comment'), { hint: t('review.comment_hint') })))
  return { back: rvToList, risk: i.risk, title: i.title, see: () => { if (innerWidth < 720) rvToPaper(); rvLook() },
    body: [!open && h('p', { class: 'row' }, pill(t('review.state_' + i.state), i.state === 'done' ? 'good' : '')), h('p', { class: 'tiny' }, i.place, i.by === 'me' ? ' · ' + t('review.mine') : ''), i.problem && h('p', {}, i.problem), i.advice && h('p', {}, i.advice), sugg,
      RV.word?.how === 'say' && h('p', { class: 'tiny' }, t('review.word_hint'), ' ', link(t('review.word_hand'), () => rvByHand(i), { id: 'word-hand' })),
      lost && h('div', { class: 'confirm lost', role: 'alert' }, h('span', {}, t('review.lost'))), notes],
    foot: hand ? [btn(t('common.cancel'), () => { RV.word = null; rvPanel(false) }), btn(t('review.word_ok'), () => rvWordSave(i, RV.word.text.trim()), 'main', { id: 'word-ok', disabled: RV.busy })] : !open ? [btn(t(i.state === 'done' ? 'common.undo' : 'review.judge_again'), () => rvReopen(i), 'quiet left', { id: 'issue-undo', disabled: RV.busy }), btn(t(rvOpen().length ? 'review.next_item' : 'review.go_on'), rvNext, 'main', { id: 'issue-next' })]
      : [btn(t('review.word'), () => rvWordStart(i), 'quiet left', { id: 'issue-word', 'aria-pressed': String(!!RV.word), disabled: RV.busy }), btn(t('review.skip_item'), () => rvSkip(i), '', { id: 'issue-skip', disabled: RV.busy }),
        lost ? btn(t('review.put_here'), () => rvConfirm(i, true), 'main', { id: 'issue-here', disabled: RV.busy }) : btn(t('review.ok_item'), () => rvConfirm(i), 'main', { id: 'issue-ok', disabled: !can || RV.busy, title: !can ? t(pick ? 'review.pick_first' : 'review.no_word') : null })] }
}
/** Saves by itself. Until that is done the box is in `noting`, so that nothing is drawn over it. */
function rvNoteBox(i, key) {
  const { noting } = RV
  let timer = 0, was = i[key]
  const send = async () => {
    const text = box.value, out = await call('issues.note', { id: i.id, [key]: text, was })
    if (!out.conflict) { was = text; return true }
    const mine = await clash(out.conflict.now, text)
    was = out.conflict.now
    if (mine) return send()
    i[key] = box.value = was
    return true
  }
  const save = async () => {
    if (!timer) return
    clearTimeout(timer)
    timer = 0
    if (await act(send) && !timer) noting.delete(box)
  }
  const box = h('textarea', { rows: 2, maxlength: 1000, id: 'note-' + key, value: i[key], oninput: () => { i[key] = box.value; noting.add(box); clearTimeout(timer); timer = setTimeout(save, 800) }, onblur: save })
  return box
}
async function rvConfirm(i, here = false) {
  const me = RV, args = { id: i.id }
  if (i.kind === 'pick') args.choice = rvPick(i)
  if (here) args.here = me.ed.caret() ?? { block: me.ed.doc().b.length - 1 }
  const before = me.r.issues.length
  const out = await rvDo(() => call('issues.confirm', args))
  if (!out || RV !== me) return
  if (out.lost) { RV.lost = i.id; rvPaint(); byId('issue-here')?.focus(); return }
  RV.lost = null; RV.word = null
  const now = rvIssue()
  const el = RV.ed.node(i.id)
  showIn(byId('rv-desk'), el)
  el?.closest('[data-block]')?.classList.add('fresh')
  if (now?.state !== 'done' || me.r.issues.length !== before) return
  // Long enough to see the words change in the paper.
  setTimeout(() => { if (rvHere(me) && RV.card === 'issue' && RV.issue === i.id) rvNext() }, calm() ? 300 : 900)
}
async function rvSkip(i) {
  const me = RV, out = await rvDo(() => call('issues.skip', { id: i.id }))
  if (!out || RV !== me) return
  say(t('review.skipped'), { act: [t('common.undo'), () => { if (RV === me) { RV.issue = i.id; rvDo(() => call('issues.reopen', { id: i.id })).then(() => RV === me && rvShow(i.id)) } }] })
  rvNext()
}
async function rvReopen(i) {
  if (i.state === 'done' && !(await confirmAsk(t('review.undo_title'), t('review.undo_text'), t('common.undo')))) return
  delete RV.choice[i.id]
  if (await rvDo(() => call('issues.reopen', { id: i.id }))) rvLook()
}

// ---------- the words of a suggestion ----------
const rvWordNow = (i) => (i.kind === 'pick' ? i.options.find((o) => o.key === (rvPick(i) || 'theirs'))?.x ?? '' : i.new)
function rvWordStart(i) {
  if (RV.word) { RV.word = null; return rvPanel(false) }
  if (!rvWordNow(i)) return rvByHand(i)
  RV.word = { how: 'say' }
  rvPanel(false)
  byId('ask-review').focus()
}
function rvByHand(i, fail = '') { RV.word = { how: 'hand', text: rvWordNow(i) || i.old, fail }; RV.card = 'issue'; RV.fold = false; rvPanel(false); byId('word-text')?.focus() }
async function rvWordSave(i, text) {
  if (!text) { RV.word.fail = t('review.word_empty'); return rvPanel(false) }
  const me = RV, out = await rvDo(() => call('issues.word', { id: i.id, new: text, ...(i.kind === 'pick' && { choice: 'fresh' }) }))
  if (!out || RV !== me) return
  me.r.issues = me.r.issues.map((x) => (x.id === i.id ? { ...x, ...out.issue } : x))
  if (i.kind === 'pick') me.choice[i.id] = 'fresh'
  me.word = null
  me.card = 'issue'
  rvPaint()
  byId('issue-ok')?.focus()
}
async function rvReword(i, text) {
  const me = RV, wait = { wait: t('review.word_wait') }
  me.live.push({ who: 'me', text, at: Date.now() }, wait)
  me.word = { how: 'wait' }
  me.asking = true
  me.fold = true
  rvPanel()
  try {
    const { job: id } = await call('issues.reword', { id: i.id, say: text, ...(i.kind === 'pick' && { choice: rvPick(i) || 'theirs' }) })
    const { result } = await job(id)
    if (RV !== me) return
    me.live.splice(me.live.indexOf(wait), 1)
    me.word = { how: 'next', next: result, id: i.id }
    me.fold = false
  } catch (e) {
    if (RV !== me) return
    me.live.splice(me.live.indexOf(wait), 1)
    me.asking = false
    if (rvIssue()?.id === i.id) return rvByHand(i, errorText(e))
    me.word = null
    sayError(e)
  }
  me.asking = false
  rvPanel()
  byId('word-take')?.focus()
}
function rvWordCard() {
  const { next, id } = RV.word, i = rvIssues().find((x) => x.id === id)
  const done = () => { RV.word = null; RV.card = 'issue'; RV.issue = id; rvPaint() }
  return { title: t('review.word_title'), body: [h('p', { class: 'strong' }, t('review.word_now')), h('div', { class: 'sugg sub' }, next.now), h('p', { class: 'strong' }, t('review.word_next')), h('div', { class: 'sugg' }, next.diff?.length ? diffView(next.diff) : next.new)],
    foot: [btn(t('review.word_hand'), () => { RV.issue = id; rvByHand({ ...i, new: next.new, options: [], kind: 'change' }) }, 'quiet left'), btn(t('review.word_drop'), done, '', { id: 'word-drop' }), btn(t('review.word_take'), () => rvWordSave(i, next.new), 'main', { id: 'word-take', disabled: RV.busy })] }
}

// ---------- items by hand ----------
function rvFloat(p) {
  if (!RV) return
  RV.pick = p
  const box = byId('rv-float'), desk = byId('rv-desk')
  if (!box) return
  if (!p) return putIn(box)
  const s = getSelection(), r = s.rangeCount && s.getRangeAt(0).getBoundingClientRect(), d = desk.getBoundingClientRect()
  if (!r || !r.height || !RV.ed.sheet.contains(s.anchorNode)) return
  if (!box.firstChild) putIn(box, btn(t('review.to_item'), () => rvAdd(RV.pick), 'main s', { icon: 'plus', id: 'to-item', onmousedown: (e) => e.preventDefault() }))
  const b = box.firstChild.getBoundingClientRect(), over = r.top - d.top > b.height + 14
  box.style.left = Math.max(8, Math.min(r.left - d.left, d.width - b.width - 16)) + desk.scrollLeft + 'px'
  box.style.top = (over ? r.top - b.height - 8 : r.bottom + 8) - d.top + desk.scrollTop + 'px'
}
function rvAdd(p = RV.pick ?? RV.ed.pick()) {
  if (!p) { if (innerWidth < 720) rvToPaper(); return say(t('review.add_how')) }
  RV.add = { at: p.at, old: p.text, risk: 'mid', title: '', problem: '', new: p.text }
  RV.fold = false
  RV.tab = 'talk'
  put('rv-float')
  RV.ed.mark([...rvMarks(), { id: 'add', at: p.at, cls: 'spot' }])
  rvPaint()
  byId('add-title')?.focus()
}
function rvAddCard() {
  const a = RV.add, stop = () => { RV.add = null; rvMark(); rvPaint() }
  const set = (k) => (e) => { a[k] = e.target.value; const ok = byId('add-ok'); if (ok) ok.disabled = !a.title.trim() }
  return { back: stop, title: t('review.add_title'), body: h('div', { class: 'stack' }, h('div', { class: 'sugg sub clip3', title: a.old }, a.old),
    field(t('review.add_risk'), h('div', { class: 'seg', role: 'group' }, Object.keys(RISK).map((k) => h('button', { type: 'button', 'aria-pressed': String(a.risk === k), id: 'risk-' + k, onclick: () => { a.risk = k; rvPanel(false) } }, t('common.risk.' + k))))),
    field(t('review.add_name'), h('input', { id: 'add-title', maxlength: 80, value: a.title, oninput: set('title') })), field(t('review.add_problem'), h('textarea', { rows: 2, maxlength: 1000, id: 'add-problem', value: a.problem, oninput: set('problem') })), field(t('review.add_word'), h('textarea', { rows: 3, maxlength: 12000, id: 'add-word', value: a.new, oninput: set('new') }))),
    foot: [btn(t('common.cancel'), stop), btn(t('common.add'), async () => {
      const at = a.at, out = await rvDo(async () => { const { id } = await call('issues.add', { review: RV.id, risk: a.risk, title: a.title.trim(), problem: a.problem.trim(), old: a.old, new: a.new.trim() === a.old.trim() ? '' : a.new.trim(), at }); return { id, review: await call('reviews.get', { id: RV.id }) } })
      if (!out) return
      RV.add = null
      rvShow(out.id)
    }, 'main', { id: 'add-ok', disabled: !a.title.trim() || RV.busy })] }
}

// ---------- work of the model ----------
function rvEnter() {
  const { r } = RV
  if (r.step !== 'run') return
  if (!r.job) return rvRun()
  const id = r.job.id ?? r.job
  if (r.job.state && r.job.state !== 'run') { RV.fail = errorText(new Error(r.job.error || (r.job.state === 'stop' ? 'error.stopped' : 'error.lost'))); return rvPanel() }
  rvWatch(id, r.job.step ?? 0)
}
async function rvRun() {
  const me = RV
  me.fail = ''; me.hand = false; me.card = 'auto'
  if (!(await rvFlush())) return
  const out = await act(() => call('reviews.run', { id: me.id }))
  if (RV !== me) return
  if (out) rvWatch(out.job); else { me.fail = t('error.no_ai'); rvPaint() }
}
async function rvWatch(id, step = 0) {
  const me = RV
  me.job = id; me.step = step
  rvPaint()
  try {
    await job(id, (j) => { if (rvHere(me)) { me.step = Math.min(4, j.step); rvPanel() } })
    if (!rvHere(me)) return
    me.job = 0
    const r = await call('reviews.get', { id: me.id })
    if (!rvHere(me)) return
    me.card = 'list'
    rvTakeIn(r)
  } catch (e) { if (!rvHere(me)) return; me.job = 0; me.fail = errorText(e); rvPaint() }
}
const rvStop = () => act(() => call('jobs.stop', { id: RV.job }))
async function rvCheck() {
  const me = RV, wait = { wait: t('review.check_wait') }
  if (me.checking || !(await rvFlush())) return
  me.checking = true
  me.card = 'auto'; me.check = null
  me.live.push(wait)
  rvPaint()
  try { const { job: id } = await call('reviews.check', { id: me.id }); await job(id); const r = await call('reviews.get', { id: me.id }); if (RV === me) { me.checking = false; me.live.splice(me.live.indexOf(wait), 1); rvTakeIn(r) } } catch (e) {
    if (RV !== me) return
    me.checking = false
    me.live.splice(me.live.indexOf(wait), 1)
    sayError(e)
    rvPaint()
  }
}
function rvSend() {
  const box = byId('ask-review'), text = box.value.trim()
  if (!text || RV.asking) return
  box.value = ''
  if (RV.word?.how === 'say' && rvIssue()) return rvReword(rvIssue(), text)
  rvAsk(text)
}
async function rvAsk(text) {
  const me = RV, mine = { who: 'me', text, at: Date.now() }, wait = { wait: t('review.ask_wait') }
  me.live = me.live.filter((x) => !x.fail)
  me.live.push(mine, wait)
  me.asking = true
  me.fold = true
  rvPanel()
  const drop = (x) => me.live.splice(me.live.indexOf(x), 1)
  try {
    if (!(await rvFlush())) throw new Error('error.failed')
    const out = await call('ask', { chat: me.r.chat || undefined, scope: { kind: 'review', id: me.id }, text })
    await job(out.job)
    const chat = await call('chats.get', { id: out.chat })
    me.r.chat = out.chat
    drop(mine); drop(wait)
    me.turns = chat.turns
  } catch (e) {
    drop(mine); drop(wait)
    const failed = { fail: errorText(e), again: () => { me.live.splice(me.live.indexOf(failed), 1); rvAsk(text) } }
    me.live.push(failed)
    if (rvHere(me) && !byId('ask-review').value) byId('ask-review').value = text
  }
  me.asking = false
  if (rvHere(me)) rvPanel()
}
async function rvRestart() {
  if (!(await confirmAsk(t('review.restart_title'), t('review.restart_text'), t('review.restart'), true))) return
  const me = RV
  if (me.job) await act(() => call('jobs.stop', { id: me.job }))
  const out = await rvDo(() => call('reviews.restart', { id: me.id }).then(() => call('reviews.get', { id: me.id })))
  if (!out || RV !== me) return
  Object.assign(me, { card: 'auto', hand: false, fail: '', saved: null, word: null, topics: null, notes: null, live: [], choice: {}, issue: null, job: 0 })
  rvMark(); rvPaint()
}

// ---------- the end of a review ----------
function rvForm() { RV.form = { name: RV.r.name, who: '', memo: '' }; RV.fold = false; rvPaint(); byId('ver-name')?.focus() }
const rvWho = (value, set) => h('div', { class: 'row', role: 'radiogroup' }, [['', 'none'], ['us', 'us'], ['them', 'them']].map(([v, k]) => h('label', { class: 'row tight' }, h('input', { type: 'radio', name: 'who', checked: value === v, onchange: () => set(v) }), t('review.who_' + k))))
function rvSaveCard() {
  const f = RV.form, stop = () => { RV.form = null; rvPaint() }
  return { back: stop, title: t('review.save_title'), body: h('div', { class: 'stack' }, h('p', { class: 'sub' }, t('review.save_text', { n: RV.r.version, next: rvLast().n + 1 })), rvOpen().length > 0 && h('p', { class: 'bad' }, t('review.save_left', { n: rvOpen().length })),
    field(t('review.ver_name'), h('input', { id: 'ver-name', maxlength: 80, value: f.name, oninput: (e) => { f.name = e.target.value } })), h('div', { class: 'field' }, h('span', { class: 'lab' }, t('review.who')), rvWho(f.who, (v) => { f.who = v })), field(t('review.memo'), h('textarea', { rows: 2, maxlength: 1000, id: 'ver-memo', placeholder: t('review.memo_hint'), value: f.memo, oninput: (e) => { f.memo = e.target.value } }))),
    foot: [btn(t('common.cancel'), stop), btn(t('common.save'), async () => {
      if (!f.name.trim()) { say(t('error.name_empty'), { error: true }); return byId('ver-name').focus() }
      const comments = rvIssues().filter((i) => i.comment).length
      const out = await rvDo(async () => { const o = await call('reviews.save', { id: RV.id, name: f.name.trim(), who: f.who, memo: f.memo.trim() }); return { ...o, review: await call('reviews.get', { id: RV.id }) } })
      if (!out) return
      RV.form = null; RV.card = 'auto'; RV.hand = false
      RV.saved = { ...out, comments, review: null }
      rvPaint()
    }, 'main', { id: 'ver-ok', disabled: RV.busy })] }
}
function rvSavedCard() {
  const { n, found, applied, comments } = RV.saved, { r } = RV
  return { title: t('review.saved_title', { n }), body: [h('p', {}, found ? t('review.saved_sum', { found, applied }) : t('review.saved_none'), comments ? ' ' + t('review.saved_comments', { n: comments }) : ''), h('p', { class: 'sub' }, t('review.saved_next')),
    r.status === 'open' && h('div', { class: 'row ask1' }, h('span', {}, t('review.to_sent')), btn(t('review.to_sent_ok'), async () => { if (await act(() => call('reviews.set', { id: r.id, status: 'sent' }).then(() => true))) { r.status = 'sent'; rvPaint() } }, 's', { id: 'to-sent' })),
    h('div', { class: 'row' }, btn(t('review.download'), () => rvExport('docx'), 's', { icon: 'in' }), comments > 0 && btn(t('review.comments_copy'), rvComments, 's', { icon: 'copy' }), btn(t('review.keep'), rvKeep, 's', { icon: 'box' }))],
    foot: [btn(t('review.again_new'), () => { RV.saved = null; RV.card = 'auto'; rvPaint(); if (!['mode', 'side', 'topics', 'notes'].includes(r.step)) rvRestart() }, 'quiet left'), btn(t('review.incoming'), () => rvIncoming(), 'main', { id: 'rv-incoming' })] }
}
async function rvComments() { const out = await act(() => call('reviews.comments', { id: RV.id })); if (out) out.n ? copyText(out.text, t('review.comments_copied', { n: out.n })) : say(t('review.comments_none')) }
async function rvKeep() {
  if (!(await rvFlush())) return
  const out = await act(() => call('reviews.keep', { id: RV.id }))
  if (out) say(t('review.kept'), { ms: 7000, act: [t('review.kept_open'), () => go('detail', { id: out.contract })] })
}
async function rvExport(as, n) {
  if (n && n < rvLast().n && !(await confirmAsk(t('review.old_title', { n }), t('review.old_text', { n: rvLast().n }), t('review.download')))) return
  if (!(await rvFlush())) return
  const out = await act(() => call('reviews.export', { id: RV.id, n, as }))
  if (out) await keep(out.files)
}
/** The paper the other side sent back becomes the next version. */
async function rvIncoming(file) {
  if (!RV || !(await rvFlush())) return
  let who = 'them', memo = ''
  const id = RV.id
  rvPaperBox(t('review.incoming'), { file, name: RV.r.name, nameLabel: t('review.ver_name'), ok: t('review.incoming_ok'), more: () => [h('div', { class: 'field' }, h('span', { class: 'lab' }, t('review.who')), rvWho(who, (v) => { who = v })), field(t('review.memo'), h('input', { maxlength: 1000, value: memo, oninput: (e) => { memo = e.target.value } }))], send: async (src, name) => {
    const out = await call('reviews.new', { id, ...src, name, who, memo })
    if (out.same) return say(t('review.same'), { ms: 7000 })
    const r = await call('reviews.get', { id })
    if (RV?.id !== id) return
    document.querySelector('.drawer')?.shut?.(true)
    Object.assign(RV, { saved: null, form: null, card: 'auto', word: null, live: [], hand: false, topics: null, notes: null, choice: {} })
    rvTakeIn(r)
    say(t(out.much ? 'review.much' : 'review.came', { n: out.n }), { ms: 8000 })
    rvEnter()
  } })
}

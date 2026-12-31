// Writing a contract by saying what is wanted: talks of before, this talk, and the paper it makes.
let TK = null
let tkSide = null
const tkHere = (me) => TK === me && R.name === 'talk'
SCREENS.talk = {
  full: true,
  load: async (args) => {
    const [list, chat] = await Promise.all([call('chats.list', { kind: 'draft' }), args.chat ? call('chats.get', { id: args.chat }) : null])
    return { rows: list.rows, chat }
  },
  draw({ rows, chat }, args) {
    TK = { rows, chat, live: [], job: 0, fail: '', form: null, last: '', tab: 'talk', args }
    tkSide ??= innerWidth >= 900
    return [h('header', { class: 'top', id: 'tk-top' }), h('div', { class: 'seg rvtabs', id: 'tk-tabs' }), h('div', { class: 'tkpage', id: 'tk-page' }, h('aside', { class: 'tkside', id: 'tk-side', 'aria-label': t('draft.talks') }), h('section', { class: 'rev', id: 'tk-talk' }, h('div', { class: 'talk', id: 'tk-turns', tabindex: 0, 'aria-label': t('review.talk') }), h('div', { class: 'say', id: 'tk-say' }), h('p', { class: 'foot' }, t('common.ai_note'))), h('div', { class: 'drright', id: 'tk-right' }))]
  },
  shown(page, data, args) {
    const me = TK
    me.box = drSayBox((text, file) => tkSend(text, file), { rows: 2, examples: false, placeholder: t('draft.say_more') })
    put('tk-say', me.box)
    tkPaint()
    if (args.send) { const { text, file } = args.send; delete args.send; return tkSend(text, file) }
    const j = me.chat?.job
    if (j && (typeof j === 'number' || j.state === 'run')) return tkWatch(j.id ?? j)
    if (j && j.state !== 'ok') { me.fail = errorText(new Error(j.error || (j.state === 'stop' ? 'error.stopped' : 'error.lost'))); me.last = me.chat.turns.findLast((x) => x.who === 'me')?.text ?? ''; tkPaint() }
  },
  drop: (files) => TK.box.take(files[0]),
  leave: () => { TK = null; return true },
  quiet: () => { tkSoft().catch(console.warn); return true },
}
/** Talks that were deleted or added elsewhere. What is being said here stays. */
async function tkSoft() {
  const me = TK
  await takeIn(async () => { const { rows } = await call('chats.list', { kind: 'draft' }); return () => { me.rows = rows; if (me.chat && !rows.some((c) => c.id === me.chat.id)) go('talk', {}, { swap: true }); else tkPaint() } }, () => !tkHere(me) || !!me.job)
}
function tkPaint() {
  const { chat, rows } = TK, doc = chat?.doc
  put('tk-top', icoBtn('left', t('common.back'), () => back('drafts')), icoBtn('side', t(tkSide ? 'draft.talks_hide' : 'draft.talks_show'), () => { tkSide = !tkSide; tkPaint() }, '', { 'aria-expanded': String(tkSide), id: 'tk-fold' }), h('b', { class: 'clip', title: chat?.title }, chat?.title || t('draft.say')), h('span', { class: 'gap' }), btn(t('draft.talk_new'), () => tkOpen(null), '', { icon: 'plus', id: 'talk-new' }),
    btn(t('draft.edit'), async () => { const out = await act(() => call('drafts.start', { chat: chat.id })); if (out) go('draft', { id: out.id }) }, 'main', { icon: 'pen', id: 'talk-edit', disabled: !doc || !!TK.job, title: doc ? null : t('draft.edit_none') }))
  put('tk-tabs', [['talk', t('review.tab_talk')], ['paper', t('review.tab_paper')]].map(([k, x]) => h('button', { type: 'button', 'aria-pressed': String(TK.tab === k), onclick: () => { TK.tab = k; tkPaint() } }, x)))
  const page = byId('tk-page')
  page.dataset.tab = TK.tab
  page.classList.toggle('thinside', !tkSide)
  put('tk-side', h('h4', {}, t('draft.talks')), rows.length ? rows.map((c) => h('div', { class: 'tkold' + (c.id === chat?.id ? ' on' : ''), 'data-id': c.id }, h('button', { type: 'button', 'aria-current': c.id === chat?.id ? 'true' : null, onclick: () => tkOpen(c.id) }, h('span', { class: 'clip2', title: c.title }, c.title), h('small', {}, when(c.at))), icoBtn('trash', t('draft.talk_delete'), () => tkDelete(c), 's'))) : h('p', { class: 'tiny' }, t('draft.talks_none')))
  tkTurns()
  tkPaper()
  markPlace(placeOf())
}
const tkOpen = (chat) => { if (TK.chat?.id === chat && !TK.live.length) return; go('talk', { chat }, { swap: true }) }
async function tkDelete(c) {
  if (!(await confirmAsk(t('draft.talk_delete_ask', { name: c.title }), t('common.no_undo'), t('common.delete'), true))) return
  if (!(await act(() => call('chats.delete', { id: c.id }).then(() => true)))) return
  say(t('common.deleted'))
  if (TK.chat?.id === c.id) return go('talk', {}, { swap: true })
  TK.rows = TK.rows.filter((x) => x.id !== c.id)
  tkPaint()
}
function tkTurns() {
  const turns = [...(TK.chat?.turns ?? []), ...TK.live], last = turns.at(-1), idle = !TK.job && !TK.fail
  const one = (x) => (x.who === 'me' ? h('div', { class: 'mine say' }, x.text) : h('div', { class: 'reply' }, rich(x.text), x === last && idle && x.more?.ask?.length > 0 && h('div', { class: 'card opts tkask' }, x.more.ask.map((a) => h('button', { type: 'button', class: 'opt', onclick: () => tkSend(a) }, h('b', {}, a))), h('button', { type: 'button', class: 'opt', id: 'tk-other', onclick: () => byId('say-text').focus() }, t('draft.other')))))
  put('tk-turns', !turns.length && !TK.fail ? [h('div', { class: 'tkfirst' }, seal(44), h('h2', {}, t('draft.first')), h('p', { class: 'sub' }, t('draft.first_text')), drExamples().map((x) => h('button', { type: 'button', class: 'chip', onclick: () => TK.box.fill(x) }, x)), h('p', { class: 'tiny' }, t('common.ai_goes')))] : turns.map(one),
    !!TK.job && [rvTick(t('draft.making'), false), typeof TK.job === 'number' && btn(t('common.stop'), () => act(() => call('jobs.stop', { id: TK.job })), 's', { id: 'tk-stop' })],
    !!TK.fail && h('div', { class: 'stack' }, h('p', { class: 'bad', role: 'alert' }, TK.fail), h('p', { class: 'sub' }, t(TK.form ? 'draft.fail_form' : 'draft.fail_text')), h('div', { class: 'row' }, btn(t('common.again'), () => tkSend(TK.last, TK.file, true), 's', { id: 'tk-again' }), btn(TK.form ? t('draft.use_form', { name: TK.form.name }) : t('draft.see_forms'), () => (TK.form ? drForm(TK.form.id) : go('drafts')), 'main s', { id: 'tk-form' }))))
  const el = byId('tk-turns')
  el.scrollTop = turns.length ? el.scrollHeight : 0
}
function tkPaper() {
  const right = byId('tk-right'), doc = TK.chat?.doc, making = !!TK.job
  if (!doc) return putIn(right, h('div', { class: 'desk' }, h('div', { class: 'sheet tkblank' + (making ? ' making' : ''), 'aria-busy': String(making) }, making ? [wait(t('draft.making_paper')), [70, 100, 92, 40, 100, 96, 60].map((w) => h('i', { style: `width:${w}%` }))] : h('p', { class: 'sub' }, t('draft.paper_here')))))
  const gaps = doc.b.flatMap((b) => [...(b.s ?? []), ...(b.rows ?? []).flat(2)]).filter((s) => s.gap), old = right.querySelector('.desk')?.scrollTop ?? 0
  let at = -1
  const desk = h('div', { class: 'desk' }, paper(doc, { cls: making ? 'making' : '', onGap: () => say(t('draft.gap_talk'), { act: [t('draft.edit'), () => byId('talk-edit').click()] }) }))
  putIn(right, h('div', { class: 'tools drbar' }, gaps.length ? h('button', { type: 'button', class: 'tool gapbtn', onclick: () => { const all = desk.querySelectorAll('.blank'); at = (at + 1) % all.length; showIn(desk, all[at]); all[at].focus({ preventScroll: true }) } }, svg('warn', 14), t('draft.gaps_left', { n: gaps.length })) : h('span', { class: 'tiny pad' }, t('draft.no_gaps')), making && h('span', { class: 'row tight tiny pad' }, spin(), t('draft.making_paper'))), desk)
  desk.scrollTop = old
}
async function tkSend(text, file = null, again = false) {
  const me = TK
  if (me.job) return
  Object.assign(me, { job: true, fail: '', form: null, last: text, file })
  if (!again || !me.live.length) me.live = [{ who: 'me', text }]
  tkPaint()
  try {
    const up = file ? (await rvTake(file)).up : undefined
    const out = await call('drafts.say', { chat: me.chat?.id, text, up })
    if (!me.chat) me.args.chat = out.chat
    await tkWatch(out.job, out.chat, me)
  } catch (e) { tkFail(me, e) }
}
async function tkWatch(id, chat = TK.chat.id, me = TK) {
  me.job = id
  if (tkHere(me)) tkPaint()
  try {
    const { result } = await job(id)
    if (!tkHere(me)) return
    const [now, list] = await Promise.all([call('chats.get', { id: chat }), call('chats.list', { kind: 'draft' })])
    if (!tkHere(me)) return
    const fresh = JSON.stringify(now.doc) !== JSON.stringify(me.chat?.doc)
    Object.assign(me, { chat: now, rows: list.rows, live: [], job: 0 })
    if (result?.error) return tkFail(me, new Error(result.error), result.form)
    if (now.doc && fresh) me.tab = 'paper'
    tkPaint()
  } catch (e) { tkFail(me, e) }
}
async function tkFail(me, e, form = null) {
  me.job = 0
  me.fail = errorText(e)
  if (form) me.form = (await call('forms.list').catch(() => [])).find((f) => f.id === form) ?? null
  if (!tkHere(me)) return
  tkPaint()
  if (!byId('say-text').value) { me.box.fill(me.last); if (me.file) me.box.take(me.file) }
}

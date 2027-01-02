// Beside the answer: a first draft out of the person's own experiences, and the experiences and old answers themselves.
/** What only the screen knows about the draft of a question: what was picked, what was typed, what is open. */
const drafts = new Map()
const draftOf = (id) => {
  if (!drafts.has(id)) drafts.set(id, { got: null, picks: null, extra: '', need: false, needText: '', asks: {}, open: new Set(), note: null, materials: false })
  return drafts.get(id)
}
const drafting = () => U.drafting ?? S.drafting
const MOST = { experience: 10, answer: 3 }

function buildSide() {
  if (!W.at) return put('side')
  put('side', h('div', { class: 'tabs', role: 'tablist' }, [['draft', 'draft.tab'], ['mine', 'mine.tab']].map(([key, name]) => h('button', { type: 'button', role: 'tab', id: 'tab-' + key, onclick: () => { U.tab = key; drawSide() } }, t(name)))),
    h('div', { id: 'side-draft' }), h('div', { id: 'side-mine' }))
  Mine.q.value = ''
  Mine.rows = null
  drawSide()
}
async function readDraft() {
  const id = W?.at
  if (!id) return
  let got
  try { got = await call('draft.get', { question_id: id }) } catch (e) { return console.error(e) }
  if (got.gone) return
  const d = draftOf(id)
  if (stable(d.got?.draft) !== stable(got.draft)) { d.asks = {}; d.open.clear() }
  d.got = got
  if (got.experiences.length) d.need = false
  if (W?.at === id) drawSide()
  if (U.tab === 'mine') findMine()
}
function drawSide() {
  if (!W?.at || !byId('side-draft')) return
  const tab = U.tab ?? 'draft'
  for (const key of ['draft', 'mine']) {
    byId('tab-' + key).setAttribute('aria-selected', String(tab === key))
    byId('side-' + key).hidden = tab !== key
  }
  marked()
  if (tab === 'mine') { drawMine(); if (!Mine.rows) findMine(); return }
  const d = draftOf(W.at), q = W.card.questions.find((x) => x.id === W.at), w = writers.get(W.at)
  if (!d.got || !q) return
  const has = !!w.text.trim(), over = has && statusOf(w.text, q) === 'over', busy = drafting()
  paint('side-draft', [d.got, d.picks && [[...d.picks.experience], [...d.picks.answer]], d.need, d.note, d.materials, [...d.open], q.limit, has, over, busy?.question_id === W.at, !!busy], () => draftView(d, { q, has, over, busy }))
}

// ---------- the draft ----------
function draftView(d, { q, has, over, busy }) {
  const { draft, experiences, answers } = d.got
  if (busy?.question_id === W.at) return h('div', { class: 'making' }, h('p', {}, spin(), t('draft.writing')), h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i')), btn(t('common.stop'), stopDraft, 'small', { id: 'draft-stop' }))
  const fit = has && q.limit && btn(t('draft.fit'), () => askDraft('fit'), over ? 'accent' : '', { id: 'draft-fit', disabled: !!busy })
  const picked = picksOf(d), nothing = !picked.experience.size && !picked.answer.size
  const failed = d.note === 'fit_failed' && notice(t('draft.fit_failed'), [[t('draft.retry'), () => askDraft('fit'), 'draft-retry']])
  const elsewhere = busy && h('p', { class: 'hint' }, t('draft.elsewhere'))
  const sent = h('p', { class: 'hint' }, t('common.sent_to_ai'))
  if (draft) return [failed, draftResult(d, draft, { has, busy }), elsewhere,
    h('div', { class: 'more' }, btn([t('draft.use'), svg('chevron', 14)], () => { d.materials = !d.materials; drawSide() }, 'small quiet show', { id: 'draft-materials', 'aria-expanded': String(d.materials) }), d.materials && materials(d, picked)), fit && draft.kind !== 'fit' && h('div', { class: 'acts' }, fit), sent]
  if (d.need || (!experiences.length && !answers.length)) return [over && h('div', { class: 'acts' }, fit), failed, needForm(d, busy), elsewhere, sent]
  const write = btn([svg('sparkle', 15), t('draft.write')], () => askDraft('new'), over ? '' : 'accent', { id: 'draft-write', disabled: !!busy || nothing })
  return [failed, h('div', { class: 'acts' }, over ? [fit, write] : [write, fit]), elsewhere, sent, h('h3', {}, t('draft.use')), materials(d, picked)]
}
function picksOf(d) {
  if (d.picks) return d.picks
  const on = (list) => new Set(list.filter((x) => x.on).map((x) => x.id))
  return { experience: on(d.got.experiences), answer: on(d.got.answers) }
}
function materials(d, picked) {
  const set = (type, id, on) => {
    d.picks = { experience: new Set(picked.experience), answer: new Set(picked.answer) }
    d.picks[type][on ? 'add' : 'delete'](id)
    drawSide()
  }
  const full = ['experience', 'answer'].some((type) => picked[type].size >= MOST[type])
  const row = (type, x, name, sub) => h('label', { class: 'pick', 'data-id': `${type}-${x.id}` }, h('input', { type: 'checkbox', checked: picked[type].has(x.id), disabled: !picked[type].has(x.id) && picked[type].size >= MOST[type], 'data-k': `pick-${type}-${x.id}`, onchange: (e) => set(type, x.id, e.target.checked) }), h('span', { class: 'what' }, name, h('span', { class: 'hint cut' }, sub)))
  const extra = h('input', { id: 'draft-extra', maxlength: 300, value: d.extra, autocomplete: 'off', placeholder: t('draft.extra_placeholder'), oninput: (e) => { d.extra = e.target.value } })
  return h('div', { class: 'materials' },
    d.got.experiences.length > 0 && h('fieldset', {}, h('legend', {}, t('draft.experiences')), d.got.experiences.map((x) => row('experience', x, x.title, x.body))),
    d.got.answers.length > 0 && h('fieldset', {}, h('legend', {}, t('draft.answers')), d.got.answers.map((x) => row('answer', x, x.company, x.question))),
    full && h('p', { class: 'hint' }, t('draft.picked_most')),
    h('label', { class: 'field' }, h('span', { class: 'name' }, t('draft.extra')), extra))
}
function needForm(d, busy) {
  const area = h('textarea', { id: 'need-text', class: 'grows', rows: 4, maxlength: 3000, value: d.needText, 'aria-label': t('field.body'), placeholder: t('draft.need_placeholder'), oninput: (e) => { d.needText = e.target.value; grow(area) } })
  const start = (add) => once('need', async () => {
    if (!await add()) return
    d.needText = ''
    d.need = false
    d.picks = null
    await askDraft('new')
  })
  return h('div', { class: 'need' }, h('p', {}, t('draft.need')), area, h('div', { class: 'acts' },
    btn(t('draft.need_write'), () => start(async () => {
      if (!area.value.trim()) { area.focus(); return say(t('error.nothing'), { error: true }) }
      return call('experience.add', { rows: [{ title: '', period: '', body: area.value.trim(), tags: [] }] })
    }), 'accent', { id: 'need-write', disabled: !!busy }),
    btn(t('draft.need_sample'), () => start(() => call('sample.load', { only: 'experiences' })), '', { id: 'need-sample', disabled: !!busy })))
}

/** The words of a paragraph, with what to look at marked where it stands. */
function markedWords(p) {
  const out = [], all = []
  for (const m of p.marks) {
    const word = m.text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
    for (const x of p.text.matchAll(new RegExp(m.check === 'number' ? `(?<![\\d,.])${word}(?![\\d]|[,.]\\d)` : word, 'giu'))) all.push({ from: x.index, to: x.index + x[0].length, check: m.check })
  }
  for (const x of p.text.matchAll(BLANK)) all.push({ from: x.index, to: x.index + x[0].length, blank: true })
  let at = 0
  for (const x of all.sort((a, b) => a.from - b.from)) {
    if (x.from < at) continue
    out.push(p.text.slice(at, x.from), x.blank ? h('mark', { class: 'hole' }, p.text.slice(x.from, x.to)) : h('mark', { class: 'look', title: t('check.' + x.check) }, p.text.slice(x.from, x.to), h('small', {}, t('common.check'))))
    at = x.to
  }
  return [...out, p.text.slice(at)]
}
function draftResult(d, draft, { has, busy }) {
  const { limit, unit, spaces } = W.card.questions.find((x) => x.id === W.at)
  const source = (use) => use.type === 'experience' ? d.got.experiences.find((x) => x.id === use.id)?.body : d.got.answers.find((x) => x.id === use.id)?.text
  const paragraph = (p, n) => h('div', { class: 'para' },
    p.uses.length > 0 && h('div', { class: 'uses' }, h('span', { class: 'unseen' }, t('draft.from')), p.uses.map((use) => {
      const key = `${n}-${use.type}-${use.id}`, open = d.open.has(key)
      return [h('button', { type: 'button', class: 'use', 'data-k': 'use' + key, 'aria-expanded': String(open), onclick: () => { d.open[open ? 'delete' : 'add'](key); drawSide() } }, svg(use.type === 'experience' ? 'pencil' : 'text', 12), h('span', {}, use.name)), open && h('p', { class: 'used' }, source(use) ?? '-')]
    })),
    h('p', { class: 'words' }, markedWords(p)),
    [...new Set([p.check, ...p.marks.map((m) => m.check)].filter(Boolean))].map((why) => h('p', { class: 'why' }, svg('alert', 12), h('span', {}, t('check.' + why)))))
  const answer = draft.asks.length > 0 && h('div', { class: 'asks' }, h('h3', {}, t('draft.asks')), draft.asks.map((a) => h('label', { class: 'field', 'data-id': a.experience_id + a.question }, h('span', {}, a.question), h('span', { class: 'hint' }, a.title), h('input', { maxlength: 300, autocomplete: 'off', value: d.asks[a.experience_id + a.question] ?? '', 'data-k': 'ask' + a.experience_id + a.question, oninput: (e) => { d.asks[a.experience_id + a.question] = e.target.value } }))),
    h('div', { class: 'acts' }, btn(t('draft.add_again'), () => tellMore(d, draft), 'small', { id: 'draft-tell', disabled: !!busy })))
  return h('div', { id: 'draft' },
    draft.by === 'rules' && notice(t('draft.by_rules'), [[t('draft.retry'), () => askDraft(draft.kind), 'draft-retry']], { tone: 'calm' }),
    draft.changed && notice(t('draft.changed'), [], { tone: 'calm' }),
    draft.paragraphs.map(paragraph),
    h('p', { class: 'length num' }, h('b', { class: draft.over ? 'over' : null }, countText(draft.count, { limit, unit }), draft.over > 0 && ` · ${t('count.over_' + unit, { n: draft.over })}`), h('span', { class: 'hint' }, spacesText({ unit, spaces }))),
    h('div', { class: 'acts' }, btn(t('draft.put'), () => useDraft('replace'), 'accent', { id: 'draft-use' }), has && btn(t('draft.append'), () => useDraft('append'), '', { id: 'draft-append' }),
      btn(t('draft.again'), () => askDraft(draft.kind), 'quiet', { id: 'draft-again', disabled: !!busy }), btn(t('draft.drop'), dropDraft, 'quiet', { id: 'draft-drop' })),
    answer)
}

/** Works on while the person goes to another question. What comes back belongs to the question it was asked for. */
async function askDraft(kind) {
  if (drafting()) return
  const id = W.at, d = draftOf(id), w = writers.get(id)
  const mine = U.drafting = { question_id: id, kind }
  d.note = null
  drawSide()
  try {
    await saveAnswer(w, 'auto')
    if (unsaved(w)) return
    const picks = d.picks && kind === 'new' ? d.picks : null
    const r = await call('draft.write', { question_id: id, kind, experiences: picks && [...picks.experience], answers: picks && [...picks.answer], extra: d.extra })
    if (r.need) d.need = true
    if (r.failed) d.note = 'fit_failed'
    if (r.draft) { d.materials = false; if (d.got) d.got = { ...d.got, draft: r.draft } }
  } catch (e) { sayError(e) } finally {
    if (U.drafting === mine) U.drafting = null
    await load()
  }
}
const stopDraft = () => once('stop', async () => {
  await call('draft.stop')
  U.drafting = null
  await load()
  say(t('draft.stopped'))
  byId('draft-write')?.focus()
})
const useDraft = (how) => once('use', async () => {
  const w = writers.get(W.at)
  await saveAnswer(w, 'auto')
  await keepMine(w)
  const { question, undo } = await call('draft.use', { question_id: w.id, how })
  setAnswer(w, question)
  draftOf(w.id).got.draft = null
  drawAnswer()
  w.box.focus({ preventScroll: true })
  await load()
  undoable(t(how === 'append' ? 'draft.append_done' : 'draft.put_done'), async () => {
    await saveAnswer(w, 'auto')
    const r = await call('draft.unuse', { question_id: w.id, undo })
    setAnswer(w, r.question)
    drawAnswer()
  })
})
const dropDraft = () => once('drop', async () => { await call('draft.drop', { question_id: W.at }); await load(); byId('draft-write')?.focus() })
const tellMore = (d, draft) => once('tell', async () => {
  const told = draft.asks.map((a) => [a, (d.asks[a.experience_id + a.question] ?? '').trim()]).filter(([, text]) => text)
  if (!told.length) return say(t('error.nothing'), { error: true })
  for (const [a, text] of told) {
    const r = await call('experience.append', { id: a.experience_id, text })
    if (r.gone) return say(t('clash.gone'), { error: true })
    delete d.asks[a.experience_id + a.question]
  }
  askDraft('new')
})

// ---------- my own writing ----------
const Mine = { q: h('input', { id: 'mine-search', type: 'search', autocomplete: 'off', spellcheck: 'false' }), rows: null, open: new Set(), turn: 0, timer: 0 }
const lookMine = () => { clearTimeout(Mine.timer); Mine.timer = setTimeout(findMine, 200) }
Mine.q.addEventListener('input', (e) => { if (!e.isComposing) lookMine() })
Mine.q.addEventListener('compositionend', lookMine)
async function findMine() {
  const mine = ++Mine.turn, id = W?.at
  if (!id) return
  let r
  try { r = await call('materials', { question_id: id, q: Mine.q.value.trim() }) } catch (e) { return sayError(e) }
  if (mine !== Mine.turn || W?.at !== id) return
  Mine.rows = r.rows ?? []
  drawMine()
}
function drawMine() {
  const root = byId('side-mine')
  if (!root) return
  if (!root.contains(Mine.q)) into(root, Mine.q, h('div', { id: 'mine' }))
  Mine.q.placeholder = t('mine.search')
  Mine.q.setAttribute('aria-label', t('mine.search'))
  if (!Mine.rows) return
  paint('mine', [Mine.rows, [...Mine.open], S.experiences.length > 0], () => [
    !S.experiences.length && h('div', { class: 'none small' }, h('p', {}, t('mine.none')), btn(t('exp.add'), () => experienceForm(), 'small', { id: 'mine-add' })),
    Mine.rows.map((x) => {
      const key = `${x.type}-${x.id}`, open = Mine.open.has(key), text = x.type === 'experience' ? x.body : x.text
      return h('article', { class: 'mine', 'data-id': key },
        h('button', { type: 'button', class: 'row', 'data-k': 'mine' + key, 'aria-expanded': String(open), onclick: () => { Mine.open[open ? 'delete' : 'add'](key); drawMine() } }, svg(x.type === 'experience' ? 'pencil' : 'text', 14),
          h('span', { class: 'what' }, h('b', {}, x.type === 'experience' ? x.title : x.company), h('span', { class: 'hint' + (open ? '' : ' cut') }, x.type === 'experience' ? [x.period, ...x.tags].filter(Boolean).join(' · ') : x.question), !open && h('span', { class: 'cut two' }, text))),
        open && [h('p', { class: 'words' }, text), h('div', { class: 'acts' }, btn(t('mine.insert'), () => insertText(text), 'small', { 'data-k': 'insert' + key }), btn([svg('copy', 14), t('common.copy')], () => toClipboard(text), 'small quiet'))])
    }),
    !Mine.rows.length && S.experiences.length > 0 && h('p', { class: 'hint' }, t('mine.no_match'))])
}
/** Where the cursor was, or at the end when the answer was never touched. */
function insertText(text) {
  const w = writers.get(W.at), end = w.text.length
  if (w.placed) w.box.setRangeText(text, w.box.selectionStart, w.box.selectionEnd, 'end')
  else w.box.setRangeText(end && !/\s$/.test(w.text) ? `\n\n${text}` : text, end, end, 'end')
  w.box.dispatchEvent(new Event('input'))
  w.box.focus({ preventScroll: true })
  say(t('mine.inserted'))
}

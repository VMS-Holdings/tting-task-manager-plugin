// What to look at again, and requests for what is missing.

// ---------- to check ----------
const CHECKS = ['same_receipt', 'repeat', 'diff', 'no_original', 'over_refund']
const groupTitle = (g) => g.kind === 'same_receipt' ? t('checks.same_' + g.how) : t(`checks.${g.kind}_line`, { n: g.n, minutes: g.minutes, amount: moneyText(Math.abs(g.amount), g.currency) })
/** One card use of a group. What it has in common with the others is marked. */
function side(g, c) {
  const same = (key, node) => g.same.includes(key) ? h('span', { class: 'hit', title: t('inbox.same') }, node) : node
  const line = (name, ...value) => [h('dt', {}, name), h('dd', {}, value)]
  return h('div', { 'data-id': c.id },
    c.file && h('button', { class: 'see', type: 'button', 'aria-label': `${c.shop}, ${t('viewer.title')}`, onclick: () => seeProof(c) }, picture(c.file, { cls: 'thumb' })),
    h('dl', {},
      line(t('field.shop'), same('shop', h('button', { class: 'link', type: 'button', title: t('act.open_card'), onclick: () => openCard(c.id, { ids: g.cards.map((x) => x.id) }) }, c.shop))),
      line(t('field.amount'), same('amount', money(c.amount, c.currency))),
      line(t('field.used'), same('day', dayText(c.day)), ' ', c.time ? same('time', c.time) : h('span', { class: 'dim' }, t('field.no_time'))),
      g.same.includes('approval') && line(t('field.approval'), same('approval', c.approval)),
      c.project && line(t('field.project'), projectName(c.project))))
}
async function seeProof(c) {
  try {
    const { files } = await call('card', { id: c.id })
    if (files.length) viewer(files, Math.max(0, files.findIndex((f) => f.id === c.file.id)))
  } catch (e) { sayError(e) }
}
const LOOK = { diff: 'checks.see_lines', no_original: 'checks.find_original' }
const groupBox = (g) => h('section', { class: 'box', 'data-id': g.key },
  h('header', {}, h('h3', {}, groupTitle(g)), g.kind === 'same_receipt' && stateLike('check', t('checks.suspect'))),
  h('div', { class: 'sides' }, g.cards.map((c) => side(g, c))),
  h('footer', {}, LOOK[g.kind] && btn(t(LOOK[g.kind]), () => openCard(g.cards[0].id, { ids: [g.cards[0].id] })),
    btn(t('checks.fine'), () => openFine(g), '', { 'data-act': 'fine' }), btn(t('checks.ask'), () => openRequest(g.cards.map((c) => c.id)), '', { 'data-act': 'ask' })))
/** A word in the color and with the sign of a state. */
const stateLike = (s, text) => h('span', { class: `state is-${s}` }, icon(s, 14), text)

function openFine(g) {
  let why = ''
  const save = async () => {
    await win.close()
    const out = await run(() => call('check.fine', { key: g.key, why }))
    if (out) say(t('checks.fined'), { act: undoAct(out.undo) })
  }
  const win = dialog('fine', {
    title: t('checks.fine_title'), width: 420,
    body: () => [h('p', { class: 'dim' }, groupTitle(g)), h('div', { class: 'gap-top' }, field(t('checks.fine_why'), textInput(why, (v) => { why = v }, { maxlength: 300, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) save() } })))],
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close()), btn(t('checks.fine'), save, 'main', { id: 'fine-save' })],
  })
}
const whenText = (at) => dayText(typeof at === 'number' ? new Date(at).toLocaleDateString('sv') : at?.slice(0, 10))
const clearedList = (list) => [
  h('button', { class: 'fold', type: 'button', id: 'cleared', 'aria-expanded': !!U.cleared, onclick: () => { U.cleared = !U.cleared; redraw() } }, icon(U.cleared ? 'down' : 'right', 12), t('checks.cleared'), h('span', { class: 'dim num' }, comma(list.length))),
  U.cleared && h('ul', { class: 'rows', id: 'cleared-rows' }, list.map((c) => h('li', { 'data-id': c.key },
    h('span', { class: 'grow' }, h('b', {}, t('checks.' + c.kind)), ' ', c.title, c.why && h('span', { class: 'after' }, c.why)), h('span', { class: 'dim num' }, whenText(c.at)),
    btn(t('act.undo'), () => run(() => call('check.back', { key: c.key })), 'small')))),
]
SCREENS.checks = {
  read: () => call('checks'),
  draw: ({ gap, groups, cleared }) => [
    h('div', { class: 'top' }, h('h1', {}, t('nav.checks')), h('span', { class: 'grow' }),
      h('label', { class: 'tick' }, t('checks.gap'), select(gap, Array.from({ length: 12 }, (_, i) => [i * 5 + 5, t('checks.minutes', { n: i * 5 + 5 })]), (v) => run(() => call('check.gap', { minutes: Number(v) })), { id: 'gap' }))),
    !groups.length && nothing(t('checks.empty')),
    h('div', { class: 'scroll' + (groups.length ? '' : ' last') }, h('div', { id: 'groups' }, CHECKS.map((kind) => {
      const of = groups.filter((g) => g.kind === kind)
      return of.length > 0 && [h('h2', { class: 'section' }, t('checks.' + kind), h('span', { class: 'dim num' }, comma(of.length))), of.map(groupBox)]
    })), cleared.length > 0 && clearedList(cleared)),
  ],
}

// ---------- requests ----------
const ASKED = ['asked', 'answered', 'solved']
/** What was typed as an answer and is not saved, by the id of the request: `{base, text, conflict}`. */
const ANSWERS = new Map()
function answerOf(r) {
  const a = ANSWERS.get(r.id)
  if (a && a.text !== a.base) return a
  const now = { base: r.answer, text: r.answer, conflict: null }
  ANSWERS.set(r.id, now)
  return now
}
const whysText = (r) => [...r.whys.map((w) => whyText(w, r.card.currency)), r.custom].filter(Boolean).join(' · ')
const dueText = (r) => h('span', { class: 'due num' + (r.days < 0 ? ' bad' : '') }, r.days < 0 ? t('requests.days_late', { n: -r.days }) : t('requests.days_left', { n: r.days }))
function requestRow(r) {
  const open = U.request === r.id
  return h('li', { 'data-id': r.id, class: 'ask' },
    h('button', { type: 'button', 'aria-expanded': open, onclick: () => { U.request = open ? null : r.id; redraw() } },
      icon(open ? 'down' : 'right', 12),
      h('span', { class: 'grow' }, h('span', { class: 'line1' }, h('b', { class: 'cut' }, r.card.shop), h('span', { class: 'dim num' }, dayText(r.card.day, 'short'))), h('span', { class: 'after' }, whysText(r)), r.answer && h('span', { class: 'after' }, `${t('requests.answer')}: ${r.answer}`)),
      r.can_solve && r.state !== 'solved' && h('span', { class: 'can' }, stateLike('ready', t('requests.can_solve'))),
      money(r.card.amount, r.card.currency, 'sum'), r.state !== 'solved' && dueText(r)),
    open && requestMore(r))
}
function requestMore(r) {
  const a = answerOf(r), solved = r.state === 'solved'
  return h('div', { class: 'in' },
    r.text && h('div', {}, h('div', { class: 'lab' }, t('requests.text'), h('span', { class: 'grow' }), btn([icon('copy', 14), t('requests.copy')], () => copyText(r.text), 'bare small')), h('p', { class: 'letter' }, r.text)),
    a.conflict && conflictBox(a.conflict, (_, v) => v || t('inbox.missing'), { keep: () => saveAnswer(r, true), take: () => { ANSWERS.delete(r.id); redraw() } }),
    solved ? r.answer && h('div', {}, h('div', { class: 'lab' }, t('requests.answer')), h('p', { class: 'letter' }, r.answer))
      : field(t('requests.answer'), h('textarea', { rows: 2, maxlength: 2000, value: a.text, oninput: (e) => { a.text = e.target.value } })),
    h('div', { class: 'acts' },
      !solved && btn(t('requests.answer_save'), () => saveAnswer(r), 'main', { 'data-act': 'answer' }), !solved && btn(t('requests.solve'), () => solve(r), 'tall', { 'data-act': 'solve' }),
      btn(t('requests.again'), () => askAgain(r), 'tall', { 'data-act': 'again' }), h('span', { class: 'grow' }),
      btn(t('act.open_card'), () => openCard(r.card.id, { ids: U.data.requests.map((x) => x.card.id) }), 'bare tall'), !solved && btn(t('act.edit'), () => editRequest(r), 'bare tall', { 'data-act': 'edit' }),
      iconBtn('trash', t('act.delete'), () => deleteRequest(r))))
}
/** Goes where the request is now, so that the person keeps seeing it. */
const followRequest = (r, state) => { if (U.screen === 'requests') Object.assign(U, { requests: state, request: r.id }) }
async function saveAnswer(r, force = false) {
  const a = ANSWERS.get(r.id)
  if (a.text === a.base) return say(t('error.nothing'))
  const out = await run(async () => {
    const got = await call('request.save', { id: r.id, base: { answer: a.base }, set: { answer: a.text }, force })
    if (got.conflict) a.conflict = got.conflict
    else { ANSWERS.delete(r.id); followRequest(r, got.request?.state ?? 'answered') }
    return got
  })
  if (out && !out.conflict) say(t('act.saved'), { act: undoAct(out.undo) })
}
async function solve(r, force = false) {
  const out = await run(() => call('request.solve', { id: r.id, force }))
  if (!out) return
  if (!out.still?.length || force) return say(`${r.card.shop}: ${t('requests.solved')}`, { act: undoAct(out.undo) })
  const win = dialog('solve', {
    title: t('requests.solve_title'), width: 420, body: () => h('ul', { class: 'still' }, out.still.map((w) => h('li', {}, whyText(w, r.card.currency)))),
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close()), btn(t('requests.solve_anyway'), async () => { await win.close(); solve(r, true) }, 'main', { id: 'solve-anyway' })],
  })
}
/** The day `n` days after `day`. */
const daysAfter = (day, n) => { const d = dateOf(day); d.setDate(d.getDate() + n); return d.toLocaleDateString('sv') }
function askAgain(r) {
  let due = daysAfter(S.today, 7), bad = null
  const save = async () => {
    if (!due) { bad = 'bad.due'; return win.draw() }
    await win.close()
    const out = await run(async () => { const got = await call('request.again', { id: r.id, due }); followRequest(r, 'asked'); return got })
    if (out) say(t('requests.saved', { n: 1 }), { act: undoAct(out.undo) })
  }
  const win = dialog('again', {
    title: t('requests.again'), width: 380, body: () => field(t('requests.due'), dateInput(due, (v) => { due = v; bad = null }, { min: S.today }), { bad }),
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close()), btn(t('requests.again'), save, 'main', { id: 'again-save' })],
  })
}
function editRequest(r) {
  const { who, who_ref, due, text } = r
  formWindow('request-edit', {
    title: `${r.card.shop} ${t('nav.requests')}`, was: { who, who_ref, due, text }, width: 560, check: (form) => !form.due && 'bad.due',
    show: (name, v) => (name === 'due' ? dayText(v) : v) || t('inbox.missing'),
    rows: (form, bad, set) => h('div', { class: 'fields' },
      field(t('requests.who'), personInput(form.who, ({ name, ref }) => { set('who', name); set('who_ref', ref) }, { day: r.card.day, id: 'edit-who' })),
      field(t('requests.due'), dateInput(form.due, (v) => set('due', v)), { bad: bad('due') }),
      field(t('requests.text'), h('textarea', { rows: 9, value: form.text, oninput: (e) => set('text', e.target.value) }), { wide: true, bad: bad('text') })),
    save: (changes) => call('request.save', { id: r.id, ...changes }),
    done: async (out) => { say(t('act.saved'), { act: undoAct(out.undo) }); await load() },
  })
}
async function deleteRequest(r) {
  if (await askDelete(t('requests.delete_title'), t('requests.delete_body', { shop: r.card.shop }))) run(() => call('requests.delete', { ids: [r.id] }))
}
/** One heading for each person, with the texts to send them. Those without a name come last. */
function byPerson(list) {
  const people = new Map()
  for (const r of list) people.set(r.who, [...(people.get(r.who) ?? []), r])
  return [...people].sort(([a], [b]) => !a - !b).map(([who, of]) => {
    // Requests that were made together hold the same text.
    const texts = [...new Set(of.map((r) => r.text).filter(Boolean))]
    return h('section', { 'data-person': who },
      h('div', { class: 'person' }, h('h2', {}, who || t('requests.nobody')), h('span', { class: 'dim num' }, t('cards.count', { n: of.length })), h('span', { class: 'grow' }),
        texts.length > 0 && btn([icon('copy', 14), t('requests.copy')], () => copyText(texts.join('\n\n')), 'small', { 'aria-label': `${who || t('requests.nobody')} ${t('requests.copy')}` })),
      h('ul', { class: 'rows' }, of.map(requestRow)))
  })
}
SCREENS.requests = {
  read: () => call('requests', { state: U.requests ??= 'asked' }),
  draw({ counts, requests }) {
    const list = requests.filter((r) => r.state === U.requests)
    const show = (s) => { if (s === U.requests) return; Object.assign(U, { requests: s, request: null }); load() }
    return [
      h('div', { class: 'top' }, h('h1', {}, t('nav.requests')), h('span', { class: 'grow' }),
        btn(t('requests.copy_list'), async () => { try { copyText((await call('export.requests', { state: U.requests })).text) } catch (e) { sayError(e) } }, '', { id: 'req-copy', disabled: !list.length }),
        btn([icon('save'), t('requests.export')], () => keepFiles(() => call('export.requests', { state: U.requests })), '', { id: 'req-export', disabled: !list.length })),
      h('div', { class: 'states' }, ASKED.map((s) => h('button', { type: 'button', id: 'req-' + s, 'aria-pressed': s === U.requests, onclick: () => show(s) }, t('requests.' + s), h('b', {}, comma(counts[s]))))),
      list.length ? h('div', { class: 'scroll', id: 'requests' }, byPerson(list)) : nothing(t({ asked: 'requests.empty', answered: 'requests.empty_answered', solved: 'requests.empty_solved' }[U.requests])),
    ]
  },
}

// ---------- the window of a new request ----------
/** These say where a card use stands, not what is missing. */
const NO_REASON = ['asked', 'answered', 'done', 'excluded']
async function readCards(ids) {
  const out = []
  for (let i = 0; i < ids.length; i += 20) out.push(...await Promise.all(ids.slice(i, i + 20).map((id) => call('card', { id }))))
  return out
}
/** Asks for what is missing: one letter for each person among the card uses. */
async function openRequest(ids) {
  if (!ids.length) return
  let all
  try { all = await readCards(ids) } catch (e) { return sayError(e) }
  const asked = all.filter((c) => c.request && c.request.state !== 'solved'), cards = all.filter((c) => !asked.includes(c) && !c.locked)
  if (!cards.length) return say(t(asked.length ? 'error.request_open' : 'error.locked'))
  const people = new Map()
  for (const c of cards) people.set(c.user, [...(people.get(c.user) ?? []), { ...c, whys: c.whys.filter((w) => !NO_REASON.includes(w.code)).map((why) => ({ why, on: true })) }])
  const parts = [...people].map(([who, of]) => ({ cards: of, who, ref: of[0].splits.find((s) => s.user === who)?.user_ref ?? '', due: daysAfter(S.today, 7), custom: '', text: '', by: null }))
  let part = parts[0], busy = null, bad = null
  const chosen = (p) => p.cards.filter((c) => p.custom.trim() || c.whys.some((w) => w.on))
  const codes = (p) => Object.fromEntries(chosen(p).map((c) => [c.id, c.whys.filter((w) => w.on).map((w) => w.why)]))
  const args = (p) => ({ cards: chosen(p).map((c) => c.id), codes: codes(p), custom: p.custom.trim(), who: p.who.trim(), due: p.due })
  const ready = () => parts.every((p) => chosen(p).length)
  const showReady = () => { for (const id of ['request-save', 'request-write']) byId(id).disabled = !!busy || !(id === 'request-save' ? ready() : chosen(part).length) }

  async function write() {
    if (busy || !await tellOnce()) return
    const p = part
    busy = 'write'
    win.draw()
    try {
      const out = await call('request.write', args(p)), before = p.text
      Object.assign(p, { text: out.text, by: out.by })
      if (before.trim()) say(t('requests.written'), { act: [t('act.undo'), () => { Object.assign(p, { text: before, by: null }); if (!win.closed) win.draw() }] })
    } catch (e) { sayError(e) }
    busy = null
    if (!win.closed) win.draw()
  }
  async function save() {
    if (busy) return
    const late = parts.find((p) => !p.due)
    if (late) { part = late; bad = 'bad.due'; return win.draw() }
    busy = 'save'
    win.draw()
    let n = 0
    const undos = []
    try {
      while (parts.length) {
        const p = parts[0], out = await call('request.add', { ...args(p), who_ref: p.ref, text: p.text })
        n += out.n
        if (out.undo) undos.push(out.undo)
        parts.shift()
      }
    } catch (e) { sayError(e) }
    busy = null
    if (!parts.length) await win.close(true)
    else { part = parts[0]; win.draw() }
    await load()
    if (!parts.length) say(n ? t('requests.saved', { n }) : t('error.request_open'), { act: undos.length ? [t('act.undo'), () => run(async () => { for (const token of undos.reverse()) await call('undo', { token }); say(t('act.undone')) })] : null })
  }
  const win = dialog('request', {
    title: t('requests.title'), width: 640,
    canClose: () => !parts.some((p) => p.text.trim() || p.custom.trim()) || confirmAsk(t('detail.leave_title'), '', t('detail.discard'), true),
    body: () => [
      parts.length > 1 && h('div', { class: 'states', role: 'group', 'aria-label': t('requests.who') }, parts.map((p) => h('button', { type: 'button', 'aria-pressed': p === part, onclick: () => { part = p; win.draw() } }, p.who || t('requests.nobody'), h('b', {}, comma(p.cards.length))))),
      asked.length > 0 && h('p', { class: 'note' }, `${t('cards.count', { n: asked.length })}: ${t('error.request_open')}`),
      h('div', { class: 'lab' }, t('requests.reasons')),
      h('ul', { class: 'rows reasons', id: 'reasons' }, part.cards.map((c) => h('li', { 'data-id': c.id },
        h('div', { class: 'line1' }, h('b', { class: 'cut' }, c.shop), h('span', { class: 'dim num' }, dayText(c.day, 'short')), h('span', { class: 'grow' }), money(c.left, c.currency)),
        c.whys.map((w) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: w.on, onchange: (e) => { w.on = e.target.checked; showReady() } }), whyText(w.why, c.currency)))))),
      h('div', { class: 'fields' },
        field(t('requests.reason_custom'), textInput(part.custom, (v) => { part.custom = v; showReady() }, { id: 'request-custom', maxlength: 300 }), { wide: true }),
        field(t('requests.who'), personInput(part.who, ({ name, ref }) => Object.assign(part, { who: name, ref }), { day: part.cards[0].day, id: 'request-who' })),
        field(t('requests.due'), dateInput(part.due, (v) => { part.due = v; bad = null }, { id: 'request-due', min: S.today }), { bad })),
      h('div', { class: 'lab letter-head' }, h('label', { for: 'request-text' }, t('requests.text')), h('span', { class: 'grow' }),
        btn(busy === 'write' ? [spin(), t('requests.writing')] : [icon('spark', 14), t('requests.write')], write, 'small', { id: 'request-write', disabled: !!busy || !chosen(part).length }),
        btn([icon('copy', 14), t('requests.copy')], () => copyText(part.text), 'small', { id: 'request-copy', disabled: !part.text })),
      h('textarea', { id: 'request-text', rows: 8, value: part.text, oninput: (e) => { part.text = e.target.value; byId('request-copy').disabled = !part.text } }),
      part.by === 'rules' && h('p', { class: 'hint', role: 'status' }, t('requests.by_rules')),
      h('p', { class: 'hint' }, t('requests.not_sent')),
    ],
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close()), btn(t('requests.save'), save, 'main', { id: 'request-save', disabled: !!busy || !ready() })],
  })
}

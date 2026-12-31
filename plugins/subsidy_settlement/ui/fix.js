// What the granting office asked to fix: the requests, what to do about each, and our answer.
const Fix = { expense: null, round: null, open: false, drafts: new Map(), jobs: new Map(), expenses: new Map() }
const fixLeft = (r) => r.state === 'requested' && !r.ours
/** What is being written about a request, kept while other pages are open. */
function fixDraft(r) {
  const kept = Fix.drafts.get(r.id)
  const { id, rev, action, todos } = r
  // A tool may have saved the very same words: then nothing is left to save.
  const differs = kept && (!sameJson(kept.mine.action, action) || !sameJson(kept.mine.todos, todos))
  if (kept && (kept.mine.rev === rev || (kept.dirty() && differs))) return kept
  const fresh = editState({ id, rev, action, todos }, ['action', 'todos'])
  Object.assign(fresh, { project: S.project.id, next: kept?.next })
  Fix.drafts.set(r.id, fresh)
  return fresh
}
const fixJob = (id, name) => { const key = `${id}.${name}`; if (!Fix.jobs.has(key)) Fix.jobs.set(key, {}); return Fix.jobs.get(key) }
const fixRedraw = () => { if (U.page === 'fix') drawPage() }

PAGES.fix = {
  async draw(outside = false) {
    const at = here()
    const { items } = await call('reviews', at)
    for (const [id, st] of Fix.drafts) {
      if (st.project !== S.project.id || items.some((x) => x.id === id)) continue
      Fix.drafts.delete(id)
      if (outside && st.dirty()) say(t('error.gone'), { error: true })
    }
    // One request per expense in the list: the newest round is what counts now.
    const latest = [...items.reduce((m, r) => ((m.get(r.expense_id)?.round ?? 0) < r.round ? m.set(r.expense_id, r) : m), new Map()).values()]
    if (U.arg) {
      const r = items.find((x) => x.id === U.arg.id) ?? items.find((x) => x.expense_id === U.arg.expense_id)
      if (r) Object.assign(Fix, { expense: r.expense_id, round: r.id, open: true })
      U.arg = null
    }
    const add = (cls) => btn([svg('plus', 16), t('fix.add')], () => openReview(null), cls, { id: 'review-add' })
    const head = pageHead(t('fix.title'), gap(), items.length > 0 && add('accent'))
    if (!items.length) return [head, empty(t('fix.none'), t('fix.none_body'), add('accent'))]
    const left = latest.filter(fixLeft)
    const done = latest.filter((r) => !fixLeft(r))
    if (!latest.some((r) => r.expense_id === Fix.expense)) { Fix.expense = (left[0] ?? done[0]).expense_id; Fix.round = null; Fix.open = false }
    const rounds = items.filter((r) => r.expense_id === Fix.expense).sort((a, b) => b.round - a.round)
    const now = rounds.find((r) => r.id === Fix.round) ?? rounds[0]
    Fix.shown = now.id
    const [{ expense }, { lines }] = await Promise.all([call('expense', { id: now.expense_id }), call('budget', at)])
    const list = (title, rows) => rows.length > 0 && [h('h2', { class: 'fix-part' }, title, h('span', { class: 'num' }, ` ${comma(rows.length)}`)), h('ul', {}, rows.map((r) => h('li', {}, fixItem(r, r.expense_id === now.expense_id))))]
    return [head, h('div', { class: 'fix' + (Fix.open ? ' open' : '') }, h('section', { class: 'card fix-list', 'aria-label': t('fix.title') }, list(t('fix.left'), left), list(t('fix.finished'), done)), fixDetail(now, rounds, expense, lines))]
  },
}
const fixPill = (r) => (r.ours ? pill(t(`ours.${r.ours}`), 'fine', 'tick') : pill(t(`review_state.${r.state}`), r.state === 'requested' ? 'need' : 'fine', r.state === 'requested' ? 'warn' : 'tick'))
const fixItem = (r, on) => h('button', { type: 'button', class: 'fix-item', 'data-id': r.expense_id, 'aria-current': on ? 'true' : null, onclick: () => { Fix.expense = r.expense_id; Fix.round = null; Fix.open = true; byId('work').scrollTop = 0; drawPage() } },
  h('span', { class: 'fix-who' }, h('b', { class: 'one' }, r.vendor || t('spend.untitled')), fixPill(r)), h('span', { class: 'one hint' }, r.purpose),
  h('span', { class: 'fix-meta hint num' }, h('span', {}, r.date), r.disallowed > 0 && h('span', {}, `${t('fix.disallowed')} `, h('b', {}, comma(r.disallowed)))))

function fixDetail(r, rounds, e, lines) {
  const st = fixDraft(r)
  const d = st.mine
  const todos = fixJob(r.id, 'todos')
  const text = fixJob(r.id, 'text')
  const touch = () => { byId('fix-save').hidden = !st.dirty() }
  const items = [...new Set((e?.lines ?? []).map((l) => lines.find((x) => x.id === l.line_id)?.item).filter(Boolean))]
  const back = (e?.lines ?? []).reduce((a, l) => a + l.supply + l.vat - l.left_supply - l.left_vat, 0)
  const facts = [
    [t('f.line'), items.join(', ')], [t('f.kind'), orNone('evidence', e?.evidence?.kind)], [t(`date_name.${e?.evidence?.kind || 'none'}`), e?.evidence?.date], [t('f.number'), e?.evidence?.number, 1, 'span2'], [t('f.files'), t('ui.n_files', { n: e?.files?.length ?? 0 })],
  ]
  const amounts = [
    [t('f.supply'), comma((e?.lines ?? []).reduce((a, l) => a + l.supply, 0)), 1], [t('f.vat'), comma((e?.lines ?? []).reduce((a, l) => a + l.vat, 0)), 1], back > 0 && [t('fix.refunded'), comma(-back), 1], [t('fix.exec'), comma(r.exec), 1],
  ]
  const funds = [
    [t('f.funds'), fundText((e?.lines ?? []).reduce((a, l) => { for (const [k, v] of Object.entries(l.left_funds)) a[k] = (a[k] ?? 0) + v; return a }, {})), 1, 'wide'],
  ]
  const factList = (rows, cls = '') => h('dl', { class: 'facts' + cls }, rows.filter((f) => f && f[1]).map(([k, v, num, wide]) => h('div', { class: wide ?? null }, h('dt', {}, k), h('dd', { class: num ? 'num' : null }, v))))
  return h('section', { class: 'card fix-detail' },
    h('div', { class: 'head' }, btn([svg('left', 16), t('ui.back')], () => { Fix.open = false; drawPage() }, 'small plain fix-back', { id: 'fix-back' }), h('h2', { class: 'fix-title' }, [r.vendor || t('spend.untitled'), r.purpose].filter(Boolean).join(' · ')), gap(),
      h('div', { class: 'acts' }, btn(t('panel.refund'), () => openRefund(e), 'small', { id: 'fix-refund', disabled: !e }), btn(t('fix.edit_expense'), () => openExpense(r.expense_id, {}), 'small', { id: 'fix-expense' }))),
    h('div', { class: 'fix-block' }, h('h3', {}, t('fix.history')), h('div', { class: 'mini' }, h('table', { class: 'table tight cards rounds' },
      h('thead', {}, h('tr', {}, h('th', {}, t('fix.round_name')), h('th', {}, t('fix.date')), h('th', {}, t('fix.state')), h('th', { class: 'r' }, t('fix.disallowed'), h('span', { class: 'unit' }, ` (${t('won')})`)), h('th', {}, t('fix.ours')))),
      h('tbody', {}, rounds.map((x) => h('tr', { class: x.id === r.id && rounds.length > 1 ? 'on' : null },
        h('td', { class: 'num wide' }, rounds.length > 1 ? link(t('fix.round', { n: x.round }), () => { Fix.round = x.id; Fix.open = true; drawPage() }, { 'data-id': `round-${x.id}` }) : t('fix.round', { n: x.round })), h('td', { class: 'num second' }, x.date || '–'), h('td', {}, pill(t(`review_state.${x.state}`), x.state === 'requested' ? 'need' : 'fine')), h('td', { class: 'r num second', 'data-l': t('fix.disallowed') }, comma(x.disallowed)), h('td', { class: 'second', 'data-l': t('fix.ours') }, orNone('ours', x.ours)))))))),
    h('div', { class: 'fact-box' }, factList(facts), factList(amounts, ' sums4'), factList(funds)),
    h('div', { class: 'fix-block' }, h('div', { class: 'head tight' }, h('h3', {}, t('fix.content')), gap(), btn(t('ui.edit'), () => openReview(r), 'small plain', { id: 'review-edit' })), h('div', { class: 'asked' }, r.content || t('panel.empty_value'))),
    h('div', { class: 'fix-block' }, h('div', { class: 'head tight' }, h('h3', {}, t('fix.todos')), d.todos.length > 0 && h('span', { class: 'hint num' }, `${d.todos.filter((x) => x.done).length} / ${d.todos.length}`), gap(),
      !todos.busy && btn([svg('spark', 14), t('fix.todos_ai')], () => fixTodos(r, st), 'small', { id: 'todos-ai', disabled: !r.content })),
    jobLine(todos, t('fix.todos_busy'), () => fixTodos(r, st)), st.todosBy && madeBy({ by: st.todosBy }),
    st.found != null && st.found !== r.disallowed && note('ask', t('fix.disallowed_found', { n: st.found }), 'calm', btn(t('panel.suggest_apply'), () => { const n = st.found; st.found = null; openReview({ ...r, disallowed: n }, r) }, 'small')),
    d.todos.length > 0 && h('ul', { class: 'todos' }, d.todos.map((x, i) => h('li', { class: x.done ? 'done' : null, 'data-id': `todo-${i}` }, h('input', { type: 'checkbox', checked: x.done, 'aria-label': x.text, 'data-f': `todo.${i}.done`, onchange: (ev) => { x.done = ev.target.checked; touch(); fixRedraw() } }),
      growing({ class: 'in bare', value: x.text, maxlength: 300, 'aria-label': `${t('fix.todos')} ${i + 1}`, 'data-f': `todo.${i}.text`, oninput: (ev) => { x.text = ev.target.value; touch() } }), icoBtn('x', `${x.text} ${t('ui.delete')}`, () => { d.todos.splice(i, 1); touch(); fixRedraw() })))),
    h('form', { class: 'todo-add', onsubmit: (ev) => { ev.preventDefault(); const v = st.next?.trim(); if (!v) return; d.todos.push({ text: v, done: false }); st.next = ''; touch(); fixRedraw() } },
      h('input', { class: 'in', id: 'todo-new', value: st.next ?? '', maxlength: 300, placeholder: t('fix.todo_add'), 'aria-label': t('fix.todo_add'), oninput: (ev) => { st.next = ev.target.value } }), h('button', { class: 'btn', type: 'submit' }, t('ui.add')))),
    h('div', { class: 'fix-block' }, h('div', { class: 'head tight' }, h('h3', {}, t('fix.action')), gap(), !text.busy && btn([svg('spark', 14), t('fix.draft')], () => fixAnswer(r, st), 'small', { id: 'answer-draft' })),
      jobLine(text, t('fix.draft_busy'), () => fixAnswer(r, st)), st.textBy && madeBy({ by: st.textBy }),
      areaIn(d.action, (v) => { d.action = v; touch() }, { id: 'fix-action', rows: 4, maxlength: 2000, 'aria-label': t('fix.action'), placeholder: t('check.note_placeholder') })),
    st.now && staleNotes(null, st, (k, v) => [t(`fix.${k}`), k === 'todos' ? (v ?? []).map((x) => `${x.done ? '✓ ' : ''}${x.text}`).join('\n') : v]),
    h('div', { class: 'head fix-foot' }, r.ours && fixPill(r), btn(t('ui.save'), () => fixSave(r, st, r.ours), 'plain', { id: 'fix-save', hidden: !st.dirty() }), gap(),
      btn(t('fix.noted'), () => fixSave(r, st, 'noted'), '', { id: 'answer-noted', title: t('fix.noted_help') }), btn([svg('tick', 15, 2.2), t('fix.fixed')], () => fixDone(r, st), '', { id: 'answer-fixed' })))
}
/** A one line field that gets as tall as its text. */
function growing(props) {
  const el = h('textarea', { rows: 1, ...props, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) e.preventDefault() } })
  const fit = () => { el.style.height = 'auto'; el.style.height = `${el.scrollHeight + 2}px` }
  el.addEventListener('input', fit)
  requestAnimationFrame(fit)
  return el
}
async function fixTodos(r, st) {
  const got = await askAi(fixJob(r.id, 'todos'), fixRedraw, 'ai.review', { text: r.content, project: st.project })
  if (!got) return
  for (const x of got.todos) if (!st.mine.todos.some((y) => y.text === x)) st.mine.todos.push({ text: x, done: false })
  Object.assign(st, { todosBy: got.by, found: got.disallowed })
  fixRedraw()
}
async function fixAnswer(r, st) {
  const before = st.mine.action
  const got = await askAi(fixJob(r.id, 'text'), fixRedraw, 'ai.answer', { review_id: r.id, todos: st.mine.todos, project: st.project })
  if (!got) return
  st.mine.action = got.text
  st.textBy = got.by
  fixRedraw()
  if (before.trim()) say(t('fix.replaced'), { act: [t('ui.undo'), () => { st.mine.action = before; fixRedraw() }], ms: 8000 })
}
/** Things still to do are asked about once. */
async function fixDone(r, st) {
  const n = st.mine.todos.filter((x) => !x.done && x.text.trim()).length
  if (!n || (await confirmAsk(t('fix.left_title', { n }), t('fix.left_body'), t('ui.ask')))) fixSave(r, st, 'fixed')
}
const fixSave = (r, st, ours) => run(async () => {
  st.choose()
  const { id, rev, action, todos } = st.mine
  const got = await call('review.answer', { id, rev, ours, action: action.trim(), todos: todos.map((x) => ({ text: x.text.trim(), done: x.done })).filter((x) => x.text) })
  if (got?.gone) { Fix.drafts.delete(id); throw new Error('error.gone') }
  if (!st.keep(got)) return
  Fix.drafts.delete(id)
  say(ours === r.ours ? t('ui.saved') : t('fix.answered', { state: t(`ours.${ours}`) }))
})

// ---------- a request copied from the office ----------
const REVIEW_KEYS = ['state', 'date', 'disallowed', 'content']
/** `review` fills the window; `was` is what is saved when they differ. */
function openReview(review, was = review) {
  const at = here()
  const st = editState(review ?? { expense_id: null, state: 'requested', disallowed: 0, content: '', date: S.today }, REVIEW_KEYS)
  if (was) st.was = structuredClone(was)
  let expense = review ? { id: review.expense_id, vendor: review.vendor, purpose: review.purpose, exec: review.exec } : null
  const m = () => st.mine
  const choose = () => pickExpense((e) => { expense = e; m().expense_id = e.id; p.redraw(); p.focus('content') }, at)
  const save = () => panelSave(p, async () => {
    if (!m().expense_id) throw new Error('bad.required@expense_id')
    st.choose()
    const { id, rev, expense_id, state, disallowed, content, date } = m()
    const got = await call('review.save', { ...(id && { id, rev }), expense_id, state, disallowed: disallowed ?? 0, content: content.trim(), date, ...at })
    st.done = st.keep(got)
    if (st.done) { Fix.expense = expense_id; Fix.round = null; Fix.open = true; if (id) Fix.drafts.delete(id) }
  }).then((ok) => { if (!ok) return; if (!st.done) return p.redraw(); p.close(true); say(t('ui.saved')) })
  const saved = async () => (await call('reviews', at)).items.find((x) => x.id === review.id)
  const p = watched(openPanel({
    dirty: () => st.dirty() || (!review && !!m().expense_id),
    draw: (p) => ({
      title: t('fix.add'),
      body: [staleNotes(p, st, (k, v) => [t(`fix.${k}`), k === 'state' ? v && t(`review_state.${v}`) : k === 'disallowed' ? v != null && comma(v) : v], async () => { const r = await saved(); if (r) openReview(r) }),
        h('div', { class: 'fields' },
          field(t('fix.pick'), h('button', { type: 'button', class: 'in pick' + (expense ? '' : ' unset'), disabled: !!review, onclick: choose }, h('span', { class: 'one' }, expense ? [expense.vendor || t('spend.untitled'), expense.purpose].filter(Boolean).join(' · ') : t('fix.pick_help')), svg('search', 15)), { w: 'w6', must: true, f: 'expense_id' }),
          field(t('fix.state'), select(m().state, ['requested', 'done'].map((k) => [k, t(`review_state.${k}`)]), (v) => { m().state = v }), { w: 'w2', f: 'state' }),
          field(t('fix.date'), dateIn(m().date, (v) => { m().date = v }), { w: 'w2', f: 'date' }),
          field(t('fix.disallowed'), moneyIn(m().disallowed || null, (n) => { m().disallowed = n ?? 0 }, { placeholder: '0' }), { w: 'w2', f: 'disallowed', under: expense && `${t('fix.exec')} ${comma(expense.exec)}` }),
          h('p', { class: 'hint w6' }, t('fix.disallowed_help')),
          field(t('fix.content'), areaIn(m().content, (v) => { m().content = v }, { rows: 9, placeholder: t('write.placeholder') }), { w: 'w6', must: true, f: 'content' }))],
      foot: [gap(), btn(t('ui.cancel'), () => p.close()), btn(t(st.now ? 'panel.conflict_save' : 'ui.save'), save, 'accent', { id: 'save' })],
    }),
  }), st, saved)
  if (!review) choose()
}

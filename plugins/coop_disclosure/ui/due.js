// The first screen: whether the cooperative has to disclose, until when, and what is left. Before there is a filing, four questions.
const KINDS = ['general', 'general_union', 'social', 'social_union', 'mixed_union']
const LIMIT = { members: 200, capital: 3e9 }

// ---------- the four questions ----------
const Q = { kind: '', nonprofit: true, start: '', end: '', members: '', capital: '', answer: null, asked: 0, why: '' }
const isLastDay = (d) => new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate() === d.getDate()
/** The first day of the year that ends on `end`. */
function yearStart(end) {
  const d = dayOf(end)
  return isoOf(isLastDay(d) ? new Date(d.getFullYear() - 1, d.getMonth() + 1, 1) : new Date(d.getFullYear() - 1, d.getMonth(), d.getDate() + 1))
}
/** The last day of the year after the one that ends on `end`. */
function nextEnd(end) {
  const d = dayOf(end)
  return isoOf(isLastDay(d) ? new Date(d.getFullYear() + 1, d.getMonth() + 1, 0) : new Date(d.getFullYear() + 1, d.getMonth(), d.getDate()))
}
/** What the questions hold, ready to send, or null while something is missing or wrong. */
function asked() {
  Q.why = ''
  if (!Q.kind) { Q.why = t('error.kind'); return null }
  if (!Q.end) { Q.why = t('error.period'); return null }
  const members = readNumber(Q.members), capital = readNumber(Q.capital)
  if (members.error || capital.error) { Q.why = members.error ?? capital.error; return null }
  return { kind: Q.kind, ...(Q.kind === 'mixed_union' && { nonprofit: Q.nonprofit }), start: Q.start || yearStart(Q.end), end: Q.end, ...(members.n !== null && { members: members.n }), ...(capital.n !== null && { capital: capital.n }) }
}
async function answerNow(box) {
  const mine = ++Q.asked, args = asked()
  if (!args) { Q.answer = null; return box.replaceChildren() }
  try { const a = await call('judge', args); if (mine === Q.asked) Q.answer = a } catch (e) { if (mine === Q.asked) { Q.answer = null; Q.why = errorText(e) } }
  if (mine !== Q.asked) return
  box.replaceChildren(...(Q.answer ? [verdictMark(Q.answer.judge.verdict), h('div', {}, h('b', {}, t(`ui.due.verdict.${Q.answer.judge.verdict}`)), h('span', { class: 'sub' }, t('ui.due.until', { date: dated(Q.answer.due.date), day: weekday(Q.answer.due.date) })))] : Q.why && Q.kind ? [h('span', { class: 'bad' }, Q.why)] : []))
}
/** `ids`: the names of the fields, `first-` on the first screen and `new-` in the window. */
function questions(ids, onsave) {
  const answer = h('div', { class: 'answer', 'aria-live': 'polite' })
  const why = h('p', { class: 'bad', role: 'alert' })
  const union = () => Q.kind === 'general_union'
  const membersName = h('span', {}, t(union() ? 'item.members_all' : 'ui.first.members'))
  const mixed = h('div', { class: 'q', hidden: Q.kind !== 'mixed_union' }, h('span', { class: 'q-name' }, t('ui.first.nonprofit')), segments(t('ui.first.nonprofit'), [['yes', t('ui.first.nonprofit_yes')], ['no', t('ui.first.nonprofit_no')]], Q.nonprofit ? 'yes' : 'no', (v) => {
    Q.nonprofit = v === 'yes'
    for (const [i, b] of [...mixed.querySelectorAll('button')].entries()) b.setAttribute('aria-pressed', String((i === 0) === Q.nonprofit))
    answerNow(answer)
  }))
  const input = (key, attrs) => h('input', { class: 'field', id: `${ids}-${key}`, value: Q[key], autocomplete: 'off', ...attrs, oninput: (e) => { Q[key] = e.target.value; why.textContent = '' }, onchange: () => answerNow(answer) })
  const q = (key, name, field, hint) => h('label', { class: 'q', for: `${ids}-${key}` }, h('span', { class: 'q-name' }, name), field, hint && h('span', { class: 'sub' }, hint))
  const kind = select({ id: `${ids}-kind`, value: Q.kind, label: t('ui.first.kind'), options: [['', t('ui.pick')], ...KINDS.map((k) => [k, t(`kind.${k}`)])], onchange: (v) => { Q.kind = v; mixed.hidden = v !== 'mixed_union'; membersName.textContent = t(union() ? 'item.members_all' : 'ui.first.members'); why.textContent = ''; answerNow(answer) } })
  const save = async () => {
    const args = asked()
    if (!args) { why.textContent = Q.why; return byId(`${ids}-${Q.kind ? (Q.end ? 'members' : 'end') : 'kind'}`)?.focus() }
    try {
      const { id } = await call('filing.add', args)
      Object.assign(Q, { members: '', capital: '', start: '' })
      await onsave(id)
    } catch (e) { why.textContent = errorText(e) }
  }
  const node = h('form', { class: 'questions', onsubmit: (e) => { e.preventDefault(); byId(`${ids}-go`)?.click() } },
    q('kind', t('ui.first.kind'), kind), mixed,
    q('end', t('ui.first.end'), input('end', { type: 'date' })),
    q('members', membersName, input('members', { inputmode: 'numeric', placeholder: '0' }), t('ui.first.members_from')),
    q('capital', t('ui.first.capital'), input('capital', { inputmode: 'numeric', placeholder: '0' }), t('ui.first.capital_from')))
  node.querySelector(`#${ids}-members`).classList.add('num', 'right')
  node.querySelector(`#${ids}-capital`).classList.add('num', 'right')
  answerNow(answer)
  return { node, answer, why, save }
}
const openNew = (id) => { U.id = id; U.filter = null; goTo('due'); return load() }

function firstScreen() {
  Q.end ||= S.end_hint
  const q = questions('first', openNew)
  return h('div', { class: 'first' },
    h('section', { class: 'first-ask' }, h('h1', {}, t('ui.first.title')), q.node, q.why,
      h('div', { class: 'row-actions' }, btn(t('ui.first.go'), q.save, 'fill', { id: 'first-go' }), btn(t('ui.first.sample'), loadSample, '', { id: 'sample-load' }), q.answer)),
    guide())
}
const loadSample = () => act('sample', async () => { const { id } = await call('sample.load'); U.id = id; U.filter = null; Object.assign(U, { tab: 'due', open: null }) })

function newFiling() {
  const last = S.filings.find((x) => !x.sample)
  Object.assign(Q, { kind: last?.kind ?? '', end: last ? nextEnd(last.end) : S.end_hint, members: '', capital: '', start: '' })
  const m = modal('new-filing', { title: t('ui.top.new') })
  const q = questions('new', async (id) => { m.close(); await openNew(id) })
  m.body.append(q.node, last ? h('p', { class: 'sub' }, t('ui.first.brings')) : '', q.why)
  m.foot.append(q.answer, h('span', { class: 'gap' }), btn(t('ui.first.make'), q.save, 'fill', { id: 'new-go' }))
}

/** Kind, year and board of the filing that is open, and the way to remove it. */
function editFiling() {
  const m = modal('edit-filing', { title: t('ui.due.edit') })
  const now = { kind: F.kind, nonprofit: F.nonprofit, start: F.start, end: F.end }
  const ver = F.ver, id = F.id, why = h('p', { class: 'bad', role: 'alert' })
  const mixed = h('div', { class: 'q', hidden: now.kind !== 'mixed_union' }, check('edit-nonprofit', t('ui.first.nonprofit_yes'), now.nonprofit, (on) => { now.nonprofit = on }))
  const q = (key, name, field) => h('label', { class: 'q', for: `edit-${key}` }, h('span', { class: 'q-name' }, name), field)
  const day = (key) => h('input', { type: 'date', class: 'field', id: `edit-${key}`, value: now[key], onchange: (e) => { now[key] = e.target.value } })
  m.body.append(h('div', { class: 'questions' },
    q('kind', t('ui.first.kind'), select({ id: 'edit-kind', value: now.kind, label: t('ui.first.kind'), options: KINDS.map((k) => [k, t(`kind.${k}`)]), onchange: (v) => { now.kind = v; mixed.hidden = v !== 'mixed_union' } })), mixed,
    q('start', t('ui.due.start'), day('start')), q('end', t('ui.first.end'), day('end'))), why)
  m.foot.append(btn([svg('trash', 15), t('ui.due.delete')], () => removeFiling(m), 'quiet danger', { id: 'filing-delete' }), h('span', { class: 'gap' }), btn(t('ui.save'), async () => {
    let done = false
    await act('filing.edit', async () => {
      try {
        const r = await store('filing.edit', (v) => ({ id, ver: v, ...now }), { ver, now: (x) => (x.kind ? `${t(`kind.${x.kind}`)}, ${dated(x.start)} – ${dated(x.end)}` : '') })
        done = !r?.conflict
      } catch (e) { why.textContent = errorText(e) }
    })
    if (done) m.close()
  }, 'fill', { id: 'filing-save', disabled: F.locked }))
}
async function removeFiling(m) {
  if (!await confirmAsk(t('ui.due.delete_ask', { year: String(F.year) }), t('ui.due.delete_body'), t('ui.due.delete'), true)) return
  m.close()
  await act('filing.delete', async () => { await call('filing.delete', { id: F.id }); U.id = null })
  goTo('due')
}

// ---------- the answer ----------
const verdictMark = (v) => h('span', { class: `seal ${v}` }, svg(v === 'yes' ? 'check' : v === 'no' ? 'x' : 'ask', 20))
/** A measure that ends at twice the limit. What goes past it says so with an arrow. */
function limitBar(name, value, limit, shown) {
  const part = value == null ? 0 : Math.min(1, value / (2 * limit))
  return h('div', { class: 'limit' }, h('span', { class: 'limit-name' }, name),
    h('div', { class: 'limit-bar', 'data-over': value >= limit ? 'yes' : null }, h('i', { style: `width:${(part * 100).toFixed(2)}%` }), h('u', {})),
    h('span', { class: 'limit-value num' }, value == null ? h('span', { class: 'sub' }, t('ui.empty_value')) : [value > 2 * limit && svg('arrow', 13), t('ui.due.of', { n: shown(value), limit: shown(limit) })]))
}
function verdict() {
  const { judge: j, due } = F
  const why = j.verdict === 'unknown' ? t('ui.due.missing', { what: j.missing.map((m) => t(m === 'capital' ? 'ui.first.capital' : F.kind === 'general_union' ? 'item.members_all' : 'ui.first.members')).join(', ') })
    : j.verdict === 'no' ? t('ui.due.why_no')
      : j.why.includes('kind') ? t('ui.due.why_kind', { kind: t(`kind.${F.kind}`) }) : j.why.map((w) => t(`ui.due.why_${w}`)).join(' ')
  const people = (n) => t('ui.due.people', { n }), money = (n) => t('ui.due.won', { n })
  const notes = [
    j.verdict === 'unknown' && goBtn(t('ui.due.fill_missing'), 'items/1'),
    j.approved_differs && h('p', { class: 'note warn' }, svg('ask', 15), h('span', {}, t('ui.due.approved_differs')), goBtn(t('ui.to_compare'), 'compare/members_total')),
    j.tell_office && h('p', { class: 'note' }, h('span', {}, t('ui.due.tell_office'))),
  ]
  const left = due.left, over = F.status === 'draft' || F.status === 'revising' ? left < 0 : false
  const time = F.submitted_on
    ? [h('p', { class: 'days done' }, t(`status.${F.status}`)), h('p', {}, dated(F.submitted_on)), F.late > 0 && h('p', { class: 'warnish' }, t('ui.due.late', { n: F.late }))]
    : [h('p', { class: over || left <= 7 ? 'days hot' : 'days' }, left === 0 ? t('ui.due.today') : over ? t('ui.due.past', { n: -left }) : t('ui.due.left', { n: left })),
      h('p', { class: 'due-date' }, t('ui.due.until', { date: dated(due.date), day: weekday(due.date) })),
      !due.ended ? h('p', { class: 'sub' }, t('ui.due.not_ended')) : due.weekend ? h('p', { class: 'sub' }, t('ui.due.weekend')) : null]
  return h('section', { class: 'verdict', id: 'verdict' },
    h('div', { class: 'verdict-main' }, verdictMark(j.verdict),
      h('div', { class: 'verdict-text' },
        h('div', { class: 'verdict-line' }, h('h1', {}, t(`ui.due.verdict.${j.verdict}`)), !F.locked && icoBtn('pencil', t('ui.due.edit'), editFiling, { id: 'filing-edit' })),
        h('p', {}, why, ' ', h('span', { class: 'sub' }, t(`ui.due.law.${F.kind}`))),
        isGeneral() && h('div', { class: 'limits' }, limitBar(t(F.kind === 'general_union' ? 'item.members_all' : 'ui.first.members'), j.members, LIMIT.members, people), h('span', { class: 'limits-or sub' }, t('ui.due.either')), limitBar(t('ui.first.capital'), j.capital, LIMIT.capital, money)),
        notes)),
    h('div', { class: 'verdict-time' }, time))
}

// ---------- the line of days ----------
function timeline() {
  const { end, closing, today, due } = F.timeline
  const points = [
    { key: 'end', at: end, name: t('ui.due.point_end') },
    { key: 'closing', at: closing, name: t('ui.due.point_closing') },
    { key: 'today', at: today, name: t('ui.due.point_today') },
    { key: 'due', at: due, name: t('ui.due.point_due') },
  ]
  const known = points.filter((p) => p.at).map((p) => p.at).sort()
  const from = known[0], span = Math.max(1, daysTo(from, known.at(-1)))
  // A meeting without a date stands between the end of the year and the deadline, where it has to be held.
  for (const p of points) p.x = p.at ? daysTo(from, p.at) / span : Math.min(0.5, (daysTo(from, end) + daysTo(end, due) * 0.42) / span)
  points.sort((a, b) => a.x - b.x)
  // Names that would lie over each other go above and below the line in turn.
  let up = false
  const room = /^(ko|ja|zh)/.test(lang) ? 0.19 : 0.26
  for (const [i, p] of points.entries()) { up = i > 0 && p.x - points[i - 1].x < room ? !up : false; p.up = up }
  const now = points.find((p) => p.key === 'today').x
  return h('section', { class: 'time', 'aria-label': t('ui.due.line') },
    h('div', { class: 'track' }, h('i', { class: 'gone', style: `width:${now * 100}%` }),
      h('ol', {}, points.map((p) => h('li', { class: `at ${p.key}${p.at ? '' : ' open'}${p.up ? ' up' : ''}${p.x < 0.08 ? ' first' : p.x > 0.92 ? ' last' : ''}`, style: `--x:${(p.x * 100).toFixed(2)}%` },
        h('span', { class: 'dot', 'aria-hidden': 'true' }),
        h('span', { class: 'at-text' }, h('b', {}, p.name), p.at ? h('span', { class: 'num' }, dated(p.at)) : F.locked ? h('span', {}, t('ui.empty_value')) : btn(t('ui.due.closing_add'), () => { U.filter = 'all'; goTo('compare'); startMeeting('minutes', 'general', { closing_ok: true }) }, 'link', { id: 'closing-add' })))))))
}

// ---------- what is left ----------
const TODO = { decide: ['diff', 'compare'], write: ['empty', 'items/1'], check: ['ask', 'compare'], files: ['file', 'files'], checks: ['check', 'files'] }
function todoLine(x) {
  const [mark, text] = {
    closing_first: ['ask', () => t('ui.todo.closing_first')],
    item: ['diff', () => (x.diff ? t('ui.todo.item', { what: itemName(x.key), n: comma(Math.abs(x.diff)) }) : t('ui.todo.item_plain', { what: itemName(x.key) }))],
    pair: ['diff', () => t('ui.todo.pair', { what: pairName(x.key), n: x.n ?? 1 })],
    write: ['empty', () => t('ui.todo.write', { n: x.n })],
    check: ['ask', () => (x.key ? t('ui.todo.check_one', { what: checkName(x.key) }) : t('ui.todo.check', { n: x.n }))],
    files: ['file', () => t('ui.todo.files', { n: x.n })],
    checks: ['check', () => t('ui.todo.checks', { n: x.n })],
  }[x.what] ?? ['ask', () => x.key ?? '']
  return h('li', {}, h('button', { type: 'button', class: `todo ${mark}`, 'data-id': `${x.what}-${x.key ?? x.step ?? ''}`, onclick: () => goTo(x.go) }, svg(mark, 17), h('span', { class: 'todo-text' }, text()), svg('arrow', 15)))
}
/** A pair is named by the kind of its meeting, wherever that stands in its key. */
const pairName = (key) => { const kind = String(key ?? '').split(/[/.:]/).find((k) => ['general', 'delegates', 'board', 'other'].includes(k)); return kind ? t(`meeting.${kind}`) : t('ui.group.meetings') }
const checkName = (key) => { const k = String(key); return F.items[k] ? itemName(k) : typeof raw(`ui.warn.${k}`) === 'string' ? t(`ui.warn.${k}`) : pairName(k) }
function remaining() {
  const c = F.counts, counts = Object.keys(TODO).filter((k) => c[k] > 0)
  if (F.status === 'submitted' || F.status === 'revised') return h('section', { class: 'left' }, h('h2', {}, t('ui.due.submitted_title')), h('p', {}, t('ui.due.submitted_body')), h('div', { class: 'row-actions' }, goBtn(t('ui.files.revise'), 'files', '')))
  if (F.done || !counts.length) return h('section', { class: 'left' }, h('h2', {}, t('ui.due.all_done')), h('p', {}, t('ui.due.all_done_body')), h('div', { class: 'row-actions' }, submitButton(), goBtn(t('ui.due.copy_first'), 'items/1', '')))
  return h('section', { class: 'left' },
    h('header', { class: 'left-head' }, h('h2', {}, t('ui.due.rest')), h('div', { class: 'left-counts' }, counts.map((k) => h('span', { class: `count-of ${TODO[k][0]}` }, svg(TODO[k][0], 14), t(`ui.count.${k}`), h('b', { class: 'num' }, comma(c[k])))))),
    h('ul', { class: 'todos' }, F.todo.slice(0, 5).map(todoLine)))
}

// ---------- who has to ----------
function guide() {
  const mine = F?.kind
  const parts = h('ol', { class: 'parts' }, [1, 2, 3, 4].map((n) => h('li', {}, h('button', { type: 'button', class: 'link part', disabled: !F, onclick: () => goTo(`items/${n}`) }, h('b', { class: 'num' }, n), h('span', {}, t(`ui.guide.part${n}`))))))
  const row = (kinds, name, who, last) => h('tr', { class: kinds.includes(mine) ? 'mine' : null }, h('th', { scope: 'row' }, name, kinds.includes(mine) && h('span', { class: 'tag teal' }, t('ui.guide.ours'))), h('td', {}, who), last)
  return h('section', { class: 'guide' }, h('h2', {}, t('ui.guide.title')), h('table', {},
    h('thead', {}, h('tr', {}, ['who', 'when', 'what'].map((k) => h('th', { scope: 'col' }, t(`ui.guide.${k}`))))),
    h('tbody', {},
      row(['general', 'general_union'], t('ui.guide.general'), h('div', { class: 'or' }, h('span', {}, t('ui.guide.members')), h('i', {}, t('ui.guide.or')), h('span', {}, t('ui.guide.capital'))), h('td', { rowspan: 2 }, parts)),
      row(['social', 'social_union', 'mixed_union'], t('ui.guide.social'), t('ui.guide.all')))))
}

const drawDue = () => [F.closing_first && h('p', { class: 'strip warn', id: 'closing-first' }, svg('ask', 17), h('span', {}, h('b', {}, t('ui.due.closing_first')), ' ', t('ui.due.closing_first_body'))), verdict(), timeline(), remaining(), guide()]

// The register against the bank: who differs, by how much, and what to do about it.

const moneyVars = (next) => ({ n: next.n, money: money(next.money) })
const nextText = (next) => t(`next.${next.key}`, moneyVars(next))
const nextDo = (next) => t(`next.by_${next.key}`, moneyVars(next))
/** The other steps only open the member. */
const leadsOn = (next) => ['held', 'add', 'fee', 'refund'].includes(next.key)
/** Does what the next step of a member says. `deposit_id` opens that very deposit. */
function followNext(member, deposit_id = null) {
  const { key, n } = member.next ?? {}
  if (key === 'held') return go('deposits', { state: 'held', member_id: member.id, ...(deposit_id != null && { open: deposit_id }) })
  if (key === 'add') return openChange(member, 'add', { shares: n })
  if (key === 'fee') return go('deposits', { state: 'ok', member_id: member.id })
  if (key === 'refund') return openRefund({ member })
  return go('member', { id: member.id })
}

const GAPS = { show: 'gap', left: false, more: false, asking: false, failed: false, ai: null }
const nextSign = (todo, id) => JSON.stringify(todo.rows.find((r) => r.member?.id === id)?.next ?? null)
/** What the AI wrote, without the rows already done: their member's next step is no longer what it was. */
function aiRows(todo) {
  const { ai } = GAPS
  if (!ai || ai.at !== U.at) return null
  const rows = ai.rows.filter(({ row, sign }) => (row.member ? sign === nextSign(todo, row.member.id) : ai.rev === S.rev)).map(({ row }) => row)
  return rows.length ? rows : null
}
async function askTodo() {
  const at = U.at, before = shown.todo
  let stopped = false
  GAPS.asking = () => { stopped = true; call('ask.stop').catch(console.error); GAPS.asking = false; redraw() }
  GAPS.failed = false
  redraw()
  byId('ask-stop')?.focus()
  const todo = await call('gaps.ask', { at }).catch((e) => { console.error(e); return { by: 'failed', rows: [] } })
  if (stopped) return
  GAPS.asking = false
  GAPS.failed = todo.by === 'failed'
  GAPS.ai = todo.by === 'model' ? { at, rev: S.rev, rows: todo.rows.map((row) => ({ row, sign: row.member && nextSign(before, row.member.id) })) } : null
  if (U.screen !== 'gaps') return
  redraw()
  if (document.activeElement === document.body) byId('ask-todo')?.focus()
}

const TODO_FIRST = 3
function todoCard(todo) {
  const ai = aiRows(todo), rows = ai ?? todo.rows
  if (!rows.length) return null
  const seen = GAPS.more ? rows : rows.slice(0, TODO_FIRST)
  const act = (r) => (r.next && r.member ? [nextDo(r.next), () => followNext({ ...r.member, next: r.next }, r.deposit_id)]
    : r.deposit_id != null ? [t('next.by_held'), () => go('deposits', { state: 'held', open: r.deposit_id })]
      : r.member && [t('next.by_over'), () => go('member', { id: r.member.id })])
  return h('section', { class: 'card todos', id: 'todo' },
    h('header', {}, h('h2', {}, t('gaps.todo')), h('span', { class: 'hint' }, ai ? t('gaps.todo_ai') : t('gaps.todo_hint')), h('span', { class: 'gap' }),
      !GAPS.asking && h('span', { class: 'sends' }, h('span', { class: 'hint' }, t('common.ai_sends')), btn([svg('ai', 15), t('gaps.ask')], askTodo, 'small line', { id: 'ask-todo' }))),
    GAPS.asking && h('div', { class: 'asking', role: 'status' }, spin(), h('span', {}, t('gaps.asking')), h('span', { class: 'gap' }), btn(t('common.stop'), () => GAPS.asking(), 'small', { id: 'ask-stop' })),
    GAPS.failed && !GAPS.asking && h('p', { class: 'failed', role: 'status' }, t('gaps.ask_fail')),
    h('ol', { class: 'todo' }, seen.map((r, i) => {
      const [label, run] = act(r) || []
      const key = r.deposit_id != null ? `d${r.deposit_id}` : r.member ? `m${r.member.id}` : i
      return h('li', { 'data-id': key }, h('span', { class: 'no' }, comma(i + 1)), h('span', { class: 'what' }, r.text ? [r.text, r.member?.same_name && h('span', { class: 'hint' }, ` ${r.member.name} · ${tellApart(r.member)}`)] : [h('b', {}, r.member?.name), ' ', (r.member?.phone4 || r.member?.same_name) && h('span', { class: 'hint' }, `${tellApart(r.member)} `), r.next && nextText(r.next)]), label && btn(label, run, 'small', { id: `todo-${key}` }))
    })),
    rows.length > TODO_FIRST && link(GAPS.more ? t('common.shut') : `${t('common.more')} (${comma(rows.length - TODO_FIRST)})`, () => { GAPS.more = !GAPS.more; redraw() }, { id: 'todo-more', class: 'link moreof', 'aria-expanded': String(GAPS.more) }))
}
const proofLine = (c) => h('p', { class: 'proof', id: 'proof' }, t(c.stake ? 'home.proof_stake' : 'home.proof', { confirmed: signedless(c.confirmed), held: plain(c.held.amount), out: plain(c.out.amount), total: plain(c.total), paid: plain(c.paid), stake: signedless(c.stake) }))
/** A number with its minus only. */
const signedless = (n) => (n < 0 ? MINUS : '') + plain(n)

SCREENS.gaps = {
  load: () => call('gaps', { at: U.at, show: GAPS.show, left: GAPS.show === 'all' && GAPS.left }),
  draw({ counts, rows, total, check, todo }) {
    const v = GAPS
    const none = !S.counts.members && !rows.length && isToday()
    if (none) return [titleLine(t('gaps.title'), t('gaps.lead')), empty(artDone(), t('members.empty'), t('members.empty_hint'), btn(t('members.import'), () => go('bring', { what: 'members' }), 'go'))]
    return [
      titleLine(t('gaps.title'), t('gaps.lead'), [btn(t('common.download'), () => download(), '', { id: 'download' })]),
      h('div', { class: 'bar' },
        seg(v.show, [...['gap', 'pending', 'paying'].map((k) => [k, `${t(`gaps.${k}`)} ${comma(counts[k])}`]), ['all', t('gaps.all')]], (s) => { v.show = s; load() }, { label: t('gaps.state'), id: 'show' }),
        v.show === 'all' && h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'with-left', checked: v.left, onchange: (e) => { v.left = e.target.checked; load() } }), t('gaps.with_left')),
        h('span', { class: 'gap' }), atField(), !isToday() && btn(t('common.today'), () => setDay(''), 'small', { id: 'to-today' })),
      todoCard(todo),
      rows.length ? h('div', { class: 'scroll list' }, h('table', { class: 'tall gaps' },
        h('thead', {}, h('tr', {}, h('th', { class: 'stick' }, t('gaps.member')), ['shares', 'book', 'confirmed', 'diff'].map((k) => h('th', { class: 'n' }, t(`gaps.${k}`))), h('th', {}, t('gaps.state')), h('th', {}, t('gaps.next')))),
        h('tbody', {}, rows.map((m) => pressRow(m, {}, h('td', { class: 'stick' }, nameButton(m, m.status === 'out' && ` · ${t('state.out')}`)), h('td', { class: 'n' }, count(m.shares)), h('td', { class: 'n' }, money(m.book)), h('td', { class: 'n' }, money(m.confirmed)), gapCell(m.gap),
          h('td', {}, h('span', { class: 'tags' }, stateChip(m.state), m.state === 'more' && m.pending > 0 && stateChip('pending'))),
          h('td', { class: 'to-next' }, m.next && link(nextText(m.next), () => followNext(m), { id: `next-${m.id}`, title: nextDo(m.next) }))))),
        h('tfoot', {}, h('tr', {}, h('td', { class: 'stick' }, t('common.total')), h('td', { class: 'n' }, count(total.shares)), h('td', { class: 'n' }, money(total.book)), h('td', { class: 'n' }, money(total.confirmed)), gapCell(total.gap), h('td'), h('td')))))
        : v.show === 'gap' ? empty(artDone(), t('gaps.none'), t('gaps.none_hint')) : h('p', { class: 'nothing' }, t('common.none')),
      proofLine(check),
    ]
  },
}

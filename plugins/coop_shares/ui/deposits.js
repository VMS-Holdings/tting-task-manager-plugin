// Deposits: what came into the bank, whose it is, and finishing the ones on hold.
const PAGE = 100
const D = { args: null, state: 'held', q: '', reason: '', limit: PAGE, member_id: null, open: null, mode: null, picks: new Set(), remember: true, parts: [], out: null, other: null, seen: new Map(), was: null, busy: null, asking: null, failed: false }
const KINDS = ['share', 'fee', 'annual', 'other']

/** What a person opened or typed belongs to one deposit. Another one starts from the beginning. */
function openRow(id) {
  Object.assign(D, { open: id, mode: null, touched: false, settled: false, remember: true, parts: [], out: null, other: null, was: null })
}

SCREENS.deposits = {
  async load(args) {
    if (D.args !== args) {
      Object.assign(D, { args, state: args.state ?? 'held', q: '', reason: '', limit: PAGE, member_id: args.member_id ?? null, picks: new Set(), gone: false, jump: args.open ?? null })
      openRow(args.open ?? null)
    }
    // Rows of one member are found among all of them: the list itself is not asked by member.
    const d = await call('deposits.list', { state: D.state, q: D.q, reason: D.state === 'held' ? D.reason : '', limit: D.member_id ? 5000 : D.limit })
    if (D.member_id) d.rows = d.rows.filter((x) => aboutMember(x, D.member_id))
    D.seen = new Map(d.rows.map((x) => [x.id, x]))
    D.gaps = new Map()
    await keepOpen(d)
    D.loose = false
    for (const id of D.picks) if (!D.seen.has(id)) D.picks.delete(id)
    return d
  },
  draw: (d) => [
    titleLine(t('deposits.title'), t('deposits.lead'), [btn(t('deposits.add'), () => go('bring', { what: 'deposits' }), 'go', { id: 'add-deposits' }), btn(t('common.download'), () => download(), '', { id: 'download' })]),
    d.counts.all > 0 && depositBar(d),
    asking(),
    !d.counts.all ? empty(artFirst(), t('deposits.empty'), t('deposits.empty_hint'), btn(t('deposits.add'), () => go('bring', { what: 'deposits' }), 'go'))
      : !d.rows.length && D.state === 'held' && !D.q && !D.reason && !D.member_id ? empty(artDone(), t('deposits.done'), t('deposits.done_hint'), btn(t('deposits.to_gaps'), () => go('gaps'), 'line', { id: 'to-gaps' }))
        : !d.rows.length ? h('p', { class: 'quiet' }, t('common.none'))
          : [depositTable(d), d.more && !D.member_id && h('div', { class: 'bar middle' }, btn(t('common.more'), () => { D.limit += PAGE; load() }, '', { id: 'more' }))],
  ],
  /** Back on it, the same row is open, without what was given up. */
  left() { openRow(D.open); D.jump = D.open },
  leave() { return D.mode === 'split' && D.touched ? [t('split.open')] : [] },
}

const sameId = (m, id) => m?.id === id
const aboutMember = (x, id) => x.parts.some((p) => sameId(p.member, id)) || x.cands.some((c) => sameId(c.member, id)) || !!x.hint?.parts.some((p) => sameId(p.member, id))

/** The opened deposit may have been finished or deleted elsewhere since. It stays in its place and shows how it is now. */
async function keepOpen(d) {
  if (!D.open) return
  let x = D.seen.get(D.open)
  const loose = D.loose
  D.loose = false
  if (!x) {
    if (loose) return openRow(null)
    try { x = await call('deposits.get', { id: D.open }) } catch (e) {
      if (errorKey(e) === 'error.gone') say(t('stale.gone'))
      return openRow(null)
    }
    if (x.id !== D.open) return openRow(null)
    const at = d.rows.findIndex((r) => r.date < x.date)
    d.rows.splice(at < 0 ? d.rows.length : at, 0, x)
    D.seen.set(x.id, x)
  }
  if (D.was === 'held' && x.state !== 'held') Object.assign(D, { mode: null, settled: true })
  else if (D.was !== x.state) D.settled = false
  D.was = x.state
  // A member picked here may be gone too: the row stays, without the member.
  const picked = [...D.parts, D.out, D.other && { member: D.other }].filter((p) => p?.member)
  await Promise.all([...new Set(picked.map((p) => p.member.id))].map(async (id) => {
    try { D.gaps.set(id, (await call('members.get', { id, at: '' })).member) } catch (e) {
      if (errorKey(e) !== 'error.gone') throw e
      for (const p of picked) if (p.member.id === id) p.member = null
      if (D.other?.id === id) D.other = null
    }
  }))
  // A suggestion for someone outside the candidates comes without the difference.
  const lone = x.hint?.parts.length === 1 && x.hint.parts[0]
  if (lone && lone.kind === 'share' && lone.member && !x.cands.some((c) => sameId(c.member, lone.member.id)) && !D.gaps.has(lone.member.id)) await gapOf(lone.member.id)
}
async function gapOf(id) {
  try { D.gaps.set(id, (await call('members.get', { id, at: '' })).member) } catch (e) { console.error(e) }
}

function depositBar(d) {
  const kept = D.member_id && memberIn(d.rows, D.member_id)
  const inState = async (v) => { if (!(await dropSplit())) return; Object.assign(D, { state: v, reason: '', limit: PAGE, picks: new Set() }); openRow(null); load() }
  return h('div', { class: 'bar tools' },
    seg(D.state, [['held', `${t('deposits.held')} ${comma(d.counts.held)}`], ['ok', `${t('deposits.ok')} ${comma(d.counts.ok)}`], ['out', `${t('deposits.out')} ${comma(d.counts.out)}`], ['all', t('deposits.all')]], inState, { id: 'state', label: t('gaps.state') }),
    D.member_id && h('button', { type: 'button', class: 'chip press', id: 'clear-member', 'aria-label': `${kept?.name ?? ''} ${t('common.close')}`, onclick: () => { D.member_id = null; load() } }, kept ? `${kept.name} · ${tellApart(kept)}` : t('gaps.member'), svg('x', 13)),
    searchBox(D.q, (q) => { if (q === D.q) return; Object.assign(D, { q, limit: PAGE, loose: true }); load() }, t('deposits.find'), { id: 'find' }),
    D.state === 'held' && Object.keys(d.reasons).length > 0 && select(D.reason, [['', t('deposits.reason_all')], ...Object.entries(d.reasons).map(([k, n]) => [k, `${t(`reason.${k}`)} ${comma(n)}`])], (v) => { Object.assign(D, { reason: v, limit: PAGE, loose: true }); load() }, { id: 'reason', 'aria-label': t('deposits.reason') }),
    h('span', { class: 'gap' }),
    d.counts.held > 0 && (D.state === 'held' || D.state === 'all') && h('div', { class: 'askbox' }, h('button', { type: 'button', class: 'btn line', id: 'ask', disabled: !!D.asking, onclick: askAi }, svg('ai', 16), t('deposits.ask')), h('span', { class: 'hint' }, t('common.ai_sends'))))
}
function memberIn(rows, id) {
  for (const x of rows) for (const m of [...x.cands, ...x.parts, ...(x.hint?.parts ?? [])]) if (sameId(m.member, id)) return m.member
  return null
}

// ---------- asking the model ----------
const asking = () => (D.asking
  ? h('div', { class: 'asking', role: 'status' }, spin(), h('span', {}, t('deposits.asking', { n: D.asking.n })), h('span', { class: 'gap' }), btn(t('common.stop'), stopAi, 'small', { id: 'ask-stop' }))
  : D.failed && h('div', { class: 'banner note failed', role: 'alert' }, h('span', {}, t('deposits.asked_fail')), h('span', { class: 'gap' }), btn(t('deposits.retry'), askAi, 'small', { id: 'ask-again' }), icoBtn('x', t('common.close'), () => { D.failed = false; redraw() }, { id: 'ask-hide' })))
async function askAi() {
  if (D.asking) return
  const ids = [...D.picks].filter((id) => D.seen.get(id)?.state === 'held')
  const mine = { n: Math.min(50, ids.length || S.counts.held) }
  Object.assign(D, { asking: mine, failed: false })
  redraw()
  let by = 'failed', n = 0
  try { ({ by, n } = await call('deposits.ask', { ids })) } catch (e) { console.error(e) }
  if (D.asking !== mine) return
  D.asking = null
  D.failed = by === 'failed'
  if (by === 'model') say(n ? t('deposits.asked', { n }) : t('deposits.asked_none'), { ms: 6000 })
  if (U.screen === 'deposits') await load()
}
function stopAi() {
  D.asking = null
  redraw()
  call('ask.stop').catch(sayError)
}

// ---------- the list ----------
function depositTable(d) {
  const all = d.rows.length > 0 && d.rows.every((x) => D.picks.has(x.id))
  const pickAll = h('input', { type: 'checkbox', id: 'pick-all', checked: all, 'aria-label': t('common.select_all'), onchange: (e) => { D.picks = new Set(e.target.checked ? d.rows.map((x) => x.id) : []); redraw() } })
  pickAll.indeterminate = !all && D.picks.size > 0
  const longest = Math.max(...d.rows.map((x) => money(x.amount).length))
  afterDraw(arrive)
  const cell = (cls, ...inside) => h('span', { role: 'columnheader', class: cls }, inside)
  return h('div', { class: 'deps', role: 'table', 'aria-label': t('deposits.title'), style: `--amt:${longest}ch` },
    D.picks.size ? h('div', { class: 'dep head picked', role: 'row' }, h('span', { role: 'columnheader' }, pickAll), h('span', { role: 'cell', class: 'does' }, h('b', { role: 'status' }, t('common.selected', { n: D.picks.size })), pickedActs(d)))
      : h('div', { class: 'dep head', role: 'row' }, cell('', pickAll), cell('', t('deposits.date')), cell('', t('deposits.payer')), cell('amt', t('deposits.amount')), cell('', t({ held: 'deposits.why', all: 'gaps.state' }[D.state] ?? 'deposits.linked')), h('span', { role: 'columnheader', 'aria-label': t('common.open') })),
    d.rows.map(depositRow))
}
function pickedActs(d) {
  const rows = d.rows.filter((x) => D.picks.has(x.id)), held = rows.filter((x) => x.state === 'held'), done = rows.filter((x) => x.state !== 'held')
  return h('span', { class: 'acts' },
    held.length > 0 && btn(t('deposits.apply'), () => applyAll(held), 'small go', { id: 'apply' }),
    done.length > 0 && btn(t('deposits.reopen'), () => reopen(done), 'small', { id: 'reopen' }),
    btn(t('common.delete'), () => removeDeposits(rows), 'small bad', { id: 'delete-picked' }))
}
/** Opening something else would lose a division being typed: asks first. */
const dropSplit = async () => !D.touched || confirmAsk(t('common.discard_title'), t('common.discard_body', { fields: t('split.open') }), t('common.discard'), true)
const nameOf = (x) => x.name || t('deposits.no_name')
function depositRow(x) {
  const open = D.open === x.id
  const toggle = async () => {
    if (!(await dropSplit())) return
    if (open) {
      const stays = !D.settled
      await fold(document.querySelector('.held.open .why'), { open: false })
      if (D.open === x.id) openRow(null)
      if (!stays) return load()
    } else { openRow(x.id); D.was = x.state; D.unfold = x.id }
    redraw()
    if (!open) { await keepOpen({ rows: [] }); if (D.open === x.id && x.hint) redraw() }
  }
  const under = [x.time, x.memo].filter(Boolean).join(' · ')
  return h('div', { class: `held ${open ? 'open' : ''}`, 'data-id': x.id, role: 'rowgroup' },
    h('div', { class: 'dep', role: 'row', onclick: (e) => { if (!e.target.closest('input, button') && !String(getSelection())) toggle() } },
      h('span', { role: 'cell' }, h('input', { type: 'checkbox', id: `pick-${x.id}`, checked: D.picks.has(x.id), 'aria-label': t('common.select', { name: nameOf(x) }), onchange: (e) => { e.target.checked ? D.picks.add(x.id) : D.picks.delete(x.id); redraw() } })),
      h('span', { class: 'when', role: 'cell' }, x.date),
      h('span', { class: 'who', role: 'cell' }, h('b', { class: x.name ? null : 'cut' }, nameOf(x)), under && h('span', {}, under)),
      h('span', { class: 'amt', role: 'cell' }, money(x.amount)),
      h('span', { class: 'chips', role: 'cell' }, x.state === 'held' ? [x.reasons.map((r) => chip(t(`reason.${r}`), 'hold')), x.hint && chip(t('cand.ai'), 'ai')] : settledCell(x)),
      h('span', { role: 'cell' }, h('button', { type: 'button', class: 'icon', id: `open-${x.id}`, 'aria-expanded': open ? 'true' : 'false', 'aria-label': `${nameOf(x)} ${t(open ? 'common.shut' : 'common.open')}`, onclick: toggle }, h('span', { class: 'chev' }, svg('down', 16))))),
    open && (x.state === 'held' ? heldBox(x) : settledBox(x)))
}
const settledCell = (x) => [h('span', { class: 'linked' }, x.state === 'out' ? [...new Set(x.parts.map((p) => t(`split.${p.kind}`)))].join(', ') : [...new Set(x.parts.map((p) => p.member && nameApart(p.member)).filter(Boolean))].join(', ')), D.state === 'all' && x.state === 'out' && chip(t('deposits.out')), x.by && chip(t(`deposits.${x.by}`), x.by === 'auto' ? 'ok' : '')]

/** The row just opened unfolds, and a row this screen was sent to is brought into view. */
function arrive() {
  const el = D.open && document.querySelector(`.held[data-id="${D.open}"]`)
  if (D.unfold === D.open) fold(el?.querySelector('.why')).then(() => el?.isConnected && el.scrollIntoView({ block: 'nearest', behavior: still.matches ? 'auto' : 'smooth' }))
  D.unfold = null
  if (el && D.jump === D.open) el.scrollIntoView({ block: 'center' })
  D.jump = null
}

// ---------- one on hold ----------
const bare = (name) => name.normalize('NFKC').toLowerCase().replace(/\s/g, '')
const otherName = (x, m) => !!x.name && !!m && bare(x.name) !== bare(m.name)
/** Several people's money, or money mixed with a fee, is meant to be divided. */
const toDivide = (x) => x.reasons.some((r) => r === 'combined' || r === 'uneven')

function heldBox(x) {
  const lone = x.hint?.parts.length === 1 && x.hint.parts[0].kind === 'share' ? x.hint.parts[0].member : null
  const same = lone && x.cands.find((c) => sameId(c.member, lone.id))
  const cands = x.cands.filter((c) => c !== same)
  const asksName = [lone, D.other, ...x.cands.map((c) => c.member)].some((m) => otherName(x, m))
  const first = !toDivide(x)
  const mode = (m) => () => { D.mode = D.mode === m ? null : m; D.touched = false; if (m === 'split' && D.mode) startSplit(x); if (m === 'out' && D.mode) D.out = { kind: 'fee', member: (x.cands.length === 1 && !weak(x, x.cands[0]) && x.cands[0].member) || null, note: '' }; redraw(); byId(D.mode === 'other' ? 'other-member' : D.mode === 'out' ? 'out-kind-fee' : '')?.focus() }
  const why = h('div', { role: 'cell' }, x.reasons.map((r) => h('div', { class: 'reason' }, h('b', {}, t(`reason.${r}`)), h('p', { class: 'hint' }, t(`because.${r}`, { money: money(x.amount), unit: money(S.setup.unit) })))),
    asksName && D.mode !== 'split' && D.mode !== 'out' && h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'remember', checked: D.remember, onchange: (e) => { D.remember = e.target.checked } }), h('span', {}, t('cand.remember'))))
  const acts = h('div', { class: 'more' },
    btn(t('cand.other'), mode('other'), 'small', { id: `other-${x.id}`, 'data-other': x.id, 'aria-expanded': D.mode === 'other' ? 'true' : 'false' }),
    btn(t('split.open'), mode('split'), `small ${first ? '' : 'go'}`, { id: `split-${x.id}`, 'data-split': x.id }),
    btn(t('split.out'), mode('out'), 'small', { id: `out-${x.id}`, 'data-out': x.id }),
    h('span', { class: 'pair' }, recordActs(x)))
  const list = [
    x.hint && (lone ? candRow(x, { ...(same ?? D.gaps?.get(lone.id)), member: lone, why: x.hint.why }, { ai: true, first: true }) : hintRow(x)),
    cands.map((c, i) => candRow(x, { ...c, why: t(`cand.${c.why}`, { ...c.vars, money: c.vars?.money == null ? '' : money(c.vars.money) }) }, { first: first && !x.hint && i === 0 && !tied(cands) && !weak(x, c) })),
    !x.hint && !x.cands.length && h('p', { class: 'hint nobody' }, t('cand.none')),
    acts,
    D.mode === 'other' && h('div', { class: 'other' }, memberBox(D.other, async (m) => { D.other = m; if (m) await gapOf(m.id); redraw() }, { id: 'other-member', label: t('cand.other') }), D.other && candRow(x, { ...D.gaps?.get(D.other.id), member: D.other, why: '' }, { first: true, key: '-other' })),
  ]
  return h('div', { class: 'why', role: 'row' }, why, h('div', { role: 'cell' }, D.mode === 'split' ? splitBox(x) : D.mode === 'out' ? outBox(x) : list))
}
/** Two people fit equally well: neither is put forward. */
const tied = ([a, b]) => !!b && a.why === b.why && (a.gap === b.gap || a.why === 'in_memo')
/** A payer nobody knows, and only the money fits: no reason to put that member forward. */
const weak = (x, c) => c.why === 'short_same' && x.reasons.includes('unknown')
const recordActs = (x) => [
  btn(t('common.edit'), () => openDeposit(x), 'small quiet', { id: `edit-${x.id}`, 'data-edit': x.id }),
  btn(t('common.delete'), () => removeDeposits([x]), 'small quiet', { id: `delete-${x.id}`, 'data-delete': x.id })]
const arrow = (from, to) => h('b', {}, signed(from), ' → ', h('span', { class: to === 0 ? 'zero' : null }, signed(to)))
const candRow = (x, c, { ai = false, first = false, key = '' } = {}) => h('div', { class: `cand ${first ? 'top' : ''}` },
  h('div', { class: 'who' }, h('b', {}, c.member.name, ' ', h('span', {}, tellApart(c.member))), (ai || c.why) && h('span', {}, ai && chip(t('cand.ai'), 'ai'), ai && ' ', c.why),
    c.gap != null && h('span', { class: 'stands' }, `${t('member.book')} ${plain(c.book)} · ${t('member.confirmed')} ${signedPlain(c.confirmed)}`)),
  h('div', { class: 'to' }, c.gap != null && [h('span', { class: 'hint' }, t('cand.after')), arrow(c.gap, c.gap + x.amount)]),
  btn(t('cand.link'), () => finish([x], [{ item: whole(x, c.member), text: t('deposits.linked_to', { name: nameApart(c.member) }) }]), `small ${first ? 'go' : ''}`, { id: `link-${x.id}-${c.member.id}${key}`, 'data-link': c.member.id, disabled: D.busy === x.id, 'aria-label': `${c.member.name} ${tellApart(c.member)} ${t('cand.link')}` }))
const partText = (p) => [p.kind !== 'share' && t(`split.${p.kind}`), p.member && `${p.member.name} · ${tellApart(p.member)}`, p.kind === 'other' && p.note].filter(Boolean).join(' ')
/** A suggestion that divides the money. */
const hintRow = (x) => h('div', { class: 'cand top wide' },
  h('div', { class: 'who' }, h('span', {}, chip(t('cand.ai'), 'ai'), ' ', x.hint.why), h('ul', { class: 'partlist' }, x.hint.parts.map((p) => h('li', {}, h('span', {}, partText(p)), h('b', { class: 'num' }, money(p.amount)))))),
  btn(t('cand.link'), () => finish([x], [{ item: { id: x.id, ver: x.ver, parts: sendable(x.hint.parts), remember: false }, text: t(x.hint.parts.some((p) => p.kind === 'share') ? 'deposits.split_done' : 'deposits.out_done') }]), 'small go', { id: `link-${x.id}-ai`, 'data-link': 'ai', disabled: D.busy === x.id }))
const sendable = (parts) => parts.map((p) => ({ kind: p.kind, member_id: p.member?.id ?? null, amount: p.amount, note: p.note ?? '' }))
const whole = (x, m) => ({ id: x.id, ver: x.ver, parts: [{ kind: 'share', member_id: m.id, amount: x.amount, note: '' }], remember: otherName(x, m) && D.remember })

/** Saves, folds the row away and opens the next one on hold. `work` is one `{ item, text }` per deposit. */
async function finish(rows, work) {
  if (D.busy) return
  const [x] = rows
  D.busy = x.id
  redraw()
  const list = [...D.seen.values()].filter((r) => r.state === 'held'), at = list.findIndex((r) => r.id === x.id)
  let r
  try {
    r = await call('deposits.resolve', { items: work.map((w) => w.item) })
    if (D.state === 'held') {
      await fold(document.querySelector(`.held[data-id="${x.id}"]`), { open: false, ms: 200 })
      const next = (list[at + 1] ?? list[at - 1])?.id ?? null
      openRow(next)
      Object.assign(D, { unfold: next, was: 'held' })
    } else openRow(null)
    D.touched = false
  } catch (e) { sayError(e) }
  D.busy = null
  await load()
  if (!r) return
  sayResult(work[0].text, r)
  // The button that was pressed is gone with its row.
  if (document.activeElement === document.body || document.activeElement === byId('body')) byId(D.open ? `open-${D.open}` : 'to-gaps')?.focus({ preventScroll: true })
}

// ---------- dividing one deposit ----------
function startSplit(x) {
  const from = x.hint?.parts.length > 1 ? x.hint.parts : x.fill.length ? x.fill : [{ kind: 'share', member: null, amount: null }]
  D.parts = from.map((p) => ({ kind: p.kind, member: p.member, amount: p.amount, note: p.note ?? '', blank: p.amount == null }))
}
const used = () => D.parts.filter((p) => !p.blank)
/** Why the division cannot be saved yet, or null. */
function splitWrong(x) {
  const rows = used()
  if (!rows.length || rows.reduce((n, p) => n + (p.amount ?? 0), 0) !== x.amount) return 'sum'
  if (rows.some((p) => !p.amount)) return 'error.amount_bad'
  if (rows.some((p) => p.kind !== 'other' && !p.member)) return 'bad.member'
  return null
}
function splitBox(x) {
  const tell = h('div', { class: 'tell', role: 'status' })
  const save = btn([D.busy === x.id && spin(), t('split.save')], () => finish([x], [{ item: { id: x.id, ver: x.ver, parts: sendable(used()), remember: false }, text: t(used().some((p) => p.kind === 'share') ? 'deposits.split_done' : 'deposits.out_done') }]), 'small go', { id: 'split-save' })
  const count = () => {
    const left = x.amount - used().reduce((n, p) => n + (p.amount ?? 0), 0), wrong = splitWrong(x)
    const uneven = used().some((p) => p.kind === 'share' && p.amount && p.amount % S.setup.unit)
    fill(tell, h('b', { class: `left-over ${left < 0 ? 'minus' : left > 0 ? 'plus' : 'even'}` }, left > 0 ? t('split.left', { money: money(left) }) : left < 0 ? t('split.over', { money: money(-left) }) : t('split.even')),
      wrong && wrong !== 'sum' && h('span', { class: 'wrong' }, t(wrong)), !wrong && uneven && h('span', { class: 'hint' }, t('split.uneven')))
    save.disabled = !!wrong || D.busy === x.id
  }
  const change = (p, what) => { Object.assign(p, what); D.touched = true }
  const rows = D.parts.map((p, i) => h('div', { class: 'splitrow', role: 'group', 'aria-label': `${t('split.open')} ${i + 1}` },
    select(p.kind, KINDS.map((k) => [k, t(`split.${k}`)]), (v) => { change(p, { kind: v }); redraw() }, { id: `split-kind-${i}`, 'aria-label': t('split.kind') }),
    p.kind === 'other' ? h('input', { id: `split-note-${i}`, value: p.note, maxlength: 500, placeholder: t('split.other_note'), 'aria-label': t('split.note'), oninput: (e) => change(p, { note: e.target.value }) })
      : memberBox(p.member, (m) => { change(p, { member: m }); count() }, { id: `split-member-${i}`, label: t('split.member') }),
    moneyBox(p.amount ?? p.text, (n, text) => { change(p, { amount: n, text, blank: !text.trim() }); count() }, { id: `split-amount-${i}`, 'aria-label': t('split.amount'), placeholder: '0' }),
    icoBtn('x', t('split.remove'), () => { D.parts.splice(i, 1); D.touched = true; redraw() }, { id: `split-remove-${i}`, disabled: D.parts.length < 2 })))
  count()
  return h('div', { class: 'split' }, h('div', { class: 'splitrow names', 'aria-hidden': 'true' }, h('span', {}, t('split.kind')), h('span', {}, t('split.member')), h('span', { class: 'n' }, t('split.amount')), h('span')), rows,
    h('div', { class: 'more' }, h('button', { type: 'button', class: 'link', id: 'split-add', onclick: () => { D.parts.push({ kind: 'share', member: null, amount: null, note: '', blank: true }); D.touched = true; redraw(); byId(`split-kind-${D.parts.length - 1}`)?.focus() } }, t('split.add')), h('span', { class: 'gap' }), tell,
      btn(t('common.cancel'), () => { D.mode = null; D.touched = false; redraw(); byId(`split-${x.id}`)?.focus() }, 'small quiet', { id: 'split-cancel' }), save))
}

// ---------- not share money ----------
function outBox(x) {
  const o = D.out, needs = o.kind !== 'other'
  const send = () => { D.outWrong = needs && !o.member; if (D.outWrong) { redraw(); return byId('out-member')?.focus() } finish([x], [{ item: { id: x.id, ver: x.ver, parts: [{ kind: o.kind, member_id: needs ? o.member.id : null, amount: x.amount, note: o.note }], remember: false }, text: t('deposits.out_done') }]) }
  return h('div', { class: 'outbox' }, h('b', {}, t('split.out_title')),
    seg(o.kind, ['fee', 'annual', 'other'].map((k) => [k, t(`split.${k}`)]), (v) => { o.kind = v; D.outWrong = false; redraw() }, { id: 'out-kind', label: t('split.kind') }),
    needs ? field(t('split.member'), memberBox(o.member, (m) => { o.member = m; if (m && D.outWrong) { D.outWrong = false; redraw() } }, { id: 'out-member', label: t('split.member') }), { need: true, error: D.outWrong && !o.member ? t('bad.member') : null })
      : field(t('split.note'), h('input', { id: 'out-note', value: o.note, maxlength: 500, placeholder: t('split.other_note'), oninput: (e) => { o.note = e.target.value } })),
    h('div', { class: 'more' }, h('span', { class: 'gap' }), btn(t('common.cancel'), () => { D.mode = null; redraw(); byId(`out-${x.id}`)?.focus() }, 'small quiet', { id: 'out-cancel' }), btn([D.busy === x.id && spin(), t('split.out_save')], send, 'small go', { id: 'out-save', disabled: D.busy === x.id })))
}

// ---------- one already settled ----------
const settledBox = (x) => h('div', { class: 'why settled', role: 'row' }, h('div', { role: 'cell' },
  D.settled && h('p', { class: 'found-done', role: 'status' }, t('error.settled')),
  h('ul', { class: 'partlist' }, x.parts.map((p) => h('li', {}, chip(t(`split.${p.kind}`), p.kind === 'share' ? 'ok' : ''), p.member ? h('button', { type: 'button', class: 'link', id: `to-${x.id}-${p.member.id}`, onclick: () => go('member', { id: p.member.id }) }, `${p.member.name} · ${tellApart(p.member)}`) : h('span', {}, p.note), h('b', { class: 'num' }, money(p.amount))))),
  h('div', { class: 'more' }, btn(t('deposits.reopen'), () => reopen([x]), 'small', { id: `reopen-${x.id}`, 'data-reopen': x.id }), h('span', { class: 'pair' }, recordActs(x)))))

// ---------- several at once ----------
/** What each deposit would become: the suggestion, else the ready division, else the member whose missing money it fills. */
function suggestions(rows) {
  const given = new Map(), out = []
  for (const x of rows) {
    const full = x.fill.filter((p) => p.amount)
    const ready = full.length && full.every((p) => p.member || p.kind === 'other') && full.reduce((n, p) => n + p.amount, 0) === x.amount
    let parts = x.hint?.parts ?? (toDivide(x) && ready ? full : null)
    if (!parts && x.cands.length) {
      // Someone named goes before those the money alone fits.
      const named = x.cands.filter((c) => !weak(x, c)), able = named.length ? named : x.cands
      const left = (c) => c.gap + (given.get(c.member.id) ?? 0) + x.amount
      const best = able.find((c) => left(c) === 0) ?? able[0]
      // Two people fit equally well: that one stays on hold for a person to tell apart.
      if (able.some((c) => c !== best && c.why === best.why && (left(c) === left(best) || c.why === 'in_memo'))) continue
      parts = [{ kind: 'share', member: best.member, amount: x.amount }]
    }
    if (!parts) continue
    for (const p of parts) if (p.member && p.kind === 'share') given.set(p.member.id, (given.get(p.member.id) ?? 0) + p.amount)
    out.push({ x, parts })
  }
  return out
}
function applyAll(rows) {
  const all = suggestions(rows)
  if (!all.length) return say(t('deposits.apply_none'))
  let remember = true
  const renamed = ({ x, parts }) => parts.length === 1 && parts[0].kind === 'share' && otherName(x, parts[0].member)
  dialog({
    title: () => t('deposits.apply_title', { n: all.length }), wide: true,
    body: () => [h('ul', { class: 'pairs' }, all.map(({ x, parts }) => h('li', {}, h('span', { class: 'num' }, t('deposits.apply_line', { date: x.date, payer: nameOf(x), money: money(x.amount), who: parts.map((p) => partText(p) + (parts.length > 1 ? ` ${money(p.amount)}` : '')).join(', ') }))))),
      all.some(renamed) && h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'apply-remember', checked: remember, onchange: (e) => { remember = e.target.checked } }), h('span', {}, t('cand.remember')))],
    save: ['cand.link', async () => {
      const r = await call('deposits.resolve', { items: all.map((a) => ({ id: a.x.id, ver: a.x.ver, parts: sendable(a.parts), remember: remember && renamed(a) })) })
      D.picks = new Set(); openRow(null)
      await load()
      sayResult(all.length === 1 && all[0].parts.length === 1 && all[0].parts[0].member ? t('deposits.linked_to', { name: nameApart(all[0].parts[0].member) }) : t('common.saved'), r)
    }],
  })
}
async function reopen(rows) {
  const r = await run(async () => { const got = await call('deposits.reopen', { ids: rows.map((x) => x.id) }); D.picks = new Set(); openRow(null); return got })
  if (r) sayResult(t('deposits.reopened', { n: r.n }), r)
}
async function removeDeposits(rows) {
  if (!(await confirmAsk(t('deposits.delete_title', { n: rows.length }), t('deposits.delete_body'), t('common.delete'), true))) return
  const r = await run(async () => { const got = await call('deposits.delete', { ids: rows.map((x) => x.id) }); D.picks = new Set(); openRow(null); return got })
  if (r) sayResult(t('deposits.deleted', { n: r.n }), r)
}

// ---------- one deposit by hand ----------
function openDeposit(deposit = null) {
  const start = (x) => ({ date: x?.date ?? today(), time: x?.time ?? '', name: x?.name ?? '', amount: x?.amount ?? null, memo: x?.memo ?? '' })
  let was = start(deposit), now = { ...was }, id = deposit?.id ?? null, ver = deposit?.ver ?? null, wrong = {}
  const names = { date: 'deposits.date', time: 'deposits.time', name: 'deposits.payer', amount: 'deposits.amount', memo: 'deposits.memo' }
  const changed = () => Object.keys(names).filter((k) => (now[k] ?? '') !== (was[k] ?? ''))
  const show = (k, v) => (k === 'amount' && v != null ? money(v) : v)
  const set = (k) => (v) => { now[k] = v; if (wrong[k]) { delete wrong[k]; d.redraw() } }
  const note = h('p', { class: 'hint amber' })
  const send = async () => {
    wrong = {}
    if (!now.date) wrong.date = 'bad.date_missing'
    else if (now.date > today()) wrong.date = 'bad.date_future'
    if (!now.amount) wrong.amount = now.typed ? 'bad.amount' : 'bad.amount_missing'
    if (Object.keys(wrong).length) { d.redraw(); byId(wrong.date ? 'dep-date' : 'dep-amount')?.focus(); return false }
    const { typed, ...body } = now
    let r
    try { r = await saveOnce('deposits.save', { ...(id ? { id, ver } : {}), ...body }) } catch (e) {
      const key = errorKey(e)
      if (key === 'error.gone' && id) { d.warn(() => goneNote(() => { id = ver = null; d.save() })); return false }
      if (key !== 'error.changed') throw e
      const saved = await call('deposits.get', { id }), theirs = start(saved), mine = { ...now }, touched = changed()
      was = theirs
      ver = saved.ver
      now = { ...theirs, ...Object.fromEntries(touched.map((k) => [k, mine[k]])) }
      const differs = Object.keys(names).filter((k) => theirs[k] !== mine[k])
      d.redraw()
      d.warn(() => staleNote(differs.map((k) => [t(names[k]), show(k, theirs[k]), show(k, mine[k])]), () => d.save(), () => { now = { ...theirs }; d.warn(null); d.redraw() }))
      return false
    }
    if (!r) return false
    closeDialog(true)
    await load()
    const ok = r.state === 'ok' ? 1 : 0
    sayResult(deposit && id ? t('common.saved') : r.state === 'out' ? t('common.saved') : t('import.done_deposits', { n: 1, ok, held: 1 - ok }), r)
  }
  const d = dialog({
    title: () => t(deposit ? 'deposits.edit' : 'deposits.new'),
    dirty: () => changed().map((k) => t(names[k])),
    body: () => [
      h('div', { class: 'beside' }, field(t('deposits.date'), dateBox(now.date, set('date'), { id: 'dep-date' }), { need: true, error: wrong.date && t(wrong.date) }),
        field(t('deposits.time'), h('input', { type: 'time', id: 'dep-time', step: now.time.length > 5 ? 1 : null, value: now.time, onchange: (e) => set('time')(e.target.value) }))),
      field(t('deposits.payer'), h('input', { id: 'dep-name', value: now.name, maxlength: 60, autocomplete: 'off', oninput: (e) => set('name')(e.target.value) })),
      field(t('deposits.amount'), moneyBox(now.amount ?? now.typed, (n, text) => { now.typed = text.trim(); set('amount')(n); fill(note, reopens()) }, { id: 'dep-amount' }), { need: true, error: wrong.amount && t(wrong.amount) }),
      note,
      field(t('deposits.memo'), h('input', { id: 'dep-memo', value: now.memo, maxlength: 500, oninput: (e) => set('memo')(e.target.value) })),
    ],
    save: ['common.save', send],
    again: () => fill(note, reopens()),
  })
  // Only a link made by a person is undone by a new amount: an automatic one is looked at again anyway.
  function reopens() { return deposit?.state !== 'held' && deposit?.by === 'person' && now.amount !== was.amount ? t('deposits.edit_reopens') : '' }
}

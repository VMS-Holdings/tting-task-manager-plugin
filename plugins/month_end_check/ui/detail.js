// One item with its two sources side by side, and what can be done about it.
/**
 * What the person has begun on the open item. `draft`: typed and not saved, by field. `picks`: ids of the chosen rows, null until the
 * person chooses. `find`: the search for other rows. `clash`: a save that met a newer value. `ai`: the opinion. `live`: redraws what
 * follows from the typed values.
 */
const newWork = (key) => ({ key, draft: {}, added: [], picks: null, normal: true, find: null, known: new Map(), form: false, clash: null, note: '', projects: null, ai: { sig: null, busy: false, answer: null }, live: null })
let WORK = newWork(null)
/** Longer than the 20 seconds the server gives the model. */
const AI_WAIT = 23_000

function beginWork(key) {
  if (WORK.key !== key) WORK = newWork(key)
  else if (!U.dirty()) Object.assign(WORK, { draft: {}, added: [], clash: null })
  const mine = WORK
  U.dirty = () => WORK === mine && (Object.keys(mine.draft).length > 0 || mine.added.length > 0)
}
/** A change on the open item. When the item is over, the next one opens (`leave`). */
async function act(work) {
  if (U.running) return false
  WORK.note = ''
  HERE.leaving = { key: WORK.key, next: openAfter(WORK.key) }
  const ok = await run(work)
  if (!ok) { HERE.leaving = null; refresh() }
  return ok
}
/** A change from a dialog. The line at the bottom lies behind it, so what went wrong is said inside. */
async function inDialog(fail, work) {
  let failed = null
  const ran = await run(async () => { try { await work() } catch (e) { failed = e } })
  if (failed) fail(errorText(failed))
  return ran && !failed
}
const clearWork = () => Object.assign(WORK, { draft: {}, added: [], clash: null, picks: null, find: null, form: false })
/** Saves rows. When somebody else was faster the item shows both values and asks. */
const saveRows = (args, said) => act(async () => {
  const r = await call('save', args)
  if (r.conflict) { WORK.clash = { ...r.conflict, args, said }; return }
  clearWork()
  sayDone(t(said), r.undo)
})

// ---------- fields that remember what was typed ----------
const plain = (s) => String(s ?? '').normalize('NFKC').replace(/\s+/g, '').toLowerCase()
/** Whole won from what a person types, or null. */
function readAmount(text, { minus = false } = {}) {
  const s = String(text).normalize('NFKC').replace(/[,\s원]/g, '').replace('−', '-')
  return /^-?\d{1,12}$/.test(s) && (minus || !s.startsWith('-')) ? Number(s) : null
}
const typed = (name, base) => WORK.draft[name] ?? base
function remember(name, value, base) {
  if (value === base) delete WORK.draft[name]
  else WORK.draft[name] = value
  WORK.live?.()
}
const textField = (name, base, extra = {}) => h('input', { id: name, value: typed(name, base), autocomplete: 'off', oninput: (e) => remember(name, e.target.value, base), ...extra })
/** An amount: commas while it is not being typed. The draft holds the text, `amountOf` its number. */
function amountField(name, base, { minus = false, ...extra } = {}) {
  const shown = base == null ? '' : comma(base)
  const check = (el) => el.setAttribute('aria-invalid', name in WORK.draft && readAmount(el.value, { minus }) === null)
  const el = h('input', {
    value: typed(name, shown), class: 'end num', inputmode: 'numeric', autocomplete: 'off', ...extra,
    oninput: (e) => { const n = readAmount(e.target.value, { minus }); remember(name, n !== null && n === base ? shown : e.target.value, shown); check(e.target) },
    onchange: (e) => { const n = readAmount(e.target.value, { minus }); if (n !== null) e.target.value = comma(n) },
  })
  check(el)
  return el
}
const amountOf = (name, base, options) => (name in WORK.draft ? readAmount(WORK.draft[name], options) : base)

// ---------- two sources ----------
const sourceLink = (place) => place && h('button', { class: 'link', type: 'button', onclick: () => go(place) }, t('check.source'))
const cellText = (v) => (v instanceof Node ? v : h('span', {}, v))
/**
 * Two columns with the same facts on the same line. `rows`: `[label, left, right, same]`; `same` true, false, or null where the two are not
 * compared. An empty value says so, `undefined` leaves the place empty.
 */
function sourcePair([leftName, leftPlace], [rightName, rightPlace], rows) {
  const value = (v, same, last) => h('div', { class: ['v', last && 'last', same === false && v && 'off', !v && 'none'].filter(Boolean).join(' ') }, v === undefined ? '' : cellText(v || t('unit.none')))
  return h('div', { class: 'pair' },
    h('span'), h('div', { class: 'src' }, leftName, sourceLink(leftPlace)), h('span'), h('div', { class: 'src' }, rightName, sourceLink(rightPlace)),
    rows.map(([label, left, right, same = null], i) => {
      const last = i === rows.length - 1
      return [h('div', { class: 'k' }, label), value(left, same, last),
        h('div', { class: 'seam' }, same !== null && h('i', { class: same ? 'same' : 'diff', role: 'img', 'aria-label': t(same ? 'state.fit' : 'state.differs') }, svg(same ? 'ok' : 'differs', same ? 14 : 12))),
        value(right, same, last)]
    }))
}
/** The facts of one source alone. */
const sourceFacts = (name, place, rows) => h('div', { class: 'pair single' }, h('span'), h('div', { class: 'src' }, name, sourceLink(place)),
  rows.map(([label, v], i) => [h('div', { class: 'k' }, label), h('div', { class: `v ${i === rows.length - 1 ? 'last' : ''} ${v ? '' : 'none'}` }, cellText(v || t('unit.none')))]))
const joined = (rows, f) => rows.map(f).filter(Boolean).join(', ')
const otherMonth = (iso) => iso && iso.slice(0, 7) !== S.month && h('span', { class: 'pill' }, t('data.other_month', { month: dateText(iso.slice(0, 7), { month: 'long' }) }))

/** Rows to choose from. `many`: several at once. */
function choices(rows, { many, name }) {
  return h('div', { class: 'options' }, rows.map(({ id, on, text, why, pick }) => h('label', { class: 'option', 'data-id': `${name}-${id}` },
    h('input', { type: many ? 'checkbox' : 'radio', name, checked: on, onchange: (e) => pick(e.target.checked) }), h('span', {}, text, why && h('span', { class: 'why' }, why)))))
}
function redrawDetail() {
  if (U.tab === 'check' && D?.item && D.key === WORK.key && byId('detail')) drawAround(() => byId('detail').replaceWith(detailOf(D)))
}

// ---------- bank rows to link ----------
const freeOf = (c) => c.free ?? c.tx.amount
/** Candidates in the order of the opinion, unless the person has already chosen. */
function candidatesOf(d) {
  const { answer } = WORK.ai
  const all = [...d.candidates]
  if (answer?.order && !WORK.picks) {
    const at = (c) => { const n = answer.order.findIndex((o) => o.tx === c.tx.id); return n < 0 ? answer.order.length : n }
    all.sort((a, b) => at(a) - at(b))
  }
  for (const c of all) WORK.known.set(c.tx.id, c)
  return all
}
function pickedOf(d, all) {
  const [best] = all
  const sure = best && (all.length === 1 || best.same_payer || best.same_name || best.has_no || WORK.ai.answer?.by === 'model' && WORK.ai.answer.order?.length > 0)
  const ids = WORK.picks ?? (sure ? [best.tx.id] : [])
  return ids.map((id) => WORK.known.get(id)).filter(Boolean)
}
/** The reason beside a candidate: the opinion, or what the rules see. */
function whyOf(c) {
  const o = WORK.ai.answer?.order?.find((x) => x.tx === c.tx.id)
  if (o?.why) return [WORK.ai.answer.by === 'model' && [aiTag(), ' '], o.why, o.quote && !o.why.includes(o.quote) && ` ‘${o.quote}’`]
  const key = o?.why_key ?? (c.same_payer ? 'same_payer' : c.same_name ? 'same_name' : c.days != null && c.days <= 1 ? 'near_date' : null)
  return key && t(`why.${key}`)
}
function txChoices(d, all) {
  const picks = pickedOf(d, all)
  const many = !!WORK.find || picks.length > 1
  const extra = (WORK.find?.rows ?? []).filter((c) => !all.some((a) => a.tx.id === c.tx.id))
  const shown = [...all, ...extra, ...picks.filter((c) => ![...all, ...extra].includes(c))]
  const row = (c) => ({
    id: c.tx.id, on: picks.includes(c), why: whyOf(c),
    text: [h('b', {}, c.tx.payer || c.tx.memo || t('unit.empty')), ` ${money(c.tx.amount)}, ${day(c.tx.date)} `, otherMonth(c.tx.date), freeOf(c) < c.tx.amount && h('span', { class: 'pill' }, t('share.free', { amount: money(freeOf(c)) }))],
    pick: (on) => {
      const now = picks.map((x) => x.tx.id)
      WORK.picks = many ? (on ? [...now, c.tx.id] : now.filter((id) => id !== c.tx.id)) : [c.tx.id]
      redrawDetail()
    },
  })
  return [
    WORK.ai.busy && h('p', { class: 'hint thinking', role: 'status' }, spin(), t('ai.reading_share'), h('span', {}, t('ai.sent'))),
    all.length > 1 && h('h3', { class: 'lead' }, `${t('share.candidates')} ${comma(all.length)}`),
    shown.length > 0 && choices(shown.map(row), { many, name: 'tx' }),
    WORK.find && findBox(d, extra),
  ]
}
let findTimer
function findBox(d, extra) {
  const { text, busy, rows } = WORK.find
  return h('div', { class: 'finding' },
    h('label', { class: 'find' }, svg('find'), h('input', { id: 'find-tx', value: text, placeholder: t('share.find_hint'), 'aria-label': t('share.find_hint'), autocomplete: 'off', oninput: (e) => { WORK.find.text = e.target.value; clearTimeout(findTimer); findTimer = setTimeout(findTx, 200) } })),
    busy && !rows ? spin() : rows && !extra.length && h('p', { class: 'hint', role: 'status' }, t(d.issue.kind === 'share' ? 'share.find_none' : 'data.none_found')))
}
async function findTx() {
  const mine = WORK
  const { find } = mine
  if (!find) return
  const { text } = find
  Object.assign(find, { busy: true, rev: S.rev })
  try {
    const { rows } = await call('tx.find', { key: mine.key, find: text })
    if (WORK !== mine || mine.find !== find || find.text !== text) return
    Object.assign(find, { rows, busy: false })
    for (const c of rows) if (!mine.known.has(c.tx.id) || mine.known.get(c.tx.id).tx.rev !== c.tx.rev) mine.known.set(c.tx.id, c)
  } catch (e) { Object.assign(find, { rows: find.rows ?? [], busy: false }); sayError(e) }
  await TYPED.composing
  if (WORK === mine) redrawDetail()
}
const findButton = (label) => btn(label, () => {
  WORK.find = WORK.find ? null : { text: '', rows: null, busy: false }
  if (WORK.find) findTx()
  redrawDetail()
  byId(WORK.find ? 'find-tx' : 'do-find')?.focus()
}, '', { id: 'do-find', 'aria-expanded': !!WORK.find })
/** Shares out what is missing over the chosen rows, in their order. */
function sharedOut(picks, rest) {
  return picks.map((c) => { const amount = Math.min(freeOf(c), rest); rest -= amount; return { c, amount } }).filter((x) => x.amount > 0)
}
/** Links bank rows to one row. Somebody may have linked one of them a moment ago. */
const linkRows = (args) => act(async () => {
  const r = await call('link', args)
  if (r.taken) { Object.assign(WORK, { note: t('share.taken', r.taken), picks: null, find: null }); return }
  clearWork()
  sayDone(args.kind === 'share' ? t('said.linked', { amount: money(r.diff) }) : t('said.paired'), r.undo)
})

// ---------- what each kind of item shows ----------
const effect = (label, was, now) => h('span', {}, `${label} `, h('b', { class: was ? 'amber' : 'green' }, diffText(was)), now !== undefined && [h('span', { 'aria-hidden': 'true' }, ' → '), h('b', { class: now ? 'amber' : 'green' }, diffText(now))])
const diffText = (n) => (typeof n === 'number' ? money(n) : n)
const spendDiff = (n) => (n ? t(n > 0 ? 'strip.over' : 'strip.under', { amount: money(Math.abs(n)) }) : money(0))
const waitButton = () => btn(t('decide.wait'), () => decide('waiting', { said: 'said.waiting' }), 'quiet', { id: 'do-wait' })
const reasonButton = () => btn(t('decide.reason'), askReason, 'quiet', { id: 'do-reason' })
const decide = (state, { text = '', person = '', said }) => act(async () => { const r = await call('decide', { keys: [WORK.key], state, text, person }); clearWork(); sayDone(t(said), r.undo) })

const VIEWS = {
  share(d) {
    const { entry, member } = d
    const { rest } = d.issue.vars
    const all = candidatesOf(d)
    const picks = pickedOf(d, all)
    const parts = sharedOut(picks, rest)
    const linking = parts.reduce((sum, p) => sum + p.amount, 0)
    const after = parts.length === 1 && picks[0].after != null ? picks[0].after : d.before - linking
    const [one] = picks.length ? picks : all
    const linked = d.linked.reduce((sum, l) => sum + l.amount, 0)
    const verdict = linked ? t('verdict.share_short', { linked: money(linked), rest: money(rest) })
      : t(!one ? 'verdict.share_none' : one.same_payer ? 'verdict.share_payer' : one.same_name ? 'verdict.share_name' : 'verdict.share_other')
    const every = (f) => (picks.length ? picks.every(f) : null)
    const texts = (f) => (picks.length ? joined(picks, f) : undefined)
    const wanted = linked ? rest : entry.amount
    const place = (p) => (p ? `data/bank_txs/${p.tx.id}` : null)
    const rows = [
      [t('share.amount'), money(wanted), texts((c) => money(c.tx.amount)), every(() => picks.reduce((sum, c) => sum + c.tx.amount, 0) === wanted)],
      [t('share.date'), entry.date ? day(entry.date) : monthName(entry.month), texts((c) => day(c.tx.date)), entry.date ? every((c) => c.tx.date === entry.date) : null],
      [t('share.name'), entry.member_name, texts((c) => c.tx.payer), every((c) => c.same_name || plain(c.tx.payer) === plain(entry.member_name))],
      [t('share.payer'), member.payer && (member.payer_relation ? `${member.payer} (${member.payer_relation})` : member.payer), texts((c) => c.tx.payer), member.payer ? every((c) => c.same_payer) : null],
      [t('share.no'), entry.member_no, texts((c) => c.tx.memo) || (picks.length ? '' : undefined), every((c) => c.has_no)],
      [t('share.balance'), undefined, texts((c) => c.tx.balance != null && money(c.tx.balance)) || (picks.length ? '' : undefined)],
    ]
    const link = () => linkRows({ kind: 'share', row: entry.id, row_rev: entry.rev, txs: parts.map(({ c, amount }) => ({ id: c.tx.id, rev: c.tx.rev, amount })), ...(member.status === 'pending' && { set_normal: WORK.normal }) })
    return {
      verdict,
      body: [
        d.linked.length > 0 && h('div', { class: 'linked' }, h('h3', {}, t('share.linked')), d.linked.map((l) => h('div', { class: 'linked-row' }, stateTag('fit', l.tx.payer || l.tx.memo), h('span', { class: 'num' }, `${money(l.amount)}, ${day(l.tx.date)}`), h('span', { class: 'gap' }),
          btn(t('matched.undo'), () => act(async () => { const r = await call('unlink', { link: l.link }); sayDone(t('matched.unlinked'), r.undo) }), 'quiet', { 'aria-label': `${l.tx.payer} ${money(l.amount)} ${t('matched.undo')}` })))),
        txChoices(d, all),
        picks.length ? sourcePair([t('share.left'), `data/share_entries/${entry.id}`], [t('share.right'), place(picks[0])], rows) : sourceFacts(t('share.left'), `data/share_entries/${entry.id}`, rows.slice(0, 5)),
        picks.some((c) => c.no_voucher) && h('p', { class: 'hint remark' }, t('share.no_voucher')),
      ],
      effect: [parts.length > 0 && effect(t('share.effect'), d.before, after),
        parts.length > 0 && member.status === 'pending' && h('label', { class: 'check' }, h('input', { id: 'set-normal', type: 'checkbox', checked: WORK.normal, onchange: (e) => { WORK.normal = e.target.checked } }), t('share.set_normal'))],
      acts: [btn([svg('link'), parts.length > 1 ? t('share.link_many', { n: parts.length }) : t('share.link')], link, 'go', { id: 'do-link', disabled: !parts.length }), findButton(t('share.find')), waitButton(), reasonButton()],
    }
  },

  stray({ tx, member }) {
    const add = () => act(async () => { const r = await call('stray.add', { tx: tx.id, member: member.id }); sayDone(t('said.linked', { amount: money(r.diff) }), r.undo) })
    return {
      verdict: t('verdict.stray'),
      body: sourcePair([t('share.left'), `data/members/${member.id}`], [t('share.right'), `data/bank_txs/${tx.id}`], [
        [t('share.amount'), '', money(tx.amount), false],
        [t('share.date'), '', day(tx.date), false],
        [t('share.name'), member.name, tx.payer, plain(member.name) === plain(tx.payer)],
        [t('share.payer'), member.payer, tx.payer, member.payer ? plain(member.payer) === plain(tx.payer) : null],
        [t('share.no'), member.no, tx.memo, plain(tx.memo).includes(plain(member.no))],
      ]),
      acts: [btn([svg('link'), t('share.add_entry')], add, 'go', { id: 'do-add' }), reasonButton()],
    }
  },

  spend(d) {
    const base = (s) => s.amount
    const now = (s) => amountOf(`share-${s.id}`, base(s))
    const fresh = () => WORK.added.map((a) => readAmount(a.amount))
    const changed = () => d.shares.filter((s) => `share-${s.id}` in WORK.draft)
    const isWrong = () => d.shares.some((s) => now(s) === null) || WORK.added.some((a) => !a.project || readAmount(a.amount) === null)
    const total = () => [...d.shares.map((s) => now(s) ?? base(s)), ...fresh().map((n) => n ?? 0)].reduce((a, b) => a + b, 0)
    const picture = h('div'), said = h('div', { class: 'effect' }), wasOf = new Map()
    const fix = btn(t('spend.save'), () => save(), 'go', { id: 'do-correct' })
    const save = () => saveRows({
      table: 'allocations', reason: WORK.draft.why ?? '',
      rows: [...changed().map((s) => ({ id: s.id, rev: s.rev, values: { amount: now(s) } })), ...WORK.added.map((a) => ({ values: { code: d.code, project: a.project, amount: readAmount(a.amount) } }))],
    }, 'said.corrected')
    const live = () => {
      const sum = total()
      const touched = changed().length + WORK.added.length > 0
      picture.replaceChildren(spendRuler(d, [...d.shares.map((s) => [s.project_name, now(s) ?? base(s)]), ...WORK.added.map((a, i) => [WORK.projects?.find((p) => p.id === a.project)?.name ?? '', fresh()[i] ?? 0])], sum))
      for (const s of d.shares) {
        const first = s.corrections.filter((c) => c.field === 'amount').at(-1)
        const was = `share-${s.id}` in WORK.draft ? base(s) : first ? Number(first.was) : null
        wasOf.get(s.id).replaceChildren(...(was == null ? [] : [h('span', { class: 'was' }, t('spend.was', { amount: money(was) }))]))
      }
      const lefts = new Map()
      for (const s of changed()) if (s.left != null && now(s) !== null) lefts.set(s.project, { name: s.project_name, was: s.left, now: (lefts.get(s.project)?.now ?? s.left) + base(s) - now(s) })
      const left = (n) => (n < 0 ? t('data.over', { amount: money(-n) }) : money(n))
      said.replaceChildren(...[
        d.payments.length > 0 && effect(t(touched ? 'spend.effect' : 'field.diff'), spendDiff(d.diff), touched ? spendDiff(sum - d.net) : undefined),
        ...[...lefts.values()].map((l) => h('span', { class: 'hint num' }, `${t('spend.left', { project: l.name })} ${left(l.was)} → ${left(l.now)}`)),
        isWrong() && touched && h('span', { class: 'wrong', role: 'alert' }, t('error.bad_amount')),
      ].filter(Boolean))
      // The amounts are zero or not by the number, and the words of `spendDiff` are never empty.
      said.querySelectorAll('b').forEach((b, i) => { b.className = (i ? sum - d.net : d.diff) ? 'amber' : 'green' })
      fix.disabled = d.locked || !touched || isWrong()
    }
    const line = (s) => {
      const was = h('div')
      wasOf.set(s.id, was)
      return h('tr', { 'data-share': s.id, 'data-id': `allocations-${s.id}` },
        h('td', {}, s.project_name, h('div', { class: 'hint only-narrow' }, s.used_for)),
        h('td', {}, s.approval_no || h('span', { class: 'hint' }, t('unit.none')), s.approval && h('div', { class: 'hint' }, t(`value.${s.approval.status}`))),
        h('td', {}, h('span', { class: 'pill' }, t(`spend.allowed_${s.allowed}`))),
        h('td', { class: 'only-wide' }, s.used_for, s.approval?.title && h('div', { class: 'hint' }, [s.approval.title, s.approval.note].filter(Boolean).join(', '))),
        h('td', { class: 'end' }, amountField(`share-${s.id}`, s.amount, { 'aria-label': t('spend.amount_of', { project: s.project_name }) }), was))
    }
    const newLine = (a, i) => h('tr', { 'data-id': `new-${i}` },
      h('td', { colspan: 4 }, h('div', { class: 'acts' }, h('select', { 'aria-label': t('spend.project'), onchange: (e) => { a.project = Number(e.target.value) || null; WORK.live() } }, h('option', { value: '' }, t('spend.project')), (WORK.projects ?? []).map((p) => h('option', { value: p.id, selected: p.id === a.project }, p.name))),
        icoBtn('x', t('edit.cancel'), () => { WORK.added.splice(i, 1); redrawDetail() }))),
      h('td', { class: 'end' }, h('input', { class: 'end num', inputmode: 'numeric', value: a.amount, 'aria-label': t('spend.amount'), oninput: (e) => { a.amount = e.target.value; WORK.live() }, onchange: (e) => { const n = readAmount(e.target.value); if (n !== null) e.target.value = a.amount = comma(n) } })))
    const add = async () => {
      const mine = WORK
      try { mine.projects ??= (await call('rows', { table: 'projects' })).rows } catch (e) { return sayError(e) }
      if (WORK !== mine) return
      const rest = d.net - total()
      mine.added.push({ project: null, amount: rest > 0 ? comma(rest) : '' })
      redrawDetail()
      document.querySelector('#detail tr[data-id^="new-"]:last-child select')?.focus()
    }
    const { vars } = d.issue
    const verdict = vars.case === 'none' ? t('verdict.none', { amount: money(d.net) }) : ['no_card', 'negative'].includes(vars.case) ? t(`verdict.${vars.case}`) : t(`verdict.${vars.case}`, { amount: money(Math.abs(d.diff)) })
    const pay = d.payments[0]
    return {
      verdict, live, effectNode: said,
      body: [
        h('div', { class: 'facts' }, h('span', { class: 'hint' }, [d.code, d.date && day(d.date), d.store].filter(Boolean).join(', ')), sourceLink(pay ? `data/card_payments/${pay.id}` : d.shares[0] && `data/card_payments/allocations-${d.shares[0].id}`)),
        picture,
        (d.shares.length > 0 || WORK.added.length > 0) && h('div', { class: 'scroll shares' }, h('table', { class: 'mini' },
          h('thead', {}, h('tr', {}, h('th', {}, t('spend.project')), h('th', {}, t('spend.decision')), h('th', {}, t('spend.allowed')), h('th', { class: 'only-wide' }, t('spend.used_for')), h('th', { class: 'end' }, t('spend.amount')))),
          h('tbody', {}, d.shares.map(line), WORK.added.map(newLine)))),
        d.shares.length > 0 && h('div', { class: 'gap-top' }, field(t('spend.why'), textField('why', '', { placeholder: t('spend.why_hint'), maxlength: 500 }))),
        btn([svg('plus'), t('spend.add')], add, 'quiet add', { id: 'add-share' }),
      ],
      acts: [fix, btn(t('spend.send'), () => sendBack(d), '', { id: 'do-send' }), reasonButton()],
    }
  },

  sign({ row, project }) {
    const { answer, busy } = WORK.ai
    const at = answer?.quote ? row.journal.indexOf(answer.quote) : -1
    const journal = at < 0 ? row.journal : [row.journal.slice(0, at), h('mark', {}, answer.quote), row.journal.slice(at + answer.quote.length)]
    // An opinion whose sentence is not in the journal has no ground, so it is not shown.
    const verdict = answer?.verdict && (at >= 0 || answer.verdict === 'unsure' || answer.by !== 'model') ? answer.verdict : null
    const sign = (to) => () => act(async () => { const r = await call('sign', { ids: [row.id], to }); sayDone(t(`said.${to}`, { n: 1 }), r.undo) })
    return {
      verdict: t('verdict.sign', { user_no: row.user_no, date: day(row.date) }),
      body: [
        sourceFacts(t('table.services'), `data/services/${row.id}`, [
          [t('sign.date'), [day(row.date), row.minutes != null && t('unit.minutes', { n: row.minutes })].filter(Boolean).join(', ')],
          [t('sign.project'), row.project_name],
          [t('sign.rule'), project?.sign_rule || h('span', { class: 'hint' }, t('sign.no_rule'))],
          [t('sign.journal_at'), row.journal_at],
        ]),
        h('h3', { class: 'lead' }, t('sign.journal')),
        row.journal ? h('p', { class: 'journal' }, journal) : h('p', { class: 'hint' }, t('sign.no_journal')),
        busy && h('p', { class: 'hint thinking', role: 'status' }, spin(), t('ai.reading_sign'), h('span', {}, t('ai.sent'))),
        verdict && h('p', { class: 'opinion' }, answer.by === 'model' && aiTag(), h('span', {}, t(`sign.${{ missed: 'missed', cancelled: 'looks_cancelled', unsure: 'unsure' }[verdict]}`))),
      ],
      acts: [btn(t('sign.signed'), sign('signed'), 'go', { id: 'do-signed' }), btn(t('sign.cancelled'), sign('cancelled'), 'tall', { id: 'do-cancelled' }), waitButton()],
    }
  },

  voucher(d) {
    const { voucher } = d
    const all = candidatesOf(d)
    const picks = pickedOf(d, all).slice(0, 1)
    const [one] = picks
    const link = () => linkRows({ kind: 'book', row: voucher.id, row_rev: voucher.rev, txs: [{ id: one.tx.id, rev: one.tx.rev, amount: Math.min(freeOf(one), voucher.amount) }] })
    return {
      verdict: t('verdict.voucher'),
      body: [
        !all.length && !WORK.find && h('p', { class: 'hint remark' }, t('book.no_candidate')),
        bookChoices(d, all, one),
        one ? bookPair(voucher, one.tx) : sourceFacts(t('book.left'), `data/vouchers/${voucher.id}`, voucherFacts(voucher)),
      ],
      acts: [btn([svg('link'), t('book.link')], link, 'go', { id: 'do-link', disabled: !one }), findButton(t('book.find')), reasonButton()],
    }
  },

  tx(d) {
    const { tx, candidates } = d
    const one = candidates.find((c) => c.voucher.id === WORK.picks?.[0]) ?? (candidates.length === 1 ? candidates[0] : null)
    const link = () => linkRows({ kind: 'book', row: one.voucher.id, row_rev: one.voucher.rev, txs: [{ id: tx.id, rev: tx.rev, amount: Math.min(tx.amount, one.voucher.amount) }] })
    const verdict = t('verdict.tx')
    if (candidates.length && !WORK.form) return {
      verdict,
      body: [
        choices(candidates.map((c) => ({ id: c.voucher.id, on: c === one, text: [h('b', {}, c.voucher.summary || t('unit.empty')), ` ${money(c.voucher.amount)}, ${day(c.voucher.date)}`], why: c.days <= 1 && t('why.near_date'), pick: () => { WORK.picks = [c.voucher.id]; redrawDetail() } })), { name: 'voucher' }),
        one ? bookPair(one.voucher, tx) : sourceFacts(t('book.right'), `data/bank_txs/${tx.id}`, txFacts(tx)),
      ],
      acts: [btn([svg('link'), t('book.link_voucher')], link, 'go', { id: 'do-link', disabled: !one }), btn(t('book.add'), () => { WORK.form = true; redrawDetail(); byId('v-date')?.focus() }, '', { id: 'do-voucher' }), reasonButton()],
    }
    const { draft } = d
    const value = (name) => typed(`v-${name}`, draft[name] ?? '')
    const make = btn(t('book.add'), () => act(async () => {
      const r = await call('voucher.add', { tx: tx.id, values: { ...draft, date: value('date'), summary: value('summary').trim(), debit: value('debit').trim(), credit: value('credit').trim(), amount: amountOf('v-amount', draft.amount) } })
      clearWork()
      sayDone(t('said.paired'), r.undo)
    }), 'go', { id: 'do-voucher' })
    return {
      verdict,
      live() { make.disabled = d.locked || !value('date') || !amountOf('v-amount', draft.amount) },
      body: [
        sourceFacts(t('book.right'), `data/bank_txs/${tx.id}`, txFacts(tx)),
        h('h3', { class: 'lead' }, t('book.add')),
        h('div', { class: 'two' },
          field(t('field.date'), textField('v-date', draft.date, { type: 'date' })), field(t('field.amount'), amountField('v-amount', draft.amount, { id: 'v-amount' })),
          field(t('field.debit'), textField('v-debit', draft.debit, { maxlength: 60 })), field(t('field.credit'), textField('v-credit', draft.credit, { maxlength: 60 }))),
        field(t('field.summary'), textField('v-summary', draft.summary, { maxlength: 200 })),
      ],
      acts: [make, candidates.length > 0 && btn(t('edit.cancel'), () => { WORK.form = false; WORK.draft = {}; redrawDetail(); byId('do-voucher')?.focus() }), reasonButton()],
    }
  },

  balance(d) {
    const { last } = d
    const minus = { minus: true }
    const now = () => amountOf('balance', d.book, minus)
    const said = h('div', { class: 'effect' })
    const save = btn(t('book.save_balance'), () => saveRows({ table: 'months', rows: [{ rev: d.month_rev, values: { book_balance: now() } }] }, 'said.corrected'), 'go', { id: 'do-balance' })
    return {
      verdict: t('verdict.balance', { amount: money(Math.abs(d.diff)) }),
      effectNode: said,
      live() {
        const n = now()
        const touched = 'balance' in WORK.draft
        said.replaceChildren(effect(t(touched ? 'spend.effect' : 'field.diff'), d.diff, touched && n !== null ? n - d.bank : undefined), ...(n === null ? [h('span', { class: 'wrong', role: 'alert' }, t('error.bad_amount'))] : []))
        save.disabled = d.locked || !touched || n === null
      },
      body: [
        sourcePair([t('table.vouchers')], [t('table.bank_txs'), last && `data/bank_txs/${last.id}`], [
          [t('figure.balance'), amountField('balance', d.book, { ...minus, id: 'book-balance', 'aria-label': t('book.book_balance') }), money(d.bank), false],
          ...(last ? [[t('book.last'), undefined, `${day(last.date)}, ${last.payer || last.memo}`], [t('field.amount'), undefined, `${t(`book.${last.dir}`)} ${money(last.amount)}`]] : []),
        ]),
      ],
      acts: [save, reasonButton()],
    }
  },

  approval(d) {
    const { voucher, approval, near } = d
    const { case: why } = d.issue.vars
    const number = btn(t('book.change_no'), () => saveRows({ table: 'vouchers', rows: [{ id: voucher.id, rev: voucher.rev, values: { approval_no: typed('approval-no', voucher.approval_no).trim() } }] }, 'said.corrected'), approval ? '' : 'go', { id: 'do-number' })
    const status = approval && btn(t('book.approve'), () => saveRows({ table: 'approvals', rows: [{ id: approval.id, rev: approval.rev, values: { status: typed('approval-status', approval.status) } }] }, 'said.corrected'), 'go', { id: 'do-approve' })
    const no = typed('approval-no', voucher.approval_no)
    return {
      verdict: t(`verdict.${why}`, { no: voucher.approval_no }),
      live() {
        number.disabled = d.locked || !('approval-no' in WORK.draft) || !WORK.draft['approval-no'].trim()
        if (status) status.disabled = d.locked || !('approval-status' in WORK.draft)
      },
      body: [
        sourcePair([t('book.left'), `data/vouchers/${voucher.id}`], [t('table.approvals'), approval && `data/approvals/${approval.id}`], [
          [t('field.approval_no'), voucher.approval_no, approval?.no ?? '', !!approval],
          [t('field.amount'), money(voucher.amount), approval ? approval.amount == null ? '' : money(approval.amount) : undefined, approval?.amount != null ? approval.amount === voucher.amount : null],
          [t('share.date'), day(voucher.date), approval ? approval.decided && day(approval.decided) : undefined],
          [t('field.summary'), voucher.summary, approval ? approval.title : undefined],
          ...(approval ? [[t('field.status'), undefined, h('select', { id: 'approval-status', 'aria-label': t('field.status'), onchange: (e) => remember('approval-status', e.target.value, approval.status) },
            ['waiting', 'review', 'approved'].map((s) => h('option', { value: s, selected: s === typed('approval-status', approval.status) }, t(`value.${s}`))))]] : []),
        ]),
        near.length > 0 && h('h3', { class: 'lead' }, t('book.near')),
        near.length > 0 && choices(near.map((a) => ({ id: a.id, on: a.no === no, text: [h('b', {}, a.no), ` ${a.title}`], why: [a.amount != null && money(a.amount), t(`value.${a.status}`)].filter(Boolean).join(', '), pick: () => { remember('approval-no', a.no, voucher.approval_no); redrawDetail() } })), { name: 'near' }),
        h('div', { class: 'gap-top' }, field(t('field.approval_no'), textField('approval-no', voucher.approval_no, { maxlength: 60 }))),
      ],
      acts: [status, number, reasonButton()],
    }
  },

  doc(d) {
    const { reported, figure } = d
    const { unit } = d.issue.vars
    // The time of the services is kept in minutes and written in hours.
    const hoursOf = unit === 'minutes'
    const said = h('div', { class: 'effect' })
    const shown = (n) => (hoursOf ? n / 60 : n)
    const now = () => {
      if (!('doc-value' in WORK.draft)) return reported.value
      if (!hoursOf) return readAmount(WORK.draft['doc-value'], { minus: true })
      const n = Number(WORK.draft['doc-value'].replace(/[,\s]/g, '') || NaN)
      return Number.isFinite(n) ? Math.round(n * 60) : null
    }
    const save = btn(t('book.fix_doc'), () => saveRows({ table: 'reported', rows: [{ id: reported.id, rev: reported.rev, values: { value: now() } }] }, 'said.corrected'), 'go', { id: 'do-doc' })
    const gap = (n) => (n ? t(n < 0 ? 'issue.doc.less' : 'issue.doc.more', { amount: unitValue(unit, Math.abs(n)) }) : unitValue(unit, 0))
    const input = hoursOf ? textField('doc-value', String(shown(reported.value)), { class: 'end num', inputmode: 'decimal', 'aria-label': t('book.doc_value') }) : amountField('doc-value', reported.value, { minus: true, id: 'doc-value', 'aria-label': t('book.doc_value') })
    return {
      verdict: t('verdict.doc', { doc: reported.doc }),
      effectNode: said,
      live() {
        const n = now()
        const touched = 'doc-value' in WORK.draft
        said.replaceChildren(effect(t(touched ? 'spend.effect' : 'field.diff'), gap(d.diff), touched && n !== null ? gap(n - d.now) : undefined), ...(n === null ? [h('span', { class: 'wrong', role: 'alert' }, t(hoursOf ? 'import.bad.bad_minutes' : 'error.bad_amount'))] : []))
        said.querySelectorAll('b').forEach((b, i) => { b.className = (i ? n - d.now : d.diff) ? 'amber' : 'green' })
        save.disabled = d.locked || !touched || n === null
      },
      body: sourcePair([reported.doc], [t('book.now_value'), `close/${figure.id}`], [[figureName(figure), input, unitValue(unit, d.now), false]]),
      acts: [save, reasonButton()],
    }
  },
}
const voucherFacts = (v) => [[t('field.amount'), money(v.amount)], [t('field.date'), day(v.date)], [t('field.summary'), v.summary], [t('book.dir'), t(`book.${v.dir}`)], [t('field.approval_no'), v.approval_no]]
const txFacts = (x) => [[t('field.amount'), money(x.amount)], [t('field.date'), [day(x.date), x.time].filter(Boolean).join(', ')], [t('field.payer'), x.payer], [t('field.memo'), x.memo], [t('book.dir'), t(`book.${x.dir}`)], ...(x.balance == null ? [] : [[t('field.balance'), money(x.balance)]])]
function bookPair(v, x) {
  return sourcePair([t('book.left'), `data/vouchers/${v.id}`], [t('book.right'), `data/bank_txs/${x.id}`], [
    [t('field.amount'), money(v.amount), money(x.amount), v.amount === x.amount],
    [t('field.date'), day(v.date), day(x.date), v.date === x.date],
    [t('book.dir'), t(`book.${v.dir}`), t(`book.${x.dir}`), v.dir === x.dir],
    [t('book.summary'), v.summary, [x.payer, x.memo].filter(Boolean).join(', '), x.payer && plain(v.summary).includes(plain(x.payer)) ? true : null],
  ])
}
/** One bank row for a voucher: always one of them, also among those that were searched for. */
function bookChoices(d, all, one) {
  const extra = (WORK.find?.rows ?? []).filter((c) => !all.some((a) => a.tx.id === c.tx.id))
  const shown = [...all, ...extra]
  if (one && !shown.includes(one)) shown.push(one)
  return [
    shown.length > 0 && choices(shown.map((c) => ({ id: c.tx.id, on: c === one, why: c.days <= 1 && t('why.near_date'), text: [h('b', {}, c.tx.payer || c.tx.memo || t('unit.empty')), ` ${money(c.tx.amount)}, ${day(c.tx.date)} `, otherMonth(c.tx.date)], pick: () => { WORK.picks = [c.tx.id]; redrawDetail() } })), { name: 'tx' }),
    WORK.find && findBox(d, extra),
  ]
}
/** What was paid as a ruler, and what was shared out laid under it on the same scale. */
function spendRuler(d, parts, sum) {
  const most = Math.max(d.net, sum, 1)
  const at = (n) => `${Math.max(0, n) / most * 100}%`
  const words = [t('spend.paid', { amount: money(d.net) }), t('spend.shared', { amount: money(sum) }), spendDiff(sum - d.net)].join(', ')
  return h('div', { class: 'ruler', role: 'img', 'aria-label': words },
    h('div', { class: 'hint num' }, d.payments.length ? t('spend.paid', { amount: money(d.net) }) : t('issue.spend.no_card'), d.cancelled > 0 && `, ${t('spend.cancelled', { amount: money(d.cancelled) })}`),
    d.net > 0 && h('div', { class: 'bar paid' }, h('div', { class: 'seg num', style: `width:${at(d.net)}` }, d.code)),
    h('div', { class: 'hint num below' }, parts.length ? t('spend.shared', { amount: money(sum) }) : t('issue.spend.none')),
    h('div', { class: 'bar' },
      parts.filter(([, n]) => n > 0).map(([name, n]) => h('div', { class: `seg num ${n / most < 0.12 ? 'thin' : ''}`, style: `width:${at(n)}`, title: `${name} ${comma(n)}` }, n / most < 0.12 ? '' : `${name} ${comma(n)}`)),
      d.payments.length > 0 && sum > d.net && h('div', { class: 'over', style: `left:${at(d.net)};width:${at(sum - Math.max(0, d.net))}` }),
      sum < d.net && h('div', { class: 'lack', style: `left:${at(sum)};width:${at(d.net - sum)}` }),
      d.net > 0 && h('div', { class: 'limit', style: `left:min(${at(d.net)}, 100% - 2px)` })))
}

// ---------- the frame of an item ----------
function detailOf({ key, item }) {
  const back = btn([svg('left'), t('check.back')], backToList, 'quiet back', { id: 'back' })
  if (!item) return h('section', { id: 'detail', class: 'detail' }, h('div', { class: 'body' }, back, h('div', { class: 'blank' }, h('p', { tabindex: -1 }, t('check.gone')), btn(t('check.back'), backToList))))
  const { issue, log } = item
  const locked = closed() || item.closed
  const view = VIEWS[issue.kind]({ ...item, locked })
  WORK.live = view.live ?? null
  const settled = issue.state !== 'open'
  const reopen = settled && btn(t('decide.reopen'), () => act(async () => { const r = await call('decide', { keys: [key], state: 'open', text: '', person: '' }); sayDone(t('said.opened'), r.undo) }), '', { id: 'do-open' })
  const acts = view.acts.filter((b) => b && !(issue.state === 'waiting' && b.id === 'do-wait') && !(issue.state === 'reason' && b.id === 'do-reason'))
  const box = h('section', { id: 'detail', class: 'detail', 'aria-label': issueWords(issue).title },
    h('div', { class: 'body' }, back,
      h('div', { class: 'verdict' }, h('h2', { tabindex: -1 }, view.verdict), issue.came_back && h('span', { class: 'pill look' }, t('check.came_back'))),
      WORK.note && h('p', { class: 'notice', role: 'alert' }, WORK.note),
      settled && decided(issue),
      view.body,
      WORK.ai.answer?.by === 'rules' && S.ai && ['share', 'sign'].includes(issue.kind) && WORK.ai.sig && h('p', { class: 'hint' }, t('ai.rules')),
      log.length > 0 && h('div', { class: 'trail' }, h('h3', {}, t('check.history')), h('ul', {}, log.map((l) => h('li', {}, h('span', { class: 'num' }, when(l.at)), h('b', {}, t(`by.${l.by}`)), h('span', {}, logWords(l))))))),
    HERE.many ? null : h('div', { class: 'foot' },
      WORK.clash && clashBox(),
      !locked && (view.effectNode ?? (view.effect?.some(Boolean) && h('div', { class: 'effect' }, view.effect))),
      h('div', { class: 'acts' }, acts, reopen)))
  view.live?.()
  if (locked) {
    for (const el of box.querySelectorAll('.foot button, .body input, .body select, .linked button, .add')) el.disabled = true
    box.querySelector('.foot')?.prepend(h('p', { class: 'locked' }, svg('lock', 14), h('span', {}, t('edit.locked')), h('button', { class: 'link', type: 'button', onclick: () => go('close') }, t('tab.close'))))
  }
  return box
}
function decided({ state, decision }) {
  const person = decision?.person
  return h('div', { class: 'decided' }, h('b', {}, state === 'waiting' ? (person ? t('decide.waiting_for', { person }) : t('decide.wait')) : t('decide.reason')), decision?.at && h('span', { class: 'hint' }, when(decision.at)), decision?.text && h('p', {}, decision.text))
}
/** What is saved now beside what was typed, and which of them stays. */
function clashBox() {
  const { now, yours, args, said } = WORK.clash
  const names = Object.keys(yours ?? {}).filter((k) => !['code', 'project', 'member', 'figure'].includes(k))
  const list = (row) => names.map((k) => `${t(`field.${k}`)} ${columnValue(k, row[k])}`).join(', ')
  const drop = () => { clearWork(); load() }
  return h('div', { class: 'notice', role: 'alert' }, h('b', {}, t(now ? 'edit.conflict' : 'edit.conflict_gone')),
    now && h('div', {}, `${t('edit.now')}: ${list(now)}`), h('div', {}, `${t('edit.yours')}: ${list(yours ?? {})}`),
    h('div', { class: 'acts' },
      now ? btn(t('edit.use_mine'), () => saveRows({ ...args, over: true }, said), '', { id: 'use-mine' }) : btn(t('edit.copy_mine'), () => copyText(list(yours ?? {}))),
      btn(t('edit.keep_now'), drop, 'quiet', { id: 'keep-now' })))
}

// ---------- the opinion ----------
/** Asks for an opinion on what is on the screen. Everything can be used meanwhile, and what the person has chosen stays. */
function afterDetail({ item }) {
  if (!item || closed() || item.closed || !byId('detail')?.getClientRects().length) return
  if (WORK.find && WORK.find.rev !== S.rev) findTx()
  const { kind } = item.issue
  if (kind === 'share' ? !item.candidates.length : kind !== 'sign' || !item.row.journal) return
  const mine = WORK
  const sig = JSON.stringify(kind === 'share' ? item.candidates.map((c) => [c.tx.id, c.tx.rev]) : item.row.journal)
  if (mine.ai.sig === sig) return
  const ai = mine.ai = { sig, busy: S.ai, answer: null }
  if (ai.busy) redrawDetail()
  askModel(mine.key).then(async (answer) => {
    Object.assign(ai, { busy: false, answer })
    await TYPED.composing
    if (WORK === mine && mine.ai === ai) redrawDetail()
  })
}
/** Never fails: without an answer the rules stand alone. */
const askModel = (key) => Promise.race([
  call('ai.issue', { key }).catch((e) => { console.warn(e); return { by: 'rules' } }),
  new Promise((r) => setTimeout(r, AI_WAIT, { by: 'rules' })),
])

// ---------- sending back, and a reason ----------
function askReason() {
  const text = h('textarea', { id: 'reason-text', rows: 4, maxlength: 1000, 'aria-required': true, value: D.item.issue.decision?.text ?? '' })
  const wrong = h('p', { class: 'wrong', role: 'alert' })
  const fail = (why) => { wrong.textContent = why; text.setAttribute('aria-invalid', !text.value.trim()); text.focus() }
  const keep = async () => {
    if (!text.value.trim()) return fail(t('error.need_reason'))
    await decideFrom(dialog, fail, { state: 'reason', text: text.value.trim(), person: '', said: 'said.reason' })
  }
  const was = text.value
  const dialog = openDialog({ id: 'reason', title: t('decide.reason_title'), dirty: () => text.value !== was, body: [field(t('decide.reason_text'), text, t('decide.reason_hint')), wrong],
    foot: [btn(t('edit.cancel'), () => dialog.close()), btn(t('decide.keep'), keep, 'go', { id: 'reason-save' })] })
  dialog.box.classList.add('small')
  text.focus()
}
async function decideFrom(dialog, fail, { state, text, person, said }) {
  HERE.leaving = { key: WORK.key, next: openAfter(WORK.key) }
  const ok = await inDialog(fail, async () => {
    const r = await call('decide', { keys: [WORK.key], state, text, person })
    clearWork()
    dialog.close(true)
    sayDone(t(said), r.undo)
  })
  if (!ok) HERE.leaving = null
}
/** The text for the person in charge. A fixed one is there at once, the model's takes its place unless somebody has typed. */
function sendBack(d) {
  const parts = d.shares.map((s) => t('fixed.ask_part', { project: s.project_name, amount: money(s.amount), used_for: s.used_for || t('unit.empty') })).join(', ')
  const fixed = t('fixed.ask', { code: d.code, net: money(d.net), shared: money(d.shared), diff: money(Math.abs(d.diff)), parts: parts || t('unit.none') })
  const owner = S.orgs.find((o) => o.id === S.org)?.owner ?? ''
  const touched = { text: false, person: false }
  const person = h('input', { id: 'send-person', value: d.issue.decision?.person || owner, maxlength: 60, autocomplete: 'off', oninput: () => { touched.person = true } })
  const text = h('textarea', { id: 'send-text', rows: 7, maxlength: 2000, value: d.issue.decision?.text || fixed, oninput: () => { touched.text = true } })
  const wrong = h('p', { class: 'wrong', role: 'alert' })
  const note = h('p', { class: 'hint thinking', role: 'status' })
  const fail = (why) => { wrong.textContent = why }
  let copied = false
  const send = btn(t('decide.copy_and_wait'), async () => {
    if (!text.value.trim()) { text.setAttribute('aria-invalid', true); return fail(t('error.nothing')) }
    // When copying fails the text can still be selected by hand, and the second press goes on without it.
    if (!copied && !await copyText(text.value, null)) {
      copied = 'by hand'
      fail(t('said.copy_failed'))
      text.select()
      send.replaceChildren(t('decide.wait'))
      return
    }
    await decideFrom(dialog, fail, { state: 'waiting', text: text.value.trim(), person: person.value.trim(), said: copied ? 'said.waiting' : 'said.copied_waiting' })
  }, 'go', { id: 'send-copy' })
  const dialog = openDialog({ id: 'send', title: t('decide.wait_title'), dirty: () => touched.text || touched.person,
    body: [field(t('decide.person'), person), field(t('decide.text'), text), note, wrong, h('p', { class: 'hint' }, t('decide.no_send'))],
    foot: [btn(t('edit.cancel'), () => dialog.close()), send] })
  dialog.box.classList.add('small')
  text.focus()
  if (d.issue.decision?.text) return
  if (S.ai) note.replaceChildren(spin(), t('ai.writing'))
  askModel(WORK.key).then((r) => {
    if (r.text && !touched.text) text.value = r.text
    if (r.person && !touched.person && !owner) person.value = r.person
    note.replaceChildren(...(r.by === 'model' && !touched.text ? [aiTag()] : S.ai && r.by !== 'model' ? [t('ai.rules')] : []))
  })
}

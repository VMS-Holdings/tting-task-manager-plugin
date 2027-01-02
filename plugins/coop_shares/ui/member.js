// One member: the figures, what to do next, and every record. Also the dialogs of a share change and of a fee.

/** A new record can take the place of one that is gone only while its member is still there. */
const ifStays = (id, reopen) => () => call('members.get', { id, at: '' }).then(() => reopen, () => null)

/**
 * Adds a change of shares, or edits `change`. `kind` is `join` (joins again), `add`, `reduce` or `leave`.
 * Money given back with it is saved in the same step, so one undo takes back both.
 */
async function openChange(member, kind, { shares = null, change = null, start = {} } = {}) {
  let one
  try { one = (await call('members.get', { id: member.id, at: '' })).member } catch (e) { sayError(e); return load() }
  const unit = S.setup.unit, name = one.name
  const back = !change && (kind === 'leave' || kind === 'reduce')
  const free = S.setup.kind === 'ordinary'
  const shown = (c) => ({ date: c.date, shares: kind === 'leave' ? '' : comma(c.shares) })
  const f = { date: today(), shares: shares ? comma(shares) : '', not_yet: kind === 'reduce', paid: '', paid_date: '', differs: false, closed: '', ...(change && shown(change)), ...start }
  // What goes back, until a person writes something else: the shares given up, no more than what came in.
  const given = () => (kind === 'leave' ? one.shares : readCount(f.shares) ?? 0) * unit
  const usual = () => Math.max(0, Math.min(given(), one.confirmed))
  let form = null, paidByHand = !!start.paid, dayByHand = !!start.paid_date, closedByHand = !!start.closed
  const closed = () => readMoney(f.differs ? f.closed : f.paid)
  const tooMuch = h('p', { class: 'aside', 'aria-live': 'polite' })
  const tellMuch = () => fill(tooMuch, back && !f.not_yet && closed() > Math.max(0, one.confirmed) && t('refunds.too_much', { money: money(one.confirmed) }))
  const follow = () => {
    if (!paidByHand) { f.paid = plain(usual()); if (form) form.was.paid = f.paid; if (byId('v-paid')) byId('v-paid').value = f.paid }
    if (!closedByHand) { f.closed = plain(usual()); if (form) form.was.closed = f.closed; if (byId('v-closed')) byId('v-closed').value = f.closed }
    tellMuch()
  }
  if (back) { f.paid_date ||= f.date; follow() }
  const dayLabel = () => t(kind === 'leave' ? 'change.leave_date' : 'change.date')
  form = recordDialog({
    focus: kind === 'leave' || change ? 'date' : 'shares',
    title: () => (change ? t('change.edit_title') : t(`change.${kind === 'join' ? 'rejoin' : kind}_title`, { name })), f, ver: change?.ver, again: tellMuch,
    fields: () => [['date', dayLabel()], kind !== 'leave' && ['shares', t('change.shares')], back && ['paid', t('change.paid')], back && ['paid_date', t('change.paid_date')], back && free && ['closed', t('refunds.closed')]].filter(Boolean),
    at: { 'error.date_future': 'date', 'error.date_bad': 'date', 'error.rejoin_early': 'date', 'error.join_late': 'date', 'error.short_shares': kind === 'reduce' ? 'shares' : 'date', 'error.reduce_all': 'shares', 'error.shares_bad': 'shares', 'error.shares_top': 'shares' },
    body: (x) => [
      change && h('p', { class: 'hint' }, `${name} · ${t(`change.${kind}`)}`),
      x.field('date', dayLabel(), x.day('date', { then: () => { if (!back || dayByHand) return; f.paid_date = form.was.paid_date = f.date; const box = byId('v-paid_date'); if (box) { box.value = f.date; box.parentElement.classList.toggle('blank', !f.date) } } }), { need: true }),
      kind === 'leave' ? !change && h('p', { class: 'hint' }, t('change.leave_hint', { shares: one.shares })) : sharesField(x, t('change.shares'), follow),
      back && h('div', { class: 'giveback' },
        x.tick('not_yet', t('change.not_yet'), follow),
        !f.not_yet && [
          h('div', { class: 'beside' },
            x.field('paid', t('change.paid'), x.money('paid', () => { paidByHand = true; tellMuch() }), { need: true }),
            x.field('paid_date', t('change.paid_date'), x.day('paid_date', { then: () => { dayByHand = f.paid_date !== f.date } }), { need: true })),
          free && x.tick('differs', t('refunds.differs'), follow),
          free && f.differs && x.field('closed', t('refunds.closed'), x.money('closed', () => { closedByHand = true; tellMuch() }), { need: true, hint: t('refunds.closed_hint') }),
          tooMuch,
        ]),
    ],
    check: (x) => ({
      date: x.dayWrong('date'),
      shares: kind !== 'leave' && x.countWrong('shares', kind === 'join' ? 0 : 1),
      ...(back && !f.not_yet && { paid: x.moneyWrong('paid'), paid_date: x.dayWrong('paid_date'), closed: f.differs && x.moneyWrong('closed') }),
    }),
    send: (ver) => saveOnce('changes.save', {
      ...(change && { id: change.id, ver }), member_id: one.id, kind, date: f.date, shares: kind === 'leave' ? 0 : readCount(f.shares),
      refund: back && !f.not_yet && readMoney(f.paid) > 0 ? { date: f.paid_date, paid: readMoney(f.paid), closed: closed() } : null,
    }),
    read: async () => {
      const now = (await call('members.get', { id: one.id, at: '' })).changes.find((c) => c.id === change.id)
      if (!now) throw new Error('error.gone')
      return { ver: now.ver, f: { ...f, ...shown(now) } }
    },
    add: ifStays(one.id, () => { closeDialog(true); openChange(one, kind, { start: { date: f.date, shares: f.shares } }) }),
    done: (r) => sayAfter(change ? t('common.saved') : t('change.done', { name, kind: t(`change.${kind}`) }), r),
  })
  return form
}

const feeKinds = () => [['fee', t('split.fee')], ['annual', t('split.annual')]]
/** A fee written by hand. One that came through the bank is a part of its deposit and is changed there. */
function openFee(member, fee = null, start = {}) {
  const shown = (x) => ({ date: x.date, kind: x.kind, amount: plain(x.amount), note: x.note ?? '' })
  const f = fee ? shown(fee) : { date: today(), kind: 'fee', amount: '', note: '', ...start }
  return recordDialog({
    title: () => t(fee ? 'member.fee_edit' : 'member.fee_add'), f, ver: fee?.ver,
    fields: () => [['date', t('member.date')], ['kind', t('split.kind'), (v) => t(`split.${v}`)], ['amount', t('member.amount')], ['note', t('split.note')]],
    at: { 'error.date_future': 'date', 'error.date_bad': 'date', 'error.amount_bad': 'amount', 'error.amount_top': 'amount' },
    body: (x) => [
      h('p', { class: 'hint' }, `${member.name} · ${t('member.fees_apart')}`),
      h('div', { class: 'beside' }, x.field('date', t('member.date'), x.day('date'), { need: true }), x.field('kind', t('split.kind'), select(f.kind, feeKinds(), (v) => x.set('kind', v), { id: 'v-kind' }))),
      x.field('amount', t('member.amount'), x.money('amount'), { need: true }),
      x.field('note', t('split.note'), x.text('note', { maxlength: 500 })),
    ],
    check: (x) => ({ date: x.dayWrong('date'), amount: x.moneyWrong('amount') || (readMoney(f.amount) < 1 && t('error.amount_bad')) }),
    send: (ver) => call('fees.save', { ...(fee && { id: fee.id, ver }), member_id: member.id, date: f.date, kind: f.kind, amount: readMoney(f.amount), note: f.note.trim() }),
    read: async () => {
      const now = (await call('members.get', { id: member.id, at: '' })).fees.find((x) => x.id === fee.id && x.deposit_id == null)
      if (!now) throw new Error('error.gone')
      return { ver: now.ver, f: shown(now) }
    },
    add: ifStays(member.id, () => { closeDialog(true); openFee(member, null, f) }),
    done: (r) => sayAfter(t('common.saved'), r),
  })
}

// ---------- the records, one tab each ----------
const heads = (...cells) => h('thead', {}, h('tr', {}, cells.map((c) => (Array.isArray(c) ? h('th', { class: c[1] }, c[0]) : h('th', {}, c)))))
function deleteChange(c) {
  const body = [`${c.date} ${t(`change.${c.kind}`)} ${signedCount(c.delta)}`, c.kind === 'leave' && t('change.delete_leave')].filter(Boolean).join('\n')
  return askDelete(t('change.delete_title'), body, 'changes.delete', { id: c.id }, (r) => [t('common.deleted'), r.refunds > 0 && t('change.refund_stays', { n: r.refunds })].filter(Boolean).join(' · '))
}
const TABS = {
  changes: ({ changes, first, member }) => h('table', { class: 'records' }, heads(t('member.date'), t('member.kind'), [t('member.delta'), 'n'], [t('member.amount'), 'n'], [t('member.remains'), 'n'], ''),
    h('tbody', {}, changes.map((c) => h('tr', { 'data-id': c.id }, h('td', { class: 'd' }, c.date), h('td', {}, t(`change.${c.kind}`)), h('td', { class: 'n' }, signedCount(c.delta)), h('td', { class: 'n' }, signed(c.delta * S.setup.unit, money)), h('td', { class: 'n' }, count(c.left)),
      h('td', {}, rowEnds(`c${c.id}`, `${c.date} ${t(`change.${c.kind}`)}`, () => openChange(member, c.kind, { change: c }), c.id !== first && (() => deleteChange(c)))))))),
  deposits: ({ deposits }) => deposits.length ? h('table', { class: 'records' }, heads(t('deposits.date'), t('deposits.payer'), [t('deposits.amount'), 'n'], t('deposits.linked'), ''),
    h('tbody', {}, deposits.map((d) => h('tr', { 'data-id': d.id }, h('td', { class: 'd' }, d.date), h('td', { class: 'who' }, h('b', {}, d.name || t('deposits.no_name')), d.memo && h('span', {}, d.memo)),
      h('td', { class: 'n' }, money(d.mine), d.mine !== d.amount && h('small', {}, t('member.mine', { total: money(d.amount) }))),
      h('td', {}, chip(t(d.by === 'person' ? 'deposits.person' : 'deposits.auto'))), h('td', {}, toDeposit(d.id, d.name, d.state)))))) : nothing('deposits'),
  refunds: ({ refunds, member }) => [h('div', { class: 'bar' }, btn(t('next.by_refund'), () => openRefund({ member }), 'small', { id: 'member-refund' })), refunds.length ? refundTable(refunds) : nothing('refunds')],
  fees: ({ fees, member }) => [
    h('div', { class: 'bar' }, btn(t('member.fee_add'), () => openFee(member), 'small', { id: 'add-fee' }), h('span', { class: 'hint' }, t('member.fees_apart'))),
    fees.length ? h('table', { class: 'records' }, heads(t('member.date'), t('split.kind'), [t('member.amount'), 'n'], ...(fees.some((x) => x.note) ? [t('split.note')] : []), ''),
      h('tbody', {}, fees.map((x) => h('tr', { 'data-id': x.id ?? `d${x.deposit_id}` }, h('td', { class: 'd' }, x.date), h('td', {}, h('span', { class: 'tags' }, t(`split.${x.kind}`), chip(t(x.deposit_id == null ? 'member.by_hand' : 'member.from_bank')))), h('td', { class: 'n' }, money(x.amount)), fees.some((y) => y.note) && h('td', { class: 'long' }, x.note),
        h('td', {}, x.deposit_id == null ? rowEnds(`f${x.id}`, `${x.date} ${t(`split.${x.kind}`)}`, () => openFee(member, x), () => askDelete(t('change.delete_title'), `${x.date} ${t(`split.${x.kind}`)} ${money(x.amount)}`, 'fees.delete', { ids: [x.id] })) : toDeposit(x.deposit_id, x.date, 'all')))))) : nothing('fees')],
  log: ({ log, member }) => log.length ? [h('div', { class: 'loglist' }, log.map((l) => logLine(l))), log.length >= 50 && h('div', { class: 'bar' }, btn(t('common.more'), () => go('log', { member_id: member.id }), 'small'))] : nothing('log'),
}
const nothing = (tab) => h('p', { class: 'nothing' }, t(`member.no_${tab}`))
const toDeposit = (id, name, state) => h('div', { class: 'ends' }, btn(t('next.by_fee'), () => go('deposits', { state, open: id }), 'small', { id: `dep-${id}`, 'aria-label': `${t('next.by_fee')}: ${name}` }))

SCREENS.member = {
  async load({ id }) {
    const one = await call('members.get', { id, at: U.at })
    // What can be recorded depends on today, not on the day looked at.
    return { ...one, now: isToday() ? one.member : (await call('members.get', { id, at: '' })).member }
  },
  draw(one, args) {
    const m = one.member, tab = TABS[args.tab] ? args.tab : 'changes'
    const figure = (key, [value, unit], cls = '', extra = null) => h('div', { class: 'card big' }, h('div', { class: 'hint' }, h('span', {}, t(`member.${key}`)), extra), h('b', { class: cls }, value), unit && h('span', {}, unit))
    const n = { changes: 0, deposits: one.deposits.length, refunds: one.refunds.length, fees: one.fees.length, log: 0 }
    const about = [tellApart(m), t('member.joined', { date: m.joined }), m.left && t('member.left', { date: m.left }), m.note].filter(Boolean).join(' · ')
    return [
      h('button', { type: 'button', class: 'link backto', id: 'back', onclick: () => go('members') }, svg('back', 16), t('member.back')),
      titleLine(m.name, about, [
        one.now.status === 'out' ? btn(t('member.rejoin'), () => openChange(m, 'join'), 'go', { id: 'rejoin' })
          : [btn(t('member.add'), () => openChange(m, 'add'), 'go', { id: 'add' }), btn(t('member.reduce'), () => openChange(m, 'reduce'), '', { id: 'reduce' }), btn(t('member.leave'), () => openChange(m, 'leave'), 'bad', { id: 'leave' })],
        btn(t('common.edit'), () => openMember(one.now), '', { id: 'edit-member' }),
      ]),
      onDay(m.shares, m.book),
      h('div', { class: 'three four' },
        figure('shares', [count(m.shares), t('common.shares', { n: m.shares })]),
        figure('book', moneyParts(m.book)),
        figure('confirmed', moneyParts(m.confirmed)),
        figure('gap', moneyParts(m.gap).map((x, i) => (i || m.gap <= 0 ? x : `+${x}`)), m.gap ? gapClass(m.gap) : '', stateChip(m.state))),
      (one.pct != null || one.stake !== 0) && h('p', { class: 'hint under' }, [one.pct != null && t('member.over_30', { pct: one.pct }), one.stake !== 0 && t('member.stake', { money: signed(one.stake, money) })].filter(Boolean).join(' · ')),
      m.next && h('div', { class: 'banner next' }, h('span', {}, nextText(m.next)), leadsOn(m.next) && btn(nextDo(m.next), () => followNext(m), 'small', { id: 'next' })),
      h('div', { class: 'bar' }, seg(tab, Object.keys(TABS).map((k) => [k, n[k] ? `${t(`member.${k}`)} ${comma(n[k])}` : t(`member.${k}`)]), (v) => { args.tab = v; redraw() }, { label: t('member.tabs'), id: 'tabs' })),
      h('div', { class: 'scroll list', 'data-tab': tab }, TABS[tab](one)),
    ]
  },
}

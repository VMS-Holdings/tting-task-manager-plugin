// Money given back to members.

const refundColumns = (rows) => ({ closed: rows.some((r) => r.closed !== r.paid), note: rows.some((r) => r.note) })
/** The rows, with the member when `people` is on. What was closed shows only when it differs from what was paid. */
function refundTable(rows, { people = false, sum = null } = {}) {
  const has = refundColumns(rows)
  return h('table', { class: 'records refunds' },
    h('thead', {}, h('tr', {}, h('th', {}, t('refunds.date')), people && h('th', { class: 'stick' }, t('refunds.member')), h('th', { class: 'n' }, t('refunds.paid')), has.closed && h('th', { class: 'n' }, t('refunds.closed')), has.note && h('th', {}, t('refunds.note')), h('th'))),
    h('tbody', {}, rows.map((r) => h('tr', { 'data-id': r.id },
      h('td', { class: 'd' }, r.date),
      people && h('td', { class: 'stick' }, h('div', { class: 'who' }, h('button', { type: 'button', class: 'name', id: `who-${r.id}`, onclick: () => go('member', { id: r.member.id, tab: 'refunds' }) }, r.member.name), h('span', {}, tellApart(r.member)))),
      h('td', { class: 'n' }, h('b', {}, money(r.paid))), has.closed && h('td', { class: 'n' }, money(r.closed)), has.note && h('td', { class: 'long' }, r.note),
      h('td', {}, rowEnds(`r${r.id}`, `${r.member.name} ${r.date}`, () => openRefund({ refund: r }), () => askDelete(t('refunds.delete_title', { n: 1 }), `${r.date} ${r.member.name} ${money(r.paid)}\n${t('refunds.delete_body')}`, 'refunds.delete', { ids: [r.id] })))))),
    sum && h('tfoot', {}, h('tr', {}, h('td', {}, t('common.total')), h('td', { class: 'stick' }), h('td', { class: 'n' }, money(sum.paid)), has.closed && h('td', { class: 'n' }, money(sum.closed)), has.note && h('td'), h('td'))))
}

/** Writes down money given back, or edits `refund`. Picking the member fills in what is still to be given back. */
function openRefund({ member = null, refund = null, start = {} } = {}) {
  const free = S.setup.kind === 'ordinary'
  const shown = (r) => ({ member: r.member, date: r.date, paid: plain(r.paid), closed: plain(r.closed), differs: r.closed !== r.paid, note: r.note ?? '' })
  const f = refund ? shown(refund) : { member, date: today(), paid: '', closed: '', differs: false, note: '', ...start }
  let byHand = !!f.paid, known = null, turn = 0
  const about = h('div', { class: 'aside', 'aria-live': 'polite' })
  const closed = () => readMoney(f.differs ? f.closed : f.paid)
  function tell() {
    fill(about, known && known.pending > 0 && h('p', { class: 'hint' }, t('refunds.pending', { money: money(known.pending) })),
      known && closed() > Math.max(0, known.confirmed) && h('p', {}, t('refunds.too_much', { money: money(known.confirmed) })))
  }
  async function look() {
    const mine = ++turn
    known = null
    if (f.member && f.date >= '1900' && f.date <= today()) {
      const r = await call('refunds.suggest', { member_id: f.member.id, date: f.date }).catch(() => null)
      if (mine !== turn) return
      known = r
      // The day's figures already hold this very refund.
      if (r && refund && f.member.id === refund.member.id && refund.date <= f.date) known = { pending: 0, confirmed: r.confirmed + refund.closed }
      if (r && !byHand) { f.paid = form.was.paid = r.pending > 0 ? plain(r.pending) : ''; const box = byId('v-paid'); if (box) box.value = f.paid }
    }
    tell()
  }
  const form = recordDialog({
    title: () => t(refund ? 'refunds.edit' : 'refunds.new'), f, ver: refund?.ver, focus: f.member ? 'paid' : null, again: tell,
    fields: () => [['member', t('refunds.member'), (m) => m && `${m.name} · ${tellApart(m)}`], ['date', t('refunds.date')], ['paid', t('refunds.paid')], free && ['closed', t('refunds.closed')], ['note', t('refunds.note')]].filter(Boolean),
    at: { 'error.member_missing': 'member', 'error.date_future': 'date', 'error.date_bad': 'date', 'error.amount_bad': 'paid', 'error.amount_top': 'paid' },
    body: (x) => [
      x.field('member', t('refunds.member'), memberBox(f.member, (m) => { x.set('member', m); look() }, { id: 'v-member', label: t('refunds.member') }), { need: true }),
      h('div', { class: 'beside' },
        x.field('date', t('refunds.date'), x.day('date', { then: look }), { need: true }),
        x.field('paid', t('refunds.paid'), x.money('paid', () => { byHand = !!f.paid; tell() }), { need: true })),
      about,
      (free || f.differs) && x.tick('differs', t('refunds.differs'), () => { f.closed ||= f.paid; tell() }),
      f.differs && x.field('closed', t('refunds.closed'), x.money('closed', tell), { need: true, hint: t('refunds.closed_hint') }),
      x.field('note', t('refunds.note'), x.text('note', { maxlength: 500 })),
    ],
    check: (x) => ({ member: !f.member && t('bad.member'), date: x.dayWrong('date'), paid: x.moneyWrong('paid') || (readMoney(f.paid) < 1 && t('error.amount_bad')), closed: f.differs && x.moneyWrong('closed') }),
    send: (ver) => saveOnce('refunds.save', { ...(refund && { id: refund.id, ver }), member_id: f.member.id, date: f.date, paid: readMoney(f.paid), closed: closed(), note: f.note.trim() }),
    read: async () => {
      const now = (await call('refunds.list', { q: '' })).rows.find((r) => r.id === refund.id)
      if (!now) throw new Error('error.gone')
      const next = shown(now)
      // The same person is the same value, also when read again.
      if (f.member && next.member.id === f.member.id) next.member = f.member
      return { ver: now.ver, f: next }
    },
    add: () => ifStays(f.member?.id ?? refund.member.id, () => { closeDialog(true); openRefund({ start: { ...f } }) })(),
    done: (r) => sayAfter(t('common.saved'), r),
  })
  look()
  return form
}

const REFUNDS = { q: '' }
SCREENS.refunds = {
  load: () => call('refunds.list', { q: REFUNDS.q }),
  draw({ rows, paid, closed }) {
    const none = !S.counts.refunds
    return [
      titleLine(t('refunds.title'), t('refunds.lead'), [
        btn(t('refunds.add'), () => go('bring', { what: 'refunds' }), 'go', { id: 'import-refunds' }),
        btn(t('refunds.new'), () => openRefund(), '', { id: 'add-refund' }),
      ]),
      none ? empty(artBack(), t('refunds.empty'), t('refunds.empty_hint')) : [
        h('div', { class: 'bar' }, viewSearch(REFUNDS, t('common.find_member'))),
        rows.length ? h('div', { class: 'scroll list' }, refundTable(rows, { people: true, sum: { paid, closed } })) : h('p', { class: 'nothing' }, t('common.none')),
      ],
    ]
  },
}
/** A line of the bank book on its way back to a member. */
const artBack = () => picture('<svg width="120" height="72" viewBox="0 0 120 72" fill="none"><rect x="6" y="10" width="42" height="52" rx="6" fill="var(--menu)" stroke="var(--line)"/><rect x="14" y="22" width="26" height="4" rx="2" fill="var(--grey-bar)"/><rect x="14" y="34" width="26" height="4" rx="2" fill="var(--green)"/><rect x="14" y="46" width="26" height="4" rx="2" fill="var(--grey-bar)"/><circle cx="95" cy="29" r="8" fill="var(--green-soft)" stroke="var(--green)" stroke-width="2"/><path d="M80 57c0-9 6.500-14 15-14s15 5 15 14" fill="var(--green-soft)" stroke="var(--green)" stroke-width="2" stroke-linecap="round"/><path d="M48 36h24" stroke="var(--green)" stroke-width="2" stroke-dasharray="4 3"/><path d="m68 31 5 5-5 5" stroke="var(--green)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>')

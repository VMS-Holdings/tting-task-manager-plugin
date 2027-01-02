// Checking the claims: the ones that may have been missed, and every claim by where it stands.
const optBtn = (o, onpick, key) => btn(t(o.label), () => onpick(o), 'small', { 'data-key': key })

/** Does what an option of a question says: saves the answer, or opens the panel to write in. */
const pickOption = once(async (o, find) => {
  if (o.open) return openRecord(o.open.kind, { id: o.open.id, preset: o.open.preset, find })
  const { method, args } = o.call
  const r = await call(method, { ...(method === 'me.save' && { v: S.me.v }), ...args, ...(find && { find }) })
  await load()
  if (r?.conflict) return say(t('panel.changed'), { error: true })
  if (r?.gone) return say(t('error.gone'), { error: true })
  if (r?.wrong) return say(t(Object.values(r.wrong)[0]), { error: true, ms: 6000 })
  saySaved(t('panel.saved'), r?.undo)
})
const askLine = (a, key, find) => h('div', { class: 'ask-line', 'data-id': `${key}-${a.key}` }, h('p', {}, t(a.key, fill(a.vars))), h('div', { class: 'acts' }, a.options.map((o, i) => optBtn(o, (x) => pickOption(x, find), `${key}-${a.key}-${i}`))))

// ---------- the ones that may have been missed ----------
let findCount = 0
async function runFind() {
  if (U.finding) return
  const mine = U.finding = `f${Date.now()}-${++findCount}`
  drawFindBar()
  try {
    await saveNote()
    if (U.finding !== mine) return
    if (!S.can_find) return
    await call('finds.run', { turn: mine })
    if (U.finding !== mine) return
    U.unfolded.clear()
    await load()
  } catch (e) {
    if (U.finding === mine) sayError(e)
  } finally {
    if (U.finding === mine) { U.finding = null; if (framed === 'check') still(drawFindBar) }
  }
}
function stopFind() {
  const turn = U.finding
  U.finding = null
  call('finds.stop', { turn }).catch(console.error)
  drawFindBar()
  byId('find').focus()
}
function drawFindBar() {
  if (!byId('find-bar')) return
  const can = S.can_find || !!noteBox.value.trim(), f = S.finds
  put('find-bar', h('p', { class: 'hint' }, t(can ? 'find.sent_to_ai' : 'find.need_note')), h('div', { class: 'acts' },
    f?.stale && !U.finding && h('span', { class: 'warn' }, t('find.changed')),
    U.finding && btn(t('common.cancel'), stopFind, '', { id: 'stop-find' }),
    btn(U.finding ? [spin(), t('find.running')] : t(f ? 'find.again' : 'find.run'), runFind, f && !f.stale ? '' : 'accent', { id: 'find', disabled: !can || !!U.finding })))
}
function drawFinds() {
  const f = S.finds, left = f?.cards.filter((c) => !c.done).length
  put('find-cards',
    f?.by === 'rules' && h('div', { class: 'note' }, h('span', {}, t('find.by_rules')), btn(t('find.retry'), runFind, 'small', { id: 'find-retry' })),
    f && (f.cards.length ? [left > 0 && h('h3', {}, t('find.title', { n: left })), f.cards.map(findCard)] : h('p', { class: 'empty' }, t('find.none'))),
    S.dismissed.length > 0 && h('div', { class: 'dismissed' }, unfold('dismissed', U.dismissed, t('find.dismissed', { n: S.dismissed.length }), () => { U.dismissed = !U.dismissed; still(drawFinds) }),
      U.dismissed && h('ul', {}, S.dismissed.map((d, n) => h('li', { 'data-id': `${d.claim}-${d.text}` }, h('b', {}, t(`claim.${d.claim}.name`)), h('span', { class: 'sub' }, veil(d.text)), link(t('find.restore'), once(async () => { await call('finds.restore', { n }); await load() }), { 'data-key': `restore-${d.claim}-${d.text}` }))))))
}
function findCard(c) {
  const asking = U.unfolded.has(c.key) && !c.done
  /** One question of yes or no is what the card itself asks. */
  const plain = c.asks.length === 1 && c.asks[0].options[0]?.label === 'common.yes'
  const yes = () => {
    if (c.open) return openRecord(c.open.kind, { preset: c.open.preset, find: c.key })
    if (plain) return pickOption(c.asks[0].options[0], c.key)
    U.unfolded.add(c.key)
    still(drawFinds)
    document.querySelector(`.find-card[data-key="${CSS.escape(c.key)}"] .ask-line button`)?.focus()
  }
  const no = once(async () => { await call('finds.dismiss', { key: c.key }); await load() })
  const worth = c.gain > 0 ? t('find.gain', { amount: shown(c.gain) }) : c.need_amount ? t('find.need_amount') : c.gain === 0 ? t('find.no_gain') : null
  return h('article', { class: 'find-card' + (c.done ? ' done' : ''), 'data-claim': c.claim, 'data-key': c.key, 'data-id': c.key },
    h('div', { class: 'what' }, h('h4', {}, t(`claim.${c.claim}.name`), c.person && h('span', { class: 'tag' }, c.person)), h('p', {}, c.why),
      c.evidence.map((e) => h('blockquote', {}, h('span', { class: 'sub' }, t(e.kind === 'spend' ? 'find.from_spend' : 'find.from')), veil(e.text))),
      c.docs.length > 0 && h('p', { class: 'sub' }, `${t('find.docs')}: ${c.docs.map((d) => t('doc.' + d)).join(', ')}`)),
    h('div', { class: 'side' }, worth && h('p', { class: 'gain' }, worth),
      c.done ? h('p', { class: 'ok' }, svg('check', 15), t('find.done')) : [h('p', {}, c.ask), !asking && h('div', { class: 'acts' }, btn(t('find.yes'), yes, 'small accent yes', { 'data-key': 'yes-' + c.key }), btn(t('find.no'), no, 'small no', { 'data-key': 'no-' + c.key }))]),
    asking && h('div', { class: 'asks' }, c.asks.map((a) => askLine(a, c.key, c.asks.length === 1 ? c.key : null)), btn(t('find.no'), no, 'small quiet no', { 'data-key': 'no-' + c.key })))
}

// ---------- every claim ----------
const STATES = ['ask', 'more', 'on', 'no']
function drawClaims() {
  drawNote()
  drawFindBar()
  drawFinds()
  const by = (s) => S.claims.filter((c) => c.status === s), none = by('none')
  put('claims',
    S.tax_zero && h('p', { class: 'note' }, t('claims.tax_zero')),
    S.phase !== 'year' && h('p', { class: 'note' }, t('date.over')),
    STATES.map((s) => by(s).length > 0 && h('section', { class: 'claims ' + s }, h('h2', {}, t('claims.' + s)), by(s).map(claimLine), s === 'on' && h('p', { class: 'hint' }, t('claims.not_sum')))),
    none.length > 0 && h('section', { class: 'claims none' }, h('h2', {}, unfold('more-claims', U.none, t('claims.none'), () => { U.none = !U.none; still(drawClaims) })), U.none && by('none').map(claimLine)))
}
function claimLine(c) {
  const key = c.person == null ? c.key : `${c.key}-${c.ids[0]}`
  const money = (label, amount) => amount != null && h('span', {}, t('claims.' + label, { amount: shown(amount) }))
  const facts = {
    ask: () => [money('amount', c.amount), c.gain > 0 && h('b', {}, t('claims.gain', { amount: shown(c.gain) }))],
    more: () => [c.key === 'card' ? [h('b', {}, t('claims.card_more', { amount: shown(c.gain) })), h('span', {}, t('claims.card_dont'))]
      : [c.need != null && h('b', {}, t('claims.need', { need: shown(c.need), amount: shown(c.gain) })), money('room', c.room)], money('amount', c.amount), money('saves', c.saves)],
    on: () => [c.saves != null && h('b', {}, t('claims.saves', { amount: shown(c.saves) })), money('amount', c.amount), money('counted', c.counted), c.full && h('span', {}, t('claims.full'))],
    no: () => [money('amount', c.amount)],
    none: () => [],
  }[c.status]()
  const see = c.ids.length ? () => seeRecord(c.ids) : c.status === 'on' ? () => openRecord('me') : null
  return h('div', { class: 'claim', 'data-id': key },
    h('div', { class: 'what' }, h('h3', {}, t(`claim.${c.key}.name`), c.person && h('span', { class: 'tag' }, c.person)), h('p', { class: 'sub' }, t(`claim.${c.key}.mean`))),
    h('div', { class: 'facts' }, facts, c.notes.map((x) => h('span', { class: c.status === 'no' ? 'reason' : null }, noteText(x)))),
    h('div', { class: 'acts' }, c.try && btn(t('claims.try'), () => goSim(c.try), 'small', { 'data-key': 'try-' + key }), c.status !== 'none' && see && btn(t('claims.see'), see, 'small quiet', { 'data-key': 'see-' + key })),
    c.asks.length > 0 && h('div', { class: 'asks' }, c.asks.map((a) => askLine(a, key))))
}
function seeRecord(ids) {
  U.fresh = new Set(ids)
  goTab('mine')
  const el = document.querySelector(`#body [data-id="${ids[0]}"]`)
  el?.scrollIntoView({ block: 'center', behavior: smooth() })
  el?.focus({ preventScroll: true })
}

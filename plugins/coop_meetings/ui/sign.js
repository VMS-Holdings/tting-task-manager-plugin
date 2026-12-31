// The last step: what is left, the two things a person in charge confirms, who signs, and making the minutes final.
const SIGN = { by: '' }
STEPS.sign = {
  load: (meeting) => call('sign.get', { meeting }),
  draw(d) {
    const x = d.tally
    const need = { voters: x.voters, present: x.sure, need: x.need ?? 0 }
    const todo = d.todo.filter((y) => !y.code.startsWith('confirm_') || d.todo.length <= 2)
    const failing = d.todo.some((y) => y.code === 'unmet')
    const ok = (kind) => d.todo.every((y) => (kind === 'sign' ? !['review', 'base', 'roster', 'attend', 'chair', 'signers'].includes(y.code) || (failing && y.code === 'signers') : !['review', 'base', 'roster', 'attend'].includes(y.code)))
    const confirm = async (kind) => {
      if (!SIGN.by.trim()) return byId(`by-${kind}`)?.focus()
      await change(() => call('confirm', { meeting: U.id, kind, by: SIGN.by.trim() }), { said: t('said.saved') })
    }
    const box = (kind, ...inside) => {
      const c = d[kind]
      return h('section', { class: 'card confirm', 'data-id': `confirm-${kind}` }, h('header', {}, h('h2', {}, t(`sign.${kind}`)), c.ok && chip(t(`sign.${kind}_done`), 'ok'), c.stale && chip(t('sign.stale'), 'stop')), h('p', { class: 'dim small' }, t(`sign.${kind}_ask`)), inside,
        c.ok ? h('p', { class: 'small' }, t('sign.at', { name: c.by, date: fmtAt(c.at) })) : !d.final && h('form', { class: 'by', onsubmit: (e) => { e.preventDefault(); confirm(kind) } }, field(t('sign.by'), input(SIGN.by, { id: `by-${kind}`, maxlength: 100, disabled: !ok(kind), oninput: (e) => { SIGN.by = e.target.value } })), h('button', { type: 'submit', class: 'btn', id: `confirm-${kind}`, disabled: !ok(kind) }, t('sign.confirm'))),
        !c.ok && !d.final && !ok(kind) && h('p', { class: 'dim small' }, t('sign.wait')))
    }
    const finalize = (failed) => change(() => call('finalize', { meeting: U.id, failed }), { said: t('said.saved') })
    return [!d.final && h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('sign.todo'))), todo.length ? h('ul', { class: 'todo' }, todo.map((y) => h('li', {}, h('button', { type: 'button', 'data-id': `todo-${y.code}`, onclick: () => (y.step === 'sign' ? byId(y.code.startsWith('confirm_') ? `by-${y.code.slice(8)}` : 'pick-signer')?.focus() : openStep(y.step)) }, t(`todo.${y.code}`, { n: y.n }), svg('right'))))) : h('p', {}, t('sign.ready'))),
      h('div', { class: 'two wide-left spaced' },
        box('quorum', x.ready ? h('p', {}, h('b', { class: 'num' }, t('sign.people', need)), ' ', tallyChip(x)) : h('p', {}, t(`tally.why_${x.why}`)),
          d.items.length > 0 && table([t('item.name'), t('item.rule'), [t('sign.need'), 'r'], t('item.result')], d.items.map((i) => h('tr', {}, h('td', {}, `${i.no}. ${i.title}`), h('td', { class: 'small' }, ['report', 'discuss', 'other'].includes(i.result) ? '–' : ruleOf(i.rule)), h('td', { class: 'num r' }, i.need ?? '–'), h('td', {}, resultChip(i.result)))))),
        box('sign', h('p', {}, `${t('sign.chair')}: `, h('b', {}, d.chair || t('card.none'))), h('p', {}, `${t('sign.signers')}: `, h('b', { class: 'num' }, t('sign.of', { n: d.signers.filter((s) => s.role === 'chair' || s.here).length, of: d.need })), ' ', h('span', { class: 'dim' }, isBoard() ? t(M.meeting.rules.board_sign === 'all' ? 'home.sign_board' : 'home.sign_picked') : t('home.sign_general', { n: M.meeting.rules.sign_members }))))),
      signersCard(d),
      !d.final && h('div', { class: 'foot last' }, h('p', { class: 'dim small' }, t(d.can_final || d.can_fail ? 'sign.limit' : 'sign.why_not')), failing ? btn(t('sign.finalize_failed'), () => finalize(true), 'main', { id: 'finalize', disabled: !d.can_fail }) : btn(t('sign.finalize'), () => finalize(false), 'main', { id: 'finalize', disabled: !d.can_final }))]
  },
}
function signersCard(d) {
  const signedN = d.signers.filter((s) => s.signed).length
  const kept = d.signers.filter((s) => s.role !== 'chair').map((s) => s.member)
  const auto = isBoard() && M.meeting.rules.board_sign === 'all'
  const pick = (members) => change(() => call('sign.pick', { meeting: U.id, members }), { said: t('said.saved') })
  const left = d.pool.filter((p) => !kept.includes(p.id))
  return h('section', { class: 'card', id: 'signers' }, h('header', {}, h('h2', {}, t('sign.signers')), d.final && [h('span', { class: 'num' }, t('sign.of', { n: signedN, of: d.signers.length })), h('div', { class: 'track' }, h('i', { style: `width:${d.signers.length ? (signedN / d.signers.length) * 100 : 0}%` }))]),
    d.signers.length > 0 && h('ul', { class: 'recs' }, d.signers.map((s) => h('li', { 'data-id': `signer-${s.id ?? s.member ?? s.role}` }, h('div', { class: 'who' }, h('b', {}, s.name), h('span', { class: 'dim small' }, t(`sign.${s.role}`))), !s.here && chip(t('sign.gone'), 'stop'),
      d.final ? [s.signed && input(s.signed_on, { type: 'date', class: 'fit', 'aria-label': `${t('sign.signed_on')}: ${s.name}`, onchange: (e) => { if (e.target.value) change(() => call('sign.mark', { meeting: U.id, id: s.id, on: true, date: e.target.value }), { said: t('said.saved') }) } }), tick(t('sign.signed'), s.signed, (on) => change(() => call('sign.mark', { meeting: U.id, id: s.id, on, date: S.today })), { id: `signed-${s.id}`, 'aria-label': `${t('sign.signed')}: ${s.name}` })]
        : s.role !== 'chair' && !auto && icoBtn('x', `${t('act.remove')}: ${s.name}`, () => pick(kept.filter((m) => m !== s.member)))))),
    !d.final && (auto ? h('p', { class: 'dim small' }, t('sign.auto')) : [d.short > 0 && note('wait', t('sign.short', { n: d.short })), d.pool.length > 0 && picker(t('sign.pick'), left, (p) => pick([...kept, p.id]), { id: 'pick-signer' })]),
    d.final && h('p', { class: 'dim small' }, t('sign.limit')))
}

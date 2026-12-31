// The first step: when, where and who leads it, and the rules this meeting goes by.
const INFO = { id: null, mine: null, was: null, v: null, rules: false }
const infoDirty = () => !!INFO.mine && JSON.stringify(INFO.mine) !== INFO.was
STEPS.info = {
  dirty: infoDirty,
  left() { INFO.mine = null },
  draw() {
    const m = M.meeting
    // What the person has begun stays when something else has changed; a clash is told when it is saved.
    if (INFO.id !== m.id || !infoDirty()) {
      const mine = JSON.parse(JSON.stringify({ ...Object.fromEntries(MEET_KEYS.map((k) => [k, m[k]])), rules: m.rules }))
      Object.assign(INFO, { id: m.id, mine, was: JSON.stringify(mine), v: m.v })
    }
    const { code, days } = M.notice
    const foot = () => [btn(t('act.cancel'), () => { INFO.mine = null; redraw() }, '', { disabled: !infoDirty() }), btn(t('act.save'), saveInfo, 'main', { id: 'info-save', disabled: !infoDirty() })]
    const touched = () => byId('info-foot')?.replaceChildren(...foot())
    return [h('section', { class: 'card' },
      note(code === 'ok' || code === 'none' ? 'calm' : 'wait', t(`meet.notice_${code}`, { n: days ?? 0 })),
      h('form', { class: 'spaced', onsubmit: (e) => { e.preventDefault(); saveInfo() } }, meetFields(INFO.mine, touched, locked()), h('button', { type: 'submit', hidden: true })),
      h('div', { class: 'fold' }, h('button', { type: 'button', class: 'folder', id: 'info-rules', 'aria-expanded': INFO.rules, onclick: () => { INFO.rules = !INFO.rules; redraw() } }, svg(INFO.rules ? 'down' : 'right'), t('meet.rules')),
        INFO.rules && h('div', {}, h('p', { class: 'dim small' }, t('meet.rules_hint')), rulesForm(INFO.mine.rules, { board: isBoard(), onchange: touched, disabled: locked() }))),
      !locked() && h('div', { class: 'foot', id: 'info-foot' }, foot()))]
  },
}
async function saveInfo() {
  if (!infoDirty()) return
  const { rules, ...rest } = INFO.mine
  const mine = { ...rest, rules }
  await change(async () => {
    const out = await saveOver({ was: { v: INFO.v }, mine, labels: { ...meetLabels(), rules: [t('meet.rules'), () => t('meet.rules')] }, send: (v, fresh) => call('meeting.save', { ...mine, id: fresh ? undefined : INFO.id, v }) })
    if (out?.id && out.id !== INFO.id) follow(`m/${out.id}/info`)
    INFO.mine = null
    return out ?? { conflict: true }
  }, { said: t('said.saved') })
}

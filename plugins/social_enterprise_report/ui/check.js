// What is still to be looked at: what is missing, what falls short of the rule, and what only a person can answer.
const LEVELS = ['fix', 'blank', 'look']
const PARTS = [...Object.keys(NUMBER), 'documents', 'texts', 'plan']
/** The reasons a person typed. The server keeps them and does not send them back, so they show until the report is closed. */
const MEMO = {}

/** The texts of a check. Its values come as keys, days and plain numbers. */
function checkText(k, more = '') {
  const vars = Object.fromEntries(Object.entries(k.vars).map(([name, v]) => [name,
    name === 'field' ? label(v) : name === 'kind' ? t(`code.${v}`) : ['date', 'due', 'told'].includes(name) ? dateText(v) : v ?? '']))
  return t(`checks.${k.id}${more}`, vars)
}
/** 예 and 아니오 as two buttons. `answer` is kept as yes or no; pressing the one that is on takes it back. */
function yesNo(key, name, { onanswer } = {}) {
  const now = val(key)
  return [h('span', { class: 'yesno', role: 'group', 'aria-label': name, 'data-key': key }, ['yes', 'no'].map((v) =>
    btn(code('yes_no', v), () => { const next = now === v ? null : v; onanswer ? onanswer(next) : saveField(key, next, null) }, '', { 'aria-pressed': String(now === v), 'data-answer': v }))), clashOf(key, 'code:yes_no')]
}

TABS.check = () => {
  const open = R.checks.filter((k) => !k.passed)
  const passed = R.checks.filter((k) => k.passed)
  const list = open.filter((k) => !U.level || k.level === U.level)
  const count = (level) => open.filter((k) => k.level === level).length
  const paper = btn(t('look.paper'), () => goTo('preview'), 'go', { id: 'check-paper' })
  return h('div', { class: 'looks', id: 'checks' },
    h('h2', { class: 'sr' }, t('look.title')),
    open.length > 0 && h('div', { class: 'three', role: 'group', 'aria-label': t('look.filter') }, LEVELS.map((level) =>
      h('button', { type: 'button', class: level, 'data-level': level, 'aria-pressed': String(U.level === level), onclick: () => { U.level = U.level === level ? '' : level; draw() } }, h('strong', { class: 'num' }, comma(count(level))), h('span', {}, t(`state.${level}`))))),
    !open.length ? h('div', { class: 'first' }, h('span', { class: 'state full' }, icon('check', 40, 2.2)), h('h2', {}, t('look.clear')), paper)
      : !list.length && h('div', { class: 'none' }, h('span', {}, t('look.clear_level')), linkBtn(t('look.all'), () => { U.level = ''; draw() })),
    PARTS.map((part) => {
      const rows = list.filter((k) => k.section === part)
      return rows.length > 0 && h('section', { class: 'group' }, h('h3', {}, NUMBER[part] && h('span', { class: 'no num' }, String(NUMBER[part])), t(`sections.${part}`)), rows.map(checkRow))
    }),
    passed.length > 0 && h('section', { class: 'group passed' }, linkBtn(t('look.passed_show', { n: passed.length }), () => { U.passed = !U.passed; draw() }, { 'aria-expanded': String(U.passed), id: 'show-passed' }), U.passed && passed.map(passedRow)),
    h('p', { class: 'hint end' }, t('look.end')))
}
function checkRow(k) {
  const name = checkText(k)
  return h('div', { class: 'check', 'data-key': k.key }, h('span', { class: `state ${k.level}`, title: t(`state.${k.level}`) }, icon(MARKS[k.level], 16, 2.6), h('span', { class: 'sr' }, t(`state.${k.level}`))),
    h('div', {}, h('div', { class: 't' }, name), h('div', { class: 'why num' }, checkText(k, '_why'))),
    h('div', { class: 'row wrap acts' },
      k.evidence && linkBtn(t('look.evidence'), () => openEvidence(k.evidence), { class: 'why-btn', 'aria-label': t('look.evidence_of', { name }) }),
      k.ask ? yesNo(k.ask, name)
        : k.level === 'look' && btn(t('look.pass'), () => pass(k, true), 'quiet', { class: 'btn quiet pass', 'aria-label': t('look.pass_of', { name }) }),
      btn(t('look.go'), () => fixIt(k), '', { class: 'btn go-fix', 'aria-label': t('look.go_of', { name }) })))
}
function passedRow(k) {
  const name = checkText(k)
  return h('div', { class: 'check', 'data-key': k.key }, h('span', { class: 'state full' }, icon('check', 16, 2.6)),
    h('div', {}, h('div', { class: 't' }, name), h('div', { class: 'why num' }, checkText(k, '_why')),
      h('input', { type: 'text', class: 'memo', maxlength: 300, placeholder: t('look.memo'), 'aria-label': t('look.memo_of', { name }), value: k.memo ?? MEMO[`${U.id}:${k.key}`] ?? '', onchange: (e) => pass(k, true, e.target.value.trim()) })),
    h('div', { class: 'row wrap acts' }, btn(t('look.unpass'), () => pass(k, false), 'quiet', { class: 'btn quiet unpass', 'aria-label': t('look.unpass_of', { name }) })))
}
/** `memo`: why it is fine. Without one it is passed at once, and can be taken back. */
const pass = (k, on, memo = null) => change(async (id) => {
  const at = `${id}:${k.key}`
  await call('check.pass', { id, key: k.key, memo: memo ?? '', on })
  if (on) MEMO[at] = memo ?? ''
  else delete MEMO[at]
  if (memo !== null) return say(t('look.memo_saved'))
  if (on) say(t('look.passed'), { act: [t('look.unpass'), () => pass(k, false)] })
}).catch(() => {})

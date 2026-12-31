// The top of the screen: the refund or what is still to pay, the sums it comes from, and how it was worked out.
const term = (label, key) => [label, q(t(`step.${key}.mean`), label, key)]
const signed = (n) => n ? t(n < 0 ? 'sum.pays' : 'sum.gets', { amount: shown(Math.abs(n)) }) : t('sum.none')

function drawTop() {
  if (S.empty) return put('top', h('h1', {}, t('name')), h('p', { class: 'lead' }, t('write.lead')))
  const r = S.result, none = !r || r.kind === 'no_income'
  put('top', h('section', { class: 'sums' },
    h('div', { class: 'main' },
      none ? [h('h1', { class: 'need' }, t('sum.need_income')), btn(t('sum.add_income'), () => openRecord('job'), 'accent', { id: 'add-income' })] : bigNumber(r),
      !none && h('p', { class: 'sub only' }, t('sum.only_expected')),
      h('p', { class: 'when' }, dayLine())),
    !none && h('dl', {}, [['paid', r.paid, 'paid'], ['tax', r.tax, 'tax'], ['income_deduct', r.income_deduct, 'income_deduct'], ['credit', r.credit, 'credit']].map(([key, n, step]) =>
      h('div', {}, h('dt', {}, term(t('sum.' + key), step)), h('dd', { id: 'sum-' + key }, n == null ? t('common.unknown') : shown(n), key === 'paid' && n != null && r.need_held.length > 0 && h('span', { class: 'sub' }, t('sum.paid_part', { name: r.need_held.join(', ') }))))))),
    !none && remarks(r),
    h('div', { class: 'tools' },
      !none && unfold('how', U.how, t('how.title'), () => { U.how = !U.how; still(drawTop) }),
      btn([svg(S.hide ? 'eye' : 'shut', 15), t(S.hide ? 'sum.show' : 'sum.hide')], toggleHide, 'quiet', { id: 'hide', 'aria-pressed': String(S.hide) })),
    !none && U.how && howList(r))
}
function bigNumber(r) {
  if (r.kind === 'zero') return [h('h1', {}, t('common.expected')), h('p', { class: 'big words', id: 'big' }, t('sum.zero'))]
  return [
    h('h1', {}, t('sum.' + r.kind), h('span', { class: 'tag' }, t('common.expected'))),
    h('p', { class: 'big', id: 'big' }, shown(r.amount)),
    r.kind !== 'tax_only' && !S.hide && share(r),
    r.kind === 'tax_only' && r.need_held.map((name) => h('p', { class: 'ask' }, t('sum.need_held', { name }))),
  ]
}
/** The bar is what was paid or what is due, whichever is more; its end is what comes back or is left to pay. */
const share = (r) => h('div', { class: 'share ' + r.kind, 'aria-hidden': 'true' }, h('i', { style: `flex-grow:${Math.min(r.paid, r.tax)}` }), h('b', { style: `flex-grow:${r.amount}` }))
function remarks(r) {
  const lines = [
    r.feb != null && r.may != null && h('dl', { class: 'two-times' }, [['feb', r.feb], ['may', r.may]].map(([k, n]) => h('div', {}, h('dt', {}, t('sum.' + k)), h('dd', {}, signed(n))))),
    r.side_expense_missing && h('p', { class: 'warn strong' }, t('sum.side_expense_missing'), ' ', link(t('mine.side_answers'), () => openRecord('side_answers'), { id: 'fix-expense' })),
    r.may_only && h('p', {}, t('sum.may_only')),
    r.many_jobs && h('p', {}, t('sum.many_jobs')),
    r.path === 'standard' && h('p', {}, t('sum.standard', { amount: shown(r.standard) })),
  ].filter(Boolean)
  return lines.length > 0 && h('div', { class: 'remarks' }, lines)
}
function dayLine() {
  if (S.phase !== 'year') return t('date.' + S.phase)
  return [t('date.year', { n: S.days_left }), S.todos.some((x) => !x.done) && t('date.year_todo')].map((x) => x && h('span', {}, x))
}

// ---------- step by step ----------
function howList(r) {
  const list = (key, items) => items.length > 0 && h('div', { class: 'aside' }, h('h3', {}, t('how.' + key)), h('ul', {}, items.map((x) => h('li', {}, x))))
  return h('section', { class: 'how', id: 'how-list' },
    list('guessed', r.guessed.map((n) => noteText(n))),
    list('left', r.left.map((x) => `${nameText(x.name)}: ${noteText(x.note)}`)),
    h('ol', {}, r.steps.map((s) => {
      const open = U.steps.has(s.key), last = s.key === 'result'
      const line = [h('span', { class: 'what' }, h('b', {}, t(`step.${s.key}.name`)), h('span', { class: 'sub' }, t(`step.${s.key}.mean`))),
        h('span', { class: 'num' }, last ? signed(s.amount) : (s.minus && s.amount && !S.hide ? '-' : '') + shown(s.amount))]
      return h('li', { class: last ? 'last' : null },
        s.sub.length ? h('button', { class: 'step', type: 'button', id: 'step-' + s.key, 'aria-expanded': String(open), onclick: () => { open ? U.steps.delete(s.key) : U.steps.add(s.key); still(drawTop) } }, svg('open', 14), line) : h('div', { class: 'step' }, h('span', { class: 'ico' }), line),
        open && s.sub.length > 0 && h('ul', {}, s.sub.map((x) => h('li', {}, h('span', {}, x.key === 'pay' ? x.name : t('sub.' + x.key, { ...fill(x.vars), ...(x.name != null && { name: x.name }) })), h('span', { class: 'num' }, shown(x.amount))))))
    })),
    h('p', { class: 'sub' }, t('how.never')))
}
function toggleHide() {
  S.hide = !S.hide
  still(draw)
  call('hide.set', { on: S.hide }).catch(sayError)
}

// ---------- tabs ----------
const TABS = ['mine', 'check', 'try']
function drawTabs() {
  if (S.empty) return put('tabs')
  const pick = (v) => { goTab(v); byId('tab-' + v).focus() }
  const turnTo = { ArrowLeft: 2, ArrowRight: 1 }
  put('tabs', h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('name'), onkeydown: (e) => {
    if (turnTo[e.key]) pick(TABS[(TABS.indexOf(U.tab) + turnTo[e.key]) % 3])
  } }, TABS.map((v) => h('button', { type: 'button', role: 'tab', id: 'tab-' + v, 'aria-selected': String(U.tab === v), 'aria-controls': 'body', tabindex: U.tab === v ? '0' : '-1', onclick: () => pick(v) }, t('tab.' + v)))))
}
function goTab(v) {
  if (U.tab !== v) saveNote()
  U.tab = v
  still(() => { drawTabs(); drawBody() })
}
/** The frame of a tab is made once, so a box in it is not taken away while someone writes in it. */
let framed = null
const FRAMES = {
  mine: () => h('div', { class: 'mine' },
    h('div', { class: 'col' }, h('section', { id: 'mine-income' }), h('section', { id: 'mine-spending' })),
    h('div', { class: 'col' }, h('section', { id: 'mine-family' }), h('section', { id: 'mine-note' }, h('header', {}, h('h2', {}, t('mine.note')), N.state), noteBox, N.under))),
  check: () => [h('section', { id: 'finds' }, h('header', {}, h('h2', {}, t('mine.note')), N.state), noteBox, N.under, h('div', { id: 'find-bar' }), h('div', { id: 'find-cards' })), h('div', { id: 'claims' })],
  try: () => tryFrame(),
}
function drawBody() {
  const el = byId('body')
  if (S.empty) { framed = null; el.removeAttribute('role'); put('body'); return markPlace(placeOf()) }
  el.setAttribute('role', 'tabpanel')
  el.setAttribute('aria-labelledby', 'tab-' + U.tab)
  if (framed !== U.tab) { framed = U.tab; put('body', FRAMES[U.tab]()); growNote() }
  ;({ mine: drawMine, check: drawClaims, try: drawTry })[U.tab]()
  markPlace(placeOf())
}
/** The tab is the place. A record opens in a dialog over it. */
const placeOf = () => S.empty ? TABS[0] : U.tab
onPlace(async (at) => {
  const tab = TABS.includes(at) ? at : TABS[0]
  if (P) await closePanel()
  if (P) return markPlace(placeOf())
  if (S) goTab(tab)
  else U.tab = tab
})

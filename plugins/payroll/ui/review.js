// Before paying: what is different from the month before, and the words for the one who approves it.
/** `late` is true while the title or the text here is newer than the saved one. */
const Rev = { d: null, data: null, key: '', timer: null, late: false, same: false, max: 60, who: null, asked: false }
const revTitle = h('input', { type: 'text', id: 'review-title', autocomplete: 'off', maxlength: 100, oninput: () => keepReview() })
const revBody = h('textarea', { id: 'review-body', rows: 7, oninput: () => keepReview() })

/** `staff`: whose difference to look at first. */
async function openReview(staff = null) {
  let data
  try { data = await call('compare', { month: S.ledger.month }) } catch (e) { return sayError(e) }
  Object.assign(Rev, { data, late: false, same: false, max: 60, who: staff, asked: false, key: reviewKey() })
  takeReview()
  Rev.d = openDialog({ id: 'review', title: t('review.title'), wide: true, place: () => ['review'], make: makeReview, onclose: () => { saveReview(); Rev.d = null } })
  Rev.d.fresh = freshReview
  byId('review').querySelector('.aim')?.scrollIntoView({ block: 'center' })
}
const reviewKey = () => JSON.stringify([S.ledger.totals, S.ledger.review, S.ledger.issues, S.jobs.review])
async function freshReview() {
  if (S.ledger?.month !== Rev.data.month) return Rev.d.close(true)
  if (reviewKey() === Rev.key) return
  Rev.key = reviewKey()
  try { Rev.data = await call('compare', { month: S.ledger.month }) } catch (e) { return sayError(e) }
  if (!Rev.d) return
  takeReview()
  Rev.d.draw()
  if (Rev.asked && S.ledger.review && !S.jobs.review?.busy) { Rev.asked = false; byId('review').querySelector('.made')?.scrollIntoView({ block: 'start', behavior: 'smooth' }) }
}
function takeReview() {
  const r = S.ledger.review
  if (Rev.late || !r) return
  for (const [el, v] of [[revTitle, r.title ?? ''], [revBody, r.body ?? '']]) if (el.value !== v) el.value = v
}
function keepReview() {
  Rev.late = true
  clearTimeout(Rev.timer)
  Rev.timer = setTimeout(saveReview, 700)
}
async function saveReview() {
  clearTimeout(Rev.timer)
  if (!Rev.late || !S.ledger) return
  const sent = [revTitle.value, revBody.value]
  try {
    await call('review.save', { month: Rev.data.month, title: sent[0], body: sent[1] })
    if (sent[0] === revTitle.value && sent[1] === revBody.value) Rev.late = false
  } catch (e) { sayError(e) }
}
const writeReview = () => once('review', async () => {
  if ((Rev.late || S.ledger.review?.edited) && !await confirmAsk(t('review.again_title'), t('review.again_body'), t('review.again'), true)) return
  clearTimeout(Rev.timer)
  Object.assign(Rev, { late: false, asked: true })
  await change('review', { month: S.ledger.month })
})

function makeReview() {
  const { data } = Rev, r = S.ledger.review, job = S.jobs.review, moved = data.lines.filter((x) => x.kind !== 'same'), same = data.lines.filter((x) => x.kind === 'same')
  const write = (text, cls = '') => btn(text, writeReview, cls, { id: 'review-write', disabled: !!job?.busy })
  return { body: [
    data.was ? h('p', { class: 'num' }, `${monthText(data.prev)} → ${monthText(data.month)} · ${t('total.net')} `, fromTo(data.was.net, data.now.net), ` (${signed(data.now.net - data.was.net)})`) : h('p', { class: 'hint' }, t('review.no_prev')),
    data.was && h('ul', { class: 'diffs' }, moved.slice(0, Rev.max).map(diffLine), Rev.same && same.map(diffLine)),
    data.was && !moved.length && h('p', {}, t('review.no_diff')),
    h('div', { class: 'acts' }, moved.length > Rev.max && btn(t('ledger.rest', { n: moved.length - Rev.max }), () => { Rev.max += 300; Rev.d.draw() }, 'quiet small', { 'data-key': 'diff-more' }),
      same.length > 0 && btn([h('span', { class: 'turn' + (Rev.same ? ' on' : '') }, svg('right', 14)), t('review.same', { n: same.length })], () => { Rev.same = !Rev.same; Rev.d.draw() }, 'quiet small', { 'data-key': 'diff-same', 'aria-expanded': String(Rev.same) })),
    h('section', { class: 'made' },
      h('header', {}, h('h3', {}, t('review.words')), h('span', { class: 'gap' }), job?.busy ? btn(t('common.stop'), () => once('stop', () => change('review.stop', { month: S.ledger.month })), '', { id: 'review-stop' }) : write(t(r ? 'review.again' : 'review.write'), r ? '' : 'accent')),
      h('p', { class: 'hint' }, sentences(t('review.to_ai'), t('input.by_code'))),
      job?.busy && h('p', { class: 'state', role: 'status' }, spin(), t('review.busy')),
      job?.error && h('p', { class: 'state bad', role: 'status' }, t('review.failed')),
      r && !job?.busy && (r.by === 'plain' || r.stale) && h('p', { class: 'note warn' }, t(r.stale ? 'review.stale' : 'review.plain')),
      r && [
        r.summary && h('p', { class: 'summary' }, r.summary),
        h('div', { class: 'two' },
          r.why?.length > 0 && h('div', {}, h('h3', {}, t('review.why')), h('ul', {}, r.why.map((x) => h('li', {}, !x.text.includes(x.name) && h('b', {}, x.name, ' '), x.text)))),
          r.look?.length > 0 && h('div', {}, h('h3', {}, t('review.look')), h('ul', {}, r.look.map((x, n) => h('li', {}, S.ledger.issues.some((i) => i.id === x.id) ? link(x.text, () => { Rev.d.close(true); goIssue(x.id) }, { 'data-key': 'look-' + n }) : x.text, x.why && h('p', { class: 'hint' }, x.why)))))),
        field(t('review.subject'), revTitle), field(t('review.body'), revBody),
        h('div', { class: 'acts' }, btn(t('common.copy'), () => copy([revTitle.value, revBody.value].filter((x) => x.trim()).join('\n\n')), 'accent', { id: 'review-copy' }), h('span', { class: 'hint' }, t('review.copy_hint')))]),
  ] }
}
/** One person: the amounts, the reasons, and the items behind them. What only follows the taxable pay is left to the reason. */
function diffLine(x) {
  const items = x.changes.filter((c) => c.kind !== 'law' || c.why.startsWith('set')).slice(0, 4)
  return h('li', { class: x.staff === Rev.who ? 'aim' : '' }, h('b', { class: 'who' }, x.name),
    h('span', { class: 'num' }, x.kind === 'new' ? won(x.now) : x.kind === 'gone' ? won(x.was) : `${won(x.was)} → ${won(x.now)}`),
    h('b', { class: 'num diff' }, x.diff ? signed(x.diff) : t('ledger.no_diff')),
    h('span', { class: 'why' }, (x.kind === 'new' || x.kind === 'gone' ? [x.kind] : x.why).map((k) => t('why.' + k)).join(' · '),
      items.length > 0 && h('small', { class: 'num' }, items.map((c) => `${c.name} ${c.value_now != null || c.value_was != null ? `${amountOf(c.kind, c.value_was ?? 0)} → ${amountOf(c.kind, c.value_now ?? 0)}` : signed(c.diff)}`).join(', '))))
}

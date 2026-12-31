// Before paying: what is different from the month before, and the words for the one who approves it.
/** `was`: the title and the text as they are saved. `sent`: the ones on their way there. */
const Rev = { d: null, data: null, key: '', timer: null, was: null, sent: null, same: false, max: 60, who: null, asked: false }
const revTitle = h('input', { type: 'text', id: 'review-subject', autocomplete: 'off', maxlength: 100, oninput: () => keepReview() })
const revBody = h('textarea', { id: 'review-body', rows: 7, oninput: () => keepReview() })

/** `staff`: whose difference to look at first. */
async function openReview(staff = null) {
  let data
  try { data = await call('compare', { month: S.ledger.month }) } catch (e) { return sayError(e) }
  Object.assign(Rev, { data, was: null, sent: null, same: false, max: 60, who: staff, asked: false, key: reviewKey() })
  takeReview()
  Rev.d = openDialog({ id: 'review', title: () => t('review.title'), month: data.month, wide: true, place: () => ['review'], make: makeReview, onclose: () => { saveReview(); Rev.d = null } })
  Rev.d.fresh = freshReview
  byId('review').querySelector('.aim')?.scrollIntoView({ block: 'center' })
}
const reviewKey = () => JSON.stringify([S.ledger.totals, S.ledger.review, S.ledger.issues, S.jobs.review])
async function freshReview() {
  const key = reviewKey(), { d } = Rev
  if (key === Rev.key) return
  let data
  try { data = await call('compare', { month: Rev.data.month }) } catch { return say(t('error.behind'), { error: true, ms: 6000 }) }
  if (Rev.d !== d || !S.ledger) return
  Object.assign(Rev, { data, key })
  takeReview()
  d.draw(true)
  if (Rev.asked && S.ledger.review && !S.jobs.review?.busy) { Rev.asked = false; byId('review').querySelector('.made')?.scrollIntoView({ block: 'start', behavior: 'smooth' }) }
}
function takeReview() {
  const r = S.ledger.review
  if (!r) return
  const now = { title: r.title ?? '', body: r.body ?? '' }, typed = Rev.was ? { title: revTitle.value, body: revBody.value } : { ...now }
  Rev.was ??= { ...now }
  for (const k in Rev.sent) if (alike(Rev.sent[k], now[k])) Rev.was[k] = now[k]
  if (merge(typed, Rev.was, now)) sayBoth()
  for (const [el, v] of [[revTitle, typed.title], [revBody, typed.body]]) if (el.value !== v) el.value = v
}
/** What was typed and is not saved yet. */
const typedReview = () => Object.fromEntries(Object.entries({ title: revTitle.value, body: revBody.value }).filter(([k, v]) => Rev.was && !alike(v, Rev.was[k])))
function keepReview() {
  clearTimeout(Rev.timer)
  Rev.timer = setTimeout(saveReview, 700)
}
async function saveReview() {
  clearTimeout(Rev.timer)
  const sent = typedReview(), { was, data: { month } } = Rev
  if (!Object.keys(sent).length || !S.months.some((m) => m.month === month)) return
  Rev.sent = sent
  try {
    await call('review.save', { month, ...sent })
    Object.assign(was, sent)
    TYPED.saved(revTitle, sent.title)
    TYPED.saved(revBody, sent.body)
  } catch (e) { sayError(e) } finally { if (Rev.sent === sent) Rev.sent = null }
}
const writeReview = () => once('review', async () => {
  const { month } = Rev.data
  if ((Object.keys(typedReview()).length || S.ledger.review?.edited) && !await confirmAsk(t('review.again_title'), t('review.again_body'), t('review.again'), true)) return
  clearTimeout(Rev.timer)
  // The new words take the place of these, as was agreed to.
  const { was } = Rev
  Object.assign(Rev, { was: null, asked: true })
  try { await change('review', { month }) } catch (e) {
    Rev.was ??= was
    throw e
  }
  if (!Rev.was && S.ledger?.month === month) takeReview()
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
      h('header', {}, h('h3', {}, t('review.words')), h('span', { class: 'gap' }), job?.busy ? btn(t('common.stop'), () => once('stop', () => change('review.stop', { month: data.month })), '', { id: 'review-stop' }) : write(t(r ? 'review.again' : 'review.write'), r ? '' : 'accent')),
      h('p', { class: 'hint' }, sentences(t('review.to_ai'), t('input.by_code'))),
      job?.busy && h('p', { class: 'state', role: 'status' }, spin(), t('review.busy')),
      job?.error && h('p', { class: 'state bad', role: 'status' }, jobText(job.error, t('review.failed'))),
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
  return h('li', { class: x.staff === Rev.who ? 'aim' : '', 'data-id': x.staff }, h('b', { class: 'who' }, x.name),
    h('span', { class: 'num' }, x.kind === 'new' ? won(x.now) : x.kind === 'gone' ? won(x.was) : `${won(x.was)} → ${won(x.now)}`),
    h('b', { class: 'num diff' }, x.diff ? signed(x.diff) : t('ledger.no_diff')),
    h('span', { class: 'why' }, (x.kind === 'new' || x.kind === 'gone' ? [x.kind] : x.why).map((k) => t('why.' + k)).join(' · '),
      items.length > 0 && h('small', { class: 'num' }, items.map((c) => `${c.name} ${c.value_now != null || c.value_was != null ? `${amountOf(c.kind, c.value_was ?? 0)} → ${amountOf(c.kind, c.value_now ?? 0)}` : signed(c.diff)}`).join(', '))))
}

// The review before a report is approved: what the rules found is there at once, what the assistant wrote follows.
/** By report id, or 'all' for every report that waits: { v, running, all (show what passed too), open } */
const REVIEWS = new Map()
const BADGE_ORDER = ['receipt', 'policy', 'odd', 'pass']
const BADGE_LOOK = { receipt: 'bad', policy: 'bad', odd: 'odd', pass: 'good' }

function reviewOf(id) {
  const key = id ?? 'all', mine = REVIEWS.get(key), saved = id && REPORT.detail?.id === id && REPORT.detail.review
  if (mine?.running || !saved?.at || saved.at < (mine?.v?.at ?? 0)) return mine
  const next = mine ?? { all: false, open: undefined }
  next.v = saved
  REVIEWS.set(key, next)
  return next
}
async function startReview(id) {
  const key = id ?? 'all', args = id ? { report: id } : {}, old = REVIEWS.get(key)
  if (old?.running) return
  const mine = { v: null, running: true, all: false, open: undefined }
  REVIEWS.set(key, mine)
  const show = () => { if (U.tab === 'reports') draw() }
  try {
    mine.v = await call('review.rules', args)
    show()
    mine.v = await call('review.run', args)
  } catch (e) { sayError(e) }
  mine.running = false
  await load()
}
/** What is still in the report, with what the person called fine set aside. */
function reviewItems(id, v) {
  const items = (v?.items ?? []).filter((i) => { const e = expenseOf(i.expense); return e && (id ? e.report === id : e.state === 'review') })
  return items.map((i) => ({ ...i, e: expenseOf(i.expense), check: i.badge !== 'pass' && !i.fine })).sort((a, b) => b.check - a.check || BADGE_ORDER.indexOf(a.badge) - BADGE_ORDER.indexOf(b.badge))
}
const reviewStale = (v, items) => v.stale || items.some((i) => i.e.review?.stale)
function reviewSide(id) {
  const m = reviewOf(id)
  if (m?.running) return h('span', { class: 'r-busy' }, spin())
  const n = reviewItems(id, m?.v).filter((i) => i.check).length
  return n > 0 && h('span', { class: 'redpill' }, comma(n))
}
async function setFine(id, i, on) {
  const m = reviewOf(id), item = m?.v?.items.find((x) => x.expense === i.expense)
  const ok = await run(async () => { await call('review.fine', { expense: i.expense, on }); return true })
  if (!ok) return
  if (item) item.fine = on
  if (m) m.open = undefined
  draw()
  say(t(on ? 'review.fine_done' : 'review.fine_undone', { name: i.e.shop }), { act: on ? [t('act.undo'), () => setFine(id, i, false)] : null })
}
const reviewFact = (f) => (f.kind === 'linked' ? t('review.linked', { text: f.text }) : f.text)
function reviewWhy(id, i, running) {
  const r = reportOf(i.report ?? i.e.report)
  return h('div', { class: 'why', id: `why-${i.expense}` },
    h('p', {}, i.why || t('why.pass')),
    i.facts?.length > 0 && h('div', { class: 'r-proof' }, i.facts.map((f) => h('span', { class: 'tag' }, reviewFact(f)))),
    i.ask && h('p', { class: 'r-ask' }, h('span', { class: 'hint' }, t('review.ask')), ' ', i.ask),
    running && h('p', { class: 'hint r-busy' }, spin(), t('review.writing')),
    h('div', { class: 'r-acts' }, btn(t('review.open_expense'), () => openExpense(i.expense, [i.expense]), 'small', { id: `review-open-${i.expense}` }),
      i.badge !== 'pass' && r?.state === 'review' && btn(t('review.return_this'), () => openReturn(r.id, { ids: [i.expense], reason: i.draft }), 'small red', { id: `review-return-${i.expense}` }),
      i.badge !== 'pass' && (i.fine ? btn(t('review.not_fine'), () => setFine(id, i, false), 'small', { id: `fine-${i.expense}` }) : btn([svg('check', 13), t('review.fine')], () => setFine(id, i, true), 'small', { id: `fine-${i.expense}`, title: t('review.fine_hint') }))))
}
function reviewBody(id) {
  const m = reviewOf(id)
  if (!m?.v) return m?.running ? h('p', { class: 'hint r-busy' }, spin(), t('review.starting')) : h('div', { class: 'r-unread' }, h('p', { class: 'hint' }, t('review.hint')), btn([svg('spark', 14), t('review.start')], () => { startReview(id); draw() }, 'ai small', { id: 'review-start' }))
  const items = reviewItems(id, m.v), check = items.filter((i) => i.check), shown = m.all ? items : check
  const openId = m.open === undefined ? check[0]?.expense : m.open
  const box = (label, n, cls, extra) => h(extra ? 'button' : 'div', { type: extra ? 'button' : null, ...extra }, label, h('b', { class: cls }, comma(n)))
  const flip = (all) => () => { m.all = all; m.open = undefined; draw() }
  return h('div', { class: 'review' },
    h('div', { class: 'tally' },
      box(t('review.checked'), items.length, '', { id: 'review-all-rows', 'aria-pressed': String(m.all), onclick: flip(true) }),
      box(t('review.passed'), items.length - check.length, 'r-fine'),
      box(t('review.to_check'), check.length, check.length ? 'over' : '', { id: 'review-check-rows', 'aria-pressed': String(!m.all), onclick: flip(false) })),
    h('div', { class: 'r-told', role: 'status' },
      m.running ? h('span', { class: 'r-busy' }, spin(), t('review.running')) : [
        m.v.by === 'rules' ? tag(t('review.by_rules'), 'odd') : h('span', { class: 'tag ai' }, svg('spark', 12), t('review.by_ai')),
        m.v.at && h('span', { class: 'hint num' }, moment(m.v.at)),
        reviewStale(m.v, items) && tag(t('review.stale'), 'odd'),
        link(t('review.again'), () => { startReview(id); draw() }, { id: 'review-again' })],
      h('span', { class: 'gap' }), link(t(m.all ? 'review.only_check' : 'review.show_all'), flip(!m.all), { id: 'review-flip' })),
    !shown.length && h('p', { class: 'r-clear' }, svg('check', 16), t('review.nothing')),
    shown.length > 0 && h('ul', { class: 'r-found' }, shown.map((i) => {
      const on = openId === i.expense, badges = [...new Set(i.badges?.length ? i.badges : [i.badge])].sort((a, b) => BADGE_ORDER.indexOf(a) - BADGE_ORDER.indexOf(b))
      return h('li', { 'data-review': i.expense }, h('button', { type: 'button', id: `found-${i.expense}`, 'aria-expanded': String(on), onclick: () => { m.open = on ? null : i.expense; draw() } },
        svg(on ? 'up' : 'down', 14), !id && h('span', { class: 'r-who cut' }, reportOf(i.e.report)?.submitter), h('span', { class: 'shop' }, !id && h('small', {}, h('span', { class: 'cut' }, reportOf(i.e.report)?.title)), h('span', { class: 'cut' }, h('b', {}, i.e.shop), h('span', { class: 'hint num' }, ` ${shortDay(i.e.date)} ${i.e.time}`))),
        h('span', { class: 'money' }, money(i.e.base)), h('span', { class: 'r-badges' }, i.fine ? tag(t('review.fine'), 'good') : badges.map((b) => tag(t(`badge.${b}`), BADGE_LOOK[b])))),
      on && reviewWhy(id, i, m.running))
    })),
    readyReports(id, items))
}
/** Reports with nothing left to look at can be approved from here. */
function readyReports(id, items) {
  const ready = [...new Set(items.map((i) => i.e.report))].map(reportOf).filter((r) => r?.state === 'review' && !items.some((i) => i.e.report === r.id && i.check))
  if (!ready.length) return null
  return h('div', { class: 'r-ready' }, h('h3', {}, t('review.ready')), ready.map((r) => h('div', {}, h('span', { class: 'cut' }, h('b', {}, r.title), ' ', h('span', { class: 'hint' }, r.submitter)), h('span', { class: 'money' }, money(r.total)), btn(t('report.approve'), () => approveReport(r), 'fill small', { id: `ready-${r.id}` }))))
}
function drawReviewAll(root) {
  root.append(h('div', { class: 'main' },
    h('div', { class: 'steps' }, h('div', {}, btn([svg('left', 15), t('act.back')], () => { U.reviewing = false; draw() }, 'bare', { id: 'back' })), h('b', { class: 'r-head' }, t('review.all_title')), h('div', {})),
    h('div', { class: 'desk', 'data-scroll': 'review' }, h('div', { class: 'paper r-pad' }, reviewBody(null)))))
}

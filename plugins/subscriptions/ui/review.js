// Deciding what to stop: what is worth a look, what is to be cancelled, what is cancelled.
const USAGES = ['often', 'sometimes', 'rarely']
const subOf = (id) => S.subs.find((s) => s.id === id)
const act = (kind, text, onclick, cls = 'small') => btn(text, onclick, cls, { 'data-act': kind })
const opener = (s) => link(s.name, () => openSub(s), { class: 'link who' })
function drawReview() { put('at-review', lookPart(), cancelPart(), gonePart()) }

function lookPart() {
  const r = S.review, busy = !!U.reviewing || r.running
  const part = (...x) => h('section', { class: 'part', 'aria-busy': busy ? 'true' : null }, h('h2', {}, t('review.look')), x)
  const sent = h('p', { class: 'hint' }, t('review.sent_to_ai'))
  if (busy) return part(h('div', { class: 'acts' }, h('span', { class: 'busy' }, spin(), t('review.running')), btn(t('review.stop'), stopReview, 'small', { id: 'stop-review' })), h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i')))
  if (r.why_empty === 'no_target') return part(h('p', { class: 'empty' }, t('review.no_target')))
  if (!r.by) return part(h('p', {}, t('review.intro')), h('div', { class: 'acts' }, btn(t('review.run'), runReview, 'accent', { id: 'run-review' })), sent)
  const why = [r.by === 'rules' && t('review.by_rules'), r.fresh > 0 && t('review.fresh', { n: r.fresh })].filter(Boolean)
  return part(
    why.length > 0 && h('div', { class: 'note' }, h('span', {}, why.map((x) => h('span', { class: 'why1' }, x))), btn(t(r.fresh > 0 ? 'review.again' : 'review.retry'), runReview, 'small', { id: 'rerun' })),
    r.cards.length ? r.cards.map(lookCard) : r.why_empty && h('p', { class: 'empty' }, t('review.' + r.why_empty)))
}

function lookCard(c, n) {
  const group = c.job != null, subs = c.subs.map((x) => ({ s: subOf(x.id), facts: x.facts })).filter((x) => x.s)
  if (!subs.length) return null
  return h('article', { class: 'look', 'data-card': n, 'data-id': `card-${subs.map(({ s }) => s.id).join('-')}` },
    h('h3', {}, group ? t('review.group', { job: c.job[0].toUpperCase() + c.job.slice(1), n: subs.length }) : opener(subs[0].s)),
    h('p', {}, c.sentence),
    subs.map(({ s, facts }) => h('div', { class: 'pick', 'data-id': s.id },
      h('div', { class: 'what' },
        group && h('div', {}, opener(s)),
        facts.length > 0 && h('div', { class: 'tags' }, facts.map((f) => tag(factText(f), f.kind === 'trial_ending' || f.kind === 'long_soon' ? 'warn' : ''))),
        h('p', { class: 'sub2' }, [
          group && s.year != null ? t('review.a_year', { amount: money(s.year) }) : `${cycleText(s.every, s.unit)} ${money(s.amount, s.currency)}`,
          s.next && (s.days === 0 ? t('when.today') : t('when.both', { date: dayText(s.next), days: inDays(s.days) }))].filter(Boolean).join(' · '))),
      h('div', { class: 'answer' },
        h('div', { class: 'usage', role: 'group', 'aria-label': t('review.usage_of', { name: s.name }) }, h('span', { class: 'hint' }, t('review.usage')), h('div', { class: 'segs' }, USAGES.map((u) =>
          h('button', { class: 'seg', type: 'button', 'aria-pressed': String(s.usage === u), 'data-usage': u, onclick: () => run(() => call('subs.usage', { id: s.id, usage: s.usage === u ? null : u })) }, t('usage.' + u))))),
        h('div', { class: 'choose' },
          act('keep', t('review.keep'), () => decide(s, 'keep'), s.usage === 'often' ? 'accent' : ''),
          act('cancel', t('review.cancel'), () => decide(s, 'to_cancel'), s.usage === 'rarely' ? 'accent' : ''))))),
    c.cut != null && h('p', { class: 'cut' }, t(group ? 'review.cut_group' : 'review.cut', { amount: money(c.cut) })))
}
function factText(f) {
  if (f.kind === 'trial_ending') return t('fact.trial_ending', { n: f.days })
  if (f.kind === 'long_soon') return t('fact.long_soon', { when: inDays(f.days), length: t('fact.length_' + f.unit, { n: f.every }) })
  if (f.kind === 'price_up') return t('fact.price_up', { from: money(f.from, f.currency), to: money(f.to, f.currency) })
  return t('fact.' + f.kind)
}

async function runReview() {
  if (U.reviewing) return
  const mine = U.reviewing = {}
  U.ask = false
  drawAsk()
  drawAround(drawReview)
  byId('stop-review')?.focus()
  try { await call('review.run') } catch (e) { if (U.reviewing === mine) sayError(e) }
  if (U.reviewing !== mine) return
  U.reviewing = null
  await load()
  if (U.tab === 'review' && document.activeElement === document.body) byId('tab-review').focus()
}
async function stopReview() {
  U.reviewing = null
  await run(() => call('review.stop'))
  ;(byId('run-review') ?? byId('tab-review')).focus()
}

const SAID = {
  keep: (s) => t('review.kept', { name: s.name }),
  to_cancel: (s, year) => year ? t('review.to_cancel', { name: s.name, amount: money(year) }) : t('review.to_cancel_plain', { name: s.name }),
  cancelled: (s, year) => year ? t('cancel.did', { amount: money(year) }) : t('cancel.did_plain'),
  active: (s) => t('cancel.backed', { name: s.name }),
}
let deciding = false
/** Moves one subscription, and gives back what takes the move back. */
async function move(s, to) {
  if (deciding) return null
  deciding = true
  let r = null
  try { r = await call('subs.decide', { ids: [s.id], to }) } catch (e) { sayError(e) }
  await load()
  deciding = false
  if (document.activeElement === document.body) byId('tab-review')?.focus({ preventScroll: true })
  return r && { year: r.year, undo: () => run(() => call('subs.undecide', { before: r.before })) }
}
async function decide(s, to) {
  const done = await move(s, to)
  if (done) sayUndo(SAID[to](s, done.year), done.undo)
}
async function useAgain(s) {
  const done = await move(s, 'active'), now = done && subOf(s.id)
  if (now) openSub(now, { at: 'date', note: t('gone.backed'), undo: done.undo })
}

function cancelPart() {
  const list = S.subs.filter((s) => s.status === 'to_cancel')
  return list.length > 0 && h('section', { class: 'part' }, h('h2', {}, t('cancel.title')),
    list.map((s) => h('div', { class: 'item', 'data-id': s.id },
      h('div', { class: 'what' }, opener(s), h('p', {}, cancelText(s)), s.maybe_paid && h('p', { class: 'warned' }, t('cancel.again'))),
      h('div', { class: 'choose' },
        s.url ? [s.host && h('span', { class: 'hint host' }, s.host), act('go', t('cancel.go'), () => openUrl(s.url))] : act('url', t('cancel.add_url'), () => openSub(s, { at: 'url' }), 'small quiet'),
        act('back', t('cancel.back'), () => decide(s, 'active'), 'small quiet'),
        act('done', t('cancel.done'), () => decide(s, 'cancelled'))))),
    h('p', { class: 'hint' }, t('cancel.by_hand')))
}
function cancelText(s) {
  if (s.ended) return t('list.ended_on', { date: dayText(s.next) })
  if (!s.autorenew) return t('panel.ends', { date: dayText(s.next) })
  if (s.days === 0) return t('cancel.today')
  if (s.next) return t('cancel.within', { n: s.days, amount: money(s.amount, s.currency) })
  return s.year == null ? `${cycleText(s.every, s.unit)} ${money(s.amount, s.currency)}` : t('cancel.a_year', { amount: money(s.year) })
}

function gonePart() {
  const list = S.subs.filter((s) => s.status === 'cancelled')
  const sum = (label, amount, note) => h('div', { class: 'stat' }, h('span', { class: 'name' }, label), h('span', { class: 'fig' }, money(amount), note && h('small', {}, note)))
  return list.length > 0 && h('section', { class: 'part' }, h('h2', { id: 'gone', tabindex: '-1' }, t('gone.title')),
    h('div', { class: 'stats' }, sum(t('gone.year'), S.saved.year), sum(t('gone.so_far'), S.saved.so_far)),
    list.map((s) => h('div', { class: 'item', 'data-id': s.id },
      h('div', { class: 'what' }, opener(s), h('p', { class: 'sub2' }, [
        s.cancelled_on && t('gone.on', { date: dayText(s.cancelled_on) }),
        s.saved_year ? t('gone.row_year', { amount: money(s.saved_year) }) : null,
        s.saved_so_far ? t('gone.row_so_far', { amount: money(s.saved_so_far) }) : s.saved_year ? t('gone.from_next') : null].filter(Boolean).join(' · '))),
      h('div', { class: 'choose' }, act('again', t('gone.again'), () => useAgain(s))))))
}

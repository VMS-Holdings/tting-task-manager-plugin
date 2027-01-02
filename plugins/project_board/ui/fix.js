// Fitting the plan again: what the AI proposes, what is chosen of it, and where that would end.
const canFix = () => S.project.tasks.some((k) => !k.done && k.due)
const offerKey = (offer) => JSON.stringify([S.project.id, offer.summary, offer.changes])
/** What is chosen of the proposal. A new proposal starts with everything on. */
function chosen(offer) {
  const key = offerKey(offer)
  if (U.fix?.key !== key) U.fix = { key, on: new Set(offer.changes.map((c) => c.n)), count: offer.all, turn: 0 }
  return U.fix
}

function fixPart() {
  const p = S.project, offer = p.offer, job = jobOf('fix'), mine = job && same(job.project, p.id) ? job : null
  const busy = mine?.state === 'running', failed = mine?.state === 'failed', can = canFix()
  return h('section', { id: 'fix', class: 'part', 'aria-labelledby': 'fix-title' },
    h('h2', { id: 'fix-title', tabindex: '-1' }, t('fix.title')),
    h('p', { class: 'hint' }, t('fix.lead')),
    field(t('fix.say'), liveBox({ id: 'fix-say', maxlength: LIMITS.fix, placeholder: t('fix.say_hint'), disabled: busy, onkeydown: (e) => { if (e.key === 'Enter' && !midLetter(e) && can) { e.preventDefault(); startFix() } } }, U.fixSay, (v) => { U.fixSay = v })),
    failed && h('div', { class: 'broken' }, failedLine(mine), icoBtn('x', t('common.close'), () => run(() => call('job.close')), { id: 'job-close' })),
    busy ? working(t('fix.working'), null, 'fix-stop') : [
      h('div', { class: 'acts' },
        btn([svg('ai', 15), t(failed ? 'plan.again' : offer ? 'fix.again' : 'fix.go')], startFix, offer && !offer.stale ? '' : 'accent', { id: 'fix-go', disabled: !can }),
        btn(t('fix.slide'), slideDates, '', { id: 'fix-slide', disabled: !can, title: t('fix.slide_hint') }),
        h('span', { class: 'hint' }, can ? t('fix.slide_hint') : t('fix.need_dates'))),
      sentLine('fix.sent')],
    offer && !busy && offerView(p, offer))
}
function offerView(p, offer) {
  // The AI wrote its summary before anything was counted: it is not shown over a result that is late.
  const f = chosen(offer), c = f.count, late = c.gap > 0
  return h('div', { class: 'offer' + (offer.stale ? ' stale' : '') },
    h('header', {},
      offer.stale ? h('p', { class: 'failed', role: 'alert' }, svg('alert', 15), h('span', {}, t('fix.stale')))
        : h('p', { class: 'turns', role: 'status' }, c.was && c.now && h('b', {}, t('fix.before_after', { was: dayText(c.was), now: dayText(c.now) })), c.gap != null && !late && gapChip(c.gap)),
      icoBtn('x', t('fix.close'), () => run(() => call('fix.close', { project: p.id })), { id: 'fix-close' })),
    late ? !offer.stale && h('p', { id: 'fix-late', class: 'failed', role: 'status' }, svg('alert', 15), h('span', {}, t('fix.still_late', { n: c.gap }))) : h('p', {}, offer.summary),
    h('ul', { class: 'changes' }, offer.changes.map((x) => h('li', { 'data-id': x.n },
      h('label', {},
        h('input', { type: 'checkbox', id: 'change-' + x.n, checked: f.on.has(x.n), disabled: offer.stale, 'aria-label': `${t('fix.include')}: ${x.text}`, onchange: (e) => choose(p, x.n, e.target.checked) }),
        h('span', {}, h('b', {}, x.text), h('span', { class: 'hint' }, x.why)))))),
    !offer.stale && [
      c.moved.length > 0 && h('div', {},
        h('button', { type: 'button', class: 'folder', id: 'fix-moves', 'aria-expanded': String(U.moves), onclick: () => { U.moves = !U.moves; paint('view') } }, svg(U.moves ? 'down' : 'right', 15), h('span', {}, t('fix.moves', { n: c.moved.length }))),
        U.moves && h('ul', { class: 'moves' }, c.moved.map((m) => h('li', { 'data-id': m.id ?? m.title }, h('span', {}, m.title), h('span', { class: 'num' }, h('span', { class: 'dim' }, spanText(...m.from)), ' → ', spanText(...m.to)))))),
      c.people.length > 0 && h('div', { class: 'loads' }, h('span', { class: 'hint' }, t('fix.people')), c.people.map((x) => h('span', { class: 'load' + (x.was === x.now ? '' : ' changed') }, h('span', {}, x.name || t('common.nobody')), h('span', { class: 'num' }, x.was === x.now ? daysText(x.now) : [h('span', { class: 'dim' }, daysText(x.was)), ' → ', h('b', {}, daysText(x.now))])))),
      h('div', { class: 'acts' }, h('span', { class: 'gap' }), btn(t('fix.apply'), () => applyFix(p), 'accent', { id: 'fix-apply' }))])
}
async function choose(p, n, on) {
  const f = U.fix
  on ? f.on.add(n) : f.on.delete(n)
  const mine = ++f.turn
  try {
    const count = await inLine(() => call('fix.count', { project: p.id, on: [...f.on] }))
    if (mine !== f.turn) return
    f.count = count
    paint('view')
  } catch (e) { sayError(e); await load() }
}
function startFix() {
  const sent = { project: S.project.id, say: U.fixSay.trim() }
  return run(() => call('fix.start', sent))
}
function slideDates() {
  const project = S.project.id
  return run(async () => { const r = await call('slide', { project }); if (S.job?.state === 'failed') await call('job.close'); return r }, t('fix.slid'))
}
function applyFix(p) {
  const on = [...U.fix.on]
  return run(async () => { const r = await call('fix.apply', { project: p.id, on }); U.moves = false; U.fixSay = ''; return r }, endSaid)
}
const endSaid = ({ was, now }) => !was || !now ? t('fix.applied') : t(was === now ? 'fix.same_end' : 'fix.ended', { was: dayText(was), now: dayText(now) })
/** From the line under the tabs: the proposal that is there, or a new one right away. */
async function fixFromBand() {
  const offer = S.project.offer
  showTab('status')
  whenDrawn(() => { byId('fix')?.scrollIntoView({ block: 'start' }); byId('fix-title')?.focus({ preventScroll: true }) })
  // Another project's work, or a plan being made, is said by the server: one thing at a time.
  if (!(offer && !offer.stale) && !(jobOf('fix')?.state === 'running' && same(S.job.project, S.project.id))) await startFix()
}

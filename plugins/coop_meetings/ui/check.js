// Matching: what a person has to settle, one record at a time, beside what the attendance comes to.
const CHECK = { id: null, open: null, shown: 30, memo: {}, asking: null }
STEPS.check = {
  load: (meeting) => call('check', { meeting }),
  draw(d) {
    if (CHECK.id !== U.id) Object.assign(CHECK, { id: U.id, open: null, shown: 30, memo: {}, asking: null })
    const x = d.tally
    if (!x.ready && x.why !== 'attend') return h('section', { class: 'card' }, empty(t(`tally.why_${x.why}`), btn(t(x.why === 'base' ? 'check.go_base' : 'check.go_members'), () => openStep(x.why === 'base' ? 'info' : 'members'), 'main', { id: 'go-missing' })))
    const shown = d.reviews.slice(0, CHECK.shown)
    const cards = []
    for (let i = 0; i < shown.length; i++) {
      const r = shown[i]
      if (!r.group) { cards.push(reviewCard(r)); continue }
      // Those of one holder stand together in the answer.
      const same = [r]
      while (shown[i + 1]?.group === r.group) same.push(shown[++i])
      cards.push(same.length > 1 ? h('div', { class: 'same' }, h('p', {}, t('check.group', r.holder)), same.map(reviewCard)) : reviewCard(r))
    }
    return h('div', { class: 'check' }, h('div', {},
      h('div', { class: 'line title' }, h('h2', {}, t('check.title'), ' ', h('span', { class: 'num' }, comma(d.reviews.length))), h('span', { class: 'gap' }), btn([svg('download', 14), t('check.export')], () => download('export', { what: 'review', meeting: U.id }), 's', { id: 'export-review' })),
      !x.ready && note('wait', t('tally.why_attend'), h('span', { class: 'gap' }), btn(t('check.go_attend'), () => openStep('records'), 's', { id: 'go-missing' })),
      d.reviews.length ? h('div', { class: 'reviews' }, cards) : x.ready && h('section', { class: 'card' }, empty(t('check.clear'))),
      d.reviews.length > CHECK.shown && btn(t('act.more'), () => { CHECK.shown += 30; redraw() }, 'quiet', { id: 'more-reviews' }),
      !d.reviews.length && x.ready && h('section', { class: 'card settled' }, h('header', {}, h('h2', {}, t('check.counted'))), peopleList(d.people)),
      d.settled.length > 0 && settledCard(d.settled)), sumCard(x, d.people))
  },
}
function settledCard(all) {
  const word = (s) => t(`choice.${s.choice}`, s.member ?? { no: '', name: '' }).trim()
  return h('section', { class: 'card settled' }, h('header', {}, h('h2', {}, t('check.settled'), ' ', h('span', { class: 'num dim' }, comma(all.length)))),
    h('ul', {}, all.slice(0, 200).map((s) => h('li', { 'data-id': `done-${s.target}-${s.id}` }, h('span', { class: 'who' }, h('b', {}, s.name, ' ', h('span', { class: 'dim num' }, s.no)), s.memo && h('span', { class: 'dim small' }, s.memo)), chip(word(s), ['reject', 'drop', 'guest', 'no_vote'].includes(s.choice) ? '' : 'ok'),
      !locked() && btn(t('check.again'), () => change(() => call('undecide', { meeting: U.id, target: s.target, id: s.id })), 's', { 'aria-label': `${t('check.again')}: ${s.name}` })))))
}
/** `holder` is set for those who are counted by a proxy. */
const peopleList = (people) => h('ul', { class: 'people' }, people.slice(0, 300).map((p) => h('li', {}, h('span', { class: 'num dim' }, p.no), ' ', p.name, p.holder && h('span', { class: 'dim small' }, ` · ${t('tally.by', { name: p.holder })}`))), people.length > 300 && h('li', { class: 'dim' }, `+${comma(people.length - 300)}`))
function sumCard(x, people) {
  const row = (label, value, cls = '') => h('div', { class: `r ${cls}` }, h('dt', {}, label), h('dd', { class: 'num' }, value))
  const n = (v) => t('tally.people', { n: v })
  const who = (by) => link(n(x[by]), () => { CHECK.open = CHECK.open === by ? null : by; redraw() }, { id: `who-${by}`, 'aria-expanded': CHECK.open === by, 'aria-label': `${t(`tally.who_${by}`)}: ${n(x[by])}` })
  return h('aside', { class: 'card sum' }, h('h2', {}, t('tally.title')),
    x.state === 'none' ? h('p', {}, t('tally.none')) : h('dl', {}, row(t('tally.voters'), n(x.voters)), x.need != null && row(t('tally.need'), n(x.need)), row(t('tally.direct'), who('direct')), CHECK.open === 'direct' && peopleList(people.filter((p) => p.by === 'direct')), row(t('tally.proxy'), who('proxy')), CHECK.open === 'proxy' && peopleList(people.filter((p) => p.by === 'proxy')), row(t('tally.sure'), n(x.sure), 'total'), x.open > 0 && row(t('tally.most'), n(x.most))),
    x.open > 0 ? h('p', { class: 'dim small' }, t('tally.left', { n: x.open })) : x.ready && tallyChip(x),
    x.no_joined > 0 && h('p', { class: 'dim small' }, t('tally.no_joined', { n: x.no_joined })), x.doubled > 0 && h('p', { class: 'dim small' }, t('tally.doubled', { n: x.doubled })))
}

// ---------- one record to settle ----------
const recBox = (title, ...lines) => h('div', { class: 'rec' }, h('h4', {}, title), lines.flat().filter(Boolean).map((x) => h('p', {}, x)))
function reviewCard(r) {
  const key = `${r.target}-${r.id}`
  const p = r.proxy
  const candidate = (c) => [c.no || t('check.no_number'), t(`member.${c.kind}`), c.joined ? t('check.joined', { date: fmtDate(c.joined) }) : t('check.no_joined'), !c.vote && t('check.no_vote')].filter(Boolean).join(' · ')
  const boxes = []
  if (r.target !== 'member') boxes.push(recBox(t('check.in_attend'), r.attends.length ? r.attends.map((a) => [[a.name, a.no, t(`record.${a.how}`), a.role === 'guest' && t('record.guest')].filter(Boolean).join(' · '), a.memo]).flat() : h('span', { class: 'dim' }, t('check.nothing'))))
  if (p) boxes.push(recBox(t('check.in_proxy'), [[p.principal, p.principal_no].filter(Boolean).join(' '), `${t('record.to', { name: p.holder })} · ${t(`record.${p.relation}`)}`].join(' · '), [t(p.paper ? 'record.paper' : 'record.no_paper'), p.given_date && fmtDate(p.given_date), fmtTime(p.given_time)].filter(Boolean).join(' · '), p.memo))
  if (r.candidates.length) boxes.push(recBox(t(r.target === 'member' ? 'check.in_member' : 'check.in_roster'), r.candidates.map(candidate)))
  const blocked = r.choices.filter((c) => c.blocked)
  const memo = CHECK.asking === key
  const press = (c) => {
    if (c.memo && !CHECK.memo[key]?.trim()) { CHECK.asking = key; redraw(); return byId(`memo-${key}`)?.focus() }
    decide(r, c, CHECK.memo[key] ?? '')
  }
  const word = (c) => t(`choice.${c.code === 'accept' && r.reasons.includes('no_paper') ? 'accept_paper' : c.code}`, c.member ?? {}).trim()
  return h('article', { class: 'review', 'data-id': key, id: `review-${key}`, tabindex: -1, 'aria-label': [r.name, r.no].filter(Boolean).join(' ') },
    h('header', {}, h('b', {}, r.name), h('span', { class: 'dim num' }, r.no || t('check.no_number')), r.reasons.map((x) => chip(t(`reason.${x}`), 'wait')), r.changed && chip(t('check.changed'), 'stop')),
    h('div', { class: `pair n${boxes.length}` }, boxes),
    !locked() && h('div', { class: 'decide' }, r.choices.map((c) => btn(word(c), () => press(c), 's', { 'data-choice': c.code, disabled: !!c.blocked }))),
    memo && field(t('check.memo_need'), input(CHECK.memo[key] ?? '', { id: `memo-${key}`, maxlength: 500, oninput: (e) => { CHECK.memo[key] = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) press(r.choices.find((c) => c.memo)) } })),
    blocked.length > 0 && h('ul', { class: 'dim small' }, blocked.map((c) => h('li', {}, `${word(c)}: ${t(`blocked.${c.blocked}`, { name: c.blocked_by ?? '' })}`))))
}
async function decide(r, c, memo) {
  const key = `${r.target}-${r.id}`
  const at = D.reviews.findIndex((x) => x.target === r.target && x.id === r.id)
  const next = D.reviews[at + 1] ?? D.reviews[at - 1]
  const out = await change(() => call('decide', { meeting: U.id, target: r.target, id: r.id, choice: c.code, member: c.member?.id, memo, seen: r.seen }), { said: t('said.decided', { name: r.name, choice: t(`choice.${c.code}`, c.member ?? {}).trim() }) })
  if (!out) return
  if (out.changed) return say(t('check.changed_say'))
  delete CHECK.memo[key]
  CHECK.asking = null
  const box = next && byId(`review-${next.target}-${next.id}`)
  box?.focus({ preventScroll: true })
  box?.scrollIntoView({ block: 'nearest' })
}

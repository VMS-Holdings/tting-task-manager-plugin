// One stay aboard: the box at the right that shows and changes it, and the window that chooses who comes next.
const earlier = (a, b) => (a && a < b ? a : b)
const checkList = (check) => h('ul', { class: 'papers' }, check.items.map((i) => h('li', {}, h('span', {}, i.type), h('span', { class: 'num hint' }, d(i.expires)), h('span', { class: 'tag ' + (i.state === 'ok' ? 'green' : i.state === 'during' ? 'amber' : 'red') }, t('check.' + i.state)))))
/** What a row holds now, for the fields someone else changed. */
const FIELD = { on: 'col.on', due: 'col.due', off: 'col.off', person_id: 'col.next', status: 'col.status', next: 'col.next', rank: 'col.rank', vessel_id: 'col.vessel' }
const nowOf = ({ now, fields }) => (now ? (fields?.length ? fields : ['on', 'due']).filter((f) => FIELD[f]).map((f) => [t(FIELD[f]), { person_id: now.name, vessel_id: now.vessel, rank: now.rank && rankFull(now.rank), status: now.status && t('stint.' + now.status), next: now.next && `${now.next.name} · ${d(now.next.on)}` }[f] ?? d(now[f])]) : [])
/** Trying again cannot help when the seat has been taken or the stay is over. */
const canRetry = (clash) => !clash.fields?.some((f) => f === 'next' || f === 'status')

// ---------- the box at the right ----------
async function openStint(id) {
  if (!await leaveSide()) return
  let X
  try { X = await call('stint', { id }) } catch (e) { tellPlace(); return sayError(e) }
  const E = { doing: null, busy: false }
  const start = (doing) => {
    Object.assign(E, { doing, errors: {}, clash: null, on: X.on, due: X.due, date: doing === 'on' ? earlier(X.on, S.today) : earlier(X.due, S.today) })
    drawSide()
    byId(doing === 'edit' ? 'stint-in-due' : doing ? 'stint-date' : 'side')?.focus()
  }
  const send = async (method, args, done) => {
    if (E.busy) return
    Object.assign(E, { busy: true, errors: {}, clash: null })
    drawSide()
    let r = {}
    try { r = await call(method, { id, rev: X.rev, ...args }) } catch (e) { sayError(e) }
    E.busy = false
    if (r.ok) {
      E.doing = null
      savedLine(t(done), r.undo)
      if (method === 'next.clear') closeSide()
      return reread()
    }
    if (r.conflict) E.clash = { ...r.conflict, again: () => { X.rev = r.conflict.now.rev; send(method, args, done) } }
    E.errors = r.errors ?? {}
    drawSide()
  }
  const commit = () => {
    if (E.doing !== 'edit') return send('stint.' + E.doing, { date: E.date }, E.doing === 'on' ? 'stint.turned_on' : 'stint.turned_off')
    const changes = Object.fromEntries(['on', 'due'].filter((k) => E[k] !== X[k]).map((k) => [k, E[k]]))
    return Object.keys(changes).length ? send('stint.save', changes, 'common.saved') : start(null)
  }
  const carry = async () => {
    try {
      const { groups } = await call('carry.list', { vessel: X.vessel_id })
      const group = groups.find((g) => g.items.some((i) => i.stint_id === X.next.id))
      group ? openCarry(group) : start('off')
    } catch (e) { sayError(e) }
  }
  const fact = (label, value) => [h('dt', {}, t(label)), h('dd', {}, value || '–')]
  const day = (key) => (E.doing === 'edit' ? [dateBox(E[key], (v) => { E[key] = v }, { id: 'stint-in-' + key, 'aria-label': t('col.' + key), 'aria-invalid': E.errors[key] ? 'true' : null }), errorLine(E.errors[key])] : d(X[key]))
  const seat = () => ({ ...X, stint: X })
  openSide('stint' + id, () => ({
    title: [X.name, ' ', h('span', { class: 'hint' }, rankName(X))],
    body: [
      E.clash && conflictBox(E.clash, nowOf(E.clash), { reopen: () => { E.doing = null; openStint(id) }, mine: canRetry(E.clash) && E.clash.again }),
      h('section', { class: 'set' }, h('span', { class: 'tag ' + (X.status === 'aboard' ? 'sea' : X.status === 'planned' ? 'green' : '') }, t('stint.' + X.status)), X.late > 0 && h('span', { class: 'tag red' }, t('board.late', { n: X.late })), h('span', { class: 'gap' }), X.status !== 'done' && !E.doing && link(t('common.edit'), () => start('edit'), { id: 'stint-edit' })),
      h('section', {}, h('dl', { class: 'facts' }, fact('col.vessel', X.vessel), fact('col.agency', X.agency), fact('col.on', day('on')), fact(X.off ? 'col.off' : 'col.due', X.off ? d(X.off) : day('due')), fact('stint.contract_end', d(X.contract_end)), fact('col.days', X.days == null ? null : t('common.days', { n: X.days })))),
      h('section', {}, h('h3', {}, t('stint.follower')), h('div', { class: 'set' }, X.next ? h('span', { class: 'num' }, h('span', { class: 'strong' }, X.next.name), ` · ${d(X.next.on)}`) : h('span', { class: 'hint' }, t('chart.no_next')), X.next?.gap > 0 && h('span', { class: 'tag amber' }, t('board.gap', { n: X.next.gap })), h('span', { class: 'gap' }), X.status === 'aboard' && link(X.next ? t('common.edit') : t('pick.title', { rank: rankName(X) }), () => openPick(seat()), { id: 'stint-next' }))),
      X.check && h('section', {}, h('h3', {}, t('stint.papers')), checkList(X.check)),
    ],
    foot: E.doing ? h('div', { class: 'act' },
      E.doing === 'off' && h('p', { class: 'hint' }, t('stint.off_alone')),
      E.doing !== 'edit' && h('label', {}, h('span', { class: 'hint' }, t('stint.date')), dateBox(E.date, (v) => { E.date = v }, { id: 'stint-date', max: S.today, 'aria-invalid': E.errors.date ? 'true' : null })),
      Object.entries(E.errors).filter(([k]) => E.doing !== 'edit' || !['on', 'due'].includes(k)).map(([, error]) => errorLine(error)),
      h('div', { class: 'set' }, h('span', { class: 'gap' }), btn(t('common.cancel'), () => start(null), 'quiet'), btn([E.busy && spin(), t(E.doing === 'edit' ? 'common.save' : 'stint.turn_' + E.doing)], commit, 'accent', { id: 'stint-do', disabled: E.busy || E.clash?.gone })))
      : [X.person_id && btn(t('stint.person'), () => go('people', { id: X.person_id }), 'quiet'), h('span', { class: 'gap' }),
        X.status === 'planned' && [btn(t('stint.clear'), () => send('next.clear', {}, 'stint.cleared'), 'danger', { id: 'stint-clear', disabled: E.busy }), btn(t('stint.turn_on'), () => start('on'), X.on <= S.today ? 'accent' : '', { id: 'stint-on' })],
        X.status === 'aboard' && [btn(t('stint.turn_off'), () => start('off'), '', { id: 'stint-off' }), X.next && btn(t('carry.title'), carry, X.next.on <= S.today ? 'accent' : '', { id: 'stint-carry' })]],
  }), {
    dirty: () => E.doing === 'edit' && (E.on !== X.on || E.due !== X.due),
    reload: async () => {
      if (E.doing || E.busy) return
      const mine = U.side
      let now
      try { now = await call('stint', { id }) } catch (e) { return E.doing || sideLost(mine, e) }
      if (U.side !== mine || E.doing) return
      X = now
      mine.quiet = false
      drawSide()
    },
  })
}

// ---------- choosing who follows ----------
async function chooseNext(id) {
  try { const X = await call('stint', { id }); openPick({ ...X, stint: X }) } catch (e) { sayError(e) }
}
/** Puts somebody aboard: starts from an empty seat, of the rank of `who` when it is about one person. `later`: for their next ship. */
async function openBoarding(who = null, vessel = null, later = false) {
  if (!S.vessels.some((v) => v.total > 0)) return openVessels()
  try {
    const { rows } = await call('board', { vessel, rank: null })
    const now = who && rows.find((r) => r.stint?.person_id === who.id)?.stint
    if (now && !now.end) { say(t('pick.due_first'), { ms: 6000 }); return openStint(now.id) }
    const end = now?.end
    const from = later && end > S.today ? end : S.today
    const mine = who ? rows.filter((r) => r.rank === who.rank) : rows
    const at = mine.find((r) => !r.stint && !r.next) ?? mine.find((r) => !r.next && r.stint?.end && r.stint.end <= from) ?? mine[0] ?? rows[0]
    openPick({ vessel_id: at.vessel_id, rank: at.rank, seat: at.seat, seats: at.seats, free: true, person: who?.id, from, now: !later })
  } catch (e) { sayError(e) }
}
/** `seat`: a row of the list. With `free` the seat can be chosen here too. */
function openPick(seat) {
  const { free = false } = seat
  const at = { ...seat }
  const shipOf = () => S.vessels.find((v) => v.id === at.vessel_id)
  const ranks = () => S.ranks.filter((r) => shipOf().seats[r.id] > 0)
  const seatIn = (rank) => Object.assign(at, { rank, seat: 1, seats: shipOf().seats[rank] })
  const last = seat.stint, next = seat.next
  const P = { on: seat.from ?? next?.on ?? (last?.due > S.today ? last.due : S.today), due: next?.due ?? null, person: next?.person_id ?? seat.person ?? null, any: free, now: free && seat.now, open: null, rows: null, errors: {}, warnings: null, clash: null, busy: false }
  const first = JSON.stringify([P.on, P.due, P.person, at.rank, at.seat, at.vessel_id])
  let turn = 0
  const look = async () => {
    const mine = ++turn
    if (!P.on) return paint()
    try {
      const c = await call('candidates', { vessel_id: at.vessel_id, rank: at.rank, seat: at.seat, on: P.on, due: P.due, any_rank: P.any, except: next?.id ?? null })
      if (mine !== turn) return
      // The person already planned may have papers that ran out: show everybody rather than lose them.
      if (P.rows === null && P.person && !P.any && !c.rows.some((x) => x.person_id === P.person)) { P.any = true; P.rows = []; return look() }
      P.rows = c.rows
      if (!c.rows.some((x) => x.person_id === P.person)) P.person = null
    } catch (e) { if (mine !== turn) return; P.rows ??= []; sayError(e) }
    paint()
  }
  const soon = later(look, 300)
  /** Any change makes what the last try said out of date. */
  const set = (o, again = soon) => { Object.assign(P, { errors: {}, warnings: null }, o); paint(); again?.() }
  const place = (o) => { Object.assign(at, o); P.rows = null; drawPlace(); set({}, look) }

  const save = async () => {
    const clearing = !P.on
    const who = { vessel_id: at.vessel_id, rank: at.rank, seat: at.seat, person_id: P.person, on: P.on, due: P.due, ...(P.warnings && { force: true }) }
    P.busy = true
    paint()
    let r = {}
    try {
      r = clearing ? await call('next.clear', { id: next.id, rev: next.rev })
        : P.now ? await call('stint.add', who) : await call('next.set', { ...who, stint_id: last?.id ?? null, rev: last?.rev ?? null, next_id: next?.id ?? null, next_rev: next?.rev ?? null })
    } catch (e) { sayError(e) }
    P.busy = false
    if (r.ok) {
      win.close(true)
      savedLine(clearing ? t('stint.cleared') : P.now ? t('common.saved') : t('pick.saved') + (r.gap > 0 ? '. ' + t('pick.gap', { n: r.gap }) : ''), r.undo)
      return reread()
    }
    Object.assign(P, { errors: r.errors ?? {}, warnings: r.warnings ?? null, clash: r.conflict ?? null })
    paint()
  }
  const again = () => {
    const { now } = P.clash
    if (now.id === next?.id) next.rev = now.rev
    else if (last) last.rev = now.rev
    P.clash = null
    save()
  }
  const reopen = async () => {
    try {
      const { rows } = await call('board', { vessel: at.vessel_id, rank: at.rank })
      win.close(true)
      const row = rows.find((x) => x.vessel_id === at.vessel_id && x.rank === at.rank && x.seat === at.seat)
      if (row) openPick(row)
      reread()
    } catch (e) { sayError(e) }
  }

  const top = h('div'), where = h('div', { class: 'fields' }), underOn = h('div', { class: 'note' }), underDue = h('div', { class: 'note' }), list = h('div', { class: 'list' }), wrong = h('div'), foot = h('div', { class: 'set' })
  const onBox = dateBox(P.on, (v) => set({ on: v }), { id: 'pick-on' }), dueBox = dateBox(P.due, (v) => set({ due: v }), { id: 'pick-due' })
  const onLabel = h('span', { class: 'hint' })
  const drawPlace = () => free && keepFocus(where, () => where.replaceChildren(
    h('label', {}, h('span', { class: 'hint' }, t('filter.vessel')), select(at.vessel_id, S.vessels.filter((v) => v.total > 0).map((v) => [v.id, v.name]), (v) => { at.vessel_id = Number(v); seatIn((ranks().find((r) => r.id === at.rank) ?? ranks()[0]).id); place({}) }, { id: 'pick-ship' })),
    h('label', {}, h('span', { class: 'hint' }, t('col.rank')), select(at.rank, ranks().map((r) => [r.id, rankFull(r.id)]), (v) => { seatIn(v); place({}) }, { id: 'pick-seat-rank' })),
    ...(at.seats > 1 ? [h('label', {}, h('span', { class: 'hint' }, t('pick.seat')), select(at.seat, Array.from({ length: at.seats }, (_, i) => [i + 1, String(i + 1)]), (v) => place({ seat: Number(v) }), { id: 'pick-seat' }))] : [])))
  const fill = (node, ...kids) => node.replaceChildren(...kids.flat(Infinity).filter(Boolean))
  function paint() {
    const chosen = P.rows?.find((x) => x.person_id === P.person)
    const gap = last?.due && last.due >= S.today && P.on > last.due ? Math.round((ms(P.on) - ms(last.due)) / 864e5) : 0
    keepFocus(win.box, () => {
      fill(top, P.clash && conflictBox(P.clash, nowOf(P.clash), { reopen, mine: canRetry(P.clash) && again }))
      fill(onLabel, t(P.now ? 'col.on' : 'col.next_on'))
      onBox.setAttribute('aria-invalid', String(!!P.errors.on))
      dueBox.setAttribute('aria-invalid', String(!!P.errors.due))
      fill(underOn, errorLine(P.errors.on) || gap > 0 && h('p', { class: 'hint amber' }, t('pick.gap', { n: gap })))
      fill(underDue, errorLine(P.errors.due) || chosen?.contract_end && chosen.contract_end !== P.due && chosen.contract_end > P.on && link(t('pick.contract', { date: d(chosen.contract_end) }), () => { dueBox.value = chosen.contract_end; dueBox.classList.remove('blank'); set({ due: chosen.contract_end }) }, { class: 'link hint', id: 'pick-contract' }))
      const scroll = list.querySelector('.sheet')?.scrollTop ?? 0
      fill(list, !P.rows ? h('p', { class: 'none' }, spin()) : !P.rows.length ? h('p', { class: 'none' }, t(P.any ? 'person.nobody' : 'pick.nobody')) : candidateTable(P, at, paint, set))
      list.querySelector('.sheet')?.scrollTo(0, scroll)
      const others = Object.entries(P.errors).filter(([k]) => k !== 'on' && k !== 'due')
      fill(wrong, P.warnings ? h('div', { class: 'warned', role: 'alert' }, P.warnings.map((w) => h('p', {}, svg('alert', 14), told(w)))) : others.length > 0 && h('div', { class: 'warned red', role: 'alert' }, others.map(([, error]) => h('p', {}, svg('alert', 14), told(error)))))
      const clearing = !P.on && !!next
      if (P.clash?.gone) return fill(foot, h('span', { class: 'gap' }), btn(t('common.close'), () => win.close(true)))
      fill(foot, next && !clearing && btn(t('pick.clear'), () => { P.on = null; save() }, 'danger', { id: 'pick-clear', disabled: P.busy }), h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'),
        btn([P.busy && spin(), t(clearing ? 'pick.clear' : P.warnings ? 'pick.force' : P.now ? 'board.add' : last ? 'pick.save' : 'pick.save_vacant')], save, clearing ? 'danger' : 'accent', { id: 'pick-save', disabled: P.busy || (!clearing && (!P.person || !P.on)) }))
    })
  }
  const win = openWin({
    title: () => free ? t('board.add') : t(last ? 'pick.title' : 'pick.title_vacant', { rank: rankName(at) }), w: 600, cls: 'pick',
    dirty: () => JSON.stringify([P.on, P.due, P.person, at.rank, at.seat, at.vessel_id]) !== first, again: () => { drawPlace(); paint() },
    make: () => ({
      body: [top, !free && h('p', { class: 'hint' }, at.vessel, last && ` · ${t('pick.before', { name: last.name, on: d(last.on) })}`), free && where,
        h('div', { class: 'fields' }, h('div', {}, h('label', {}, onLabel, onBox), underOn), h('div', {}, h('label', {}, h('span', { class: 'hint' }, t('col.due')), dueBox), underDue),
          h('div', { class: 'ticks' }, !last && !next && h('label', {}, h('input', { type: 'checkbox', id: 'pick-now', checked: P.now, onchange: (e) => { const now = e.target.checked; byId('pick-any').checked = now || P.any; set({ now, any: now || P.any }, look) } }), t('pick.now_aboard')),
            h('label', {}, h('input', { type: 'checkbox', id: 'pick-any', checked: P.any, onchange: (e) => set({ any: e.target.checked }, look) }), t('pick.any')))),
        list, wrong],
      foot,
    }),
  })
  drawPlace()
  look()
  paint()
}
const candidateTable = (P, at, paint, set) => sheet([{ w: 6, label: '' }, { w: 29, label: t('col.name') }, { w: 17, label: t('col.agency') }, { w: 18, label: t('col.rest'), cls: 'end' }, { w: 30, label: t('stint.papers') }],
  P.rows.flatMap((c) => [h('tr', { class: 'go' + (P.person === c.person_id ? ' on' : ''), tabindex: 0, 'data-person': c.person_id, 'data-id': c.person_id, 'aria-selected': String(P.person === c.person_id), onclick: () => set({ person: c.person_id }, null) },
    td('mid', h('input', { type: 'radio', name: 'who', checked: P.person === c.person_id, tabindex: -1, 'aria-label': c.name })), h('td', { title: c.name }, h('span', { class: 'strong' }, c.name), c.rank !== at.rank && h('span', { class: 'hint' }, ' ' + rankName({ rank: c.rank }))), cutTd('', c.agency), td('end num', c.rest_days == null ? h('span', { class: 'hint' }, t('pick.never')) : t('common.days', { n: c.rest_days })),
    td('', checkTag(c.check, { type: 'button', 'aria-expanded': String(P.open === c.person_id), onclick: (e) => { e.stopPropagation(); P.open = P.open === c.person_id ? null : c.person_id; paint() } }))),
  P.open === c.person_id ? h('tr', { class: 'more' }, h('td', { colspan: 5 }, checkList(c.check))) : c.check.level === 'bad' && h('tr', { class: 'lack' }, h('td'), h('td', { colspan: 4 }, lacking(c.check)))].filter(Boolean)))
/** `Passport, Medical: Missing`, for each way a paper can keep somebody ashore. */
const lacking = (check) => ['none', 'before'].map((state) => [state, check.items.filter((i) => i.state === state).map((i) => i.type)]).filter(([, all]) => all.length).map(([state, all]) => `${all.join(', ')}: ${t('check.' + state)}`).join(' · ')

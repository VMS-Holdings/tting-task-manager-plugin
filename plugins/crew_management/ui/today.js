// Today: four numbers, what to take care of, how the ships are manned, the next changes and what runs out.
const TILE_PICTURES = {
  aboard: '<circle cx="15" cy="9" r="5" fill="var(--b0)"/><path d="M5 27c0-7 4-11 10-11s10 4 10 11z" fill="var(--sea)"/>',
  rotate: '<rect x="2" y="7" width="14" height="7" fill="var(--b6)"/><rect x="14" y="16" width="14" height="7" fill="var(--b5)"/><path d="M19 10h6v4M11 20H5v-4" stroke="var(--ink2)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>',
  vacant: '<rect x="4" y="5" width="22" height="20" rx="3" stroke="var(--amber)" stroke-width="1.8" stroke-dasharray="4 3"/><path d="M15 11v8M11 15h8" stroke="var(--amber)" stroke-width="1.8" stroke-linecap="round"/>',
  expiring: '<rect x="5" y="3" width="17" height="23" rx="2" fill="var(--b4)"/><path d="M9 9h9M9 13h9M9 17h5" stroke="var(--bar-ink)" stroke-width="1.6"/><circle cx="21" cy="22" r="6.5" fill="var(--red)"/><path d="M21 18.5V22l2.3 1.4" stroke="var(--panel)" stroke-width="1.6" stroke-linecap="round"/>',
}
VIEWS.today = {
  load: () => call('today'),
  draw(T) {
    const n = T.numbers
    const tile = (key, value, to, cls = '', note = null) => h('button', { class: 'tile ' + (value ? cls : ''), type: 'button', id: 'tile-' + key, onclick: to }, picture(30, 30, TILE_PICTURES[key]), h('span', { class: 'cut' }, h('span', { class: 'top' }, h('b', { class: 'num' }, comma(value)), note), h('span', { class: 'what' }, t('today.' + key))))
    return h('div', { class: 'day' },
      h('div', { class: 'tiles' },
        tile('expiring', n.expiring, () => go('certs', { mode: 'list', filter: { within: '1' } }), 'red'),
        tile('vacant', n.vacant, () => go('rotation', { mode: 'list', vessel: null, rank: null }), 'amber'),
        tile('rotate', n.rotate, () => go('rotation', { mode: 'list', vessel: null, rank: null }), '', n.alone > 0 && h('span', { class: 'tag amber' }, t('today.alone', { n: n.alone }))),
        tile('aboard', n.aboard, () => go('people', { status: 'aboard' }))),
      h('div', { class: 'col' }, todoPanel(T.todo, n.vacant), shipsPanel(T.vessels)),
      h('div', { class: 'col' }, expiringPanel(T.expiring), upcomingPanel(T.upcoming, T.alone)))
  },
}
const clock = (at) => new Intl.DateTimeFormat(lang, { hour: 'numeric', minute: '2-digit' }).format(at)
function todoPanel(todo, vacant) {
  const some = todo.items.length > 0
  return h('section', { class: 'panel grow', id: 'todo' },
    h('header', {}, h('h2', {}, t('todo.title')), some && h('span', { class: 'hint cut' }, todo.by === 'model' ? t('todo.sorted', { time: clock(todo.at) }) : t('todo.by_rules')), h('span', { class: 'gap' }),
      some && btn([U.sorting ? spin() : svg('spark', 14), t(U.sorting ? 'todo.sorting' : 'todo.sort')], sortTodo, 'small', { id: 'todo-sort', disabled: U.sorting })),
    some
      ? h('div', { class: 'rows' }, todo.items.map((x) => h('div', { class: 'line go' + (x.done ? ' done' : ''), 'data-id': x.key },
        h('input', { type: 'checkbox', checked: x.done, 'aria-label': t('todo.done', { name: x.name }), onchange: (e) => run(() => call('todo.done', { key: x.key, done: e.target.checked })) }),
        h('button', { class: 'open', type: 'button', onclick: () => openTodo(x) },
          h('span', { class: 'tag ' + urgency(x.left) }, x.left == null ? '–' : daysLeft(x.left)),
          h('span', { class: 'cut' }, h('span', { class: 'strong' }, x.name), ' ', h('span', { class: 'hint' }, rankShort(x)), '  ', x.text ?? t('todo.act.' + x.act, { type: x.type ?? '' }))))))
      : vacant > 0 ? emptySeats(vacant) : h('p', { class: 'none' }, t('todo.nothing')))
}
/** Ships without anybody aboard: what comes first is the crew. */
const emptySeats = (n) => h('div', { class: 'first' }, h('p', {}, t(S.counts.people ? 'todo.vacant' : 'todo.vacant_new', { n })),
  h('div', { class: 'set' }, S.counts.people ? btn(t('board.add'), () => openBoarding(), 'accent', { id: 'todo-board' }) : [btn(t('read.title'), () => openRead(), 'accent', { id: 'todo-read' }), btn(t('person.add'), () => newPerson(), '', { id: 'todo-person' })]))
const openTodo = (x) => (x.act === 'set_next' ? chooseNext(x.stint_id) : x.cert_id ? openCert(x.cert_id) : openStint(x.stint_id))
async function sortTodo() {
  U.sorting = true
  await reread()
  try { if ((await call('todo.make')).failed) say(t('todo.no_answer'), { ms: 6000 }) } catch (e) { sayError(e) }
  U.sorting = false
  await reread()
}
const shipsPanel = (vessels) => h('section', { class: 'panel ships', id: 'ships' },
  h('header', {}, h('h2', {}, t('ships.title')), h('span', { class: 'gap' }), link(t('ships.edit'), () => openVessels(), { class: 'link', id: 'ships-edit' })),
  h('div', { class: 'rows' }, vessels.map((v) => h('button', { class: 'line', type: 'button', 'data-id': v.id, onclick: () => go('rotation', { mode: 'list', vessel: v.id, rank: null }) },
    v.total ? shipPicture(v.cells) : null,
    h('span', { class: 'cut', style: 'flex:1' }, h('span', { class: 'strong' }, v.name), h('br'), v.total
      ? h('span', { class: 'hint num' }, t('ships.manned', { n: v.aboard, total: v.total }), v.vacant > 0 && h('span', { class: 'amber strong' }, ' · ' + t('ships.vacant', { n: v.vacant })))
      : h('span', { class: 'hint' }, t('ships.no_seats'))),
    h('span', { class: 'hint num', style: 'text-align:right' }, v.next ? [t('ships.next'), h('br'), `${d(v.next.on)} · ${t('common.people', { n: v.next.n })}`] : t('ships.no_next'))))))
const expiringPanel = (rows) => h('section', { class: 'panel', id: 'expiring' },
  h('header', {}, h('h2', {}, t('expiring.title')), h('span', { class: 'gap' }), link(t('common.see_all'), () => go('certs', { mode: 'list', filter: { within: '1' } }), { class: 'link' })),
  rows.length ? h('div', { class: 'rows' }, rows.map((c) => h('button', { class: 'line', type: 'button', 'data-id': c.id, onclick: () => openCert(c.id) },
    h('span', { class: 'strong cut', style: 'width:92px;flex:none' }, c.name), h('span', { class: 'cut', style: 'flex:1' }, c.type),
    h('span', { class: 'num strong ' + urgency(c.left), title: d(c.expires) }, daysLeft(c.left))))) : h('p', { class: 'none' }, t('expiring.nothing')))
/** The planned changes, and between them who leaves with nobody to follow. */
const upcomingPanel = (groups, alone) => h('section', { class: 'panel grow', id: 'upcoming' },
  h('header', {}, h('h2', {}, t('upcoming.title'))),
  groups.length + alone.length ? h('div', { class: 'rows' }, [...groups, ...alone.map((g) => ({ ...g, alone: true }))].sort((a, b) => ms(a.on) - ms(b.on)).map((g) => h('div', { class: 'line', style: 'min-height:44px', 'data-id': `${g.alone ? 'alone' : 'change'}-${g.vessel_id}-${g.on}` },
    h('span', { class: 'cut', style: 'flex:1' }, h('span', { class: 'strong' }, g.vessel), h('br'), h('span', { class: 'hint num' }, `${d(g.on)} · `, g.alone ? h('span', { class: 'amber strong' }, t('today.alone', { n: g.n })) : t('common.people', { n: g.n }), ` · ${daysLeft(g.left)}`)),
    g.alone ? btn(t('upcoming.choose'), () => (g.n > 1 ? go('rotation', { mode: 'list', vessel: g.vessel_id, rank: null }) : chooseNext(g.stint_id)), 'small', { 'data-alone': g.stint_id }) : btn(t('carry.title'), () => openCarry(g), 'small' + (g.left <= 0 ? ' accent' : ''), { 'data-carry': g.vessel_id })))) : h('p', { class: 'none' }, t('upcoming.nothing')))

const firstScreen = () => h('div', { class: 'first' }, seaPicture(), h('h1', {}, t('first.title')), h('p', {}, t('first.body')),
  h('div', { class: 'set' }, btn(t('sample.load'), loadSample, 'accent', { id: 'load-sample' }), btn(t('read.title'), () => openRead(), '', { id: 'first-read' }), btn(t('first.by_hand'), () => openVessels(), '', { id: 'first-hand' })))

// ---------- the change itself: these get off, those get on ----------
function openCarry(group) {
  const G = { date: earlier(group.on, S.today), items: group.items.map((x) => ({ ...x, pick: !x.blocked })), errors: {}, changed: false, busy: false }
  const first = G.date
  const chosen = () => G.items.filter((x) => x.pick)
  const save = async () => {
    Object.assign(G, { busy: true, errors: {}, changed: false })
    win.draw()
    let r = {}
    try { r = await call('carry.out', { date: G.date, items: chosen().map((x) => ({ stint_id: x.stint_id, rev: x.rev, prev_rev: x.off?.rev ?? null })) }) } catch (e) { sayError(e) }
    G.busy = false
    if (r.ok) {
      const n = chosen().length
      win.close(true)
      savedLine(t('carry.done', { n }), r.undo)
      return reread()
    }
    G.errors = r.errors ?? {}
    if (r.changed) await catchUp(r.changed)
    win.draw()
  }
  /** The marked rows take what is stored now; one that is no longer planned for this day cannot be ticked. */
  const catchUp = async (ids) => {
    G.changed = true
    try {
      const now = (await call('carry.list', { vessel: group.vessel_id })).groups.flatMap((g) => g.items.map((x) => ({ ...x, day: g.on })))
      G.items = G.items.map((x) => {
        if (!ids.includes(x.stint_id)) return x
        const fresh = now.find((y) => y.stint_id === x.stint_id && y.day === group.on)
        return fresh ? { ...fresh, pick: x.pick && !fresh.blocked, marked: true } : { ...x, pick: false, marked: true, gone: true }
      })
    } catch (e) { sayError(e) }
  }
  const row = (x) => {
    const shut = !!x.blocked || x.gone
    const tick = (on) => { x.pick = on; win.draw() }
    const id = 'carry-' + x.stint_id
    const cell = (cls, ...kids) => td(cls, h('label', { for: id }, ...kids))
    return h('tr', { class: (shut ? 'shut' : 'go') + (x.marked ? ' marked' : ''), 'data-carry-row': x.stint_id, 'data-id': x.stint_id },
      cell('mid', h('input', { type: 'checkbox', id, checked: x.pick, disabled: shut || G.busy, 'aria-label': t('carry.include', { rank: rankName(x) }), onchange: (e) => tick(e.target.checked) })),
      cell('', h('span', { title: rankFull(x.rank) }, rankName(x))),
      cell('two', x.off ? [h('div', { class: 'cut strong' }, x.off.name), h('div', { class: 'cut hint num' }, `${t('col.on')} ${d(x.off.on)}`)] : h('span', { class: 'hint' }, t('carry.nobody_off'))),
      cell('mid arrow', svg('right', 14)),
      cell('two', h('div', { class: 'cut strong' }, x.on.name), x.marked ? h('div', { class: 'wrong' }, t('conflict.title')) : x.blocked ? h('div', { class: 'wrong' }, t('carry.blocked', { vessel: x.blocked.vessel ?? x.blocked })) : h('div', { class: 'cut hint num' }, [x.on.agency, x.on.due && `${t('col.due')} ${d(x.on.due)}`].filter(Boolean).join(' · '))))
  }
  const win = openWin({
    title: () => t('carry.title'), w: 640, cls: 'carry', dirty: () => G.date !== first || G.items.some((x) => !x.pick && !x.blocked && !x.gone),
    make: () => ({
      body: [
        G.changed && h('p', { class: 'warned red', role: 'alert' }, svg('alert', 14), t('plan.changed')),
        h('div', { class: 'fields' }, h('div', { class: 'where' }, h('p', { class: 'strong' }, group.vessel), h('p', { class: 'hint num' }, `${t('col.next_on')} ${d(group.on)} · ${daysLeft(group.left)}`)),
          h('div', {}, h('label', {}, h('span', { class: 'hint' }, t('carry.date')), dateBox(G.date, (v) => { G.date = v; byId('carry-do').disabled = !v || !chosen().length }, { id: 'carry-date', max: S.today, disabled: G.busy, 'aria-invalid': G.errors.date ? 'true' : null })), errorLine(G.errors.date))),
        sheet([{ w: 42, label: '', cls: 'mid' }, { w: 100, label: t('col.rank') }, { label: t('carry.off') }, { w: 41, label: '' }, { label: t('carry.on') }], G.items.map(row), { cls: 'fit' }),
        Object.entries(G.errors).filter(([k]) => k !== 'date').map(([, error]) => errorLine(error)),
        h('p', { class: 'hint' }, t('carry.body')),
      ],
      foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn([G.busy && spin(), t('carry.do', { n: chosen().length })], save, 'accent', { id: 'carry-do', disabled: G.busy || !G.date || !chosen().length })],
    }),
  })
}

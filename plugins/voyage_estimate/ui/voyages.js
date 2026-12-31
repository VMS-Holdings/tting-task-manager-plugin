// The voyages: the list, and one voyage as its legs, its result against the estimate and the moments kept of it.

// ---------- a window that holds what is typed until it is saved ----------
/** The moment a person means by `2027-01-07T08:00` in a time zone. The server reads the text itself; this only shows it again. */
function momentOf(text, tz) {
  if (text == null || typeof text === 'number') return text
  if (text.endsWith('Z')) return Date.parse(text)
  const wall = Date.parse(`${text}Z`), shift = (at) => { const p = parts(at, tz); return Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute) - at }
  return wall - shift(wall - shift(wall))
}
/** `was` as it was when the window opened, `now` as it is typed. Paths are those of the body. */
function draft(start) {
  const was = structuredClone(start), now = structuredClone(start), texts = new Map(), touched = new Set(), asked = new Map()
  const write = (root, path, v) => {
    const keys = path.split('/'), last = keys.pop()
    const box = keys.reduce((o, k) => { if (Array.isArray(o)) return o.find((x) => x.id === k); o[k] ??= {}; return o[k] }, root)
    box[last] = v
  }
  const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)
  const d = {
    now,
    get: (path) => at_(now, path),
    put(path, v, text = null) { write(now, path, v); touched.add(path); text ? texts.set(path, text) : texts.delete(path); if (asked.has(path)) { write(was, path, asked.get(path)); asked.delete(path) } },
    sets: () => [...touched].filter((p) => !same(at_(now, p), at_(was, p))).map((path) => ({ path, old: at_(was, path), new: texts.get(path) ?? at_(now, path) })),
    dirty: () => d.sets().length > 0,
    /** Asks about each cell somebody else changed, at the cell itself. */
    clash(list) { const bare = (x) => x && typeof x === 'object' ? x.v : x; for (const c of list) { asked.set(c.path, c.now); CLASH.set(c.path, { now: bare(c.now), mine: bare(at_(now, c.path)) }) } },
    /** The person kept what the other one wrote. */
    settle() { let any = false; for (const [path, v] of [...asked]) if (!CLASH.has(path)) { write(was, path, v); write(now, path, v); texts.delete(path); asked.delete(path); any = true } return any },
    drop() { for (const path of asked.keys()) CLASH.delete(path) },
  }
  return d
}
/** A cell of a draft; `year` is a number that is written without a separator. It draws only itself again, so that the press that left it still lands. */
function slot(d, o) {
  const make = () => cell({ cls: 'boxed', ...o, value: o.money ? d.get(o.path)?.v ?? null : o.year ? String(d.get(o.path) ?? '') : d.get(o.path), save: (v) => {
    if (o.year && v && !/^(19|20)\d\d$/.test(v)) throw new Error('bad.range')
    if (o.money) d.put(o.path, v == null ? null : { v, cur: d.get(o.path)?.cur ?? null })
    else if (o.kind === 'time') d.put(o.path, momentOf(v, o.tz), typeof v === 'string' ? v : v && new Date(v).toISOString())
    else d.put(o.path, o.year ? Number(v) || null : v)
    o.then?.()
    const held = node.contains(document.activeElement), next = make()
    node.replaceWith(next)
    node = next
    if (held) next.querySelector('input, select')?.focus()
  } })
  let node = make()
  return node
}
/** An amount with its currency. The choice is there only when the sheet has a second currency. */
function moneySlot(d, path, label, body, extra = {}) {
  const others = Object.keys(body.rates ?? {})
  return h('div', { class: 'money' }, slot(d, { path, label, money: true, min: null, ...extra }),
    others.length > 0 && h('select', { class: 'field', disabled: extra.ro, 'aria-label': `${label}, ${t('currency_name')}`, onchange: (e) => d.put(path, { v: d.get(path)?.v ?? 0, cur: e.target.value || null }) },
      ['', ...others].map((c) => h('option', { value: c, selected: (d.get(path)?.cur ?? '') === c }, c || body.currency))))
}
const fieldOf = (label, node, hint = null) => h('div', { class: 'fld' }, h('span', { 'aria-hidden': 'true' }, label), node, hint && h('small', { class: 'dim num' }, hint))
/** A window over a draft. `body(me)` is drawn again by `me.again()`; `keep(d)` saves and answers what the server said. */
function draftWin({ d, title, w, h: high, body, keep, foot = [], done = () => {}, ro = false }) {
  const me = win({ title, w, h: high, body: [], dirty: d.dirty, closed: d.drop, foot: [...foot, h('span', { class: 'gap' }), btn(t(ro ? 'act.close' : 'act.cancel'), () => me.close()), !ro && btn(t('act.save'), () => run(async () => {
    if (!d.dirty() && !me.fresh) return me.close(true)
    const got = await keep(d)
    if (got.conflicts) { d.clash(got.conflicts); return me.again() }
    me.close(true)
    done(got)
  }), 'main', { id: 'win-apply' })] })
  me.again = () => {
    const box = h('div', { class: 'draft' }, body(me))
    box.addEventListener('click', () => { if (d.settle()) me.again() })
    me.redraw(box)
  }
  me.again()
  byId('win').querySelector('.body input:not([readonly]):not([type="checkbox"])')?.focus()
  return me
}

// ---------- the list ----------
const VLIST = { q: '', state: 'all', sort: 'updated', desc: true, on: null, most: 100 }
/** A field that looks for what is typed a moment after the last key. */
function finder(label, q, look) {
  let wait
  return h('label', { class: 'finder' }, svg('search', 15), h('input', { class: 'field', type: 'search', id: 'find', placeholder: label, 'aria-label': label, value: q, autocomplete: 'off', spellcheck: 'false', oninput: (e) => { clearTimeout(wait); const v = e.target.value; wait = setTimeout(() => look(v.trim()), 250) } }))
}
/** A column head that sorts. The first press puts the most telling end on top. */
const sortBy = (state, key, text, cls = '', desc = true) => h('th', { class: cls, 'aria-sort': state.sort === key ? (state.desc ? 'descending' : 'ascending') : null },
  h('button', { class: 'sort', type: 'button', onclick: () => { Object.assign(state, state.sort === key ? { desc: !state.desc } : { sort: key, desc }); search() } }, text, state.sort === key && svg(state.desc ? 'down' : 'up', 12)))
const way = (r) => [r.load, r.discharge].filter(Boolean).join(' → ')
const freightOf = (r) => [r.cargo, r.qty != null && num(r.qty, 0)].filter(Boolean).join(' ')
const stateTag = (state) => h('span', { class: `tag ${state === 'done' ? '' : state === 'ready' ? 'good' : 'mode'}` }, t(`state.${state}`))
const dayOf = (at) => at == null ? '—' : new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(new Date(at).getFullYear() === new Date().getFullYear() ? {} : { year: 'numeric' }) }).format(at)

screen('voyages', {
  load: () => call('voyages.list', { q: VLIST.q, state: VLIST.state, sort: VLIST.sort, desc: VLIST.desc, offset: 0, limit: VLIST.most }),
  draw({ rows, more }) {
    const look = (change) => { Object.assign(VLIST, change, { most: 100 }); search() }
    const never = !rows.length && !VLIST.q && VLIST.state === 'all'
    if (never) return [nav(), h('div', { class: 'scroll' }, h('div', { class: 'empty' }, voyagePicture(), h('h2', {}, t('voyages.empty')), h('div', { class: 'bar' }, btn(t('voyages.to_estimates'), () => go(''), 'main', { id: 'to-estimates' }))))]
    const on = rows.find((r) => r.id === VLIST.on) ?? rows[0]
    const open = (r) => go(`voyages/${r.id}/legs`)
    const pick = (r) => { if (innerWidth < 940) return open(r); if (r.id !== on.id) { VLIST.on = r.id; redraw() } }
    return [nav(), h('div', { class: 'scroll', onscroll: (e) => { const s = e.target; if (more && s.scrollTop + s.clientHeight > s.scrollHeight - 200) { more = false; VLIST.most += 100; search() } } },
      h('div', { class: 'bar wrap' }, tabbar(['open', 'ready', 'done', 'all'].map((k) => [k, t(`state.${k}`), { id: `state-${k}` }]), VLIST.state, (state) => look({ state })), h('span', { class: 'gap' }), finder(t('voyages.find'), VLIST.q, (q) => look({ q }))),
      !rows.length ? h('div', { class: 'empty short' }, h('p', { class: 'dim' }, t('voyages.none')), btn(t('voyages.show_all'), () => look({ q: '', state: 'all' }))) :
        h('div', { class: 'beside' },
          h('div', { class: 'sheet' }, h('table', { class: 'list voyages' }, h('thead', {}, h('tr', {}, sortBy(VLIST, 'vessel', t('voyages.voyage'), '', false), h('th', { class: 'wide' }, t('voyages.ports')), sortBy(VLIST, 'done', t('voyages.progress'), 'wide'), sortBy(VLIST, 'first', t('pnl.first'), 'r wide first'), sortBy(VLIST, 'final', t('pnl.final'), 'r'), sortBy(VLIST, 'gap', t('pnl.gap'), 'r', false))),
            h('tbody', {}, rows.map((r) => h('tr', { 'data-id': r.id, 'aria-selected': r.id === on.id, onclick: () => pick(r), ondblclick: () => open(r) },
              h('td', { class: 'v two' }, h('button', { class: 'link', type: 'button', onfocus: () => innerWidth >= 940 && pick(r), onclick: (e) => { e.stopPropagation(); open(r) } }, `${r.vessel} ${r.no}`), r.sample ? h('span', { class: 'tag' }, t('widget.sample')) : null, h('small', {}, [r.account, freightOf(r)].filter(Boolean).join(' · '))),
              h('td', { class: 'v wide' }, way(r)),
              h('td', { class: 'v num wide' }, r.state === 'open' ? [h('span', { class: 'prog', 'aria-hidden': 'true' }, h('i', { style: `width:${r.ports ? r.done / r.ports * 100 : 0}%` })), `${r.done}/${r.ports}`] : stateTag(r.state)),
              h('td', { class: 'v r num dim wide first' }, num(r.first)), h('td', { class: 'v r num' }, h('b', {}, num(r.final))), h('td', { class: 'v r num' }, h('b', { class: tone(r.gap) }, signed(r.gap)))))))),
          h('aside', { class: 'brief', 'aria-label': t('voyages.brief') }, h('div', { class: 'bar' }, h('h2', {}, `${on.vessel} ${on.no}`), h('span', { class: 'gap' }), stateTag(on.state)),
            h('small', { class: 'dim' }, `${t('pnl.final')} ${on.currency}`), h('p', { class: 'num huge' }, num(on.final)), h('p', { class: `num ${tone(on.gap)}` }, h('b', {}, signed(on.gap)), ' ', h('small', {}, t('voyages.against', { first: num(on.first) }))),
            h('dl', {}, [[t('voyages.sailed'), dayOf(on.start)], [t(on.state === 'done' ? 'voyages.ended' : 'voyages.ends'), dayOf(on.end)], [t('voyages.next'), on.next], [t('voyages.cargo'), freightOf(on)], [t('voyages.account'), on.account]].filter(([, v]) => v).map(([k, v]) => h('div', {}, h('dt', {}, k), h('dd', { class: 'num' }, v)))),
            btn(t('voyages.open'), () => open(on), 'main', { id: 'open-voyage' }))))]
  },
})
function voyagePicture() {
  const wave = (y, o) => draw('path', { d: `M10 ${y}q12-8 24 0t24 0 24 0 24 0 24 0 24 0 24 0 24 0`, stroke: 'var(--mode-line)', 'stroke-width': 3, 'stroke-linecap': 'round', opacity: o })
  return draw('svg', { width: 220, height: 96, viewBox: '0 0 220 96', fill: 'none', 'aria-hidden': 'true' }, wave(74, 1), wave(86, 0.6),
    draw('path', { d: 'M24 30H196', stroke: 'var(--mode-line)', 'stroke-width': 3, 'stroke-dasharray': '6 6' }), [24, 110, 196].map((x, n) => draw('circle', { cx: x, cy: 30, r: 7, fill: n ? 'var(--bg)' : 'var(--mode)', stroke: n > 1 ? 'var(--mode-line)' : 'var(--mode)', 'stroke-width': 3 })),
    draw('path', { d: 'M72 54h76l-8 14H80z', fill: 'var(--mode)' }), draw('path', { d: 'M82 54v-9h13v9M99 54v-9h13v9M126 54V40h11v14', stroke: 'var(--mode)', 'stroke-width': 2.5, fill: 'var(--mode-soft)' }))
}

// ---------- one voyage ----------
/** `head`: the voyage a kept moment belongs to. `fixing`: the moment whose values the person has unlocked. */
const TRIP = { head: null, fixing: null, folded: new Set(), marks: { id: null, on: new Set(), rows: [] }, writing: false, offer: null }
const headOf = (v) => v.voyage ?? TRIP.head
const canEdit = (v) => !!v.doc && !opened(v).readonly
const legName = (v, id) => { const n = v.body.legs.findIndex((l) => l.id === id), to = v.body.legs[n]; return n > 0 ? `${v.body.legs[n - 1].port} → ${to.port}` : to?.port ?? '—' }

screen('voyage', {
  async load([id, tab, moment]) {
    const v = await call('voyages.get', { id: Number(id) }), head = TRIP.head = v.voyage
    if (tab !== 'history') return v
    if (moment === 'first') return { ...v, doc: null, readonly: true, name: t('mark.first'), body: head.first, calc: head.before, checks: [], voyage: null, moment: { name: t('mark.first'), at: head.first.start } }
    if (moment) return opened(await call('doc.get', { doc: `milestone:${moment}` }))
    await readMarks(head)
    return v
  },
  draw(v, [id, tab = 'legs', moment]) {
    if (moment) return momentScreen(v, id, moment)
    const head = headOf(v)
    const body = { legs: legsTab, result: resultTab, history: historyTab }[tab] ?? legsTab
    return [tripTop(v, head), h('div', { class: 'tabs' }, h('div', { class: 'tabrow', role: 'tablist' }, ['legs', 'result', 'history'].map((k) => h('button', { class: 'tab', type: 'button', role: 'tab', id: `tab-${k}`, 'aria-selected': k === tab, onclick: () => go(`voyages/${id}/${k}`) }, t(`trip.${k}`)))),
      h('span', { class: 'gap' }), tab === 'legs' && [btn([svg('map', 15), t('map.open')], () => openMap(), 'small quiet', { id: 'open-map' }), btn([svg(canEdit(v) ? 'pencil' : 'file', 15), t(canEdit(v) ? 'trip.terms' : 'trip.see_terms')], () => go(`voyages/${id}/terms`), 'small quiet', { id: 'open-terms' })]),
      h('div', { class: 'scroll' }, alertBand(head), body(v, head)), tripStrip(v, head)]
  },
})
function tripTop(v, head) {
  const id = head.id, can = canEdit(v), done = head.state === 'done'
  const read = () => openReader({ kind: 'record', doc: v.doc, done: () => refresh() })
  const jobs = [can && [t('trip.read'), read, { icon: 'mail' }], [t('mark.add'), () => markWin(id), { icon: 'clock' }], [t('paper.open'), () => go(`voyages/${id}/paper`), { icon: 'file' }]].filter(Boolean)
  return h('div', { class: 'top' }, icoBtn('back', t('voyages.back'), () => go('voyages')), h('h1', {}, v.name), stateTag(head.state), v.sample ? h('span', { class: 'tag' }, t('widget.sample')) : null,
    can && [h('span', { class: 'rule' }), icoBtn('undo', t('act.undo'), () => change('doc.undo').catch(sayError), { id: 'undo', disabled: !v.undo }), icoBtn('redo', t('act.redo'), () => change('doc.redo').catch(sayError), { id: 'redo', disabled: !v.redo })],
    h('span', { class: 'gap' }),
    jobs.map(([text, job], n) => btn(text, job, 'quiet spare', { id: (can ? ['read-record', 'add-milestone', 'open-paper'] : ['add-milestone', 'open-paper'])[n] })),
    icoBtn('more', t('trip.menu'), (e) => menu(e.currentTarget, [...(innerWidth < 860 ? [...jobs, null] : []), [t('trip.estimate'), () => openEstimateOf(head.option_id), { icon: 'ship', off: !head.option_id }], [t('trip.delete'), () => deleteVoyage(v, head), { icon: 'trash', danger: true, off: done }]]), { id: 'trip-menu', 'aria-haspopup': 'menu' }),
    done ? btn(t('trip.reopen'), () => run(() => change('voyages.reopen', { id })), '', { id: 'reopen' })
      : head.left.length ? h('button', { class: 'btn main', type: 'button', id: 'finish', 'aria-haspopup': 'menu', onclick: (e) => leftMenu(e.currentTarget, head.left) }, t('trip.left', { n: head.left.length }))
        : btn(t('trip.finish'), () => run(() => change('voyages.finish', { id })), 'main', { id: 'finish' }))
}
/** What is still to be written. A press goes to its field. */
const leftMenu = (anchor, left) => menu(anchor, left.map((l) => [`${l.port} · ${t(`left.${l.what}`)}`, () => openRecord(l.leg, l.path)]))
async function openEstimateOf(option) { await run(async () => { const v = await call('options.get', { id: option }); go(`estimates/${v.estimate.id}/${option}`) }) }
const deleteVoyage = (v, head) => run(async () => {
  if (!await confirmAsk(t('trip.delete_title', { name: v.name }), t('trip.delete_body', { legs: v.body.legs.length, offhires: head.offhires.length, milestones: head.milestones.length }), t('trip.delete'), true)) return
  await call('voyages.delete', { id: head.id })
  await go('voyages', { instead: true })
})
function alertBand(head) {
  if (!head.alert) return null
  const { from, to } = head.alert
  return h('div', { class: `note ${to < from ? 'poor' : ''}`, id: 'profit-moved' }, svg(to < from ? 'warn' : 'check', 16), h('span', { class: 'num' }, t('trip.moved', { from: num(from), to: num(to) })), h('span', { class: 'gap' }),
    !S.at.endsWith('/result') && btn(t('trip.see_why'), () => go(`voyages/${head.id}/result`), 'small quiet'), icoBtn('x', t('act.close'), () => run(() => change('voyages.seen', { id: head.id })), { id: 'alert-close' }))
}
function tripStrip(v, head) {
  const { calc: c } = v, first = head?.before?.profit, last = head?.pnl?.find((p) => p.key === 'profit'), gap = first == null || c.profit == null ? null : last && v.voyage ? last.gap : c.profit - first
  const cell_ = (label, text, cls = '') => h('div', { class: cls }, h('small', {}, label), h('span', { class: 'num' }, text))
  const checks = v.checks ?? []
  return [S.bar && moreResult(c), h('div', { class: 'strip trip' }, cell_(t('trip.first_profit'), num(first), 'tiny'), cell_(`${t('pnl.final')} ${v.body.currency}`, num(c.profit), 'big'),
    cell_(t('pnl.gap'), h('span', { class: tone(gap) }, signed(gap), v.voyage && last?.pct != null && h('span', { class: 'share' }, ` (${pct(last.pct).replace(/^(?=[^−])/, last.pct > 0 ? '+' : '')})`))),
    cell_(t('pnl.daily'), num(c.daily), 'less'), cell_(t('pnl.days'), num(c.days, 2), 'less'), h('span', { class: 'gap' }),
    checks.length > 0 && btn([svg('warn', 15), h('span', { class: 'words' }, t('trip.checks', { n: checks.length })), h('b', { class: 'num few' }, checks.length)], (e) => menu(e.currentTarget, checks.map((x) => [checkText(x), () => goCheck(x)])), 'quiet small', { id: 'open-checks', 'aria-haspopup': 'menu', 'aria-label': t('trip.checks', { n: checks.length }) }),
    btn([h('span', { class: 'words' }, t(S.bar ? 'trip.less' : 'trip.more')), svg(S.bar ? 'down' : 'up', 14)], () => { S.bar = !S.bar; redraw() }, 'quiet small', { id: 'more-result', 'aria-expanded': S.bar, 'aria-label': t(S.bar ? 'trip.less' : 'trip.more') }))]
}
async function goCheck(x) {
  const leg = /^legs\/([^/]+)\/record/.exec(x.path ?? '')?.[1]
  if (leg) return openRecord(leg, x.path)
  if (x.path?.startsWith('stock')) return openStock()
  await go(termsAt(S.data))
  toCell(x.path)
}
const termsAt = (v) => isMark(v) ? `voyages/${v.voyage.id}/history/${v.doc.split(':')[1]}/terms` : `voyages/${TRIP.head.id}/terms`
const SHARE_HUE = { hire: 'hire', bunker: 'fuel', charge: 'port-day', comm: 'fee' }
/** Which cost takes how much of all of them. */
const shareBar = (shares) => h('div', { class: 'shares' }, h('div', { class: 'whole', 'aria-hidden': 'true' }, shares.filter((s) => s.pct > 0).map((s) => h('i', { style: `flex:${s.pct};background:var(--${SHARE_HUE[s.key] ?? 'other'})` }))),
  h('ul', {}, shares.map((s) => h('li', { class: 'key num', style: `--k:var(--${SHARE_HUE[s.key] ?? 'other'})` }, t(`pnl.${s.key}`), ' ', h('b', {}, pct(s.pct))))))
const moreResult = (c) => h('div', { class: 'moreresult' }, h('dl', {}, ['day_revenue', 'day_cost', 'day_profit', 'margin', 'ton_profit', 'ton_cost', 'daily_off'].filter((k) => c[k] != null).map((k) => h('div', {}, h('dt', {}, t(`more.${k}`)), h('dd', { class: 'num' }, k === 'margin' ? pct(c[k], 2) : num(c[k]))))), shareBar(c.shares))

// ---------- the legs ----------
const fuelsOf = (used) => Object.entries(used ?? {}).filter(([, n]) => n).sort((a, b) => b[1] - a[1])
/** One figure of a stop: what is known is bold, what is expected is pale. */
const figure = (label, main, small, fact) => h('div', {}, h('small', {}, label), h('div', { class: `num ${fact ? 'fact' : 'plan'}` }, main), h('small', { class: 'num' }, small))
/** Later than the estimate, or dearer, is red. */
const apart = (gap, digits) => h('span', { class: tone(-gap) }, signed(gap, digits))
function stopFigures(v, leg, k, before) {
  const c = v.calc.legs[leg.id] ?? {}, b = before?.legs?.[leg.id], r = leg.record
  const time = (label, at, plan, fact) => {
    const n = plan == null || at == null ? 0 : (at - plan) / 864e5, off = Math.abs(n) >= 0.005
    return figure(label, stamp(at, leg.tz), at == null ? '' : [!fact && t('status.plan'), !fact && off && ' · ', off ? h('span', { class: tone(-n) }, t(n > 0 ? 'trip.late' : 'trip.early', { n: num(Math.abs(n), 2) })) : fact && b && t('trip.as_planned')], fact)
  }
  const sailed = time(t('trip.sailed'), c.sail, b?.sail, r?.sailed != null)
  if (!k) { const rob = fuelsOf(r?.rob_out); return [sailed, figure(t('trip.rob_out'), rob.length ? `${rob[0][0]} ${num(rob[0][1], 1)}` : '—', rob.slice(1).map(([f, n]) => `${f} ${num(n, 1)}`).join(' · '), rob.length > 0)] }
  const used = fuelsOf(c.used)[0], was = used && b?.used?.[used[0]], fact = c.actual?.fuel || c.actual?.sea && c.actual?.port
  const money = (label, now, plan, rec) => figure(label, num(now), [plan != null && now != null && Math.abs(now - plan) >= 0.005 && [apart(now - plan), ' · '], t(rec?.state === 'none' ? 'record.none' : rec?.state === 'done' ? 'status.done' : rec?.amount ? 'status.part' : 'status.plan')], rec?.state || rec?.amount)
  const both = (c.dem || 0) && (c.des || 0), des = !c.dem && c.des
  return [time(t('trip.arrived'), c.arrive, b?.arrive, r?.arrived != null), sailed,
    figure(t(fact ? 'trip.fuel_used' : 'trip.fuel_ahead'), used ? `${used[0]} ${num(used[1], 2)}` : '—', used && (fact && was != null ? [Math.abs(used[1] - was) >= 0.005 && [apart(used[1] - was, 2), ' · '], t('trip.planned', { n: num(was, 2) })] : t('status.plan')), fact),
    money(t('pnl.charge'), c.charge, b?.charge, r?.charge),
    both ? figure(t('pnl.dem'), num(c.dem), `${t('pnl.des')} ${num(c.des)}`, true) : des ? money(t('pnl.des'), c.des, b?.des, r?.des) : money(t(c.dem ? 'pnl.dem' : 'pnl.laytime'), c.dem, b?.dem, r?.dem)]
}
function track(v, head) {
  const { legs } = v.body, at = legs.findIndex((l) => l.id === head?.at), over = head?.state === 'done', can = canEdit(v), plain_ = !!v.moment
  return h('div', { class: 'track' }, legs.map((leg, k) => {
    const next = legs[k + 1], here = !plain_ && !over && k === at, ahead = plain_ || !over && k > at
    const goods = v.body.cargo.filter((c) => c.leg_load === leg.id || c.leg_discharge === leg.id || c.splits?.some((s) => s.leg === leg.id))
    const figures = stopFigures(v, leg, k, plain_ ? null : head?.before)
    return h('div', { class: `stop ${here ? 'now' : ahead ? 'next' : ''} ${next && !v.calc.legs[next.id]?.laden ? 'ballast' : ''} ${next && (plain_ || !over && k + 1 >= at && !next.record?.arrived) ? 'ahead' : ''}`, 'data-id': leg.id },
      h('i', { class: 'at', 'aria-hidden': 'true' }),
      h('div', { class: 'where' }, h('h3', {}, leg.port || '—'), h('p', { class: 'dim' }, [t(`leg.${leg.type}`), ...goods.map((c) => `${c.name} ${num(v.calc.legs[leg.id]?.qty ?? c.qty, 0)}`)].join(' · ')),
        can && (here ? btn(t(head.next === 'sailed' ? 'record.sail' : 'record.arrive'), () => openRecord(leg.id, `legs/${leg.id}/record/${head.next === 'sailed' ? 'sailed' : 'arrived'}`), 'small main', { id: `record-${leg.id}` })
          : h('button', { class: 'link', type: 'button', id: `record-${leg.id}`, 'aria-label': `${leg.port}, ${t(leg.record ? 'record.fix' : 'record.write')}`, onclick: () => openRecord(leg.id) }, t(leg.record ? 'record.fix' : 'record.write')))),
      h('div', { class: `leg n${figures.length}` }, figures))
  }))
}
function offhireTable(v, head, can) {
  const rows = head?.offhires ?? [], days = v.calc.off_days, off = rows.reduce((n, o) => n + o.amount, 0)
  if (!rows.length && !can) return null
  return h('section', { class: 'sec' }, h('header', {}, h('h2', {}, t('offhire.title')), rows.length > 0 && h('span', { class: 'dim num' }, t('offhire.sum', { days: num(days, 2), amount: num(off) })), h('span', { class: 'gap' }), can && btn([svg('plus', 14), t('offhire.add')], () => openOffhire(null), 'small', { id: 'add-offhire' })),
    rows.length > 0 && h('div', { class: 'sheet' }, h('table', { class: 'offhires' }, h('thead', {}, h('tr', {}, h('th', {}, t('offhire.reason')), h('th', {}, t('offhire.where')), h('th', {}, t('offhire.from')), h('th', {}, t('offhire.to')), h('th', { class: 'r' }, t('offhire.pct')), h('th', { class: 'r' }, t('offhire.days')), h('th', { class: 'r' }, t('offhire.amount')), can && h('th', {}))),
      h('tbody', {}, rows.map((o) => { const tz = v.body.legs.find((l) => l.id === o.leg)?.tz; return h('tr', { 'data-id': `offhire-${o.id}` }, h('td', { class: 'v' }, can ? h('button', { class: 'link', type: 'button', onclick: () => openOffhire(o) }, o.reason || t('offhire.no_reason')) : o.reason || '—'),
        h('td', { class: 'v' }, `${t(`offhire.${o.where}`)} · ${o.where === 'sea' ? legName(v, o.leg) : v.body.legs.find((l) => l.id === o.leg)?.port ?? '—'}`), h('td', { class: 'v num' }, stamp(o.from, tz)),
        h('td', { class: 'v num' }, o.open ? h('span', { class: 'tag mode' }, t('state.open')) : stamp(o.to, tz), o.outside && h('span', { class: 'tag poor' }, t('offhire.outside'))), h('td', { class: 'v r num' }, pct(o.pct, 0)), h('td', { class: 'c r num' }, num(o.days, 2)), h('td', { class: 'c r num' }, num(o.amount)),
        can && h('td', { class: 'do' }, icoBtn('trash', `${t('act.delete')}, ${o.reason || t('offhire.title')}`, () => dropOffhire(v, o)))) })))))
}
const dropOffhire = (v, o) => run(async () => {
  await change('offhires.delete', { id: o.id })
  // A moment has its stops inside it, so one that is gone is written again.
  sayGone(t('offhire.gone'), () => run(async () => { await (isMark(v) ? call('offhires.save', { doc: v.doc, id: null, values: o }) : call('offhires.restore', { id: o.id })); await refresh() }))
})
function cargoTable(v, head, can) {
  const { cargo, legs } = v.body
  if (!cargo.length) return null
  return h('section', { class: 'sec' }, h('header', {}, h('h2', {}, t('trip.cargo')), h('span', { class: 'gap' }), can && head?.laytime && !isMark(v) && btn([svg('link', 14), t('laytime.open')], () => openLaytime(null), 'small quiet', { id: 'open-laytime' })),
    h('div', { class: 'sheet' }, h('table', {}, h('tbody', {}, cargo.map((c) => h('tr', { 'data-id': c.id }, h('td', { class: 'v' }, h('b', {}, c.name || '—'), ' ', h('span', { class: 'dim' }, c.account)), h('td', { class: 'v num' }, `${num(c.qty, 0)} ${c.unit}`),
      h('td', { class: 'v num' }, c.load, ' → ', c.splits?.length ? c.splits.map((s) => `${legs.find((l) => l.id === s.leg)?.port ?? '—'} ${num(s.qty, 0)}`).join(', ') : c.discharge), h('td', { class: 'v r num' }, num(v.calc.cargo[c.id]?.freight)),
      can && h('td', { class: 'v r', style: 'width:1%' }, btn(t('split.open'), () => openSplit(c), 'small quiet', { id: `split-${c.id}` }))))))))
}
const legsTab = (v, head) => { const can = canEdit(v); return [track(v, head), offhireTable(v, head, can), cargoTable(v, head, can)] }

/** What happened at a port: times, what was left in the tanks, and what it cost. */
function openRecord(id, focus = null) {
  const v = S.data, b = v.body, k = b.legs.findIndex((l) => l.id === id), leg = b.legs[k], prev = b.legs[k - 1], head = headOf(v), plan = head?.before?.legs?.[id], got = v.calc.legs[id] ?? {}, at = `legs/${id}/record`
  if (!leg) return
  const d = draft(b), r = leg.record ?? {}, ro = !canEdit(v)
  const fuels = new Set([...Object.keys(b.prices), ...v.calc.fuels.map((f) => f.fuel), ...[r.rob_in, r.rob_out, r.took, prev?.record?.rob_out].flatMap((x) => Object.keys(x ?? {}))])
  const time = (what, plan_) => fieldOf(t(`trip.${what}`), slot(d, { ro, path: `${at}/${what}`, kind: 'time', tz: leg.tz, label: t(`trip.${what}`) }), plan_ != null && t('trip.planned', { n: stamp(plan_, leg.tz) }))
  const field = (what, label, hint, extra) => fieldOf(label, slot(d, { ro, path: `${at}/${what}`, label, ...extra }), hint)
  const tank = (what, fuel) => h('td', { class: 'num' }, slot(d, { ro, path: `${at}/${what}/${fuel}`, label: `${fuel}, ${t(`left.${what}`)}`, cls: '' }))
  const used = (now, was) => h('td', { class: 'c r num' }, num(now ?? null, 2), was != null && h('small', { class: 'dim' }, t('trip.planned', { n: num(was, 2) })))
  const fuelTable = () => h('div', { class: 'sheet' }, h('table', { class: 'tanks' }, h('thead', {}, h('tr', {}, h('th', {}, t('record.fuel')), k > 0 && [h('th', { class: 'r' }, t('record.before')), h('th', { class: 'r' }, t('left.rob_in')), h('th', { class: 'r' }, t('record.took')), h('th', { class: 'r' }, t('record.price'))], h('th', { class: 'r' }, t('left.rob_out')), k > 0 && [h('th', { class: 'r' }, t('record.sea_used')), h('th', { class: 'r' }, t('record.port_used'))])),
    h('tbody', {}, [...fuels].map((f) => h('tr', {}, h('td', { class: 'v' }, f), k > 0 && [h('td', { class: 'v r num dim' }, num(prev.record?.rob_out?.[f] ?? null, 1)), tank('rob_in', f), h('td', {}, slot(d, { ro, path: `${at}/took/${f}/qty`, label: `${f}, ${t('record.took')}`, cls: '' })), h('td', {}, slot(d, { ro, path: `${at}/took/${f}/price`, label: `${f}, ${t('record.price')}`, cls: '', ph: plain(b.prices[f]) }))], tank('rob_out', f), k > 0 && [used(got.sea_used?.[f], plan?.sea_used?.[f]), used(got.port_used?.[f], plan?.port_used?.[f])]))),
    h('tfoot', {}, h('tr', {}, h('td', { class: 'v', colspan: k > 0 ? 2 : 1 }, t('record.no_need')), (k > 0 ? ['rob_in', null, null, 'rob_out', null, null] : ['rob_out']).map((what) => h('td', { class: 'v r' }, what && h('label', { class: 'tick' }, h('input', { type: 'checkbox', disabled: ro, checked: d.get(`${at}/skip/${what}`), 'aria-label': `${t(`left.${what}`)}, ${t('record.none')}`, onchange: (e) => d.put(`${at}/skip/${what}`, e.target.checked) }))))))))
  const rest = () => (S.meta.settings.fuels ?? []).filter((f) => !fuels.has(f))
  const moneyRow = (me, what) => h('tr', {}, h('td', { class: 'v' }, t(`pnl.${what}`)), h('td', { class: 'v r num dim' }, num(plan?.[what] ?? null)), h('td', {}, moneySlot(d, `${at}/${what}/amount`, t(`pnl.${what}`), b, { cls: '', ro })),
    h('td', { class: 'v' }, h('span', { class: 'seg', role: 'group', 'aria-label': `${t(`pnl.${what}`)}, ${t('record.state')}` }, [[null, 'status.plan'], ['done', 'status.done'], ['none', 'record.none']].map(([s, key]) => h('button', { type: 'button', disabled: ro, 'aria-pressed': (d.get(`${at}/${what}/state`) ?? null) === s, onclick: () => { d.put(`${at}/${what}/state`, s); me.again() } }, t(key))))))
  draftWin({ d, ro, title: t('record.title', { port: leg.port }), w: k > 0 ? 880 : 460, h: k > 0 ? 588 : 370,
    keep: () => change('doc.set', { sets: d.sets() }),
    body: (me) => [
      h('div', { class: 'flds' }, k > 0 && time('arrived', plan?.arrive), time('sailed', plan?.sail), k > 0 && [field('miles', t('record.miles'), t('trip.planned', { n: num(leg.miles, 0) })), field('zone_miles', t('record.zone_miles'), leg.zone_miles != null && t('trip.planned', { n: num(leg.zone_miles, 0) })), field('idle', t('record.idle'), t('trip.planned', { n: num(leg.idle, 2) }))]),
      k > 0 && prev.record?.sailed != null && h('p', { class: 'dim num hint' }, t('record.after', { port: prev.port, at: stamp(prev.record.sailed, prev.tz) })),
      h('section', { class: 'sec' }, h('header', {}, h('h2', {}, t('record.fuels')), h('span', { class: 'dim' }, t('record.worked_out')), h('span', { class: 'gap' }), !ro && rest().length > 0 && menuBtn(t('record.add_fuel'), () => rest().map((f) => [f, () => { fuels.add(f); me.again() }]), 'small quiet')), fuelTable()),
      k > 0 && h('section', { class: 'sec' }, h('header', {}, h('h2', {}, t('record.money')), h('span', { class: 'gap' }), !ro && head?.laytime && !isMark(v) && btn([svg('link', 14), t('laytime.open')], async () => { await me.close(); if (!W.open) openLaytime(id) }, 'small quiet')),
        h('div', { class: 'sheet' }, h('table', { class: 'moneys' }, h('thead', {}, h('tr', {}, h('th', {}, t('record.item')), h('th', { class: 'r' }, t('status.plan')), h('th', { class: 'r' }, t('record.actual')), h('th', {}, t('record.state')))), h('tbody', {}, ['charge', 'dem', 'des'].map((what) => moneyRow(me, what))))))],
  })
  if (focus) byId('win').querySelector(`[data-id^="${focus}"] input`)?.focus()
}

/** The hours the charterer does not pay hire for. */
function openOffhire(o) {
  const v = S.data, head = headOf(v), legs = v.body.legs
  const d = draft(o ?? { where: 'sea', leg: head.at ?? legs.at(-1).id, reason: '', from: null, to: null, pct: 100, fuel: null, extra: null })
  const put = (me, path, x) => { d.put(path, x); me.again() }
  // At sea a leg goes by the port it ends at, and none ends at the first.
  const legOf = () => d.get('where') === 'sea' && d.get('leg') === legs[0].id ? legs[1]?.id ?? null : d.get('leg')
  const out = () => { const x = d.now; return { where: x.where, leg: legOf(), reason: x.reason, from: x.from, to: x.to, pct: x.pct, fuel: x.fuel, extra: x.extra } }
  const me = draftWin({ d, title: t(o ? 'offhire.fix' : 'offhire.add'), w: 600, h: 470,
    keep: () => change('offhires.save', { voyage_id: head.id, id: o?.id ?? null, values: out(), old: o }),
    body: (w) => { const leg = legs.find((l) => l.id === legOf()), sea = d.get('where') === 'sea', tz = leg?.tz; return h('div', { class: 'form' },
      h('div', { class: 'row' }, h('span', {}, t('offhire.where')), h('div', { class: 'pair' }, h('span', { class: 'seg', role: 'group', 'aria-label': t('offhire.where') }, ['port', 'sea'].map((x) => h('button', { type: 'button', 'aria-pressed': d.get('where') === x, onclick: () => put(w, 'where', x) }, t(`offhire.${x}`)))),
        h('select', { class: 'field', 'aria-label': t('offhire.leg'), onchange: (e) => put(w, 'leg', e.target.value) }, legs.filter((l, n) => !sea || n > 0).map((l) => h('option', { value: l.id, selected: l.id === legOf() }, sea ? legName(v, l.id) : l.port))))),
      h('div', { class: 'row' }, h('span', {}, t('offhire.reason')), slot(d, { path: 'reason', kind: 'text', most: 200, label: t('offhire.reason') })),
      h('div', { class: 'row' }, h('span', {}, t('offhire.from')), h('div', { class: 'pair' }, slot(d, { path: 'from', kind: 'time', tz, label: t('offhire.from') }), h('small', { class: 'dim' }, S.utc || !tz ? 'UTC' : t('offhire.clock', { port: leg.port })))),
      h('div', { class: 'row' }, h('span', {}, t('offhire.to')), h('div', { class: 'pair' }, slot(d, { path: 'to', kind: 'time', tz, label: t('offhire.to') }), h('small', { class: 'dim' }, t('offhire.still')))),
      h('div', { class: 'row' }, h('span', {}, t('offhire.pct')), slot(d, { path: 'pct', kind: 'pct', label: t('offhire.pct') })),
      h('div', { class: 'row' }, h('span', {}, t('offhire.fuel')), moneySlot(d, 'fuel', t('offhire.fuel'), v.body)),
      h('div', { class: 'row' }, h('span', {}, t('offhire.extra')), moneySlot(d, 'extra', t('offhire.extra'), v.body)),
      o && h('div', { class: 'row' }, h('span', {}, t('offhire.amount')), h('b', { class: 'num' }, t('offhire.sum', { days: num(o.days, 2), amount: num(o.amount) })))) },
  })
  me.fresh = !o
}

/** One discharge port becomes two. The cargo keeps its quantity. */
function openSplit(c) {
  const d = draft({ port: '', qty: null })
  draftWin({ d, title: t('split.open'), w: 480, h: 290,
    keep: () => { if (!d.get('port') || d.get('qty') == null) throw new Error(d.get('port') ? 'bad.empty' : 'bad.name'); return change('doc.split', { cargo: c.id, port: d.get('port'), qty: d.get('qty') }) },
    body: () => h('div', { class: 'form' }, h('p', { class: 'dim num' }, t('split.now', { cargo: c.name, qty: num(c.qty, 0), port: c.discharge })),
      h('div', { class: 'row' }, h('span', {}, t('split.port')), slot(d, { path: 'port', kind: 'text', label: t('split.port'), list: ports })),
      h('div', { class: 'row' }, h('span', {}, t('split.qty')), slot(d, { path: 'qty', label: t('split.qty') })), h('p', { class: 'dim' }, t('split.after'))),
  })
}

/** An amount in the smallest unit of its currency. */
const smallest = (amount, currency) => { let n = 2; try { n = new Intl.NumberFormat('en', { style: 'currency', currency }).resolvedOptions().maximumFractionDigits } catch { /* not a currency the browser knows */ } return num(amount / 10 ** n, n) }
async function openLaytime(leg) {
  const v = S.data, head = headOf(v), legs = v.body.legs.filter((l, n) => n > 0)
  let to = leg ?? legs.find((l) => l.type === 'discharge')?.id ?? legs[0]?.id, on = null, rate = null
  const me = win({ title: t('laytime.open'), w: 760, h: 460, body: h('div', { class: 'note', role: 'status' }, spin(), t('act.reading')) })
  let got
  try { got = await call('laytime.list', { voyage_id: head.id }) } catch (e) { got = { state: 'none', rows: [] }; console.error(e) }
  if (W.open !== me) return
  const rows = [...got.rows].sort((a, b) => b.same - a.same)
  on = rows.find((r) => r.same && !r.taken)?.id ?? null
  const paint = () => {
    const r = rows.find((x) => x.id === on), other = r && r.currency !== v.body.currency && !v.body.rates?.[r.currency]
    me.redraw(got.state === 'none' || !rows.length ? h('p', { class: 'dim' }, t(got.state === 'none' ? 'error.no_link' : 'laytime.none')) : [
      got.state === 'kept' && h('div', { class: 'note' }, t('laytime.kept', { at: ago(got.at) })),
      h('div', { class: 'sheet' }, h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', {}), h('th', {}, t('voyages.voyage')), h('th', {}, t('voyages.account')), h('th', {}, t('laytime.ended')), h('th', {}, t('laytime.kind')), h('th', { class: 'r' }, t('laytime.amount')), h('th', {}))),
        h('tbody', {}, rows.map((x) => h('tr', { 'data-id': x.id, 'aria-selected': x.id === on }, h('td', { class: 'v' }, h('label', { class: 'tick' }, h('input', { type: 'radio', name: 'laytime', checked: x.id === on, disabled: x.taken, onchange: () => { on = x.id; rate = null; paint() }, 'aria-label': `${x.vessel} ${x.voyage}` }))),
          h('td', { class: 'v' }, `${x.vessel} ${x.voyage} `, x.same && h('span', { class: 'tag mode' }, t('laytime.same'))), h('td', { class: 'v' }, x.party), h('td', { class: 'v num' }, x.ended_on), h('td', { class: 'v' }, t(x.kind === 'despatch' ? 'pnl.des' : 'pnl.dem')), h('td', { class: 'v r num' }, `${smallest(x.amount, x.currency)} ${x.currency}`),
          h('td', { class: 'v' }, h('span', { class: `tag ${x.agreed ? 'good' : ''}` }, t(x.taken ? 'laytime.taken' : x.agreed ? 'laytime.agreed' : 'laytime.open_still')))))))),
      r && h('div', { class: 'form gapped' }, h('div', { class: 'row' }, h('span', {}, t('laytime.port')), h('select', { class: 'field', 'aria-label': t('laytime.port'), onchange: (e) => { to = e.target.value } }, legs.map((l) => h('option', { value: l.id, selected: l.id === to }, `${l.port} · ${t(`leg.${l.type}`)}`)))),
        other && h('div', { class: 'row' }, h('span', {}, t('laytime.rate', { from: r.currency, to: v.body.currency })), cell({ path: 'laytime-rate', value: rate, label: t('laytime.rate', { from: r.currency, to: v.body.currency }), cls: 'boxed', save: (x) => { rate = x } })),
        r.role === 'owner' && h('p', { class: 'dim' }, t('laytime.we_pay')), !r.agreed && h('p', { class: 'dim' }, t('laytime.not_agreed')))],
    [h('span', { class: 'dim' }, t('laytime.from')), h('span', { class: 'gap' }), btn(t('act.close'), () => me.close()), r && btn(t('laytime.take'), () => run(async () => { await change('laytime.take', { voyage_id: head.id, row: r.id, leg: to, rate }); me.close(true) }), 'main', { id: 'win-apply' })])
  }
  paint()
}

// ---------- the result against the estimate ----------
/** From the estimated profit to the expected one, one step for each thing that differs. */
function stairs(steps) {
  let run_ = 0
  const at = steps.map((s) => { const total = s.key === 'first' || s.key === 'final', from = total ? null : run_; run_ = total ? s.amount : run_ + s.amount; return { ...s, total, from, to: run_ } })
  const all = at.flatMap((s) => s.total ? [s.to] : [s.from, s.to]), low = Math.min(...all), high = Math.max(...all), span = high - low || Math.abs(high) || 1
  // Far from zero the steps would be hairlines, so the two totals are cut off and drawn as cut.
  const cut = low > span ? 1 : high < -span ? -1 : 0
  const lo = cut > 0 ? low - span * 0.55 : cut < 0 ? low : Math.min(0, low), hi = cut < 0 ? high + span * 0.55 : cut > 0 ? high : Math.max(0, high), base = cut > 0 ? lo : cut < 0 ? hi : 0
  const y = (x) => (hi - x) / (hi - lo) * 100
  return h('ol', { class: `stairs ${cut ? 'cut' : ''}`, style: `--n:${at.length}` }, at.map((s, n) => { const a = s.total ? base : s.from, top = Math.min(y(a), y(s.to)), tall = Math.abs(y(a) - y(s.to)); return h('li', { class: s.total ? 'total' : s.amount < 0 ? 'down' : 'rise' },
    h('div', { class: 'plot' }, h('i', { style: `top:${top}%;height:max(2px,${tall}%)` }), n < at.length - 1 && h('s', { style: `top:${y(s.to)}%` }), h('b', { class: 'num', style: `top:${top}%` }, s.total ? num(s.amount, 0) : signed(s.amount, 0))), h('span', {}, t(`pnl.${s.key}`))) }))
}
function pnlTable(pnl) {
  const fold = (key) => { TRIP.folded.has(key) ? TRIP.folded.delete(key) : TRIP.folded.add(key); redraw() }
  const figures = (p) => [h('td', { class: 'v r num dim' }, num(p.plan)), h('td', { class: 'v r num' }, num(p.final)), h('td', { class: `v r num ${p.good == null ? 'dim' : p.good ? 'good' : 'poor'}` }, signed(p.gap)), h('td', { class: 'v r num dim wide' }, p.is_new ? t('trip.is_new') : p.pct == null || Math.abs(p.pct) < 0.05 ? '—' : pct(p.pct)), h('td', { class: 'v wide' }, p.state && h('span', { class: `tag ${p.state === 'plan' ? '' : p.state === 'part' ? 'mode' : 'good'}` }, t(`status.${p.state}`)))]
  const part = (text, n, good) => h('tr', { class: 'part' }, h('td', { class: 'v', colspan: 3 }, text), h('td', { class: `v r num ${good ? 'good' : 'poor'}` }, signed(n)), h('td', { class: 'wide' }), h('td', { class: 'wide' }))
  /** How much of a difference is the quantity and how much its price. */
  const split = (p, ship) => p.qty_gap == null ? [] : [[t(ship ? 'trip.by_days' : 'trip.by_qty'), p.qty_gap], [t(ship ? 'trip.by_daily' : 'trip.by_price'), p.price_gap]].filter(([, n]) => Math.abs(n) >= 0.005).map(([text, n]) => part(text, n, (n > 0) === (p.group === 'in')))
  const rows = []
  let group = null
  for (const p of pnl) {
    if (p.group !== 'total' && p.group !== group) { group = p.group; const shut = TRIP.folded.has(group), key = group; rows.push(h('tr', { class: 'grp' }, h('td', { class: 'v', colspan: 6 }, h('button', { class: 'fold-row', type: 'button', id: `group-${group}`, 'aria-expanded': !shut, onclick: () => fold(key) }, svg(shut ? 'right' : 'down', 13), t(`trip.group_${group}`))))) }
    if (p.group === 'total') { group = null; rows.push(h('tr', { class: 'tot' }, h('td', { class: 'v' }, t(`pnl.${p.key}`)), figures(p))); continue }
    if (TRIP.folded.has(p.group) || !p.plan && !p.final) continue
    const key = `row-${p.name ?? p.key}`, inside = p.rows?.length || p.qty_gap != null && Math.abs(p.gap) >= 0.005, open = TRIP.folded.has(key)
    rows.push(h('tr', {}, h('td', { class: 'v in1' }, inside ? h('button', { class: 'fold-row', type: 'button', id: `pnl-${p.key}`, 'aria-expanded': open, onclick: () => fold(key) }, svg(open ? 'down' : 'right', 13), p.name ?? t(`pnl.${p.key}`)) : p.name ?? t(`pnl.${p.key}`)), figures(p)))
    if (open) rows.push(...(p.rows?.length ? p.rows.flatMap((q) => [h('tr', { class: 'sub' }, h('td', { class: 'v in2' }, q.name ?? t(`pnl.${q.key}`)), figures(q)), ...split(q, false)]) : split(p, p.key === 'hire')))
  }
  return h('div', { class: 'sheet' }, h('table', { class: 'pnl' }, h('thead', {}, h('tr', {}, h('th', {}, t('record.item')), h('th', { class: 'r' }, t('pnl.first')), h('th', { class: 'r' }, t('pnl.final')), h('th', { class: 'r' }, t('pnl.gap')), h('th', { class: 'r wide' }, '%'), h('th', { class: 'wide' }, t('record.state')))), h('tbody', {}, rows)))
}
/** What the whole difference is, and what weighs most in it. */
function verdict(head) {
  const profit = head.pnl.find((p) => p.key === 'profit'), gap = profit?.gap ?? 0, inner = head.steps.filter((s) => !['first', 'final'].includes(s.key))
  const most = inner.filter((s) => Math.sign(s.amount) === Math.sign(gap)).sort((a, b) => Math.abs(b.amount) - Math.abs(a.amount))[0]
  if (Math.abs(gap) < 0.005) return h('h2', {}, t('trip.even'))
  return [h('h2', {}, t(gap < 0 ? 'trip.earns_less' : 'trip.earns_more', { n: num(Math.abs(gap)) })), most && h('span', { class: `num ${tone(gap)}` }, t('trip.most', { what: t(`pnl.${most.key}`), n: signed(most.amount) }))]
}
function resultTab(v, head) {
  const can = canEdit(v)
  const write = async () => {
    const at = S.at, was = v.body.reason ?? ''
    Object.assign(TRIP, { writing: true, offer: null })
    redraw()
    try {
      const got = await call('voyages.why', { id: head.id })
      TRIP.offer = { doc: v.doc, ...got }
      if (S.at !== at) say(t('why.ready'), { act: [t('mark.see'), () => go(at)], ms: 10000 })
      // What the person wrote meanwhile stays, and the new text is offered beside it.
      else if ([document.querySelector('.longbox textarea')?.value, S.data?.body?.reason].every((x) => (x ?? '') === was)) await takeWhy()
    } catch (e) { sayError(e) } finally { TRIP.writing = false; if (S.at === at) redraw() }
  }
  const offer = can && TRIP.offer?.doc === v.doc && TRIP.offer
  return [h('section', { class: 'sec' }, h('header', {}, verdict(head)), h('div', { class: 'sheet' }, stairs(head.steps))),
    h('section', { class: 'sec' }, pnlTable(head.pnl)),
    h('section', { class: 'sec' }, h('header', {}, h('h2', {}, t('why.title')), can && h('span', { class: 'dim' }, t('why.sends')), h('span', { class: 'gap' }), can && btn([TRIP.writing && spin(), t(TRIP.writing ? 'why.writing' : 'why.write')], write, 'small', { id: 'write-why', disabled: TRIP.writing })), longText('reason', v.body.reason, t('why.title'), can, t('why.none')),
      offer && h('div', { class: 'offer', role: 'status' }, h('p', { class: 'long' }, offer.text), h('div', { class: 'note' }, h('span', {}, t('why.offer')), h('span', { class: 'gap' }), btn(t('why.drop'), () => { TRIP.offer = null; redraw() }, 'small', { id: 'why-drop' }), btn(t('why.use'), () => run(takeWhy), 'small main', { id: 'why-use' }))))]
}
/** Puts the text that was written for the person where theirs is. */
async function takeWhy() {
  const { text, by } = TRIP.offer
  TRIP.offer = null
  await line
  const same = (S.data.body.reason ?? '') === text, v = await setCell(text, 'reason')
  if (!v.conflicts) say(t(by === 'ai' ? 'why.by_ai' : 'why.by_rule'), same ? {} : { act: [t('act.undo'), undoOf(v)], ms: 10000 })
}
/** A long text of the body. It saves when the person leaves it, as a cell does. */
function longText(path, value, label, can, ph) {
  if (!can) return h('p', { class: `long ${value ? '' : 'dim'}` }, value || '—')
  const clash = CLASH.get(path)
  return h('div', { class: 'longbox', 'data-id': path }, longField({ class: 'field long', rows: 4, 'aria-label': label, placeholder: ph, value }, path),
    clash && h('div', { class: 'note', role: 'alert' }, h('span', {}, t('why.clash')), h('span', { class: 'gap' }), btn(t('why.theirs'), () => { CLASH.delete(path); redraw() }, 'small'), btn(t('why.mine'), () => setCell(clash.mine, path, true).catch(sayError), 'small main')))
}

// ---------- the moments ----------
const MOST_MARKS = 8
async function readMarks(head) {
  const m = TRIP.marks, all = ['first', ...head.milestones.map((x) => x.id), 'now']
  if (m.id !== head.id) Object.assign(m, { id: head.id, on: new Set(all.length > MOST_MARKS ? ['first', ...all.slice(-(MOST_MARKS - 1))] : all), seen: new Set(all) })
  for (const x of all) if (!m.seen.has(x)) { m.seen.add(x); if (m.on.size < MOST_MARKS) m.on.add(x) }
  const ids = all.filter((x) => m.on.has(x))
  m.rows = ids.length ? (await call('milestones.compare', { voyage_id: head.id, ids })).rows : []
}
function historyTab(v, head) {
  const m = TRIP.marks, first = head.before.profit
  const rows = [{ id: 'first', name: t('mark.first'), at: head.first.start, profit: first }, ...head.milestones.map((x) => ({ id: x.id, name: x.name, at: x.taken_at, profit: x.profit })), { id: 'now', name: t('mark.now'), at: null, profit: v.calc.profit }]
  const toggle = (id) => { if (m.on.has(id)) m.on.delete(id); else if (m.on.size >= MOST_MARKS) return redraw(), say(t('mark.most', { n: MOST_MARKS }), { error: true }); else m.on.add(id); search() }
  const open = (x) => go(x.id === 'now' ? `voyages/${head.id}/legs` : `voyages/${head.id}/history/${x.id}`)
  const names = new Map(rows.map((x) => [x.id, x.name]))
  const chart = (key, value, text) => { const all = m.rows.map(value), lo = Math.min(0, ...all), hi = Math.max(0, ...all), span = hi - lo || 1; return h('figure', { class: 'bars' }, h('figcaption', {}, t(`pnl.${key}`)), h('ul', {}, m.rows.map((r) => { const x = value(r); return h('li', {}, h('span', {}, names.get(r.id) ?? r.name), h('div', { class: 'lane' }, x < 0 || lo === 0 ? null : h('u', { style: `left:${-lo / span * 100}%` }),
    key === 'days' ? [h('i', { class: 'port', style: `left:0;width:${r.port / span * 100}%` }), h('i', { class: r.id === 'now' ? 'now' : '', style: `left:${r.port / span * 100}%;width:${r.sea / span * 100}%` })] : h('i', { class: x < 0 ? 'minus' : r.id === 'now' ? 'now' : '', style: `left:${(Math.min(0, x) - lo) / span * 100}%;width:max(2px,${Math.abs(x) / span * 100}%)` })), h('b', { class: `num ${x < 0 ? 'poor' : ''}` }, text(r))) }))) }
  return [h('section', { class: 'sec' }, h('header', {}, h('h2', {}, t('trip.history')), h('span', { class: 'dim' }, t('mark.about'))),
    h('div', { class: 'sheet' }, h('table', { class: 'list marks' }, h('thead', {}, h('tr', {}, h('th', { style: 'width:36px' }), h('th', {}, t('mark.name')), h('th', { class: 'wide' }, t('mark.taken')), h('th', { class: 'r' }, t('pnl.profit')), h('th', { class: 'r' }, t('mark.against')), h('th', { style: 'width:36px' }))),
      h('tbody', {}, rows.map((x) => h('tr', { 'data-id': `mark-${x.id}`, onclick: (e) => { if (!e.target.closest('label, button')) open(x) } }, h('td', { class: 'v' }, h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: m.on.has(x.id), 'aria-label': t('mark.compare', { name: x.name }), onchange: () => toggle(x.id) }))),
        h('td', { class: 'v' }, h('button', { class: 'link', type: 'button', onclick: () => open(x) }, x.name)), h('td', { class: 'v dim wide' }, x.at == null ? '—' : day(x.at)), h('td', { class: 'v r num' }, h('b', {}, num(x.profit))), h('td', { class: `v r num ${x.id === 'first' ? 'dim' : tone(x.profit - first)}` }, x.id === 'first' ? '—' : signed(x.profit - first)),
        h('td', {}, typeof x.id === 'number' && icoBtn('more', `${x.name}, ${t('mark.menu')}`, (e) => menu(e.currentTarget, [[t('act.rename'), () => markWin(head.id, x), { icon: 'pencil' }], [t('act.delete'), () => run(async () => { await change('milestones.delete', { id: x.id }); await refresh(); sayGone(t('mark.gone'), () => run(async () => { await change('milestones.restore', { id: x.id }); await refresh() })) }), { icon: 'trash', danger: true }]]), { 'aria-haspopup': 'menu' })))))))),
  m.rows.length > 0 && h('section', { class: 'charts' }, chart('profit', (r) => r.profit, (r) => num(r.profit)), chart('daily', (r) => r.daily, (r) => num(r.daily)), chart('revenue', (r) => r.revenue, (r) => num(r.revenue)), chart('cost', (r) => r.cost, (r) => num(r.cost)),
    h('div', {}, chart('days', (r) => r.days, (r) => num(r.days, 2)), h('p', { class: 'keys' }, h('span', { class: 'key dim', style: '--k:var(--port-day)' }, t('pnl.port')), h('span', { class: 'key dim', style: '--k:var(--mode)' }, t('pnl.sea')))))]
}
/** Names a new moment, or one that is there. */
function markWin(voyage, mark = null) {
  const today = parts(Date.now(), Intl.DateTimeFormat().resolvedOptions().timeZone), d = draft({ name: mark?.name ?? t('mark.default', { day: `${today.year}-${today.month}-${today.day}` }) })
  const me = draftWin({ d, title: t(mark ? 'act.rename' : 'mark.add'), w: 440, h: 210,
    keep: () => change(mark ? 'milestones.rename' : 'milestones.add', mark ? { id: mark.id, name: d.get('name') } : { voyage_id: voyage, name: d.get('name') }),
    body: () => h('div', { class: 'form' }, h('div', { class: 'row' }, h('span', {}, t('mark.name')), slot(d, { path: 'name', kind: 'text', label: t('mark.name') })), !mark && h('p', { class: 'dim' }, t('mark.what'))),
    done: async () => { if (!mark) say(t('mark.added'), { act: [t('mark.see'), () => go(`voyages/${voyage}/history`)] }); if (S.at.endsWith('/history')) await refresh() } })
  me.fresh = !mark
}
/** A moment as it was. Its values can be corrected only after the person says so. */
function momentScreen(v, id, moment) {
  const head = TRIP.head, mark = head.milestones.find((x) => String(x.id) === moment), at = v.moment?.at ?? mark?.taken_at, fixing = canEdit(v), own = v.voyage
  return [h('div', { class: 'top' }, icoBtn('back', t('mark.back'), () => { TRIP.fixing = null; go(`voyages/${id}/history`) }), h('h1', {}, v.moment?.name ?? mark?.name ?? v.name), h('span', { class: 'tag' }, t('trash.milestone')), h('span', { class: 'gap' })),
    h('div', { class: 'scroll' }, h('div', { class: 'note', id: 'moment-note' }, svg('lock', 15), h('span', {}, t(v.moment ? 'mark.is_first' : fixing ? 'mark.fixing' : 'mark.is_copy', { day: at ? day(at) : '—' })), h('span', { class: 'gap' }),
      v.doc && btn(t(fixing ? 'trip.terms' : 'trip.see_terms'), () => go(termsAt(v)), 'small quiet', { id: 'open-terms' }),
      v.doc && own?.state !== 'done' && btn(t(fixing ? 'mark.fixed' : 'mark.fix'), () => { TRIP.fixing = fixing ? null : v.doc; S.data = { ...v, readonly: fixing }; redraw() }, 'small', { id: 'fix-moment', 'aria-pressed': fixing })),
    track(v, own ?? { before: head.before }), own?.pnl?.length > 0 && h('section', { class: 'sec' }, pnlTable(own.pnl)), offhireTable(v, own, fixing), cargoTable(v, own, fixing), (fixing || v.body.reason) && h('section', { class: 'sec' }, h('header', {}, h('h2', {}, t('why.title'))), longText('reason', v.body.reason, t('why.title'), fixing, t('why.none')))), tripStrip(v, head)]
}
